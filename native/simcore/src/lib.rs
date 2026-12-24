#![allow(unused_parens)]
//! simcore (pure Rust, moved from native/sim): shop-forecast rollouts on rumbot-sim (stage B of the Rust port).
//!
//! `rollouts(state_json, policy_jokers, seeds, bosses)` builds one rumbot-sim game from a converted
//! Jackdaw shop state (src/sim_bridge.py), then for each seed reseeds a copy and plays it with a
//! port of `rollout.Policy` until `bosses` boss blinds are done or the run ends, exactly like
//! `rollout.play_horizon`. The policy scores its candidates with the bot's text scorer (the shared
//! jev_kernel, the same rules src/native.py encodes).

use std::collections::{HashMap, HashSet};

use jev_kernel::{self as kernel, RuleIn, HAND_NAMES};
use rumbot_sim::cards::{self, Card, CardRef, Edition, Enhancement, Rank, Seal, Suit};
use rumbot_sim::consumables::{self, ConsumableInstance, ConsumableKind};
use rumbot_sim::game::{Action, ActionType, GameState, Phase};
use rumbot_sim::hands::HandType;
use rumbot_sim::jokers::{self as rjokers, JokerInstance};
use serde::Deserialize;

// ---------------------------------------------------------------------------
// State description (src/sim_bridge.py: Jackdaw state -> JSON)
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
pub struct CardDesc {
    pub sort_id: u64,
    pub rank: String,
    pub suit: String,
    #[serde(default)]
    pub enh: Option<String>,
    #[serde(default)]
    pub edition: Option<String>,
    #[serde(default)]
    pub seal: Option<String>,
    #[serde(default)]
    pub extra_chips: i32,
    #[serde(default)]
    pub debuff: bool,
    #[serde(default)]
    pub played_this_ante: bool,
}

#[derive(Deserialize, Default)]
pub struct JokerDesc {
    pub sort_id: u64,
    pub name: String,
    #[serde(default)]
    pub edition: Option<String>,
    #[serde(default)]
    pub eternal: bool,
    #[serde(default)]
    pub perishable: bool,
    #[serde(default)]
    pub perish_tally: i32,
    #[serde(default)]
    pub rental: bool,
    #[serde(default)]
    pub debuffed: bool,
    #[serde(default)]
    pub counter: Option<f64>,
    #[serde(default)]
    pub secondary: Option<f64>,
    #[serde(default)]
    pub hands_at_create: Option<i32>,
    #[serde(default)]
    pub named_hand: Option<String>,
    #[serde(default)]
    pub extra_sell_value: Option<f64>,
}

#[derive(Deserialize)]
pub struct ConsumableDesc {
    pub sort_id: u64,
    pub name: String,
    #[serde(default)]
    pub negative: bool,
    #[serde(default)]
    pub extra_sell_value: i32,
}

#[derive(Deserialize)]
pub struct LevelDesc {
    pub level: i32,
    pub played: i32,
    pub played_this_round: bool,
}

#[derive(Deserialize)]
pub struct StateDesc {
    pub deck: String,
    pub stake: i32,
    pub ante: i32,
    pub blind_index: i32,
    pub round: i32,
    pub money: i32,
    pub hands_played: i32,
    pub skips: i32,
    pub boss: String,
    pub bosses_used: HashMap<String, i32>,
    pub cards: Vec<CardDesc>,
    pub jokers: Vec<JokerDesc>,
    pub consumables: Vec<ConsumableDesc>,
    pub vouchers: Vec<String>,
    pub levels: HashMap<String, LevelDesc>,
    #[serde(default)]
    pub idol: Option<(String, String)>,
    #[serde(default)]
    pub mail: Option<String>,
    #[serde(default)]
    pub ancient: Option<String>,
    #[serde(default)]
    pub castle: Option<String>,
    pub tarots_used: i32,
    pub planets_used: i32,
    pub unique_planets: Vec<String>,
    #[serde(default)]
    pub pool_flags: Vec<String>,
    #[serde(default)]
    pub most_played: Option<String>,
    pub hand_size: i32,
    pub joker_slots: i32,
    pub consumable_slots: i32,
    /// v25: the Jackdaw rollout's pseudoseed streams at the handoff (rollout_items), so the rollout
    /// continues exactly; absent, every rollout starts its streams fresh from its seed.
    #[serde(default)]
    pub rng_pools: Option<HashMap<String, f64>>,
    /// v25: the bot's consumable use (rollout_items.use_items / tarots.plan) for strict rollouts.
    #[serde(default)]
    pub items: Option<ItemsDesc>,
    /// v25: G.GAME.last_tarot_planet, the card The Fool copies
    #[serde(default)]
    pub last_tarot_planet: Option<String>,
}

/// tarots.TARGETED and SAFE_UNTARGETED by rumbot name, and the build's flush suit (build.decide).
#[derive(Deserialize, Clone)]
pub struct ItemsDesc {
    /// name -> (kind, count, arg): enhance/suit/rank_up/remove/copy/best/held
    pub targeted: HashMap<String, (String, usize, Option<String>)>,
    /// name -> condition: "money4" (The Hermit), "joker_room" (Judgement), "jokers" (Wheel), or none
    pub safe: HashMap<String, Option<String>>,
    #[serde(default)]
    pub suit: Option<String>,
}

pub fn rank_of(code: &str) -> Result<Rank, String> {
    Rank::from_code(code).ok_or_else(|| (format!("unknown rank {code:?}")))
}

pub fn suit_of(code: &str) -> Result<Suit, String> {
    Suit::from_code(code).ok_or_else(|| (format!("unknown suit {code:?}")))
}

pub fn edition_of(e: &Option<String>) -> Result<Edition, String> {
    Ok(match e.as_deref() {
        None => Edition::None,
        Some("foil") => Edition::Foil,
        Some("holo") => Edition::Holographic,
        Some("polychrome") => Edition::Polychrome,
        Some("negative") => Edition::Negative,
        Some(x) => return Err((format!("unknown edition {x:?}"))),
    })
}

pub fn hand_of(label: &str) -> Result<HandType, String> {
    HandType::ALL
        .iter()
        .copied()
        .find(|h| h.label() == label)
        .ok_or_else(|| (format!("unknown hand {label:?}")))
}

