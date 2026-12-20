//! M6: self-play league. Each generation:
//!   1. self-play games (gen 0: random plans; later: the newest network with 10%
//!      exploration on most teams, older generations and the curve bot on the rest);
//!   2. train a value network on the last two generations' data (warm start);
//!   3. rate the new generation against the previous one and the scripted bots.
//! At the end, all generations play one arena together ("ratings rise").
//!
//!     cargo run --release --bin league -- [solo] [gens=5] [games=3000] [eval=1000]
//!         [fine from=<network.json>] [dir=<name>] [lambda=1.0] [hidden=64,64] [cards]
//! Writes sim/data/league/<duos|solo>/gen<k>.json and log.md.
//! `fine`: value bots judge single Buy / Sell / Pass choices (see value.rs); with `from`
//! the league starts from that network as generation 0 (no random-plan data) and writes to
//! <duos|solo>_fine/ (or `dir`). `lambda` < 1: TD(λ) targets bootstrapped from the previous
//! generation (value::lambda_targets); `hidden`: layer sizes (a new size starts untrained);
//! `cards`: card-identity inputs (features::card_names; added to a network without them).
//! Fine bots use value::DEFAULT_MARGIN. Ratings then also include the starting network in coarse mode.

use bgsim::bots::CurveBot;
use bgsim::features;
use bgsim::nn::{Mlp, Train};
use bgsim::rating::{arena, table, Entrant};
use bgsim::rng::Rng;
use bgsim::value::{lambda_targets, plan_name, plans, self_play, Player, Sample, ValueBot};
use bgsim::CardDb;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

fn arg(args: &[String], key: &str, default: u64) -> u64 {
    args.iter().find_map(|a| a.strip_prefix(&format!("{key}=")).and_then(|v| v.parse().ok())).unwrap_or(default)
}

