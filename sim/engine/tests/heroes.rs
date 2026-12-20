//! Heroes: dealing, health and armor, active powers (targets, costs, limits), passive shop
//! powers, and hero powers in combat.

use bgsim::cards::kw;
use bgsim::combat::{Combat, Side};
use bgsim::game::{Game, Warband};
use bgsim::heroes::{self, Hp, HP_SHOP};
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
    /// A seat with `hero` at Tier 4, turn 5, `gold` Gold.
    fn seat(&mut self, hero: &str, gold: i32) -> Seat {
        let mut s = Seat::new(0, true);
        s.tier = 4;
        s.turn = 5;
        self.ctx().set_hero(&mut s, db().id(hero));
        s.gold = gold;
        s
    }
}

fn m(id: &str, eid: u32) -> Minion {
    Minion::new(db(), db().id(id), eid)
}

fn powers(e: &mut Env, s: &Seat) -> Vec<Action> {
    let mut v = Vec::new();
    e.ctx().legal(s, true, &mut v);
    v.into_iter().filter(|a| matches!(a, Action::HeroPower(_))).collect()
}

#[test]
fn dealing_health_armor() {
    let all = heroes::implemented(db());
    assert!(all.len() >= 80, "{} heroes implemented", all.len());
    for seed in 0..20 {
        let g = Game::new(db(), true, seed);
        let picks: Vec<_> = g.seats.iter().map(|s| s.hero.hero).collect();
        assert!(picks.iter().all(|h| all.contains(h)));
        let mut u = picks.clone();
        u.sort();
        u.dedup();
        assert_eq!(u.len(), picks.len(), "no repeats in a lobby");
        for t in &g.teams {
            let a: i32 = t.seats.iter().map(|&s| db().def(g.seats[s].hero.hero).armor_duos).sum();
            assert_eq!(t.armor, a);
        }
        let g = Game::new(db(), false, seed);
        assert!(g.seats.iter().all(|s| !db().def(s.hero.hero).duos_only));
    }
    // Patchwerk: 30 extra Health; Thorim's Duos armor matches the table (12)
    let mut g = Game::new(db(), false, 1);
    let mut picks = vec![0; 8];
    picks[0] = db().id("TB_BaconShop_HERO_34");
    g.set_heroes(&picks);
    assert_eq!(g.teams[0].health, 60);
    assert_eq!(db().def(db().id("BG27_HERO_801")).armor_duos, 12);
}

