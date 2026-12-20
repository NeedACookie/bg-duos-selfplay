//! M7: the user's real games as engine states. `sim/tools/extract_states.py` writes one
//! lobby state per round (`sim/data/states/<game>.json`); `game_at` turns a round into a
//! `Game` the value network and the bots can read, with the user in seat 0 and the
//! teammate in seat 1.
//!
//! What a state has, and what it lacks (facts of the log data):
//! - The user's board (stats, golden, Taunt / Divine Shield / Reborn / Windfury / Venomous)
//!   and hand at the end of the shop phase; tier, gold, team health and armor.
//! - Every player's tier and team health per round.
//! - Other players' boards only from combat stages: this round's for players who fought,
//!   otherwise the last one seen (stale). Never-seen boards are empty here. Stale boards
//!   are aged: Attack and Health × `AGE_GROWTH` per round since seen (measured rate).
//! - No enchantments or hidden counters on minions, no hands, gold or shops of others.
//!
//! Assumptions (my judgement):
//! - Tier-up cost: the next tier's base price when a player reached their tier, minus 1 per
//!   round since (the engine's rule), from the per-round tiers.
//! - Heroes are set when the card data has them (skins mapped to the base hero in the
//!   extractor); their once-per-game state (e.g. used powers) is fresh.

use crate::cards::{kw, CardDb, CardId};
use crate::game::Game;
use crate::minion::Minion;
use crate::shop::{tier_up_base, MAX_TIER};
use serde::Deserialize;

#[derive(Deserialize, Clone, Debug)]
pub struct RMinion {
    pub card: String,
    pub atk: i32,
    pub hp: i32,
    #[serde(default)]
    pub golden: bool,
    #[serde(default)]
    pub kw: Vec<String>,
}

#[derive(Deserialize, Clone, Debug)]
pub struct RPlayer {
    pub name: String,
    pub hero: String,
    pub tier: u8,
    pub board: Option<Vec<RMinion>>,
    pub seen: Option<u32>,
}

#[derive(Deserialize, Clone, Debug)]
pub struct RMe {
    pub name: String,
    pub hero: String,
    pub tier: u8,
    pub gold_max: i32,
    pub gold_left: i32,
    pub hp: i32,
    pub armor: i32,
    pub board: Vec<RMinion>,
    pub hand: Vec<String>,
}

#[derive(Deserialize, Clone, Debug)]
pub struct RTeam {
    pub team: u32,
    pub hp: i32,
    pub armor: i32,
    pub alive: bool,
    pub mine: bool,
    pub players: Vec<RPlayer>,
}

#[derive(Deserialize, Clone, Debug)]
pub struct RAction {
    pub kind: String,
    /// Target card id (buy, sell, pass), if logged.
    pub card: Option<String>,
    /// The logged card name (play: the played card's name).
    pub name: Option<String>,
}

#[derive(Deserialize, Clone, Debug)]
pub struct RRound {
    pub round: u32,
    pub me: RMe,
    pub mate: Option<RPlayer>,
    pub teams: Vec<RTeam>,
    /// The round's first shop (card ids), gold before the first action, and the actions.
    #[serde(default)]
    pub shop0: Vec<String>,
    /// [atk, hp] of each `shop0` card as shown (includes the tavern buffs).
    #[serde(default)]
    pub shop0_stats: Vec<[i32; 2]>,
    #[serde(default)]
    pub gold0: Option<i32>,
    #[serde(default)]
    pub actions: Vec<RAction>,
    /// Cards in hand at the start of the shop phase beyond the previous round's hand (see
    /// extract_states.py).
    #[serde(default)]
    pub hand_extra: Vec<String>,
}

#[derive(Deserialize, Clone, Debug)]
pub struct RealGame {
    pub game: String,
    pub duos: bool,
    pub complete: bool,
    pub place: Option<u8>,
    pub hero: String,
    pub rounds: Vec<RRound>,
}

impl RealGame {
    pub fn load(path: &std::path::Path) -> Result<Self, String> {
        let s = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        serde_json::from_str(&s).map_err(|e| e.to_string())
    }

