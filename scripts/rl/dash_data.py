#!/usr/bin/env python3
"""dash_data.py OUT_DIR: the data files of the progress dashboard: its "Reinforcement learning" section and the versions.

    rl_tests.json  each step's result on c2k 0-449, in the order tried, plus v77
    rl_curve.json  held-out argmax wins at the checkpoints of the self-play runs
    balatro_lab_versions.json  one row per version and seed set: up to v77 from the repo, then LEARNED (the network in the full bot)
    rl_early.json  per iteration, wins among the sampled training games: the old judge's run and the new one's

The rows up to November 2026 come from docs/samples/cloud-lab/dash (their runs are gone); the rest from
runs/_policy_lab and runs/_rl/ppo. Upload each as an asset of the dashboard and point the dataset of the same name at it.
"""
import json
import math
import os
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
LAB = os.path.join(ROOT, "runs/_policy_lab")
PPO = os.path.join(ROOT, "runs/_rl/ppo")
OLD = os.path.join(ROOT, "docs/samples/cloud-lab/dash")

# key, label, who, lab run, note, the key it goes in front of
STEPS = [
    ("judge", "Learning with a better judge", "Policy alone", "c2k-judge17", "54,400 games of self-play with a judge that generalises.", "hybrid"),
    ("judge_rs", "Better judge, inside the full bot", "Policy alone", "c2k-judge23-rs", "73,600 games of self-play; with round search, so compare with v77 (full). Over all 4,000 test games: 2,795 wins against 2,511.", "v77"),
    ("gain", "Sees how much each joker helps", "Policy alone", "c2k-gain31-fast", "The network also gets, for every joker and planet card on offer, how much it would raise the best hand. 115,200 more games.", "hybrid"),
    ("gain_rs", "Sees how much each joker helps, inside the full bot", "Policy alone", "c2k-gain31-rs", "The same network with round search, so compare with v77 (full). Over all 4,000 test games: 3,225 wins against v77's 2,511.", "v77"),
    ("step_rs", "Learns from who won, not from the judge, inside the full bot", "Policy alone", "c2k-step9-rs", "The same network trained further in few, big steps that follow the final results of 6,400 games each. Over all 4,000 test games: 3,301 wins against 3,225 before.", "v77"),
    ("stepavg_rs", "The same after 26 steps, inside the full bot", "Policy alone", "c2k-stepavg-rs", "The average of the last nine versions of that training run. Over all 4,000 test games: 3,387 wins.", "v77"),
]
CURVES = [("rl-judge", "With the better judge", 0), ("rl-gain", "Seeing what jokers add", 73600 + 16000)]  # run, label, games it starts from
LEARNED = [  # version, what it is, {seed set: lab run}
    ("v77+RL", "The learned network makes the shop decisions, v77 plays the rounds", {"fresh 2000": "b2k-judge23-rs", "fresh 2000 (2nd)": "c2k-judge23-rs"}),
    ("v77+RL2", "The network also sees how much each joker and planet card raises its best hand", {"fresh 2000": "b2k-gain31-rs", "fresh 2000 (2nd)": "c2k-gain31-rs"}),
    ("v77+RL3", "The same network, trained further on who won each game instead of the judge's opinion", {"fresh 2000": "b2k-step9-rs", "fresh 2000 (2nd)": "c2k-step9-rs"}),
    ("v77+RL4", "The same training after 26 steps, the average of its last nine versions", {"fresh 2000": "b2k-stepavg-rs", "fresh 2000 (2nd)": "c2k-stepavg-rs"}),
]
RUNS = [("rl-cool", 6, "Old judge", 0), ("rl-judge", 0, "New judge", 0), ("rl-gain", 0, "New judge, sees what jokers add", 24),
        ("rl-step", 0, "Learns from who won", 56)]  # run, rows to skip, label, iterations before it
D3 = dict(iteration=24, run="d3", step_size="New judge, sees what jokers add", phase="warmup", games=16000, sampled_wins=10295, sampled_win_rate=0.6434, se=0.0038, mean_ante=7.145)  # off_gen.py d3


