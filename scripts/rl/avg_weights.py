"""avg_weights.py OUT.brlw A.brlw B.brlw ...: the mean of several checkpoints of one run (same shapes; headers and equal words are kept)."""
import sys

import numpy as np

raw = [np.fromfile(p, "<f4") for p in sys.argv[2:]]
bits = [r.view("<u4") for r in raw]
assert len({len(r) for r in raw}) == 1
same = np.all([b == bits[0] for b in bits], axis=0)
out = np.mean([r.astype(np.float64) for r in raw], axis=0).astype("<f4").view("<u4")
out[same] = bits[0][same]
assert np.isfinite(out.view("<f4")[~same]).all()
out.tofile(sys.argv[1])
print(sys.argv[1], len(raw), "files,", int((~same).sum()), "words averaged")
