//! Scoring gains for the learned policy (rlcore's `power` and `action_gain` blocks, `RL_GAIN=1`): how much each joker the
//! network could buy, take from a pack or swap in, each sale and each planet moves the build's typical best play.
//!
//! The measure is the mean log10 score of the best play over a few hands dealt from the full deck (sorted, so the draw order
//! never enters), the same deals for every build compared, 4 hands and 3 discards left as in `simcore::power`. A joker comes
//! in at either end of the row, whichever scores more. What a joker will grow to is not in it: the network knows the joker.

use jev_kernel as kernel;
use rlcore::vocab::{self, Family};
use rumbot_sim::game::{ActionType, GameState, PackChoice, Phase};
use rumbot_sim::hands::{planet_for_hand, HandType};
use std::collections::HashMap;

const DEALS: usize = 12;
const MAX_HAND: usize = 12;
/// A tenfold score is 4.0, so typical gains are of order 1.
const SCALE: f64 = 4.0;

struct Deals {
    hands: Vec<Vec<kernel::Card>>,
    /// per (hand size, classifier mods): every deal's candidate plays as (cards, hand type, scoring cards)
    plays: HashMap<(usize, u8), Vec<Vec<(Vec<usize>, usize, Vec<usize>)>>>,
}

impl Deals {
    fn new(g: &GameState) -> Deals {
        let mut deck: Vec<kernel::Card> = g.full_deck.iter().map(simcore::info).collect();
        for c in deck.iter_mut() {
            c.debuff = false;
        }
        deck.sort_by_key(|c| (c.rank, c.suit, c.enh, c.edition, c.red, c.extra));
        let mut s = 0x9E37_79B9_7F4A_7C15u64;
        let mut next = || {
            s = s.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = s;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        };
        let n = MAX_HAND.min(deck.len());
        let hands = (0..DEALS)
            .map(|_| {
                let mut idx: Vec<usize> = (0..deck.len()).collect();
                for i in 0..n {
                    let j = i + (next() % (deck.len() - i) as u64) as usize;
                    idx.swap(i, j);
                }
                idx[..n].iter().map(|&p| deck[p]).collect()
            })
            .collect();
        Deals { hands, plays: HashMap::new() }
    }

    /// Log10 of the best play on each deal for `g`'s jokers, levels and hand size.
    fn logs(&mut self, g: &GameState) -> Vec<f64> {
        let n = (g.hand_size().max(1) as usize).min(MAX_HAND);
        let mods = simcore::hand_mods(g);
        kernel::set_mods(mods);
        let hands = &self.hands;
        let plays = self.plays.entry((n, mods)).or_insert_with(|| {
            hands
                .iter()
                .map(|h| {
                    let h = &h[..n.min(h.len())];
                    simcore::candidates(h)
                        .into_iter()
                        .map(|combo| {
                            let cs: Vec<kernel::Card> = combo.iter().map(|&p| h[p]).collect();
                            let (name, sc) = kernel::classify(&cs);
                            (combo, name, sc)
                        })
                        .collect()
                })
                .collect()
        });
        let levels = (0..kernel::HAND_NAMES.len())
            .map(|i| {
                let t = simcore::hand_type(i);
                let (chips, mult) = g.hand_levels.values(t);
                (chips as f64, mult as f64, g.hand_levels.played(t) as f64, false)
            })
            .collect();
        let pol = crate::forecast::policy_of(&crate::engine::view::jokers_json(g));
        let scorer = kernel::Scorer::new(levels, pol.jokers, 4.0, 3.0).expect("12 levels");
        plays
            .iter()
            .zip(hands)
            .map(|(ps, h)| {
                let h = &h[..n.min(h.len())];
                ps.iter().map(|(combo, name, sc)| scorer.score(h, combo, *name, sc)).fold(1.0, f64::max).log10()
            })
            .collect()
    }

    fn mean(&mut self, g: &GameState) -> f64 {
        let l = self.logs(g);
        l.iter().sum::<f64>() / l.len() as f64
    }
}

/// (the `power` block, the `action_gain` entries by vocabulary id) of a strategic state.
pub fn extra(g: &GameState) -> (Vec<f32>, Vec<(usize, f32)>) {
    if g.full_deck.is_empty() || !vocab::strategic_phase(g.phase) {
        return (vec![0.0; rlcore::obs::POWER_ROWS.len()], Vec::new());
    }
    let (mods, on) = (kernel::mods(), kernel::mods_on());
    kernel::set_mods_on(true);
    let out = measure(g);
    kernel::set_mods_on(on);
    kernel::set_mods(mods);
    out
}

