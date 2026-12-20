//! Quilboar / Blood Gems: casting Gems (and their bonus), Geomagus Roogug, Battlecries,
//! Activates (Mangled Bandit, Dauntless Adventurer), end of turn (Earthsong Shaman,
//! Redtusk Thornraiser, Loyal Mobster), Thorn-witch, Bristlethorn, Geopriestess, and
//! combat (Rally, Deathrattles, Bloodsnout Warlord, the Gem bonus as a game gain).

use bgsim::cards::{kw, race};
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

fn gems(s: &Seat) -> usize {
    s.hand.iter().filter(|x| db().def(x.card).id.starts_with("BG20_GEM")).count()
}

#[test]
fn casting_gems() {
    let mut e = Env::new();
    let mut s = seat(10);
    // Razorfen Geomancer: 2 Gems; Moon-Bacon Jazzer: +1 Health; Sanguine Champion +1/+1
    s.hand = vec![m("BG20_100", 1), m("BG26_159", 2), m("BG23_017", 3)];
    e.ctx().apply(&mut s, Action::Play(0, 0));
    e.ctx().apply(&mut s, Action::Play(0, 1));
    e.ctx().apply(&mut s, Action::Play(0, 2));
    assert_eq!(gems(&s), 2);
    assert_eq!((s.fx.gem_atk, s.fx.gem_hp), (1, 2));
    // a Gem now gives +2/+3; the Taunt Gem gives a Quilboar Taunt
    e.ctx().apply(&mut s, Action::Play(0, 0));
    assert_eq!((s.board[0].atk, s.board[0].hp), (2 + 2, 1 + 3));
    s.hand.push(m("BG20_GEM_Taunt", 9));
    let n = s.hand.len() - 1;
    e.ctx().apply(&mut s, Action::Play(n as u8, 1));
    assert!(s.board[1].has(kw::TAUNT));
    assert_eq!(s.fx.spells_cast, 0, "Blood Gems aren't Tavern spells");
    // Geomagus Roogug passes each Gem on
    let mut s = seat(10);
    s.board = vec![m("BG28_583", 1), m("BG26_146", 2)];
    let a0 = s.board[1].atk;
    s.hand = vec![m("BG20_GEM", 3)];
    e.ctx().apply(&mut s, Action::Play(0, 0));
    assert_eq!(s.board[0].atk, 4 + 1);
    assert_eq!(s.board[1].atk, a0 + 1);
}

#[test]
fn activates_and_turns() {
    let mut e = Env::new();
    // Mangled Bandit: discard a card for 3 Gems
    let mut s = seat(10);
    s.board = vec![m("BG28_582", 1)];
    s.hand = vec![m("BG26_146", 2)];
    e.ctx().apply(&mut s, Action::Activate(0, 0));
    assert_eq!(gems(&s), 3);
    assert_eq!(s.hand.len(), 3);
    // Dauntless Adventurer: 2 Gems + 1 per different Bonus Keyword (Taunt here)
    let mut s = seat(10);
    let mut t = m("BG26_146", 2);
    t.kw |= kw::TAUNT;
    let a0 = t.atk;
    s.board = vec![m("BG37_035", 1), t];
    e.ctx().apply(&mut s, Action::Activate(0, 1));
    assert_eq!(s.gold, 9);
    assert_eq!(s.board[1].atk, a0 + 3);
    // Earthsong Shaman: Windfury → 2 Gems on each other minion; Thornraiser; Mobster
    let mut s = seat(0);
    s.board = vec![m("BG35_431", 1), m("BG26_146", 2), m("BG35_433", 3), m("BGDUO31_202", 4)];
    let a0 = s.board[1].atk;
    let out = e.ctx().apply(&mut s, Action::EndTurn);
    assert_eq!(s.board[1].atk, a0 + 2);
    assert_eq!(db().def(s.hand[0].card).id, "BG20_GEM_Reborn");
    assert!(out.iter().any(|x| matches!(x, ToPartner::Gems(1, 1, 1))));
}

