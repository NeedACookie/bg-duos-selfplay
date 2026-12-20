//! Timewarped Tavern: visits (offer, Chronum, picks), Timewarped spells, the second hero
//! power, and the Timewarp heroes.

use bgsim::cards::kw;
use bgsim::combat::{Combat, Side};
use bgsim::heroes::Hp;
use bgsim::rng::Rng;
use bgsim::shop::{Action, Pool, Seat, ShopCtx};
use bgsim::timewarp::DISC_VISIT;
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
        Env { pool: Pool::new(db(), true, u16::MAX), rng: Rng::new(11), eid: 1000 }
    }
    fn ctx(&mut self) -> ShopCtx<'_> {
        ShopCtx::new(db(), &mut self.pool, &mut self.rng, &mut self.eid, true)
    }
    fn seat(&mut self) -> Seat {
        let mut s = Seat::new(0, true);
        s.tier = 4;
        s.turn = 7;
        s.gold = 10;
        s
    }
    /// Get Timewarped card `id` (as a visit pick would).
    fn get(&mut self, s: &mut Seat, id: &str) {
        let c = db().id(id);
        self.ctx().tw_get(s, c);
    }
    fn cast_last(&mut self, s: &mut Seat, t: u8) {
        let h = (s.hand.len() - 1) as u8;
        self.ctx().apply(s, Action::Play(h, t));
    }
}

fn m(id: &str, eid: u32) -> Minion {
    Minion::new(db(), db().id(id), eid)
}

#[test]
fn visits_offer_two_and_one_cost_cards_and_spend_chronum() {
    for seed in 0..20 {
        let mut e = Env::new();
        e.rng = Rng::new(seed);
        let mut s = e.seat();
        e.ctx().start_turn(&mut s, 6);
        assert_eq!(s.fx.disc_mode, DISC_VISIT);
        assert_eq!(s.discover.len(), 5);
        let cost = |c: u16| db().def(c).cost;
        assert_eq!(s.discover.iter().filter(|&&c| cost(c) == 2).count(), 2);
        assert!(s.discover.iter().all(|&c| db().def(c).tw == 1));
        // exactly one "Power of …" among the 1-cost cards
        assert_eq!(s.discover.iter().filter(|&&c| cost(c) == 1 && db().def(c).name.starts_with("Power of")).count(), 1);
        // a 1-cost pick leaves the other two 1-cost cards
        let i = s.discover.iter().position(|&c| cost(c) == 1).unwrap();
        e.ctx().apply(&mut s, Action::Discover(i as u8));
        // (a Discover spell bought here could open first; skip those seeds)
        if s.fx.disc_mode != DISC_VISIT {
            continue;
        }
        assert_eq!(s.discover.len(), 2);
        assert!(s.discover.iter().all(|&c| cost(c) == 1));
        e.ctx().apply(&mut s, Action::Discover(0));
        assert!(s.fx.disc_mode != DISC_VISIT && s.tw.chronum == 0);
    }
    // Major on turn 9; a 2-cost pick ends the visit
    let mut e = Env::new();
    let mut s = e.seat();
    e.ctx().start_turn(&mut s, 9);
    assert!(s.discover.iter().all(|&c| db().def(c).tw == 2));
    let i = s.discover.iter().position(|&c| db().def(c).cost == 2).unwrap();
    e.ctx().apply(&mut s, Action::Discover(i as u8));
    assert!(s.fx.disc_mode != DISC_VISIT);
    assert!(s.tw.rest.is_empty());
    // no visit on other turns
    let mut s = e.seat();
    e.ctx().start_turn(&mut s, 7);
    assert!(s.discover.is_empty());
}

#[test]
fn investment_adds_chronum_to_the_next_visit() {
    let mut e = Env::new();
    let mut s = e.seat();
    e.get(&mut s, "BG34_Treasure_300");
    assert!(s.hand.is_empty());
    e.ctx().start_turn(&mut s, 9);
    assert_eq!(s.tw.chronum, 3);
}