pub enum Item<'a> {
    Card(&'a CardDesc),
    Joker(&'a JokerDesc),
    Consumable(&'a ConsumableDesc),
}

/// A rumbot-sim game in the SHOP phase (shop left empty) equal to the described Jackdaw state.
pub fn build(desc: &StateDesc) -> Result<GameState, String> {
    let mut g = GameState::new("JEVROLLOUT", &desc.deck, desc.stake);
    g.no_shop = !ROLLOUT_SHOP.load(std::sync::atomic::Ordering::Relaxed); // lab `rollout-shop` stocks shops
    g.ante = desc.ante;
    g.blind_index = desc.blind_index;
    g.round_number = desc.round;
    g.money = desc.money;
    g.hands_played = desc.hands_played;
    g.blinds_skipped = desc.skips;
    g.ante_boss = desc.boss.clone();
    g.bosses_used = desc.bosses_used.clone();
    g.tarots_used = desc.tarots_used;
    g.planets_used = desc.planets_used;
    g.last_tarot_planet = desc.last_tarot_planet.clone().unwrap_or_default();
    g.unique_planets = desc.unique_planets.iter().cloned().collect();
    g.pool_flags = desc.pool_flags.iter().cloned().collect();
    g.idol_rank = None;
    g.idol_suit = None;
    if let Some((r, s)) = &desc.idol {
        g.idol_rank = Some(rank_of(r)?);
        g.idol_suit = Some(suit_of(s)?);
    }
    g.mail_rank = desc.mail.as_deref().map(rank_of).transpose()?;
    g.ancient_suit = desc.ancient.as_deref().map(suit_of).transpose()?;
    g.castle_suit = desc.castle.as_deref().map(suit_of).transpose()?;

    g.vouchers = Vec::new();
    for key in &desc.vouchers {
        let v = rumbot_sim::shop::voucher_by_key(key)
            .ok_or_else(|| (format!("unknown voucher {key:?}")))?;
        g.vouchers.push(v);
    }

    for h in HandType::ALL {
        g.hand_levels.levels.insert(h, 1);
        g.hand_levels.plays.insert(h, 0);
    }
    g.hands_played_this_round.clear();
    for (label, lv) in &desc.levels {
        let h = hand_of(label)?;
        g.hand_levels.levels.insert(h, lv.level);
        g.hand_levels.plays.insert(h, lv.played);
        if lv.played_this_round {
            g.hands_played_this_round.insert(h);
        }
    }

    match &desc.most_played {
        Some(label) => g.most_played_hand = hand_of(label)?,
        None => g._snapshot_most_played(),
    }

    // Every card, joker and consumable in Jackdaw sort_id order, so rumbot-sim's uids (which order
    // shuffles and random picks) keep the same relative order.
    let mut items: Vec<(u64, Item)> = Vec::new();
    items.extend(desc.cards.iter().map(|c| (c.sort_id, Item::Card(c))));
    items.extend(desc.jokers.iter().map(|j| (j.sort_id, Item::Joker(j))));
    items.extend(desc.consumables.iter().map(|c| (c.sort_id, Item::Consumable(c))));
    items.sort_by_key(|(sid, _)| *sid);
    let mut deck: Vec<(u64, CardRef)> = Vec::new();
    let mut jokers = Vec::new();
    let mut cons = Vec::new();
    for (sid, item) in items {
        match item {
            Item::Card(c) => {
                let mut card = Card::new(rank_of(&c.rank)?, suit_of(&c.suit)?);
                card.enhancement = match c.enh.as_deref() {
                    None => Enhancement::None,
                    Some("bonus") => Enhancement::Bonus,
                    Some("mult") => Enhancement::Mult,
                    Some("wild") => Enhancement::Wild,
                    Some("glass") => Enhancement::Glass,
                    Some("steel") => Enhancement::Steel,
                    Some("stone") => Enhancement::Stone,
                    Some("gold") => Enhancement::Gold,
                    Some("lucky") => Enhancement::Lucky,
                    Some(x) => return Err((format!("unknown enhancement {x:?}"))),
                };
                card.edition = edition_of(&c.edition)?;
                card.seal = match c.seal.as_deref() {
                    None => Seal::None,
                    Some("gold") => Seal::Gold,
                    Some("red") => Seal::Red,
                    Some("blue") => Seal::Blue,
                    Some("purple") => Seal::Purple,
                    Some(x) => return Err((format!("unknown seal {x:?}"))),
                };
                card.extra_chips = c.extra_chips;
                card.debuffed = c.debuff;
                card.played_this_ante = c.played_this_ante;
                deck.push((sid, cards::wrap(card)));
            }
            Item::Joker(j) => {
                let spec = rjokers::spec(&j.name)
                    .ok_or_else(|| (format!("unknown joker {:?}", j.name)))?;
                let mut inst = JokerInstance::new(spec);
                inst.edition = edition_of(&j.edition)?;
                inst.eternal = j.eternal;
                inst.perishable = j.perishable;
                inst.perish_tally = j.perish_tally;
                inst.rental = j.rental;
                inst.debuffed = j.debuffed;
                if let Some(v) = j.counter {
                    inst.counter = v;
                }
                if let Some(v) = j.secondary {
                    inst.secondary = v;
                }
                if let Some(v) = j.hands_at_create {
                    inst.hands_at_create = v;
                }
                if let Some(v) = j.extra_sell_value {
                    inst.extra_sell_value = v;
                }
                inst.named_hand = j.named_hand.as_deref().map(hand_of).transpose()?;
                jokers.push(rjokers::make_ref(inst));
            }
            Item::Consumable(c) => {
                let spec = consumables::spec(&c.name)
                    .ok_or_else(|| (format!("unknown consumable {:?}", c.name)))?;
                let mut inst = ConsumableInstance::new(spec, if c.negative { Edition::Negative } else { Edition::None });
                inst.extra_sell_value = c.extra_sell_value;
                cons.push(consumables::make_ref(inst));
            }
        }
    }
    g.full_deck = deck.iter().map(|(_, c)| c.clone()).collect();
    g.draw_pile = g.full_deck.clone();
    g.hand = Vec::new();
    g.discard_pile = Vec::new();
    g.jokers = jokers;
    g.consumables = cons;

    // Sizes: rumbot-sim derives them from vouchers, jokers and the deck; set the bases so they come
    // out as Jackdaw's.
    g.base_hand_size += desc.hand_size - g.hand_size();
    g.base_joker_slots += desc.joker_slots - g.joker_slots();
    g.extra_consumable_slots += desc.consumable_slots - g.consumable_slots();

    g.blind = None;
    g.beaten_blind = None;
    g.pending_payout = 0;
    g.chips_scored = 0;
    g.shop = Some(Default::default());
    g.phase = Phase::Shop;
    Ok(g)
}

// ---------------------------------------------------------------------------
// rollout.Policy
// ---------------------------------------------------------------------------

/// rollout._info + native.encode_cards for one rumbot-sim card.
pub fn info(c: &CardRef) -> kernel::Card {
    let c = c.borrow();
    kernel::Card {
        rank: c.rank as u8,
        suit: match c.suit {
            Suit::Hearts => 1,
            Suit::Diamonds => 2,
            Suit::Clubs => 3,
            Suit::Spades => 4,
        },
        enh: match c.enhancement {
            Enhancement::None => 0,
            Enhancement::Stone => 1,
            Enhancement::Wild => 2,
            Enhancement::Bonus => 3,
            Enhancement::Mult => 4,
            Enhancement::Glass => 5,
            Enhancement::Steel => 6,
            Enhancement::Gold | Enhancement::Lucky => 7,
        },
        edition: match c.edition {
            Edition::None => 0,
            Edition::Foil => 1,
            Edition::Holographic => 2,
            Edition::Polychrome => 3,
            Edition::Negative => 4,
        },
        red: c.seal == Seal::Red,
        debuff: c.debuffed,
        extra: if EXTRA_CHIPS.load(std::sync::atomic::Ordering::Relaxed) { c.extra_chips.clamp(0, u16::MAX as i32) as u16 } else { 0 },
    }
}

/// rollout._rv: rank order index, -1 for Stone or rankless.
pub fn rv(c: &kernel::Card) -> i32 {
    if c.rank != 0 && c.enh != kernel::STONE {
        c.rank as i32 - 2
    } else {
        -1
    }
}

pub fn straight(infos: &[kernel::Card], live: &[usize]) -> Option<Vec<usize>> {
    const ORDER: [u8; 14] = [14, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14];
    // the first live position of each rank
    let mut by: [Option<usize>; 15] = [None; 15];
    for &p in live {
        let r = infos[p].rank;
        if r != 0 && infos[p].enh != kernel::STONE && by[r as usize].is_none() {
            by[r as usize] = Some(p);
        }
    }
    for top in (4..ORDER.len()).rev() {
        let run = &ORDER[top - 4..=top];
        if run.iter().all(|&r| by[r as usize].is_some()) {
            return Some(run.iter().map(|&r| by[r as usize].unwrap()).collect());
        }
    }
    None
}

/// rollout.candidates
pub fn candidates(infos: &[kernel::Card]) -> Vec<Vec<usize>> {
    let n = infos.len();
    let ranked: Vec<usize> = (0..n).filter(|&p| infos[p].rank != 0 && infos[p].enh != kernel::STONE).collect();
    let mut groups: Vec<(u8, Vec<usize>)> = Vec::new(); // insertion order, like a dict
    for &p in &ranked {
        match groups.iter_mut().find(|(r, _)| *r == infos[p].rank) {
            Some((_, g)) => g.push(p),
            None => groups.push((infos[p].rank, vec![p])),
        }
    }
    let mut gl: Vec<Vec<usize>> = groups.into_iter().map(|(_, g)| g).collect();
    // sorted(key=(len, rv of first), reverse=True): stable, so equal keys keep insertion order
    gl.sort_by(|a, b| (b.len(), rv(&infos[b[0]])).cmp(&(a.len(), rv(&infos[a[0]]))));
    let mut out: Vec<Vec<usize>> = Vec::new();
    let multi: Vec<&Vec<usize>> = gl.iter().filter(|g| g.len() >= 2).collect();
    for g in multi.iter().take(3) {
        out.push(g.iter().take(5).copied().collect());
    }
    if multi.len() >= 2 {
        let (a, b) = (multi[0], multi[1]);
        let mut c: Vec<usize> = a.iter().take(if a.len() >= 3 { 3 } else { 2 }).copied().collect();
        c.extend(b.iter().take(2));
        out.push(c);
    }
    for s in 1..=4u8 {
        let mut cards: Vec<usize> = ranked.iter().copied().filter(|&p| infos[p].suit == s || infos[p].enh == kernel::WILD).collect();
        if cards.len() >= 5 {
            cards.sort_by_key(|&p| -rv(&infos[p])); // stable
            out.push(cards.into_iter().take(5).collect());
        }
    }
    if let Some(st) = straight(infos, &ranked) {
        out.push(st);
    }
    if !ranked.is_empty() {
        let mut best = ranked[0];
        for &p in &ranked {
            if rv(&infos[p]) > rv(&infos[best]) {
                best = p;
            }
        }
        out.push(vec![best]);
    } else if n > 0 {
        out.push(vec![0]);
    }
    out
}

#[derive(Clone)]
pub struct Policy {
    pub jokers: Vec<(u8, Option<RuleIn>)>,
}

/// The held (not debuffed) jokers' DiscardGoals in a rumbot game.
pub fn rollout_goals(g: &GameState) -> DiscardGoals {
    let suit = |s: Suit| match s { Suit::Hearts => 1, Suit::Diamonds => 2, Suit::Clubs => 3, Suit::Spades => 4 };
    let names: Vec<&str> = g.jokers.iter().filter(|j| !j.borrow().debuffed).map(|j| j.borrow().spec.name).collect();
    DiscardGoals::from_names(names.into_iter(), g.castle_suit.map(suit), g.mail_rank.map(|r| r as u8))
}

/// kernel hand index (HAND_NAMES order) -> rumbot-sim HandType
pub fn hand_type(i: usize) -> HandType {
    hand_of(HAND_NAMES[i]).expect("kernel hand names are rumbot-sim labels")
}

/// The game's own Four Fingers / Shortcut / Smeared Joker, as the kernel's classifier mods.
pub fn hand_mods(g: &GameState) -> u8 {
    let live = |n: &str| g.jokers.iter().any(|j| !j.borrow().debuffed && j.borrow().spec.name == n);
    (if live("Four Fingers") { kernel::MOD_FOUR_FINGERS } else { 0 })
        | if live("Shortcut") { kernel::MOD_SHORTCUT } else { 0 }
        | if live("Smeared Joker") { kernel::MOD_SMEARED } else { 0 }
}

/// Lab `hand-mods`: the rollout game's own Four Fingers / Shortcut / Smeared Joker, for the kernel's classifier.
fn set_hand_mods(g: &GameState) {
    if kernel::mods_on() {
        kernel::set_mods(hand_mods(g));
    }
}

impl Policy {
    fn scorer(&self, g: &GameState) -> kernel::Scorer {
        set_hand_mods(g);
        let levels = (0..HAND_NAMES.len())
            .map(|i| {
                let h = hand_type(i);
                let (chips, mult) = g.hand_levels.values(h);
                (chips as f64, mult as f64, g.hand_levels.played(h) as f64, g.hands_played_this_round.contains(h))
            })
            .collect();
        // rnd = {"hands_left": ..., "discards_left": ...}; score() reads `or 1` / `or 0`
        let hl = if g.hands_left != 0 { g.hands_left } else { 1 } as f64;
        kernel::Scorer::new(levels, self.jokers.clone(), hl, g.discards_left as f64).expect("12 levels")
    }

    /// Lab `rollout-card-order`: the hand order (played positions first) that scores `idx` best, when its order can
    /// matter (a Glass or Polychrome card played, or a first-card or per-card xMult joker), and beats in place by 0.5%.
    fn best_card_order(&self, g: &GameState, idx: &[usize]) -> Option<Vec<usize>> {
        let k = idx.len();
        if k < 2 || k > 5 {
            return None;
        }
        let infos: Vec<kernel::Card> = g.hand.iter().map(info).collect();
        const ORDER_JOKERS: &[&str] = &["Hanging Chad", "Photograph", "Bloodstone", "Ancient Joker", "Triboulet", "The Idol"];
        let sensitive = idx.iter().any(|&p| infos[p].enh == 5 || infos[p].edition == 3)
            || g.jokers.iter().any(|j| { let j = j.borrow(); !j.debuffed && ORDER_JOKERS.contains(&j.spec.name) });
        if !sensitive {
            return None;
        }
        let scorer = self.scorer(g);
        let held: Vec<usize> = (0..infos.len()).filter(|p| !idx.contains(p)).collect();
        let first: Vec<usize> = (0..k).collect();
        let score_of = |perm: &[usize]| -> f64 {
            let re: Vec<kernel::Card> = perm.iter().chain(held.iter()).map(|&p| infos[p]).collect();
            let cs: Vec<kernel::Card> = first.iter().map(|&p| re[p]).collect();
            let (name, sc) = kernel::classify(&cs);
            scorer.score(&re, &first, name, &sc)
        };
        let base = score_of(idx);
        let mut best = (base, idx.to_vec());
        let mut perm = idx.to_vec();
        let mut c = vec![0usize; k];
        let mut i = 0;
        while i < k {
            if c[i] < i {
                if i % 2 == 0 { perm.swap(0, i) } else { perm.swap(c[i], i) }
                let s = score_of(&perm);
                if s > best.0 {
                    best = (s, perm.clone());
                }
                c[i] += 1;
                i = 0;
            } else {
                c[i] = 0;
                i += 1;
            }
        }
        (best.0 > base * 1.005).then(|| best.1.iter().chain(held.iter()).copied().collect())
    }

    /// rollout.Policy.decide: (discard?, hand positions)
    fn decide(&self, g: &GameState) -> (bool, Vec<usize>) {
        let infos: Vec<kernel::Card> = g.hand.iter().map(info).collect();
        let bname = g.boss().map(|b| b.name).unwrap_or("");
        let scorer = self.scorer(g);
        let hands_left = g.hands_left as i64;
        let discards_left = g.discards_left as i64;
        let target = g.blind.as_ref().map(|b| b.target).unwrap_or(0);
        let need = (target - g.chips_scored).max(0);
        let played_round: u32 = (0..HAND_NAMES.len())
            .filter(|&i| g.hands_played_this_round.contains(hand_type(i)))
            .fold(0, |m, i| m | (1 << i));
        let forced: Vec<usize> = match &g.forced_card {
            Some(f) => {
                let uid = cards::uid_of(f);
                g.hand.iter().position(|c| cards::uid_of(c) == uid).into_iter().collect()
            }
            None => vec![],
        };
        let mut best: Option<(f64, Vec<usize>, usize)> = None;
        for combo in candidates(&infos) {
            let mut combo = combo;
            if bname == "The Psychic" && combo.len() < 5 {
                let mut rest: Vec<usize> = (0..infos.len()).filter(|p| !combo.contains(p)).collect();
                rest.sort_by_key(|&p| rv(&infos[p]));
                let k = 5 - combo.len();
                combo.extend(rest.into_iter().take(k));
            }
            for &f in &forced {
                if !combo.contains(&f) {
                    if combo.len() >= 5 {
                        combo.truncate(4);
                    }
                    combo.push(f);
                }
            }
            combo.sort_unstable();
            combo.dedup();
            let cs: Vec<kernel::Card> = combo.iter().map(|&p| infos[p]).collect();
            let (name, sc) = kernel::classify(&cs);
            let mut s = scorer.score(&infos, &combo, name, &sc);
            let in_round = played_round & (1 << name) != 0;
            // v40: The Mouth scores only its locked hand (the round's first type), not every type played
            let mouth_off = match g.mouth_only_hand {
                Some(h) => hand_type(name) != h,
                None => false,
            };
            if (bname == "The Eye" && in_round) || (bname == "The Mouth" && mouth_off) {
                s = -1.0;
            }
            if best.as_ref().map_or(true, |b| s > b.0) {
                best = Some((s, combo, name));
            }
        }
        let (score, combo, name) = best.expect("a non-empty hand has a candidate");
        // v39: The Serpent draws exactly 3 after any discard: while the best play does not clear, a
        // one-card discard of the lowest spare card grows the hand by 2 (the bot does the same)
        if bname == "The Serpent" && discards_left > 0 && score < need as f64 {
            if let Some(p) = (0..infos.len()).filter(|p| !combo.contains(p) && !forced.contains(p)).min_by_key(|&p| (rv(&infos[p]), p)) {
                return (true, vec![p]);
            }
        }
        let behind = score * (hands_left as f64) < need as f64;
        let k = f64::from_bits(ROLLOUT_BEHIND.load(std::sync::atomic::Ordering::Relaxed));
        let behind_d = if k == 1.0 { behind } else { score * (hands_left as f64) * k < need as f64 };
        // lab `rollout-last-discard`: the last hand may discard too when it cannot clear (The Needle: always the last)
        let last_ok = LAST_DISCARD.load(std::sync::atomic::Ordering::Relaxed) && hands_left == 1 && score < need as f64;
        if discards_left > 0 && (hands_left > 1 || last_ok) && behind_d && !NO_DISCARD.load(std::sync::atomic::Ordering::Relaxed) {
            let smart = SMART_DISCARD.load(std::sync::atomic::Ordering::Relaxed);
            let toss = if smart > 0 { smart_discard(g, &scorer, &infos, &forced, &combo, smart) } else { discard(&infos, &forced) };
            if !toss.is_empty() {
                if FREE_DISCARD.load(std::sync::atomic::Ordering::Relaxed) {
                    return (true, first_discard_adjust(toss, &infos, &rollout_goals(g), g.discards_used == 0));
                }
                return (true, toss);
            }
        }
        if discards_left == 0 && hands_left > 1 && behind && combo.len() < 5 {
            return (false, self.cycle(&scorer, &infos, combo, name, score));
        }
        if discards_left > 0 && FREE_DISCARD.load(std::sync::atomic::Ordering::Relaxed) {
            let toss = free_discard(&infos, &combo, &forced, &rollout_goals(g), g.discards_used == 0, name);
            if !toss.is_empty() {
                FREE_DISCARDS_TAKEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                return (true, toss);
            }
        }
        (false, combo)
    }

    /// rollout.Policy.cycle
    fn cycle(&self, scorer: &kernel::Scorer, infos: &[kernel::Card], combo: Vec<usize>, name: usize, score: f64) -> Vec<usize> {
        let mut spare: Vec<usize> = (0..infos.len()).filter(|p| !combo.contains(p)).collect();
        spare.sort_by_key(|&p| (!infos[p].debuff, rv(&infos[p])));
        let mut out = combo;
        for p in spare {
            if out.len() >= 5 {
                break;
            }
            let mut trial = out.clone();
            trial.push(p);
            trial.sort_unstable();
            let cs: Vec<kernel::Card> = trial.iter().map(|&q| infos[q]).collect();
            let (n2, sc2) = kernel::classify(&cs);
            if n2 == name && scorer.score(infos, &trial, n2, &sc2) >= score {
                out = trial;
            }
        }
        out
    }
}

/// The build's scoring power: the best play's score on `samples` hands dealt from the full deck (sorted), as at a
/// fresh round's first hand (4 hands, 3 discards, nothing played yet). Its own RNG, so the game is untouched.
pub fn power(g: &GameState, pol: &Policy, samples: usize, seed: u64) -> Vec<f64> {
    let levels = (0..HAND_NAMES.len())
        .map(|i| {
            let (chips, mult) = g.hand_levels.values(hand_type(i));
            (chips as f64, mult as f64, g.hand_levels.played(hand_type(i)) as f64, false)
        })
        .collect();
    set_hand_mods(g);
    let scorer = kernel::Scorer::new(levels, pol.jokers.clone(), 4.0, 3.0).expect("12 levels");
    let deck: Vec<kernel::Card> = g.full_deck.iter().map(info).collect();
    let n = (g.hand_size().max(1) as usize).min(deck.len());
    let mut s = seed ^ 0x9E37_79B9_7F4A_7C15;
    let mut next = || {
        s = s.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = s;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    };
    let mut out: Vec<f64> = (0..samples)
        .map(|_| {
            let mut idx: Vec<usize> = (0..deck.len()).collect();
            for i in 0..n {
                let j = i + (next() % (deck.len() - i) as u64) as usize;
                idx.swap(i, j);
            }
            let mut infos: Vec<kernel::Card> = idx[..n].iter().map(|&p| deck[p]).collect();
            for c in infos.iter_mut() {
                c.debuff = false;
            }
            candidates(&infos)
                .into_iter()
                .map(|combo| {
                    let cs: Vec<kernel::Card> = combo.iter().map(|&p| infos[p]).collect();
                    let (name, sc) = kernel::classify(&cs);
                    scorer.score(&infos, &combo, name, &sc)
                })
                .fold(0.0, f64::max)
        })
        .collect();
    out.sort_by(|a, b| a.partial_cmp(b).unwrap());
    out
}

// ---------------------------------------------------------------------------
// Lab (`JEVLAB_EXP=free-discard`, set by jevbot): spend discards the play does not need when a held joker
// pays for them. Off unless FREE_DISCARD is set; the bot (decisions/play.rs) and the forecast's rollouts
// (Policy::decide) use the same choice, so the forecast values discard jokers the way the bot plays them.

pub static FREE_DISCARD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Lab (`rollout-discard2=S`): when behind, the rollout's discard compares a few keep sets (the old rule, the best
/// flush draw, the best straight draw, pairs, the best play) by their mean best score over S order-free redraws.
pub static SMART_DISCARD: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
/// Lab (`rollout-nodiscard`): rollouts never discard when behind (to measure how much their discards matter).
pub static NO_DISCARD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Lab (`rollout-behind=K`): rollouts discard only while K x (best play x hands left) < chips needed (default 1;
/// stored as f64 bits). K < 1 discards less.
pub static ROLLOUT_BEHIND: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0x3FF0000000000000);
/// Lab (`extra-chips`): kernel cards carry their permanent bonus chips (Hiker); they scored without them.
pub static EXTRA_CHIPS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Free discards the rollouts took (lab diagnostics).
pub static FREE_DISCARDS_TAKEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// What the held jokers want discarded (kernel codes: suit 1-4 = H D C S, rank 2-14).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DiscardGoals {
    /// Castle: cards of this suit
    pub suit: Option<u8>,
    /// Mail-In Rebate: cards of this rank
    pub rank: Option<u8>,
    /// Hit the Road: Jacks
    pub jacks: bool,
    /// Faceless Joker: 3+ face cards at once
    pub faces3: bool,
    /// Trading Card: a single card as the round's first discard
    pub single_first: bool,
    /// Burnt Joker: the round's first discard levels its poker hand
    pub burnt_first: bool,
    /// Yorick: any discarded card counts
    pub any: bool,
    /// a held joker loses value on discards (Green Joker, Ramen, Delayed Gratification, Banner)
    pub blocked: bool,
}

impl DiscardGoals {
    /// From joker names (the game's labels) and Castle's suit / Mail-In Rebate's rank.
    pub fn from_names<'a>(names: impl Iterator<Item = &'a str>, castle_suit: Option<u8>, mail_rank: Option<u8>) -> DiscardGoals {
        let mut d = DiscardGoals::default();
        for n in names {
            match n {
                "Castle" => d.suit = castle_suit,
                "Mail-In Rebate" => d.rank = mail_rank,
                "Hit the Road" => d.jacks = true,
                "Faceless Joker" => d.faces3 = true,
                "Trading Card" => d.single_first = true,
                "Burnt Joker" => d.burnt_first = true,
                "Yorick" => d.any = true,
                "Green Joker" | "Ramen" | "Delayed Gratification" | "Banner" => d.blocked = true,
                _ => {}
            }
        }
        d
    }
    pub fn wants(&self) -> bool {
        !self.blocked && (self.suit.is_some() || self.rank.is_some() || self.jacks || self.faces3 || self.single_first || self.burnt_first || self.any)
    }
}

