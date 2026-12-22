"""Start a PPO run from another run's checkpoint with a colder policy: python scripts/rl/cool.py SRC DST FACTOR [key=value ...]

Every logit is multiplied by FACTOR (the output layers are scaled), so sampling the new network at temperature 1 is
sampling the old one at 1/FACTOR; argmax play is the same. The critic, the optimisers and the curve carry over; key=value
changes the run's config (ent=0.001). Then: train_rl.py DST --hours H.
"""
import os
import sys

import torch

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
src, dst, k = sys.argv[1], sys.argv[2], float(sys.argv[3])
p = lambda n: os.path.join(ROOT, "runs/_rl/ppo", n, "ckpt.pt")
assert not os.path.exists(p(dst)), "the run exists"
ck = torch.load(p(src), map_location="cpu", weights_only=False)
a = ck["actor"]
for n in ("flat.pi.weight", "flat.pi.bias", "score.4.weight", "score.4.bias", "fam_bias"):
    a[n] = a[n] * k
for kv in sys.argv[4:]:
    q, v = kv.split("=")
    assert q in ck["cfg"], q
    ck["cfg"][q] = type(ck["cfg"][q])(v)
os.makedirs(os.path.dirname(p(dst)), exist_ok=True)
torch.save(ck, p(dst))
print(dst, "from", src, "iteration", ck["iter"], {q: ck["cfg"][q] for q in ("lr", "ent", "games", "bs", "exp", "ppo_epochs", "target_kl")})