#[test]
fn power_of_george_is_a_second_hero_power() {
    let mut e = Env::new();
    let mut s = e.seat();
    s.board = vec![m("BG19_010", 1)];
    e.get(&mut s, "BG34_HeroPowerSpell_006");
    assert_eq!(s.hero2.as_ref().unwrap().hp, Hp::George);
    let mut legal = Vec::new();
    e.ctx().legal(&s, true, &mut legal);
    assert!(legal.contains(&Action::HeroPower2(0)));
    e.ctx().apply(&mut s, Action::HeroPower2(0));
    assert!(s.board[0].has(kw::DIVINE_SHIELD));
    assert_eq!(s.gold, 9);
    e.ctx().legal(&s, true, &mut legal);
    assert!(!legal.iter().any(|a| matches!(a, Action::HeroPower2(_))));
}

#[test]
fn clocksworth_triples_with_two_copies_for_a_coin() {
    let mut e = Env::new();
    let mut s = e.seat();
    e.get(&mut s, "BG37_HeroPowerSpell_001");
    s.board = vec![m("BG19_010", 1)];
    s.shop = vec![db().id("BG19_010")];
    e.ctx().apply(&mut s, Action::Buy(0));
    assert!(s.board.is_empty());
    assert!(s.hand.iter().any(|x| x.golden));
    assert!(s.hand.iter().any(|x| db().def(x.card).id == "BG28_810"));
    assert!(s.rewards.is_empty());
}

#[test]
fn timewarped_spells() {
    let mut e = Env::new();
    // Rat in a Cage: +2/+2, then double
    let mut s = e.seat();
    s.board = vec![m("BG19_010", 1)];
    let (a, h) = (s.board[0].atk, s.board[0].hp);
    e.get(&mut s, "BG34_Treasure_905");
    e.cast_last(&mut s, 0);
    assert_eq!((s.board[0].atk, s.board[0].hp), (2 * (a + 2), 2 * (h + 2)));
    // Strike Oil: +4 max Gold and 4 Gold
    let mut s = e.seat();
    s.max_gold = 7;
    e.get(&mut s, "BG34_Treasure_932");
    e.cast_last(&mut s, 0);
    assert_eq!((s.gold, s.max_gold, s.fx.extra_gold), (14, 11, 4));
    // Goldenizer
    let mut s = e.seat();
    s.board = vec![m("BG19_010", 1)];
    e.get(&mut s, "BG34_Treasure_955");
    e.cast_last(&mut s, 0);
    assert!(s.board[0].golden);
    // Evolution: a Tier 6 minion at 40/40 in its place
    let mut s = e.seat();
    s.board = vec![m("BG19_010", 1)];
    e.get(&mut s, "BG34_Treasure_933");
    e.cast_last(&mut s, 0);
    assert_eq!(s.discover.len(), 3);
    assert!(s.discover.iter().all(|&c| db().def(c).tier == 6));
    let pick = s.discover[0];
    e.ctx().apply(&mut s, Action::Discover(0));
    assert_eq!((s.board[0].card, s.board[0].atk, s.board[0].hp), (pick, 40, 40));
    // Story: every Bonus Keyword
    let mut s = e.seat();
    s.board = vec![m("BG19_010", 1)];
    e.get(&mut s, "BG37_Giant_889");
    e.cast_last(&mut s, 0);
    for k in [kw::TAUNT, kw::DIVINE_SHIELD, kw::REBORN, kw::WINDFURY, kw::VENOMOUS] {
        assert!(s.board[0].has(k));
    }
    // Revelation: a 1-Cost then a 2-Cost Minor Timewarped minion
    let mut s = e.seat();
    e.get(&mut s, "BG34_Treasure_953");
    e.cast_last(&mut s, 0);
    assert!(s.discover.iter().all(|&c| db().def(c).tw == 1 && db().def(c).cost == 1));
    e.ctx().apply(&mut s, Action::Discover(0));
    assert!(s.discover.iter().all(|&c| db().def(c).tw == 1 && db().def(c).cost == 2));
    // Beanstalk: a 1-Cost Major card, locked for a turn
    let mut s = e.seat();
    e.get(&mut s, "BG34_Treasure_301");
    e.cast_last(&mut s, 0);
    assert!(s.discover.iter().all(|&c| db().def(c).tw == 2 && db().def(c).cost == 1));
    e.ctx().apply(&mut s, Action::Discover(0));
    let x = s.hand.last().unwrap().eid;
    assert!(ShopCtx::locked(&s, x));
    e.ctx().start_turn(&mut s, 8);
    assert!(!ShopCtx::locked(&s, x));
    // Lasso: an Enchanted Lasso now and every turn
    let mut s = e.seat();
    e.get(&mut s, "BG34_Treasure_609");
    e.cast_last(&mut s, 0);
    assert_eq!(s.hand.len(), 1);
    e.ctx().start_turn(&mut s, 8);
    assert_eq!(s.hand.iter().filter(|x| db().def(x.card).id == "BG28_512").count(), 2);
    // Piggy Bank: 2 Gold, +1 per turn held
    let mut s = e.seat();
    e.get(&mut s, "BG37_Giant_880");
    e.ctx().start_turn(&mut s, 8);
    let g = s.gold;
    e.cast_last(&mut s, 0);
    assert_eq!(s.gold, g + 3);
}

