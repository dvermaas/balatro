"""The current policy of a run as weights: python scripts/rl/export.py RUN OUT.brlw"""
import os
import sys

import torch

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import nets as N  # noqa: E402

ck = torch.load(f"runs/_rl/ppo/{sys.argv[1]}/ckpt.pt", map_location="cpu", weights_only=False)
m = N.net_from_state(ck["actor"])
N.export_weights(m, sys.argv[2], ck["schema_hash"], m.flat.emb.weight.shape[0], m.flat.pi.weight.shape[0])
print("iteration", ck["iter"], "->", sys.argv[2])
