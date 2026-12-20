//! Dragon effects: keeping combat gains (Tarecgosa, Persistent Poet), end of turn
//! (Nether Drake, Ignition Specialist, Twilight Traverser, Future Fighter), Activates
//! (Efficient Engineer, Scaled Sovereign), Battlecries (Kalecgos, Reverber Drake,
//! Chromadrakes, Selfless Sightseer), Hooktail, and combat (Blue Whelp, Timeless Mount,
//! Runic Arcanist, Deathrattle cards).

use bgsim::cards::{kw, race};
use bgsim::combat::{Combat, Side};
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
    s
}

#[test]
fn tarecgosa_and_poet_keep_combat_gains() {
    // Tarecgosa, Poet, a Dragon next to the Poet, a Dragon not next to it
    let board = vec![m("BG21_015", 1), m("BG26_146", 9), m("BG29_813", 2), m("BG24_003", 3), m("BG27_005", 4)];
    let mut c = Combat::new(db(), Side::new(board, 1), Side::new(vec![], 1), 1);
    for x in c.sides[0].board.iter_mut() {
        x.buff(3, 4);
        x.kw |= kw::WINDFURY;
    }
    c.settle_keep(0);
    let g = &c.sides[0].gains;
    let mut perm = g.perm.clone();
    perm.sort();
    assert_eq!(perm, [(1, 3, 4), (3, 3, 4)], "Tarecgosa and the Poet's neighbour only");
    assert!(g.kws.contains(&(1, kw::WINDFURY)) && g.kws.contains(&(3, kw::WINDFURY)));
    // golden Tarecgosa doubles; a dead one still keeps (settled when it leaves)
    let mut t = m("BG21_015_G", 1);
    t.hp = 1;
    let mut big = m("BG26_146", 10);
    big.atk = 50;
    big.hp = 50;
    big.max_hp = 50;
    let mut c = Combat::new(db(), Side::new(vec![t], 1), Side::new(vec![big], 1), 1);
    c.sides[0].board[0].buff(2, 0);
    c.forced_attack(1, 10, 1);
    assert_eq!(c.sides[0].gains.perm, [(1, 4, 0)]);
    // the seat applies them
    let mut e = Env::new();
    let mut s = seat(0);
    s.board = vec![m("BG21_015", 1)];
    let mut gains = bgsim::combat::Gains::default();
    gains.perm = vec![(1, 3, 4)];
    gains.kws = vec![(1, kw::TAUNT)];
    e.ctx().take_gains(&mut s, &gains);
    assert_eq!((s.board[0].atk, s.board[0].hp), (4 + 3, 4 + 4));
    assert!(s.board[0].has(kw::TAUNT));
}

#[test]
fn end_of_turn_dragons() {
    let mut e = Env::new();
    let mut s = seat(0);
    // Nether Drake 4/12 (+2/+1), Future Fighter, Ignition Specialist, Twilight Traverser
    s.board = vec![m("BG24_003", 1), m("BG37_009", 2), m("BG28_595", 3), m("BG37_012", 4)];
    e.ctx().apply(&mut s, Action::EndTurn);
    assert_eq!((s.board[0].atk, s.board[0].hp), (6, 13));
    assert_eq!((s.board[0].sd[0], s.board[0].sd[1]), (4, 2), "improved by its base numbers");
    assert_eq!((s.board[1].atk, s.board[1].hp), (2 + 2, 2 + 1));
    assert_eq!(s.fx.bc_disc, [1, 0]);
    assert_eq!(s.hand.len(), 3, "2 spells + a Chromadrake");
    assert_eq!(s.hand.iter().filter(|x| db().def(x.card).id.starts_with("BG34_63")).count(), 1);
    // Future Fighter's discount on the next Battlecry minion
    let ctx = e.ctx();
    let seer = db().id("BG31_330"); // Battlecry
    let plain = db().id("BG26_146");
    assert_eq!(ctx.price(&s, seer), 2);
    assert_eq!(ctx.price(&s, plain), 3);
}

#[test]
fn activates() {
    let mut e = Env::new();
    let mut s = seat(5);
    s.board = vec![m("BG31_301", 1), m("BG24_003", 2)]; // Engineer, Nether Drake
    let mut legal = Vec::new();
    e.ctx().legal(&s, false, &mut legal);
    assert!(legal.contains(&Action::Activate(0, 1)));
    e.ctx().apply(&mut s, Action::Activate(0, 1));
    assert_eq!(s.gold, 4);
    assert_eq!((s.board[1].atk, s.board[1].hp), (6, 13), "Nether Drake's end of turn");
    e.ctx().legal(&s, false, &mut legal);
    assert!(!legal.iter().any(|a| matches!(a, Action::Activate(0, _))), "once per turn");
    // Scaled Sovereign: Dragonstorm, refreshed by playing a Dragon
    let mut s = seat(10);
    s.board = vec![m("BG37_011", 1)];
    s.hand = vec![m("BG37_009", 2)];
    e.ctx().apply(&mut s, Action::Activate(0, 0));
    assert_eq!(s.gold, 8);
    assert!(s.board[0].attached.iter().any(|a| matches!(a, Attached::Grow { .. })));
    assert_eq!(s.board[0].sd[3], 1);
    e.ctx().apply(&mut s, Action::Play(0, 1));
    assert_eq!(s.board[0].sd[3], 0, "refreshed");
}

