//! M7: the user's first shop decision of each round against the value bot's.
//!     cargo run --release --bin realchoices -- [net=<network.json>] [out=<report.md>]
//!         [reps=8] [sims=2]
//! `reps`: each move is scored as the mean over that many seeds for the rest of the turn
//! (the shop rolls after the move); the report gives the scores' standard error, and
//! counts a gap as clear only when it is more than twice the error of the difference.
//! `sims`: combats per opponent team in the network's win-rate input.
//! For each round (from round 2): the start of the shop phase (`real::shop_start`), every
//! legal first move, each judged like the value bot judges a choice: apply it on a copy,
//! let the best plan finish the turn, ask the network for the team's expected place.
//! Moves group the actions by what they do (playing a card counts once, at its best
//! position). Then where the user's actual first move ranks.
//!
//! Not coaching advice: the network and the rebuilt states are approximations (see
//! `real.rs`), and the engine's shop after the first move is random, not the real one.
use bgsim::nn::Mlp;
use bgsim::real::{score_moves, shop_start, user_move, RealGame};
use bgsim::{features, CardDb};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::PathBuf;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let get = |k: &str| args.iter().find_map(|a| a.strip_prefix(&format!("{k}=")).map(String::from));
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let net_path = get("net").map(PathBuf::from).unwrap_or_else(|| root.join("data/league/duos_2026-12-19/gen4.json"));
    let db = CardDb::load_default();
    let net = features::fit_network(Mlp::load(&net_path).expect("network file"), &db);
    let reps: usize = get("reps").and_then(|s| s.parse().ok()).unwrap_or(8).max(1);
    let sims: usize = get("sims").and_then(|s| s.parse().ok()).unwrap_or(2);
    let mut out = String::new();
    let _ = writeln!(out, "# First shop decision per round: you vs the value bot\n\nNetwork: `{}`; card data {}; {reps} seeds per move; {sims} combats per opponent team.\n\n\
        Each move is judged by the network's expected team place after the best plan finishes the turn \
        (lower is better). **Not coaching advice**: the network is trained in the engine only, and the \
        rebuilt states lack the previous combat's effects and other players' current boards.\n",
        net_path.display(), db.version);
    let (mut n, mut same, mut gap_sum, mut rank_sum) = (0, 0, 0.0f32, 0usize);
    let (mut clear, mut se_sum, mut se_n) = (0u32, 0.0f32, 0u32);
    let mut by_kind: BTreeMap<String, (u32, u32, f32)> = BTreeMap::new();
    for rg in RealGame::load_all() {
        let mut rows = Vec::new();
        for i in 1..rg.rounds.len() {
            let Some((g, seat, _)) = shop_start(&db, &rg, i, 11 + i as u64) else { continue };
            let Some(mine) = user_move(&db, &rg.rounds[i]) else { continue };
            let scored = score_moves(&g, seat, &net, reps, sims, i as u64);
            se_sum += scored.iter().map(|x| x.se).sum::<f32>();
            se_n += scored.len() as u32;
            let ranked: Vec<(String, f32)> = scored.iter().map(|x| (x.name.clone(), x.mean)).collect();
            let se_of = |m: &str| scored.iter().find(|x| x.name == m).map(|x| x.se).unwrap_or(0.0);
            let Some(pos) = ranked.iter().position(|(m, _)| *m == mine) else {
                rows.push(format!("| {} | {} | {mine} | not a legal move in the rebuilt state | | |", rg.rounds[i].round, rg.rounds[i].me.tier));
                continue;
            };
            let gap = ranked[pos].1 - ranked[0].1;
            let (se_u, se_b) = (se_of(&mine), se_of(&ranked[0].0));
            let is_clear = pos > 0 && gap > 2.0 * (se_u * se_u + se_b * se_b).sqrt();
            clear += is_clear as u32;
            n += 1;
            same += (pos == 0) as u32;
            gap_sum += gap;
            rank_sum += pos + 1;
            let kind = mine.split(' ').next().unwrap_or("").to_string();
            let e = by_kind.entry(kind).or_default();
            e.0 += 1;
            e.1 += (pos == 0) as u32;
            e.2 += gap;
            let top: Vec<String> = ranked.iter().take(3).map(|(m, v)| format!("{m} {v:.2}")).collect();
            rows.push(format!("| {} | {} | {mine} ({:.2}) | {} of {} | {:+.2}{} | {} |", rg.rounds[i].round, rg.rounds[i].me.tier,
                ranked[pos].1, pos + 1, ranked.len(), gap, if is_clear { " (clear)" } else { "" }, top.join("; ")));
        }
        if rows.is_empty() { continue; }
        let _ = writeln!(out, "## {} (place {})\n\n| round | tier | your first move (expected place) | rank | gap to best | bot's top 3 |\n|---:|---:|---|---|---:|---|",
            rg.game, rg.place.map(|p| p.to_string()).unwrap_or("?".into()));
        for r in rows { let _ = writeln!(out, "{r}"); }
        let _ = writeln!(out);
    }
    let _ = writeln!(out, "## Summary\n\n{n} decisions compared: yours was the bot's best in {same} ({:.0}%); mean rank {:.1}; mean gap {:.2} places.\n\n\
        Noise: a move's score has a mean standard error of {:.3} places ({reps} seeds). The gap to the bot's best is clear \
        (more than twice the error of the difference) in {clear} of {n} decisions.\n",
        100.0 * same as f32 / n.max(1) as f32, rank_sum as f32 / n.max(1) as f32, gap_sum / n.max(1) as f32,
        se_sum / se_n.max(1) as f32);
    let _ = writeln!(out, "| your move | decisions | same as the bot | mean gap |\n|---|---:|---:|---:|");
    for (k, (c, s, gsum)) in &by_kind {
        let _ = writeln!(out, "| {k} | {c} | {s} | {:.2} |", gsum / *c as f32);
    }
    let path = get("out").map(PathBuf::from).unwrap_or_else(|| root.join("data/real/choices_on_real_games.md"));
    if let Some(d) = path.parent() { let _ = std::fs::create_dir_all(d); }
    std::fs::write(&path, &out).expect("write report");
    println!("{}\nReport: {}", &out[out.find("## Summary").unwrap_or(0)..], path.display());
}