/// The free discard: up to 5 hand positions outside `keep` (the play we are about to make) and `forced`
/// that the jokers in `goals` pay for, or empty. `first` = no discard used yet this round. `main` = the
/// kernel hand index Burnt Joker should level when it can (the play's hand).
pub fn free_discard(infos: &[kernel::Card], keep: &[usize], forced: &[usize], goals: &DiscardGoals, first: bool, main: usize) -> Vec<usize> {
    if !goals.wants() {
        return vec![];
    }
    let mut spare: Vec<usize> = (0..infos.len()).filter(|p| !keep.contains(p) && !forced.contains(p) && !infos[*p].debuff).collect();
    spare.sort_by_key(|&p| rv(&infos[p])); // lowest first
    if spare.is_empty() {
        return vec![];
    }
    if first && goals.burnt_first {
        // the strongest poker hand the spares make, the play's own hand first; High Card is not worth a discard
        let sinfos: Vec<kernel::Card> = spare.iter().map(|&p| infos[p]).collect();
        let mut best: Option<(bool, usize, Vec<usize>)> = None;
        for c in candidates(&sinfos) {
            let mut c = c;
            c.sort_unstable();
            c.dedup();
            let cs: Vec<kernel::Card> = c.iter().map(|&q| sinfos[q]).collect();
            let (name, _) = kernel::classify(&cs);
            if HAND_NAMES[name] == "High Card" {
                continue;
            }
            let key = (name == main, usize::MAX - name);
            if best.as_ref().map_or(true, |b| key > (b.0, usize::MAX - b.1)) {
                best = Some((name == main, name, c));
            }
        }
        if let Some((_, _, c)) = best {
            return c.into_iter().map(|q| spare[q]).collect();
        }
    }
    if first && goals.single_first {
        return vec![spare[0]]; // Trading Card destroys it: the lowest spare
    }
    let face = |c: &kernel::Card| (11..=13).contains(&c.rank) && c.enh != kernel::STONE;
    let faces: Vec<usize> = spare.iter().copied().filter(|&p| face(&infos[p])).collect();
    let mut out: Vec<usize> = spare.iter().copied().filter(|&p| {
        let c = &infos[p];
        let stone = c.enh == kernel::STONE;
        goals.any
            || goals.suit.is_some_and(|s| !stone && (c.suit == s || c.enh == kernel::WILD))
            || goals.rank.is_some_and(|r| !stone && c.rank == r)
            || (goals.jacks && !stone && c.rank == 11)
            || (goals.faces3 && faces.len() >= 3 && face(c))
    }).collect();
    out.truncate(5);
    out
}

