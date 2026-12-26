# one <1 h piece of the rl-nat run (train_step.py): goes on from rl-step2's iteration 38 with the natural gradient
cd /home/user/balatro
OMP_NUM_THREADS=4 ~/rlvenv/bin/python scripts/rl/train_step.py rl-nat --hours ${1:-0.95} --natural 10 --mu 0.03 --kl 0.003 --beta 0.8 "${@:2}" 2>&1 | tee -a runs/_rl/logs/rl-nat.log | grep -v "^loaded" | cut -c1-600
