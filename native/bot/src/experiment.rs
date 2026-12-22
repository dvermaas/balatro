//! Lab experiments that are not production policy (scripts/policy_lab.py BOT_ARMS, in Rust). Read once from
//! `JEVLAB_EXP` (comma-separated flags); unset = production behaviour. Set only by jevlab runs; the defaults here
//! (VALUE_TAIL since v53) apply everywhere.
//!
//! Pair commitment (docs/lab-lessons.md "Open ideas"): the 5k-games teacher's highest hand at ante 6 is Pair
//! in 77% of its wins, with Pair jokers and Pair levels together. Flags:
//!   pair-planets  the shop planet rule always targets Pair; the pack Picker adds PAIR_PLANET to Mercury
//!   pair-jokers   Pair jokers clear the auto-buy bar PAIR_SE paired SEs earlier, and win early slot fills
//!   pair-keep     Pair jokers are never among the weakest jokers (swaps, Verdant Leaf sales)
//!   pair-play     a play containing a Pair within PAIR_PLAY of the best score is played instead
//!   free-discard  before a play, discard spare cards a held joker pays for (Castle's suit, Mail-In
//!                 Rebate's rank, Jacks, 3+ face cards, Trading Card's single card, Burnt Joker's hand,
//!                 Yorick); the forecast's rollouts do the same (simcore::free_discard)
//!   eye-plan      under The Eye the play's hand type is chosen by its value over the round (now + hands
//!                 left x expected best of a fresh deal without that type)
//!   late-floor=N  the shop's interest floor (loose buys, rerolls, strong vouchers) drops $N per ante after 4
//!   skip-tags=A+B replaces decisions::SKIP_TAGS, the tags a Small/Big blind is skipped for at ante <= SKIP_ANTE
//!                 ("Investment", "Negative", ...; skip-tags=none skips nothing)
//!   skip-min=A    skip-tags only from ante A
//!   skip-max=A    skip-tags up to ante A (default decisions::SKIP_ANTE)
//!   fc-bosses=B   jevlab's shop/item forecasts look B bosses ahead (DecisionCfg::lab: 3)
//!   fc-n=N        jevlab's forecasts play N rollouts per option (DecisionCfg::lab: 64)
//!   max-rerolls=N / swap-sells=N / synth=N / planet-deals=N  override decisions::MAX_REROLLS, SWAP_SELLS and
//!                 picker::SYNTH_HANDS, PLANET_DEALS (the pack Picker's sample sizes)
//!   sure-se=X     the forecasts' auto-buy bar in paired SEs over buying nothing (decisions::SURE_SE)
//!   final-sure-se=X  the same bar at ante 8 only (money is worth nothing after the last boss)
//!   swap-se=X     the same bar for joker swaps (replace_*) only
//!   agent-dir=D   an outside agent (an LLM subagent, scripts/lab/agentq.py) takes every forecast-backed shop
//!                 decision: the bot writes D/req/SEED.json and waits for D/ans/SEED-N.txt (agent-timeout=S, default
//!                 900 s; on a timeout or an unknown key the code's choice stands)
//!   agent-from=A  the agent decides from ante A on (default 1; earlier decisions stay the code's)
//!   rollout-nodiscard  forecast rollouts never discard (a probe: how much do their discards matter?)
//!   rollout-discard2=S  rollouts discard toward the keep set (old rule, flush draw, straight draw, pairs, best
//!                 play) with the best mean score over S order-free redraws (simcore::SMART_DISCARD)
//!   rollout-behind=K  forecast rollouts discard only while K x best play x hands left < chips needed (default 1)
//!   discard-key=K  with hands to spare, CodeJev's discards are ranked by K: pace (chance the next play makes the
//!                 pace) or low (20th-percentile next play), then the mean (default: the mean next play)
//!   clear-margin=M  a play counts as clearing the blind when its estimate >= M x chips needed (with jokers and an
//!                 exact estimate; default 1 since v56, was 1.1)
//!   clear-risky=M  the clear margin when the estimate is uncertain (Misprint, Bloodstone, an unmodelled scoring
//!                 joker, a Lucky card in hand; default decisions::play::CLEAR_MARGIN = 1.1)
//!   setup-play=M  out of discards with hands to spare, CodeJev picks the play with the best two-play average (avg)
//!                 or the best chance the two plays clear, then the average (clear); default: the best score now
//!   cj-fc-n=N     CodeJev's own item forecast (shop tarots, spectrals, packs it is asked about) plays N rollouts
//!                 (default codejev::FORECAST_N = 16)
//!   no-order-search  the v56 joker order (xMult jokers to the right, nothing around a copier) instead of v57's
//!                 search by sampled score (readiness::best_joker_order)
//!   no-card-order  v73: play cards where they sit (v74 moves the played cards to the front of the hand in the order
//!                 that scores most, decisions::best_card_order)
//!   tarot-measure  targeted tarots pick their cards by measurement (readiness::measured_plan) instead of
//!                 tarots::plan's card-value rule
//!   fc-order      the shop forecast's rollouts hold each option's jokers in v57's searched order (a bought joker
//!                 was appended on the right)
//!   early-jokers=N / early-ante=A  the shop's early slot fill (any joker the forecast rates above zero) runs while
//!                 the bot has fewer than N jokers, up to ante A (decisions::EARLY_JOKERS 4, EARLY_ANTE 3)
//!   planet-floor=N  the shop's planet rule (top hand's planet, else a Celestial pack) buys while $N stays (default
//!                 decisions::PLANET_FLOOR = 4)
//!   toss-plain    discard plans throw plain cards before enhanced, editioned or sealed ones (rank order otherwise)
//!   no-scorer-fix  v57's scorer: jokers read at their shown value even when the game updates them before the
//!                 hand scores (Obelisk, Green Joker, Ride the Bus), and a rightmost Blueprint copying the leftmost joker
//!   extra-chips   cards carry their permanent bonus chips (Hiker) into the bot's scorer and the rollouts' choices
//!   splash        with Splash held, the scorer counts every played card (it scored only the poker hand's cards)
//!   baseball-fix  Baseball Card's X1.5 applies at each Uncommon joker's place, after its effect (was all at once)
//!   pack-forecast  a pack's jokers go through the shop forecast (as $0 shop jokers) instead of the Picker's gain
//!   no-rollout-shop  v59's frozen-build forecast rollouts (v60: rollouts shop, simcore::rollout_shop)
//!   rollout-shop=F  the rollouts' joker floor: they buy the priciest affordable joker while $F stays (default 10)
//!   rollout-shop-first  rollouts take the first affordable joker in the shop (in effect random), not the priciest
//!   rollout-free-first  rollouts buy a free (tag) joker before the priciest one
//!   rollout-shop-nopolicy  rollouts shop but do not rebuild their play policy after buying a joker
//!   skip-forecast=A  up to ante A, skip-or-play at a Small/Big blind is decided by a forecast from the blind select
//!                 with the real tags (forecast::skip_forecast), not the static tag list
//!   skip-forecast-add=A  the static skips stay; up to ante A the skip forecast may add a skip for another tag
//!   boss-tag-skip=A+B  skip a Small/Big blind for a Boss Tag when the ante's boss is A or B (v72 default: Violet_Vessel)
//!   no-boss-tag-skip   v71: no Boss Tag skips
//!   no-acorn-order   v72: leave the jokers Amber Acorn shuffled where they land (v73 puts them back in the best order)
//!   no-round-order   v74: the searched joker order in the shop (and under Amber Acorn) only; v75 also at every round's start
//!   luchador=A       sell Luchador at a boss blind from ante A (the sale disables the boss; v75 default 8, no-luchador = v74)
//!   no-stone-fix    v76: Stone cards keep their rank and suit in the bot's card reads (v77 default: a Stone card has
//!                 neither, so rank and suit jokers (Scary Face, Odd Todd, Baron, ...) no longer count the card under it)
//!   ox-avoid        under The Ox, keep off the most played hand (it sets money to $0): a clearing play of another hand
//!                 comes first, and while nothing clears no play of it before the last hand
//!   disc-more       the preserve discard (cycle what the best play does not score, lowest first) also offered as only its
//!                 1..n-1 lowest cards, so the round search can weigh smaller discards
//!   soul-take=V     packs take The Soul (a Legendary joker; needs a free slot) at value V (the Picker's scale: Black
//!                 Hole 0.30, Judgement 0.10; v77 default SOUL_TAKE = 1); no-soul-take = v76, which never took it
//!   wraith-take=V   packs take Wraith (a Rare joker, money set to $0) at V - 0.01 x money (v77 default WRAITH_TAKE =
//!                 0.3); no-wraith-take = v76
//!   flip-shop=K     take the other side of the K-th shop decision with forecast numbers (a buy becomes the fallback
//!                 reroll/leave, a fallback the forecast's best item) and record it as a "flip" event; flip-rand=N picks
//!                 K in 1..N by a hash of the seed (and flip-salt=S). Paired with the unflipped game it measures one decision's real value
//!   item-margin=M   CodeJev's item buys (packs, shop tarots and spectrals) need the forecast's gain over skip > Z x se + M
//!                 blinds; item-se=Z sets Z (default 1; item-se-to=A only up to ante A). Paired flips: forced pack buys at a ~0 forecast lost 34/59
//!   tooth-trim      under The Tooth ($1 per card played), plays drop their unscored kicker cards
//!   arm-keep        under The Arm, a clearing play prefers a hand at level 1 (The Arm takes a level from any other)
//!   no-arm-fix      v76: plays under The Arm scored at the full level (v77 default: a level lower, as the game takes
//!                 the level before scoring)
//!   rollout-card-order  the forecasts' rollouts play cards in their best-scoring order too (when order can matter)
//!   skip-fc-from=F   the skip forecast acts only from ante F (with skip-forecast-add=8: at ante 8 only)
//!   play-now-ratio=R  CodeJev plays now only if the best play's estimate >= R x the best discard's modeled next
//!                 play (default codejev::PLAY_NOW_RATIO = 0.6 since v55; was 1)
//!   play-now-spare=R  the play-now ratio while discards left >= hands left (spare discards)
//!   boss-reroll=A+B  at blind select, reroll the ante's boss when it is one of these ("Violet_Vessel+The_Wall")
//!                 with Retcon, or Director's Cut once per ante, and $10 (sim view only: BalatroBot has no endpoint)
//!   strong-vouchers  the production rule in the lab: decisions::VOUCHERS marked strong are bought from money
//!                 above the interest floor (DecisionCfg::lab turns it off)
//!   buy-vouchers=A+B more vouchers treated as strong ("Blank+Clearance_Sale"; _ for a space)
//!   voucher-floor=F a strong voucher is bought while $F stays (default: the interest floor)
//!   ban-vouchers=A+B never buy these vouchers (v70 default: BAN_VOUCHERS; no-ban-vouchers = v69)
//!   ban-jokers=A+B never buy or take these jokers by name ("Popcorn+Ice_Cream")
//!   no-hand-mods  v75: hands classified without Four Fingers, Shortcut and Smeared Joker (v76 default: as the game does;
//!                 was the lab flag hand-mods)
//!   hand-mods     (v76 default) hands are classified with Four Fingers (4-card flushes and straights), Shortcut (straights
//!                 with one-rank gaps) and Smeared Joker (two suits), as the game does
//!   no-pareidolia-fix v70's scorer: face-card jokers only on J/Q/K even with Pareidolia (v71 fixed it)
//!   rs-depth2=M   the round search picks each sample's second move (play the best hand or the usual discard) by M
//!                 inner playouts of each on reshuffles of the cards not yet drawn (skipped under Bell, Hook, Crimson, Mouth/Eye);
//!                 rs-depth2-hl=H: only while at most H hands are left
//!   rs-paces=A+B  the round search plays each first move out under several continuation paces (play on when best x
//!                 hands left >= pace x chips needed; 1 = the usual rule) and counts the move with its best one
//!   slot-fill     the early slot fill (a joker beating nothing in the forecast) at any ante while a slot is open
//!   free-joker    buy a $0 joker whenever a joker slot is open
//!   clear-pick2   clear_pick also weighs Supernova, Space Joker, Midas Mask, Lucky Cat, glass and money
//!   money-tail=W  forecast rollouts score blinds cleared + W * BLINDS_PER_DOLLAR[ante] * money at their end
//!                 (rollouts never shop, so money and prices were worth nothing to the forecast)
//!   value-tail=W  forecast rollouts score blinds cleared + W * P(win) * blinds left at their end (v53: default
//!                 VALUE_TAIL, also in production; value-tail=0 turns it off)
//!                 (value_model.rs, learned from 5,000 lab games)
//!   win-bonus=W   a forecast rollout that wins the run counts W blinds more, an alive one W x value-tail x P(win)
//!                 (the forecast counts blinds cleared, while only a win counts)

