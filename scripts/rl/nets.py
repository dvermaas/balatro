"""The policy networks, one definition for the trainers (train_bc.py, train_dagger.py, train_rl.py, screen_items.py)
and the Rust inference (native/rlcore/src/net.rs):

  flat   train_bc.Net: sparse embedding, ReLU MLP, one logit per vocabulary id, value head. BRLW format 1.
  item   ItemNet: the flat network, with the logits of the joker-acquiring ids (buy_joker:<key>,
         replace_joker:<sold>@slot<k>) from one shared scorer over per-joker embeddings (milestone 9's attention
         variant; attention=False is its mean variant). BRLW format 2 (export_weights).
  gain   an ItemNet on the RL_GAIN=1 schema: each action's `action_gain` entry (how much it moves the build's typical best
         play, native/bot/src/gain.rs) times a trunk-dependent weight per action family, added to its logit. BRLW format 3.
         RL_GAIN=2: a second such section on `action_gain_boss` (against the ante's own boss). BRLW format 4.

Both take forward(idx, offsets, vals, mask=None) and return (logits, value); ItemNet needs the legal mask (the item
logits are computed for the legal joker-acquiring ids only; every other id keeps the flat head's logit).
`net_from_state(sd)` rebuilds either from a state dict, `export_weights(model, path, schema)` writes either format.
"""
import struct

import numpy as np
import torch
import torch.nn as nn
import torch.nn.functional as F

import train_bc as B

FORMAT_FLAT, FORMAT_ITEM = 1, 2  # each gain section adds one
GAIN_FAMILIES = ("buy_joker", "buy_consumable", "sell_joker", "use_consumable", "pick_pack_joker", "pick_pack_consumable", "replace_joker")
N_POWER, N_BOSS = 6, 5  # rows of rlcore::obs::{POWER_ROWS, BOSS_ROWS}
GAIN_SECTIONS = {  # section: (its block, the rows the trunk reads that sit right before it, families)
    "GU": ("action_gain", "power", GAIN_FAMILIES), "GU2": ("action_gain_boss", "boss_power", GAIN_FAMILIES + ("buy_voucher",))}


def block(schema, name):
    b = next(x for x in schema["blocks"] if x["name"] == name)
    return b["offset"], len(b["rows"]), len(b["cols"])


def family(schema, name):
    f = next(x for x in schema["vocab"]["families"] if x["name"] == name)
    return f["start"], f["len"]


def item_layout(schema):
    """The schema-derived constants of an ItemNet (stored in its state dict and its weight file)."""
    buy, rep = family(schema, "buy_joker"), family(schema, "replace_joker")
    held, shop, slot = block(schema, "held_jokers"), block(schema, "shop_jokers"), block(schema, "shop_slot_jokers")
    assert rep[1] == held[1] * slot[1] and buy[1] == held[1] == shop[1] == slot[2]
    return [*buy, *rep, slot[1], *held, *shop, *slot]


