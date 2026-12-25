"""How much a held joker's counters move per round, from an off_gen.py set: growth.py DIR > table (key, rate, secondary's rate, n)."""
import os
import sys

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import off_test as O  # noqa: E402

ds = O.load(sys.argv[1])
b = {x["name"]: x for x in ds["schema"]["blocks"]}
off, cols, keys = b["held_jokers"]["offset"], b["held_jokers"]["cols"], b["held_jokers"]["rows"]
nc = len(cols)
bp, g, ip = ds["blinds_passed"], ds["game"], ds["obs_indptr"]
# the first record after each round (a state with settled counters), games 0-3999
first = np.flatnonzero(np.r_[True, (g[1:] != g[:-1]) | (bp[1:] != bp[:-1])])
first = first[g[first] < 4000]
un = lambda x: np.sign(x) * np.expm1(np.abs(x))
T = {}
prev, pg = {}, -1
for r in first:
    i, v = np.asarray(ds["obs_indices"][ip[r]:ip[r + 1]]).astype(int), ds["obs_values"][ip[r]:ip[r + 1]]
    q = (i >= off) & (i < off + nc * len(keys))
    J = {}
    for a, x in zip(i[q] - off, v[q]):
        J.setdefault(a // nc, {})[cols[a % nc]] = x
    cur = {k: (un(d.get("counter_slog", 0)), un(d.get("secondary_slog", 0))) for k, d in J.items() if d.get("count") == 1}
    if g[r] == pg:
        for k in cur.keys() & prev.keys():
            T.setdefault(k, []).append((cur[k][0] - prev[k][0], cur[k][1] - prev[k][1], prev[k][0], ds["ante"][r]))
    prev, pg = cur, g[r]
for k, x in sorted(T.items(), key=lambda t: keys[t[0]]):
    x = np.array(x)
    if np.abs(x[:, :2]).max() > 1e-3 and len(x) >= 30:
        late = x[x[:, 3] >= 5]
        print(f"{keys[k]:22s} {x[:, 0].mean():+8.3f} {x[:, 1].mean():+8.3f} {len(x):6d}  late {late[:, 0].mean() if len(late) else 0:+8.3f}  median {np.median(x[:, 0]):+.3f}  typical value {np.median(x[:, 2]):.2f}")
