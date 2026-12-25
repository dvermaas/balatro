//! Port of src/prompts.py (every string JEV sees: byte-identical). See docs/rust-port-guide.md.
//!
//! Python implicit string concatenation becomes `concat!` over the same pieces. Dicts keep their
//! insertion order as `&[(key, value)]` slices; `pairs_json` gives the JSON object (order kept).

use serde_json::{Map, Value};

// prompts.py 8-81: the note of the last Python version (v32)
macro_rules! py_note {
    () => {
        concat!(
            "v32: no behaviour change. Merge of main's full Rust bot (native/bot, frozen at v27) into v31: ",
            "native/sim now builds on native/simcore, which changes the version hash. sim60-a code-only lab: ",
            "60/60 games identical to v31. Based on: ",
            "v31: the forecasts' auto-buy bar drops from 2 to 1 paired SE over buying nothing (decisions.SURE_SE, ",
            "rollout_items.best). Small sure gains (packs, swaps, planets) rarely cleared 2 SE at 16-24 rollouts. ",
            "Lab, code only, pooled 320 paired seeds: +0.23 +- 0.10 ante, wins 60 vs 50 (1.5 SE: +0.09; 0.5 SE: ",
            "+0.14 on 200). Verdant Leaf sales skip hand-size and life-saving jokers (Troubadour, Juggler, ...). ",
            "Based on: ",
            "v30: Verdant Leaf. The bot sells its weakest joker (smallest loss on recent hands) before playing ",
            "when Verdant Leaf debuffs the hand (decisions._leaf_sale), and the sim lifts Verdant Leaf when a ",
            "joker is sold (sim_patches.verdant_leaf_lifts_on_joker_sale; rumbot-sim already did). New sim ",
            "baseline. v28 lab: 13 of 200 games died to Verdant Leaf at ante 8. Based on: ",
            "v29: the shop offers Negative jokers and consumables with full slots (a Negative card brings its ",
            "own slot; rollout.options already allowed it, decisions.shop's filter dropped it). Based on: ",
            "v28: planets and joker text. (1) The shop buys the planet for the hand our deck scores most with ",
            "(readiness.play_mix) and the biggest Celestial pack while $4 stays (decisions._planet_rule); a ",
            "pack's planet is picked by rollout_items.planet_gain, which re-chooses the best play after the ",
            "level-up on deals of hand size + 3 (Rust kernel), instead of jokers.gain with fixed plays, which ",
            "spread levels over Pair, High Card and ties. v27 levelled only ~3 hands by ante 6. (2) Joker text ",
            "fixes, in Python and the Rust kernel: The Idol needs its rank and suit (was every card of the ",
            "suit), Bloodstone at its expected X, Driver's License's count is not +Mult, Seeing Double and ",
            "Baseball Card (rarity from Jackdaw's centers) are modelled. Based on: ",
            "v27: item-forecast rollouts keep their policy when jokers are only removed (Madness, Ceremonial ",
            "Dagger, Popcorn or Gros Michel running out): the removed jokers' entries are dropped instead of ",
            "rebuilding the policy from the jokers' current text. Rust does the same, so Rust gives up on 1% ",
            "of item rollouts instead of 19%. A small behaviour change in rollouts only: lab E+F on 28 seeds, ",
            "1 game of 28 changed per arm (-0.11 +- 0.11 ante, noise). 56/56 identical to JEV_NATIVE=0; ",
            "683 s -> 60 s. Based on: ",
            "v26: speed only, same decisions as v25 on the new sim baseline. Item rollouts run in Rust from ",
            "their first shop, including the bot's tarot/spectral use (use_items and tarots.plan ported, with ",
            "the tarot table and build suit passed in). Rust gives up only when the jokers change. The Fool's ",
            "last_tarot_planet is passed. The joker forecast's per-seed path now carries RNG streams and ",
            "compares RNG state, not pickled bytes. Sim fixes (new sim baseline, real-replay parity still ",
            "329/336): a debuffed joker loses its passive (Stuntman hand size); SMODS fills grown hand slots ",
            "at once; rumbot's Crimson Heart follows SMODS. Lab E+F on 28 seeds: 56/56 identical to ",
            "JEV_NATIVE=0, 677 s -> 70 s. Based on: ",
            "v25: speed only, same decisions as v24. The pack/tarot/spectral forecast's rollouts (rollout_items) ",
            "hand off to rumbot-sim at the first shop holding no consumables, with Jackdaw's pseudoseed streams ",
            "carried over (sim_bridge.run_strict, jev_sim.rollout_strict). Rust gives up (and Python carries on) ",
            "when the bot would use a tarot or the jokers change at a blind select (Madness, Riff-raff, Popcorn): ",
            "about 11% of handoffs. Lab arms E+F on 28 seeds: 56/56 identical to JEV_NATIVE=0, 670 s -> 83 s ",
            "(8.1x). Sim also fixed: Smeared Joker applies to every suit check. Based on: ",
            "v24 draft: speed only, same decisions as v23, in two parts. (1) jokers.score over every play subset (hands.evaluated_plays, best_score, best_play: odds forecasts, readiness, setup plays) and rollout.Policy's candidates run in a Rust kernel (native/, src/native.py); joker rules are data tuples instead of lambdas so both evaluate the same rule; every subset score identical (tests/test_native.py). (2) The shop forecast's rollouts (rollout.forecast) run on rumbot-sim in Rust (native/sim, src/sim_bridge.py): each option's Jackdaw state is converted once and rollout.Policy/play_horizon run in Rust, rows identical to the Python loop (150/150 jokers, 10,764 rollouts; 123/123 forecast options). Python stays the fallback (JEV_NATIVE=0 or modules not built). Pack/tarot forecasts (rollout_items) stay in Python. Based on: ",
            "v23: early joker slots are filled by code. Through ante 3 with fewer than 4 jokers, when no shop ",
            "option clears the 2 SE bar, code buys the joker the forecast rates best above buying nothing ",
            "(any positive margin). On the 4 seeds where JEV v20 beat the code-only bot most (XYK41G5M, ",
            "68RZS4XR, R8ZXJN6L, 54ATPSF9), the code-only bot reached ante 2 with 0-2 jokers and died, ",
            "while JEV filled slots and went to ante 6-9. Based on: ",
            "v22: speed only, same decisions as v21 (per-seed results of the lab's arms E and F identical on ",
            "28 seeds): rollout copies by unpickling one snapshot instead of deepcopy; cash-outs inside forecast ",
            "rollouts skip shop population; hands.classify memoised; tarots.auto_use builds the build plan only ",
            "when a targeted card needs it. Based on: ",
            "v21 draft: the policy lab's arm F in production (+0.44 +- 0.12 ante over v20's code path, 303 paired ",
            "seeds). Packs, shop tarots and shop spectrals get their own rollout forecast (rollout_items.py: packs ",
            "opened with sampled contents and the Picker rule, tarots used on tarots.plan targets) in what is left ",
            "of the 4 s shop budget; one that beats buying nothing by > 2 SE is bought by code after any joker ",
            "auto-buy, and JEV sees the same forecast fields on every pack/tarot/spectral. In an open pack the ",
            "Picker's card is taken by code when its value is >= 1.25x the runner-up's, otherwise JEV rates the ",
            "cards with a pick_value field. Forecast exceptions are logged with tracebacks to ",
            "runs/_forecast_errors.log; fixed a KeyError in the forecast state when Fortune Teller is owned. Based on: ",
            "v20 draft: the policy lab's arm C in production. Forecast horizon 3 bosses (n=24); a forecast ",
            "option that beats buying nothing by > 2 SE in blinds cleared is bought by code (recorded as an ",
            "'auto' shop event with its numbers), without a JEV question; JEV still rates close calls, packs, ",
            "tarots, spectrals and economy items with the forecast fields (survive_2_bosses and ",
            "blinds_cleared_next_6 renamed survive_horizon and blinds_cleared_horizon); reroll rule kept; rollout guard for ",
            "an empty deck and hand. Based on: ",
            "v19 draft: rollout forecast in the shop (rollout.py). Each joker, planet, voucher and swap is ",
            "simulated through the next 2 bosses with the build frozen (32 rollouts, common random numbers); ",
            "JEV sees next_boss_clear vs skip (paired difference and SE), survive_2_bosses, boss_margin and ",
            "blinds_cleared_next_6 instead of measured_gain/readiness_after. Code: sure buy at > 2 SE over ",
            "skip, hide items > 2 SE worse (unless economic), reroll when nothing beats skip by 1 SE, swaps ",
            "only sell the 2 weakest jokers; v18 path when the forecast fails. Packs/tarots unchanged."
        )
    };
}

