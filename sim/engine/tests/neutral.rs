//! Minions with no tribe: Brann Bronzebeard, Drakkari Enchanter, Balinda Stonehearth,
//! Battlecries (Reef Explorer, Iron Groundskeeper, Disguised Graverobber, Rodeo Performer,
//! Intrepid Botanist, Hog Watcher, Orc-estra Conductor), Activates (Decoy Conjurer, Temple
//! Keeper), Tortollan Blue Shell, Obsessive Artisan, Eclectic Musician, Mantid King, Well
//! Wisher, and combat (Sin'dorei Straight Shot, Heroic Underdog, Kangor's Apprentice, Free
//! Travel Winner).

use bgsim::cards::{kw, race, CardType};
use bgsim::combat::{Combat, Side};
use bgsim::rng::Rng;
use bgsim::shop::{Action, Pool, Seat, ShopCtx};
use bgsim::shopfx::ToPartner;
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

fn seat(gold: i32) -> Seat {
    let mut s = Seat::new(0, true);
    s.tier = 6;
    s.gold = gold;
    s
}

fn count(s: &Seat, id: &str) -> usize {
    s.hand.iter().filter(|x| x.card == db().id(id)).count()
}

#[test]
fn brann_and_drakkari() {
    let mut e = Env::new();
    // Brann: Hog Watcher's Battlecry twice; a golden Brann three times
    let mut s = seat(10);
    s.board = vec![m("BG_LOE_077", 1)];
    s.hand = vec![m("BG33_888", 2)];
    e.ctx().apply(&mut s, Action::Play(0, 1));
    assert_eq!(count(&s, "BG20_GEM_DivineShield"), 2);
    let mut s = seat(10);
    s.board = vec![m("TB_BaconUps_045", 1), m("BG_LOE_077", 3)];
    s.hand = vec![m("BG27_000", 2)];
    e.ctx().apply(&mut s, Action::Play(0, 0));
    assert_eq!(count(&s, "BG28_503"), 6, "Groundskeeper: 2 Fortify × 3");
    // Drakkari: Eclectic Musician twice (+4/+3, then improved +8/+6)
    let mut s = seat(0);
    s.board = vec![m("BG26_ICC_901", 1), m("BG37_318", 2), m("BG19_010", 3)];
    e.ctx().apply(&mut s, Action::EndTurn);
    assert_eq!((s.board[2].atk, s.board[2].hp), (3 + 12, 2 + 9));
    assert_eq!((s.board[1].sd[0], s.board[1].sd[1]), (12, 9));
}

#[test]
fn battlecries() {
    let mut e = Env::new();
    // Reef Explorer: no Beasts offered when you have one
    let mut s = seat(10);
    s.board = vec![m("BG19_010", 1)];
    s.hand = vec![m("BG23_016", 2)];
    e.ctx().apply(&mut s, Action::Play(0, 1));
    assert_eq!(s.discover.len(), 3);
    assert!(s.discover.iter().all(|&c| db().def(c).races & race::BEAST == 0 && db().def(c).races != 0));
    // Rodeo Performer: a Tavern spell Discover
    let mut s = seat(10);
    s.hand = vec![m("BG28_550", 2)];
    e.ctx().apply(&mut s, Action::Play(0, 0));
    assert_eq!(s.discover.len(), 3);
    assert!(s.discover.iter().all(|&c| db().def(c).ctype == CardType::Spell));
    e.ctx().apply(&mut s, Action::Discover(0));
    assert_eq!(s.hand.len(), 1);
    // Disguised Graverobber: destroys the Undead, gets a plain copy
    let mut s = seat(10);
    let mut gargoyle = m("BG37_041", 1);
    gargoyle.buff(5, 5);
    s.board = vec![gargoyle];
    s.hand = vec![m("BG28_303", 2)];
    e.ctx().apply(&mut s, Action::Play(0, 1));
    assert_eq!(s.board.len(), 1);
    let copy = s.hand.iter().find(|x| x.card == db().id("BG37_041")).expect("a copy");
    assert_eq!(copy.atk, 3, "plain copy");
    // Intrepid Botanist: Tavern spells +2 Attack (the smaller bonus)
    let mut s = seat(10);
    s.fx.spell_hp = 1;
    s.hand = vec![m("BG32_237", 2)];
    e.ctx().apply(&mut s, Action::Play(0, 0));
    assert_eq!((s.fx.spell_atk, s.fx.spell_hp), (2, 1));
    // Orc-estra Conductor: +2/+2, the next one +4/+4; the teammate hears of it
    let mut s = seat(10);
    s.board = vec![m("BG19_010", 1)];
    s.hand = vec![m("BGDUO_119", 2), m("BGDUO_119", 3)];
    let out = e.ctx().apply(&mut s, Action::Play(0, 1));
    assert!(out.iter().any(|x| matches!(x, ToPartner::Orcestra)));
    e.ctx().apply(&mut s, Action::Play(0, 2));
    assert_eq!(s.fx.orcestras, 2);
    // both went on the strongest other minion: the Rat (3/2 → 5/4 → 9/8)
    assert_eq!((s.board[0].atk, s.board[0].hp), (9, 8));
    assert_eq!((s.board[1].atk, s.board[1].hp), (4, 4));
}

