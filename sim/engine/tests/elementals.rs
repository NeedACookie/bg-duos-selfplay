//! Elemental effects: Wildfire Elemental's excess damage, Bonus Keyword triggers, Tavern
//! refresh buffs, Deathrattle cards, Land Upheaver's growth, Unbound Tempest, Air
//! Revenant, Living Azerite, end-of-turn effects.

use bgsim::cards::kw;
use bgsim::combat::{Combat, Rand, Side};
use bgsim::rng::Rng;
use bgsim::shop::{Action, Pool, Seat, ShopCtx};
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

fn ids(v: &[Minion]) -> Vec<String> {
    v.iter().map(|x| db().def(x.card).id.clone()).collect()
}

#[test]
fn wildfire_excess_damage_hits_a_neighbour() {
    let mut fire = m("BGS_126", 1); // 6/3
    fire.hp = 30;
    fire.max_hp = 30;
    // enemies: 1/1 Lullabot-like targets; kill the middle one with 6 → 5 excess
    let mut e = vec![m("BG26_146", 10), m("BG26_146", 11), m("BG26_146", 12)];
    for x in e.iter_mut() { x.hp = 10; x.max_hp = 10; }
    e[1].hp = 1;
    let mut c = Combat::new(db(), Side::new(vec![fire], 1), Side::new(e, 1), 1);
    c.forced_attack(0, 1, 11);
    let hp: Vec<i32> = c.sides[1].board.iter().map(|x| x.hp).collect();
    assert_eq!(hp.len(), 2, "the middle one died");
    assert_eq!(hp.iter().filter(|&&h| h == 10 - 5).count(), 1, "one neighbour took the excess: {hp:?}");
}

#[test]
fn bonus_keyword_triggers_in_combat() {
    let mut cook = m("BG37_886", 2);
    cook.sd[0] = 1;
    let board = vec![m("BG37_888", 1), cook, m("BG37_182", 3)]; // Duelist, Cookfire, Defense Mechanism
    let mut c = Combat::new(db(), Side::new(board, 1), Side::new(vec![], 1), 1);
    bgsim::effects::defense_mechanism(&mut c, 0, 2);
    assert_eq!(c.sides[0].board[0].atk, 6 + 6, "Desert Duelist: +6/+6 to all");
    assert_eq!(c.sides[0].gains.cards, [db().id("BG26_175")], "Cookfire: an Elemental of Surprise");
}

#[test]
fn elemental_deathrattles() {
    let board = vec![m("BG37_016", 1), m("BG35_881", 2), m("BGS_121", 3), m("BGDUO_110", 4), m("BG34_856", 5)];
    let mut c = Combat::new(db(), Side::new(board, 1), Side::new(vec![], 1), 1);
    for i in 0..5 {
        c.sides[0].board[i].doomed = true;
    }
    c.process_deaths(0);
    let g = &c.sides[0].gains;
    assert_eq!(g.cards.len(), 2);
    assert!(["BG37_891", "BG37_892", "BG37_893", "BG37_890"].contains(&db().def(g.cards[0]).id.as_str()));
    assert_eq!(db().def(g.cards[1]).id, "BG35_911");
    assert_eq!(g.randoms, [Rand::Race(bgsim::cards::race::ELEMENTAL)]);
    assert_eq!((g.free_refreshes, g.partner_refreshes), (2, 2));
    assert_eq!(g.refresh_buffs, [(6, 6)]);
}

#[test]
fn refresh_buffs_and_tavern_effects() {
    let mut e = Env::new();
    let mut s = Seat::new(0, true);
    s.tier = 4;
    s.gold = 10;
    s.hand.push(m("BG34_865", 1)); // En-Djinn Blazer: refreshes give a random Tavern minion +10/+10
    e.ctx().apply(&mut s, Action::Play(0, 0));
    e.ctx().apply(&mut s, Action::Refresh);
    let n = shop_minions(db(), &s);
    let total: i32 = s.shop_buff[..n].iter().map(|b| b.0).sum();
    assert_eq!(total, 10);
}

#[test]
fn land_upheaver_grows_with_elementals_played() {
    let mut e = Env::new();
    let mut s = Seat::new(0, true);
    s.hand.push(m("BG37_014", 1));
    s.hand.push(m("BG31_815", 2)); // Dune Dweller (Elemental)
    s.hand.push(m("BGS_115", 3)); // Sellemental
    e.ctx().apply(&mut s, Action::Play(1, 0));
    e.ctx().apply(&mut s, Action::Play(1, 1));
    assert_eq!(s.hand[0].sd[..2], [3 * 3, 2 * 3], "3/2 × (1 + 2 played)");
    // a newly bought one starts at the game's count
    let up = db().id("BG37_014");
    let x = e.ctx().bought(&s, up);
    assert_eq!(x.sd[..2], [9, 6]);
}

#[test]
fn unbound_tempest_eats_the_tavern_every_third_elemental() {
    let mut e = Env::new();
    let mut s = Seat::new(0, true);
    s.board.push(m("BG36_352", 1));
    s.shop = vec![db().id("BG26_146")]; // 2/2
    s.shop_buff = vec![(0, 5)];
    for i in 0..3 {
        s.hand.push(m("BGS_115", 10 + i));
        e.ctx().apply(&mut s, Action::Play(0, 1));
    }
    assert_eq!((s.board[0].atk, s.board[0].hp), (3 + 2, 9 + 7));
    assert_eq!(s.board[0].sd[0], 3, "counter resets");
}

#[test]
fn air_revenant_casts_easterly_winds_after_7_gold() {
    let mut e = Env::new();
    let mut s = Seat::new(0, true);
    s.gold = 10;
    s.board.push(m("BG34_858", 1));
    s.shop = vec![db().id("BG26_146"), db().id("BG26_146"), db().id("BG26_146")];
    e.ctx().apply(&mut s, Action::Buy(0));
    e.ctx().apply(&mut s, Action::Buy(0));
    assert!(s.refresh_buffs.is_empty());
    e.ctx().apply(&mut s, Action::Refresh); // 7 Gold spent
    assert_eq!(s.refresh_buffs, [(10, 10)]);
    assert_eq!(s.board[0].sd[0], 7);
}

#[test]
fn living_azerite_and_end_of_turn_elementals() {
    let mut e = Env::new();
    let mut s = Seat::new(0, true);
    s.board.push(m("BG28_707", 1)); // Living Azerite
    s.board.push(m("BG37_883", 2)); // Wave Watcher +4/+3 per (1 + Bonus Keywords)
    s.board.push(m("BG37_015", 3)); // Tsunami Surfer
    let mut t = m("BGS_119", 4); // Crackling Cyclone: Divine Shield, Windfury
    t.kw |= kw::DIVINE_SHIELD | kw::WINDFURY;
    s.board.push(t);
    s.hand.push(m("BG28_897", 9));
    e.ctx().apply(&mut s, Action::Play(0, 0));
    assert_eq!((s.fx.elem_atk, s.fx.elem_hp), (3, 3));
    e.ctx().apply(&mut s, Action::EndTurn);
    // two Bonus Keywords on the board → three repeats
    assert_eq!((s.board[3].atk, s.board[3].hp), (2 + 12, 1 + 9));
    assert_eq!(s.hand.len(), 1, "Tsunami Surfer: an Invocation");
    assert!(ids(&s.hand)[0].starts_with("BG37_89"));
}
