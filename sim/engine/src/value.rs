//! M6: a bot that picks its turn plan with a learned value network, and self-play data.
//!
//! Each turn the bot plays every candidate plan (curve-bot variants: tiering × tribe focus
//! × refreshing × board order × Duos feeding) on a copy of the game, encodes the state
//! after its turn (`features::encode`) and asks the network for the expected final place
//! of its team. It follows the plan with the best prediction (with probability `eps` a
//! random plan instead, for exploration). Without a network it always picks at random
//! (generation 0 data).
//!
//! Fine mode (`fine = true`): the plan still sets the turn's frame (tiering, refreshing,
//! board order), but at every decision the bot also tries each legal Buy, Sell, Pass and
//! Activate (Activates since 2026-12-20; margin as for a Buy):
//! it applies the action on a copy, finishes the turn with the plan, and lets the network
//! rate the end-of-turn state. It takes the best of these and the plan's own next action
//! (which wins ties). Exploration turns and Discover picks follow the plan.
//!
//! Training data: the features of the state at the end of each turn (coarse mode: after
//! the chosen plan; fine mode: after the chosen actions), labelled with the team's final
//! place scaled to [0, 1] (0 = first).

use crate::bots::{CurveBot, Order, TierRule};
use crate::features;
use crate::game::{Bot, Game};
use crate::nn::Mlp;
use crate::rng::Rng;
use crate::cards::CardId;
use crate::shop::Action;
use std::sync::Arc;

/// Effect worth of the plans (`CurveBot.effect`). Measured 2026-12-20, 20,000-lobby arenas
/// with expert3 in fine mode: 0 → 2.180, 1 → 2.083, 3 → 2.027; then 3 → 2.089, 5 → 2.099,
/// 8 → 2.135.
pub const EFFECT: f32 = 3.0;

/// The candidate plans: 36 in solo, 72 in Duos (with and without feeding), plus 18 carry
/// plans.
pub fn plans(duos: bool) -> Vec<CurveBot> {
    let mut v = Vec::new();
    for feed in if duos { vec![false, true] } else { vec![false] } {
        for tier in [TierRule::Schedule, TierRule::Rush, TierRule::Hold] {
            for tribe in [false, true] {
                for refresh in [true, false] {
                    for order in [Order::Keep, Order::StrongFirst, Order::StrongLast] {
                        let mut p = CurveBot::standard();
                        p.tier_rule = tier;
                        p.tribe_focus = tribe;
                        p.refresh = refresh;
                        p.order = order;
                        p.feed = feed;
                        // leftover Gold is spent (measured 2026-12-19: value bots 2.136 vs
                        // 2.203 mean team place, 5,000 Duos lobbies)
                        p.spend = true;
                        p.effect = EFFECT;
                        v.push(p);
                    }
                }
            }
        }
    }
    // carry plans (2026-12-20): every tier rule × tribe focus × order, refreshing, no feeding
    {
        for tier in [TierRule::Schedule, TierRule::Rush, TierRule::Hold] {
            for tribe in [false, true] {
                for order in [Order::Keep, Order::StrongFirst, Order::StrongLast] {
                    let mut p = CurveBot::standard();
                    p.tier_rule = tier;
                    p.tribe_focus = tribe;
                    p.order = order;
                    p.spend = true;
                    p.carry = true;
                    p.effect = EFFECT;
                    v.push(p);
                }
            }
        }
    }
    v
}

pub fn plan_name(p: &CurveBot) -> String {
    format!("{:?}{}{}{}{}{}", p.tier_rule, if p.carry { "+carry" } else { "" },
        if p.tribe_focus { "+tribe" } else { "" },
        if p.refresh { "" } else { "+norefresh" },
        match p.order { Order::Keep => "", Order::StrongFirst => "+strongfirst", Order::StrongLast => "+stronglast" },
        if p.feed { "+feed" } else { "" })
}

/// One recorded decision.
#[derive(Clone, Debug)]
pub struct Sample {
    pub x: Vec<f32>,
    pub team: usize,
    pub turn: u32,
    pub plan: usize,
    /// Index in its seat's sequence of samples in that game (consecutive turns): the
    /// sample after this one continues it when its `step` is one higher.
    pub step: u16,
}

