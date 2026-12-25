"""Which critic knows best what an action changes? python scripts/rl/critic_test.py OUT.txt [variant ...]

PPO learns from V(after) - V(before) of single actions. Two critics trained on different games agree on that only at a correlation of
0.2-0.3 (2026-12-25), so most of it is the critic's noise. Here variants are trained on chunks 1-4 of off/d4, scored on the games of
chunk 0: agree = the correlation of their dV with that of a reference trained on other games (rl-gain's buffer; its own noise is the same
for all, so a variant with r times the reliability has sqrt(r) times the agreement); real = cov(win - V_ref, dV) / sd(dV) in points of
wins: the size of the true effects its dV shows; EV of the win."""
import os
import sys
import time

import numpy as np
import torch

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import critic as C  # noqa: E402
import off_test as O  # noqa: E402
import read_rlb as R  # noqa: E402
import train_big as TB  # noqa: E402
import train_rl as T  # noqa: E402

T.PROGRESS = "position"
torch.set_num_threads(4)
DIM, AG = 8629, (7006, 8629)
obs0 = C.obs


def obs(ds, rows):  # the RL_GAIN=1 part of the observation; without the action gains under DROP
    i, o, v = obs0(ds, rows)
    keep = i < DIM
    if DROP:
        keep &= i < AG[0]
    seg = torch.repeat_interleave(torch.arange(len(rows)), torch.diff(torch.cat([o, torch.tensor([len(i)])])))
    n = torch.bincount(seg[keep], minlength=len(rows))
    return i[keep], torch.cumsum(n, 0) - n, v[keep]


C.obs = obs
DROP = False
out = open(sys.argv[1], "a")


def say(x):
    print(x, flush=True)
    print(x, file=out, flush=True)


ds = O.load("d4")
ok = ds["action"] != R.UNEXPRESSIBLE
gm = ds["game"]
Y = np.zeros((len(gm), 2), np.float32)
allr = np.nonzero(ok)[0]
Y[allr] = TB.targets(ds, allr)
ev = np.nonzero(ok & (gm < 3200))[0]
tr = np.nonzero(ok & (gm >= 3200))[0]
B = "/home/user/balatro/runs/_rl/ppo/rl-gain/buffer"
buf = []
for k in sorted(int(x) for x in os.listdir(B)):
    q = {x: np.load(f"{B}/{k}/{x}.npy", mmap_mode="r") for x in ("obs_indices", "obs_values")}
    q["obs_indptr"] = np.load(f"{B}/{k}/obs_indptr.npy")
    buf.append((q, np.load(f"{B}/{k}/rows.npy"), np.load(f"{B}/{k}/y.npy")))
rp = "/home/user/balatro/runs/_rl/off/d4/cache/ref_ct.npy"
if not os.path.exists(rp):
    np.save(rp, np.mean([C.predict(C.fit(buf, DIM, ep=2, seed=100 + s), ds, ev) for s in range(2)], 0))
Vr = np.load(rp)
g = gm[ev]
same = np.r_[g[1:] == g[:-1], False]
d = lambda v: np.where(same, np.append(v[1:], 0) - v, 0)
won = ds["game_won"][g].astype(np.float32)
a = ds["action"][ev].astype(int)
F = {f["name"]: (f["start"], f["len"]) for f in ds["schema"]["vocab"]["families"]}
GR = {"swap": ["replace_joker"], "buy/sell joker": ["buy_joker", "sell_joker"], "pick joker": ["pick_pack_joker"], "voucher": ["buy_voucher"], "items": ["buy_consumable", "use_consumable", "sell_consumable", "pick_pack_consumable"], "pack": ["buy_pack"], "card": ["pick_pack_card", "buy_card"]}
Q = {k: same & np.any([(a >= F[f][0]) & (a < F[f][0] + F[f][1]) for f in v], 0) for k, v in GR.items()}
Q["reroll"] = same & (a == 4)


def score(name, V, t0):
    s = []
    for k, q in Q.items():
        x, y = d(V[:, 0])[q], d(Vr[:, 0])[q]
        z = (won - Vr[:, 0])[q]
        s.append(f"{np.corrcoef(x, y)[0, 1]:.2f}/{100 * np.cov(z, x)[0, 1] / x.std():+.1f}")
    say(f"{name:26s} EV {T.explained_variance(V[:, 0], won):.3f} | " + " ".join(f"{x:>10s}" for x in s) + f" | {time.time() - t0:.0f}s")


