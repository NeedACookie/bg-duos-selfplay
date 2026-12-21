//! Rating harness: play many lobbies between bot types and measure them.
//!
//! Each lobby gives every team one entrant (both Duos seats play the same bot), drawn so
//! each entrant fills about the same number of teams. With a `partner` (Duos, `arena_with`)
//! an entrant plays one seat of its team and the partner bot the other (which seat
//! alternates by team and lobby): this measures how much one seat helps a teammate it
//! wasn't trained with, instead of two copies of the same bot. Measures:
//! - average place with a 95% interval (normal approximation);
//! - a multiplayer Elo: each lobby counts as every pair of teams playing a match
//!   (better place = win), K = 16 / (teams − 1), entrants start at 1500. Elo is simpler
//!   than TrueSkill and enough to rank a handful of fixed bots.
//!
//! Lobbies run in parallel (std threads); results don't depend on the thread count
//! because every lobby has its own seed and ratings are updated in lobby order.

use crate::cards::CardDb;
use crate::game::{Bot, Game};

pub type Factory = Box<dyn Fn(u64) -> Box<dyn Bot> + Sync>;

pub struct Entrant {
    pub name: String,
    pub make: Factory,
}

/// One lobby's result: (entrant index, place) per team.
pub type LobbyResult = Vec<(usize, u8)>;

#[derive(Clone, Debug)]
pub struct Standing {
    pub name: String,
    pub teams: u64,
    pub mean_place: f64,
    /// Half-width of the 95% interval of the mean place.
    pub ci95: f64,
    pub elo: f64,
    /// Elo after the first half of the lobbies (stability check).
    pub elo_half: f64,
    pub firsts: u64,
}

/// Play `lobbies` games with the given entrants. `duos`: 4 teams of 2, else 8 of 1.
pub fn arena(db: &CardDb, duos: bool, entrants: &[Entrant], lobbies: u64, seed: u64, threads: usize) -> (Vec<Standing>, Vec<LobbyResult>) {
    arena_with(db, duos, entrants, None, lobbies, seed, threads)
}

