"""The way to more wins from many games of one policy, mostly by who won (lambda near 1). Stages, each resumable:

  python scripts/rl/mc_dir.py critics e1,e2,e3,e4        two critics (the buffers' games + half of the sets); each judges the other half's sets
  python scripts/rl/mc_dir.py grads e1,e2,.. CKPT 0.95,0.6   per set and lambda (or `win`: win - V alone): the summed policy gradient and its squares
  python scripts/rl/mc_dir.py sum e1,e2 0.95 OUT.pt      sets together, for dir_test.py's file=NAME:OUT.pt:part (scored on d4, never used here)
Sets: off_gen.py's, sampled from CKPT at temperature 1."""
import os
import sys
import time

import numpy as np
import torch
import torch.nn.functional as F

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import critic as C  # noqa: E402
import critic_data as CD  # noqa: E402  (cuts the critic's observations to rl-gain's inputs)
import nets as N  # noqa: E402
import off_test as O  # noqa: E402
import read_rlb as R  # noqa: E402
import train_bc as B  # noqa: E402
import train_big as TB  # noqa: E402
import train_rl as T  # noqa: E402

T.PROGRESS = "position"
torch.set_num_threads(4)
BS = 4096


def cache(s, f):
    return os.path.join(T.ROOT, "runs/_rl/off", s, "cache", f)


def critics(sets):
    more, _ = CD.buffers()
    dss = {s: O.load(s) for s in sets}
    rows = {s: np.nonzero(d["action"] != R.UNEXPRESSIBLE)[0] for s, d in dss.items()}
    for k in (0, 1):
        mine, others = sets[k::2], sets[1 - k::2]
        if all(os.path.exists(cache(s, "mc_v.npy")) for s in others):
            continue
        t0 = time.time()
        m = C.fit([(dss[s], rows[s], TB.targets(dss[s], rows[s])) for s in mine] + more, CD.DIM, ep=2, seed=k)
        for s in others:
            v = np.zeros((len(dss[s]["action"]), 2), np.float32)
            v[rows[s]] = C.predict(m, dss[s], rows[s])
            won = dss[s]["game_won"][dss[s]["game"][rows[s]]].astype(np.float32)
            print(f"critic of {mine} + buffers on {s}: EV of the win {T.explained_variance(v[rows[s], 0], won):.4f}, {time.time() - t0:.0f}s", flush=True)
            np.save(cache(s, "mc_v.npy"), v.sum(1))


def grads(sets, ck, lams):
    for s in sets:
        todo = [q for q in lams if not os.path.exists(cache(s, f"mcg_{q}.pt"))]
        if not todo:
            continue
        t0 = time.time()
        ds = O.load(s)
        data = B.Data(ds)
        A = O.Games(ds, data, np.arange(len(ds["game_won"])))
        rows = A.rows
        idx = np.nonzero(np.diff(ds["mask_indptr"])[rows] > 1)[0]
        r, _ = O.returns(ds, rows, "mix")
        v = np.load(cache(s, "mc_v.npy"))[rows]
        adv = {}
        for q in todo:
            if q == "win":  # who won, against a straight-line fit of it on V: no critic left in the direction, only in its noise
                won = ds["game_won"][ds["game"][rows]].astype(np.float32)
                b1, b0 = np.polyfit(v.astype(np.float64), won.astype(np.float64), 1)
                a = won - (b0 + b1 * v)
            else:
                a = O.gae(ds, rows, r, v, float(q))
            adv[q] = torch.from_numpy((a - a[idx].mean()).astype(np.float32))
        m = N.net_from_state(torch.load(ck, map_location="cpu", weights_only=False)["actor"])
        ps = [(k, p) for k, p in m.named_parameters() if not k.startswith("flat.v.")]
        P = [p for _, p in ps]
        g = {q: [torch.zeros_like(p) for p in P] for q in todo}
        sq = {q: [torch.zeros_like(p) for p in P] for q in todo}
        perm = np.random.default_rng(0).permutation(idx)
        for i in range(0, len(perm), BS):
            k_ = perm[i:i + BS]
            b = data.batch(rows[k_])
            lp = F.log_softmax(m(b[0], b[1], b[2], b[3])[0].masked_fill(~b[3], -1e9), 1).gather(1, b[4][:, None])[:, 0]
            for j, q in enumerate(todo):
                gr = torch.autograd.grad((lp * adv[q][k_]).sum(), P, retain_graph=j + 1 < len(todo), allow_unused=True)
                for z, x in enumerate(gr):
                    if x is not None:
                        g[q][z] += x
                        sq[q][z] += x * x
        for q in todo:
            torch.save(dict(g={k: x for (k, _), x in zip(ps, g[q])}, sq={k: x for (k, _), x in zip(ps, sq[q])}, games=len(ds["game_won"])), cache(s, f"mcg_{q}.pt"))
        print(f"{s}: gradients at lambda {todo} from {len(idx)} decisions, {time.time() - t0:.0f}s", flush=True)


def total(sets, lam, out):
    xs = [torch.load(cache(s, f"mcg_{lam}.pt"), weights_only=False) for s in sets]
    torch.save(dict(g={k: sum(x["g"][k] for x in xs) for k in xs[0]["g"]}, sq={k: sum(x["sq"][k] for x in xs) for k in xs[0]["sq"]}, games=sum(x["games"] for x in xs)), out)


if __name__ == "__main__":
    ss = sys.argv[2].split(",")
    if sys.argv[1] == "critics":
        critics(ss)
    elif sys.argv[1] == "grads":
        grads(ss, sys.argv[3], sys.argv[4].split(","))
    else:
        total(ss, sys.argv[3], sys.argv[4])