    /// Every extracted game in `sim/data/states`, oldest first.
    pub fn load_all() -> Vec<RealGame> {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../data/states");
        let mut paths: Vec<_> = std::fs::read_dir(dir).map(|rd| rd.flatten().map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "json")).collect()).unwrap_or_default();
        paths.sort();
        paths.iter().filter_map(|p| RealGame::load(p).ok()).collect()
    }

    /// The round a player (by name) reached the tier they have in round index `i`.
    fn tier_since(&self, i: usize, name: &str) -> u32 {
        let tier_in = |r: &RRound| -> Option<u8> {
            if r.me.name == name { return Some(r.me.tier); }
            if let Some(m) = &r.mate { if m.name == name { return Some(m.tier); } }
            r.teams.iter().flat_map(|t| &t.players).find(|p| p.name == name).map(|p| p.tier)
        };
        let now = tier_in(&self.rounds[i]);
        let mut since = self.rounds[i].round;
        for r in self.rounds[..i].iter().rev() {
            if tier_in(r) != now { break; }
            since = r.round;
        }
        // tier 1 from the start: as if reached in round 1
        if now == Some(1) { 1 } else { since }
    }
}

/// What `game_at` couldn't carry over (for reports).
#[derive(Default, Debug, Clone)]
pub struct Gaps {
    /// Card ids the card data lacks (skipped).
    pub unknown_cards: Vec<String>,
    /// Players whose board was never seen (empty in the state).
    pub unseen_boards: usize,
    /// Boards from an earlier round than this one.
    pub stale_boards: usize,
}

fn make(db: &CardDb, m: &RMinion, eid: u32, gaps: &mut Gaps) -> Option<Minion> {
    let Some(c) = db.try_id(&m.card) else {
        gaps.unknown_cards.push(m.card.clone());
        return None;
    };
    let mut x = Minion::new(db, c, eid);
    x.atk = m.atk;
    x.hp = m.hp.max(1);
    x.max_hp = x.max_hp.max(x.hp);
    let shown = kw::TAUNT | kw::DIVINE_SHIELD | kw::REBORN | kw::WINDFURY | kw::VENOMOUS;
    x.kw &= !shown;
    for k in &m.kw {
        x.kw |= match k.as_str() {
            "taunt" => kw::TAUNT,
            "shield" => kw::DIVINE_SHIELD,
            "reborn" => kw::REBORN,
            "windfury" => kw::WINDFURY,
            "venom" => kw::VENOMOUS,
            _ => 0,
        };
    }
    // windfury from the card itself stays (Mega-Windfury is a card keyword, not logged)
    x.kw |= db.def(c).kw & kw::MEGA_WINDFURY;
    Some(x)
}

/// Round index `i` of `rg` as an engine game: the user in seat 0, the teammate in seat 1
/// (Duos), the other teams after. Returns the game, the user's seat and what's missing.
pub fn game_at<'a>(db: &'a CardDb, rg: &RealGame, i: usize, seed: u64) -> (Game<'a>, usize, Gaps) {
    game_at_with(db, rg, i, seed, AGE_GROWTH)
}

/// Per-round growth of a minion's Attack and Health, used to age boards last seen in an
/// earlier round. Measured 2026-12-19 on the user's 7 games: the mean stats per minion of
/// the same player between two sightings grew ×1.51 a round (median ×1.43, 165 pairs; a
/// board's total stats ×1.7, as boards also get more minions, which aging can't add).
pub const AGE_GROWTH: f32 = 1.5;

