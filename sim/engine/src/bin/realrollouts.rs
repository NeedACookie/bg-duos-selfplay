//! M7: does the network's preferred first move actually do better than the user's? For
//! each round of the user's games (`real::shop_start`), the user's first move and the
//! network's best first move (`real::score_moves`) are each played out to the end of the
//! game many times: the value bots play every seat (the user's too, after the move), and
//! the user's team's final place is recorded. Both moves use the same seeds (paired), so
//! the difference measures the move, not the luck.
//!     cargo run --release --bin realrollouts -- [net=<network.json>] [n=64] [out=<report.md>]
//!
//! What this measures: which move does better *in the engine, with these bots playing on
//! from a rebuilt state*. It doesn't depend on the network's opinion of the end-of-turn
//! state (the old choice report's weakness), but it inherits the engine's and the bots'
//! limits. Not coaching advice.
use bgsim::game::Game;
use bgsim::nn::Mlp;
use bgsim::real::{play_out, score_moves, shop_start, user_move, RealGame};
use bgsim::shop::Action;
use bgsim::{features, CardDb};
use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::Arc;

fn rollout(g: &Game, seat: usize, a: Action, net: &Arc<Mlp>, seed: u64) -> u8 {
    play_out(g, seat, Some(a), net, seed)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let get = |k: &str| args.iter().find_map(|a| a.strip_prefix(&format!("{k}=")).map(String::from));
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let net_path = get("net").map(PathBuf::from).unwrap_or_else(|| root.join("data/league/duos_2026-12-19/gen4.json"));
    let n: usize = get("n").and_then(|s| s.parse().ok()).unwrap_or(64);
    let db = CardDb::load_default();
    let net = Arc::new(features::fit_network(Mlp::load(&net_path).expect("network file"), &db));
    let threads = std::thread::available_parallelism().map(|t| t.get()).unwrap_or(4);

    // the decisions: (game, round, state, user's move, bot's best move)
    struct Dec<'a> { game: String, round: u32, g: Game<'a>, seat: usize, mine: (String, Action), bot: (String, Action), predicted: f32 }
    let mut decs: Vec<Dec> = Vec::new();
    let games = RealGame::load_all();
    for rg in &games {
        for i in 1..rg.rounds.len() {
            let Some((g, seat, _)) = shop_start(&db, rg, i, 11 + i as u64) else { continue };
            let Some(mine) = user_move(&db, &rg.rounds[i]) else { continue };
            let scored = score_moves(&g, seat, &net, 8, 2, i as u64);
            let Some(u) = scored.iter().find(|x| x.name == mine) else { continue };
            let b = &scored[0];
            decs.push(Dec { game: rg.game.clone(), round: rg.rounds[i].round, g, seat,
                mine: (u.name.clone(), u.action), bot: (b.name.clone(), b.action), predicted: u.mean - b.mean });
        }
    }
    let t0 = std::time::Instant::now();
    // (index, user's mean place, bot's mean place, se of the paired difference)
    let results: Vec<(usize, f32, f32, f32)> = std::thread::scope(|sc| {
        let chunks: Vec<Vec<usize>> = (0..threads).map(|t| (t..decs.len()).step_by(threads).collect()).collect();
        let handles: Vec<_> = chunks.into_iter().map(|idx| {
            let decs = &decs;
            let net = &net;
            sc.spawn(move || {
                idx.into_iter().map(|d| {
                    let x = &decs[d];
                    let mut diffs = Vec::with_capacity(n);
                    let (mut su, mut sb) = (0.0f32, 0.0f32);
                    for k in 0..n {
                        let seed = (d as u64) << 32 ^ (k as u64 + 1).wrapping_mul(0x2545_F491);
                        let pu = rollout(&x.g, x.seat, x.mine.1, net, seed) as f32;
                        let pb = if x.bot.0 == x.mine.0 { pu } else { rollout(&x.g, x.seat, x.bot.1, net, seed) as f32 };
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
    let _ = writeln!(out, "# Your first move vs the network's, played out\n\nNetwork: `{}`; {n} paired rollouts per move \
        (value bots play every seat to the end of the game); {} decisions in {:.0}s.\n\n\
        Place: your team's mean final place in the engine (1 = best). Difference = your move − network's move \
        (positive: the network's move did better). **Not coaching advice**: engine, bots and rebuilt states are approximations.\n",
        net_path.display(), decs.len(), t0.elapsed().as_secs_f64());
    let _ = writeln!(out, "| game | round | your move | network's move | predicted gap | place after yours | after the network's | difference ± se |\n|---|---:|---|---|---:|---:|---:|---|");
    let (mut better, mut worse, mut same_move, mut sum_d, mut sum_pred) = (0, 0, 0, 0.0f32, 0.0f32);
    let mut pairs = Vec::new();
    for &(d, pu, pb, se) in &results {
        let x = &decs[d];
        let diff = pu - pb;
        let tag = if x.mine.0 == x.bot.0 { same_move += 1; "same move".to_string() }
            else if diff > 2.0 * se { better += 1; format!("{diff:+.2} ± {se:.2} (network's better)") }
            else if diff < -2.0 * se { worse += 1; format!("{diff:+.2} ± {se:.2} (yours better)") }
            else { format!("{diff:+.2} ± {se:.2}") };
        if x.mine.0 != x.bot.0 {
            sum_d += diff;
            sum_pred += x.predicted;
            pairs.push((x.predicted, diff));
        }
        let _ = writeln!(out, "| {} | {} | {} | {} | {:.2} | {pu:.2} | {pb:.2} | {tag} |", x.game, x.round, x.mine.0, x.bot.0, x.predicted);
    }
    let m = (decs.len() - same_move).max(1) as f32;
    // does the predicted gap say anything about the measured one? (correlation)
    let corr = {
        let k = pairs.len() as f32;
        let (mx, my) = (pairs.iter().map(|p| p.0).sum::<f32>() / k, pairs.iter().map(|p| p.1).sum::<f32>() / k);
        let sxy: f32 = pairs.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum();
        let sxx: f32 = pairs.iter().map(|p| (p.0 - mx).powi(2)).sum();
        let syy: f32 = pairs.iter().map(|p| (p.1 - my).powi(2)).sum();
        if sxx > 0.0 && syy > 0.0 { sxy / (sxx * syy).sqrt() } else { 0.0 }
    };
    let summary = format!("## Summary\n\n{} decisions; {same_move} where your move was the network's. Of the other {}:\n\
        - the network's move did better beyond 2 standard errors in {better}, yours in {worse}, the rest within noise;\n\
        - mean difference {:+.3} places (network predicted {:+.3});\n\
        - correlation of predicted and measured gap: {corr:.2}.\n",
        decs.len(), decs.len() - same_move, sum_d / m, sum_pred / m);
    let _ = writeln!(out, "\n{summary}");
    let path = get("out").map(PathBuf::from).unwrap_or_else(|| root.join("data/real/rollouts_on_real_games.md"));
    if let Some(dir) = path.parent() { let _ = std::fs::create_dir_all(dir); }
    std::fs::write(&path, &out).expect("write report");
    println!("{summary}\nReport: {}", path.display());
}
