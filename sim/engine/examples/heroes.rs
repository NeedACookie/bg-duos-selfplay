//! Hero report: CurveBot lobbies with heroes dealt as in a real game; per hero the games,
//! average place (1–8 solo, 1–4 Duos), hero power uses per game and Gold spent.
//!     cargo run --release --example heroes -- [lobbies=400] [duos=1]
use bgsim::bots::CurveBot;
use bgsim::game::{Bot, Game};
use bgsim::CardDb;
use std::collections::BTreeMap;

fn main() {
    let arg = |k: &str, d: u64| std::env::args().filter_map(|a| a.strip_prefix(&format!("{k}=")).and_then(|v| v.parse().ok())).next().unwrap_or(d);
    let n = arg("lobbies", 400);
    let duos = arg("duos", 1) == 1;
    let db = CardDb::load_default();
    let mut by: BTreeMap<String, (u32, f64, f64)> = BTreeMap::new();
    for seed in 0..n {
        let mut g = Game::new(&db, duos, seed);
        let mut bots: Vec<Box<dyn Bot>> = (0..g.seats.len()).map(|_| Box::new(CurveBot::standard()) as Box<dyn Bot>).collect();
        let places = g.run(&mut bots);
        for s in &g.seats {
            let name = if s.hero.hero == 0 { "(none)".to_string() } else { db.def(s.hero.hero).name.clone() };
            let e = by.entry(name).or_default();
            e.0 += 1;
            e.1 += places[s.team] as f64;
            e.2 += s.stats.hero_powers as f64;
        }
    }
    let mut rows: Vec<_> = by.into_iter().collect();
    rows.sort_by(|a, b| (a.1 .1 / a.1 .0 as f64).total_cmp(&(b.1 .1 / b.1 .0 as f64)));
    println!("{} {} lobbies, {} heroes seen", n, if duos { "Duos" } else { "solo" }, rows.len());
    println!("hero | games | avg place | hero powers per game");
    for (name, (k, p, u)) in rows {
        println!("{name} | {k} | {:.2} | {:.1}", p / k as f64, u / k as f64);
    }
}
