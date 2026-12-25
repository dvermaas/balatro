"""Where a direction's gain comes from: python scripts/rl/where_gain.py e1 e2,e3,e4 CKPT 0.95 all

The step made from the other sets, scored on this one by who won and by its own advantages, split by how sure the policy was of its top choice; and
how often a step of KL 0.016 changes the top choice there. A gain in the sure decisions is fewer sampled slips, which the bot (it plays its top
choice) does not make anyway; only a gain where the top choice can change is worth anything in play."""
import os
import sys

import numpy as np
import torch
import torch.nn.functional as F

args = sys.argv[1:]
sys.argv = ["x", args[0], args[2]]  # mc_cross.py's set-up: the test decisions, scaled(), step()
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import mc_cross as X  # noqa: E402
import mc_dir as M  # noqa: E402
import off_test as O  # noqa: E402

s, others, lam, part = args[0], args[1].split(","), args[3], args[4]
ds, data, P, m = X.ds, X.data, X.P, X.m
d = X.step([torch.load(M.cache(q, f"mcg_{lam}.pt"), weights_only=False) for q in others], part)
rows, idx = X.rows, X.idx
ng = len(ds["game_won"])


def run(f):
    a, top, pm = [], [], []
    with torch.no_grad():
        for k, x in d.items():
            P[k] += f * x
        for i in range(0, len(idx), 8192):
            b = data.batch(rows[idx[i:i + 8192]])
            l = F.log_softmax(m(b[0], b[1], b[2], b[3])[0].masked_fill(~b[3], -1e9), 1)
            a.append(l.gather(1, b[4][:, None])[:, 0].numpy())
            v, t = l.max(1)
            top.append(t.numpy())
            pm.append(v.exp().numpy())
        for k, x in d.items():
            P[k] -= f * x
    return np.concatenate(a), np.concatenate(top), np.concatenate(pm)


l0, t0, p0 = run(0.0)
lu, _, _ = run(0.25)
ld, _, _ = run(-0.25)
_, t4, _ = run(4.0)
sc = (lu - ld) / 0.5
g = ds["game"][rows]
v = np.load(M.cache(s, "mc_v.npy"))[rows].astype(np.float64)
won = ds["game_won"][g].astype(np.float64)
b1, b0 = np.polyfit(v, won, 1)
win = (won - b0 - b1 * v)[idx]
r, _ = O.returns(ds, rows, "mix")
gae = O.gae(ds, rows, r, v.astype(np.float32), float(lam) if lam != "win" else 0.95)[idx]
played = ds["action"][rows][idx].astype(int)
print(f"{ng} games of {s}; step from {others}, lambda {lam}, {part}; points of a KL-0.001 step")
print("top choice's probability | share of decisions | gain by the win | gain by the advantages | of it on top choices / on others | top choice changed at KL 0.016")
for lo, hi in ((0, .5), (.5, .7), (.7, .9), (.9, .97), (.97, .99), (.99, .999), (.999, 1.01), (0, 1.01)):
    q = (p0 >= lo) & (p0 < hi)
    w, a = (np.bincount(g[idx][q], weights=(sc * y)[q], minlength=ng) * 100 for y in (win, gae))
    on = played == t0
    print(f"  {lo:5.3f}-{hi:5.3f}  {100 * q.mean():5.1f}%   {w.mean():+.3f} +- {w.std() / np.sqrt(ng):.3f}   {a.mean():+.3f} +- {a.std() / np.sqrt(ng):.3f}"
          f"   {100 * (sc * gae)[q & on].sum() / ng:+.3f} / {100 * (sc * gae)[q & ~on].sum() / ng:+.3f}   {100 * (t0 != t4)[q].mean():.2f}%")
