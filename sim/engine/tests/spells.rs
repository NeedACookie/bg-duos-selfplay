//! Tavern spells (shop slot, buying, casting, next-turn effects) and the Undead cards'
//! shop and combat effects, including what a combat feeds back into the game.

use bgsim::cards::race;
use bgsim::combat::{Combat, Outcome, Side};
use bgsim::game::{team_combat_full, Warband};
use bgsim::minion::Attached;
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

fn legal(e: &mut Env, s: &Seat) -> Vec<Action> {
    let mut v = Vec::new();
    e.ctx().legal(s, true, &mut v);
    v
}

#[test]
fn every_shop_has_one_spell_gated_by_tribe() {
    let undead = db().id("BG37_900");
    let no_undead = Pool::new(db(), true, race::BEAST | race::MECH | race::DRAGON | race::PIRATE | race::MURLOC);
    assert_eq!(no_undead.counts[undead as usize], 0, "Unholy Ritual needs Undead in the lobby");
    let mut e = Env::new();
    assert_eq!(e.pool.counts[undead as usize], 9, "tier 3 spells: 9 copies");
    let mut s = Seat::new(0, true);
    for turn in 1..=6 {
        e.ctx().start_turn(&mut s, turn);
        let n = shop_minions(db(), &s);
        assert_eq!(n, s.shop_size());
        assert_eq!(s.shop.len(), n + 1);
        let sp = db().def(s.shop[n]);
        assert!(sp.spell_pool && sp.tier <= s.tier);
        e.ctx().apply(&mut s, Action::EndTurn);
    }
}

#[test]
fn buying_and_casting_a_targeted_spell() {
    let mut e = Env::new();
    let mut s = Seat::new(0, true);
    s.gold = 5;
    s.board.push(m("BG26_146", 1)); // Lullabot 2/2
    let banana = db().id("BG28_897");
    s.shop = vec![banana];
    let before = e.pool.counts[banana as usize];
    e.ctx().apply(&mut s, Action::Buy(0));
    assert_eq!(s.gold, 5 - 1, "a spell costs its card cost");
    let l = legal(&mut e, &s);
    assert!(l.contains(&Action::Play(0, 0)) && !l.contains(&Action::Play(0, 1)), "one target: the Lullabot");
    e.ctx().apply(&mut s, Action::Play(0, 0));
    assert_eq!((s.board[0].atk, s.board[0].hp), (4, 4));
    assert!(s.hand.is_empty());
    assert_eq!(e.pool.counts[banana as usize], before.min(e.pool.initial[banana as usize]), "cast spells return to the pool");
}

#[test]
fn spells_can_be_cast_with_a_full_board() {
    let mut e = Env::new();
    let mut s = Seat::new(0, true);
    for i in 0..7 {
        s.board.push(m("BG26_146", i + 1));
    }
    s.hand.push(m("BG28_168", 20)); // Shiny Ring: +1/+1 to all
    assert!(legal(&mut e, &s).contains(&Action::Play(0, 0)));
    e.ctx().apply(&mut s, Action::Play(0, 0));
    assert!(s.board.iter().all(|x| (x.atk, x.hp) == (3, 3)));
}

#[test]
fn unholy_ritual_targets_undead_only() {
    let mut e = Env::new();
    let mut s = Seat::new(0, true);
    s.board.push(m("BG26_146", 1)); // Lullabot (Mech)
    s.board.push(m("BG25_001", 2)); // Risen Rider (Undead)
    s.hand.push(m("BG37_900", 3));
    let plays: Vec<Action> = legal(&mut e, &s).into_iter().filter(|a| matches!(a, Action::Play(0, _))).collect();
    assert_eq!(plays, [Action::Play(0, 1)]);
    e.ctx().apply(&mut s, Action::Play(0, 1));
    assert_eq!(s.board[1].attached, [Attached::RitualSkeleton]);
}

