"""Does a critic trained on several times the games know better? python scripts/rl/critic_data.py [variant ...]   (append to off/critic_data.txt)

Trains on half of d4 (the off_test.py fold 0), with `+` also on every game in the buffers of rl-gain and rl-pair2 (it27-31 and the six small steps
after it31: nearly the same policy); scores the other half: explained variance of the win, and `real` = how much of the true effect of single
actions its V(after) - V(before) shows: cov(win - V_ref, dV) / sd(dV), points, with its z over games.
variant: [+]pDROPOUT-embN-hN-epN, e.g. +p0.6-emb128-h64-ep2"""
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
DIM = 8629
obs0 = C.obs


def obs(ds, rows):
    i, o, v = obs0(ds, rows)
    keep = i < DIM
    if bool(keep.all()):
        return i, o, v
    seg = torch.repeat_interleave(torch.arange(len(rows)), torch.diff(torch.cat([o, torch.tensor([len(i)])])))
    n = torch.bincount(seg[keep], minlength=len(rows))
    return i[keep], torch.cumsum(n, 0) - n, v[keep]


C.obs = obs


def buffers(runs=("rl-gain", "rl-pair2")):
    out, n = [], 0
    for q in runs:
        d = f"{T.ROOT}/runs/_rl/ppo/{q}/buffer"
        for k in sorted(os.listdir(d)):
            b = {x: np.load(f"{d}/{k}/{x}.npy", mmap_mode="r") for x in ("obs_indices", "obs_values")}
            b["obs_indptr"] = np.load(f"{d}/{k}/obs_indptr.npy")
            out.append((b, np.load(f"{d}/{k}/rows.npy"), np.load(f"{d}/{k}/y.npy")))
            n += int(open(f"{d}/{k}/games").read())
    return out, n


def main():
    f = open(f"{T.ROOT}/runs/_rl/off/critic_data.txt", "a")

    def say(x):
        print(x, flush=True)
        print(x, file=f, flush=True)

    ds = O.load("d4")
    ng = len(ds["game_won"])
    order = np.random.default_rng(5).permutation(ng)
    gm = ds["game"]
    ok = ds["action"] != R.UNEXPRESSIBLE
    isev = np.zeros(ng, bool)
    isev[order[ng // 2:]] = True
    tr, ev = np.nonzero(ok & ~isev[gm])[0], np.nonzero(ok & isev[gm])[0]
    ref = torch.load(f"{T.ROOT}/runs/_rl/off/d4/cache/val_1_deep_win.pt", weights_only=False)[0]
    more, n = buffers()
    g = gm[ev]
    same = np.r_[g[1:] == g[:-1], False]
    won = ds["game_won"][g].astype(np.float32)
    a = ds["action"][ev].astype(int)
    F = {q["name"]: (q["start"], q["len"]) for q in ds["schema"]["vocab"]["families"]}
    GR = {"swap": ["replace_joker"], "buy/sell": ["buy_joker", "sell_joker"], "pick joker": ["pick_pack_joker"], "voucher": ["buy_voucher"], "items": ["buy_consumable", "use_consumable", "sell_consumable", "pick_pack_consumable"], "pack": ["buy_pack"], "card": ["pick_pack_card"]}
    Q = {k: same & np.any([(a >= F[x][0]) & (a < F[x][0] + F[x][1]) for x in v], 0) for k, v in GR.items()}
    Q["reroll"], Q["leave"] = same & (a == 4), same & (a == 5)
    say("real (z): " + " ".join(f"{k:>11s}" for k in Q))
    for v in sys.argv[1:]:
        t0 = time.time()
        kw = dict(p=0.6, emb=128, h=64)
        ep = 2
        for q in v.lstrip("+").split("-"):
            if q.startswith("ep"):
                ep = int(q[2:])
            elif q.startswith("emb"):
                kw["emb"] = int(q[3:])
            elif q[0] == "h":
                kw["h"] = int(q[1:])
            elif q[0] == "p":
                kw["p"] = float(q[1:])
        parts = [(ds, tr, TB.targets(ds, tr))] + (more if v[0] == "+" else [])
        V = C.predict(C.fit(parts, DIM, ep=ep, **kw), ds, ev)[:, 0]
        np.save(f"{T.ROOT}/runs/_rl/off/d4/cache/cd_{v}.npy", V)
        dv = np.where(same, np.append(V[1:], 0) - V, 0)
        s = []
        for q in Q.values():
            x, z = dv[q] - dv[q].mean(), (won - ref)[q]
            e = np.bincount(g[q], weights=x * (z - z.mean()), minlength=ng)
            s.append(f"{100 * e.sum() / q.sum() / x.std():+.1f} ({e.sum() / np.sqrt((e ** 2).sum()):+.1f})")
        w = won - won.mean()
        x = V - V.mean()
        say(f"{v:26s} games {ng // 2 + (n if v[0] == '+' else 0):6d}  EV {T.explained_variance(V, won):.4f}  slope {(w * x).sum() / (x * x).sum():.2f} | " + " ".join(f"{q:>11s}" for q in s) + f" | {time.time() - t0:.0f}s")


if __name__ == "__main__":
    main()
