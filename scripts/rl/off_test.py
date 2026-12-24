"""Does a learner's update help on games it has not seen? Offline, on a fixed data set (off_gen.py).

  python scripts/rl/off_test.py DIR CKPT SCALE "name:key=val,key=val" ["name:..." ...]

CKPT's actor with its logits times SCALE is the policy that played DIR. For each setting the policy is updated on one
fold of the games and scored on the other, both ways: gain = mean over held-out games of
sum_t (new prob / old prob - 1) x (return to go - baseline), the first-order change of the mean return (in wins: the
return is the win alone), with its standard error over games. In-sample is the same on the games it learned from.
Critics are cross-fitted inside the training fold (never trained on a game they score, held-out games included).

keys: lam (0.95), lr (3e-4), ep (4), bs (4096), n (training games, 0 = the fold), reward (mix = progress + win, win),
critic (small, full, deep = critic.py on 4 parts, none), clip (0.2), ent (0), seed, train (all; heads = everything but the observation embedding;
item = the joker scorer only), wd (AdamW weight decay toward the old weights, 0).

Per-game gains are kept in DIR/cache/res_NAME.npy; "summary" instead of the settings prints them all, each paired with the
first. Critics' values are cached, so settings can run as parallel processes (OMP_NUM_THREADS=1) once they exist.
"""
import copy
import os
import sys
import time
import types

import numpy as np
import torch

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import critic as C  # noqa: E402
import nets as N  # noqa: E402
import read_rlb as R  # noqa: E402
import train_bc as B  # noqa: E402
import train_rl as T  # noqa: E402

T.PROGRESS = "position"
REC = ("ante", "blind_index", "blinds_passed", "action", "game", "phase", "money")


def load(name):
    d = os.path.join(T.ROOT, "runs/_rl/off", name)
    c = os.path.join(d, "cache")
    chunks = sorted((x[:-5] for x in os.listdir(d) if x.endswith(".done")), key=int)
    meta = os.path.join(c, "meta.pt")
    if not os.path.exists(meta):
        os.makedirs(c, exist_ok=True)
        parts, g0, schema = [], 0, None
        for k in chunks:
            ds = R.load_dir(os.path.join(d, k))
            ds["game"] = ds["game"] + g0
            ds["game_chunk"] = np.full(len(ds["game_won"]), int(k))
            g0 += len(ds["game_won"])
            schema = schema or ds["schema"]
            parts.append({q: ds[q] for q in REC + ("game_won", "game_passed", "game_blinds", "game_chunk", "obs_indices", "obs_values", "mask_ids")}
                         | {"ol": np.diff(ds["obs_indptr"]), "ml": np.diff(ds["mask_indptr"])})
            dims = dict(obs_dim=ds["obs_dim"], n_actions=ds["n_actions"], schema_hash=ds["schema_hash"])
            print("loaded", k, flush=True)
        ty = dict(obs_indices=np.uint16, mask_ids=np.uint16, obs_values=np.float32)
        for q in list(parts[0]):
            a = np.concatenate([p.pop(q) for p in parts])
            if q in ("ol", "ml"):
                q, a = ("obs_indptr" if q == "ol" else "mask_indptr"), np.concatenate([[0], np.cumsum(a)])
            np.save(os.path.join(c, q + ".npy"), a.astype(ty.get(q, a.dtype)))
        torch.save(dict(dims=dims, schema=schema), meta)
    m = torch.load(meta, weights_only=False)
    ds = {f[:-4]: np.load(os.path.join(c, f), mmap_mode="r" if f.startswith(("obs_", "mask_")) else None) for f in os.listdir(c) if f.endswith(".npy")}
    ds["obs_indptr"], ds["mask_indptr"] = np.asarray(ds["obs_indptr"]), np.asarray(ds["mask_indptr"])
    ds.update(m["dims"], schema=m["schema"])
    return ds


class Games:
    """The records of a set of games, the way train_rl.Batch gives them to ppo_update."""

    def __init__(self, ds, data, games):
        self.ds, self.data = ds, data
        keep = np.zeros(len(ds["game_won"]), bool)
        keep[games] = True
        self.rows = np.nonzero(keep[ds["game"]] & (ds["action"] != R.UNEXPRESSIBLE))[0]
        self.n_mask = np.diff(ds["mask_indptr"])
        self.games = games

    logits, forward, targets = T.Batch.logits, T.Batch.forward, T.Batch.targets