use std::sync::OnceLock;

pub const PAIR_PLANET: f64 = 0.5;
pub const PAIR_SE: f64 = 1.0;
pub const PAIR_PLAY: f64 = 0.85;
/// v53: the forecasts' value tail by default (production and lab); `value-tail=0` turns it off.
pub const VALUE_TAIL: f64 = 0.5;
/// Jokers that pay for playing Pairs (or for repeating one hand, which Pair commitment does).
pub const PAIR_JOKERS: &[&str] = &["Jolly Joker", "Sly Joker", "The Duo", "Half Joker", "Supernova", "Card Sharp", "Spare Trousers", "Mad Joker", "Clever Joker"];

#[derive(Debug, Default)]
pub struct Exp {
    pub pair_planets: bool,
    pub pair_jokers: bool,
    pub pair_keep: bool,
    pub pair_play: bool,
    pub value_tail: f64,
    /// `power-bonus=W`: each forecast option scores + W x (log10 p75 power of its state - the skip option's), in blinds
    /// (value_model::power_log on the option applied, before any rollout; ~1 blind per 10x power mid-game by the power model)
    pub power_bonus: f64,
    /// `power-bonus-ante=A`: the power bonus only from ante A (default every ante)
    pub power_bonus_ante: i64,
    /// v61: through ante 6, a shop joker's forecast delta gains B x (its value - the sold joker's) blinds (B = JOKER_PRIOR;
    /// lab `joker-prior=B`, `no-joker-prior`), values from data/joker_values.json (lab: JOKER_PRIOR=<json> instead)
    pub joker_prior: f64,
    /// lab `joker-prior-from=A`: the joker prior only from ante A (v61: every ante through 6)
    pub joker_prior_from: i64,
    /// lab `joker-prior-to=A`: the joker prior through ante A (v61: 6)
    pub joker_prior_to: i64,
    /// lab `joker-prior-early-to=A`: the JOKER_PRIOR_EARLY table through ante A (default 3)
    pub joker_prior_early_to: i64,
    /// v62: the Picker's joker value (score gain, $1 = 0.01) gains P x the joker's learned value (floor 0.01); P = PACK_PRIOR
    /// (lab `pack-prior=P`, `no-pack-prior`)
    pub pack_prior: f64,
    /// `prior-sell`: swap sell candidates add the held joker with the lowest JOKER_PRIOR value
    pub prior_sell: bool,
    /// `prior-safe=K`: the joker prior x min(1, p_survive(option) / p_survive(skip))^K (horizon survival from the forecast)
    pub prior_safe: f64,
    /// `rollout-swap=M`: rollouts with full slots swap their least valued joker for one worth M more (simcore::ROLLOUT_SWAP)
    pub rollout_swap: Option<f64>,
    /// `rollout-shop-value`: rollouts buy the joker with the highest learned value (simcore::ROLLOUT_SHOP_VALUE)
    pub rollout_shop_value: bool,
    /// `rollout-last-discard`: rollouts may discard before a last hand that cannot clear (simcore::LAST_DISCARD)
    pub rollout_last_discard: bool,
    /// `rollout-easy=K`: rollout blind targets / K (simcore::ROLLOUT_EASY; 1 = off)
    pub rollout_easy: f64,
    /// `rollout-easy-to=A`: rollout-easy only for blinds at ante <= A (default every ante)
    pub rollout_easy_to: i32,
    /// v63: the joker prior also adds W x edition_value of the bought joker's edition (minus the sold one's)
    pub edition_prior: f64,
    /// `pack-edition=W`: pack picks also add W x edition_value of a joker's edition
    pub pack_edition: f64,
    /// `voucher-prior=W`: through ante 6 a voucher's forecast delta gains W x voucher_value
    pub voucher_prior: f64,
    /// v64 (`round-search=N`, `no-round-search`): in a round no play clears, take the first move most likely to clear
    /// the round over N shuffles of the draw pile (odds::round_search) when it beats the usual choice by
    /// `round-search-tol`
    pub round_search: usize,
    pub round_search_tol: f64,
    /// lab (`round-search-to=A`): only through ante A (default 99)
    pub round_search_to: i64,
    /// lab (`round-search-boss`): round search under The Eye and The Mouth too, tracking the types played
    pub round_search_boss: bool,
    /// lab (`round-search-extra`): the search's own discard (odds::sim_discard) joins the discard options
    pub round_search_extra: bool,
    /// lab `disc-more`: the preserve discard (keep the best play's scoring cards) also as its 1..n-1 lowest cards alone
    pub disc_more: bool,
    /// lab `flip-shop=K` (flip_rand false) / `flip-rand=N` (K = 1..N by seed hash): flip the K-th forecast shop decision
    pub flip_n: usize,
    pub flip_rand: bool,
    /// lab `flip-salt=S`: salts flip-rand's hash, so each salt flips another decision of the same seed
    pub flip_salt: i64,
    /// `fc-salt=S` (lab): salts the forecast rollouts' seeds (forecast::seed), to replay a run with other rollout luck
    pub fc_salt: i64,
    /// lab `item-margin=M` / `item-se=Z`: CodeJev's item buys (packs, shop tarots/spectrals) need d > Z x se + M
    pub item_margin: f64,
    pub item_se: Option<f64>,
    /// lab `item-se-to=A`: item-se applies only at antes <= A (later antes keep 1 SE)
    pub item_se_to: i64,
    /// lab `soul-take=V` / `wraith-take=V`: pack values for The Soul and Wraith (0: never taken, as v76)
    pub soul_take: f64,
    pub wraith_take: f64,
    /// lab (`round-search-z=K`): override when the searched move beats the usual one by K paired standard errors
    /// on the shared shuffles (instead of `round-search-tol`)
    pub round_search_z: Option<f64>,
    /// lab (`final-spend`): at ante 8 no interest floor and up to 10 rerolls a shop
    pub final_spend: bool,
    /// v65 (`no-dagger-last` turns it off): Ceremonial Dagger is kept rightmost (shop order and forecast rollouts)
    pub dagger_last: bool,
    /// lab (`planet-rule=none|shop`): no shop planet rule, or its shop planet without the Celestial packs
    pub planet_rule: Option<String>,
    /// v66 (`no-round-search-rnd` turns it off): the round search scores each simulated play with its own hands and
    /// discards left
    pub round_search_rnd: bool,
    /// lab (`round-search-played`): the round search's scorer also sees the hand types played earlier in the round
    pub round_search_played: bool,
    /// v67: the round search also runs under Cerulean Bell and The Hook, modelling them (`no-round-search-bell-hook` = v66)
    pub round_search_bell_hook: bool,
    /// `round-search-crimson`: the round search re-picks Crimson Heart's joker after each simulated play
    pub round_search_crimson: bool,
    /// `rs-oracle`: the round search sees the real draw order (a measurement of round play's ceiling, never a player)
    pub rs_oracle: bool,
    /// v68: Verdant Leaf's sale is the joker whose loss the round search minds least (`no-leaf-search` = v67)
    pub leaf_search: bool,
    /// v69: of the plays that clear, the one best for the scaling jokers held (decisions::play::clear_pick; `no-clear-pick` = v68)
    pub clear_pick: bool,
    /// lab `clear-pick2`: clear_pick also weighs Supernova, Space Joker, Midas Mask, Lucky Cat, glass breaks, then money
    pub clear_pick2: bool,
    /// lab `free-joker`: buy a $0 joker whenever a slot is open (decisions::shop)
    pub free_joker: bool,
    /// v70: never buy these vouchers (decisions::shop; `ban-vouchers=A+B` sets the list, `no-ban-vouchers` = v69)
    pub ban_vouchers: Option<String>,
    /// lab `ban-jokers=A+B`: never buy or take these jokers (decisions::shop, decisions::booster)
    pub ban_jokers: Option<String>,
    /// v71: the scorer treats every card as a face card while Pareidolia is held (jokers::build; `no-pareidolia-fix` = v70)
    pub pareidolia_fix: bool,
    /// v76 (`no-hand-mods` = v75): hands are classified with Four Fingers, Shortcut and Smeared Joker (jev_kernel::set_mods)
    pub hand_mods: bool,
    /// lab `slot-fill`: the early slot fill (a joker with a positive forecast delta) at any ante while a slot is open
    pub slot_fill: bool,
    /// lab `rs-paces=A+B`: the round search plays each first move out under these continuation paces (odds::round_search_full)
    pub rs_paces: Vec<f64>,
    /// lab `rs-depth2=M`: the round search picks each sample's second move (play vs discard) by M inner playouts each
    pub rs_depth2: usize,
    /// lab `rs-depth2-hl=H`: rs-depth2 only while at most H hands are left (default 99)
    pub rs_depth2_hl: i64,
    /// `rs-keep-straight`: the round search's simulated discard also keeps four ranks of a straight
    pub rs_keep_straight: bool,
    /// `win-bonus=W`: a forecast rollout that wins the run counts W more blinds, an alive one W x value-tail x p(win)
    pub win_bonus: f64,
    pub free_discard: bool,
    pub money_tail: f64,
    pub eye_plan: bool,
    pub late_floor: i64,
    pub skip_tags: Vec<String>,
    pub skip_min: i64,
    pub skip_max: Option<i64>,
    pub fc_bosses: Option<i64>,
    pub fc_n: Option<i64>,
    pub max_rerolls: Option<i64>,
    pub swap_sells: Option<usize>,
    pub synth: Option<usize>,
    pub planet_deals: Option<usize>,
    pub sure_se: Option<f64>,
    pub final_sure_se: Option<f64>,
    pub swap_se: Option<f64>,
    pub agent_dir: Option<String>,
    pub agent_timeout: f64,
    pub agent_from: i64,
    pub boss_reroll: Vec<String>,
    pub rollout_nodiscard: bool,
    pub rollout_discard2: usize,
    pub play_now_ratio: Option<f64>,
    pub play_now_spare: Option<f64>,
    pub rollout_behind: Option<f64>,
    pub discard_key: Option<String>,
    pub clear_margin: Option<f64>,
    pub clear_risky: Option<f64>,
    pub setup_play: Option<String>,
    pub cj_fc_n: Option<i64>,
    pub no_order_search: bool,
    /// v74: before a play, the played cards go to the front of the hand in their best-scoring order (`no-card-order` = v73)
    pub card_order: bool,
    pub arm_fix: bool,
    pub arm_keep: bool,
    pub ox_avoid: bool,
    pub stone_fix: bool,
    pub tooth_trim: bool,
    pub tarot_measure: bool,
    pub fc_order: bool,
    pub early_jokers: Option<i64>,
    pub early_ante: Option<i64>,
    pub planet_floor: Option<i64>,
    pub toss_plain: bool,
    pub no_scorer_fix: bool,
    pub extra_chips: bool,
    pub splash: bool,
    pub baseball_fix: bool,
    pub pack_forecast: bool,
    pub rollout_shop: Option<i32>,
    pub rollout_shop_policy: bool,
    pub rollout_shop_first: bool,
    pub skip_forecast: Option<i64>,
    pub skip_forecast_add: Option<i64>,
    /// lab `skip-fc-from=F`: the skip forecast (skip-forecast / skip-forecast-add) only from ante F (default 1)
    pub skip_fc_from: i64,
    /// v73: under Amber Acorn, rearrange the shuffled jokers to the searched best order in the round (`no-acorn-order` = v72)
    pub acorn_order: bool,
    /// v75: rearrange the jokers to the searched best order at every round's start, not only the shop (`no-round-order`)
    pub round_order: bool,
    /// lab `rollout-card-order`: the forecasts' rollouts play cards in their best-scoring order too (simcore::CARD_ORDER)
    pub rollout_card_order: bool,
    /// v75: sell Luchador at the first hand of a boss blind from ante A (default 8; its sale disables the boss; `no-luchador`)
    pub luchador: Option<i64>,
    /// v72: skip a Small/Big blind for a Boss Tag when this ante's boss is listed (default Violet Vessel; lab `boss-tag-skip=A+B`
    /// with `_` for spaces, `no-boss-tag-skip` = v71)
    pub boss_tag_skip: Vec<String>,
    pub rollout_free_first: bool,
    pub strong_vouchers: bool,
    pub buy_vouchers: Vec<String>,
    pub voucher_floor: Option<i64>,
}