pub struct ValueBot {
    pub net: Option<Arc<Mlp>>,
    pub plans: Vec<CurveBot>,
    /// Probability of a random plan.
    pub eps: f32,
    /// Combats per opponent for the win-rate feature.
    pub sims: usize,
    /// Record the chosen states (for training).
    pub record: bool,
    pub samples: Vec<Sample>,
    /// Judge single Buy / Sell / Pass choices with the network (see module docs).
    pub fine: bool,
    pub fine_stats: FineStats,
    /// Fine mode also judges Activate abilities (default true; false = Buy / Sell / Pass
    /// only, as before 2026-12-20).
    pub fine_activate: bool,
    /// Fine mode, deep search: the best `deep` first actions also try every second action
    /// (0 = off), from turn `deep_from` on.
    pub deep: usize,
    pub deep_from: u32,
    /// Fine mode: minimum predicted gain (in team places) for a Buy / Sell / Pass
    /// (indexed in that order) to replace the plan's action. 0 = any improvement.
    pub margin: [f32; 3],
    /// Fine mode: when `Some`, every decision where the plan's action or the chosen one is a
    /// Buy / Sell / Pass is logged here (for reports).
    pub choice_log: Option<Vec<FineChoice>>,
    /// Honest planning (default true): every planning copy of the game gets its own random
    /// state, drawn from the bot's rng, so plans and fine choices can't see the real future
    /// shops, Discovers or random effects. false = the copy keeps the game's rng, so a
    /// refreshing plan sees the actual next shop (the behaviour before 2026-12-20; a leak).
    /// Also selects the features: honest = opponents' boards as last seen (aged), false =
    /// their current boards (`features::encode_with`).
    pub honest: bool,
    /// Honest planning: random states per decision. Each candidate is judged by its mean
    /// value over them, and all candidates of one decision share them.
    pub plan_seeds: usize,
    rng: Rng,
    /// (turn, plan, exploring this turn)
    planned: Option<(u32, usize, bool)>,
    explored: bool,
    /// Fine mode: the predicted end-of-turn state of the latest choice (recorded once the
    /// turn is over).
    pending: Option<Sample>,
}

/// How often fine mode overrode the plan.
#[derive(Clone, Copy, Debug, Default)]
pub struct FineStats {
    pub decisions: u64,
    pub buy: u64,
    pub sell: u64,
    pub pass: u64,
}

/// Default fine-mode margins [buy, sell, pass] in team places: measured best of the tried
/// settings (2026-12-18, 10,000 Duos lobbies: 2.46 vs 2.58 with no margin).
pub const DEFAULT_MARGIN: [f32; 3] = [0.02, 0.05, 0.02];

/// One logged fine-mode decision.
#[derive(Clone, Copy, Debug)]
pub struct FineChoice {
    pub turn: u32,
    pub tier: u8,
    pub gold: i32,
    pub board: u8,
    /// What the turn plan would have done, and the card it concerns (Buy / Sell / Pass).
    pub default: Action,
    pub default_card: Option<CardId>,
    pub chosen: Action,
    pub chosen_card: Option<CardId>,
    /// Predicted improvement of the team's place (in places; 0 when the plan's action stood).
    pub gain: f32,
}

/// The card a Buy / Sell / Pass concerns.
pub fn action_card(g: &Game, seat: usize, a: Action) -> Option<CardId> {
    let s = &g.seats[seat];
    match a {
        Action::Buy(i) => s.shop.get(i as usize).copied(),
        Action::Sell(i) => s.board.get(i as usize).map(|m| m.card),
        Action::Pass(i) => s.hand.get(i as usize).map(|m| m.card),
        _ => None,
    }
}

impl ValueBot {
    pub fn new(net: Option<Arc<Mlp>>, duos: bool, eps: f32, seed: u64) -> Self {
        ValueBot {
            net, plans: plans(duos), eps, sims: 2, record: false, samples: Vec::new(), fine: false,
            fine_stats: FineStats::default(), fine_activate: true, deep: 0, deep_from: 8, margin: DEFAULT_MARGIN, choice_log: None, honest: true, plan_seeds: 1, rng: Rng::new(seed), planned: None, explored: false, pending: None,
        }
    }

    /// The planning random states for one decision (none when not honest).
    fn draw_seeds(&mut self) -> Vec<u64> {
        if !self.honest {
            return Vec::new();
        }
        (0..self.plan_seeds.max(1)).map(|_| self.rng.next_u64()).collect()
    }

    /// Recorded samples (including a pending end-of-turn state).
    pub fn take_samples(&mut self) -> Vec<Sample> {
        if let Some(p) = self.pending.take() {
            self.samples.push(p);
        }
        std::mem::take(&mut self.samples)
    }

