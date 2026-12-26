"""Which step to take along the same gradient: python scripts/rl/step_shape.py e1,e2,e3,e4 CKPT 0.95

mc_cross.py's test (the step from three sets, KL 0.001 a decision, scored on the fourth by who won and by lambda 0.95) for other shapes than
gradient / sqrt(squares): other powers of the squares, and the natural gradient (gain for its KL, counting how weights work together), approached by
conjugate gradients from today's step (the first iterate). More iterations use more of the gradient's detail, noise included. Then block by block."""
import os
import sys
import time

import numpy as np
import torch
import torch.nn.functional as F

args = sys.argv[1:]
sys.argv = ["x", args[0], args[1]]
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import mc_cross as X  # noqa: E402
import mc_dir as M  # noqa: E402

lam, sets, P = args[2], X.sets, X.P
G = {s: torch.load(M.cache(s, f"mcg_{lam}.pt"), weights_only=False) for s in sets}
W = {s: torch.load(M.cache(s, "mcg_win.pt"), weights_only=False) for s in sets}
keys = list(G[sets[0]]["g"])
p_, ok = X.base.exp(), X.base > -1e8
nb = len(p_)


def mul(k):
    return 25.0 if k.startswith("GU.") else 1.0


def jv(d):
    """The change of every log-probability per unit of d (central difference at a small size)."""
    s = 1e-3 / max(float(x.abs().max()) for x in d.values())
    with torch.no_grad():
        for k, x in d.items():
            P[k] += s * x
        a = X.lp()
        for k, x in d.items():
            P[k] -= 2 * s * x
        b = X.lp()
        for k, x in d.items():
            P[k] += s * x
    return torch.where(ok, (a - b) / (2 * s), 0.0)


def fv(d):
    """Fisher times d, over the test decisions."""
    j = jv(d)
    w = p_ * (j - (p_ * j).sum(1, keepdim=True))
    out, i = {k: torch.zeros_like(P[k]) for k in d}, 0
    ks = list(d)
    for b in X.bs:
        l = F.log_softmax(X.m(b[0], b[1], b[2], b[3])[0].masked_fill(~b[3], -1e9), 1)
        n = len(l)
        for k, x in zip(ks, torch.autograd.grad((torch.where(b[3], l, 0.0) * w[i:i + n]).sum() / nb, [P[k] for k in ks], allow_unused=True)):
            if x is not None:
                out[k] += x
        i += n
    return out


def dot(a, b):
    return sum(float((a[k].double() * b[k].double()).sum()) for k in a)


def both(d, s):
    q = X.scaled(d)
    return X.score(q, W[s]), X.score(q, G[s])


res = {}
for s in sets:
    xs = [G[q] for q in sets if q != s]
    g = {k: sum(x["g"][k] for x in xs) for k in keys}
    sq = {k: sum(x["sq"][k] for x in xs) for k in keys}
    live = {k: (sq[k] > 0).float() for k in keys}
    for pw in (0.0, 0.25, 0.5, 0.75, 1.0):
        res.setdefault(f"power {pw}", []).append(both({k: g[k] / (sq[k] + 1e-12) ** pw * live[k] * (mul(k) if pw == 0.5 else mul(k) ** (2 * pw)) for k in keys}, s))
    for k0 in ("GU", "flat.emb", "flat.b0", "flat.layers", "flat.pi", "E.", "fh", "fs", "ctx", "q.", "k.", "score", "fam_bias"):
        d = {k: g[k] / torch.sqrt(sq[k] + 1e-12) * live[k] for k in keys if k.startswith(k0)}
        if d and max(float(x.abs().max()) for x in d.values()) > 0:
            res.setdefault(f"only {k0}", []).append(both(d, s))
    # conjugate gradients on (F + mu D) x = g, D = today's scaling, sized so that D and F agree on today's step
    Di = {k: live[k] * mul(k) / torch.sqrt(sq[k] + 1e-12) for k in keys}
    x0 = {k: g[k] * Di[k] for k in keys}
    c = dot(x0, fv(x0)) / dot(x0, g)  # D := c * today's scaling
    for mu in (0.03, 0.3):
        x, r = {k: torch.zeros_like(g[k]) for k in keys}, {k: g[k].clone() for k in keys}
        z = {k: r[k] * Di[k] / c for k in keys}
        p, rz, t0 = dict(z), dot(r, z), time.time()
        for it in range(8):
            Fp = fv(p)
            Ap = {k: Fp[k] * live[k] + mu * c * torch.where(Di[k] > 0, p[k] / torch.where(Di[k] > 0, Di[k], 1.0), 0.0) for k in keys}
            al = rz / dot(p, Ap)
            for k in keys:
                x[k] = x[k] + al * p[k]
                r[k] = r[k] - al * Ap[k]
            z = {k: r[k] * Di[k] / c for k in keys}
            new = dot(r, z)
            p = {k: z[k] + new / rz * p[k] for k in keys}
            rz = new
            if it in (0, 1, 2, 3, 5, 7):
                res.setdefault(f"natural mu {mu} iterate {it + 1}", []).append(both(x, s))
        print(f"{s} mu {mu}: {time.time() - t0:.0f}s", flush=True)
ref = np.array(res["power 0.5"])
for n, v in res.items():
    v = np.array(v)
    df = v - ref
    print(f"{n:28s} by win {v[:, 0].mean():+.3f} ({' '.join(f'{q:+.2f}' for q in v[:, 0])})  by {lam} {v[:, 1].mean():+.3f} ({' '.join(f'{q:+.2f}' for q in v[:, 1])})"
          f"   against today's {df[:, 0].mean():+.3f} +- {df[:, 0].std(ddof=1) / len(df) ** .5:.3f}, {df[:, 1].mean():+.3f} +- {df[:, 1].std(ddof=1) / len(df) ** .5:.3f}")
