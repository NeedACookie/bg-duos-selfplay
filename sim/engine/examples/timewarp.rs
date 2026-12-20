//! Timewarp report: CurveBot lobbies; per Timewarped card the times bought in visits and
//! the buyer team's average place (1–8 solo, 1–4 Duos), plus visits per seat.
//! Rule-bot picks with hand-set values (timewarp::value): not a measure of card strength.
//!     cargo run --release --example timewarp -- [lobbies=300] [duos=1]
use bgsim::bots::CurveBot;
use bgsim::game::{Bot, Game};
use bgsim::CardDb;
use std::collections::BTreeMap;

fn main() {
    let arg = |k: &str, d: u64| std::env::args().filter_map(|a| a.strip_prefix(&format!("{k}=")).and_then(|v| v.parse().ok())).next().unwrap_or(d);
    let n = arg("lobbies", 300);
    let duos = arg("duos", 1) == 1;
    let db = CardDb::load_default();
    let mut by: BTreeMap<String, (u32, f64, u8, i32)> = BTreeMap::new();
    let (mut visits, mut seats, mut place_all) = (0u64, 0u64, 0f64);
    for seed in 0..n {
        let mut g = Game::new(&db, duos, seed);
        let mut bots: Vec<Box<dyn Bot>> = (0..g.seats.len()).map(|_| Box::new(CurveBot::standard()) as Box<dyn Bot>).collect();
        let places = g.run(&mut bots);
        for s in &g.seats {
            visits += s.tw.visits as u64;
            seats += 1;
            place_all += places[s.team] as f64;
            for &c in &s.tw.bought {
                let d = db.def(c);
                let e = by.entry(d.name.clone()).or_insert((0, 0.0, d.tw, d.cost));
                e.0 += 1;
                e.1 += places[s.team] as f64;
            }
        }
    }
    let mut rows: Vec<_> = by.into_iter().collect();
    rows.sort_by(|a, b| b.1 .0.cmp(&a.1 .0));
    println!("{} {} lobbies: {:.2} visits per seat, average place {:.2}", n, if duos { "Duos" } else { "solo" },
        visits as f64 / seats as f64, place_all / seats as f64);
    println!("card | set | cost | bought | buyer avg place");
    for (name, (k, p, set, cost)) in rows {
        println!("{name} | {} | {cost} | {k} | {:.2}", if set == 1 { "Minor" } else { "Major" }, p / k as f64);
    }
}
