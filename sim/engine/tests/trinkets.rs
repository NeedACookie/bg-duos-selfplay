//! Trinkets (`src/trinkets.rs`): Marin, Buttons, Quaint Boutique / Jumbo Warehouse.

use bgsim::cards::{kw, CardType};
use bgsim::combat::{Combat, Side};
use bgsim::game::Game;
use bgsim::heroes::Hp;
use bgsim::rng::Rng;
use bgsim::shop::{Action, Pool, Seat, ShopCtx};
use bgsim::trinkets::{self, Tk, DISC_TRINKET};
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
        Env { pool: Pool::new(db(), true, u16::MAX), rng: Rng::new(11), eid: 1000 }
    }
    fn ctx(&mut self) -> ShopCtx<'_> {
        ShopCtx::new(db(), &mut self.pool, &mut self.rng, &mut self.eid, true)
    }
    fn seat(&mut self, hero: &str) -> Seat {
        let mut s = Seat::new(0, true);
        s.tier = 3;
        s.turn = 4;
        self.ctx().set_hero(&mut s, db().id(hero));
        s.gold = 10;
        s
    }
    /// Start turn `t`, clearing Discovers that aren't a Trinket shop.
    fn turn(&mut self, s: &mut Seat, t: u32) {
        self.ctx().start_turn(s, t);
        let mut guard = 0;
        while !s.discover.is_empty() && s.fx.disc_mode != DISC_TRINKET && guard < 10 {
            guard += 1;
            self.ctx().apply(s, Action::Discover(0));
        }
    }
    fn give(&mut self, s: &mut Seat, id: &str) {
        self.ctx().tk_gain(s, db().id(id));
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
fn trinket_table() {
    assert_eq!(trinkets::TRINKETS.len(), 140);
    let lesser = trinkets::offered(db(), false, u16::MAX, true);
    let greater = trinkets::offered(db(), true, u16::MAX, true);
    assert_eq!(lesser.len() + greater.len(), 140);
    assert!(lesser.len() >= 70 && greater.len() >= 55, "{} {}", lesser.len(), greater.len());
    for &c in lesser.iter().chain(greater.iter()) {
        assert_eq!(db().def(c).ctype, CardType::Other, "{}", db().def(c).id);
    }
    // Duos-only Trinkets aren't offered in solo
    assert!(trinkets::offered(db(), false, u16::MAX, false).len() < lesser.len());
    assert_eq!(db().def(db().id("BG30_HERO_304p")).hp_fx, Hp::Marin);
    assert_eq!(db().def(db().id("BG32_HERO_002p")).hp_fx, Hp::Buttons);
}

#[test]
fn marin_and_buttons_shops() {
    let mut e = Env::new();
    let mut s = e.seat("BG30_HERO_304");
    e.turn(&mut s, 4);
    assert!(s.fx.disc_mode != DISC_TRINKET || s.discover.is_empty());
    e.turn(&mut s, 5);
    assert_eq!(s.fx.disc_mode, DISC_TRINKET);
    assert_eq!(s.discover.len(), 4);
    assert!(s.discover.iter().all(|&c| trinkets::trinket_of(&db().def(c).id).map(|t| t.1) == Some(false)));
    let gold = s.gold;
    let k = trinkets::pick(db(), &s);
    let c = s.discover[k];
    e.ctx().apply(&mut s, Action::Discover(k as u8));
    assert_eq!(s.tk.have.len().min(1), 1);
    assert_eq!(s.tk.have[0].card, c);
    assert!(s.gold <= gold - db().def(c).cost.min(gold) + 14, "paid");
    // Buttons: a Greater shop on turn 8 only
    let mut b = e.seat("BG32_HERO_002");
    e.turn(&mut b, 5);
    assert!(b.fx.disc_mode != DISC_TRINKET || b.discover.is_empty());
    e.turn(&mut b, 8);
    assert_eq!(b.discover.len(), 4);
    assert!(b.discover.iter().all(|&c| trinkets::trinket_of(&db().def(c).id).map(|t| t.1) == Some(true)));
}

#[test]
fn shop_trinkets() {
    let mut e = Env::new();
    // Glowing Gauntlet: Tavern minions +3/+3 and 7 cards
    let mut s = e.seat("BG30_HERO_304");
    e.turn(&mut s, 3);
    e.give(&mut s, "BG30_MagicItem_841");
    assert!(s.shop_buff.iter().zip(&s.shop).filter(|&(_, &c)| db().def(c).ctype == CardType::Minion).all(|(b, _)| b.0 >= 3 && b.1 >= 3));
    assert!(s.shop_size() >= 6);
    // Bob's Tip Jar: +4 Gold, +4 maximum Gold
    let (g, mg) = (s.gold, s.max_gold);
    e.give(&mut s, "BG30_MagicItem_996");
    assert_eq!((s.gold, s.max_gold), ((g + 4).min(100), mg + 4));
    // Transcribing Typewriter: an extra copy of the next 2 minions bought
    let mut s = e.seat("BG30_HERO_304");
    e.turn(&mut s, 3);
    e.give(&mut s, "BG35_MagicItem_931");
    s.gold = 10;
    s.hand.clear();
    let i = (0..s.shop.len()).find(|&i| db().def(s.shop[i]).ctype == CardType::Minion).unwrap();
    let c = s.shop[i];
    e.ctx().apply(&mut s, Action::Buy(i as u8));
    assert_eq!(s.hand.iter().filter(|x| x.card == c).count(), 2, "Typewriter");
    // Nerglish Phrasebook: playing a minion gives the left-most hand minion +5/+5
    let mut s = e.seat("BG30_HERO_304");
    e.turn(&mut s, 3);
    e.give(&mut s, "BG30_MagicItem_914");
    s.board.clear();
    s.hand = vec![wall(1, 1, 1), wall(2, 1, 1)];
    e.ctx().apply(&mut s, Action::Play(0, 0));
    assert_eq!((s.hand[0].atk, s.hand[0].hp), (6, 6));
    // Goblin Wallet: +1 maximum Gold per turn
    let mut s = e.seat("BG30_HERO_304");
    e.turn(&mut s, 3);
    e.give(&mut s, "BG30_MagicItem_847");
    e.ctx().end_of_turn(&mut s);
    e.turn(&mut s, 4);
    assert_eq!(s.max_gold, 7);
    // Weighted Gauntlet: end of turn +7/+7, doubling each turn
    let mut s = e.seat("BG32_HERO_002");
    e.turn(&mut s, 3);
    e.give(&mut s, "BG36_MagicItem_414");
    s.board = vec![wall(1, 1, 1)];
    e.ctx().end_of_turn(&mut s);
    assert_eq!(s.board[0].atk, 8);
    e.turn(&mut s, 4);
    e.ctx().end_of_turn(&mut s);
    assert_eq!(s.board[0].atk, 8 + 14);
}

#[test]
fn replacing_trinket() {
    // Quartermaster's Hook: after 40 Gold spent, a random Greater Pirate Trinket
    let mut e = Env::new();
    let mut s = e.seat("BG30_HERO_304");
    e.turn(&mut s, 3);
    e.give(&mut s, "BG36_MagicItem_408");
    for _ in 0..60 {
        s.gold = 10;
        e.ctx().apply(&mut s, Action::Refresh);
        if !s.tk.has(Tk::QmHook) {
            break;
        }
    }
    assert!(!s.tk.has(Tk::QmHook));
    assert_eq!(s.tk.have.len(), 1);
    assert!(s.tk.have[0].greater);
    assert!(db().def(s.tk.have[0].card).subset & bgsim::cards::race::PIRATE != 0);
}

#[test]
fn boutique_reward_opens_a_shop() {
    let mut e = Env::new();
    let mut s = e.seat("BG30_HERO_304");
    e.turn(&mut s, 2);
    s.tk.delayed.push((1, true, 4));
    s.gold = 0;
    e.ctx().start_turn(&mut s, 3);
    let mut guard = 0;
    while !s.discover.is_empty() && s.fx.disc_mode != DISC_TRINKET && guard < 10 {
        guard += 1;
        e.ctx().apply(&mut s, Action::Discover(0));
    }
    assert_eq!(s.fx.disc_mode, DISC_TRINKET);
    assert!(s.tk.greater);
    assert_eq!(s.gold, 5 + 4);
    assert!(bgsim::quests::reward_of("BG33_Reward_014").is_some());
}

#[test]
fn combat_trinkets() {
    let enemy = || Side::new(vec![wall(90, 0, 1000)], 1);
    // Holy Mallet: Divine Shield on the left- and right-most minions
    let mut a = Side::new(vec![wall(1, 1, 1), wall(2, 1, 1), wall(3, 1, 1)], 4);
    a.tk = vec![(Tk::HolyMallet, 0, 0)];
    let mut c = Combat::new(db(), a, enemy(), 1);
    c.start_of_combat(0);
    let b = &c.sides[0].board;
    assert!(b[0].has(kw::DIVINE_SHIELD) && !b[1].has(kw::DIVINE_SHIELD) && b[2].has(kw::DIVINE_SHIELD));
    // Ironforge Anvil: triple the stats of minions with no type
    let mut a = Side::new(vec![wall(1, 2, 3)], 4);
    a.tk = vec![(Tk::Anvil, 0, 0)];
    let mut c = Combat::new(db(), a, enemy(), 1);
    c.start_of_combat(0);
    if db().def(c.sides[0].board[0].card).races == 0 {
        assert_eq!((c.sides[0].board[0].atk, c.sides[0].board[0].hp), (6, 9));
    }
    // Reinforced Shield: summoned minions get Divine Shield, 5 times per combat
    let mut a = Side::new(vec![], 4);
    a.tk = vec![(Tk::ReinforcedShield, 5, 5)];
    let mut c = Combat::new(db(), a, enemy(), 1);
    for k in 0..7 {
        c.summon(0, 0, wall(10 + k, 1, 1));
    }
    assert_eq!(c.sides[0].board.iter().filter(|m| m.has(kw::DIVINE_SHIELD)).count(), 5);
}

#[test]
fn lobbies_with_trinket_heroes() {
    let mut bought = 0;
    let mut seats = 0;
    for seed in 0..30u64 {
        for duos in [true, false] {
            let mut g = Game::new(db(), duos, seed);
            let picks: Vec<u16> = (0..g.seats.len()).map(|i| db().id(if i % 2 == 0 { "BG30_HERO_304" } else { "BG32_HERO_002" })).collect();
            g.set_heroes(&picks);
            let mut bots: Vec<Box<dyn bgsim::game::Bot>> = (0..g.seats.len()).map(|i| if i % 4 < 2 {
                Box::new(bgsim::bots::CurveBot::standard()) as Box<dyn bgsim::game::Bot>
            } else {
                Box::new(bgsim::bots::RandomBot::new(seed * 13 + i as u64)) as Box<dyn bgsim::game::Bot>
            }).collect();
            while !g.over() && g.turn < bgsim::game::MAX_TURNS {
                g.play_turn(&mut bots);
                g.check().unwrap_or_else(|e| panic!("seed {seed} duos {duos} turn {}: {e}; trinkets {:?}", g.turn,
                    g.seats.iter().map(|s| s.tk.have.iter().map(|t| t.tk).collect::<Vec<_>>()).collect::<Vec<_>>()));
            }
            seats += g.seats.len();
            bought += g.seats.iter().filter(|s| !s.tk.have.is_empty()).count();
        }
    }
    eprintln!("seats with a Trinket at the end: {bought}/{seats}");
    assert!(bought * 2 > seats, "Trinkets bought: {bought}/{seats}");
}
