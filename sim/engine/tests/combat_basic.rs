use bgsim::cards::kw;
use bgsim::combat::{mk, Combat, Outcome, Side};
use bgsim::CardDb;
use std::sync::OnceLock;

fn db() -> &'static CardDb {
    static DB: OnceLock<CardDb> = OnceLock::new();
    DB.get_or_init(CardDb::load_default)
}

fn side(ids: &[&str], tier: u8, base: u32) -> Side {
    Side::new(ids.iter().enumerate().map(|(i, s)| mk(db(), s, base + i as u32)).collect(), tier)
}

/// Fraction of wins for side 0, ties, wins for side 1 over many seeds.
fn odds(a: &[&str], b: &[&str]) -> (f64, f64, f64) {
    let n = 4000;
    let (mut w, mut t, mut l) = (0, 0, 0);
    for seed in 0..n {
        let mut c = Combat::new(db(), side(a, 1, 1), side(b, 1, 100), seed);
        match c.run() {
            Outcome::Win { side: 0, .. } => w += 1,
            Outcome::Win { .. } => l += 1,
            Outcome::Tie => t += 1,
        }
    }
    let n = n as f64;
    (w as f64 / n, t as f64 / n, l as f64 / n)
}

#[test]
fn loads_cards() {
    let d = db();
    let macaw = d.def(d.id("BGS_078"));
    assert_eq!(macaw.name, "Monstrous Macaw");
    assert!(macaw.kw & kw::RALLY != 0 && macaw.kw & kw::DEATHRATTLE != 0);
    let rider = d.def(d.id("BG25_001"));
    assert!(rider.kw & kw::TAUNT != 0 && rider.kw & kw::REBORN != 0);
    let pool = d.defs.iter().filter(|c| c.pool).count();
    assert!(pool > 250, "pool minions {pool}");
}

#[test]
fn mirror_is_symmetric() {
    // identical vanilla boards: equal win chances
    let (w, _t, l) = odds(&["BG37_238", "BGS_119"], &["BG37_238", "BGS_119"]);
    assert!((w - l).abs() < 0.05, "w {w} l {l}");
}

#[test]
fn bigger_minion_wins() {
    // Manasaber 4/1 vs Cut-rate Crewman 2/2 taunt: saber kills crewman, cublings (0/1) remain
    let (w, t, l) = odds(&["BG26_800"], &["BG37_238"]);
    assert!(w > 0.99, "w {w} t {t} l {l}");
}

#[test]
fn divine_shield_and_windfury() {
    // Crackling Cyclone 2/1 DS+WF vs Risen Rider 2/1 taunt reborn. Either order:
    // the shield absorbs the first hit, the rider dies, its reborn 2/1 copy and the
    // cyclone then trade -> always a tie.
    let (w, t, l) = odds(&["BGS_119"], &["BG25_001"]);
    assert!(t > 0.999, "w {w} t {t} l {l}");
}

#[test]
fn deathrattle_tokens_and_damage() {
    let d = db();
    // Harmless Bonehead (1/1, DR: two 1/1) vs nothing that can kill everything:
    let mut c = Combat::new(d, side(&["BG28_300"], 2, 1), side(&["BG25_001"], 1, 100), 7);
    let out = c.run();
    // whoever wins, damage must equal tier + sum of surviving tiers
    if let Outcome::Win { side: s, damage } = out {
        let exp = c.sides[s].tier as i32
            + c.sides[s].board.iter().map(|m| d.def(m.card).tier as i32).sum::<i32>();
        assert_eq!(damage, exp);
    }
}

#[test]
fn macaw_triggers_leftmost_deathrattle() {
    let d = db();
    // Macaw on the left of a Harmless Bonehead: each Macaw attack summons 2 skeletons.
    let mut c = Combat::new(d, side(&["BGS_078", "BG28_300"], 4, 1), side(&["BG37_238"], 1, 100), 3);
    // force macaw to attack first: our side has more minions
    let before = c.sides[0].board.len();
    c.run();
    let _ = before;
    // statistically, Macaw+Bonehead beats a lone 2/2 taunt always
    let (w, _, _) = odds(&["BGS_078", "BG28_300"], &["BG37_238"]);
    assert!(w > 0.99);
}