/// What changed in this version, newest first; each note ends "Based on: " + the one before.
pub const VERSION_NOTE: &str = concat!(
    "v77 + lab tooling (plays unchanged): probe.rs logs candidate inputs for the network (RL_GAIN=3). Based on: ",
    "v77 + lab tooling (plays unchanged): gain.rs also measures the build and each action against the ante's own boss (RL_GAIN=2, BRLW format 4). Based on: ",
    "v77 + lab tooling (plays unchanged): fast-play (rounds for the network's practice games) and gain.rs, the scoring gains the rlcore network may read (RL_GAIN=1). Based on: ",
    "v77 + lab tooling (plays unchanged): JEVLAB_FORK finishes the run many times from a shop decision (forked copies of the game, fresh luck, the rlcore network or v77 itself playing on) to compare its options. Based on: ",
    "v77 + lab tooling (plays unchanged): rs-oracle lets the round search see the real draw order, to measure how much better round play could win (never for play). Based on: ",
    "v77 + lab tooling (plays unchanged): rollout-swap=M lets forecast rollouts with full joker slots sell their least valued joker for a shop joker worth M more. Based on: ",
    "v77 + lab tooling (plays unchanged): JEVLAB_RLADVISE=B: in the JEVLAB_RLANTES antes v77 plays but the rlcore network may replace each of its actions outside rounds (B added to v77's logit; the engine's step hook can veto a step to probe the bot's action). Based on: ",
    "v77 + lab tooling (plays unchanged): fc-salt=S salts the forecast rollouts' seeds (a replay of the run with other rollout luck). Based on: ",
    "v77 + lab tooling (plays unchanged): JEVLAB_RLANTES takes several ranges (lo-hi,lo-hi). Based on: ",
    "v77 + lab tooling (plays unchanged): rlcore reads BRLW format 2, the item-level policy network (a shared joker scorer for buy_joker / replace_joker on top of the flat network); format-1 networks choose exactly as before. Based on: ",
    "v77 + lab tooling (plays unchanged): under JEVLAB_RLANTES the JEVLAB_RLLOG logger infers v77's joker swaps in its antes (a sale then a buy of that slot: one replace_joker record, as in v77's own logs) and takes only the network's from the driver. Based on: ",
    "v77 + lab tooling (plays unchanged): JEVLAB_RLANTES=lo-hi hands the decisions outside rounds to the policy only in those antes (v77's handlers decide the rest; JevBot gets a strategic gate). Based on: ",
    "v77 + lab tooling (plays unchanged): JEVLAB_RLREROLL=interest|N rerolls instead of the policy leaving a shop while money after the reroll stays at or above the floor; JEVLAB_RLNOGLYPH=1 keeps the policy off Hieroglyph and Petroglyph. Based on: ",
    "v77 + lab tooling (plays unchanged): rlcore schema v2 (replace_joker: a joker swap as one action, stepped as the sale then the buy; JEVLAB_RLLOG logs it as one record); JEVLAB_RMDIRS=1 drops an errored game's run dir; JEVLAB_RLORDER=dagger skips the shop's joker order search under a policy. Based on: ",
    "v77 + lab tooling (plays unchanged): JEVLAB_RLPOLICY=W makes jevlab hand every decision outside a round (blind select, shop, pack, round eval) to the rlcore network W (JEVLAB_RLTEMP, JEVLAB_RLSEED to sample); rounds stay the bot's own. JevBot gets a strategic hook for it, and on_round_eval's round_end / victory part moved into round_end() unchanged (the hook's won=true ROUND_EVAL goes to on_round_eval, as v77); jevlab gets rl.* JEV_PERF timers. Based on: ",
    "v77 + lab tooling (plays unchanged): simcore exposes the rollouts' round player for the RL fast environment (native/rlenv): policy_step (the Playing move play_horizon_rebuild makes, moved out of it unchanged), play_round (play one round to its end with it) and a public refresh_or_rebuild. Based on: ",
    "v77 + lab tooling (plays unchanged): JEVLAB_RLLOG=DIR makes jevlab log every rumbot action the bot takes outside the Playing phase (observation, legal mask, chosen action in the rlcore schema) to DIR/<seed>.rlb.gz for behaviour cloning; the rumbot backend gets a step hook for it. Based on: ",
    "v77 + lab tooling (plays unchanged): item-se-to=A applies item-se only up to ante A. Based on: ",
    "v77 + lab tooling (plays unchanged): agent-dir=D hands each forecast-backed shop decision (the close calls, the confident forecast buys, early slot fills and the planet rule) to an outside agent (an LLM subagent through scripts/lab/agentq.py); jevlab then runs more games than cores. Pack picks go to the agent too, and agent-from=A keeps antes before A with the code; a targeted tarot with no target is not offered as a pick. Based on: ",
    "v77 + lab tooling (plays unchanged): swap-se=X gives joker swaps (replace_*) their own forecast auto-buy bar. Based on: ",
    "v77 + crash fix (plays unchanged where they ran): a forecast rollout whose item use empties the hand (a card-destroying item on a small hand) ends that rollout as a loss instead of panicking in Policy::decide. Based on: ",
    "v77 + lab tooling (plays unchanged): flip-shop=K / flip-rand=N take the other side of one forecast-backed shop decision per game and record it, so paired games measure what single shop decisions are really worth; item-margin=M and item-se=Z raise the bar for CodeJev's item buys (packs, shop tarots and spectrals). Based on: ",
    "v77 (lab measured, rules correctness): Stone cards are read without rank or suit (rank and suit jokers stopped counting the card under the stone); plays under The Arm are scored a level lower, as the game takes the level before scoring; packs take The Soul (a Legendary joker) when a joker slot is free and Wraith (a Rare joker, money to $0) at 0.3 minus $0.01 per dollar, where v76 valued every Spectral without a rule at 0 and never took them. Each alone was too rare to measure; together c2k 0-899 561 vs 562 wins (26/27), b2k 0-899 566 vs 565 (20/19): no harm. no-stone-fix, no-arm-fix, no-soul-take, no-wraith-take restore v76. Based on: ",
    "v76 + lab tooling (plays unchanged): stone-fix reads Stone cards without rank or suit, so rank and suit jokers stop counting the card under the stone; disc-more also offers the preserve discard cut to its 1..n-1 lowest cards; soul-take=V and wraith-take=V let packs take The Soul and Wraith. Based on: ",
    "v76 (lab measured): hands are classified as the game does with Four Fingers (4-card flushes and straights), Shortcut (straights with one-rank gaps) and Smeared Joker (two suits as one), in play, discards and the rollouts; v75 ignored them, so it never looked for those hands (a Four Fingers A-A-4-3-2 straight was estimated as a Pair). On the 195 seeds of both sets where v75 held one: 19 vs 13 games won by only one side, +0.11 ante (on v70-v71 23 vs 14); the 425 c2k 0-449 seeds that never held one: 4 vs 3. `no-hand-mods` restores v75. Based on: ",
    "v75 + lab tooling (plays unchanged): arm-fix scores plays under The Arm a level lower (the game takes the level before scoring; v75 estimated them at the full level); arm-keep makes a clearing play under The Arm prefer a hand at level 1; ox-avoid keeps plays off The Ox's most played hand (it sets money to $0) while another play clears or before the last hand; tooth-trim drops unscored kickers under The Tooth ($1 per card played). Based on: ",
    "v75 (lab measured): two rare fixes. The joker order search also runs at every round's start (v73 did it under Amber Acorn only), so jokers a Riff-raff makes as a blind starts no longer sit right of the xMult ones; and Luchador is sold at the ante-8 boss, which its sale disables (Violet Vessel's target / 3); v74 never sold it. On the 366 seeds that hold Riff-raff or Luchador: 2 vs 0 games won by only one side (on v73: round order 4 vs 0, Luchador 2 vs 1). `no-round-order`, `no-luchador` restore v74. Based on: ",
    "v74 + lab tooling (plays unchanged): rollout-card-order makes the forecasts' rollouts play cards in their best-scoring order too. Based on: ",
    "v74 (lab measured): before each play the played cards move to the front of the hand in the order that scores most (cards score left to right, so a Mult card before a Glass card, the best card first for Hanging Chad or Photograph); v73 played them where they sat. Retested from v58 (neutral then, 1,000 seeds) on both full sets: c2k 1,259 vs 1,236 wins (41/18), b2k 1,238 vs 1,224 (40/26); together 81 vs 44 games won by only one side (z = 3.3). `no-card-order` restores v73. Based on: ",
    "v73 (lab measured): Amber Acorn shuffles the jokers when its blind starts; jokers can be moved during a round (face down, but the state still names them), so the bot puts them back in the searched best order (xMult last, copiers before their targets). Only games that meet Amber Acorn change: c2k 16 vs 3 games won by only one side, b2k 22 vs 2 (together 38 vs 5, z = 5.0). `no-acorn-order` restores v72. Based on: ",
    "v72 + lab tooling (plays unchanged): round-order puts the jokers back in the searched best order at every round's start; luchador=A sells Luchador at a boss blind from ante A. Based on: ",
    "v72 (lab measured): at ante 8 the bot skips a Small or Big blind for a Boss Tag when the boss is Violet Vessel, which ended 53% of the v71 runs that met it; the tag rerolls it into another finisher (rumbot's pool, as the game's). Only games that meet Violet Vessel change: c2k 10 vs 1 games won by only one side, b2k 9 vs 1 (together 19 vs 2, z = 3.7). Ante-8 skips by forecast for any tag (`skip-forecast-add=8,skip-fc-from=8`) lost 13 vs 23. `no-boss-tag-skip` restores v71. Based on: ",
    "v71 + lab tooling (plays unchanged): rs-paces=A+B plays each round-search first move out under several continuation paces and counts its best; rs-depth2=M picks each simulated second move (play or discard) by M inner playouts; slot-fill buys a joker the forecast rates above nothing at any ante while a slot is open (the early slot fill, extended); skip-fc-from=F lets the skip forecast act only from ante F; boss-tag-skip=A+B skips a Small/Big blind for a Boss Tag when the ante's boss is listed. Based on: ",
    "v71 (lab measured): with Pareidolia held the scorer treats every card as a face card, as the game does, so Smiley Face, Scary Face, Sock and Buskin apply to every card and Photograph to the first scoring card (v70 applied them to J/Q/K only, underestimating those plays 1.3-4x). Every seed of both sets where v70 held Pareidolia (69): 10 vs 2 games won by only one side (z = 2.3). `no-pareidolia-fix` restores v70. Based on: ",
    "v70 + lab tooling (plays unchanged): ban-jokers=A+B never buys or takes those jokers. hand-mods classifies hands with Four Fingers, Shortcut and Smeared Joker as the game does (the bot ignored all three). Based on: ",
    "v70 (lab measured): the shop never buys Hone, Telescope, Director's Cut, Crystal Ball, Reroll Surplus or Planet Merchant (v69 bought one in ~11% of games, and those games won less than average even though voucher buyers tend to last longer). Only those games change: c2k 1,208 vs 1,194 wins (30/16), b2k 1,194 vs 1,185 (26/17); together 56 vs 33 games won by only one side (z = 2.4). `no-ban-vouchers` restores v69. Based on: ",
    "v69 + lab tooling (plays unchanged): clear-pick2 adds Supernova, Space Joker, Midas Mask, Lucky Cat, glass breaks and money (gold and blue seals, gold cards, Rough Gem, Business Card, Golden Ticket) to the clearing-play choice; free-joker buys a $0 joker into an open slot; ban-vouchers=A+B never buys those vouchers. Based on: ",
    "v69 + lab tooling (plays unchanged): rs-keep-straight makes the round search's simulated discard keep four ranks of a straight when the best play is High Card or Pair and no 4-flush is held. Based on: ",
    "v69 (lab measured): of the plays that clear the blind, the bot plays the one best for its scaling jokers (no Obelisk or Ride the Bus reset, then Runner, Spare Trousers, Square Joker, Hiker, Wee Joker and To Do List growth), not simply the highest estimate. 2 x 2,000 seeds vs v68: c2k 1,194 vs 1,177 wins (27/10), b2k 1,185 vs 1,183 (19/17); together 46 vs 27 games won by only one side (z = 2.2). `no-clear-pick` restores v68. Based on: ",
    "v68 (lab measured): at Verdant Leaf (the last boss) the joker sold is the one whose sale leaves the round search's best chance to clear the round (each sellable joker removed in turn, the undebuffed hand played out on 128 shuffles), not the one with the smallest loss on recent hands. Seeds that meet it: c2k 302 seeds 254 vs 248 wins (10/4), b2k 315 seeds 257 vs 254 (6/3); together 16 vs 7 (z = 1.9), Leaf deaths 100 -> 91. `no-leaf-search` restores v67. Based on: ",
    "v67 + lab tooling (plays unchanged): round-search-crimson re-picks Crimson Heart's disabled joker after each simulated play in the round search. Based on: ",
    "v67 (lab measured): the round search also runs under Cerulean Bell (a random card forced into every play and discard, re-picked after each draw) and The Hook (2 random held cards discarded after every play), which it used to skip. Seeds that meet either boss: 24 vs 14 games won by only one side over 1,873 seeds of both sets; Bell deaths 59 -> 50. `no-round-search-bell-hook` restores v66. Based on: ",
    "v66 + lab tooling (plays unchanged): round-search-played lets the round search's scorer see the hand types played earlier in the simulated round (Card Sharp, Supernova); win-bonus=W counts a forecast rollout that wins the run W blinds more; final-sure-se=X sets the auto-buy bar at ante 8; round-search-bell-hook runs the round search under Cerulean Bell and The Hook, modelling the forced card and the random discards. Based on: ",
    "v66 (lab measured): the round search scores each simulated play with that play's own hands and discards left, so Banner (chips per discard left), Mystic Summit (0 discards), Acrobat and Dusk (final hand) count right; it used the current state throughout. Lab vs v65: 1,350 seeds, games won by only one side 29 vs 3 (z = 4.6). Based on: ",
    "v65 + lab tooling (plays unchanged): planet-rule=none drops the shop planet rule; planet-rule=shop keeps its planet but buys no Celestial packs; round-search-rnd scores each simulated play with its own hands and discards left (Banner, Mystic Summit, Acrobat, Dusk). Based on: ",
    "v65 (lab measured): Ceremonial Dagger is kept rightmost in the shop and in the forecast's rollouts, since it destroys the joker to its right each blind (runs holding it averaged 3.7 jokers from ante 4 and won 30%). On the 57 of 4,000 lab seeds that hold it: 31 vs 17 wins (z = 3.0). Based on: ",
    "v64 + lab tooling (plays unchanged): round-search-boss runs the round search under The Eye and The Mouth too, marking each simulated play's hand type played; round-search-extra adds the search's own discard to the options; round-search-z=K overrides on a paired test (K standard errors) instead of the 10-point bar; final-spend drops the interest floor and allows 10 rerolls a shop at ante 8; dagger-last keeps Ceremonial Dagger rightmost (it destroys the joker to its right) in the shop and the forecast's rollouts. Based on: ",
    "v64 (lab measured): in a round no play clears (not under The Mouth, The Eye, Cerulean Bell or The Hook), each first move (the play options and the discards) is played out to the end of the round on 128 shuffles of the draw pile with a simple policy (play the best hand; behind pace or on the last hand, discard around it), and the move that clears most often replaces the usual choice when it clears at least 10 points more often. Lab vs v63: 2,292 vs 2,198 wins on 4,000 seeds (z = 4.5). Based on: ",
    "v63 + lab tooling (plays unchanged): round-search=N plays each first move of a round no play clears to the end of the round on N shuffles of the draw pile and takes the one that clears most often (not under The Mouth, The Eye, Cerulean Bell or The Hook; round-search-to=A: through ante A). Based on: v63 + lab tooling (plays unchanged): pack-edition=W adds edition values to pack picks; voucher-prior=W adds learned voucher values to the shop forecast. Based on: ",
    "v63 (lab measured): the shop joker prior adds a learned value per edition (Negative 0.62, Polychrome 0.41, ",
    "Foil 0.21, Holographic 0.08 logit). Lab vs v62: 2,198 vs 2,153 wins on 4,000 seeds (z = 3.0). Based on: ",
    "v62 + lab tooling (plays unchanged): rollout-shop-value makes rollouts buy the highest-valued joker; rollout-last-discard lets rollouts discard before a losing last hand; rollout-easy=K divides rollout blind targets by K (rollout-easy-to=A: only through ante A); edition-prior=W adds learned edition values to the joker prior. Based on: ",
    "v62 (lab measured): pack picks add the learned joker value to a joker's score gain (Buffoon packs and the like ",
    "pick the jokers that win runs). Lab vs v61: 2,153 vs 2,109 wins on 4,000 seeds (z = 2.2). Lab tooling: JOKER_PAIRS, ",
    "prior-safe, joker-prior-to, JOKER_PRIOR_EARLY (all neutral or worse). Based on: ",
    "v61 (lab measured): a learned value per joker. Through ante 6 each shop joker's forecast gain (blinds vs buying ",
    "nothing) gets its value minus the sold joker's: the logit of winning when held at ante 5, from 2,000 v60 games ",
    "(Constellation, Hologram, Baseball Card +1.5; Stuntman, Castle, Seeing Double, Blackboard, Duo +0.6-0.85; Faceless, ",
    "Ride the Bus, Ceremonial Dagger, Gluttonous, Stencil, Joker -0.6 to -1). The forecast rated the scaling jokers below ",
    "buying nothing (Constellation taken 9% of offers). Lab: 623 vs 557 wins on 1,200 held-out seeds. Based on: ",
    "v60 + lab tooling (plays unchanged): simcore::power measures a build's scoring power (best play on 32 hands dealt ",
    "from the full deck); jevlab JEVLAB_SNAPS logs it per shop, and a value model file with power features ",
    "(VALUE_MODEL=<file>, docs/samples/cloud-lab/ptrain.py) uses it in the forecast's tail. Based on: ",
    "v60 (lab measured; production forecasts are slower): forecast rollouts shop instead of keeping the build frozen: ",
    "after each round they buy the priciest joker affordable with $10 left while a slot is free, then the most played ",
    "hand's planet while $4 stays, and the shop forecast rebuilds their play policy after a buy. Money and open joker ",
    "slots were worth nothing to the forecast. Lab: 987 vs 914 wins (second seed set), confirmed on the first. Based on: ",
    "v59 (sim only): two rumbot fixes from the real-game check of 2026-10-22. Crimson Heart letting go of a Juggler ",
    "no longer deals a card at once (the game fills the hand at the next draw; G6MTPMNN split there), and a joker ",
    "bought couponed (tag-free) shows cost 0 once owned, as in the game. New sim baseline. Based on: ",
    "v58: the scorer counts what jokers gain or lose before the hand scores, as the game does: Obelisk gains X0.2 or ",
    "resets to X1 when the hand (counted with this play) is the most played, Green Joker gains +1, Ride the Bus gains ",
    "+1 or resets when a face card scores; a rightmost Blueprint copies nothing. Plays estimated exactly: 73% -> 86%. ",
    "Lab: 911 vs 895 and 890 vs 886 wins. Based on: ",
    "v57: jokers are ordered in the shop by the best mean best-play score over 12 sampled deals (pairwise swaps ",
    "from the current order while one gains 0.1%), not 'xMult jokers to the right, nothing around a copier': joker ",
    "editions apply at their joker's place (a Polychrome joker multiplies wherever it sits) and per-card effects run ",
    "in joker order. Lab: 895 vs 877 wins (+0.042 +- 0.013 ante) and 886 vs 834 (z = 3.54). Based on: ",
    "v56 (Rust only): a play with jokers counts as clearing the blind at its estimate (was 1.1 x chips needed); ",
    "the 10% margin stays only where the estimate is uncertain (Misprint, Bloodstone, an unmodelled joker, a Lucky ",
    "card). The margin passed up plays that clear for a discard, even on the last hand. Fresh 2,000 seeds: 1.0 882 ",
    "vs 862 wins; first 2,000: 828 vs 825 (pooled 90/67 seeds won by one side); this rule on 1,000: 430 vs 419. Based on: ",
    "v55 (Rust only): the code stand-in for JEV plays now unless the best discard's modeled next play beats the ",
    "best play by 1/0.6 (was: by anything). A play also replaces its cards and a kept discard is worth a lot later ",
    "in the round. 2 x 2,000 seeds vs v54: 862 vs 659 and 825 vs 640 wins (z = 8.9, 8.4). Based on: ",
    "v54 (Rust only): under Cerulean Bell a discard includes the forced card (always selected; the game refuses a ",
    "discard without it). rumbot: a forced card no longer in the hand (a tarot made a new card of it) forces nothing ",
    "until the next draw, as in the game; before, every discard was refused and the lab game stopped. Based on: ",
    "v53 (Rust only): forecast rollouts that end alive add 0.5 x P(win) x blinds left (value_model.rs, learned ",
    "from 5,000 lab games) to their blinds cleared: a value for the run after the 3-boss horizon. It lost at 16 ",
    "rollouts; at 64, 2 x 2,000 seeds vs v52: 659 vs 635 and 640 vs 605 wins (pooled z ~ 2.45). Based on: ",
    "v52 (Rust only): forecasts play 64 rollouts per option (production was 24, the lab 16). On 2,000 seeds 16 -> 32 ",
    "-> 64 rollouts won 525 -> 576 -> 635 (32 vs 16 confirmed on the other seed set: 585 vs 478, z = 5.0); 128 won ",
    "no more. The old 'more compute does not help' came from 128-200 seeds. Based on: ",
    "v51 (Rust only): a forecast rollout holding a tarot that targets the best or the held card, with every hand card ",
    "debuffed, waits instead of aborting (with 128 rollouts 2 of 1,000 games crashed there). Based on: ",
    "v50 (Rust only): real game only, rumbot games unchanged. A joker a tag made free shows cost 0 once owned; ",
    "the forecast read that as $2+ of extra sell value (Swashbuckler and selling looked better), so D424YXQH split ",
    "from rumbot at its round-8 shop. Cost 0 now means no extra sell value. Based on: ",
    "v49 (Rust only): no play change. `jevbot play --lab` plays as jevlab --arm F does (CodeJev with item picks, ",
    "lab forecasts), to check the real game against rumbot seed by seed. Based on: ",
    "v48 (Rust only): blind skips for tags run through ante 4 (was 3). 2 x 2,000 seeds vs v47: 525 vs 515 and ",
    "478 vs 461 wins (pooled z ~ 1.5), mean ante flat; through ante 2 491, through ante 5 515. Based on: ",
    "v47 (Rust only): the blind skips also take Polychrome, Holographic and Foil Tags (each makes the next shop ",
    "joker free; Foil does as well as Polychrome). 2 x 2,000 seeds vs v46: 515 vs 431 and 461 vs 396 wins ",
    "(z = 4.83, 3.92), +0.155 +- 0.035 and +0.180 +- 0.032 ante. Uncommon, Orbital, Economy and Double lose. ",
    "Based on: ",
    "v46 (Rust only): a Big blind is never skipped while we hold no joker (with the Small blind skipped too, the ",
    "boss came with no shop and no joker). 2 x 2,000 seeds vs v45: +0.025 +- 0.011 and +0.046 +- 0.015 ante, ",
    "431 vs 428 and 396 vs 391 wins. Based on: ",
    "v45 (Rust only): blind skips. At antes 1-3 the bot skips a Small or Big blind whose tag is Investment, ",
    "Negative or Rare (a code rule; the lab's top-option JEV never skipped). Fresh 2,000 seeds vs v44: 428 vs 359 ",
    "wins (z = 4.46); ante-1 deaths 36 -> 80, fewer at every later ante. Skipping for 11 tags: 369 vs 359, mean ante ",
    "-0.72. Based on: ",
    "v44 (Rust only): Hieroglyph and Petroglyph are never bought. -1 ante makes the forecast's 3-boss horizon of ",
    "blinds cleared easier, but a win needs that ante again with a hand (a discard) fewer every round. 2,000 ",
    "seeds vs v43: 367 vs 347 wins (z = 1.77), +0.023 +- 0.018 ante; the 605 games that bought Hieroglyph won ",
    "135 instead of 115. Based on: ",
    "v43 (Rust only): Raised Fist. The scorer took the lowest held card's value with Stone cards as 0 (so any ",
    "held Stone zeroed it) and ignored Mime and the card's Red Seal; it now mirrors the game: the rightmost ",
    "lowest-ranked non-Stone card, nothing when it is debuffed, repeated per held retrigger and Red Seal. ",
    "Based on: ",
    "v42 (Rust only): Misprint. Its exported effect is only \"+\" (random dynatext), so the scorer counted it ",
    "as 0 and 37% of plays holding it scored over 1.5x their estimate; it now counts its average +11.5 Mult. ",
    "Based on: ",
    "v41 (Rust only): The Mouth's first play. It locks the round's hand type, so the bot values each type in ",
    "its plays as its best play now + (hands left - 1) x its expected best score in a fresh deal from the deck ",
    "(16 order-free samples) and leads with the best. 2,000 seeds vs v40: +0.019 +- 0.007 ante, 356 vs 346 ",
    "wins; Mouth deaths 87 -> 70. Based on: ",
    "v40 (Rust only): The Mouth. It scores only the round's first hand type, but every type played (even one ",
    "that scored 0) counts as played this round, and the bot allowed any played type: after one off-type play it ",
    "kept playing that type for 0 and called it a sure clear. The bot now remembers the first type; the ",
    "rollouts use the game's lock. Based on: ",
    "v39 (Rust only): The Serpent. It tops the hand up with exactly 3 cards after any play or discard, ",
    "whatever room there is, so until a play clears the bot (and the forecast's rollouts) discards the lowest ",
    "card outside the best play, one at a time: each discard grows the hand by 2. Based on: ",
    "v38 (Rust only): Verdant Leaf bait. In the shop before Verdant Leaf, with a joker slot free, the bot buys ",
    "the cheapest sellable joker and sells it when the boss starts, instead of selling its weakest real joker ",
    "(Leaf deaths at ante 8 were near misses: 95-98% of the target). Based on: ",
    "v37 (Rust only): joker text. A money joker's \"(Currently $4)\" (Cloud 9) was read as +4 Mult, and ",
    "Seltzer's \"for the next 10 hands\" as retrigger 10s; now money is not scored and Seltzer retriggers every ",
    "played card. Found by auditing 6,923 plays' estimates against their scores. Based on: ",
    "v36 (Rust only): Cerulean Bell. The game always adds the boss's forced card to a play (cutting it to 5 ",
    "cards); the bot did not know which card it was, so a planned Straight could lose a card and score 3% of ",
    "its estimate (27% of Cerulean Bell plays scored under 2/3 of the estimate; 103 of 5,000 lab games died to ",
    "it at ante 8). The view marks the card (state.forced) and every play the bot considers contains it. ",
    "Based on: ",
    "v35 (Rust only): no behaviour change. Lab-only experiment flags, off unless JEVLAB_EXP is set ",
    "(experiment.rs: Pair commitment, free discards for discard jokers in the bot and in simcore's rollouts; value_model.rs: a learned P(win) as the forecast rollouts' tail ",
    "value), and jevlab JEVLAB_SNAPS shop snapshots. Based on: ",
    "v34: speed only, same decisions as v33. Planet values score their deals once for every planet ",
    "(a level changes only its own hand's plays); best_score/best_play skip plays with a kicker when a ",
    "kicker cannot matter; rumbot formats log lines only when kept and uses bitsets for played hands; ",
    "the pack-pick view leaves out text the Picker does not read; forecasts build their start state once. ",
    "Lab E+F, 30 seeds: every game identical to v33 (call logs and decisions); CPU time on 16 seeds, ",
    "4 threads: 71.7 s -> 31.4 s (E), 90.6 s -> 37.6 s (F). Based on: ",
    "v33 (Rust only): speed only, same decisions as v32. The hand scorer kernel no longer allocates per ",
    "play subset and walks flat rule lists; mimalloc is the allocator; rumbot's hand tables are arrays and ",
    "its read-only joker scans no longer copy the row. The play-mix cache is per game (it was process-wide, ",
    "so games run on threads could depend on each other). Lab E+F, 30 seeds: every game identical (call ",
    "logs and decisions); 16 seeds, 4 threads: 37.0 s -> 20.6 s (E), 54.0 s -> 27.2 s (F). The Python code ",
    "is removed. Based on: ",
    py_note!(),
);