#[test]
fn timewarp_heroes_visit_early() {
    let mut e = Env::new();
    // Morchie: Minor on turn 5
    let mut s = Seat::new(0, true);
    e.ctx().set_hero(&mut s, db().id("BG34_HERO_004"));
    e.ctx().start_turn(&mut s, 5);
    assert_eq!(s.fx.disc_mode, DISC_VISIT);
    assert!(s.discover.iter().all(|&c| db().def(c).tw == 1));
    // Eternus: turn 1 is a Major visit with no Gold; bought cards locked until 45 Gold
    let mut s = Seat::new(0, true);
    e.ctx().set_hero(&mut s, db().id("BG37_HERO_301"));
    e.ctx().start_turn(&mut s, 1);
    assert_eq!(s.gold, 0);
    assert!(s.discover.iter().all(|&c| db().def(c).tw == 2));
    let mut s = Seat::new(0, true);
    e.ctx().set_hero(&mut s, db().id("BG37_HERO_301"));
    s.gold = 3;
    s.shop = vec![db().id("BG19_010")];
    e.ctx().apply(&mut s, Action::Buy(0));
    assert!(ShopCtx::locked(&s, s.hand[0].eid));
    s.stats.gold_spent = 44;
    s.gold = 3;
    s.shop = vec![db().id("BG19_010")];
    e.ctx().apply(&mut s, Action::Buy(0));
    assert!(!ShopCtx::locked(&s, s.hand[0].eid));
}

fn big() -> Minion {
    let mut x = m("BG25_001", 50);
    x.atk = 1;
    x.hp = 100;
    x.max_hp = 100;
    x
}

