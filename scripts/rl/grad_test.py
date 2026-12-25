"""Is there anything left to learn? python scripts/rl/grad_test.py DIR CKPT [pair]

The policy gradient of a recorded set (off_gen.py, played by CKPT; off_test.py's critic values must be cached), taken separately on ten
folds of games. At an optimum the folds' gradients are independent noise; while something can be learnt they agree. Per part of the
network, with every parameter's gradient scaled by its noise (as Adam does):
  z       = agreement of the folds, sum over fold pairs of g_j . g_k, against the same with random signs per fold
  signal  = size of the true gradient against the noise of ONE iteration of 3,200 games (1: half of that update is signal)
  step    = a step along the gradient of one half of the games, scored by the other half's (both ways, averaged): points of wins a game at the
            step size whose KL is 0.001 a decision, to first order
Advantages: gae 0.2 from the cached critic ("deep"), and with `pair` from train_big.py --td's kind of critic too."""
import os
import sys
import time

import numpy as np
import torch
import torch.nn.functional as F

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import critic as C  # noqa: E402
import nets as N  # noqa: E402
import off_test as O  # noqa: E402
import train_bc as B  # noqa: E402
import train_big as TB  # noqa: E402
import train_rl as T  # noqa: E402

T.PROGRESS = "position"
torch.set_num_threads(4)
K, BS, LAM = 10, 4096, 0.2


def pair_values(ds, folds, dim):
    """Values of both folds from the critic of the other: fitted to results, then once to 0.9-returns."""
    def fit(rows, y, seed):
        return C.fit([(ds, rows, y)], dim, ep=2, seed=seed)

    def rew(rows):
        w = O.returns(ds, rows, "win")[0]
        return np.stack([w, O.returns(ds, rows, "mix")[0] - w], 1)

    first = [fit(g.rows, TB.targets(ds, g.rows), k) for k, g in enumerate(folds)]
    second = []
    for k, g in enumerate(folds):
        y = TB.lam_returns(ds["game"][g.rows], rew(g.rows), C.predict(first[1 - k], ds, g.rows), 0.9)
        second.append(fit(g.rows, y, 10 + k))
    v = np.zeros(len(ds["action"]), np.float32)
    for k, g in enumerate(folds):
        v[g.rows] = C.predict(second[1 - k], ds, g.rows).sum(1)
    return v


