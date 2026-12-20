//! Card sets after the Timewarp batch (`src/morefx.rs`): tier 7 minions and spells, the
//! `EBG_` pool spells.

use bgsim::combat::{Combat, Side};
use bgsim::rng::Rng;
use bgsim::shop::{Action, Pool, Seat, ShopCtx};
use bgsim::{CardDb, Minion};
use std::sync::OnceLock;

fn db() -> &'static CardDb {
    static DB: OnceLock<CardDb> = OnceLock::new();
    DB.get_or_init(CardDb::load_default)
}

struct Env {
    pool: Pool,
    rng: Rng,
    eid: u32,
}

impl Env {
    fn new() -> Self {
        Env { pool: Pool::new(db(), true, u16::MAX), rng: Rng::new(5), eid: 1000 }
    }
    fn ctx(&mut self) -> ShopCtx<'_> {
        ShopCtx::new(db(), &mut self.pool, &mut self.rng, &mut self.eid, true)
    }
    fn seat(&mut self) -> Seat {
        let mut s = Seat::new(0, true);
        s.tier = 5;
        s.turn = 10;
        s.gold = 10;
        s
    }
}

fn m(id: &str, eid: u32) -> Minion {
    Minion::new(db(), db().id(id), eid)
}

fn big(eid: u32) -> Minion {
    let mut x = m("BG25_001", eid);
    x.atk = 1;
    x.hp = 100;
    x.max_hp = 100;
    x
}

#[test]
fn tier7_minions_in_the_shop() {
    let mut e = Env::new();
    let id = |x: &str| db().id(x);
    // Captain Sanders: the highest-Tier friendly minion turns Golden
    let mut s = e.seat();
    s.board = vec![m("BG19_010", 1), m("BG25_001", 2)];
    s.hand = vec![m("BG25_034", 3)];
    e.ctx().apply(&mut s, Action::Play(0, 2));
    assert_eq!(s.board.iter().filter(|x| x.golden).count(), 1);
    // Champion of Sargeras: Tavern minions +12/+12 this game
    let mut s = e.seat();
    s.hand = vec![m("BG27_016", 1)];
    e.ctx().apply(&mut s, Action::Play(0, 0));
    assert_eq!((s.fx.tavern_atk, s.fx.tavern_hp), (12, 12));
    // Stone Age Slab: the next minion bought gets +30/+30, then doubles
    let mut s = e.seat();
    e.ctx().refill(&mut s);
    s.board = vec![m("BG34_950", 1)];
    e.ctx().apply(&mut s, Action::Activate(0, 0));
    assert_eq!(s.gold, 8);
    let c = s.shop[0];
    let (a, h) = (db().def(c).atk + s.shop_buff[0].0, db().def(c).hp + s.shop_buff[0].1);
    e.ctx().apply(&mut s, Action::Buy(0));
    let x = s.hand.iter().find(|x| x.card == c).unwrap();
    assert_eq!((x.atk, x.hp), (2 * (a + 30), 2 * (h + 30)));
    // Sha of Fear: a Tavern spell gives your minions and Deity +3/+3
    let mut s = e.seat();
    s.board = vec![m("BG36_111", 1)];
    s.hand = vec![m("BG28_897", 2)];
    e.ctx().apply(&mut s, Action::Play(0, 0));
    assert_eq!(s.board[0].atk, 10 + 3 + 2);
    assert_eq!(s.fx.deity, (3, 3));
    // Futurefin: its stats go to the left-most hand minion at the end of the turn
    let mut s = e.seat();
    s.board = vec![m("BG34_145", 1)];
    s.hand = vec![m("BG19_010", 2)];
    let (a, h) = (s.hand[0].atk, s.hand[0].hp);
    e.ctx().apply(&mut s, Action::EndTurn);
    assert_eq!((s.hand[0].atk, s.hand[0].hp), (a + 17, h + 23));
    // Highkeeper Ra: a Tier 6 minion
    let mut s = e.seat();
    s.hand = vec![m("BG34_319", 1)];
    e.ctx().apply(&mut s, Action::Play(0, 0));
    assert_eq!(db().def(s.hand[0].card).tier, 6);
    let _ = id;
}

