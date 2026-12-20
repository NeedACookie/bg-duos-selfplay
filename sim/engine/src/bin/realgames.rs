//! M7: the value network on the user's real games (`sim/data/states`, from
//! `tools/extract_states.py`).
//!     cargo run --release --bin realgames -- [net=<network.json>] [sims=8] [out=<report.md>]
//! Per round: the network's expected team place for the user's team at the end of the shop
//! phase, the engine's win rate against each opponent team (on the last seen boards), the
//! actual combat result and the final place. Summary: how far the predictions are from the
//! final place, by stage of the game.
use bgsim::nn::Mlp;
use bgsim::real::{game_at_with, RealGame, AGE_GROWTH};
use bgsim::{features, CardDb};
use std::fmt::Write as _;
use std::path::PathBuf;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let get = |k: &str| args.iter().find_map(|a| a.strip_prefix(&format!("{k}=")).map(String::from));
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let net_path = get("net").map(PathBuf::from).unwrap_or_else(|| root.join("data/league/duos_2026-12-19/gen4.json"));
    let sims: usize = get("sims").and_then(|s| s.parse().ok()).unwrap_or(8);
    // age=1 turns aging of stale boards off
    let age: f32 = get("age").and_then(|s| s.parse().ok()).unwrap_or(AGE_GROWTH);
    let db = CardDb::load_default();
    let net = features::fit_network(Mlp::load(&net_path).expect("network file"), &db);
    let games = RealGame::load_all();
    let mut out = String::new();
    let _ = writeln!(out, "# Value network on real games\n\nNetwork: `{}`; card data {}; win rates from {sims} combats per opponent team; stale boards aged ×{age} a round.\n",
        net_path.display(), db.version);
    let _ = writeln!(out, "Expected place: the network's prediction for the user's team after the shop phase (1 = first). \
        Win rate: the engine's combats of the user's team against each other team's last seen boards.\n");
    // (stage, |error|) for the summary; stage = rounds 1-4, 5-8, 9+
    let mut err: Vec<(usize, f32, f32)> = Vec::new();
    for rg in &games {
        if !rg.complete { continue; }
        let Some(place) = rg.place else { continue };
        let _ = writeln!(out, "## {} ({}, place {place})\n", rg.game, db.try_id(&rg.hero).map(|h| db.def(h).name.clone()).unwrap_or(rg.hero.clone()));
        let _ = writeln!(out, "| round | tier | board | expected place | win rate vs each team | stale / unseen boards | unknown cards |\n|---:|---:|---|---:|---|---:|---|");
        for i in 0..rg.rounds.len() {
            let (g, seat, gaps) = game_at_with(&db, rg, i, 7 + i as u64, age);
            let teams = g.teams.len() as f32;
            let x = features::encode(&g, seat, 2);
            let expected = 1.0 + net.predict(&x) * (teams - 1.0);
            // win rate per opponent team, with more combats than the feature's 2
            let mine: Vec<_> = g.teams[0].seats.iter().map(|&s| bgsim::game::Warband::of(&db, &g.seats[s])).collect();
            let cap = if g.duos && g.alive_teams().len() > 2 { Some(bgsim::game::DUOS_CAP) } else { None };
            let mut rates = Vec::new();
            for o in g.alive_teams().into_iter().filter(|&o| o != 0) {
                let theirs: Vec<_> = g.teams[o].seats.iter().map(|&s| bgsim::game::Warband::of(&db, &g.seats[s])).collect();
                let mut score = 0.0;
                for k in 0..sims {
                    score += match bgsim::game::team_combat(&db, &mine, &theirs, cap, (i * 1000 + o * 100 + k) as u64) {
                        bgsim::combat::Outcome::Win { side: 0, .. } => 1.0,
                        bgsim::combat::Outcome::Tie => 0.5,
                        _ => 0.0,
                    };
                }
                rates.push(format!("{:.0}%", 100.0 * score / sims as f32));
            }
            let r = &rg.rounds[i];
            let board: Vec<String> = g.seats[seat].board.iter().map(|m| format!("{}{} {}/{}",
                if m.golden { "★" } else { "" }, db.def(m.card).name, m.atk, m.hp)).collect();
            let mut unknown = gaps.unknown_cards.clone();
            unknown.sort();
            unknown.dedup();
            let _ = writeln!(out, "| {} | {} | {} | {:.2} | {} | {} / {} | {} |", r.round, r.me.tier, board.join(", "), expected,
                rates.join(" "), gaps.stale_boards, gaps.unseen_boards, unknown.join(" "));
            let stage = match r.round { 0..=4 => 0, 5..=8 => 1, _ => 2 };
            err.push((stage, expected, place as f32));
        }
        let _ = writeln!(out);
    }
    let _ = writeln!(out, "## Summary\n\n| rounds | samples | mean expected place | mean final place | mean abs. error |\n|---|---:|---:|---:|---:|");
    for (st, name) in [(0, "1-4"), (1, "5-8"), (2, "9+")] {
        let v: Vec<_> = err.iter().filter(|e| e.0 == st).collect();
        if v.is_empty() { continue; }
        let n = v.len() as f32;
        let _ = writeln!(out, "| {name} | {} | {:.2} | {:.2} | {:.2} |", v.len(),
            v.iter().map(|e| e.1).sum::<f32>() / n, v.iter().map(|e| e.2).sum::<f32>() / n,
            v.iter().map(|e| (e.1 - e.2).abs()).sum::<f32>() / n);
    }
    let path = get("out").map(PathBuf::from).unwrap_or_else(|| root.join("data/real/value_on_real_games.md"));
    if let Some(d) = path.parent() { let _ = std::fs::create_dir_all(d); }
    std::fs::write(&path, &out).expect("write report");
    let summary = &out[out.find("## Summary").unwrap_or(0)..];
    println!("{summary}\nReport: {}", path.display());
}
