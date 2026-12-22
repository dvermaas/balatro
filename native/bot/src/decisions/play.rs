//! Port of src/decisions.py lines 158-452 (except 181-199, which are in mod.rs): the hand handler and
//! its helpers. Plays are Python dicts, kept as `serde_json::Value` objects (the helpers add keys such
//! as "outlook"). See docs/port-handoff/decisions.md.
//!
//! Scorers and boss restrictions are real `jokers::Scorer` / `hands::BossAllow` values passed to hands.rs
//! as `ScorerArg::Jokers` / `Allowed::Boss`, so the kernel runs exactly when Python's native path does.

use super::{deck_remaining, instr, levels as levels_of, play as do_play, NEAR_PACE};
use crate::build;
use crate::gs::{self, area, cards_of};
use crate::hands::{
    card_info, classify, describe, discard_candidates, play_candidates, Allowed, Info, Levels, ScorerArg,
};
use crate::jev_bot::{choice_q_map, item_desc, noul_q, JevBot, Stop};
use crate::jokers::{self, Rnd, Scorer};
use crate::odds::{self, DrawCount};
use crate::prompts::{GAME_RULES, PLAY_NOW_CRITERIA};
use crate::strategy;
use pycompat::fmt::pyround_int;
use serde_json::{json, Map, Value};
use std::collections::HashSet;

// decisions.py 200-231 live in hands.rs; re-exported under their hands.rs names.
#[allow(unused_imports)]
pub(crate) use crate::hands::{BossAllow, _boss_allows, _boss_levels};

// decisions.py 158-159; v56: only where the estimate is uncertain
pub(crate) const CLEAR_MARGIN: f64 = 1.1;
pub(crate) const PLAY_NOW_UNDER_PACE: f64 = 0.85;

// decisions.py 257-262
pub(crate) const PLAY_FORECAST_BOSSES: &[&str] = &[
    "Small Blind", "Big Blind", "The Water", "The Goad", "The Club", "The Head",
    "The Window", "The Plant", "The Psychic", "The Eye", "The Mouth", "The Flint",
    "The Needle", "The Serpent", "The Wall", "The Manacle", "Violet Vessel",
];

// decisions.py 162-163
pub(crate) fn clears(p: &Value, info: &Value, margin: f64) -> bool {
    gs::num(gs::get(p, "estimate")) >= gs::num(gs::get(info, "chips_still_needed")) * margin
}

/// `info["chips_needed_per_remaining_hand"] or 1`
fn pace_of(info: &Value) -> i64 {
    let v = gs::get(info, "chips_needed_per_remaining_hand");
    if gs::truthy(v) { gs::int(v) } else { 1 }
}

fn strs(v: &Value) -> Vec<&str> {
    gs::list(v).iter().map(gs::s).collect()
}

// decisions.py 166-178
pub(crate) fn play_obj(p: &Value, info: &Value, margin: f64) -> Value {
    let pace = pace_of(info);
    let est = gs::int(gs::get(p, "estimate"));
    let mut obj = Map::new();
    obj.insert("hand".into(), gs::get(p, "hand").clone());
    obj.insert("scoring_cards".into(), gs::get(p, "scoring").clone());
    obj.insert("also_played".into(), gs::get(p, "kicked").clone());
    obj.insert("estimated_score".into(), gs::get(p, "estimate").clone());
    obj.insert("share_of_pace".into(), json!(format!("{}%", pyround_int(100.0 * est as f64 / pace.max(1) as f64))));
    obj.insert("clears_blind_alone".into(), json!(clears(p, info, margin)));
    if gs::d(p).contains_key("outlook") {
        obj.insert("next_hand_outlook".into(), gs::get(p, "outlook").clone());
    }
    if gs::truthy(gs::get(p, "setup")) {
        obj.insert("setup".into(), gs::get(p, "setup").clone());
    }
    Value::Object(obj)
}

use super::shop::discard_obj;

fn idx_list(v: &Value) -> Vec<usize> {
    gs::list(v).iter().map(|x| x.as_u64().expect("card index") as usize).collect()
}

// decisions.py 232-254. Returns the discard-plan dict.
pub(crate) fn preserve_discard(hand: &[Value], play: &Value, scorer: &Scorer, max_discard: usize) -> Value {
    let infos: Vec<Info> = hand.iter().map(card_info).collect();
    let combo = idx_list(gs::get(play, "cards"));
    let sel: Vec<Info> = combo.iter().map(|&i| infos[i].clone()).collect();
    let (_, sc) = classify(&sel);
    let scoring: HashSet<usize> = sc.iter().map(|&p| combo[p]).collect();
    let estimate = gs::int(gs::get(play, "estimate"));
    let mut toss: Vec<usize> = Vec::new();
    for i in 0..infos.len() {
        if scoring.contains(&i) {
            continue;
        }
        let mut remaining: Vec<Info> = infos[..i].to_vec();
        remaining.extend_from_slice(&infos[i + 1..]);
        let sub: Vec<usize> = combo.iter().filter(|&&p| p != i).map(|&p| if p > i { p - 1 } else { p }).collect();
        let subinfos: Vec<Info> = sub.iter().map(|&p| remaining[p].clone()).collect();
        let (sub_name, sub_sc) = classify(&subinfos);
        if scorer.call(&remaining, &sub, sub_name, &sub_sc) >= estimate {
            toss.push(i);
        }
    }
    // "23456789TJQKA".find(rank or ""): "" -> 0, unknown -> -1
    let find = |i: usize| -> i64 {
        let r = infos[i].rank.as_deref().unwrap_or("");
        "23456789TJQKA".find(r).map_or(-1, |p| p as i64)
    };
    toss.sort_by_key(|&i| (!infos[i].debuff, find(i)));
    toss.truncate(max_discard);
    json!({"label": "Keep current scoring cards and useful held cards; cycle the rest",
           "cards": toss, "tossed": toss.iter().map(|&i| describe(&hand[i])).collect::<Vec<_>>(),
           "goal": ["preserve", Value::Null]})
}

/// `{**levels, name: {**h, "played": +1, "played_this_round": +1}}`
fn next_levels_of(levels: &Levels, name: &str) -> Levels {
    let mut h = gs::d(levels.get(name).unwrap_or(&Value::Null)).clone();
    let bump = |h: &Map<String, Value>, k: &str| -> Value {
        let v = gs::mget(h, k);
        json!((if gs::truthy(v) { gs::int(v) } else { 0 }) + 1)
    };
    let (a, b) = (bump(&h, "played"), bump(&h, "played_this_round"));
    h.insert("played".into(), a);
    h.insert("played_this_round".into(), b);
    let mut out = levels.clone();
    out.insert(name.to_string(), Value::Object(h));
    out
}

