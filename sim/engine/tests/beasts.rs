//! Beast effects: combat (summon triggers, Deathrattles, Rally, missions, Avenge) and shop
//! (Battlecries, Activate, spell triggers), plus permanent combat changes reaching the seat.

use bgsim::combat::{Combat, Rand, Side};
use bgsim::game::{team_combat_full, Warband};
use bgsim::minion::Attached;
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

fn one_sided(board: Vec<Minion>) -> Combat<'static> {
    Combat::new(db(), Side::new(board, 1), Side::new(vec![], 1), 1)
}

#[test]
fn banana_slamma_and_leviathan_on_beast_summons() {
    let mut c = one_sided(vec![m("BG26_802", 1), m("BG35_602", 2), m("BG19_010", 3)]);
    c.sides[0].board[2].doomed = true; // Sewer Rat: a 2/3 Turtle (Beast)
    c.process_deaths(0);
    let t = &c.sides[0].board[2];
    assert_eq!(db().def(t.card).id, "BG19_010t");
    // Slamma comes first on the board: 2 → 4, then Leviathan +3
    assert_eq!(t.atk, 2 * 2 + 3);
    assert_eq!(c.sides[0].board[1].sd[1], 6, "Leviathan improved");
    assert!(c.sides[0].gains.sd.iter().any(|&(e, sd)| e == 2 && sd[1] == 6));
}

#[test]
fn beast_deathrattles() {
    let mut c = one_sided(vec![m("BGS_008", 1), m("BG37_326", 2), m("BGDUO31_203", 3)]);
    for i in 0..3 {
        c.sides[0].board[i].doomed = true;
    }
    c.process_deaths(0);
    assert_eq!(c.sides[0].board.len(), 2, "Ghastcoiler: two Deathrattle minions");
    assert!(c.sides[0].board.iter().all(|x| x.has(bgsim::cards::kw::DEATHRATTLE) || db().def(x.card).kw & bgsim::cards::kw::DEATHRATTLE != 0));
    let banana = db().id("BG28_897");
    assert_eq!(c.sides[0].gains.cards, [banana, banana], "Flying Monkey: 2 Bananas");
    assert_eq!(c.sides[0].gains.randoms, [Rand::PartnerDeathrattle]);
}

#[test]
fn rally_cards_and_parrot_mission() {
    let mut wolf = m("BG37_327", 1); // Great Direwolf 6/6
    wolf.atk = 40;
    let mut parrot = m("BG36_763", 2); // Treasure Parrot: 30 damage → Golden Touch
    parrot.atk = 40;
    let mut a = Seat::new(0, true);
    a.board = vec![wolf, parrot];
    let mut b = Seat::new(1, true);
    b.board = (0..4).map(|i| { let mut x = m("BG26_146", 10 + i); x.buff(0, 50); x }).collect();
    let (_, ga, _) = team_combat_full(db(), &[Warband::of(db(), &a)], &[Warband::of(db(), &b)], None, 2);
    let g = &ga[0];
    assert!(g.cards.contains(&db().id("BG37_320")), "Direwolf's Rally: Goldrinn's Blessing");
    assert!(g.cards.contains(&db().id("BG28_830")), "Parrot's mission: Golden Touch");
    assert!(g.sd.iter().any(|&(e, sd)| e == 2 && sd[3] == 1), "mission done, kept for the seat");
}

#[test]
fn permanent_combat_buffs_reach_the_seat() {
    let mut e = Env::new();
    let mut s = Seat::new(0, true);
    s.board.push(m("BG35_602", 5));
    let g = bgsim::combat::Gains { perm: vec![(5, 2, 3)], sd: vec![(5, [0, 9, 0, 0])], ..Default::default() };
    e.ctx().take_gains(&mut s, &g);
    assert_eq!((s.board[0].atk, s.board[0].hp, s.board[0].sd[1]), (3 + 2, 9 + 3, 9));
}

