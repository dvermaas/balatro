"""mc_dir.py's sets against each other: python scripts/rl/mc_cross.py e1,e2,e3,e4 CKPT 0.95 [0.6 ...]

The step (scaled to a KL of 0.001 a decision) made from all sets but one, scored by the one left out, in turn: five times dir_test.py's games, in two
minutes, because score = step . gradient. The score uses the set's own advantages at that lambda (0.95: nearly who won). Also pairs of sets
whose advantages come from the same critic (e1-e3, e2-e4) and from different ones: a gap would be the critic's bias.
sharp: the step that only makes the policy surer (its logits scaled up). It wins more SAMPLED games and changes nothing about the top choice, which is
what the bot plays: rho = how much of a step is that (in the KL's metric), rest = the score of what is left of it, again at a KL of 0.001."""
import os
import sys

import numpy as np
import torch
import torch.nn.functional as F

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import mc_dir as M  # noqa: E402
import nets as N  # noqa: E402
import off_test as O  # noqa: E402
import train_bc as B  # noqa: E402

sets, ck, lams = sys.argv[1].split(","), sys.argv[2], [q for q in sys.argv[3:] if "=" not in q]
by = next((q[3:] for q in sys.argv[3:] if q.startswith("by=")), None)  # score every step by the advantages of this lambda (or win) instead
outs = [q[4:].split(":") for q in sys.argv[3:] if q.startswith("out=")]  # out=NAME:lambda:part:KL -> runs/_rl/ppo/NAME.pt and .brlw, from all sets
ds = O.load(sets[0])
data = B.Data(ds)
rows = O.Games(ds, data, np.arange(len(ds["game_won"]))).rows
idx = np.nonzero(np.diff(ds["mask_indptr"])[rows] > 1)[0]
test = np.sort(np.random.default_rng(3).choice(idx, 60000, replace=False))
bs = [data.batch(rows[test[i:i + 8192]]) for i in range(0, len(test), 8192)]
m = N.net_from_state(torch.load(ck, map_location="cpu", weights_only=False)["actor"])
P = dict(m.named_parameters())


def lp():
    with torch.no_grad():
        return torch.cat([F.log_softmax(m(b[0], b[1], b[2], b[3])[0].masked_fill(~b[3], -1e9), 1) for b in bs])


base = lp()


def scaled(d):
    """d at the size whose KL is 0.001."""
    s = 1e-4 / max(float(x.abs().max()) for x in d.values())
    for _ in range(14):
        with torch.no_grad():
            for k, x in d.items():
                P[k] += s * x
            kl = float((base.exp() * (base - lp())).sum(1).mean())
            for k, x in d.items():
                P[k] -= s * x
        if abs(kl / 1e-3 - 1) < 0.05:
            break
        s *= min(10, max(0.1, np.sqrt(1e-3 / max(kl, 1e-9))))
    return {k: s * x for k, x in d.items()}


def step(xs, part):
    d = {}
    for k in xs[0]["g"]:
        g, sq = sum(x["g"][k] for x in xs), sum(x["sq"][k] for x in xs)
        x = g / torch.sqrt(sq + 1e-12)
        x[sq == 0] = 0
        if k == "flat.emb.weight":
            keep = torch.zeros(x.shape[0], 1)
            if part != "headsp":
                keep[:7000] = 1
            if part != "inputs":
                keep[7000:7006] = 1
            x = x * keep
        elif part == "inputs":
            continue
        elif k.startswith("GU."):
            x = x * 25
        d[k] = x
    return scaled(d)


def score(d, x):  # to first order, points a game; its error from the gradient's batch noise
    g = sum(float((d[k] * x["g"][k]).sum()) for k in d)
    return 100 * g / x["games"]


def dlog(d):
    """The step's change of every log-probability on the test decisions."""
    with torch.no_grad():
        for k, x in d.items():
            P[k] += x
        a = lp()
        for k, x in d.items():
            P[k] -= 2 * x
        b = lp()
        for k, x in d.items():
            P[k] += x
    ok = base > -1e8
    return torch.where(ok, (a - b) / 2, 0.0)


def inner(a, b):
    p = base.exp()
    return float(((p * a * b).sum(1) - (p * a).sum(1) * (p * b).sum(1)).mean())


sharp = scaled({k: P[k].detach().clone() for k in ("flat.pi.weight", "flat.pi.bias", "score.4.weight", "score.4.bias", "fam_bias", "GU.weight", "GU.bias")})
Ls = dlog(sharp)
for lam in lams:
    X = {s: torch.load(M.cache(s, f"mcg_{lam}.pt"), weights_only=False) for s in sets}
    Y = {s: torch.load(M.cache(s, f"mcg_{by}.pt"), weights_only=False) for s in sets} if by else X
    for part in ("headsp", "inputs", "all"):
        left = [score(step([X[q] for q in sets if q != s], part), Y[s]) for s in sets]
        sh = [score(sharp, Y[s]) for s in sets]
        rest, rhos = [], []
        for s, l_ in zip(sets, left):
            Ld = dlog(step([X[q] for q in sets if q != s], part))
            rho = inner(Ld, Ls) / np.sqrt(inner(Ld, Ld) * inner(Ls, Ls))
            rhos.append(rho)
            rest.append((l_ - rho * score(sharp, Y[s])) / np.sqrt(1 - rho * rho))
        print(f"lambda {lam} {part:7s} sharp alone {np.mean(sh):+.2f} ({' '.join(f'{x:+.2f}' for x in sh)})   rho {np.mean(rhos):+.2f}   rest {np.mean(rest):+.2f} ({' '.join(f'{x:+.2f}' for x in rest)})", flush=True)
        one = {s: step([X[s]], part) for s in sets}
        pair = {(a, b): score(one[a], Y[b]) for a in sets for b in sets if a != b}
        same = [v for (a, b), v in pair.items() if (sets.index(a) - sets.index(b)) % 2 == 0]
        diff = [v for (a, b), v in pair.items() if (sets.index(a) - sets.index(b)) % 2 == 1]
        print(f"lambda {lam} {part:7s} scored by {by or lam}: made from three sets, scored on the fourth: {np.mean(left):+.2f} ({' '.join(f'{x:+.2f}' for x in left)})"
              f"   from one set: same critic {np.mean(same):+.2f}, other critic {np.mean(diff):+.2f}", flush=True)
for nm, lam, part, kl in outs:
    d = step([torch.load(M.cache(s, f"mcg_{lam}.pt"), weights_only=False) for s in sets], part)
    f = float(np.sqrt(float(kl) / 1e-3))
    src = torch.load(ck, map_location="cpu", weights_only=False)
    with torch.no_grad():
        for k, x in d.items():
            P[k] += f * x
        print(nm, "KL", round(float((base.exp() * (base - lp())).sum(1).mean()), 5))
        p = f"{M.T.ROOT}/runs/_rl/ppo/{nm}"
        torch.save({**src, "actor": m.state_dict(), "from": f"{ck} {lam} {part} KL {kl} on {sets}"}, p + ".pt")
        N.export_weights(m, p + ".brlw", src["schema_hash"], m.flat.emb.weight.shape[0], m.flat.pi.weight.shape[0])
        for k, x in d.items():
            P[k] -= f * x