class ItemNet(nn.Module):
    def __init__(self, obs_dim, n_actions, layout, hidden=(256, 256), d=64, attention=True, s1=128, s2=64, n_value=2):
        super().__init__()
        self.flat = B.Net(obs_dim, n_actions, list(hidden), n_value=n_value)
        self.register_buffer("layout", torch.tensor(layout, dtype=torch.int64))
        self.register_buffer("attention_flag", torch.tensor(int(attention)))
        L = [int(x) for x in layout]
        self.buy, self.rep, self.n_slots = (L[0], L[1]), (L[2], L[3]), L[4]
        self.held, self.shop, self.slots = tuple(L[5:8]), tuple(L[8:11]), tuple(L[11:14])
        nj = self.held[1]
        self.attention = attention
        self.hidden = list(hidden)
        self.E = nn.Embedding(nj, d)
        nn.init.normal_(self.E.weight, std=0.1)
        self.fh = nn.Linear(self.held[2], d)
        self.fs = nn.Linear(self.shop[2], d)
        self.ctx = nn.Linear(hidden[-1], d)
        self.q = nn.Linear(3 * d, d)
        self.k = nn.Linear(d, d)
        self.score = nn.Sequential(nn.Linear(4 * d + 1, s1), nn.ReLU(), nn.Linear(s1, s2), nn.ReLU(), nn.Linear(s2, 1))
        self.fam_bias = nn.Parameter(torch.zeros(2))
        self.d = d

    def add_gain(self, off, fams, name="GU"):
        """A gain section: `off` = its block's offset, fams = [(start, len)] of its families. Zero: no effect yet."""
        sfx = name[2:]
        self.register_buffer("gain_layout" + sfx, torch.tensor([off, *[x for f in fams for x in f]], dtype=torch.int64))
        lin = nn.Linear(self.hidden[-1], len(fams))
        nn.init.zeros_(lin.weight)
        nn.init.zeros_(lin.bias)
        setattr(self, name, lin)
        fam = torch.full((self.flat.pi.out_features,), -1, dtype=torch.int64)
        for k, (s, n) in enumerate(fams):
            fam[s:s + n] = k
        self.register_buffer("gain_fam" + sfx, fam, persistent=False)

    def gains(self, logits, h, idx, off, vals):
        seg0 = None
        for name in GAIN_SECTIONS:
            if not hasattr(self, name):
                continue
            first, fam = int(getattr(self, "gain_layout" + name[2:])[0]), getattr(self, "gain_fam" + name[2:])
            m = (idx >= first) & (idx < first + len(fam))
            if not bool(m.any()):
                continue
            if seg0 is None:
                seg0 = torch.repeat_interleave(torch.arange(h.shape[0]), torch.diff(torch.cat([off, torch.tensor([len(idx)])])))
            seg, a = seg0[m], idx[m] - first
            f = fam[a]
            ok = f >= 0
            seg, a, f = seg[ok], a[ok], f[ok]
            logits = logits.index_put((seg, a), getattr(self, name)(h)[seg, f] * vals[m][ok], accumulate=True)
        return logits

    @property
    def v(self):
        return self.flat.v

    def forward(self, idx, off, vals, mask=None):
        assert mask is not None, "ItemNet needs the legal mask"
        f = self.flat
        h = F.relu(f.emb(idx, off, per_sample_weights=vals) + f.b0)
        for l in f.layers:
            h = F.relu(l(h))
        logits = f.pi(h)
        value = f.v(h.detach() if f.value_detach else h)
        Bn = h.shape[0]
        b0, bl = self.buy
        r0, rl = self.rep
        rr_b, aa_b = torch.nonzero(mask[:, b0:b0 + bl], as_tuple=True)
        rr_s, aa_s = torch.nonzero(mask[:, r0:r0 + rl], as_tuple=True)
        rr = torch.cat([rr_b, rr_s])
        aa = torch.cat([aa_b + b0, aa_s + r0])
        if len(rr) == 0:
            return self.gains(logits, h, idx, off, vals), value
        seg = torch.repeat_interleave(torch.arange(Bn), torch.diff(torch.cat([off, torch.tensor([len(idx)])])))

        def dense(o, n):
            m = (idx >= o) & (idx < o + n)
            out = torch.zeros(Bn, n)
            out[seg[m], idx[m] - o] = vals[m]
            return out

        ho, hr, hc = self.held
        so, sr, sc = self.shop
        lo, lr, lc = self.slots
        held = dense(ho, hr * hc).view(Bn, hr, hc)
        shop = dense(so, sr * sc).view(Bn, sr, sc)
        slotj = dense(lo, lr * lc).view(Bn, lr, lc)
        # only the owned jokers' rows enter the attention: K = the most any state of the batch owns, of ~150 (padded)
        owned = held[:, :, 0] > 0
        K = max(1, int(owned.sum(1).max()))
        valid, key = owned.float().topk(K, dim=1)
        valid = valid > 0
        eh = self.E(key) + self.fh(held.gather(1, key[:, :, None].expand(-1, -1, hc)))
        c = self.ctx(h)
        is_swap = aa >= r0
        zero = torch.zeros_like(aa)
        buy_key = torch.where(is_swap, zero, aa - b0)
        sold = torch.where(is_swap, (aa - r0) // self.n_slots, zero)
        slot = torch.where(is_swap, (aa - r0) % self.n_slots, zero)
        in_key = torch.where(is_swap, slotj[rr, slot].argmax(1), buy_key)
        e_in = self.E(in_key) + self.fs(shop[rr, in_key])
        e_out = (self.E(sold) + self.fh(held[rr, sold])) * is_swap[:, None].float()
        cr = c[rr]
        own = valid[rr] & ~(is_swap[:, None] & (key[rr] == sold[:, None]))  # the sold joker is no longer owned
        if self.attention:
            q = self.q(torch.cat([e_in, e_out, cr], 1))
            att = (self.k(eh)[rr] * q[:, None, :]).sum(2) / np.sqrt(self.d)
            att = att.masked_fill(~own, -1e9)
            w = torch.softmax(att, 1) * own.any(1, keepdim=True).float()
            summ = (w[:, :, None] * eh[rr]).sum(1)
        else:
            of = own.float()
            summ = (of[:, :, None] * eh[rr]).sum(1) / of.sum(1, keepdim=True).clamp(min=1)
        x = torch.cat([cr, e_in, e_out, summ, is_swap[:, None].float()], 1)
        s = self.score(x)[:, 0] + self.fam_bias[is_swap.long()]
        logits = logits.index_put((rr, aa), s)
        return self.gains(logits, h, idx, off, vals), value


def is_item_state(sd):
    return "E.weight" in sd


def trainable(m, which):
    """The parameters a run trains. all; heads: everything but the observation embedding; new: heads and the embedding rows
    of the scoring-gain inputs (a gain network's `power` and `action_gain` entries); item: the joker scorer (and gains);
    old: heads without the gain section; gain: only the gain section; gainnew: the gain section and the new rows; gainp, headsp: the gain section (and heads)
    with the `power` (and `boss_power`) rows only, which learn at the plain lr;
    headsp1: headsp without the boss section; boss, bossp: only the boss section (and its rows)."""
    out = []
    # h heads, g / b the two gain sections, p / q their rows of the embedding, n every new row, e the embedding, i the joker scorer
    parts = dict(heads="hgb", new="hgbn", old="h", gain="gb", gainnew="gbn", gainp="gbpq", headsp="hgbpq", headsp1="hgp", boss="b", bossp="bq", item="igb",
                 all="ehgb")[which]
    for k, p in m.named_parameters():
        kind = "e" if "emb" in k else "b" if k.startswith("GU2.") else "g" if k.startswith("GU.") else "h"
        on = kind in parts or ("i" in parts and kind != "e" and not k.startswith("flat."))
        p.is_new = kind in "gb"
        if set(parts) & set("npq") and k == "flat.emb.weight":
            p.is_new = "n" in parts
            keep = torch.zeros(p.shape[0], 1)
            if "n" in parts:
                keep[int(m.gain_layout[0]) - N_POWER:] = 1
            if "p" in parts:  # the `power` entries sit right before action_gain, the boss's before action_gain_boss
                keep[int(m.gain_layout[0]) - N_POWER:int(m.gain_layout[0])] = 1
            if "q" in parts and hasattr(m, "GU2"):
                keep[int(m.gain_layout2[0]) - N_BOSS:int(m.gain_layout2[0])] = 1
            p.register_hook(lambda g, keep=keep: g * keep)
            on = True
        p.requires_grad_(on)
        if on:
            out.append(p)
    return out


def param_groups(ps, lr, lrn):
    """Optimizer groups: the parameters that start at zero (the gain section, the new rows) learn at lr x lrn."""
    return [g for g in (dict(params=[p for p in ps if not p.is_new], lr=lr), dict(params=[p for p in ps if p.is_new], lr=lr * lrn)) if g["params"]]


def net_from_state(sd):
    """A flat Net or an ItemNet with the shapes of state dict `sd`, loaded with it."""
    pre = "flat." if is_item_state(sd) else ""
    n_layers = len([k for k in sd if k.startswith(pre + "layers.") and k.endswith(".weight")])
    hidden = [sd[pre + "emb.weight"].shape[1]] + [sd[f"{pre}layers.{i}.weight"].shape[0] for i in range(n_layers)]
    obs_dim, n_actions, n_value = sd[pre + "emb.weight"].shape[0], sd[pre + "pi.weight"].shape[0], sd[pre + "v.weight"].shape[0]
    if pre:
        m = ItemNet(obs_dim, n_actions, sd["layout"].tolist(), hidden, d=sd["E.weight"].shape[1], attention=bool(int(sd["attention_flag"])),
                    s1=sd["score.0.weight"].shape[0], s2=sd["score.2.weight"].shape[0], n_value=n_value)
        for name in GAIN_SECTIONS:
            if name + ".weight" in sd:
                g = sd["gain_layout" + name[2:]].tolist()
                m.add_gain(g[0], list(zip(g[1::2], g[2::2])), name)
    else:
        m = B.Net(obs_dim, n_actions, hidden, n_value=n_value)
    m.load_state_dict(sd)
    return m


def export_weights(model, path, schema_hash, obs_dim, n_actions):
    """BRLW format 1 (flat) or 2 (item), see native/rlcore/src/net.rs."""
    if not isinstance(model, ItemNet):
        return B.export_weights(model, path, schema_hash, obs_dim, n_actions)
    f_ = model.flat
    w = lambda f, t: f.write(t.detach().cpu().float().contiguous().numpy().astype("<f4").tobytes())
    with open(path, "wb") as f:
        f.write(b"BRLW")
        f.write(struct.pack("<IQII", FORMAT_ITEM + sum(hasattr(model, q) for q in GAIN_SECTIONS), schema_hash, obs_dim, n_actions))
        f.write(struct.pack("<I", len(f_.hidden)))
        f.write(struct.pack(f"<{len(f_.hidden)}I", *f_.hidden))
        f.write(struct.pack("<I", f_.v.out_features))
        w(f, f_.emb.weight)
        w(f, f_.b0)
        for l in f_.layers:
            w(f, l.weight)
            w(f, l.bias)
        w(f, f_.pi.weight)
        w(f, f_.pi.bias)
        w(f, f_.v.weight)
        w(f, f_.v.bias)
        f.write(struct.pack("<4I", model.d, int(model.attention), model.score[0].out_features, model.score[2].out_features))
        f.write(struct.pack("<14I", *[int(x) for x in model.layout.tolist()]))
        w(f, model.E.weight)
        for lin in (model.fh, model.fs, model.ctx, model.q, model.k, model.score[0], model.score[2], model.score[4]):
            w(f, lin.weight)
            w(f, lin.bias)
        w(f, model.fam_bias)
        for name in GAIN_SECTIONS:
            if hasattr(model, name):
                g = getattr(model, "gain_layout" + name[2:]).tolist()
                f.write(struct.pack(f"<II{len(g) - 1}I", g[0], (len(g) - 1) // 2, *g[1:]))
                w(f, getattr(model, name).weight)
                w(f, getattr(model, name).bias)


def read_weights(model, path):
    """The parameters of an exported ItemNet back into `model` (same shapes; the value head and layouts included)."""
    raw = open(path, "rb").read()
    f_ = model.flat
    p = [4 + 20 + 4 + 4 * len(f_.hidden) + 4]

    def r(t):
        n = t.numel()
        t.data.copy_(torch.from_numpy(np.frombuffer(raw, "<f4", n, p[0]).copy()).view_as(t))
        p[0] += 4 * n

    r(f_.emb.weight)
    r(f_.b0)
    for l in [*f_.layers, f_.pi, f_.v]:
        r(l.weight)
        r(l.bias)
    p[0] += 4 * 18
    r(model.E.weight)
    for lin in (model.fh, model.fs, model.ctx, model.q, model.k, model.score[0], model.score[2], model.score[4]):
        r(lin.weight)
        r(lin.bias)
    r(model.fam_bias)
    for name in GAIN_SECTIONS:
        if hasattr(model, name):
            p[0] += 4 * (1 + len(getattr(model, "gain_layout" + name[2:])))
            r(getattr(model, name).weight)
            r(getattr(model, name).bias)
    assert p[0] == len(raw), "not this shape"
    return model
