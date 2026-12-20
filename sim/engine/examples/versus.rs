//! Value networks against each other (all with the default plans, i.e. spending leftover
//! Gold) and the curve bot, in the same Duos lobbies.
//!     cargo run --release --example versus -- net=<a.json>,<b.json>[:fine][,...] [lobbies=3000] [seed=5]
//! `:fine:noact`: fine mode without judging Activate abilities. `…:nocarry` (last): without
//! the carry plans. `…:leak` (after `:nocarry`, before `:eff=`): planning copies keep the
//! game's rng, i.e. the bot sees the real next shops (the pre-2026-12-20 behaviour).
//! `partner=<spec>` (same syntax, or `curve`): every team is one entrant seat plus this
//! partner bot (one-seat cross-play; which seat alternates).
//! `:fine` after a path: that network also judges single Buy / Sell / Pass choices
//! (value.rs fine mode, default margins).
use bgsim::bots::CurveBot;
use bgsim::nn::Mlp;
use bgsim::rating::{table, Entrant};
use bgsim::value::ValueBot;
use bgsim::{features, CardDb};
use std::sync::Arc;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let get = |k: &str| args.iter().find_map(|a| a.strip_prefix(&format!("{k}=")).map(String::from));
    let lobbies: u64 = get("lobbies").and_then(|s| s.parse().ok()).unwrap_or(3000);
    let seed: u64 = get("seed").and_then(|s| s.parse().ok()).unwrap_or(5);
    let db = CardDb::load_default();
    let parse = |spec: &str| -> Entrant {
        // `:eff=X` (last): CurveBot.effect for all plans
        let (spec, eff) = match spec.rsplit_once(":eff=") { Some((p, x)) => (p, x.parse::<f32>().unwrap_or(0.0)), None => (spec, bgsim::value::EFFECT) };
        let (spec, leak) = match spec.strip_suffix(":leak") { Some(p) => (p, true), None => (spec, false) };
        let (spec, no_carry) = match spec.strip_suffix(":nocarry") { Some(p) => (p, true), None => (spec, false) };
        let (spec, no_act) = match spec.strip_suffix(":noact") { Some(p) => (p, true), None => (spec, false) };
        let (p, fine) = match spec.strip_suffix(":fine") { Some(p) => (p, true), None => (spec, false) };
        let net = Arc::new(features::fit_network(Mlp::load(std::path::Path::new(p)).expect("network file"), &db));
        let name = std::path::Path::new(p).file_stem().unwrap().to_string_lossy().to_string() + if fine { " fine" } else { "" } + if no_act { " (no Activate)" } else { "" } + if no_carry { " (no carry)" } else { "" } + if leak { " LEAK" } else { "" } + &if eff != bgsim::value::EFFECT { format!(" eff {eff}") } else { String::new() };
        Entrant { name, make: Box::new(move |s| {
            let mut b = ValueBot::new(Some(net.clone()), true, 0.0, s);
            b.fine = fine;
            b.fine_activate = !no_act;
            b.honest = !leak;
            if no_carry {
                b.plans.retain(|p| !p.carry);
            }
            for p in b.plans.iter_mut() {
                p.effect = eff;
            }
            Box::new(b)
        }) }
    };
    let mut entrants: Vec<Entrant> = get("net").expect("net=a,b").split(',').map(|spec| parse(spec)).collect();
    let curve = || Entrant { name: "curve".into(), make: Box::new(|_| Box::new(CurveBot::standard())) };
    let partner: Option<Entrant> = get("partner").map(|p| if p == "curve" { curve() } else { parse(&p) });
    if partner.is_none() || get("nocurve").is_none() {
        entrants.push(curve());
    }
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    let t0 = std::time::Instant::now();
    let (st, res) = bgsim::rating::arena_with(&db, true, &entrants, partner.as_ref(), lobbies, seed, threads);
    println!("{lobbies} Duos lobbies in {:.0}s{}\n", t0.elapsed().as_secs_f64(),
        partner.as_ref().map(|p| format!("; every team = entrant + partner {}", p.name)).unwrap_or_default());
    print!("{}", table(&st));
    let names: Vec<String> = entrants.iter().map(|e| e.name.clone()).collect();
    print!("\n{}", bgsim::rating::paired_table(&names, &res));
}