/// `game_at` with a chosen aging rate (1.0: stale boards as last seen).
pub fn game_at_with<'a>(db: &'a CardDb, rg: &RealGame, i: usize, seed: u64, growth: f32) -> (Game<'a>, usize, Gaps) {
    let r = &rg.rounds[i];
    let mut g = Game::new(db, rg.duos, seed);
    let per = if rg.duos { 2 } else { 1 };
    let mut gaps = Gaps::default();
    // team order: the user's team first
    let mut teams: Vec<&RTeam> = r.teams.iter().filter(|t| t.mine).collect();
    teams.extend(r.teams.iter().filter(|t| !t.mine));
    teams.truncate(g.teams.len());

    // heroes (seat order), then health / armor from the log
    let hero = |id: &str| db.try_id(id).unwrap_or(0);
    let mut picks = vec![0; g.seats.len()];
    picks[0] = hero(&r.me.hero);
    if let (Some(m), true) = (&r.mate, per == 2) { picks[1] = hero(&m.hero); }
    for (t, team) in teams.iter().enumerate().skip(1) {
        for (k, p) in team.players.iter().take(per).enumerate() {
            picks[t * per + k] = hero(&p.hero);
        }
    }
    g.set_heroes(&picks);
    g.turn = r.round;
    for (t, team) in teams.iter().enumerate() {
        g.teams[t].health = team.hp;
        g.teams[t].armor = team.armor;
        g.teams[t].place = if team.alive { 0 } else { g.teams.len() as u8 };
    }
    for t in teams.len()..g.teams.len() {
        g.teams[t].place = g.teams.len() as u8;
    }

    let mut eid = 1u32;
    let mut board = |v: &[RMinion], gaps: &mut Gaps| -> Vec<Minion> {
        v.iter().filter_map(|m| { eid += 1; make(db, m, eid, gaps) }).take(7).collect()
    };
    let cost = |tier: u8, since: u32| -> i32 {
        if tier >= MAX_TIER { 0 } else { (tier_up_base(rg.duos, tier + 1) - (r.round - since) as i32).max(0) }
    };
    // the user
    {
        let s = &mut g.seats[0];
        s.board = board(&r.me.board, &mut gaps);
        s.hand = r.me.hand.iter().filter_map(|c| {
            let m = RMinion { card: c.clone(), atk: 0, hp: 1, golden: false, kw: vec![] };
            make(db, &m, 0, &mut gaps).map(|mut x| { x.atk = db.def(x.card).atk; x.hp = db.def(x.card).hp.max(1); x.max_hp = x.hp; x })
        }).collect();
        for (k, m) in s.hand.iter_mut().enumerate() { m.eid = 100_000 + k as u32; }
        s.tier = r.me.tier;
        s.max_gold = r.me.gold_max;
        s.gold = r.me.gold_left;
        s.turn = r.round;
        s.tier_cost = cost(r.me.tier, rg.tier_since(i, &r.me.name));
    }
    // everyone else: last seen board
    let mut others: Vec<(usize, &RPlayer)> = Vec::new();
    if let (Some(m), true) = (&r.mate, per == 2) { others.push((1, m)); }
    for (t, team) in teams.iter().enumerate().skip(1) {
        for (k, p) in team.players.iter().take(per).enumerate() {
            others.push((t * per + k, p));
        }
    }
    for (seat, p) in others {
        let s = &mut g.seats[seat];
        match &p.board {
            Some(b) => {
                s.board = board(b, &mut gaps);
                let age = r.round.saturating_sub(p.seen.unwrap_or(r.round));
                if age > 0 {
                    gaps.stale_boards += 1;
                    let k = growth.powi(age as i32);
                    for m in s.board.iter_mut() {
                        m.atk = (m.atk as f32 * k).round() as i32;
                        m.hp = ((m.hp as f32 * k).round() as i32).max(1);
                        m.max_hp = m.max_hp.max(m.hp);
                    }
                }
            }
            None => { s.board.clear(); gaps.unseen_boards += 1; }
        }
        s.hand.clear();
        s.tier = p.tier;
        s.turn = r.round;
        s.tier_cost = cost(p.tier, rg.tier_since(i, &p.name));
    }
    // hero setup can open a Discover or queue picks (Marin, Tras'tath, …); a logged state
    // has none open
    for s in g.seats.iter_mut() {
        s.discover.clear();
        s.tk.queue.clear();
        s.pending.clear();
    }
    g.eid = eid + 1_000;
    // the other boards above are already the user's last-seen ones (aged): every team
    // "saw" them now, so the honest features use them as they are
    g.see_all_now();
    (g, 0, gaps)
}

