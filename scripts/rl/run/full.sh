# full strength (network + v77's round search): full.sh WEIGHTS SET START COUNT NAME
cd /home/user/balatro
S=$(python3 -c "print(','.join(open('docs/samples/cloud-lab/seeds-$2.txt').read().split()[$3:$3+$4]))")
RL_GAIN=1 JEVLAB_RLPOLICY=$1 runs/_rl/bin/jevlab-rl21 --seeds "$S" --arm F --jobs 4 --name $5 2>/dev/null | tail -1
echo "errors $(grep -c '"error"' runs/_policy_lab/$5/results.jsonl)"
