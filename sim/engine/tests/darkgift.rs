//! Dark Gifts (`src/darkgift.rs`): the Gifts, Gift Discovers and their sources.

use bgsim::cards::kw;
use bgsim::combat::{Combat, Side};
use bgsim::darkgift::{self, DISC_GIFT, GIFTS};
use bgsim::game::{Game, Warband};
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
        Env { pool: Pool::new(db(), true, u16::MAX), rng: Rng::new(9), eid: 1000 }
    }
    fn ctx(&mut self) -> ShopCtx<'_> {
        ShopCtx::new(db(), &mut self.pool, &mut self.rng, &mut self.eid, true)
    }
    fn seat(&mut self) -> Seat {
        let mut s = Seat::new(0, true);
        s.tier = 5;
        s.turn = 8;
        s.gold = 10;
        s
    }
}

fn m(id: &str, eid: u32) -> Minion {
    Minion::new(db(), db().id(id), eid)
}

fn plain(eid: u32) -> Minion {
    let mut x = m("BG25_001", eid);
    x.atk = 2;
    x.hp = 10;
    x.max_hp = 10;
    x.kw = 0;
    x
}

fn gifted(e: &mut Env, g: u8, eid: u32) -> Minion {
    let mut s = e.seat();
    let mut x = plain(eid);
    e.ctx().grant_gift(&mut s, &mut x, g);
    x
}

#[test]
fn gift_codes() {
    assert_eq!(darkgift::code("BG36_MidGameEffect_000t"), Some(1));
    assert_eq!(darkgift::code("BG36_MidGameEffect_000te2"), Some(1));
    assert_eq!(darkgift::code("BG36_MidGameEffect_000t81e"), Some(81));
    assert_eq!(darkgift::code("BG36_MidGameEffect_000t28t"), None);
    assert_eq!(darkgift::code_logged("BG36_MidGameEffect_000te3"), None, "a result, not the Gift");
    for g in GIFTS {
        assert!(db().id(&darkgift::card_id(g)) != 0, "gift {g} is in the card data");
    }
}

#[test]
fn gift_discovers_and_shop_gifts() {
    let mut e = Env::new();
    // Timewarped Fuel: two Tier 6 Discovers, each with a Gift per option
    let mut s = e.seat();
    s.hand = vec![m("BG37_Giant_885", 1)];
    e.ctx().apply(&mut s, Action::Play(0, 0));
    for _ in 0..2 {
        assert_eq!(s.fx.disc_mode, DISC_GIFT);
        assert_eq!(s.dg.offer.len(), s.discover.len());
        assert!(s.discover.iter().all(|&c| db().def(c).tier == 6));
        e.ctx().apply(&mut s, Action::Discover(0));
    }
    assert_eq!(s.hand.len(), 2);
    assert!(s.hand.iter().all(|x| x.attached.iter().any(|a| matches!(a, Attached::Gift { .. } | Attached::Golemancy))
        || x.golden), "the picks carry their Gift");
    // Timewarped Rite of Atrocity: a plain copy of the target with a Gift
    let mut s = e.seat();
    s.board = vec![m("BG19_010", 1)];
    s.hand = vec![m("BG37_Giant_886", 2)];
    e.ctx().apply(&mut s, Action::Play(0, 0));
    assert_eq!(s.hand.len(), 1);
    assert_eq!(s.hand[0].card, db().id("BG19_010"));
    // Timewarped Wallow: Activate (3) for a Tier 4+ minion of your type
    let mut s = e.seat();
    s.board = vec![m("BG37_Giant_892", 1), m("BG19_010", 2), m("BG19_010", 3)];
    e.ctx().apply(&mut s, Action::Activate(0, 0));
    assert_eq!(s.gold, 7);
    assert!(s.discover.iter().all(|&c| { let d = db().def(c); d.tier >= 4 && d.tier <= 5 }));
    // Timewarped Sr. Scout: sold after 2 turns → Tier 4
    let mut s = e.seat();
    s.board = vec![m("BG37_Giant_895", 1)];
    e.ctx().start_turn(&mut s, 9);
    e.ctx().start_turn(&mut s, 10);
    // turn 10 opens a Timewarp visit (it would queue the Gift Discover): close it
    s.discover.clear();
    s.fx.disc_mode = 0;
    e.ctx().apply(&mut s, Action::Sell(0));
    assert!(!s.discover.is_empty() && s.discover.iter().all(|&c| db().def(c).tier == 4));
    // Incubation: +6/+6, doubled two turns later
    let mut s = e.seat();
    let x = gifted(&mut e, 4, 1);
    assert_eq!((x.atk, x.hp), (8, 16));
    s.board = vec![x];
    e.ctx().start_turn(&mut s, 9);
    e.ctx().start_turn(&mut s, 10);
    assert_eq!((s.board[0].atk, s.board[0].hp), (16, 32));
    // Dexterity: +2/+2 whenever you play a card
    let mut s = e.seat();
    s.board = vec![gifted(&mut e, 64, 1)];
    s.hand = vec![m("BG19_010", 2)];
    e.ctx().apply(&mut s, Action::Play(0, 1));
    assert_eq!(s.board[0].atk, 4);
    // Battle Scars: +3/+3 per Battlecry this game, in combat
    let mut s = e.seat();
    s.board = vec![gifted(&mut e, 28, 1)];
    s.tw.battlecries = 4;
    let w = Warband::of(db(), &s);
    assert_eq!(w.board[0].atk, 2 + 12);
    // Xavius every 4 turns; Tras'tath's Tier 5 pick is locked until turn 7
    let mut s = Seat::new(0, true);
    e.ctx().set_hero(&mut s, db().id("BG36_HERO_105"));
    e.ctx().start_turn(&mut s, 4);
    assert_eq!(s.fx.disc_mode, DISC_GIFT);
    let mut s = Seat::new(0, true);
    e.ctx().set_hero(&mut s, db().id("BG36_HERO_101"));
    assert!(s.discover.iter().all(|&c| db().def(c).tier == 5));
    e.ctx().start_turn(&mut s, 1);
    e.ctx().apply(&mut s, Action::Discover(0));
    let eid = s.hand[0].eid;
    assert!(s.hero.locked.iter().any(|l| l.0 == eid));
    for t in 2..=7 {
        e.ctx().start_turn(&mut s, t);
    }
    assert!(!s.hero.locked.iter().any(|l| l.0 == eid), "unlocked on turn 7");
}

