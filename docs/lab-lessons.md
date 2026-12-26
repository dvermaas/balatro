# What the lab taught us (v27 → v77)

Cloud sessions ran a few hundred policy-lab experiments: the bot with CodeJev in place of JEV (it takes the top-ranked
option), arm F, on the rumbot simulator, so code only and free. This page keeps the conclusions, newest at the end of
the log below; one row per experiment is in [samples/cloud-experiments.json](samples/cloud-experiments.json), one row
per version and seed set in [samples/cloud-versions.json](samples/cloud-versions.json), early numbers in
[policy-lab.md](policy-lab.md), and games in [samples/cloud-lab/](samples/cloud-lab/). The tooling is in
[scripts/lab/](../scripts/lab) (see "How to experiment").

## Where it got to

Win rate over both fixed 2,000-seed sets (b2k + c2k, `samples/cloud-lab/seeds-*.txt`), code only:

| Version | What it added | Wins | Mean ante |
|---|---|---:|---:|
| v31 | planets, Verdant Leaf, a 1-SE auto-buy bar (200 fresh seeds) | 20% | 6.68 |
| v44 | boss rules and joker-text fixes (v36-v44); the first 2,000-seed sets | 18.1% | 6.54 |
| v48 | blind skips for tags that give a free joker or $25 (v45-v48) | 25.1% | 6.63 |
| v52 | 64 forecast rollouts per option (was 16) | 31.0% | 6.74 |
| v55 | play now unless a discard clearly beats it (v53: a learned value tail) | 42.2% | 7.18 |
| v60 | forecast rollouts that shop (v56-v59: joker order, scorer fixes, real-game sync) | 48.6% | 7.30 |
| v63 | learned joker values in the shop, packs and editions (v61-v63) | 55.0% | 7.33 |
| v64 | the round search: each first move played out to the end of the round | 57.3% | 7.44 |
| v69 | the search's scorer per state, Bell/Hook, Verdant Leaf's sale, Dagger, clearing plays (v65-v69) | 59.5% | 7.45 |
| v70 | six overrated vouchers never bought | 60.1% | 7.45 |
| v71 | Pareidolia in the scorer (every card a face card) | 60.3% | 7.46 |
| v72 | an ante-8 blind skipped for a Boss Tag against Violet Vessel | 60.7% | 7.45 |
| v73 | Amber Acorn's shuffled jokers put back in the best order | 61.5% | 7.45 |
| v74 | played cards ordered for the best score before each play | 62.4% | 7.47 |
| v75 | joker order at every round's start; Luchador sold at the ante-8 boss | 62.5% | 7.47 |
| v76 | hands classified with Four Fingers, Shortcut and Smeared Joker | 62.7% | 7.48 |
| v77 | rules correctness: Stone cards, The Arm, The Soul, Wraith (no harm, for the real game) | 62.8% | 7.48 |
| v77+RL | a network trained by self-play makes every decision outside rounds (`models/rl/judge/it23.brlw`); v77 plays the rounds | **69.9%** | 7.33 |
| v77+RL2 | the same, the network also sees how much each joker and planet raises the build's typical best hand (`models/rl/gain/it31.brlw`, `RL_GAIN=1`) | **80.6%** (80.0 / 81.3) | 7.64 |
| v77+RL3 | the same network, trained further in big steps along who won instead of the critic's opinion (`models/rl/step/rl-step-it9.brlw`, `RL_GAIN=1`) | **82.5%** (82.3 / 82.8) | 7.72 |
| v77+RL4 | the same run after 26 steps, the mean of the last nine weights (`models/rl/step/rl-step-avg18-26.brlw`, `RL_GAIN=1`) | **84.7%** (84.6 / 84.8) | 7.74 |

(v59 changed the simulator, so numbers before and after it are not strictly comparable.)

Where v69 loses (4,000 games, 1,621 losses): antes 1-4 171, ante 5 120, ante 6 254, ante 7 411, ante 8 665. A third
of the late losses end within 80% of the target. The ante-8 bosses kill Violet Vessel 52% of the runs that meet it,
Crimson Heart 17%, Verdant Leaf 14%, Amber Acorn 9%, Cerulean Bell 8%; Violet Vessel (313) and Big Blind (153) are the
top killers overall. Joker slots are full in ~95% of late losses: what is left is mostly build strength.

What moved the number, in short:
- **Fixing what a measurement got wrong** (v28-v31 forecasts, v36-v44 boss rules and joker text, v58 scorer, v66
  search scorer): the forecast is a good judge of whatever it is asked, so most wins came from asking it right.
- **Noise was deciding**: 16 rollouts picked wrong buys; 64 fixed it (v52). More than 64 has not helped since.
- **What the rollouts cannot see** was carried by learned values (v53 tail, v61-v63 joker and edition priors) and by
  blind skips for a free joker (v45-v48); longer horizons (4, 8 bosses) made things worse.
- **In-round search** (v64, then v66-v69) beat every hand-written play rule, which it complements rather than replaces.
- **Reading traced games** found the bugs that rules of thumb never would (Hieroglyph, Misprint, Raised Fist,
  Ceremonial Dagger, Banner in the search).
- What never worked: heuristic nudges on top of the forecast, money rules (interest floors, rerolls, spending out),
  more forecast compute past 64, Pair commitment, and most extra skip tags.

## What worked first (v28-v31): fixing what the forecast measured wrong

The shop forecast (play the next 3 bosses with the build frozen, compare blinds cleared against
buying nothing) is a good judge of whatever it is asked about. Every gain came from a place where it
measured the wrong thing or was never asked:

1. **Planets (v28, +0.31 ante, wins doubled).** `jokers.gain` kept each sample hand's play fixed, so a
   planet for a hand we did not play yet was worth 0, and small sure gains never cleared the 2 SE bar.
   v27 had gained ~3 levels by ante 6; v28 ~9.
2. **Verdant Leaf (v30, 27 → 29 wins of 200).** The bot never sold a joker to lift it, and Jackdaw never
   modelled the lift.
3. **The auto-buy bar (v31, +0.23 ± 0.10 over 320 seeds).** 2 paired SEs at 16-24 rollouts rejected
   real gains of +0.3 to +0.9 blinds. 1 SE is the optimum (1.5 and 0.5 are worse).

## What did not work early on (v27-v35), and why

- **Heuristic nudges on top of the forecast** (xMult or scaling credit, engine credit and protection,
  discard commitment to a hand, suit tarots by measured value, Mouth first plays, tag skips): flat or
  worse every time. Where the forecast and a rule of thumb disagree, the forecast is usually right for
  this bot. Example: engine credit made engines form 4x as often, but they did not score, because the
  bot does not play to exploit them.
- **More forecast compute** (32/48 rollouts, 4-boss horizon, joker-aware discards inside rollouts,
  forecasts that keep shopping): flat or worse. Better forecasts move every option alike.
- **Money rules** (more rerolls, late spending, interest guard, future-value vouchers): flat or worse.
  Money is not the bottleneck; v31 spends hard early and that is fine.
- **A learned value of shop states**: from ~700 games, summary features explain 6-17% of the outcome
  within an ante and joker identities overfit. At this data size the future is mostly luck.
