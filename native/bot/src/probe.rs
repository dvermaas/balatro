//! Candidate inputs for the learned policy (`RL_GAIN=3`, rlcore's `x_*` blocks): numbers about each action, logged only so
//! that scripts/rl/score_test.py can tell which of them the policy would play better with. No network reads them yet.
//!
//! All are changes against the build as it is, on the same deals (dealt by card id from the full deck in id order, so the
//! draw order never enters), scaled like `action_gain`. Nothing random is stepped: only tarots whose effect is certain.

use crate::readiness::base_amount;
use jev_kernel as kernel;
use rlcore::vocab::{self, Family};
use rumbot_sim::cards::uid_of;
use rumbot_sim::game::{GameState, PackChoice, Phase};
use rumbot_sim::hands::{planet_for_hand, HandType};
use rumbot_sim::jokers::JokerRef;
use rumbot_sim::shop_pool::{key_by_consumable_name, key_by_joker_name};
use std::collections::HashMap;

const DEALS: usize = 48;
/// Deals of the dearer measures (draws, deck changes).
const FEW: usize = 24;
const DRAWS: usize = 4;
const SCALE: f64 = 4.0;

/// Mean change of a joker's counter a round while held (scripts/rl/growth.py on d4); (key, rate, floor).
const GROWTH: &[(&str, f64, f64)] = &[
    ("j_castle", 1.6, 0.0), ("j_constellation", 0.114, 0.0), ("j_flash", 1.17, 0.0), ("j_glass", 0.12, 0.0),
    ("j_green_joker", 1.34, 0.0), ("j_hologram", 0.132, 0.0), ("j_ice_cream", -7.1, 0.0), ("j_madness", 0.32, 0.0),
    ("j_obelisk", 0.073, 0.0), ("j_popcorn", -3.9, 0.0), ("j_ramen", -0.025, 1.0), ("j_ride_the_bus", 0.3, 0.0),
    ("j_runner", 4.5, 0.0), ("j_square", 0.5, 0.0), ("j_trousers", 1.85, 0.0), ("j_turtle_bean", -1.0, 0.0),
    ("j_vampire", 0.045, 0.0), ("j_wee", 6.9, 0.0), ("j_yorick", 0.11, 0.0), ("j_campfire", 0.25, 0.0), ("j_lucky_cat", 0.1, 0.0),
];
/// Tarots and spectrals with a certain effect on the deck.
const CERTAIN: &[&str] = &[
    "c_magician", "c_empress", "c_heirophant", "c_lovers", "c_chariot", "c_justice", "c_devil", "c_tower", "c_strength",
    "c_hanged_man", "c_death", "c_star", "c_moon", "c_sun", "c_world", "c_cryptid", "c_deja_vu", "c_talisman",
];

struct Table {
    /// each deal: the deck's card ids, shuffled
    order: Vec<Vec<u64>>,
    plays: HashMap<(usize, u8), Vec<Vec<(Vec<usize>, usize, Vec<usize>)>>>,
    hands: Vec<Vec<kernel::Card>>,
}

