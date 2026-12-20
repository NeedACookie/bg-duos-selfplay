//! Patch report between two card exports (see `bgsim::patch`).
//!     cargo run --release --bin patch -- [old.json] [new.json] [out.md]
//! Defaults: the newest export in `data/cards/` older than the current one, the current
//! `data/cards_bg.json`, and `data/patches/<old>_to_<new>.md`.
use bgsim::CardDb;
use std::path::{Path, PathBuf};

fn version_key(v: &str) -> Vec<u64> {
    v.split(|c: char| !c.is_ascii_digit()).filter_map(|x| x.parse().ok()).collect()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../data");
    let new_path = args.get(1).map(PathBuf::from).unwrap_or_else(|| data.join("cards_bg.json"));
    let new = CardDb::load(new_path.to_str().unwrap()).expect("new card export");
    let old_path = match args.first() {
        Some(p) => PathBuf::from(p),
        None => {
            // the newest archived export older than the current one
            let mut v: Vec<(Vec<u64>, PathBuf)> = std::fs::read_dir(data.join("cards")).map(|rd| rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "json"))
                .map(|p| (version_key(&p.file_stem().unwrap().to_string_lossy()), p))
                .filter(|(k, _)| *k < version_key(&new.version))
                .collect()).unwrap_or_default();
            v.sort();
            match v.pop() {
                Some((_, p)) => p,
                None => {
                    println!("No older export in {} to compare with (version {}).", data.join("cards").display(), new.version);
                    return;
                }
            }
        }
    };
    let old = CardDb::load(old_path.to_str().unwrap()).expect("old card export");
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let text = bgsim::patch::report(&old, &new, Some(&src));
    let out = args.get(2).map(PathBuf::from)
        .unwrap_or_else(|| data.join("patches").join(format!("{}_to_{}.md", old.version, new.version)));
    if let Some(d) = out.parent() { let _ = std::fs::create_dir_all(d); }
    std::fs::write(&out, &text).expect("write report");
    // the summary table and section headings on the terminal
    for l in text.lines().filter(|l| l.starts_with('#') || l.starts_with('|')) {
        println!("{l}");
    }
    println!("\nReport: {}", out.display());
}