// decisions.py 264-332. Returns the (possibly extended) list of plays.
#[allow(clippy::too_many_arguments)]
pub(crate) fn setup_plays(
    gs_: &Value, hand: &[Value], plays: &[Value], levels: &Levels, scorer: &Scorer, allowed: &BossAllow,
    info: &Value, margin: f64,
) -> Vec<Value> {
    let blind = gs::get(info, "blind");
    let hands_left = gs::num(gs::get(info, "hands_left"));
    if (gs::truthy(gs::get(info, "discards_left")) && gs::num(gs::get(info, "discards_left")) > 0.0)
        || hands_left < 2.0
        || !blind.as_str().map_or(false, |b| PLAY_FORECAST_BOSSES.contains(&b))
        || hand.len() > 10
        || (blind.as_str() == Some("The Serpent") && hand.len() > 8)
        || cards_of(gs_, "cards").is_empty()
        || !jokers::play_forecast_supported(gs_)
    {
        return plays.to_vec();
    }
    let infos: Vec<Info> = hand.iter().map(card_info).collect();
    if hand.iter().zip(&infos).any(|(c, i)| {
        (i.rank_truthy().is_none() && !i.enh_is("STONE")) || gs::truthy(gs::get(gs::get(c, "state"), "hidden"))
    }) {
        return plays.to_vec();
    }
    let mut candidates: Vec<Value> = plays.to_vec();
    let mut seen: Vec<Vec<usize>> = plays.iter().map(|p| { let mut c = idx_list(gs::get(p, "cards")); c.sort(); c.dedup(); c }).collect();
    let hl = gs::mget(area(gs_, "hand"), "highlighted_limit");
    let cap = 5.min(if gs::truthy(hl) { gs::int(hl) } else { 5 }) as usize;
    for plan in discard_candidates(hand, cap) {
        let mut combo = plan.cards.clone();
        combo.sort(); // preserve the live hand's scoring order
        let mut key = combo.clone();
        key.dedup();
        if seen.contains(&key) {
            continue;
        }
        let sel: Vec<Info> = combo.iter().map(|&i| infos[i].clone()).collect();
        let (name, sc) = classify(&sel);
        if !allowed.call(&combo, name) {
            continue;
        }
        let scoring: HashSet<usize> = sc.iter().map(|&i| combo[i]).collect();
        candidates.push(json!({
            "hand": name, "cards": combo,
            "estimate": scorer.call(&infos, &combo, name, &sc),
            "scoring": combo.iter().filter(|i| scoring.contains(i)).map(|&i| describe(&hand[i])).collect::<Vec<_>>(),
            "kicked": combo.iter().filter(|i| !scoring.contains(i)).map(|&i| describe(&hand[i])).collect::<Vec<_>>(),
            "setup": format!("Use a hand to cycle cards: {}", plan.label),
        }));
        seen.push(key);
    }
    if candidates.len() == plays.len() {
        return plays.to_vec();
    }
    let deck: Vec<Info> = cards_of(gs_, "cards").iter().map(card_info).collect();
    let rnd = gs::get(gs_, "round");
    let mut next_round = gs::d(rnd).clone();
    next_round.insert("hands_left".into(), json!(gs::int(gs::get(info, "hands_left")) - 1));
    let hp = gs::mget(gs::d(rnd), "hands_played");
    next_round.insert("hands_played".into(), json!((if gs::truthy(hp) { gs::int(hp) } else { 0 }) + 1));
    let next_round = Value::Object(next_round);
    let ls = gs::mget(area(gs_, "hand"), "limit");
    let hand_size = if gs::truthy(ls) { gs::int(ls) } else { hand.len() as i64 };
    let blind_name = blind.as_str().unwrap_or("").to_string();
    let serpent = blind_name == "The Serpent";
    let need_base = gs::num(gs::get(info, "chips_still_needed")) * margin;
    for p in candidates.iter_mut() {
        let name = gs::get(p, "hand").as_str().expect("hand").to_string();
        let next_levels = next_levels_of(levels, &name);
        let next_allowed = BossAllow::new(&next_levels, &blind_name);
        let factory = |_played: &[Info], drawn: usize| -> Scorer {
            Scorer::new(next_levels.clone(), jokers::after_play(gs_, drawn as i64), Rnd::from_value(&next_round))
        };
        let est = gs::int(gs::get(p, "estimate"));
        let mut forecast = vec![json!({"cards": gs::get(p, "cards")})];
        let need = (need_base - est as f64).max(0.0);
        let draw_count = |n: usize| -> i64 { if serpent { 3 } else { (hand_size - hand.len() as i64 + n as i64).max(0) } };
        odds::forecast(&mut forecast, &infos, &deck, &factory, Allowed::Boss(&next_allowed), need, 0.0,
            DrawCount::Func(&draw_count), 32);
        let f = &forecast[0];
        let (exp, low) = (gs::int(gs::get(f, "expected_score")), gs::int(gs::get(f, "low_score")));
        let pc = idx_list(gs::get(p, "cards"));
        let keeps: Vec<String> = (0..hand.len()).filter(|i| !pc.contains(i)).map(|i| describe(&hand[i])).collect();
        let outlook = json!({
            "average_next_play": exp,
            "average_two_play_total": est + exp,
            "poor_draw_two_play_total": est + low,
            "poor_draw_definition": "20th percentile, not a guaranteed minimum",
            "chance_two_plays_clear": format!("{}%", pyround_int(100.0 * gs::num(gs::get(f, "chance_to_clear")))),
            "keeps": keeps,
            "cards_drawn": gs::get(f, "drawn"),
            "basis": format!("{} {} unordered draws; best modeled next play, not a full-round win probability",
                gs::int(gs::get(f, "samples")),
                if gs::truthy(gs::get(f, "exact_draws")) { "all possible" } else { "sampled" }),
        });
        p.as_object_mut().unwrap().insert("outlook".into(), outlook);
    }
    // Keep the immediate-score ordering and all original plays; show numerical rankings to JEV.
    let key = |p: &Value| -> (i64, i64) {
        let o = gs::get(p, "outlook");
        (gs::int(gs::get(o, "average_two_play_total")), gs::int(gs::get(o, "poor_draw_two_play_total")))
    };
    let mut order: Vec<usize> = (0..candidates.len()).collect();
    order.sort_by(|&a, &b| key(&candidates[b]).cmp(&key(&candidates[a]))); // stable reverse
    for (rank, &i) in order.iter().enumerate() {
        let o = candidates[i].get_mut("outlook").unwrap().as_object_mut().unwrap();
        o.insert("rank_by_two_play_average".into(), json!(rank + 1));
    }
    candidates
}

/// max(d, key=d.get) over an ordered (key, prob) list: the first maximum.
fn argmax(m: &[(String, f64)]) -> String {
    let mut best = &m[0];
    for e in &m[1..] {
        if e.1 > best.1 {
            best = e;
        }
    }
    best.0.clone()
}

fn probs_of(a: &Value) -> Vec<(String, f64)> {
    gs::d(gs::get(a, "probabilities")).iter().map(|(k, v)| (k.clone(), gs::num(v))).collect()
}

/// decisions.py 335-452 `selecting_hand(bot, gs)`.
const LEAF_KEEP: &[&str] = &["Troubadour", "Juggler", "Turtle Bean", "Merry Andy", "Burglar", "Drunkard", "Mr. Bones", "Chicot"];

