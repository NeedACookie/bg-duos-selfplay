//! How many shop-pool minions have combat (Fx) and shop (Sfx) effects implemented, per
//! tier and per tribe; how many pool spells are modelled; `missing=Undead` lists a tribe's
//! unmodelled minions.
//!     cargo run --release --example coverage -- [missing=<Tribe>|Any|Heroes|Timewarp]
use bgsim::cards::CardType;
use bgsim::cards::keyword_only;
use bgsim::CardDb;
fn main() {
    let db = CardDb::load_default();
    let mut by_tier = [(0, 0, 0, 0); 8];
    for d in &db.defs {
        if d.ctype != CardType::Minion || d.base.is_some() || !d.pool {
            continue;
        }
        let t = d.tier.min(7) as usize;
        let has_text = !keyword_only(&d.text);
        let fx = !matches!(d.fx, bgsim::effects::Fx::None);
        let sfx = d.sfx != bgsim::shopfx::Sfx::None;
        let e = &mut by_tier[t];
        e.0 += 1;
        e.1 += has_text as u32;
        e.2 += (has_text && (fx || sfx)) as u32;
        e.3 += (!has_text || fx || sfx) as u32;
    }
    println!("tier | pool minions | with text | text implemented | covered (vanilla or implemented)");
    let mut tot = (0, 0, 0, 0);
    for (t, e) in by_tier.iter().enumerate().skip(1) {
        println!("{t} | {} | {} | {} | {}", e.0, e.1, e.2, e.3);
        tot = (tot.0 + e.0, tot.1 + e.1, tot.2 + e.2, tot.3 + e.3);
    }
    println!("all | {} | {} | {} | {}", tot.0, tot.1, tot.2, tot.3);

    let missing = std::env::args().skip(1).find_map(|a| a.strip_prefix("missing=").map(str::to_string));
    let names = ["Beast", "Demon", "Dragon", "Elemental", "Mech", "Murloc", "Naga", "Pirate", "Quilboar", "Undead", "Aberration"];
    println!("\ntribe | pool minions (incl. All) | covered");
    for (b, name) in names.iter().enumerate() {
        let r = 1u16 << b;
        let (mut n, mut c) = (0, 0);
        for d in db.defs.iter().filter(|d| d.ctype == CardType::Minion && d.base.is_none() && d.pool && d.races & r != 0) {
            n += 1;
            let ok = keyword_only(&d.text) || !matches!(d.fx, bgsim::effects::Fx::None) || d.sfx != bgsim::shopfx::Sfx::None;
            c += ok as u32;
            if !ok && missing.as_deref() == Some(*name) {
                println!("  missing: T{} {} {}", d.tier, d.id, d.name);
            }
        }
        println!("{name} | {n} | {c}");
    }
    if missing.as_deref() == Some("Any") {
        for d in db.defs.iter().filter(|d| d.ctype == CardType::Minion && d.base.is_none() && d.pool) {
            if !(keyword_only(&d.text) || !matches!(d.fx, bgsim::effects::Fx::None) || d.sfx != bgsim::shopfx::Sfx::None) {
                println!("  missing (any tribe): T{} {} {} | {}", d.tier, d.id, d.name, d.text.replace('\n', " "));
            }
        }
    }
    let drafted: Vec<_> = (0..db.defs.len() as u16).filter(|&c| db.def(c).ctype == CardType::Hero && db.def(c).drafted).collect();
    let done = bgsim::heroes::implemented(&db);
    println!("\nHeroes: {}/{} draftable heroes implemented", done.len(), drafted.len());
    if missing.as_deref() == Some("Heroes") {
        for &h in drafted.iter().filter(|h| !done.contains(h)) {
            let p = db.def(h).hero_power.map(|p| db.def(p).text.replace('\n', " ")).unwrap_or_default();
            println!("  not implemented: {} | {}", db.def(h).name, p);
        }
    }
    let spells: Vec<_> = db.defs.iter().filter(|d| d.spell_pool && d.ctype == CardType::Spell).collect();
    let done = spells.iter().filter(|d| d.spell != bgsim::spells::Sp::Unmodelled).count();
    println!("\nTavern spells: {done}/{} modelled", spells.len());
    for d in spells.iter().filter(|d| d.spell == bgsim::spells::Sp::Unmodelled) {
        println!("  not modelled: T{} {} {}", d.tier, d.id, d.name);
    }
    // Timewarped Tavern cards (current pool)
    println!("\nTimewarp | minions modelled | spells modelled");
    for (set, name) in [(1u8, "Minor"), (2, "Major")] {
        let cards: Vec<_> = db.defs.iter().filter(|d| d.tw == set && d.base.is_none()).collect();
        let k = |sp: bool| cards.iter().filter(|d| (d.ctype == CardType::Spell) == sp).count();
        let m = |sp: bool| cards.iter().filter(|d| (d.ctype == CardType::Spell) == sp && bgsim::timewarp::modelled(&db, d)).count();
        println!("{name} | {}/{} | {}/{}", m(false), k(false), m(true), k(true));
        if missing.as_deref() == Some("Timewarp") {
            for d in cards.iter().filter(|d| !bgsim::timewarp::modelled(&db, d)) {
                println!("  missing: {} {} {} | {}", d.cost, d.id, d.name, d.text.replace('\n', " "));
            }
        }
    }
}