#[test]
fn tier7_minions_in_combat() {
    let id = |x: &str| db().id(x);
    // Stalwart Kodo: a summoned minion gets double its maximum stats (3 times)
    let mut c = Combat::new(db(), Side::new(vec![m("BG34_322", 1), m("BG28_300", 2)], 1), Side::new(vec![big(50)], 1), 1);
    c.sides[0].board[1].doomed = true;
    c.process_deaths(0);
    let sk: Vec<(i32, i32)> = c.sides[0].board.iter().filter(|x| x.card == id("BG_ICC_026t")).map(|x| (x.atk, x.hp)).collect();
    assert_eq!(sk, [(31, 61), (31, 61)]);
    // Stitched Salvager: destroys the minion to its left, its Deathrattle brings a copy back
    let mut l = big(2);
    l.atk = 40;
    l.kw = 0;
    let mut c = Combat::new(db(), Side::new(vec![l, m("BG31_999", 1)], 1), Side::new(vec![big(50)], 1), 1);
    c.start_of_combat(0);
    assert_eq!(c.sides[0].board.len(), 1);
    c.sides[0].board[0].doomed = true;
    c.process_deaths(0);
    assert_eq!((c.sides[0].board[0].card, c.sides[0].board[0].atk, c.sides[0].board[0].hp), (id("BG25_001"), 40, 100));
    // The Last One Standing: Rally gives each type +8/+8 permanently and improves
    let mut c = Combat::new(db(), Side::new(vec![m("BG34_320", 1)], 1), Side::new(vec![big(50)], 1), 1);
    c.forced_attack(0, 1, 50);
    assert!(c.sides[0].gains.perm.contains(&(1, 8, 8)));
    assert!(c.sides[0].gains.sd.iter().any(|&(e, sd)| e == 1 && sd[0] == 16));
    // Obsidian Ravager: its Attack to the target and an adjacent minion
    let mut c = Combat::new(db(), Side::new(vec![m("BG27_017", 1)], 1), Side::new(vec![big(50), big(51)], 1), 1);
    c.forced_attack(0, 1, 50);
    assert_eq!(c.sides[1].board[1].hp, 100 - 11);
    assert_eq!(c.sides[1].board[0].hp, 100 - 22);
    // Jailbird Juggernaut: a Golem with its stats hits the target first
    let mut c = Combat::new(db(), Side::new(vec![m("BG36_333", 1)], 1), Side::new(vec![big(50)], 1), 1);
    c.forced_attack(0, 1, 50);
    assert_eq!(c.sides[0].board.len(), 2);
    assert_eq!(c.sides[1].board[0].hp, 100 - 13 - 13);
    // Sandy: a copy of the teammate's highest-Health minion
    let mut a = Side::new(vec![m("BGDUO_125", 1)], 1);
    a.mate = vec![m("BG19_010", 7), big(8)];
    let mut c = Combat::new(db(), a, Side::new(vec![big(50)], 1), 1);
    c.start_of_combat(0);
    assert_eq!((c.sides[0].board[0].card, c.sides[0].board[0].hp), (id("BG25_001"), 100));
}

#[test]
fn tier7_and_ebg_spells() {
    let mut e = Env::new();
    let id = |x: &str| db().id(x);
    // Weapons Forge: 3 Pointy Arrows; a Pointy Arrow: +4 Attack
    let mut s = e.seat();
    s.board = vec![m("BG19_010", 1)];
    s.hand = vec![m("BG36_884", 2)];
    e.ctx().apply(&mut s, Action::Play(0, 0));
    assert_eq!(s.hand.iter().filter(|x| x.card == id("EBG_Spell_014")).count(), 3);
    let a = s.board[0].atk;
    e.ctx().apply(&mut s, Action::Play(0, 0));
    assert_eq!(s.board[0].atk, a + 4);
    // Menagerie Tableware: +3/+3, repeated per type (one Beast, one Mech: 3 times)
    let mut s = e.seat();
    s.board = vec![m("BG19_010", 1), m("BG_EX1_556", 2)];
    let before: Vec<i32> = s.board.iter().map(|x| x.atk).collect();
    let types = s.board.iter().fold(0u16, |m, x| m | db().def(x.card).races).count_ones() as i32;
    s.hand = vec![m("BG34_272", 3)];
    e.ctx().apply(&mut s, Action::Play(0, 0));
    assert_eq!(s.board[0].atk, before[0] + 3 * (1 + types));
    // Eyes of the Earth Mother: a Tier 4 or lower minion turns Golden
    let mut s = e.seat();
    s.board = vec![m("BG19_010", 1)];
    s.hand = vec![m("EBG_Spell_017", 2)];
    e.ctx().apply(&mut s, Action::Play(0, 0));
    assert!(s.board[0].golden);
    // Channel the Devourer: sell a minion, its stats go to another
    let mut s = e.seat();
    s.board = vec![m("BG19_010", 1), m("BG25_001", 2)];
    let (a, h) = (s.board[0].atk, s.board[0].hp);
    let (ba, bh) = (s.board[1].atk, s.board[1].hp);
    s.hand = vec![m("EBG_Spell_032", 3)];
    e.ctx().apply(&mut s, Action::Play(0, 0));
    assert_eq!(s.board.len(), 1);
    assert_eq!((s.board[0].atk, s.board[0].hp), (ba + a, bh + h));
    // Unmasked Identity: Discover a new Hero Power
    let mut s = e.seat();
    s.hand = vec![m("EBG_Spell_037", 1)];
    e.ctx().apply(&mut s, Action::Play(0, 0));
    assert_eq!(s.fx.disc_mode, bgsim::morefx::DISC_POWER);
    let p = s.discover[0];
    e.ctx().apply(&mut s, Action::Discover(0));
    assert_eq!(s.hero.power, p);
    // Hallowed Ritual: Discover a Tier 7 minion
    let mut s = e.seat();
    s.hand = vec![m("BG31_896", 1)];
    e.ctx().apply(&mut s, Action::Play(0, 0));
    assert!(!s.discover.is_empty() && s.discover.iter().all(|&c| db().def(c).tier == 7));
}

