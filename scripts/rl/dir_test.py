"""Do the critic's directions win games? python scripts/rl/dir_test.py DIR CKPT SPEC... [disp=NAME:FROM.pt:TO.pt ...]

SPEC = critic:lambda:part, critic deep (off_test.py's cache), pair (train_big.py --td's kind) or big (critic_data.py: with the buffers' games), part headsp (what the runs train) or
inputs (the 7,000 old rows of the embedding). The direction is the Adam-like step (the gain section x 25) of the policy gradient with
those advantages, from one half of the games, scaled to a KL of 0.001 a decision, and it is scored on the other half, to first order:
  critic = by the critic's own advantages (what PPO believes)
  won    = by win - V: unbiased whatever V is, so this is what really happens to the win rate (points, +- its error)
grad_test.py's folds share the critic, so they agree on its mistakes too; this does not. disp: the way a run really moved. file=NAME:SUM.pt:part:
a direction from mc_dir.py's other sets (part all: headsp and inputs), scored on all of DIR.
The per-decision scores go to DIR/cache/dir_*.npy."""
import os
import sys
import time

import numpy as np
import torch
import torch.nn.functional as F

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import grad_test as G_  # noqa: E402
import nets as N  # noqa: E402
import off_test as O  # noqa: E402
import train_bc as B  # noqa: E402
import train_rl as T  # noqa: E402

BS = 4096


