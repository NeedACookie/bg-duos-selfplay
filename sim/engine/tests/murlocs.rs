//! Murloc effects: the hand in combat (Choral Mrrrglr, Costume Enthusiast, Diremuck
//! Forager, Flighty Scout, Winterfinner), Battlecry repeats (Young Murk-Eye, Big Brann
//! Play), "after you play" (Bream Counter, Primitive Painter, Gorloc Gardener), spells
//! (Shamanic Tidecaller, Bloodfin Scholar, Squirky, Shoalfin Mystic), Battlecries
//! (Hackerfin, Ambitious Recruit, Primalfin Lookout) and Deathrattle cards.

use bgsim::cards::{kw, race};
use bgsim::combat::{Combat, Side};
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

fn seat(gold: i32) -> Seat {
    let mut s = Seat::new(0, true);
    s.tier = 6;
    s.gold = gold;
    s
}

fn spell(id: &str, eid: u32) -> Minion {
    Minion::new(db(), db().id(id), eid)
}

#[test]
fn hand_in_combat() {
    // Choral Mrrrglr 6/6 + Costume Enthusiast 4/5 with a hand of 3/3 and 10/2
    let mut a = Side::new(vec![m("BG26_354", 1), m("BG34_142", 2)], 1);
    let mut h1 = m("BG26_146", 20);
    h1.atk = 10;
    h1.hp = 2;
    a.hand = vec![m("BG32_330", 21), h1]; // Flighty Scout 3/3, a 10/2
    let mut c = Combat::new(db(), a, Side::new(vec![m("BG26_146", 10)], 1), 1);
    c.start_of_combat(0);
    let b = &c.sides[0].board;
    assert_eq!((b[0].atk, b[0].hp), (6 + 13, 6 + 5), "Choral");
    assert_eq!(b[1].atk, 4 + 10, "Costume Enthusiast");
    assert_eq!(b.len(), 3, "Flighty Scout's copy");
    assert_eq!(db().def(b[2].card).id, "BG32_330");
    // Diremuck Forager summons the highest-Attack Murloc from the hand
    let mut a = Side::new(vec![m("BG27_556", 1)], 1);
    let mut big = m("BG32_330", 30);
    big.atk = 9;
    a.hand = vec![m("BG26_137", 31), big, m("BG26_146", 32)];
    let mut c = Combat::new(db(), a, Side::new(vec![m("BG26_146", 10)], 1), 1);
    c.builders(0);
    assert_eq!(c.sides[0].board.len(), 2);
    assert_eq!(c.sides[0].board[1].atk, 9);
    c.builders(0);
    assert_eq!(c.sides[0].board.len(), 2, "once per combat");
    // Winterfinner: damage buffs a hand minion permanently
    let mut a = Side::new(vec![m("BG29_300", 1)], 1);
    a.hand = vec![m("BG26_146", 40)];
    let mut c = Combat::new(db(), a, Side::new(vec![], 1), 1);
    c.damage(0, 0, 1, false, true);
    assert_eq!(c.sides[0].gains.perm, [(40, 2, 1)]);
}

#[test]
fn battlecries_repeat() {
    let mut e = Env::new();
    // Young Murk-Eye triggers the adjacent Battlecries: Gormling Gourmet gives a Stew
    let mut s = seat(0);
    s.board = vec![m("BG32_336", 1), m("BG22_403", 2), m("BG26_146", 3)];
    e.ctx().apply(&mut s, Action::EndTurn);
    assert_eq!(s.hand.len(), 1);
    assert_eq!(db().def(s.hand[0].card).id, "BG32_337");
    // Big Brann Play: the next Battlecry twice
    let mut s = seat(10);
    s.hand = vec![spell("BGS_Treasures_030", 1), m("BG32_336", 2)];
    e.ctx().apply(&mut s, Action::Play(0, 0));
    assert_eq!(s.fx.extra_bc, 1);
    e.ctx().apply(&mut s, Action::Play(0, 0));
    assert_eq!(s.hand.len(), 2, "two Seafood Stews");
}

#[test]
fn after_you_play() {
    let mut e = Env::new();
    let mut s = seat(10);
    // Bream Counter in hand, Primitive Painter and Gorloc Gardener on the board
    s.board = vec![m("BG33_893", 1), m("BG37_022", 2)];
    s.hand = vec![m("BG26_137", 3), m("BG32_330", 4), m("BG26_146", 5), m("BG26_146", 6)];
    e.ctx().apply(&mut s, Action::Play(1, 0)); // Flighty Scout (T1 Murloc)
    assert_eq!((s.hand[0].atk, s.hand[0].hp), (12, 12), "Bream Counter +6/+6");
    assert_eq!((s.board[1].atk, s.board[1].hp), (3 + 4, 7 + 4), "Painter: Murlocs +4/+4 (itself too)");
    assert_eq!((s.board[0].atk, s.board[0].hp), (3 + 4, 3 + 4), "the Scout too");
    e.ctx().apply(&mut s, Action::Play(1, 0));
    e.ctx().apply(&mut s, Action::Play(1, 0));
    let spells: Vec<_> = s.hand.iter().filter(|x| db().def(x.card).ctype == bgsim::cards::CardType::Spell).collect();
    assert_eq!(spells.len(), 1, "Gardener after 3 minions");
    assert_eq!(db().def(spells[0].card).tier, 3);
}

