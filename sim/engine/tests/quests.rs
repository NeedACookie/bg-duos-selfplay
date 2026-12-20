//! Quests and Quest Rewards (`src/quests.rs`).

use bgsim::combat::{Combat, Side};
use bgsim::game::{Game, Warband};
use bgsim::heroes::Hp;
use bgsim::quests::{self, Rw, DISC_QUEST, QUESTS, REWARDS};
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
        Env { pool: Pool::new(db(), true, u16::MAX), rng: Rng::new(3), eid: 1000 }
    }
    fn ctx(&mut self) -> ShopCtx<'_> {
        ShopCtx::new(db(), &mut self.pool, &mut self.rng, &mut self.eid, true)
    }
    fn seat(&mut self, hero: &str) -> Seat {
        let mut s = Seat::new(0, true);
        s.tier = 3;
        s.turn = 5;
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
fn cards_exist() {
    assert_eq!(db().def(db().id("BG24_HERO_100p")).hp_fx, Hp::Denathrius);
    for (id, _, t) in QUESTS {
        assert!(db().id(id) != 0, "{id}");
        assert!(t > 0);
    }
    for (id, _) in REWARDS {
        assert!(db().id(id) != 0, "{id}");
    }
}

#[test]
fn denathrius_picks_a_quest_and_completes_it() {
    let mut e = Env::new();
    let mut s = e.seat("BG24_HERO_100");
    assert_eq!(s.fx.disc_mode, DISC_QUEST);
    assert_eq!((s.discover.len(), s.qs.offer.len()), (2, 2));
    let q = s.discover[1];
    e.ctx().apply(&mut s, Action::Discover(1));
    assert_eq!(s.qs.quest, q);
    assert!(s.qs.total > 0);

    // Invite the Guests (buy 6 minions) for Staff of Origination
    s.qs.quest = db().id("BG24_Quest_313");
    s.qs.reward = db().id("BG24_Reward_312");
    s.qs.total = 6;
    s.qs.progress = 0;
    e.ctx().start_turn(&mut s, 6);
    for _ in 0..6 {
        s.gold = 10;
        s.hand.clear();
        if bgsim::spells::shop_minions(db(), &s) == 0 {
            e.ctx().refill(&mut s);
        }
        e.ctx().apply(&mut s, Action::Buy(0));
    }
    assert!(s.qs.has(Rw::Staff), "reward after 6 buys (progress {})", s.qs.progress);
    assert_eq!(s.qs.quest, 0);
    // Staff: +12/+12 at Start of Combat
    s.board = vec![wall(1, 1, 1)];
    let w = Warband::of(db(), &s);
    let mut c = Combat::new(db(), w.side(), Side::new(vec![wall(90, 0, 100)], 1), 1);
    c.start_of_combat(0);
    assert_eq!((c.sides[0].board[0].atk, c.sides[0].board[0].hp), (13, 13));
}

#[test]
fn shop_rewards() {
    let mut e = Env::new();
    let mut s = e.seat("BG24_HERO_100");
    s.discover.clear();
    s.qs.rewards = vec![(Rw::Vault, 1), (Rw::Tome, 0), (Rw::CookedBook, 2), (Rw::Henchmen, 0)];
    e.ctx().start_turn(&mut s, 6);
    let g = s.gold;
    e.ctx().start_turn(&mut s, 7);
    assert_eq!(s.gold, s.max_gold + 2, "Vault: 1 Gold, then 2 (start gold {g})");
    let c = s.shop[0];
    assert_eq!(e.ctx().price(&s, c), 2, "Bloodsoaked Tome");
    s.hand.clear();
    let want = db().def(c).atk + s.shop_buff[0].0 + 2;
    e.ctx().apply(&mut s, Action::Buy(0));
    let x = s.hand.last().unwrap();
    assert_eq!(x.atk, want, "Cooked Book +2/+2");
    s.board = vec![m("BG25_001", 1)];
    let hp = s.board[0].hp;
    e.ctx().end_of_turn(&mut s);
    assert_eq!(s.board[0].hp, hp + 3, "Tiny Henchmen");
}

#[test]
fn combat_rewards() {
    let mut e = Env::new();
    let mut s = e.seat("BG24_HERO_100");
    s.discover.clear();
    // Volatile Venom: +7/+7, the attacker dies after attacking
    s.qs.rewards = vec![(Rw::Venom, 0)];
    s.board = vec![wall(1, 1, 50)];
    let w = Warband::of(db(), &s);
    assert_eq!(w.board[0].atk, 8);
    let mut c = Combat::new(db(), w.side(), Side::new(vec![wall(90, 0, 100)], 1), 1);
    c.forced_attack(0, 1, 90);
    assert!(c.sides[0].board.iter().all(|x| x.eid != 1 || !x.alive()));
    // Evil Twin: a copy of the highest-Health minion
    s.qs.rewards = vec![(Rw::EvilTwin, 0)];
    s.board = vec![wall(1, 1, 5), wall(2, 1, 9)];
    let w = Warband::of(db(), &s);
    let mut c = Combat::new(db(), w.side(), Side::new(vec![wall(90, 0, 100)], 1), 1);
    c.start_of_combat(0);
    assert_eq!(c.sides[0].board.len(), 3);
    assert_eq!(c.sides[0].board[2].hp, 9);
    // Smoking Gun and Stolen Gold
    s.qs.rewards = vec![(Rw::SmokingGun, 0), (Rw::StolenGold, 0)];
    s.board = vec![m("BG25_001", 1), m("BG25_001", 2), m("BG25_001", 3)];
    let w = Warband::of(db(), &s);
    assert!(w.board[0].golden && !w.board[1].golden && w.board[2].golden);
    let base = db().def(db().id("BG25_001")).atk;
    assert_eq!(w.board[1].atk, base + 4);
    assert_eq!(w.board[0].atk, 2 * base + 4);
    // combat counters reach the Quest: Crack the Case (attacks)
    s.qs.rewards.clear();
    s.qs.quest = db().id("BG24_Quest_352");
    s.qs.reward = db().id("BG24_Reward_361");
    s.qs.total = 2;
    let mut g = bgsim::combat::Gains::default();
    g.attacks = 2;
    e.ctx().take_gains(&mut s, &g);
    assert!(s.qs.has(Rw::Vault));
}

#[test]
fn lobbies_with_denathrius() {
    let mut earned = 0;
    for seed in 0..30u64 {
        for duos in [true, false] {
            let mut g = Game::new(db(), duos, seed);
            let picks: Vec<u16> = (0..g.seats.len()).map(|_| db().id("BG24_HERO_100")).collect();
            g.set_heroes(&picks);
            let mut bots: Vec<Box<dyn bgsim::game::Bot>> = (0..g.seats.len()).map(|i| if i % 4 < 2 {
                Box::new(bgsim::bots::CurveBot::standard()) as Box<dyn bgsim::game::Bot>
            } else {
                Box::new(bgsim::bots::RandomBot::new(seed * 13 + i as u64)) as Box<dyn bgsim::game::Bot>
            }).collect();
            while !g.over() && g.turn < bgsim::game::MAX_TURNS {
                g.play_turn(&mut bots);
                g.check().unwrap_or_else(|e| panic!("seed {seed} duos {duos} turn {}: {e}", g.turn));
            }
            earned += g.seats.iter().filter(|s| !s.qs.rewards.is_empty()).count();
        }
    }
    let _ = quests::reward_value(Rw::Staff);
    assert!(earned > 60, "seats that earned a Reward: {earned}");
}
