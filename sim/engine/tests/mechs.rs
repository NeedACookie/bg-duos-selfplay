//! Mech effects: Divine Shield loss triggers, Prototype Builder, Deflect-o-Bot, Deathrattle
//! cards, Magnetize triggers, Clunker Junker, spell triggers, team Passes.

use bgsim::cards::kw;
use bgsim::combat::{Combat, Rand, Side};
use bgsim::game::Warband;
use bgsim::minion::Attached;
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
        Env { pool: Pool::new(db(), true, u16::MAX), rng: Rng::new(7), eid: 1000 }
    }
    fn ctx(&mut self) -> ShopCtx<'_> {
        ShopCtx::new(db(), &mut self.pool, &mut self.rng, &mut self.eid, true)
    }
}

fn m(id: &str, eid: u32) -> Minion {
    Minion::new(db(), db().id(id), eid)
}

fn ids(v: &[Minion]) -> Vec<String> {
    v.iter().map(|x| db().def(x.card).id.clone()).collect()
}

#[test]
fn losing_divine_shield_triggers() {
    let mut launcher = m("BG37_180", 1); // Bot Launcher (Divine Shield), mission 5
    launcher.sd[0] = 1;
    let board = vec![launcher, m("BG37_019", 2), m("BG37_178", 3), m("BG29_611", 4)];
    let mut c = Combat::new(db(), Side::new(board, 1), Side::new(vec![], 1), 1);
    c.damage(0, 3, 5, false, true); // Cord Puller loses its shield
    let b = &c.sides[0].board;
    assert_eq!((b[0].atk, b[0].hp), (3 + 1, 1 + 1), "Hammer Hero: +1/+1 to all");
    assert_eq!(c.sides[0].gains.randoms, [Rand::Magnetic, Rand::Magnetic], "mission done: two Magnetic Mechs");
    assert_eq!(c.sides[0].gains.spell_buff, (2, 0), "Light Generator");
    assert!(c.sides[0].gains.sd.iter().any(|&(e, sd)| e == 1 && sd[3] == 1));
}

#[test]
fn prototype_builder_summons_once_when_there_is_space() {
    let mut b = m("BG37_018", 1);
    b.kw |= kw::TAUNT | kw::WINDFURY;
    let mut c = Combat::new(db(), Side::new(vec![b, m("BGS_071", 2)], 1), Side::new(vec![m("BG26_146", 9)], 1), 1);
    c.builders(0);
    c.builders(0);
    assert_eq!(ids(&c.sides[0].board), ["BG37_018", "BG_TTN_401", "BGS_071"]);
    let a = &c.sides[0].board[1];
    assert!(a.has(kw::TAUNT) && a.has(kw::WINDFURY));
    // Deflect-o-Bot: a Mech was summoned → +2 Attack and Divine Shield
    let d = &c.sides[0].board[2];
    assert_eq!(d.atk, 3 + 2);
    assert!(d.has(kw::DIVINE_SHIELD));
}

#[test]
fn mech_deathrattles_give_cards() {
    let board = vec![m("BG33_809", 1), m("BG36_854", 2), m("BG26_148", 3)];
    let mut c = Combat::new(db(), Side::new(board, 1), Side::new(vec![], 1), 1);
    for i in 0..3 {
        c.sides[0].board[i].doomed = true;
    }
    c.process_deaths(0);
    assert_eq!(c.sides[0].gains.cards, [db().id("BG33_817"), db().id("BG36_624")]);
    assert_eq!(c.sides[0].gains.randoms, [Rand::Magnetic]);
}

#[test]
fn magnetize_triggers() {
    let mut e = Env::new();
    let mut s = Seat::new(0, true);
    s.board.push(m("BG34_175", 1)); // Junk Jouster: after you Magnetize, minions +5/+5
    s.board.push(m("BG37_019", 2)); // Hammer Hero: improves
    s.hand.push(m("BG_BOT_911", 3)); // Annoy-o-Module
    e.ctx().apply(&mut s, Action::Magnetize(0, 1));
    assert_eq!((s.board[0].atk, s.board[0].hp), (5 + 5, 5 + 5));
    assert_eq!(s.board[1].sd[..2], [2, 2]);
}

#[test]
fn clunker_junker_discovers_a_magnet_for_a_mech() {
    let mut e = Env::new();
    let mut s = Seat::new(0, true);
    s.tier = 4;
    s.board.push(m("BG26_146", 1));
    s.hand.push(m("BG29_503", 2));
    e.ctx().apply(&mut s, Action::Play(0, 1));
    assert_eq!(s.discover.len(), 3);
    assert!(s.discover.iter().all(|&c| db().def(c).kw & kw::MAGNETIC != 0));
    let (a, h) = (db().def(s.discover[0]).atk, db().def(s.discover[0]).hp);
    e.ctx().apply(&mut s, Action::Discover(0));
    assert_eq!(s.board.len(), 2);
    assert_eq!((s.board[0].atk, s.board[0].hp), (2 + a, 2 + h));
    assert!(s.hand.is_empty());
}

#[test]
fn sentinel_and_sanctifier_with_spells() {
    let mut e = Env::new();
    let mut s = Seat::new(0, true);
    s.board.push(m("BG37_173", 1)); // Surging Sanctifier 4/8, Divine Shield
    s.board.push(m("BG26_146", 2));
    s.hand.push(m("BG35_341", 3)); // Enchanted Sentinel (Magnetic) onto the Lullabot
    e.ctx().apply(&mut s, Action::Magnetize(0, 1));
    s.hand.push(m("BG28_897", 4)); // Banana +2/+2, +1/+1 from the Sentinel
    e.ctx().apply(&mut s, Action::Play(0, 0));
    // +3/+3, then Sanctify: Divine Shield minions +4/+2 (+1/+1 Sentinel)
    assert_eq!((s.board[0].atk, s.board[0].hp), (4 + 3 + 5, 8 + 3 + 3));
    assert!(s.board[1].attached.iter().any(|a| matches!(a, Attached::Magnet { .. })));
}

#[test]
fn transport_reactor_counts_team_passes() {
    let mut s = Seat::new(0, true);
    s.fx.team_passes = 2;
    s.board.push(m("BGDUO31_211", 1));
    let w = Warband::of(db(), &s);
    assert_eq!((w.board[0].atk, w.board[0].hp), (3 + 6, 3 + 6));
}