/// A planned regular discard, adjusted for Trading Card: as the round's first discard it is cut to its
/// lowest card (destroyed for $3); the rest can go in the next discard.
pub fn first_discard_adjust(toss: Vec<usize>, infos: &[kernel::Card], goals: &DiscardGoals, first: bool) -> Vec<usize> {
    if first && goals.single_first && !goals.blocked && toss.len() > 1 {
        return vec![*toss.iter().min_by_key(|&&p| rv(&infos[p])).unwrap()];
    }
    toss
}

/// rollout.Policy.discard
pub fn discard(infos: &[kernel::Card], forced: &[usize]) -> Vec<usize> {
    let n = infos.len();
    let live: Vec<usize> = (0..n).filter(|&p| !infos[p].debuff).collect();
    // Counter.most_common(1): highest count, ties by first insertion
    let mut suits: Vec<(u8, usize)> = Vec::new();
    let bump = |s: u8, suits: &mut Vec<(u8, usize)>| match suits.iter_mut().find(|(k, _)| *k == s) {
        Some((_, c)) => *c += 1,
        None => suits.push((s, 1)),
    };
    for &p in &live {
        let i = infos[p];
        if i.enh == kernel::WILD {
            for s in [1u8, 2, 3, 4] {
                bump(s, &mut suits);
            }
        } else if i.suit != 0 && i.enh != kernel::STONE {
            bump(i.suit, &mut suits);
        }
    }
    let (s, cnt) = suits.iter().fold(None, |best: Option<(u8, usize)>, &(k, c)| match best {
        Some((_, bc)) if bc >= c => best,
        _ => Some((k, c)),
    }).unwrap_or((0, 0));
    let keep: Vec<usize> = if cnt >= 4 {
        live.iter().copied().filter(|&p| infos[p].suit == s || infos[p].enh == kernel::WILD).collect()
    } else {
        let mut ranks: HashMap<u8, usize> = HashMap::new();
        for &p in &live {
            if infos[p].rank != 0 {
                *ranks.entry(infos[p].rank).or_insert(0) += 1;
            }
        }
        let k: Vec<usize> = live.iter().copied().filter(|&p| ranks.get(&infos[p].rank).copied().unwrap_or(0) >= 2).collect();
        if k.is_empty() {
            let mut hi = live.clone();
            hi.sort_by_key(|&p| -rv(&infos[p]));
            hi.into_iter().take(2).collect()
        } else {
            k
        }
    };
    let mut toss: Vec<usize> = (0..n).filter(|p| !keep.contains(p)).collect();
    toss.sort_by_key(|&p| (!infos[p].debuff, rv(&infos[p])));
    toss.truncate(5);
    for &f in forced {
        if !toss.contains(&f) {
            toss.truncate(4);
            toss.push(f);
        }
    }
    toss
}