// decisions.py 339-363
/// v30: Verdant Leaf debuffs every card until a joker is sold; sell the joker whose loss on recent
/// hands is smallest (eternal and Negative ones kept) before the first play. False if not applicable.
fn _leaf_sale(bot: &mut JevBot, gs_: &Value, boss: &str, hand: &[Value]) -> bool {
    if boss != "Verdant Leaf" || !hand.iter().any(|c| card_info(c).debuff) {
        return false;
    }
    let key = json!([gs::get(gs_, "seed"), gs::get(gs_, "ante_num"), gs::get(gs_, "round_num")]);
    if bot._leaf_failed == key {
        return false;
    }
    let js = cards_of(gs_, "jokers");
    // v38: the bait bought for this boss goes first
    if let Some(j) = js.iter().position(|c| !bot._leaf_bait.is_null() && gs::get(c, "id") == &bot._leaf_bait) {
        let label = gs::get(&js[j], "label").as_str().unwrap_or("None").to_string();
        bot.emit("auto", json!({"question": "move", "choice": "sell_joker", "desc": format!("sell {label}"),
            "reason": "Verdant Leaf: sell the bait joker bought for it"}));
        bot._leaf_bait = Value::Null;
        if bot.act("sell", Some(&json!({"joker": j}))).is_err() {
            bot._leaf_failed = key;
            return false;
        }
        return true;
    }
    // hand size and hands don't show in measured scores: sell those last (TIXQA7PH sold Troubadour)
    let keep: HashSet<usize> = (0..js.len()).filter(|&j| gs::get(&js[j], "label").as_str().is_some_and(|l| LEAF_KEEP.contains(&l))).collect();
    if crate::experiment::get().leaf_search {
        if let Some((j, p, p0)) = leaf_search_pick(gs_, js, &keep) {
            let label = gs::get(&js[j], "label").as_str().unwrap_or("None").to_string();
            bot.emit("auto", json!({"question": "move", "choice": "sell_joker", "desc": format!("sell {label}"),
                "reason": format!("Verdant Leaf: the round search clears {:.0}% after this sale (worst sale {:.0}%)", 100.0 * p, 100.0 * p0)}));
            if bot.act("sell", Some(&json!({"joker": j}))).is_err() {
                bot._leaf_failed = key;
                return false;
            }
            return true;
        }
    }
    let recent = super::recent(bot, gs_);
    let mut weak: Vec<usize> = super::shop::weakest_jokers(gs_, &recent, js.len()).difference(&keep).copied().collect();
    if weak.is_empty() {
        weak = super::shop::weakest_jokers(gs_, &recent, 1).into_iter().collect();
    }
    weak.sort();
    if weak.is_empty() {
        return false;
    }
    let mut best: Option<(f64, f64, usize)> = None;
    for &k in &weak {
        let loss = -jokers::gain(gs_, &recent, None, Some(k), None).unwrap_or(0.0);
        let sell = gs::num(gs::d(gs::get(&js[k], "cost")).get("sell").unwrap_or(&Value::Null));
        let cand = (loss, sell, k);
        if best.map_or(true, |b| cand.0 < b.0 || (cand.0 == b.0 && (cand.1 < b.1 || (cand.1 == b.1 && cand.2 < b.2)))) {
            best = Some(cand);
        }
    }
    let j = best.unwrap().2;
    let label = gs::get(&js[j], "label").as_str().unwrap_or("None").to_string();
    bot.emit("auto", json!({"question": "move", "choice": "sell_joker", "desc": format!("sell {label}"),
        "reason": "Verdant Leaf: every card stays debuffed until a joker is sold"}));
    if bot.act("sell", Some(&json!({"joker": j}))).is_err() {
        bot._leaf_failed = key; // the API refused: play on with the debuff
        return false;
    }
    true
}

macro_rules! rx {
    ($p:expr) => {{
        static R: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
        R.get_or_init(|| regex::Regex::new($p).expect("valid regex"))
    }};
}

/// v69: of the plays that clear the blind, the one that is best for the scaling jokers held: first no
/// reset (Obelisk on the most played hand, Ride the Bus on a scoring face card), then the most growth (Runner on a
/// straight, Spare Trousers on two pair, Square Joker on 4 cards, Hiker per scoring card, Wee Joker per scoring 2,
/// To Do List's hand), then the highest estimate.
fn clear_pick<'a>(gs_: &Value, plays: &'a [Value], info: &Value, margin: f64) -> Option<&'a Value> {
    let js = cards_of(gs_, "jokers");
    let live = |k: &str| js.iter().filter(|c| gs::get(c, "key").as_str() == Some(k) && !gs::truthy(gs::mget(gs::d(gs::get(c, "state")), "debuff"))).collect::<Vec<_>>();
    let eff = |c: &Value| gs::s(gs::mget(gs::d(gs::get(c, "value")), "effect")).to_string();
    let current = |c: &Value, re: &regex::Regex| re.captures(&eff(c)).and_then(|m| m[1].parse::<f64>().ok()).unwrap_or(0.0);
    let obelisk = live("j_obelisk").iter().any(|c| current(c, rx!(r"Currently X(\d+(?:\.\d+)?)")) > 1.0);
    let bus = live("j_ride_the_bus").iter().any(|c| current(c, rx!(r"Currently \+(\d+)")) > 0.0);
    let n = |k: &str| live(k).len() as f64;
    let (runner, trousers, square, hiker, wee) = (n("j_runner"), n("j_trousers"), n("j_square"), n("j_hiker"), n("j_wee"));
    let todo: Vec<String> = live("j_todo_list").iter().filter_map(|c| rx!(r"poker hand is a (.+?),").captures(&eff(c)).map(|m| m[1].to_string())).collect();
    let hands = gs::d(gs::get(gs_, "hands"));
    let played = |h: &str| gs::num(gs::mget(gs::d(hands.get(h).unwrap_or(&Value::Null)), "played"));
    let x2 = crate::experiment::get().clear_pick2;
    let arm = crate::experiment::get().arm_keep && gs::get(info, "blind").as_str() == Some("The Arm");
    let (supernova, space, midas, lucky_cat, glass_joker) = if x2 {
        (n("j_supernova"), n("j_space"), n("j_midas_mask"), n("j_lucky_cat"), n("j_glass"))
    } else {
        (0.0, 0.0, 0.0, 0.0, 0.0)
    };
    let (rough_gem, business, ticket) = if x2 { (n("j_rough_gem"), n("j_business"), n("j_ticket")) } else { (0.0, 0.0, 0.0) };
    let held = cards_of(gs_, "hand");
    let key = |p: &Value| -> (i32, f64, f64) {
        let h = gs::s(gs::get(p, "hand"));
        let scoring: Vec<String> = gs::list(gs::get(p, "scoring")).iter().map(|x| gs::s(x).to_string()).collect();
        // lab clear-pick2: the played cards split into scoring and kicked (both lists keep the play's order)
        let mut money = 0.0;
        let mut x2grow = 0.0;
        if x2 {
            let mut si = 0;
            for i in idx_list(gs::get(p, "cards")) {
                let Some(c) = held.get(i) else { continue };
                let ci = card_info(c);
                let scores = si < scoring.len() && crate::hands::describe(c) == scoring[si];
                if scores {
                    si += 1;
                }
                if ci.enh_is("GOLD") { money -= 3.0; } // held at the end of the round it pays $3
                if ci.seal.as_deref() == Some("BLUE") { money -= 3.0; } // held at the end it makes a planet
                if !scores || ci.debuff {
                    continue;
                }
                let face = matches!(ci.rank.as_deref(), Some("J" | "Q" | "K"));
                if ci.seal.as_deref() == Some("GOLD") { money += 3.0; }
                if ci.enh_is("GOLD") { money += 4.0 * ticket; }
                if ci.enh_is("LUCKY") { money += 20.0 / 15.0; x2grow += 0.2 * 0.25 * lucky_cat; }
                if ci.suit.as_deref() == Some("D") { money += rough_gem; }
                if face { money += business; x2grow += 0.5 * midas; }
                if ci.enh_is("GLASS") && glass_joker == 0.0 { x2grow -= 1.0; } // 1 in 4 breaks
            }
            if hands.keys().all(|o| o == h || played(o) < played(h) + 1.0) {
                x2grow += supernova + 0.25 * space; // the most played hand is the one that comes back
            }
        }
        let mut resets = 0;
        if obelisk && hands.keys().all(|o| o == h || played(o) < played(h) + 1.0) {
            resets += 1;
        }
        if bus && scoring.iter().any(|c| c.starts_with("Jack") || c.starts_with("Queen") || c.starts_with("King")) {
            resets += 1;
        }
        if arm && gs::int(gs::mget(gs::d(hands.get(h).unwrap_or(&Value::Null)), "level")) > 1 {
            resets += 1; // lab arm-keep: The Arm takes a level from this hand for good
        }
        let mut grow = 0.0;
        if h.contains("Straight") { grow += runner; }
        if matches!(h, "Two Pair" | "Full House") { grow += 2.0 * trousers; }
        if gs::list(gs::get(p, "cards")).len() == 4 { grow += square; }
        grow += hiker * 0.2 * scoring.len() as f64;
        grow += wee * scoring.iter().filter(|c| c.starts_with("2 ")).count() as f64;
        if todo.iter().any(|t| t == h) { grow += 1.0; }
        (-resets, grow + x2grow, money)
    };
    let mut best: Option<(&Value, (i32, f64, f64))> = None;
    for p in plays.iter().filter(|p| clears(p, info, margin)) {
        let k = key(p);
        if best.map_or(true, |(_, b)| k.0 > b.0 || (k.0 == b.0 && (k.1 > b.1 || (k.1 == b.1 && k.2 > b.2)))) {
            best = Some((p, k)); // plays come by estimate, so ties keep the highest
        }
    }
    best.map(|(p, _)| p)
}