/// Future blinds cleared per $1 held at the first shop of each ante (index = ante; 5,000 lab games, ridge
/// regression with build controls, docs/lab-lessons.md).
pub const BLINDS_PER_DOLLAR: [f64; 10] = [0.0, 0.105, 0.105, 0.071, 0.040, 0.041, 0.034, 0.023, 0.012, 0.0];

pub fn get() -> &'static Exp {
    static E: OnceLock<Exp> = OnceLock::new();
    E.get_or_init(|| {
        let s = std::env::var("JEVLAB_EXP").unwrap_or_default();
        let has = |f: &str| s.split(',').any(|x| x.trim() == f || (x.trim() == "pair" && f.starts_with("pair-")));
        let num = |f: &str| s.split(',').find_map(|x| x.trim().strip_prefix(f)?.strip_prefix('=')?.parse::<f64>().ok()).unwrap_or(0.0);
        let e = Exp { pair_planets: has("pair-planets"), pair_jokers: has("pair-jokers"), pair_keep: has("pair-keep"), pair_play: has("pair-play"),
              value_tail: s.split(',').find_map(|x| x.trim().strip_prefix("value-tail=")?.parse().ok()).unwrap_or(VALUE_TAIL), free_discard: has("free-discard"), money_tail: num("money-tail"), power_bonus: num("power-bonus"), power_bonus_ante: num("power-bonus-ante") as i64, joker_prior: s.split(',').find_map(|x| x.trim().strip_prefix("joker-prior=")?.parse().ok()).unwrap_or(if has("no-joker-prior") { 0.0 } else { JOKER_PRIOR }), pack_prior: s.split(',').find_map(|x| x.trim().strip_prefix("pack-prior=")?.parse().ok()).unwrap_or(if has("no-pack-prior") { 0.0 } else { PACK_PRIOR }), joker_prior_from: num("joker-prior-from") as i64, joker_prior_to: s.split(',').find_map(|x| x.trim().strip_prefix("joker-prior-to=")?.parse().ok()).unwrap_or(6), joker_prior_early_to: s.split(',').find_map(|x| x.trim().strip_prefix("joker-prior-early-to=")?.parse().ok()).unwrap_or(3), prior_sell: has("prior-sell"), prior_safe: num("prior-safe"), rollout_swap: s.split(',').find_map(|x| x.trim().strip_prefix("rollout-swap=")?.parse().ok()), rollout_shop_value: has("rollout-shop-value"), rollout_last_discard: has("rollout-last-discard"), rollout_easy: s.split(',').find_map(|x| x.trim().strip_prefix("rollout-easy=")?.parse().ok()).unwrap_or(1.0), pack_edition: num("pack-edition"), voucher_prior: num("voucher-prior"), round_search: s.split(',').find_map(|x| x.trim().strip_prefix("round-search=")?.parse().ok()).unwrap_or(if has("no-round-search") { 0 } else { ROUND_SEARCH }), round_search_boss: has("round-search-boss"), round_search_extra: has("round-search-extra"), disc_more: has("disc-more"), flip_n: s.split(',').find_map(|x| x.trim().strip_prefix("flip-shop=").or_else(|| x.trim().strip_prefix("flip-rand="))?.parse().ok()).unwrap_or(0), flip_rand: s.split(',').any(|x| x.trim().starts_with("flip-rand=")), flip_salt: num("flip-salt") as i64, fc_salt: num("fc-salt") as i64, item_margin: num("item-margin"), item_se: s.split(',').find_map(|x| x.trim().strip_prefix("item-se=")?.parse().ok()), item_se_to: s.split(',').find_map(|x| x.trim().strip_prefix("item-se-to=")?.parse().ok()).unwrap_or(99), soul_take: if has("no-soul-take") { 0.0 } else { s.split(',').find_map(|x| x.trim().strip_prefix("soul-take=")?.parse().ok()).unwrap_or(SOUL_TAKE) }, wraith_take: if has("no-wraith-take") { 0.0 } else { s.split(',').find_map(|x| x.trim().strip_prefix("wraith-take=")?.parse().ok()).unwrap_or(WRAITH_TAKE) }, final_spend: has("final-spend"), dagger_last: !has("no-dagger-last"), round_search_rnd: !has("no-round-search-rnd"), round_search_played: has("round-search-played"), round_search_bell_hook: !has("no-round-search-bell-hook"), round_search_crimson: has("round-search-crimson"), rs_oracle: has("rs-oracle"), leaf_search: !has("no-leaf-search"), clear_pick: !has("no-clear-pick"), clear_pick2: has("clear-pick2"), free_joker: has("free-joker"), ban_vouchers: s.split(',').find_map(|x| x.trim().strip_prefix("ban-vouchers=").map(str::to_string)).or_else(|| if has("no-ban-vouchers") { None } else { Some(BAN_VOUCHERS.to_string()) }), ban_jokers: s.split(',').find_map(|x| x.trim().strip_prefix("ban-jokers=").map(str::to_string)), pareidolia_fix: !has("no-pareidolia-fix"), hand_mods: !has("no-hand-mods"), slot_fill: has("slot-fill"), rs_depth2_hl: s.split(',').find_map(|x| x.trim().strip_prefix("rs-depth2-hl=")?.parse().ok()).unwrap_or(99), rs_depth2: s.split(',').find_map(|x| x.trim().strip_prefix("rs-depth2=")?.parse().ok()).unwrap_or(0), rs_paces: s.split(',').find_map(|x| x.trim().strip_prefix("rs-paces=")).map(|v| v.split('+').filter_map(|p| p.parse().ok()).collect()).unwrap_or_default(), rs_keep_straight: has("rs-keep-straight"), win_bonus: num("win-bonus"), planet_rule: s.split(',').find_map(|x| x.trim().strip_prefix("planet-rule=").map(str::to_string)), round_search_z: s.split(',').find_map(|x| x.trim().strip_prefix("round-search-z=")?.parse().ok()), round_search_to: s.split(',').find_map(|x| x.trim().strip_prefix("round-search-to=")?.parse().ok()).unwrap_or(99), round_search_tol: s.split(',').find_map(|x| x.trim().strip_prefix("round-search-tol=")?.parse().ok()).unwrap_or(ROUND_SEARCH_TOL), edition_prior: s.split(',').find_map(|x| x.trim().strip_prefix("edition-prior=")?.parse().ok()).unwrap_or(if has("no-edition-prior") { 0.0 } else { EDITION_PRIOR }), rollout_easy_to: s.split(',').find_map(|x| x.trim().strip_prefix("rollout-easy-to=")?.parse().ok()).unwrap_or(99), eye_plan: has("eye-plan"),
              late_floor: num("late-floor") as i64,
              skip_tags: s.split(',').find_map(|x| x.trim().strip_prefix("skip-tags=")).map_or(vec![], |v| v.split('+').map(|t| format!("{t} Tag")).collect()),
              skip_min: num("skip-min") as i64,
              skip_max: s.split(',').find_map(|x| x.trim().strip_prefix("skip-max=")?.parse().ok()),
              fc_bosses: s.split(',').find_map(|x| x.trim().strip_prefix("fc-bosses=")?.parse().ok()),
              fc_n: s.split(',').find_map(|x| x.trim().strip_prefix("fc-n=")?.parse().ok()),
              max_rerolls: s.split(',').find_map(|x| x.trim().strip_prefix("max-rerolls=")?.parse().ok()),
              swap_sells: s.split(',').find_map(|x| x.trim().strip_prefix("swap-sells=")?.parse().ok()),
              synth: s.split(',').find_map(|x| x.trim().strip_prefix("synth=")?.parse().ok()),
              planet_deals: s.split(',').find_map(|x| x.trim().strip_prefix("planet-deals=")?.parse().ok()),
              sure_se: s.split(',').find_map(|x| x.trim().strip_prefix("sure-se=")?.parse().ok()), final_sure_se: s.split(',').find_map(|x| x.trim().strip_prefix("final-sure-se=")?.parse().ok()), swap_se: s.split(',').find_map(|x| x.trim().strip_prefix("swap-se=")?.parse().ok()), agent_dir: s.split(',').find_map(|x| x.trim().strip_prefix("agent-dir=").map(str::to_string)), agent_timeout: s.split(',').find_map(|x| x.trim().strip_prefix("agent-timeout=")?.parse().ok()).unwrap_or(900.0), agent_from: s.split(',').find_map(|x| x.trim().strip_prefix("agent-from=")?.parse().ok()).unwrap_or(1),
              rollout_nodiscard: has("rollout-nodiscard"),
              rollout_discard2: num("rollout-discard2") as usize,
              play_now_ratio: s.split(',').find_map(|x| x.trim().strip_prefix("play-now-ratio=")?.parse().ok()),
              play_now_spare: s.split(',').find_map(|x| x.trim().strip_prefix("play-now-spare=")?.parse().ok()),
              rollout_behind: s.split(',').find_map(|x| x.trim().strip_prefix("rollout-behind=")?.parse().ok()),
              discard_key: s.split(',').find_map(|x| x.trim().strip_prefix("discard-key=")).map(String::from),
              clear_margin: s.split(',').find_map(|x| x.trim().strip_prefix("clear-margin=")?.parse().ok()),
              clear_risky: s.split(',').find_map(|x| x.trim().strip_prefix("clear-risky=")?.parse().ok()),
              setup_play: s.split(',').find_map(|x| x.trim().strip_prefix("setup-play=")).map(String::from),
              cj_fc_n: s.split(',').find_map(|x| x.trim().strip_prefix("cj-fc-n=")?.parse().ok()),
              no_order_search: has("no-order-search"),
              card_order: !has("no-card-order"),
              arm_fix: !has("no-arm-fix"),
              arm_keep: has("arm-keep"),
              ox_avoid: has("ox-avoid"),
              stone_fix: !has("no-stone-fix"),
              tooth_trim: has("tooth-trim"),
              tarot_measure: has("tarot-measure"),
              fc_order: has("fc-order"),
              early_jokers: s.split(',').find_map(|x| x.trim().strip_prefix("early-jokers=")?.parse().ok()),
              early_ante: s.split(',').find_map(|x| x.trim().strip_prefix("early-ante=")?.parse().ok()),
              planet_floor: s.split(',').find_map(|x| x.trim().strip_prefix("planet-floor=")?.parse().ok()),
              toss_plain: has("toss-plain"),
              no_scorer_fix: has("no-scorer-fix"),
              extra_chips: has("extra-chips"),
              splash: has("splash"),
              baseball_fix: has("baseball-fix"),
              pack_forecast: has("pack-forecast"),
              // v60: shopping rollouts with policy rebuilds by default; `no-rollout-shop` freezes the build again,
              // `rollout-shop-nopolicy` keeps the shopping without the rebuild
              rollout_shop_policy: !has("no-rollout-shop") && !has("rollout-shop-nopolicy"),
              rollout_shop_first: has("rollout-shop-first"),
              skip_forecast: s.split(',').find_map(|x| x.trim().strip_prefix("skip-forecast=")?.parse().ok()),
              skip_forecast_add: s.split(',').find_map(|x| x.trim().strip_prefix("skip-forecast-add=")?.parse().ok()),
              boss_tag_skip: s.split(',').find_map(|x| x.trim().strip_prefix("boss-tag-skip=")).map(|v| v.split('+').map(|n| n.replace('_', " ")).collect())
                  .unwrap_or_else(|| if has("no-boss-tag-skip") { vec![] } else { vec!["Violet Vessel".to_string()] }),
              acorn_order: !has("no-acorn-order"),
              round_order: !has("no-round-order"),
              rollout_card_order: has("rollout-card-order"),
              luchador: s.split(',').find_map(|x| x.trim().strip_prefix("luchador=")?.parse().ok()).or(if has("no-luchador") { None } else { Some(8) }),
              skip_fc_from: s.split(',').find_map(|x| x.trim().strip_prefix("skip-fc-from=")?.parse().ok()).unwrap_or(1),
              rollout_free_first: has("rollout-free-first"),
              rollout_shop: if has("no-rollout-shop") { None } else { Some(s.split(',').find_map(|x| x.trim().strip_prefix("rollout-shop=")?.parse().ok()).unwrap_or(10)) },
              boss_reroll: s.split(',').find_map(|x| x.trim().strip_prefix("boss-reroll=")).map_or(vec![], |v| v.split('+').map(|t| t.replace('_', " ")).collect()),
              strong_vouchers: has("strong-vouchers"),
              buy_vouchers: s.split(',').find_map(|x| x.trim().strip_prefix("buy-vouchers=")).map_or(vec![], |v| v.split('+').map(|t| t.replace('_', " ")).collect()),
              voucher_floor: s.split(',').find_map(|x| x.trim().strip_prefix("voucher-floor=")?.parse().ok()) };
        simcore::FREE_DISCARD.store(e.free_discard, std::sync::atomic::Ordering::Relaxed);
        simcore::NO_DISCARD.store(e.rollout_nodiscard, std::sync::atomic::Ordering::Relaxed);
        simcore::SMART_DISCARD.store(e.rollout_discard2, std::sync::atomic::Ordering::Relaxed);
        simcore::EXTRA_CHIPS.store(e.extra_chips, std::sync::atomic::Ordering::Relaxed);
        simcore::ROLLOUT_SHOP.store(e.rollout_shop.is_some(), std::sync::atomic::Ordering::Relaxed);
        simcore::ROLLOUT_SHOP_FIRST.store(e.rollout_shop_first, std::sync::atomic::Ordering::Relaxed);
        simcore::ROLLOUT_SHOP_VALUE.store(e.rollout_shop_value, std::sync::atomic::Ordering::Relaxed);
        simcore::LAST_DISCARD.store(e.rollout_last_discard, std::sync::atomic::Ordering::Relaxed);
        simcore::CARD_ORDER.store(e.rollout_card_order, std::sync::atomic::Ordering::Relaxed);
        simcore::ROLLOUT_EASY.store(e.rollout_easy.to_bits(), std::sync::atomic::Ordering::Relaxed);
        simcore::ROLLOUT_EASY_TO.store(e.rollout_easy_to, std::sync::atomic::Ordering::Relaxed);
        let _ = simcore::ROLLOUT_VALUE.set(joker_value);
        if has("fast-play") {
            FAST_PLAY.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        let _ = simcore::ROLLOUT_EDITION_VALUE.set(edition_value);
        simcore::ROLLOUT_SWAP.store(e.rollout_swap.unwrap_or(f64::NAN).to_bits(), std::sync::atomic::Ordering::Relaxed);
        simcore::FREE_FIRST.store(e.rollout_free_first, std::sync::atomic::Ordering::Relaxed);
        if let Some(f) = e.rollout_shop {
            simcore::ROLLOUT_SHOP_FLOOR.store(f, std::sync::atomic::Ordering::Relaxed);
        }
        if let Some(k) = e.rollout_behind {
            simcore::ROLLOUT_BEHIND.store(k.to_bits(), std::sync::atomic::Ordering::Relaxed);
        }
        e
    })
}

