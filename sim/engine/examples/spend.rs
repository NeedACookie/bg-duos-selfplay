//! Does spending leftover Gold (CurveBot.spend) help? Value bots (gen 4) and curve bots,
//! each with and without it, in the same Duos lobbies.
//!     cargo run --release --example spend -- [lobbies=2000] [net=<path>]
use bgsim::bots::CurveBot;
use bgsim::nn::Mlp;
use bgsim::rating::{arena, table, Entrant};
use bgsim::value::ValueBot;
use bgsim::{features, CardDb};
use std::sync::Arc;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let get = |k: &str| args.iter().find_map(|a| a.strip_prefix(&format!("{k}=")).map(String::from));
    let lobbies: u64 = get("lobbies").and_then(|s| s.parse().ok()).unwrap_or(2000);
    let path = get("net").unwrap_or_else(|| format!("{}/../data/league/duos_2026-12-19/gen4.json", env!("CARGO_MANIFEST_DIR")));
    let db = CardDb::load_default();
    let net = Arc::new(features::fit_network(Mlp::load(std::path::Path::new(&path)).expect("network file"), &db));
    let value = |name: &str, spend: bool| {
        let net = net.clone();
        Entrant { name: name.into(), make: Box::new(move |s| {
            let mut b = ValueBot::new(Some(net.clone()), true, 0.0, s);
            for p in b.plans.iter_mut() { p.spend = spend; }
            Box::new(b)
        }) }
    };
    let curve = |name: &str, spend: bool| Entrant { name: name.into(), make: Box::new(move |_| {
        let mut b = CurveBot::standard();
        b.spend = spend;
        Box::new(b)
    }) };
    let entrants = vec![value("value + spend", true), value("value", false), curve("curve + spend", true), curve("curve", false)];
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    let t0 = std::time::Instant::now();
    let (st, _) = arena(&db, true, &entrants, lobbies, 5, threads);
    println!("{lobbies} Duos lobbies in {:.0}s, network {path}\n", t0.elapsed().as_secs_f64());
    print!("{}", table(&st));
}
