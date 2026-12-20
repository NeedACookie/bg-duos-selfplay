//! Replay logged combats (sim/data/combats/*.json) through the engine with the logged
//! attacker/defender choices, and compare both boards after every attack.
//!
//!     cargo run --release --bin validate [-- --verbose]
//!
//! After each comparison the engine is re-synced to the logged state, so one wrong card
//! effect doesn't cascade. The report ranks the cards most involved in mismatches.

use bgsim::cards::CardDb;
use bgsim::combat::{Combat, Side};
use bgsim::effects::Fx;
use bgsim::logdata::*;
use std::collections::BTreeMap;

fn name_of(db: &CardDb, id: &str) -> String {
    match db.idx.get(id) {
        Some(&c) => format!("{} [{}]", db.def(c).name, id),
        None => id.to_string(),
    }
}

fn main() {
    let verbose = std::env::args().any(|a| a == "--verbose");
    let db = CardDb::load_default();
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../data/combats");
    let mut files: Vec<_> = std::fs::read_dir(dir).expect("run sim/tools/extract_combats.py").flatten().map(|e| e.path()).collect();
    files.sort();

    let (mut steps, mut ok, mut skipped, mut order_ok, mut order_n) = (0u32, 0u32, 0u32, 0u32, 0u32);
    let (mut first_ok, mut first_n) = (0u32, 0u32);
    let (mut soc_ok, mut soc_n, mut soc_first_ok, mut soc_first_n) = (0u32, 0u32, 0u32, 0u32);
    let mut soc_strict = 0u32;
    let (mut dmg_ok, mut dmg_n) = (0u32, 0u32);
    let mut suspects: BTreeMap<String, u32> = BTreeMap::new();
    let mut examples: Vec<String> = Vec::new();
    let mut diffs: BTreeMap<String, u32> = BTreeMap::new();

    for f in files {
        let stages: Vec<Stage> = serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
        // attacks earlier in the same round (Duos: a surviving warband keeps its pointer)
        let mut round_hist: Vec<&Attack> = Vec::new();
        let mut hist_round = (String::new(), 0u32);
        let mut last_stage: Vec<&Attack> = Vec::new();
        // damage check: the round's last stage, closing attack = the winner's survivors
        for (i, st) in stages.iter().enumerate() {
            let last_of_round = stages.get(i + 1).is_none_or(|n| n.round != st.round);
            if !last_of_round || st.result.as_deref() != Some("loss") { continue; }
            let (Some(taken), Some(last)) = (st.damage_taken, st.attacks.last()) else { continue };
            let s = if last.side == "a" { 0 } else { 1 };
            let tier = st.tiers.get(&last.side).copied().flatten().unwrap_or(1);
            let own = if s == 0 { &last.pre.a } else { &last.pre.b };
            let Some(side) = side_from(&db, own, tier) else { continue };
            let empty = Side::new(Vec::new(), 1);
            let (a, b) = if s == 0 { (side, empty) } else { (empty, side) };
            let mut c = Combat::new(&db, a, b, 0);
            c.damage_cap = st.cap.filter(|c| c.enabled != 0 && c.value > 0).map(|c| c.value);
            let pred = c.damage_from(s);
            dmg_n += 1;
            if pred == taken { dmg_ok += 1 } else {
                eprintln!("damage: {} r{} predicted {pred}, logged {taken}", st.game, st.round);
            }
        }
        for st in &stages {
            if hist_round != (st.game.clone(), st.round) {
                round_hist.clear();
                last_stage.clear();
                hist_round = (st.game.clone(), st.round);
            }
            round_hist.append(&mut last_stage);
            // only minion attacks (hero attacks mark the end of a stage)
            let atks: Vec<&Attack> = st.attacks.iter().filter(|a| {
                let own = if a.side == "a" { &a.pre.a } else { &a.pre.b };
                own.iter().any(|m| m.id == a.att)
            }).collect();
            if atks.is_empty() {
                continue;
            }
            let ta = st.tiers.get("a").copied().flatten().unwrap_or(1);
            let tb = st.tiers.get("b").copied().flatten().unwrap_or(1);
            // first attacker rule: more minions attacks first
            let p0 = &atks[0].pre;
            if p0.a.len() != p0.b.len() {
                first_n += 1;
                let exp = if p0.a.len() > p0.b.len() { "a" } else { "b" };
                if atks[0].side == exp { first_ok += 1 } else if verbose {
                    eprintln!("first attacker: {} r{} s{} expected {exp} got {} ({} v {})", st.game, st.round, st.stage, atks[0].side, p0.a.len(), p0.b.len());
                }
            }
            // Start of Combat: from the snapshot before the first SoC trigger, run the engine's
            // phase and compare with the boards at the first attack
            if let Some(soc) = &st.soc {
                if let (Some(pre), false) = (&soc.pre, soc.triggers.is_empty()) {
                    if let (Some(mut sa), Some(mut sb)) = (side_from(&db, &pre.a, ta), side_from(&db, &pre.b, tb)) {
                        if let Some(pe) = &soc.penc { sa.bonus = bonus_from(&pe.a); sb.bonus = bonus_from(&pe.b); }
                        if let Some(sp) = &soc.spell {
                            (sa.bonus.spell_atk, sa.bonus.spell_hp) = (sp.a[0], sp.a[1]);
                            (sb.bonus.spell_atk, sb.bonus.spell_hp) = (sp.b[0], sp.b[1]);
                        }
                        if let Some(h) = &soc.hp {
                            sa.hero_power = hero_power_from(&db, &h.a);
                            sb.hero_power = hero_power_from(&db, &h.b);
                        }
                        if let Some(v) = &soc.sec { apply_secrets(&db, &mut sa, &v.a); apply_secrets(&db, &mut sb, &v.b); }
                        if let Some(h) = &soc.hand {
                            sa.hand = side_from(&db, &h.a, ta).map(|s| s.board).unwrap_or_default();
                            sb.hand = side_from(&db, &h.b, tb).map(|s| s.board).unwrap_or_default();
                        }
                        // Start of Combat Tavern spells cast this turn (Upper Hand, Brood of
                        // Nozdormu, Sharing is Caring) appear as triggers in the log
                        for t in &soc.triggers {
                            use bgsim::spells::Sp;
                            let Some(c) = db.try_id(&t.card) else { continue };
                            if matches!(db.def(c).spell, Sp::UpperHand | Sp::BroodOfNozdormu | Sp::SharingIsCaring) {
                                if t.side == "a" { sa.soc_spells.push(c) } else { sb.soc_spells.push(c) }
                            }
                        }
                        // first-attacker rule on the boards *before* Start of Combat
                        if pre.a.len() != pre.b.len() {
                            soc_first_n += 1;
                            let exp = if pre.a.len() > pre.b.len() { "a" } else { "b" };
                            if atks[0].side == exp { soc_first_ok += 1 }
                        }
                        let first = if atks[0].side == "a" { 0 } else { 1 };
                        let (la, lb) = (view_log(&atks[0].pre.a), view_log(&atks[0].pre.b));
                        // random effects (targets, Bonus Keywords): the stage matches if some
                        // seed reproduces the log; seed 7 alone gives the strict count
                        let run = |seed: u64| {
                            let mut c = Combat::new(&db, sa.clone(), sb.clone(), seed);
                            c.start_of_combat(first);
                            c.process_deaths(first);
                            (view_engine(&db, &c.sides[0]), view_engine(&db, &c.sides[1]))
                        };
                        let (ea, eb) = run(7);
                        let strict = ea == la && eb == lb;
                        let any = strict || (0..64u64).any(|k| { let (x, y) = run(k); x == la && y == lb });
                        soc_n += 1;
                        if strict { soc_strict += 1 }
                        let trig: Vec<String> = soc.triggers.iter().map(|t| format!("{}:{}", t.card, t.side)).collect();
                        if any { soc_ok += 1 } else if verbose || std::env::var("SOC").is_ok() {
                            eprintln!("SOC {} r{} s{} {:?}\n   engine a {:?}\n   log    a {:?}\n   engine b {:?}\n   log    b {:?}",
                                st.game, st.round, st.stage, trig, ea, la, eb, lb);
                        }
                    }
                }
            }
            last_stage = atks.clone();
            let mut prev_att: Option<u32> = None;
            for (k, a) in atks.iter().enumerate() {
                let (Some(sa), Some(sb)) = (side_from(&db, &a.pre.a, ta), side_from(&db, &a.pre.b, tb)) else {
                    skipped += 1;
                    continue;
                };
                let s = if a.side == "a" { 0 } else { 1 };
                let (mut sa, mut sb) = (sa, sb);
                sa.bonus = bonus_from(&a.penc.a);
                sb.bonus = bonus_from(&a.penc.b);
                // waiting copies: the slot isn't logged, so take the one it later appears in
                if let Some(w) = &a.wait {
                    for (side, list) in [(&mut sa, &w.a), (&mut sb, &w.b)] {
                        for lm in list {
                            let Some(m) = to_minion(&db, lm) else { continue };
                            let slot = atks[k + 1..].iter().find_map(|x| {
                                let b = if std::ptr::eq(list, &w.a) { &x.pre.a } else { &x.pre.b };
                                b.iter().position(|y| y.id == lm.id)
                            }).unwrap_or(usize::MAX);
                            side.waiting.push((m, slot, 0));
                        }
                    }
                }
                sa.hero_power = hero_power_from(&db, &a.hp.a);
                sb.hero_power = hero_power_from(&db, &a.hp.b);
                if let Some(v) = &a.sec { apply_secrets(&db, &mut sa, &v.a); apply_secrets(&db, &mut sb, &v.b); }
                let mut c = Combat::new(&db, sa, sb, k as u64);
                // attack-order check: engine's next attacker for this side (skip windfury follow-ups)
                let imm = is_immediate(a, if k > 0 { Some(atks[k - 1]) } else { round_hist.last().copied() });
                if prev_att != Some(a.att) && !imm {
                    // set the pointer: the minion after the previous attacker of this side
                    order_n += 1;
                    // previous regular attacker of this side, this stage or (same warband) earlier
                    let ids: Vec<u32> = (if s == 0 { &a.pre.a } else { &a.pre.b }).iter().map(|m| m.id).collect();
                    let hist: Vec<&Attack> = round_hist.iter().copied().chain(atks[..k].iter().copied()).collect();
                    let prev_same_side = (0..hist.len()).rev()
                        .filter(|&j| hist[j].side == a.side && !is_immediate(hist[j], j.checked_sub(1).map(|i| hist[i])))
                        .map(|j| hist[j])
                        .find(|x| {
                            let b = if s == 0 { &x.pre.a } else { &x.pre.b };
                            b.iter().any(|m| ids.contains(&m.id))
                        })
                        .map(|x| x.att);
                    if let Some(pa) = prev_same_side {
                        let b = &c.sides[s].board;
                        // pointer = index of first minion right of previous attacker (or where it was)
                        let prev_pos = a.pre_pos(s, pa, &hist);
                        c.sides[s].next = prev_pos.min(b.len());
                    }
                    let pred = c.predicted_attacker(s);
                    if pred == Some(a.att) { order_ok += 1 } else if std::env::var("ORDER").is_ok() {
                        let cur = if s == 0 { &a.pre.a } else { &a.pre.b };
                        let prevb = atks[..k].iter().rev().find(|x| x.side == a.side)
                            .map(|x| (x.att, if s == 0 { &x.pre.a } else { &x.pre.b }));
                        eprintln!("ORDER {} r{} s{} #{k} side {} got {} predicted {:?} next={}\n   now  {:?}\n   prev {:?}",
                            st.game, st.round, st.stage, a.side, a.att, pred, c.sides[s].next,
                            cur.iter().map(|m| (m.id, m.card.as_str(), m.atk)).collect::<Vec<_>>(),
                            prevb.map(|(pa, b)| (pa, b.iter().map(|m| m.id).collect::<Vec<_>>())));
                    }
                }
                if !imm { prev_att = Some(a.att); }
                if !c.forced_attack(s, a.att, a.def) {
                    skipped += 1;
                    continue;
                }
                // expected state: next minion attack's pre, or (after the last one) the pre of the
                // closing hero attack. `st.end` is taken after boards were restored, so unusable.
                let hero_end = st.attacks.iter().skip_while(|x| x.att != a.att || !std::ptr::eq(*x, *a)).skip(1)
                    .find(|x| { let own = if x.side == "a" { &x.pre.a } else { &x.pre.b }; !own.iter().any(|m| m.id == x.att) })
                    .map(|x| &x.pre);
                let next: Option<&Boards> = match atks.get(k + 1) {
                    Some(x) => Some(&x.pre),
                    None => hero_end,
                };
                let Some(next) = next else { continue };
                steps += 1;
                let (ea, eb) = (view_engine(&db, &c.sides[0]), view_engine(&db, &c.sides[1]));
                let (la, lb) = (view_log(&next.a), view_log(&next.b));
                if ea == la && eb == lb {
                    ok += 1;
                } else {
                    // suspects: attacker, defender, minions that died this step, and cards whose
                    // log state differs from the engine's (their triggers likely fired)
                    let next_ids: std::collections::HashSet<u32> = next.a.iter().chain(next.b.iter()).map(|m| m.id).collect();
                    let mut involved: Vec<&String> = Vec::new();
                    for m in a.pre.a.iter().chain(a.pre.b.iter()) {
                        if m.id == a.att || m.id == a.def || !next_ids.contains(&m.id) {
                            involved.push(&m.card);
                        }
                    }
                    let eng: Vec<(String, i32, i32, bool)> = ea.iter().chain(eb.iter()).cloned().collect();
                    for m in next.a.iter().chain(next.b.iter()) {
                        let t = (m.card.clone(), m.atk, m.hp, m.kw.iter().any(|k| k == "DIVINE_SHIELD"));
                        if !eng.contains(&t) { involved.push(&m.card); }
                    }
                    let mut seen = std::collections::HashSet::new();
                    for cid in involved {
                        if let Some(&id) = db.idx.get(cid) {
                            let d = db.def(id);
                            let base = d.base.map(|b| db.def(b).name.clone()).unwrap_or(d.name.clone());
                            if d.fx == Fx::None && seen.insert(base.clone()) {
                                *suspects.entry(format!("{base}  [{}]", d.base.map(|b| db.def(b).id.clone()).unwrap_or(d.id.clone()))).or_default() += 1;
                            }
                        }
                    }
                    // difference signature: card ids only in the log (+), only in the engine (-),
                    // or present in both with different stats (~)
                    for (e, l) in [(&ea, &la), (&eb, &lb)] {
                        let ec: Vec<&String> = e.iter().map(|x| &x.0).collect();
                        let lc: Vec<&String> = l.iter().map(|x| &x.0).collect();
                        let mut rest = ec.clone();
                        for c in &lc {
                            if let Some(i) = rest.iter().position(|x| x == c) { rest.remove(i); } else {
                                *diffs.entry(format!("+{}", name_of(&db, c))).or_default() += 1;
                            }
                        }
                        for c in rest { *diffs.entry(format!("-{}", name_of(&db, c))).or_default() += 1; }
                        if ec == lc {
                            for (x, y) in e.iter().zip(l.iter()) {
                                if x != y { *diffs.entry(format!("~{}", name_of(&db, &x.0))).or_default() += 1; }
                            }
                        } else if ec.len() == lc.len() {
                            *diffs.entry("order/position".to_string()).or_default() += 1;
                        }
                    }
                    if examples.len() < 12 || verbose {
                        examples.push(format!(
                            "{} r{} s{} #{}: {} {}→{}\n   engine a {:?}\n   log    a {:?}\n   engine b {:?}\n   log    b {:?}",
                            st.game, st.round, st.stage, k, a.side, a.att, a.def, ea, la, eb, lb));
                    }
                }
            }
        }
    }
    println!("first attacker rule: {first_ok}/{first_n} (boards at first attack), {soc_first_ok}/{soc_first_n} (boards before Start of Combat)");
    println!("start of combat: {soc_ok}/{soc_n} stages match after the engine's SoC phase (some seed of 64; seed 7 alone: {soc_strict})");
    println!("attack order (pointer): {order_ok}/{order_n}");
    println!("damage taken on losses (tier + minion tiers, cap): {dmg_ok}/{dmg_n}");
    println!("steps matching exactly: {ok}/{steps}  ({:.1}%), skipped {skipped}", 100.0 * ok as f64 / steps.max(1) as f64);
    let mut dv: Vec<_> = diffs.into_iter().collect();
    dv.sort_by(|a, b| b.1.cmp(&a.1));
    println!("\ndifferences (+ only in log, - only in engine, ~ stats differ):");
    for (k, v) in dv.iter().take(30) {
        println!("  {v:4}  {k}");
    }
    let mut sv: Vec<_> = suspects.into_iter().collect();
    sv.sort_by(|a, b| b.1.cmp(&a.1));
    println!("\ncards most often present in mismatching steps (effect not implemented):");
    for (n, c) in sv.iter().take(30) {
        println!("  {c:4}  {n}");
    }
    println!("\nexamples:");
    for e in examples.iter().take(if verbose { 1000 } else { 8 }) {
        println!("{e}");
    }
}

