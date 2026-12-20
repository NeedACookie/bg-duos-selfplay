//! Heroes of the later batch (`src/heroes2.rs`).

use bgsim::cards::kw;
use bgsim::combat::{Combat, Gains, Side};
use bgsim::game::{Game, Warband};
use bgsim::heroes::{self, Hp};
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
        Env { pool: Pool::new(db(), true, u16::MAX), rng: Rng::new(11), eid: 1000 }
    }
    fn ctx(&mut self) -> ShopCtx<'_> {
        ShopCtx::new(db(), &mut self.pool, &mut self.rng, &mut self.eid, true)
    }
    fn seat(&mut self, hero: &str, gold: i32) -> Seat {
        let mut s = Seat::new(0, true);
        s.tier = 4;
        s.turn = 5;
        self.ctx().set_hero(&mut s, db().id(hero));
        s.gold = gold;
        s
    }
}

fn m(id: &str, eid: u32) -> Minion {
    Minion::new(db(), db().id(id), eid)
}

fn big(eid: u32) -> Minion {
    let mut x = m("BG25_001", eid);
    x.atk = 1;
    x.hp = 100;
    x.max_hp = 100;
    x.kw = 0;
    x
}

fn powers(e: &mut Env, s: &Seat) -> Vec<Action> {
    let mut v = Vec::new();
    e.ctx().legal(s, true, &mut v);
    v.into_iter().filter(|a| matches!(a, Action::HeroPower(_))).collect()
}

#[test]
fn classified() {
    for (h, hp) in [
        ("BG21_HERO_030", Hp::Sneed), ("BG21_HERO_010", Hp::Scabbs), ("TB_BaconShop_HERO_93", Hp::NZoth),
        ("BG27_HERO_801", Hp::Thorim), ("BGDUO_HERO_101", Hp::Floop), ("BG22_HERO_000", Hp::Tavish),
        ("BG35_HERO_001", Hp::Genn), ("TB_BaconShop_HERO_14", Hp::Wagtoggle), ("BG23_HERO_306", Hp::Sylvanas),
        ("TB_BaconShop_HERO_21", Hp::Akazamzarak), ("BG22_HERO_004", Hp::Varden), ("BG22_HERO_007", Hp::Azshara),
        ("BG22_HERO_001", Hp::Brukan), ("TB_BaconShop_HERO_37", Hp::Jaraxxus), ("TB_BaconShop_HERO_40", Hp::Finley),
        ("BG22_HERO_201", Hp::Faelin), ("BG20_HERO_202", Hp::Nguyen), ("TB_BaconShop_HERO_70", Hp::Bigglesworth),
        ("TB_BaconShop_HERO_72", Hp::Barov), ("BG23_HERO_303", Hp::Holmes), ("BG23_HERO_304", Hp::Vashj),
        ("BG21_HERO_000", Hp::Cariel), ("BG20_HERO_282", Hp::Tamsin), ("BG20_HERO_283", Hp::Galewing),
        ("BG24_HERO_204", Hp::Enhanceo), ("BGDUO_HERO_100", Hp::Nameless),
    ] {
        let p = db().def(db().id(h)).hero_power.unwrap();
        assert_eq!(db().def(p).hp_fx, hp, "{h}");
    }
}

