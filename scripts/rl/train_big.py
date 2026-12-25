"""PPO with a critic that generalises (critic.py): the learner off_test.py picked. Reuses train_rl.py's actors and helpers.

  python scripts/rl/train_big.py NAME --init CKPT [--scale 2] --bin BIN [--seed-data off/d1] [settings] --hours H     (new)
  python scripts/rl/train_big.py NAME --hours H                                                                       (go on)

Each iteration: play --games fresh games with the sampled policy; advantages by GAE(--lam) from the critic of the games
BEFORE these; the PPO update; then a new critic, fitted from scratch on the last --buffer games. --init: any run's ckpt.pt
(its actor, logits times --scale); --seed-data: an off_gen.py set played by exactly that policy, for the first critic.
--td L (0.9): two critics, one per half of the games, fitted to lambda-returns that take their values from a critic of the OTHER half fitted to the results;
their mean judges the new games. On single actions it agrees with an independent critic at 0.36-0.45 where one critic fitted to the
results has 0.22-0.32 (swaps, items, packs, rerolls; critic_test.py).
Everything is in runs/_rl/ppo/NAME (ckpt.pt, curve.jsonl, weights/, buffer/); a killed iteration is replayed."""
import argparse
import json
import os
import shutil
import sys
import time
import types

import numpy as np
import torch

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import critic as C  # noqa: E402
import nets as N  # noqa: E402
import off_test as O  # noqa: E402
import read_rlb as R  # noqa: E402
import train_rl as T  # noqa: E402

SET = dict(games=3200, lam=0.5, lr=3e-4, epochs=1, bs=4096, clip=0.2, ent=0.0, train="all", lrn=1.0, td=0.0, buffer=16000, critic_ep=2, eval_every=5, eval_n=300)


def targets(ds, rows):
    w = O.returns(ds, rows, "win")[1]
    return np.stack([w, O.returns(ds, rows, "mix")[1] - w], 1)


def parts_of(d, seed_data, limit):
    """The newest games first, up to `limit`: this run's buffer, then the seed data."""
    out, n = [], 0
    bd = os.path.join(d, "buffer")
    for k in sorted((int(x) for x in os.listdir(bd) if x.isdigit()), reverse=True):
        if n >= limit:
            shutil.rmtree(os.path.join(bd, str(k)))
            continue
        ds = {q: np.load(os.path.join(bd, str(k), q + ".npy"), mmap_mode="r") for q in ("obs_indices", "obs_values")}
        ds["obs_indptr"] = np.load(os.path.join(bd, str(k), "obs_indptr.npy"))
        y = np.load(os.path.join(bd, str(k), "y.npy"))
        out.append((ds, np.load(os.path.join(bd, str(k), "rows.npy")), y))
        n += int(open(os.path.join(bd, str(k), "games")).read())
    if seed_data and n < limit:
        ds = O.load(seed_data)
        rows = np.nonzero((ds["action"] != R.UNEXPRESSIBLE) & (ds["game"] < limit - n))[0]
        out.append((ds, rows, targets(ds, rows)))
    return out


def lam_returns(game, r, v, lam):
    """Per row: r + (1 - lam) v(next) + lam (its lambda-return), every game stepped back from its end at once."""
    last = np.flatnonzero(np.r_[game[1:] != game[:-1], True])
    n = np.diff(np.r_[-1, last])
    y = np.array(r, np.float32)
    for k in range(1, int(n.max())):
        i = last[n > k] - k
        y[i] = r[i] + (1 - lam) * v[i + 1] + lam * y[i + 1]
    return y


