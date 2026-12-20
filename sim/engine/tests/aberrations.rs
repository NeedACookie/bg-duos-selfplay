//! Aberrations: the seat's Deity (lobby god, shop buffs, into combat and back), discards
//! (Growing Ooze, Ghur'sha, K'Thir, Aph'lass, Tainted Tormentor, Voidpriest Cloner),
//! discard Activates, linked cards (Wandering Willbreaker, Faceless Operative), and
//! combat (Underrot Spawn, C'Thrax Wrecker, Ominous Ooze, Tormentor on summon).

use bgsim::cards::{kw, race};
use bgsim::combat::{Combat, Side};
use bgsim::game::{Game, Warband};
use bgsim::minion::Attached;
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
    s.fx.god = db().id("BGFYM_000");
    s.fx.deity = (1, 1);
    s
}

#[test]
fn lobby_deity() {
    // some seed gives an Aberration lobby: everyone gets the same god at 1/1
    for seed in 0..40 {
        let g = Game::new(db(), true, seed);
        if g.pool.tribes & race::ABERRATION == 0 {
            assert!(g.seats.iter().all(|s| s.fx.god == 0));
            continue;
        }
        let god = g.seats[0].fx.god;
        assert_ne!(god, 0);
        assert!(g.seats.iter().all(|s| s.fx.god == god && s.fx.deity == (1, 1)));
        let w = Warband::of(db(), &g.seats[0]);
        let d = w.deity.expect("a Deity in combat");
        assert_eq!(d.left, db().def(god).num(0));
        return;
    }
    panic!("no Aberration lobby in 40 seeds");
}

#[test]
fn deity_buffs_and_discards() {
    let mut e = Env::new();
    let mut s = seat(10);
    // Joyous: Deity +2/+1; C'Thrax Wrecker: team Deities +4/+4
    s.hand = vec![m("BG36_110", 1), m("BGDUO_701", 2)];
    e.ctx().apply(&mut s, Action::Play(0, 0));
    let out = e.ctx().apply(&mut s, Action::Play(0, 1));
    assert_eq!(s.fx.deity, (1 + 2 + 4, 1 + 1 + 4));
    assert!(out.iter().any(|x| matches!(x, ToPartner::Deity(4, 4))));
    // Brain Rotter discards a Growing Ooze: minions and Deity +2/+1, plus +2/+2 to the Deity;
    // Ghur'sha +4/+4 to the others, K'Thir +4/+4 to itself and the Deity, Aph'lass +1/+1
    let mut s = seat(10);
    s.board = vec![m("BG36_099", 1), m("BG36_097", 2), m("BG36_106", 3), m("BGFYM_005", 4), m("BG37_049", 5)];
    e.ctx().give_ooze(&mut s);
    e.ctx().apply(&mut s, Action::Activate(0, 0));
    assert_eq!(s.gold, 8);
    assert!(s.hand.is_empty());
    assert_eq!(s.fx.discards, 1);
    assert_eq!(s.fx.oozes, 1);
    assert_eq!(s.fx.deity, (1 + 2 + 4 + 1 + 2, 1 + 1 + 4 + 1 + 2));
    assert_eq!((s.board[0].atk, s.board[0].hp), (3 + 2 + 4, 4 + 1 + 4), "Rotter: Ooze + Ghur'sha");
    assert_eq!((s.board[2].atk, s.board[2].hp), (4 + 2 + 4 + 4, 4 + 1 + 4 + 4), "K'Thir");
    assert_eq!((s.board[3].sd[0], s.board[3].sd[1]), (2, 2), "Aph'lass improved");
    assert_eq!(s.board[4].sd[0], 3 + 1, "Tormentor improved");
    // the next Ooze is bigger
    e.ctx().give_ooze(&mut s);
    assert_eq!((s.hand[0].sd[0], s.hand[0].sd[1]), (4, 2));
}