/// The v32 note, as prompts.py had it (the Python fixtures compare it).
pub const PY_NOTE: &str = py_note!();

// Short factual brief, sent with every question as `game_rules`. Strategy lives in the questions.
// prompts.py 47-51
pub const GAME_RULES: &str = concat!(
    "Balatro: reach each blind's chip target before hands run out. A hand scores chips x mult; jokers add ",
    "chips or mult, or multiply mult (xMult). Discards are free but limited. Interest: $1 per $5 held at ",
    "round end, max $5 (at $25)."
);

// prompts.py 53-94
pub const INSTRUCTIONS: &[(&str, &str)] = &[
    ("blind", "Should we play or skip the upcoming blind?"),
    (
        "play_now",
        concat!(
            "Should we play our strongest hand (`strongest_play`) now instead of discarding first to build a ",
            "better one? `best_draw_by_measurement` compares the best draw plan with playing now: its average ",
            "includes misses, and poor_draw_next_play shows downside. Weigh the measured improvement and ",
            "chance of meeting pace against spending one of our remaining discards. Preserve discards when ",
            "we are on pace and the improvement is small. Survival this round comes before build preference."
        ),
    ),
    (
        "best_play",
        concat!(
            "Which play is best this turn? `estimated_score` already includes our jokers (except any in ",
            "`jokers_not_in_estimates`), but are approximate. Prefer the higher score unless a ",
            "lower one keeps stronger cards or avoids resetting a scaling joker."
        ),
    ),
    (
        "setup_play",
        concat!(
            " When `next_hand_outlook` ",
            "is present, no discards remain but another hand does: compare the supplied two-play totals ",
            "and rankings, not just immediate score. A setup play spends a hand to preserve a promising draw. ",
            "Weigh poor-draw totals and chance_two_plays_clear as well as the average; a high average alone ",
            "does not guarantee survival. The forecast assumes our best modeled next play and includes ",
            "misses; it does not plan the whole round. Choose for survival rather than build preference."
        ),
    ),
    (
        "best_discard",
        concat!(
            "If we discard, which plan best helps us survive this round? Options are ordered by measured ",
            "survival value. Each models our best next play after the draw, including misses and cards held ",
            "for joker effects. Prefer better average score and downside; with one hand left, prefer the ",
            "chance to clear. These are sampled scoring estimates, so account for unmodeled joker effects. ",
            "Use build fit only to break close choices, never to justify a clearly worse survival outlook."
        ),
    ),
    (
        "item_value",
        concat!(
            "How much would taking the item in `item` (described in this question) strengthen this run? ",
            "`next_boss_clear`, `survive_horizon`, `boss_margin` and `blinds_cleared_horizon` simulate the ",
            "next blinds with this item and the build otherwise frozen (see `forecast`): trust them for scoring ",
            "power and add what they cannot see (money, later purchases). `measured_gain`, when shown instead, ",
            "is its measured effect on the scores of our recent hands, jokers included: trust it ",
            "for the immediate effect and add what it cannot see (scaling over the run, money, risk, future ",
            "hands). `use` says what a tarot or spectral would do for us; `worth` says what a voucher gives for ",
            "the rest of the run. Favour items that fit `our_build`. Consider `engine.missing`, `upcoming_boss` ",
            "and what it costs. `readiness` compares our typical hand with what the next blinds need per hand ",
            "and `plan` says whether to spend on power or save. ",
            "With little scoring support, prefer reliable Mult and useful temporary jokers over an xMult ",
            "effect whose activation conditions are not met. `known_effect` restores missing card text. ",
            "For a free pack pick, follow `pack_selection`; do not charge its pack price again."
        ),
    ),
];

