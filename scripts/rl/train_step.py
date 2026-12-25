"""Policy gradient by who won, one big step at a time (mc_dir.py's finding, repeated).

  python scripts/rl/train_step.py NAME --init CKPT --bin BIN --seed-sets e1,e2 --hours H     (new)      python scripts/rl/train_step.py NAME --hours H   (go on)

Each iteration: --games fresh sampled games; advantages by GAE at --lam (0.95: nearly win - V, so the critic's opinion hardly counts); the
gradient of ALL these games, added to --beta times the last ones'; one step along gradient / sqrt(squares) (the gain section x 25), scaled so
that the policy moves by a KL of --kl a decision. No minibatch noise, no clipping. The critic (critic.py, fitted to results) is refitted every
--critic-every iterations on the last --buffer games; it never judges a game it was fitted on.
runs/_rl/ppo/NAME: ckpt.pt, curve.jsonl, weights/, buffer/. A killed iteration is replayed."""
import argparse
import json
import os
import shutil
import sys
import time
import types

import numpy as np
import torch
import torch.nn.functional as F

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import critic as C  # noqa: E402
import nets as N  # noqa: E402
import off_test as O  # noqa: E402
import read_rlb as R  # noqa: E402
import train_big as TB  # noqa: E402
import train_rl as T  # noqa: E402

