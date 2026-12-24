//! Rust `scripts/policy_lab.py` for arms E (`bot-forecast-long`) and F (`bot-forecast-items`, `--arm F`): the real bot (JevBot + decisions)
//! with CodeJev standing in for JEV, on rumbot, RED deck / WHITE stake. One game per worker thread.
//!
//!   jevlab --set sim30-a [--limit 8] --jobs 8 [--name rust-E] [--out runs/_policy_lab]
//!   jevlab --seeds A,B,C --jobs 3
//! Writes `<out>/<name>/results.jsonl` with the keys of policy_lab.py `_play_bot`.

use jevbot::codejev::CodeJev;
use jevbot::engine::RumbotGame;
use jevbot::iface::SharedOracle;
use jevbot::jev_bot::{JevBot, RealClock, Stop};
use jevbot::oracle::RustOracle;
use jevbot::recorder::SystemClock;
use serde_json::{json, Map, Value};
use std::cell::RefCell;
use std::io::Write;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

static ARM_F: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The lab arm name (policy_lab.BOT_ARMS key).
fn arm() -> &'static str {
    if ARM_F.load(Ordering::SeqCst) { "bot-forecast-items" } else { "bot-forecast-long" }
}

fn seed_set(name: &str) -> Option<Vec<String>> {
    jevbot::benchmark::set(name).map(|s| s.iter().map(|x| x.to_string()).collect())
}

fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or(0.0)
}
fn r1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

/// Wraps the game: records every call as a trace "call" line (method, params, ok/err) into `log`.
struct RecGame {
    inner: Box<dyn jevbot::iface::Game>,
    log: Rc<RefCell<Vec<Value>>>,
    /// record the calls (only needed for JEVLAB_TRACE)
    rec: bool,
}
impl jevbot::iface::Game for RecGame {
    fn call(&mut self, method: &str, params: Option<&Value>) -> Result<Value, jevbot::iface::RpcError> {
        let r = jevbot::prof::time(if method == "gamestate" { "game.gamestate" } else { "game.act" }, || self.inner.call(method, params));
        if !self.rec {
            return r;
        }
        let mut rec = json!({"k": "call", "method": method, "params": params.cloned().unwrap_or(Value::Null)});
        match &r {
            Ok(v) => rec["ok"] = v.clone(),
            Err(e) => rec["err"] = json!({"code": e.code, "message": e.message, "name": e.name}),
        }
        self.log.borrow_mut().push(rec);
        r
    }
    fn backend(&self) -> &str {
        self.inner.backend()
    }
}

/// The rumbot game, shared between the bot (through `RecGame`) and the lab's RL driver; with the advisor
/// (JEVLAB_RLADVISE) every action call the bot makes outside rounds in the advised antes goes through it first.
struct SharedGame(Rc<RefCell<RumbotGame>>, Option<Rc<RefCell<Advisor>>>);
impl jevbot::iface::Game for SharedGame {
    fn call(&mut self, method: &str, params: Option<&Value>) -> Result<Value, jevbot::iface::RpcError> {
        if let Some(adv) = &self.1 {
            if !matches!(method, "gamestate" | "menu" | "start" | "health" | "rearrange" | "play" | "discard") {
                if let Some(r) = adv.borrow_mut().advise(&self.0, method, params) {
                    return r;
                }
            }
        }
        self.0.borrow_mut().call(method, params)
    }
    fn backend(&self) -> &str {
        jevbot::engine::BACKEND_NAME
    }
}

/// JEVLAB_RLPOLICY=<weights.brlw>: the network (rlcore::net) takes every decision outside a round; JEVLAB_RLTEMP=T
/// samples at temperature T (argmax without it), JEVLAB_RLSEED=K seeds the sampling.
static RL_NET: std::sync::OnceLock<Option<rlcore::net::Net>> = std::sync::OnceLock::new();
fn rl_net() -> Option<&'static rlcore::net::Net> {
    RL_NET
        .get_or_init(|| std::env::var_os("JEVLAB_RLPOLICY").map(|p| rlcore::net::Net::load(std::path::Path::new(&p)).unwrap_or_else(|e| panic!("JEVLAB_RLPOLICY: {e}"))))
        .as_ref()
}

struct RlDriver {
    game: Rc<RefCell<RumbotGame>>,
    net: &'static rlcore::net::Net,
    temp: Option<f32>,
    rng: u64,
    enc: rlcore::obs::Encoder,
    decisions: u64,
    reorders: u64,
    targets_planned: u64,
    targets_fallback: u64,
    /// schema v2: a joker swap is stepped as its sale, then (the next shop decision) this buy
    pending_buy: Option<(String, Value)>,
    swaps: u64,
    /// the JEVLAB_RLLOG logger, told which sales are swaps (rlcore::log::GameLog::explicit)
    log: Option<Rc<RefCell<rlcore::log::GameLog>>>,
    /// milestone 6 interventions (lab): JEVLAB_RLREROLL, JEVLAB_RLNOGLYPH
    override_rerolls: u64,
    override_records: Vec<u32>,
    after_override: bool,
    buys_after_override: u64,
    swaps_after_override: u64,
}

/// JEVLAB_RLREROLL=interest | <dollars>: when the network leaves a shop where a reroll is legal and the money after
/// paying for it stays at or above the floor, reroll instead (the network then chooses among the new offers; the
/// rule applies again). "interest": the floor is where interest is maxed ($5 x the interest cap: $25, more with Seed
/// Money / Money Tree; $0 for a deck without interest); a number: that floor. Unset: off.
fn rl_reroll_floor(g: &rumbot_sim::game::GameState) -> Option<i32> {
    static V: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    match V.get_or_init(|| std::env::var("JEVLAB_RLREROLL").ok()).as_deref() {
        None => None,
        Some("interest") => Some(if g.deck_config().no_interest { 0 } else { 5 * g.interest_cap() }),
        Some(x) => Some(x.parse().unwrap_or_else(|_| panic!("JEVLAB_RLREROLL={x}: interest | dollars"))),
    }
}