#[test]
fn minor_minions_in_the_shop() {
    let mut e = Env::new();
    let id = |x: &str| db().id(x);
    // Alleycat: a Tabbycat with its stats at the end of the turn; Botani: a minion of your Tier
    let mut s = e.seat();
    s.board = vec![m("BG34_Giant_009", 1), m("BG34_Giant_594", 2)];
    e.ctx().apply(&mut s, Action::EndTurn);
    assert_eq!(s.board.len(), 3);
    assert_eq!((s.board[1].card, s.board[1].atk, s.board[1].hp), (id("BG_CFM_315t"), 7, 7));
    assert_eq!(s.hand.len(), 1);
    assert_eq!(db().def(s.hand[0].card).tier, 4);
    // Tipper: +1 maximum Gold for 1, once per turn
    let mut s = e.seat();
    s.max_gold = 8;
    s.board = vec![m("BG34_Giant_604", 1)];
    e.ctx().apply(&mut s, Action::Activate(0, 0));
    assert_eq!((s.gold, s.max_gold, s.fx.extra_gold), (9, 9, 1));
    let mut legal = Vec::new();
    e.ctx().legal(&s, true, &mut legal);
    assert!(!legal.iter().any(|a| matches!(a, Action::Activate(..))));
    e.ctx().start_turn(&mut s, 8);
    e.ctx().legal(&s, true, &mut legal);
    assert!(legal.contains(&Action::Activate(0, 0)));
    // Fruit Vendor: 3 Bananas
    let mut s = e.seat();
    s.board = vec![m("BG37_Giant_301", 1)];
    e.ctx().apply(&mut s, Action::Activate(0, 0));
    assert_eq!(s.hand.iter().filter(|x| x.card == id("BG28_897")).count(), 3);
    // Devourer: consume a minion for its stats and 3 Gold
    let mut s = e.seat();
    s.board = vec![m("BG34_Giant_583", 1), m("BG19_010", 2)];
    let (a, h) = (s.board[1].atk, s.board[1].hp);
    e.ctx().apply(&mut s, Action::Activate(0, 1));
    assert_eq!(s.board.len(), 1);
    assert_eq!((s.board[0].atk, s.board[0].hp, s.gold), (5 + a, 5 + h, 10 - 1 + 3));
    // Clan Trainer: the two lowest-Attack minions double
    let mut s = e.seat();
    s.board = vec![m("BG37_Giant_891", 1), m("BG19_010", 2), m("BG25_001", 3)];
    let before: Vec<(i32, i32)> = s.board.iter().map(|x| (x.atk, x.hp)).collect();
    e.ctx().apply(&mut s, Action::Activate(0, 0));
    let doubled = s.board.iter().zip(&before).filter(|(x, b)| (x.atk, x.hp) == (2 * b.0, 2 * b.1)).count();
    assert_eq!(doubled, 2);
    assert_eq!(s.gold, 7);
    // Sailor: an extra Pirate on Refresh; Lubber: an extra spell and +2/+2 on spells
    let mut s = e.seat();
    s.board = vec![m("BG34_Giant_589", 1), m("BG34_Giant_066", 2)];
    e.ctx().apply(&mut s, Action::Refresh);
    let n = bgsim::spells::shop_minions(db(), &s);
    assert_eq!(n, s.shop_size() + 1);
    assert!(db().def(s.shop[n - 1]).races & bgsim::cards::race::PIRATE != 0);
    assert_eq!(s.shop.len() - n, 2);
    let (a, h) = (s.board[0].atk, s.board[0].hp);
    e.ctx().give(&mut s, m("BG28_897", 9));
    e.ctx().apply(&mut s, Action::Play(0, 0));
    assert_eq!((s.board[0].atk, s.board[0].hp), (a + 4, h + 4));
    // Busker: 1 Gold next turn
    let mut s = e.seat();
    s.hand = vec![m("BG34_Giant_001", 1)];
    e.ctx().apply(&mut s, Action::Play(0, 0));
    e.ctx().start_turn(&mut s, 8);
    assert_eq!(s.gold, 11);
    // Recyclebot: 2 Satellites with its stats when sold; Skipper: a Tier 1 minion per Tier 2 sold
    let mut s = e.seat();
    s.board = vec![m("BG37_Giant_170", 1)];
    e.ctx().apply(&mut s, Action::Sell(0));
    assert_eq!(s.hand.iter().filter(|x| x.card == id("BG31_171t") && x.atk == 6 && x.hp == 8).count(), 2);
    let mut s = e.seat();
    let t2 = (0..db().defs.len() as u16).find(|&c| { let d = db().def(c); d.pool && d.tier == 2 && d.ctype == bgsim::cards::CardType::Minion && d.base.is_none() && d.sfx == bgsim::shopfx::Sfx::None }).unwrap();
    s.board = vec![m("BG34_Giant_072", 1), Minion::new(db(), t2, 2)];
    e.ctx().apply(&mut s, Action::Sell(1));
    assert_eq!(s.hand.len(), 1);
    assert_eq!(db().def(s.hand[0].card).tier, 1);
    // Elise: after 5 Refreshes the highest-Tier Tavern minion turns Golden
    let mut s = e.seat();
    s.gold = 20;
    s.board = vec![m("BG34_Giant_038", 1)];
    for _ in 0..5 {
        e.ctx().apply(&mut s, Action::Refresh);
    }
    assert!(s.shop.iter().any(|&c| db().def(c).is_golden()));
    // Duke: +3/+3 per discard so far; Tumor: gains a discarded minion's stats
    let mut s = e.seat();
    s.fx.discards = 2;
    e.get(&mut s, "BG37_Giant_523");
    assert_eq!((s.hand[0].atk, s.hand[0].hp), (9, 9));
    s.board = vec![m("BG37_Giant_525", 1)];
    s.hand.push(m("BG19_010", 5));
    let (a, h) = (s.hand[1].atk, s.hand[1].hp);
    e.ctx().discard(&mut s, 1);
    assert_eq!((s.board[0].atk, s.board[0].hp), (2 + a, 8 + h));
    assert_eq!((s.hand[0].atk, s.hand[0].hp), (12, 12));
    // Archer: its Spellcraft spell for the turn, gone at its end
    let mut s = e.seat();
    s.board = vec![m("BG34_Giant_212", 1)];
    e.ctx().start_turn(&mut s, 8);
    assert_eq!(s.hand.len(), 1);
    e.ctx().apply(&mut s, Action::Play(0, 0));
    assert_eq!(s.board[0].atk, 4 + 12);
    s.board.push(m("BG34_Giant_212", 2));
    e.ctx().start_turn(&mut s, 9);
    let s0 = s.hand.len();
    e.ctx().apply(&mut s, Action::EndTurn);
    assert!(s.hand.len() < s0 || s.fx.disc_mode == bgsim::timewarp::DISC_VISIT);
}

