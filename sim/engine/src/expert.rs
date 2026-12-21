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
//! step changed (where the user's real turns beat the bot's). Each candidate's end-of-turn state is played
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
//! The target is the value of the decision, not of one lucky end state.
//!
//! Per-board labels and interleaving (2026-12-21, after astra_004): with `branch`, each
//! candidate's turn is realized `reals` times (realization r under random state r, shared
//! by all candidates) with every seat shopping interleaved (`Game::recruit_seats`; the
//! other seats are value bots), so a teammate's pass can come back within the turn. Each
//! realized end board gets `n` continuations. `bx`/`by` hold every realized board with its
//! own mean (the label for a board evaluator); `ys` is the candidate's mean over all of them
//! (the label for comparing decisions); `xs` is realization 0's board. A swap is "do this
//! action at step `at` if it is legal" (identified by [`sig`]: kind, card, target; since
//! 2026-12-21 also spell targets, Refresh, Activate, Magnetize, hero powers and ending the
//! turn early), else the plan's own action; `swap_hit` is the share of realizations where it happened.
//! `dup` diagnoses deduplication: plan pairs that act alike under the planning random state,
//! and how many of them act differently under 2 other random states.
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
    /// Whether a candidate is a swap (the favourite plan with one step
    /// changed); empty in data collected before swaps existed.
    #[serde(default)]
    pub swap: Vec<bool>,
    /// Per candidate: the swapped-in action's signature ([`sig`]; None for plans).
    #[serde(default)]
    pub swap_sig: Vec<Option<Sig>>,
    /// Mean standard error of a candidate's difference to the group mean (scaled units).
    pub se_diff: f32,
    /// Collected honestly with play-outs from before the decision (see module docs); false
    /// for older data.
    #[serde(default)]
    pub branch: bool,
    /// Per candidate, per realization: the realized end board's features and its own mean
    /// played-out place in [0, 1] (branch mode; empty otherwise).
    #[serde(default)]
    pub bx: Vec<Vec<Vec<f32>>>,
    #[serde(default)]
    pub by: Vec<Vec<f32>>,
    /// Per candidate: share of realizations in which its swap was executed (1 for plans).
    #[serde(default)]
    pub swap_hit: Vec<f32>,
    /// Deduplication check: [plan pairs alike under the planning state, of which differ
    /// under 2 other states].
    #[serde(default)]
    pub dup: [u32; 2],
}

/// Collection settings.
#[derive(Clone, Copy, Debug)]
pub struct Collect {
    pub duos: bool,
    /// Candidate plans per position (at most; the favourite included).
    pub cands: usize,
    /// Extra swap candidates per position (at most): the favourite plan's turn with one
    /// step changed to another action ([`sig`]), the plan finishing the turn.
    pub swaps: usize,
    /// Play-outs per candidate (branch: continuations per realized board).
    pub n: usize,
    /// Branch mode: realizations of each candidate's turn.
    pub reals: usize,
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
pub(crate) fn position<'a>(db: &'a CardDb, net: &Arc<Mlp>, c: &Collect, gs: u64) -> Option<(Game<'a>, usize)> {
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

/// A changed step: at step `at`, play the legal action with signature `sig` (see
/// [`sig`]) if there is one (else the plan's own action).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Swap {
    pub at: usize,
    pub sig: Sig,
}

/// An action identified across random states: (kind, card, target index). Kinds: 0 Buy,
/// 1 Sell, 2 Pass (card = the minion), 3 Refresh, 4 cast a spell (card, target), 5 Activate
/// (board card, target), 6 Magnetize (hand card, board index), 7 / 8 hero power 1 / 2
/// (target), 9 end the turn now (keep the gold and cards). Playing a minion to a position
/// and moves are not swapped.
pub type Sig = (u8, crate::cards::CardId, u8);