/// Positions to toss for keeping `keep`: the rest, lowest first, at most 5, with the forced card (always selected).
fn toss_for(infos: &[kernel::Card], keep: &[usize], forced: &[usize]) -> Vec<usize> {
    let mut toss: Vec<usize> = (0..infos.len()).filter(|p| !keep.contains(p)).collect();
    toss.sort_by_key(|&p| (!infos[p].debuff, rv(&infos[p])));
    toss.truncate(5);
    for &f in forced {
        if !toss.contains(&f) {
            toss.truncate(4);
            toss.push(f);
        }
    }
    toss
}

/// The best score among rollout candidates for a hand (no boss rules: an estimate for the discard choice).
fn best_candidate_score(scorer: &kernel::Scorer, infos: &[kernel::Card]) -> f64 {
    let mut best = 0.0f64;
    for combo in candidates(infos) {
        let mut combo = combo;
        combo.sort_unstable();
        combo.dedup();
        let cs: Vec<kernel::Card> = combo.iter().map(|&p| infos[p]).collect();
        let (name, sc) = kernel::classify(&cs);
        best = best.max(scorer.score(infos, &combo, name, &sc));
    }
    best
}

/// `SMART_DISCARD`: the keep set whose order-free redraws score best on average (deterministic per hand).
fn smart_discard(g: &GameState, scorer: &kernel::Scorer, infos: &[kernel::Card], forced: &[usize], best_play: &[usize], samples: usize) -> Vec<usize> {
    let n = infos.len();
    let live: Vec<usize> = (0..n).filter(|&p| !infos[p].debuff && infos[p].rank != 0 && infos[p].enh != kernel::STONE).collect();
    let mut keeps: Vec<Vec<usize>> = Vec::new();
    let old = discard(infos, forced);
    keeps.push((0..n).filter(|p| !old.contains(p)).collect());
    // best flush draw: the suit with the most live cards (3+), Wild cards count for every suit
    if let Some((_, cards)) = (1u8..=4).map(|s| (s, live.iter().copied().filter(|&p| infos[p].suit == s || infos[p].enh == kernel::WILD).collect::<Vec<_>>()))
        .filter(|(_, c)| c.len() >= 3).max_by_key(|(_, c)| c.len()) {
        keeps.push(cards);
    }
    // best straight draw: the 5-rank window (A low or high) holding the most distinct ranks (3+), highest first
    const ORDER: [u8; 14] = [14, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14];
    let mut best_w: Option<Vec<usize>> = None;
    for top in (4..ORDER.len()).rev() {
        let mut w: Vec<usize> = Vec::new();
        for &r in &ORDER[top - 4..=top] {
            if let Some(&p) = live.iter().find(|&&p| infos[p].rank == r) {
                w.push(p);
            }
        }
        if w.len() >= 3 && best_w.as_ref().map_or(true, |b| w.len() > b.len()) {
            best_w = Some(w);
        }
    }
    if let Some(w) = best_w {
        keeps.push(w);
    }
    let mut cnt = [0usize; 15];
    for &p in &live {
        cnt[infos[p].rank as usize] += 1;
    }
    let pairs: Vec<usize> = live.iter().copied().filter(|&p| cnt[infos[p].rank as usize] >= 2).collect();
    if !pairs.is_empty() {
        keeps.push(pairs);
    }
    keeps.push(best_play.to_vec());
    let pile: Vec<kernel::Card> = g.draw_pile.iter().map(info).collect();
    if pile.is_empty() {
        return old;
    }
    // a fixed per-hand stream: the forecast stays reproducible and the game's own RNG is untouched
    let mut h: u64 = 0x9E37_79B9_7F4A_7C15 ^ (g.draw_pile.len() as u64);
    for c in &g.hand {
        h = h.wrapping_mul(6364136223846793005).wrapping_add(cards::uid_of(c) as u64);
    }
    let mut next = || {
        h = h.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (h >> 33) as usize
    };
    let mut best: Option<(f64, Vec<usize>)> = None;
    for keep in keeps {
        let toss = toss_for(infos, &keep, forced);
        if toss.is_empty() {
            continue;
        }
        let kept: Vec<kernel::Card> = (0..n).filter(|p| !toss.contains(p)).map(|p| infos[p]).collect();
        let draw = toss.len().min(pile.len());
        let mut total = 0.0;
        for _ in 0..samples {
            let mut idx: Vec<usize> = (0..pile.len()).collect();
            let mut hand = kept.clone();
            for k in 0..draw {
                let j = k + next() % (idx.len() - k);
                idx.swap(k, j);
                hand.push(pile[idx[k]]);
            }
            total += best_candidate_score(scorer, &hand);
        }
        let mean = total / samples as f64;
        if best.as_ref().map_or(true, |b| mean > b.0) {
            best = Some((mean, toss));
        }
    }
    best.map(|b| b.1).unwrap_or(old)
}

// ---------------------------------------------------------------------------
// rollout.play_horizon
// ---------------------------------------------------------------------------

pub type Row = (i32, String, String, i64, i64, bool);

pub fn act(g: &mut GameState, t: ActionType) {
    g.step(&Action::new(t));
}