- **The 5k-games dataset as training data** (money, jokers and hand levels at each ante's first shop):
  a win model trained on its 5k teacher games ranks our games about as well as one trained on our 712
  (AUC 0.57-0.63 vs 0.53-0.65 at antes 3-7); training on both is no better. Our own model does improve
  with more of our games (ante 4-6 AUC: 142 games 0.55, 284 games 0.60, 569 games 0.63), so more of our own
  games would help a little per doubling; the teacher's games add nothing on top.
- **1,000 fresh Rust-lab games** (v32 Rust, arm F, `JEVLAB_SNAPS=1`; 16.1% wins, mean ante 6.39;
  `samples/cloud-lab/v1000-snaps.jsonl.gz`, script `samples/cloud-lab/vcurve.py`). Held-out AUC of P(win)
  from the first shop of an ante, by training games (~100 / 190 / 380 / 760): ante 5 0.51 / 0.53 / 0.61 /
  0.66, ante 7 (rich features) 0.55 / 0.57 / 0.62 / 0.68; antes 3-7 end at 0.57-0.68. Still climbing about
  +0.05 per doubling, so a 4,000-game run would likely reach ~0.70-0.75. Rich features (every hand's level
  and play count, deck, enhancements, hand size) add ~0.02-0.03 at antes 4, 6 and 7. Open: whether such a
  model separates shop options from the same position, which is what a decision needs.
- **5,000 games** (the 1,000 above + 4,000 more, `samples/cloud-lab/v4k-snaps.jsonl.gz`; 16.7% wins).
  Held-out AUC at ~480 / 960 / 1,900 / 3,800 training games, simple features: ante 3 0.51 / 0.54 / 0.56 /
  0.59, ante 5 0.57 / 0.61 / 0.65 / 0.68, ante 7 0.58 / 0.64 / 0.69 / 0.70. The gain per doubling falls to
  +0.02-0.03: the ceiling for these features is near 0.70-0.72 at antes 5-7 and ~0.6 at antes 3-4 (early
  outcomes are mostly the luck still to come). A weighted sum (logistic regression, rich features) is as
  good as boosted trees: 0.62 / 0.65 / 0.69 / 0.71 / 0.71 at antes 3-7, so it is cheap to put in the bot.
  What it values at antes 4-6 (per SD, correlation not cause): hand size +0.26, editions +0.20, money
  +0.20, Pair level +0.15, Stuntman, Spare Trousers, Burglar, Photograph, Runner, Baseball Card, Castle;
  against: hands already played at the ante (a struggling build), Turtle Bean, Diet Cola, Shoot the Moon,
  Sixth Sense, Cloud 9.
- **That model as the forecast's tail value** (`JEVLAB_EXP=value-tail=W`, `native/bot/src/value_model.rs`):
  each rollout scores blinds cleared + W x P(win) x blinds left at its end. Pooled sim60-a + 200 fresh
  seeds (none in the training games): W = 0.5 -0.02 +- 0.06 ante (49 vs 51 wins), W = 2 -0.12 +- 0.07 (51
  vs 51); W = 1 on sim60-a -0.20 +- 0.14. It changes decisions (Mercury buys up) but not outcomes: a model
  that ranks whole games at AUC 0.7 does not separate shop options from one position, which differ by far
  less than two random games do. Rows: `samples/cloud-lab/value-tail.jsonl.gz`.
- **Red Deck advice vs our games** (5,000 lab games, ante 5): Castle wins 32% when held (all runs 18%), so
  the advice agrees there, but the bot holds it in only 2.3% of runs; the discard jokers (Mail-In Rebate,
  Faceless, Hit the Road, Burnt, Trading Card, Yorick) are held in under 1% each. Burglar (34%) and Green
  Joker (24%), which the advice says to avoid on Red, are among our best: this bot gets more from hands
  than from discards.
- **Why the bot skips Castle and the discard jokers** (200 fresh seeds traced; `samples/cloud-lab/castle_why.py`,
  `discards.py`): the bot uses 1.8 of its 4 discards a round (0.9-1.0 at antes 2-3; none at all in 35% of
  rounds), because it plays as soon as a hand clears and discards only when behind. The forecast's simulated
  play (`simcore` `Policy::decide`) has the same rule, so a discard joker barely grows in its rollouts: on a
  free slot it scores +0.00 blinds vs buying nothing, and as a swap (most offers come with full slots) it
  loses to the joker sold (Mail-In Rebate -1.19, Faceless -1.08, Trading Card -1.11, Burnt Joker -1.02,
  Castle -0.45). Offers per game: Mail-In 1.0, Faceless 1.0, Castle 0.3, Trading Card 0.3, Hit the Road
  0.2, Burnt Joker 0.2; bought: Castle 8 of 58, Mail-In 4 of 203, Burnt Joker 0 of 35. The forecast is
  right for how the bot plays; the play leaves free discards unused.
- **Free discards** (`JEVLAB_EXP=free-discard`; `simcore::free_discard`, used by the bot's `decisions::play` and
  the rollouts' `Policy::decide`): before a play, spare cards a held joker pays for are discarded (Castle's
  suit, Mail-In Rebate's rank, Jacks, 3+ face cards, Burnt Joker's hand, Yorick), and Trading Card cuts the
  round's first discard to one card; skipped with Green Joker, Ramen, Delayed Gratification or Banner. The
  rollouts take them (46,537 in one game), yet the forecast still rates these jokers below skip (16 seeds:
  -0.84 -> -0.96 blinds) and buys about as many. Pooled 260 seeds: +0.01 +- 0.03 ante, 48 vs 51 wins; 25 games
  changed, 13 better, 12 worse. Two reasons: most of these jokers pay money, which the frozen-build forecast
  values at zero (rollouts never shop), and the scoring ones (Castle, Hit the Road) grow too slowly inside a
  3-boss horizon to beat the joker a swap would sell. Rows: `samples/cloud-lab/free-discard.jsonl.gz`.
- **Money in the forecast** (`JEVLAB_EXP=money-tail=W`): rollouts never shop, so money and prices counted for
  nothing; each rollout alive at its end adds W x blinds per dollar x money (blinds per $ from 5,000 games with
  build controls: 0.10 at ante 2, 0.07 at 3, 0.04 at 4-5, 0.03 at 6, 0.02 at 7, 0.01 at 8). W = 0.5 on 260
  seeds: -0.07 +- 0.06 ante, 46 vs 51 wins (91 games changed). Dropped; W = 1 and 2 were stopped unfinished.

## Experiment log, v36 onward (Rust lab, roughly in order)

- **Audit of predictions** (`samples/cloud-lab/audit.py`, 6,923 plays in 200 traced games): 1.1% of plays
  scored under 2/3 of their estimate, but 27% under Cerulean Bell. Cloud 9 (34%) was a parse bug; Seltzer
  plays scored over 1.5x their estimate 69% of the time (another parse bug); Misprint, Hit the Road, Madness,
  Pareidolia and Mime are underestimated (not modelled), which costs play choice, not the forecast.
- **v36, Cerulean Bell:** the game adds the forced card to every play (cut to 5 cards), and the bot did not know
  which card it was: a planned Straight scored 11,664 against an estimate of 393,120. The view marks the card
  and plays keep it. Of 108 seeds from the 5,000 games that died to Cerulean Bell, 47 now win (it killed ~2%
  of all runs). 260 seeds: no game changes before ante 8, wins 51 -> 53.
- **v37, joker text:** "(Currently $4)" (Cloud 9) was read as +4 Mult; Seltzer's "for the next 10 hands" as
  "retrigger 10s". 260 seeds: -0.004 +- 0.032 ante, 55 vs 53 wins.
- **v38, Verdant Leaf bait:** its ante-8 deaths are near misses (95-98% of the target) after selling a real
  joker; before it the bot now buys the cheapest sellable joker when a slot is free and sells that. Slots are
  almost always full by ante 8 (4 of 128 Leaf-death seeds), so it rarely applies (3 of 128 now win).
- **Boss death rates when faced** (200 traced games): Violet Vessel 83%, Crimson Heart 47%, Verdant Leaf 39%,
  The Serpent 25%, Cerulean Bell 20% (before v36), The Plant 19%, The Eye 17%; most bosses 2-8%.
  On 2,000 fresh seeds (v38, `samples/cloud-lab/b2k-v38-snaps.jsonl.gz`, `bossrate.py`): Violet Vessel 78%,
  Crimson Heart 43%, Verdant Leaf 38%, The Serpent 28%, Cerulean Bell 22% (after v36), The Wall 21%, The Mouth
  18%, Amber Acorn 14%, The Water 14%, The Eye 13%; the rest 3-13%.
- **v39, The Serpent:** it tops the hand up with exactly 3 cards after any play or discard, whatever room there
  is (as in the game), so a one-card discard grows the hand by 2. Until a play clears, the bot and the rollouts
  discard the lowest card outside the best play, one at a time. 2,000 seeds: Serpent deaths 62 -> 15 (28% ->
  7%), +0.033 +- 0.011 ante, 345 vs 337 wins (`b2k-v39-snaps.jsonl.gz`); 260 seeds vs v37: +0.015 +- 0.035.
- **v40, The Mouth's lock:** the game scores only the round's first hand type, but every type played (even one
  that scored 0) counts as played this round, and the bot allowed any played type: after one off-type play it
  kept playing that type for 0 and called it a sure clear. The bot remembers the first type; the rollouts use
  the game's lock. Alone it rescues nothing (an off-type play scores 0 either way): 2,000 seeds -0.011 +- 0.007.
  (The earlier note that later off-type plays were "deliberate card cycling" was wrong.)
- **v41, The Mouth's first play:** each hand type in the bot's plays is valued as its best play now + (hands left
  - 1) x its expected best score in a fresh deal (16 order-free samples of the draw pile); the bot leads with
  the best. 88 Mouth-death seeds: 27 get past it, 11 win. 2,000 seeds vs v40: +0.019 +- 0.007 ante, 356 vs 346
  wins, Mouth deaths 87 -> 70 (`b2k-v41-snaps.jsonl.gz`). The Python arms that only allowed frequent types
  (`bot-mouth60/80`) lost because they ignored what each type scores.
- **The Eye plan (dropped, lab flag `eye-plan`):** the same valuation for The Eye (no hand type twice in the
  round): each type is its best play now + (hands left - 1) x the expected best of a fresh deal without that
  type and the types already used. 2,000 seeds vs v41: -0.007 +- 0.004 ante, 352 vs 356 wins, Eye deaths
  54 -> 62. Unlike The Mouth, The Eye's plays already lead with the biggest hand, and saving a strong type
  for later wastes it when the later deals can't make it; the greedy order is better.
- **v42, Misprint:** its exported effect is only "+" (the real game's too, v16 note), so the scorer counted 0:
  37% of the 632 plays holding it in 200 traced games scored over 1.5x their estimate (without Misprint only
  78 of 5,943 plays did). It now counts its average +11.5 Mult. 2,000 seeds vs v41: +0.015 +- 0.013 ante,
  350 vs 356 wins (neutral; 314 games changed). Kept as a correctness fix.
- **v43, Raised Fist:** the scorer took the lowest held value with Stone cards as 0 (any held Stone zeroed it)
  and ignored Mime and the card's Red Seal (the Mime plays the audit flagged: 19 of 40 over 1.5x). It now
  mirrors rumbot's `lowest_held`. 2,000 seeds vs v42: +0.005 +- 0.008 ante, 347 vs 350 wins (neutral). v42+v43
  vs v41: +0.019 +- 0.015 ante, 347 vs 356 wins. Estimate errors this size barely change outcomes: the best
  play is usually the same, and most fixes only move the "clears" check.
- **Late interest floor (dropped, lab flag `late-floor=N`):** 1,127 of 2,000 runs die at antes 5-7, mostly near
  misses (80-100% of the target: 521), and the bot enters those shops with ~$36 because it keeps a $25 floor
  for loose buys, rerolls and strong vouchers all game. Dropping the floor $5 per ante after 4 ($20/$15/$10/$5):
  2,000 seeds vs v43 +0.009 +- 0.013 ante, 340 vs 347 wins (523 games changed). Spending the reserve late buys
  nothing that matters; the sure (forecast > 2 SE) buys already ignore the floor.
- **v44, Hieroglyph and Petroglyph never bought:** v43 bought Hieroglyph (-1 ante, -1 hand every round) in 605 of
  2,000 games. The forecast applies it as ante - 1 and counts blinds cleared over 3 bosses, where easier blinds
  look like a gain; a win needs that ante again with a hand fewer to the end. 2,000 seeds vs v43: 367 vs 347
  wins (z = 1.77), +0.023 +- 0.018 ante; the 605 Hieroglyph games won 135 instead of 115. The same kind of bias
  hits any item whose cost falls after the horizon. Fresh 2,000 seeds: 359 vs 352 wins (z = 0.60); pooled 4,000:
  726 vs 699 wins (z = 1.66). (Mean ante is no fair measure here: Hieroglyph itself lowers the ante reached.)
- **v45, skipping blinds for tags:** the lab's code-top-option JEV always plays, so the
  lab bot never skipped a blind. Skipping a Small/Big blind at antes 1-3 for an Investment, Negative or Rare Tag
  (fresh 2,000 seeds vs v44): **428 vs 359 wins** (only-one-side 154/85, z = 4.46), mean ante -0.073 +- 0.035:
  ante-1 deaths 36 -> 80, every later ante fewer. Adding Polychrome, Charm, Buffoon, Double, Orbital, Coupon,
  Voucher and Economy: 369 vs 359 wins, mean ante -0.72 (a skip costs a cash-out and a shop; most tags don't
  pay for that). rumbot's tags follow the game (Rare/Uncommon put a free joker in the shop, edition tags make
  the next shop joker free, Investment pays $25 at the boss cash-out).
  Variants (same seeds): from ante 2 only 406 wins (ante-1 deaths back to 36, but less gain); Investment only
  404 (z = 3.96, +0.030 ante); Negative + Rare only 388 (z = 2.31). The parts add up (+45 and +29 ~ +69).
  Confirmation on the first 2,000 seeds: 391 vs 367 wins (z = 1.58), mean ante -0.124 +- 0.034; pooled 4,000:
  819 vs 726 wins (only-one-side 281/188, z = 4.3). The cost is ante-1 boss deaths (25 -> 62), ~30 of them with
  no joker: both ante-1 blinds skipped means no shop before the boss.
- **Tag sweep (each tag added to v46's skip list, fresh 2,000 seeds, v46 = 431 wins):** Polychrome 472 (z = 3.45,
  +0.050 +- 0.021 ante: a free Polychrome joker, like the Negative Tag; first seed set 433 vs 396, z = 3.23);
  Foil 476 (z = 4.09); Holographic 466 (z = 3.16); Uncommon 426, Orbital 424, Economy 422, Double 412. Foil does
  as well as Polychrome: the gain is the free shop joker an edition tag gives, more than the edition.
- **v47, edition tags:** Polychrome, Holographic and Foil together, 2 x 2,000 seeds vs v46: 515 vs 431 and 461 vs
  396 wins (z = 4.83, 3.92), +0.155 +- 0.035 and +0.180 +- 0.032 ante; ante 5-7 deaths ~100 fewer on each set.
  On top of v47 (515 wins) every other tag tried loses: Standard 507, Garbage 506, Meteor 505, Coupon 504, Handy 503,
  Speed 502, Top-up 502, Buffoon 497, Charm 495, Ethereal 495, Voucher 488, D6 487, Juggle 477, Boss 464. The
  sweep covered every tag; v47's six (a free joker or $25) are the ones worth a skip.
  Why it pays: at ante 5 the bot holds as many jokers as without skips (5.07) but twice the editioned ones (0.73 ->
  1.36): skips trade a shop the cautious shop logic barely uses for joker quality it rarely finds otherwise.
  How late (`skip-max`, v47 = ante 3): up to ante 2 491 wins, 4 525 (z = 0.79), 5 515. **v48** skips through ante 4:
  first seed set 478 vs 461 (z = 1.37), pooled z ~ 1.5, mean ante flat. Hone / Glow Up (more editions in later
  shops) bought in 358 games: 507 vs 515 wins; it is the free early edition joker that pays, not editions later. A skip pays only for a free joker or $25; packs, rerolls and coupons don't cover the lost
  cash-out and shop. (The sim's view names tag_skip "Skip Tag" (tables.json); the game's is "Speed Tag".)
- **Real game vs rumbot (v50, 2026-10-19, `jevbot play --lab` + `sync_check.py`, docs/real-game-sync.md):** 7 seeds
  (RZSTXX2S G6MTPMNN Q5RLLNT9 XKJN7TMN DUQVNM87 FAXCVJ5M D424YXQH) play identically on the real game and on rumbot,
  state by state, after three BalatroBot patches (`mods/balatrobot-patches/`): `cash_out` now waits for the game's
  queued events (a fast client was paid last round's total and saw the shop before tags applied, so the tag
  skips' free jokers could be missed in the real game), `buy` counts slots like the game (Negative jokers), and
  `gamestate` reports Cerulean Bell's forced card (v36 only worked on rumbot before). v50 fixes the one bot-side
  split: a tag-freed joker's cost 0 read as extra sell value in forecasts.
- **Forecast compute, retested on 2,000 seeds (lab flags `fc-n`, `fc-bosses`; v48 = 525 wins):** 32 rollouts per
  option instead of the lab's 16: **576 wins** (z = 2.50), +0.076 +- 0.032 ante, 1,024 games changed. A 4-boss
  horizon: 520 (neutral). The 2026-10-16 "more compute does not help" came from 128-200 seeds; with 16 rollouts
  the forecast's noise picks wrong buys. (Production plays 24 rollouts within a 4 s budget.) First seed set:
  585 vs 478 wins (z = 5.0), +0.112 +- 0.032 ante; pooled 1,161 vs 1,003.
  64 rollouts (second seed set): 635 wins (16: 525, 32: 576; 64 vs 32 z = 2.84), 9.2 s a game (16: 3.8, 32: 5.5).
  128 rollouts (first 1,000 seeds): 308 vs 326 wins for 64, no better. **v52** plays 64 everywhere (production was 24
  within its 4 s budget, the lab 16), so lab numbers from v52 on are not comparable with earlier ones. 128 rollouts
  hit a crash (2 of 1,000 games): a tarot targeting the best/held card with every hand card debuffed aborted the
  rollout twice (Python fell back to Jackdaw there); **v51** makes it wait instead (400 of 400 games unchanged).
  v52 on the first seed set: 605 vs 478 wins for v48 (z = 5.8), 605 vs 585 for 32 rollouts (z = 0.97).
- **On v52 (64 rollouts; second seed set, v52 = 635 wins):** up to 5 rerolls a shop (was 2): 615 wins (z = -1.77);
  rerolls only went 8.51 -> 8.58 a game, the interest floor binds first.
  Swaps over the 4 weakest jokers (was 2): 622 wins (+0.037 +- 0.019 ante, z = -0.74).
  The pack Picker with 4x samples (48 synthetic hands, 96 planet deals): 630 wins (z = -0.30). The forecast's
  rollout count was the noise that mattered.
  Auto-buy bar 0.5 SE (was 1): 630 wins (-0.042 +- 0.027 ante); 2 SE: 566 wins (z = -3.23). 1 SE stays.
  Value tail 0.5 (lost at 16 rollouts: -0.02 ante): 659 wins (z = 1.39, +0.018 +- 0.017 ante); first seed set 640
  vs 605 (z = 2.10); pooled z ~ 2.45. **v53** makes it the default (production too). A less noisy forecast let a
  learned value past the horizon help where it had hurt.
  Weight 1.0: 648 vs 658 wins (z = -0.81); 0.5 stays. v54 (Cerulean Bell discard fix + rumbot forced-card fix):
  all 2,000 games of the second seed set identical to v53.
  Money tail 0.5 retested on v54: 644 vs 659 wins (z = -1.02); money is still not the bottleneck.
  Uncommon Tag skips retested on v54: 648 wins (-0.088 +- 0.023 ante). Where v54 dies (second seed set): ante 1 85
  (v44 36: Big 29, boss 54; 31 with no joker), ante 8 377 (Violet Vessel 128, Crimson Heart 77, Verdant Leaf 62).
  No skips in ante 1 (skip-min=2) on v54: 601 vs 659 wins (z = -3.24): the ante-1 deaths are worth the tags.
  Boss rerolls (lab flag `boss-reroll`; buy Director's Cut/Retcon, reroll Violet Vessel, Crimson Heart, Verdant
  Leaf, The Wall, The Needle): owned in 319 games, 661 vs 659 wins, Violet Vessel deaths 128 -> 123. A rerolled
  finisher is mostly another hard finisher.
- **Forecast calibration (v54, 200 traced games, `samples/cloud-lab/calib.py`):** the rollouts are pessimistic. Predicted
  P(clear the next boss) vs actual: ante 6 68% vs 85%, ante 7 52% vs 78%, ante 8 37% vs 63%; forecasts under 50%
  come true 64% of the time even from the shop right before the boss (no shop skipped), so it is the rollouts'
  play, not only the frozen build: they play the best hand now and discard only when behind, keeping a 4-card
  suit, else pairs, else the 2 highest cards (no straights, no joker goals).
  Probe: rollouts that never discard: 541 vs 659 wins (z = -5.3). The rollouts' discards matter a lot to the forecast.
  Smarter rollout discards (`rollout-discard2=4`: the old rule, flush draw, straight draw, pairs or the best play,
  whichever scores best over 4 order-free redraws; 2x slower): first 1,000 seeds 306 vs 332 wins, -0.135 +- 0.053
  ante. The bot's own discard works much the same way (odds over 32 draws), so "copy the bot" is not the fix; better
  rollout play shifts the forecast's comparisons in ways that did not help. Dropped for now.
- **Value model retrained (`samples/cloud-lab/vtrain.py`)** on v52-v54 games of the second seed set (7 runs), tested on
  the first set: lower log loss at every ante (ante 6 0.569 vs 0.625) and AUC 0.70-0.76 at antes 5-8 (old 0.69-0.73).
  The v32-trained model was badly pessimistic for today's bot (ante 2: 19% predicted, 33% actual).
  In the lab (first seed set, held out from training) at weight 0.5: 624 vs 640 wins (z = -1.06). It predicts
  higher P(win), so the tail weighs about twice as much (like weight 1.0, also slightly worse).
  At weight 0.25: 641 vs 640. A better-calibrated, better-ranking model changes nothing: the tail's gain does not
  hinge on the model's accuracy. The v32-trained model stays.
- **Play vs discard (`play-now-ratio`, CodeJev plays if its best play >= R x the best discard's modeled next play):**
  R = 1.15 (discard more): 592 vs 659 wins (z = -5.25). **R = 0.9 (play more readily): 794 vs 659 wins (z = 6.6),
  +0.297 +- 0.033 ante**; R = 0.75: **852 wins** (+0.401 +- 0.037; vs 0.9 z = 3.28). The modeled next play is not
  optimistic (2,730 discards in 200 traced v54 games: the next play scored 1.33x its prediction on average, 1.15x
  median, and beat the hand given up 92% of the time). The rule was wrong, not the forecast: it treated play-now
  vs discard-then-play as either/or with discards free, but a play also replaces its cards, and a discard kept is
  worth a lot later in the round. Discard only for a clear gain.
  R = 0.6: 862 wins (vs 0.75 z = 0.55): flattening. First seed set: 825 vs 640 (z = 8.4). **v55** makes 0.6 the
  default of the code stand-in for JEV (codejev::PLAY_NOW_RATIO; the lab, `jevbot play --lab/--code-jev`, the panel
  with `--code-jev`). With real JEV the play_now answer is JEV's own; its prompt would need the same lesson.
  R = 0.4: 809 vs 862 (z = -2.56); 0.6 stays.
  A looser 0.8 while discards left >= hands left (`play-now-spare=0.8`): 874 vs 862 wins (z = 0.69, -0.017 +- 0.020
  ante): neutral, not shipped.
  Rollouts that discard only when further behind (`rollout-behind=0.6`, the rollouts' own play-vs-discard rule):
  first 1,000 seeds 427 vs 419 wins (+0.001 +- 0.039 ante, 392 games changed): neutral, dropped.
  Discards ranked by the chance the next play makes pace (`discard-key=pace`, was: the mean next play): first
  1,000 seeds 413 vs 419 wins, -0.090 +- 0.048 ante: dropped. The mean next play stays.
  No clear margin (`clear-margin=1.0`; a play with jokers counted as clearing only at 1.1 x chips needed, so a
  play that clears by under 10% could be passed up for a discard, even on the last hand): second seed set 882 vs
  862 wins (52/32, z = 2.18), first set 828 vs 825 (38/35); pooled 90/67 (z = 1.84), +0.005 +- 0.006 ante.
  Keeping 1.1 only where the estimate is uncertain (`clear-risky=1.1`: Misprint, Bloodstone, an unmodelled scoring
  joker, a Lucky card in hand): first 1,000 seeds of the second set 430 vs 419 (20/9, +0.016 +- 0.010 ante), 16
  games differ from plain 1.0. **v56** ships that rule (production and lab): a small gain, but the margin protected
  nothing where the estimate is exact.
  v56 itself: second seed set 877 vs 862 wins (37/22), first set 834 vs 825 (34/25, +0.015 +- 0.007 ante); pooled
  71/47 (z = 2.21).
  CodeJev's item forecast over shop planets too: a no-op (0 of 1,000 games changed; the shop's planet rule and its
  own item forecast decide planets first). Removed. Check that a new flag changes games on ~20 seeds first.
  Out of discards, CodeJev picks the play with the best two-play average (`setup-play=avg`; the outlook JEV is shown,
  default: best score now): first 1,000 seeds 432 vs 430 wins, +0.029 +- 0.020 ante, 27 games changed. Rare; parked.
  A 4-boss forecast horizon at 64 rollouts (16 rollouts: neutral): first 1,000 seeds 439 vs 430 wins (69/60),
  -0.007 +- 0.021 ante: neutral; 3 stays.
  CodeJev's own item forecast (shop tarots, spectrals, packs) ran 16 rollouts, not the lab's 64; at 64 (`cj-fc-n=64`):
  first 1,000 seeds 420 vs 430 wins (79/89), +0.002 +- 0.024 ante, 248 games changed: no gain; 16 stays.
  Joker order by sampled score (`order-search`; in the shop, pairwise swaps from the current order while one raises
  the mean best play over 12 order-free deals by 0.1%): the fixed rule (xMult jokers right, nothing around a copier)
  misses joker editions, which apply at their joker's place (a Polychrome joker is an xMult wherever it sits), and
  per-card effects, which run in joker order (Gluttonous Joker before Photograph). Second seed set 895 vs 877 wins
  (98/80), +0.042 +- 0.013 ante (231 games changed). Trying all 720 orders gave the same 24-seed results, 7x slower.
  First seed set 886 vs 834 wins (134/82, z = 3.54), +0.018 +- 0.013 ante; pooled 232/162 (z = 3.5). **v57** makes it
  the default (lab and production; `no-order-search` restores the old rule).
  `blueprint-fix` on v57: first 1,000 seeds of the second set 457 vs 457 wins, 3 games changed. Correct, too rare to
  measure; to ship with the next change that needs new baselines.
  Played cards in their best-scoring order (`card-order`: rearrange the hand before a play; estimates scaled by the
  reorder's gain): traced reorders scored 10-40% more than in place, but nearly all on plays that cleared anyway.
  First 1,000 seeds of the second set 460 vs 457 wins, -0.001 +- 0.011 ante, 50 games changed: neutral, dropped. (A
  first run rescored plays without boss rules and lifted Mouth-banned plays: Mouth deaths 21 -> 42.)
  Tarot targets by measurement (`tarot-measure`: every target set applied to a copy of the deck, best mean best
  play over 24 deals; was tarots::plan's card-value rule): first 1,000 seeds 449 vs 457 wins, -0.004 +- 0.029 ante,
  299 games changed: dropped. (Measuring inside the Picker, which the forecasts' rollouts also run, was ~10x slower.)
  The shop forecast's rollouts holding each option's jokers in v57's searched order (`fc-order`; a bought joker sat
  on the right): first 1,000 seeds 455 vs 457 wins, -0.003 +- 0.013 ante: dropped.
  Early slot fill to 5 jokers or to ante 2 / 5 (`early-jokers`, `early-ante`): 0-1 of 24 games change; the forecast's
  1 SE bar already buys those jokers. Rollouts that buy the top hand's planet (the bot's planet rule; rollout shops
  had to be stocked, `no_shop`): 0 of 24 games change; every option's rollouts get the same planets. Not kept.
  Skips for tags up to ante 5 on v57 (`skip-max=5`; v48: 4): first 1,000 seeds 455 vs 457 wins, -0.009 +- 0.016
  ante, 407 games changed: neutral; 4 stays.
  Value tail 0.75 on v57 (0.5): first 1,000 seeds 460 vs 457 wins, +0.003 +- 0.010 ante, 56 games changed: neutral.
  The planet rule's floor at $25 (`planet-floor=25`; $4 spends interest money): first 1,000 seeds 460 vs 457 wins,
  +0.003 +- 0.015 ante, 136 games changed: neutral. Money is still not the bottleneck.
  Discard plans throwing plain cards before enhanced, editioned or sealed ones (`toss-plain`; rank order threw a Steel 2
  first): first 1,000 seeds 450 vs 457 wins, -0.013 +- 0.008 ante: dropped.
- **Estimate audit (`samples/cloud-lab/estaudit.py`, 200 traced v56 games, 7,411 plays):** the play's estimate matched the
  chips scored within 1% in 65% of plays (73% without Misprint and Bloodstone), was low in 26% and high in 8%. Jokers the
  game updates before the hand scores (rumbot `update_before_scoring`: Green Joker, Obelisk, Ride the Bus, Runner,
  Spare Trousers, Square Joker, Vampire, Midas Mask) are read at their displayed value. Obelisk was exact in 30 of 177
  plays: it gains X0.2 before scoring, or resets to X1 when the hand (counted with this play) is the run's most played,
  so the bot could count on a clear that scored a third. Green Joker gains +1 first (exact in 21 of 777). Lab flag
  `scorer-fix` (with the Blueprint fix): Obelisk 220 of 267 exact, Green Joker 623 of 776, all plays 86%.
  In the lab (Obelisk, Green Joker, Blueprint): first 1,000 seeds of the second set 474 vs 457 wins (34/17, z = 2.38),
  +0.039 +- 0.013 ante, 63 games changed. Ride the Bus added (kernel hand cond 12: no face card scored).
  With Ride the Bus, second half: 437 vs 438. Second set 911 vs 895 (62/46), first set 890 vs 886 (56/52, +0.009 +-
  0.012 ante); pooled 118/98 (z = 1.36). **v58** ships the fixes (lab and production; `no-scorer-fix` restores v57's
  scorer): small, but they are the game's rules and the bot's numbers are what every decision reads.
  v58 itself (Ride the Bus included throughout): second set 908 vs 895 (66/53), +0.017 +- 0.011 ante; first set 890.
  More scorer gaps (lab flags): Hiker's permanent chips on cards (`extra-chips`, read from the card's "+N extra
  chips" text minus Bonus's 30; kernel Card.extra): Hiker plays exact 38/142 -> 86/118, lab 469 vs 471 (10 games
  changed). Splash (`splash`, every played card scores; kernel set_splash, no kicker pruning): Splash plays exact 63/168
  -> 169/193; with extra-chips 469 vs 471, -0.013 +- 0.010 ante (29 changed). Baseball Card (`baseball-fix`, X1.5 at
  each Uncommon joker's place, after its effect; it was all at Baseball's place): 141/208 -> 168/193 exact; lab 470 vs
  471 (2 games changed). Rare jokers: right, but too few games turn on them to show; kept as lab flags, not shipped.
- **Value model retrained on v55-v58 games** (`samples/cloud-lab/value_model_v58_candidate.json`; lab `VALUE_MODEL=<file>`):
  held out on the first seed set, log loss lower at every ante (ante 2: 0.735 vs 0.924; the v32 model says 18% where
  today's bot wins 45%), AUC 0.74-0.75 at antes 6-7 (old 0.72-0.73). In the lab at weight 0.25 (its P runs ~2x the
  old one's): first seed set 442 vs 449 wins, +0.004 +- 0.017 ante, 134 games changed: neutral, as at v54.
- **Pack jokers through the shop forecast** (`pack-forecast`; the Picker valued them by measured gain on recent hands,
  shop jokers by rollouts): the pack's jokers shown to the forecast as $0 shop jokers, the best beating nothing by
  1 SE taken. Second seed set 905 vs 908 wins, +0.000 +- 0.017 ante, 181 games changed: neutral, dropped.
  The three rare-joker scorer fixes together (`extra-chips,splash,baseball-fix`): first 1,000 seeds of the first set
  447 vs 449 wins, +0.019 +- 0.012 ante, 35 games changed: neutral; kept as lab flags.
- **Shopping rollouts** (`rollout-shop`: forecast rollouts stock their shops and buy the priciest affordable joker
  while a slot is free and $10 stays, then the top hand's planet; the frozen build valued money and open slots at 0):
  on v58, first 1,000 seeds of the second set 475 vs 471 wins, +0.078 +- 0.045 ante, 369 games changed. To retest on
  v59 (new sim baseline), with `rollout-shop-policy` (the play policy rebuilt after a buy).
  v59 vs v58 on that half: 475 vs 471 wins, no game's final ante or round changed (Crimson Heart fixes in last rounds).
  `rollout-shop-policy` on v59: 490 vs 475 wins (141/126), +0.027 +- 0.047 ante, 395 games changed; 2x slower (14.3 s
  a game vs 7.2). Against v1 (`rollout-shop`): -0.051 +- 0.031 ante, 490 vs 475 wins. Noisy: both change ~40% of games.
  `rollout-shop` over the second set (first half run on v58's binary, second on v59): 955 vs 914 wins (283/242, z =
  1.79), +0.049 +- 0.032 ante, 768 games changed.
  `rollout-shop-policy` over the second set: **987 vs 914 wins** (303/230, z = 3.16), +0.030 +- 0.031 ante; vs
  `rollout-shop` 987 vs 955 (203/171).
  First seed set (vs v58; v59 changed no game's final ante or round on the second set): **956 vs 890 wins** (317/251,
  z = 2.77), +0.095 +- 0.033 ante. **v60** makes shopping rollouts with policy rebuilds the default (`no-rollout-shop`
  restores v59's). Lab games take ~2x as long (14 s vs 7 s); production's 4 s budget plays fewer rollouts.
  Rollouts keeping $25 before a joker (`rollout-shop=25`; v60: $10): first 1,000 seeds 489 vs 490 wins, +0.018 +-
  0.043 ante: neutral.
  Rollouts taking the first affordable joker in the shop (in effect random; `rollout-shop-first`) instead of the
  priciest: first 1,000 seeds 484 vs 490 wins, +0.016 +- 0.035 ante. Which joker the rollouts buy barely matters: the
  v60 gain is money and open slots being worth something to the forecast, not a better imagined build.
  A 4-boss horizon on v60 (`fc-bosses=4`): first 1,000 seeds 484 vs 490 wins, -0.029 +- 0.034 ante: neutral, as on v56.
  Spending the interest reserve late on v60 (`late-floor=9`: $16 at ante 5, $7 at 6, $0 from 7): first 800 seeds 340
  vs 393 wins (40/93, z = -4.6), +0.020 +- 0.020 ante: worse. Money held at ante 8 scores (Bull, Bootstraps).
  Violet Vessel losses on v60 (345 of 4,000 games) end at a median 48% of the target (37 reach 80%): a 2x power gap,
  not a finish-line slip. Boss rerolls retested on v60 (`boss-reroll=...`): the bot never buys Director's Cut or Retcon
  (offered in 13 of 48 traced games with $8-14; `buy-vouchers` + `voucher-floor=10` still buy none: CodeJev's shop
  answer never takes a "strong" voucher), so nothing changes; parked.
  Up to 4 rerolls a shop on v60 (`max-rerolls=4`; 2): first 800 seeds 382 vs 393 wins, +0.005 +- 0.013 ante: neutral.
- **Skip decisions by forecast** (`skip-forecast=A`, `skip-forecast-add=A`; forecast::skip_forecast: rollouts from the
  blind select with the real tags, a play branch and a skip branch, the skipped blind counted as passed; rumbot's
  math.random stream must be seeded first or a pack tag panics): the forecast rates the proven tags (Rare, Polychrome,
  Negative) below playing and vetoes those skips: 24 seeds 6 vs 12 wins. Keeping the static skips and letting it add
  others: 10 vs 12. Rollouts buying a tag's free joker first (`rollout-free-first`) changes neither (6 vs 12, 10 vs 12):
  the forecast just does not see what the six tags are worth. The static list stays.
- **Measured build power as the learned value** (`simcore::power`: the best play's score on 32 hands dealt from the
  full deck, scorer as at a round's first hand; logged per shop by `JEVLAB_SNAPS`; `samples/cloud-lab/ptrain.py`,
  800 v60 games `samples/cloud-lab/c2k-pw-v60-snaps.jsonl.gz`, logging leaves all 800 identical). At the first shop of
  antes 6-8, its log10 p25/median/p75/mean plus money, jokers and hand size (7 inputs) predict the win at held-out AUC
  0.70-0.72, vs 0.68 for the old 100+ inputs (joker identities overfit: log loss 0.60-0.70 vs 0.53-0.62). The median
  alone is worse (0.61-0.67): how evenly a build scores counts. Antes 2-4: ~0.5-0.6 for every input set.
  As the forecast's tail (`VALUE_MODEL=samples/cloud-lab/value_model_power_c2k800.json`, value-tail 0.25, calibrated so
  about v60's weight): first 600 seeds of the first set (held out) 264 vs 280 wins, -0.010 +- 0.038 ante, 157 changed.
  It buys fewer level-1 planets and Celestial/Standard/Arcana packs, more Buffoon packs: the model's money weight
  (winners hold money) makes the forecast hoard, which the shopping rollouts already price.
  Power alone (`ptrain.py --only`, AUC 0.67-0.70 at antes 6-8): 255 vs 279 wins, -0.008 +- 0.039 ante (z = -2.12), the
  same shift (fewer Arcana/Celestial/Standard packs, Mars, Hermit, Temperance): a power tail at the rollouts' end
  also counts the jokers their shops buy with the money an option saves, so it rewards saving over cheap upgrades.
  The option's own power gain instead, before any rollout (`power-bonus=1`, + 1 blind per 10x p75 power over the skip
  option, ~the model's mid-game slope): 271 vs 280 wins, +0.005 +- 0.029 ante, 131 changed: neutral.
  Why a planner for early build choices has little to learn: p75 power minus log10 of the ante's boss target, median at
  each ante's first shop (800 v60 games), wins / died at ante 8 / died at 7 / died by 6: ante 3 -0.24 / -0.26 / -0.30 /
  -0.37, ante 5 -0.40 / -0.46 / -0.53 / -0.62, ante 7 -0.56 / -0.66 / -0.74, ante 8 -0.61 / -0.73. Winners and the ante-8
  losers build the same power through ante 4; the gap opens at antes 5-8, and every group falls behind the targets
  each ante (4 hands of p75 cover 10^0.6). The runs split on late scaling, not on the early build.
  So a late-game shop rule: the power bonus only from ante 5, doubled (`power-bonus=2,power-bonus-ante=5`): 280 vs 280
  wins (37/37), -0.008 +- 0.020 ante, 88 games changed (swaps and Celestial packs both ways). From ante 5 the 3-boss
  rollouts reach the end of the run and already score what power measures; the measure adds nothing they miss.
- **Joker valuation study (v60; `samples/cloud-lab/joker-study/`):** which jokers held at the first shop of ante 5
  go with winning (4,000 games, logistic win model with joker count, money, levels, editions; `jval.py`): Constellation
  93% wins held vs 51%, Hologram 88%, Baseball Card 83%, then Duo, Stuntman, Castle, Blackboard, Seeing Double, Mr. Bones;
  worst Faceless, Ceremonial Dagger, 8 Ball, Stencil, Gluttonous, Crafty, Bootstraps, Joker, Greedy, Mystic Summit.
  Split-half (each seed set alone) correlation of the values 0.75 at ante 5, 0.5 at ante 3. Pairs (`pairs.py`): too
  sparse at 4,000 games (201 pairs, top z 2.5 ~ chance); the top two are real synergies, Hanging Chad + Photograph and
  Burglar + Green Joker. Every shop's options with their forecast numbers (`JEVLAB_OFFERS=<file>`, 701 games,
  `offers-v60-701.jsonl.gz`, `offan.py`): the bot passes on the best jokers and the forecast rates them below buying
  nothing: Constellation offered 215 times, taken 9%, median forecast z -3.5; Hologram 6% (-3.4), Castle 17%, Blackboard
  12%, Gift Card 8%; economy jokers (Golden, Egg, Delayed Gratification) under 8%. Across jokers, value vs take rate
  correlates only 0.26. Since v60 the skip option keeps a slot the rollouts fill with the priciest joker at the next shop,
  so a joker that starts weak and scales loses inside 3 bosses (Hologram never grows: rollouts add no cards).
  Caveat: the bot holds these only where the forecast liked them, so their values are inflated by selection.
- **Joker prior** (`joker-prior=B`, values `JOKER_PRIOR=samples/cloud-lab/joker_prior_c2k_a5.json`: the ante-5 values
  from the second seed set alone, clipped to [-1, 1.5]; through ante 6 a shop joker's forecast delta gains B x (its value
  - the sold joker's) blinds, before hiding, rerolls and the buy rule): B = 1, first 600 seeds of the first set (held
  out): **319 vs 280 wins (93/54, z = 3.22), +0.090 +- 0.046 ante**, 205 games changed. Held at ante 5: Hologram 7 -> 30,
  Constellation 13 -> 34, Castle 14 -> 34, Baseball 21 -> 36, Scholar, Green Joker, Photograph up; Mystic Summit 42 -> 15,
  Even Steven, Misprint, Crafty, Seltzer, Faceless down. Next 600 seeds: 304 vs 277. **First 1,200 seeds: 623 vs 557
  wins (180/114, z = 3.85)**, +0.032 +- 0.031 ante, 395 games changed.
  B = 2: first 600 seeds 309 wins (vs v60 280, vs B = 1 319: 63/73), -0.072 +- 0.054 ante: pushing harder buys more
  early deaths. B = 1 stays.
  On top of B = 1: pack picks valued + 0.1 x the learned value (`pack-prior=0.1`) and the lowest-valued held joker
  offered for sale (`prior-sell`): first 600 seeds 322 vs 319 wins (42/39), -0.060 +- 0.030 ante: not better; dropped.
  **Shipped as v61** (`data/joker_values.json` = `samples/cloud-lab/joker_prior_c2k_a5.json`, B = 1). Whole first set
  (held out from the values): **1,048 vs 956 wins (52.4% vs 47.8%; 281/189, z = 4.24)**, mean ante -0.021 +- 0.024.
  Deaths at antes 1-4 / 5-7 / 8: 122 / 455 / 375 (v60 99 / 516 / 429): it buys builds that start weaker and scale.
  Second set (the values' own games, so in-sample): 1,061 vs 987 wins (53.0% vs 49.4%; 276/202, z = 3.38), mean ante
  +0.004 +- 0.023; The Mouth deaths 35 -> 49.
  The prior only from ante 3 (`joker-prior-from=3`, to spare the fragile first antes): first 600 seeds of the first set
  309 vs 319 wins (28/38): worse. Buying the scaling jokers early is part of the gain.
  Values re-estimated on v61's own 2,000 second-set games (the bot now buys the good jokers widely, so less selection
  bias; correlation with the v60 table 0.75; Castle 0.76 -> 0.15, Scholar 0.47 -> -0.20, Stuntman 0.84 -> 1.26, Egg
  0.02 -> 0.70), averaged with the old table (`joker-study/joker_prior_iter2.json`): first 600 seeds 323 vs 319 wins
  (44/40), -0.020 +- 0.029 ante: neutral. The v61 table stays.
  A bigger table from 11,330 v61 games that reach ante 5 (the second set plus 10,000 new seeds, `e16k`; first set held
  out; at least 20 holds; 141 jokers, 38 new, e.g. Cavendish 1.5, Madness 1.08, Vampire 0.72, Family -0.82, Driver's
  License -0.71; correlation with the v61 table 0.78; Flower Pot 0.64 -> -0.11, Certificate -0.42 -> 0.57): first
  600 seeds 310 vs 319 wins (73/82), -0.042 +- 0.044 ante: not better. More data on the bot's own games does not improve
  the table: once the prior steers what it buys, a value measured on those games partly measures the prior.
  Pair terms: of 1,015 pairs held together at ante 5 at least 30 times in those games, 4 differ from the main-effects
  prediction by |z| > 3 (about 3 expected by chance): Hanging Chad + Photograph +5.0, Burglar + Green Joker +4.0, Half
  Joker + Ramen +3.6, Ice Cream + Photograph -3.1. A held-out fit of all pairs (`pairfit.py`) gained nothing (log loss
  0.6123 both ways). The 4 as bonuses (`JOKER_PAIRS=joker-study/strong_pairs.json`, shrunk logit excess): first 600
  seeds 320 vs 319 wins, 5 games changed. No usable synergy signal at this sample size; dropped.
  v61's extra early deaths (antes 1-4: 122 vs 99 of 2,000) are spread over all seed blocks, at strength-check bosses
  (The Wall, Mouth, Water, Arm at ante 4). The prior scaled by min(1, P(clear the 3 bosses | buy) / P(... | skip))^K
  (`prior-safe=K`): K = 1 319 vs 319 wins (17/17, 43 changed), K = 3 313 vs 319 (21/27): the forecast's survival
  numbers do not single out the risky buys; dropped.
  B = 1.5: first 600 seeds 311 vs 319 wins (43/51), -0.085 +- 0.036 ante: worse (B = 2 was too); B = 1 stays.
  The prior through ante 7 (`joker-prior-to=7`): 310 vs 319 (17/26), -0.023 +- 0.011 ante: worse. From ante 7 the
  3-boss forecast reaches the end of the run, so it no longer needs the prior.
  Boss rerolls at ante 8: in 479 v60 games that reached an ante-8 shop, Director's Cut or Retcon was offered with Violet
  Vessel ahead in 3. No lever there.
  Early shops on their own table (`JOKER_PRIOR_EARLY=joker-study/joker_prior_c2k_a3.json`, values held at ante 3 of the
  same v60 games, 54 jokers, through ante 3; correlation with the ante-5 table 0.69; economy jokers rate higher there,
  Delayed Gratification 0.56 vs 0.16, Egg 0.52 vs 0.02, Golden 0.33 vs -0.11, since the ante-5 model holds money fixed):
  315 vs 319 wins (32/36), 99 changed: neutral. Every variant of the prior so far (table, B, antes, pairs) lands within
  noise of v61 or below it.
  Pack picks valued with the prior alone (`pack-prior=P`: the Picker's joker value, a relative score gain, + P x the
  learned value): P = 0.3 first 600 seeds 328 vs 319 wins (25/16), next 600 306 vs 304; P = 1 333 vs 319 (37/23),
  next 600 316 vs 304: **first 1,200 seeds 649 vs 623 (73/47, z = 2.37)**, 142 changed; P = 3 325 vs 319 (44/38).
  Held at ante 5 with P = 1: Blackboard 49 -> 60, Zany 32 -> 44, Constellation 57 -> 65, Mr. Bones 63 -> 71;
  Wrathful 39 -> 25.
  **Shipped as v62** (`PACK_PRIOR` = 1). Whole first set: **1,083 vs 1,048 wins (54.2% vs 52.4%; 118/83, z = 2.47)**,
  +0.005 +- 0.019 ante; second set: 1,070 vs 1,061 (98/89), +0.017 +- 0.017 ante. Both: 2,153 vs 2,109 (216/172,
  z = 2.23); without the 600 seeds P was picked on, 179/149 (z = 1.66). Small, positive in every chunk, ~11% of games
  changed. v62 with no flags replays the `pack-prior=1` games exactly (40 seeds).
  `prior-sell` alone on v62: first 600 seeds 331 vs 333 wins (32/34), -0.040 +- 0.023 ante: dropped.
  Rollouts buying the highest-valued joker instead of the priciest (`rollout-shop-value`): 330 vs 333 (64/67), 150
  changed, -0.035 +- 0.043 ante: neutral; price stays.
- **Boss death rates when faced, v62** (4,000 lab games): Violet Vessel 56% (v38 78%), Crimson Heart 21% (43%),
  Verdant Leaf 19% (38%), The Wall 13%, Amber Acorn 11%, Cerulean Bell 9%, The Water 9%, the rest under 8%. Losses end
  at a median 50% of the target against Violet Vessel (a power gap), 68% against The Wall, 76-78% against Crimson Heart
  and Verdant Leaf (a quarter reach 90%). 75 of 104 Verdant Leaf deaths hold 4 jokers: slots were full, so it sold a
  real one.
- **Forecast calibration, v62 (200 traced games, 5,429 shop forecasts, `samples/cloud-lab/calib62.py`).** P(clear the
  next boss) predicted vs actual by ante: 1 96/99.5%, 2 93/98.5%, 3 94/100%, 4 90/98%, 5 86/97%, 6 74/89%, 7 67/90%,
  8 42/77%. The rollouts' median boss score as a share of the bot's: 0.76-0.92 at every ante, 0.89 even from the
  ante's last shop (build all but final), so most of the gap is the rollouts' play, not later purchases. Forecasts
  under 10% come true 46% of the time. By boss (last two shops, bosses the bot then cleared): Verdant Leaf 33%
  predicted, Crimson Heart 41%, Violet Vessel 47%, The Needle 62%, Amber Acorn 63%, Cerulean Bell 71%, The Mouth 79%;
  ordinary bosses 90-96%. Rollouts handle only The Psychic, Eye, Mouth and Serpent; they never sell a joker (Verdant
  Leaf) and never discard before their last hand (`hands_left > 1`), which is every hand under The Needle.
  Discarding before a losing last hand (`rollout-last-discard`): The Needle 67% -> 81% predicted, antes 1-4 1-2 points
  closer; 200 seeds 109 vs 111 wins. Rollout targets / 1.15 (`rollout-easy=1.15`, a blunt stand-in for the bot's
  stronger play): score ratio 0.90-0.95 at antes 1-7 (0.81 at 8), but P(clear) still low at ante 8 (49 vs 73%):
  the rollouts lose more of their bad draws than the bot does, not only by a constant factor.
  Both together on 600 seeds (`rollout-easy=1.15,rollout-last-discard`): **300 vs 333 wins (76/109, z = -2.43)**, ante-8
  deaths 106 -> 134. A forecast closer to the truth plays worse: late in the run the pessimism is what pushes it to buy
  power before the finishers, and v62's tuning (the joker prior included) sits on top of it.
  Calibrated only through ante 5 (`rollout-easy=1.15,rollout-easy-to=5`, the farm antes; the end left pessimistic):
  301 vs 333 (74/106, z = -2.39), ante-8 deaths 106 -> 124. A less fearful early forecast also builds worse late.
  Neither arm buys less (33 buys a game, $32 and 5.1 jokers at ante 5 in all three): the change is in which items.
  Chosen options' forecast gains are ~0.2-0.3 blinds from ante 3 (0.08 at ante 8) against the prior's +-1, so since
  v61 the learned values choose the jokers and the rollouts the rest.
- **What winners have beyond the build's power** (`samples/cloud-lab/beyond/`: ~17,000 v61/v62 games with power
  snapshots; logistic win models at the first shop of an ante, trained on the second set and e16k, tested on the
  first). Power (the best play's score over 32 deals, 4 hands, which is roughly what the forecast sees) alone predicts
  little: held-out AUC 0.53 at ante 3, 0.64 at 5, 0.68 at 7; with everything below 0.63 / 0.73 / 0.77. Per 1 SD, with
  the rest held fixed (ante 5): joker values +0.62 logit (z 28), money +0.31 per $16 (z 15), editions +0.27 (z 12),
  vouchers +0.24 (z 12), power's 90th percentile +0.26 (z 8; its median +0.11, its 10th percentile slightly negative:
  the ceiling matters, not the floor), fewer hand types played +0.05 (z 3); deck size, hand size and Pair vs Flush vs
  Straight builds ~0. By voucher: Grabber +0.62 (z 12), Paint Brush +0.33 (z 7), Nacho Tong +0.75, Palette +0.58; but the
  bot already owns Grabber in 83% and Paint Brush in 81% of games that see them (v60 offers), so that is not a lever.
  By edition: Negative +0.62, Polychrome +0.41, Foil +0.21, Holographic +0.08 per joker. Early on, what decides a run is
  what the build will become (joker quality, money), not how strong it is now: the reason the joker prior helped.
- **8-boss forecast horizon on v62** (`fc-bosses=8`; only ~1.4x slower, 22 vs 15 s a game, since most rollouts die or
  reach ante 8 first): first 600 seeds 306 vs 333 wins (52/79, z = -2.36), -0.137 +- 0.043 ante; more deaths at
  antes 1-7 (189 vs 161), The Mouth 12 -> 25. Longer horizons have now been neutral (4) or worse (8).
  8 bosses without the joker values (`fc-bosses=8,no-joker-prior,no-pack-prior`, does the long horizon find what the
  values add?): first 480 seeds 211 vs 263 wins (43/95, z = -4.43), and below v60 (3 bosses, no values: 224). No: the
  longer the rollout, the more its weak play and frozen build compound; the learned values carry what it cannot see.
- **v63: edition values in the joker prior** (`edition-prior=W`; per joker at ante 5 with power, money and joker values
  held fixed: Negative 0.62, Polychrome 0.41, Foil 0.21, Holographic 0.08 logit; refit without the first seed set:
  0.60 / 0.41 / 0.19 / 0.09, so its test is effectively held out). A bought joker's prior gains its edition's value, a
  sold joker's goes. W = 1: first set **1,109 vs 1,083 wins (55.5% vs 54.2%; 67/41, z = 2.50)**, +0.021 +- 0.010 ante;
  second set 1,089 vs 1,070 (69/50), +0.027 +- 0.010 ante; both 2,198 vs 2,153 (136/91, z = 2.99). ~6% of games change.
  **Shipped as v63** (`EDITION_PRIOR` = 1); v63 with no flags replays the `edition-prior=1` games exactly (40 seeds).
  Edition values in pack picks too (`pack-edition=1`): first 600 seeds 345 vs 346 wins, 9 games changed (editioned
  jokers rarely come in packs); dropped.
  Edition weight 1.5 (`edition-prior=1.5`): 346 vs 346 wins, 12 games changed; W = 1 stays.
- **Hand levels and the deck beyond power** (`samples/cloud-lab/beyond/levels.py`, antes 4 and 6): per level, with power,
  money and joker + edition values held fixed, every hand type is worth -0.03..+0.06 logit (the most-played hand's level
  +0.05, z 3-4); enhanced cards +0.03 each at ante 6 (z 5); deck size and hand size ~0. Vouchers +0.33 each (z 11-14).
  Planets are priced about right; vouchers are the next blind spot (the bot buys Overstock in 11% of the games that
  offer it, Hone 16%, Seed Money 29%, Wasteful 44%).
  Voucher values in the shop forecast (`voucher-prior=1`, |z| > 2 vouchers only): first 600 seeds 331 vs 346 wins
  (27/42, z = -1.81); vouchers 1.22 -> 1.77 a game (Hone 39 -> 140, Overstock 33 -> 139, Seed Money 62 -> 128 of 600).
  Owning them marked runs with money to spare, not a cause: unlike jokers and editions, the correlation does not
  survive being acted on. Dropped.
- **v64: round search for in-round play** (`round-search=N`, `round-search-tol=T`, `round-search-to=A`;
  `odds::round_search`). In a round no play clears, each first move (the play options and the discards) is played out
  to the end of the round on N shuffles of the draw pile (sorted first, so the real order never matters; the same
  shuffles for every move) with a simple policy: play the best hand; behind pace, or on the last hand, discard around it
  (keeping a 4-flush). The scorer stays fixed (no joker growth within the round). The move that clears most often
  replaces the usual choice when it clears at least T more often. Skipped under The Mouth, The Eye, Cerulean Bell and The
  Hook, whose rules it does not model (Cerulean Bell deaths 8 -> 14 on 880 seeds before that). 33 ms a decision; games
  ~22 vs ~17 s.
  N = 48, T = 0.03: 450 seeds 248 vs 252 wins; with a 3-point bar it mostly chases sampling noise.
  N = 128, T = 0.1: first set **1,171 vs 1,109 wins (58.6% vs 55.5%; 136/74, z = 4.28)**, +0.136 +- 0.025 ante; second
  set 1,121 vs 1,089 (127/95, z = 2.15), +0.080 +- 0.025; both 2,292 vs 2,198 (263/169, z = 4.5). ~15% of games
  change. Where it helps (first set): ante-1 deaths 32 -> 13; Big Blind 107 -> 81 and The Wall 64 -> 50 (first 1,800); more runs reach
  ante 8 (1,526 vs 1,453). The second set's first 740 seeds were flat (only 4 ante-1 deaths to fix there), the rest
  +30 wins. **Shipped as v64** (`ROUND_SEARCH` = 128, `ROUND_SEARCH_TOL` = 0.1).
  A higher bar, T = 0.15: first 450 seeds 264 vs 272 wins (10/18) vs v64; 0.1 stays.
  Under The Eye and The Mouth too (`round-search-boss`, each simulated play marks its type played): first 450 seeds
  267 vs 272 wins (5/10), 19 games changed; Mouth deaths 10 -> 6, Eye 5 -> 7. Dropped.
  More shuffles, N = 256, T = 0.07: first 420 seeds 258 vs 254 wins (16/12), -0.019 +- 0.044 ante, twice the cost;
  128 stays.
  The play-now ratio under round search: 0.8 (discard more) 229 vs 254 wins (29/54, z = -2.74); 0.45 (play more) 235
  vs 254 (34/53, z = -2.04), first 420 seeds. The search corrects the rule's worst calls; it does not replace it. 0.6
  stays.
  Rollouts that also discard on their last hand (`rollout-last-discard`, alone this time): first 420 seeds 222 vs 254
  wins (37/69, z = -3.11) vs v64. Like `rollout-easy=1.15`, a more optimistic rollout makes worse shop calls.
  Harder rollout blinds (`rollout-easy=0.9`, targets / 0.9): 221 vs 254 (36/69, z = -3.22): worse too; the rollouts sit
  at an optimum both ways. Caution: these v64 variants were screened on the seeds the 0.1 bar was picked on (b2k
  0-419, +19 there), so that baseline is flattered by selection; later v64 variants are screened on c2k 0-449.
  The search's own discard as one more option (`round-search-extra`): c2k 0-449 236 vs 234 wins (10/8), 21 changed.
  Neutral; dropped.
  The value tail retested on v64 (`value-tail=W`; 1.0 lost at v53): W = 0.7 c2k 0-449 240 vs 234 wins (18/12); W = 1.0
  second set 1,151 vs 1,121 (174/144, z = 1.68), +0.037 +- 0.017 ante; first set seeds 420-1999 929 vs 917 (126/114),
  -0.009 +- 0.020 ante; both 2,080 vs 2,038 (300/258, z = 1.78). It opened at +35 wins on 900 seeds and faded to
  noise; 0.5 stays.
  A paired test instead of the 10-point bar (`round-search-z=2`: override when the searched move's extra clears on the
  shared shuffles beat the usual move's by 2 SE): second set 0-899 508 vs 491 wins (49/32), first set 420-1319 514 vs
  520 (37/43); both 1,022 vs 1,011 (86/75). Neutral; the bar stays.
- **Spending out at ante 8** (`final-spend`: no interest floor and up to 10 rerolls a shop at ante 8; runs that die there
  hold $35 at their last shop): c2k 0-449 227 vs 234 wins (9/16) vs v64; rerolls 10.0 -> 12.1 a game. As with
  `late-floor` (v43), spending the reserve buys nothing that matters. Dropped.
- **128 forecast rollouts on v64** (`fc-n=128`, 32 vs 22 s a game): c2k 0-539 297 vs 288 wins (72/63, z = 0.77), -0.013 +-
  0.050 ante. Neutral, as at v52; 64 stays.
- **v65, Ceremonial Dagger kept rightmost** (found reading a traced loss: ante 7 with 2 jokers). The Dagger destroys the
  joker to its right each time a blind is selected, and the v57 order search (which scores one hand, not the blind
  select) left it with jokers to its right: in one run it ate 10 bought jokers from ante 4. Runs that ever hold it
  (57 of 4,000) averaged 3.7 jokers from ante 4 (all runs 5.1) and won 30% (all 57%). Now the shop moves it last, the
  order search only keeps orders that leave it there (moving it back after each search cycled two orders and froze
  the shop), and the forecast's rollouts hold it last too. On those 57 seeds: 31 vs 17 wins (18/4, z = 3.0), 5.1 vs
  3.7 jokers from ante 4; every other game is unchanged. **Shipped as v65** (`no-dagger-last` restores the old
  order). Whole sets (v64 rows with those seeds replaced): 1,175 and 1,131 wins.
- **Scan of 200 traced v65 games** (`samples/cloud-lab/trace-scan/`: vanish.py, anom.py, cons.py, churn.py). Jokers
  that leave without a sale: Gros Michel 45, Mr. Bones 22 (each a saved run), Popcorn 15, Ice Cream 7 (all by design);
  Madness ate 10 jokers in one run, yet runs holding Madness win 65% (37 of 4,000). No losing round ended with
  discards unused; 6 plays scored 0. Consumables held through 3+ shops: Judgement (needs a free joker slot) in 10 of
  12 games that had one, The Lovers 10 of 18, Death 4 of 22. 975 joker sales (4.9 a game), 154 within a round of
  arriving. Nothing else like the Dagger.
- **The shop planet rule** (top hand's shop planet, else the biggest Celestial pack, while $4 stays; ~9 Celestial packs
  a game): without its Celestial packs (`planet-rule=shop`) c2k 0-449 231 vs 236 wins (44/49); without the rule
  (`planet-rule=none`) 230 vs 236 (44/50). Neutral both ways; it stays.
- **v66, the round search's scorer per state** (found reading a traced near miss lost by 6 chips with Banner held). The
  search scored every simulated play with the round's current hands and discards left, so after a simulated discard
  Banner (+30 chips per discard left) kept its chips, Mystic Summit (+15 Mult at 0 discards) never fired, and Acrobat
  (x3) and Dusk (retrigger) never saw the final hand. Now a scorer per (hands left, discards left) scores each play in
  its own state. Few games change (~2%), but nearly all for the better: c2k 0-899 511 vs 494 wins (20/3), b2k 420-869
  268 vs 259 (9/0); together 29 vs 3 games won by only one side (z = 4.6). **Shipped as v66** (`no-round-search-rnd`
  restores the fixed scorer).
  The same for hand types played earlier in the simulated round (`round-search-played`: Card Sharp's x3, Supernova):
  c2k 0-449 249 vs 249 wins, 7 games changed (2/2). Correct, too rare to measure; parked to ship with the next change.
  Full sets vs v65: c2k 1,165 vs 1,131 wins (46/12, z = 4.5), b2k 1,176 vs 1,175 (23/22): the gain did not repeat on
  the first set; both 69/34 (z = 3.4).
- **Blind skips retested on v66** (v45-v48 tuned them when the bot won ~25%; it now wins ~58%). Skipping through
  ante 5 (`skip-max=5`): c2k 0-449 250 vs 249 wins (21/20), -0.036 +- 0.021 ante. Uncommon Tag added to the list:
  233 vs 249 (12/28, z = -2.5). v48's list and limit still hold.
- **A win bonus in the forecast** (`win-bonus=W`: a rollout that beats the ante-8 boss counts W blinds more, an alive
  one W x value-tail x the value model's P(win); the forecast counts blinds cleared while only a win counts): W = 3,
  c2k 0-449 241 vs 249 wins (18/26), +0.009 +- 0.020 ante. Dropped: blinds cleared already ranks the options as well.
- **Buying anything at ante 8** (runs that die at ante 8 still hold $37 at their last shop, median; joker slots are full
  in ~95% of late losses). `final-sure-se=0` (auto-buy bar 0 paired SE at ante 8, was 1) with `final-spend`: c2k 0-449
  241 vs 249 wins (14/22). Spending out at ante 8 has now lost twice: the extra buys are the forecast's noise.
- **Free discards retested on v66** (`free-discard`, last tried on 260 seeds at v35): c2k 0-449 246 vs 249 wins (21/24),
  -0.011 +- 0.026 ante, 62 games changed. Still neutral.
- **v67, the round search under Cerulean Bell and The Hook** (`round-search-bell-hook`; it skipped both). The Bell's card
  goes into every simulated play and discard and is re-picked at random after each draw; The Hook drops 2 random held
  cards after each play (one random stream per sample, shared by all first moves). Only seeds that meet either boss can
  change (46% of games), so those were run alone: c2k 926 seeds 614 vs 608 wins (14/8), b2k 947 seeds 639 vs 635
  (10/6); together 24 vs 14 won by only one side (z = 1.6); Bell deaths 59 -> 50, Hook deaths 21 -> 20. Small but the
  model is right, at no cost in time. **Shipped as v67** (`no-round-search-bell-hook` restores v66; v67 with no flags
  replays the flagged games, 40 seeds). Full sets (v66 rows with these seeds replaced): b2k 1,180 wins (59.0%), c2k
  1,171 (58.6%).
  The Mouth and The Eye in the search (`round-search-boss`) retested the same way on the 830 c2k seeds that meet them
  (v64's test was on all seeds): 489 vs 490 wins (21/22). Mouth deaths 41 -> 32 and Eye 31 -> 29, but those runs die
  later instead. Neutral; still off.
- **Crimson Heart in the round search** (`round-search-crimson`: after each simulated play a random other joker is disabled,
  as the game does, instead of keeping the one disabled now): the 310 c2k seeds that meet it, 243 vs 244 wins, 1 game
  changed. The pick only matters from the second simulated play on, and its average rarely flips the first move;
  Crimson Heart deaths (61) are a strength check. Parked.
- **v68, Verdant Leaf's sale by round search** (`leaf-search`). Verdant Leaf debuffs every card until a joker is sold, and
  it is always the last boss, so the sale should be whichever joker leaves this round most likely cleared. v30 sold the
  joker with the smallest loss on recent hands (bait first, v38; hand-size and life-saving jokers kept). Now each
  sellable joker is removed in turn and the round search plays the undebuffed hand out (first move: the best play or
  the search's discard, 128 shuffles, a scorer per hands and discards left); the best one is sold. Only the seeds that
  meet the Leaf can change: c2k 302 seeds 254 vs 248 wins (10/4), b2k 315 seeds 257 vs 254 (6/3); together 16 vs 7
  (z = 1.9), Leaf deaths 100 -> 91. **Shipped as v68** (`no-leaf-search` restores v67; identity 24 seeds). Full sets:
  b2k 1,183 wins (59.2%), c2k 1,177 (58.9%).
- **v69, the clearing play chosen for the scaling jokers** (`clear-pick`). When several plays clear the blind the round
  ends either way, so the bot played the highest estimate. Now it takes, among the clearing plays, first one that resets
  nothing (Obelisk on the most played hand, Ride the Bus on a scoring face card), then the one that grows the most
  (Runner on a straight, Spare Trousers on two pair, Square Joker on 4 cards, Hiker per scoring card, Wee Joker per
  scoring 2, To Do List's hand), then the highest estimate. About 2% of games change. Full sets vs v68: c2k 1,194 vs
  1,177 wins (27/10, z = 2.8), b2k 1,185 vs 1,183 (19/17); together 46 vs 27 (z = 2.2). Like v66, the gain came on
  the second set. **Shipped as v69** (`no-clear-pick` restores v68; identity 24 seeds).
- **A straight draw in the round search's simulated discard** (`rs-keep-straight`: with a High Card or Pair as the best
  play and no 4-flush, keep four ranks of a straight and cycle the rest): 420 c2k seeds 233 vs 240 wins (10/17),
  +0.029 +- 0.035 ante. Dropped: a better-looking continuation policy is not a better judge of the first move.
- **The round search's bar retested on v69** (`round-search-tol=0.07`; v66-v68 made the search more accurate):
  c2k 0-449 254 vs 258 wins (18/22), +0.064 +- 0.044 ante. Neutral; 0.1 stays.
- **Amber Acorn, a leak left alone:** the sim's view still names face-down jokers (BalatroBot's probably does too; unchecked), so the bot could put
  them back in order after Acorn shuffles them. That is hidden information, like the draw pile's order, so it is not
  used (Acorn kills 9% of the runs that meet it).
- **The auto-buy bar retested at 64 rollouts** (v31 set 1 paired SE at 16-24 rollouts; at 64 the SE halves): `sure-se=0.5`
  c2k 0-449 248 vs 258 wins (47/57), `sure-se=1.5` 256 vs 258 (45/47). 1 SE stays; ~100 games change either way
  without a gain, so the bar sits on a flat optimum.
- **A 2-boss forecast horizon** (`fc-bosses=2`, was 3): c2k 0-449 254 vs 258 wins (59/63), -0.004 +- 0.051 ante,
  and ~30% faster (12.4 vs 18.0 s a game). Neutral on wins; 3 stays, but 2 is the cheap setting if lab time gets tight.
- **One reroll a shop** (`max-rerolls=1`, 2): c2k 0-449 256 vs 258 wins (25/27), -0.024 +- 0.025 ante. Neutral, like 4
  on v60: the reroll cap is flat.
- **More jokers in the clearing-play choice** (`clear-pick2`: Supernova and Space Joker on the most played hand, Midas
  Mask and Lucky Cat growth, a scoring glass card as a loss, then money: gold and blue seals, gold cards kept in hand,
  Rough Gem, Business Card, Golden Ticket): c2k 0-449 258 vs 258 wins (12/12), +0.013 +- 0.024 ante, 149 games changed.
  Neutral; v69's set held the jokers that matter.
- **v70, six vouchers never bought** (`ban-vouchers=A+B`). Traced early losses showed $10 going on Hone at ante 2
  with two jokers held. Of v69's voucher buys, the games that bought Hone won 57.7%, Telescope 42%, Director's Cut 45%,
  Reroll Surplus 54%, Crystal Ball 58%, Planet Merchant 59%, below the 59.7% average although buying any voucher means
  a longer run (Grabber 70%, Paint Brush 68%). The forecast's single best item clears a 1 SE bar more easily than it
  should when one rollout shop with the voucher looks good. Banning those six changes only the ~11% of games that
  bought one (51 of 450 screened, exactly the seeds whose v69 buys list one), so the confirmation ran just those
  seeds and spliced the rest: c2k 0-449 266 vs 258 wins (9/1); c2k rest 21/15; b2k 26/17. Full sets c2k 1,208 vs
  1,194 (30/16), b2k 1,194 vs 1,185 (26/17); together 56 vs 33 (z = 2.4), and both sets agree. **Shipped as v70**
  (`no-ban-vouchers` restores v69; identity 18 seeds). The gain spreads over the six (first banned voucher bought,
  screen: Hone 14 vs 11 wins of 25 games, Planet Merchant 8 vs 6 of 11, Director's Cut 3 vs 1 of 5).
- **A free joker into an open slot** (`free-joker`; a Rare Tag's free Campfire was left in the shop with two slots
  empty): c2k 0-449 262 vs 258 wins (9/5), +0.040 +- 0.020 ante, 45 games changed vs v69; on v70, c2k 0-829 500 vs
  497 (9/6), +0.036 +- 0.014 ante. A steady ante gain, few wins (c2k full below).
- **The same check on jokers misleads** (`ban-jokers=Popcorn`): games that picked up Popcorn won 53% against 63% for
  the games alive at the same ante (597 games, z = -5.2; Misprint, Ice Cream, Mystic Summit next). Banning it, on the 79
  c2k 0-449 seeds that held one plus 40 controls: 63 vs 69 wins (9/15). A weak joker marks a weak run (it is bought
  when nothing better is offered) and still helps it; a voucher costs $10 for no power now, which is why the ban
  worked there. The other vouchers check out neutral or better (worst: Tarot Merchant, z = -1.3).
- **v71, Pareidolia in the scorer** (`pareidolia-fix`). An estimate-vs-actual audit of traced games (each play's
  estimate against the chips it scored) showed a Pareidolia + Smiley Face run underestimated 1.3-4x on every play: the
  scorer read "face cards" as J/Q/K, while Pareidolia makes every card a face card (Smiley Face, Scary Face, Sock and
  Buskin on every card, Photograph on the first). Only games that hold Pareidolia can change, so every seed of both
  sets where v70 held it ran, plus 30 controls (none changed): c2k 48 seeds 29 vs 23 wins (7/1), b2k 51 seeds 33 vs 31
  (3/1); together 10 vs 2 (z = 2.3). Full sets c2k 1,214, b2k 1,196 wins. Not run: seeds where the fix would make the
  bot buy a Pareidolia that v70 passed up (the rollouts' play policy uses the same scorer). **Shipped as v71**
  (`no-pareidolia-fix` restores v70; identity 12 seeds).
- **Hand-shaping jokers in the classifier** (`hand-mods`): the same audit found a Four Fingers A-A-4-3-2 estimated as
  a Pair (1,374) that the game scored as a Straight (7,814). The bot's classifier (and the kernel's) ignored Four
  Fingers, Shortcut and Smeared Joker, so it never looked for 4-card flushes and straights, gapped straights or
  two-colour flushes, in play, discards or the rollouts' policy. The kernel now classifies as rumbot's
  hands::evaluate does when a per-thread flag says they are held (kernel/tests/hand_mods.rs). First run: the 190
  seeds of both sets that held one, 26 vs 15, but 53 of 425 c2k 0-449 seeds that never held one changed too, at
  unrelated buys (5/10): a rollout that bought Shortcut left the per-thread flag set for the rollouts after it. With
  rollouts setting the flag from their own game: held seeds c2k 16/9, b2k 7/5 (+0.12 and +0.14 ante); c2k 0-449 265 vs
  266 (7/8; 43 non-holders still change, legitimately: an offered Shortcut is now worth more, which moves rerolls and
  rankings). Against v71 (the fixed binary also carried v71's Pareidolia fix, so v70 was the wrong base): c2k
  1,437 seeds 878 vs 872 (29/23), b2k holders 8/5. Folded into a bundle of the correct-but-rare scorer fixes below.
- **A 40-game estimate audit on v71** (each play's estimate against the chips it scored): 83% of non-Lucky plays exact.
  The misses cluster on Misprint (random by design) and Splash: a kicker's chips go uncounted (Two Pair A-A-K-K + 3:
  1,054 estimated, 1,105 scored = 3 chips x 17 mult), which the `splash` lab flag already fixes. The rare-joker flags
  (`extra-chips`, `splash`, `baseball-fix`, v58) and the round-search ones (`round-search-played`,
  `round-search-crimson`) are each right but too rare to measure alone; with `hand-mods` they ran as one bundle against
  v71: c2k 0-885 527 vs 534 wins (23/30), b2k 0-449 276 vs 272 (18/14); together 41 vs 44, +0.014 +- 0.013 ante.
  Neutral; stopped. Pareidolia paid because it misread every play of the runs that held it; these misread a few plays
  of a few runs, and the round search and the forecast's rollouts (on the real rules) already absorb most of it.
- **How many weak jokers a swap may sell** (`swap-sells`, 2 since v19): 1, c2k 0-449 232 vs 266 wins (23/57, z = -3.8);
  3, 256 vs 266 (20/30); 4, 410 seeds 226 vs 242 (21/37, z = -2.1). 2 stays: one candidate throws away good swaps, four let the forecast's
  noise pick sales.
- **Open slots late** (`slot-fill`: the early slot fill, a joker beating nothing in the forecast, at any ante while a
  slot is open; a traced ante-7 loss had lost Mr. Bones and Gros Michel and left two $5 +Mult jokers in the shop with
  $27): c2k 0-449 264 vs 266 wins (9/11), b2k 0-449 270 vs 272 (4/6). Neutral: only ~7% of late losses have an open
  slot, and there the forecast's "nothing" is as often right.
- **Deeper in-round search** (v71 losses: 838 of 1,590 end at 70%+ of the target, so the last round looked like the
  lever). Paces (`rs-paces=0.7+1+1.5`: the round search's "keep going while score x hands left reaches pace x the
  target" rule run at three paces, each act taking the pace with the most hits): c2k 0-449 262 vs 266 wins (11/15,
  z = -0.8). Depth 2 (`rs-depth2=16,rs-depth2-hl=3`: at the first decision with 2-3 hands left, behind, discards left,
  play-best vs the best discard each judged by 16 playouts of the base policy on reshuffled unseen cards): 264 vs 266
  (5/7), 26 games changed, 3x slower (unrestricted 9.5x). Neutral both: the close losses are draws that never came,
  not a discard the one-step search got wrong. Both stay lab flags.
- **Skips at ante 8 by forecast** (`skip-forecast-add=8,skip-fc-from=8`: money is worthless after the last boss and the
  ante-8 shops rarely buy, so a tag might be worth more than the blind): c2k 0-449 256 vs 266 wins (13/23, z = -1.7), 175
  games changed. The forecast skips often and the lost shops cost more than its tags bring. The one tag with a clear
  mechanism, a Boss Tag against Violet Vessel (it rerolls into another finisher), is tested alone below.
- **v72, a Boss Tag against Violet Vessel** (`boss-tag-skip=Violet_Vessel`, now the default; `no-boss-tag-skip` = v71). A
  Boss Tag rerolls the ante's boss, and at ante 8 rumbot's pool, like the game's, holds only the other finishers (the
  current one is used, so it cannot come back). Violet Vessel ended 53% of the v71 runs that met it; the other finishers
  9-21%. So when an ante-8 Small or Big blind offers a Boss Tag and the boss is Violet Vessel, the bot skips the blind
  (the skipped shop and cash matter little at ante 8). Only those games can change: the 611 seeds where v71 met Violet
  Vessel, 34 + 31 changed (a Boss Tag on offer in ~11%). c2k 144 vs 135 wins (10/1), b2k 159 vs 151 (9/1); together
  19 vs 2 games won by only one side (z = 3.7). Full sets (v71 rows with these seeds replaced): b2k 1,204 wins (60.2%),
  c2k 1,223 (61.2%). v72 with no flags replays the flagged games (30 seeds, 0 changed). Rerolling Crimson Heart or
  Verdant Leaf would not pay: the average other finisher kills ~24% of the runs that meet it, more than either.
- **v73, Amber Acorn's shuffle undone** (`acorn-order`, now the default; `no-acorn-order` = v72). Amber Acorn turns the
  jokers face down and shuffles them as its blind starts, and v72 played the round in that order (the v57 order search
  ran in the shop only), so an xMult joker could land left of the +Mult ones or a copier next to the wrong joker. Jokers
  can be moved during a round, and the state still names them face down, so the bot now rearranges them to the searched
  best order at the first hand. Only games that meet Amber Acorn change (651 seeds, 19 + 24 changed): c2k 310 vs 297
  wins (16/3), b2k 305 vs 285 (22/2); together 38 vs 5 games won by only one side (z = 5.0). Amber Acorn deaths 61 -> 25.
  Full sets: b2k 1,224 wins (61.2%), c2k 1,236 (61.8%). v73 with no flags replays the flagged games (30 seeds, 0
  changed). Real-game caveat: this assumes BalatroBot's `rearrange` takes face-down jokers mid-round (rumbot's view
  allows it, as BalatroBot allows rearranging in SELECTING_HAND).
- **Joker order every round** (`round-order`: v73's in-round rearrange at every round's start; jokers a Riff-raff makes as
  a blind starts land rightmost, past the xMult the shop put last): c2k 0-449 plus every other Riff-raff seed of both
  sets, 730 games, 4 changed, all 4 won by the flag. Correct and rare; to ship with the next change.
- **Luchador** (its sale disables the current boss: Violet Vessel's target / 3, The Wall's / 2; the bot never sold it;
  55 of 4,000 v73 runs hold it): sell at the ante-8 boss (`luchador=8`) 34 vs 33 wins (2/1); at any boss from ante 6
  31 vs 33 (2/4); at the first boss met 30 vs 33 (3/6). Selling early throws away a later, harder boss; at ante 8 it is
  free but rare. `luchador=8` to ship with the next change.
- **Boss Tags against ordinary killers** (`boss-tag-skip=Violet_Vessel+The_Wall+The_Needle+The_Water+The_Mouth+The_Eye`;
  v73 death rates when faced: The Wall 12%, The Needle 8%, The Water 8%, The Mouth 7%, The Eye 7%, most others 1-5%):
  c2k 0-449 268 vs 267 wins (6/5), 54 changed. Before ante 8 the skipped blind's cash and shop cost about what the
  reroll saves. Finishers when reached (v73, 4,000 games): Violet Vessel 50%, Crimson Heart 17%, Verdant Leaf 14%,
  Cerulean Bell 8%, Amber Acorn 4%; rerolling any but Violet Vessel lands on a worse average (~19-20%).
- **Spending out against Violet Vessel only** (`final-spend,final-sure-se=0` on the 288 c2k seeds that met it, where the
  run is a coin flip and the money is worthless): 146 vs 144 wins (16/14). A third loss for spending the ante-8
  reserve: the forecast's extra buys are noise even when the stakes are highest.
- **v74, played-card order** (`card-order`, now the default; `no-card-order` = v73). Cards score left to right, so a Mult
  card before a Glass card, or the best card first under Hanging Chad or Photograph, scores more; v73 played the chosen
  cards where they sat in the hand. Before each play the bot now moves them to the front in the order that scores most
  (all orders of up to 5 cards, kept only if 0.5% better). Neutral when tried around v58 (1,000 seeds, 50 changed, the
  reorders mostly on plays that cleared anyway); the in-round search since v64 plans with exact scores, so a better
  order now counts in close rounds. c2k 0-449 272 vs 267 (7/2), then both full sets: c2k 1,259 vs 1,236 wins (41/18),
  b2k 1,238 vs 1,224 (40/26); together 81 vs 44 games won by only one side (z = 3.3), +0.018 ante. v74 with no flags
  replays the flagged games (30 seeds, 0 changed). Re-run old neutral ideas on today's bot: the bot around them changed.
- **Old neutral flags retested on v74** (after `card-order` paid on its retest): `tarot-measure` (tarot targets by
  measured mean best play over 24 deals) c2k 0-449 257 vs 272 wins (42/57), -0.098 +- 0.041 ante: worse, as at v57.
  `toss-plain` (discards throw plain cards before enhanced, editioned or sealed ones) 271 vs 272 (5/6): neutral.
- **v75, two rare fixes shipped together** (`round-order`, `luchador=8`, now defaults; `no-round-order`, `no-luchador` =
  v74): the joker order search at every round's start, and Luchador sold at the ante-8 boss. On the 366 seeds of both
  sets that hold Riff-raff or Luchador: 234 vs 232 wins (2/0); with the v73 runs above, 8 vs 1 in all. Full sets: b2k
  1,239 wins, c2k 1,260. v75 with no flags replays the flagged games (13 seeds, 0 changed).
- **Rollouts in the best card order too** (`rollout-card-order`: the forecasts' rollouts reorder played cards like v74,
  when a Glass or Polychrome card or a first-card / per-card xMult joker makes order matter): c2k 0-449 267 vs 272 wins
  (27/32), -0.044 +- 0.034 ante. Like every rollout-play upgrade so far, it moves the forecast's comparisons without
  making them better. Dropped.
- **The auto-buy bar retested on v75** (`sure-se`, 1 SE): `sure-se=0.5` c2k 0-449 249 vs 272 wins (39/62, z = -2.3),
  -0.064 +- 0.043 ante; `sure-se=1.5` 275 vs 272 (46/43). A lower bar now costs games (at v69 it was neutral, 47/57):
  today's forecast buys more than it should at 0.5 SE. 1 SE stays; the optimum is flat above it.
- **256 round-search shuffles retested on v75** (`round-search=256`, 128): c2k 0-449 270 vs 272 wins (13/15),
  +0.051 +- 0.038 ante, 18 vs 15 s a game. Only 28 games change; 128 stays.
- **The Arm in the scorer** (a 60-game estimate audit on v75: 89% of plays without Misprint, Lucky cards or Bloodstone
  exact; under The Arm every estimate was 13-34% high, because the game takes the played hand's level before it
  scores and the bot ignored the boss). `arm-fix` scores plays there a level lower (first play then exact); `arm-keep`
  also makes a clearing play prefer a hand at level 1, which loses nothing for good. On the 522 c2k seeds that meet
  The Arm: arm-fix 337 vs 341 wins (8/12), with arm-keep 338 vs 341 (16/19; vs arm-fix 8/7). Neutral: The Arm ends ~0.7%
  of runs, and the round search and forecasts already play on the real rules. Both stay lab flags.
- **128 forecast rollouts retested on v75** (`fc-n=128`, 64): c2k 0-449 265 vs 272 wins (46/53), -0.036 +- 0.054
  ante. Neutral, as on v64; 64 stays. (Sell-to-use jokers checked too: Invisible Joker is held in 15 of 4,000 v75
  games and the forecast cannot sell a ready one, Diet Cola in 18: too rare to matter.)
- **Rollouts in the searched joker order, retested on v75** (`fc-order`; neutral on v57, before the round-start order
  search): c2k 0-449 272 vs 272 wins (14/14), -0.022 +- 0.018 ante. Still neutral: the forecast's comparisons barely move.
- **The joker prior retested on v75** (B = 1 through ante 6): half weight (`joker-prior=0.5`) c2k 0-449 269 vs 272 wins
  (36/39), +0.013 +- 0.034 ante: neutral. Through ante 8 (`joker-prior-to=8`) 253 vs 272 (14/33, z = -2.8): worse, as
  ante 7 was on v61. Late, the forecast's rollouts see the rest of the run and the ante-5 values only mislead them.
  Through ante 5 only (`joker-prior-to=5`): 276 vs 272 (18/14); on c2k 0-899 558 vs 560 (34/36), +0.000 +- 0.012 ante:
  neutral; ante 6 stays.
  On v76, B = 1.5 (`joker-prior=1.5`): c2k 0-899 583 vs 562 wins (69/48, z = +1.9), but b2k 0-899 561 vs 565 (61/65)
  and mean ante lower on both (-0.028 +- 0.026, -0.064 +- 0.025). Together 130/113 (z = +1.1): neutral, B = 1 stays.
  The fourth time a stronger prior led one set and not the other.
- **The forecast's tail model retrained on ~74k v70+ lab games** (`VALUE_MODEL=samples/cloud-lab/value_model_v70w.json`,
  `ptrain_w.py`: the base inputs, each of the 3,992 seeds weighted once per ante since lab dirs replay the same seeds;
  unweighted, the repeats overfit). The built-in model (5,000 v32 games) is far off for today's bot: mean P(win) 0.20 at
  ante 2 where v76 wins 63%, log loss worse than a constant at every ante (`vmeval.py`). The refit is calibrated and
  ranks better out of sample (AUC 0.71 / 0.74 / 0.76 / 0.77 at antes 5-8, was 0.69 / 0.71 / 0.72 / 0.69). In play, c2k
  0-449: 267 vs 273 wins (37/43), -0.040 +- 0.040 ante; at half the tail weight (`value-tail=0.25`, the old model's
  effective weight, as calibrated P(win) runs ~2x higher) 268 vs 273 (31/36). Neutral both ways: a better P(win) at the
  horizon does not make better shop calls, as the v54 and v75 retrains found (v54: 624 vs 640, at 0.25 641 vs 640, the
  same pattern). Three retrains on 2k-74k games agree: leave the tail model alone.
- **Smaller discards offered** (`disc-more`: the preserve discard, which cycles what the best play does not score, also
  offered cut to its 1..n-1 lowest cards; every other discard plan throws the most cards it can): c2k 0-449 274 vs 273
  wins (29/28), -0.031 +- 0.038 ante. Neutral: the round search already weighs keeping cards, so more of the same kind
  of option changes little.
- **Two old play/forecast knobs retested on v76** (c2k 0-449): a looser play-now ratio while discards left >= hands left
  (`play-now-spare=0.8`, v55: 874 vs 862) 266 vs 273 wins (23/30), +0.031 +- 0.029 ante; rollouts that discard only when
  further behind (`rollout-behind=0.6`, v54: 427 vs 419) 268 vs 273 (56/61), -0.053 +- 0.055 ante. Both still neutral.
- **Packs take The Soul and Wraith** (`soul-take=1,wraith-take=0.3`). The pack Picker valued every Spectral card it has no
  rule for at 0, so v76 never took The Soul (no Legendary joker in 4,000 games) or Wraith. With values (The Soul 1.0 with a
  free slot, above any joker; Wraith 0.3 - $0.01 per dollar it takes), 20 of 1,800 games got a Legendary (Chicot 5,
  Perkeo 4, Triboulet 4, Caino 4, Yorick 3); ~6% of games change, mostly by the forecast's sampled packs. c2k 0-899 565 vs
  562 wins (14/11), +0.011 +- 0.012 ante; b2k 0-899 564 vs 565 (11/12), -0.002 +- 0.011. Soul alone c2k 0-449 4/3.
  Together 25/23: correct, too rare to measure.
- **v77, a rules-correctness release** (`stone-fix`, `arm-fix`, `soul-take=1`, `wraith-take=0.3`, now the defaults;
  `no-stone-fix`, `no-arm-fix`, `no-soul-take`, `no-wraith-take` = v76). Each fix makes the bot read the game as it is
  and was too rare to measure alone; together c2k 0-899 561 vs 562 wins (26/27), -0.004 +- 0.014 ante; b2k 0-899 566 vs
  565 (20/19), -0.009 +- 0.015. No harm in the lab, and the real game gets the right reads; identity check 30/30. Version
  rows: every seed of both sets played on v77 (b2k 1,254 wins, c2k 1,257); seeds 900-1999 had been v75 rows, and their
  replays moved b2k +13 (36/23) and c2k -8 (24/32), which is the noise of 1,100 games.
- **Fuller clearing-play estimates retested on v77** (`clear-pick2,round-search-played`: clear_pick also weighs Supernova,
  Space Joker, Midas Mask, Lucky Cat, glass and money; the round search sees hand types played earlier in the round), c2k
  0-899: 558 vs 561 wins (28/31), +0.008 +- 0.015 ante. Neutral, as on v69 and v75.
- **Paired decision flips (option 2: a learned shop correction; `flip-shop`/`flip-rand`/`flip-salt`, `flipq.sh`,
  `flipan.py`).** One forecast-backed shop decision per game is taken the other way; lab games are deterministic, so the
  game matches its v77 partner up to the flip and the outcome difference is that decision's real value under the bot's
  own play. First 1,373 flips (c2k salt 1): the alternatives lose (81/114 games won by only one side), so the bot's
  calls are mostly right; buying a pack the forecast rated ~0 lost 34/59 (z = -2.6), skipping a bought pack gained
  +0.76 +- 0.35 blinds but on a few outliers. A higher bar for CodeJev's item buys (`item-se=2`, was 1 SE): c2k 0-899
  564 vs 561 wins (84/81), +0.020 +- 0.030 ante: neutral (the bot already skips the losing ~0 packs). Collection goes on.
  At 5,176 flips (salts 1-2 and most of 3) the picture holds: -0.050 +- 0.030 blinds, 290/370; skipping a bought pack
  +0.20 +- 0.16 blinds (26/19, n=301). The flips found a crash in shipped code: a forecast rollout whose item use empties
  the hand (a card-destroying item on a small hand, not pinned down) panicked in `Policy::decide` (2 of ~10,000 flipped games; the bot's own games never
  reached it). The rollout now ends as a loss there, like the empty-hand check before the item use; games that ran are
  unchanged.
  At 6,109 flips the joker-swap lead (swaps rated >= 0 but under the 1-SE bar: +0.35 +- 0.18 blinds, 8/2, at 2,083)
  had faded to +0.006 +- 0.134, 10/7 (n=157; salt 1 carried it). All swaps rated >= 0: +0.08, 14/7 (n=184). Bought
  whenever the forecast rates them above zero (`swap-se=0`), c2k 0-449: 264 vs 268 wins (27/31), +0.009 +- 0.025 ante.
  Neutral: the 1-SE bar stays for swaps too.
  At 6,869 flips (salts 1-4; the salt-4 games alone, c2k 2,000 + b2k 450, are v77 with one random decision flipped:
  1,246 vs 1,257 and 281 vs 286 wins) the total is -0.045 +- 0.026 blinds, 394/494. One lead: skipping a buy the
  code made at antes 1-3 won 27/11 games (n = 198), though antes 4-6 go the other way (11/26) and every skip pooled is
  44/40, so it was picked out of eight bins. `item-se=3,item-se-to=3` (the code's item buys need 3 SE up to ante 3),
  c2k 0-449: 270 vs 268 wins (26/24), +0.056 +- 0.038 ante. Neutral: the lead was noise.
  Bundled with `setup-play=clear` (the other recent mean-ante lean), c2k 450-899: 298 vs 293 wins (38/33), +0.031 +-
  0.049 ante. Neutral: two small leans do not add up to a gain.
- **Loss review, v77** (10 losses read by hand, plus wins against losses over all 4,000 games, from the round
  snapshots). Losses are late (c2k: 491 of 743 at antes 7-8) and far short, not near misses: the Violet Vessel losses
  read had a best hand of 23k-52k against 300k. No single decision stood out. What separates wins from losses is the
  build: xMult jokers (Polychrome included) at the start of ante 5, 1.32 vs 0.94, and of ante 8, 1.88 vs 1.33 (both
  sets alike); money at ante 8, $40 vs $32; the most-played hand's level, 5.2 vs 4.7. In wins and losses alike ~40% of
  planet levels sit on hands played under 10% of the time, and the deck is never thinned (52 -> ~55 cards). These are
  plan decisions (commit to a hand, chase xMult, shape the deck) that a few-ante rollout with the bot's own play cannot
  value; the rule-based versions failed on v27-v35 (above). LLM players for comparison: BalatroBench's best was
  Gemini 3 Pro at 9/15 wins; a community fork (v1.1.1) has gpt-6.1-sol 11/15, Claude Opus 5.5 3/5, Haiku 5.5 and
  Sonnet 5.5 0/15.
- **LLM shop strategist in the loop (pilot)** (`agent-dir=D`, `scripts/lab/agentq.py`, `scripts/lab/agent_brief.md`):
  Haiku subagents (Claude Code's Agent tool, no API key) take the shop decisions; the bot writes each decision (board,
  hand levels with times played, order-free deck counts, options with forecasts, the code's choice) and waits for the
  answer. About 30-60 decisions and 90-100k subagent tokens a game. Batch 1, c2k seeds 0-23, close calls only: 13 vs
  11 wins against v77 (5/3 games won by only one side), -0.62 blinds a game; its only-wins were late rescues (xMult
  buys, no planets for unplayed hands), its losses two early deaths after early overrides. The code's confident buys
  and the planet rule bypassed the agent (one sold its The Order), so batch 2 routes every shop decision. Batch 2, c2k
  seeds 24-47 (v77 won 19): 18 vs 19 wins (1/3), -0.96 blinds. Together 31 vs 30 (6/6), -0.79 blinds a game: Haiku
  matches the forecast bot, no better. Gaps found on the way: pack picks are still the code's (it sold an xMult the
  agent had just bought), swap options did not show the shop card's edition (the agent overrode a Holographic
  Driver's License as a "simulator quirk"; the forecast was right), and jevlab capped agent runs at one game per core.
  Batch 3 (`agent-from=3`: antes 1-2 stay with the code, where the pilot's losses began; pack picks go to the agent
  too; same 48 seeds): 28 vs 30 wins (5/7), +0.02 +- 0.08 ante, 2,723 decisions with 0 timeouts. Neutral again. Seeds
  won by only one side in both runs split evenly (agent G6MTPMNN, VGDW4G9K, XKJN7TMN; code F8QEJV91, P2RY2LMN,
  RZSTXX2S), so the difference is chaos, not a style. What the agents got wrong: misread `replace_X_Y` and sold the
  wrong joker (now rendered "SELL X (you lose it), then BUY Y: effect"), took a targeted tarot with no target in hand
  (the take failed and was offered again; such a card is no longer offered), and misread bosses (Verdant Leaf's sale
  is in the blind, not the shop). What they say the forecast misses: Hologram's growth rate, Madness eating jokers,
  The Arm/The Ox.
  Sonnet (same setup, the fixes above, same 48 seeds; 16 subagents at once hit the 5-hour usage limit after ~2 h, so
  the 9 games a stopped agent was in were replayed with 3 subagents; 2,907 decisions, all answered): 32 vs 30 wins
  (6/4), -0.08 +- 0.09 ante; against Haiku batch 3, 8/4 games won by only one side. Neutral too. Three batches of 48
  agree: an LLM on top of the forecast neither helps nor hurts; it mostly confirms the code (overrides are 15-30% of
  decisions and cancel out). Seeing a 5-point win-rate gain at 2 SE would take ~320 paired games (~20% go to one side), ~30M subagent tokens.
- **How short v77's losses fall** (all 4,000 v77 games, 1,489 losses): 66% die at antes 7-8 (ante 8: 600). The median
  ante-8 loss ends at 67% of the target; 30% reach 80%, 29% stay under half. Build power (p75 of `snaps.power`, log10) at
  each ante's first shop, wins / died at ante 8: ante 3 3.33 / 3.35, ante 5 3.93 / 3.88, ante 7 4.28 / 4.17, ante 8
  4.42 / 4.26. The same builds through ante 3, then winners pull ahead to ~1.45x by ante 8: about one x1.5 joker. Power
  grows ~1.4x an ante from ante 6, the targets 1.4-1.75x.
- **The forecast horizon retested on v77** (does a rollout that reaches the end of the run value scaling?), c2k 0-449,
  v77 = 268 wins. 8 bosses (`fc-bosses=8`): 262 wins (40/46, z = -0.65), +0.009 +- 0.039 ante, 137 games changed.
  8 bosses with rollouts that buy the highest-valued joker (`fc-bosses=8,rollout-shop-value`): 266 wins (51/53, z =
  -0.20), -0.067 +- 0.053 ante, 171 changed; against the plain 8-boss arm 44/40. Ante-8 deaths 70 / 71 (v77 70) and
  power entering ante 8 4.39 / 4.36 (v77 4.38) do not move. Neutral both ways: v62's 8-boss loss (306 vs 333) is gone,
  and so is any gain. With the flips, the tail retrains and the LLM strategist this is the fourth way of re-valuing
  the options v77 already considers that changes games and not wins. What is missing is more likely what v77 never
  does (thin the deck, level the hand it plays, feed jokers that grow) than a choice it gets wrong.
- **A network cloned from v77's decisions outside rounds** (the first step of the learned policy; `native/rlcore`,
  `native/rlenv`, `scripts/rl/`). 1,000 v77 games on e16k 0-999 logged as raw simulator actions (`JEVLAB_RLLOG`; 140,140
  decisions, none the 723-action vocabulary could not express), a small network trained on them (`train_bc.py`), and
  the network put back into jevlab for every blind-select, shop, pack and cash-out decision while v77's code plays the
  rounds (`JEVLAB_RLPOLICY`). It picks v77's action on 74% of non-forced held-out decisions (shop 63%, pack 73%; always
  picking the most frequent action gets 48%), and that stops rising after ~800 games. Wins on c2k 0-449, v77 = 268:
  v77's shops without the round search (`no-round-search`) 252 (16/32, z = -2.3); the clone with the round search 95;
  the clone without it 83 (632 training games) and 99 (1,000); with sells weighted 3x in training 121 (63/41 against
  unweighted), and 154 on c2k 450-899 where v77 wins 293. In the rollouts' round player instead of v77's (`rlenv`, 160
  games/s) the same kind of clone wins 11 of 450. So: three quarters agreement is half of v77's wins (errors compound
  over ~110 decisions a game); the round search is worth ~14 wins in 450 whoever shops, so training can run without it
  at ~1 CPU-s a game (4 games/s on 4 cores; half of that is the joker-order search run on every shop step); and the
  rollouts' round player is no stand-in for v77's. Selling is what the clone misses most: 4,902 of v77's 4,905 sells
  are the first half of a swap (slots full, a buy follows at once), and it finds 6% of them unweighted, 18% at 3x.
- **Reinforcement learning from the clone: the first run climbs** (`scripts/rl/train_rl.py`, run `rl-ppo-a`). Setup:
  rlcore schema v2 makes sell-and-buy one action (`replace_joker`; the 1,000 v77 games logged again, identical games);
  PPO from the clone on fresh seeds every iteration (never b2k, c2k or e16k), 800 games an iteration with the policy
  sampled, v77's round play without the round search and without the joker-order search on shop steps
  (`JEVLAB_RLORDER=dagger`, 5.6 games/s, -3 wins in 450); reward = blinds passed / 24 + 1 for a win; a small separate
  critic (one on the full observation memorises games; this one explains ~10% of the return's variance). After 30
  policy iterations (24,000 games, 1.85 h on 4 cores): sampled win rate 13% -> 27%, mean ante 5.7 -> 6.6; argmax on
  300 held-out seeds (e16k 15000-15299) 71 -> 110 wins (68/29 by games won by only one side, z = 4.0), mean ante 6.31
  -> 7.13; still rising when the chunk ended. It swaps jokers more as it improves (4.2 -> 6.3 a game sampled).
  Two things the clone step taught on the way: the swap as one action makes the *clone* worse (best v2 clone 101 wins
  on c2k 0-449 against 121 for v1 with sells weighted, two training seeds, z ~ -2), kept because exploration needs it;
  and the clone under-buys packs (a third fewer from ante 4) and vouchers and holds $4-6 more than v77
  (`behaviour.py`, 106 held-out games).
  After 58 policy iterations (46,400 games, 3.7 h): sampled win rate 33%, held-out argmax 131-144 of 300, and on c2k
  0-449 without the round search (`rl-ppoa61-nors`) 205 wins: the clone it started from 101 (132/28, z = +8.2), v77's
  shops in the same setting 252 (61/108, z = -3.6), v77 268. Deaths by ante 1-8: 1 5 6 13 28 48 72 72 (v77: 4 6 6 6
  13 29 48 70), so what is left is mostly antes 5-7. Still rising, more slowly (+14 points sampled in the first
  chunk, +6 in the second).
- **Why the first PPO run flattened** (`rl-ppo-a` stopped at 71 policy iterations, 57,000 games: sampled 34%,
  held-out argmax 129-149 of 300, c2k 0-449 192 wins at iteration 74 against 205 at 61). Three things measured:
  - *The critic is not the wall* (`varstudy.py`, 1,000 fresh seeds x 4 rollouts of the iteration-74 policy). The seed
    explains ~38% of the win's variance (417 seeds never won, 97 always). A per-seed baseline (the other rollouts'
    mean return) lifts the critic's out-of-sample explained variance from 0.16 to 0.36, yet the advantages change
    little (correlation 0.74 with the run's, 12-24% less spread) and a 45-minute run with it stayed on the plateau.
    A scoring-power input adds nothing to the critic; the full observation helps a little from 2,000 games on.
  - *The reward paid for ante -1*: counting blinds passed pays a losing run more with Hieroglyph or Petroglyph. v77
    never buys them, the policy did in 16% of games. Masking them changes nothing (192 vs 192, 12/12), so it gamed the
    reward without costing wins; the reward is position-based from `rl-ppo-b` on.
  - *The policy holds $62-68 leaving the shop at antes 5-8 (v77 $26-31) and that money is not idle.* Forcing a
    reroll whenever it would leave with money above a floor loses games, the lower the floor the more: floor $45 176
    wins (42/58), floor at the interest cap 150 (47/89, z = -3.6), floor $10 84 (28/136). An extra reroll leads to
    0.2 purchases, and a poorer policy buys fewer packs and jokers later. It takes the jokers v77 buys late more often
    than v77 does and swaps 45% more (4.4-4.7 a game against 3.1), partly churn (Swashbuckler and Odd Todd are among
    both its most-sold and most-bought). Its scoring margin against the boss target falls through the late antes like
    v77's and sits 0.03-0.06 log10 lower from ante 5.
  Exploration costs it about 13 points (sampled 34%, argmax 47% on the same games' seeds): ~25 off-argmax actions a
  game, the lone joker sales the worst.
- **The policy's late shops are where it loses** (`JEVLAB_RLANTES=lo-hi`: the network decides outside rounds only in
  those antes, v77's handlers and forecasts decide the rest; c2k 0-449, no round search, `rl-ppo-a` iteration 74):

  | who shops | wins | vs policy alone (192) | vs v77 (252) | deaths by ante 1-8 |
  |---|---|---|---|---|
  | policy antes 1-4, v77 from 5 (`rl-ho-p14`) | 238 | 91/45, z = +3.9 | 74/88, z = -1.1 | 2 4 4 15 23 33 59 72 |
  | v77 antes 1-4, policy from 5 (`rl-ho-p58`) | 152 | 66/106, z = -3.1 | 19/119, z = -8.5 | 3 8 7 5 51 71 92 61 |

  The policy's first four antes are about as good as v77's and no mix beats v77. Handed the policy's $49 at ante 5,
  v77 rerolls 4.6 times there (the policy 1.3), buys 2.3 jokers and leaves ante 8's shops with $28 (the policy $63).
  Handed v77's $18, the policy saves back up to $57-63 by antes 7-8 instead of building, and does worse than on its
  own. The ante is the state's `ante_num`, which turns when the boss round closes, so a whole shop visit always has
  one side. A second run from the same policy with the position-based reward and entropy 0.003 (`rl-ppo-b`, 10
  iterations, 8,000 games) stayed flat: held-out 141, 145, 141 of 300, sampled 31%.
- **Teaching the policy v77's late decisions (DAgger) makes it worse** (`gen_dagger.sh`, `train_dagger.py`: the
  policy plays antes 1-k for k = 4..7 on e16k training seeds and v77 labels the rest, 2,000 games a round; fine-tuned
  from iteration 74 with a KL keep term on its own antes 1-4; c2k 0-449, no round search). Held-out agreement with
  v77 at antes 5+ rises from 58% to 77%, yet round 0 wins 154 (43/81 against the policy's 192, z = -3.4; 3x weight on
  sales and swaps 155) and rounds 0+1 167 (55/80, z = -2.2). The early game is kept (deaths by ante 4: 26-32 against
  26). It learned when v77 spends, not what v77 buys: rerolls 81% right and leaving the shop 82%, but when v77 swaps
  a joker it swaps 31% of the time and then picks the same pair 31% of the time (exact swap agreement 10%, unchanged).
  So it spends down to v77's $28-45 at antes 5-8 and buys fewer jokers than before (0.4-1.0 a shop visit at antes
  6-8 against the policy's 1.8). With the forced-reroll result above, both failures say the same thing: this network
  cannot value a joker for the build in front of it, which v77 does with 64 rollouts per option.
- **A network that scores jokers with shared weights copies v77's joker choice much better** (`screen_items.py`,
  offline: v77's 253k labelled records from 3,988 games, test on 10% of games held out; no games played). The
  measure is the model's top choice among the legal joker-acquiring actions on records where v77 acquired a joker:

  | model | lone buys (n = 287, chance 0.48) | swaps (n = 1,531, chance 0.14) | swap recall |
  |---|---|---|---|
  | flat MLP (as in every run so far) | 0.79 | 0.32 | 0.28 |
  | item scorer, mean over owned jokers | 0.91 | 0.54 | 0.30 |
  | item scorer, attention over owned jokers | 0.90 | 0.56 | 0.40 |

  The flat MLP has separate output weights for each shop slot and each (sold joker, slot) pair; the item scorer runs
  one small MLP over (context, shop joker, sold joker, owned-joker summary) for every buy and swap. Its advantage is
  there at a quarter of the data (0.53 at 997 games, 0.53 at 1,994, 0.56 at 3,988; the flat MLP 0.29, 0.32, 0.32),
  and both curves are nearly flat, so more v77 labels will not close the rest; whether to swap at all stays hard
  for every model. Whether it wins more games is untested here.
- **The item scorer in play: better copies, no more wins** (rlcore `net.rs` reads weights format 2, the flat body
  plus a shared scorer for buy_joker and replace_joker; `nets.py`, `train_item.py`, `netparity.py`: Rust and PyTorch
  logits agree to 2e-5 on 2,000 records; 45 against 22 microseconds a decision; c2k 0-449, no round search). The
  item-network analogue of the DAgger network (`rl-it-mix`: iteration 74's own antes 1-4, v77's labels from ante 5)
  wins 166 against the flat one's 167 (61/62) and iteration 74's 192 (66/92, z = -2.1), although it picks v77's
  joker on 55% of late swaps against 33%. A clone of all v77 labels (`rl-it-clone`) wins 154; the flat clones won
  99-121, but on less data, so that gain is not attributed. Both item networks acquire fewer jokers late than the
  flat ones (0.2-0.7 a shop visit at antes 6-8): which joker was not what limited play, when to acquire one is.
- **PPO from the item network passes the flat network's plateau** (`rl-ppo-item`: `train_rl.py --init
  runs/_rl/item/mix`, entropy 0.003, position progress, lr 0.0002, 800 games an iteration; binary rl12; saved in
  `models/rl/ppo-item`). Held-out argmax wins of 300 (e16k 15000-15299) at policy iterations 0, 5, 10, ...: 115, 126,
  137, 144, 155, 159, 161, 162, 158, 153, 156; the flat runs stopped at 129-149 (run A, 71 iterations) and 141-145 (run B). Sampled
  wins rose from 31% to 41-43% (flat: 34%). c2k 0-449 without round search:

  | policy | games trained | wins | mean ante | deaths at antes 1-5 / 6 / 7 / 8 |
  |---|---|---|---|---|
  | `rl-it-mix` (start) | 0 | 166 | 7.03 | 61 / 66 / 69 / 88 |
  | iteration 26 | 18,400 | 210 | 7.31 | 44 / 38 / 60 / 98 |
  | iteration 40 | 29,600 | 224 | 7.35 | 42 / 39 / 53 / 92 |
  | iteration 55 | 41,600 | 214 | 7.20 | 59 / 36 / 59 / 82 |
  | flat, iteration 61 (best) | 46,400 | 205 | 7.18 | 53 / 48 / 72 / 72 |
  | v77 without round search | | 252 | 7.36 | 36 / 41 / 45 / 76 |

  Iteration 40 against the flat best 77/58 (z = +1.6), against the flat policy with v77 from ante 5 (`rl-ho-p14`, 238)
  70/84 (z = -1.1), against v77 without round search 69/97 (z = -2.2), against v77 268 with it 58/102 (z = -3.5). The
  policy now reaches as far as v77 on average and loses more of the ante 7 and 8 games; a game takes 1.2 s against
  v77's 41 s (its forecasts). So the item scorer did not help a copy play (entry above) but does help learning from
  play: the same weights learn about every joker at once. It stopped rising after about 35 policy iterations
  (iteration 55 against iteration 40: 51/61), so the new plateau is 210-224 on these seeds, 155-162 of 300 held out.
- **The item-network policy's early game equals v77's; its late shops lose at every late ante** (iteration 40,
  `JEVLAB_RLANTES`, which now takes several ranges; c2k 0-449, no round search; v77 252, the policy alone 224):

  | the policy decides antes | wins | against v77 252 | seconds a game |
  |---|---|---|---|
  | 1-4 (v77 from 5) | 252 | 78/78 | 10 |
  | 5-8 (v77 until 4) | 208 | 35/79, z = -4.1 | 10 |
  | 1-4 and 6-8 (v77 only at 5) | 226 | 68/94 | 4.6 |
  | 1-4 and 7-8 (v77 at 5 and 6) | 226 | 73/99 | 8.0 |

  The early game, level with v77's, is played differently: it leaves ante 4 with $51 on average against v77's $18
  (fewer jokers and rerolls at antes 3-4) and dies less in antes 1-3 (7 against 18) and more at ante 4 (14 against 5).
  With the flat policy this handover won 238 and the late one 152. From the same ante-4 states v77 buys 2.4 jokers
  at ante 5 and the policy 1.5 (same rerolls, $7-11 more kept through antes 5-7), but handing v77 only ante 5, or
  antes 5 and 6, wins nothing back (226 against 224): the loss moves to the antes the policy still shops (deaths at
  antes 7 and 8: 67 and 85 with v77 at 5-6, 48 and 78 with v77 to the end). Two antes of the policy's shops at the
  end cost 26 wins: v77's forecast plays out the blinds that remain, and near the end that is close to an exact answer
  to "does this purchase win the run", which a network without a simulation has to guess.
- **PPO on antes 1-4 against v77's late game moved the play and not the wins** (`train_rl.py --antes 1-4`: the network
  decides and learns only there, v77 without the round search plays antes 5-8; 500 games an iteration, ~10 s a game;
  from `rl-ppo-item`'s iteration 55). `rl-ppo-early` (lr 1e-4, 12 updates, KL 0.002 an update): sampled wins flat at
  55.3% (51-59% an iteration), held out 173 -> 175 of 300. `rl-ppo-early2` (lr 3e-4, 8 updates, KL 0.006-0.010):
  sampled wins 56.0, 57.6, 58.2, then 53.8, 51.2, 53.0, 52.0, 49.4% as the entropy rose from 0.32 to 0.40 (the fall is
  the sampling, not the policy). Its last policy at argmax, on c2k with v77 from ante 5, against the policy it started
  from:

  | c2k seeds | trained (10,000 games) | start | only one side wins |
  |---|---|---|---|
  | 0-449 | 254 | 245 | 58/49 |
  | 450-899 | 276 | 285 | 47/56 |
  | 0-899 | 530 | 530 | 105/105 |

  (v77 without the round search 252 on 0-449; full v77 561 on 0-899.) The play did change: -0.131 +- 0.044 ante, deaths
  at ante 4 46 against 25 and at antes 7-8 197 against 233, 0.28 blinds skipped at ante 1 against 0.10, more jokers
  bought at antes 3-4 (2.8 against 2.3). It trades early deaths for late survival one for one. Stopped. The win bonus
  through four more antes of v77's play is too noisy a signal at this size: one iteration's win rate has an SE of 2.2
  points and the critic explains 5-10% of the return, so a real +1 to +2 points would need several times these games
  to learn and ~2,500 paired games to see. Policies: `runs/_rl/keep/ppo-early2-it9.brlw` (not kept in git).
- **The policy's early game inside the full bot** (`models/rl/ppo-item/it40.brlw` at antes 1-4, `JEVLAB_RLANTES=1-4`,
  v77 with the round search for everything else), c2k 0-899 on a new container (v77 replayed there: 268 and 293 wins
  on the two halves, as before; 19.0 s a game on its faster cores): 544 vs 561 wins (138/155, z = -0.99), +0.004 +-
  0.049 ante, 12.4 s a game (-35%); halves 256 vs 268 (71/83) and 288 vs 293 (67/72). Without the round search it was
  252 vs 252. Not separable from level, and 17 wins short both ways of calling it: too close to v77 to learn from and
  not safe as a faster stand-in for it. Left as a lab mode.
- **v77 against itself: the noise floor** (`fc-salt=S`, S = 1-3: the same bot with other rollout seeds, so only the
  luck inside its forecasts changes; rows in `docs/samples/cloud-lab/rows/c2k-v77-salt*`). c2k 0-449, each salt
  against the plain run: 276 vs 268 (68/60), 261 vs 268 (59/66), 268 vs 268 (63/63). **28% of games are won by only one
  of two identical bots**, so +-10 wins on 450 seeds is noise and a gain needs about +3 points (14 wins) to show; most
  "neutral" results since v36 sat below this floor. Over the four plays: 149 seeds won 4/4, 79 lost 4/4, 222 split
  (49%); mean 59.6%, best of four 82%. The always-lost seeds die late as well (ante 7-8: 192 of 316 deaths; Violet
  Vessel 77) and early (ante 1-2: 31). On the split seeds, the plays that won had, at the same seed, more xMult jokers
  (Polychrome included) from ante 5 on (+0.18 at ante 5, z = 5.4; +0.21 at 6; +0.27 at 8), more money (+$3.3 at ante
  5, z = 4.6), more scaling jokers and higher score power (p75 +0.04 log10 at ante 4, z = 3.0). Nothing differs at
  antes 2-3: the plays part in antes 4-5. `scripts/lab/cmp4.py` scores a run against the mean of the four plays (SE
  2.0 points on 450 seeds instead of ~2.5).
- **xMult jokers valued higher in the shop** (`JOKER_PRIOR=docs/samples/cloud-lab/joker-prior-xm05.json`: v61's
  learned table with +0.5 on every xMult joker, the unlisted ones from 0; lab only, no code change). c2k 0-449: 275 vs
  268 wins (34/27; it shares v77's rollout seeds, so fewer games split), +1.5 +- 1.7 points against the mean of v77's
  four plays (z = 0.9). It did build toward xMult (held at ante 5: 1.46 vs 1.14; ante 8: 1.87 vs 1.67), more than the
  +0.18 that separates won from lost plays of a seed, but the wins barely moved: the xMult count is mostly a sign of a
  strong run, not a lever. At +1.0 (`joker-prior-xm10.json`): 272 wins, +0.8 +- 1.8 points (z = 0.5), xMult held at
  ante 5 1.68 (ante 8 2.07). No dose response: twice the xMult build, no more wins. Dropped. With the paired flips
  above (the bot's shop picks beat their alternatives), this closes re-valuing shop options as a lane.
- **The network may overrule v77 in antes 5-8** (`JEVLAB_RLADVISE`, `train_rl.py --advise --anchor`,
  `scripts/rl/advchunk.sh`, `models/rl/README.md`): v77 with the round search plays every game; each of its actions
  outside a round in antes 5-8 is probed and PPO it40's item network picks among the legal actions with +6 on v77's
  logit (~5 overrules a game at first; untrained, argmax, 109 of 200 validation wins against v77's 123). Without a
  restoring force the policy drifted toward overruling (5.5 -> 7.6 a game, sampled wins 56% -> 47%): it starts at
  v77's corner, so any noise in the updates moves it toward more overrules. With a -log p(v77) term the drift
  stopped and so did the learning: at iteration 12 (~5,500 games) argmax play is v77's (123 of 200, 197 games with the
  same outcome, 0.075 overrules a game). A win/loss bit a game over ~70 decisions, under v77's 28% self-disagreement,
  is too little signal: an overrule worth +1 point needs ~10,000 samples of its situation. What would carry more
  information per game: paired replays (the simulator is deterministic, so a seed replayed with one decision changed
  gives that decision's exact effect, as the flips did) and a dense reward for score power built each ante.
- **Held tarots that never get used** (60 traced v75 games): The Lovers is the consumable held most often (84 of 1,692
  shop decisions; `tarots::plan` uses it only for a flush build), but the slots are full in only 46 shop decisions
  (2.7%), so it rarely blocks a buy. Not worth a change.
- **The forecast's learned tail retested on v75** (`value-tail`, 0.5 with v53's model): without it (`value-tail=0`) c2k
  0-449 254 vs 272 wins (41/59, z = -1.8), -0.040 +- 0.045 ante; at 1, 268 vs 272 (29/33). The tail still earns its place
  at 0.5.
  The tail's model retrained on v75's 1,994 c2k games (same inputs; `ptrain.py --set base`; held-out AUC 0.54 at ante 2
  to 0.74 at ante 8), tested on b2k 0-449 (`VALUE_MODEL=`): 268 vs 283 wins (43/58, z = -1.5), -0.038 +- 0.047 ante.
  Not better, like the re-learned joker values: v53's model stays.
- **The Ox and The Tooth cost money** (v75, money after the boss minus money at the ante's last shop, antes 6+: The Ox
  -$17.7, The Tooth -$11.0, every other boss -$1 to +$3). The bot ignored both. `ox-avoid` keeps plays off the most
  played hand (The Ox zeroes money when it is played; the view leaves the hand's name out, so the bot takes the most
  played count, ties to the weakest hand as rumbot does): a clearing play of another hand first, and while nothing
  clears no play of it before the last hand. On the 391 seeds that meet The Ox: the loss falls to ~$7 (c2k -18.2 ->
  -8.9, b2k -17.2 -> -5.1), but c2k 128 vs 130 wins (6/8), -0.049 +- 0.021 ante, b2k 137 vs 134 (11/8). Neutral: late
  money buys little, as every money rule found.
  `tooth-trim` (under The Tooth a play keeps only its scoring cards; discards still cycle for free), on the 449 c2k
  seeds that meet it: 294 vs 307 wins (15/28, z = -2.0), -0.033 +- 0.022 ante. Worse: the kickers' cycling is worth
  more than $1 a card. Both stay lab flags.
- **The margin for uncertain estimates retested on v75** (`clear-risky=1.0`, 1.1 since v56): c2k 0-449 267 vs 272
  wins (2/7), +0.009 +- 0.010 ante, 9 games changed. 1.1 stays.
- **The shop's planet rule retested on v75** (`planet-rule=none`: the forecast alone decides planets): c2k 0-449 258 vs
  272 wins (40/54, z = -1.4), +0.013 +- 0.038 ante. Not better; the rule stays.
- **A wider early slot fill on v75** (`early-jokers=5,early-ante=4`; 4 jokers through ante 3): c2k 0-449 271 vs 272
  wins (5/6), 11 games changed. Neutral.
- **Free discards retested on v75** (`free-discard`): c2k 0-449 272 vs 272 wins (21/21), +0.004 +- 0.027 ante. Neutral
  for the third time.
- **Discards ranked by a weak next play** (`discard-key=low`: the 20th-percentile next play, not the mean): c2k 0-449
  252 vs 272 wins (32/52, z = -2.2), -0.062 +- 0.059 ante. Worse; the mean stays.
- **`setup-play=clear` on v75** (out of discards with hands to spare, the play whose two plays most likely clear):
  c2k 0-449 273 vs 272 wins (2/1); 3 games change, since the round search decides most of those spots now.
- **Three rerolls a shop on v75** (`max-rerolls=3`, 2): c2k 0-449 267 vs 272 wins (14/19), -0.011 +- 0.020 ante. Neutral,
  like 1 and 4 before.
- **Rollouts spending to $0** (`rollout-shop=0`; they keep $10): c2k 0-449 258 vs 272 wins (41/55, z = -1.4), -0.042 +-
  0.057 ante. Not better; $10 stays ($25 was neutral on v60).
- **v76, hand-shaping jokers in the classifier** (`hand-mods`, now the default; `no-hand-mods` = v75; see the v71 entry
  below: right but rare, bundled with other rare fixes it ran neutral). Retested alone on v75's holders (the seeds where
  v75 held Four Fingers, Shortcut or Smeared Joker at a shop): c2k 115 seeds 80 vs 75 wins (13/8), b2k 80 seeds 59 vs 58
  (6/5); together 19 vs 13, +0.11 ante; with the v70-v71 holder runs 42 vs 27 (z = 1.8), every run the same way. The 425
  c2k 0-449 seeds that never held one: 28 changed (an offered Shortcut is worth more), 4 vs 3. Shipped as a correctness
  fix (the bot classifies as the game does). Played on v76 too: b2k 0-899 (non-holders 23 + 22 changed, 2 vs 3 and
  3 vs 2) and c2k 450-899 (430: 31 changed, 5 vs 5). Full sets (v75 rows with the holder seeds and both 0-899 ranges
  replaced; other non-holders kept): b2k 1,240 wins (62.0%), c2k 1,266 (63.3%). Screens and confirmations on 0-899 of
  either set now compare against games v76 played. v76 with no flags replays the flagged games (30 seeds).
- **The other rare scorer fixes on their holders** (`extra-chips,splash,baseball-fix` on the 334 c2k seeds where v76
  held Hiker, Splash or Baseball Card): 252 vs 255 wins (17/20), -0.021 +- 0.027 ante. Neutral, unlike hand-mods: those
  fix an estimate, hand-mods let the bot find hands it could not see.
- **Stone cards in the bot's scorer** (the v75 audit: plays with a Stone card were misestimated 21% of the time, others
  10%). The bot's card reads kept the rank and suit under the stone, so rank and suit jokers counted it (a Stone over a
  Jack took Scary Face's +30 chips; Baron, Odd Todd, Greedy Joker, Flower Pot alike); in the game a Stone card has neither.
  `stone-fix` reads it without both (a traced game's Stone plays go exact). c2k 0-449 273 vs 273 wins (5/5), +0.002 +-
  0.006 ante. Correct, too rare to measure: parked to ship with the next change.
  With `arm-fix` and `round-search-played` as one bundle on b2k 0-449 (v76 played there): 281 vs 280 wins (8/7), -0.013
  +- 0.022 ante. Still neutral; all three stay lab flags until a measured change can carry them.
- **Three more vouchers banned** (Tarot Merchant, Blank, Magic Trick, the next weakest in v70's check), on the 170
  seeds of both sets where v71 bought one plus 40 controls: c2k 59 vs 63 wins (6/10), b2k 62 vs 59 (12/9). Neutral;
  v70's six stay the list.
- **free-joker, both sets:** c2k full 1,216 vs 1,208 wins (23/15), +0.016 +- 0.008 ante; b2k 0-1199 712 vs 714 (10/12),
  +0.008 +- 0.007. Together 33 vs 27 over 3,200 games: a free joker clears a few more blinds but wins no more runs.
  Dropped (`free-joker` stays a lab flag).
- **v59 (local agent, real-game check of v58):** all 8 seeds identical on the real game and rumbot after two rumbot
  fixes (Crimson Heart releasing Juggler dealt a card; a tag-free joker kept its price once owned); the 18 v57
  rearranges all match; real-game estaudit 223/297 plays exact. A new sim baseline: lab numbers before it are not
  comparable (`docs/samples/real-sync/2026-10-22.md`).
  The scorer's rightmost Blueprint copied the leftmost joker (Brainstorm's rule); in the game it copies nothing
  (lab flag `blueprint-fix`; shipped with v58's scorer fixes).
- **v46, no Big-blind skip without a joker:** 2 x 2,000 seeds vs v45: +0.025 +- 0.011 and +0.046 +- 0.015 ante,
  431 vs 428 and 396 vs 391 wins (101 games change).
- **Shop-side vouchers (dropped, lab flags `strong-vouchers`, `buy-vouchers`, `voucher-floor`):** the lab bot bought
  0.74 vouchers a game: `DecisionCfg::lab` turns off production's strong-voucher rule and rollouts never shop, so
  Overstock, Clearance Sale, Reroll Surplus and Blank (-> Antimatter) were worth 0 to it. Fresh 2,000 seeds vs v46
  (431 wins): the strong rule 427 wins (+0.005 +- 0.009 ante, 1.06 vouchers a game); + Blank with a $10 floor 436
  (-0.010 +- 0.014; Antimatter in 33 games); + Reroll Surplus, Seed Money, Telescope, Crystal Ball 436 (-0.050 +-
  0.018, 2.0 a game). Buying them changes nothing measurable.
- **Crimson Heart re-picks only after a play** (dropped idea): the debuffed joker moves on the draw after a hand
  (`press_play` preps the blind; rumbot `_play_hand`), never after a discard, so discarding to move it only
  wastes discards (lab flag tried on its 55 death seeds: 1 changed). The bot already scores without the
  debuffed joker; Crimson Heart deaths are a strength check like Violet Vessel's.

## What the stronger bot does differently

The [5k-balatro-games](https://huggingface.co/datasets/makemake/5k-balatro-games) dataset (a heuristic
with an RNG oracle and search shops, Blue Deck, 74.6% wins) builds much like us through ante 5, but
commits to **Pair**: its highest-level hand at ante 6 is Pair in 77% of its wins (ours: spread over
Straight, Full House, Two Pair, Pair), with Pair-repeat jokers (Card Sharp, Supernova, Green Joker,
Half Joker) and more xMult late. Our own data agrees: Pair decks win ~30%, Flush decks ~11% and drift
into other hands after ante 5. Simple planet nudges toward Pair did not change outcomes, and neither
did a full commitment (below).

**Pair commitment (Rust lab, v32 Rust, sim60-a, `JEVLAB_EXP` in `native/bot/src/experiment.rs`).** Every
shop planet and pack pick goes to Pair (Mercury buys 0.17 -> 0.85 a game); Pair jokers (Jolly, Sly, The Duo,
Half Joker, Supernova, Card Sharp, Spare Trousers, Mad, Clever) clear the auto-buy bar 1 SE earlier and are
never sold (0.5 -> 1.7 held at death); a Pair within 85% of the best play is played. Baseline 6.50 (10 wins):
planets -0.08 +- 0.13 (8 wins), + jokers -0.23 +- 0.14 (8), + plays -0.08 +- 0.15 (8). Not confirmed on 200
seeds: no arm was ahead. The commitment happens and does not pay. Retested on v77 (all four flags, c2k 0-449): 240 vs 268 wins
(43/71, z = -2.6), -0.038 +- 0.047 ante: worse. A forced plan loses to the forecast's flexible one. Probable reasons (not tested): the
teacher's Pair wins come from its oracle and shop search finding the right Pair jokers, and our Pair decks
win more because good seeds deal pairs, not because Pair is the better plan. Rows: `samples/cloud-lab/pair-sim60.jsonl.gz`.

## How to experiment (method lessons)

The loop:
1. **Find something real first.** Read traced games (`JEVLAB_TRACE=<dir>` keeps every game's `decisions.jsonl` under
   `/tmp/plab_<seed>_*`), death tables by ante and boss, items never bought or never used. Nearly every win came from
   looking at what the bot did, not from turning knobs.
2. **Add a flag** in `native/bot/src/experiment.rs` (`JEVLAB_EXP`, unset = production) and a "+ lab tooling" line in
   `VERSION_NOTE`. Build, then copy `native/target/release/jevlab` to a scratch path per experiment, so a later
   rebuild cannot change a running chunk.
3. **Screen** on c2k seeds 0-449 against the current baseline: `scripts/lab/chunk.sh BIN c2k 0 450 NAME BASE "flag"`
   (resumable; ~450 seeds per chunk under an hour on 4 cores; never two at once). Drop anything at or below the
   baseline.
4. **Confirm** on the rest of c2k and all of b2k. Ship on z >= ~2 over both sets together, with the mechanism
   checked in traces. b2k 0-419 flatters v64 and later (winner's curse: v64's bar was picked there), so screen on c2k.
5. **Ship**: make the flag the default with a `no-...` flag that restores the old behaviour, write the `VERSION_NOTE`
   entry, and check identity (the new binary with no flags replays the flagged games: 12-40 seeds, 0 changed).
   Then add version rows (`scripts/lab/verrow.py`), experiment rows, this page's entry, and refresh the dashboard.

What to trust:
- v77 disagrees with itself (other rollout seeds) on 28% of games: on 450 seeds a real gain needs ~+3 points. Score
  against the mean of v77's four plays (`cmp4.py`) where they exist.
- Pair every comparison by seed and count **games won by only one side** (z = (a - b) / sqrt(a + b)); mean ante and
  raw totals mislead. At ~60% wins, 450 seeds show only gross effects: +-10 wins is noise.
- Two seed sets disagree surprisingly often (v66: c2k 46/12, b2k 23/22; v69: 27/10 vs 19/17). Judge on both.
- A change that only acts under some bosses can only change the games that meet them: run those seeds alone
  (`subset.py`), which is 3-6x cheaper and far more sensitive, and splice the rows into the baseline (`splice.py`)
  for the new version's full-set numbers (v65 Dagger, v67 Bell/Hook, v68 Verdant Leaf).
- Deaths that move to a later boss are not wins: the Mouth/Eye search cut Mouth deaths 41 -> 32 for 21/22 wins.
- A rollout that is more optimistic (or pessimistic) than now makes worse shop calls both ways: the forecast's
  settings sit at a measured optimum, so tune its inputs, not its knobs.
- `jevlab --jobs N` is deterministic (caches are per game); results depend only on the binary, flags and seed.
- Never delete `/tmp/plab_*` while a run is going (games error out); a chunk killed by the time limit loses only
  its unfinished games (`chunk.sh` keeps the finished rows of a rerun).

## Open ideas

- Violet Vessel kills half the runs that meet it (313 of 1,621 v69 losses): a plan for it from the shops of ante 8,
  when the boss is known, rather than a better hand on the day. v72 rerolls it when a Boss Tag is on offer; Director's
  Cut or Retcon would do the same but are almost never offered with Violet Vessel ahead.
  On v77 (c2k 0-899) it is the ante-8 boss in 128 games and v77 wins 57 (the other finishers: 81-95%); its 67 deaths
  end at a median 46% of the 300,000 target (6 reach 80%) holding a median $37. A build about twice too weak, not a
  near miss: nothing bought at ante 8 closes that (spending out has lost three times), so the lever is power built
  before the boss is known.
- A learned value at the forecast horizon trained on far more games: tried on ~74k v70+ games (calibrated, better
  AUC, neutral in play, above); only a much richer input set, not more games of the same inputs, could still help.
- Plan decisions (commit to a hand, chase xMult, shape the deck) that a 3-boss rollout cannot value: an LLM on top of
  the forecast (Haiku twice, Sonnet once, 48 games each) was neutral; rule-based plans failed on v27-v35.
- A learned policy over the simulator's own actions (wider than the bot's options), cloned from v77 and then improved
  by reinforcement learning with v77's own round play minus the round search (`simcore`'s round player is too weak,
  see the clone entry in the log): started 2026-11-14 after the horizon retest, judged like every change on b2k and
  c2k against v77. After 65,000 games of PPO the policy shops the first four antes about as well as v77 and the late
  ones much worse (192 wins against 252 on c2k 0-449 without round search; log, "The policy's late shops"). Teaching
  it v77's late decisions made it worse (log, DAgger); a network that scores jokers with shared weights, trained by
  PPO, reached 210-224 and stopped rising after about 30,000 games (log, "PPO from the item network"). Its antes 1-4 with
  v77 from ante 5 win exactly as many games as v77, its late shops lose at every late ante (log, "early game equals
  v77's"). PPO on antes 1-4 only, with v77 playing the rest (`train_rl.py --antes 1-4`), changed how it plays and
  won exactly as many games after 10,000 (530 against 530 on c2k 0-899; log, "PPO on antes 1-4"). What is left
  untried: v77's forecast numbers as inputs to the network for the late shops (it then starts from v77's late game
  too; ~11 s a game, as v77's forecasts from ante 5 are the cheap ones). The limit is games, not cost per game: a +1 to
  +2 point gain needs several hundred thousand at this noise, a week on 4 cores. The policy as the shopper inside the
  forecast's rollouts is untested, but a better-shopping rollout already lost (`rollout-swap`, next bullet). The policy for antes 1-4 inside full v77 is 35% faster
  and wins 544 against 561 on 900 seeds (log, "The policy's early game inside the full bot"): not a stand-in for v77.
- **Rollouts that swap jokers** (`rollout-swap=0.2`, 2026-12-22): the forecast's simulated player buys a joker only into a
  free slot, so from ante 4-5 on (slots full at the first shop of ante 3 / 4 / 5 / 6+ in 29 / 72 / 92 / 95% of games) it
  imagines the build as final. With the flag it sells its lowest-valued joker (learned value plus edition) for an
  affordable one worth 0.2 more. c2k 0-449: **250 vs 268 wins** (63/81, z = -1.50); against the mean of v77's four plays
  -4.1 +- 2.1 points (z = -1.95), -0.111 +- 0.051 ante. Losses at antes 4-7: 122 vs v77's 85-99; win rate once at ante 8
  0.79, as v77 (0.77-0.81; the first half's 0.85 did not repeat). It rerolls less (8.0 vs 10.5-11.1 a game) for the same
  number of buys: a forecast that expects to fix the build later pays less for fixing it now. Same direction as
  `rollout-easy=1.15`: v77's tuning leans on a pessimistic forecast. 29.8 s a game vs 19. Dropped at the 3-boss
  horizon. The PPO network as the rollouts' shopper would push the same way, so it needs a reason to do better first.
- **The same swap with an 8-boss horizon** (`fc-bosses=8,rollout-swap=0.2`), c2k 0-224: 122 vs 130 wins (33/41); against
  the mean of v77's four plays -6.8 +- 3.0 points (z = -2.28), rerolls 7.2 a game. Looking to the end of the run does not
  make waiting look costly. Stopped at 225; the line (better-shopping rollouts) is closed for v77's tuning.
- **Round play's ceiling is about +5 points** (`rs-oracle`, 2026-12-22; a measurement, never a player). A third of v77's
  losses are near misses (c2k 0-899: 112 of 339 end at 80% of the target or more), so: how many could better round play
  win? With the flag the bot sees the real draw order; when any line it checks clears (its own options plus every discard,
  each under seven play-on rules) it takes one, else it plays as v77. Its clearing calls held in 117 of 117 rounds.
  c2k 0-449: **292 wins vs a mean of 268.2** over v77's four plays (+5.3 +- 1.7 points, z = 3.05); vs the paired play 292 vs
  268 (35/11). (The first 225 seeds alone said +3.0 +- 2.5.) It saves runs at antes 1-5 (19 lost vs 32-38); losses at ante
  8 (69 vs 66-80) and to Violet Vessel (34 vs 30-37) do not move. 35% of runs die even knowing every card: their builds
  cannot score enough. A fair round player gets only part of the +5. Caveats: not a full search (plays limited to v77's
  options, no joker growth within the round, off under The Mouth and The Eye), so the true ceiling is somewhat higher.
- **Finishing real shop decisions many times under v77 is not worth its box time** (planned 2026-12-22, not run). 20 points
  of headroom over ~55 forecast shops a game is ~0.4 points a decision; 5 options x 32 finishes x 200 decisions is ~22 h
  and knows the average edge to +-1.0 (3 x 64 x 600: 80 h, +-0.4). The flips already gave the average: the next option is
  worse (394/494 of 6,869).
- **A strong player inside the forecast: built, then dropped by arithmetic** (2026-12-22). `JEVLAB_FORK=n:m:every` forks the
  process at a shop decision and finishes the run n times per option with the PPO item network (`experiment::fast_play`), and m
  times with v77 when the two disagree; with `:play=<bar>` the game takes the network's option. It works (the parent game
  stays v77's), but a finish is one win/loss bit: +-2 points between two options needs ~840 finishes each at ~0.3 s, and the
  headroom is ~0.4 points a decision, so one played game costs ~17 CPU hours. The gate could not have seen an effect of a
  plausible size either. A bit per finish only pays when it is averaged over many similar decisions, which is what policy
  gradients do. Left as a lab mode.
- **`fast-play`: the network's games at half the cost** (2026-12-22; `JEVLAB_EXP=fast-play` with `JEVLAB_RLORDER=dagger`). v77's
  rounds without the round search, 3 samples for the joker order (12) and 12 for the discard odds (32), the last act's
  state reused, records in memory. The item network wins 218 of 450 with it (224 without the cuts) at 0.52 instead of 1.01
  CPU s a game: 8 sampled games/s on 4 cores. The item network's attention now runs over the owned jokers only (same
  outputs, a learner step 0.11 instead of 1.0 s). Together ~20,000 trained games an hour against ~6,700.
- **PPO at scale** (running, `rl-big`: from `ppo-item` iteration 55, 3,200 games an iteration instead of 800, lr 3e-4, batch
  4,096, `fast-play`). Every run so far saw 30-57,000 games; the noise argument above says the plateau may be the batch size.
  First 5 policy iterations (16,000 games): sampled wins 39.7, 40.2, 39.0, 40.8, 40.7% (SE 0.9), held out 156 -> 151 of 300: flat
  so far. Its iteration 6 on 800 e16k seeds by sampling temperature: 1.0 331 wins, 0.6 383, 0.35 405, argmax 411. So the
  temperature-1 exploration every run trained under costs 10 points, half of that temperature about 2: `rl-cool` goes on
  from it with the logits doubled (`scripts/rl/cool.py`) and the entropy bonus cut from 0.003 to 0.001.
  `rl-cool`, 5 more iterations (16,000 games): sampled 49.8, 47.6, 47.0, 48.4, 46.8% (SE 0.9), entropy 0.21 -> 0.24: no climb
  either. Larger batches alone do not move the plateau. Next, before any more hours of it: `scripts/rl/off_test.py`, which
  updates the policy on half of 16,000 fixed games and scores the update on the other half, to see whether an update helps
  at all and which learner settings help most.
- **PPO's updates mostly memorise their own games** (`off_test.py`, 16,000 games of the `rl-big` iteration-6 policy at
  temperature 0.5, won 49.6%; gain = first-order change of the win rate, learned on 8,000 games and scored on the other
  8,000, both ways). The run's settings (4 epochs, small critic): **+96 points on its own games, +1.7 +- 1.5 on unseen ones**;
  lambda 1: +160 and +1.8 +- 1.5. A critic on the whole observation (sparse embedding 64, dropout 0.3, cross-fitted) explains
  0.14 of the win's held-out variance against the small critic's 0.06 (progress + win: 0.195 against 0.125), and with it the
  same update gives +1.7 +- 0.7. `scripts/rl/off_par.sh` compares settings four at a time.
  One pass over the games, full critic unless said (gain in points of wins on unseen games / on its own games):

  | setting | unseen | own | setting | unseen | own |
  |---|---|---|---|---|---|
  | small critic, lambda 0.95 | -0.8 +- 0.6 | +26 | lambda 0.5 | **+2.4 +- 0.6** | +9 |
  | lambda 0.95 | +1.2 +- 0.6 | +32 | lambda 0.8 | +1.8 +- 0.6 | +15 |
  | lambda 1 | +0.4 +- 0.5 | +57 | joker scorer only, lr 1e-3 | +2.5 +- 0.7 | +6 |
  | lambda 0.95, 4 passes | +2.2 +- 0.6 | +77 | all but the embedding | +1.9 +- 0.5 | +19 |

  So every PPO run here learned with a critic too weak to carry it. The critic grows with games (`off_critic.py`, held-out
  explained variance of the win): 0.06 the small one, 0.148 on 4,000 games, 0.162 on 8,000, 0.179 on 12,800 (embedding 128,
  dropout 0.6: `critic.py`). `train_big.py` is the trainer built on it.
  With that critic (cross-fitted, held-out EV of the win 0.17), one pass, gain on unseen games (KL of the update): lambda 0.8
  +1.9, 0.5 +2.8, 0.3 +3.0, **0 +3.9** (+-0.7 each, KL 0.012-0.018); all but the embedding at lambda 0.3 +3.4 +- 0.6 (KL 0.010),
  at lr 1e-3 +6.4 +- 1.2 (KL 0.06); 3,200 training games instead of 8,000 +3.0 (as good), at lr 1e-3 +7.1 +- 1.4 (KL 0.08).
- **`rl-judge`: the first training that climbs past v77's level** (`train_big.py`, 2026-12-24: from `rl-big`'s iteration 6 at
  half temperature, the new critic on the last 16,000 games, lambda 0.2, all but the embedding, lr 1e-3, one pass, 3,200 games
  an iteration, ~9 min each). Sampled wins 48.2 -> 55.1 -> 57.4 -> 57.8 -> 58.7% (SE 0.9) in four updates; the runs before
  it gained nothing in 40. Iteration 5 on c2k 0-449 (v77 268 there, mean of its four plays 268.2):

  | who | wins | against v77 | s a game |
  |---|---|---|---|
  | where it started (`ppo-item` it40), `fast-play` | 218 of 450 | 55/105, z = -4.0 | 0.5 |
  | iteration 5, `fast-play` | 265 of 450 | 77/80 | 0.5 |
  | iteration 5 with v77's round search | 276 of 438 (v77 261) | 84/69, z = +1.2 | 4.4 |

  (The last run hit its time limit after 438 games.) Level with v77 or a little ahead, not yet a proven win.
  Iterations 5-10 at the same settings: sampled 58.5, 56.9, 58.3, 57.3, 57.0, 60.9%, held-out argmax 153, 184, 190 of 300 at
  iterations 0, 5, 10, mean ante 7.15 -> 6.95 -> 7.12, KL 0.04-0.11 an update: steps too large. lr 4e-4 from iteration 11.
  With it (KL 0.007-0.010) the climb is steady: 61.7, 61.4, 62.3, 63.4, 62.3, 63.7% at iterations 11-16. **Iteration 17 on both
  full sets, `fast-play` (no round search, 0.45 CPU s a game): 64.8% on b2k (1,297 wins; v77 1,254) and 64.0% on c2k (1,279;
  v77 1,257): 2,576 against 2,511 of 4,000, +1.6 points, z ~ 1.5 unpaired** (v77's rows past c2k 899 went with an old
  container). c2k 0-899: 565 vs 561 (164/160), -0.35 +- 0.07 ante: it wins as often while dying much earlier when it loses
  (108 of 721 losses at antes 1-3). The round search should add to it (iteration 5: +11 wins of 450).
  Then it levels off: iterations 16-22 sampled 63.7, 64.4, 63.2, 62.4, 63.7, 63.5, 62.6%, held-out argmax 192 -> 196 of 300. Stopped at
  iteration 23 to retune the learner on 16,000 games of that policy (`off_gen.py d2`), as its settings came from a policy
  that won 49.6%.
- **Learned shops + v77's round search: 69.9% on both full sets, the first bot that beats v77** (2026-12-24, `rl-judge`
  iteration 23, `models/rl/judge/it23.brlw`; `c2k-judge23-rs`, `b2k-judge23-rs`; no test seed among the 141,000 training seeds):

  | set | learned shops, v77's rounds | v77 | died antes 1-4 | 5-7 | 8 |
  |---|---|---|---|---|---|
  | b2k | 1,397 of 2,000 (69.9%) | 1,254 (62.7%) | 150 (v77 87) | 304 (351) | 149 (308) |
  | c2k | 1,398 of 2,000 (69.9%) | 1,257 (62.9%) | 160 (81) | 293 (370) | 149 (292) |

  2,795 against 2,511 of 4,000: +7.1 points, z = 6.7 unpaired. Paired on c2k 0-899: 612 vs 561, 186/135, z = +2.9; against the
  mean of four v77 plays on 0-449: 302 vs 268.2, +7.5 +- 2.5 points. ~5.0 CPU s a game (v77 4.4). The round search is worth more
  to it (+5 to 6 points over `fast-play`) than iteration 5 suggested. It halves v77's losses at ante 8 and doubles those in
  antes 1-4: the early deaths are now the clearest thing to win back. Killers: Violet Vessel 186 of 1,205 losses, Big Blind 151,
  The Wall 100, The Needle 87, The Eye 72.
- Learner settings re-tested at iteration 23's level (d2: 16,000 sampled games, 64.6% won; update on half, gain on the other half):
  heads, lambda 0-0.2, lr 4e-4 +0.85 +- 0.55 points; lambda 0.5 +0.3, 0.8 +0.6; everything trained, lr 3e-4, 0.0; heads lr 1e-3
  +1.7 +- 1.1; everything lr 1e-3 +4.0 +- 2.2 (KL 0.20: too far for the estimate). Critic's held-out EV of the win 0.115. An update
  gave +3 to +4 at the start: with these inputs little is left. Hence the scoring gains (`gain.rs`, `RL_GAIN=1`, next entry).
- **v77 opening for the learned bot: worse** (c2k 0-449, `JEVLAB_RLANTES=2-20` / `3-20`): v77 deciding in ante 1 gives 281 wins against
  302 (50/71, z = -1.9), in antes 1-2 247 (42/97, z = -4.7). The learned bot's risky start is what its late strength is built on;
  its early deaths are not won back by a safer opening from the old policy.
- **The scoring gains generalise** (d3: 16,000 sampled games of it23 with `RL_GAIN=1`, update on half, gain on the other half, lambda 0.2,
  one pass). Training only the gain section (1,799 numbers: how much a bigger best hand is worth, by family and situation), lr 1e-2:
  +1.31 +- 0.35 points of wins, and as much in-sample (+1.65), so nothing is overfitted. The old network's heads on the same games:
  -0.12 +- 0.60 held out for +3.5 in-sample. With the new embedding rows too the in-sample gain grows to +5 and more, the held-out gain does not.
  Bigger steps: gain section lr 3e-2 +4.35 +- 1.18 (KL 0.16), heads 4e-4 with the gain section x25 and only the 6 `power` rows of the
  embedding (`headsp`) +2.85 +- 0.85 (KL 0.05), gain section 1e-2 with the `power` rows 1e-3 (`gainp`) +1.89 +- 0.44.
- **One update with the scoring gains: +3.3 points in real games** (`off_apply.py` on all 16,000 games of d3, then 4,000 seeds the
  test sets do not hold, `fast-play`; `e4k-*`): it23 2,612 (65.3%); `headsp` 2,745 (68.6%), 412/279, z = +5.1, ante +0.12 +- 0.02; gain
  section lr 3e-2 2,739, 391/264, z = +5.0; `gainp` 2,651, z = +1.9. The offline estimate was about right (+2.85, +4.35, +1.89).
  Self-play goes on from the `headsp` one (`rl-gain`, `models/rl/gain/g0.pt`). Format-3 weights need `RL_GAIN=1` in jevlab's environment
  (every game errors in seconds without it).
  `rl-gain` (3,200 games an iteration, ~12 min, headsp lr 4e-4, gain section x25, KL 0.01-0.06): sampled wins 68.6, 69.5, 69.3, 71.1, 70.7,
  72.2, 73.9, 72.5, 72.5, 72.6, 73.8, 75.2% at iterations 0-11. **Iteration 8 on c2k 0-449, full strength: 328 of 450 (72.9%)**, it23
  302 (68/42, z = +2.5), v77 268 (112/52, z = +4.7); `fast-play` 319, so the round search still adds a little (47/38). Its deaths in antes
  1-4 are 18 (it23 46, v77 22), at ante 8 36 (28, 70): seeing the gains repaired the early game.
  Iterations 12-31: 74.3, 75.0, 75.3, 73.3 (after a KL of 0.07: lr halved to 2e-4 from iteration 16), 73.3, 74.7, 76.4, 74.5, 75.1, 76.1, 76.1,
  77.8, 74.9, 75.2, 76.1, 77.1, 75.5, 76.2, 76.9, 76.1%: level at ~76% since iteration 20. Of its 6,273 losses in 25,600 games: Violet
  Vessel 1,079, The Wall 540, The Needle 450; half of the losing rounds reached 80% of the target.
- **`rl-gain` iteration 31 at full strength: 1,046 of 1,300 (80.5%) on c2k 0-1299** (it23 902, 228/84, z = +8.2; v77 on 0-899: 718 vs 561,
  223/66, z = +9.2; `models/rl/gain/it31.brlw`, needs `RL_GAIN=1`). `fast-play` on the 4,000 e16k seeds: 3,102 (77.6%; `g0` 2,745, it23 2,612).
  Averaging the weights of iterations 20, 25, 30, 31 changes nothing (3,087, 254/269).
  **All 4,000 test games: 3,225 (80.6%): b2k 1,600, c2k 1,625**, against it23's 2,795 (c2k 357/130, z = +10.3) and v77's 2,511.

  | set | wins | died antes 1-4 | 5-7 | 8 |
  |---|---|---|---|---|
  | b2k | 1,600 (it23 1,397, v77 1,254) | 69 (150, 87) | 188 (304, 351) | 143 (149, 308) |
  | c2k | 1,625 (1,398, 1,257) | 77 (160, 81) | 197 (293, 370) | 101 (149, 292) |

  No test seed among the 137,600 training seeds. Killers: Violet Vessel 163 of 775 losses, The Wall 68, The Needle 62, Big Blind 56.
- **Boss-aware gains** (`RL_GAIN=2`, format 4, `gain.rs`): the same measures against the ante's own boss (its target, hands, discards, hand
  size, debuffs, levels, The Eye, The Mouth, The Psychic, Crimson Heart, Chicot), as 5 rows (`boss_power`) and one entry per action
  (`action_gain_boss`, vouchers included). 80 of 80 games identical after conversion, +15% time. Mean cost of the rule in
  log10: Needle 0.56, Eye 0.36, Crimson Heart 0.23, Flint 0.14, Mouth 0.13.
  **They do not help.** d4 (16,000 sampled games of iteration 31, 75.9% won): held-out estimates of one update were good (both gain sections
  lr 1e-2 +4.0 +- 0.6, boss section alone lr 3e-2 +2.4 +- 0.7, `headsp` +2.3 +- 0.9, `headsp1` without the boss +0.9 +- 0.9) but the two folds
  disagreed (+6.2/+1.9) and in 4,000 real games each updated policy is level or worse: 3,082, 3,083, 3,046, 3,074 against iteration 31's 3,102
  (z -1.1, -0.8, -2.1, -1.2). At KL 0.03-0.12 the first-order estimate is not to be trusted, and near the top of what these inputs
  allow even 16,000 games give no step that wins more. The code stays (off without `RL_GAIN=2`).
- **Score tests: a cheap test of an idea on recorded games** (`score_test.py`): for a feature f(state, action), the mean over games of
  sum_t A_t (f(s_t, a_t) - E_pi f) is the slope of the result when the policy leans toward f; at an optimum it is 0. It tells the idea that
  worked from the one that did not: on d3 the scoring gains of a joker swap give z = +20.7 / +11.8 with the critic's advantage and +3.4 / +4.9 with
  the plain win; on d4 every gain, the boss's included, is within noise (win: |z| < 1.2). Iteration 31 has no simple habit left to fix: buying,
  selling, rerolling, skipping or saving more or less, by money, ante, blind or jokers held, is worth under 0.01 points each. It enters the boss
  of antes 4-8 with $50-64 unspent (lost games: $29-41), but rerolling more at the margin does not win more.
  Forced rerolls (`JEVLAB_RLREROLL`, 4,000 e4k games, `fast-play`) agree: down to $25 3,022 wins against 3,102 (314/394, z = -3.0; 13 forced
  rerolls a game, 4.5 purchases from them), down to $40 3,095 (265/272). The unspent money is not a leak.
- **Nine more inputs about each action, all worth nothing** (`probe.rs`, `RL_GAIN=3`, 9,600 of d4's games replayed identically with them logged; score tests):
  the gain on 48 deals, its worst quarter, the shortfall against the next boss and ante 8's, the chance to beat the boss, the gain with four more
  cards drawn (discards), with growing jokers grown to ante 8, a tarot's effect on the deck, a playing card's. No |z| over 3 with either advantage
  (the joker gains had +20.7 before the network could see them). The network has what this kind of input can give.
- **The critic's opinion of a single action is mostly noise** (d4). Two critics trained on different 6,000-game sets agree on V(after) - V(before)
  at a correlation of 0.26 for joker swaps, 0.20 for buys, 0.16 for packs, 0.07 for consumables. Against a baseline from the other critic, the
  result moves 0.17 of what the critic says for a swap (z = +7.4), 0.29 for a buy (+6.6), 0.13 for a pack (+3.9), 0.04 for leaving the shop. (Against its own baseline the
  slope is ~0.6, but noise alone gives 0.5.) PPO at lambda 0.2 learns from exactly these differences: a steadier critic is the next lever
  (`critic_test.py`).
- **A steadier critic: agreement on single actions up by a quarter (swaps) to two thirds (items, packs, rerolls)** (`critic_test.py`; trained on 12,800 of d4's games, scored on the other 3,200; agreement of its
  V(after) - V(before) with that of a critic trained on rl-gain's last 16,000 games / the true effect it shows, in points):

  | critic | swap | buy/sell | item | pack | card | reroll |
  |---|---|---|---|---|---|---|
  | 3,200 games | 0.24 / 0.8 | 0.24 / 1.0 | 0.17 / 0.3 | 0.15 / 0.2 | 0.42 / 0.9 | 0.18 / 1.0 |
  | 12,800 games (rl-gain's kind) | 0.32 / 1.0 | 0.31 / 0.9 | 0.23 / 0.3 | 0.22 / 0.6 | 0.54 / 1.1 | 0.28 / 1.4 |
  | mean of four | 0.36 / 1.0 | 0.32 / 1.2 | 0.29 / 0.3 | 0.28 / 1.0 | 0.61 / 1.1 | 0.34 / 1.7 |
  | fitted to lambda-returns (0.95) | 0.38 / 1.3 | 0.38 / 1.2 | 0.33 / 0.5 | 0.31 / 0.9 | 0.66 / 1.4 | 0.41 / 2.4 |
  | two halves, lambda 0.9, averaged | 0.40 / 1.5 | 0.41 / 1.0 | 0.39 / 0.5 | 0.36 / 1.1 | 0.70 / 1.5 | 0.45 / 2.6 |

  The last one costs what one critic costs, so `train_big.py --td 0.9` uses it: each half's targets take their values from the other half's critic. The critic's
  explained variance of the win hardly differs between these (0.124-0.130), so that number does not show it. Lambda 0.6-0.9 are level.
- **Never refit a critic to its own last fit, again and again** (rl-pair, 4 iterations, thrown away): its explained variance of the win on new games fell
  0.121, 0.107, 0.081, 0.067 (rl-gain's, fitted to results, stayed at 0.12-0.15) and the sampled win rate went nowhere (76.7, 75.3, 75.5, 74.7%). `critic_test.py iter.9x4`
  shows the same on fixed games: 0.126, 0.105, 0.085, 0.071, the spread of its predictions 0.101 to 0.054, the agreement on swaps 0.40 to 0.32. At lambda 0.9 a target looks about ten decisions
  ahead, so the results reach the early decisions only through the last critic, and the shrinking of every fit adds up. `--td` now fits to the results
  first, every iteration, and then once to lambda-returns (the first row of that test). The first comparison missed it because it only did one round: test a learner's part the way the run will use it.
- **The steadier critic made the bot worse** (rl-pair2, fixed, from it31): sampled wins 76.1, 76.0, 76.0, 76.2, 75.5, 73.9%, and after six iterations 2,989 of the 4,000
  fast-play games against it31's 3,102 (354 / 467 won by one side, z = -3.9). Dropped.
- **Folds that share a critic agree on its mistakes** (`grad_test.py`): ten folds of d4's games agree on the policy gradient in every part of the network (z +4 to +6.4, about the
  most ten folds can show), at it31, where following it lost games. The critic is the same function in every fold, so this does not say the gradient is right. `dir_test.py`
  scores the critic's directions by win - V on games it was not made from, which is unbiased.
- **it31 stopped where the critic stops being right, not where nothing is left** (`dir_test.py`: a step of KL 0.001 a decision along the gradient from half the games, scored on
  the other half; points of wins, what the critic believes / what is really won):

  | set | critic, lambda | critic believes | really won |
  |---|---|---|---|
  | d3 (it23, before the gains) | rl-gain's, 0.2 | +1.41 | +0.85 +- 0.18 |
  | d3 | two halves, 0.2 | +1.18 | +0.79 +- 0.18 |
  | d4 (it31) | rl-gain's, 0.2 | +0.09 | -0.33 +- 0.16 |
  | d4 | two halves, 0.2 | +0.16 | -0.15 +- 0.17 |
  | d4 | rl-gain's, 0.6 | +0.09 | -0.15 +- 0.17 |
  | d4 | rl-gain's, 0.95 | +0.22 | +0.12 +- 0.16 |
  | d4 | two halves, 0.95 | +0.25 | +0.08 +- 0.17 |
  | d4, the input embedding | two halves, 0.2 | +0.13 | -0.08 +- 0.15 |
  | d4, the input embedding | rl-gain's, 0.95 | +0.24 | +0.20 +- 0.15 |
  | d4, the way rl-pair2 moved | - | +0.64 | -0.07 +- 0.16 |

  PPO at lambda 0.2 climbs the critic's opinion, and at it31 that no longer points to more wins. No single d4 row is clearly away from zero, so there is no proof of a
  better direction either. **Run dir_test.py before any further training run: it takes 25 minutes and costs no games.** Next: a critic from several times the games (`critic_data.py`).
- **The critic is short of games** (`critic_data.py`: trained on half of d4, or that and 35,200 games of rl-gain's last five and rl-pair2's six iterations; scored on the other half;
  true effect of single actions its V(after) - V(before) shows, points (z)):

  | critic | EV of the win | swap | pick joker | item | pack | card | reroll |
  |---|---|---|---|---|---|---|---|
  | 8,000 games | 0.134 | 1.1 (5.1) | 1.5 (4.5) | 0.6 (6.0) | 0.4 (2.6) | 1.4 (5.8) | 1.6 (10.5) |
  | 43,200 games | 0.160 | 1.8 (7.8) | 2.1 (6.2) | 0.8 (7.6) | 1.0 (5.6) | 1.7 (7.8) | 2.2 (13.8) |
  | 43,200, dropout 0.4 | 0.163 | 1.2 (5.7) | 1.7 (5.0) | 0.4 (4.5) | 0.9 (5.8) | 1.2 (4.9) | 1.8 (11.2) |
  | 43,200, twice as wide, dropout 0.5 | 0.160 | 1.5 (6.8) | 1.9 (5.4) | 0.4 (4.2) | 0.8 (5.2) | 1.0 (4.3) | 1.9 (11.8) |
  | 43,200, four passes | 0.159 | 1.5 (6.5) | 1.5 (4.3) | 0.8 (7.7) | 0.8 (4.7) | 1.6 (7.2) | 2.2 (14.0) |

  Games help on everything but vouchers (2.1 to 1.8); size, dropout and passes do not. Judge a critic by the true effect it shows, not by its EV (dropout 0.4 has the best EV and nearly the worst effects).
- **A better critic alone does not point to more wins at it31** (`dir_test.py`, critics of 43,200 games on d4; believes / really won, points per step of KL 0.001): lambda 0.2 heads +0.23 /
  -0.11 +- 0.16, inputs +0.18 / +0.03 +- 0.15; lambda 0.6 heads +0.25 / +0.01, inputs +0.20 / +0.17; lambda 0.95 heads +0.30 / +0.16. The four directions made at
  lambda 0.95 so far are all positive (+0.12, +0.08, +0.20, +0.16) but share the same games and none is clear alone: 8,000 games are too few to find the direction at that lambda.
  Next: many more games of it31 and lambda 0.95, tested on d4 before any training.
- **No good choice is hiding among those the policy has written off** (`rare_test.py`, d4). 84% of the choices are played at a probability over 0.9, 0.09% at one under 0.01. Of 85 named
  actions with 40+ plays at a probability under 0.1, none did well beyond noise (best: Emperor from a pack, +8.0 points, z = +1.8). It does show the critic wrong about sales: a sure
  joker sale raises its V by 1.6 points while those games end 3.2 points under the V before it (the average choice: about 1.2 under).
- **Round play is close to its ceiling: +3 points with perfect foresight** (it31 at full strength, c2k 0-449, 352 wins): `rs-oracle` (the bot sees the coming cards, a measurement
  only) 365 wins (20/7, z = +2.5), +0.104 +- 0.041 ante; the honest deeper search (`rs-depth2=16,rs-depth2-hl=3`) 350 (1/3), twice as slow. The losses that are left
  come from the shops, whatever share of them ends close to the target.
- **76,800 games of it31, learnt at lambda 0.95** (sets e1-e4, `mc_dir.py`, `mc_cross.py`). Critics of 73,600 games have an EV of the win of 0.154-0.165, like those of 43,200 (0.160): more
  games no longer help them. The step made from all four sets (KL 0.001), scored on d4 by the win: heads +0.14 +- 0.16, inputs +0.17 +- 0.15, both +0.17 +- 0.15; at lambda
  0.6 +0.05 and +0.19; made from e1 alone +0.15. d4 is too small to tell these apart. Made from three sets and scored on the fourth by its own advantages at 0.95 (win and progress): heads **+0.37** (+0.36, +0.47, +0.40, +0.27),
  inputs +0.27, both +0.35; one set makes nearly the same step as three (+0.34), and sets judged by the other critic score it the same. It is not "be surer" (the step that only scales the
  logits up scores +0.11 and overlaps with it by 0.00). Open: how much of it is wins.
  **By wins alone it holds**: the lambda-0.95 step made from three sets, scored on the fourth by win - V: +0.36 points (+0.55, +0.38, +0.25, +0.26); lambda 0.6 +0.33, win - V alone (lambda 1) +0.28.
  Lambda 0.95 makes the best step, by either score. **In real play one step is too small to see**: fast-play on the 4,000 comparison seeds, KL 0.004 3,096 wins (173/179), KL 0.016 3,108
  (252/246, z = +0.3) against 3,102; the straight line says +0.7 and +1.4 points for SAMPLED games, the error is 0.5. Not sampled slips either (`where_gain.py`, e1): 0.27 of the 0.34 comes from the
  15% of decisions whose top choice has a probability under 0.9 (KL 0.016 changes 26% of the top choices under 0.7, 7% at 0.7-0.9, none over 0.97).
  One set of 19,200 games makes 94% of the gain of three, so smaller batches and many steps: `train_step.py`, run `rl-step` (6,400 games a step, lambda 0.95, one full-batch step of KL 0.006, momentum 0.7,
  from the KL-0.016 step).
- **rl-step works: 3,188 wins against it31's 3,102 on the 4,000 comparison seeds after nine steps** (fast-play, 436/350, z = +3.1, ante +0.095 +- 0.019). Sampled wins by step (6,400 games each, error
  0.5; it31's level over 76,800 games is 76.05%): 76.4, 76.7, 78.2, 77.8, 78.7, 78.1, 79.0, 78.2, 79.6. Each step's direction, scored by the wins of the next games it was
  not made from (`held_out`, points of win and progress a game for the whole step of KL 0.006, to first order): +0.30 to +0.98 seven times out of eight, once -0.31. Joker swaps a game rose from 5.4 to 6.8, entropy fell from 0.123 to 0.117. An iteration takes 18 minutes, one with a critic refit 25. Weights `models/rl/step/rl-step-it9.brlw`.
  **Full strength, all 4,000 test games: 3,301 (82.5%) against it31's 3,225**: b2k 1,645 / 1,600 (208/163), c2k 1,656 / 1,625 (173/142); together 381/305, z = +2.9. The run goes on.
  **After eighteen steps: 3,294 on the comparison seeds (82.4%)**, against it9's 3,188 (394/288, z = +4.1) and it31's 3,102 (481/289, z = +6.9). Sampled wins by three steps: 77.1, 78.2, 79.0, 80.0, 80.1,
  81.7%. Swaps a game went back from 7.0 (step 8) to 5.5 (step 15). `models/rl/step/rl-step-it18.brlw`; not yet played at full strength.
  **It levels off at 82% after about 18 steps**: sampled wins of steps 16-26 81.7, 81.8, 82.0, 81.6%; on the comparison seeds it26 3,261 (293/326 against it18, z = -1.3), the mean of the weights of
  it18-26 (`avg_weights.py`) 3,298 (222/218 against it18; 295/258 against it26, z = +1.6). The direction's `held_out` fell from +0.37 +- 0.13 a step (steps 2-9) over +0.18 +- 0.08 (10-18) to +0.10 +- 0.09 (19-26): 6,400 games and momentum 0.7
  no longer find the way against the noise. **That mean at full strength, all 4,000 test games: 3,387 (84.7%)**, b2k 1,692, c2k 1,695; against it9 327/241 (z = +3.6), against it31 430/268 (z = +6.1). Its 613
  losses: 28, 23, 18, 42, 59, 76, 139, 228 at antes 1-8. Next, `rl-step2`: from that mean, KL 0.002 a step and momentum 0.9 (about ten steps' games in each direction).
- **rl-step2, nine steps** (from the mean of it18-26, KL 0.002, momentum 0.9): 3,323 on the comparison seeds against 3,298 (306/281, z = +1.0); sampled wins 81.8% (rl-step's last eight 81.8%); `held_out` +0.10 +- 0.04
  for a step of KL 0.002. If anything +0.1 points a step; the run goes on in the background.
- **The seed decides half of who wins**: on the comparison seeds the wins of five weights of this run (it9, it18, it26, mean, step2 it35) correlate 0.45-0.62; 2,549 of the 4,000 seeds are won by all five, 225 by none. A better baseline from
  other games of the same seed is unbiased (their luck does not depend on this game's choices): `mates.py` measures how much less noisy the gradient gets.
  Measured (1,600 seeds x 4 sampled games of the mean of it18-26): one game's win correlates 0.48 with another's of its seed, 0.61 with the mean of the other three. Raising V by c[ante] x how the mates did (c 0.77 at ante 1 down
  to 0.10 at ante 8) cuts the squared advantage at lambda 0.95 from 0.027 to 0.009 at ante 1, but only from 0.021 to 0.018 at ante 7; the gradient's noise falls by 16% (as good as 19% more games), same-seed grouping included.
  The gradient of all 6,400 games is still mostly noise: its squared size is only 1.1-1.2 times what noise alone gives.
- **The natural gradient makes twice the gain of the same games** (`step_shape.py`, e1-e4 at it31: the step from three sets, KL 0.001, scored on the fourth by who won / by lambda 0.95):

  | step along the same gradient | by who won | by 0.95 |
  |---|---|---|
  | gradient / sqrt(squares), every run so far | +0.36 | +0.35 |
  | gradient x squares^-p, p = 0 / 0.25 / 0.75 | +0.32 / +0.34 / +0.35 | +0.29 / +0.31 / +0.37 |
  | natural, mu 0.3, 4 iterations (no more after that) | +0.52 | +0.55 |
  | natural, mu 0.03, 2 / 4 / 8 iterations | +0.44 / +0.62 / **+0.66** | +0.50 / +0.67 / **+0.74** |

  Against today's step +0.30 +- 0.10 and +0.40 +- 0.05 over the four folds. It is conjugate gradients on (Fisher + mu x today's scaling), the Fisher from 60,000 decisions (two forward passes and a backward one, 13 s an iteration on 4 cores), and it still
  grew at the last iteration tried. Now `train_step.py --natural 10 --mu 0.03`; run `rl-nat` goes on from rl-step2's iteration 38 (rl-step2's twelve steps: 81.6% sampled, no gain) with KL 0.003 and momentum 0.8.
- **rl-nat, six natural steps**: sampled wins 81.3 (before the first), 81.7, 82.4, 83.1, 82.4, 83.2%; `held_out` +0.54, +0.18, +0.67, +0.21, +0.43, +0.53 for a step of KL 0.003 (rl-step2: +0.08 for 0.002). Comparison seeds: it44 3,347
  against the mean of it18-26's 3,298 (345/296, z = +1.9) and step2 it35's 3,323 (321/297). `models/rl/nat/it44.brlw`.
- A JEV benchmark of the current bot on the real game, to see whether the lab gains carry over (last: v23).
