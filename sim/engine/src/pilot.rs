//! The four-cell pilot (astra_004 Q2): does the network or rollout selection pick a better
//! first decision, and does a wider candidate set help either?
//!
//! For each position (turn start, from self-play with the network): candidate turn
//! policies are generated once under a generation random state and frozen.
//! - O ("original"): the distinct plans plus Buy / Sell / Pass swaps of the favourite plan.
//! - E ("expanded"): O plus swaps of the other kinds of [`expert::sig`]: spell targets,
//!   Refresh, Activate, Magnetize, hero powers, ending the turn early (keeping a generator
//!   or the gold).
//!
//! Picks: N₀ / N₁ = the network's favourite end state in O / E (under the generation state,
//! as the collector ranks plans); R₀ / R₁ = the best mean place over selection batch A in
//! O / E. F = the deployed fine bot's own turn, a separate comparator. Every distinct pick
//! is then scored on evaluation batch B (independent seeds, shared by all picks, play-outs
//! from before the decision with all seats interleaved). With `stab`, R is selected again
//! on a second batch A' to see whether the choice is stable.
//!
//! Turns are engine turns = rounds (one shop phase and one combat).
//! Places are 1..=teams (lower is better); differences are per position, summarized with
//! the SE across positions.

use crate::expert::{self, candidates, original_kind, position, realize_with, swap_bot, Collect, SwapHit};
use crate::features;
use crate::game::{Bot, Game};
use crate::nn::Mlp;
use crate::real::play_out;
use crate::rng::Rng;
use crate::value::{plans, ValueBot};
use crate::CardDb;
use std::sync::Arc;

#[derive(Clone, Copy, Debug)]
pub struct Pilot {
    pub duos: bool,
    /// Plans per position (at most, the favourite included).
    pub cands: usize,
    /// Buy / Sell / Pass swaps in O (at most).
    pub swaps0: usize,
    /// Extra swaps of the other kinds in E (at most).
    pub swaps1: usize,
    /// Batch A: realizations × continuations; batch B the same.
    pub a: (usize, usize),
    pub b: (usize, usize),
    /// Select R a second time on batch A'.
    pub stab: bool,
    pub min_turn: u32,
    pub max_turn: u32,
    pub eps: f32,
    pub seed: u64,
}

/// A candidate: plan index and optional swap, or the fine bot (None).
type Pol = Option<expert::Cand>;

#[derive(Clone, Debug, Default)]
pub struct PilotRow {
    pub turn: u32,
    pub n_o: usize,
    pub n_e: usize,
    /// Candidate index of N₀, N₁, R₀, R₁ (into E; O is its prefix), and R₀/R₁ on A'.
    pub picks: [usize; 4],
    pub picks_stab: Option<[usize; 2]>,
    /// Batch-B mean place of N₀, N₁, R₀, R₁, F, and of R₀', R₁' (A' picks) if `stab`.
    pub val: [f32; 5],
    pub val_stab: Option<[f32; 2]>,
    /// Signature kind of each pick's swap (-1 = plain plan).
    pub kind: [i8; 4],
    /// Share of batch-B realizations in which the pick's swap executed.
    pub hit: [f32; 4],
}

