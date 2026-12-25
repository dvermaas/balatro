"""How did the choices the policy hardly ever makes turn out? python scripts/rl/rare_test.py DIR [critic file]

A softmax policy that has written an action off (probability near 0) gets no gradient for it, so training cannot take it back even when it is
good. Recorded games were SAMPLED, so they hold some of those choices. Per bin of the played action's probability, by family and by named action:
the mean of win - V (unbiased, points, z over games) and of V(after) - V(before) with the critic."""
import os
import sys

import numpy as np
import torch

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import off_test as O  # noqa: E402
import train_bc as B  # noqa: E402
import train_rl as T  # noqa: E402

name = sys.argv[1]
ds = O.load(name)
data = B.Data(ds)
ng = len(ds["game_won"])
c = os.path.join(T.ROOT, "runs/_rl/off", name, "cache")
order = np.random.default_rng(5).permutation(ng)
n = len(ds["action"])
v, vw, lp = (np.zeros(n, np.float32) for _ in range(3))
for k, f in enumerate((order[:ng // 2], order[ng // 2:])):
    g = O.Games(ds, data, np.sort(f))
    v[g.rows] = torch.load(os.path.join(c, f"val_{k}_deep_mix.pt"), weights_only=False)[0]
    vw[g.rows] = torch.load(os.path.join(c, f"val_{k}_deep_win.pt"), weights_only=False)[0]
    lp[g.rows] = torch.load(os.path.join(c, "lp0.pt"), weights_only=False)[k]
if len(sys.argv) > 2:
    v = np.load(os.path.join(c, sys.argv[2]))
A = O.Games(ds, data, np.arange(ng))
rows = A.rows
game = ds["game"][rows]
r, _ = O.returns(ds, rows, "mix")
td = O.gae(ds, rows, r, v[rows], 0.0)
won = ds["game_won"][game].astype(np.float32) - vw[rows]
a = ds["action"][rows].astype(int)
an = ds["ante"][rows]
p = np.exp(lp[rows])
free = np.diff(ds["mask_indptr"])[rows] > 1
voc = ds["schema"]["vocab"]
fams = [(x, i, 1) for i, x in enumerate(voc["names"][:7])] + [(f["name"], f["start"], f["len"]) for f in voc["families"]]
bins = [(0, .003), (.003, .01), (.01, .03), (.03, .1), (.1, .3), (.3, .9), (.9, 1.01)]


def stat(q):
    e = np.bincount(game[q], weights=won[q], minlength=ng)
    d = np.bincount(game[q], weights=td[q], minlength=ng)
    m = q.sum()
    return 100 * won[q].mean(), e.sum() / np.sqrt((e ** 2).sum()), 100 * td[q].mean(), d.sum() / np.sqrt((d ** 2).sum()), m


print(f"{free.sum()} real choices; share by probability of what was played: " + ", ".join(f"<{b:g}: {100 * (free & (p >= a_) & (p < b)).sum() / free.sum():.2f}%" for a_, b in bins))
print("family, probability bin: n, win - V (z), V(after) - V(before) (z)")
for x, s, l in fams:
    f = free & (a >= s) & (a < s + l)
    if f.sum() < 500:
        continue
    print(x)
    for lo, hi in bins:
        q = f & (p >= lo) & (p < hi)
        if q.sum() >= 60:
            w = stat(q)
            print(f"   {lo:5.3f}-{hi:4.2f}  n {w[4]:7d}   won {w[0]:+6.2f} ({w[1]:+.1f})   critic {w[2]:+6.2f} ({w[3]:+.1f})")
print("\nnamed actions played at a probability under 0.1 (n >= 40), best by the win")
out = []
rare = free & (p < .1)
for i in np.unique(a[rare]):
    for t, an_ in (("1-3", an <= 3), ("4-8", an >= 4)):
        q = rare & (a == i) & an_
        if q.sum() >= 40:
            out.append((*stat(q), voc["names"][i], t))
print(f"{len(out)} of them; |z| > 3: {sum(abs(x[1]) > 3 for x in out)} by the win, {sum(x[3] > 3 for x in out)} positive by the critic")
for x in sorted(out, key=lambda x: -x[1])[:14] + sorted(out, key=lambda x: -x[3])[:14]:
    print(f"   {x[5]:44s} antes {x[6]}  n {x[4]:6d}   won {x[0]:+6.2f} ({x[1]:+.1f})   critic {x[2]:+6.2f} ({x[3]:+.1f})")