/// The start of round index `i`'s shop phase (i ≥ 1): the end of the previous round,
/// then the engine's start of turn for every seat (gold, shops, tier-up discount, start-of-
/// turn effects), then the user's seat set to the log: this round's gold and first shop, and
/// the previous round's hand plus `hand_extra` (cards that arrived between rounds, as far as
/// the log shows). None for round 0 or a round without a logged shop.
///
/// Other seats play the turn as the engine deals it (their real shops aren't in the log).
/// Missing (my judgement that it's minor for a first decision): what the previous combat
/// changed on the user's board.
pub fn shop_start<'a>(db: &'a CardDb, rg: &RealGame, i: usize, seed: u64) -> Option<(Game<'a>, usize, Gaps)> {
    if i == 0 || rg.rounds[i].shop0.is_empty() {
        return None;
    }
    let r = &rg.rounds[i];
    let (mut g, seat, gaps) = game_at(db, rg, i - 1, seed);
    let prev_hand = g.seats[seat].hand.clone();
    g.begin_turn();
    debug_assert_eq!(g.turn, r.round);
    let s = &mut g.seats[seat];
    s.max_gold = r.me.gold_max;
    s.gold = r.gold0.unwrap_or(r.me.gold_max);
    // the shop as shown, with its buffs (`shop_buff` holds a slot's whole buff); the
    // smallest buff over its minions becomes the game-wide tavern buff (Staff of
    // Enrichment and the like) that Refreshes carry over; tribe or tier buffs beyond it
    // stay on their slots only (assumption)
    let shown: Vec<(CardId, [i32; 2])> = r.shop0.iter().enumerate()
        .filter_map(|(k, c)| db.try_id(c).map(|id| (id, r.shop0_stats.get(k).copied().unwrap_or([0, 0])))).collect();
    let extra: Vec<(i32, i32)> = shown.iter().map(|(c, st)| {
        let d = db.def(*c);
        if d.ctype == crate::cards::CardType::Minion && !r.shop0_stats.is_empty() {
            ((st[0] - d.atk).max(0), (st[1] - d.hp).max(0))
        } else {
            (0, 0)
        }
    }).collect();
    let minions: Vec<(i32, i32)> = shown.iter().zip(&extra)
        .filter(|((c, _), _)| db.def(*c).ctype == crate::cards::CardType::Minion).map(|(_, e)| *e).collect();
    let base = (minions.iter().map(|e| e.0).min().unwrap_or(0), minions.iter().map(|e| e.1).min().unwrap_or(0));
    s.fx.tavern_atk = base.0;
    s.fx.tavern_hp = base.1;
    s.shop = shown.iter().map(|(c, _)| *c).collect();
    s.shop_buff = extra;
    s.shop_disc = vec![0; s.shop.len()];
    s.frozen = false;
    s.done = false;
    s.actions = 0;
    s.discover.clear();
    s.tk.queue.clear();
    s.hand = prev_hand;
    let mut k = s.hand.len() as u32;
    for c in &r.hand_extra {
        if s.hand.len() >= crate::shop::HAND_MAX { break; }
        if let Some(id) = db.try_id(c) {
            let mut x = Minion::new(db, id, 200_000 + k);
            x.hp = x.hp.max(1);
            x.max_hp = x.max_hp.max(x.hp);
            s.hand.push(x);
            k += 1;
        }
    }
    Some((g, seat, gaps))
}

// ------------------------------------------------------------------ first-move scoring

use crate::game::Bot;
use crate::shop::Action;

/// A first move, grouped: Play / Pass / Hero Power by card, not by position or target.
pub fn group(g: &Game, seat: usize, a: Action) -> Option<String> {
    let db = g.db;
    let s = &g.seats[seat];
    let name = |c: u16| db.def(c).name.clone();
    Some(match a {
        Action::Buy(i) => format!("buy {}", name(*s.shop.get(i as usize)?)),
        Action::Sell(i) => format!("sell {}", name(s.board.get(i as usize)?.card)),
        Action::Play(h, _) | Action::Magnetize(h, _) => format!("play {}", name(s.hand.get(h as usize)?.card)),
        Action::Pass(h) => format!("pass {}", name(s.hand.get(h as usize)?.card)),
        Action::Refresh => "refresh".into(),
        Action::TierUp => "tier up".into(),
        Action::Freeze => "freeze".into(),
        Action::HeroPower(_) | Action::HeroPower2(_) => "hero power".into(),
        Action::EndTurn => "end turn".into(),
        Action::Move(..) | Action::Discover(_) | Action::Activate(..) => return None,
    })
}

/// The user's first logged action that is a move, as the same group name.
pub fn user_move(db: &CardDb, r: &RRound) -> Option<String> {
    let name = |c: &Option<String>| c.as_ref().and_then(|c| db.try_id(c)).map(|c| db.def(c).name.clone());
    for a in &r.actions {
        let m = match a.kind.as_str() {
            "buy" => name(&a.card).map(|n| format!("buy {n}")),
            "sell" => name(&a.card).map(|n| format!("sell {n}")),
            "pass" => name(&a.card).map(|n| format!("pass {n}")),
            "play" => a.name.clone().map(|n| format!("play {n}")),
            "reroll" => Some("refresh".into()),
            "upgrade" => Some("tier up".into()),
            "freeze" => Some("freeze".into()),
            "hero_power" => Some("hero power".into()),
            _ => None, // gains, received passes: not a decision
        };
        if m.is_some() {
            return m;
        }
    }
    None
}

/// One scored first move: its group name, the best variant's action, mean expected team
/// place and its standard error over the seeds.
#[derive(Clone, Debug)]
pub struct Scored {
    pub name: String,
    pub action: Action,
    pub mean: f32,
    pub se: f32,
}