def save_part(b, ds, rows, games, dim):
    """One batch of games for the critics: b/{obs_*, rows, y (win, progress to come), r (their rewards), game}."""
    os.makedirs(b, exist_ok=True)
    idx, val, ptr = ds["obs_indices"], ds["obs_values"], np.asarray(ds["obs_indptr"])
    if ds["obs_dim"] > dim:  # logged with more inputs than this network reads: they come last
        keep = np.asarray(idx) < dim
        ptr = np.r_[0, np.cumsum(keep)][ptr]
        idx, val = np.asarray(idx)[keep], np.asarray(val)[keep]
    rw = O.returns(ds, rows, "win")[0]
    r = np.stack([rw, O.returns(ds, rows, "mix")[0] - rw], 1)
    for q, x in dict(obs_indptr=ptr, obs_indices=np.asarray(idx).astype(np.uint16), obs_values=np.asarray(val), y=targets(ds, rows), rows=rows, r=r, game=ds["game"][rows]).items():
        np.save(os.path.join(b, q + ".npy"), x)
    open(os.path.join(b, "games"), "w").write(str(games))


class Pair:
    """The two critics of --td; critic k learns from the games with an id of parity k."""

    def __init__(self, ms):
        self.ms = ms

    def predict(self, ds, rows):
        return (C.predict(self.ms[0], ds, rows) + C.predict(self.ms[1], ds, rows)) / 2

    @staticmethod
    def parts(d, limit):
        bd, out, n = os.path.join(d, "buffer"), [], 0
        for k in sorted(os.listdir(bd), key=lambda x: (x.isdigit(), int(x.lstrip("s"))), reverse=True):  # newest first, seed data (s0, s1) last
            q = os.path.join(bd, k)
            if n >= limit:
                shutil.rmtree(q)
                continue
            ds = {x: np.load(os.path.join(q, x + ".npy"), mmap_mode="r") for x in ("obs_indices", "obs_values")}
            ds["obs_indptr"] = np.load(os.path.join(q, "obs_indptr.npy"))
            out.append((ds, *(np.load(os.path.join(q, x + ".npy")) for x in ("rows", "y", "r", "game"))))
            n += int(open(os.path.join(q, "games")).read())
        return out

    @staticmethod
    def fit(old, d, dim, limit, lam, ep, seed):
        P, sets = Pair.parts(d, limit), ([], [])
        for ds, rows, y, r, game in P:
            par = game % 2
            if old:
                v = np.zeros((len(rows), 2), np.float32)
                for k in (0, 1):
                    v[par == k] = C.predict(old.ms[1 - k], ds, rows[par == k])
                y = lam_returns(game, r, v, lam)
            for k in (0, 1):
                sets[k].append((ds, rows[par == k], y[par == k]))
        return Pair([C.fit(sets[k], dim, ep=ep, seed=2 * seed + k) for k in (0, 1)])


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("name")
    ap.add_argument("--init")
    ap.add_argument("--scale", type=float, default=1.0)
    ap.add_argument("--bin")
    ap.add_argument("--seed-data")
    ap.add_argument("--hours", type=float, default=0.9)
    for k, v in SET.items():
        ap.add_argument("--" + k.replace("_", "-"), type=type(v))
    a = ap.parse_args()
    T.PROGRESS = "position"
    torch.set_num_threads(4)
    d = os.path.join(T.ROOT, "runs/_rl/ppo", a.name)
    for q in ("weights", "lab", "buffer"):
        os.makedirs(os.path.join(d, q), exist_ok=True)
    cp = os.path.join(d, "ckpt.pt")
    if os.path.exists(cp):
        ck = torch.load(cp, map_location="cpu", weights_only=False)
    else:
        src = torch.load(a.init, map_location="cpu", weights_only=False)["actor"]
        for q in ("flat.pi.weight", "flat.pi.bias", "score.4.weight", "score.4.bias", "fam_bias"):
            src[q] = src[q] * a.scale
        init_hash = torch.load(a.init, map_location="cpu", weights_only=False).get("schema_hash")
        assert a.bin and "/native/target/" not in os.path.realpath(a.bin), "--bin: a pinned copy"
        ck = dict(cfg={**SET, "bin": os.path.abspath(a.bin), "seed_data": a.seed_data, "init": f"{a.init} x{a.scale}"}, iter=0, curve=[], actor=src, critic=None, opt_a=None)
        if init_hash:
            ck["schema_hash"] = init_hash
    cfg = {**SET, **ck["cfg"]}
    ck["cfg"] = cfg
    for k in SET:  # a setting given on the command line replaces the run's from here on
        if getattr(a, k) is not None:
            cfg[k] = getattr(a, k)
    c = types.SimpleNamespace(**cfg)
    actor = N.net_from_state(ck["actor"])
    ps = N.trainable(actor, c.train)
    if hasattr(actor, "GU"):
        os.environ["RL_GAIN"] = "2" if hasattr(actor, "GU2") else "1"  # the games' observations carry the scoring gains
    opt = torch.optim.Adam(N.param_groups(ps, c.lr, c.lrn), lr=c.lr)
    if ck["opt_a"] and ck.get("trained") == c.train:
        lrs = [g["lr"] for g in opt.param_groups]
        opt.load_state_dict(ck["opt_a"])
        for g, lr in zip(opt.param_groups, lrs):
            g["lr"] = lr
    schema_hash = ck.get("schema_hash")
    lab = types.SimpleNamespace(bin=c.bin, exp="fast-play", order="dagger", jobs=4, antes=None, advise=None)
    upd = types.SimpleNamespace(ppo_epochs=c.epochs, bs=c.bs, clip=c.clip, ent=c.ent, max_grad=1.0, target_kl=1.0, anchor=0.0)
    dim = actor.flat.emb.weight.shape[0]
    if schema_hash is None:
        with open(os.path.join(T.ROOT, "models/rl/ppo-item/it40.brlw"), "rb") as f:
            schema_hash = int.from_bytes(f.read(24)[8:16], "little")

    def fit_critic():
        if c.td:
            real = Pair.fit(None, d, dim, c.buffer, c.td, c.critic_ep, ck["iter"])  # to the results, every time: values from the last
            return Pair.fit(real, d, dim, c.buffer, c.td, c.critic_ep, ck["iter"])  # iteration's critics would pass their errors on
        ps_ = parts_of(d, c.seed_data, c.buffer)
        return C.fit(ps_, dim, ep=c.critic_ep, seed=ck["iter"]) if ps_ else None

    critic = None
    if ck["critic"] and c.td:
        ms = [C.SparseCritic(**q["cfg"]) for q in ck["critic"]]
        for q, m in zip(ck["critic"], ms):
            m.load_state_dict(q["state"])
        critic = Pair(ms)
    elif c.td:
        if c.seed_data:
            ds = O.load(c.seed_data)
            ng = len(ds["game_won"])
            for k in range(ng // c.games):
                g = (ds["game"] >= k * c.games) & (ds["game"] < (k + 1) * c.games)
                i = np.flatnonzero(g)
                lo, hi = i[0], i[-1] + 1
                o0, o1 = int(ds["obs_indptr"][lo]), int(ds["obs_indptr"][hi])
                sub = {q: ds[q][lo:hi] for q in ("action", "ante", "blind_index")}
                sub.update(game=ds["game"][lo:hi] - k * c.games, game_won=ds["game_won"][k * c.games:(k + 1) * c.games], obs_dim=ds["obs_dim"],
                           obs_indptr=np.asarray(ds["obs_indptr"][lo:hi + 1]) - o0, obs_indices=ds["obs_indices"][o0:o1], obs_values=ds["obs_values"][o0:o1])
                save_part(os.path.join(d, "buffer", f"s{k}"), sub, np.flatnonzero(sub["action"] != R.UNEXPRESSIBLE), c.games, dim)
            del ds
            critic = fit_critic()
    elif ck["critic"]:
        critic = C.SparseCritic(**ck["critic"]["cfg"])
        critic.load_state_dict(ck["critic"]["state"])
    else:
        critic = fit_critic()
    reserved, t_start, last = T.reserved_seeds(), time.time(), 0.0
    while time.time() - t_start + last < a.hours * 3600:
        it, t0 = ck["iter"], time.time()
        w = os.path.join(d, "weights", f"it{it}.brlw")
        N.export_weights(actor, w + ".tmp", schema_hash, dim, actor.flat.pi.weight.shape[0])
        os.replace(w + ".tmp", w)
        row = dict(iter=it, phase="ppo" if critic else "warmup")
        if it % c.eval_every == 0:
            er, _ = T.run_jevlab(lab, os.path.join(d, "lab"), f"eval{it}", T.val_seeds()[:c.eval_n], w, None, 0, None)
            row["eval_win"] = T.game_stats(er)["win"]
        traj = os.path.join(d, "traj")
        shutil.rmtree(traj, ignore_errors=True)
        rows_, wall = T.run_jevlab(lab, os.path.join(d, "lab"), f"it{it}", T.fresh_seeds(a.name, it, c.games, reserved), w, 1.0, T.sampling_seed(a.name, it), traj)
        gs = T.game_stats(rows_)
        ds = R.load_dir(traj)
        assert ds["schema_hash"] == schema_hash, "the games and the weights disagree on the schema"
        batch = T.Batch(ds)
        y = targets(ds, batch.rows)
        t1 = time.time()
        if critic:
            v = critic.predict(ds, batch.rows) if c.td else C.predict(critic, ds, batch.rows)
            r, ret = O.returns(ds, batch.rows, "mix")
            adv = O.gae(ds, batch.rows, r, v.sum(1), c.lam)
            old, _ = batch.forward(actor, batch.rows)
            row.update(ev=T.explained_variance(v.sum(1), ret), ev_win=T.explained_variance(v[:, 0], y[:, 0]))
            row.update(T.ppo_update(actor, None, opt, batch, old, adv, upd, 0.0, np.random.default_rng(it)))
            new, _ = batch.forward(actor, batch.rows)
            row["kl"] = float((old - new).mean())
        t2 = time.time()
        b = os.path.join(d, "buffer", str(it))
        if c.td:
            save_part(b, ds, batch.rows, gs["games"], dim)
        else:
            os.makedirs(b, exist_ok=True)
            for q, x in dict(obs_indptr=ds["obs_indptr"], obs_indices=ds["obs_indices"].astype(np.uint16), obs_values=ds["obs_values"], y=y, rows=batch.rows).items():
                np.save(os.path.join(b, q + ".npy"), x)
            open(os.path.join(b, "games"), "w").write(str(gs["games"]))
        del ds, batch
        ck["iter"] = it + 1
        critic = fit_critic()
        row.update({f"sampled_{k}": v for k, v in gs.items()}, games_per_s=gs["games"] / wall, learn_s=t2 - t1, critic_s=time.time() - t2, seconds=time.time() - t0)
        ck["curve"].append(row)
        new_sd = actor.state_dict()  # ema: a running average of the policies, 1/5 the newest one
        old_sd = ck.get("ema") or {k: x.clone() for k, x in new_sd.items()}
        ck["ema"] = {k: old_sd[k] + 0.2 * (x - old_sd[k]) if x.is_floating_point() else x.clone() for k, x in new_sd.items()}
        N.export_weights(N.net_from_state(ck["ema"]), os.path.join(d, "ema.brlw"), schema_hash, dim, actor.flat.pi.weight.shape[0])
        ck.update(actor=actor.state_dict(), opt_a=opt.state_dict(), trained=c.train, critic=[dict(cfg=m.cfg, state=m.state_dict()) for m in critic.ms] if c.td else dict(cfg=critic.cfg, state=critic.state_dict()), schema_hash=schema_hash)
        T.atomic_torch(ck, cp)
        T.atomic_write(os.path.join(d, "curve.jsonl"), "".join(json.dumps(x) + "\n" for x in ck["curve"]))
        shutil.rmtree(traj, ignore_errors=True)
        for f in os.listdir(os.path.join(d, "weights")):  # keep every 5th policy
            k = int(f[2:].split(".")[0])
            if k % 5 and k < it:
                os.remove(os.path.join(d, "weights", f))
        last = row["seconds"]
        print(json.dumps({k: round(x, 4) if isinstance(x, float) else x for k, x in row.items()}), flush=True)


if __name__ == "__main__":
    main()