/// `arena` where, with `partner` (Duos), each entrant fills one seat per team and `partner`
/// the other.
pub fn arena_with(db: &CardDb, duos: bool, entrants: &[Entrant], partner: Option<&Entrant>, lobbies: u64, seed: u64, threads: usize) -> (Vec<Standing>, Vec<LobbyResult>) {
    // threads take the next lobby from a shared counter (bots can differ a lot in speed)
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut results: Vec<Option<LobbyResult>> = vec![None; lobbies as usize];
    let parts: Vec<Vec<(usize, LobbyResult)>> = std::thread::scope(|sc| {
        let hs: Vec<_> = (0..threads.max(1)).map(|_| sc.spawn(|| {
            let mut mine = Vec::new();
            loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if i >= lobbies as usize {
                    return mine;
                }
                mine.push((i, play_lobby_with(db, duos, entrants, partner, seed.wrapping_add((i as u64).wrapping_mul(0x9E37_79B9)))));
            }
        })).collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    for (i, r) in parts.into_iter().flatten() {
        results[i] = Some(r);
    }
    let results: Vec<LobbyResult> = results.into_iter().map(|r| r.unwrap()).collect();
    (standings(entrants, &results), results)
}

/// One lobby: assign entrants to teams in rotation (offset by the seed), play it out.
pub fn play_lobby(db: &CardDb, duos: bool, entrants: &[Entrant], seed: u64) -> LobbyResult {
    play_lobby_with(db, duos, entrants, None, seed)
}

/// `play_lobby` with an optional fixed partner for one seat of every team (Duos).
pub fn play_lobby_with(db: &CardDb, duos: bool, entrants: &[Entrant], partner: Option<&Entrant>, seed: u64) -> LobbyResult {
    let mut g = Game::new(db, duos, seed);
    let n_teams = g.teams.len();
    let mut rng = crate::rng::Rng::new(seed ^ 0xA5A5);
    let off = rng.below(entrants.len());
    let mut order: Vec<usize> = (0..n_teams).map(|t| (t + off) % entrants.len()).collect();
    rng.shuffle(&mut order);
    let mut bots: Vec<Box<dyn Bot>> = Vec::new();
    let flip = rng.below(2);
    for s in 0..g.seats.len() {
        let t = g.seats[s].team;
        let bseed = seed.wrapping_mul(31).wrapping_add(s as u64);
        // with a partner: the entrant takes seat (t + flip) % 2 of its team
        let k = g.teams[t].seats.iter().position(|&x| x == s).unwrap_or(0);
        match partner {
            Some(p) if duos && k != (t + flip) % 2 => bots.push((p.make)(bseed)),
            _ => bots.push((entrants[order[t]].make)(bseed)),
        }
    }
    let places = g.run(&mut bots);
    (0..n_teams).map(|t| (order[t], places[t])).collect()
}

pub fn standings(entrants: &[Entrant], results: &[LobbyResult]) -> Vec<Standing> {
    let n = entrants.len();
    let mut sum = vec![0f64; n];
    let mut sq = vec![0f64; n];
    let mut cnt = vec![0u64; n];
    let mut firsts = vec![0u64; n];
    let mut elo = vec![1500f64; n];
    let mut elo_half = elo.clone();
    for (li, r) in results.iter().enumerate() {
        for &(e, p) in r {
            sum[e] += p as f64;
            sq[e] += (p as f64).powi(2);
            cnt[e] += 1;
            if p == 1 { firsts[e] += 1; }
        }
        let k = 16.0 / (r.len() as f64 - 1.0);
        let mut delta = vec![0f64; n];
        for i in 0..r.len() {
            for j in 0..r.len() {
                let ((ei, pi), (ej, pj)) = (r[i], r[j]);
                if i == j || ei == ej { continue; }
                let exp = 1.0 / (1.0 + 10f64.powf((elo[ej] - elo[ei]) / 400.0));
                let score = if pi < pj { 1.0 } else if pi == pj { 0.5 } else { 0.0 };
                delta[ei] += k * (score - exp);
            }
        }
        for e in 0..n { elo[e] += delta[e]; }
        if li + 1 == results.len() / 2 { elo_half = elo.clone(); }
    }
    (0..n).map(|e| {
        let c = cnt[e].max(1) as f64;
        let mean = sum[e] / c;
        let var = (sq[e] / c - mean * mean).max(0.0);
        Standing {
            name: entrants[e].name.clone(), teams: cnt[e], mean_place: mean,
            ci95: 1.96 * (var / c).sqrt(), elo: elo[e], elo_half: elo_half[e], firsts: firsts[e],
        }
    }).collect()
}

/// Plain-text table of standings, best first.
/// Paired comparison of entrants `a` and `b` over the lobbies where both played: the mean
/// of d = place(a) − place(b) per lobby (each entrant's teams averaged within the lobby) and
/// its standard error over lobbies. This uses the within-lobby dependence (placements in
/// one lobby are not independent) instead of assuming it away. Negative = `a` is better.
pub fn paired(results: &[LobbyResult], a: usize, b: usize) -> (f64, f64, u64) {
    let mut ds = Vec::new();
    for r in results {
        let mean = |e: usize| {
            let v: Vec<f64> = r.iter().filter(|x| x.0 == e).map(|x| x.1 as f64).collect();
            if v.is_empty() { None } else { Some(v.iter().sum::<f64>() / v.len() as f64) }
        };
        if let (Some(x), Some(y)) = (mean(a), mean(b)) {
            ds.push(x - y);
        }
    }
    let n = ds.len() as f64;
    if n < 2.0 {
        return (f64::NAN, f64::NAN, ds.len() as u64);
    }
    let m = ds.iter().sum::<f64>() / n;
    let var = ds.iter().map(|d| (d - m).powi(2)).sum::<f64>() / (n - 1.0);
    (m, (var / n).sqrt(), ds.len() as u64)
}

/// `paired` for every pair of entrants, as a text table.
pub fn paired_table(names: &[String], results: &[LobbyResult]) -> String {
    let mut s = String::from("paired (per lobby, a − b; negative = a better; ± is one SE over the lobbies with both):\n");
    for a in 0..names.len() {
        for b in a + 1..names.len() {
            let (m, se, n) = paired(results, a, b);
            s += &format!("  {:<28} vs {:<28} {:+.3} ±{:.3} SE  ({n} lobbies)\n", names[a], names[b], m, se);
        }
    }
    s
}

pub fn table(st: &[Standing]) -> String {
    let mut v = st.to_vec();
    v.sort_by(|a, b| a.mean_place.total_cmp(&b.mean_place));
    let mut s = format!("{:<22} {:>7} {:>14} {:>7} {:>7} {:>9}\n", "bot", "teams", "place ±95%", "1st %", "Elo", "Elo@half");
    for x in v {
        s += &format!("{:<22} {:>7} {:>8.3} ±{:.3} {:>6.1}% {:>7.0} {:>9.0}\n",
            x.name, x.teams, x.mean_place, x.ci95, 100.0 * x.firsts as f64 / x.teams.max(1) as f64, x.elo, x.elo_half);
    }
    s
}