/// JEVLAB_RLANTES=lo-hi[,lo-hi ...] (with JEVLAB_RLPOLICY): the antes in which the network decides outside rounds.
fn rl_antes() -> Option<&'static [(i64, i64)]> {
    static V: std::sync::OnceLock<Option<Vec<(i64, i64)>>> = std::sync::OnceLock::new();
    V.get_or_init(|| {
        std::env::var("JEVLAB_RLANTES").ok().map(|x| {
            x.split(',')
                .map(|r| {
                    let (a, b) = r.split_once('-').unwrap_or_else(|| panic!("JEVLAB_RLANTES={x}: lo-hi[,lo-hi ...]"));
                    (a.parse().expect("JEVLAB_RLANTES lo"), b.parse().expect("JEVLAB_RLANTES hi"))
                })
                .collect()
        })
    })
    .as_deref()
}

/// JEVLAB_RLNOGLYPH=1: the network may not buy Hieroglyph or Petroglyph (their ids leave the mask).
fn rl_no_glyph() -> bool {
    static V: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *V.get_or_init(|| std::env::var_os("JEVLAB_RLNOGLYPH").is_some())
}

/// JEVLAB_RLORDER: "v77" (default) runs v77's shop order rule below at every shop decision; "dagger" keeps only
/// its Ceremonial Dagger rule (RL speed: the search was half of config (b)'s CPU).
fn rl_order_dagger_only() -> bool {
    static V: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *V.get_or_init(|| match std::env::var("JEVLAB_RLORDER").as_deref() {
        Ok("dagger") => true,
        Ok("v77") | Err(_) => false,
        Ok(x) => panic!("JEVLAB_RLORDER={x}: v77 | dagger"),
    })
}

/// v77's joker order in the shop (strategy::auto_action's SHOP branch): Ceremonial Dagger last, then the searched
/// order (readiness::best_joker_order) when it keeps the Dagger last.
fn v77_shop_order(gs_: &Value) -> Option<Vec<usize>> {
    let jokers = jevbot::gs::cards_of(gs_, "jokers");
    let labels: Vec<&str> = jokers.iter().map(|j| jevbot::gs::get(j, "label").as_str().unwrap_or("")).collect();
    let ident: Vec<usize> = (0..jokers.len()).collect();
    let dl = jevbot::strategy::dagger_last(&labels, ident.clone());
    if dl != ident {
        return Some(dl);
    }
    if rl_order_dagger_only() {
        // JEVLAB_RLORDER=dagger: no order search in the shop; the round's own reorder (v75 round_order, at the
        // first SELECTING_HAND) puts the searched order back before anything scores
        return None;
    }
    let best = jevbot::readiness::best_joker_order(gs_, 12);
    let best = if labels.contains(&"Ceremonial Dagger") { best.filter(|o| jevbot::strategy::dagger_last(&labels, o.clone()) == *o) } else { best };
    best.filter(|o| *o != ident)
}

/// The BalatroBot call that steps rumbot action `a` through the bot's engine (engine/actions.rs, inverted).
fn rpc_of(a: &rumbot_sim::game::Action) -> (String, Value) {
    use rumbot_sim::game::ActionType as T;
    let i = a.index;
    let (m, p) = match a.r#type {
        T::SelectBlind => ("select", json!({})),
        T::SkipBlind => ("skip", json!({})),
        T::RerollBoss => ("reroll_boss", json!({})),
        T::CashOut => ("cash_out", json!({})),
        T::Reroll => ("reroll", json!({})),
        T::LeaveShop => ("next_round", json!({})),
        T::SkipPack => ("pack", json!({"skip": true})),
        T::Buy => ("buy", json!({"card": i})),
        T::BuyVoucher => ("buy", json!({"voucher": i})),
        T::BuyPack => ("buy", json!({"pack": i})),
        T::SellJoker => ("sell", json!({"joker": i})),
        T::SellConsumable => ("sell", json!({"consumable": i})),
        T::UseConsumable => ("use", json!({"consumable": i, "cards": a.cards})),
        T::PickPack => ("pack", json!({"card": i, "targets": a.cards})),
        t => panic!("no RPC for {t:?}"),
    };
    (m.to_string(), p)
}

/// JEVLAB_RLADVISE=B (with JEVLAB_RLPOLICY and JEVLAB_RLANTES): v77 plays the whole game, but in the given antes each
/// action it takes outside a round is first probed (the step hook vetoes it, so the game is unchanged), and the
/// network then chooses among the legal actions (no joker-swap entries: a swap is its sale and its buy) with B added
/// to the logit of v77's action; when it picks another action that one is played instead and v77 carries on from the
/// new state. With B large and a network that knows nothing it plays v77. Each decision is kept as
/// [step, v77's id, the chosen id (-1: the override failed and v77's action was played), ante] in
/// JEVLAB_RLLOG/<seed>.adv.json, so the learner can match it to the log's record of that step.
struct Advisor {
    net: &'static rlcore::net::Net,
    temp: Option<f32>,
    rng: u64,
    enc: rlcore::obs::Encoder,
    beta: f32,
    ranges: &'static [(i64, i64)],
    probe: Rc<RefCell<Option<Option<rumbot_sim::game::Action>>>>,
    log: Option<Rc<RefCell<rlcore::log::GameLog>>>,
    recs: Vec<Value>,
    decisions: u64,
    overrides: u64,
    failed: u64,
}

impl Advisor {
    fn uniform(&mut self) -> f64 {
        self.rng = self.rng.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.rng;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }

    /// None: not advised (the caller makes v77's call as is); Some: the call's result.
    fn advise(&mut self, game: &Rc<RefCell<RumbotGame>>, method: &str, params: Option<&Value>) -> Option<Result<Value, jevbot::iface::RpcError>> {
        let ante = {
            let eng = game.borrow();
            let g = eng.g.as_ref()?;
            if !rlcore::vocab::strategic_phase(g.phase) {
                return None;
            }
            g.ante as i64
        };
        if !self.ranges.iter().any(|&(lo, hi)| ante >= lo && ante <= hi) {
            return None;
        }
        *self.probe.borrow_mut() = Some(None);
        let r = jevbot::iface::Game::call(&mut *game.borrow_mut(), method, params);
        let probed = self.probe.borrow_mut().take().flatten();
        let a77 = match (r, probed) {
            (Err(e), Some(a)) if e.code == jevbot::engine::PROBE_CODE => a,
            (r, _) => return Some(r), // refused before any step (v77 sees the same error), or done without a step
        };
        let (id, id77, rpc) = {
            let eng = game.borrow();
            let g = eng.g.as_ref().unwrap();
            let id77 = match rlcore::vocab::vocab_of(g, &a77) {
                Ok(v) => v,
                Err(_) => return None,
            };
            let legal = rlcore::vocab::legal_with_ids(g);
            let mut mask: Vec<u16> = legal.iter().map(|(v, _)| *v as u16).collect();
            mask.sort_unstable();
            mask.dedup();
            if rl_no_glyph() {
                let n = rlcore::vocab::n_actions();
                mask.retain(|&v| {
                    let name = if (v as usize) < n { rlcore::vocab::action_name(v as usize) } else { "" };
                    name != "buy_voucher:v_hieroglyph" && name != "buy_voucher:v_petroglyph"
                });
            }
            if mask.len() < 2 || mask.binary_search(&(id77 as u16)).is_err() {
                return None;
            }
            let (oi, ov) = self.enc.encode(g);
            let u = if self.temp.is_some() { self.uniform() } else { 0.0 };
            let (id, _, _) = jevbot::prof::time("rl.net", || self.net.choose_biased(&oi, &ov, &mask, self.temp, u, Some((id77 as u16, self.beta))));
            let rpc = if id == id77 {
                None
            } else {
                let cands: Vec<rumbot_sim::game::Action> = legal.iter().filter(|(v, _)| *v == id).map(|(_, a)| a.clone()).collect();
                rlcore::vocab::to_action_from(g, &cands, None).map(|a| rpc_of(&a))
            };
            (id, id77, rpc)
        };
        let step = self.log.as_ref().map_or(0, |l| l.borrow().steps());
        self.decisions += 1;
        let (m, p) = match rpc {
            None => {
                self.recs.push(json!([step, id77, id, ante]));
                return None;
            }
            Some(x) => x,
        };
        let r = jevbot::iface::Game::call(&mut *game.borrow_mut(), &m, Some(&p));
        if r.is_ok() {
            self.overrides += 1;
            self.recs.push(json!([step, id77, id, ante]));
            Some(r)
        } else {
            self.failed += 1;
            self.recs.push(json!([step, id77, -1, ante]));
            None
        }
    }
}

impl RlDriver {
    fn uniform(&mut self) -> f64 {
        self.rng = self.rng.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.rng;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }

    fn decide(&mut self, gs_: &Value, handler: &str) -> Option<(String, Value)> {
        use rumbot_sim::game::{ActionType, PackChoice};
        if handler == "shop" {
            if let Some(b) = self.pending_buy.take() {
                return Some(b);
            }
            if let Some(o) = jevbot::prof::time("rl.v77_order", || v77_shop_order(gs_)) {
                self.reorders += 1;
                return Some(("rearrange".into(), json!({"jokers": o})));
            }
        }
        let game = self.game.clone();
        let eng = game.borrow();
        let g = eng.g.as_ref()?;
        if !rlcore::vocab::strategic_phase(g.phase) {
            return None;
        }
        let (oi, ov) = jevbot::prof::time("rl.encode", || self.enc.encode(g));
        let legal = jevbot::prof::time("rl.legal", || rlcore::vocab::legal_with_ids(g));
        let swaps = jevbot::prof::time("rl.swaps", || rlcore::vocab::legal_replaces(g));
        let mut mask: Vec<u16> = legal.iter().map(|(v, _)| *v as u16).chain(swaps.iter().map(|(v, _, _)| *v as u16)).collect();
        mask.sort_unstable();
        mask.dedup();
        if rl_no_glyph() {
            let n = rlcore::vocab::n_actions();
            mask.retain(|&v| {
                let name = if (v as usize) < n { rlcore::vocab::action_name(v as usize) } else { "" };
                name != "buy_voucher:v_hieroglyph" && name != "buy_voucher:v_petroglyph"
            });
        }
        if mask.is_empty() {
            return None;
        }
        let u = if self.temp.is_some() { self.uniform() } else { 0.0 };
        let (id, _, _) = jevbot::prof::time("rl.net", || self.net.choose(&oi, &ov, &mask, self.temp, u));
        if g.phase == rumbot_sim::game::Phase::Shop {
            if id == rlcore::vocab::LEAVE_SHOP {
                if let Some(floor) = rl_reroll_floor(g) {
                    let discount: i32 = g.vouchers.iter().map(|v| v.reroll_discount).sum();
                    let cost = g.shop.as_ref().map_or(i32::MAX, |sh| sh.reroll_cost(discount));
                    if mask.binary_search(&(rlcore::vocab::REROLL as u16)).is_ok() && g.money - cost >= floor {
                        self.override_rerolls += 1;
                        self.override_records.push(self.log.as_ref().map_or(0, |l| l.borrow().records()));
                        self.after_override = true;
                        self.decisions += 1;
                        return Some(("reroll".into(), json!({})));
                    }
                }
                self.after_override = false;
            } else if self.after_override {
                match rlcore::vocab::decode(id) {
                    Some((rlcore::vocab::Family::ReplaceJoker, _)) => self.swaps_after_override += 1,
                    Some((f, _)) if matches!(f, rlcore::vocab::Family::BuyJoker | rlcore::vocab::Family::BuyConsumable
                        | rlcore::vocab::Family::BuyVoucher | rlcore::vocab::Family::BuyPack | rlcore::vocab::Family::BuyCard) => self.buys_after_override += 1,
                    _ => {}
                }
            }
        }
        if let Some((_, sell, buy)) = swaps.iter().find(|(v, _, _)| *v == id) {
            self.swaps += 1;
            self.decisions += 1;
            if let Some(l) = &self.log {
                l.borrow_mut().swap_next = true;
            }
            self.pending_buy = Some(rpc_of(buy));
            return Some(rpc_of(sell));
        }
        let cands: Vec<rumbot_sim::game::Action> = legal.iter().filter(|(v, _)| *v == id).map(|(_, a)| a.clone()).collect();
        let mut a = rlcore::vocab::to_action_from(g, &cands, None)?;
        if !a.cards.is_empty() {
            // a targeted consumable: v77's own target chooser (tarots::plan on the build, as decisions/booster.rs)
            let name = match a.r#type {
                ActionType::PickPack => match &g.pack_options[a.index as usize] {
                    PackChoice::Consumable(spec) => Some(spec.name),
                    _ => None,
                },
                ActionType::UseConsumable => Some(g.consumables[a.index as usize].borrow().spec.name),
                _ => None,
            };
            let key = name.and_then(rumbot_sim::shop_pool::key_by_consumable_name);
            let planned = jevbot::prof::time("rl.targets", || key.and_then(|k| jevbot::tarots::plan(k, jevbot::gs::cards_of(gs_, "hand"), &jevbot::build::decide(gs_))));
            match planned.map(|(mut t, _)| {
                t.sort_unstable();
                t
            }) {
                Some(t) => match rlcore::vocab::to_action_from(g, &cands, Some(&t)) {
                    Some(b) if b.cards == t => {
                        a = b;
                        self.targets_planned += 1;
                    }
                    _ => self.targets_fallback += 1,
                },
                None => self.targets_fallback += 1,
            }
        }
        self.decisions += 1;
        Some(rpc_of(&a))
    }
}