def main():
    name, ck = sys.argv[1:3]
    specs = [q.split(":") for q in sys.argv[3:] if not q.startswith(("disp=", "file="))]
    files = [q[5:].split(":") for q in sys.argv[3:] if q.startswith("file=")]
    disp = [q[5:].split(":") for q in sys.argv[3:] if q.startswith("disp=")]
    t0 = time.time()
    ds = O.load(name)
    data = B.Data(ds)
    ng = len(ds["game_won"])
    c = os.path.join(T.ROOT, "runs/_rl/off", name, "cache")
    order = np.random.default_rng(5).permutation(ng)
    halves = [np.sort(order[:ng // 2]), np.sort(order[ng // 2:])]
    folds = [O.Games(ds, data, q) for q in halves]
    n = len(ds["action"])
    v, vw = np.zeros(n, np.float32), np.zeros(n, np.float32)
    for k, g in enumerate(folds):
        v[g.rows] = torch.load(os.path.join(c, f"val_{k}_deep_mix.pt"), weights_only=False)[0]
        vw[g.rows] = torch.load(os.path.join(c, f"val_{k}_deep_win.pt"), weights_only=False)[0]
    V = {"deep": v}
    if any(s[0] == "pair" for s in specs):
        p = os.path.join(c, "pair_mix.npy")
        if not os.path.exists(p):
            np.save(p, G_.pair_values(ds, folds, ds["obs_dim"]))
        V["pair"] = np.load(p)
    if any(s[0] == "big" for s in specs):  # each half judged by a critic of the other half and every game in the runs' buffers
        p = os.path.join(c, "big_mix.npy")
        if not os.path.exists(p):
            import critic as C
            import critic_data as CD  # (it cuts the observations to rl-gain's inputs)
            import train_big as TB
            more, _ = CD.buffers()
            x = np.zeros(n, np.float32)
            for k in (0, 1):
                m_ = C.fit([(ds, folds[k].rows, TB.targets(ds, folds[k].rows))] + more, CD.DIM, ep=2, seed=k)
                x[folds[1 - k].rows] = C.predict(m_, ds, folds[1 - k].rows).sum(1)
            np.save(p, x)
        V["big"] = np.load(p)
    A = O.Games(ds, data, np.arange(ng))
    rows = A.rows
    game = ds["game"][rows]
    half = np.isin(game, halves[1]).astype(int)
    r, _ = O.returns(ds, rows, "mix")
    idx = np.nonzero(np.diff(ds["mask_indptr"])[rows] > 1)[0]
    adv = {}
    for cr, lam, _ in specs + [["deep", "0.2", ""]]:
        if (cr, lam) not in adv:
            a = O.gae(ds, rows, r, V[cr][rows], float(lam))
            adv[cr, lam] = (a - a[idx].mean()).astype(np.float32)
    won = ds["game_won"][game].astype(np.float32) - vw[rows]
    m = N.net_from_state(torch.load(ck, map_location="cpu", weights_only=False)["actor"])
    ps = [(k, p) for k, p in m.named_parameters() if not k.startswith("flat.v.")]
    P = [p for _, p in ps]
    want = sorted({(s[0], s[1]) for s in specs})
    g = {k: [[torch.zeros_like(p) for p in P] for _ in (0, 1)] for k in want}
    sq = {k: [[torch.zeros_like(p) for p in P] for _ in (0, 1)] for k in want}
    for h in (0, 1):
        q = np.random.default_rng(h).permutation(idx[half[idx] == h])
        for i in range(0, len(q) if want else 0, BS):
            k_ = q[i:i + BS]
            b = data.batch(rows[k_])
            lp = F.log_softmax(m(b[0], b[1], b[2], b[3])[0].masked_fill(~b[3], -1e9), 1).gather(1, b[4][:, None])[:, 0]
            for j, k in enumerate(want):
                gr = torch.autograd.grad((lp * torch.from_numpy(adv[k][k_])).sum(), P, retain_graph=j + 1 < len(want), allow_unused=True)
                for z, x in enumerate(gr):
                    if x is not None:
                        g[k][h][z] += x
                        sq[k][h][z] += x * x
    print(f"gradients {time.time() - t0:.0f}s", flush=True)
    test = np.sort(np.random.default_rng(3).choice(idx, 60000, replace=False))

    def logp(q, delta, s, full=False):
        out = []
        with torch.no_grad():
            for p, d in zip(P, delta):
                p += s * d
            for i in range(0, len(q), 8192):
                b = data.batch(rows[q[i:i + 8192]])
                l = F.log_softmax(m(b[0], b[1], b[2], b[3])[0].masked_fill(~b[3], -1e9), 1)
                out.append(l if full else l.gather(1, b[4][:, None])[:, 0])
            for p, d in zip(P, delta):
                p -= s * d
        return torch.cat(out)

    zero = [torch.zeros_like(p) for p in P]
    base = logp(test, zero, 0.0, True)

    def scale(delta):
        s = 1e-4 / max(float(x.abs().max()) for x in delta)
        for _ in range(14):
            x = float((base.exp() * (base - logp(test, delta, s, True))).sum(1).mean())
            if abs(x / 1e-3 - 1) < 0.05:
                break
            s *= min(10, max(0.1, np.sqrt(1e-3 / max(x, 1e-9))))
        return s

    def judge(tag, deltas, own):
        """deltas[h] was made from half h (or None: from neither, so it is scored on both)."""
        sc = np.zeros(len(rows), np.float32)
        for h, d in deltas:
            q = idx if h is None else idx[half[idx] != h]
            s = scale(d)
            e = 0.25  # a central difference over a quarter of the step
            sc[q] = ((logp(q, d, s * e) - logp(q, d, -s * e)) / (2 * e)).numpy()
        np.save(os.path.join(c, f"dir_{tag.replace(':', '-')}.npy"), sc)
        res = []
        for a in (own, won):
            x = np.bincount(game, weights=sc * a, minlength=ng) * 100
            res += [x.mean(), x.std() / np.sqrt(ng)]
        print(f"{tag:24s} critic {res[0]:+.2f} +- {res[1]:.2f}   won {res[2]:+.2f} +- {res[3]:.2f}  (z {res[2] / res[3]:+.1f})   {time.time() - t0:.0f}s", flush=True)

    for q in disp:
        nm, a, b = q
        sa, sb = (torch.load(x, map_location="cpu", weights_only=False)["actor"] for x in (a, b))
        d = []
        for (k, p) in ps:
            x = torch.zeros_like(p)
            if k in sa:
                y = sb[k] - sa[k]
                x[tuple(slice(0, w) for w in y.shape)] = y
            d.append(x)
        judge("disp-" + nm, [(None, d)], adv["deep", "0.2"])

    def direction(gs, sqs, part):
        d = []
        for (k, p), g_, s_ in zip(ps, gs, sqs):
            x = g_ / torch.sqrt(s_ + 1e-12)
            x[s_ == 0] = 0
            if k == "flat.emb.weight":
                keep = torch.zeros(p.shape[0], 1)
                if part != "headsp":
                    keep[:7000] = 1
                if part != "inputs":
                    keep[7000:7006] = 1
                x = x * keep
            elif part == "inputs" or k.startswith("GU2"):
                x = torch.zeros_like(p)
            elif k.startswith("GU."):
                x = x * 25
            d.append(x)
        return d

    for nm, f, part in files:  # mc_dir.py's sums over other sets
        q = torch.load(f, weights_only=False)
        gs, sqs = ([torch.zeros_like(p) for p in P] for _ in (0, 1))
        for (k, _), a_, b_ in zip(ps, gs, sqs):
            if k in q["g"]:
                at = tuple(slice(0, w) for w in q["g"][k].shape)
                a_[at], b_[at] = q["g"][k], q["sq"][k]
        judge(f"{nm}:{part}", [(None, direction(gs, sqs, part))], adv["deep", "0.2"])
    for cr, lam, part in specs:
        judge(f"{cr}:{lam}:{part}", [(h, direction(g[cr, lam][h], sq[cr, lam][h], part)) for h in (0, 1)], adv[cr, lam])


if __name__ == "__main__":
    main()