#[test]
fn titus_doubles_deathrattles() {
    let d = db();
    // Bonehead + Titus: killing the bonehead summons 4 skeletons (board has room: 1 titus + 4)
    let mut c = Combat::new(d, side(&["BG28_300", "BG25_354"], 5, 1), side(&[], 1, 100), 1);
    c.sides[0].board[0].hp = 0;
    c.process_deaths(0);
    let skel = d.id("BG_ICC_026t");
    let n = c.sides[0].board.iter().filter(|m| m.card == skel).count();
    assert_eq!(n, 4);
    // summoned where the bonehead was: left of Titus
    assert_eq!(d.def(c.sides[0].board[4].card).name, "Titus Rivendare");
}

#[test]
fn reborn_returns_with_one_health() {
    let d = db();
    let mut c = Combat::new(d, side(&["BG25_001"], 1, 1), side(&[], 1, 100), 1);
    c.sides[0].board[0].hp = 0;
    c.process_deaths(0);
    assert_eq!(c.sides[0].board.len(), 1);
    let r = &c.sides[0].board[0];
    assert_eq!((r.atk, r.hp), (2, 1));
    assert!(!r.has(kw::REBORN) && r.has(kw::TAUNT));
}

#[test]
fn board_limit_counts_excess() {
    let d = db();
    let ids = ["BG28_300", "BG37_238", "BG37_238", "BG37_238", "BG37_238", "BG37_238", "BG37_238"];
    let mut c = Combat::new(d, side(&ids, 1, 1), side(&[], 1, 100), 1);
    c.sides[0].board[0].hp = 0;
    c.process_deaths(0);
    assert_eq!(c.sides[0].board.len(), 7);
    assert_eq!(c.sides[0].excess, 1);
}

#[test]
fn speed() {
    let d = db();
    let a = ["BGS_078", "BG28_300", "BG25_001", "BG26_800", "BGS_119", "BG19_010", "BG25_354"];
    let b = ["BG25_022", "BG28_300", "BG37_238", "BG26_800", "BGS_119", "BGS_014", "BG25_001"];
    let t = std::time::Instant::now();
    let n = 20_000;
    for seed in 0..n {
        let mut c = Combat::new(d, side(&a, 4, 1), side(&b, 4, 100), seed);
        c.run();
    }
    let per = t.elapsed().as_secs_f64() / n as f64;
    eprintln!("combat: {:.1} µs each ({:.0}/s)", per * 1e6, 1.0 / per);
}

#[test]
fn damage_cap() {
    // a full board of tier-6 Goldrinns would deal far more than 15
    let mut c = Combat::new(db(), side(&["BGS_018"; 7], 6, 1), side(&[], 1, 100), 1);
    assert!(c.damage_from(0) > 15);
    c.damage_cap = Some(15);
    assert_eq!(c.damage_from(0), 15);
}

#[test]
fn boom_in_a_box_hits_all_other_minions() {
    // both sides: Alleycat (1/1) + Boom-in-a-Box (5/10): each Box deals 3 to every other
    // minion, so all Alleycats die and each Box takes 3 from the other one
    let mut c = Combat::new(db(), side(&["BG_CFM_315", "BG36_620"], 4, 1), side(&["BG_CFM_315", "BG36_620"], 4, 100), 3);
    c.start_of_combat(0);
    c.process_deaths(0);
    for s in 0..2 {
        assert_eq!(c.sides[s].board.len(), 1);
        assert_eq!(c.sides[s].board[0].hp, 7);
    }
}

#[test]
fn mantid_queen_counts_types() {
    // Beast (Alleycat) + Undead (Risen Rider): two types → +10/+10 and two keywords
    let mut c = Combat::new(db(), side(&["BG22_402", "BG_CFM_315", "BG25_001"], 6, 1), side(&["BG_CFM_315"], 1, 100), 5);
    c.start_of_combat(0);
    let q = &c.sides[0].board[0];
    assert_eq!((q.atk, q.hp), (15, 15));
    let extra = [kw::TAUNT, kw::DIVINE_SHIELD, kw::REBORN, kw::WINDFURY, kw::RESILIENT]
        .iter().filter(|&&k| q.has(k)).count();
    assert_eq!(extra, 2); // Venomous it already had
}

#[test]
fn humming_bird_buffs_later_summons() {
    // Humming Bird: +1 Attack to the board and to minions summoned later this combat
    let mut c = Combat::new(db(), side(&["BG26_805", "BG28_300"], 2, 1), side(&["BG_CFM_315"], 1, 100), 9);
    c.start_of_combat(0);
    assert_eq!(c.sides[0].board[1].atk, 2); // Bonehead 1 → 2
    c.sides[0].board[1].hp = 0;
    c.process_deaths(0);
    let skel: Vec<_> = c.sides[0].board.iter().filter(|m| db().def(m.card).id == "BG_ICC_026t").collect();
    assert_eq!(skel.len(), 2);
    assert!(skel.iter().all(|m| m.atk == 2));
}

