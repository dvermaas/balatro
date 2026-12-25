"""A fixed data set for offline learner tests: python scripts/rl/off_gen.py DIR WEIGHTS TEMP BIN CHUNKS GAMES [SAME]
Plays CHUNKS x GAMES fresh games (never b2k, c2k, e16k) with the sampled policy and logs them to runs/_rl/off/DIR/K.
SAME: another set's name: its games again (the same policy: to log other inputs). RL_GAIN in the environment is kept."""
import os
import sys
import types

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import train_rl as T  # noqa: E402

name, w, temp, binp, chunks, games = sys.argv[1], sys.argv[2], float(sys.argv[3]), sys.argv[4], int(sys.argv[5]), int(sys.argv[6])
a = types.SimpleNamespace(bin=os.path.abspath(binp), exp="fast-play", order="dagger", jobs=4, antes=None, advise=None)
d = os.path.join(T.ROOT, "runs/_rl/off", name)
if open(w, "rb").read(8)[4] > 2:  # a network with the scoring-gain inputs
    os.environ.setdefault("RL_GAIN", str(open(w, "rb").read(8)[4] - 2))
seeds = sys.argv[7] if len(sys.argv) > 7 else name
os.makedirs(os.path.join(d, "lab"), exist_ok=True)
res = T.reserved_seeds()
for k in range(chunks):
    out = os.path.join(d, str(k))
    if os.path.exists(os.path.join(d, "lab", str(k), "results.jsonl")) and os.path.exists(out + ".done"):
        continue
    rows, wall = T.run_jevlab(a, os.path.join(d, "lab"), str(k), T.fresh_seeds(seeds, k, games, res), os.path.abspath(w), temp, T.sampling_seed(seeds, k), out)
    open(out + ".done", "w").close()
    print(k, T.game_stats(rows), round(wall), flush=True)