def lam_targets(lam, V):
    """lambda-returns of the training rows with values V (row-aligned with tr), for [win, progress to come]."""
    gg = gm[tr]
    last = np.r_[gg[1:] != gg[:-1], True]
    rm, _ = O.returns(ds, tr, "mix")
    rw, _ = O.returns(ds, tr, "win")
    r = np.stack([rw, rm - rw], 1)
    y = np.zeros_like(r)
    nx = np.zeros(2)
    for t in range(len(tr) - 1, -1, -1):
        nx = r[t] if last[t] else r[t] + (1 - lam) * V[t + 1] + lam * nx
        y[t] = nx
    return y.astype(np.float32)


def fit(rows, y, seed=0, **kw):
    return C.fit([(ds, rows, y)], DIM, seed=seed, **kw)


say("agreement with the reference / true effect seen (points): " + " ".join(f"{k:>10s}" for k in Q))
V1 = None
for v in sys.argv[2:] or ["n3200", "n12800", "ens4", "drop", "td.95", "td.8", "td.95-ens4"]:
    t0 = time.time()
    rows, y = tr, Y[tr]
    if v.startswith("n"):
        rows = tr[gm[tr] < 3200 + int(v[1:])]
        score(v, C.predict(fit(rows, Y[rows]), ds, ev), t0)
        continue
    if v == "drop":
        DROP = True
        score(v, C.predict(fit(tr, y), ds, ev), t0)
        DROP = False
        continue
    if v.startswith("iter"):  # iter.9x4: pair, refitted again and again to targets from its own last fit, as a training run does
        lam, k_ = v[4:].split("x")
        Vt = np.load("/home/user/balatro/runs/_rl/off/d4/cache/v1_ct.npy")
        par = gm[tr] % 2
        for i in range(int(k_)):
            y = lam_targets(float(lam), Vt)
            ms = [fit(tr[par == k], y[par == k], seed=10 * i + k) for k in (0, 1)]
            P = (C.predict(ms[0], ds, ev) + C.predict(ms[1], ds, ev)) / 2
            w = won - won.mean()
            x = P[:, 0] - P[:, 0].mean()
            score(f"{v} fit {i + 1} sd {P[:, 0].std():.3f} slope {(w * x).sum() / (x * x).sum():.2f}", P, t0)
            Vt = np.zeros_like(Vt)
            for k in (0, 1):
                Vt[par == k] = C.predict(ms[1 - k], ds, tr[par == k])
        continue
    if v.startswith("pair"):  # train_big.py's: one critic per half of the games, each half's targets from the other's critic
        y = lam_targets(float(v[4:]), np.load("/home/user/balatro/runs/_rl/off/d4/cache/v1_ct.npy"))
        P = [C.predict(fit(tr[gm[tr] % 2 == k], y[gm[tr] % 2 == k], seed=k), ds, ev) for k in (0, 1)]
        score(v, (P[0] + P[1]) / 2, t0)
        continue
    if v.startswith("td"):
        lam = float(v[2:].split("-")[0])
        vp = "/home/user/balatro/runs/_rl/off/d4/cache/v1_ct.npy"
        if not os.path.exists(vp):
            V1 = np.zeros((len(tr), 2), np.float32)
            for k in (0, 1):
                q = gm[tr] % 2 == k
                V1[q] = C.predict(fit(tr[~q], Y[tr][~q], seed=50 + k), ds, tr[q])
            np.save(vp, V1)
        y = lam_targets(lam, np.load(vp))
    kw = {}
    for q in v.split("-")[1:]:
        if q[0] == "e" and q[1:].isdigit():
            kw["ep"] = int(q[1:])
        if q.startswith("emb"):
            kw["emb"] = int(q[3:])
        if q[0] == "p" and q[1:].replace(".", "").isdigit():
            kw["p"] = float(q[1:])
    n = 4 if "ens4" in v else 1
    P = 0
    for s in range(n):
        P = P + C.predict(fit(tr, y, seed=s, **kw), ds, ev) / n
        if s in (0, n - 1):
            score(v + (f" ({s + 1})" if n > 1 else ""), P * n / (s + 1) if s < n - 1 else P, t0)
