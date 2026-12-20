//! Rating harness: play many lobbies between bot types and measure them.
//!
//! Each lobby gives every team one entrant (both Duos seats play the same bot), drawn so
//! each entrant fills about the same number of teams. Measures:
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
                mine.push((i, play_lobby(db, duos, entrants, seed.wrapping_add((i as u64).wrapping_mul(0x9E37_79B9)))));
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
    let mut g = Game::new(db, duos, seed);
    let n_teams = g.teams.len();
    let mut rng = crate::rng::Rng::new(seed ^ 0xA5A5);
    let off = rng.below(entrants.len());
    let mut order: Vec<usize> = (0..n_teams).map(|t| (t + off) % entrants.len()).collect();
    rng.shuffle(&mut order);
    let mut bots: Vec<Box<dyn Bot>> = Vec::new();
    for s in 0..g.seats.len() {
        let t = g.seats[s].team;
        bots.push((entrants[order[t]].make)(seed.wrapping_mul(31).wrapping_add(s as u64)));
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
pub fn table(st: &[Standing]) -> String {
    let mut v = st.to_vec();
    v.sort_by(|a, b| a.mean_place.total_cmp(&b.mean_place));
    let mut s = format!("{:<22} {:>7} {:>14} {:>7} {:>7} {:>9}\n", "bot", "teams", "mean place", "1st %", "Elo", "Elo@half");
    for x in v {
        s += &format!("{:<22} {:>7} {:>8.3} ±{:.3} {:>6.1}% {:>7.0} {:>9.0}\n",
            x.name, x.teams, x.mean_place, x.ci95, 100.0 * x.firsts as f64 / x.teams.max(1) as f64, x.elo, x.elo_half);
    }
    s
}
