//! Buddies and E.T.C. (`src/buddies.rs`).

use bgsim::buddies;
use bgsim::cards::kw;
use bgsim::combat::{Combat, Side};
use bgsim::game::Game;
use bgsim::heroes::Hp;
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
    fn seat(&mut self, hero: &str) -> Seat {
        let mut s = Seat::new(0, true);
        s.tier = 4;
        s.turn = 6;
        self.ctx().set_hero(&mut s, db().id(hero));
        s.gold = 10;
        s
    }
}

fn m(id: &str, eid: u32) -> Minion {
    Minion::new(db(), db().id(id), eid)
}

fn wall(eid: u32, atk: i32, hp: i32) -> Minion {
    let mut x = m("BG25_001", eid);
    x.atk = atk;
    x.hp = hp;
    x.max_hp = hp;
    x.kw = 0;
    x
}

#[test]
fn modelled_buddies() {
    let v = buddies::modelled(db());
    eprintln!("modelled Buddies: {}", v.len());
    assert!(v.len() >= 55, "modelled Buddies: {}", v.len());
    for id in buddies::REUSED {
        assert!(v.contains(&db().id(id)), "{id}");
    }
    assert_eq!(db().def(db().id("BG25_HERO_105p")).hp_fx, Hp::Etc);
}

#[test]
fn etc_discovers_a_buddy() {
    let mut e = Env::new();
    let mut s = e.seat("BG25_HERO_105");
    e.ctx().start_turn(&mut s, 6);
    s.gold = 10;
    s.discover.clear(); // turn 6 opens a Timewarp visit
    e.ctx().apply(&mut s, Action::HeroPower(0));
    assert_eq!(s.discover.len(), 3);
    assert!(s.discover.iter().all(|&c| buddies::is_buddy(db(), c) && db().def(c).tier <= 4));
    let c = s.discover[0];
    let h = s.hand.len();
    e.ctx().apply(&mut s, Action::Discover(0));
    assert_eq!(s.hand.len(), h + 1);
    assert_eq!(s.hand.last().unwrap().card, c);
    // locked at Tier 1
    let mut s = e.seat("BG25_HERO_105");
    s.tier = 1;
    let mut v = Vec::new();
    e.ctx().legal(&s, true, &mut v);
    assert!(!v.iter().any(|a| matches!(a, Action::HeroPower(_))));
}

#[test]
fn shop_buddies() {
    let mut e = Env::new();
    let mut s = e.seat("BG25_HERO_105");
    e.ctx().start_turn(&mut s, 6);
    // SI:7 Scout and Dranosh Saurfang grow on buys
    s.board = vec![m("TB_BaconShop_HERO_01_Buddy", 1), m("BG20_HERO_102_Buddy", 2)];
    s.gold = 10;
    let c = s.shop[0];
    let (a, h) = (db().def(c).atk + s.shop_buff[0].0, db().def(c).hp + s.shop_buff[0].1);
    e.ctx().apply(&mut s, Action::Buy(0));
    assert_eq!(s.board[0].atk, 2 + 2);
    assert_eq!(s.board[1].atk, 6 + a / 2);
    assert_eq!(s.board[1].hp, 6 + h / 2);
    // Frostwolf / Stormpike Lieutenants at end of turn
    s.board = vec![wall(1, 1, 1), m("BG22_HERO_002_Buddy", 2), m("BG22_HERO_003_Buddy", 3), wall(4, 1, 1)];
    e.ctx().end_of_turn(&mut s);
    assert_eq!(s.board[0].atk, 11);
    assert_eq!(s.board[3].hp, 11);
    // Malorne: +1/+1 per 3 Gold spent this game
    let mut s = e.seat("BG25_HERO_105");
    e.ctx().start_turn(&mut s, 6);
    s.board = vec![m("BG32_HERO_001_Buddy", 1)];
    s.gold = 10;
    for _ in 0..3 {
        e.ctx().apply(&mut s, Action::Refresh);
    }
    assert_eq!(s.board[0].atk, 1 + s.stats.gold_spent / 3);
    // Probius makes a Mech Golden
    let mech = (0..db().defs.len() as u16).find(|&c| {
        let d = db().def(c);
        d.pool && d.races & bgsim::cards::race::MECH != 0 && d.golden.is_some() && d.kw & kw::MAGNETIC == 0
    }).unwrap();
    s.board = vec![Minion::new(db(), mech, 5)];
    s.hand = vec![m("BG31_HERO_802_Buddy", 6)];
    e.ctx().apply(&mut s, Action::Magnetize(0, 0));
    assert!(s.board[0].golden, "Probius");
    // Broken Horn: a 6/6 Zerg that doesn't morph
    let mut s = e.seat("BG25_HERO_105");
    s.board = vec![m("BG31_HERO_811_Buddy", 1)];
    s.hand.clear();
    e.ctx().apply(&mut s, Action::Sell(0));
    let z = s.hand.last().unwrap().clone();
    assert!(bgsim::starcraft::morphs(db(), z.card) && z.atk == 6 && z.sd[3] == 1);
    s.board = vec![z];
    e.ctx().start_turn(&mut s, 7);
    assert!(s.fx.disc_mode != bgsim::starcraft::DISC_MORPH || s.discover.is_empty());
}