def returns(ds, rows, reward):
    """Per record: the reward it gets, and the return to go."""
    g = ds["game"][rows]
    last = np.r_[g[1:] != g[:-1], True]
    won = ds["game_won"][g].astype(np.float32)
    if reward == "win":
        return np.where(last, won, 0).astype(np.float32), won
    pos = np.clip(3 * (ds["ante"][rows] - 1) + ds["blind_index"][rows], 0, 24) / 24.0
    li = np.flatnonzero(last)
    end = np.where(won > 0, 1.0, pos[li][np.searchsorted(li, np.arange(len(rows)))])
    nxt = np.where(last, end, np.append(pos[1:], 0))
    return (nxt - pos + np.where(last, won, 0)).astype(np.float32), (end - pos + won).astype(np.float32)


def gae(ds, rows, r, v, lam):
    g = ds["game"][rows]
    last = np.r_[g[1:] != g[:-1], True]
    vn = np.where(last, 0, np.append(v[1:], 0))
    delta = r + vn - v
    out = np.zeros(len(rows), np.float32)
    a = 0.0
    for t in range(len(rows) - 1, -1, -1):
        a = delta[t] + (0.0 if last[t] else lam * a)
        out[t] = a
    return out


class Full(torch.nn.Module):
    """A critic on the whole observation: sparse embedding, dropout, two layers."""

    def __init__(self, dim, h=64, p=0.3):
        super().__init__()
        self.emb = torch.nn.EmbeddingBag(dim, h, mode="sum", include_last_offset=False)
        torch.nn.init.normal_(self.emb.weight, std=0.02)
        self.net = torch.nn.Sequential(torch.nn.ReLU(), torch.nn.Dropout(p), torch.nn.Linear(h, h), torch.nn.ReLU(), torch.nn.Dropout(p), torch.nn.Linear(h, 1))

    def forward(self, i, o, v):
        return self.net(self.emb(i, o, per_sample_weights=v))[:, 0]


def obs(ds, rows):
    i, _, ex = B.gather(ds["obs_indptr"], ds["obs_indices"], rows)
    v, _, _ = B.gather(ds["obs_indptr"], ds["obs_values"], rows)
    return torch.from_numpy(i.astype(np.int64)), torch.from_numpy(ex.astype(np.int64)), torch.from_numpy(v)