#[test]
fn start_of_game_heroes() {
    let mut e = Env::new();
    // Sneed and N'Zoth start with their minion
    let s = e.seat("BG21_HERO_030", 0);
    assert_eq!(s.board[0].card, db().id("BG21_HERO_030t"));
    let s = e.seat("TB_BaconShop_HERO_93", 0);
    assert_eq!(s.board[0].card, db().id("TB_BaconShop_HP_105t"));
    // Finley: Discover a Hero Power; the pick replaces it
    let mut s = e.seat("TB_BaconShop_HERO_40", 0);
    assert_eq!(s.discover.len(), 3);
    let p = s.discover[1];
    e.ctx().apply(&mut s, Action::Discover(1));
    assert_eq!(s.hero.power, p);
    assert!(heroes2_poolable(db().def(p).hp_fx));
    // Thorim: the Tier 7 minion arrives after 60 Gold spent
    let mut s = e.seat("BG27_HERO_801", 20);
    let c = s.hero.sd[0] as u16;
    assert_eq!(db().def(c).tier, 7);
    s.stats.gold_spent = 57;
    e.ctx().refill(&mut s);
    e.ctx().apply(&mut s, Action::Buy(0));
    assert!(s.hand.iter().any(|x| x.card == c), "got the tier 7 minion");
    // Faelin: skips turn 1, gets the Tier 2 pick on reaching Tier 2
    let mut s = e.seat("BG22_HERO_201", 0);
    s.tier = 1;
    e.ctx().start_turn(&mut s, 1);
    assert!(s.done && s.gold == 0);
    let c2 = s.hero.sd[0] as u16;
    assert_eq!(db().def(c2).tier, 2);
    s.gold = 10;
    s.tier_cost = 5;
    s.done = false;
    e.ctx().apply(&mut s, Action::TierUp);
    assert!(s.hand.iter().any(|x| x.card == c2));
    // Nameless One copies the teammate's power (Duos)
    for seed in 0..40 {
        let mut g = Game::new(db(), true, seed);
        let h = db().id("BGDUO_HERO_100");
        let mut picks: Vec<u16> = g.seats.iter().map(|s| s.hero.hero).collect();
        picks[0] = h;
        g.set_heroes(&picks);
        let p = g.partner(0).unwrap();
        assert_eq!(g.seats[0].hero.power, g.seats[p].hero.power);
    }
}

fn heroes2_poolable(hp: Hp) -> bool {
    bgsim::heroes2::poolable(hp)
}

#[test]
fn shop_powers() {
    let mut e = Env::new();
    // Scabbs: a plain copy of a minion from the last opponent
    let mut s = e.seat("BG21_HERO_010", 5);
    assert!(powers(&mut e, &s).is_empty(), "no opponent seen yet");
    s.hero.last_opp = vec![db().id("BG19_010"), db().id("BG25_001")];
    let before = e.pool.counts.clone();
    e.ctx().apply(&mut s, Action::HeroPower(0));
    assert_eq!(s.gold, 3);
    assert_eq!(s.discover.len(), 2);
    e.ctx().apply(&mut s, Action::Discover(0));
    assert_eq!(s.hand.len(), 1);
    assert_eq!(e.pool.counts, before, "copies don't touch the pool");
    // Akazamzarak: Secrets for the battlefield, used up when they trigger
    let mut s = e.seat("TB_BaconShop_HERO_21", 0);
    e.ctx().apply(&mut s, Action::HeroPower(0));
    assert_eq!(s.discover.len(), 3);
    e.ctx().apply(&mut s, Action::Discover(0));
    assert_eq!(s.hero.secrets.len(), 1);
    let w = Warband::of(db(), &s);
    assert_eq!(w.side().secrets, s.hero.secrets);
    let mut g = Gains::default();
    g.secrets_used = s.hero.secrets.clone();
    e.ctx().take_gains(&mut s, &g);
    assert!(s.hero.secrets.is_empty());
    // Cariel: +1/+1 to a minion; after combat an extra minion
    let mut s = e.seat("BG21_HERO_000", 0);
    s.board = vec![big(1), big(2)];
    e.ctx().apply(&mut s, Action::HeroPower(0));
    assert_eq!(s.board.iter().map(|x| x.atk).sum::<i32>(), 3);
    e.ctx().take_gains(&mut s, &Gains::default());
    assert_eq!(s.hero.sd[0], 1);
    // Tavish: a Tavern minion is loaded for the next combat
    let mut s = e.seat("BG22_HERO_000", 0);
    e.ctx().refill(&mut s);
    let n = s.shop.len();
    e.ctx().apply(&mut s, Action::HeroPower(0));
    assert_eq!(s.shop.len(), n - 1);
    assert!(s.hero.sd[0] >= 1);
    assert!(heroes::combat_power(db(), &s).is_some());
    // Galewing: Ironforge pays 2 Gold two turns later
    let mut s = e.seat("BG20_HERO_283", 0);
    e.ctx().apply(&mut s, Action::HeroPower(1));
    e.ctx().start_turn(&mut s, 6);
    assert_eq!(s.gold, 8);
    e.ctx().start_turn(&mut s, 7);
    assert_eq!(s.gold, 11);
    // Varden: a Refresh copies the highest-Tier minion; both stay for the next Refresh
    let mut s = e.seat("BG22_HERO_004", 10);
    e.ctx().refill(&mut s);
    e.ctx().apply(&mut s, Action::Refresh);
    assert_eq!(s.hero.kept.len(), 2);
    let c = s.hero.kept[0];
    assert!(s.shop.iter().filter(|&&x| x == c).count() >= 2);
    e.ctx().apply(&mut s, Action::Refresh);
    assert!(s.shop.iter().filter(|&&x| x == c).count() >= 2);
    assert_eq!(s.shop.len(), s.shop_buff.len());
    // Azshara: 30 Attack on board → Naga Conquest
    let mut s = e.seat("BG22_HERO_007", 0);
    let mut x = big(1);
    x.atk = 30;
    s.board = vec![x];
    e.ctx().end_of_turn(&mut s);
    assert_eq!(s.hero.hp, Hp::NagaConquest);
    // Lady Vashj: a Spellcraft spell each turn, gone at its end
    let mut s = e.seat("BG23_HERO_304", 0);
    e.ctx().start_turn(&mut s, 6);
    assert_eq!(s.hand.len(), 1);
    e.ctx().end_of_turn(&mut s);
    assert!(s.hand.is_empty());
    // Nguyen: two new powers to choose from each turn
    let mut s = e.seat("BG20_HERO_202", 0);
    e.ctx().start_turn(&mut s, 1);
    assert_eq!(s.discover.len(), 2);
    e.ctx().apply(&mut s, Action::Discover(0));
    s.discover.clear();
    e.ctx().start_turn(&mut s, 2);
    assert_eq!(s.discover.len(), 2);
    // Genn: two powers on turn 4
    let mut s = e.seat("BG35_HERO_001", 0);
    e.ctx().start_turn(&mut s, 4);
    assert!(s.hero2.is_some());
    assert_eq!(s.discover.len(), 3);
    // Jaraxxus: 150 damage dealt → Nether Portal (2 Demons a turn)
    let mut s = e.seat("TB_BaconShop_HERO_37", 0);
    let mut g = Gains::default();
    g.dealt = 150;
    e.ctx().take_gains(&mut s, &g);
    assert_eq!(s.hero.hp, Hp::NetherPortal);
    e.ctx().start_turn(&mut s, 6);
    assert_eq!(s.hand.len(), 2);
}