fn mix(mut z: u64) -> u64 {
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn clean(c: &rumbot_sim::cards::CardRef) -> kernel::Card {
    let mut c = simcore::info(c);
    c.debuff = false;
    c
}

type Play = (Vec<usize>, usize, Vec<usize>);

fn plays_of(h: &[kernel::Card]) -> Vec<Play> {
    simcore::candidates(h)
        .into_iter()
        .map(|combo| {
            let cs: Vec<kernel::Card> = combo.iter().map(|&p| h[p]).collect();
            let (name, sc) = kernel::classify(&cs);
            (combo, name, sc)
        })
        .collect()
}

fn scorer(g: &GameState) -> kernel::Scorer {
    let levels = (0..kernel::HAND_NAMES.len())
        .map(|i| {
            let t = simcore::hand_type(i);
            let (chips, mult) = g.hand_levels.values(t);
            (chips as f64, mult as f64, g.hand_levels.played(t) as f64, false)
        })
        .collect();
    let pol = crate::forecast::policy_of(&crate::engine::view::jokers_json(g));
    kernel::Scorer::new(levels, pol.jokers, 4.0, 3.0).expect("12 levels")
}

fn best(s: &kernel::Scorer, h: &[kernel::Card], ps: &[Play]) -> f64 {
    ps.iter().map(|(combo, name, sc)| s.score(h, combo, *name, sc)).fold(1.0, f64::max).log10()
}

impl Table {
    fn new(g: &GameState) -> Table {
        let mut ids: Vec<u64> = g.full_deck.iter().map(uid_of).collect();
        ids.sort_unstable();
        // rank of the id, not the id: ids depend on how many things the run has made
        let order = (0..DEALS)
            .map(|d| {
                let mut v: Vec<(u64, u64)> = ids.iter().enumerate().map(|(i, &u)| (mix(((d as u64) << 32 | i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)), u)).collect();
                v.sort_unstable();
                v.into_iter().map(|x| x.1).collect()
            })
            .collect();
        let mut t = Table { order, plays: HashMap::new(), hands: Vec::new() };
        t.hands = t.deal(g, 16, DEALS);
        t
    }

    /// The first `n` cards of each deal as `g`'s deck has them now: changed cards changed, destroyed ones gone; cards the deck
    /// has gained come in where the id's own hash puts them.
    fn deal(&self, g: &GameState, n: usize, deals: usize) -> Vec<Vec<kernel::Card>> {
        let now: HashMap<u64, kernel::Card> = g.full_deck.iter().map(|c| (uid_of(c), clean(c))).collect();
        let known: std::collections::HashSet<u64> = self.order[0].iter().copied().collect();
        let mut new: Vec<u64> = now.keys().copied().filter(|u| !known.contains(u)).collect();
        new.sort_unstable();
        (0..deals)
            .map(|d| {
                let mut h: Vec<u64> = self.order[d].iter().copied().filter(|u| now.contains_key(u)).collect();
                for (k, &u) in new.iter().enumerate() {
                    let at = mix((0xABCD_0000_0000 + ((d as u64) << 8) + k as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)) as usize % (h.len() + 1);
                    h.insert(at, u);
                }
                h.iter().take(n).map(|u| now[u]).collect()
            })
            .collect()
    }

    fn size(g: &GameState, extra: usize) -> usize {
        ((g.hand_size().max(1) as usize) + extra).min(16)
    }

    /// log10 of the best play on each deal, the deck being the one the table was made with.
    fn logs(&mut self, g: &GameState, extra: usize, deals: usize) -> Vec<f64> {
        let n = Table::size(g, extra);
        let mods = simcore::hand_mods(g);
        kernel::set_mods(mods);
        let hands = &self.hands;
        let plays = self.plays.entry((n, mods)).or_insert_with(|| hands.iter().map(|h| plays_of(&h[..n.min(h.len())])).collect());
        let s = scorer(g);
        plays.iter().zip(hands).take(deals).map(|(ps, h)| best(&s, &h[..n.min(h.len())], ps)).collect()
    }

    /// Mean of the same for a deck that has changed, or with `held` put in every hand.
    fn mean_deck(&self, g: &GameState, held: Option<kernel::Card>) -> f64 {
        let n = Table::size(g, 0);
        kernel::set_mods(simcore::hand_mods(g));
        let s = scorer(g);
        let mut hands = self.deal(g, n, FEW);
        if let Some(c) = held {
            for h in hands.iter_mut() {
                if let Some(l) = h.last_mut() {
                    *l = c;
                }
            }
        }
        hands.iter().map(|h| best(&s, h, &plays_of(h))).sum::<f64>() / FEW as f64
    }
}

fn mean(x: &[f64]) -> f64 {
    x.iter().sum::<f64>() / x.len() as f64
}

/// Every action that changes the jokers or a hand's level: (id, `eval` after it), the better of the two ends for a joker.
fn walk<const M: usize>(g: &GameState, h: &mut GameState, mut eval: impl FnMut(&GameState) -> [f64; M]) -> ([f64; M], Vec<(usize, [f64; M])>) {
    let held = h.jokers.clone();
    let base = eval(h);
    let mut out = Vec::new();
    let with = |h: &mut GameState, rest: &[JokerRef], j: &JokerRef, eval: &mut dyn FnMut(&GameState) -> [f64; M]| {
        h.jokers = rest.to_vec();
        h.jokers.push(j.clone());
        let mut v = eval(h);
        if !rest.is_empty() {
            h.jokers = rest.to_vec();
            h.jokers.insert(0, j.clone());
            for (a, b) in v.iter_mut().zip(eval(h)) {
                *a = a.max(b);
            }
        }
        h.jokers = held.clone();
        v
    };
    let shop_joker = |h: &GameState, i: usize| h.shop.as_ref().and_then(|s| s.slots.get(i)).and_then(|s| s.joker.clone());
    let mut planets: HashMap<&'static str, [f64; M]> = HashMap::new();
    for (id, a) in vocab::legal_with_ids(g) {
        let Some((fam, _)) = vocab::decode(id) else { continue };
        let i = a.index as usize;
        match fam {
            Family::BuyJoker => {
                if let Some(j) = shop_joker(h, i) {
                    out.push((id, with(h, &held, &j, &mut eval)));
                }
            }
            Family::PickPackJoker => {
                if let Some(PackChoice::Joker(j)) = h.pack_options.get(i) {
                    let j = j.clone();
                    out.push((id, with(h, &held, &j, &mut eval)));
                }
            }
            Family::SellJoker => {
                h.jokers.remove(i);
                out.push((id, eval(h)));
                h.jokers = held.clone();
            }
            Family::BuyConsumable | Family::UseConsumable | Family::PickPackConsumable => {
                let Some(name) = consumable(g, fam, i) else { continue };
                let ups: Vec<HandType> = HandType::ALL.iter().copied().filter(|t| name == "Black Hole" || planet_for_hand(*t) == name).collect();
                if ups.is_empty() {
                    continue;
                }
                let v = *planets.entry(name).or_insert_with(|| {
                    let keep = h.hand_levels.clone();
                    for t in ups {
                        h.hand_levels.level_up(t, 1);
                    }
                    let v = eval(h);
                    h.hand_levels = keep;
                    v
                });
                out.push((id, v));
            }
            _ => {}
        }
    }
    if g.phase == Phase::Shop {
        for (id, sell, buy) in vocab::legal_replaces(g) {
            if let Some(j) = shop_joker(h, buy.index as usize) {
                let mut rest = held.clone();
                rest.remove(sell.index as usize);
                out.push((id, with(h, &rest, &j, &mut eval)));
            }
        }
    }
    (base, out)
}

fn consumable(g: &GameState, fam: Family, i: usize) -> Option<&'static str> {
    match fam {
        Family::PickPackConsumable => match g.pack_options.get(i) {
            Some(PackChoice::Consumable(s)) => Some(s.name),
            _ => None,
        },
        Family::UseConsumable => g.consumables.get(i).map(|c| c.borrow().spec.name),
        _ => g.shop.as_ref().and_then(|s| s.slots.get(i)).and_then(|s| s.consumable.as_ref()).map(|c| c.name),
    }
}