fn train(prev: Option<&Mlp>, data: &[(Sample, f32)], targets: &[f32], hidden: &[usize], cards: Option<&[String]>, threads: usize, seed: u64, log: &mut String) -> Mlp {
    let split = data.len() * 9 / 10; // data is in game order: the last 10% are unseen games
    let (tr, va) = data.split_at(split);
    let xs: Vec<Vec<f32>> = tr.iter().map(|d| d.0.x.clone()).collect();
    let ys: Vec<f32> = targets[..split].to_vec();
    let vx: Vec<Vec<f32>> = va.iter().map(|d| d.0.x.clone()).collect();
    let vy: Vec<f32> = va.iter().map(|d| d.1).collect();
    let mut sizes = vec![features::N];
    sizes.extend(hidden);
    sizes.push(1);
    let mut net = match prev {
        Some(p) if p.sizes() == sizes => match cards {
            Some(c) if p.n_sparse == 0 => p.with_sparse(c.to_vec()),
            Some(c) if p.sparse_names == c => p.clone(),
            Some(c) => {
                // a patch changed the card set: carry the weights over by card name
                let (m, kept, added, dropped) = p.remap_sparse(c);
                let line = format!("  card inputs remapped to the current card data: {kept} kept, {added} new, {dropped} dropped\n");
                print!("{line}");
                log.push_str(&line);
                m
            }
            None => p.clone(),
        },
        _ => {
            let mut n = Mlp::new(&sizes, seed);
            n.fit_norm(&xs);
            match cards {
                Some(c) => n.with_sparse(c.to_vec()),
                None => n,
            }
        }
    };
    let t0 = Instant::now();
    net.train(&xs, &ys, Train { epochs: 6, batch: 256, lr: 1e-3, threads, seed, ..Train::default() });
    let mean = vy.iter().sum::<f32>() / vy.len().max(1) as f32;
    let var = vy.iter().map(|y| ((y - mean) as f64).powi(2)).sum::<f64>() / vy.len().max(1) as f64;
    let mse = net.mse(&vx, &vy);
    let line = format!("  trained on {} samples in {:.1}s: held-out MSE {:.4} vs variance {:.4} (R² {:.2})\n",
        xs.len(), t0.elapsed().as_secs_f64(), mse, var, 1.0 - mse / var);
    print!("{line}");
    log.push_str(&line);
    net
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let duos = !args.iter().any(|a| a == "solo");
    let gens = arg(&args, "gens", 5) as usize;
    let games = arg(&args, "games", 3000);
    let eval = arg(&args, "eval", 1000);
    let fine = args.iter().any(|a| a == "fine");
    let from = args.iter().find_map(|a| a.strip_prefix("from=").map(PathBuf::from));
    let lambda: f32 = args.iter().find_map(|a| a.strip_prefix("lambda=").and_then(|v| v.parse().ok())).unwrap_or(1.0);
    let hidden: Vec<usize> = args.iter().find_map(|a| a.strip_prefix("hidden=")).map(|v| v.split(',').filter_map(|x| x.parse().ok()).collect())
        .unwrap_or_else(|| vec![64, 64]);
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    let db = CardDb::load_default();
    let card_names = args.iter().any(|a| a == "cards").then(|| bgsim::features::card_names(&db));
    let mode = format!("{}{}", if duos { "duos" } else { "solo" }, if fine { "_fine" } else { "" });
    let mode = args.iter().find_map(|a| a.strip_prefix("dir=").map(String::from)).unwrap_or(mode);
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../data/league").join(mode);
    std::fs::create_dir_all(&dir).unwrap();
    let mut log = format!("# League run ({}{}), {} games/generation, {} rating lobbies\n\n",
        if duos { "Duos" } else { "solo" }, if fine { ", fine Buy/Sell/Pass choices" } else { "" }, games, eval);
    if fine {
        if card_names.is_some() {
            let _ = writeln!(log, "Card-identity inputs: {} (3 blocks)\n", bgsim::features::card_names(&db).len());
        }
        let _ = writeln!(log, "Override margins [buy, sell, pass]: {:?} places\n", bgsim::value::DEFAULT_MARGIN);
    }
    let names: Vec<String> = plans(duos).iter().map(plan_name).collect();
    let mut nets: Vec<Arc<Mlp>> = Vec::new();
    let mut prev_data: Vec<(Sample, f32)> = Vec::new();
    let start = match &from {
        Some(p) => {
            nets.push(Arc::new(bgsim::features::fit_network(Mlp::load(p).expect("network file"), &db)));
            let _ = writeln!(log, "Generation 0 = {}\n", p.display());
            1
        }
        None => 0,
    };
    let base = nets.first().cloned();
    for k in start..=gens {
        let t0 = Instant::now();
        let head = format!("## Generation {k}\n");
        print!("{head}");
        log.push_str(&head);
        // 1. self-play
        let league = nets.clone();
        let make = move |seed: u64, _team: usize, seat: usize| -> Player {
            let mut r = Rng::new(seed);
            if league.is_empty() {
                let mut b = ValueBot::new(None, duos, 1.0, seed ^ seat as u64);
                b.record = true;
                return Player::Value(b);
            }
            let roll = r.below(100);
            let net = if roll < 70 {
                league.last().unwrap().clone()
            } else if roll < 85 {
                league[r.below(league.len())].clone()
            } else {
                return Player::Other(Box::new(CurveBot::standard()));
            };
            let mut b = ValueBot::new(Some(net), duos, 0.1, seed ^ seat as u64);
            b.record = true;
            b.fine = fine;
            Player::Value(b)
        };
        let data = self_play(&db, duos, games, 1000 * k as u64 + 17, threads, &make);
        let line = format!("  self-play: {games} games, {} samples, {:.0}s\n", data.len(), t0.elapsed().as_secs_f64());
        print!("{line}");
        log.push_str(&line);
        // which plans the previous generation chose (greedy choices only show up as
        // the most frequent ones; exploration adds 10% uniform)
        if !nets.is_empty() {
            let mut cnt = vec![0u64; names.len()];
            for (s, _) in &data {
                cnt[s.plan] += 1;
            }
            let mut top: Vec<(u64, usize)> = cnt.iter().copied().zip(0..).collect();
            top.sort_by(|a, b| b.cmp(a));
            let total: u64 = cnt.iter().sum();
            let mut line = String::from("  most chosen plans:");
            for (c, i) in top.iter().take(6) {
                let _ = write!(line, " {} {:.0}%;", names[*i], 100.0 * *c as f64 / total as f64);
            }
            line.push('\n');
            print!("{line}");
            log.push_str(&line);
        }
        // 2. train on this and the previous generation's data
        let mut buf = prev_data.clone();
        buf.extend(data.iter().cloned());
        // training targets (the held-out score always uses the final place)
        let ys: Vec<f32> = match nets.last() {
            Some(v) if lambda < 1.0 => lambda_targets(&buf, v, lambda, threads),
            _ => buf.iter().map(|d| d.1).collect(),
        };
        let net = Arc::new(train(nets.last().map(|n| n.as_ref()), &buf, &ys, &hidden, card_names.as_deref(), threads, k as u64 + 1, &mut log));
        net.save(&dir.join(format!("gen{k}.json"))).unwrap();
        nets.push(net);
        prev_data = data;
        // 3. rate: new vs previous generation vs scripted bots
        let mut entrants = vec![value_entrant(&format!("gen {k}"), nets[k].clone(), duos, fine)];
        if k > 0 {
            entrants.push(value_entrant(&format!("gen {}", k - 1), nets[k - 1].clone(), duos, fine));
        }
        if let (Some(b), true) = (&base, fine) {
            entrants.push(value_entrant("gen 0 coarse", b.clone(), duos, false));
        }
        entrants.push(curve_entrant("curve 2-5-7-9-11", [2, 5, 7, 9, 11]));
        entrants.push(curve_entrant("slow 3-6-8-10-12", [3, 6, 8, 10, 12]));
        let (st, _) = arena(&db, duos, &entrants, eval, 77 + k as u64, threads);
        let t = table(&st);
        print!("{t}");
        let _ = writeln!(log, "\n```\n{t}```\n  generation time {:.0}s\n", t0.elapsed().as_secs_f64());
        std::fs::write(dir.join("log.md"), &log).unwrap();
    }
    // all generations together
    let mut entrants: Vec<Entrant> = nets.iter().enumerate().map(|(k, n)| value_entrant(&format!("gen {k}"), n.clone(), duos, fine)).collect();
    entrants.push(curve_entrant("curve 2-5-7-9-11", [2, 5, 7, 9, 11]));
    let (st, _) = arena(&db, duos, &entrants, eval * 2, 999, threads);
    let t = table(&st);
    println!("\nAll generations:\n{t}");
    let _ = writeln!(log, "## All generations together ({} lobbies)\n\n```\n{t}```", eval * 2);
    std::fs::write(dir.join("log.md"), &log).unwrap();
}

fn value_entrant(name: &str, net: Arc<Mlp>, duos: bool, fine: bool) -> Entrant {
    Entrant { name: name.into(), make: Box::new(move |s| {
        let mut b = ValueBot::new(Some(net.clone()), duos, 0.0, s);
        b.fine = fine;
        Box::new(b)
    }) }
}

fn curve_entrant(name: &str, schedule: [u32; 5]) -> Entrant {
    Entrant { name: name.into(), make: Box::new(move |_| Box::new(CurveBot::new(schedule, false))) }
}