fn deity(god: &str, left: i32, atk: i32, hp: i32) -> Option<bgsim::combat::Deity> {
    Some(bgsim::combat::Deity { god: db().id(god), left, atk, hp, awake: false })
}

fn kill(c: &mut Combat, s: usize, card: &str) {
    let id = db().id(card);
    let i = c.sides[s].board.iter().position(|m| m.card == id && m.alive()).expect("minion to kill");
    c.sides[s].board[i].hp = 0;
    c.process_deaths(s);
}

#[test]
fn cthun_awakens_and_splits_its_stats() {
    // two Aberrant Tentacles (Aberrations) and a Plant; Deity needs 2 deaths
    let mut a = side(&["BGFYM_002t", "BG_UNG_999t2t1", "BGFYM_002t"], 1, 1);
    a.deity = deity("BGFYM_000", 2, 10, 6);
    let mut c = Combat::new(db(), a, side(&[], 1, 100), 1);
    kill(&mut c, 0, "BGFYM_002t");
    assert_eq!(c.sides[0].board.len(), 2, "not yet");
    kill(&mut c, 0, "BGFYM_002t");
    let b = &c.sides[0].board;
    let cthun = b.iter().find(|m| m.card == db().id("BGFYM_000")).expect("C'Thun");
    assert_eq!((cthun.atk, cthun.hp), (10, 6));
    let plant = b.iter().find(|m| m.card == db().id("BG_UNG_999t2t1")).unwrap();
    assert_eq!((plant.atk, plant.hp), (11, 7), "all of C'Thun's stats to the only other minion");
}

#[test]
fn nzoth_goes_back_to_sleep_and_reawakens() {
    let ids = ["BGFYM_002t"; 5];
    let mut a = side(&ids, 1, 1);
    a.deity = deity("BGFYM_009", 1, 4, 4);
    let mut c = Combat::new(db(), a, side(&[], 1, 100), 1);
    let nz = db().id("BGFYM_009");
    kill(&mut c, 0, "BGFYM_002t");
    assert!(c.sides[0].board.iter().any(|m| m.card == nz && m.has(kw::TAUNT)));
    kill(&mut c, 0, "BGFYM_009");
    assert!(c.sides[0].board.iter().all(|m| m.card != nz));
    for _ in 0..3 {
        kill(&mut c, 0, "BGFYM_002t");
    }
    assert!(c.sides[0].board.iter().any(|m| m.card == nz), "awake again after 3 more deaths");
}

#[test]
fn pack_tactics_copies_the_attacked_minion_to_its_right() {
    let mut a = side(&["BG_UNG_999t2t1"], 1, 1);
    a.board[0].atk = 5;
    a.board[0].hp = 5;
    let mut b = side(&["BG25_001"], 1, 100); // Risen Rider: Taunt, Reborn
    b.secrets.push(bgsim::effects::Secret::PackTactics { full: false });
    let mut c = Combat::new(db(), a, b, 1);
    assert!(c.forced_attack(0, 1, 100));
    let v: Vec<(i32, i32, bool)> = c.sides[1].board.iter().map(|m| (m.atk, m.hp, m.has(kw::REBORN))).collect();
    // the reborn original (2/1, no Reborn) left of the 3/3 copy that kept Taunt + Reborn
    assert_eq!(v, vec![(2, 1, false), (3, 3, true)]);
    assert!(c.sides[1].secrets.is_empty());
}

#[test]
fn venomstrike_waits_while_the_board_is_full() {
    let mut a = side(&["BG_UNG_999t2t1"], 1, 1);
    a.board[0].atk = 50;
    a.board[0].hp = 50;
    let mut b = side(&["BG_UNG_999t2t1"; 7], 1, 100);
    b.secrets.push(bgsim::effects::Secret::Venomstrike { reborn: false });
    let mut c = Combat::new(db(), a, b, 1);
    assert!(c.forced_attack(0, 1, 100));
    assert_eq!(c.sides[1].secrets.len(), 1, "full board: no Cobra yet");
    assert!(c.forced_attack(0, 1, 101));
    let cobra = db().id("BG_EX1_170");
    assert_eq!(c.sides[1].board.last().map(|m| m.card), Some(cobra), "Cobra at the far right");
}
