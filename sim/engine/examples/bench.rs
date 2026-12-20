//! Combat throughput benchmark: `cargo run --release --example bench`.
use bgsim::cards::CardDb;
use bgsim::combat::{mk, Combat, Side};

fn main() {
    let d = CardDb::load_default();
    let side = |ids: &[&str], base: u32| Side::new(ids.iter().enumerate().map(|(i, id)| mk(&d, id, base + i as u32)).collect(), 4);
    let a = side(&["BGS_078", "BG28_300", "BG25_001", "BG26_800", "BGS_119", "BG19_010", "BG25_354"], 1);
    let b = side(&["BG25_022", "BG28_300", "BG37_238", "BG26_800", "BGS_119", "BGS_014", "BG25_001"], 100);
    let secs: f64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(2.0);
    let t = std::time::Instant::now();
    let mut n = 0u64;
    while t.elapsed().as_secs_f64() < secs {
        for _ in 0..1000 {
            let mut c = Combat::new(&d, a.clone(), b.clone(), n);
            c.run();
            n += 1;
        }
    }
    let per = t.elapsed().as_secs_f64() / n as f64;
    println!("{:.2} µs per combat ({:.0}/s)", per * 1e6, 1.0 / per);
}