    /// Fine mode: the best of the plan's next action and every legal Buy / Sell / Pass,
    /// each judged by the end-of-turn state it leads to (the plan finishes the turn).
    fn fine_act(&mut self, g: &Game, seat: usize, legal: &[Action], k: usize) -> Action {
        let net = self.net.clone().unwrap();
        let mut plan = self.plans[k].clone();
        let default = plan.act(g, seat, legal);
        let mut scratch = Vec::new();
        let seeds = self.draw_seeds();
        let plans = &self.plans;
        let sims = self.sims;
        let honest = self.honest;
        // apply the actions, let the plan finish the turn, rate the end state; honest: the
        // mean over the decision's planning random states (features of the first)
        let mut eval = |acts: &[Action]| -> (f32, Vec<f32>) {
            let runs: Vec<Option<u64>> = if seeds.is_empty() { vec![None] } else { seeds.iter().map(|&x| Some(x)).collect() };
            let (mut sum, mut first) = (0.0, None);
            for r in &runs {
                let mut g1 = g.clone();
                g1.log.clear();
                if let Some(sd) = r {
                    g1.rng = Rng::new(*sd);
                }
                for (i, &a) in acts.iter().enumerate() {
                    // a later action may not be legal after a random earlier one
                    if i > 0 {
                        g1.legal(seat, &mut scratch);
                        if g1.seats[seat].done || !scratch.contains(&a) {
                            break;
                        }
                    }
                    g1.apply(seat, a);
                }
                let mut p = plans[k].clone();
                g1.recruit(seat, &mut p, &mut scratch);
                let x = features::encode_with(&g1, seat, sims, honest);
                sum += net.predict(&x);
                if first.is_none() {
                    first = Some(x);
                }
            }
            (sum / runs.len() as f32, first.unwrap())
        };
        let places = (g.teams.len() - 1).max(1) as f32;
        // (action, value, end-state features, margin it must beat the plan's action by)
        let mut cands: Vec<(Action, f32, Vec<f32>, f32)> = Vec::new();
        let (v, x) = eval(&[default]);
        cands.push((default, v, x, 0.0));
        for &a in legal {
            if a == default || !matches!(a, Action::Buy(_) | Action::Sell(_) | Action::Pass(_) | Action::Activate(..)) {
                continue;
            }
            if !self.fine_activate && matches!(a, Action::Activate(..)) {
                continue;
            }
            let need = match a {
                Action::Buy(_) | Action::Activate(..) => self.margin[0],
                Action::Sell(_) => self.margin[1],
                _ => self.margin[2],
            };
            let (v, x) = eval(&[a]);
            cands.push((a, v, x, need));
        }
        // deep mode: the best few first actions also try every second action (a Buy, Sell,
        // Activate, Refresh or spell cast) before the plan finishes; a first action is worth
        // its best continuation (finds lines whose first step looks weak on its own)
        if self.deep > 0 && g.turn >= self.deep_from {
            let mut order: Vec<usize> = (0..cands.len()).collect();
            order.sort_by(|&a, &b| cands[a].1.total_cmp(&cands[b].1));
            let mut legal2 = Vec::new();
            for &ci in order.iter().take(self.deep) {
                let a = cands[ci].0;
                let mut g1 = g.clone();
                g1.log.clear();
                if let Some(&sd) = seeds.first() {
                    g1.rng = Rng::new(sd);
                }
                g1.apply(seat, a);
                if g1.seats[seat].done || !g1.seats[seat].discover.is_empty() {
                    continue;
                }
                g1.legal(seat, &mut legal2);
                let hand = &g1.seats[seat].hand;
                let seconds: Vec<Action> = legal2.iter().copied().filter(|b| match b {
                    Action::Buy(_) | Action::Sell(_) | Action::Activate(..) | Action::Refresh => true,
                    Action::Play(h, _) => hand.get(*h as usize).map_or(false, |m| g.db.def(m.card).ctype == crate::cards::CardType::Spell),
                    _ => false,
                }).collect();
                for b in seconds {
                    let (v, x) = eval(&[a, b]);
                    if v < cands[ci].1 {
                        cands[ci].1 = v;
                        cands[ci].2 = x;
                    }
                }
            }
        }
        let v_default = cands[0].1;
        let (mut best_v, mut best_x, mut best) = (v_default, cands[0].2.clone(), default);
        for (a, v, x, need) in cands.into_iter().skip(1) {
            // an alternative must beat the plan's action by its margin, then the others
            if v < best_v && (v_default - v) * places >= need {
                (best_v, best_x, best) = (v, x, a);
            }
        }
        if let Some(log) = self.choice_log.as_mut() {
            let card_act = |a: Action| matches!(a, Action::Buy(_) | Action::Sell(_) | Action::Pass(_));
            if card_act(default) || card_act(best) {
                let s = &g.seats[seat];
                log.push(FineChoice {
                    turn: g.turn, tier: s.tier, gold: s.gold, board: s.board.len() as u8,
                    default, default_card: action_card(g, seat, default),
                    chosen: best, chosen_card: action_card(g, seat, best),
                    gain: (v_default - best_v) * places,
                });
            }
        }
        self.fine_stats.decisions += 1;
        if best != default {
            match best {
                Action::Buy(_) => self.fine_stats.buy += 1,
                Action::Sell(_) => self.fine_stats.sell += 1,
                _ => self.fine_stats.pass += 1,
            }
        }
        if let Some(p) = self.pending.as_mut() {
            p.x = best_x;
        }
        best
    }