#[test]
fn shop_minions() {
    let mut e = Env::new();
    // Tortollan Blue Shell: 5 Gold after a loss, 1 otherwise
    let mut s = seat(0);
    s.board = vec![m("BG24_018", 1), m("BG24_018", 2)];
    s.fx.last_result = -1;
    e.ctx().apply(&mut s, Action::Sell(0));
    assert_eq!(s.gold, 5);
    s.fx.last_result = 1;
    e.ctx().apply(&mut s, Action::Sell(0));
    assert_eq!(s.gold, 6);
    // Decoy Conjurer: 2 Gold, the highest-Attack Tavern minion to the hand
    let mut s = seat(2);
    s.board = vec![m("BG36_354", 1)];
    s.shop = vec![db().id("BG25_001"), db().id("BG19_010"), db().id("BG_BOT_911")];
    e.ctx().apply(&mut s, Action::Activate(0, 0));
    assert_eq!(s.gold, 0);
    assert_eq!(count(&s, "BG19_010"), 1);
    assert_eq!(s.shop.len(), 2);
    // Temple Keeper: 2 Bonus Keywords until next turn
    let mut s = seat(0);
    s.board = vec![m("BG37_312", 1), m("BG19_010", 2)];
    e.ctx().apply(&mut s, Action::Activate(0, 1));
    assert_eq!(s.board[1].temp.count_ones(), 2);
    // Obsessive Artisan: 5 buys → Discover a Tier 4 minion
    let mut s = seat(20);
    s.board = vec![m("BG37_001", 1)];
    for _ in 0..5 {
        s.shop = vec![db().id("BG25_001")];
        e.ctx().apply(&mut s, Action::Buy(0));
    }
    assert_eq!(s.discover.len(), 3);
    assert!(s.discover.iter().all(|&c| db().def(c).tier == 4));
    // Balinda: a Banana on a minion twice
    let mut s = seat(0);
    s.board = vec![m("BG35_883", 1), m("BG19_010", 2)];
    s.hand = vec![m("BG28_897", 3)];
    e.ctx().apply(&mut s, Action::Play(0, 1));
    assert_eq!((s.board[1].atk, s.board[1].hp), (3 + 4, 2 + 4));
}

#[test]
fn passes() {
    let mut e = Env::new();
    // Mantid King: one of Venomous / Taunt / Divine Shield it lacks... it has all three
    let mut s = seat(0);
    s.board = vec![m("BGDUO31_212", 1)];
    s.board[0].kw &= !kw::TAUNT;
    bgsim::shopfx::team_passed(db(), &mut s, &mut Rng::new(1));
    assert!(s.board[0].has(kw::TAUNT) && s.board[0].temp & kw::TAUNT != 0);
    // Well Wisher: Well Wishes each turn; it Passes a minion and goes at the end of turn
    let mut s = seat(0);
    s.board = vec![m("BGDUO_120", 1), m("BG19_010", 2)];
    e.ctx().start_of_turn(&mut s);
    assert_eq!(count(&s, "BGDUO_120t"), 1);
    let mut legal = Vec::new();
    e.ctx().legal(&s, true, &mut legal);
    assert!(legal.contains(&Action::Play(0, 1)) && !legal.contains(&Action::Play(0, 0)));
    let out = e.ctx().apply(&mut s, Action::Play(0, 1));
    assert!(out.iter().any(|x| matches!(x, ToPartner::Pass(p) if p.card == db().id("BG19_010"))));
    assert_eq!(s.board.len(), 1);
    e.ctx().start_of_turn(&mut s);
    e.ctx().apply(&mut s, Action::EndTurn);
    assert_eq!(count(&s, "BGDUO_120t"), 0);
}

#[test]
fn combat_minions() {
    let big = || {
        let mut x = m("BG25_001", 50);
        x.atk = 1;
        x.hp = 100;
        x.max_hp = 100;
        x
    };
    // Sin'dorei Straight Shot: the target loses Taunt and Reborn
    let mut c = Combat::new(db(), Side::new(vec![m("BG25_016", 1)], 1), Side::new(vec![big()], 1), 1);
    assert!(c.forced_attack(0, 1, 50));
    assert!(!c.sides[1].board[0].has(kw::TAUNT) && !c.sides[1].board[0].has(kw::REBORN));
    // Heroic Underdog: gains the target's Attack before hitting
    let mut t = big();
    t.atk = 7;
    let mut c = Combat::new(db(), Side::new(vec![m("BG34_604", 1)], 1), Side::new(vec![t], 1), 1);
    c.forced_attack(0, 1, 50);
    assert_eq!(c.sides[0].board[0].atk, 1 + 7);
    // Kangor's Apprentice: the Mech that died comes back plain
    let mut mech = m("BG_BOT_911", 1);
    mech.buff(9, 9);
    let mut c = Combat::new(db(), Side::new(vec![mech, m("BGS_012", 2)], 1), Side::new(vec![], 1), 1);
    c.sides[0].board[0].doomed = true;
    c.sides[0].board[1].doomed = true;
    c.process_deaths(0);
    let b = &c.sides[0].board;
    assert_eq!(b.len(), 1);
    assert_eq!((b[0].card, b[0].atk), (db().id("BG_BOT_911"), 2));
    // Free Travel Winner: survived → a Triple Reward, mission done
    let mut c = Combat::new(db(), Side::new(vec![m("BG30_103", 7)], 1), Side::new(vec![], 1), 1);
    c.end_of_combat(0);
    let g = &c.sides[0].gains;
    assert_eq!(g.cards, [db().id("TB_BaconShop_Triples_01")]);
    assert_eq!(g.sd[0].0, 7);
    assert_eq!(g.sd[0].1[3], 1);
}

#[test]
fn triple_reward_card() {
    let mut e = Env::new();
    let mut s = seat(0);
    s.tier = 3;
    s.hand = vec![m("TB_BaconShop_Triples_01", 1)];
    e.ctx().apply(&mut s, Action::Play(0, 0));
    assert_eq!(s.discover.len(), 3);
    assert!(s.discover.iter().all(|&c| db().def(c).tier == 4));
}
