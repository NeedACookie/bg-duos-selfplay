//! Tier 4–6 combat effects added from the replay mismatches (2026-12-18): Leeroy, Blade
//! Collector, Defense Mechanism, Land Upheaver, Timewarped Goldrinn, and the Ancestral
//! Automaton count (Auto Assembler).
use bgsim::cards::kw;
use bgsim::combat::{mk, Combat, Side};
use bgsim::CardDb;
use std::sync::OnceLock;

fn db() -> &'static CardDb {
    static DB: OnceLock<CardDb> = OnceLock::new();
    DB.get_or_init(CardDb::load_default)
}

fn side(ids: &[&str], tier: u8, base: u32) -> Side {
    Side::new(ids.iter().enumerate().map(|(i, s)| mk(db(), s, base + i as u32)).collect(), tier)
}

/// Cut-rate Crewman (2/2 Taunt, no effect) as a plain target, with the given stats.
fn crewmen(stats: &[(i32, i32)], base: u32) -> Side {
    let mut s = side(&vec!["BG37_238"; stats.len()], 1, base);
    for (m, &(a, h)) in s.board.iter_mut().zip(stats) {
        m.atk = a;
        m.hp = h;
        m.max_hp = h;
        m.kw &= !kw::TAUNT;
    }
    s
}

#[test]
fn leeroy_destroys_the_minion_that_killed_it() {
    let mut c = Combat::new(db(), side(&["BG23_318"], 5, 1), crewmen(&[(5, 20), (1, 1)], 100), 1);
    assert!(c.forced_attack(0, 1, 100));
    assert!(c.sides[0].board.is_empty(), "Leeroy died");
    let left: Vec<u32> = c.sides[1].board.iter().map(|m| m.eid).collect();
    assert_eq!(left, vec![101], "its killer is destroyed, the other minion stays");
}

#[test]
fn blade_collector_also_hits_the_neighbours() {
    let mut a = side(&["BG26_817"], 4, 1);
    a.board[0].atk = 5;
    a.board[0].hp = 50;
    let mut c = Combat::new(db(), a, crewmen(&[(1, 3), (1, 3), (1, 3), (1, 3)], 100), 1);
    assert!(c.forced_attack(0, 1, 101));
    let left: Vec<u32> = c.sides[1].board.iter().map(|m| m.eid).collect();
    assert_eq!(left, vec![103], "the target and both neighbours die, the far one doesn't");
}

#[test]
fn defense_mechanism_shields_other_minions_when_attacked() {
    for (id, want) in [("BG37_182", 1), ("BG37_182_G", 2)] {
        let mut b = side(&[id], 5, 100);
        b.board.extend(crewmen(&[(1, 5), (1, 5), (1, 5)], 101).board);
        let mut c = Combat::new(db(), crewmen(&[(1, 30)], 1), b, 7);
        assert!(c.forced_attack(0, 1, 100));
        let shielded = c.sides[1].board.iter().filter(|m| m.has(kw::DIVINE_SHIELD)).count();
        assert_eq!(shielded, want, "{id}");
        assert!(!c.sides[1].board[0].has(kw::DIVINE_SHIELD), "never itself");
    }
}

#[test]
fn land_upheaver_buffs_elementals_on_death() {
    for (id, times) in [("BG37_014", 1), ("BG37_014_G", 2)] {
        let mut a = side(&[id, "BG31_815"], 6, 1); // + Dune Dweller (Elemental 3/3)
        a.board.extend(crewmen(&[(2, 2)], 3).board);
        a.board[0].sd = [10, 7, 0, 0];
        a.board[0].hp = 0;
        let mut c = Combat::new(db(), a, side(&[], 1, 100), 1);
        c.process_deaths(0);
        let b = &c.sides[0].board;
        assert_eq!((b[0].atk, b[0].hp), (3 + 10 * times, 3 + 7 * times), "{id}");
        assert_eq!((b[1].atk, b[1].hp), (2, 2), "not an Elemental");
    }
}

#[test]
fn timewarped_goldrinn_casts_the_blessing_twice() {
    for (id, casts) in [("BG34_Giant_362", 2), ("BG34_Giant_362_G", 4)] {
        let mut a = side(&[id, "BG26_800"], 5, 1); // + Manasaber (Beast 4/1)
        a.board[0].sd = [6, 6, 0, 0];
        a.board[0].hp = 0;
        let mut c = Combat::new(db(), a, side(&[], 1, 100), 1);
        c.process_deaths(0);
        let m = &c.sides[0].board[0];
        assert_eq!((m.atk, m.hp), (4 + 6 * casts, 1 + 6 * casts), "{id}");
        assert_eq!(c.sides[0].bonus.beast_atk, 6 * casts, "later Beasts get it too");
    }
}

#[test]
fn automatons_grow_with_every_automaton_summoned() {
    // one Automaton summoned before this combat (logged count 1); Auto Assembler dies
    let mut a = side(&["BG32_172", "BG_TTN_401"], 3, 1);
    a.board[1].atk = 7;
    a.board[1].hp = 6;
    a.board[1].max_hp = 6;
    a.bonus.automatons = 1;
    a.board[0].hp = 0;
    let mut c = Combat::new(db(), a, side(&[], 1, 100), 1);
    c.process_deaths(0);
    let b: Vec<(String, i32, i32)> = c.sides[0].board.iter()
        .map(|m| (db().def(m.card).id.clone(), m.atk, m.hp)).collect();
    // log 2026-12-17_17-16-41: a normal Automaton, 3/4 + 4/2 per earlier summon
    assert_eq!(b, vec![("BG_TTN_401".into(), 7, 6), ("BG_TTN_401".into(), 11, 8)]);
    assert_eq!(c.sides[0].bonus.automatons, 2);
}