pub fn is_pair_joker(label: Option<&str>) -> bool {
    label.is_some_and(|l| PAIR_JOKERS.contains(&l))
}

/// Lab (`fast-play`; a forked copy under `JEVLAB_FORK`): rounds without the round search, with fewer samples for the joker
/// order (3, not 12) and the discard odds (12, not 32): the player that finishes a run many times.
pub static FAST_PLAY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn fast_play() -> bool {
    FAST_PLAY.load(std::sync::atomic::Ordering::Relaxed)
}

/// v61: the joker prior's weight, in blinds per unit of learned value.
pub const JOKER_PRIOR: f64 = 1.0;
/// v77: the pack Picker's values for The Soul and Wraith (v76: 0, never taken)
pub const SOUL_TAKE: f64 = 1.0;
pub const WRAITH_TAKE: f64 = 0.3;
/// v62: pack picks value a joker at its score gain + PACK_PRIOR x its learned value (lab `pack-prior=P`, `no-pack-prior`)
pub const PACK_PRIOR: f64 = 1.0;
/// v63: the shop joker prior also adds the joker edition's learned value (edition_value) x EDITION_PRIOR (lab
/// `edition-prior=W`, `no-edition-prior`)
pub const EDITION_PRIOR: f64 = 1.0;
/// v64: shuffles per first move in odds::round_search, and how much more often the searched move must clear
pub const ROUND_SEARCH: usize = 128;
pub const ROUND_SEARCH_TOL: f64 = 0.1;
/// v70: vouchers the forecast overrated (bought in ~11% of games, which then won less): never bought
pub const BAN_VOUCHERS: &str = "Hone+Telescope+Director's_Cut+Crystal_Ball+Reroll_Surplus+Planet_Merchant";

