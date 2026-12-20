//! Pirate effects: Tavern card costs (Cut-rate Crewman, Hostile Haggler, Crooked Banker,
//! Ruthless Pursuer), Gold spent (Gunpowder Courier, Sky Admiral Rogers, Lovesick
//! Balladist), Bounties (Proud Privateer, Shipwrecked Rascal, Bigwig Bandit, Freedom
//! Fighter), Lockboxes, Aureate Laureate, Hooktusk, Wizened Captain, Wheeled Crewmate.

use bgsim::combat::{Combat, Side};
use bgsim::rng::Rng;
use bgsim::shop::{Action, Pool, Seat, ShopCtx};
use bgsim::spells::{is_bounty, BOUNTIES};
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
fn tavern_costs() {
    let mut e = Env::new();
    let mut s = seat(10);
    let crew = db().id("BG37_238");
    let plain = db().id("BG26_146");
    s.shop = vec![crew, plain, plain];
    let ctx = e.ctx();
    assert_eq!(ctx.price(&s, crew), 2, "Cut-rate Crewman costs 2");
    drop(ctx);
    // Crooked Banker: Activate (1): Tavern cards cost 1 less
    s.board = vec![m("BG37_231", 1)];
    e.ctx().apply(&mut s, Action::Activate(0, 0));
    assert_eq!(s.gold, 9);
    assert_eq!(e.ctx().price_at(&s, 1), 2);
    e.ctx().apply(&mut s, Action::Buy(1));
    assert_eq!(s.gold, 7);
    assert_eq!(s.shop_disc.len(), s.shop.len());
    // Hostile Haggler: two random Tavern cards cost 1 less at the start of the turn
    let mut s = seat(10);
    s.board = vec![m("BG37_031", 1)];
    s.shop = vec![plain, plain, plain, plain];
    s.shop_disc = vec![0; 4];
    e.ctx().start_of_turn(&mut s);
    assert_eq!(s.shop_disc.iter().sum::<i32>(), 2);
    assert_eq!(s.shop_disc.iter().filter(|&&d| d == 1).count(), 2);
    // Ruthless Pursuer: sold → Refresh with two Bounties that cost 1
    let mut s = seat(10);
    s.board = vec![m("BG37_232", 1)];
    e.ctx().apply(&mut s, Action::Sell(0));
    let n = s.shop.len();
    assert!(is_bounty(db(), s.shop[n - 1]) && is_bounty(db(), s.shop[n - 2]));
    assert_eq!(e.ctx().price_at(&s, n - 1), 1);
}

#[test]
fn gold_spent_pirates() {
    let mut e = Env::new();
    let mut s = seat(10);
    // Gunpowder Courier 2/5 (+3/+1 per 5 Gold), Sky Admiral Rogers (Bounty per 10 Gold)
    s.board = vec![m("BG26_810", 1), m("BG33_823", 2)];
    let plain = db().id("BG26_146");
    s.shop = vec![plain, plain, plain];
    e.ctx().apply(&mut s, Action::Buy(0));
    e.ctx().apply(&mut s, Action::Buy(0));
    assert_eq!((s.board[0].atk, s.board[0].hp), (2 + 3, 5 + 1), "6 Gold spent: once");
    e.ctx().apply(&mut s, Action::Buy(0));
    e.ctx().apply(&mut s, Action::Refresh);
    assert_eq!(s.fx.gold_turn, 10);
    assert_eq!((s.board[0].atk, s.board[0].hp), (2 + 6, 5 + 2));
    assert_eq!(s.hand.iter().filter(|x| is_bounty(db(), x.card)).count(), 1, "Rogers");
    // Lovesick Balladist: +2 Health per Gold spent (and its base 2)
    let mut s = seat(10);
    s.fx.gold_turn = 13;
    s.board = vec![m("BG26_810", 1)];
    s.hand = vec![m("BG26_814", 2)];
    e.ctx().apply(&mut s, Action::Play(0, 1));
    assert_eq!(s.board[0].hp, 5 + 28);
}