fn mix(a: u64, b: u64) -> u64 {
    let mut z = a ^ b.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Mean place of policy `pol` over `batch` (realizations × continuations) from seed base
/// `base`, and the share of realizations in which its swap executed.
fn score(p: &Game, seat: usize, pol: Pol, net: &Arc<Mlp>, batch: (usize, usize), base: u64) -> (f32, f32) {
    let all = plans(p.duos);
    let (mut sum, mut hits, mut cnt) = (0.0f64, 0usize, 0usize);
    for r in 0..batch.0.max(1) {
        let rs = mix(base, r as u64 + 1);
        let end = match pol {
            Some((k, w)) => {
                let mut b = swap_bot(&all[k], w);
                let e = realize_with(p, seat, &mut b, net, rs);
                hits += b.hit() as usize;
                e
            }
            None => {
                let mut b = ValueBot::new(Some(net.clone()), p.duos, 0.0, rs ^ 0xF1AE);
                b.fine = true;
                hits += 1;
                realize_with(p, seat, &mut b as &mut dyn Bot, net, rs)
            }
        };
        for j in 0..batch.1.max(1) {
            sum += play_out(&end, seat, None, net, mix(rs, 0x1000 + j as u64)) as f64;
            cnt += 1;
        }
    }
    ((sum / cnt as f64) as f32, hits as f32 / batch.0.max(1) as f32)
}

fn argmin(v: &[f32]) -> usize {
    (0..v.len()).min_by(|&a, &b| v[a].total_cmp(&v[b])).unwrap()
}

/// One pilot row from self-play game `i` (None if 8 draws found no living seat at the turn,
/// fewer than 2 candidates, or the position is decided: all candidates equal on batch A).
pub fn row(db: &CardDb, net: &Arc<Mlp>, c: &Pilot, i: u64) -> Option<PilotRow> {
    let pc = Collect {
        duos: c.duos, cands: c.cands, swaps: 0, n: 1, reals: 1, eps: c.eps, min_turn: c.min_turn,
        max_turn: c.max_turn, seed: c.seed, threads: 1, branch: true,
    };
    // late positions: the drawn seat is often out already, so try up to 8 draws
    let base = c.seed.wrapping_add(i.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    let (gs, (p, seat)) = (0..8u64).find_map(|t| {
        let gs = if t == 0 { base } else { mix(base, 0x7E7 + t) };
        position(db, net, &pc, gs).map(|x| (gs, x))
    })?;
    // generation: the same rng state for both calls, so the plans (and O) are identical
    let grng = Rng::new(mix(gs, 0x6E4));
    let ps_seed = mix(gs, 0x6E5);
    let (o, _) = candidates(&p, seat, net, c.cands, c.swaps0, original_kind, &mut grng.clone(), ps_seed);
    let (wide, _) = candidates(&p, seat, net, c.cands, c.swaps1, |k| !original_kind(k), &mut grng.clone(), ps_seed);
    if o.len() < 2 {
        return None;
    }
    let n_o = o.len();
    let mut e = o;
    e.extend(wide.into_iter().filter(|((_, w), _)| w.is_some()));
    let pols: Vec<Pol> = e.iter().map(|(cd, _)| Some(*cd)).collect();
    let nv: Vec<f32> = e.iter().map(|(_, g)| net.predict(&features::encode(g, seat, 2))).collect();
    let n0 = argmin(&nv[..n_o]);
    let n1 = argmin(&nv);
    let sel = |base: u64| -> (usize, usize, f32) {
        let v: Vec<f32> = pols.iter().map(|&q| score(&p, seat, q, net, c.a, base).0).collect();
        let spread = v.iter().cloned().fold(f32::MIN, f32::max) - v.iter().cloned().fold(f32::MAX, f32::min);
        (argmin(&v[..n_o]), argmin(&v), spread)
    };
    let (r0, r1, spread) = sel(mix(gs, 0xA));
    if spread <= 0.0 {
        return None; // decided: every candidate ends in the same place on batch A
    }
    let stab = c.stab.then(|| { let (a, b, _) = sel(mix(gs, 0xA2)); (a, b) });
    // batch B: each distinct pick once
    let b = mix(gs, 0xB);
    let mut cache: Vec<(usize, (f32, f32))> = Vec::new();
    let mut val_of = |k: usize| -> (f32, f32) {
        if let Some(&(_, v)) = cache.iter().find(|(q, _)| *q == k) {
            return v;
        }
        let v = score(&p, seat, pols[k], net, c.b, b);
        cache.push((k, v));
        v
    };
    let picks = [n0, n1, r0, r1];
    let vs: Vec<(f32, f32)> = picks.iter().map(|&k| val_of(k)).collect();
    let f = score(&p, seat, None, net, c.b, b).0;
    let val_stab = stab.map(|(a, bb)| [val_of(a).0, val_of(bb).0]);
    let kind = picks.map(|k| e[k].0 .1.map(|w| w.sig.0 as i8).unwrap_or(-1));
    Some(PilotRow {
        turn: p.turn,
        n_o,
        n_e: e.len(),
        picks,
        picks_stab: stab.map(|(a, bb)| [a, bb]),
        val: [vs[0].0, vs[1].0, vs[2].0, vs[3].0, f],
        val_stab,
        kind,
        hit: [vs[0].1, vs[1].1, vs[2].1, vs[3].1],
    })
}

/// Rows for games 0..games in parallel (deterministic for a seed).
pub fn run(db: &CardDb, net: &Arc<Mlp>, c: &Pilot, games: u64, threads: usize, progress: &(dyn Fn(usize) + Sync)) -> Vec<PilotRow> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let done = std::sync::atomic::AtomicUsize::new(0);
    let mut parts: Vec<(usize, PilotRow)> = std::thread::scope(|sc| {
        let hs: Vec<_> = (0..threads.max(1)).map(|_| sc.spawn(|| {
            let mut mine = Vec::new();
            loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if i >= games as usize {
                    return mine;
                }
                if let Some(r) = row(db, net, c, i as u64) {
                    mine.push((i, r));
                }
                progress(done.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1);
            }
        })).collect();
        hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    parts.sort_by_key(|(i, _)| *i);
    parts.into_iter().map(|(_, r)| r).collect()
}

/// Mean and SE across positions of `f(row)`.
pub fn mean_se(rows: &[PilotRow], f: impl Fn(&PilotRow) -> Option<f32>) -> (f32, f32, usize) {
    let v: Vec<f32> = rows.iter().filter_map(f).collect();
    let n = v.len();
    if n == 0 {
        return (0.0, 0.0, 0);
    }
    let m = v.iter().sum::<f32>() / n as f32;
    let var = v.iter().map(|x| (x - m).powi(2)).sum::<f32>() / (n.max(2) - 1) as f32;
    (m, (var / n as f32).sqrt(), n)
}
