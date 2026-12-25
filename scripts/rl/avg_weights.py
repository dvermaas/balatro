"""Average weight files of one network shape: avg_weights.py OUT.brlw A.brlw B.brlw ... (words equal in all files, the header, are kept)."""
import sys

import numpy as np

raw = [np.fromfile(f, np.uint32) for f in sys.argv[2:]]
assert len({len(r) for r in raw}) == 1, "different shapes"
same = np.all([r == raw[0] for r in raw], axis=0)
mean = np.mean([r.view(np.float32).astype(np.float64) for r in raw], axis=0).astype(np.float32)
out = np.where(same, raw[0], mean.view(np.uint32)).astype(np.uint32)
assert same[:6].all() and np.isfinite(out.view(np.float32)[~same]).all()
out.tofile(sys.argv[1])
print(f"{len(raw)} files, {(~same).mean():.3f} of the words averaged")
