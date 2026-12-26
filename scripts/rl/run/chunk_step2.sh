# one <1 h piece of the rl-step2 run (train_step.py): rl-step's state with the mean of it18-26 as the actor, KL 0.002 a step, momentum 0.9
cd /home/user/balatro
OMP_NUM_THREADS=4 ~/rlvenv/bin/python scripts/rl/train_step.py rl-step2 --hours ${1:-0.95} "${@:2}" 2>&1 | tee -a runs/_rl/logs/rl-step2.log | grep -v "^loaded" | cut -c1-600