#[test]
fn minor_minions_in_combat() {
    let id = |x: &str| db().id(x);
    // Ragnaros: its Attack to the highest-Health enemy
    let mut weak = m("BG19_010", 51);
    weak.hp = 5;
    let mut c = Combat::new(db(), Side::new(vec![m("BG34_Giant_580", 1)], 1), Side::new(vec![weak, big()], 1), 1);
    c.start_of_combat(0);
    assert_eq!(c.sides[1].board[1].hp, 100 - 8);
    // Kil'rek: a random Demon; Busker: Gold next turn; Cub: Goldrinn's Blessing
    let mut c = Combat::new(db(), Side::new(vec![m("BG34_Giant_584", 1), m("BG34_Giant_001", 2), m("BG37_Giant_302", 3)], 1), Side::new(vec![], 1), 1);
    for x in c.sides[0].board.iter_mut() {
        x.doomed = true;
    }
    c.process_deaths(0);
    let g = &c.sides[0].gains;
    assert_eq!(g.randoms, [bgsim::combat::Rand::Race(bgsim::cards::race::DEMON)]);
    assert_eq!(g.gold_next, 1);
    assert_eq!(g.cards, [id("BG37_320")]);
    // Hyena: +3/+4 permanently per friendly Beast death; Saurolisk: +5/+4 per Deathrattle
    let mut c = Combat::new(db(), Side::new(vec![m("BG34_Giant_581", 1), m("BG37_Giant_302", 2), m("BG34_Giant_202", 3)], 1), Side::new(vec![], 1), 1);
    c.sides[0].board[1].doomed = true;
    c.process_deaths(0);
    assert_eq!((c.sides[0].board[0].atk, c.sides[0].board[0].hp), (6, 8));
    assert_eq!((c.sides[0].board[1].atk, c.sides[0].board[1].hp), (10, 8));
    assert!(c.sides[0].gains.perm.contains(&(1, 3, 4)) && c.sides[0].gains.perm.contains(&(3, 5, 4)));
    // Scourfin: a hand minion +10/+10, summoned for this combat
    let mut a = Side::new(vec![m("BG34_Giant_017", 1)], 1);
    a.hand = vec![m("BG19_010", 9)];
    let (ha, hh) = (a.hand[0].atk, a.hand[0].hp);
    let mut c = Combat::new(db(), a, Side::new(vec![], 1), 1);
    c.sides[0].board[0].doomed = true;
    c.process_deaths(0);
    assert_eq!((c.sides[0].board[0].card, c.sides[0].board[0].atk, c.sides[0].board[0].hp), (id("BG19_010"), ha + 10, hh + 10));
    assert_eq!(c.sides[0].gains.perm, [(9, 10, 10)]);
    // Murcules: a kill gives the left-most hand minion +6/+6
    let mut a = Side::new(vec![m("BG34_Giant_207", 1)], 1);
    a.hand = vec![m("BG19_010", 9)];
    let mut weak = m("BG19_010", 51);
    weak.hp = 1;
    let mut c = Combat::new(db(), a, Side::new(vec![weak], 1), 1);
    c.forced_attack(0, 1, 51);
    assert_eq!(c.sides[0].gains.perm, [(9, 6, 6)]);
    // Copter: Avenge (3) gets a Mech
    let mut c = Combat::new(db(), Side::new(vec![m("BG34_Giant_302", 1), m("BG19_010", 2), m("BG19_010", 3), m("BG19_010", 4)], 1), Side::new(vec![], 1), 1);
    for i in 1..4 {
        c.sides[0].board[i].doomed = true;
    }
    c.process_deaths(0);
    assert_eq!(c.sides[0].gains.randoms, [bgsim::combat::Rand::Race(bgsim::cards::race::MECH)]);
    // Winner survives → listed for its Triple Reward
    let mut c = Combat::new(db(), Side::new(vec![m("BG34_Giant_039", 7)], 1), Side::new(vec![], 1), 1);
    c.end_of_combat(0);
    assert_eq!(c.sides[0].gains.survivors, [7]);
}