pub fn sig(g: &Game, seat: usize, a: Action) -> Option<Sig> {
    let s = &g.seats[seat];
    match a {
        Action::Buy(i) => Some((0, *s.shop.get(i as usize)?, 0)),
        Action::Sell(i) => Some((1, s.board.get(i as usize)?.card, 0)),
        Action::Pass(i) => Some((2, s.hand.get(i as usize)?.card, 0)),
        Action::Refresh => Some((3, 0, 0)),
        Action::Play(h, t) => {
            let c = s.hand.get(h as usize)?.card;
            (g.db.def(c).ctype == crate::cards::CardType::Spell).then_some((4, c, t))
        }
        Action::Activate(i, j) => Some((5, s.board.get(i as usize)?.card, j)),
        Action::Magnetize(h, b) => Some((6, s.hand.get(h as usize)?.card, b)),
        Action::HeroPower(t) => Some((7, 0, t)),
        Action::HeroPower2(t) => Some((8, 0, t)),
        Action::EndTurn => Some((9, 0, 0)),
        _ => None,
    }
}

/// Follows a plan, records its actions (and, without a swap, the legal card actions at each
/// step with their cards), and applies `swap`.
struct Rec {
    plan: CurveBot,
    acts: Vec<Action>,
    legal: Vec<Vec<(Action, Sig)>>,
    swap: Option<Swap>,
    hit: bool,
}

impl Bot for Rec {
    fn act(&mut self, g: &Game, s: usize, l: &[Action]) -> Action {
        let mut a = self.plan.act(g, s, l);
        match self.swap {
            Some(w) if w.at == self.acts.len() => {
                if let Some(&b) = l.iter().find(|&&b| b != a && sig(g, s, b) == Some(w.sig)) {
                    a = b;
                    self.hit = true;
                }
            }
            Some(_) => {}
            None => self.legal.push(l.iter().filter_map(|&b| Some((b, sig(g, s, b)?))).collect()),
        }
        self.acts.push(a);
        a
    }
}

/// Play `plan` (with an optional changed step) for `seat` on a copy of `p`, under random
/// state `seed` (never the game's own: that would show the real future shops).
fn run<'a>(p: &Game<'a>, seat: usize, plan: &CurveBot, swap: Option<Swap>, seed: u64) -> (Game<'a>, Rec) {
    let mut g1 = p.clone();
    g1.rng = Rng::new(seed);
    let mut rec = Rec { plan: plan.clone(), acts: Vec::new(), legal: Vec::new(), swap, hit: false };
    let mut legal = Vec::new();
    g1.recruit(seat, &mut rec, &mut legal);
    (g1, rec)
}

/// A candidate turn policy: plan index and an optional swap.
pub(crate) type Cand = (usize, Option<Swap>);

/// The collector's swap kinds: Buy / Sell / Pass of a card (the "original" candidate set).
pub fn original_kind(k: u8) -> bool {
    k <= 2
}