/// `h` with every joker on it as it would be `rounds` rounds on.
fn grow(h: &GameState, rounds: f64) {
    let one = |j: &JokerRef| {
        let mut j = j.borrow_mut();
        let key = key_by_joker_name(j.spec.name);
        if let Some((_, r, lo)) = GROWTH.iter().find(|(k, _, _)| Some(*k) == key) {
            j.counter = (j.counter + r * rounds).max(*lo);
        }
    };
    h.jokers.iter().for_each(one);
    h.shop.iter().flat_map(|s| s.slots.iter()).filter_map(|s| s.joker.as_ref()).for_each(one);
    h.pack_options.iter().filter_map(|p| if let PackChoice::Joker(j) = p { Some(j) } else { None }).for_each(one);
}

/// One list of (vocabulary id, value) per block of `rlcore::obs::PROBES`.
pub fn probe(g: &GameState) -> Vec<Vec<(usize, f32)>> {
    let mark = rumbot_sim::cards::sort_id_now();
    let mut t = Table::new(g);
    let mut out: Vec<HashMap<usize, f64>> = vec![HashMap::new(); rlcore::obs::PROBES.len()];
    let need = |ante: i64| ((base_amount(ante) as f64) * 2.0).log10() - 4f64.log10();
    let ante = g.ante.max(1) as i64;
    let (now, end) = (need(ante), need(ante.max(8)));
    let mut h = g.deep_clone();
    let (b, v) = walk(g, &mut h, |h| {
        let l = t.logs(h, 0, DEALS);
        let mut s = l.clone();
        s.sort_by(|a, b| a.total_cmp(b));
        let hinge = |x: f64| l.iter().map(|v| (v - x).min(0.0)).sum::<f64>() / l.len() as f64;
        let win = l.iter().map(|v| 1.0 / (1.0 + (-(v - now) / 0.12).exp())).sum::<f64>() / l.len() as f64;
        [mean(&l), mean(&s[..DEALS / 4]), hinge(now), hinge(end), win]
    });
    for (id, x) in v {
        for k in 0..5 {
            out[k].insert(id, x[k] - b[k]);
        }
    }
    let (b, v) = walk(g, &mut h, |h| [mean(&t.logs(h, DRAWS, FEW))]);
    v.iter().for_each(|(id, x)| {
        out[5].insert(*id, x[0] - b[0]);
    });
    let left = ((8 - ante).max(0) * 3 + 2 - g.blind_index.clamp(0, 2) as i64) as f64;
    let mut late = g.deep_clone();
    grow(&late, left);
    let (b, v) = walk(g, &mut late, |h| [mean(&t.logs(h, 0, FEW))]);
    v.iter().for_each(|(id, x)| {
        out[6].insert(*id, x[0] - b[0]);
    });
    // deck changes: the best targets of a certain tarot, a playing card taken
    let base = t.mean_deck(g, None);
    for (id, a) in vocab::legal_with_ids(g) {
        let Some((fam, _)) = vocab::decode(id) else { continue };
        match fam {
            Family::UseConsumable | Family::PickPackConsumable => {
                let key = consumable(g, fam, a.index as usize).and_then(key_by_consumable_name);
                if !key.is_some_and(|k| CERTAIN.contains(&k)) {
                    continue;
                }
                let mut c = g.deep_clone();
                c.step(&a);
                let x = t.mean_deck(&c, None) - base;
                let e = out[7].entry(id).or_insert(f64::MIN);
                *e = e.max(x);
            }
            Family::PickPackCard => {
                if let Some(PackChoice::Card(c)) = g.pack_options.get(a.index as usize) {
                    out[8].insert(id, t.mean_deck(g, Some(clean(c))) - base);
                }
            }
            Family::BuyCard => {
                if let Some(c) = g.shop.as_ref().and_then(|s| s.slots.get(a.index as usize)).and_then(|s| s.card.as_ref()) {
                    out[8].insert(id, t.mean_deck(g, Some(clean(c))) - base);
                }
            }
            _ => {}
        }
    }
    rumbot_sim::cards::set_sort_id(mark);
    out.into_iter()
        .map(|m| {
            let mut v: Vec<(usize, f32)> = m.into_iter().map(|(k, x)| (k, (x * SCALE).clamp(-6.0, 6.0) as f32)).filter(|x| x.1 != 0.0).collect();
            v.sort_by_key(|x| x.0);
            v
        })
        .collect()
}
