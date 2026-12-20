//! Patch report: what changed between two card exports, and what the engine needs to do
//! about it. Run by `bin/patch` after `tools/export_cards.py` (which keeps every export in
//! `data/cards/<client version>.json`).
//!
//! What follows a patch on its own (from the client export): stats, tiers, costs, tribes,
//! keywords, pool flags (minions, Tavern spells, Timewarped cards, Trinkets, draftable
//! heroes) and the numbers in card text (`{0}`, `{1}`, … read through `CardDef::num`).
//! What doesn't: effect code, which is matched by card id. So the report flags:
//! - cards new to the lobby without code: a minion then plays as its stats and keywords; a
//!   spell, Timewarped card, Trinket or hero isn't offered;
//! - cards with code whose text template changed: the code may now be wrong;
//! - card ids written in the engine's source that the new export doesn't have.

use crate::cards::{keyword_only, CardDb, CardDef, CardId, CardType};
use std::collections::BTreeSet;
use std::fmt::Write;

/// Which part of a lobby a card belongs to (None: not offered in a lobby). Golden copies
/// count as their base card.
pub fn kind(d: &CardDef) -> Option<&'static str> {
    if d.base.is_some() {
        return None;
    }
    if d.tw != 0 {
        return Some("Timewarped");
    }
    if d.trinket != 0 {
        return Some("Trinket");
    }
    match d.ctype {
        CardType::Minion if d.pool => Some("Minion"),
        CardType::Spell if d.spell_pool => Some("Tavern spell"),
        CardType::Hero if d.drafted => Some("Hero"),
        _ => None,
    }
}

/// Whether the engine fully models a lobby card.
pub fn modelled(db: &CardDb, c: CardId, heroes: &[CardId]) -> bool {
    let d = db.def(c);
    match kind(d) {
        Some("Timewarped") => crate::timewarp::modelled(db, d),
        Some("Trinket") => crate::trinkets::trinket_of(&d.id).is_some(),
        Some("Minion") => has_code(d) || keyword_only(&d.text),
        Some("Tavern spell") => d.spell != crate::spells::Sp::Unmodelled,
        Some("Hero") => heroes.contains(&c),
        _ => false,
    }
}

/// Whether the engine has effect code for a card (keywords alone don't count).
fn has_code(d: &CardDef) -> bool {
    !matches!(d.fx, crate::effects::Fx::None) || d.sfx != crate::shopfx::Sfx::None
        || d.spell != crate::spells::Sp::Unmodelled || d.hp_fx != crate::heroes::Hp::None
        || crate::trinkets::trinket_of(&d.id).is_some()
}

/// The rule text of a card: its text, plus its hero power's for a hero.
fn rule(db: &CardDb, d: &CardDef) -> String {
    let mut t = d.text.clone();
    if let Some(p) = d.hero_power {
        t.push_str(" | ");
        t.push_str(&db.def(p).text);
    }
    t
}

fn tribes(d: &CardDef) -> String {
    let names = ["Beast", "Demon", "Dragon", "Elemental", "Mech", "Murloc", "Naga", "Pirate", "Quilboar", "Undead", "Aberration"];
    if d.races == 0 { return "-".into(); }
    names.iter().enumerate().filter(|(b, _)| d.races & (1 << b) != 0).map(|(_, n)| *n).collect::<Vec<_>>().join("/")
}

fn line(d: &CardDef) -> String {
    match d.ctype {
        CardType::Minion => format!("T{} {}/{} {} `{}` {}", d.tier, d.atk, d.hp, tribes(d), d.id, d.name),
        _ => format!("`{}` {} (cost {})", d.id, d.name, d.cost),
    }
}

fn flat(t: &str) -> String { t.replace('\n', " ") }