/// The distinct candidate turns from a position: (candidate, end state under the planning
/// random state `ps_seed`, the seat shopping alone). The network's favourite plan first,
/// then up to `cands - 1` random other plans and up to `swaps` random swaps of the
/// favourite (one step changed to another action whose [`sig`] kind passes `kinds`).
/// Also returns
/// the deduplication check (see `Group::dup`).
pub(crate) fn candidates<'a>(p: &Game<'a>, seat: usize, net: &Mlp, cands: usize, swaps: usize, kinds: fn(u8) -> bool, rng: &mut Rng, ps_seed: u64) -> (Vec<(Cand, Game<'a>)>, [u32; 2]) {
    let ps = plans(p.duos);
    let mut seen: Vec<Vec<Action>> = Vec::new();
    let mut all: Vec<(f32, usize, Game<'a>, Rec)> = Vec::new();
    // dedup check: plans that act alike under ps_seed, re-run under 2 other states
    let mut dup = [0u32; 2];
    let extra = [ps_seed ^ 0x1111_2222_3333_4444, ps_seed ^ 0x5555_6666_7777_8888];
    for (k, plan) in ps.iter().enumerate() {
        let (g1, rec) = run(p, seat, plan, None, ps_seed);
        if let Some(j) = seen.iter().position(|x| *x == rec.acts) {
            dup[0] += 1;
            let rep = all[j].1;
            if extra.iter().any(|&sd| run(p, seat, plan, None, sd).1.acts != run(p, seat, &ps[rep], None, sd).1.acts) {
                dup[1] += 1;
            }
            continue;
        }
        seen.push(rec.acts.clone());
        let v = net.predict(&features::encode(&g1, seat, 2));
        all.push((v, k, g1, rec));
    }
    if all.is_empty() {
        return (Vec::new(), dup);
    }
    let best = (0..all.len()).min_by(|&a, &b| all[a].0.total_cmp(&all[b].0)).unwrap();
    let mut order: Vec<usize> = (0..all.len()).filter(|&i| i != best).collect();
    rng.shuffle(&mut order);
    order.truncate(cands.saturating_sub(1));
    order.insert(0, best);
    // swaps of the favourite: every (step, other card action) pair, then a random sample
    let kb = all[best].1;
    let fav = &all[best].3;
    let mut alts: Vec<Swap> = Vec::new();
    for (t, l) in fav.legal.iter().enumerate() {
        let own = fav.legal[t].iter().find(|(a, _)| *a == fav.acts[t]).map(|x| x.1);
        for &(_, sg) in l.iter().filter(|(a, sg)| *a != fav.acts[t] && Some(*sg) != own && kinds(sg.0)) {
            let w = Swap { at: t, sig: sg };
            if !alts.contains(&w) {
                alts.push(w);
            }
        }
    }
    rng.shuffle(&mut alts);
    let mut swapped: Vec<(Cand, Game<'a>)> = Vec::new();
    for w in alts {
        if swapped.len() >= swaps {
            break;
        }
        let (g1, rec) = run(p, seat, &ps[kb], Some(w), ps_seed);
        if !rec.hit || seen.contains(&rec.acts) {
            continue;
        }
        seen.push(rec.acts);
        swapped.push(((kb, Some(w)), g1));
    }
    let mut slots: Vec<Option<(f32, usize, Game<'a>, Rec)>> = all.into_iter().map(Some).collect();
    let mut out: Vec<(Cand, Game<'a>)> = order.into_iter().map(|i| {
        let (_, k, g, _) = slots[i].take().unwrap();
        ((k, None), g)
    }).collect();
    out.extend(swapped);
    if out.len() < 2 { (Vec::new(), dup) } else { (out, dup) }
}

/// One realization of candidate `cand`'s turn from position `p` (turn start, nobody has
/// acted) under random state `seed`: `seat` follows the candidate, every other living seat
/// is a value bot, all shopping interleaved. Returns the end state (all seats done) and
/// whether the swap happened.
fn realize<'a>(p: &Game<'a>, seat: usize, plan: &CurveBot, swap: Option<Swap>, net: &Arc<Mlp>, seed: u64) -> (Game<'a>, bool) {
    let mut rec = Rec { plan: plan.clone(), acts: Vec::new(), legal: Vec::new(), swap, hit: false };
    let g1 = realize_with(p, seat, &mut rec, net, seed);
    (g1, swap.is_none() || rec.hit)
}

/// A swap policy as a bot (for [`realize_with`]); `hit` tells whether the swap happened.
pub(crate) fn swap_bot(plan: &CurveBot, swap: Option<Swap>) -> impl Bot + SwapHit {
    Rec { plan: plan.clone(), acts: Vec::new(), legal: Vec::new(), swap, hit: false }
}

pub(crate) trait SwapHit {
    fn hit(&self) -> bool;
}

impl SwapHit for Rec {
    fn hit(&self) -> bool {
        self.swap.is_none() || self.hit
    }
}

/// One realization of `seat`'s turn played by `bot` from position `p` under random state
/// `seed`; every other living seat is a value bot, all shopping interleaved.
pub(crate) fn realize_with<'a>(p: &Game<'a>, seat: usize, bot: &mut dyn Bot, net: &Arc<Mlp>, seed: u64) -> Game<'a> {
    let mut g1 = p.clone();
    g1.log.clear();
    g1.rng = Rng::new(seed);
    let mut others: Vec<ValueBot> = (0..g1.seats.len())
        .map(|s| ValueBot::new(Some(net.clone()), g1.duos, 0.0, seed ^ ((s as u64 + 1) << 44))).collect();
    let waiting = g1.waiting_seats();
    let mut legal = Vec::new();
    {
        let mut mine = Some(bot);
        let mut bs: Vec<&mut dyn Bot> = Vec::with_capacity(others.len());
        for (s, b) in others.iter_mut().enumerate() {
            match (s == seat, mine.take()) {
                (true, Some(r)) => bs.push(r),
                (_, r) => {
                    mine = r;
                    bs.push(b);
                }
            }
        }
        g1.recruit_seats(&waiting, &mut bs, &mut legal);
    }
    g1
}

