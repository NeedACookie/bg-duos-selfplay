//! Expert iteration with rollouts as the expert (M7 follow-up, 2026-12-19).
//!
//! Why: on the user's real turns the value network's predicted gap between two turns
//! correlated only 0.28 with the played-out gap (first moves: −0.05). Trained on final
//! places of single games, it learns how good a position is, but the difference two turns
//! from the same position make is far smaller than the noise of one game, so it barely
//! learns to rank turns, which is the one thing the bot asks it to do.
//!
//! Data: from positions of self-play games (value bots, random turn and seat), a few
//! different candidate turns: `value::plans` that lead to different actions (the
//! network's favourite and random others) and, with `swaps`, the favourite's turn with one
//! Buy / Sell / Pass changed (where the user's real turns beat the bot's). Each candidate's end-of-turn state is played
//! out `n` times with the same seeds for all candidates (value bots on every seat). Target
//! = mean final place scaled to [0, 1]. Paired seeds make the differences inside a group
//! far more precise than single values (`Group::se_diff`).
//!
//! Honest collection (2026-12-20; `Collect.branch`, default true): candidates are turn
//! *policies* (a plan, or the favourite plan with one step changed), chosen and
//! deduplicated under a planning random state that is not the game's. Each play-out j
//! starts from the position before the decision: the candidate's turn is played under
//! random state j (the same j for every candidate), so its refreshes and Discovers are
//! resolved by chance and the plan reacts to what it gets; then the game is played out.
//! The target is the value of the decision, not of one lucky end state. `xs` holds the
//! end state under play-out 0. A swap plays its changed action at the same step index
//! when legal (an approximation of "the same decision" after different shops).
//! `branch = false`: one end state per candidate (under the planning random state) is
//! played out, as before; this measures the value of having that end state. Groups
//! collected before this change also kept the game's rng in the candidate turns (a leak).
//!
//! Training: `Mlp::train_groups` fits values and within-group differences.
//! Yardstick on held-out groups (`score`): correlation of predicted and played-out
//! differences, and the regret of the network's pick (played-out place of its favourite
//! minus the best candidate's).

use crate::bots::CurveBot;
use crate::features;
use crate::game::{Bot, Game, MAX_TURNS};
use crate::nn::Mlp;
use crate::real::play_out;
use crate::rng::Rng;
use crate::shop::Action;
use crate::value::{plans, ValueBot};
use crate::CardDb;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Candidate turns from one position.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Group {
    pub turn: u32,
    /// Features of each candidate's end-of-turn state.
    pub xs: Vec<Vec<f32>>,
    /// Mean played-out place of each candidate, scaled to [0, 1] (0 = first).
    pub ys: Vec<f32>,
    /// Plan index of each candidate.
    pub plans: Vec<u16>,
    /// Whether a candidate is a swap (the favourite plan with one Buy / Sell / Pass
    /// changed); empty in data collected before swaps existed.
    #[serde(default)]
    pub swap: Vec<bool>,
    /// Mean standard error of a candidate's difference to the group mean (scaled units).
    pub se_diff: f32,
    /// Collected honestly with play-outs from before the decision (see module docs); false
    /// for older data.
    #[serde(default)]
    pub branch: bool,
}

/// Collection settings.
#[derive(Clone, Copy, Debug)]
pub struct Collect {
    pub duos: bool,
    /// Candidate plans per position (at most; the favourite included).
    pub cands: usize,
    /// Extra swap candidates per position (at most): the favourite plan's turn with one
    /// Buy / Sell / Pass decision changed to another, the plan finishing the turn.
    pub swaps: usize,
    /// Play-outs per candidate.
    pub n: usize,
    /// Exploration of the self-play bots that lead to the positions.
    pub eps: f32,
    /// Positions are taken at turns min_turn..=max_turn (uniformly).
    pub min_turn: u32,
    pub max_turn: u32,
    pub seed: u64,
    pub threads: usize,
    /// Play-outs start before the decision (honest; see module docs).
    pub branch: bool,
}

