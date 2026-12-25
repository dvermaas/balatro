"""Give a run's network the scoring-gain inputs: python scripts/rl/add_gain.py CKPT SCHEMA.json OUT_CKPT OUT.brlw

SCHEMA.json: written by a game logged with RL_GAIN=1 (or 2: then the boss section is added too, or alone if CKPT has the first). The new observation entries get zero weights and the gain section
zero coefficients, so the network plays exactly as before until it is trained."""
import json
import sys
import os

import torch

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import nets as N  # noqa: E402

src, sp, out, brlw = sys.argv[1:5]
raw = open(sp, "rb").read()
schema = json.loads(raw)
h = 0xCBF29CE484222325
for b in raw.strip():
    h = ((h ^ b) * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
sd = torch.load(src, map_location="cpu", weights_only=False)["actor"]
w = sd["flat.emb.weight"]
sd["flat.emb.weight"] = torch.cat([w, torch.zeros(schema["obs_dim"] - w.shape[0], w.shape[1])])
m = N.net_from_state(sd)
names = {b["name"] for b in schema["blocks"]}
for name, (block, rows, fams) in N.GAIN_SECTIONS.items():
    if block in names and not hasattr(m, name):
        m.add_gain(N.block(schema, block)[0], [N.family(schema, f) for f in fams], name)
        assert N.block(schema, block)[0] - N.block(schema, rows)[0] == N.block(schema, rows)[1] == dict(GU=N.N_POWER, GU2=N.N_BOSS)[name]
torch.save(dict(actor=m.state_dict(), schema_hash=h, base_obs=w.shape[0]), out)
N.export_weights(m, brlw, h, schema["obs_dim"], schema["n_actions"])
print(f"schema hash {h:016x}, observation {w.shape[0]} -> {schema['obs_dim']}")