/// v68: Verdant Leaf is the last boss, so sell the joker whose sale leaves the round most likely
/// cleared: for each sellable joker (eternal and LEAF_KEEP ones kept), the round search from the undebuffed hand
/// with that joker gone (first move: the best play or the search's own discard). Some((joker, P(clear), worst P)).
fn leaf_search_pick(gs_: &Value, js: &[Value], keep: &HashSet<usize>) -> Option<(usize, f64, f64)> {
    let cands: Vec<usize> = (0..js.len())
        .filter(|&j| !keep.contains(&j) && !gs::truthy(gs::mget(gs::d(gs::get(&js[j], "modifier")), "eternal")))
        .collect();
    if cands.len() < 2 {
        return None;
    }
    let info = super::round_info(gs_);
    let undebuffed = |c: &Value| {
        let mut i = card_info(c);
        i.debuff = false;
        i
    };
    let hand: Vec<Info> = cards_of(gs_, "hand").iter().map(undebuffed).collect();
    let deck: Vec<Info> = cards_of(gs_, "cards").iter().map(undebuffed).collect();
    let levels: Levels = gs::d(gs::get(gs_, "hands")).clone();
    let hl = gs::num(gs::get(&info, "hands_left")) as i64;
    let dl = gs::num(gs::get(&info, "discards_left")) as i64;
    let lim = gs::mget(area(gs_, "hand"), "highlighted_limit");
    let cap = if gs::truthy(lim) { gs::int(lim) } else { 5 } as usize;
    let ls = gs::mget(area(gs_, "hand"), "limit");
    let hand_size = if gs::truthy(ls) { gs::int(ls) as usize } else { hand.len() };
    let st = odds::RoundState { hand: &hand, deck: &deck, need: gs::num(gs::get(&info, "chips_still_needed")), hands_left: hl,
        discards_left: dl, hand_size, cap, serpent: false, bell: false, hook: false, crimson_live: vec![], crimson_prev: None, known_order: false };
    let allow = BossAllow::new(&levels, "");
    let samples = crate::experiment::get().round_search.max(32);
    let mut best: Option<(f64, usize)> = None;
    let mut worst = 1.0f64;
    for &k in &cands {
        let rest: Vec<Value> = js.iter().enumerate().filter(|(i, _)| *i != k).map(|(_, c)| c.clone()).collect();
        let jb = jokers::build(gs_, Some(&rest));
        let grid: Vec<Vec<Scorer>> = (0..=hl.max(0)).map(|h| (0..=dl.max(0)).map(|d| Scorer::new(levels.clone(), jb.clone(),
            Rnd { hands_left: (h as f64).max(1.0), discards_left: d as f64 })).collect()).collect();
        let sc = &grid[hl.max(0) as usize][dl.max(0) as usize];
        let (s, name, cards) = crate::hands::best_play_cards(&hand, ScorerArg::Jokers(sc), Allowed::Boss(&allow));
        let mut acts = vec![odds::RootAct::Play(cards.clone(), s, name.to_string())];
        if dl > 0 {
            let d = odds::sim_discard(&hand, &cards, name, cap);
            if !d.is_empty() {
                acts.push(odds::RootAct::Discard(d));
            }
        }
        let hits = odds::round_search_full(&acts, &st, sc, Some(&grid), None, None, &allow, false, samples);
        let p = hits.iter().map(|h| h.iter().filter(|&&x| x).count() as f64 / samples as f64).fold(0.0, f64::max);
        worst = worst.min(p);
        if best.map_or(true, |b| p > b.0) {
            best = Some((p, k));
        }
    }
    best.map(|(p, k)| (k, p, worst))
}

