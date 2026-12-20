//! M7: the user's whole shop turn against the value bot's, played out. For each round of
//! the user's games, from the start of the shop phase (`real::shop_start`):
//! - yours: the logged end of your turn (`real::user_turn`);
//! - the bot's: the value bot plays the same start state (same first shop; later rolls
//!   from the engine).
//! Both are played out to the end of the game `n` times with the same seeds (value bots on
//! every seat), and the user's team's final place is compared. Also: does the network's
//! predicted gap between the two end-of-turn states match the played-out gap?
//!     cargo run --release --bin realturns -- [net=<network.json>] [n=128] [fine] [out=<report.md>]
//! `fine`: the bot plays its turn in fine mode (single Buy / Sell / Pass judged by the
//! network: its strongest play). The play-outs stay in the default (coarse) mode.
//!
//! Bias to keep in mind (my judgement): your end state comes from the log, with real buffs
//! the engine may not model, while the bot's turn is simulated in the engine; and the
//! bot's later rolls are the engine's, not the real shop. Not coaching advice.
use bgsim::game::{Bot, Game};
use bgsim::nn::Mlp;
use bgsim::real::{play_out, shop_start, user_turn, RealGame};
use bgsim::value::ValueBot;
use bgsim::{features, CardDb};
use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::Arc;