/// Every legal first move of `seat` in `g`, grouped (see `group`), each scored the way the
/// value bot judges a choice: apply it on a copy (shop rolls seeded `reps` ways), let the
/// best plan finish the turn, and ask `net` for the expected team place (`sims` combats per
/// opponent team in its win-rate input). Sorted best first.
pub fn score_moves(g: &Game, seat: usize, net: &crate::nn::Mlp, reps: usize, sims: usize, salt: u64) -> Vec<Scored> {
    let places = (g.teams.len() - 1).max(1) as f32;
    let value = |g1: &Game| 1.0 + net.predict(&crate::features::encode(g1, seat, sims)) * places;
    let mut scratch = Vec::new();
    let ps = crate::value::plans(g.duos);
    let k = (0..ps.len()).map(|k| {
        let mut g1 = g.clone();
        let mut p = ps[k].clone();
        g1.recruit(seat, &mut p as &mut dyn Bot, &mut scratch);
        (k, value(&g1))
    }).fold((0, f32::MAX), |b, x| if x.1 < b.1 { x } else { b }).0;
    let mut legal = Vec::new();
    let mut g0 = g.clone();
    g0.legal(seat, &mut legal);
    let mut best: std::collections::BTreeMap<String, Scored> = std::collections::BTreeMap::new();
    for &a in &legal {
        let Some(name) = group(g, seat, a) else { continue };
        let vs: Vec<f32> = (0..reps.max(1)).map(|rep| {
            let mut g1 = g.clone();
            g1.log.clear();
            g1.rng = crate::rng::Rng::new((salt << 20) ^ (rep as u64 + 1).wrapping_mul(0x9E37_79B9));
            g1.apply(seat, a);
            let mut p = ps[k].clone();
            g1.recruit(seat, &mut p as &mut dyn Bot, &mut scratch);
            value(&g1)
        }).collect();
        let n = vs.len() as f32;
        let m = vs.iter().sum::<f32>() / n;
        let var = vs.iter().map(|v| (v - m).powi(2)).sum::<f32>() / (n - 1.0).max(1.0);
        let se = (var / n).sqrt();
        let e = best.entry(name.clone()).or_insert(Scored { name, action: a, mean: f32::MAX, se: 0.0 });
        if m < e.mean {
            e.action = a;
            e.mean = m;
            e.se = se;
        }
    }
    let mut v: Vec<Scored> = best.into_values().collect();
    v.sort_by(|a, b| a.mean.total_cmp(&b.mean));
    v
}

/// Play `g` out to the end of the game with value bots (`net`) on every seat and return
/// `seat`'s team's final place. `first`: an action for `seat` to play first; then `seat`
/// finishes its turn (nothing if it is already done), everyone else plays this turn, and
/// the game goes on. `seed` sets the shop rolls, the bots and the combats, so two calls
/// with the same seed differ only by what differs in `g` / `first` (paired rollouts).
pub fn play_out(g: &Game, seat: usize, first: Option<Action>, net: &std::sync::Arc<crate::nn::Mlp>, seed: u64) -> u8 {
    use crate::value::ValueBot;
    let mut g1 = g.clone();
    g1.log.clear();
    g1.rng = crate::rng::Rng::new(seed);
    let mut bots: Vec<ValueBot> = (0..g1.seats.len())
        .map(|s| ValueBot::new(Some(net.clone()), g1.duos, 0.0, seed ^ ((s as u64 + 1) << 48))).collect();
    let mut legal = Vec::new();
    if let Some(a) = first {
        g1.apply(seat, a);
    }
    // the rest of this turn: `seat` and everyone still shopping, interleaved
    let waiting = g1.waiting_seats();
    let mut bs: Vec<&mut dyn Bot> = bots.iter_mut().map(|b| b as &mut dyn Bot).collect();
    g1.recruit_seats(&waiting, &mut bs, &mut legal);
    g1.end_turn();
    while !g1.over() && g1.turn < crate::game::MAX_TURNS {
        let living = g1.begin_turn();
        g1.recruit_seats(&living, &mut bs, &mut legal);
        g1.end_turn();
    }
    g1.finish();
    g1.teams[g1.seats[seat].team].place
}

/// Round index `i`'s shop phase as the user actually played it: `shop_start` for everyone
/// else, and the user's seat set to the logged end of the turn (board, hand, tier, gold
/// left, tier-up cost) and marked done. None where `shop_start` is None.
pub fn user_turn<'a>(db: &'a CardDb, rg: &RealGame, i: usize, seed: u64) -> Option<(Game<'a>, usize)> {
    let (mut g, seat, _) = shop_start(db, rg, i, seed)?;
    let (end, _, _) = game_at(db, rg, i, seed);
    let e = &end.seats[seat];
    let s = &mut g.seats[seat];
    s.board = e.board.clone();
    s.hand = e.hand.clone();
    s.tier = e.tier;
    s.tier_cost = e.tier_cost;
    s.gold = e.gold;
    s.max_gold = e.max_gold;
    s.discover.clear();
    s.done = true;
    Some((g, seat))
}
