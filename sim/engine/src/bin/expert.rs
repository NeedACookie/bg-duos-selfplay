//! Expert iteration with rollouts (see src/expert.rs).
//!     cargo run --release --bin expert -- collect [games=2000] [cands=6] [swaps=0] [n=24] [eps=0.1]
//!         [min_turn=1] [max_turn=12] [seed=1] [net=<network.json>] [out=<groups.json>]
//!     cargo run --release --bin expert -- train data=<a.json>[,<b.json>...] [from=<network.json>]
//!         [w=4] [epochs=6] [lr=0.0003] [out=<network.json>]
//!     cargo run --release --bin expert -- score data=<a.json>[,...] net=<a.json>[,<b.json>...]
//! `train` holds out the last 10% of groups and prints the yardstick (expert::score) for
//! the starting and the trained network on them.
use bgsim::expert::{collect, score, Collect, Group};
use bgsim::nn::{Mlp, Train};
use bgsim::{features, CardDb};
use std::path::PathBuf;
use std::sync::Arc;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let get = |k: &str| args.iter().find_map(|a| a.strip_prefix(&format!("{k}=")).map(String::from));
    let num = |k: &str, d: f64| get(k).and_then(|s| s.parse::<f64>().ok()).unwrap_or(d);
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let gen4 = root.join("data/league/duos_2026-12-19/gen4.json").display().to_string();
    let db = CardDb::load_default();
    let threads = std::thread::available_parallelism().map(|t| t.get()).unwrap_or(4);
    let load_net = |p: &str| features::fit_network(Mlp::load(std::path::Path::new(p)).expect("network file"), &db);
    let load_data = || -> Vec<Group> {
        get("data").expect("data=").split(',').flat_map(|p| {
            let s = std::fs::read_to_string(p).expect("data file");
            serde_json::from_str::<Vec<Group>>(&s).expect("data json")
        }).collect()
    };
    match args.first().map(String::as_str) {
        Some("collect") => {
            let net = Arc::new(load_net(&get("net").unwrap_or(gen4)));
            let c = Collect {
                duos: true, cands: num("cands", 6.0) as usize, swaps: num("swaps", 0.0) as usize, n: num("n", 24.0) as usize, eps: num("eps", 0.1) as f32,
                min_turn: num("min_turn", 1.0) as u32, max_turn: num("max_turn", 12.0) as u32, seed: num("seed", 1.0) as u64, threads,
                branch: num("branch", 1.0) != 0.0,
            };
            let games = num("games", 2000.0) as u64;
            let t0 = std::time::Instant::now();
            let step = (games / 20).max(1) as usize;
            let gs = collect(&db, &net, &c, games, &|d| if d % step == 0 {
                eprintln!("{d}/{games} games, {:.0}s", t0.elapsed().as_secs_f64());
            });
            let out = get("out").map(PathBuf::from).unwrap_or_else(|| root.join(format!("data/expert/groups_seed{}.json", c.seed)));
            if let Some(d) = out.parent() { let _ = std::fs::create_dir_all(d); }
            std::fs::write(&out, serde_json::to_string(&gs).unwrap()).expect("write");
            let se = gs.iter().map(|g| g.se_diff).sum::<f32>() / gs.len().max(1) as f32;
            let spread = gs.iter().map(|g| {
                let m = g.ys.iter().sum::<f32>() / g.ys.len() as f32;
                (g.ys.iter().map(|y| (y - m).powi(2)).sum::<f32>() / g.ys.len() as f32).sqrt()
            }).sum::<f32>() / gs.len().max(1) as f32;
            println!("{} groups from {games} games in {:.0}s -> {}\nspread of candidates within a group: {:.3} places; \
                noise (se of a difference): {:.3} places",
                gs.len(), t0.elapsed().as_secs_f64(), out.display(), spread * 3.0, se * 3.0);
        }
        Some("train") => {
            let gs = load_data();
            let split = gs.len() * 9 / 10;
            let (tr, va) = gs.split_at(split);
            let from = get("from").unwrap_or(gen4);
            let mut net = load_net(&from);
            let before = score(&net, va, 4);
            let (mut xs, mut ys, mut groups) = (Vec::new(), Vec::new(), Vec::new());
            for g in tr {
                let start = xs.len();
                xs.extend(g.xs.iter().cloned());
                ys.extend(g.ys.iter().cloned());
                groups.push((start..xs.len()).collect::<Vec<usize>>());
            }
            let t = Train { epochs: num("epochs", 6.0) as usize, batch: 32, lr: num("lr", 3e-4) as f32, threads, seed: 7, ..Train::default() };
            let t0 = std::time::Instant::now();
            let hist = net.train_groups(&xs, &ys, &groups, num("w", 4.0) as f32, t);
            let after = score(&net, va, 4);
            println!("trained on {} groups ({} states) in {:.0}s; training MSE by epoch {:?}", tr.len(), xs.len(),
                t0.elapsed().as_secs_f64(), hist.iter().map(|v| (v * 1e4).round() / 1e4).collect::<Vec<_>>());
            println!("held out ({} groups):\n  start   {before:?}\n  trained {after:?}", va.len());
            let out = get("out").map(PathBuf::from).unwrap_or_else(|| root.join("data/expert/net.json"));
            if let Some(d) = out.parent() { let _ = std::fs::create_dir_all(d); }
            net.save(&out).expect("save");
            println!("-> {}", out.display());
        }
        Some("score") => {
            let gs = load_data();
            for p in get("net").unwrap_or(gen4).split(',') {
                println!("{p}: {:?}", score(&load_net(p), &gs, 4));
            }
        }
        _ => eprintln!("usage: expert collect|train|score ... (see the source header)"),
    }
}