#[test]
fn thorn_witch_bristlethorn_geopriestess() {
    let mut e = Env::new();
    // Thorn-witch: after 8 spells cast on it, Gems +2/+2
    let mut s = seat(10);
    s.board = vec![m("BG37_037", 1)];
    for i in 0..8 {
        s.hand = vec![m("BG20_GEM", 10 + i)];
        e.ctx().apply(&mut s, Action::Play(0, 0));
    }
    assert_eq!((s.fx.gem_atk, s.fx.gem_hp), (2, 2));
    // Bristlethorn: a temporary Bonus Keyword after 5 Gold
    let mut s = seat(10);
    s.board = vec![m("BG37_038", 1)];
    s.shop = vec![db().id("BG26_146"), db().id("BG26_146")];
    e.ctx().apply(&mut s, Action::Buy(0));
    e.ctx().apply(&mut s, Action::Buy(0));
    assert_ne!(s.board[0].temp, 0);
    // Geopriestess: a Bonus Keyword gained → 2 Gems on the other minions
    let mut s = seat(10);
    s.board = vec![m("BG37_034", 1), m("BG26_146", 2)];
    let a0 = s.board[1].atk;
    e.ctx().kw_gained(&mut s, 1);
    assert_eq!(s.board[1].atk, a0 + 2);
    assert_eq!(s.board[0].atk, 6);
}

#[test]
fn combat_gems() {
    let mut big = m("BG26_146", 10);
    big.hp = 100;
    big.max_hp = 100;
    // Tusked Camper (Rally: a Gem on itself) with a Bloodsnout Warlord (3 Gems on all)
    let mut a = Side::new(vec![m("BG33_886", 1), m("BG33_884", 2)], 1);
    a.bonus.gem_atk = 1;
    let mut c = Combat::new(db(), a, Side::new(vec![big.clone()], 1), 1);
    c.forced_attack(0, 1, 10);
    let b = &c.sides[0].board;
    assert_eq!(b[1].atk, 5 + 3 * 2, "Warlord: 3 Gems of 2/1");
    // Roadboar Rally, Sanguine Refiner Rally (Gem bonus as a game gain)
    let mut c = Combat::new(db(), Side::new(vec![m("BG20_101", 1), m("BG33_885", 2)], 1), Side::new(vec![big.clone()], 1), 1);
    c.forced_attack(0, 1, 10);
    c.forced_attack(0, 2, 10);
    assert_eq!(c.sides[0].gains.cards, [db().id("BG20_GEM")]);
    assert_eq!(c.sides[0].gains.gem, (1, 1));
    assert_eq!(c.sides[0].bonus.gem_atk, 1);
    // Razorfen Vineweaver keeps its Gems
    let mut c = Combat::new(db(), Side::new(vec![m("BG33_883", 1)], 1), Side::new(vec![big], 1), 1);
    c.forced_attack(0, 1, 10);
    assert_eq!(c.sides[0].gains.perm, [(1, 4, 4)]);
    // Deathrattles: Prickly Piper, Three Lil' Quilboar, Bristleback Bully, Generous Geomancer
    let board = vec![m("BG26_160", 1), m("BG26_867", 2), m("BG35_432", 3), m("BGDUO_111", 4), m("BG20_101", 5)];
    let mut c = Combat::new(db(), Side::new(board, 1), Side::new(vec![], 1), 1);
    for i in 0..4 {
        c.sides[0].board[i].doomed = true;
    }
    c.process_deaths(0);
    let g = &c.sides[0].gains;
    assert_eq!(g.gem, (1, 0));
    assert_eq!(c.sides[0].board[0].atk, 2 + 3 * 2, "3 Gems of 2/1 on the Roadboar");
    assert_eq!(g.cards, [db().id("BG20_GEM_Taunt"), db().id("BG20_GEM")]);
    assert_eq!(g.partner_cards, [db().id("BG20_GEM")]);
    assert!(db().def(c.sides[0].board[0].card).races & race::QUILBOAR != 0);
}
