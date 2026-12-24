"""Critic variants on an off_gen.py data set: python scripts/rl/off_critic.py DIR "h=64,p=0.3,ep=3,lr=0.001,wd=0.001,games=4000,emb=64,layers=2" ...
Trained on `games` games of the first chunks, scored on 3,200 others (held-out explained variance of the win, and of progress + win)."""
import os
import sys
import time

import numpy as np
import torch

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import off_test as O  # noqa: E402
import train_bc as B  # noqa: E402
import train_rl as T  # noqa: E402


class Net(torch.nn.Module):
    """Two outputs (win, progress to come) from the sparse observation."""

    def __init__(self, dim, o):
        super().__init__()
        e, h, p = int(o["emb"]), int(o["h"]), o["p"]
        self.emb = torch.nn.EmbeddingBag(dim, e, mode="sum")
        torch.nn.init.normal_(self.emb.weight, std=0.02)
        self.pin = o["pin"]
        L, n = [torch.nn.ReLU(), torch.nn.Dropout(p)], e
        for _ in range(int(o["layers"]) - 1):
            L += [torch.nn.Linear(n, h), torch.nn.ReLU(), torch.nn.Dropout(p)]
            n = h
        self.net = torch.nn.Sequential(*L, torch.nn.Linear(n, 2))

    def forward(self, i, o, v):
        if self.training and self.pin:  # drop observation entries
            v = v * (torch.rand_like(v) > self.pin) / (1 - self.pin)
        return self.net(self.emb(i, o, per_sample_weights=v))


torch.set_num_threads(int(os.environ.get("OMP_NUM_THREADS", 4)))
ds = O.load(sys.argv[1])
ng = len(ds["game_won"])
ok = ds["action"] != 0xFFFF
te = np.nonzero(ok & (ds["game"] >= ng - 3200))[0]
_, rw = O.returns(ds, te, "win")
_, rm = O.returns(ds, te, "mix")
for spec in sys.argv[2:]:
    o = dict(h=64, p=0.3, ep=3, lr=1e-3, wd=1e-3, games=4000, emb=64, layers=2, pin=0.0, bs=2048)
    o.update({k: float(v) for k, v in (q.split("=") for q in spec.split(",") if q)})
    t = time.time()
    tr = np.nonzero(ok & (ds["game"] < int(o["games"])))[0]
    y = np.stack([O.returns(ds, tr, "win")[1], O.returns(ds, tr, "mix")[1] - O.returns(ds, tr, "win")[1]], 1)
    mu = torch.from_numpy(y.mean(0))
    torch.manual_seed(0)
    rng = np.random.default_rng(0)
    m = Net(ds["obs_dim"], o)
    opt = torch.optim.AdamW(m.parameters(), lr=o["lr"], weight_decay=o["wd"])
    bs, ep = int(o["bs"]), int(o["ep"])
    sch = torch.optim.lr_scheduler.OneCycleLR(opt, max_lr=2 * o["lr"], total_steps=ep * (len(tr) // bs) + 1)
    for _ in range(ep):
        perm = rng.permutation(len(tr))
        for i in range(0, len(perm) - bs + 1, bs):
            k = perm[i:i + bs]
            out = m(*O.obs(ds, tr[k])) + mu
            yy = torch.from_numpy(y[k])
            loss = ((out - yy) ** 2 * torch.tensor([1.0, 4.0])).mean()  # progress to come has a smaller spread
            opt.zero_grad()
            loss.backward()
            opt.step()
            sch.step()
    m.eval()
    with torch.no_grad():
        v = np.concatenate([(m(*O.obs(ds, te[i:i + 8192])) + mu).numpy() for i in range(0, len(te), 8192)])
    an = ds["ante"][te]
    ev = lambda q, r: T.explained_variance(q, r)
    print(f"{spec:60s} win EV {ev(v[:, 0], rw):.4f} (1-2 {ev(v[an <= 2, 0], rw[an <= 2]):.3f}, 3-5 {ev(v[(an > 2) & (an < 6), 0], rw[(an > 2) & (an < 6)]):.3f}, "
          f"6-8 {ev(v[an > 5, 0], rw[an > 5]):.3f})  mix EV {ev(v.sum(1), rm):.4f}  {time.time() - t:.0f}s", flush=True)
