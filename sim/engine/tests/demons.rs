//! Demon effects: hero damage in the shop (rewinds, Tichondrius, Pain Promoter), Fodder,
//! Malchezaar's Health Refreshes, Ominous Seer, spell triggers (Dream Inquisitor, Batty
//! Terrorguard, Devilish Distractor), Tavern bonuses (Void Pup Trainer, Man'ari
//! Messenger), Imposing Percussionist, Dark Dazzler, and the combat side (Nonchalant
//! Napper, Imp-erial, Deathrattle cards and Fodders).

use bgsim::cards::race;
use bgsim::combat::{Combat, Rand, Side};
use bgsim::rng::Rng;
use bgsim::shop::{Action, Pool, Seat, ShopCtx};
use bgsim::shopfx::{self, ToPartner};
use bgsim::spells::shop_minions;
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

#[test]
fn wrath_weaver_damage_is_rewound_by_soul_rewinder() {
    let mut e = Env::new();
    let mut s = seat(10);
    s.board = vec![m("BGS_004", 1), m("BG26_174", 2), m("BG37_007", 3)]; // Weaver, Rewinder 4/2, Promoter 6/3
    s.hand = vec![m("BG35_150", 4)]; // Laboratory Assistant (a Demon)
    e.ctx().apply(&mut s, Action::Play(0, 3));
    assert_eq!(s.fx.hero_dmg, 0, "rewound");
    assert_eq!(s.board[1].hp, 2 + 2, "Soul Rewinder +2 Health");
    assert_eq!(s.fx.damage_taken, 1, "still counts as taken (assumption)");
    assert_eq!((s.board[2].atk, s.board[2].hp), (6 + 1, 3 + 2), "Pain Promoter +1/+2 per damage");
    // without a Rewinder the damage stays
    let mut s = seat(10);
    s.board = vec![m("BGS_004", 1), m("BG26_523", 2)]; // Tichondrius 4/8 (+2/+2)
    s.hand = vec![m("BG35_150", 4)];
    e.ctx().apply(&mut s, Action::Play(0, 2));
    assert_eq!(s.fx.hero_dmg, 1);
    assert_eq!(s.board[1].atk, 4 + 2, "Tichondrius buffs Demons (itself included)");
}

#[test]
fn pain_promoter_counts_damage_wherever_it_is() {
    let mut e = Env::new();
    let mut s = seat(10);
    shopfx::hero_damaged(db(), &mut s, 5);
    s.shop = vec![db().id("BG37_007")];
    e.ctx().apply(&mut s, Action::Buy(0));
    assert_eq!((s.hand[0].atk, s.hand[0].hp), (6 + 5, 3 + 10));
    shopfx::hero_damaged(db(), &mut s, 2);
    assert_eq!((s.hand[0].atk, s.hand[0].hp), (6 + 7, 3 + 14), "in the hand too");
}

#[test]
fn fodder_feeds_a_demon_on_refreshes() {
    let mut e = Env::new();
    let mut s = seat(10);
    s.hand = vec![m("BG35_150", 1)]; // Laboratory Assistant 3/4
    e.ctx().apply(&mut s, Action::Play(0, 0));
    assert_eq!(s.fx.fodder, [1, 1, 1, 0]);
    for k in 1..=4 {
        e.ctx().apply(&mut s, Action::Refresh);
        let n = k.min(3);
        assert_eq!((s.board[0].atk, s.board[0].hp), (3 + 2 * n, 4 + 2 * n), "after Refresh {k}");
    }
    // no Demon: the Fodder waits in the Tavern
    let mut s = seat(10);
    s.fx.fodder[0] = 1;
    e.ctx().apply(&mut s, Action::Refresh);
    let n = shop_minions(db(), &s);
    assert_eq!(db().def(s.shop[n - 1]).id, "BG35_150t");
    // Twisted Wrathguard: a sale adds one to the next Refresh
    let mut s = seat(10);
    s.board = vec![m("BG35_155", 1), m("BG26_146", 2)];
    e.ctx().apply(&mut s, Action::Sell(1));
    assert_eq!(s.fx.fodder[0], 1);
}