#[test]
fn bounties() {
    let mut e = Env::new();
    // Proud Privateer: Wealthy Bounty (gain 2 Gold) casts twice
    let mut s = seat(0);
    s.board = vec![m("BG33_825", 1)];
    s.hand = vec![m("BG33_815", 2)];
    e.ctx().apply(&mut s, Action::Play(0, 0));
    assert_eq!(s.gold, 4);
    // Freedom Fighter: buying a 2-cost Bounty buffs Pirates
    let mut s = seat(10);
    s.board = vec![m("BG37_033", 1)];
    s.shop = vec![db().id("BG33_815")];
    e.ctx().apply(&mut s, Action::Buy(0));
    assert_eq!((s.board[0].atk, s.board[0].hp), (11, 11));
    // Shipwrecked Rascal's Battlecry; Rascal Deathrattle and Bigwig Bandit Rally in combat
    let mut s = seat(10);
    s.hand = vec![m("BG33_821", 1)];
    e.ctx().apply(&mut s, Action::Play(0, 0));
    assert!(is_bounty(db(), s.hand[0].card));
    let mut big = m("BG26_146", 10);
    big.hp = 100;
    big.max_hp = 100;
    let mut c = Combat::new(db(), Side::new(vec![m("BG33_822", 1), m("BG33_821", 2)], 1), Side::new(vec![big], 1), 1);
    c.forced_attack(0, 1, 10);
    c.sides[0].board[1].doomed = true;
    c.process_deaths(0);
    let g = &c.sides[0].gains.cards;
    assert_eq!(g.len(), 2);
    assert!(g.iter().all(|&x| BOUNTIES.contains(&db().def(x).id.as_str())));
}

#[test]
fn lockboxes() {
    let mut e = Env::new();
    let mut s = seat(10);
    s.hand = vec![m("BG36_520", 1)];
    e.ctx().apply(&mut s, Action::Play(0, 0));
    assert_eq!(db().def(s.hand[0].card).id, "BG36_520t");
    assert_eq!(s.hand[0].sd[0], 5);
    let mut legal = Vec::new();
    e.ctx().legal(&s, false, &mut legal);
    assert!(!legal.iter().any(|a| matches!(a, Action::Play(0, _))), "Unplayable");
    // a second Breakout opens it 1 turn sooner
    s.hand.push(m("BG36_520", 2));
    e.ctx().apply(&mut s, Action::Play(1, 0));
    assert_eq!(s.hand[0].sd[0], 4);
    for _ in 0..4 {
        e.ctx().start_of_turn(&mut s);
    }
    assert!(s.hand[0].golden, "opened into a Golden minion");
    // Locked-up Mutineer's Deathrattle
    let mut c = Combat::new(db(), Side::new(vec![m("BG36_521", 1)], 1), Side::new(vec![], 1), 1);
    c.sides[0].board[0].doomed = true;
    c.process_deaths(0);
    assert_eq!(c.sides[0].gains.lockbox, [1]);
}

#[test]
fn other_pirates() {
    let mut e = Env::new();
    // Aureate Laureate is bought Golden
    let mut s = seat(10);
    s.shop = vec![db().id("BG32_236")];
    e.ctx().apply(&mut s, Action::Buy(0));
    assert!(s.hand[0].golden);
    assert!(s.rewards.is_empty(), "no Triple Reward");
    // Hooktusk: +1/+1 per Golden minion played; buffs other Pirates after a Discover
    let mut s = seat(10);
    s.board = vec![m("BG36_344", 1), m("BG26_810", 2)];
    s.hand = vec![m("BG32_236_G", 3)];
    e.ctx().apply(&mut s, Action::Play(0, 2));
    assert_eq!(s.board[0].sd[0], 3);
    s.discover = vec![db().id("BG26_146")];
    e.ctx().pool.counts[db().id("BG26_146") as usize] -= 1;
    e.ctx().apply(&mut s, Action::Discover(0));
    assert_eq!((s.board[1].atk, s.board[1].hp), (2 + 3, 5 + 3));
    // Wizened Captain: Pirates +3/+2 per spell
    let mut s = seat(10);
    s.board = vec![m("BG33_826", 1)];
    s.hand = vec![m("BG33_815", 2)];
    e.ctx().apply(&mut s, Action::Play(0, 0));
    assert_eq!((s.board[0].atk, s.board[0].hp), (9, 8));
    // Wheeled Crewmate's Deathrattle
    let mut c = Combat::new(db(), Side::new(vec![m("BGDUO31_207", 1)], 1), Side::new(vec![], 1), 1);
    c.sides[0].board[0].doomed = true;
    c.process_deaths(0);
    assert_eq!(c.sides[0].gains.tier_disc, 1);
}