#[test]
fn active_powers() {
    let mut e = Env::new();
    // George: 1 Gold, Divine Shield; once per turn
    let mut s = e.seat("TB_BaconShop_HERO_15", 5);
    s.board = vec![m("BG19_010", 1)];
    assert_eq!(powers(&mut e, &s), vec![Action::HeroPower(0)]);
    e.ctx().apply(&mut s, Action::HeroPower(0));
    assert!(s.board[0].has(kw::DIVINE_SHIELD));
    assert_eq!(s.gold, 4);
    assert!(powers(&mut e, &s).is_empty());
    // Reno: once per game, Golden with the buffs it had
    let mut s = e.seat("TB_BaconShop_HERO_41", 0);
    let mut rat = m("BG19_010", 1);
    rat.buff(5, 5);
    s.board = vec![rat];
    e.ctx().apply(&mut s, Action::HeroPower(0));
    assert!(s.board[0].golden);
    assert_eq!(s.board[0].atk, db().def(db().golden_of(db().id("BG19_010"))).atk + 5);
    e.ctx().start_turn(&mut s, 6);
    assert!(powers(&mut e, &s).is_empty());
    // Edwin: +2/+2, +3/+3 after 4 buys
    let mut s = e.seat("TB_BaconShop_HERO_01", 20);
    for _ in 0..4 {
        s.shop = vec![db().id("BG25_001")];
        e.ctx().apply(&mut s, Action::Buy(0));
    }
    s.board = vec![m("BG19_010", 1)];
    e.ctx().apply(&mut s, Action::HeroPower(0));
    assert_eq!(s.board[0].atk, 3 + 3);
    // Elise costs 1 more after each use
    let mut s = e.seat("TB_BaconShop_HERO_42", 10);
    e.ctx().apply(&mut s, Action::HeroPower(0));
    assert_eq!(s.discover.len(), 3);
    assert_eq!(s.hero.cost, 2);
    // Zephrys: the third copy of a pair
    let mut s = e.seat("TB_BaconShop_HERO_91", 10);
    s.board = vec![m("BG19_010", 1)];
    s.hand = vec![m("BG19_010", 2)];
    e.ctx().apply(&mut s, Action::HeroPower(0));
    assert!(s.hand.iter().chain(s.board.iter()).any(|x| x.golden), "the triple completes");
    // Malygos: a Tavern minion becomes another of the same Tier
    let mut s = e.seat("TB_BaconShop_HERO_58", 0);
    s.shop = vec![db().id("BG19_010")];
    e.ctx().apply(&mut s, Action::HeroPower(HP_SHOP));
    assert_eq!(db().def(s.shop[0]).tier, 2);
    // Vol'jin: two minions swap Attack until next turn
    let mut s = e.seat("BG20_HERO_201", 0);
    s.board = vec![m("BG19_010", 1), m("BG25_001", 2)];
    e.ctx().apply(&mut s, Action::HeroPower(1));
    assert_eq!((s.board[0].atk, s.board[1].atk), (2, 3));
    e.ctx().start_turn(&mut s, 6);
    assert_eq!((s.board[0].atk, s.board[1].atk), (3, 2));
    // Maiev: the card is locked in the hand for 2 turns
    let mut s = e.seat("TB_BaconShop_HERO_62", 5);
    s.shop = vec![db().id("BG19_010")];
    e.ctx().apply(&mut s, Action::HeroPower(0));
    let mut legal = Vec::new();
    e.ctx().legal(&s, true, &mut legal);
    assert!(!legal.iter().any(|a| matches!(a, Action::Play(0, _) | Action::Pass(0))));
    e.ctx().start_turn(&mut s, 7);
    e.ctx().start_turn(&mut s, 8);
    e.ctx().legal(&s, true, &mut legal);
    assert!(legal.contains(&Action::Play(0, 0)));
    // Galakrond: the pick replaces the chosen Tavern minion
    let mut s = e.seat("TB_BaconShop_HERO_02", 5);
    s.shop = vec![db().id("BG25_001"), db().id("BG19_010")];
    e.ctx().apply(&mut s, Action::HeroPower(1));
    let pick = s.discover[0];
    e.ctx().apply(&mut s, Action::Discover(0));
    assert_eq!(s.shop[1], pick);
    assert_eq!(db().def(pick).tier, 3);
    // Togwaggle: 11 Gold, 1 less each turn
    let mut s = e.seat("BG23_HERO_305", 0);
    e.ctx().start_turn(&mut s, 6);
    assert_eq!(s.hero.price(), 10);
}

#[test]
fn passive_powers() {
    let mut e = Env::new();
    // Millhouse: minions and Refreshes cost 2
    let s = e.seat("TB_BaconShop_HERO_49", 10);
    assert_eq!(e.ctx().price(&s, db().id("BG19_010")), 2);
    assert_eq!(ShopCtx::refresh_cost(&s), 2);
    // Sindragosa: one fewer minion, and the Tavern freezes
    let mut s = e.seat("TB_BaconShop_HERO_27", 10);
    assert_eq!(s.shop_size(), 4);
    e.ctx().apply(&mut s, Action::EndTurn);
    assert!(s.frozen);
    // Kael'thas: a Tavern Coin every 3 minions bought
    let mut s = e.seat("TB_BaconShop_HERO_60", 20);
    for _ in 0..3 {
        s.shop = vec![db().id("BG25_001")];
        e.ctx().apply(&mut s, Action::Buy(0));
    }
    assert!(s.hand.iter().any(|x| x.card == db().id("BG28_810")));
    // Omu: 2 Gold after upgrading
    let mut s = e.seat("TB_BaconShop_HERO_74", 10);
    s.tier_cost = 5;
    e.ctx().apply(&mut s, Action::TierUp);
    assert_eq!(s.gold, 10 - 5 + 2);
    // Deryl: a hat on each minion played; a sold minion's hat moves on
    let mut s = e.seat("TB_BaconShop_HERO_36", 0);
    s.board = vec![m("BG25_001", 1)];
    s.hand = vec![m("BG19_010", 2)];
    e.ctx().apply(&mut s, Action::Play(0, 1));
    assert_eq!(s.board[1].atk, 4);
    e.ctx().apply(&mut s, Action::Sell(1));
    assert_eq!(s.board[0].atk, 2 + 1);
    // Ragnaros: Sulfuras after 12 cards, then left- and right-most +8/+8 each turn
    let mut s = e.seat("TB_BaconShop_HERO_11", 100);
    for _ in 0..12 {
        s.shop = vec![db().id("BG25_001")];
        e.ctx().apply(&mut s, Action::Buy(0));
        s.hand.clear();
    }
    assert_eq!(s.hero.hp, Hp::Sulfuras);
    s.board = vec![m("BG25_001", 1), m("BG25_001", 2), m("BG25_001", 3)];
    e.ctx().apply(&mut s, Action::EndTurn);
    assert_eq!((s.board[0].atk, s.board[1].atk, s.board[2].atk), (10, 2, 10));
    // Aranna: after 14 attacks, the first minion each turn is free
    let mut s = e.seat("TB_BaconShop_HERO_59", 0);
    let mut g = bgsim::combat::Gains::default();
    g.attacks = 14;
    e.ctx().take_gains(&mut s, &g);
    e.ctx().start_turn(&mut s, 6);
    s.shop = vec![db().id("BG19_010"), db().id("BG25_001")];
    assert_eq!(e.ctx().price(&s, s.shop[0]), 0);
    s.gold = 3;
    e.ctx().apply(&mut s, Action::Buy(0));
    assert_eq!(e.ctx().price(&s, s.shop[0]), 3);
}