#[test]
fn spell_effects() {
    let mut e = Env::new();
    // Shamanic Tidecaller: a spell on a Murloc buffs Murlocs in hand and board
    let mut s = seat(10);
    s.board = vec![m("BG36_704", 1), m("BG32_330", 2)];
    s.hand = vec![spell("BG28_520", 3), m("BG26_137", 4)]; // Tricky Trousers
    e.ctx().apply(&mut s, Action::Play(0, 1));
    assert_eq!((s.hand[0].atk, s.hand[0].hp), (6 + 3, 6 + 4));
    assert_eq!((s.board[0].atk, s.board[0].hp), (6 + 3, 9 + 4));
    // Squirky: +3/+3 on a stat spell
    let mut s = seat(10);
    s.board = vec![m("BG37_862", 1), m("BG26_146", 2)];
    let ring = db().id("BG28_168");
    s.hand = vec![Minion::new(db(), ring, 3)];
    let mut legal = Vec::new();
    e.ctx().legal(&s, false, &mut legal);
    assert!(legal.contains(&Action::Activate(0, 0)));
    e.ctx().apply(&mut s, Action::Activate(0, 0));
    assert_eq!(s.gold, 8);
    let before = s.board[1].atk;
    e.ctx().apply(&mut s, Action::Play(0, 0));
    assert_eq!(s.board[1].atk, before + db().def(ring).num(0) + 3);
    // Bloodfin Scholar casts a copy of the left-most spell (the card stays)
    let mut s = seat(0);
    s.board = vec![m("BG37_023", 1)];
    s.hand = vec![Minion::new(db(), ring, 3)];
    e.ctx().apply(&mut s, Action::EndTurn);
    assert_eq!(s.board[0].atk, 6 + db().def(ring).num(0));
    assert_eq!(s.hand.len(), 1);
    // Shoalfin Mystic when sold
    let mut s = seat(0);
    s.board = vec![m("BG32_860", 1)];
    e.ctx().apply(&mut s, Action::Sell(0));
    assert_eq!((s.fx.spell_atk, s.fx.spell_hp), (1, 1));
}

#[test]
fn murloc_battlecries() {
    let mut e = Env::new();
    // Hackerfin: +3/+2, once more per Bonus Keyword (Taunt, Divine Shield here)
    let mut s = seat(10);
    let mut t = m("BG26_146", 1);
    t.kw |= kw::TAUNT | kw::DIVINE_SHIELD;
    s.board = vec![t];
    s.hand = vec![m("BG31_148", 2)];
    let a0 = s.board[0].atk;
    e.ctx().apply(&mut s, Action::Play(0, 1));
    assert_eq!(s.board[0].atk, a0 + 3 * 3);
    // Ambitious Recruit: improved by spells cast this turn
    let mut s = seat(10);
    s.fx.spells_turn = 2;
    s.hand = vec![m("BG37_864", 1), m("BG26_146", 2)];
    let a0 = s.hand[1].atk;
    e.ctx().apply(&mut s, Action::Play(0, 0));
    assert_eq!(s.hand[0].atk, a0 + 18);
    // Primalfin Lookout needs another Murloc
    let mut s = seat(10);
    s.hand = vec![m("BGS_020", 1)];
    e.ctx().apply(&mut s, Action::Play(0, 0));
    assert!(s.discover.is_empty());
    let mut s = seat(10);
    s.board = vec![m("BG32_330", 2)];
    s.hand = vec![m("BGS_020", 1)];
    e.ctx().apply(&mut s, Action::Play(0, 1));
    assert_eq!(s.discover.len(), 3);
    assert!(s.discover.iter().all(|&c| db().def(c).races & race::MURLOC != 0));
}

#[test]
fn murloc_deathrattles() {
    let board = vec![m("BG32_336", 1), m("BG35_143", 2)];
    let mut c = Combat::new(db(), Side::new(board, 1), Side::new(vec![], 1), 1);
    c.sides[0].board[0].doomed = true;
    c.sides[0].board[1].doomed = true;
    c.process_deaths(0);
    assert_eq!(c.sides[0].gains.cards, [db().id("BG32_337"), db().id("BG35_149")]);
}