/// A minion of `race` with no modelled effect (and no Battlecry).
fn plain(race: u16) -> Minion {
    let c = (0..db().defs.len() as u16).find(|&c| {
        let d = db().def(c);
        d.ctype == bgsim::cards::CardType::Minion && d.base.is_none() && d.races == race && d.tw == 0
            && d.sfx == bgsim::shopfx::Sfx::None && d.fx == bgsim::effects::Fx::None
            && d.kw & !(kw::TAUNT | kw::WINDFURY | kw::STEALTH) == 0 && d.atk > 0
    }).unwrap_or_else(|| panic!("no plain minion of race {race}"));
    Minion::new(db(), c, 77)
}

#[test]
fn major_minions_in_the_shop() {
    use bgsim::cards::race;
    let mut e = Env::new();
    let id = |x: &str| db().id(x);
    // Siren: after you play a Naga, all your Naga get +6/+10
    let mut s = e.seat();
    s.board = vec![m("BG34_PreMadeChamp_058", 1)];
    let mut n = plain(race::NAGA);
    n.eid = 2;
    let (a, h) = (n.atk, n.hp);
    s.hand = vec![n];
    e.ctx().apply(&mut s, Action::Play(0, 1));
    assert_eq!((s.board[0].atk, s.board[0].hp), (12, 24));
    assert_eq!((s.board[1].atk, s.board[1].hp), (a + 6, h + 10));
    // Bloodbinder: Activate gets 5 Blood Gems
    let mut s = e.seat();
    s.board = vec![m("BG34_PreMadeChamp_076", 1)];
    e.ctx().apply(&mut s, Action::Activate(0, 0));
    assert_eq!(s.hand.iter().filter(|x| x.card == id("BG20_GEM")).count(), 5);
    assert_eq!(s.gold, 8);
    // Nether Construct: Tavern minions' stats double
    let mut s = e.seat();
    e.ctx().refill(&mut s);
    s.board = vec![m("BG37_Giant_831", 1)];
    let before: Vec<(i32, i32)> = (0..2).map(|i| { let d = db().def(s.shop[i]); (d.atk + s.shop_buff[i].0, d.hp + s.shop_buff[i].1) }).collect();
    e.ctx().apply(&mut s, Action::Activate(0, 0));
    for i in 0..2 {
        let d = db().def(s.shop[i]);
        assert_eq!((d.atk + s.shop_buff[i].0, d.hp + s.shop_buff[i].1), (2 * before[i].0, 2 * before[i].1));
    }
    // Murky: +2/+2 at the end of the turn, +1/+1 more per Battlecry triggered this game
    let mut s = e.seat();
    s.board = vec![m("BG34_Giant_206", 1)];
    s.tw.battlecries = 3;
    e.ctx().apply(&mut s, Action::EndTurn);
    assert_eq!((s.board[0].atk, s.board[0].hp), (10, 10));
    // Flat Tusk: every 5 Gold spent plays a Blood Gem on your Quilboar
    let mut s = e.seat();
    s.board = vec![m("BG37_Giant_810", 1)];
    e.ctx().gold_spent(&mut s, 4);
    assert_eq!(s.board[0].atk, 9);
    e.ctx().gold_spent(&mut s, 1);
    assert_eq!((s.board[0].atk, s.board[0].hp), (10, 7));
    // Mystic: after 3 Murlocs sold, Tavern spells give +2/+1 more
    let mut s = e.seat();
    s.board = vec![m("BG34_Giant_320", 1)];
    for i in 0..3 {
        let mut x = plain(race::MURLOC);
        x.eid = 10 + i;
        s.board.push(x);
        e.ctx().apply(&mut s, Action::Sell(1));
    }
    assert_eq!((s.fx.spell_atk, s.fx.spell_hp), (2, 1));
    // Kil'jaeden: each Refresh adds two Demons with +11/+11
    let mut s = e.seat();
    s.board = vec![m("BG34_Giant_313", 1)];
    e.ctx().apply(&mut s, Action::Refresh);
    let demons = (0..s.shop.len()).filter(|&i| db().def(s.shop[i]).races & race::DEMON != 0 && s.shop_buff[i].0 >= 11).count();
    assert!(demons >= 2);
    // K'Thir: discard the hand; +3/+3 per card to your minions
    let mut s = e.seat();
    s.board = vec![m("BG37_Giant_526", 1)];
    s.hand = vec![m("BG28_897", 5), m("BG28_897", 6)];
    e.ctx().apply(&mut s, Action::Activate(0, 0));
    assert!(s.hand.is_empty());
    assert_eq!((s.board[0].atk, s.board[0].hp), (7 + 6, 8 + 6));
    // Concierge: Tavern spells that give stats cost 1 less
    let mut s = e.seat();
    let banana = id("BG28_897");
    let p = e.ctx().price(&s, banana);
    s.board = vec![m("BG37_Giant_231", 1)];
    assert_eq!(e.ctx().price(&s, banana), (p - 1).max(0));
}