    /// Play plan `k` for `seat` on a copy; returns the copy and the actions taken.
    fn try_plan<'g>(&self, g: &Game<'g>, seat: usize, k: usize, seed: Option<u64>, legal: &mut Vec<Action>) -> (Game<'g>, Vec<Action>) {
        struct Rec<'b>(&'b mut CurveBot, Vec<Action>);
        impl Bot for Rec<'_> {
            fn act(&mut self, g: &Game, s: usize, l: &[Action]) -> Action {
                let a = self.0.act(g, s, l);
                self.1.push(a);
                a
            }
        }
        let mut g1 = g.clone();
        g1.log.clear();
        if let Some(sd) = seed {
            g1.rng = Rng::new(sd);
        }
        let mut p = self.plans[k].clone();
        let mut rec = Rec(&mut p, Vec::new());
        g1.recruit(seat, &mut rec, legal);
        (g1, rec.1)
    }

    fn plan(&mut self, g: &Game, seat: usize) -> usize {
        let mut legal = Vec::new();
        let explore = self.net.is_none() || self.rng.below(1_000_000) < (self.eps * 1e6) as usize;
        let seeds = self.draw_seeds();
        let first = seeds.first().copied();
        let (k, x) = if explore {
            let k = self.rng.below(self.plans.len());
            let (g1, _) = self.try_plan(g, seat, k, first, &mut legal);
            (k, features::encode_with(&g1, seat, self.sims, self.honest))
        } else {
            let net = self.net.clone().unwrap();
            let mut seen: Vec<Vec<Action>> = Vec::new();
            let mut best: Option<(f32, usize, Vec<f32>)> = None;
            for k in 0..self.plans.len() {
                let (g1, acts) = self.try_plan(g, seat, k, first, &mut legal);
                // plans that act alike under the first random state are judged once
                if seen.contains(&acts) {
                    continue;
                }
                seen.push(acts);
                let x = features::encode_with(&g1, seat, self.sims, self.honest);
                let mut v = net.predict(&x);
                for &sd in seeds.iter().skip(1) {
                    let (g2, _) = self.try_plan(g, seat, k, Some(sd), &mut legal);
                    v += net.predict(&features::encode_with(&g2, seat, self.sims, self.honest));
                }
                v /= seeds.len().max(1) as f32;
                if best.as_ref().map(|b| v < b.0).unwrap_or(true) {
                    best = Some((v, k, x));
                }
            }
            let (_, k, x) = best.unwrap();
            (k, x)
        };
        if self.record {
            let s = Sample { x, team: g.seats[seat].team, turn: g.turn, plan: k, step: 0 };
            // the turn's real end state replaces the planned one in `turn_done`
            if let Some(p) = self.pending.replace(s) {
                self.samples.push(p);
            }
        }
        self.explored = explore;
        k
    }
}

impl Bot for ValueBot {
    fn act(&mut self, g: &Game, seat: usize, legal: &[Action]) -> Action {
        let (k, explored) = match self.planned {
            Some((t, k, e)) if t == g.turn => (k, e),
            _ => {
                let k = self.plan(g, seat);
                self.planned = Some((g.turn, k, self.explored));
                (k, self.explored)
            }
        };
        if self.fine && !explored && self.net.is_some() && g.seats[seat].discover.is_empty() {
            return self.fine_act(g, seat, legal, k);
        }
        self.plans[k].act(g, seat, legal)
    }

