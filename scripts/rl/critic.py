"""The critic on the whole sparse observation (off_critic.py: held-out explained variance of the win 0.18 on 12,800
games, against 0.06 for train_rl.Critic). It memorises games easily, so: heavy dropout, few passes, many games, and it
must never score a game it was trained on."""
import numpy as np
import torch

import train_bc as B


class SparseCritic(torch.nn.Module):
    """[P(win) (a regression), progress still to come] of a decision state."""

    def __init__(self, dim, emb=128, h=64, p=0.6):
        super().__init__()
        self.cfg = dict(dim=dim, emb=emb, h=h, p=p)
        self.emb = torch.nn.EmbeddingBag(dim, emb, mode="sum")
        torch.nn.init.normal_(self.emb.weight, std=0.02)
        self.net = torch.nn.Sequential(torch.nn.ReLU(), torch.nn.Dropout(p), torch.nn.Linear(emb, h), torch.nn.ReLU(), torch.nn.Dropout(p), torch.nn.Linear(h, 2))
        self.register_buffer("mu", torch.zeros(2))

    def forward(self, i, o, v):
        return self.net(self.emb(i, o, per_sample_weights=v)) + self.mu


def obs(ds, rows):
    i, _, ex = B.gather(ds["obs_indptr"], ds["obs_indices"], rows)
    v, _, _ = B.gather(ds["obs_indptr"], ds["obs_values"], rows)
    return torch.from_numpy(i.astype(np.int64)), torch.from_numpy(ex.astype(np.int64)), torch.from_numpy(np.asarray(v, np.float32))


def fit(parts, dim, ep=3, lr=1e-3, wd=1e-3, bs=2048, seed=0, **kw):
    """A new critic from parts = [(ds, rows, y)], y = [n, 2] (win, progress to come). One cycle, batches mix the parts."""
    torch.manual_seed(seed)
    rng = np.random.default_rng(seed)
    m = SparseCritic(dim, **kw)
    n = [len(r) for _, r, _ in parts]
    m.mu = torch.from_numpy((sum(y.sum(0, dtype=np.float64) for _, _, y in parts) / sum(n)).astype(np.float32))
    opt = torch.optim.AdamW(m.parameters(), lr=lr, weight_decay=wd)
    steps = sum(n) // bs
    sch = torch.optim.lr_scheduler.OneCycleLR(opt, max_lr=2 * lr, total_steps=ep * steps + 1)
    w = torch.tensor([1.0, 4.0])  # progress to come has the smaller spread
    m.train()
    for _ in range(ep):
        perms = [np.array_split(rng.permutation(k), steps) for k in n]
        for s in range(steps):
            loss = 0.0
            for (ds, rows, y), p in zip(parts, perms):
                k = p[s]
                if len(k):
                    loss = loss + (((m(*obs(ds, rows[k])) - torch.from_numpy(y[k])) ** 2) * w).mean(1).sum()
            opt.zero_grad()
            (loss / bs).backward()
            opt.step()
            sch.step()
    m.eval()
    return m


def predict(m, ds, rows, bs=8192):
    m.eval()
    with torch.no_grad():
        return np.concatenate([m(*obs(ds, rows[i:i + bs])).numpy() for i in range(0, len(rows), bs)])
