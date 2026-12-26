# CLAUDE.md

Bot that plays Balatro, started as a stress test for JEV (TypeSafe's typed System One model), plus a
local control panel for watching runs and comparing prompt versions. Everything is Rust, in the
`native/` workspace; the Python original (through v32, which the Rust bot matches seed by seed) is in
git history up to `4628654`. See README.md for setup.

## Status and direction (2026-12)

- **JEV is parked.** Both levers got stuck: the hand-written policy (v77, 62.7% / 62.9% in the lab) stopped
  improving, and JEV mostly went with the code's recommendations (the user's observation from the real-game
  runs), so it cannot add beyond them. JEV comes back once the bot has better behaviour to offer it. Until
  then the work is code-only (no JEV, no API key) in the simulator: `jevlab`, the lab method below.
- **Learning beat v77: 84.7% of the 4,000 test games (2026-12-26; b2k 84.6%, c2k 84.8%)**, v77 62.8%. A network makes every decision
  outside rounds, v77's round search plays the rounds: `RL_GAIN=1 JEVLAB_RLPOLICY=models/rl/step/rl-step-avg18-26.brlw jevlab ... --arm F` (without
  `RL_GAIN=1` every game errors at once). Trained by self-play (`scripts/rl/train_step.py`, before it `train_big.py`; `native/rlcore`, weights in `models/rl/`);
  what made it work: a critic that generalises (`rl-judge`, 69.9%), then inputs that say how much each joker or planet raises the build's
  typical best hand (`rl-gain`, `gain.rs`, 80.6%), then learning from the final results instead of the critic's opinion (`rl-step`: lambda 0.95,
  6,400 games per full-batch step; PPO at lambda 0.2 had stopped because the critic no longer pointed to more wins, `dir_test.py`). Before building an input, test it on recorded games with `scripts/rl/score_test.py` (it told the
  idea that worked from the one that did not; `off_test.py`'s estimate did not). The goal now is to push it further;
  the lab log's last RL entries and "Open ideas" hold every result and what is left. Re-valuing the options v77 already
  considers has been neutral many times over.
- **Progress dashboard** (the user checks it): claude.ai/code/artifact/a5f11200-8061-490e-b642-8845b21c8988;
  `scripts/rl/dash_data.py` writes its RL data files.
- The user is happy for this to run for days; mind their token budget (box time is cheap, agent turns are not).

## Commands

- Build: `export PATH="$HOME/.cargo/bin:$PATH"; cd native && cargo build --release` (rustup, stable MSVC;
  `~/.cargo/bin` may be missing from PATH). Binaries: `native/target/release/{jevbot,jevlab}`.
- Tests: `cd native && cargo test --release`. Most compare against fixtures and traces recorded from the
  Python bot in `runs/_port` (not in git; `JEV_PORT_DATA` overrides the path); without them those tests
  fail with "No such file". `fc_items` is slow (~2-9 min); `engine_replay` with `IGNORE="].id"`.
  Identity bar (v31 references, regenerated from v32's Python; docs/rust-port-guide.md "Reference data"):
  `bot_replay` 60/60, `fc_items` 2913/2916, `fc_packs` 2223/2224 (the misses are a known Jackdaw bug,
  followups.md), `engine_replay` 47/60 (the rest are known Jackdaw bugs). The references can no longer
  be regenerated, so a behaviour change makes them stale; check it with the lab instead.
  `kernel/tests/matches_reference.rs` pins the scorer to its original implementation.
- Lab (no JEV, free): `jevlab --set sim30-a --arm E|F --jobs 8 [--limit N]` (E = bot-forecast-long,
  F = bot-forecast-items); rows in `runs/_policy_lab/<name>/results.jsonl`. Experiments use `JEVLAB_EXP` flags
  (`native/bot/src/experiment.rs`) on the two fixed 2,000-seed sets, b2k and c2k (`docs/samples/cloud-lab/seeds-*.txt`),
  through `scripts/lab/chunk.sh BIN SET START COUNT NAME BASE EXP` (resumable; ~450 seeds per <1 h chunk on 4 cores;
  copy BIN out of `native/target` first) and `scripts/lab/cmp.py BASE NAME`. Screen on c2k 0-449, confirm on both
  full sets, judge by games won by only one side (docs/lab-lessons.md "How to experiment"). Current: v77, 62.7% /
  62.9% wins (b2k / c2k). `JEVLAB_TRACE=<dir>` writes
  every game's calls (and keeps the run dirs in $TMPDIR) and prints the first call that differs from
  `runs/_port/traces`.
- Sim games with JEV: `jevbot sim --set sim30-a --jobs 8` (recorded in `runs/sim/`; `--code-jev` for no
  JEV, recorded in `runs/sim_smoke/`). Seed sets live in `native/bot/src/benchmark.rs` (sim30-a, sim60-a,
  gap4-a, bench30-a, ...).
- Sim games need the game's localization in `runs/_loc` (`jevbot extract-loc`, or `$BALATRO_LOC_DIR`).
- Profiling: `JEV_PERF=1` prints coarse timers. For function-level profiles build with
  `CARGO_PROFILE_RELEASE_DEBUG=line-tables-only` and run `jevlab` under `perf record -g`.
- Layout: `native/{bot,kernel,simcore,rumbot,pycompat,typesafe}`, `mods/`, `docs/`, `runs/`,
  `scripts/launch_fast.cmd`.
- Panel: `native/target/release/jevbot panel` → http://127.0.0.1:8765 (`--backend rumbot` for the
  sim, `--code-jev` for no JEV), or `preview_start` with the `jev-panel` config in
  `.claude/launch.json`. **Rebuild and restart it after any `.rs` change**; `native/bot/panel.html`
  is re-read per request (just reload the page).
- Game: close Balatro, run `scripts/launch_fast.cmd` (sets `BALATROBOT_FAST=1`, `BALATROBOT_AUDIO=1`;
  the user wants shaders and music on, so don't add `NO_SHADERS`/headless). Health check:
  `curl -X POST 127.0.0.1:12346 -d '{"jsonrpc":"2.0","method":"health","id":1}'`.
- Panel API: `GET /api/live?since=<event id>`, `/api/runs`, `/api/runs/<run_id>`, `/api/prompts`,
  `/api/benchmark`; `POST /api/{run,pause,step,abandon,settings,benchmark}`.

## Architecture

- `jev_bot::JevBot::step()`: fetch gamestate → `on_<state>` handler → `query()` one JEV `Choice`
  over code-built options `{key: (description, (rpc_method, params))}` → `act()`.
  Single-option decisions skip JEV (`forced`). Unknown states are transitional: sleep and poll.
- `hands.rs` builds candidates; `prompts.rs` holds every string JEV sees; `strategy.rs` holds
  code-level policy (auto-use planets, xMult jokers rightmost via `rearrange`, joker role/synergy
  tags, interest). `step()` runs `strategy::auto_action()` before asking JEV. `decisions/` holds the
  handlers (play, shop, booster); `forecast*.rs` the shop and item forecasts (rollouts on rumbot via
  `simcore`); `jev_kernel` scores every play subset.
- Backends implement `iface::Game`: `balatro::Balatro` (BalatroBot JSON-RPC) and `engine::RumbotGame`
  (rumbot behind a BalatroBot-shaped view, `engine/view.rs`, card text in `simtext.rs`).
- Benchmark: `benchmark.rs` holds fixed seed sets (`NAME` = active); the panel's Benchmark button plays
  them (stops early after 10 seeds if the version trails the best finished one by >2 paired SE), then
  the bot pauses. Runs carry `summary.benchmark`; compare versions in the Benchmark tab. Keep the seed
  list fixed; change `NAME` if you ever change it.
- `recorder.rs`: one dir per run (keyed by seed) under `runs/`; the prompt version is
  `recorder::bot_version`, the sha1 of `src/**/*.rs` in `native/{bot,simcore,kernel,rumbot,pycompat}`.
  Snapshots in `runs/_prompts/`.
- `analytics.rs`: metrics derived from `decisions.jsonl`, cached by mtime.
- Simulator fidelity: README "How faithful is the simulator?" explains the three levels:
  1. vanilla Balatro;
  2. the modded game we play (SMODS + BalatroBot), which is the reference;
  3. rumbot-sim (Jackdaw, the Python engine, until the Python removal).

## Cloud sessions

- The container can be wiped without warning: everything outside git goes (runs/, native/target, Python venvs).
  Keep finished lab rows in git with `scripts/lab/stash.py save NAME` (to `docs/samples/cloud-lab/rows/`;
  `stash.py restore` brings them back) and checkpoints in `models/rl/`. Commit and push after each result.
- Sim games need `runs/_loc/en-us.lua` (the game's text, never committed); without it every game panics in
  `simtext::loc`. After a wipe run `python3 scripts/lab/rebuild_loc.py`: it rebuilds the file from the card text in our
  saved lab rows (seconds; v77 games replay row for row on it). Don't ask the user for the real file unless JEV games
  are planned: Spectral cards, legendary jokers, skip tags and a few vouchers carry our own wording.
- 4 cores, no GPU; background tasks stop after 2 h, so split lab runs into chunks (~150 seeds an hour with the
  round search) and pin the binary in `runs/_rl/bin/`. The RL scripts need torch, numpy and scipy in
  `~/rlvenv`: run `scripts/rl/setup_env.sh` (conda-forge's CPU build, 30 s; PyPI's torch pulls 3 GB of GPU libraries at 0.3 MB/s).
- `JEVLAB_EXP=fc-salt=S` replays v77 with other rollout luck (its self-disagreement is the noise floor of a
  paired comparison).

## Gotchas

- BalatroBot serialises empty Lua tables as `[]`, not `{}`; use `hands::_d()` (or `gs::area`) before reading a dict.
- `gs["cards"]` (the draw pile) is in exact draw order: the next draws are its last entries. Never
  send its order to JEV (that's seeing the future); only order-free aggregates like suit/rank counts.
- Plain cards have label `"Base Card"`; build names from `value.rank`/`value.suit` (`describe()`).
- BalatroBot handles one request at a time. If something blocks the game (an overlay pauses it),
  every call hangs; the 60 s client timeout makes the panel pause with a hint.
- Any edit under `native/{bot,simcore,kernel,rumbot,pycompat}/src` is a new prompt version: update
  `VERSION_NOTE` in `prompts.rs`, and avoid stray edits mid-experiment.
- Speed-only changes must leave games identical seed by seed: run both lab arms on the same seeds with
  `JEVLAB_TRACE` before and after and compare the call logs and every run's `decisions.jsonl`
  (ignore card ids, timings, `prompt_version`). Every mismatch so far was a real bug.
- A change that only acts under some bosses can only change the games that meet them: run those seeds alone
  (`scripts/lab/subset.py`) and splice the rows into the baseline (`splice.py`) instead of replaying 4,000 games.
- Never delete `/tmp/plab_*` while a lab run is going: jevlab keeps each game's run dir there, and the game errors.
- Caches must be per game (thread-local, reset at `start`), never process-wide: `jevlab` and
  `jevbot sim` run games on threads, and a shared cache made results depend on the other games.
- Rust floats must match the old Python bit for bit where they reach JEV or a record: keep the order
  of float operations, and use `pycompat` for formatting, rounding and `random.Random`.
- `.env` holds `JEV_API_KEY`; never print it. HTTP 402 from TypeSafe = org has no usable credits.
- Don't poll running processes or games in loops (repeated status checks, sleeps): wait for them to finish, or run them in the background and check once.
- Mods live outside the repo in `%APPDATA%\Balatro\Mods`. `mods/jev_tweaks` is the source of truth
  for our mod; copy it there after editing and restart the game. BalatroBot has a local patch in
  `endpoints/start.lua` (viewed_back nil guard) that an update would overwrite.
- More BalatroBot patches (copies plus `.orig` in `mods/balatrobot-patches/`; copy them back over
  `Mods\balatrobot\src\lua` after a BalatroBot update): `cash_out.lua` waits for the game's queued events
  (without it, fast clients got last round's payout and a shop from before tags applied), `buy.lua` counts
  slots like the game does (Negative jokers fit full slots), and `gamestate.lua` reports `state.forced` (Cerulean Bell).
- Balatro's patched Lua source is dumped to `%APPDATA%\Balatro\Mods\lovely\dump`: read it to
  understand game behaviour. Logs: `Mods\lovely\log`.
- Sim fidelity: the reference is the modded game's Lua in `Mods\lovely\dump` (SMODS rewrites some
  functions, e.g. Crimson Heart, card-limit draws, xMult rounding), not vanilla. Fix rumbot in
  `native/rumbot` and note it in `VENDORED.md`, citing the Lua line. A sim change is a new sim
  baseline: lab or benchmark numbers from before it aren't comparable. The Jackdaw-mirroring rumbot
  flags (`fool_always_usable`, `pack_ignores_played`, `jackdaw_unmarked_jokers`,
  `jackdaw_card_pay_unseen`) keep v27 identity; dropping them is a behaviour change.
