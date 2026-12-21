//! The four-cell pilot (src/pilot.rs).
//!     cargo run --release --example pilot -- [games=25] [cands=8] [swaps0=8] [swaps1=16]
//!         [a=8x8] [b=16x16] [stab=1] [min_turn=8] [max_turn=12] [eps=0.1] [seed=1]
//!         [net=<network.json>]
//! Turns are engine turns = rounds. Decided positions (all candidates equal on batch A)
//! are skipped.
use bgsim::nn::Mlp;
use bgsim::pilot::{mean_se, run, Pilot, PilotRow};
use bgsim::{features, CardDb};
use std::path::PathBuf;
use std::sync::Arc;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let get = |k: &str| args.iter().find_map(|a| a.strip_prefix(&format!("{k}=")).map(String::from));
    let num = |k: &str, d: f64| get(k).and_then(|s| s.parse::<f64>().ok()).unwrap_or(d);
    let batch = |k: &str, d: (usize, usize)| get(k).map(|s| {
        let (r, n) = s.split_once('x').expect("batch = RxN");
        (r.parse().unwrap(), n.parse().unwrap())
    }).unwrap_or(d);
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let net_path = get("net").unwrap_or(root.join("data/expert/expert1.json").display().to_string());
    let db = CardDb::load_default();
    let net = Arc::new(features::fit_network(Mlp::load(std::path::Path::new(&net_path)).expect("network"), &db));
    let c = Pilot {
        duos: true, cands: num("cands", 8.0) as usize, swaps0: num("swaps0", 8.0) as usize,
        swaps1: num("swaps1", 16.0) as usize, a: batch("a", (8, 8)), b: batch("b", (16, 16)),
        stab: num("stab", 1.0) != 0.0, min_turn: num("min_turn", 8.0) as u32, max_turn: num("max_turn", 12.0) as u32,
        eps: num("eps", 0.1) as f32, seed: num("seed", 1.0) as u64,
    };
    let games = num("games", 25.0) as u64;
    let threads = std::thread::available_parallelism().map(|t| t.get()).unwrap_or(4);
    let t0 = std::time::Instant::now();
    let rows = run(&db, &net, &c, games, threads, &|d| eprintln!("{d}/{games} positions, {:.0}s", t0.elapsed().as_secs_f64()));
    println!("pilot: net={net_path} {c:?}");
    println!("{} positions from {games} games in {:.0}s; places 1..4, lower is better\n", rows.len(), t0.elapsed().as_secs_f64());
    println!("turn |O| |E|  N0    N1    R0    R1    F     kinds(N0,N1,R0,R1)  R stable?");
    for r in &rows {
        let st = match r.picks_stab {
            Some(s) => format!("{}{}", if s[0] == r.picks[2] { "=" } else { "≠" }, if s[1] == r.picks[3] { "=" } else { "≠" }),
            None => String::new(),
        };
        println!("{:>4} {:>3} {:>3}  {:.3} {:.3} {:.3} {:.3} {:.3}  {:?}  {st}",
            r.turn, r.n_o, r.n_e, r.val[0], r.val[1], r.val[2], r.val[3], r.val[4], r.kind);
    }
    let d = |name: &str, f: &dyn Fn(&PilotRow) -> Option<f32>| {
        let (m, se, n) = mean_se(&rows, f);
        println!("{name:<34} {m:+.3} ± {se:.3} (SE over {n} positions)");
    };
    println!("\npaired differences in places (negative = first better):");
    d("R0 − N0 (rollouts vs net, O)", &|r| Some(r.val[2] - r.val[0]));
    d("N1 − N0 (net: wider set)", &|r| Some(r.val[1] - r.val[0]));
    d("R1 − R0 (rollouts: wider set)", &|r| Some(r.val[3] - r.val[2]));
    d("R1 − N1 (rollouts vs net, E)", &|r| Some(r.val[3] - r.val[1]));
    d("N0 − F (collector net pick vs fine)", &|r| Some(r.val[0] - r.val[4]));
    d("R0 − F", &|r| Some(r.val[2] - r.val[4]));
    d("R1 − F", &|r| Some(r.val[3] - r.val[4]));
    d("R0' − R0 (A' pick vs A pick, O)", &|r| r.val_stab.map(|v| v[0] - r.val[2]));
    d("R1' − R1 (A' pick vs A pick, E)", &|r| r.val_stab.map(|v| v[1] - r.val[3]));
    let same = |i: usize| rows.iter().filter(|r| r.picks_stab.map(|s| s[i] == r.picks[2 + i]).unwrap_or(false)).count();
    println!("\nR picks equal on A and A': O {}/{}, E {}/{}", same(0), rows.len(), same(1), rows.len());
    let e_only = rows.iter().filter(|r| r.picks[3] >= r.n_o).count();
    let n_e_only = rows.iter().filter(|r| r.picks[1] >= r.n_o).count();
    println!("picks outside O: R1 {e_only}/{}, N1 {n_e_only}/{}", rows.len(), rows.len());
    let mut kinds = [0usize; 10];
    for r in rows.iter().filter(|r| r.picks[3] >= r.n_o) {
        if r.kind[3] >= 0 {
            kinds[r.kind[3] as usize] += 1;
        }
    }
    println!("R1 kinds outside O (3 Refresh, 4 spell, 5 Activate, 6 Magnetize, 7/8 hero power, 9 end turn): {kinds:?}");
    let hit = rows.iter().map(|r| r.hit[3]).sum::<f32>() / rows.len().max(1) as f32;
    println!("R1 swap executed on batch B: {:.0}% of realizations", hit * 100.0);
}