#[test]
fn major_minions_in_combat() {
    let id = |x: &str| db().id(x);
    // Amalgadon: two Plants; Plunderer: +2 maximum Gold
    let mut c = Combat::new(db(), Side::new(vec![m("BG37_Giant_900", 1), m("BG34_PreMadeChamp_067", 2)], 1), Side::new(vec![], 1), 1);
    for x in c.sides[0].board.iter_mut() {
        x.doomed = true;
    }
    c.process_deaths(0);
    assert_eq!(c.sides[0].board.iter().filter(|x| x.card == id("BG_UNG_999t2t1")).count(), 2);
    assert_eq!(c.sides[0].gains.max_gold, 2);
    // Immortal: Start of Combat, gains the adjacent minions' stats
    let (l, r) = (m("BG19_010", 2), m("BG25_001", 3));
    let want = (8 + l.atk + r.atk, 8 + l.hp + r.hp);
    let mut c = Combat::new(db(), Side::new(vec![l, m("BG34_Giant_597", 1), r], 1), Side::new(vec![big()], 1), 1);
    c.start_of_combat(0);
    assert_eq!((c.sides[0].board[1].atk, c.sides[0].board[1].hp), want);
    // Hardlight: a friendly Divine Shield blocking 5 damage gives it +5 Attack
    let mut c = Combat::new(db(), Side::new(vec![m("BG37_176", 1)], 1), Side::new(vec![], 1), 1);
    c.damage(0, 0, 5, false, false);
    assert_eq!(c.sides[0].board[0].atk, 12);
    // Hag: the Undead to its right comes back with full Health
    let mut u = plain(bgsim::cards::race::UNDEAD);
    u.eid = 2;
    u.atk += 10;
    let (ua, uh) = (u.atk, u.max_hp);
    let mut c = Combat::new(db(), Side::new(vec![m("BG34_Giant_342", 1), u], 1), Side::new(vec![big()], 1), 1);
    c.start_of_combat(0);
    c.sides[0].board[1].doomed = true;
    c.process_deaths(0);
    assert_eq!((c.sides[0].board[1].atk, c.sides[0].board[1].hp), (ua, uh));
    // Sabercat: a friendly Deathrattle minion dies → Tavern spells +2 Attack this game
    let mut c = Combat::new(db(), Side::new(vec![m("BG37_Giant_823", 1), m("BG34_PreMadeChamp_067", 2)], 1), Side::new(vec![], 1), 1);
    c.sides[0].board[1].doomed = true;
    c.process_deaths(0);
    assert_eq!(c.sides[0].gains.spell_buff.0, 2);
    // Golden numbers aren't doubled twice: golden Hyena gains +6/+8 per Beast
    let mut c = Combat::new(db(), Side::new(vec![m("BG34_Giant_581_G", 1), m("BG37_Giant_302", 2)], 1), Side::new(vec![], 1), 1);
    let (a, h) = (c.sides[0].board[0].atk, c.sides[0].board[0].hp);
    c.sides[0].board[1].doomed = true;
    c.process_deaths(0);
    assert_eq!((c.sides[0].board[0].atk, c.sides[0].board[0].hp), (a + 6, h + 8));
}