trait PrePos {
    fn pre_pos(&self, s: usize, prev: u32, earlier: &[&Attack]) -> usize;
}

impl PrePos for Attack {
    /// Where the attack pointer should be: just right of the previous attacker of this
    /// side, located in the current pre board (if it died, at the slot where it was).
    fn pre_pos(&self, s: usize, prev: u32, earlier: &[&Attack]) -> usize {
        let cur = if s == 0 { &self.pre.a } else { &self.pre.b };
        if let Some(i) = cur.iter().position(|m| m.id == prev) {
            return i + 1;
        }
        // died: just right of the last surviving minion that was left of it (so tokens
        // summoned in its slot attack next; nothing left of it → slot 0)
        let before = earlier.iter().rev().find(|x| x.att == prev).map(|x| if s == 0 { &x.pre.a } else { &x.pre.b });
        if let Some(b) = before {
            if let Some(p) = b.iter().position(|m| m.id == prev) {
                for m in b[..p].iter().rev() {
                    if let Some(i) = cur.iter().position(|x| x.id == m.id) {
                        return i + 1;
                    }
                }
            }
        }
        0
    }
}

/// Attacks by minions that "attack immediately" (outside the normal rotation): the
/// attacker was summoned during the previous attack (not on its board yet).
fn is_immediate(a: &Attack, prev: Option<&Attack>) -> bool {
    let Some(p) = prev else { return false };
    let before = if a.side == "a" { &p.pre.a } else { &p.pre.b };
    let now = if a.side == "a" { &a.pre.a } else { &a.pre.b };
    let same_warband = now.iter().any(|m| m.id != a.att && before.iter().any(|x| x.id == m.id));
    same_warband && !before.iter().any(|m| m.id == a.att)
}