    fn turn_done(&mut self, g: &Game, seat: usize) {
        if let Some(mut p) = self.pending.take() {
            p.x = features::encode_with(g, seat, self.sims, self.honest);
            self.samples.push(p);
        }
    }
}

/// A seat in a self-play game: a recording value bot or any other bot.
pub enum Player {
    Value(ValueBot),
    Other(Box<dyn Bot>),
}

/// Play one game; returns the recorded samples labelled with their team's final place in
/// [0, 1], and the final places.
pub fn play_recorded(g: &mut Game, players: &mut [Player]) -> (Vec<(Sample, f32)>, Vec<u8>) {
    let mut legal = Vec::new();
    while !g.over() && g.turn < crate::game::MAX_TURNS {
        let living = g.begin_turn();
        let mut bs: Vec<&mut dyn Bot> = players.iter_mut().map(|p| match p {
            Player::Value(b) => b as &mut dyn Bot,
            Player::Other(b) => b.as_mut(),
        }).collect();
        g.recruit_seats(&living, &mut bs, &mut legal);
        g.end_turn();
    }
    g.finish();
    let places: Vec<u8> = g.teams.iter().map(|t| t.place).collect();
    let n = (g.teams.len() - 1).max(1) as f32;
    let mut out = Vec::new();
    for p in players.iter_mut() {
        if let Player::Value(b) = p {
            for (i, mut s) in b.take_samples().into_iter().enumerate() {
                s.step = i as u16;
                let y = (places[s.team] as f32 - 1.0) / n;
                out.push((s, y));
            }
        }
    }
    (out, places)
}

/// Self-play over many games on `threads` threads. `make(seed, team)` builds the players of
/// one team. Deterministic for a given seed and independent of the thread count.
pub fn self_play(
    db: &crate::CardDb, duos: bool, games: u64, seed: u64, threads: usize,
    make: &(dyn Fn(u64, usize, usize) -> Player + Sync),
) -> Vec<(Sample, f32)> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut parts: Vec<Vec<(usize, Vec<(Sample, f32)>)>> = std::thread::scope(|sc| {
        let hs: Vec<_> = (0..threads.max(1)).map(|_| sc.spawn(|| {
            let mut mine = Vec::new();
            loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if i >= games as usize {
                    return mine;
                }
                {
                    let gs = seed.wrapping_add((i as u64).wrapping_mul(0x9E37_79B9));
                    let mut g = Game::new(db, duos, gs);
                    let mut lobby = Rng::new(gs ^ 0x5EED);
                    let team_seed: Vec<u64> = (0..g.teams.len()).map(|_| lobby.next_u64()).collect();
                    let mut players: Vec<Player> = (0..g.seats.len())
                        .map(|s| make(team_seed[g.seats[s].team], g.seats[s].team, s)).collect();
                    mine.push((i, play_recorded(&mut g, &mut players).0));
                }
            }
        })).collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let mut all: Vec<(usize, Vec<(Sample, f32)>)> = parts.drain(..).flatten().collect();
    all.sort_by_key(|x| x.0);
    all.into_iter().flat_map(|x| x.1).collect()
}

/// TD(λ) targets for `data` (in `self_play` order: each seat's samples are consecutive).
/// Working back from the final place z: G = z for a seat's last sample, otherwise
/// G_t = (1 − λ)·V(x_{t+1}) + λ·G_{t+1}, with V the given network. λ = 1 gives z itself.
pub fn lambda_targets(data: &[(Sample, f32)], net: &Mlp, lambda: f32, threads: usize) -> Vec<f32> {
    let n = data.len();
    // V of every sample, in parallel
    let mut v = vec![0f32; n];
    if lambda < 1.0 {
        let chunk = n.div_ceil(threads.max(1)).max(1);
        std::thread::scope(|sc| {
            for (part, out) in data.chunks(chunk).zip(v.chunks_mut(chunk)) {
                sc.spawn(move || {
                    for (d, o) in part.iter().zip(out.iter_mut()) {
                        *o = net.predict(&d.0.x);
                    }
                });
            }
        });
    }
    let mut g = vec![0f32; n];
    for i in (0..n).rev() {
        let next = i + 1 < n && data[i + 1].0.step == data[i].0.step + 1;
        g[i] = if next { (1.0 - lambda) * v[i + 1] + lambda * g[i + 1] } else { data[i].1 };
    }
    g
}
