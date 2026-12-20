//! Rate the scripted bots against each other.
//!     cargo run --release --example arena [-- solo] [lobbies]
use bgsim::bots::{CurveBot, RandomBot};
use bgsim::rating::{arena, table, Entrant};
use bgsim::CardDb;
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let duos = !args.iter().any(|a| a == "solo");
    let lobbies: u64 = args.iter().filter_map(|a| a.parse().ok()).next().unwrap_or(20_000);
    let db = CardDb::load_default();
    let curve = |name: &str, schedule: [u32; 5], tribe: bool| Entrant {
        name: name.into(),
        make: Box::new(move |_| Box::new(CurveBot::new(schedule, tribe))),
    };
    let entrants = vec![
        Entrant { name: "random".into(), make: Box::new(|s| Box::new(RandomBot::new(s))) },
        curve("curve 2-5-7-9-11", [2, 5, 7, 9, 11], false),
        curve("curve+tribe", [2, 5, 7, 9, 11], true),
        curve("fast 2-4-6-8-10", [2, 4, 6, 8, 10], false),
        curve("slow 3-6-8-10-12", [3, 6, 8, 10, 12], false),
    ];
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    let t0 = Instant::now();
    let (st, _) = arena(&db, duos, &entrants, lobbies, 1, threads);
    let dt = t0.elapsed().as_secs_f64();
    println!("{} {} lobbies on {threads} threads in {dt:.1}s ({:.0} games/min)\n",
        lobbies, if duos { "Duos" } else { "solo" }, lobbies as f64 / dt * 60.0);
    print!("{}", table(&st));
}