def fit_value(ds, kind, rows, y, Xs, seed=0):
    """A value function of `rows` fitted to y; returns predict(rows)."""
    torch.manual_seed(seed)
    rng = np.random.default_rng(seed)
    y = y.astype(np.float32)
    mu = float(y.mean())
    if kind == "none":
        return lambda q: np.full(len(q), mu, np.float32)
    if kind == "small":
        m = T.Critic(T.critic_cols(ds["schema"]))
        f = lambda q: m(torch.from_numpy(Xs[q].astype(np.float32)))
        ep, bs, lr, wd = 4, 1024, 1e-3, 1e-4
    else:
        m = Full(ds["obs_dim"])
        f = lambda q: m(*obs(ds, q))
        ep, bs, lr, wd = 3, 2048, 1e-3, 1e-3
    opt = torch.optim.AdamW(m.parameters(), lr=lr, weight_decay=wd)
    steps = ep * (len(rows) // bs)
    sched = torch.optim.lr_scheduler.OneCycleLR(opt, max_lr=lr * 2, total_steps=steps + 1)
    for _ in range(ep):
        p = rng.permutation(len(rows))
        for i in range(0, len(p) - bs + 1, bs):
            k = p[i:i + bs]
            loss = torch.mean((f(rows[k]) + mu - torch.from_numpy(y[k])) ** 2)
            opt.zero_grad()
            loss.backward()
            opt.step()
            sched.step()
    m.eval()

    def predict(q):
        with torch.no_grad():
            return np.concatenate([(f(q[i:i + 8192]) + mu).numpy() for i in range(0, len(q), 8192)])
    return predict


def gain(ds, gm, lp0, lp1, base_adv):
    """Mean over games of the sum of (ratio - 1) x advantage, its SE, and the KL."""
    x = (np.minimum(np.exp(lp1 - lp0), 5.0) - 1.0) * base_adv  # a few ratios explode: cut at 5
    g = ds["game"][gm.rows]
    s = np.bincount(g, weights=x, minlength=len(ds["game_won"]))[gm.games]
    return s, float((lp0 - lp1).mean())


class Pull(torch.optim.Adam):
    """Adam plus a pull toward the starting weights (decoupled, like AdamW's decay toward zero)."""

    def __init__(self, ps, lr, wd):
        super().__init__(ps, lr=lr)
        self.k, self.start = lr * wd, [q.detach().clone() for q in ps]
        self.ps = ps

    def step(self, closure=None):
        super().step(closure)
        if self.k:
            with torch.no_grad():
                for q, z in zip(self.ps, self.start):
                    q.lerp_(z, min(1.0, self.k))


def summary(name):
    d = os.path.join(T.ROOT, "runs/_rl/off", name, "cache")
    fs = sorted((f for f in os.listdir(d) if f.startswith("res_")), key=lambda f: os.path.getmtime(os.path.join(d, f)))
    R0 = {f[4:-4]: np.load(os.path.join(d, f)) for f in fs}
    base = next(iter(R0.values()))[2:]
    print(f"{'setting':30s} {'held-out gain':>16s} {'vs first':>16s} {'in-sample':>9s} {'KL':>7s}")
    for k, v in sorted(R0.items(), key=lambda kv: -kv[1][2:].mean()):
        s, n = v[2:], len(v) - 2
        q = s - base
        print(f"{k:30s} {100 * s.mean():+7.2f} +- {100 * s.std() / n ** .5:4.2f}  {100 * q.mean():+7.2f} +- {100 * q.std() / n ** .5:4.2f}  {100 * v[1]:+8.1f} {v[0]:7.4f}")


def main():
    name, ck, scale = sys.argv[1], sys.argv[2], float(sys.argv[3])
    if sys.argv[4] == "summary":
        return summary(name)
    ds = load(name)
    data = B.Data(ds)
    sd = torch.load(ck, map_location="cpu", weights_only=False)["actor"]
    for q in ("flat.pi.weight", "flat.pi.bias", "score.4.weight", "score.4.bias", "fam_bias"):
        sd[q] = sd[q] * scale
    ng = len(ds["game_won"])
    print(f"{ng} games, {len(ds['action'])} records, won {ds['game_won'].mean():.4f}", flush=True)
    torch.set_num_threads(int(os.environ.get("OMP_NUM_THREADS", 4)))
    order = np.random.default_rng(5).permutation(ng)
    folds = [np.sort(order[:ng // 2]), np.sort(order[ng // 2:])]
    gms = [Games(ds, data, f) for f in folds]
    actor0 = N.net_from_state(sd)
    actor0.eval()
    c = os.path.join(T.ROOT, "runs/_rl/off", name, "cache", "lp0.pt")
    if not os.path.exists(c):
        torch.save([g.forward(actor0, g.rows)[0] for g in gms], c)
    lp0 = torch.load(c, weights_only=False)
    xp = os.path.join(os.path.dirname(c), "X_small.bin")
    cols = T.critic_cols(ds["schema"])
    if not os.path.exists(xp):
        import scipy.sparse as sp
        X = np.memmap(xp + ".tmp", np.float16, "w+", shape=(len(ds["action"]), len(cols)))
        S = sp.csr_matrix((np.asarray(ds["obs_values"]), np.asarray(ds["obs_indices"]).astype(np.int32), ds["obs_indptr"]), shape=(len(ds["action"]), ds["obs_dim"]))
        for i in range(0, len(X), 100000):
            X[i:i + 100000] = S[i:i + 100000][:, cols].toarray()
        X.flush()
        os.replace(xp + ".tmp", xp)
        del S
    Xs = np.memmap(xp, np.float16, "r", shape=(len(ds["action"]), len(cols)))
    vals = {}

    def values(fold, critic, reward):
        """Baselines for both folds from critics that saw only fold `fold`: (its own games cross-fitted, the other fold's)."""
        key = (fold, critic, reward)
        vp = os.path.join(os.path.dirname(c), f"val_{fold}_{critic}_{reward}.pt")
        if key not in vals and os.path.exists(vp):
            vals[key] = torch.load(vp, weights_only=False)
        if key not in vals:
            t = time.time()
            a, b = gms[fold], gms[1 - fold]
            if critic == "deep":  # 4 critics, each on 3/4 of the fold
                y = np.stack([returns(ds, a.rows, "win")[1], returns(ds, a.rows, "mix")[1] - returns(ds, a.rows, "win")[1]], 1)
                part = np.zeros(ng, int)
                part[a.games] = np.arange(len(a.games)) % 4
                part = part[ds["game"][a.rows]]
                va, vb = np.zeros((len(a.rows), 2), np.float32), 0
                for q in range(4):
                    m = C.fit([(ds, a.rows[part != q], y[part != q])], ds["obs_dim"], seed=q)
                    va[part == q] = C.predict(m, ds, a.rows[part == q])
                    vb = vb + C.predict(m, ds, b.rows) / 4
                for rw, f in (("win", lambda v: v[:, 0]), ("mix", lambda v: v.sum(1))):
                    vals[(fold, critic, rw)] = (f(va), f(vb))
                    T.atomic_torch(vals[(fold, critic, rw)], vp.replace(f"_{reward}.pt", f"_{rw}.pt"))
                    print(f"   critic deep/{rw} fold {fold}: held-out EV {T.explained_variance(f(vb), returns(ds, b.rows, rw)[1]):.3f}, "
                          f"cross-fitted {T.explained_variance(f(va), returns(ds, a.rows, rw)[1]):.3f}  {time.time() - t:.0f}s", flush=True)
                return vals[key]
            r, ret = returns(ds, a.rows, reward)
            half = np.isin(ds["game"][a.rows], a.games[::2])
            p1 = fit_value(ds, critic, a.rows[half], ret[half], Xs)
            p2 = fit_value(ds, critic, a.rows[~half], ret[~half], Xs)
            va = np.zeros(len(a.rows), np.float32)
            va[~half], va[half] = p1(a.rows[~half]), p2(a.rows[half])
            vb = (p1(b.rows) + p2(b.rows)) / 2
            rb = returns(ds, b.rows, reward)[1]
            ev = [T.explained_variance(vb[m], rb[m]) for m in [ds["ante"][b.rows] <= 2, (ds["ante"][b.rows] > 2) & (ds["ante"][b.rows] <= 5), ds["ante"][b.rows] > 5]]
            print(f"   critic {critic}/{reward} fold {fold}: held-out EV {T.explained_variance(vb, rb):.3f} (antes 1-2, 3-5, 6-8: {ev[0]:.3f} {ev[1]:.3f} {ev[2]:.3f})  {time.time() - t:.0f}s", flush=True)
            vals[key] = (va, vb)
            T.atomic_torch(vals[key], vp)
        return vals[key]

    for spec in sys.argv[4:]:
        label, _, kv = spec.partition(":")
        o = dict(lam=0.95, lr=3e-4, ep=4, bs=4096, n=0, reward="mix", critic="small", clip=0.2, ent=0.0, seed=0, train="all", wd=0.0)
        for q in filter(None, kv.split(",")):
            k, v = q.split("=")
            o[k] = type(o[k])(v)
        t = time.time()
        outs, ins, kls = [], [], []
        for fold in (0, 1):
            a, b = gms[fold], gms[1 - fold]
            va, _ = values(fold, o["critic"], o["reward"])
            r, _ = returns(ds, a.rows, o["reward"])
            adv = gae(ds, a.rows, r, va, o["lam"])
            tr, lp, use = a, lp0[fold], slice(None)
            if o["n"]:
                tr = Games(ds, data, np.sort(np.random.default_rng(o["seed"]).permutation(a.games)[:o["n"]]))
                use = np.isin(a.rows, tr.rows, assume_unique=True)
                lp = lp[use]
            m = copy.deepcopy(actor0).train()
            ps = [q for k, q in m.named_parameters() if o["train"] == "all" or (o["train"] == "heads" and "emb" not in k) or (o["train"] == "item" and not k.startswith("flat."))]
            for q in m.parameters():
                q.requires_grad_(any(q is z for z in ps))
            opt = Pull(ps, o["lr"], o["wd"])
            args = types.SimpleNamespace(ppo_epochs=o["ep"], bs=o["bs"], clip=o["clip"], ent=o["ent"], max_grad=1.0, target_kl=1.0, anchor=0.0)
            T.ppo_update(m, None, opt, tr, lp, adv[use], args, 0.0, np.random.default_rng(o["seed"]))
            m.eval()
            for gm, lpo, v, dst in ((b, lp0[1 - fold], values(fold, "deep", "win")[1], outs), (tr, lp, values(fold, "deep", "win")[0][use], ins)):
                s, kl = gain(ds, gm, lpo, gm.forward(m, gm.rows)[0], returns(ds, gm.rows, "win")[1] - v)
                dst.append(s)
                if dst is outs:
                    kls.append(kl)
        s, si = np.concatenate(outs), np.concatenate(ins)
        np.save(os.path.join(os.path.dirname(c), f"res_{label.replace(' ', '-')}.npy"), np.r_[np.mean(kls), si.mean(), s])
        print(f"{label:28s} held-out {100 * s.mean():+.2f} +- {100 * s.std() / np.sqrt(len(s)):.2f} points of wins  (folds {100 * outs[0].mean():+.2f} {100 * outs[1].mean():+.2f})"
              f"  in-sample {100 * si.mean():+.2f}  KL {np.mean(kls):.4f}  {time.time() - t:.0f}s", flush=True)


if __name__ == "__main__":
    main()