#[test]
fn malchezaar_refreshes_cost_health() {
    let mut e = Env::new();
    let mut s = seat(0);
    s.board = vec![m("BG26_524", 1)];
    let mut ctx = e.ctx();
    ctx.start_of_turn(&mut s);
    let mut legal = Vec::new();
    ctx.legal(&s, false, &mut legal);
    assert!(legal.contains(&Action::Refresh), "no gold, but Health");
    ctx.apply(&mut s, Action::Refresh);
    ctx.apply(&mut s, Action::Refresh);
    assert_eq!(s.fx.hero_dmg, 2);
    ctx.legal(&s, false, &mut legal);
    assert!(!legal.contains(&Action::Refresh), "two per turn");
}

#[test]
fn ominous_seer_discounts_the_next_spell() {
    let mut e = Env::new();
    let mut s = seat(10);
    s.hand = vec![m("BG31_330", 1)];
    e.ctx().apply(&mut s, Action::Play(0, 0));
    let ring = db().id("BG28_168");
    let cost = db().def(ring).cost;
    s.shop = vec![ring, ring];
    e.ctx().apply(&mut s, Action::Buy(0));
    assert_eq!(s.gold, 10 - (cost - 1));
    e.ctx().apply(&mut s, Action::Buy(0));
    assert_eq!(s.gold, 10 - (cost - 1) - cost, "only the next one");
}

#[test]
fn spell_triggers() {
    let mut e = Env::new();
    let mut s = seat(10);
    // Dream Inquisitor 5/5 and a Laboratory Assistant 3/4; Shiny Ring gives all +n
    s.board = vec![m("BG32_892", 1), m("BG35_150", 2)];
    let ring = db().id("BG28_168");
    s.hand = vec![Minion::new(db(), ring, 3)];
    let (a, h) = (db().def(ring).num(0), db().def(ring).num(1));
    e.ctx().apply(&mut s, Action::Play(0, 0));
    assert_eq!(s.fx.hero_dmg, 1);
    assert_eq!((s.board[1].atk, s.board[1].hp), (3 + a + 1, 4 + h + 1));
    // Batty Terrorguard: another Demon eats a Tavern minion
    let mut s = seat(10);
    s.board = vec![m("BG31_871", 1), m("BG35_150", 2)];
    s.shop = vec![db().id("BG26_146")]; // 2/2... whatever its stats are
    let d = db().def(s.shop[0]);
    let (sa, sh) = (d.atk, d.hp);
    s.hand = vec![Minion::new(db(), ring, 3)];
    e.ctx().apply(&mut s, Action::Play(0, 0));
    assert_eq!(shop_minions(db(), &s), 0, "eaten");
    assert_eq!((s.board[1].atk, s.board[1].hp), (3 + a + sa, 4 + h + sh));
    // Devilish Distractor: a spell on it buffs the Tavern this game
    let mut s = seat(10);
    s.board = vec![m("BG36_762", 1)];
    s.shop = vec![db().id("BG26_146")];
    s.hand = vec![Minion::new(db(), db().id("BG28_520"), 3)]; // Tricky Trousers
    e.ctx().apply(&mut s, Action::Play(0, 0));
    assert_eq!(s.shop_buff[0], (1, 2));
    assert_eq!((s.fx.tavern_atk, s.fx.tavern_hp), (1, 2));
}

#[test]
fn tavern_bonuses() {
    let mut e = Env::new();
    let mut s = seat(10);
    s.hand = vec![m("BG35_152", 1)]; // Void Pup Trainer
    e.ctx().apply(&mut s, Action::Play(0, 0));
    assert_eq!(s.fx.low_tavern, (5, 5));
    let low = db().id("BG26_146");
    let high = db().id("BG26_523");
    assert_eq!(e.ctx().tavern_buff(&s, low), (5, 5));
    assert_eq!(e.ctx().tavern_buff(&s, high), (0, 0));
    // Man'ari Messenger: the teammate's Tavern too
    let mut s = seat(10);
    s.hand = vec![m("BGDUO_121", 1)];
    let out = e.ctx().apply(&mut s, Action::Play(0, 0));
    assert_eq!((s.fx.tavern_atk, s.fx.tavern_hp), (3, 2));
    assert!(out.iter().any(|x| matches!(x, ToPartner::TavernBuff(3, 2))));
}

