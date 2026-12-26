# one <1 h piece of the rl-step run (train_step.py from mc-s2: it31 plus one step from sets e1-e4)
cd /home/user/balatro
if [ -f runs/_rl/ppo/rl-step/ckpt.pt ]; then A=""; else A="--init runs/_rl/ppo/mc-s2.pt --bin runs/_rl/bin/jevlab-rl21 --seed-sets e4,e3,e2"; fi
OMP_NUM_THREADS=4 ~/rlvenv/bin/python scripts/rl/train_step.py rl-step $A --hours ${1:-0.95} "${@:2}" 2>&1 | tee -a runs/_rl/logs/rl-step.log | grep -v "^loaded" | cut -c1-600