def main():
    name, ck = sys.argv[1:3]
    t0 = time.time()
    ds = O.load(name)
    data = B.Data(ds)
    ng = len(ds["game_won"])
    c = os.path.join(T.ROOT, "runs/_rl/off", name, "cache")
    order = np.random.default_rng(5).permutation(ng)
    folds = [O.Games(ds, data, np.sort(q)) for q in (order[:ng // 2], order[ng // 2:])]
    v = np.zeros(len(ds["action"]), np.float32)
    for k, g in enumerate(folds):
        v[g.rows] = torch.load(os.path.join(c, f"val_{k}_deep_mix.pt"), weights_only=False)[0]
    V = {"deep": v}
    if "pair" in sys.argv[3:]:
        V["pair"] = pair_values(ds, folds, ds["obs_dim"])
    G = O.Games(ds, data, np.arange(ng))
    rows = G.rows
    r, ret = O.returns(ds, rows, "mix")
    forced = np.diff(ds["mask_indptr"])[rows] <= 1
    idx = np.nonzero(~forced)[0]
    adv, sd = {}, {}
    for k, x in V.items():
        a = O.gae(ds, rows, r, x[rows], LAM)
        sd[k] = a[idx].std()
        adv[k] = ((a - a[idx].mean()) / sd[k]).astype(np.float32)
        print(f"{k}: explained variance {T.explained_variance(x[rows], ret):.3f}, sd of the advantage {100 * sd[k]:.2f} points, {time.time() - t0:.0f}s", flush=True)
    m = N.net_from_state(torch.load(ck, map_location="cpu", weights_only=False)["actor"])
    ps = [(k, p) for k, p in m.named_parameters() if not k.startswith("flat.v.")]
    P = [p for _, p in ps]
    fold = np.random.default_rng(11).permutation(ng) % K  # its own folds: unrelated to the critics' halves
    gf = fold[ds["game"][rows]]
    g = {k: [[torch.zeros_like(p) for p in P] for _ in range(K)] for k in V}
    sq = {k: [torch.zeros_like(p) for p in P] for k in V}
    nb, nr = 0, np.zeros(K)
    for f in range(K):
        q = np.random.default_rng(f).permutation(idx[gf[idx] == f])
        nr[f] = len(q)
        for i in range(0, len(q), BS):
            k_ = q[i:i + BS]
            b = data.batch(rows[k_])
            lp = F.log_softmax(m(b[0], b[1], b[2], b[3])[0].masked_fill(~b[3], -1e9), 1).gather(1, b[4][:, None])[:, 0]
            for j, k in enumerate(V):
                gr = torch.autograd.grad((lp * torch.from_numpy(adv[k][k_])).sum(), P, retain_graph=j + 1 < len(V), allow_unused=True)
                for n, x in enumerate(gr):
                    if x is not None:
                        g[k][f][n] += x
                        sq[k][n] += x * x
            nb += 1
    print(f"gradients: {len(idx)} decisions, {time.time() - t0:.0f}s", flush=True)
    dim0 = 7000
    parts = {"inputs (7,000 old rows)": lambda k, p: k == "flat.emb.weight", "inputs, power rows": lambda k, p: k == "flat.emb.weight",
             "hidden layer": lambda k, p: k.startswith("flat.layers") or k == "flat.b0", "action scores": lambda k, p: k.startswith("flat.pi") or k == "fam_bias",
             "joker scorer": lambda k, p: not k.startswith(("flat.", "GU", "fam_bias")), "gain section": lambda k, p: k.startswith("GU.")}

    def sel(part, k, x):
        if k == "flat.emb.weight":
            return x[:dim0] if part.startswith("inputs (") else x[dim0:dim0 + 6]
        return x

    test = np.sort(np.random.default_rng(3).choice(idx, 60000, replace=False))
    with torch.no_grad():
        base = torch.cat([F.log_softmax(m(b[0], b[1], b[2], b[3])[0].masked_fill(~b[3], -1e9), 1) for b in (data.batch(rows[test[i:i + 8192]]) for i in range(0, len(test), 8192))])

    def kl(delta):
        with torch.no_grad():
            for p, d in zip(P, delta):
                p += d
            out = torch.cat([F.log_softmax(m(b[0], b[1], b[2], b[3])[0].masked_fill(~b[3], -1e9), 1) for b in (data.batch(rows[test[i:i + 8192]]) for i in range(0, len(test), 8192))])
            for p, d in zip(P, delta):
                p -= d
        return float((base.exp() * (base - out)).sum(1).mean())

    signs = np.random.default_rng(1).choice([-1, 1], (4000, K))
    for k in V:
        print(f"\nadvantage from the {k} critic: part, z, signal, gain of a step at KL 0.001 a decision")
        for part, on in list(parts.items()) + [("all of these", None)]:
            mats = []
            for n, (nm, p) in enumerate(ps):
                for q, o in parts.items():
                    if o(nm, p) and (part == q or on is None):
                        w = 1 / torch.sqrt(sel(q, nm, sq[k][n]) + 1e-12)
                        w[sel(q, nm, sq[k][n]) == 0] = 0
                        mats.append((n, q, nm, torch.stack([(sel(q, nm, g[k][f][n]) * w).flatten() for f in range(K)])))
            X = torch.cat([x for *_, x in mats], 1)
            M = (X @ X.T).numpy().astype(np.float64)
            off = M - np.diag(np.diag(M))
            U = off.sum()
            null = np.einsum("si,ij,sj->s", signs, off, signs)
            sig = (U / (K * (K - 1))) / (np.diag(M).mean() - U / (K * (K - 1))) * (3200 / (ng / K))
            gains = []
            for h in (np.arange(K) < K // 2, np.arange(K) >= K // 2):
                delta = [torch.zeros_like(p) for p in P]
                dot = 0.0
                for n, q, nm, _ in mats:
                    a = sum(g[k][f][n] for f in range(K) if h[f])
                    o = sum(g[k][f][n] for f in range(K) if not h[f])
                    w = 1 / torch.sqrt(sq[k][n] + 1e-12)
                    w[sq[k][n] == 0] = 0
                    d = a * w
                    sel(q, nm, delta[n]).copy_(sel(q, nm, d))
                    dot += float((sel(q, nm, d) * sel(q, nm, o)).sum())
                s = 1e-4 / max(float(x.abs().max()) for x in delta)
                for _ in range(12):  # the scale whose KL is 0.001 (KL grows with its square)
                    x = kl([d * s for d in delta])
                    if abs(x / 1e-3 - 1) < 0.05:
                        break
                    s *= min(10, max(0.1, np.sqrt(1e-3 / max(x, 1e-9))))
                gains.append(100 * sd[k] * dot * s / (ng / 2))
            print(f"  {part:26s} z {U / null.std():+6.1f}   signal {sig:+.3f}   step {np.mean(gains):+.3f} ({gains[0]:+.2f}, {gains[1]:+.2f})", flush=True)
    print(f"{time.time() - t0:.0f}s")


if __name__ == "__main__":
    main()