/// Strip card `id` fields and timing keys, for comparison.
fn norm(v: &Value) -> Value {
    match jevbot::replay::strip_timing(v) {
        Value::Object(m) => Value::Object(m.into_iter().filter(|(k, _)| k != "id" && k != "sort_id").map(|(k, v)| (k, norm(&v))).collect()),
        Value::Array(a) => Value::Array(a.iter().map(norm).collect()),
        o => o,
    }
}

fn first_diff(a: &Value, b: &Value, path: &str) -> Option<String> {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            for (k, v) in x {
                match y.get(k) {
                    None => return Some(format!("{path}.{k}: rust {} vs python MISSING", jevbot::trace::short(v, 120))),
                    Some(w) => if let Some(d) = first_diff(v, w, &format!("{path}.{k}")) { return Some(d) },
                }
            }
            y.keys().find(|k| !x.contains_key(*k)).map(|k| format!("{path}.{k}: rust MISSING vs python {}", jevbot::trace::short(&y[k], 120)))
        }
        (Value::Array(x), Value::Array(y)) => {
            for i in 0..x.len().min(y.len()) {
                if let Some(d) = first_diff(&x[i], &y[i], &format!("{path}[{i}]")) { return Some(d) }
            }
            if x.len() != y.len() { Some(format!("{path}: len rust {} vs python {}", x.len(), y.len())) } else { None }
        }
        _ => if a == b { None } else { Some(format!("{path}: rust {} vs python {}", jevbot::trace::short(a, 120), jevbot::trace::short(b, 120))) },
    }
}

/// First differing call between the live log and the Python trace of `seed`.
fn diff_trace(seed: &str, log: &[Value]) -> String {
    let p = jevbot::trace::trace_files(arm()).into_iter().find(|p| p.to_string_lossy().contains(seed));
    let Some(p) = p else { return "no python trace".into() };
    let py: Vec<Value> = jevbot::trace::load_trace(&p).into_iter().filter(|r| r["k"] == "call").collect();
    for (i, r) in log.iter().enumerate() {
        let Some(w) = py.get(i) else { return format!("call {i}: python trace ended ({} calls), rust continues with {}", py.len(), r["method"]) };
        for key in ["method", "params", "ok", "err"] {
            let (a, b) = (norm(r.get(key).unwrap_or(&Value::Null)), norm(w.get(key).unwrap_or(&Value::Null)));
            if let Some(d) = first_diff(&a, &b, key) {
                let prev = if i > 0 { format!("{} {}", log[i - 1]["method"], jevbot::trace::short(&log[i - 1]["params"], 80)) } else { String::new() };
                return format!("call {i} ({} {}) after [{prev}]: {d}", r["method"], jevbot::trace::short(&r["params"], 80));
            }
        }
    }
    if py.len() > log.len() { format!("rust ended at call {} of {}", log.len(), py.len()) } else { "identical".into() }
}

/// JEVLAB_SNAPS=1: one snapshot per shop visit (value-model training data): money, jokers [key, edition],
/// hand levels {hand: [level, played]}, deck size and enhanced cards, hand size, vouchers.
fn snap(g: &Value) -> Value {
    let cards = |a: &str| g[a]["cards"].as_array().cloned().unwrap_or_default();
    let deck: Vec<Value> = cards("cards").into_iter().chain(cards("hand")).collect();
    let enh = deck.iter().filter(|c| c["modifier"]["enhancement"].as_str().is_some_and(|e| !e.is_empty())).count();
    let levels: Map<String, Value> = g["hands"].as_object().map(|h| h.iter()
        .map(|(k, v)| (k.clone(), json!([v["level"], v["played"]]))).collect()).unwrap_or_default();
    let vouchers: Vec<Value> = match &g["used_vouchers"] {
        Value::Object(m) => m.keys().map(|k| json!(k)).collect(),
        Value::Array(a) => a.clone(),
        _ => vec![],
    };
    let boss = g["blinds"].as_object().and_then(|b| b.values().find(|x| x["type"] == "BOSS")).map(|x| x["name"].clone()).unwrap_or(Value::Null);
    json!({"ante": g["ante_num"], "round": g["round_num"], "money": g["money"], "boss": boss,
           "jokers": cards("jokers").iter().map(|c| json!([c["key"], c["modifier"]["edition"]])).collect::<Vec<_>>(),
           "levels": levels, "deck": deck.len(), "enh": enh, "hand_size": g["hand"]["limit"], "vouchers": vouchers})
}

/// JEVLAB_FORK=<n>:<m>:<every>[:play=<bar>]: finish the run from a shop decision many times. At about one in <every>
/// forecast-backed shop decisions (by a hash of the seed) each option is taken by <n> forked copies of the game, each
/// with fresh luck (the same for every option) and the JEVLAB_RLPOLICY network deciding from there (no forecasts, no
/// round search). When the option with the most wins is not v77's pick, both are finished <m> more times by v77 itself.
/// The row's `fork` list holds every finish as blinds cleared (24 = won). With `play=<bar>` the game takes the
/// network's option when it wins at least <bar> more often than v77's pick, and nothing is finished by v77.
#[cfg(unix)]
mod fork {
    use super::*;
    pub static CHILD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

    pub struct Cfg {
        pub n: usize,
        pub m: usize,
        pub every: u64,
        pub play: Option<f64>,
    }

