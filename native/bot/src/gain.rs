//! Scoring gains for the learned policy (rlcore's `power` and `action_gain` blocks, `RL_GAIN=1`): how much each joker the
//! network could buy, take from a pack or swap in, each sale and each planet moves the build's typical best play.
//!
//! The measure is the mean log10 score of the best play over a few hands dealt from the full deck (sorted, so the draw order
//! never enters), the same deals for every build compared, 4 hands and 3 discards left as in `simcore::power`. A joker comes
//! in at either end of the row, whichever scores more. What a joker will grow to is not in it: the network knows the joker.
//!
//! `RL_GAIN=2` adds the same against the ante's own boss (`boss_power`, `action_gain_boss`): the log10 of what the round's
//! hands score together under its rule, minus its target. In: the target (The Wall, Violet Vessel, The Needle), hands and
//! discards, hand size, debuffed cards, halved or lowered levels, five cards (The Psychic), no repeats (The Eye), one type
//! (The Mouth), a joker off each hand (Crimson Heart), Chicot. Not in: face-down cards, The Hook, Verdant Leaf, the bell.

use jev_kernel as kernel;
use rlcore::obs::Extra;
use rlcore::vocab::{self, Family};
use rumbot_sim::blinds::{boss_by_name, Blind, BlindKind};
use rumbot_sim::boss_data::boss_row;
use rumbot_sim::game::{ActionType, GameState, PackChoice, Phase};
use rumbot_sim::hands::{planet_for_hand, HandType};
use std::collections::HashMap;

const DEALS: usize = 12;
const MAX_HAND: usize = 12;
/// A tenfold score is 4.0, so typical gains are of order 1.
const SCALE: f64 = 4.0;

type Plays = Vec<Vec<(Vec<usize>, usize, Vec<usize>)>>;

struct Deals {
    hands: Vec<Vec<kernel::Card>>,
    /// the place in `full_deck` of each dealt card
    at: Vec<Vec<usize>>,
    /// per (hand size, classifier mods, five cards only): every deal's candidate plays as (cards, hand type, scoring cards)
    plays: HashMap<(usize, u8, bool), Plays>,
    /// a copy of the game with the ante's boss in force (`RL_GAIN=2`)
    facing: Option<GameState>,
}

impl Deals {
    fn new(g: &GameState, facing: bool) -> Deals {
        let mut deck: Vec<(kernel::Card, usize)> = g.full_deck.iter().map(simcore::info).zip(0..).collect();
        for (c, _) in deck.iter_mut() {
            c.debuff = false;
        }
        deck.sort_by_key(|(c, _)| (c.rank, c.suit, c.enh, c.edition, c.red, c.extra));
        let mut s = 0x9E37_79B9_7F4A_7C15u64;
        let mut next = || {
            s = s.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = s;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        };
        let n = MAX_HAND.min(deck.len());
        let dealt: Vec<Vec<(kernel::Card, usize)>> = (0..DEALS)
            .map(|_| {
                let mut idx: Vec<usize> = (0..deck.len()).collect();
                for i in 0..n {
                    let j = i + (next() % (deck.len() - i) as u64) as usize;
                    idx.swap(i, j);
                }
                idx[..n].iter().map(|&p| deck[p]).collect()
            })
            .collect();
        let hands = dealt.iter().map(|h| h.iter().map(|x| x.0).collect()).collect();
        let at = dealt.iter().map(|h| h.iter().map(|x| x.1).collect()).collect();
        Deals { hands, at, plays: HashMap::new(), facing: facing.then(|| facing_boss(g)) }
    }

    fn plays(&mut self, n: usize, mods: u8, five: bool) -> &Plays {
        let hands = &self.hands;
        self.plays.entry((n, mods, five)).or_insert_with(|| {
            hands
                .iter()
                .map(|h| {
                    let h = &h[..n.min(h.len())];
                    simcore::candidates(h)
                        .into_iter()
                        .map(|mut combo| {
                            if five && combo.len() < 5 {
                                let mut rest: Vec<usize> = (0..h.len()).filter(|p| !combo.contains(p)).collect();
                                rest.sort_by_key(|&p| (h[p].rank, p));
                                combo.extend(rest.into_iter().take(5 - combo.len()));
                                combo.sort_unstable();
                            }
                            let cs: Vec<kernel::Card> = combo.iter().map(|&p| h[p]).collect();
                            let (name, sc) = kernel::classify(&cs);
                            (combo, name, sc)
                        })
                        .collect()
                })
                .collect()
        })
    }