#[test]
fn combat_gifts() {
    let mut e = Env::new();
    let enemy = || Side::new(vec![{ let mut x = plain(90); x.atk = 0; x.hp = 1000; x.max_hp = 1000; x }], 1);
    // Transcendence: triple stats at Start of Combat
    let mut c = Combat::new(db(), Side::new(vec![gifted(&mut e, 81, 1)], 4), enemy(), 1);
    c.start_of_combat(0);
    assert_eq!((c.sides[0].board[0].atk, c.sides[0].board[0].hp), (6, 30));
    // Hostility: +15 Attack, doubled at Start of Combat
    let mut c = Combat::new(db(), Side::new(vec![gifted(&mut e, 71, 1)], 4), enemy(), 1);
    c.start_of_combat(0);
    assert_eq!(c.sides[0].board[0].atk, 34);
    // Admiration: the Attack of the minion to the left
    let mut left = plain(1);
    left.atk = 7;
    let mut c = Combat::new(db(), Side::new(vec![left, gifted(&mut e, 9, 2)], 4), enemy(), 1);
    c.start_of_combat(0);
    assert_eq!(c.sides[0].board[1].atk, 9);
    // Doppelganger: a copy at Start of Combat
    let mut c = Combat::new(db(), Side::new(vec![gifted(&mut e, 90, 1)], 4), enemy(), 1);
    c.start_of_combat(0);
    assert_eq!(c.sides[0].board.len(), 2);
    // Offensive Sacrifice: its Attack goes to another friendly minion when it dies
    let mut c = Combat::new(db(), Side::new(vec![gifted(&mut e, 1, 1), plain(2)], 4), enemy(), 1);
    c.sides[0].board[0].doomed = true;
    c.process_deaths(0);
    assert_eq!(c.sides[0].board[0].atk, 2 + 12);
    // Persisting Horror: Reborn with full stats
    let mut c = Combat::new(db(), Side::new(vec![gifted(&mut e, 12, 1)], 4), enemy(), 1);
    c.start_of_combat(0);
    c.sides[0].board[0].doomed = true;
    c.process_deaths(0);
    assert_eq!(c.sides[0].board[0].hp, 10);
    // Harpy's Talons: Divine Shield and Windfury
    let x = gifted(&mut e, 13, 1);
    assert!(x.has(kw::DIVINE_SHIELD) && x.has(kw::WINDFURY));
}

#[test]
fn lobbies_with_dark_gift_heroes() {
    let mut gifts = 0;
    for seed in 0..30u64 {
        for duos in [true, false] {
            let mut g = Game::new(db(), duos, seed);
            let picks: Vec<u16> = (0..g.seats.len()).map(|k| db().id(if k % 2 == 0 { "BG36_HERO_105" } else { "BG36_HERO_101" })).collect();
            g.set_heroes(&picks);
            let mut bots: Vec<Box<dyn bgsim::game::Bot>> = (0..g.seats.len()).map(|i| if i % 4 < 2 {
                Box::new(bgsim::bots::CurveBot::standard()) as Box<dyn bgsim::game::Bot>
            } else {
                Box::new(bgsim::bots::RandomBot::new(seed * 13 + i as u64)) as Box<dyn bgsim::game::Bot>
            }).collect();
            while !g.over() && g.turn < bgsim::game::MAX_TURNS {
                g.play_turn(&mut bots);
                g.check().unwrap_or_else(|e| panic!("seed {seed} duos {duos} turn {}: {e}", g.turn));
                gifts += g.seats.iter().flat_map(|s| s.board.iter()).filter(|m| m.attached.iter().any(|a| matches!(a, Attached::Gift { .. }))).count();
            }
        }
    }
    assert!(gifts > 100, "minions with Gifts seen: {gifts}");
}
