"""One line per iteration of a training run: python scripts/rl/curve.py NAME [LAST]"""
import json
import os
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
rows = [json.loads(l) for l in open(os.path.join(ROOT, "runs/_rl/ppo", sys.argv[1], "curve.jsonl"))]
keys = ("sampled_games", "sampled_win", "sampled_ante", "ev", "kl", "clipfrac", "entropy", "games_per_s", "seconds", "eval_win", "sampled_errors")
print("iter phase  " + " ".join(f"{k[-9:]:>9}" for k in keys))
for r in rows[-int(sys.argv[2]) if len(sys.argv) > 2 else 0:]:
    print(f"{r['iter']:4d} {r['phase']:6} " + " ".join(f"{r[k]:9.4g}" if isinstance(r.get(k), (int, float)) else " " * 9 for k in keys))