#[test]
fn combat_buddies() {
    let enemy = || Side::new(vec![wall(90, 0, 1000)], 1);
    // Master Gadrin: the left neighbour gains Health equal to its Attack
    let mut c = Combat::new(db(), Side::new(vec![wall(1, 7, 1), m("BG20_HERO_201_Buddy", 2)], 4), enemy(), 1);
    c.start_of_combat(0);
    assert_eq!(c.sides[0].board[0].hp, 8);
    // Monstrosity gains the Attack of friendly minions that die
    let mut c = Combat::new(db(), Side::new(vec![wall(1, 7, 1), m("BG20_HERO_282_Buddy", 2)], 4), enemy(), 1);
    c.sides[0].board[0].doomed = true;
    c.process_deaths(0);
    assert_eq!(c.sides[0].board[0].atk, 5 + 7);
    // Icesnarl: +3 Health permanently after a friendly kill
    let mut c = Combat::new(db(), Side::new(vec![wall(1, 5, 50), m("BG20_HERO_100_Buddy", 2)], 4), Side::new(vec![wall(90, 0, 1)], 1), 1);
    c.forced_attack(0, 1, 90);
    assert_eq!(c.sides[0].board[1].hp, 2 + 3);
    assert!(c.sides[0].gains.perm.iter().any(|p| p.0 == 2));
    // Mawsworn Soulkeeper summons 2 Undead
    let mut c = Combat::new(db(), Side::new(vec![m("TB_BaconShop_HERO_702_Buddy", 1)], 4), enemy(), 1);
    c.sides[0].board[0].doomed = true;
    c.process_deaths(0);
    assert_eq!(c.sides[0].board.iter().filter(|x| x.alive()).count(), 2);
    // Wandering Treant: a friendly Taunt attacked gives +1/+1 permanently
    let mut t = wall(1, 0, 50);
    t.kw = kw::TAUNT;
    let mut c = Combat::new(db(), Side::new(vec![t, m("TB_BaconShop_HERO_95_Buddy", 2)], 4), Side::new(vec![wall(90, 1, 100)], 1), 1);
    c.forced_attack(1, 90, 1);
    assert_eq!(c.sides[0].board[1].atk, 3 + 1);
}

#[test]
fn lobbies_with_etc() {
    let mut buddies_seen = 0;
    for seed in 0..30u64 {
        for duos in [true, false] {
            let mut g = Game::new(db(), duos, seed);
            let picks: Vec<u16> = (0..g.seats.len()).map(|_| db().id("BG25_HERO_105")).collect();
            g.set_heroes(&picks);
            let mut bots: Vec<Box<dyn bgsim::game::Bot>> = (0..g.seats.len()).map(|i| if i % 4 < 2 {
                Box::new(bgsim::bots::CurveBot::standard()) as Box<dyn bgsim::game::Bot>
            } else {
                Box::new(bgsim::bots::RandomBot::new(seed * 13 + i as u64)) as Box<dyn bgsim::game::Bot>
            }).collect();
            while !g.over() && g.turn < bgsim::game::MAX_TURNS {
                g.play_turn(&mut bots);
                g.check().unwrap_or_else(|e| panic!("seed {seed} duos {duos} turn {}: {e}", g.turn));
                buddies_seen += g.seats.iter().flat_map(|s| s.board.iter()).filter(|m| buddies::is_buddy(db(), m.card)).count();
            }
        }
    }
    assert!(buddies_seen > 500, "Buddies on boards (summed over turns): {buddies_seen}");
}