#[test]
fn percussionist_discovers_a_demon_and_hurts() {
    let mut e = Env::new();
    let mut s = seat(10);
    s.hand = vec![m("BG26_525", 1)];
    e.ctx().apply(&mut s, Action::Play(0, 0));
    assert_eq!(s.discover.len(), 3);
    assert!(s.discover.iter().all(|&c| db().def(c).races & race::DEMON != 0));
    let t = db().def(s.discover[0]).tier as i32;
    e.ctx().apply(&mut s, Action::Discover(0));
    assert_eq!(s.fx.hero_dmg, t);
    assert_eq!(s.hand.len(), 1);
}

#[test]
fn dark_dazzler_gains_a_sold_minion_once_per_turn() {
    let mut s = seat(0);
    s.board = vec![m("BGDUO33_150", 1)]; // 4/7
    shopfx::partner_sold(db(), &mut s, 3, 3);
    shopfx::partner_sold(db(), &mut s, 3, 3);
    assert_eq!((s.board[0].atk, s.board[0].hp), (7, 10));
    let mut e = Env::new();
    let mut p = seat(10);
    p.board = vec![m("BG26_146", 2)];
    let out = e.ctx().apply(&mut p, Action::Sell(0));
    assert!(out.iter().any(|x| matches!(x, ToPartner::Sold(..))));
}

#[test]
fn combat_side() {
    // Napper and Imp-erial count attacks
    let mut imp = m("BG37_008", 2);
    imp.sd[0] = 1;
    let board = vec![m("BG37_006", 1), imp];
    let mut big = m("BG26_146", 10);
    big.atk = 1;
    big.hp = 100;
    big.max_hp = 100;
    let mut big2 = big.clone();
    big2.eid = 11;
    let mut c = Combat::new(db(), Side::new(board, 1), Side::new(vec![big, big2], 1), 1);
    c.forced_attack(1, 10, 1);
    c.forced_attack(1, 11, 2);
    let g = &c.sides[0].gains;
    assert!(g.randoms.contains(&Rand::Spell));
    assert!(g.randoms.contains(&Rand::Golden(race::DEMON)));
    assert!(g.sd.iter().any(|&(e, sd)| e == 2 && sd[3] == 1), "mission done");
    // Deathrattles: Shadowdancer, Imp-lusionist, Trapped Clapper
    let board = vec![m("BG32_891", 1), m("BG36_731", 2), m("BG36_730", 3)];
    let mut c = Combat::new(db(), Side::new(board, 1), Side::new(vec![], 1), 1);
    for i in 0..3 {
        c.sides[0].board[i].doomed = true;
    }
    c.process_deaths(0);
    let g = &c.sides[0].gains;
    assert_eq!(g.cards, [db().id("BG28_886"), db().id("BG36_880")]);
    assert_eq!(g.fodder, [1, 1, 1, 0]);
    // and the seat gets them
    let mut e = Env::new();
    let mut s = seat(0);
    let g = g.clone();
    e.ctx().take_gains(&mut s, &g);
    assert_eq!(s.hand.len(), 2);
    assert_eq!(s.fx.fodder, [1, 1, 1, 0]);
    let mut g2 = bgsim::combat::Gains::default();
    g2.randoms = vec![Rand::Spell, Rand::Golden(race::DEMON)];
    e.ctx().take_gains(&mut s, &g2);
    assert_eq!(s.hand.len(), 4);
    assert!(s.hand[3].golden && db().def(s.hand[3].card).races & race::DEMON != 0);
}