// prompts.py 96
pub const CASH_ITEM_QUESTION: &str = "How valuable is taking this cash tarot in this situation? Use `cash_outcome`, which already subtracts the price before calculating the payout. In a shop, buying and using it can fund another purchase in the SAME shop; compare net profit, not just the temporary purchase cost. A substantial immediate net cash profit is a strong economy improvement even though it adds no chips directly and fits any hand type. A loss or zero profit is not an immediate cash upgrade. In a paid pack, the money competes with the other free picks: prefer immediate scoring if needed to survive, otherwise consider how the cash funds future upgrades.";

// prompts.py 98
pub const CASH_STEP_QUESTION: &str = "Which action should we take before continuing this shop? Each cash-tarot option buys and immediately uses that card, then returns to this SAME shop with the stated net cash profit. Other items remain available; no blind is played in between. Prefer useful immediate profit that funds our next purchases. Choose continue_shopping if there is a concrete reason to pass these cash transactions. The numeric cash outcomes already include the purchase price.";

// prompts.py 100-106
pub const ITEM_VALUE_LEVELS: &[&str] = &[
    "Hurts the run or is wasted (off-plan, useless now, or not worth the money)",
    "Marginal: small or situational benefit",
    "Useful: a solid upgrade for this build",
    "Strong: clearly improves scoring or economy for this run",
    "Core: a key engine piece, e.g. an xMult or scaling joker that fits our main hands",
];

// prompts.py 108-111
pub const PLAY_NOW_CRITERIA: &[(&str, &str)] = &[
    ("true", "Play the strongest hand now"),
    ("false", "Discard first to build a stronger hand"),
];

// prompts.py 113-123
pub const OPTIONS: &[(&str, &str)] = &[
    ("blind_play", "Play the {name} (need {score} chips) and earn its cash reward"),
    (
        "blind_skip",
        concat!(
            "Skip the {name} to gain the {tag_name}: {tag_effect}. ",
            "Skipping forgoes the blind's money and shop visit."
        ),
    ),
    ("discard_plan", "{label}"),
];

/// A `&[(key, value)]` table as a JSON object, keys in table order.
pub fn pairs_json(pairs: &[(&str, &str)]) -> Value {
    let mut m = Map::new();
    for (k, v) in pairs {
        m.insert(k.to_string(), Value::String(v.to_string()));
    }
    Value::Object(m)
}