pub fn selecting_hand(bot: &mut JevBot, gs_: &Value) -> Result<(), Stop> {
    let hand = cards_of(gs_, "hand");
    let info = super::round_info(gs_);
    let boss = gs::get(&info, "blind").as_str().unwrap_or("").to_string();
    if _leaf_sale(bot, gs_, &boss, hand) {
        return Ok(());
    }
    let rnd = gs::get(gs_, "round");
    let js = crate::prof::time("sh.jokers_build", || jokers::build(gs_, None));
    let mut base_levels = gs::d(gs::get(gs_, "hands")).clone();
    if boss == "The Mouth" {
        // v40: The Mouth scores only the round's first hand type, but every played type (even one that scored 0)
        // counts as played this round: remember the first one and keep only it as "played" for the play rules.
        let round_key = json!([gs::get(gs_, "seed"), gs::get(gs_, "ante_num"), gs::get(gs_, "round_num")]);
        let played: Vec<String> = base_levels.iter().filter(|(_, h)| gs::truthy(gs::get(h, "played_this_round"))).map(|(n, _)| n.clone()).collect();
        let locked = bot._mouth_lock.as_array().filter(|a| a.len() == 4 && json!(a[..3]) == round_key).map(|a| gs::s(&a[3]).to_string());
        let lock = match locked {
            Some(l) => Some(l),
            None if played.len() == 1 => {
                bot._mouth_lock = json!([round_key[0], round_key[1], round_key[2], played[0]]);
                Some(played[0].clone())
            }
            None => None,
        };
        if let Some(lock) = lock {
            for (n, h) in base_levels.iter_mut() {
                if *n != lock {
                    if let Some(m) = h.as_object_mut() {
                        m.insert("played_this_round".into(), json!(0));
                    }
                }
            }
        }
    }
    let base_levels = &base_levels;
    let levels = _boss_levels(base_levels, &boss);
    let infos: Vec<Info> = hand.iter().map(card_info).collect();
    let scorer = Scorer::new(levels.clone(), js.clone(), Rnd::from_value(rnd));
    let mut allowed = BossAllow::new(base_levels, &boss);
    allowed.forced = hand.iter().position(|c| gs::truthy(gs::get(gs::get(c, "state"), "forced")));
    let mut plays: Vec<Value> = crate::prof::time("sh.play_candidates", || play_candidates(hand, &levels, 8, ScorerArg::Jokers(&scorer), Allowed::Boss(&allowed)))
        .iter().map(|p| p.to_json()).collect();
    if plays.is_empty() {
        // Nothing scores under Eye/Mouth yet: a play may still cycle cards, but cannot be a sure clear.
        plays = play_candidates(hand, &levels, 8, ScorerArg::Jokers(&scorer), Allowed::None).iter().map(|p| {
            let mut v = p.to_json();
            v.as_object_mut().unwrap().insert("estimate".into(), json!(0));
            v
        }).collect();
    }
    if crate::experiment::get().pair_play && !plays.is_empty() {
        // lab: JEVLAB_EXP=pair-play plays a Pair scoring within PAIR_PLAY of the best play
        let top = gs::num(gs::get(&plays[0], "estimate"));
        if let Some(i) = plays.iter().position(|p| gs::get(p, "hand").as_str() == Some("Pair")
            && gs::num(gs::get(p, "estimate")) >= crate::experiment::PAIR_PLAY * top)
        {
            let p = plays.remove(i);
            plays.insert(0, p);
        }
    }
    // v56: the margin only covers estimates that can be wrong (a random or unmodelled joker, a Lucky card); the
    // rest are exact, and a 10% margin there passed up plays that clear for a discard, even on the last hand
    let risky = !jokers::unmodelled(&js).is_empty()
        || js.iter().any(|j| matches!(j.label.as_deref(), Some("Misprint") | Some("Bloodstone")))
        || infos.iter().any(|i| i.enh_is("LUCKY"));
    let e = crate::experiment::get();
    if crate::experiment::get().card_order && !js.is_empty() {
        // lab (`card-order`): each play's estimate in its best card order (the play reorders the hand to match)
        for p in plays.iter_mut() {
            let cards = idx_list(gs::get(p, "cards"));
            // scale the estimate by the reorder's gain, so boss rules already in it (a banned hand's 0) stay
            let est = gs::int(gs::get(p, "estimate"));
            if let Some((base, best, _)) = super::card_order_scored(gs_, hand, &cards) {
                if est > 0 && base > 0 && best > base {
                    p.as_object_mut().unwrap().insert("estimate".into(), json!((est as f64 * best as f64 / base as f64) as i64));
                }
            }
        }
        plays.sort_by(|a, b| gs::int(gs::get(b, "estimate")).cmp(&gs::int(gs::get(a, "estimate"))));
    }
    let margin = if js.is_empty() {
        1.0
    } else if risky {
        e.clear_risky.unwrap_or(CLEAR_MARGIN)
    } else {
        e.clear_margin.unwrap_or(1.0)
    };
    if e.tooth_trim && boss == "The Tooth" {
        // lab (`tooth-trim`): The Tooth takes $1 per played card, so a play keeps only the cards that score (discards cycle for free)
        for p in plays.iter_mut() {
            let scoring: Vec<String> = gs::list(gs::get(p, "scoring")).iter().map(|x| gs::s(x).to_string()).collect();
            let mut si = 0;
            let mut keep = Vec::new();
            for i in idx_list(gs::get(p, "cards")) {
                if si < scoring.len() && hand.get(i).map(describe).as_deref() == Some(scoring[si].as_str()) {
                    si += 1;
                    keep.push(i);
                }
            }
            if si == scoring.len() && !keep.is_empty() {
                let o = p.as_object_mut().unwrap();
                o.insert("cards".into(), json!(keep));
                o.insert("kicked".into(), json!([]));
            }
        }
    }
    if e.ox_avoid && boss == "The Ox" && gs::int(gs::get(gs_, "money")) > 0 {
        // lab (`ox-avoid`): playing the most played hand (fixed when the last boss round ended; ties go to the weakest
        // hand, as rumbot measured) sets money to $0. The count now stands in for that snapshot.
        let mut ox: Option<(&str, i64)> = None;
        for h in ["High Card", "Pair", "Two Pair", "Three of a Kind", "Straight", "Flush", "Full House", "Four of a Kind",
                  "Straight Flush", "Five of a Kind", "Flush House", "Flush Five"] {
            let n = gs::int(gs::mget(gs::d(base_levels.get(h).unwrap_or(&Value::Null)), "played"));
            if ox.map_or(true, |(_, b)| n > b) {
                ox = Some((h, n));
            }
        }
        if let Some((oxh, _)) = ox {
            let other = |p: &Value| gs::s(gs::get(p, "hand")) != oxh;
            let any_clear = plays.iter().any(|p| clears(p, &info, margin));
            let other_clear = plays.iter().any(|p| other(p) && clears(p, &info, margin));
            if other_clear || (!any_clear && gs::num(gs::get(&info, "hands_left")) > 1.0) {
                let keep: Vec<Value> = plays.iter().filter(|p| other(p)).cloned().collect();
                if !keep.is_empty() {
                    plays = keep;
                }
            }
        }
    }
    let clearing = if crate::experiment::get().clear_pick { clear_pick(gs_, &plays, &info, margin) } else { plays.iter().find(|p| clears(p, &info, margin)) };
    if let Some(c) = clearing {
        let desc = format!("{} ({}) clears the blind", gs::s(gs::get(c, "hand")), gs::int(gs::get(c, "estimate")));
        let cards = idx_list(gs::get(c, "cards"));
        bot.emit("forced", json!({"question": "move", "choice": "play_1", "desc": desc}));
        do_play(bot, gs_, hand, &cards)?;
        return Ok(());
    }
    if boss == "The Mouth" && plays.len() > 1
        && !base_levels.values().any(|h| gs::truthy(gs::get(h, "played_this_round")))
    {
        // v41: the first play locks The Mouth's hand type for the round. Value each type in our plays as its
        // best play now + (hands left - 1) x its expected best score in a fresh deal from the deck (sampled
        // from the draw pile as a multiset, canonically sorted: order-free), and lead with the best type.
        let hl = gs::num(gs::get(&info, "hands_left"));
        let mut deck: Vec<Info> = cards_of(gs_, "cards").iter().map(card_info).collect();
        deck.sort_by_key(|i| (i.suit.clone(), i.rank.clone(), i.enh.clone(), i.edition.clone()));
        let size = hand.len().min(deck.len());
        if hl > 1.0 && size > 0 {
            let mut rng = pycompat::Random::new_str("MOUTH");
            let deals: Vec<Vec<Info>> = (0..16).map(|_| rng.sample_indices(deck.len(), size).into_iter().map(|i| deck[i].clone()).collect()).collect();
            let mut seen: Vec<String> = Vec::new();
            let mut best: Option<(f64, usize)> = None;
            for (pi, p) in plays.iter().enumerate() {
                let t = gs::s(gs::get(p, "hand")).to_string();
                if seen.contains(&t) {
                    continue;
                }
                seen.push(t.clone());
                let only = |_c: &[usize], n: &str| n == t;
                let e: f64 = deals.iter().map(|d| crate::hands::best_score(d, ScorerArg::Jokers(&scorer), Allowed::Func(&only)) as f64).sum::<f64>() / deals.len() as f64;
                let v = gs::num(gs::get(p, "estimate")) + (hl - 1.0) * e;
                if best.map_or(true, |b| v > b.0) {
                    best = Some((v, pi));
                }
            }
            if let Some((_, pi)) = best.filter(|b| b.1 != 0) {
                let p = plays.remove(pi);
                plays.insert(0, p);
            }
        }
    }
    if crate::experiment::get().eye_plan && boss == "The Eye" && plays.len() > 1 {
        // lab: The Eye bans repeating a hand type this round. Value each type in our plays as its best play now +
        // (hands left - 1) x the expected best score of a fresh deal without that type (and without the types
        // already played), so a type that is hard to make again is used while we hold it.
        let hl = gs::num(gs::get(&info, "hands_left"));
        let mut deck: Vec<Info> = cards_of(gs_, "cards").iter().map(card_info).collect();
        deck.sort_by_key(|i| (i.suit.clone(), i.rank.clone(), i.enh.clone(), i.edition.clone()));
        let size = hand.len().min(deck.len());
        if hl > 1.0 && size > 0 {
            let mut rng = pycompat::Random::new_str("EYE");
            let deals: Vec<Vec<Info>> = (0..16).map(|_| rng.sample_indices(deck.len(), size).into_iter().map(|i| deck[i].clone()).collect()).collect();
            let used: Vec<String> = base_levels.iter().filter(|(_, h)| gs::truthy(gs::get(h, "played_this_round"))).map(|(n, _)| n.clone()).collect();
            let mut seen: Vec<String> = Vec::new();
            let mut best: Option<(f64, usize)> = None;
            for (pi, p) in plays.iter().enumerate() {
                let t = gs::s(gs::get(p, "hand")).to_string();
                if seen.contains(&t) {
                    continue;
                }
                seen.push(t.clone());
                let rest = |_c: &[usize], n: &str| n != t && !used.iter().any(|u| u == n);
                let e: f64 = deals.iter().map(|d| crate::hands::best_score(d, ScorerArg::Jokers(&scorer), Allowed::Func(&rest)) as f64).sum::<f64>() / deals.len() as f64;
                let v = gs::num(gs::get(p, "estimate")) + (hl - 1.0) * e;
                if best.map_or(true, |b| v > b.0) {
                    best = Some((v, pi));
                }
            }
            if let Some((_, pi)) = best.filter(|b| b.1 != 0) {
                let p = plays.remove(pi);
                plays.insert(0, p);
            }
        }
    }
    // v39: The Serpent tops the hand up with exactly 3 cards after any play or discard, whatever room there
    // is, so a one-card discard grows the hand by 2. Until a play clears, discard the lowest card outside
    // the best play.
    let dl = gs::num(gs::get(&info, "discards_left"));
    if boss == "The Serpent" && dl > 0.0 {
        let keep = idx_list(gs::get(&plays[0], "cards"));
        let forced = allowed.forced;
        let infos_k: Vec<jev_kernel::Card> = infos.iter().map(crate::picker::kernel_card).collect();
        if let Some(p) = (0..hand.len()).filter(|p| !keep.contains(p) && Some(*p) != forced).min_by_key(|&p| (simcore::rv(&infos_k[p]), p)) {
            bot.emit("auto", json!({"question": "move", "choice": "serpent_discard", "desc": format!("discard {}", describe(&hand[p])),
                "reason": "The Serpent draws 3 after a discard: a one-card discard grows the hand by 2"}));
            bot.act("discard", Some(&json!({"cards": [p]})))?;
            return Ok(());
        }
    }

    let plays = crate::prof::time("sh.setup_plays", || setup_plays(gs_, hand, &plays, &levels, &scorer, &allowed, &info, margin));
    let hl = gs::mget(area(gs_, "hand"), "highlighted_limit");
    let cap = if gs::truthy(hl) { gs::int(hl) } else { 5 } as usize;
    let discards_left = gs::get(&info, "discards_left");
    let hands_left = gs::num(gs::get(&info, "hands_left"));
    let mut discards: Vec<Value> = if gs::truthy(discards_left) && gs::num(discards_left) > 0.0 {
        crate::prof::time("sh.discard_cands", || discard_candidates(hand, cap)).iter().map(|d| d.to_json()).collect()
    } else {
        vec![]
    };
    let b = crate::prof::time("sh.build_decide", || build::decide(gs_));
    let est0 = gs::int(gs::get(&plays[0], "estimate"));
    let pace_v = gs::get(&info, "chips_needed_per_remaining_hand");
    let pace_f = if gs::truthy(pace_v) { gs::num(pace_v) } else { 0.0 };
    if !discards.is_empty() {
        let preserve = crate::prof::time("sh.preserve", || preserve_discard(hand, &plays[0], &scorer, cap));
        let pc: HashSet<usize> = idx_list(gs::get(&preserve, "cards")).into_iter().collect();
        if !pc.is_empty()
            && discards.iter().all(|d| idx_list(gs::get(d, "cards")).into_iter().collect::<HashSet<_>>() != pc)
        {
            discards.push(preserve.clone());
        }
        if crate::experiment::get().disc_more {
            // lab (`disc-more`): the preserve toss list cut to its k lowest cards, k = 1..n-1
            let base = idx_list(gs::get(&preserve, "cards"));
            for k in 1..base.len() {
                let toss: Vec<usize> = base[..k].to_vec();
                let ts: HashSet<usize> = toss.iter().copied().collect();
                if discards.iter().all(|d| idx_list(gs::get(d, "cards")).into_iter().collect::<HashSet<_>>() != ts) {
                    discards.push(json!({"label": format!("Keep current scoring cards; cycle only the {k} lowest of the rest"),
                        "cards": toss, "tossed": toss.iter().map(|&i| describe(&hand[i])).collect::<Vec<_>>(), "goal": ["preserve", Value::Null]}));
                }
            }
        }
        if crate::experiment::get().round_search_extra {
            // lab (`round-search-extra`): the round search's own discard as one more option
            let toss = odds::sim_discard(&infos, &idx_list(gs::get(&plays[0], "cards")), gs::s(gs::get(&plays[0], "hand")), cap);
            let ts: HashSet<usize> = toss.iter().copied().collect();
            if !ts.is_empty() && discards.iter().all(|d| idx_list(gs::get(d, "cards")).into_iter().collect::<HashSet<_>>() != ts) {
                discards.push(json!({"label": "Keep the best play (or a four-card flush); cycle the rest, lowest first",
                    "cards": toss, "tossed": toss.iter().map(|&i| describe(&hand[i])).collect::<Vec<_>>(), "goal": ["preserve", Value::Null]}));
            }
        }
        let mut next_round = gs::d(rnd).clone();
        let dl = gs::mget(gs::d(rnd), "discards_left");
        next_round.insert("discards_left".into(),
            json!((if gs::truthy(dl) { gs::int(dl) } else { 0 } - 1).max(0)));
        let next_round = Value::Object(next_round);
        let factory = |tossed: &[Info], drawn: usize| -> Scorer {
            let t: Vec<Value> = tossed.iter().map(|i| i.to_json()).collect();
            Scorer::new(levels.clone(), jokers::after_discard(gs_, &t, drawn as i64), Rnd::from_value(&next_round))
        };
        let ls = gs::mget(area(gs_, "hand"), "limit");
        let hand_size = if gs::truthy(ls) { gs::int(ls) } else { hand.len() as i64 };
        let serpent = boss == "The Serpent";
        let draw_count = |n: usize| -> i64 { if serpent { 3 } else { (hand_size - hand.len() as i64 + n as i64).max(0) } };
        let deck: Vec<Info> = cards_of(gs_, "cards").iter().map(card_info).collect();
        crate::prof::time("sh.odds_forecast", || odds::forecast(&mut discards, &infos, &deck, &factory, Allowed::Boss(&allowed),
            gs::num(gs::get(&info, "chips_still_needed")) * margin, pace_f, DrawCount::Func(&draw_count), if crate::experiment::fast_play() { 12 } else { 32 }));
        for d in discards.iter_mut() {
            let fits = build::fits(gs::get(d, "goal"), &b);
            let e = gs::num(gs::get(d, "expected_score"));
            let gain = pyround_int(100.0 * (e / est0.max(1) as f64 - 1.0));
            let o = d.as_object_mut().unwrap();
            o.insert("fits_build".into(), json!(fits));
            o.insert("gain_percent".into(), json!(gain));
        }
        // Order the alternatives by measured survival value, not suit enumeration or build preference.
        let dkey = crate::experiment::get().discard_key.as_deref();
        let key = |d: &Value| -> (f64, f64) {
            let (c, e) = (gs::num(gs::get(d, "chance_to_clear")), gs::num(gs::get(d, "expected_score")));
            match dkey {
                // lab (`discard-key=pace`): with hands to spare, the discard most likely to make pace next play
                Some("pace") if hands_left > 1.0 => (gs::num(gs::get(d, "chance_to_meet_pace")), e),
                // lab (`discard-key=low`): the best poor draw (20th percentile), then the mean
                Some("low") if hands_left > 1.0 => (gs::num(gs::get(d, "low_score")), e),
                _ if hands_left <= 1.0 => (c, e),
                _ => (e, c),
            }
        };
        discards.sort_by(|x, y| key(y).partial_cmp(&key(x)).unwrap()); // reverse=True, stable
    }

    let play_opts: Vec<(String, &Value)> = plays.iter().enumerate().map(|(n, p)| (format!("play_{}", n + 1), p)).collect();
    let disc_opts: Vec<(String, &Value)> = discards.iter().enumerate().map(|(n, d)| (format!("discard_{}", n + 1), d)).collect();
    let mains = strategy::main_hands(gs_, 2);
    let hand_names: HashSet<String> = plays.iter().map(|p| gs::s(gs::get(p, "hand")).to_string()).collect();
    let mut state = Map::new();
    state.insert("game_rules".into(), json!(GAME_RULES));
    state.insert("round".into(), info.clone());
    state.insert("jokers".into(), json!(cards_of(gs_, "jokers").iter().map(|c| item_desc(c, Some(&mains))).collect::<Vec<_>>()));
    state.insert("hand_levels".into(), levels_of(gs_, &hand_names));
    state.insert("cards_in_hand".into(), json!(hand.iter().map(describe).collect::<Vec<_>>()));
    state.insert("deck_remaining".into(), deck_remaining(gs_));
    state.insert("strongest_play".into(), play_obj(&plays[0], &info, margin));
    state.insert("best_draw_by_measurement".into(), if discards.is_empty() { Value::Null } else { discard_obj(&discards[0]) });
    state.insert("our_build".into(), json!(build::describe(&b)));
    let unm = jokers::unmodelled(&js);
    if !unm.is_empty() {
        state.insert("jokers_not_in_estimates".into(), json!(unm));
    }
    let state = Value::Object(state);
    let mut questions = Map::new();
    if play_opts.len() > 1 {
        let mut ins = instr("best_play").to_string();
        if gs::d(&plays[0]).contains_key("outlook") {
            ins.push_str(instr("setup_play"));
        }
        let crit: Map<String, Value> = play_opts.iter().map(|(k, p)| (k.clone(), play_obj(p, &info, margin))).collect();
        questions.insert("best_play".into(), choice_q_map(&ins, crit));
    }
    if !disc_opts.is_empty() {
        let crit: Map<String, Value> = PLAY_NOW_CRITERIA.iter().map(|(k, v)| (k.to_string(), json!(v))).collect();
        questions.insert("play_now".into(), noul_q(instr("play_now"), Value::Object(crit)));
        if disc_opts.len() > 1 {
            let crit: Map<String, Value> = disc_opts.iter().map(|(k, d)| (k.clone(), discard_obj(d))).collect();
            questions.insert("best_discard".into(), choice_q_map(instr("best_discard"), crit));
        }
    }
    if questions.is_empty() {
        bot.emit("forced", json!({"question": "move", "choice": "play_1", "desc": gs::get(&plays[0], "hand")}));
        do_play(bot, gs_, hand, &idx_list(gs::get(&plays[0], "cards")))?;
        return Ok(());
    }

    let (answers, meta) = crate::prof::time("sh.query", || bot.query(gs_, &state, &questions))?;
    let p_play = answers.get("play_now").map_or(1.0, |a| gs::num(gs::get(a, "noul")));
    let pp: Vec<(String, f64)> = match answers.get("best_play") {
        Some(a) => probs_of(a),
        None => vec![("play_1".to_string(), 1.0)],
    };
    let dp: Vec<(String, f64)> = match answers.get("best_discard") {
        Some(a) => probs_of(a),
        None if !disc_opts.is_empty() => vec![("discard_1".to_string(), 1.0)],
        None => vec![],
    };
    let lookup = |m: &[(String, f64)], k: &str| -> f64 { m.iter().find(|e| e.0 == k).map_or(0.0, |e| e.1) };
    let mut probs = Map::new();
    for (k, _) in &play_opts {
        probs.insert(k.clone(), json!(p_play * lookup(&pp, k)));
    }
    for (k, _) in &disc_opts {
        probs.insert(k.clone(), json!((1.0 - p_play) * lookup(&dp, k)));
    }
    // Jev's play_now leans yes (0.5-0.8) even far below pace, and v7 lost ante 1 with discards unused.
    // Below pace with hands to spare, discards are free: only play when Jev is clearly sure.
    // On the last hand a play that can't clear loses anyway, so dig with the discards first (The Needle).
    let est_f = est0 as f64;
    let under_pace = est_f < pace_f;
    let pace = pace_f;
    let spare = (if gs::truthy(discards_left) { gs::num(discards_left) } else { 0.0 }) >= hands_left;
    let payoff = discards.iter().map(|d| gs::int(gs::get(d, "expected_score"))).fold(0, i64::max);
    let near_no_gain = est_f >= NEAR_PACE * pace && !spare && (payoff as f64) < 1.2 * est_f;
    let bar = if !disc_opts.is_empty() && hands_left <= 1.0 {
        1.01
    } else if under_pace && near_no_gain {
        0.5 // close to pace, discards scarce and no plan clearly better: let Jev decide normally
    } else if under_pace {
        PLAY_NOW_UNDER_PACE
    } else {
        0.5
    };
    let mut best = if p_play >= bar { argmax(&pp) } else { argmax(&dp) };
    let rs = if crate::experiment::fast_play() { 0 } else { crate::experiment::get().round_search };
    let mut oracle_cards: Option<Vec<usize>> = None; // lab (`rs-oracle`): a clearing discard outside the usual options
    if rs > 0 && gs::int(gs::get(gs_, "ante_num")) <= crate::experiment::get().round_search_to && (crate::experiment::get().round_search_bell_hook || !matches!(boss.as_str(), "Cerulean Bell" | "The Hook"))
        && (crate::experiment::get().round_search_boss || !matches!(boss.as_str(), "The Mouth" | "The Eye")) && play_opts.len() + disc_opts.len() > 1 {
        // v64: play each first move out to the end of the round on shuffled draws (not under The Mouth and The Eye
        // unless `round-search-boss`; v67: Cerulean Bell's forced card and The Hook's random discards are modelled)
        let deck: Vec<Info> = cards_of(gs_, "cards").iter().map(card_info).collect();
        let ls = gs::mget(area(gs_, "hand"), "limit");
        let hand_size = if gs::truthy(ls) { gs::int(ls) as usize } else { hand.len() };
        let st = odds::RoundState { hand: &infos, deck: &deck, need: gs::num(gs::get(&info, "chips_still_needed")) * margin,
            hands_left: hands_left as i64, discards_left: if disc_opts.is_empty() { 0 } else { dl as i64 }, hand_size, cap,
            serpent: boss == "The Serpent", bell: boss == "Cerulean Bell", hook: boss == "The Hook", crimson_live: vec![], crimson_prev: None, known_order: false };
        // lab (`round-search-crimson`): Crimson Heart disables a random other joker after each play; with exactly one
        // joker debuffed now (the one it holds), each later simulated play is scored with its pick instead
        let jcards: Vec<Value> = cards_of(gs_, "jokers").to_vec();
        let debuffed: Vec<usize> = (0..jcards.len()).filter(|&i| gs::truthy(gs::mget(gs::d(gs::get(&jcards[i], "state")), "debuff"))).collect();
        let mut st = st;
        if crate::experiment::get().round_search_crimson && boss == "Crimson Heart" && debuffed.len() == 1 && jcards.len() > 1 {
            st.crimson_live = (0..jcards.len()).collect();
            st.crimson_prev = Some(debuffed[0]);
        }
        let cmake = |h: i64, d: i64, j: usize| -> Scorer {
            let cs: Vec<Value> = jcards.iter().enumerate().map(|(i, c)| {
                let mut c = c.clone();
                if let Some(o) = c.as_object_mut() {
                    let mut stt = gs::d(o.get("state").unwrap_or(&Value::Null)).clone();
                    stt.insert("debuff".into(), json!(i == j));
                    o.insert("state".into(), Value::Object(stt));
                }
                c
            }).collect();
            Scorer::new(levels.clone(), jokers::build(gs_, Some(&cs)), Rnd { hands_left: (h as f64).max(1.0), discards_left: d as f64 })
        };
        let cm: Option<&dyn Fn(i64, i64, usize) -> Scorer> = if st.crimson_live.is_empty() { None } else { Some(&cmake) };
        let keys: Vec<&String> = play_opts.iter().map(|(k, _)| k).chain(disc_opts.iter().map(|(k, _)| k)).collect();
        let acts: Vec<odds::RootAct> = play_opts.iter().map(|(_, p)| odds::RootAct::Play(idx_list(gs::get(p, "cards")), gs::int(gs::get(p, "estimate")), gs::s(gs::get(p, "hand")).to_string()))
            .chain(disc_opts.iter().map(|(_, d)| odds::RootAct::Discard(idx_list(gs::get(d, "cards"))))).collect();
        // v66: a scorer per hands and discards left
        let grid: Option<Vec<Vec<Scorer>>> = crate::experiment::get().round_search_rnd.then(|| {
            (0..=st.hands_left.max(0)).map(|h| (0..=st.discards_left.max(0)).map(|d| Scorer::new(levels.clone(), js.clone(),
                Rnd { hands_left: (h as f64).max(1.0), discards_left: d as f64 })).collect()).collect()
        });
        // lab (`round-search-played`): the scorer also sees the hand types played earlier in the simulated round
        let make = |h: i64, d: i64, mask: u32| -> Scorer {
            let mut lv = levels.clone();
            for (i, n) in jev_kernel::HAND_NAMES.iter().enumerate() {
                if mask & (1 << i) != 0 {
                    if let Some(o) = lv.get_mut(*n).and_then(|v| v.as_object_mut()) {
                        let p = o.get("played").map_or(0, gs::int);
                        o.insert("played".into(), json!(p + 1));
                        o.insert("played_this_round".into(), json!(1));
                    }
                }
            }
            Scorer::new(lv, js.clone(), Rnd { hands_left: (h as f64).max(1.0), discards_left: d as f64 })
        };
        let mk: Option<&dyn Fn(i64, i64, u32) -> Scorer> = if crate::experiment::get().round_search_played { Some(&make) } else { None };
        let hits = crate::prof::time("sh.round_search", || odds::round_search_full(&acts, &st, &scorer, grid.as_deref(), mk, cm, &allowed, crate::experiment::get().round_search_boss, rs));
        let pr: Vec<f64> = hits.iter().map(|h| h.iter().filter(|&&x| x).count() as f64 / rs as f64).collect();
        if let Some(cur) = keys.iter().position(|k| **k == best) {
            let bi = (0..pr.len()).fold(0, |b, i| if pr[i] > pr[b] { i } else { b });
            let better = match crate::experiment::get().round_search_z {
                // lab (`round-search-z=K`): a paired test on the shared shuffles instead of the fixed bar
                Some(k) => {
                    let (b, c) = hits[bi].iter().zip(&hits[cur]).fold((0, 0), |(b, c), (x, y)| (b + (*x && !*y) as i32, c + (!*x && *y) as i32));
                    b > c && (b - c) as f64 > k * ((b + c) as f64).sqrt()
                }
                None => pr[bi] > pr[cur] + crate::experiment::get().round_search_tol,
            };
            if better {
                bot.emit("auto", json!({"question": "move", "choice": keys[bi], "desc": format!("round search: {} clears {:.0}% vs {} {:.0}%",
                    keys[bi], 100.0 * pr[bi], best, 100.0 * pr[cur])}));
                best = keys[bi].clone();
            }
        }
        if crate::experiment::get().rs_oracle {
            // lab (`rs-oracle`, a measurement only): with the coming cards known, every discard of up to `cap` cards joins
            // the options; a move that clears replaces the usual choice when that one does not
            let st = odds::RoundState { known_order: true, crimson_live: vec![], ..st };
            let mut acts = acts;
            let own = acts.len();
            if st.discards_left > 0 {
                for m in 1u32..(1 << infos.len().min(16)) {
                    if m.count_ones() as usize <= cap {
                        acts.push(odds::RootAct::Discard((0..infos.len()).filter(|i| m >> i & 1 == 1).collect()));
                    }
                }
            }
            let hit = odds::oracle_hits(&acts, &st, &scorer, grid.as_deref(), &allowed, crate::experiment::get().round_search_boss);
            let cur = keys.iter().position(|k| **k == best);
            let found = hit.iter().position(|&x| x);
            bot.emit("oracle", json!({"clears": hit.iter().filter(|&&x| x).count(), "own": hit[..own].iter().filter(|&&x| x).count(), "of": hit.len()}));
            if let (Some(f), false) = (found, cur.is_some_and(|c| hit[c])) {
                if f < own {
                    best = keys[f].clone();
                } else if let odds::RootAct::Discard(c) = &acts[f] {
                    best = "discard_oracle".to_string();
                    oracle_cards = Some(c.clone());
                }
            }
        }
    }
    let mut options = Map::new();
    for (k, p) in &play_opts {
        let mut s = format!("{}: {}", gs::s(gs::get(p, "hand")), strs(gs::get(p, "scoring")).join(", "));
        if !gs::list(gs::get(p, "kicked")).is_empty() {
            s += &format!(" (+{})", strs(gs::get(p, "kicked")).join(", "));
        }
        s += &format!(" ~{}", gs::int(gs::get(p, "estimate")));
        if gs::d(p).contains_key("outlook") {
            let o = gs::get(p, "outlook");
            s += &format!(" (two-play average ~{}; poor draw ~{})", gs::int(gs::get(o, "average_two_play_total")),
                gs::int(gs::get(o, "poor_draw_two_play_total")));
        }
        options.insert(k.clone(), json!(s));
    }
    for (k, d) in &disc_opts {
        options.insert(k.clone(), json!(format!("{}: toss {} (modeled next play ~{}, {:+}% vs playing now)",
            gs::s(gs::get(d, "label")), strs(gs::get(d, "tossed")).join(", "), gs::int(gs::get(d, "expected_score")),
            gs::int(gs::get(d, "gain_percent")))));
    }
    let (options, probs) = (Value::Object(options), Value::Object(probs));
    let conf = gs::get(&probs, &best).clone();
    if best.starts_with("play") {
        let cards = gs::get(play_opts.iter().find(|(k, _)| *k == best).unwrap().1, "cards").clone();
        bot.record_decision("move", gs_, &json!(best), &json!(["play", {"cards": cards}]), &options, &probs, &conf, &meta, "prob");
        do_play(bot, gs_, hand, &idx_list(&cards))?;
    } else {
        let mut cards = match oracle_cards {
            Some(c) => c,
            None => super::adjust_discard(gs_, hand, idx_list(gs::get(disc_opts.iter().find(|(k, _)| *k == best).unwrap().1, "cards"))),
        };
        if let Some(f) = allowed.forced.filter(|f| !cards.contains(f)) {
            // v54: Cerulean Bell's card is always selected, so it goes with any discard (the game refuses one
            // without it; the rollouts' discard does the same)
            cards.truncate(4);
            cards.push(f);
        }
        let params = json!({"cards": cards});
        bot.record_decision("move", gs_, &json!(best), &json!(["discard", params]), &options, &probs, &conf, &meta, "prob");
        bot.act("discard", Some(&params))?;
    }
    Ok(())
}