    pub fn cfg() -> Option<Cfg> {
        let s = std::env::var("JEVLAB_FORK").ok()?;
        let p: Vec<&str> = s.split(':').collect();
        assert!(p.len() >= 3, "JEVLAB_FORK=<n>:<m>:<every>[:play=<bar>]");
        let play = p.get(3).map(|x| x.strip_prefix("play=").and_then(|x| x.parse().ok()).expect("play=<bar>"));
        Some(Cfg { n: p[0].parse().unwrap(), m: p[1].parse().unwrap(), every: p[2].parse().unwrap(), play })
    }

    pub fn exit(code: i32) -> ! {
        unsafe { libc::_exit(code) }
    }

    /// Blinds cleared when the run is over (24: won); None while it goes on.
    pub fn finished(g: &rumbot_sim::game::GameState) -> Option<i32> {
        use rumbot_sim::game::Phase;
        match g.phase {
            Phase::Won => Some(24),
            Phase::GameOver => Some(((g.ante - 1) * 3 + g.blind_index as i32).clamp(0, 23)),
            _ => None,
        }
    }

    /// One copy of the game: None in the copy (its luck redrawn from `salt`, the network in charge if `fast`), its
    /// result in the parent (None if it crashed).
    pub fn run(game: &Rc<RefCell<RumbotGame>>, fast: &std::cell::Cell<bool>, use_net: bool, salt: &str) -> Option<Option<i32>> {
        let pid = unsafe { libc::fork() };
        assert!(pid >= 0, "fork failed");
        if pid == 0 {
            CHILD.store(true, Ordering::SeqCst);
            jevbot::recorder::MUTE.store(true, Ordering::SeqCst);
            fast.set(use_net);
            jevbot::experiment::FAST_PLAY.store(use_net, Ordering::SeqCst);
            let mut rg = game.borrow_mut();
            let g = rg.g.as_mut().unwrap();
            g.rng = rumbot_sim::rng::RunRng::new(format!("{}|{salt}", g.seed));
            g.rng.seeded("fork");
            return None;
        }
        let mut st = 0;
        unsafe { libc::waitpid(pid, &mut st, 0) };
        Some(if libc::WIFEXITED(st) && libc::WEXITSTATUS(st) <= 24 { Some(libc::WEXITSTATUS(st)) } else { None })
    }

    pub fn hook(seed: &str, c: Cfg, game: Rc<RefCell<RumbotGame>>, fast: Rc<std::cell::Cell<bool>>) -> jevbot::jev_bot::ForkHook {
        let seed = seed.to_string();
        let mut k = 0u64;
        Box::new(move |gs_, opts, cur| {
            k += 1;
            if CHILD.load(Ordering::SeqCst) || opts.len() < 2 || rumbot_sim::state::fnv1a64(format!("{seed}:{k}").as_bytes()) % c.every != 0 {
                return (cur, Value::Null);
            }
            let t = std::time::Instant::now();
            let mut net: Vec<Vec<Option<i32>>> = vec![Vec::new(); opts.len()];
            for s in 0..c.n {
                for o in 0..opts.len() {
                    match run(&game, &fast, true, &format!("{k}:{s}")) {
                        None => return (o, Value::Null),
                        Some(r) => net[o].push(r),
                    }
                }
            }
            let share = |v: &[Option<i32>]| v.iter().filter(|x| **x == Some(24)).count() as f64 / v.len().max(1) as f64;
            let mean = |v: &[Option<i32>]| v.iter().flatten().sum::<i32>() as f64 / v.iter().flatten().count().max(1) as f64;
            let top = (0..opts.len()).fold(cur, |b, o| if (share(&net[o]), mean(&net[o])) > (share(&net[b]), mean(&net[b])) { o } else { b });
            let secs = t.elapsed().as_secs_f64();
            let mut v77: Vec<Vec<Option<i32>>> = vec![Vec::new(); 2];
            if top != cur && c.play.is_none() {
                for s in 0..c.m {
                    for (j, o) in [cur, top].into_iter().enumerate() {
                        match run(&game, &fast, false, &format!("{k}:v{s}")) {
                            None => return (o, Value::Null),
                            Some(r) => v77[j].push(r),
                        }
                    }
                }
            }
            let pick = match c.play {
                Some(bar) if share(&net[top]) >= share(&net[cur]) + bar => top,
                _ => cur,
            };
            let ev = json!({"k": k, "ante": gs_["ante_num"], "round": gs_["round_num"], "money": gs_["money"], "cur": cur, "top": top, "pick": pick,
                "opts": opts.iter().map(|o| json!([o.0, o.1.chars().take(60).collect::<String>(), o.2, o.3])).collect::<Vec<_>>(),
                "net": net, "v77": v77, "net_s": r1(secs), "s": r1(t.elapsed().as_secs_f64())});
            (pick, ev)
        })
    }
}