#[test]
fn combat_powers() {
    let hp = |id: &str| heroes::combat_power(db(), &{
        let mut e = Env::new();
        e.seat(id, 0)
    });
    let side = |board: Vec<Minion>, h: &str| {
        let mut w = Warband::plain(board, 4);
        w.hero_power = hp(h);
        w.side()
    };
    let big = || {
        let mut x = m("BG25_001", 50);
        x.atk = 1;
        x.hp = 100;
        x.max_hp = 100;
        x
    };
    // Al'Akir: the left-most minion gets Windfury, Divine Shield and Taunt
    let mut c = Combat::new(db(), side(vec![m("BG19_010", 1), m("BG19_010", 2)], "TB_BaconShop_HERO_76"), Side::new(vec![big()], 1), 1);
    c.start_of_combat(0);
    assert!(c.sides[0].board[0].has(kw::WINDFURY) && c.sides[0].board[0].has(kw::DIVINE_SHIELD));
    assert!(!c.sides[0].board[1].has(kw::WINDFURY));
    // Deathwing: ALL minions +2 Attack, kept by the seat
    let mut c = Combat::new(db(), side(vec![m("BG19_010", 1)], "TB_BaconShop_HERO_52"), Side::new(vec![big()], 1), 1);
    c.start_of_combat(0);
    assert_eq!((c.sides[0].board[0].atk, c.sides[1].board[0].atk), (5, 3));
    assert_eq!(c.sides[0].gains.perm, [(1, 2, 0)]);
    // Greybough: summoned minions +1/+2 and Taunt (Sewer Rat's Turtle)
    let mut c = Combat::new(db(), side(vec![m("BG19_010", 1)], "TB_BaconShop_HERO_95"), Side::new(vec![], 1), 1);
    c.sides[0].board[0].doomed = true;
    c.process_deaths(0);
    let t = &c.sides[0].board[0];
    assert_eq!((t.atk, t.hp), (3, 5));
    assert!(t.has(kw::TAUNT));
    // Rokara: a kill gives +1 Attack permanently
    let mut weak = m("BG25_001", 60);
    weak.kw = 0;
    let mut c = Combat::new(db(), side(vec![m("BG19_010", 1)], "BG20_HERO_100"), Side::new(vec![weak], 1), 1);
    c.forced_attack(0, 1, 60);
    assert!(c.sides[0].gains.perm.contains(&(1, 1, 0)));
    // Drek'Thar from turn 7: a copy of the highest-Attack minion once there is space
    let mut e = Env::new();
    let mut s = e.seat("BG22_HERO_002", 0);
    assert!(heroes::combat_power(db(), &s).is_none(), "locked before turn 7");
    s.turn = 7;
    let mut w = Warband::plain(vec![m("BG19_010", 1), m("BG25_001", 2)], 4);
    w.hero_power = heroes::combat_power(db(), &s);
    let mut c = Combat::new(db(), w.side(), Side::new(vec![big()], 1), 1);
    c.start_of_combat(0);
    // the board has space: the copy (of the 3-Attack Rat) comes in right away
    let b = &c.sides[0].board;
    assert_eq!(b.len(), 3);
    assert_eq!(b.iter().filter(|x| x.card == db().id("BG19_010")).count(), 2);
}