fn board(g: &Game, seat: usize) -> String {
    let s = &g.seats[seat];
    let b: Vec<String> = s.board.iter().map(|m| format!("{}{}", if m.golden { "★" } else { "" }, g.db.def(m.card).name)).collect();
    format!("T{} {}g: {}", s.tier, s.gold, b.join(", "))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let get = |k: &str| args.iter().find_map(|a| a.strip_prefix(&format!("{k}=")).map(String::from));
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let net_path = get("net").map(PathBuf::from).unwrap_or_else(|| root.join("data/league/duos_2026-12-19/gen4.json"));
    let n: usize = get("n").and_then(|s| s.parse().ok()).unwrap_or(128);
    let fine = args.iter().any(|a| a == "fine");
    let db = CardDb::load_default();
    let net = Arc::new(features::fit_network(Mlp::load(&net_path).expect("network file"), &db));
    let threads = std::thread::available_parallelism().map(|t| t.get()).unwrap_or(4);

    struct Turn<'a> { game: String, round: u32, seat: usize, yours: Game<'a>, bots: Game<'a>, predicted: f32 }
    let mut turns: Vec<Turn> = Vec::new();
    for rg in RealGame::load_all() {
        for i in 1..rg.rounds.len() {
            let Some((yours, seat)) = user_turn(&db, &rg, i, 11 + i as u64) else { continue };
            let Some((mut bots, _, _)) = shop_start(&db, &rg, i, 11 + i as u64) else { continue };
            let mut bot = ValueBot::new(Some(net.clone()), bots.duos, 0.0, 5 + i as u64);
            bot.fine = fine;
            let mut legal = Vec::new();
            bots.recruit(seat, &mut bot as &mut dyn Bot, &mut legal);
            let places = (yours.teams.len() - 1) as f32;
            let v = |g: &Game| 1.0 + net.predict(&features::encode(g, seat, 2)) * places;
            let predicted = v(&yours) - v(&bots);
            turns.push(Turn { game: rg.game.clone(), round: rg.rounds[i].round, seat, yours, bots, predicted });
        }
    }
    let t0 = std::time::Instant::now();
    // (index, mean place after yours, after the bot's, se of the paired difference)
    let results: Vec<(usize, f32, f32, f32)> = std::thread::scope(|sc| {
        let handles: Vec<_> = (0..threads).map(|t| {
            let (turns, net) = (&turns, &net);
            sc.spawn(move || {
                (t..turns.len()).step_by(threads).map(|d| {
                    let x = &turns[d];
                    let mut diffs = Vec::with_capacity(n);
                    let (mut su, mut sb) = (0.0f32, 0.0f32);
                    for k in 0..n {
                        let seed = (d as u64) << 32 ^ (k as u64 + 1).wrapping_mul(0x2545_F491);
                        let pu = play_out(&x.yours, x.seat, None, net, seed) as f32;
                        let pb = play_out(&x.bots, x.seat, None, net, seed) as f32;
                        su += pu;
                        sb += pb;
                        diffs.push(pu - pb);
                    }
                    let m = diffs.iter().sum::<f32>() / n as f32;
                    let var = diffs.iter().map(|v| (v - m).powi(2)).sum::<f32>() / (n.max(2) - 1) as f32;
                    (d, su / n as f32, sb / n as f32, (var / n as f32).sqrt())
                }).collect::<Vec<_>>()
            })
        }).collect();
        let mut all: Vec<_> = handles.into_iter().flat_map(|h| h.join().unwrap()).collect();
        all.sort_by_key(|r| r.0);
        all
    });

    let mut out = String::new();
    let _ = writeln!(out, "# Your shop turn vs the value bot's, played out\n\nNetwork: `{}`{}; {n} paired rollouts per turn; \
        {} turns in {:.0}s.\n\nPlace: your team's mean final place in the engine (1 = best). Difference = yours − the bot's \
        (positive: the bot's turn did better). Predicted: the network's gap between the two end-of-turn states. \
        **Not coaching advice**: your end state is from the log, the bot's from the engine (see the tool's notes).\n",
        net_path.display(), if fine { " (bot in fine mode)" } else { "" }, turns.len(), t0.elapsed().as_secs_f64());
    let _ = writeln!(out, "| game | round | your end of turn | bot's end of turn | predicted | after yours | after the bot's | difference ± se |\n|---|---:|---|---|---:|---:|---:|---|");
    let (mut bot_better, mut you_better, mut sum_d, mut sum_p) = (0, 0, 0.0f32, 0.0f32);
    let mut pairs = Vec::new();
    for &(d, pu, pb, se) in &results {
        let x = &turns[d];
        let diff = pu - pb;
        let tag = if diff > 2.0 * se { bot_better += 1; " (bot's better)" } else if diff < -2.0 * se { you_better += 1; " (yours better)" } else { "" };
        sum_d += diff;
        sum_p += x.predicted;
        pairs.push((x.predicted, diff));
        let _ = writeln!(out, "| {} | {} | {} | {} | {:+.2} | {pu:.2} | {pb:.2} | {diff:+.2} ± {se:.2}{tag} |", x.game, x.round,
            board(&x.yours, x.seat), board(&x.bots, x.seat), x.predicted);
    }
    let k = pairs.len().max(1) as f32;
    let corr = {
        let (mx, my) = (pairs.iter().map(|p| p.0).sum::<f32>() / k, pairs.iter().map(|p| p.1).sum::<f32>() / k);
        let sxy: f32 = pairs.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum();
        let sxx: f32 = pairs.iter().map(|p| (p.0 - mx).powi(2)).sum();
        let syy: f32 = pairs.iter().map(|p| (p.1 - my).powi(2)).sum();
        if sxx > 0.0 && syy > 0.0 { sxy / (sxx * syy).sqrt() } else { 0.0 }
    };
    let summary = format!("## Summary\n\n{} turns. The bot's turn did better beyond 2 standard errors in {bot_better}, yours in \
        {you_better}, the rest within noise.\n- Mean difference {:+.3} places (network predicted {:+.3}).\n\
        - Correlation of predicted and played-out gap: {corr:.2}.\n", turns.len(), sum_d / k, sum_p / k);
    let _ = writeln!(out, "\n{summary}");
    let path = get("out").map(PathBuf::from).unwrap_or_else(|| root.join("data/real/turns_on_real_games.md"));
    if let Some(dir) = path.parent() { let _ = std::fs::create_dir_all(dir); }
    std::fs::write(&path, &out).expect("write report");
    println!("{summary}\nReport: {}", path.display());
}