/// The report (Markdown). `src`: the engine's source folder, to check the card ids in the
/// code against the new export (None: skip that check).
pub fn report(old: &CardDb, new: &CardDb, src: Option<&std::path::Path>) -> String {
    let (oh, nh) = (crate::heroes::implemented(old), crate::heroes::implemented(new));
    let lobby = |db: &CardDb| -> BTreeSet<String> {
        db.defs.iter().filter(|d| kind(d).is_some()).map(|d| d.id.clone()).collect()
    };
    let (ol, nl) = (lobby(old), lobby(new));
    let mut out = String::new();
    let _ = writeln!(out, "# Patch report: {} → {}\n", old.version, new.version);

    let _ = writeln!(out, "| part of the lobby | before | after | modelled after |\n|---|---:|---:|---:|");
    for k in ["Minion", "Tavern spell", "Hero", "Timewarped", "Trinket"] {
        let n = |db: &CardDb, l: &BTreeSet<String>| l.iter().filter(|i| kind(db.def(db.id(i))) == Some(k)).count();
        let m = nl.iter().filter(|i| { let c = new.id(i); kind(new.def(c)) == Some(k) && modelled(new, c, &nh) }).count();
        let _ = writeln!(out, "| {k} | {} | {} | {m} |", n(old, &ol), n(new, &nl));
    }

    // new to the lobby
    let _ = writeln!(out, "\n## New in the lobby\n");
    let mut any = false;
    for id in nl.difference(&ol) {
        let c = new.id(id);
        let d = new.def(c);
        let k = kind(d).unwrap_or("?");
        let status = if modelled(new, c, &nh) {
            if has_code(d) { "modelled (code existed)" } else { "modelled (keywords only)" }
        } else if k == "Minion" {
            "**needs code**: plays as its stats and keywords until then"
        } else {
            "**needs code**: not offered until then"
        };
        let _ = writeln!(out, "- {k}: {}: {status}  \n  {}", line(d), flat(&rule(new, d)));
        any = true;
    }
    if !any { let _ = writeln!(out, "None."); }

    // removed from the lobby
    let _ = writeln!(out, "\n## Gone from the lobby\n");
    any = false;
    for id in ol.difference(&nl) {
        let d = old.def(old.id(id));
        let note = if new.try_id(id).is_none() { " (no longer in the export)" } else { "" };
        let _ = writeln!(out, "- {}: {}{note}", kind(d).unwrap_or("?"), line(d));
        any = true;
    }
    if !any { let _ = writeln!(out, "None."); }

    // changed cards that stay in the lobby
    let mut review = Vec::new();
    let mut auto = Vec::new();
    for id in nl.intersection(&ol) {
        let (a, b) = (old.def(old.id(id)), new.def(new.id(id)));
        let (ra, rb) = (rule(old, a), rule(new, b));
        let mut what = Vec::new();
        if (a.tier, a.atk, a.hp, a.cost) != (b.tier, b.atk, b.hp, b.cost) {
            what.push(format!("T{} {}/{} cost {} → T{} {}/{} cost {}", a.tier, a.atk, a.hp, a.cost, b.tier, b.atk, b.hp, b.cost));
        }
        if a.races != b.races { what.push(format!("tribes {} → {}", tribes(a), tribes(b))); }
        if a.kw != b.kw { what.push("keywords changed".into()); }
        if a.nums != b.nums { what.push(format!("numbers {:?} → {:?}", a.nums, b.nums)); }
        let hero_power_nums = |db: &CardDb, d: &CardDef| d.hero_power.map(|p| db.def(p).nums.clone());
        if hero_power_nums(old, a) != hero_power_nums(new, b) { what.push("hero power numbers changed".into()); }
        if ra != rb {
            let coded = has_code(b) || (kind(b) == Some("Hero") && nh.contains(&new.id(id)));
            let note = if coded {
                "**review the code**: its text changed"
            } else if b.ctype == CardType::Minion && keyword_only(&ra) && !keyword_only(&rb) {
                "**needs code**: it used to be keywords only"
            } else {
                "text changed (no code yet)"
            };
            review.push(format!("- {}: {note}{}  \n  before: {}  \n  after: {}", line(b),
                if what.is_empty() { String::new() } else { format!(" ({})", what.join("; ")) }, flat(&ra), flat(&rb)));
        } else if !what.is_empty() {
            auto.push(format!("- {}: {}", line(b), what.join("; ")));
        }
    }
    let _ = writeln!(out, "\n## Text changed ({})\n", review.len());
    if review.is_empty() { let _ = writeln!(out, "None."); }
    for r in &review { let _ = writeln!(out, "{r}"); }
    let _ = writeln!(out, "\n## Changed numbers only ({}): taken from the export, no code change needed\n", auto.len());
    if auto.is_empty() { let _ = writeln!(out, "None."); }
    for r in &auto { let _ = writeln!(out, "{r}"); }

    if let Some(src) = src {
        let missing = missing_ids(new, src);
        let _ = writeln!(out, "\n## Card ids in the engine's code that the export lacks ({})\n", missing.len());
        if missing.is_empty() { let _ = writeln!(out, "None."); }
        for (f, id) in &missing { let _ = writeln!(out, "- `{id}` in {f}"); }
    }
    let _ = writeln!(out, "\n## Heroes\n\nDraftable heroes modelled: {} before, {} after.", oh.len(), nh.len());
    out
}

/// Card ids written as string literals in the engine's source (`"BG…"`, `"TB_…"`, …) that
/// `db` doesn't have, as (file, id). A literal that is a prefix of some card id counts as
/// present (code that matches families with `starts_with`).
pub fn missing_ids(db: &CardDb, src: &std::path::Path) -> Vec<(String, String)> {
    let mut files = Vec::new();
    let mut stack = vec![src.to_path_buf()];
    while let Some(p) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&p) else { continue };
        for e in rd.flatten() {
            let q = e.path();
            if q.is_dir() { stack.push(q) } else if q.extension().is_some_and(|x| x == "rs") { files.push(q) }
        }
    }
    files.sort();
    let mut ids: Vec<&str> = db.idx.keys().map(|s| s.as_str()).collect();
    ids.sort();
    let known = |lit: &str| {
        let i = ids.partition_point(|x| *x < lit);
        i < ids.len() && ids[i].starts_with(lit)
    };
    let mut out = Vec::new();
    for f in files {
        let Ok(text) = std::fs::read_to_string(&f) else { continue };
        let name = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let mut seen = BTreeSet::new();
        for lit in text.split('"').skip(1).step_by(2) {
            let looks = ["BG", "TB_", "BGS_", "BGDUO_"].iter().any(|p| lit.starts_with(p))
                && lit.len() > 4 && lit.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
            if looks && !known(lit) && seen.insert(lit.to_string()) {
                out.push((name.clone(), lit.to_string()));
            }
        }
    }
    out
}
