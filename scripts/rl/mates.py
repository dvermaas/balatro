"""Do other games of the same seed make a better baseline? python scripts/rl/mates.py CKPT WEIGHTS NAME SEEDS K

Same-seed games of like policies win together (correlation ~0.5 at argmax): the shops, tags and bosses are the seed's. So each seed is played K times
(sampled, independent luck in the policy only), and a game's advantage may be corrected by how its seed-mates did: independent of its own choices, so
the gradient stays unbiased. Printed: how much of the outcome the critic and the mates explain, by ante, and the noise of the gradient (the mean
squared size, in the step's own metric, of the summed gradient of four games) for: four different seeds; the K games of one seed; the same with the
mates' correction. Noise ratio = how many times more games the plain estimate needs."""
import os
import shutil
import sys
import types

import numpy as np
import torch
import torch.nn.functional as F

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import critic as C  # noqa: E402
import nets as N  # noqa: E402
import off_test as O  # noqa: E402
import read_rlb as R  # noqa: E402
import train_rl as T  # noqa: E402


def play(lab, d, weights, seeds, k, name):
    """K sampled plays of every seed into d/traj/<seed>.<j>.rlb.gz (sorted: mates are neighbours)."""
    traj = os.path.join(d, "traj")
    shutil.rmtree(traj, ignore_errors=True)
    os.makedirs(traj)
    rows = []
    for j in range(k):
        q = os.path.join(d, f"traj{j}")
        shutil.rmtree(q, ignore_errors=True)
        rows += T.run_jevlab(lab, os.path.join(d, "lab"), f"{name}.{j}", seeds, weights, 1.0, T.sampling_seed(f"{name}.{j}", 0), q)[0]
        for f in os.listdir(q):
            if f.endswith(".rlb.gz"):
                os.rename(os.path.join(q, f), os.path.join(traj, f"{f[:-7]}.{j}.rlb.gz"))
        shutil.rmtree(q)
    return rows, traj


def mate_mean(seed, x):
    """Per game: the mean of x over the other games of its seed (nan when it has none)."""
    _, u = np.unique(seed, return_inverse=True)
    n, s = np.bincount(u), np.bincount(u, x)
    with np.errstate(invalid="ignore", divide="ignore"):
        return (s[u] - x) / (n[u] - 1)


def correct(ds, rows, v, ret, r, lam, folds=2):
    """GAE where V is raised by c[ante] * (how the seed-mates did against their own first V); c fitted on the other half of the seeds."""
    g = ds["game"][rows]
    first = np.flatnonzero(np.r_[True, g[1:] != g[:-1]])
    seed = np.unique(np.asarray(ds["game_seed"]), return_inverse=True)[1]
    tot = np.zeros(len(seed))
    tot[g[first]] = ret[first] - v[first]
    z = np.nan_to_num(mate_mean(seed, tot))
    a = np.clip(ds["ante"][rows], 1, 8)
    x, res, f = z[g], ret - v, seed[g] % folds
    c = np.zeros((folds, 9))
    for q in range(folds):
        for k in range(1, 9):
            t = (f != q) & (a == k)
            c[q, k] = (x[t] * res[t]).sum() / max(1e-9, (x[t] ** 2).sum())
    v2 = (v + c[f, a] * x).astype(np.float32)
    return O.gae(ds, rows, r, v2, lam), v2, c