#[test]
fn combat_hero_powers() {
    let side = |board: Vec<Minion>, s: &Seat| {
        let mut w = Warband::plain(board, 4);
        w.hero_power = heroes::combat_power(db(), s);
        w.side()
    };
    let mut e = Env::new();
    // Bru'kan, Fire: double the left-most minion's Attack
    let mut s = e.seat("BG22_HERO_001", 0);
    e.ctx().apply(&mut s, Action::HeroPower(1));
    let mut c = Combat::new(db(), side(vec![m("BG19_010", 1)], &s), Side::new(vec![big(50)], 1), 1);
    c.start_of_combat(0);
    assert_eq!(c.sides[0].board[0].atk, 6);
    // Bru'kan, Water: Divine Shield and Taunt on the right-most
    let mut s = e.seat("BG22_HERO_001", 0);
    e.ctx().apply(&mut s, Action::HeroPower(2));
    let mut c = Combat::new(db(), side(vec![big(1), big(2)], &s), Side::new(vec![big(50)], 1), 1);
    c.start_of_combat(0);
    assert!(c.sides[0].board[1].has(kw::DIVINE_SHIELD) && c.sides[0].board[1].has(kw::TAUNT));
    // Tamsin: the lowest-Attack minion's death gives the others its stats
    let s = e.seat("BG20_HERO_282", 0);
    let mut weak = big(1);
    weak.atk = 0;
    weak.hp = 5;
    weak.max_hp = 5;
    let mut c = Combat::new(db(), side(vec![weak, big(2)], &s), Side::new(vec![big(50)], 1), 1);
    c.start_of_combat(0);
    c.sides[0].board[0].doomed = true;
    c.process_deaths(0);
    assert_eq!((c.sides[0].board[0].atk, c.sides[0].board[0].hp), (1, 105));
    // Wagtoggle: a minion of each type +N/+N
    let mut s = e.seat("TB_BaconShop_HERO_14", 0);
    s.stats.gold_spent = 20;
    let mut c = Combat::new(db(), side(vec![m("BG19_010", 1)], &s), Side::new(vec![big(50)], 1), 1);
    c.start_of_combat(0);
    assert_eq!(c.sides[0].board[0].atk, 3 + 3);
    // Floop: the chosen minion turns into the teammate's highest-Tier minion
    let mut s = e.seat("BGDUO_HERO_101", 0);
    s.board = vec![big(1)];
    e.ctx().apply(&mut s, Action::HeroPower(0));
    let mut w = Warband::plain(s.board.clone(), 4);
    w.hero_power = heroes::combat_power(db(), &s);
    w.mate = vec![m("BG19_010", 7), m("BG27_016", 8)];
    let mut c = Combat::new(db(), w.side(), Side::new(vec![big(50)], 1), 1);
    c.start_of_combat(0);
    assert_eq!(c.sides[0].board[0].card, db().id("BG27_016"));
    // Sneed's Shredder: summons the highest-Health hand minion with Divine Shield
    let mut w = Warband::plain(vec![m("BG21_HERO_030t", 1)], 4);
    w.hand = vec![m("BG19_010", 2), big(3)];
    let mut c = Combat::new(db(), w.side(), Side::new(vec![], 1), 1);
    c.sides[0].board[0].doomed = true;
    c.process_deaths(0);
    assert_eq!(c.sides[0].board.len(), 1);
    assert_eq!(c.sides[0].board[0].hp, 100);
    assert!(c.sides[0].board[0].has(kw::DIVINE_SHIELD));
    // N'Zoth's Fish gains a dying friendly Deathrattle (Sewer Rat's Turtle)
    let mut c = Combat::new(db(), Side::new(vec![m("BG19_010", 1), m("TB_BaconShop_HP_105t", 2)], 1), Side::new(vec![], 1), 1);
    c.sides[0].board[0].doomed = true;
    c.process_deaths(0);
    let fish = c.sides[0].board.iter().find(|x| x.card == db().id("TB_BaconShop_HP_105t")).unwrap();
    assert!(fish.has_deathrattle());
    assert!(!c.sides[0].gains.died.is_empty());
}

