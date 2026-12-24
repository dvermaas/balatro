"""Give a run's network the scoring-gain inputs: python scripts/rl/add_gain.py CKPT SCHEMA.json OUT_CKPT OUT.brlw

SCHEMA.json: written by a game logged with RL_GAIN=1. The new observation entries get zero weights and the gain section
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
fams = [N.family(schema, f) for f in N.GAIN_FAMILIES]
m.add_gain(N.block(schema, "action_gain")[0], fams)
torch.save(dict(actor=m.state_dict(), schema_hash=h, base_obs=w.shape[0]), out)
N.export_weights(m, brlw, h, schema["obs_dim"], schema["n_actions"])
print(f"schema hash {h:016x}, observation {w.shape[0]} -> {schema['obs_dim']}")