fn play(seed: &str) -> Result<Value, String> {
    let t0 = std::time::Instant::now();
    let tmp = std::env::temp_dir().join(format!("plab_{}_{}", seed, std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let oracle: SharedOracle = Rc::new(RefCell::new(RustOracle));
    let calls: Rc<RefCell<Vec<Value>>> = Rc::new(RefCell::new(Vec::new()));
    let want_trace = std::env::var_os("JEVLAB_TRACE").is_some();
    let jev = CodeJev::new(ARM_F.load(Ordering::SeqCst), oracle.clone());
    // JEVLAB_RLLOG=<dir>: log every strategic rumbot action of this game for behaviour cloning (rlcore::log)
    let rl_dir = std::env::var_os("JEVLAB_RLLOG").map(std::path::PathBuf::from);
    let rl_log = rl_dir.as_ref().map(|_| Rc::new(RefCell::new(rlcore::log::GameLog::new(seed))));
    let mut rumbot = RumbotGame::new();
    let advise_beta: Option<f32> = std::env::var("JEVLAB_RLADVISE").ok().map(|x| x.parse().expect("JEVLAB_RLADVISE=<logit bias>"));
    let probe: Rc<RefCell<Option<Option<rumbot_sim::game::Action>>>> = Rc::new(RefCell::new(None));
    if rl_log.is_some() || advise_beta.is_some() {
        let l = rl_log.clone();
        let pr = probe.clone();
        rumbot.on_step = Some(Box::new(move |g, a| {
            let mut p = pr.borrow_mut();
            if p.is_some() {
                *p = Some(Some(a.clone()));
                return false;
            }
            drop(p);
            if let Some(l) = &l {
                l.borrow_mut().on_step(g, a);
            }
            true
        }));
    }
    let rumbot = Rc::new(RefCell::new(rumbot));
    let advisor = advise_beta.map(|beta| {
        let net = rl_net().expect("JEVLAB_RLADVISE needs JEVLAB_RLPOLICY");
        let k: u64 = std::env::var("JEVLAB_RLSEED").ok().and_then(|x| x.parse().ok()).unwrap_or(0);
        Rc::new(RefCell::new(Advisor {
            net,
            temp: std::env::var("JEVLAB_RLTEMP").ok().and_then(|x| x.parse().ok()),
            rng: rumbot_sim::state::fnv1a64(seed.as_bytes()) ^ k.wrapping_mul(0x9E37_79B9_7F4A_7C15),
            enc: rlcore::obs::Encoder::new(),
            beta,
            ranges: rl_antes().expect("JEVLAB_RLADVISE needs JEVLAB_RLANTES"),
            probe: probe.clone(),
            log: rl_log.clone(),
            recs: Vec::new(),
            decisions: 0,
            overrides: 0,
            failed: 0,
        }))
    });
    let mut bot = JevBot::new(
        "RED", "WHITE", "code-top-option", &tmp, Box::new(RecGame { inner: Box::new(SharedGame(rumbot.clone(), advisor.clone())), log: calls.clone(), rec: want_trace }), Box::new(jev), oracle,
        Box::new(RealClock::new()), "rust", "rust", "rust", Box::new(SystemClock),
    );
    if let (Some(l), Some(_)) = (&rl_log, rl_net()) {
        l.borrow_mut().explicit = true;
    }
    let rl_driver = rl_net().filter(|_| advisor.is_none()).map(|net| {
        let k: u64 = std::env::var("JEVLAB_RLSEED").ok().and_then(|x| x.parse().ok()).unwrap_or(0);
        Rc::new(RefCell::new(RlDriver {
            game: rumbot.clone(),
            net,
            temp: std::env::var("JEVLAB_RLTEMP").ok().and_then(|x| x.parse().ok()),
            rng: rumbot_sim::state::fnv1a64(seed.as_bytes()) ^ k.wrapping_mul(0x9E37_79B9_7F4A_7C15),
            enc: rlcore::obs::Encoder::new(),
            decisions: 0,
            reorders: 0,
            targets_planned: 0,
            targets_fallback: 0,
            pending_buy: None,
            swaps: 0,
            log: rl_log.clone(),
            override_rerolls: 0,
            override_records: Vec::new(),
            after_override: false,
            buys_after_override: 0,
            swaps_after_override: 0,
        }))
    });
    if let Some(d) = &rl_driver {
        let d = d.clone();
        bot.strategic = Some(Box::new(move |gs_, h| jevbot::prof::time("rl.hook", || d.borrow_mut().decide(gs_, h))));
    }
    // JEVLAB_RLANTES=lo-hi[,lo-hi ...]: the network decides outside rounds only while the game's ante (ante_num: after a
    // boss the ante has already turned, so that round's cash-out, its shop and the next blind select belong to the next
    // ante) is in one of the ranges; otherwise v77's own handlers decide. Counts the states each side took.
    let v77_decisions = Rc::new(std::cell::Cell::new(0u64));
    if let (Some(_), Some(ranges)) = (&rl_driver, rl_antes()) {
        let c = v77_decisions.clone();
        // the logger infers v77's swaps (a sale then a buy of that slot: one replace_joker record, as in v77's own
        // logs, bc-v77-s2) and takes the network's swaps from the driver; a record's side is its ante
        let log = rl_log.clone();
        bot.strategic_gate = Some(Box::new(move |gs_| {
            let a = jevbot::gs::int(jevbot::gs::get(gs_, "ante_num"));
            let mine = ranges.iter().any(|&(lo, hi)| a >= lo && a <= hi);
            if !mine {
                c.set(c.get() + 1);
            }
            if let Some(l) = &log {
                l.borrow_mut().explicit = mine;
            }
            mine
        }));
    }
    #[cfg(unix)]
    if let Some(c) = fork::cfg() {
        assert!(rl_net().is_some() && rl_antes().is_none() && advisor.is_none(), "JEVLAB_FORK needs JEVLAB_RLPOLICY alone");
        let fast = Rc::new(std::cell::Cell::new(false));
        let f = fast.clone();
        bot.strategic_gate = Some(Box::new(move |_| f.get()));
        bot.fork_hook = Some(fork::hook(seed, c, rumbot.clone(), fast));
    }
    let e = jevbot::experiment::get();
    bot.dec = jevbot::decisions::DecisionCfg::lab_with(e.fc_n.unwrap_or(64), e.fc_bosses.unwrap_or(3));
    if jevbot::experiment::fast_play() && !want_trace {
        bot.recorder.mem = Some(Vec::new());
    }
    bot.recorder.raw_states = want_trace; // only decisions.jsonl is read back
    bot.act("start", Some(&json!({"seed": seed, "deck": "RED", "stake": "WHITE"}))).map_err(|e| format!("start: {e:?}"))?;
    let mut engine_won = false;
    let want_snaps = std::env::var_os("JEVLAB_SNAPS").is_some();
    let (mut snaps, mut snapped) = (Vec::new(), std::collections::HashSet::new());
    for _ in 0..20000 {
        if want_snaps {
            if let Some(g) = bot.last_state.as_ref().filter(|g| g["state"] == "SHOP") {
                if snapped.insert(g["round_num"].to_string()) {
                    let mut s = snap(g);
                    if let Some(p) = jevbot::value_model::power_of_view(g) {
                        s["power"] = json!(p.iter().map(|x| (x * 1000.0).round() / 1000.0).collect::<Vec<f64>>());
                    }
                    snaps.push(s);
                }
            }
        }
        #[cfg(unix)]
        if fork::CHILD.load(Ordering::SeqCst) {
            if let Some(code) = rumbot.borrow().g.as_ref().and_then(fork::finished) {
                fork::exit(code);
            }
        }
        match jevbot::prof::time("bot.step", || bot.step()) {
            Ok(_) => {}
            Err(Stop::BenchmarkComplete) => break,
            Err(Stop::Runtime(m)) if m.contains("Victory reported") => {
                let g = bot.game.call("gamestate", None).map_err(|e| e.message)?;
                if g["won"] == json!(true) {
                    engine_won = true;
                    break;
                }
                return Err(m);
            }
            Err(e) => return Err(format!("{e:?}")),
        }
        if bot.stats.runs >= 1 && bot.last_state.as_ref().map_or(false, |g| g["state"] == "MENU") {
            break;
        }
    }
    let dir = bot.recorder.dir().ok_or("no run dir")?.to_path_buf();
    let summ: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("summary.json")).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let ev: Vec<Value> = match bot.recorder.mem.take() {
        Some(m) => m,
        None => std::fs::read_to_string(dir.join("decisions.jsonl")).map_err(|e| e.to_string())?
            .lines().filter(|l| !l.trim().is_empty()).map(|l| serde_json::from_str(l).unwrap()).collect(),
    };
    let kind = |e: &Value| e["kind"].as_str().unwrap_or("").to_string();
    let blinds = ev.iter().filter(|e| kind(e) == "round_end" && num(&e["scored"]) >= if num(&e["target"]) != 0.0 { num(&e["target"]) } else { 1.0 }).count();
    let rerolls = ev.iter().filter(|e| kind(e) == "action" && e["method"] == "reroll").count();
    let mut buys: Vec<Value> = ev.iter().filter(|e| kind(e) == "auto" && e["question"] == "shop")
        .map(|e| json!([e["ante"], "auto", e["desc"]])).collect();
    buys.extend(ev.iter().filter(|e| kind(e) == "decision" && e["question"] == "shop"
        && { let c = e["choice"].as_str().unwrap_or(""); c.starts_with("buy") || c.starts_with("replace") })
        .map(|e| json!([e["ante"], "jev", e["choice"]])));
    let buys: Vec<Value> = buys.iter().map(|b| {
        let d = b[2].as_str().map(String::from).unwrap_or_else(|| b[2].to_string());
        json!([b[0], if d.contains("replace") { "swap" } else { "joker" }, b[2]])
    }).collect();
    // every event that ran a forecast (policy_lab.py counted only nonzero times, so a forecast that rounded
    // to 0.00 s went missing and the count depended on machine speed)
    let fs: Vec<f64> = ev.iter().filter_map(|e| e.get("forecast_seconds")).map(num).collect();
    let ifs: Vec<f64> = ev.iter().filter_map(|e| e.get("item_forecast_seconds")).map(num).collect();
    let won = summ["result"] == "won" || engine_won;
    let mut death = Value::Null;
    if !won {
        let ends: Vec<&Value> = ev.iter().filter(|e| kind(e) == "round_end").collect();
        let plays: Vec<&Value> = ev.iter().filter(|e| kind(e) == "outcome" && e["method"] == "play").collect();
        let last_end = ends.last().map_or(-1.0, |e| num(&e["id"]));
        let fatal: Vec<&&Value> = plays.iter().filter(|p| num(&p["id"]) > last_end).collect();
        let b = &bot._round_blind;
        let hands: Vec<f64> = fatal.iter().map(|p| num(&p["chips_delta"])).collect();
        let best = hands.iter().cloned().fold(0.0, f64::max);
        let jokers = plays.last().map(|p| p["jokers"].clone()).filter(|j| !j.is_null()).unwrap_or(json!([]));
        let eff = b.get("effect").cloned().filter(|e| e.as_str().map_or(!e.is_null(), |s| !s.is_empty())).unwrap_or(Value::Null);
        death = json!({"blind": b.get("name"), "type": b.get("type"), "effect": eff, "target": b.get("score").cloned().unwrap_or(json!(0)),
            "final": fatal.last().map_or(0.0, |p| num(&p["chips"])), "best_hand": best, "hands": hands.len(), "jokers": jokers});
    }
    let mut row = Map::new();
    let mut put = |k: &str, v: Value| { row.insert(k.into(), v); };
    put("seed", json!(seed));
    put("arm", json!(arm()));
    put("won", json!(won));
    put("ante", if won { json!(8) } else { summ["ante"].clone() });
    put("blinds", json!(blinds));
    put("round", summ["round"].clone());
    put("rerolls", json!(rerolls));
    put("reroll_spent", json!(0));
    put("spent", json!(0));
    put("buys", Value::Array(buys));
    put("forecasts", json!(fs.len()));
    put("forecast_errors", json!(0));
    put("forecast_s", json!(r1(fs.iter().sum())));
    put("game_errors", json!(bot.stats.errors));
    put("seconds", json!(r1(t0.elapsed().as_secs_f64())));
    put("death", death);
    put("prompt_version", summ["prompt_version"].clone());
    put("item_fc", json!(ifs.len()));
    put("item_fc_s", json!(r1(ifs.iter().sum())));
    if let Some(f) = ev.iter().find(|e| kind(e) == "flip") {
        put("flip", f.clone());
    }
    let fk: Vec<Value> = ev.iter().filter(|e| kind(e) == "fork").cloned().collect();
    if !fk.is_empty() {
        put("fork", Value::Array(fk));
    }
    let ag: Vec<Value> = ev.iter().filter(|e| kind(e) == "agent").cloned().collect();
    if !ag.is_empty() {
        put("agent", Value::Array(ag));
    }
    if let Some(d) = jevbot::experiment::get().agent_dir.as_ref() {
        let dd = std::path::Path::new(d).join("done");
        let _ = std::fs::create_dir_all(&dd);
        let _ = std::fs::write(dd.join(seed), "");
    }
    if want_snaps {
        put("snaps", Value::Array(snaps));
    }
    if !want_trace { let _ = std::fs::remove_dir_all(&tmp); }
    if want_trace {
        let log = calls.borrow();
        let d = std::path::PathBuf::from(std::env::var("JEVLAB_TRACE").unwrap());
        let _ = std::fs::create_dir_all(&d);
        use flate2::{write::GzEncoder, Compression};
        let mut gz = GzEncoder::new(std::fs::File::create(d.join(format!("{seed}.jsonl.gz"))).map_err(|e| e.to_string())?, Compression::fast());
        for r in log.iter() { writeln!(gz, "{r}").map_err(|e| e.to_string())?; }
        let _ = writeln!(gz, "{}", json!({"k": "end", "result": row}));
        eprintln!("{seed}: first divergence: {}", diff_trace(seed, &log));
    }
    if let Some(d) = &rl_driver {
        let d = d.borrow();
        row.insert("rl_decisions".into(), json!(d.decisions));
        row.insert("rl_reorders".into(), json!(d.reorders));
        row.insert("rl_targets_planned".into(), json!(d.targets_planned));
        row.insert("rl_targets_fallback".into(), json!(d.targets_fallback));
        row.insert("rl_swaps".into(), json!(d.swaps));
        if rl_antes().is_some() {
            row.insert("rl_v77_states".into(), json!(v77_decisions.get()));
        }
        if std::env::var_os("JEVLAB_RLREROLL").is_some() {
            row.insert("rl_override_rerolls".into(), json!(d.override_rerolls));
            row.insert("rl_override_records".into(), json!(d.override_records));
            row.insert("rl_buys_after_override".into(), json!(d.buys_after_override));
            row.insert("rl_swaps_after_override".into(), json!(d.swaps_after_override));
        }
    }
    if let Some(a) = &advisor {
        let a = a.borrow();
        row.insert("rl_decisions".into(), json!(a.decisions));
        row.insert("rl_overrides".into(), json!(a.overrides));
        row.insert("rl_override_failed".into(), json!(a.failed));
        if let Some(d) = &rl_dir {
            std::fs::create_dir_all(d).map_err(|e| format!("adv log: {e}"))?;
            let p = d.join(format!("{seed}.adv.json"));
            let tmp = d.join(format!("{seed}.adv.json.tmp"));
            std::fs::write(&tmp, serde_json::to_string(&a.recs).unwrap()).map_err(|e| format!("adv log: {e}"))?;
            std::fs::rename(&tmp, &p).map_err(|e| format!("adv log: {e}"))?;
        }
    }
    if let (Some(d), Some(l)) = (&rl_dir, &rl_log) {
        let t = std::time::Instant::now();
        let l = l.borrow();
        let i = |k: &str| row.get(k).and_then(Value::as_i64).unwrap_or(0) as i32;
        let (_, bytes) = l.write(d, won, i("ante"), i("blinds"), i("round")).map_err(|e| format!("rl log: {e}"))?;
        row.insert("rl_records".into(), json!(l.records()));
        row.insert("rl_unexpressible".into(), json!(l.counters.get("unexpressible").copied().unwrap_or(0)));
        row.insert("rl_bytes".into(), json!(bytes));
        row.insert("rl_s".into(), json!(((l.secs + t.elapsed().as_secs_f64()) * 1000.0).round() / 1000.0));
    }
    Ok(Value::Object(row))
}

fn main() {
    let _ = jevbot::experiment::get(); // JEVLAB_EXP flags, including simcore's FREE_DISCARD for the rollouts
    let _ = rlcore::obs::EXTRA.set(jevbot::gain::extra); // the RL_GAIN=1 observation blocks
    let a: Vec<String> = std::env::args().skip(1).collect();
    let opt = |k: &str| a.iter().position(|x| x == k).and_then(|i| a.get(i + 1)).cloned();
    let mut seeds: Vec<String> = match (opt("--seeds"), opt("--set")) {
        (Some(s), _) => s.split(',').map(String::from).collect(),
        (None, Some(n)) => seed_set(&n).unwrap_or_else(|| panic!("unknown seed set {n} (sim30-a, sim60-a, gap4-a)")),
        _ => panic!("usage: jevlab --set NAME | --seeds A,B  [--arm E|F] [--limit N] [--jobs N] [--name NAME] [--out DIR]"),
    };
    if let Some(l) = opt("--limit").and_then(|l| l.parse::<usize>().ok()) {
        seeds.truncate(l);
    }
    if let Some(x) = opt("--arm") {
        assert!(x == "E" || x == "F", "--arm E | F");
        ARM_F.store(x == "F", Ordering::SeqCst);
    }
    // games are independent (every cache is per game), so any number of threads gives the same rows
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    // agent-dir games spend most of their time waiting on the agent, so they may outnumber the cores
    let jobs: usize = opt("--jobs").and_then(|j| j.parse().ok()).unwrap_or(1).clamp(1, if jevbot::experiment::get().agent_dir.is_some() { 64 } else { cores });
    let name = opt("--name").unwrap_or_else(|| format!("rust-{}", arm()));
    let out = std::path::PathBuf::from(opt("--out").unwrap_or_else(|| "runs/_policy_lab".into())).join(&name);
    std::fs::create_dir_all(&out).expect("create out dir");
    let file = Mutex::new(std::fs::OpenOptions::new().create(true).append(true).open(out.join("results.jsonl")).expect("open results.jsonl"));
    let next = AtomicUsize::new(0);
    let t0 = std::time::Instant::now();
    std::thread::scope(|s| {
        for _ in 0..jobs {
            s.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::SeqCst);
                let Some(seed) = seeds.get(i) else { break };
                let r = std::panic::catch_unwind(|| jevbot::prof::time("GAME", || play(seed))).unwrap_or_else(|p| Err(jevbot::replay::panic_msg(&*p)));
                #[cfg(unix)]
                if fork::CHILD.load(Ordering::SeqCst) {
                    fork::exit(255); // a forked copy that did not end its run (an error or a panic) writes nothing
                }
                let row = r.unwrap_or_else(|e| json!({"seed": seed, "arm": arm(), "error": e}));
                // JEVLAB_RMDIRS=1 (RL training): also drop the run dir of a game that errored (a finished game's
                // is dropped anyway unless JEVLAB_TRACE)
                if std::env::var_os("JEVLAB_RMDIRS").is_some() && std::env::var_os("JEVLAB_TRACE").is_none() {
                    let _ = std::fs::remove_dir_all(std::env::temp_dir().join(format!("plab_{}_{}", seed, std::process::id())));
                }
                eprintln!("{seed}: ante {} won {} {}s", row["ante"], row["won"], row["seconds"]);
                writeln!(file.lock().unwrap(), "{row}").unwrap();
            });
        }
    });
    jevbot::prof::dump();
    if jevbot::experiment::get().free_discard {
        eprintln!("rollout free discards: {}", simcore::FREE_DISCARDS_TAKEN.load(Ordering::SeqCst));
    }
    println!("{} games, {jobs} threads, {:.1}s wall, {:.2}s/game wall -> {}", seeds.len(), t0.elapsed().as_secs_f64(), t0.elapsed().as_secs_f64() / seeds.len() as f64, out.display());
}