fn measure(g: &GameState) -> (Vec<f32>, Vec<(usize, f32)>) {
    let mut d = Deals::new(g);
    let mut h = g.deep_clone();
    let mut logs = d.logs(&h);
    let base = logs.iter().sum::<f64>() / logs.len() as f64;
    logs.sort_by(|a, b| a.total_cmp(b));
    let target = |ante: i64, mult: f64| ((crate::readiness::base_amount(ante) as f64) * mult).log10();
    let ante = (g.ante.max(1)) as i64;
    let four = base + 4f64.log10();
    let next = [1.0, 1.5, 2.0][g.blind_index.clamp(0, 2) as usize];
    let power = vec![
        (base / 5.0) as f32,
        (logs[logs.len() / 4] / 5.0) as f32,
        (four - target(ante, next)) as f32,
        (four - target(ante, 2.0)) as f32,
        (four - target(ante + 1, 2.0)) as f32,
        (four - target(ante.max(8), 2.0)) as f32,
    ];
    let mut out: HashMap<usize, f32> = HashMap::new();
    let mut put = |id: usize, v: f64| {
        out.insert(id, (((v - base) * SCALE).clamp(-6.0, 6.0)) as f32);
    };
    let held = h.jokers.clone();
    // the build with `j` added to `rest` at the better end
    let with = |h: &mut GameState, d: &mut Deals, rest: &[rumbot_sim::jokers::JokerRef], j: &rumbot_sim::jokers::JokerRef| {
        h.jokers = rest.to_vec();
        h.jokers.push(j.clone());
        let right = d.mean(h);
        if rest.is_empty() {
            return right;
        }
        h.jokers = rest.to_vec();
        h.jokers.insert(0, j.clone());
        right.max(d.mean(h))
    };
    let shop_joker = |h: &GameState, i: usize| h.shop.as_ref().and_then(|s| s.slots.get(i)).and_then(|s| s.joker.clone());
    let legal = vocab::legal_with_ids(g);
    let mut levels: HashMap<&'static str, f64> = HashMap::new();
    for (id, a) in &legal {
        let Some((fam, _)) = vocab::decode(*id) else { continue };
        match fam {
            Family::BuyJoker => {
                if let Some(j) = shop_joker(&h, a.index as usize) {
                    let v = with(&mut h, &mut d, &held, &j);
                    put(*id, v);
                }
            }
            Family::PickPackJoker => {
                let j = match h.pack_options.get(a.index as usize) {
                    Some(PackChoice::Joker(j)) => j.clone(),
                    _ => continue,
                };
                let v = with(&mut h, &mut d, &held, &j);
                put(*id, v);
            }
            Family::SellJoker if a.r#type == ActionType::SellJoker => {
                h.jokers = held.clone();
                h.jokers.remove(a.index as usize);
                let v = d.mean(&h);
                put(*id, v);
            }
            Family::BuyConsumable | Family::UseConsumable | Family::PickPackConsumable => {
                let name = match fam {
                    Family::PickPackConsumable => match g.pack_options.get(a.index as usize) {
                        Some(PackChoice::Consumable(s)) => s.name,
                        _ => continue,
                    },
                    Family::UseConsumable => match g.consumables.get(a.index as usize) {
                        Some(c) => c.borrow().spec.name,
                        None => continue,
                    },
                    _ => match g.shop.as_ref().and_then(|s| s.slots.get(a.index as usize)).and_then(|s| s.consumable.as_ref()) {
                        Some(c) => c.name,
                        None => continue,
                    },
                };
                let ups: Vec<HandType> = HandType::ALL.iter().copied().filter(|t| name == "Black Hole" || planet_for_hand(*t) == name).collect();
                if ups.is_empty() {
                    continue;
                }
                let v = *levels.entry(name).or_insert_with(|| {
                    h.jokers = held.clone();
                    let keep = h.hand_levels.clone();
                    for t in ups {
                        h.hand_levels.level_up(t, 1);
                    }
                    let v = d.mean(&h);
                    h.hand_levels = keep;
                    v
                });
                put(*id, v);
            }
            _ => {}
        }
    }
    if g.phase == Phase::Shop {
        for (id, sell, buy) in vocab::legal_replaces(g) {
            if let Some(j) = shop_joker(&h, buy.index as usize) {
                let mut rest = held.clone();
                rest.remove(sell.index as usize);
                let v = with(&mut h, &mut d, &rest, &j);
                put(id, v);
            }
        }
    }
    let mut out: Vec<(usize, f32)> = out.into_iter().filter(|(_, v)| *v != 0.0).collect();
    out.sort_by_key(|x| x.0);
    (power, out)
}