#[test]
fn battlecries() {
    let mut e = Env::new();
    // Kalecgos 4/12 (+3/+3 to Dragons after a Battlecry); Green/Bronze Chromadrake
    let mut s = seat(10);
    s.board = vec![m("BGS_041", 1), m("BG24_003", 2)];
    s.hand = vec![m("BG34_637t", 3)]; // Bronze: other Dragons +3/+1
    e.ctx().apply(&mut s, Action::Play(0, 2));
    assert_eq!((s.board[0].atk, s.board[0].hp), (4 + 3 + 3, 12 + 1 + 3));
    assert_eq!((s.board[2].atk, s.board[2].hp), (5 + 3, 3 + 3), "the Chromadrake is a Dragon too");
    // Red / Black Chromadrake
    s.hand = vec![m("BG34_638t", 4), m("BG34_635t", 5)];
    e.ctx().apply(&mut s, Action::Play(0, 0));
    e.ctx().apply(&mut s, Action::Play(0, 0));
    assert_eq!((s.fx.spell_atk, s.fx.spell_hp), (1, 1));
    // Blue Chromadrake: a 2-Cost Tavern spell
    let mut s = seat(10);
    s.hand = vec![m("BG34_634t", 6)];
    e.ctx().apply(&mut s, Action::Play(0, 0));
    assert_eq!(s.hand.len(), 1);
    assert_eq!(db().def(s.hand[0].card).cost, 2);
    // Reverber Drake: Echoing Roar on the strongest other minion
    let mut s = seat(10);
    s.board = vec![m("BG26_146", 1), m("BG24_003", 2)];
    s.hand = vec![m("BG31_300", 3)];
    e.ctx().apply(&mut s, Action::Play(0, 0));
    assert!(s.board[2].attached.iter().any(|a| matches!(a, Attached::Grow { .. })), "on the Nether Drake");
    // Selfless Sightseer: team maximum Gold
    let mut s = seat(10);
    s.hand = vec![m("BGDUO31_205", 7)];
    let out = e.ctx().apply(&mut s, Action::Play(0, 0));
    assert_eq!(s.fx.extra_gold, 1);
    assert!(out.iter().any(|x| matches!(x, ToPartner::MaxGold(1))));
    // Draconic Warden and Firescale Hoarder give cards
    let mut s = seat(10);
    s.hand = vec![m("BG34_633", 8), m("BG32_820", 9)];
    e.ctx().apply(&mut s, Action::Play(0, 0));
    e.ctx().apply(&mut s, Action::Play(0, 0));
    assert_eq!(s.hand.len(), 2);
    assert!(s.hand.iter().any(|x| db().def(x.card).id == "BG28_168"));
}

#[test]
fn hooktail_gives_attack_per_spell() {
    let mut e = Env::new();
    let mut s = seat(10);
    s.board = vec![m("BG27_005", 1), m("BG26_146", 2)];
    let staff = db().id("BG28_886"); // Staff of Enrichment: doesn't touch the board
    s.hand = vec![Minion::new(db(), staff, 3)];
    let before = s.board[1].atk;
    e.ctx().apply(&mut s, Action::Play(0, 0));
    assert_eq!(s.board[1].atk, before + 1);
    assert_eq!(s.board[0].atk, 1 + 1);
}

#[test]
fn combat_dragons() {
    // Runic Arcanist: Shiny Ring twice at Start of Combat, with the spell bonus
    let ring = db().def(db().id("BG28_168"));
    let mut a = Side::new(vec![m("BG36_245", 1), m("BG26_146", 2)], 1);
    a.bonus.spell_atk = 1;
    let mut c = Combat::new(db(), a, Side::new(vec![m("BG26_146", 10)], 1), 1);
    c.start_of_combat(0);
    assert_eq!(c.sides[0].board[0].atk, 2 + 2 * (ring.num(0) + 1));
    // Blue Whelp's Rally, Timeless Mount's Rally and Deathrattle
    let mut big = m("BG26_146", 10);
    big.hp = 100;
    big.max_hp = 100;
    let mut c = Combat::new(db(), Side::new(vec![m("BG33_924", 1), m("BG37_304", 2)], 1), Side::new(vec![big], 1), 1);
    c.forced_attack(0, 1, 10);
    assert_eq!(c.sides[0].gains.spell_buff, (0, 1));
    c.forced_attack(0, 2, 10);
    assert_eq!(c.sides[0].gains.cards, [db().id("BG28_814")]);
    let board = vec![m("BG37_304", 1), m("BG32_820", 2), m("BG34_633", 3)];
    let mut c = Combat::new(db(), Side::new(board, 1), Side::new(vec![], 1), 1);
    for i in 0..3 {
        c.sides[0].board[i].doomed = true;
    }
    c.process_deaths(0);
    let g = &c.sides[0].gains.cards;
    assert_eq!(g.len(), 3);
    assert_eq!(g[0], db().id("BG28_814"));
    assert_eq!(g[1], db().id("BG28_168"));
    assert!(db().def(g[2]).races & race::DRAGON != 0);
}
