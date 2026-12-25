"""Where does the policy of an off_gen.py set make systematic mistakes? Score tests, no training.

  python scripts/rl/score_test.py DIR CKPT

For a feature f(state, action): g = mean over games of sum_t A_t (f(s_t, a_t) - E_pi f(s_t, .)), the slope of the mean result when
the policy leans toward f; z = g / its SE over games; F = the Fisher information, so a step g / F would win about g^2 / 2F.
A policy at its optimum has g = 0 for every feature. Two advantages: GAE(0.2) of the critic (what PPO learns from: biased
where the critic is) and win - V (unbiased, noisier): a feature that only the second one flags is a blind spot of the critic."""
import os
import sys

import numpy as np
import torch

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import nets as N  # noqa: E402
import off_test as O  # noqa: E402
import train_bc as B  # noqa: E402
import train_rl as T  # noqa: E402

name, ck = sys.argv[1:3]
like = next((a[7:] for a in sys.argv if a.startswith("--like=")), None)  # DIR replays the first games of this set: use its critic
torch.set_num_threads(int(os.environ.get("OMP_NUM_THREADS", 4)))
ds = O.load(name)
data, sc, ng = B.Data(ds), ds["schema"], len(ds["game_won"])
c = os.path.join(T.ROOT, "runs/_rl/off", name, "cache")
order = np.random.default_rng(5).permutation(ng)
v = {k: np.zeros(len(ds["action"]), np.float32) for k in ("mix", "win")}
if like:
    big = O.load(like)
    n = len(ds["action"])
    assert np.array_equal(ds["action"], big["action"][:n]) and np.array_equal(ds["money"], big["money"][:n]), "not the same games"
    c2 = os.path.join(T.ROOT, "runs/_rl/off", like, "cache")
    o2 = np.random.default_rng(5).permutation(len(big["game_won"]))
    for k, f in enumerate((o2[:len(o2) // 2], o2[len(o2) // 2:])):
        g = O.Games(big, B.Data(big), np.sort(f))
        for w in v:
            x = np.zeros(len(big["action"]), np.float32)
            x[g.rows] = torch.load(os.path.join(c2, f"val_{k}_deep_{w}.pt"), weights_only=False)[0]
            v[w] += x[:n]
for k, f in enumerate((order[:ng // 2], order[ng // 2:]) if not like else ()):
    g = O.Games(ds, data, np.sort(f))
    for w in v:
        v[w][g.rows] = torch.load(os.path.join(c, f"val_{k}_deep_{w}.pt"), weights_only=False)[0]
G = O.Games(ds, data, np.arange(ng))
rows = G.rows
adv = {"gae0.2": O.gae(ds, rows, O.returns(ds, rows, "mix")[0], v["mix"][rows], 0.2), "win-V": O.returns(ds, rows, "win")[1] - v["win"][rows]}
names = sc["vocab"]["names"]
nA = len(names)
fams = [(n, i, 1) for i, n in enumerate(names[:7])] + [(f["name"], f["start"], f["len"]) for f in sc["vocab"]["families"]]
fam_of = np.zeros(nA, int)
for k, (_, s, n) in enumerate(fams):
    fam_of[s:s + n] = k
nF = len(fams)
blk = {b["name"]: b for b in sc["blocks"]}
jcol = lambda b, col: (blk[b]["offset"] + blk[b]["cols"].index(col), len(blk[b]["cols"]))
sd = torch.load(ck, map_location="cpu", weights_only=False)["actor"]
m = N.net_from_state(sd)
m.eval()

# per game sums of A x score, per action id and per (family, state bucket)
money, ante, bi = ds["money"][rows], ds["ante"][rows], ds["blind_index"][rows]
sidx = blk["scalars"]["rows"]
want = {k: sidx.index(k) for k in ("jokers_held_div5", "joker_free_div5", "ph_shop", "shop_rerolls_div5", "reroll_cost_div5")}
BK = {"money": (["<5", "5-9", "10-14", "15-19", "20-24", "25-34", "35-59", "60+"], lambda st: np.searchsorted([5, 10, 15, 20, 25, 35, 60], st["money"], side="right")),
      "ante": ([str(i) for i in range(1, 9)], lambda st: np.clip(st["ante"], 1, 8) - 1),
      "blind": (["small", "big", "boss"], lambda st: np.clip(st["bi"], 0, 2)),
      "jokers": ([str(i) for i in range(7)], lambda st: np.clip(np.rint(st["jokers_held_div5"] * 5), 0, 6).astype(int)),
      "free": (["0", "1", "2", "3+"], lambda st: np.clip(np.rint(st["joker_free_div5"] * 5), 0, 3).astype(int)),
      "rerolls": (["0", "1", "2", "3-4", "5+"], lambda st: np.searchsorted([1, 2, 3, 5], np.rint(st["shop_rerolls_div5"] * 5), side="right"))}
GB = [b for b in ("action_gain", "action_gain_boss", *[q for q in blk if q.startswith("x_")]) if b in blk]  # blocks with one entry per action
GL = [f"{b} | {f[0]} | antes {t}" for b in GB for t in ("1-3", "4-6", "7-8") for f in fams]
if "--gains" in sys.argv:
    BK = {}
CF = ["d_interest", "cost/10", "below $0-4 after", "breaks a $5 step", "d_interest x antes 1-3", "d_interest x antes 6-8"]
acc = {a: {"id": np.zeros((ng, nA), np.float32), **{k: np.zeros((ng, nF * len(b[0])), np.float32) for k, b in BK.items()}, "cost": np.zeros((ng, len(CF)), np.float32), "gain": np.zeros((ng, len(GL)), np.float32)} for a in adv}
fis = {"id": np.zeros(nA), **{k: np.zeros(nF * len(b[0])) for k, b in BK.items()}, "cost": np.zeros(len(CF)), "gain": np.zeros(len(GL))}
cnt = {"id": np.zeros(nA), **{k: np.zeros(nF * len(b[0])) for k, b in BK.items()}}
FM = torch.zeros(nA, nF)
FM[torch.arange(nA), torch.from_numpy(fam_of)] = 1
slot_j = blk["shop_slot_jokers"]
with torch.no_grad():
    for i in range(0, len(rows), 4096):
        k = rows[i:i + 4096]
        b = data.batch(k)
        lg, _ = G.logits(m, k, b)
        p = torch.softmax(lg, 1).numpy()
        n = len(k)
        dense = lambda off, w: _dense(b, off, w, n)

        def _dense(b, off, w, n):
            seg = torch.repeat_interleave(torch.arange(n), torch.diff(torch.cat([b[1], torch.tensor([len(b[0])])])))
            q = (b[0] >= off) & (b[0] < off + w)
            out = np.zeros((n, w), np.float32)
            out[seg[q].numpy(), (b[0][q] - off).numpy()] = b[2][q].numpy()
            return out
        a = ds["action"][k].astype(int)
        gm = ds["game"][k]
        S = dense(0, len(sidx))
        st = {q: S[:, j] for q, j in want.items()}
        st.update(money=money[i:i + 4096], ante=ante[i:i + 4096], bi=bi[i:i + 4096])
        one = np.zeros_like(p)
        one[np.arange(n), a] = 1
        d = one - p
        fd, fp, fo = d @ FM.numpy(), p @ FM.numpy(), one @ FM.numpy()
        # the cost of every action (0 where unknown)
        cost = np.zeros_like(p)
        un = lambda x: np.expm1(np.abs(x)) * np.sign(x)
        for f, bn in (("buy_joker", "shop_jokers"), ("buy_consumable", "shop_consumables"), ("buy_pack", "shop_packs")):
            o, w = blk[bn]["offset"], len(blk[bn]["rows"]) * len(blk[bn]["cols"])
            s0, ln = next((s, l) for q, s, l in fams if q == f)
            cost[:, s0:s0 + ln] = un(dense(o, w).reshape(n, -1, len(blk[bn]["cols"]))[:, :, blk[bn]["cols"].index("cost_slog")])
        s0, ln = next((s, l) for q, s, l in fams if q == "buy_voucher")
        cost[:, s0:s0 + ln] = 10
        rr = [j for j, q in enumerate(names[:7]) if "reroll" in q and "boss" not in q]
        for j in rr:
            cost[:, j] = np.rint(st["reroll_cost_div5"] * 5)
        hs = un(dense(blk["held_jokers"]["offset"], 150 * 13).reshape(n, 150, 13)[:, :, 9])
        s0, ln = next((s, l) for q, s, l in fams if q == "sell_joker")
        cost[:, s0:s0 + ln] = -hs
        mo = st["money"][:, None].astype(np.float32)
        it = lambda x: np.floor(np.clip(x, 0, 25) / 5)
        di = it(mo - cost) - it(mo)
        an = st["ante"][:, None]
        feats = [di, cost / 10, ((mo - cost < 5) & (cost > 0)).astype(np.float32), ((di < 0)).astype(np.float32), di * (an <= 3), di * (an >= 6)]
        for q, x in enumerate(feats):
            e = (p * x).sum(1)
            sco = x[np.arange(n), a] - e
            fis["cost"][q] += ((p * x * x).sum(1) - e * e).sum()
            for w in adv:
                np.add.at(acc[w]["cost"][:, q], gm, sco * adv[w][i:i + 4096])
        third = np.searchsorted([4, 7], st["ante"], side="right")
        for q, bn in enumerate(GB):
            x = dense(blk[bn]["offset"], nA)
            e, e2, f1 = (p * x) @ FM.numpy(), (p * x * x) @ FM.numpy(), (one * x) @ FM.numpy()
            for j in range(nF):
                if e2[:, j].any():
                    u = (q * 3 + third) * nF + j
                    np.add.at(fis["gain"], u, e2[:, j] - e[:, j] ** 2)
                    for w in adv:
                        np.add.at(acc[w]["gain"], (gm, u), (f1[:, j] - e[:, j]) * adv[w][i:i + 4096])
        fis["id"] += (p * (1 - p)).sum(0)
        cnt["id"] += one.sum(0)
        gs = np.flatnonzero(np.r_[True, gm[1:] != gm[:-1]])
        for w in adv:
            acc[w]["id"][gm[gs]] += np.add.reduceat(d * adv[w][i:i + 4096][:, None], gs, axis=0)
        for q, (lab, fn) in BK.items():
            u = fn(st)
            for j in range(nF):
                np.add.at(fis[q], u * nF + j, fp[:, j] * (1 - fp[:, j]))
                np.add.at(cnt[q], u * nF + j, fo[:, j])
                for w in adv:
                    np.add.at(acc[w][q], (gm, u * nF + j), fd[:, j] * adv[w][i:i + 4096])
        if i // 4096 % 100 == 0:
            print(i, flush=True, file=sys.stderr)


def table(title, key, labels, top):
    out = []
    for w in adv:
        x = acc[w][key]
        g, se = x.mean(0), x.std(0) / ng ** 0.5 + 1e-12
        out.append((g, g / se, 100 * g * g / (2 * fis[key] / ng + 1e-9)))
    s = np.maximum(np.abs(out[0][1]), np.abs(out[1][1]))
    ok = fis[key] > (5 if key == "gain" else 300)
    s[~ok] = 0
    print(f"\n{title}: {ok.sum()} features tested; |z|>3: gae {np.sum(np.abs(out[0][1][ok]) > 3)}, win {np.sum(np.abs(out[1][1][ok]) > 3)}"
          f"; spread of z: gae {out[0][1][ok].std():.2f}, win {out[1][1][ok].std():.2f}")
    print(f"{'feature':46s} {'chosen':>8s} {'z gae':>6s} {'z win':>6s} {'step gae':>8s} {'step win':>8s} {'pts gae':>7s} {'pts win':>7s}")
    for j in np.argsort(-s)[:top]:
        if s[j] > 0:
            f = fis[key][j] / ng
            print(f"{labels[j][:46]:46s} {int(cnt[key][j]) if key in cnt else 0:8d} {out[0][1][j]:+6.1f} {out[1][1][j]:+6.1f} {out[0][0][j] / f:+8.2f} {out[1][0][j] / f:+8.2f} {out[0][2][j]:7.3f} {out[1][2][j]:7.3f}")


print(f"{ng} games, won {ds['game_won'].mean():.4f}")
table("scoring numbers of an action", "gain", GL, 30)
for w in adv:
    for q, bn in enumerate(GB):
        k = slice(q * 3 * nF, (q + 1) * 3 * nF)
        g, f = acc[w]["gain"][:, k].mean(0), fis["gain"][k] / ng
        se = acc[w]["gain"][:, k].std(0) / ng ** 0.5
        ok = f > 5 / ng
        print(f"{bn} ({w}): best small steps together worth {100 * np.sum((g[ok] ** 2 - se[ok] ** 2) / (2 * f[ok])):+.3f} points (noise removed), at KL {np.sum(g[ok] ** 2 / (2 * f[ok]) ):.4f} a game")
table("money features of an action", "cost", CF, 9)
for q, (lab, _) in BK.items():
    table(f"action type by {q}", q, [f"{f[0]} | {q} {x}" for x in lab for f in fams], 14)
table("single actions", "id", names, 40)