def main():
    ckpt, weights, name, ns, k = sys.argv[1], sys.argv[2], sys.argv[3], int(sys.argv[4]), int(sys.argv[5])
    torch.set_num_threads(4)
    T.PROGRESS = "position"
    ck = torch.load(ckpt, map_location="cpu", weights_only=False)
    d = os.path.join(T.ROOT, "runs/_rl/off", name)
    os.makedirs(os.path.join(d, "lab"), exist_ok=True)
    os.environ["RL_GAIN"] = "1"
    traj = os.path.join(d, "traj")
    if not os.path.exists(os.path.join(d, "done")):
        lab = types.SimpleNamespace(bin=ck["cfg"]["bin"], exp="fast-play", order="dagger", jobs=4, antes=None, advise=None)
        play(lab, d, weights, T.fresh_seeds(name, 0, ns, T.reserved_seeds()), k, name)
        open(os.path.join(d, "done"), "w").close()
    ds = R.load_dir(traj)
    m = N.net_from_state(ck["actor"])
    N.read_weights(m, weights)
    critic = C.SparseCritic(**ck["critic"]["cfg"])
    critic.load_state_dict(ck["critic"]["state"])
    batch = T.Batch(ds)
    rows = batch.rows
    v2h = C.predict(critic, ds, rows)
    v = v2h.sum(1)
    r, ret = O.returns(ds, rows, "mix")
    seed = np.unique(np.asarray(ds["game_seed"]), return_inverse=True)[1]
    won = ds["game_won"].astype(float)
    z = mate_mean(seed, won)
    ok = np.isfinite(z)
    print(f"{len(won)} games of {seed.max() + 1} seeds, won {won.mean():.4f}; correlation of a win with the mates' mean {np.corrcoef(won[ok], z[ok])[0, 1]:.3f}, "
          f"with one mate's {np.mean([np.corrcoef(won[seed_pairs[:, 0]], won[seed_pairs[:, 1]])[0, 1] for seed_pairs in [pairs(seed)]]):.3f}")
    plain = O.gae(ds, rows, r, v, 0.95)
    corr, vm, c = correct(ds, rows, v, ret, r, 0.95)
    print("coefficients by ante", np.round(c.mean(0)[1:], 2))
    a = ds["ante"][rows]
    for q in range(1, 9):
        t = a == q
        w = won[ds["game"][rows]][t]
        print(f"ante {q}: residual of the return, critic {np.var((ret - v)[t]):.4f}  with mates {np.var((ret - vm)[t]):.4f}   (win variance {w.var():.4f})   advantage {np.mean(plain[t] ** 2):.4f} {np.mean(corr[t] ** 2):.4f}")
    idx = np.nonzero(batch.n_mask[rows] > 1)[0]
    g = ds["game"][rows]
    P = [p for n, p in m.named_parameters() if not n.startswith("flat.v.")]
    heads = [not n.startswith("flat.emb") and not n.startswith("flat.b0") for n, p in m.named_parameters() if not n.startswith("flat.v.")]
    rng = np.random.default_rng(0)
    same = seed
    other = np.empty_like(seed)  # as many games a group, all of different seeds
    order = np.lexsort((rng.random(len(seed)), seed))
    for j in range(k):
        q = order[j::k]
        other[q] = rng.permutation(len(q))
    adv = {n: x - x[idx].mean() for n, x in dict(plain=plain, mates=corr).items()}
    sq = None
    for label, grp, x in (("four seeds, plain", other, "plain"), ("one seed, plain", same, "plain"), ("four seeds, mates' correction", other, "mates"), ("one seed, mates' correction", same, "mates")):
        gg = grp[g[idx]]
        o = np.argsort(gg, kind="stable")
        cut = np.flatnonzero(np.r_[True, np.diff(gg[o]) != 0, True])
        tot, s2, per = [torch.zeros_like(p) for p in P], [torch.zeros_like(p) for p in P], []
        for i in range(len(cut) - 1):
            k_ = idx[o[cut[i]:cut[i + 1]]]
            b = batch.data.batch(rows[k_])
            la = F.log_softmax(m(b[0], b[1], b[2], b[3])[0].masked_fill(~b[3], -1e9), 1)
            gr = torch.autograd.grad((la.gather(1, b[4][:, None])[:, 0] * torch.from_numpy(adv[x][k_].astype(np.float32))).sum(), P, allow_unused=True)
            for y, q in enumerate(gr):
                if q is not None:
                    tot[y] += q
                    s2[y] += q * q
        n = len(cut) - 1
        if sq is None:
            sq = [y / n for y in s2]  # the metric: the plain estimate's own spread per group, in every row
        def size(sel):
            noise = sum(float(((y / n) / torch.sqrt(z_ + 1e-12) * (z_ > 0)).sum()) for y, z_, h in zip(s2, sq, heads) if sel(h))
            sig = sum(float((((y / n) ** 2) / torch.sqrt(z_ + 1e-12) * (z_ > 0)).sum()) for y, z_, h in zip(tot, sq, heads) if sel(h))
            return noise, sig
        for part, sel in (("heads", lambda h: h), ("all", lambda h: True)):
            a_, b_ = size(sel)
            print(f"{label:32s} {part:5s} noise {a_:.4g}  signal^2 x n/noise {b_ * n / a_:.3f}", flush=True)


def pairs(seed):
    o = np.argsort(seed, kind="stable")
    t = np.flatnonzero(seed[o][1:] == seed[o][:-1])
    return np.stack([o[t], o[t + 1]], 1)


if __name__ == "__main__":
    main()