#[test]
fn replicator_pays_its_discard_so_the_chain_ends() {
    use bgsim::combat::mk;
    let rep = |hand: usize, eid: u32| {
        let mut s = Side::new(vec![mk(db(), "BG37_515", eid)], 6);
        s.hand = (0..hand).map(|i| mk(db(), "BGS_004", eid + 10 + i as u32)).collect();
        s
    };
    // two Replicators with empty hands: no summons, the combat ends at once
    let mut c = Combat::new(db(), rep(0, 1), rep(0, 100), 3);
    c.run();
    assert!(c.steps < 20, "steps {}", c.steps);
    assert!(c.sides.iter().all(|s| s.board.is_empty()));
    // 4 cards in one hand against 3 Replicators: two re-summons (each discards 2), then it stops
    let three = Side::new((0..3).map(|i| mk(db(), "BG37_515", 100 + i)).collect(), 6);
    let mut c = Combat::new(db(), rep(4, 1), three, 3);
    c.run();
    assert!(c.steps < 50, "steps {}", c.steps);
    assert_eq!(c.sides[0].gains.discard_right, 4);
    assert!(c.sides[0].hand.is_empty());
    // golden: one golden copy per Deathrattle
    let mut a = Side::new(vec![mk(db(), "BG37_515_G", 1)], 6);
    a.hand = (0..2).map(|i| mk(db(), "BGS_004", 20 + i)).collect();
    let b = Side::new(vec![mk(db(), "BGS_004", 100)], 6);
    let mut c = Combat::new(db(), a, b, 3);
    c.run();
    assert!(c.sides[0].board.iter().all(|m| db().def(m.card).id == "BG37_515_G"));
}
