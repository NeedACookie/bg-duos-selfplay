//! Offline comparison of value targets and network sizes on the same self-play data.
//! Every variant is scored on unseen games against the real final place, so the numbers
//! compare directly (a better estimate of the expected place has a lower MSE).
//!     cargo run --release --example td [-- games=12000] [net=path] [only=cards]
use bgsim::bots::CurveBot;
use bgsim::features;
use bgsim::nn::{Mlp, Train};
use bgsim::rng::Rng;
use bgsim::value::{lambda_targets, self_play, Player, ValueBot};
use bgsim::CardDb;
use std::sync::Arc;
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let games: u64 = args.iter().find_map(|a| a.strip_prefix("games=").and_then(|v| v.parse().ok())).unwrap_or(12000);
    let path = args.iter().find_map(|a| a.strip_prefix("net=").map(String::from)).unwrap_or_else(|| {
        format!("{}/../data/league/duos_fine_margin/gen4.json", env!("CARGO_MANIFEST_DIR"))
    });
    let db = CardDb::load_default();
    let base = Arc::new(bgsim::features::fit_network(Mlp::load(std::path::Path::new(&path)).expect("network file"), &db));
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    let t0 = Instant::now();
    let b2 = base.clone();
    let make = move |seed: u64, _team: usize, seat: usize| -> Player {
        if Rng::new(seed).below(100) < 15 {
            return Player::Other(Box::new(CurveBot::standard()));
        }
        let mut b = ValueBot::new(Some(b2.clone()), true, 0.1, seed ^ seat as u64);
        b.record = true;
        b.fine = true;
        Player::Value(b)
    };
    let data = self_play(&db, true, games, 4242, threads, &make);
    println!("self-play: {games} games, {} samples, {:.0}s", data.len(), t0.elapsed().as_secs_f64());
    let split = data.len() * 9 / 10;
    let xs: Vec<Vec<f32>> = data[..split].iter().map(|d| d.0.x.clone()).collect();
    let vx: Vec<Vec<f32>> = data[split..].iter().map(|d| d.0.x.clone()).collect();
    let vz: Vec<f32> = data[split..].iter().map(|d| d.1).collect();
    let vturn: Vec<u32> = data[split..].iter().map(|d| d.0.turn).collect();
    let mean = vz.iter().sum::<f32>() / vz.len() as f32;
    let var = vz.iter().map(|y| ((y - mean) as f64).powi(2)).sum::<f64>() / vz.len() as f64;
    let buckets: [(u32, u32); 4] = [(1, 3), (4, 6), (7, 9), (10, 99)];
    let report = |name: &str, net: &Mlp, secs: f64| {
        let mut line = format!("| {name} | {:.4} | {:.3} |", net.mse(&vx, &vz), 1.0 - net.mse(&vx, &vz) / var);
        for (a, b) in buckets {
            let idx: Vec<usize> = (0..vz.len()).filter(|&i| vturn[i] >= a && vturn[i] <= b).collect();
            let bx: Vec<Vec<f32>> = idx.iter().map(|&i| vx[i].clone()).collect();
            let bz: Vec<f32> = idx.iter().map(|&i| vz[i]).collect();
            let m = bz.iter().sum::<f32>() / bz.len().max(1) as f32;
            let v = bz.iter().map(|y| ((y - m) as f64).powi(2)).sum::<f64>() / bz.len().max(1) as f64;
            line += &format!(" {:.3} |", 1.0 - net.mse(&bx, &bz) / v);
        }
        line += &format!(" {secs:.0}s |");
        println!("{line}");
    };
    println!("\nheld-out: {} samples, variance {var:.4}\n", vz.len());
    println!("| variant | MSE vs final place | R² | R² t1-3 | R² t4-6 | R² t7-9 | R² t10+ | train |\n|---|---:|---:|---:|---:|---:|---:|---:|");
    report("current network (no training)", &base, 0.0);
    // (name, hidden sizes, λ, warm start from the current network, epochs, card inputs)
    let all_variants: Vec<(&str, Vec<usize>, f32, bool, usize, bool)> = vec![
        ("64×64 warm, final place (as now)", vec![64, 64], 1.0, true, 6, false),
        ("64×64 warm, λ 0.75", vec![64, 64], 0.75, true, 6, false),
        ("64×64 warm, λ 0.5", vec![64, 64], 0.5, true, 6, false),
        ("128×128 new, final place", vec![128, 128], 1.0, false, 10, false),
        ("128×128 new, λ 0.75", vec![128, 128], 0.75, false, 10, false),
        ("128×128 new, λ 0.5", vec![128, 128], 0.5, false, 10, false),
        ("256×256×128 new, λ 0.75", vec![256, 256, 128], 0.75, false, 10, false),
        ("64×64 warm + cards, final place", vec![64, 64], 1.0, true, 6, true),
        ("64×64 warm + cards, λ 0.75", vec![64, 64], 0.75, true, 6, true),
        ("64×64 warm + cards, 12 epochs", vec![64, 64], 1.0, true, 12, true),
        ("128×128 new + cards, final place", vec![128, 128], 1.0, false, 10, true),
    ];
    // only=cards: just the baseline and the card variants
    let only_cards = args.iter().any(|a| a == "only=cards");
    let variants: Vec<_> = all_variants.into_iter().enumerate()
        .filter(|(i, v)| !only_cards || *i == 0 || v.5).map(|(_, v)| v).collect();
    for (name, hidden, lambda, warm, epochs, cards) in variants {
        let t = Instant::now();
        let ys = &lambda_targets(&data, &base, lambda, threads)[..split];
        let mut net = if warm {
            if cards { base.with_sparse(features::card_names(&db)) } else { (*base).clone() }
        } else {
            let mut sizes = vec![features::N];
            sizes.extend(&hidden);
            sizes.push(1);
            let mut n = Mlp::new(&sizes, 5);
            n.fit_norm(&xs);
            if cards { n.with_sparse(features::card_names(&db)) } else { n }
        };
        net.train(&xs, ys, Train { epochs, batch: 256, lr: 1e-3, threads, seed: 3, ..Train::default() });
        report(name, &net, t.elapsed().as_secs_f64());
    }
}