    /// Log10 of the best play on each deal for `g`'s jokers, levels and hand size.
    fn logs(&mut self, g: &GameState) -> Vec<f64> {
        let n = (g.hand_size().max(1) as usize).min(MAX_HAND);
        let mods = simcore::hand_mods(g);
        kernel::set_mods(mods);
        self.plays(n, mods, false);
        let (plays, hands) = (&self.plays[&(n, mods, false)], &self.hands);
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

    /// log10 of the round's total against the boss in force on `g` (`mean`: this build's `Deals::mean` without it),
    /// with the hands and discards it leaves.
    fn boss_total(&mut self, g: &mut GameState, mean: f64) -> (f64, i32, i32) {
        let boss = g.boss();
        let (mut hands_n, mut discards) = g.round_allowance(true);
        if g.jokers.iter().any(|j| { let j = j.borrow(); !j.debuffed && j.spec.name == "Burglar" }) {
            (hands_n, discards) = (hands_n + 3, 0);
        }
        let hn = hands_n.max(1) as f64;
        let plain = mean + hn.log10();
        let Some(b) = boss else { return (plain, hands_n, discards) };
        let debuffs = b.debuff_suit.is_some() || b.debuff_face || b.debuff_previously_played;
        let live: Vec<usize> = (0..g.jokers.len()).filter(|&i| !g.jokers[i].borrow().debuffed).collect();
        let heart = b.debuff_a_joker && !live.is_empty();
        let ruled = debuffs || heart || b.halve_base || b.level_down_played_hand || b.min_cards_played > 0 || b.no_repeat_hand || b.lock_first_hand_type;
        if !ruled && b.hand_size_delta == 0 && b.hands_delta == 0 && b.discards_delta == 0 {
            return (plain, hands_n, discards);
        }
        let n = (g.hand_size().max(1) as usize).min(MAX_HAND);
        let mods = simcore::hand_mods(g);
        kernel::set_mods(mods);
        let five = b.min_cards_played >= 5;
        self.plays(n, mods, five);
        let off: Vec<bool> = if debuffs {
            g._apply_debuffs();
            g.full_deck.iter().map(|c| c.borrow().debuffed).collect()
        } else {
            Vec::new()
        };
        let mut lv = g.hand_levels.clone();
        if b.level_down_played_hand {
            for t in HandType::ALL.iter().copied().filter(|t| g.hand_levels.level(*t) > 1) {
                lv.level_up(t, -1);
            }
        }
        let levels: Vec<(f64, f64, f64, bool)> = (0..kernel::HAND_NAMES.len())
            .map(|i| {
                let t = simcore::hand_type(i);
                let (chips, mult) = lv.values(t);
                let (mut c, mut m) = (chips as f64, mult as f64);
                if b.halve_base {
                    (c, m) = ((c * 0.5 + 0.5).floor(), (m * 0.5 + 0.5).floor().max(1.0));
                }
                (c, m, lv.played(t) as f64, false)
            })
            .collect();
        let scorer = |g: &GameState| kernel::Scorer::new(levels.clone(), crate::forecast::policy_of(&crate::engine::view::jokers_json(g)).jokers, hn, discards as f64).expect("12 levels");
        let scorers: Vec<kernel::Scorer> = if heart {
            let held = g.jokers.clone();
            let out = live
                .iter()
                .map(|&i| {
                    g.jokers = held.clone();
                    g.jokers.remove(i);
                    scorer(g)
                })
                .collect();
            g.jokers = held;
            out
        } else {
            vec![scorer(g)]
        };
        // each deal's best score by hand type
        let best: Vec<[f64; 12]> = self.plays[&(n, mods, five)]
            .iter()
            .enumerate()
            .map(|(k, ps)| {
                let mut h: Vec<kernel::Card> = self.hands[k][..n.min(self.hands[k].len())].to_vec();
                if debuffs {
                    for (c, &i) in h.iter_mut().zip(&self.at[k]) {
                        c.debuff = off[i];
                    }
                }
                let mut out = [0.0; 12];
                for (combo, name, sc) in ps {
                    out[*name] = f64::max(out[*name], scorers[k % scorers.len()].score(&h, combo, *name, sc));
                }
                out
            })
            .collect();
        let m = best.len() as f64;
        let top = |x: &[f64; 12]| x.iter().cloned().fold(1.0, f64::max);
        let all = best.iter().map(|x| top(x).log10()).sum::<f64>() / m + hn.log10();
        let total = if b.no_repeat_hand {
            best.iter()
                .map(|x| {
                    let mut x = *x;
                    x.sort_by(|a, b| b.total_cmp(a));
                    x[..(hands_n.max(1) as usize).min(12)].iter().sum::<f64>().max(1.0).log10()
                })
                .sum::<f64>()
                / m
        } else if b.lock_first_hand_type {
            let one = (0..12).map(|t| best.iter().map(|x| x[t]).sum::<f64>() / m).fold(1.0, f64::max);
            (one.log10() + hn.log10()).min(all)
        } else {
            all
        };
        (total, hands_n, discards)
    }

    /// `g`'s build: (`mean`, the margin of a round against the ante's boss; 0 unless `RL_GAIN=2`).
    fn rate(&mut self, g: &GameState) -> (f64, f64) {
        let v = self.mean(g);
        let Some(mut f) = self.facing.take() else { return (v, 0.0) };
        f.jokers = g.jokers.clone();
        f.hand_levels = g.hand_levels.clone();
        f.vouchers = g.vouchers.clone();
        let b = self.boss_total(&mut f, v).0 - boss_target(&f);
        self.facing = Some(f);
        (v, b)
    }
}

/// log10 of the chips the boss in force on `g` asks for (The Wall, Violet Vessel and The Needle differ; Chicot undoes it).
fn boss_target(g: &GameState) -> f64 {
    ((crate::readiness::base_amount(g.ante.max(1) as i64) as f64) * g.boss().map_or(2.0, |b| b.chip_mult)).log10()
}

/// `g` with the ante's boss in force, as if its round had begun.
fn facing_boss(g: &GameState) -> GameState {
    let mut h = g.deep_clone();
    let boss = boss_row(&g.ante_boss).and_then(|r| boss_by_name(r.name));
    h.blind = Some(Blind { kind: BlindKind::Boss, ante: g.ante, target: 0, reward: 0, boss, disabled: false, triggered: false, prepped: false, on_deck: false });
    h
}

/// The `power` and `action_gain` blocks of a strategic state, and the boss's under `RL_GAIN=2`.
pub fn extra(g: &GameState) -> Extra {
    if g.full_deck.is_empty() || !vocab::strategic_phase(g.phase) {
        return Extra::default();
    }
    let (mods, on) = (kernel::mods(), kernel::mods_on());
    kernel::set_mods_on(true);
    let out = measure(g, rlcore::obs::gain_level() >= 2);
    kernel::set_mods_on(on);
    kernel::set_mods(mods);
    out
}

fn measure(g: &GameState, facing: bool) -> Extra {
    let mut d = Deals::new(g, facing);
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
    let mut out_boss: HashMap<usize, f32> = HashMap::new();
    let (_, margin) = d.rate(&h);
    let mut put = |id: usize, (v, b): (f64, f64), own: bool| {
        if own {
            out.insert(id, (((v - base) * SCALE).clamp(-6.0, 6.0)) as f32);
        }
        if facing {
            out_boss.insert(id, (((b - margin) * SCALE).clamp(-6.0, 6.0)) as f32);
        }
    };
    let held = h.jokers.clone();
    // the build with `j` added to `rest` at the better end
    let with = |h: &mut GameState, d: &mut Deals, rest: &[rumbot_sim::jokers::JokerRef], j: &rumbot_sim::jokers::JokerRef| {
        h.jokers = rest.to_vec();
        h.jokers.push(j.clone());
        let right = d.rate(h);
        if rest.is_empty() {
            return right;
        }
        h.jokers = rest.to_vec();
        h.jokers.insert(0, j.clone());
        let left = d.rate(h);
        (right.0.max(left.0), right.1.max(left.1))
    };
    let shop_joker = |h: &GameState, i: usize| h.shop.as_ref().and_then(|s| s.slots.get(i)).and_then(|s| s.joker.clone());
    let legal = vocab::legal_with_ids(g);
    let mut levels: HashMap<&'static str, (f64, f64)> = HashMap::new();
    for (id, a) in &legal {
        let Some((fam, _)) = vocab::decode(*id) else { continue };
        match fam {
            Family::BuyJoker => {
                if let Some(j) = shop_joker(&h, a.index as usize) {
                    let v = with(&mut h, &mut d, &held, &j);
                    put(*id, v, true);
                }
            }
            Family::PickPackJoker => {
                let j = match h.pack_options.get(a.index as usize) {
                    Some(PackChoice::Joker(j)) => j.clone(),
                    _ => continue,
                };
                let v = with(&mut h, &mut d, &held, &j);
                put(*id, v, true);
            }
            Family::SellJoker if a.r#type == ActionType::SellJoker => {
                h.jokers = held.clone();
                h.jokers.remove(a.index as usize);
                let v = d.rate(&h);
                put(*id, v, true);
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
                    let v = d.rate(&h);
                    h.hand_levels = keep;
                    v
                });
                put(*id, v, true);
            }
            Family::BuyVoucher if facing => {
                if let Some(v) = g.shop.as_ref().and_then(|s| s.vouchers.get(a.index as usize)) {
                    h.jokers = held.clone();
                    h.vouchers.push(v.clone());
                    let r = d.rate(&h);
                    h.vouchers.pop();
                    put(*id, r, false);
                }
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
                put(id, v, true);
            }
        }
    }
    let sorted = |m: HashMap<usize, f32>| {
        let mut v: Vec<(usize, f32)> = m.into_iter().filter(|(_, v)| *v != 0.0).collect();
        v.sort_by_key(|x| x.0);
        v
    };
    let boss = match d.facing.take() {
        None => Vec::new(),
        Some(mut f) => {
            (f.jokers, f.hand_levels, f.vouchers) = (held.clone(), h.hand_levels.clone(), h.vouchers.clone());
            let (total, hands, discards) = d.boss_total(&mut f, base);
            let plain = base + (g.round_allowance(false).0.max(1) as f64).log10();
            let to_next = if g.blind_index >= 2 { margin } else { plain - target(ante, next) };
            vec![margin as f32, (total - plain) as f32, to_next as f32, hands as f32 / 5.0, discards as f32 / 5.0]
        }
    };
    let probes = if rlcore::obs::gain_level() >= 3 { crate::probe::probe(g) } else { Vec::new() };
    Extra { power, gains: sorted(out), boss, boss_gains: sorted(out_boss), probes }
}