#[test]
fn lobbies_with_every_new_hero() {
    // every seat on one of the new heroes; the game runs to the end (no panics, invariants)
    let new = ["BG21_HERO_030", "BG21_HERO_010", "TB_BaconShop_HERO_93", "BG27_HERO_801", "BGDUO_HERO_101",
        "BG22_HERO_000", "BG35_HERO_001", "TB_BaconShop_HERO_14", "BG23_HERO_306", "TB_BaconShop_HERO_21",
        "BG22_HERO_004", "BG22_HERO_007", "BG22_HERO_001", "TB_BaconShop_HERO_37", "TB_BaconShop_HERO_40",
        "BG22_HERO_201", "BG20_HERO_202", "TB_BaconShop_HERO_70", "TB_BaconShop_HERO_72", "BG23_HERO_303",
        "BG23_HERO_304", "BG21_HERO_000", "BG20_HERO_282", "BG20_HERO_283", "BG24_HERO_204", "BGDUO_HERO_100"];
    let mut used = 0;
    let mut secrets = 0;
    for seed in 0..24u64 {
        for duos in [true, false] {
            let mut g = Game::new(db(), duos, seed);
            let picks: Vec<u16> = (0..g.seats.len()).map(|k| db().id(new[(seed as usize * 3 + k) % new.len()])).collect();
            g.set_heroes(&picks);
            // curve bots use the powers; random bots try odd actions
            let mut bots: Vec<Box<dyn bgsim::game::Bot>> = (0..g.seats.len()).map(|i| if i % 2 == 0 {
                Box::new(bgsim::bots::CurveBot::standard()) as Box<dyn bgsim::game::Bot>
            } else {
                Box::new(bgsim::bots::RandomBot::new(seed * 31 + i as u64)) as Box<dyn bgsim::game::Bot>
            }).collect();
            while !g.over() && g.turn < bgsim::game::MAX_TURNS {
                g.play_turn(&mut bots);
                g.check().unwrap_or_else(|e| panic!("seed {seed} duos {duos} turn {}: {e}", g.turn));
            }
            assert!(g.turn >= 10, "the game ran (turn {})", g.turn);
            used += g.seats.iter().map(|s| s.stats.hero_powers).sum::<u32>();
            secrets += g.seats.iter().map(|s| s.hero.secrets.len()).sum::<usize>();
        }
    }
    println!("hero powers used: {used}, secrets held at the end: {secrets}");
    assert!(used > 500, "the bots use the new powers ({used})");
}