/// v61: a joker's learned value (data/joker_values.json: the logit of winning when held at ante 5's first shop, from
/// 2,000 v60 lab games, docs/samples/cloud-lab/joker-study/jval.py; clipped to [-1, 1.5]); 0 for a joker it does not
/// list. Lab: JOKER_PRIOR=<file> loads another table.
pub fn joker_value(key: &str) -> f64 {
    static T: std::sync::OnceLock<std::collections::HashMap<String, f64>> = std::sync::OnceLock::new();
    let t = T.get_or_init(|| {
        let text = match std::env::var("JOKER_PRIOR") {
            Ok(p) => std::fs::read_to_string(&p).expect("JOKER_PRIOR file"),
            Err(_) => include_str!("../data/joker_values.json").to_string(),
        };
        serde_json::from_str(&text).expect("joker values json")
    });
    t.get(key).cloned().unwrap_or(0.0)
}

/// Lab (`JOKER_PRIOR_EARLY=<json>`, through ante `joker-prior-early-to=A`, default 3): the joker prior's value in early
/// shops from a table measured at an earlier ante (economy jokers pay off as money, which the ante-5 model holds fixed);
/// falls back to joker_value for jokers it does not list.
pub fn joker_value_at(key: &str, ante: i64) -> f64 {
    static T: std::sync::OnceLock<std::collections::HashMap<String, f64>> = std::sync::OnceLock::new();
    let t = T.get_or_init(|| match std::env::var("JOKER_PRIOR_EARLY") {
        Ok(p) => serde_json::from_str(&std::fs::read_to_string(&p).expect("JOKER_PRIOR_EARLY file")).expect("JOKER_PRIOR_EARLY json"),
        Err(_) => Default::default(),
    });
    if ante <= get().joker_prior_early_to {
        if let Some(v) = t.get(key) {
            return *v;
        }
    }
    joker_value(key)
}

