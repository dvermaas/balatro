# fast-play games on the 4,000 comparison seeds: e4k.sh BASE WEIGHTS NAME
cd /home/user/balatro
S=$(python3 -c "print(','.join(open('docs/samples/cloud-lab/seeds-e16k.txt').read().split()[-4000:]))")
JEVLAB_EXP=fast-play JEVLAB_RLORDER=dagger RL_GAIN=1 JEVLAB_RMDIRS=1 JEVLAB_RLPOLICY=$2 runs/_rl/bin/jevlab-rl21 --seeds "$S" --arm F --jobs 4 --name e4k-$3 2>/dev/null | tail -1
echo "errors $(grep -c '"error"' runs/_policy_lab/e4k-$3/results.jsonl)"; python3 scripts/lab/cmp.py $1 e4k-$3
