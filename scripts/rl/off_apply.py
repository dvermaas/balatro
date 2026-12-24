"""One policy update on a whole off_gen.py set, with a setting off_test.py liked; off_test.py must have run on DIR first
(its cross-fitted critic values are reused).

  python scripts/rl/off_apply.py DIR CKPT OUT.pt OUT.brlw train=gain lr=0.01 lam=0.2 [lrn=1] [ep=1] [bs=4096]
"""
import os
import sys
import types

import numpy as np
import torch

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import nets as N  # noqa: E402
import off_test as O  # noqa: E402
import train_bc as B  # noqa: E402
import train_rl as T  # noqa: E402


def main():
    name, ck, out, weights = sys.argv[1:5]
    o = dict(lam=0.2, lr=3e-4, ep=1, bs=4096, train="heads", lrn=1.0)
    for q in sys.argv[5:]:
        k, v = q.split("=")
        o[k] = type(o[k])(v)
    ds = O.load(name)
    data = B.Data(ds)
    c = os.path.join(T.ROOT, "runs/_rl/off", name, "cache")
    ng = len(ds["game_won"])
    order = np.random.default_rng(5).permutation(ng)  # off_test.py's folds
    folds = [O.Games(ds, data, np.sort(q)) for q in (order[:ng // 2], order[ng // 2:])]
    v, lp = np.zeros(len(ds["action"]), np.float32), np.zeros(len(ds["action"]), np.float32)
    for k, g in enumerate(folds):
        v[g.rows] = torch.load(os.path.join(c, f"val_{k}_deep_mix.pt"), weights_only=False)[0]
        lp[g.rows] = torch.load(os.path.join(c, "lp0.pt"), weights_only=False)[k]
    a = O.Games(ds, data, np.arange(ng))
    r, _ = O.returns(ds, a.rows, "mix")
    adv = O.gae(ds, a.rows, r, v[a.rows], o["lam"])
    src = torch.load(ck, map_location="cpu", weights_only=False)
    m = N.net_from_state(src["actor"])
    ps = N.trainable(m, o["train"])
    opt = torch.optim.Adam(N.param_groups(ps, o["lr"], o["lrn"]), lr=o["lr"])
    args = types.SimpleNamespace(ppo_epochs=o["ep"], bs=o["bs"], clip=0.2, ent=0.0, max_grad=1.0, target_kl=1.0, anchor=0.0)
    print(T.ppo_update(m, None, opt, a, lp[a.rows], adv, args, 0.0, np.random.default_rng(0)))
    torch.save({**src, "actor": m.state_dict(), "from": f"{ck} on {name}: {' '.join(sys.argv[5:])}"}, out)
    N.export_weights(m, weights, src["schema_hash"], m.flat.emb.weight.shape[0], m.flat.pi.weight.shape[0])


if __name__ == "__main__":
    main()