/// v63: a joker edition's learned value (logit of winning per joker at ante 5 with power, money and
/// joker values held fixed; docs/samples/cloud-lab/beyond/vouch.py on ~17,000 v61/v62 games).
pub fn edition_value(e: &str) -> f64 {
    match e {
        "NEGATIVE" => 0.62,
        "POLYCHROME" => 0.41,
        "FOIL" => 0.21,
        "HOLO" => 0.08,
        _ => 0.0,
    }
}

/// Lab (`voucher-prior=W`): a voucher's learned value (logit of winning when owned at ante 5, with power, money, jokers
/// and joker values held fixed; docs/samples/cloud-lab/beyond/vouch.py, |z| > 2 only).
pub fn voucher_value(k: &str) -> f64 {
    match k {
        "v_grabber" => 0.62,
        "v_nacho_tong" => 0.75,
        "v_palette" => 0.58,
        "v_paint_brush" => 0.33,
        "v_overstock_norm" => 0.33,
        "v_hone" => 0.25,
        "v_wasteful" => 0.19,
        "v_seed_money" => 0.18,
        "v_magic_trick" => -0.36,
        _ => 0.0,
    }
}

/// Lab (`JOKER_PAIRS=<json {"j_a|j_b": v}>`, keys sorted): the pair term of two held jokers (0 when unlisted or no file).
pub fn joker_pair(a: &str, b: &str) -> f64 {
    static T: std::sync::OnceLock<std::collections::HashMap<String, f64>> = std::sync::OnceLock::new();
    let t = T.get_or_init(|| match std::env::var("JOKER_PAIRS") {
        Ok(p) => serde_json::from_str(&std::fs::read_to_string(&p).expect("JOKER_PAIRS file")).expect("JOKER_PAIRS json"),
        Err(_) => Default::default(),
    });
    if t.is_empty() {
        return 0.0;
    }
    let k = if a <= b { format!("{a}|{b}") } else { format!("{b}|{a}") };
    t.get(&k).cloned().unwrap_or(0.0)
}

/// lab `ban-jokers`: is this joker label on the list ('_' for a space)?
pub fn banned_joker(label: &str) -> bool {
    get().ban_jokers.as_deref().is_some_and(|b| b.split('+').any(|n| n.replace('_', " ") == label))
}