/// Play a self-play game up to a random (turn, seat) and return the position at the start
/// of that turn's shop phase (nobody has acted yet; seats shop interleaved). The candidate
/// turns are then played for `seat` alone and the others shop after it in the play-outs
/// (an approximation: within that turn only the teammate can react to `seat`'s passes).
fn position<'a>(db: &'a CardDb, net: &Arc<Mlp>, c: &Collect, gs: u64) -> Option<(Game<'a>, usize)> {
    let mut g = Game::new(db, c.duos, gs);
    let mut r = Rng::new(gs ^ 0xE4E7);
    let lo = c.min_turn.clamp(1, c.max_turn);
    let turn = lo + r.below((c.max_turn - lo + 1) as usize) as u32;
    let seat = r.below(g.seats.len());
    let mut bots: Vec<ValueBot> = (0..g.seats.len())
        .map(|s| ValueBot::new(Some(net.clone()), c.duos, c.eps, gs ^ ((s as u64 + 1) << 40))).collect();
    let mut legal = Vec::new();
    while !g.over() && g.turn < MAX_TURNS {
        let seats = g.begin_turn();
        if g.turn == turn {
            if !seats.contains(&seat) {
                return None; // the seat was out
            }
            let mut p = g.clone();
            p.log.clear();
            return Some((p, seat));
        }
        let mut bs: Vec<&mut dyn Bot> = bots.iter_mut().map(|b| b as &mut dyn Bot).collect();
        g.recruit_seats(&seats, &mut bs, &mut legal);
        g.end_turn();
    }
    None
}

/// Follows a plan, records its actions and the legal actions at each step, and at step
/// `at` plays `alt` instead (if legal).
struct Rec {
    plan: CurveBot,
    acts: Vec<Action>,
    legal: Vec<Vec<Action>>,
    alt: Option<(usize, Action)>,
}

impl Bot for Rec {
    fn act(&mut self, g: &Game, s: usize, l: &[Action]) -> Action {
        let mut a = self.plan.act(g, s, l);
        match self.alt {
            Some((at, alt)) if at == self.acts.len() && l.contains(&alt) => a = alt,
            Some(_) => {}
            None => self.legal.push(l.to_vec()),
        }
        self.acts.push(a);
        a
    }
}

/// Play `plan` (with an optional changed step) for `seat` on a copy of `p`, under random
/// state `seed` (never the game's own: that would show the real future shops).
fn run<'a>(p: &Game<'a>, seat: usize, plan: &CurveBot, alt: Option<(usize, Action)>, seed: u64) -> (Game<'a>, Rec) {
    let mut g1 = p.clone();
    g1.rng = Rng::new(seed);
    let mut rec = Rec { plan: plan.clone(), acts: Vec::new(), legal: Vec::new(), alt };
    let mut legal = Vec::new();
    g1.recruit(seat, &mut rec, &mut legal);
    (g1, rec)
}

/// A candidate turn policy: plan index and an optional (step, action) swap.
type Cand = (usize, Option<(usize, Action)>);

