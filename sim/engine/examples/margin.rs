//! Fine mode with override margins: an alternative Buy / Sell / Pass replaces the plan's
//! action only when the network predicts it gains at least the margin (team places).
//!     cargo run --release --example margin [-- solo] [lobbies] [net=path]
use bgsim::nn::Mlp;
use bgsim::rating::{arena, table, Entrant};
use bgsim::value::ValueBot;
use bgsim::CardDb;
use std::sync::Arc;
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let duos = !args.iter().any(|a| a == "solo");
    let lobbies: u64 = args.iter().filter_map(|a| a.parse().ok()).next().unwrap_or(3000);
    let path = args.iter().find_map(|a| a.strip_prefix("net=").map(String::from)).unwrap_or_else(|| {
        format!("{}/../data/league/{}_fine/gen4.json", env!("CARGO_MANIFEST_DIR"), if duos { "duos" } else { "solo" })
    });
    let db = CardDb::load_default();
    let net = Arc::new(bgsim::features::fit_network(Mlp::load(std::path::Path::new(&path)).expect("network file"), &db));
    // [buy, sell, pass] margins in places
    let settings: Vec<(&str, [f32; 3])> = vec![
        ("fine, no margin", [0.0, 0.0, 0.0]),
        ("sells 0.03", [0.0, 0.03, 0.0]),
        ("sells 0.05", [0.0, 0.05, 0.0]),
        ("sells 0.05, buys/passes 0.02", [0.02, 0.05, 0.02]),
    ];
    let entrants: Vec<Entrant> = settings.iter().map(|&(name, m)| {
        let net = net.clone();
        Entrant { name: name.into(), make: Box::new(move |s| {
            let mut b = ValueBot::new(Some(net.clone()), duos, 0.0, s);
            b.fine = true;
            b.margin = m;
            Box::new(b)
        }) }
    }).collect();
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    let t0 = Instant::now();
    let (st, _) = arena(&db, duos, &entrants, lobbies, 11, threads);
    println!("{lobbies} {} lobbies in {:.0}s, network {path}\n", if duos { "Duos" } else { "solo" }, t0.elapsed().as_secs_f64());
    print!("{}", table(&st));
}