/// One group from self-play game `i` (None if the position or its candidates fail).
pub fn group(db: &CardDb, net: &Arc<Mlp>, c: &Collect, i: u64) -> Option<Group> {
    let gs = c.seed.wrapping_add(i.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    let (p, seat) = position(db, net, c, gs)?;
    group_at(net, c, &p, seat, gs)
}

/// The group for position `p` (turn start, before anyone's shop turn); `gs` seeds
/// everything, so the result doesn't depend on `p`'s own random state.
pub fn group_at(net: &Arc<Mlp>, c: &Collect, p: &Game, seat: usize, gs: u64) -> Option<Group> {
    let mut rng = Rng::new(gs ^ 0xCA4D);
    let ps_seed = rng.next_u64();
    let (cs, dup) = candidates(p, seat, net, c.cands, c.swaps, original_kind, &mut rng, ps_seed);
    if cs.len() < 2 {
        return None;
    }
    let teams = (p.teams.len() - 1).max(1) as f32;
    let all_plans = plans(p.duos);
    let m = cs.len();
    let mut xs: Vec<Vec<f32>> = cs.iter().map(|(_, g)| features::encode(g, seat, 2)).collect();
    let (mut bx, mut by, mut hit) = (vec![Vec::new(); m], vec![Vec::new(); m], vec![1.0f32; m]);
    // places[k][j]: candidate k, play-out j (the same seeds j for every candidate)
    let places: Vec<Vec<f32>> = if c.branch {
        let reals = c.reals.max(1);
        cs.iter().enumerate().map(|(k, ((pk, w), _))| {
            let mut v = Vec::with_capacity(reals * c.n);
            let mut hits = 0;
            for r in 0..reals {
                let rs = gs ^ (r as u64 + 1).wrapping_mul(0x2545_F491_4F6C_DD1D);
                let (end, h) = realize(p, seat, &all_plans[*pk], *w, net, rs);
                hits += h as usize;
                let x = features::encode(&end, seat, 2);
                let mut sum = 0.0;
                for j in 0..c.n {
                    let cs_ = rs ^ (j as u64 + 1).wrapping_mul(0x6A09_E667_F3BC_C908);
                    let y = (play_out(&end, seat, None, net, cs_) as f32 - 1.0) / teams;
                    sum += y;
                    v.push(y);
                }
                if r == 0 {
                    xs[k] = x.clone();
                }
                bx[k].push(x);
                by[k].push(sum / c.n.max(1) as f32);
            }
            hit[k] = hits as f32 / reals as f32;
            v
        }).collect()
    } else {
        cs.iter().map(|(_, g)| (0..c.n).map(|j| {
            let seed = gs ^ (j as u64 + 1).wrapping_mul(0x2545_F491_4F6C_DD1D);
            (play_out(g, seat, None, net, seed) as f32 - 1.0) / teams
        }).collect()).collect()
    };
    let n = places[0].len();
    let ys: Vec<f32> = places.iter().map(|v| v.iter().sum::<f32>() / n as f32).collect();
    // SE of each candidate's difference to the group mean, from the paired play-outs
    let mut se = 0.0;
    for k in 0..m {
        let d: Vec<f32> = (0..n).map(|j| places[k][j] - (0..m).map(|q| places[q][j]).sum::<f32>() / m as f32).collect();
        let dm = d.iter().sum::<f32>() / n as f32;
        let var = d.iter().map(|v| (v - dm).powi(2)).sum::<f32>() / (n.max(2) - 1) as f32;
        se += (var / n as f32).sqrt();
    }
    Some(Group {
        turn: p.turn,
        xs,
        ys,
        plans: cs.iter().map(|((k, _), _)| *k as u16).collect(),
        swap: cs.iter().map(|((_, a), _)| a.is_some()).collect(),
        swap_sig: cs.iter().map(|((_, a), _)| a.map(|w| w.sig)).collect(),
        se_diff: se / m as f32,
        branch: c.branch,
        bx,
        by,
        swap_hit: hit,
        dup,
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
