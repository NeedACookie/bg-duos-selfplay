//! Darkmoon Prizes (`src/darkmoon.rs`) and their sources.

use bgsim::cards::kw;
use bgsim::darkmoon::{self, DISC_PRIZE};
use bgsim::game::Game;
use bgsim::rng::Rng;
use bgsim::shop::{Action, Pool, Seat, ShopCtx, HAND_MAX};
use bgsim::spells::Sp;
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
    fn seat(&mut self) -> Seat {
        let mut s = Seat::new(0, true);
        s.tier = 4;
        s.turn = 8;
        s.gold = 5;
        s
    }
}

fn m(id: &str, eid: u32) -> Minion {
    Minion::new(db(), db().id(id), eid)
}

/// Put prize `id` in the hand and cast it on board slot `t`.
fn cast(e: &mut Env, s: &mut Seat, id: &str, t: u8) {
    e.eid += 1;
    s.hand.push(m(id, e.eid));
    let h = (s.hand.len() - 1) as u8;
    e.ctx().apply(s, Action::Play(h, t));
}

#[test]
fn every_prize_is_modelled() {
    let mut n = 0;
    for t in 1..=4u8 {
        let p = darkmoon::prizes(db(), t);
        assert!(p.len() >= 7, "tier {t}: {}", p.len());
        n += p.len();
    }
    // all 33 BGS_Treasures spells with a Prize Tier (Big Banana, _000, has none in the
    // card data: a Banana token, not a Prize)
    let all = (0..db().defs.len() as u16).filter(|&c| {
        let d = db().def(c);
        d.id.starts_with("BGS_Treasures_") && d.id != "BGS_Treasures_000" && d.tier >= 1 && d.tier <= 4 && d.ctype == bgsim::cards::CardType::Spell
    }).count();
    assert_eq!(n, all);
    for t in 1..=4u8 {
        for c in darkmoon::prizes(db(), t) {
            assert!(!bgsim::spells::gives_stats(db().def(c)), "{} is not a Tavern spell", db().def(c).id);
        }
    }
}

#[test]
fn prizes_do_what_they_say() {
    let mut e = Env::new();
    // Pocket Change: 2 Tavern Coins
    let mut s = e.seat();
    cast(&mut e, &mut s, "BGS_Treasures_001", 0);
    assert_eq!(s.hand.len(), 2);
    // I'm Still Just a Rat in a Cage: +2 Attack, then double
    let mut s = e.seat();
    s.board = vec![m("BG19_010", 1)];
    cast(&mut e, &mut s, "BGS_Treasures_018", 0);
    assert_eq!(s.board[0].atk, (3 + 2) * 2);
    // The Bouncer: Taunt, Health doubled
    let mut s = e.seat();
    s.board = vec![m("BG19_010", 1)];
    cast(&mut e, &mut s, "BGS_Treasures_026", 0);
    assert!(s.board[0].has(kw::TAUNT));
    assert_eq!(s.board[0].hp, 4);
    // Give a Dog a Bone: Divine Shield, Windfury, +15/+15 (no Tavern-spell bonus)
    let mut s = e.seat();
    s.fx.spell_atk = 5;
    s.board = vec![m("BG19_010", 1)];
    cast(&mut e, &mut s, "BGS_Treasures_028", 0);
    assert_eq!((s.board[0].atk, s.board[0].hp), (18, 17));
    assert!(s.board[0].has(kw::DIVINE_SHIELD) && s.board[0].has(kw::WINDFURY));
    // Raise the Stakes: Golden, back to the hand
    let mut s = e.seat();
    s.board = vec![m("BG19_010", 1)];
    cast(&mut e, &mut s, "BGS_Treasures_016", 0);
    assert!(s.board.is_empty());
    assert!(s.hand[0].golden);
    // Repeat Customer: back to the hand with +6/+6
    let mut s = e.seat();
    s.board = vec![m("BG19_010", 1)];
    cast(&mut e, &mut s, "BGS_Treasures_034", 0);
    assert_eq!((s.hand[0].atk, s.hand[0].hp), (9, 8));
    // Fresh Tab: 12 Gold
    let mut s = e.seat();
    cast(&mut e, &mut s, "BGS_Treasures_025", 0);
    assert_eq!(s.gold, 17);
    // The Unlimited Coin: 1 Gold, back at the end of the turn
    let mut s = e.seat();
    cast(&mut e, &mut s, "BGS_Treasures_014", 0);
    assert_eq!(s.gold, 6);
    e.ctx().end_of_turn(&mut s);
    assert_eq!(db().def(s.hand[0].card).id, "BGS_Treasures_014");
    // B.A.N.A.N.A.S.: a full hand of Bananas
    let mut s = e.seat();
    cast(&mut e, &mut s, "BGS_Treasures_019", 0);
    assert_eq!(s.hand.len(), HAND_MAX);
    // Friends and Family Discount: Tavern minions cost 2
    let mut s = e.seat();
    e.ctx().refill(&mut s);
    cast(&mut e, &mut s, "BGS_Treasures_022", 0);
    assert_eq!(e.ctx().price_at(&s, 0), 2);
    // Open Bar: 5 free Refreshes now and every turn
    let mut s = e.seat();
    cast(&mut e, &mut s, "BGS_Treasures_023", 0);
    assert_eq!(s.fx.free_refreshes, 5);
    s.fx.free_refreshes = 0;
    e.ctx().start_turn(&mut s, 9);
    assert!(s.fx.free_refreshes >= 5);
    // Top Shelf: a minion from one Tier higher
    let mut s = e.seat();
    cast(&mut e, &mut s, "BGS_Treasures_020", 0);
    assert!(!s.discover.is_empty());
    assert!(s.discover.iter().all(|&c| db().def(c).tier == 5));
    // Big Winner: one Prize from each of Tiers 1, 2, 3, one after another
    let mut s = e.seat();
    cast(&mut e, &mut s, "BGS_Treasures_032", 0);
    for t in 1..=3u8 {
        assert_eq!(s.fx.disc_mode, DISC_PRIZE);
        assert!(s.discover.iter().all(|&c| db().def(c).tier == t), "tier {t}");
        e.ctx().apply(&mut s, Action::Discover(0));
    }
    assert!(s.discover.is_empty());
    assert_eq!(s.hand.len(), 3);
    assert!(s.hand.iter().all(|x| matches!(db().def(x.card).spell, Sp::Prize(_) | Sp::EvolvingTavern | Sp::BigBrannPlay)));
}

