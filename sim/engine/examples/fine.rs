//! Fine mode (single Buy / Sell / Pass choices judged by the network) against the coarse
//! value bot with the same network.
//!     cargo run --release --example fine [-- solo] [lobbies] [net=path]
use bgsim::bots::CurveBot;
use bgsim::game::Game;
use bgsim::nn::Mlp;
use bgsim::rating::{arena, table, Entrant};
use bgsim::value::{play_recorded, Player, ValueBot};
use bgsim::CardDb;
use std::sync::Arc;
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let duos = !args.iter().any(|a| a == "solo");
    let lobbies: u64 = args.iter().filter_map(|a| a.parse().ok()).next().unwrap_or(1000);
    let path = args.iter().find_map(|a| a.strip_prefix("net=").map(String::from)).unwrap_or_else(|| {
        format!("{}/../data/league/{}/gen6.json", env!("CARGO_MANIFEST_DIR"), if duos { "duos" } else { "solo" })
    });
    let db = CardDb::load_default();
    let net = Arc::new(bgsim::features::fit_network(Mlp::load(std::path::Path::new(&path)).expect("network file"), &db));
    let value = |name: &str, fine: bool| {
        let net = net.clone();
        Entrant { name: name.into(), make: Box::new(move |s| {
            let mut b = ValueBot::new(Some(net.clone()), duos, 0.0, s);
            b.fine = fine;
            Box::new(b)
        }) }
    };
    let entrants = vec![
        value("fine (buy/sell/pass)", true),
        value("coarse (plans only)", false),
        Entrant { name: "curve 2-5-7-9-11".into(), make: Box::new(|_| Box::new(CurveBot::standard())) },
    ];
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    let t0 = Instant::now();
    let (st, _) = arena(&db, duos, &entrants, lobbies, 5, threads);
    println!("{lobbies} {} lobbies in {:.0}s, network {path}\n", if duos { "Duos" } else { "solo" }, t0.elapsed().as_secs_f64());
    print!("{}", table(&st));
    // how often fine mode overrides the plan (all seats fine)
    let (mut d, mut b, mut s, mut p) = (0, 0, 0, 0);
    for seed in 0..20 {
        let mut g = Game::new(&db, duos, 500 + seed);
        let mut players: Vec<Player> = (0..g.seats.len()).map(|i| {
            let mut v = ValueBot::new(Some(net.clone()), duos, 0.0, seed * 13 + i as u64);
            v.fine = true;
            Player::Value(v)
        }).collect();
        play_recorded(&mut g, &mut players);
        for pl in &players {
            if let Player::Value(v) = pl {
                d += v.fine_stats.decisions;
                b += v.fine_stats.buy;
                s += v.fine_stats.sell;
                p += v.fine_stats.pass;
            }
        }
    }
    let pct = |x: u64| 100.0 * x as f64 / d.max(1) as f64;
    println!("\nfine decisions {d}: overrode the plan with a buy {:.1}%, a sell {:.1}%, a pass {:.1}%", pct(b), pct(s), pct(p));
}