/// The distinct candidate turns from a position: (candidate, end state under the planning
/// random state `ps`). The network's favourite plan first, then up to `cands - 1` random
/// other plans and up to `swaps` random swaps of the favourite (one Buy / Sell / Pass step
/// changed to another).
fn candidates<'a>(p: &Game<'a>, seat: usize, net: &Mlp, cands: usize, swaps: usize, rng: &mut Rng, ps_seed: u64) -> Vec<(Cand, Game<'a>)> {
    let ps = plans(p.duos);
    let mut seen: Vec<Vec<Action>> = Vec::new();
    let mut all: Vec<(f32, usize, Game<'a>, Rec)> = Vec::new();
    for (k, plan) in ps.iter().enumerate() {
        let (g1, rec) = run(p, seat, plan, None, ps_seed);
        if seen.contains(&rec.acts) {
            continue;
        }
        seen.push(rec.acts.clone());
        let v = net.predict(&features::encode(&g1, seat, 2));
        all.push((v, k, g1, rec));
    }
    if all.is_empty() {
        return Vec::new();
    }
    let best = (0..all.len()).min_by(|&a, &b| all[a].0.total_cmp(&all[b].0)).unwrap();
    let mut order: Vec<usize> = (0..all.len()).filter(|&i| i != best).collect();
    rng.shuffle(&mut order);
    order.truncate(cands.saturating_sub(1));
    order.insert(0, best);
    // swaps of the favourite: every (step, other card action) pair, then a random sample
    let kb = all[best].1;
    let fav = &all[best].3;
    let card = |a: &Action| matches!(a, Action::Buy(_) | Action::Sell(_) | Action::Pass(_));
    let mut alts: Vec<(usize, Action)> = Vec::new();
    for (t, l) in fav.legal.iter().enumerate() {
        for a in l.iter().filter(|a| card(a) && **a != fav.acts[t]) {
            alts.push((t, *a));
        }
    }
    rng.shuffle(&mut alts);
    let mut swapped: Vec<(Cand, Game<'a>)> = Vec::new();
    for alt in alts {
        if swapped.len() >= swaps {
            break;
        }
        let (g1, rec) = run(p, seat, &ps[kb], Some(alt), ps_seed);
        if seen.contains(&rec.acts) {
            continue;
        }
        seen.push(rec.acts);
        swapped.push(((kb, Some(alt)), g1));
    }
    let mut slots: Vec<Option<(f32, usize, Game<'a>, Rec)>> = all.into_iter().map(Some).collect();
    let mut out: Vec<(Cand, Game<'a>)> = order.into_iter().map(|i| {
        let (_, k, g, _) = slots[i].take().unwrap();
        ((k, None), g)
    }).collect();
    out.extend(swapped);
    if out.len() < 2 { Vec::new() } else { out }
}

/// One group from self-play game `i` (None if the position or its candidates fail).
pub fn group(db: &CardDb, net: &Arc<Mlp>, c: &Collect, i: u64) -> Option<Group> {
    let gs = c.seed.wrapping_add(i.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    let (p, seat) = position(db, net, c, gs)?;
    group_at(net, c, &p, seat, gs)
}

/// The group for position `p` (before `seat`'s turn); `gs` seeds everything, so the result
/// doesn't depend on `p`'s own random state.
pub fn group_at(net: &Arc<Mlp>, c: &Collect, p: &Game, seat: usize, gs: u64) -> Option<Group> {
    let mut rng = Rng::new(gs ^ 0xCA4D);
    let ps_seed = rng.next_u64();
    let cs = candidates(p, seat, net, c.cands, c.swaps, &mut rng, ps_seed);
    if cs.len() < 2 {
        return None;
    }
    let teams = (p.teams.len() - 1).max(1) as f32;
    let all_plans = plans(p.duos);
    let mut xs: Vec<Vec<f32>> = cs.iter().map(|(_, g)| features::encode(g, seat, 2)).collect();
    // places[k][j]: candidate k, play-out j (same seed j for every candidate)
    let places: Vec<Vec<f32>> = cs.iter().enumerate().map(|(k, ((pk, alt), g))| {
        (0..c.n).map(|j| {
            let seed = gs ^ (j as u64 + 1).wrapping_mul(0x2545_F491_4F6C_DD1D);
            let place = if c.branch {
                // the decision from the position before it: this play-out's random state
                // resolves the turn's chance events, the plan reacts, then the game goes on
                let (end, _) = run(p, seat, &all_plans[*pk], *alt, seed);
                if j == 0 {
                    xs[k] = features::encode(&end, seat, 2);
                }
                play_out(&end, seat, None, net, seed ^ 0x6A09_E667_F3BC_C908)
            } else {
                play_out(g, seat, None, net, seed)
            };
            (place as f32 - 1.0) / teams
        }).collect()
    }).collect();
    let ys: Vec<f32> = places.iter().map(|v| v.iter().sum::<f32>() / c.n as f32).collect();
    // SE of each candidate's difference to the group mean, from the paired play-outs
    let m = cs.len();
    let mut se = 0.0;
    for k in 0..m {
        let d: Vec<f32> = (0..c.n).map(|j| places[k][j] - (0..m).map(|q| places[q][j]).sum::<f32>() / m as f32).collect();
        let dm = d.iter().sum::<f32>() / c.n as f32;
        let var = d.iter().map(|v| (v - dm).powi(2)).sum::<f32>() / (c.n.max(2) - 1) as f32;
        se += (var / c.n as f32).sqrt();
    }
    Some(Group {
        turn: p.turn,
        xs,
        ys,
        plans: cs.iter().map(|((k, _), _)| *k as u16).collect(),
        swap: cs.iter().map(|((_, a), _)| a.is_some()).collect(),
        se_diff: se / m as f32,
        branch: c.branch,
    })
}

/// Groups from self-play games 0..games, in parallel; deterministic for a given seed.
/// `progress` is called with the number of finished games.
pub fn collect(db: &CardDb, net: &Arc<Mlp>, c: &Collect, games: u64, progress: &(dyn Fn(usize) + Sync)) -> Vec<Group> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let done = std::sync::atomic::AtomicUsize::new(0);
    let mut parts: Vec<(usize, Group)> = std::thread::scope(|sc| {
        let hs: Vec<_> = (0..c.threads.max(1)).map(|_| sc.spawn(|| {
            let mut mine = Vec::new();
            loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if i >= games as usize {
                    return mine;
                }
                if let Some(gr) = group(db, net, c, i as u64) {
                    mine.push((i, gr));
                }
                progress(done.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1);
            }
        })).collect();
        hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    parts.sort_by_key(|x| x.0);
    parts.into_iter().map(|x| x.1).collect()
}

/// How well a network ranks the candidates of held-out groups.
#[derive(Clone, Copy, Debug, Default)]
pub struct Score {
    /// Pooled correlation of predicted and played-out differences to the group mean.
    pub corr: f32,
    /// Mean regret of the network's pick, in places (played-out place of its favourite
    /// minus the best candidate's; includes the noise of the targets).
    pub regret: f32,
    /// The same for a random pick, and for a perfect pick (0), for scale.
    pub regret_random: f32,
    /// Mean |played-out − predicted| value, in places.
    pub mae: f32,
}

pub fn score(net: &Mlp, groups: &[Group], teams: usize) -> Score {
    let places = (teams - 1) as f32;
    let (mut pairs, mut regret, mut rand, mut mae, mut n) = (Vec::new(), 0.0, 0.0, 0.0, 0usize);
    for g in groups {
        let p: Vec<f32> = g.xs.iter().map(|x| net.predict(x)).collect();
        let (pm, ym) = (p.iter().sum::<f32>() / p.len() as f32, g.ys.iter().sum::<f32>() / g.ys.len() as f32);
        for (a, b) in p.iter().zip(&g.ys) {
            pairs.push((a - pm, b - ym));
            mae += (a - b).abs() * places;
            n += 1;
        }
        let pick = (0..p.len()).min_by(|&a, &b| p[a].total_cmp(&p[b])).unwrap();
        let best = g.ys.iter().cloned().fold(f32::MAX, f32::min);
        regret += (g.ys[pick] - best) * places;
        rand += (ym - best) * places;
    }
    let k = groups.len().max(1) as f32;
    let corr = {
        let (sxy, sxx, syy) = pairs.iter().fold((0.0, 0.0, 0.0), |(a, b, c), (x, y)| (a + x * y, b + x * x, c + y * y));
        if sxx > 0.0 && syy > 0.0 { sxy / (sxx * syy as f32).sqrt() } else { 0.0 }
    };
    Score { corr, regret: regret / k, regret_random: rand / k, mae: mae / n.max(1) as f32 }
}