/// rollout.use_planets
pub const SHOP: u8 = 0;
pub const BLIND_SELECT: u8 = 1;
pub const SELECTING_HAND: u8 = 2;

#[allow(non_snake_case)]
pub fn NO_ITEMS() -> ItemsDesc {
    ItemsDesc { targeted: HashMap::new(), safe: HashMap::new(), suit: None }
}

/// build.card_value: how much a hand card matters to the build (debuffed cards are never ranked).
pub fn card_value(c: &Card, suit: Option<&str>) -> f64 {
    if c.debuffed {
        return -1.0;
    }
    if c.enhancement == Enhancement::Stone {
        return 0.3;
    }
    let mut v = ("23456789TJQKA".find(c.rank.short()).unwrap() + 2) as f64 / 14.0;
    if c.enhancement != Enhancement::None || c.edition != Edition::None || c.seal != Seal::None {
        v += 0.5;
    }
    if let Some(s) = suit {
        v += if c.suit.as_str() == s || c.enhancement == Enhancement::Wild { 2.0 } else { 0.0 };
    }
    v
}

pub fn enh_code(e: Enhancement) -> &'static str {
    match e {
        Enhancement::None => "",
        Enhancement::Bonus => "BONUS",
        Enhancement::Mult => "MULT",
        Enhancement::Wild => "WILD",
        Enhancement::Glass => "GLASS",
        Enhancement::Steel => "STEEL",
        Enhancement::Stone => "STONE",
        Enhancement::Gold => "GOLD",
        Enhancement::Lucky => "LUCKY",
    }
}

/// tarots.plan: hand positions to target, Ok(None) when no use fits the build, Err when the Python
/// version would raise (best/held with every card debuffed).
pub fn plan(kind: &str, n: usize, arg: Option<&str>, hand: &[CardRef], suit: Option<&str>) -> Result<Option<Vec<usize>>, ()> {
    let cs: Vec<std::cell::Ref<Card>> = hand.iter().map(|c| c.borrow()).collect();
    if cs.len() < (if kind == "copy" { 2 } else { 1 }) {
        return Ok(None);
    }
    let idx: Vec<usize> = (0..cs.len()).filter(|&i| !cs[i].debuffed).collect();
    let val: Vec<f64> = (0..cs.len()).map(|i| card_value(&cs[i], suit)).collect();
    let mut order = idx.clone();
    order.sort_by(|&a, &b| val[b].partial_cmp(&val[a]).unwrap()); // stable, like sorted(key=-val)
    let some = |p: Vec<usize>| Ok(if p.is_empty() { None } else { Some(p) });
    match kind {
        "enhance" => {
            let arg = arg.unwrap_or("");
            let fresh: Vec<usize> = order.iter().copied().filter(|&i| cs[i].enhancement == Enhancement::None).collect();
            let pick: Vec<usize> = if arg == "WILD" {
                let Some(s) = suit else { return Ok(None) };
                fresh.into_iter().filter(|&i| cs[i].suit.as_str() != s).take(n).collect()
            } else if arg == "STEEL" || arg == "GOLD" || arg == "STONE" {
                fresh.into_iter().rev().take(n).collect()
            } else {
                fresh.into_iter().take(n).collect()
            };
            some(pick)
        }
        "suit" => {
            let arg = arg.unwrap_or("");
            if let Some(s) = suit {
                if s != arg {
                    return Ok(None);
                }
            }
            let pick: Vec<usize> = order.iter().rev().copied()
                .filter(|&i| cs[i].suit.as_str() != arg && !matches!(enh_code(cs[i].enhancement), "WILD" | "STONE"))
                .take(n).collect();
            some(pick)
        }
        "remove" => Ok(Some(order.iter().rev().copied().take(n).collect())),
        "rank_up" => some(order.iter().copied().filter(|&i| cs[i].rank != Rank::Ace).take(n).collect()),
        "copy" => {
            let mut best: Option<(usize, usize)> = None;
            for &i in &idx {
                for &j in &idx {
                    if i < j && best.map_or(true, |(a, b)| val[j] - val[i] > val[b] - val[a]) {
                        best = Some((i, j));
                    }
                }
            }
            match best {
                Some((i, j)) if val[j] - val[i] >= 0.3 => Ok(Some(vec![i, j])),
                _ => Ok(None),
            }
        }
        // v51: every hand card debuffed leaves no target: wait (Python raised here and fell back to Jackdaw,
        // which no longer exists, so a rollout reaching it twice crashed the forecast)
        "best" => Ok(order.first().map(|&i| vec![i])),
        "held" => Ok(order.last().map(|&i| vec![i])),
        _ => Ok(None),
    }
}

/// rollout_items.use_items: up to 8 uses, each the first usable card in slot order (planets always;
/// safe untargeted cards when their condition holds; targeted cards in a round, on tarots.plan's
/// targets). A card the engine refuses is not retried in the same state.
pub fn use_items(g: &mut GameState, it: &ItemsDesc, state: u8, failed: &mut HashSet<(String, u8)>) -> Result<(), String> {
    for _ in 0..8 {
        if g.consumables.is_empty() {
            return Ok(());
        }
        let free = g.joker_slots() - g.jokers.len() as i32;
        let mut chosen: Option<(usize, String, Vec<usize>)> = None;
        for (i, c) in g.consumables.iter().enumerate() {
            let spec = c.borrow().spec;
            let name = spec.name.to_string();
            if spec.kind == ConsumableKind::Planet {
                chosen = Some((i, name, vec![]));
                break;
            }
            if failed.contains(&(name.clone(), state)) {
                continue;
            }
            if let Some(cond) = it.safe.get(&name) {
                match cond.as_deref() {
                    Some("money4") if g.money < 4 => continue,
                    Some("joker_room") if free < 1 => continue,
                    Some("jokers") if g.jokers.is_empty() => continue,
                    _ => {}
                }
                chosen = Some((i, name, vec![]));
                break;
            }
            if state == SELECTING_HAND {
                if let Some((kind, n, arg)) = it.targeted.get(&name) {
                    match plan(kind, *n, arg.as_deref(), &g.hand, it.suit.as_deref()) {
                        Ok(Some(p)) => {
                            chosen = Some((i, name, p));
                            break;
                        }
                        Ok(None) => {}
                        Err(()) => return Err(STRICT_ABORT.into()),
                    }
                }
            }
        }
        let Some((i, name, mut targets)) = chosen else { return Ok(()) };
        targets.sort_unstable();
        let a = Action { r#type: ActionType::UseConsumable, index: i as i32, cards: targets };
        if g.is_legal(&a) {
            g.step(&a);
        } else {
            failed.insert((name, state));
        }
    }
    Ok(())
}

/// v60: forecast rollouts shop instead of keeping the build frozen, so money and open joker slots
/// are worth something: while a slot is free, the priciest joker affordable with ROLLOUT_SHOP_FLOOR dollars left
/// (price stands in for rarity), then the most played hand's planet while $4 stays (the bot's planet rule).
/// The shop forecast rebuilds the rollout's play policy after a buy (bot forecast.rs); the items forecast does not.
pub static ROLLOUT_SHOP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true); // v60
pub static ROLLOUT_SHOP_FLOOR: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(10);
/// Lab (`rollout-shop-first`): rollouts take the first affordable joker in the shop (in effect a random one), not the priciest.
pub static ROLLOUT_SHOP_FIRST: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Lab (`rollout-easy=K`): rollout blind targets / K, standing in for the real bot's stronger play (calibration probe).
pub static ROLLOUT_EASY: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0x3FF0000000000000); // 1.0
/// Lab (`rollout-easy-to=A`): ROLLOUT_EASY only for blinds at ante <= A (farm antes calibrated, the end left pessimistic).
pub static ROLLOUT_EASY_TO: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(99);
/// Lab (`rollout-last-discard`): rollouts may discard before their last hand when it cannot clear the blind.
pub static LAST_DISCARD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Lab `rollout-card-order`: rollouts play cards in their best-scoring order (Policy::best_card_order).
pub static CARD_ORDER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Lab (`rollout-shop-value`): rollouts take the affordable joker with the highest learned value (ROLLOUT_VALUE, by joker
/// key), price breaking ties, instead of the priciest.
pub static ROLLOUT_SHOP_VALUE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub static ROLLOUT_VALUE: std::sync::OnceLock<fn(&str) -> f64> = std::sync::OnceLock::new();
/// Lab (`rollout-free-first`): a free (tag) joker is bought before the priciest one.
pub static FREE_FIRST: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Lab (`rollout-swap=M`): with the joker slots full, rollouts sell their least valued joker (ROLLOUT_VALUE plus its
/// edition's, ROLLOUT_EDITION_VALUE) for an affordable shop joker worth at least M more. Off: NaN. Without it a rollout's
/// build is final once the slots fill (ante 4-5 in most games), whatever its shops offer.
pub static ROLLOUT_SWAP: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0x7FF8000000000000); // NaN
pub static ROLLOUT_EDITION_VALUE: std::sync::OnceLock<fn(&str) -> f64> = std::sync::OnceLock::new();

/// A joker's learned value for `rollout-swap`: the table's by key, plus its edition's.
fn swap_value(j: &rumbot_sim::jokers::JokerRef) -> f64 {
    let j = j.borrow();
    let key = rumbot_sim::joker_data::joker_row(j.spec.name).map_or("", |r| r.key);
    ROLLOUT_VALUE.get().map_or(0.0, |f| f(key)) + ROLLOUT_EDITION_VALUE.get().map_or(0.0, |f| f(&j.edition.as_str().to_uppercase()))
}

/// One `rollout-swap`: sells and buys, or returns false when no shop joker beats the weakest sellable one by `margin`.
/// Kept: Negative jokers (selling one frees no slot), eternal ones, and any that grew past its starting counter (the
/// table values a fresh copy).
fn rollout_swap(g: &mut GameState, margin: f64, floor: i32) -> bool {
    let weakest = g.jokers.iter().enumerate()
        .filter(|(_, j)| {
            let j = j.borrow();
            !j.eternal && j.edition != rumbot_sim::cards::Edition::Negative && j.counter <= j.spec.init_counter
        })
        .map(|(i, j)| (i, swap_value(j)))
        .min_by(|a, b| a.1.total_cmp(&b.1));
    let Some((out, worst)) = weakest else { return false };
    let money = g.money + g.sell_value(&g.jokers[out]);
    let Some(shop) = g.shop.as_ref() else { return false };
    let best = shop.slots.iter().enumerate()
        .filter(|(_, sl)| sl.joker.is_some() && money - g.slot_price(sl) >= floor)
        .map(|(i, sl)| (i, swap_value(sl.joker.as_ref().unwrap())))
        .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)));
    let Some((buy, value)) = best else { return false };
    if value < worst + margin {
        return false;
    }
    let sell = Action::at(ActionType::SellJoker, out as i32);
    if !g.is_legal(&sell) {
        return false;
    }
    g.step(&sell);
    let a = Action::at(ActionType::Buy, buy as i32);
    if !g.is_legal(&a) {
        return false;
    }
    g.step(&a);
    true
}

