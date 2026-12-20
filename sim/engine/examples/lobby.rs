//! Play many random-bot lobbies and report what happens and how fast.
//!     cargo run --release --example lobby [-- solo] [games]
use bgsim::bots::RandomBot;
use bgsim::game::{Bot, Game};
use bgsim::CardDb;
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let duos = !args.iter().any(|a| a == "solo");
    let n: u64 = args.iter().filter_map(|a| a.parse().ok()).next().unwrap_or(2000);
    let db = CardDb::load_default();
    let t0 = Instant::now();
    let (mut turns, mut combats, mut ties, mut buys, mut tierups, mut passes, mut triples, mut seats) = (0u64, 0u64, 0u64, 0u64, 0u64, 0u64, 0u64, 0u64);
    let mut tier_end = [0u64; 7];
    let mut board_end = 0u64;
    for seed in 0..n {
        let mut g = Game::new(&db, duos, seed);
        let mut bots: Vec<Box<dyn Bot>> = (0..g.seats.len()).map(|i| Box::new(RandomBot::new(seed * 97 + i as u64)) as Box<dyn Bot>).collect();
        g.run(&mut bots);
        turns += g.turn as u64;
        combats += g.log.len() as u64;
        ties += g.log.iter().filter(|c| c.winner.is_none() && c.damage == 0).count() as u64;
        for s in &g.seats {
            seats += 1;
            buys += s.stats.buys as u64;
            tierups += s.stats.tier_ups as u64;
            passes += s.stats.passes as u64;
            triples += s.stats.triples as u64;
            tier_end[s.tier as usize] += 1;
            board_end += s.board.len() as u64;
        }
    }
    let dt = t0.elapsed().as_secs_f64();
    let f = |x: u64, d: u64| x as f64 / d as f64;
    println!("{} {} games in {:.2}s: {:.0} games/min on one core", n, if duos { "Duos" } else { "solo" }, dt, n as f64 / dt * 60.0);
    println!("turns per game {:.1}; combats per game {:.1} (ties {:.0}%)", f(turns, n), f(combats, n), 100.0 * f(ties, combats));
    println!("per seat per game: buys {:.1}, tier-ups {:.1}, passes {:.1}, triples {:.2}", f(buys, seats), f(tierups, seats), f(passes, seats), f(triples, seats));
    println!("tier at elimination/end: {:?} (tiers 1-6)", &tier_end[1..]);
    println!("board size at the end: {:.1}", f(board_end, seats));
}