#[test]
fn discard_activates() {
    let mut e = Env::new();
    let plain = || m("BG26_146", 0);
    // Shambling Shadowfiend: a card and its neighbours, 1 Gold each
    let mut s = seat(0);
    s.board = vec![m("BG37_052", 1)];
    s.hand = vec![plain(), plain(), plain(), plain()];
    for (i, x) in s.hand.iter_mut().enumerate() {
        x.eid = 50 + i as u32;
    }
    e.ctx().apply(&mut s, Action::Activate(0, 1));
    assert_eq!(s.gold, 3);
    assert_eq!(s.hand.len(), 1);
    // Faceless Necromancer: left-most Aberration gets Reborn until next turn
    let mut s = seat(0);
    s.board = vec![m("BG37_512", 1), m("BG36_110", 2)];
    s.board[0].kw &= !kw::REBORN;
    s.hand = vec![plain()];
    e.ctx().apply(&mut s, Action::Activate(0, 0));
    assert!(s.board[0].has(kw::REBORN) && s.board[0].temp & kw::REBORN != 0);
    // Abyssal Envoy: a Tavern spell; Mindbending Recruiter: an Aberration
    let mut s = seat(0);
    s.board = vec![m("BG36_311", 1), m("BG36_312", 2)];
    s.hand = vec![plain(), plain()];
    e.ctx().apply(&mut s, Action::Activate(0, 0));
    e.ctx().apply(&mut s, Action::Activate(1, 0));
    assert_eq!(s.hand.len(), 2);
    assert!(s.hand.iter().any(|x| db().def(x.card).ctype == bgsim::cards::CardType::Spell));
    assert!(s.hand.iter().any(|x| db().def(x.card).races & race::ABERRATION != 0));
    // Voidpriest Cloner: Pass a plain copy, once per turn
    let mut s = seat(0);
    s.board = vec![m("BGDUO_700", 1), m("BG36_311", 2)];
    s.hand = vec![plain()];
    let out = e.ctx().apply(&mut s, Action::Activate(1, 0));
    assert!(out.iter().any(|x| matches!(x, ToPartner::Pass(_))));
}

#[test]
fn linked_cards() {
    let mut e = Env::new();
    // Wandering Willbreaker sold: 2 spells; casting one discards the other
    let mut s = seat(10);
    s.board = vec![m("BG36_100", 1), m("BG26_146", 2)];
    e.ctx().apply(&mut s, Action::Sell(0));
    assert_eq!(s.hand.len(), 2);
    assert!(s.hand.iter().all(|x| x.attached.iter().any(|a| matches!(a, Attached::Linked { .. }))));
    let mut legal = Vec::new();
    e.ctx().legal(&s, false, &mut legal);
    let play = legal.iter().copied().find(|a| matches!(a, Action::Play(..))).expect("a castable spell");
    e.ctx().apply(&mut s, play);
    assert!(!s.hand.iter().any(|x| x.attached.iter().any(|a| matches!(a, Attached::Linked { .. }))), "the other was discarded");
    assert_eq!(s.fx.discards, 1);
    // Faceless Operative sold: 2 Aberrations; play one, the other goes
    let mut s = seat(10);
    s.board = vec![m("BG36_308", 1)];
    e.ctx().apply(&mut s, Action::Sell(0));
    assert_eq!(s.hand.len(), 2);
    e.ctx().apply(&mut s, Action::Play(0, 0));
    assert!(!s.hand.iter().any(|x| x.attached.iter().any(|a| matches!(a, Attached::Linked { .. }))));
    assert!(!s.board.iter().any(|x| x.attached.iter().any(|a| matches!(a, Attached::Linked { .. }))), "the link is dropped on the board");
}

#[test]
fn combat_aberrations() {
    // Underrot Spawn: a Tentacle and +1 Attack to all; Tormentor buffs the Tentacle (Aberration)
    let mut a = Side::new(vec![m("BG36_116", 1), m("BG37_049", 2)], 1);
    a.deity = Some(bgsim::combat::Deity { god: db().id("BGFYM_000"), left: 4, atk: 1, hp: 1, awake: false });
    let mut c = Combat::new(db(), a, Side::new(vec![], 1), 1);
    c.sides[0].board[0].doomed = true;
    c.process_deaths(0);
    let b = &c.sides[0].board;
    assert_eq!(b.len(), 2);
    assert_eq!(b[0].atk, 1 + 3 + 1, "Tentacle: Tormentor +3, Spawn +1");
    assert_eq!(b[1].atk, 4 + 1);
    // C'Thrax Wrecker's Deathrattle and Ominous Ooze's
    let mut a = Side::new(vec![m("BGDUO_701", 1), m("BG37_514", 2)], 1);
    a.deity = Some(bgsim::combat::Deity { god: db().id("BGFYM_000"), left: 4, atk: 1, hp: 1, awake: false });
    let mut c = Combat::new(db(), a, Side::new(vec![], 1), 1);
    c.sides[0].board[0].doomed = true;
    c.sides[0].board[1].doomed = true;
    c.process_deaths(0);
    let g = &c.sides[0].gains;
    assert_eq!(g.deity, (4, 4));
    assert_eq!(g.partner_deity, (4, 4));
    assert_eq!(g.cards, [db().id("BG36_305")]);
}