fn rollout_shop(g: &mut GameState) {
    let floor = ROLLOUT_SHOP_FLOOR.load(std::sync::atomic::Ordering::Relaxed);
    let swap = f64::from_bits(ROLLOUT_SWAP.load(std::sync::atomic::Ordering::Relaxed));
    loop {
        if (g.jokers.len() as i32) >= g.joker_slots() {
            // each swap takes a joker out of the shop, so this ends
            if !swap.is_nan() && rollout_swap(g, swap, floor) {
                continue;
            }
            break;
        }
        let Some(shop) = g.shop.as_ref() else { return };
        let pick = shop.slots.iter().enumerate()
            .filter(|(_, sl)| sl.joker.is_some() && g.money - g.slot_price(sl) >= floor)
            // a free joker (a tag's) first, then the priciest
            .max_by_key(|(i, sl)| {
                let free = FREE_FIRST.load(std::sync::atomic::Ordering::Relaxed) && g.slot_price(sl) == 0;
                let value = match (ROLLOUT_SHOP_VALUE.load(std::sync::atomic::Ordering::Relaxed), ROLLOUT_VALUE.get()) {
                    (true, Some(f)) => {
                        let name = sl.joker.as_ref().unwrap().borrow().spec.name;
                        (1000.0 * rumbot_sim::joker_data::joker_row(name).map_or(0.0, |r| f(r.key))).round() as i64
                    }
                    _ => 0,
                };
                if ROLLOUT_SHOP_FIRST.load(std::sync::atomic::Ordering::Relaxed) { (free, 0, 0, std::cmp::Reverse(*i)) } else { (free, value, g.slot_price(sl), std::cmp::Reverse(*i)) }
            })
            .map(|(i, _)| i);
        let Some(i) = pick else { break };
        let a = Action::at(ActionType::Buy, i as i32);
        if !g.is_legal(&a) {
            break;
        }
        g.step(&a);
    }
    let mut top: Option<(HandType, i32)> = None;
    for (h, &n) in g.hand_levels.plays.iter() {
        if n > 0 && top.map_or(true, |t| n > t.1) {
            top = Some((*h, n));
        }
    }
    let Some((hand, _)) = top else { return };
    let name = rumbot_sim::hands::planet_for_hand(hand);
    loop {
        let Some(shop) = g.shop.as_ref() else { return };
        let pick = shop.slots.iter().position(|sl| sl.consumable.is_some_and(|c| c.name == name) && g.money - g.slot_price(sl) >= 4);
        let Some(i) = pick else { return };
        let a = Action::at(ActionType::BuyAndUse, i as i32);
        if !g.is_legal(&a) {
            return;
        }
        g.step(&a);
    }
}

pub fn use_planets(g: &mut GameState) {
    let mut i = 0;
    while i < g.consumables.len() {
        let planet = g.consumables[i].borrow().spec.kind == ConsumableKind::Planet;
        if planet {
            let a = Action::at(ActionType::UseConsumable, i as i32);
            if g.is_legal(&a) {
                g.step(&a);
                continue;
            }
        }
        i += 1;
    }
}

pub fn card_str(c: &CardRef) -> String {
    let c = c.borrow();
    let mut s = format!("{}{}", c.rank.short(), c.suit.as_str());
    if c.seal != Seal::None {
        s.push_str(&format!("[{}]", c.seal.as_str()));
    }
    if c.enhancement != Enhancement::None {
        s.push_str(&format!("[{}]", c.enhancement.as_str()));
    }
    s
}

/// One Playing-phase move with the rollouts' play logic (`Policy::decide`, the lab card order, the legal
/// fallback): the move `play_horizon_rebuild` makes in a round. Lab tooling (rlenv) plays rounds with it too.
pub fn policy_step(g: &mut GameState, pol: &Policy, mut trace: Option<&mut Vec<String>>) {
    let (is_discard, idx) = pol.decide(g);
    if let Some(t) = trace.as_mut() {
        let hand: Vec<String> = g.hand.iter().map(card_str).collect();
        let counters: Vec<String> = g.jokers.iter().map(|j| format!("{:?}", j.borrow().counter)).collect();
        t.push(format!("{} {:?} hand={} chips={} hl={} dl={} counters=[{}] jk={}", if is_discard { "discard" } else { "play" }, idx,
                       hand.join(","), g.chips_scored, g.hands_left, g.discards_left, counters.join(","), g.jokers.iter().map(|j| j.borrow().spec.name.to_string()).collect::<Vec<_>>().join("|")));
    }
    let t = if is_discard { ActionType::Discard } else { ActionType::Play };
    let mut idx = idx;
    idx.sort_unstable(); // rumbot-sim wants positions in order; Jackdaw takes any order
    if !is_discard && CARD_ORDER.load(std::sync::atomic::Ordering::Relaxed) {
        if let Some(order) = pol.best_card_order(g, &idx) {
            // lab `rollout-card-order`: the played cards first in their best-scoring order (as the bot, v74)
            let old = g.hand.clone();
            g.hand = order.iter().map(|&p| old[p].clone()).collect();
            idx = (0..idx.len()).collect();
        }
    }
    let a = Action::with_cards(t, idx);
    if g.is_legal(&a) {
        g.step(&a);
    } else {
        let forced: Vec<usize> = match &g.forced_card {
            Some(f) => {
                let uid = cards::uid_of(f);
                g.hand.iter().position(|c| cards::uid_of(c) == uid).into_iter().collect()
            }
            None => vec![],
        };
        g.step(&Action::with_cards(ActionType::Play, if forced.is_empty() { vec![0] } else { forced }));
    }
}

/// Lab tooling (rlenv): play the current round to its end (phase leaves Playing) with the rollouts' round
/// player, items used as in `play_horizon_rebuild` (`use_items` and the policy refresh before each move).
/// Returns false when the hand is empty with the round still on (a rollout counts that as lost).
pub fn play_round(g: &mut GameState, pol: &mut Policy, items: Option<&ItemsDesc>, failed: &mut HashSet<(String, u8)>, mut rebuild: Option<Rebuild>, max_steps: usize) -> Result<bool, String> {
    let mut uids: Vec<u64> = g.jokers.iter().map(|j| j.borrow().uid).collect();
    let mut names = joker_names(g);
    for _ in 0..max_steps {
        if g.phase != Phase::Playing {
            return Ok(true);
        }
        if g.hand.is_empty() {
            return Ok(false);
        }
        if let Some(it) = items {
            if !g.consumables.is_empty() {
                use_items(g, it, SELECTING_HAND, failed)?;
                refresh_or_rebuild(g, pol, &mut uids, &mut names, &mut rebuild)?;
                if g.hand.is_empty() {
                    return Ok(false);
                }
            }
        }
        policy_step(g, pol, None);
    }
    Err("round did not finish".into())
}