#[test]
fn tavern_buffs_this_turn_and_this_game() {
    let mut e = Env::new();
    let mut s = Seat::new(0, true);
    e.ctx().start_turn(&mut s, 1);
    s.hand.push(m("BG28_966", 50)); // Them Apples: Tavern minions +1/+2 (this shop)
    s.hand.push(m("BG28_886", 51)); // Staff of Enrichment: +2/+2 this game
    e.ctx().apply(&mut s, Action::Play(0, 0));
    e.ctx().apply(&mut s, Action::Play(0, 0));
    let n = shop_minions(db(), &s);
    assert!(s.shop_buff[..n].iter().all(|&b| b == (3, 4)));
    assert_eq!(s.shop_buff[n], (0, 0), "the spell slot isn't buffed");
    s.gold = 10;
    let d = db().def(s.shop[0]);
    let (a, h) = (d.atk, d.hp);
    e.ctx().apply(&mut s, Action::Buy(0));
    let got = s.hand.last().unwrap();
    assert!(got.atk >= a + 3 && got.hp >= h + 4);
    e.ctx().apply(&mut s, Action::Refresh);
    let n = shop_minions(db(), &s);
    assert!(s.shop_buff[..n].iter().all(|&b| b == (2, 2)), "after a Refresh only the Staff stays");
}

#[test]
fn next_turn_spells() {
    let mut e = Env::new();
    let mut s = Seat::new(0, true);
    s.board.push(m("BG26_146", 1)); // 2/2
    s.hand.push(m("BG31_881", 2)); // Time Management
    s.hand.push(m("BG28_884", 3)); // Overconfidence
    s.hand.push(m("BG28_800", 4)); // Careful Investment
    s.hand.push(m("BG36_883", 5)); // Winner's Bread +2/+3, again after a win
    e.ctx().apply(&mut s, Action::Play(0, 1)); // mode 2: next turn, twice
    e.ctx().apply(&mut s, Action::Play(0, 0));
    e.ctx().apply(&mut s, Action::Play(0, 0));
    e.ctx().apply(&mut s, Action::Play(0, 0));
    assert_eq!((s.board[0].atk, s.board[0].hp), (4, 5));
    s.fx.last_result = 1;
    e.ctx().start_turn(&mut s, 4);
    // gold 6 on turn 4, +3 (won) +2 (investment)
    assert_eq!(s.gold, 6 + 3 + 2);
    // Winner's Bread after a win: +{2}/+{3} = +4/+6 (TAG_SCRIPT_DATA_NUM_3/4)
    assert_eq!((s.board[0].atk, s.board[0].hp), (4 + 4 + 4, 5 + 4 + 6));
    assert!(s.pending.is_empty());
}

#[test]
fn invocation_keyword_lasts_until_next_turn() {
    let mut e = Env::new();
    let mut s = Seat::new(0, true);
    s.board.push(m("BGS_115", 1)); // Sellemental (Elemental)
    s.hand.push(m("BG37_890", 2)); // Invocation of Water: +6/+6, Divine Shield until next turn
    e.ctx().apply(&mut s, Action::Play(0, 0));
    assert!(s.board[0].has(bgsim::cards::kw::DIVINE_SHIELD));
    let w = Warband::of(db(), &s);
    assert!(w.board[0].has(bgsim::cards::kw::DIVINE_SHIELD), "it fights with the shield");
    e.ctx().start_turn(&mut s, 3);
    assert!(!s.board[0].has(bgsim::cards::kw::DIVINE_SHIELD));
}

#[test]
fn shop_deaths_resolve_deathrattles_and_reborn() {
    let mut e = Env::new();
    let mut s = Seat::new(0, true);
    s.gold = 0;
    s.board.push(m("BG37_870", 1)); // Graveyard Skulker: Activate (0): destroy an Undead, +2 Gold
    s.board.push(m("BG28_300", 2)); // Harmless Bonehead: two 1/1 Skeletons
    s.board.push(m("BG34_690", 3)); // Plaguerunner: Undead +3 Attack (+6 outside combat)
    let l = legal(&mut e, &s);
    assert!(l.contains(&Action::Activate(0, 1)) && l.contains(&Action::Activate(0, 2)));
    assert!(!l.contains(&Action::Activate(1, 0)));
    e.ctx().apply(&mut s, Action::Activate(0, 1));
    assert_eq!(s.gold, 2);
    assert_eq!(ids(&s.board), ["BG37_870", "BG_ICC_026t", "BG_ICC_026t", "BG34_690"]);
    assert!(!legal(&mut e, &s).iter().any(|a| matches!(a, Action::Activate(..))), "once per turn");
    // next turn: destroy the Plaguerunner outside combat
    e.ctx().start_turn(&mut s, 2);
    e.ctx().apply(&mut s, Action::Activate(0, 3));
    assert_eq!(s.fx.undead_atk, 6);
    let eids: Vec<u32> = s.board.iter().map(|x| x.eid).collect();
    let mut sorted = eids.clone();
    sorted.dedup();
    assert_eq!(eids.len(), sorted.len());
    assert!(eids.iter().all(|&x| x == 1 || x > 1000), "summons get game entity ids");
}

