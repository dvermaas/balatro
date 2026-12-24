#!/bin/bash
# off_test.py settings on 4 one-thread processes: scripts/rl/off_par.sh DIR CKPT SCALE "setting" "setting" ...
cd "$(dirname "$0")/../.." || exit 1
D=$1; C=$2; S=$3; shift 3
printf '%s\0' "$@" | OMP_NUM_THREADS=1 xargs -0 -n 1 -P 4 ~/rlvenv/bin/python scripts/rl/off_test.py "$D" "$C" "$S" | grep --line-buffered "held-out +\|held-out -\|Error"