pub fn play_horizon(g: &mut GameState, policy: &Policy, bosses: usize, max_steps: usize) -> Result<Vec<Row>, String> {
    play_horizon_traced(g, policy, bosses, max_steps, None, None)
}

/// Returned by a strict rollout that reached a state rollout_items.play_horizon handles differently.
pub const STRICT_ABORT: &str = "strict: needs the Python rollout";

/// rollout_items.play_horizon's refresh: unchanged jokers keep the policy; removals drop their entries;
/// anything else (a joker added, Blueprint/Brainstorm in the policy) is STRICT_ABORT.
pub fn refresh_policy(g: &GameState, pol: &mut Policy, pol_uids: &mut Vec<u64>, pol_names: &mut Vec<String>) -> Result<(), String> {
    let cur: Vec<u64> = g.jokers.iter().map(|j| j.borrow().uid).collect();
    if cur == *pol_uids {
        return Ok(());
    }
    if pol_names.iter().any(|n| n == "Blueprint" || n == "Brainstorm") {
        return Err(STRICT_ABORT.into());
    }
    let mut keep = Vec::with_capacity(cur.len());
    for u in &cur {
        match pol_uids.iter().position(|p| p == u) {
            Some(i) => keep.push(i),
            None => return Err(STRICT_ABORT.into()),
        }
    }
    pol.jokers = keep.iter().map(|&i| pol.jokers[i].clone()).collect();
    *pol_names = keep.iter().map(|&i| pol_names[i].clone()).collect();
    *pol_uids = cur;
    Ok(())
}

pub fn joker_names(g: &GameState) -> Vec<String> {
    g.jokers.iter().map(|j| j.borrow().name().to_string()).collect()
}

/// items (v25, rollout_items): consumables are used like rollout_items.use_items (planets, safe
/// untargeted cards, tarots.plan targets in a round). Just after each blind select and after each use
/// in a round the policy is refreshed like Python's (refresh_policy: v27 drops removed jokers' entries);
/// an added joker or a copier returns STRICT_ABORT, and Python carries on. Without items: the shop
/// forecast's loop (rollout.play_horizon), planets only, and the policy never changes.
pub fn play_horizon_traced(g: &mut GameState, policy: &Policy, bosses: usize, max_steps: usize, trace: Option<&mut Vec<String>>, items: Option<&ItemsDesc>) -> Result<Vec<Row>, String> {
    play_horizon_rebuild(g, policy, bosses, max_steps, trace, items, None)
}

/// rollout_items.play_horizon's `_refresh` rebuild branch: when jokers were added (or a copier is in the
/// policy) Python rebuilds the policy from the jokers' current text (`policy_for`); `rebuild` does that.
/// Without it that case is STRICT_ABORT.
pub type Rebuild<'a> = &'a mut dyn FnMut(&GameState) -> Policy;

pub fn refresh_or_rebuild(g: &GameState, pol: &mut Policy, uids: &mut Vec<u64>, names: &mut Vec<String>, rebuild: &mut Option<Rebuild>) -> Result<(), String> {
    match refresh_policy(g, pol, uids, names) {
        Err(e) if e == STRICT_ABORT && rebuild.is_some() => {
            *pol = (rebuild.as_mut().unwrap())(g);
            *uids = g.jokers.iter().map(|j| j.borrow().uid).collect();
            *names = joker_names(g);
            Ok(())
        }
        r => r,
    }
}

pub fn play_horizon_rebuild(g: &mut GameState, policy: &Policy, bosses: usize, max_steps: usize, mut trace: Option<&mut Vec<String>>, items: Option<&ItemsDesc>, mut rebuild: Option<Rebuild>) -> Result<Vec<Row>, String> {
    let strict = items.is_some();
    let mut failed: HashSet<(String, u8)> = HashSet::new();
    let mut out: Vec<Row> = Vec::new();
    let mut cur: Option<(i32, String, String, i64)> = None;
    let mut done = 0;
    let mut recorded = false;
    // v27: the policy follows joker removals (Madness, Dagger, Popcorn eaten...) by dropping the removed
    // jokers' entries, like rollout_items.play_horizon; an added joker or a copier in the policy aborts.
    let mut pol = policy.clone();
    let mut pol_uids: Vec<u64> = g.jokers.iter().map(|j| j.borrow().uid).collect();
    let mut pol_names = joker_names(g);
    for _ in 0..max_steps {
        match g.phase {
            Phase::Shop => {
                match items {
                    Some(it) => use_items(g, it, SHOP, &mut failed)?,
                    None => use_planets(g),
                }
                if ROLLOUT_SHOP.load(std::sync::atomic::Ordering::Relaxed) {
                    rollout_shop(g);
                    // v60: the bought jokers steer the plays too (the shop forecast passes a rebuild)
                    if !strict && rebuild.is_some() && g.jokers.iter().map(|j| j.borrow().uid).collect::<Vec<u64>>() != pol_uids {
                        pol = (rebuild.as_mut().unwrap())(g);
                        pol_uids = g.jokers.iter().map(|j| j.borrow().uid).collect();
                        pol_names = joker_names(g);
                    }
                }
                act(g, ActionType::LeaveShop);
            }
            Phase::BlindSelect => {
                let typ = match g.blind_index {
                    0 => "Small",
                    1 => "Big",
                    _ => "Boss",
                };
                if let Some(it) = items {
                    if !g.consumables.is_empty() {
                        use_items(g, it, BLIND_SELECT, &mut failed)?;
                    }
                }
                act(g, ActionType::SelectBlind);
                failed.retain(|f| f.1 != SELECTING_HAND); // the bot retries targeted cards each round
                let k = f64::from_bits(ROLLOUT_EASY.load(std::sync::atomic::Ordering::Relaxed));
                if k != 1.0 && g.ante <= ROLLOUT_EASY_TO.load(std::sync::atomic::Ordering::Relaxed) {
                    if let Some(b) = g.blind.as_mut() {
                        b.target = (b.target as f64 / k) as i64;
                    }
                }
                // Python refreshes its policy right after the select (Madness, Riff-raff act in it)
                if strict {
                    refresh_or_rebuild(g, &mut pol, &mut pol_uids, &mut pol_names, &mut rebuild)?;
                }
                let b = g.blind.as_ref().ok_or("no blind after select")?;
                cur = Some((g.ante, typ.to_string(), b.name(), b.target));
                recorded = false;
            }
            Phase::Playing => {
                let (ante, typ, boss, target) = cur.clone().ok_or("playing without a blind")?;
                if g.hand.is_empty() {
                    out.push((ante, typ, boss, target, g.chips_scored, false));
                    return Ok(out);
                }
                if let Some(it) = items {
                    if !g.consumables.is_empty() {
                        use_items(g, it, SELECTING_HAND, &mut failed)?;
                        refresh_or_rebuild(g, &mut pol, &mut pol_uids, &mut pol_names, &mut rebuild)?; // Python refreshes here too
                        // an item that destroys cards can empty the hand: nothing left to play
                        if g.hand.is_empty() {
                            out.push((ante, typ, boss, target, g.chips_scored, false));
                            return Ok(out);
                        }
                    }
                }
                policy_step(g, &pol, trace.as_deref_mut());
            }
            Phase::RoundEval | Phase::GameOver | Phase::Won => {
                let (ante, typ, boss, target) = cur.clone().ok_or("round end without a blind")?;
                let cleared = g.phase != Phase::GameOver;
                if !recorded {
                    out.push((ante, typ.clone(), boss, target, g.chips_scored, cleared));
                    recorded = true;
                }
                let is_boss = typ == "Boss";
                if is_boss {
                    done += 1;
                }
                // Jackdaw sets `won` when the final boss is beaten (still in ROUND_EVAL).
                let won = g.phase == Phase::Won || (is_boss && cleared && ante >= 8 && !g.endless);
                if !cleared || done >= bosses || won {
                    return Ok(out);
                }
                act(g, ActionType::CashOut);
            }
            Phase::Pack => act(g, ActionType::SkipPack),
        }
    }
    Err("rollout did not finish".into())
}

// ---------------------------------------------------------------------------