#[test]
fn ribbiting_magician_makes_spells_stronger() {
    let mut c = one_sided(vec![m("BG37_323", 1), m("BG26_146", 2), m("BG26_146", 3), m("BG26_146", 4)]);
    for i in 1..4 {
        c.sides[0].board[i].doomed = true;
    }
    c.process_deaths(0);
    assert_eq!(c.sides[0].gains.spell_buff, (2, 1), "Avenge (3): +{{1}}/+{{2}}");
    let mut e = Env::new();
    let mut s = Seat::new(0, true);
    s.board.push(m("BG26_146", 9));
    e.ctx().take_gains(&mut s, &c.sides[0].gains);
    s.hand.push(m("BG28_897", 10)); // Banana +2/+2
    e.ctx().apply(&mut s, Action::Play(0, 0));
    assert_eq!((s.board[0].atk, s.board[0].hp), (2 + 4, 2 + 3));
}

#[test]
fn ucha_grows_with_spells_wherever_it_is() {
    let mut e = Env::new();
    let mut s = Seat::new(0, true);
    s.board.push(m("BG26_146", 1));
    s.hand.push(m("BG37_330", 2));
    s.hand.push(m("BG28_897", 3));
    e.ctx().apply(&mut s, Action::Play(1, 0));
    assert_eq!(s.hand[0].sd[0], 2 + 2, "+2 per spell (log 2026-12-18)");
    assert_eq!(s.fx.spells_cast, 1);
}

#[test]
fn beast_battlecries() {
    let mut e = Env::new();
    let mut s = Seat::new(0, true);
    s.hand.push(m("BG37_325", 1)); // Young Mukla: 2 Bananas
    e.ctx().apply(&mut s, Action::Play(0, 0));
    assert_eq!(ids(&s.hand), ["BG28_897", "BG28_897"]);
    s.hand.clear();
    s.hand.push(m("BG37_322", 2)); // Great Wolf Cub: Goldrinn's Blessing
    e.ctx().apply(&mut s, Action::Play(0, 1));
    assert_eq!(ids(&s.hand), ["BG37_320"]);
    s.hand.clear();
    s.hand.push(m("BG27_084", 3)); // Sprightly Scarab on the best Beast
    e.ctx().apply(&mut s, Action::Play(0, 2));
    let cub = &s.board[1];
    assert!(cub.has(bgsim::cards::kw::REBORN));
    assert_eq!((cub.atk, cub.hp), (4 + 1, 5 + 1));
}

#[test]
fn cunning_chameleon_copies_a_deathrattle_until_next_turn() {
    let mut e = Env::new();
    let mut s = Seat::new(0, true);
    s.tier = 4;
    s.gold = 5;
    s.board.push(m("BG37_321", 1));
    let mut l = Vec::new();
    e.ctx().legal(&s, true, &mut l);
    assert!(l.contains(&Action::Activate(0, 0)));
    e.ctx().apply(&mut s, Action::Activate(0, 0));
    assert_eq!(s.gold, 3);
    assert!(s.discover.iter().all(|&c| db().def(c).kw & bgsim::cards::kw::DEATHRATTLE != 0));
    let pick = s.discover[0];
    e.ctx().apply(&mut s, Action::Discover(0));
    assert_eq!(s.board[0].attached, [Attached::TempDr { card: pick }]);
    assert!(s.hand.is_empty(), "the card itself isn't gained");
    e.ctx().start_turn(&mut s, 6);
    assert!(s.board[0].attached.is_empty());
}

#[test]
fn elder_moonbeast_buffs_beasts_this_game() {
    let mut e = Env::new();
    let mut s = Seat::new(0, true);
    s.board.push(m("BG37_328", 1));
    s.board.push(m("BG26_800", 2)); // Manasaber (Beast)
    s.hand.push(m("BG28_897", 3));
    e.ctx().apply(&mut s, Action::Play(0, 0));
    assert_eq!((s.fx.beast_atk, s.fx.beast_hp), (3, 3));
    let w = Warband::of(db(), &s);
    assert_eq!(w.board[1].atk, 4 + 3);
}
