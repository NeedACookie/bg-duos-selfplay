//! M5: the search bot against the scripted bots.
//!     cargo run --release --example search [-- solo] [lobbies] [rollouts]
use bgsim::bots::CurveBot;
use bgsim::rating::{arena, table, Entrant};
use bgsim::search::SearchBot;
use bgsim::CardDb;
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let duos = !args.iter().any(|a| a == "solo");
    let nums: Vec<u64> = args.iter().filter_map(|a| a.parse().ok()).collect();
    let lobbies = nums.first().copied().unwrap_or(1_000);
    let rollouts = nums.get(1).copied().unwrap_or(16) as usize;
    let db = CardDb::load_default();
    let curve = |name: &str, schedule: [u32; 5], tribe: bool| Entrant {
        name: name.into(),
        make: Box::new(move |_| Box::new(CurveBot::new(schedule, tribe))),
    };
    let entrants = vec![
        Entrant { name: format!("search ({rollouts} rollouts)"), make: Box::new(move |s| Box::new(SearchBot::new(s, rollouts))) },
        curve("curve 2-5-7-9-11", [2, 5, 7, 9, 11], false),
        curve("curve+tribe", [2, 5, 7, 9, 11], true),
        curve("slow 3-6-8-10-12", [3, 6, 8, 10, 12], false),
    ];
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    let t0 = Instant::now();
    let (st, _) = arena(&db, duos, &entrants, lobbies, 7, threads);
    let dt = t0.elapsed().as_secs_f64();
    println!("{} {} lobbies on {threads} threads in {dt:.1}s\n", lobbies, if duos { "Duos" } else { "solo" });
    print!("{}", table(&st));
    choices(&db, duos, (lobbies / 10).max(20), rollouts);
}

/// What the search chooses, by turn: one search team (both seats in Duos) against the
/// standard curve bot.
fn choices(db: &CardDb, duos: bool, games: u64, rollouts: usize) {
    use bgsim::game::Game;
    let mut log = Vec::new();
    let mut names = Vec::new();
    let mut places = 0u64;
    for seed in 0..games {
        let mut g = Game::new(db, duos, 1000 + seed);
        let mine: Vec<usize> = g.teams[0].seats.clone();
        let mut search: Vec<SearchBot> = mine.iter().map(|&s| SearchBot::new(seed * 7 + s as u64, rollouts)).collect();
        let mut curve = CurveBot::standard();
        let mut legal = Vec::new();
        while !g.over() && g.turn < bgsim::game::MAX_TURNS {
            for s in g.begin_turn() {
                match mine.iter().position(|&m| m == s) {
                    Some(k) => g.recruit(s, &mut search[k], &mut legal),
                    None => g.recruit(s, &mut curve, &mut legal),
                }
            }
            g.end_turn();
        }
        g.finish();
        places += g.teams[0].place as u64;
        names = (0..search[0].plans.len()).map(|k| search[0].plan_name(k)).collect();
        for s in &search {
            log.extend(s.stats.log.iter().copied());
        }
    }
    println!("\nplan choices of one search team vs 3 (solo: 7) curve bots, {games} games, mean place {:.2}",
        places as f64 / games as f64);
    print!("turn  decisions  tier");
    for n in &names { print!("  {n:>16}"); }
    println!("   gain vs schedule");
    let max_turn = log.iter().map(|x| x.0).max().unwrap_or(0).min(16);
    for t in 1..=max_turn {
        let rows: Vec<_> = log.iter().filter(|x| x.0 == t).collect();
        if rows.is_empty() { continue; }
        let n = rows.len() as f64;
        let tier = rows.iter().map(|x| x.1 as f64).sum::<f64>() / n;
        print!("{t:>4}  {:>9}  {tier:>4.1}", rows.len());
        for k in 0..names.len() {
            let c = rows.iter().filter(|x| x.2 == k).count() as f64;
            print!("  {:>15.0}%", 100.0 * c / n);
        }
        let gain = rows.iter().map(|x| x.4 - x.3).sum::<f64>() / n;
        println!("   {gain:>+.3}");
    }
}