#[test]
fn tomb_turning_minion_dies_when_played() {
    let mut e = Env::new();
    let mut s = Seat::new(0, true);
    s.tier = 4;
    s.hand.push(m("BG34_888", 1));
    e.ctx().apply(&mut s, Action::Play(0, 0));
    assert_eq!(s.discover.len(), 3);
    assert!(s.discover.iter().all(|&c| db().def(c).races & race::UNDEAD != 0));
    e.ctx().apply(&mut s, Action::Discover(0));
    let got = s.hand[0].clone();
    let reborn = got.has(bgsim::cards::kw::REBORN);
    e.ctx().apply(&mut s, Action::Play(0, 0));
    assert!(s.board.iter().all(|x| x.eid != got.eid), "the discovered minion died");
    if reborn {
        assert!(s.board.iter().any(|x| x.card == got.card), "Reborn brings it back");
    }
}

#[test]
fn maw_caster_eats_the_weakest_undead() {
    let mut e = Env::new();
    let mut s = Seat::new(0, true);
    s.tier = 4;
    s.board.push(m("BG25_001", 1)); // Risen Rider 2/1
    s.board.push(m("BG37_041", 2)); // Patrolling Gargoyle 3/3
    s.hand.push(m("BG32_340", 3));
    e.ctx().apply(&mut s, Action::Play(0, 2));
    assert_eq!(s.discover.len(), 3);
    // the Rider (Reborn) came back with 1 Health; the Gargoyle stays
    assert_eq!(ids(&s.board), ["BG25_001", "BG37_041", "BG32_340"]);
    assert!(!s.board[0].has(bgsim::cards::kw::REBORN));
}

#[test]
fn ossifier_and_weaver_react_to_spells() {
    let mut e = Env::new();
    let mut s = Seat::new(0, true);
    s.board.push(m("BG37_110", 1)); // Ossifier: 3 per turn
    s.board.push(m("BG34_692", 2)); // Forsaken Weaver: Undead +3 Attack per Tavern spell
    for i in 0..4 {
        s.hand.push(m("BG28_897", 10 + i));
    }
    for _ in 0..4 {
        e.ctx().apply(&mut s, Action::Play(0, 0));
    }
    let skeletons = s.board.iter().filter(|x| db().def(x.card).id == "BG_ICC_026t").count();
    assert_eq!(skeletons, 3);
    assert_eq!(s.fx.undead_atk, 12);
}

#[test]
fn combat_feeds_this_game_bonuses_back() {
    // Plaguerunner dies in combat: Undead +3 this game; Wintergrasp Ghoul: a Tomb Turning
    let mut a = Seat::new(0, true);
    a.board.push(m("BG34_690", 1));
    a.board.push(m("BG34_694", 2));
    a.board.push(m("BG37_876", 3)); // Shackled Shade 4/8: +3 per Deathrattle death
    let mut b = Seat::new(1, true);
    for i in 0..4 {
        b.board.push(m("BG26_146", 10 + i));
        b.board[i as usize].buff(30, 30);
    }
    let (out, ga, _) = team_combat_full(db(), &[Warband::of(db(), &a)], &[Warband::of(db(), &b)], None, 3);
    assert!(matches!(out, Outcome::Win { side: 1, .. }));
    let g = &ga[0];
    assert!(g.undead_atk >= 3 + 3 + 3, "Plaguerunner +3, Shade +3 per Deathrattle death: {}", g.undead_atk);
    assert_eq!(g.cards, [db().id("BG34_888")]);
    assert_eq!(g.deaths, 3);
}

#[test]
fn rot_hide_gnoll_and_scribes() {
    let mut c = Combat::new(db(), Side::new(vec![m("BG25_013", 1), m("BGDUO31_208", 2), m("BGDUO31_208", 3)], 1),
        Side::new(vec![], 1), 1);
    c.sides[0].board[1].doomed = true;
    c.process_deaths(0);
    assert_eq!(c.sides[0].board[0].atk, 1 + 1);
    assert_eq!((c.sides[0].board[1].atk, c.sides[0].board[1].hp), (8, 8), "the other Scribe +4/+4");
    assert_eq!(c.sides[0].gains.scribes, 1);
    let mut s = Seat::new(0, true);
    s.fx.scribes = 2;
    s.board.push(m("BGDUO31_208", 5));
    assert_eq!(Warband::of(db(), &s).board[0].atk, 4 + 8);
}