def rows_of(path):
    with open(path) as f:
        return [json.loads(l) for l in f if l.strip()]


def main(out):
    os.makedirs(out, exist_ok=True)
    tests = json.load(open(os.path.join(OLD, "rl_tests_2026-11.json")))
    for key, step, who, run, note, before in STEPS:
        r = rows_of(os.path.join(LAB, run, "results.jsonl"))
        first = set(open(os.path.join(ROOT, "docs/samples/cloud-lab/seeds-c2k.txt")).read().split()[:450])
        r = [x for x in r if x["seed"] in first and "won" in x]
        n, w = len(r), sum(x["won"] for x in r)
        lost = [x["ante"] for x in r if not x["won"]]
        tests.insert(next(i for i, t in enumerate(tests) if t["key"] == before), dict(
            order=0, key=key, step=step, who=who, games=n, wins=w, win_rate=round(w / n, 4), mean_ante=round(sum(x["ante"] for x in r) / n, 3),
            died_ante_1_4=sum(a <= 4 for a in lost), died_ante_5_7=sum(5 <= a <= 7 for a in lost), died_ante_8=sum(a >= 8 for a in lost), note=note, run=run))
    for i, t in enumerate(tests):
        t["order"] = i + 1
    curve = json.load(open(os.path.join(OLD, "rl_curve_2026-11.json")))
    for run, label, games in CURVES:
        for r in rows_of(os.path.join(PPO, run, "curve.jsonl")):
            if "eval_win" in r:  # measured before this iteration's games
                e = [x for x in rows_of(os.path.join(PPO, run, "lab", f"eval{r['iter']}", "results.jsonl")) if "won" in x]
                curve.append(dict(network=label, run=run, games_trained=games, heldout_games=len(e), heldout_wins=sum(x["won"] for x in e),
                                  heldout_win_rate=round(r["eval_win"], 4), heldout_mean_ante=round(sum(x["ante"] for x in e) / len(e), 3)))
            games += r["sampled_games"]
    early = [D3]
    for run, skip, label, before in RUNS:
        for it, r in enumerate(rows_of(os.path.join(PPO, run, "curve.jsonl"))[skip:]):
            w, n, ante = (r["win"], 6400, r["ante"]) if run == "rl-step" else (r["sampled_win"], r["sampled_games"], r["sampled_ante"])
            early.append(dict(iteration=before + it + 1, run=run, step_size=label, phase="warmup" if it + before == 0 else "ppo", games=n, sampled_wins=round(w * n),
                              sampled_win_rate=round(w, 4), se=round(math.sqrt(w * (1 - w) / n), 4), mean_ante=round(ante, 3)))
    early.sort(key=lambda r: ([x[2] for x in RUNS].index(r["step_size"]), r["iteration"]))
    lab = json.load(open(os.path.join(OLD, "lab_versions_v77.json")))
    for version, change, sets in LEARNED:
        for seed_set, run in sets.items():
            r = [x for x in rows_of(os.path.join(LAB, run, "results.jsonl")) if "won" in x]
            n, w, lost, m = len(r), sum(x["won"] for x in r), [x["ante"] for x in r if not x["won"]], sum(x["ante"] for x in r) / len(r)
            lab.append(dict(seed_set=seed_set, version=version, version_id="rust", change=change, games=n, mean_ante=round(m, 3),
                            se=round(math.sqrt(sum((x["ante"] - m) ** 2 for x in r) / (n - 1) / n), 3), wins=w, win_rate=round(w / n, 4),
                            mean_round=round(sum(x["round"] for x in r) / n, 2), died_ante_1_4=sum(a <= 4 for a in lost),
                            died_ante_5_7=sum(5 <= a <= 7 for a in lost), died_ante_8=sum(a >= 8 for a in lost)))
    for name, rows in (("balatro_lab_versions", lab), ("rl_tests", tests), ("rl_curve", curve), ("rl_early", early)):
        with open(os.path.join(out, name + ".json"), "w") as f:
            json.dump(rows, f, indent=1)
        print(name, len(rows), rows[-1])


if __name__ == "__main__":
    main(sys.argv[1])