SET = dict(games=6400, lam=0.95, kl=0.006, beta=0.7, buffer=44800, critic_every=3, bs=4096, lrn=25.0)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("name")
    for q in ("--init", "--bin", "--seed-sets"):
        ap.add_argument(q)
    ap.add_argument("--hours", type=float, default=0.9)
    for k, v in SET.items():
        ap.add_argument("--" + k.replace("_", "-"), type=type(v))
    a = ap.parse_args()
    T.PROGRESS = "position"
    torch.set_num_threads(4)
    d = os.path.join(T.ROOT, "runs/_rl/ppo", a.name)
    for q in ("weights", "lab", "buffer"):
        os.makedirs(os.path.join(d, q), exist_ok=True)
    cp = os.path.join(d, "ckpt.pt")
    if os.path.exists(cp):
        ck = torch.load(cp, map_location="cpu", weights_only=False)
    else:
        src = torch.load(a.init, map_location="cpu", weights_only=False)
        assert a.bin and "/native/target/" not in os.path.realpath(a.bin), "--bin: a pinned copy"
        ck = dict(cfg={**SET, "bin": os.path.abspath(a.bin), "seed_sets": a.seed_sets, "init": a.init}, iter=0, curve=[], actor=src["actor"],
                  schema_hash=src["schema_hash"], critic=None, g=None, sq=None)
    for k in SET:
        if getattr(a, k) is not None:
            ck["cfg"][k] = getattr(a, k)
    c = types.SimpleNamespace(**{**SET, **ck["cfg"]})
    m = N.net_from_state(ck["actor"])
    os.environ["RL_GAIN"] = "2" if hasattr(m, "GU2") else "1"
    ps = [(k, p) for k, p in m.named_parameters() if not k.startswith("flat.v.")]
    P = [p for _, p in ps]
    dim, na = m.flat.emb.weight.shape[0], m.flat.pi.weight.shape[0]
    lab = types.SimpleNamespace(bin=c.bin, exp="fast-play", order="dagger", jobs=4, antes=None, advise=None)

    def fit_critic():
        parts, n = [], 0
        bd = os.path.join(d, "buffer")
        for k in sorted(os.listdir(bd), key=int, reverse=True):
            q = os.path.join(bd, k)
            if n >= c.buffer:
                shutil.rmtree(q)
                continue
            b = {x: np.load(os.path.join(q, x + ".npy"), mmap_mode="r") for x in ("obs_indices", "obs_values")}
            b["obs_indptr"] = np.load(os.path.join(q, "obs_indptr.npy"))
            parts.append((b, np.load(os.path.join(q, "rows.npy")), np.load(os.path.join(q, "y.npy"))))
            n += int(open(os.path.join(q, "games")).read())
        for s in c.seed_sets.split(","):
            if n < c.buffer:
                ds = O.load(s)
                rows = np.nonzero(ds["action"] != R.UNEXPRESSIBLE)[0]
                parts.append((ds, rows, TB.targets(ds, rows)))
                n += len(ds["game_won"])
        return C.fit(parts, dim, ep=2, seed=ck["iter"])

    if ck["critic"]:
        critic = C.SparseCritic(**ck["critic"]["cfg"])
        critic.load_state_dict(ck["critic"]["state"])
    else:
        critic = fit_critic()
        ck["critic"] = dict(cfg=critic.cfg, state=critic.state_dict())
    reserved, t_start, last = T.reserved_seeds(), time.time(), 0.0
    while time.time() - t_start + last < a.hours * 3600:
        it, t0 = ck["iter"], time.time()
        w = os.path.join(d, "weights", f"it{it}.brlw")
        N.export_weights(m, w + ".tmp", ck["schema_hash"], dim, na)
        os.replace(w + ".tmp", w)
        traj = os.path.join(d, "traj")
        shutil.rmtree(traj, ignore_errors=True)
        res, wall = T.run_jevlab(lab, os.path.join(d, "lab"), f"it{it}", T.fresh_seeds(a.name, it, c.games, reserved), w, 1.0, T.sampling_seed(a.name, it), traj)
        gs = T.game_stats(res)
        ds = R.load_dir(traj)
        assert ds["schema_hash"] == ck["schema_hash"], "the games and the weights disagree on the schema"
        batch = T.Batch(ds)
        rows = batch.rows
        v = C.predict(critic, ds, rows)
        r, ret = O.returns(ds, rows, "mix")
        adv = O.gae(ds, rows, r, v.sum(1), c.lam)
        idx = np.nonzero(batch.n_mask[rows] > 1)[0]
        adv = torch.from_numpy((adv - adv[idx].mean()).astype(np.float32))
        won = ds["game_won"][ds["game"][rows]].astype(np.float32)
        row = dict(iter=it, win=gs["win"], ante=gs["ante"], swaps=gs["swaps"], errors=gs["errors"], ev=T.explained_variance(v.sum(1), ret), ev_win=T.explained_variance(v[:, 0], won))
        g, sq = [torch.zeros_like(p) for p in P], [torch.zeros_like(p) for p in P]
        perm = np.random.default_rng(it).permutation(idx)
        ent = 0.0
        for i in range(0, len(perm), c.bs):
            k_ = perm[i:i + c.bs]
            b = batch.data.batch(rows[k_])
            la = F.log_softmax(m(b[0], b[1], b[2], b[3])[0].masked_fill(~b[3], -1e9), 1)
            ent -= float((la.exp() * la).sum().detach())
            gr = torch.autograd.grad((la.gather(1, b[4][:, None])[:, 0] * adv[k_]).sum(), P, allow_unused=True)
            for z, x in enumerate(gr):
                if x is not None:
                    g[z] += x
                    sq[z] += x * x
        row["entropy"] = ent / len(perm)
        test = np.sort(perm[:60000])
        bs = [batch.data.batch(rows[test[i:i + 8192]]) for i in range(0, len(test), 8192)]

        def lp():
            with torch.no_grad():
                return torch.cat([F.log_softmax(m(b[0], b[1], b[2], b[3])[0].masked_fill(~b[3], -1e9), 1) for b in bs])

        base = lp()

        def scaled(gs_, sqs):
            x_ = [g_ / torch.sqrt(s_ + 1e-12) * (s_ > 0) * (c.lrn if k.startswith("GU") else 1.0) for (k, _), g_, s_ in zip(ps, gs_, sqs)]
            f = 1e-4 / max(float(x.abs().max()) for x in x_)
            for _ in range(14):
                with torch.no_grad():
                    for p, x in zip(P, x_):
                        p += f * x
                    kl = float((base.exp() * (base - lp())).sum(1).mean())
                    for p, x in zip(P, x_):
                        p -= f * x
                if abs(kl / c.kl - 1) < 0.05:
                    break
                f *= min(10, max(0.1, np.sqrt(c.kl / max(kl, 1e-9))))
            return [f * x for x in x_], kl

        if ck["g"]:  # does the way the earlier games point win in these? (points of win + progress a game, to first order; they have not seen it)
            s_, _ = scaled(ck["g"], ck["sq"])
            row["held_out"] = 100 * sum(float((x * y).sum()) for x, y in zip(s_, g)) / gs["games"]
            g = [x + c.beta * y for x, y in zip(g, ck["g"])]
            sq = [x + c.beta * y for x, y in zip(sq, ck["sq"])]
        s_, row["kl"] = scaled(g, sq)
        with torch.no_grad():
            for p, x in zip(P, s_):
                p += x
        row["top_changed"] = float((lp().argmax(1) != base.argmax(1)).float().mean())
        TB.save_part(os.path.join(d, "buffer", str(it)), ds, rows, gs["games"], dim)
        del ds, batch, bs
        ck["iter"] = it + 1
        if ck["iter"] % c.critic_every == 0:
            critic = fit_critic()
        row["seconds"] = time.time() - t0
        ck["curve"].append(row)
        ck.update(actor=m.state_dict(), g=g, sq=sq, critic=dict(cfg=critic.cfg, state=critic.state_dict()))
        T.atomic_torch(ck, cp)
        T.atomic_write(os.path.join(d, "curve.jsonl"), "".join(json.dumps(x) + "\n" for x in ck["curve"]))
        shutil.rmtree(traj, ignore_errors=True)
        last = row["seconds"]
        print(json.dumps({k: round(x, 4) if isinstance(x, float) else x for k, x in row.items()}), flush=True)


if __name__ == "__main__":
    main()