#[test]
fn prize_sources() {
    let mut e = Env::new();
    // Tickatus: a Prize every 4 turns, Prize Tier rising
    let mut s = Seat::new(0, true);
    e.ctx().set_hero(&mut s, db().id("TB_BaconShop_HERO_94"));
    e.ctx().start_turn(&mut s, 3);
    assert!(s.discover.is_empty());
    e.ctx().start_turn(&mut s, 8);
    assert_eq!(s.fx.disc_mode, DISC_PRIZE);
    assert!(s.discover.iter().all(|&c| db().def(c).tier == 2));
    // Timewarped Tickatus: Activate (3) for a Tier 3 Prize
    let mut s = e.seat();
    s.board = vec![m("BG37_Giant_897", 1)];
    e.ctx().apply(&mut s, Action::Activate(0, 0));
    assert_eq!(s.gold, 2);
    assert!(!s.discover.is_empty() && s.discover.iter().all(|&c| db().def(c).tier == 3));
    // Silas: 3 Tickets → Discover a minion of your Tier
    let mut s = Seat::new(0, true);
    e.ctx().set_hero(&mut s, db().id("TB_BaconShop_HERO_90"));
    s.tier = 3;
    for turn in 1..=12 {
        e.ctx().start_turn(&mut s, turn);
        s.gold = 10;
        let c = s.hero.kept[0];
        let i = s.shop.iter().position(|&x| x == c).unwrap();
        s.hand.clear();
        e.ctx().apply(&mut s, Action::Buy(i as u8));
        if !s.discover.is_empty() {
            assert_eq!(turn, 3);
            assert!(s.discover.iter().all(|&c| db().def(c).tier == 3));
            return;
        }
    }
    panic!("no Discover after 3 Tickets");
}

#[test]
fn lobbies_with_tickatus_and_silas() {
    let mut prizes = 0;
    for seed in 0..30u64 {
        for duos in [true, false] {
            let mut g = Game::new(db(), duos, seed);
            let picks: Vec<u16> = (0..g.seats.len()).map(|k| db().id(if k % 2 == 0 { "TB_BaconShop_HERO_94" } else { "TB_BaconShop_HERO_90" })).collect();
            g.set_heroes(&picks);
            let mut bots: Vec<Box<dyn bgsim::game::Bot>> = (0..g.seats.len()).map(|i| if i % 4 < 2 {
                Box::new(bgsim::bots::CurveBot::standard()) as Box<dyn bgsim::game::Bot>
            } else {
                Box::new(bgsim::bots::RandomBot::new(seed * 7 + i as u64)) as Box<dyn bgsim::game::Bot>
            }).collect();
            while !g.over() && g.turn < bgsim::game::MAX_TURNS {
                g.play_turn(&mut bots);
                g.check().unwrap_or_else(|e| panic!("seed {seed} duos {duos} turn {}: {e}", g.turn));
            }
            prizes += g.seats.iter().map(|s| s.stats.spells).sum::<u32>();
        }
    }
    assert!(prizes > 100, "spells cast: {prizes}");
}
