//! StarCraft heroes and minions (`src/starcraft.rs`).

use bgsim::cards::kw;
use bgsim::combat::{Combat, Side};
use bgsim::game::Game;
use bgsim::heroes::Hp;
use bgsim::rng::Rng;
use bgsim::shop::{Action, Pool, Seat, ShopCtx};
use bgsim::starcraft::{self, DISC_MORPH, DISC_PROTOSS};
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
        Env { pool: Pool::new(db(), true, u16::MAX), rng: Rng::new(5), eid: 1000 }
    }
    fn ctx(&mut self) -> ShopCtx<'_> {
        ShopCtx::new(db(), &mut self.pool, &mut self.rng, &mut self.eid, true)
    }
    fn seat(&mut self, hero: &str) -> Seat {
        let mut s = Seat::new(0, true);
        s.tier = 4;
        s.turn = 5;
        self.ctx().set_hero(&mut s, db().id(hero));
        s.gold = 10;
        s
    }
}

fn m(id: &str, eid: u32) -> Minion {
    Minion::new(db(), db().id(id), eid)
}

fn wall(eid: u32, hp: i32) -> Minion {
    let mut x = m("BG25_001", eid);
    x.atk = 0;
    x.hp = hp;
    x.max_hp = hp;
    x.kw = 0;
    x
}

#[test]
fn classified_and_upgrades() {
    assert_eq!(db().def(db().id("BG31_HERO_801p")).hp_fx, Hp::Raynor);
    assert_eq!(db().def(db().id("BG31_HERO_802p")).hp_fx, Hp::Artanis);
    assert_eq!(db().def(db().id("BG31_HERO_811p2")).hp_fx, Hp::Kerrigan);
    for t in 1..=7u8 {
        for id in starcraft::upgrades_at(t) {
            let c = db().id(&id);
            assert!(c != 0, "{id} in the card data");
            assert_eq!(db().def(c).spell, bgsim::spells::Sp::BcUpgrade, "{id}");
        }
    }
    assert_eq!(starcraft::upgrades_at(7).len(), 9);
    assert!(starcraft::upgrade_kind("BG31_HERO_801pt_G").is_none());
    for z in starcraft::ZERG.iter().flatten().chain(starcraft::PROTOSS.iter()) {
        let d = db().def(db().id(z));
        assert!(matches!(d.fx, bgsim::effects::Fx::Tw(_)) || matches!(d.sfx, bgsim::shopfx::Sfx::Tw(_)), "{z} has an effect");
    }
    assert!(db().def(db().id("BG31_HERO_811t10")).kw & kw::CLEAVE != 0);
}

#[test]
fn raynor_battlecruiser() {
    let mut e = Env::new();
    let mut s = e.seat("BG31_HERO_801");
    assert!(starcraft::is_battlecruiser(db(), s.board[0].card));
    e.ctx().start_turn(&mut s, 5);
    s.gold = 30;
    let n0 = s.shop.len();
    e.ctx().apply(&mut s, Action::Refresh);
    let last = *s.shop.last().unwrap();
    let _ = n0;
    assert!(starcraft::upgrade_kind(&db().def(last).id).is_some(), "Refresh adds an Upgrade");
    // cast Upgrades directly
    let cast = |e: &mut Env, s: &mut Seat, id: &str| {
        s.hand.push(m(id, 500 + s.hand.len() as u32));
        let h = (s.hand.len() - 1) as u8;
        e.ctx().apply(s, Action::Play(h, 0));
    };
    cast(&mut e, &mut s, "BG31_HERO_801pta4");
    cast(&mut e, &mut s, "BG31_HERO_801ptb4");
    cast(&mut e, &mut s, "BG31_HERO_801ptc4");
    cast(&mut e, &mut s, "BG31_HERO_801ptd4");
    cast(&mut e, &mut s, "BG31_HERO_801pte4");
    cast(&mut e, &mut s, "BG31_HERO_801ptj");
    cast(&mut e, &mut s, "BG31_HERO_801pti");
    let bc = s.board[0].clone();
    assert_eq!((bc.atk, bc.hp), (17, 17));
    assert_eq!(&bc.sd[..3], &[18, 5, 7]);
    assert!(bc.has(kw::REBORN) && bc.has(kw::DEATHRATTLE));
    // Advanced Construction: one free Upgrade a turn
    cast(&mut e, &mut s, "BG31_HERO_801ptf");
    s.shop.push(db().id("BG31_HERO_801ptc4"));
    let i = s.shop.len() - 1;
    assert_eq!(e.ctx().price(&s, s.shop[i]), 0);
    let g = s.gold;
    e.ctx().apply(&mut s, Action::Buy(i as u8));
    assert_eq!(s.gold, g);
    s.shop.push(db().id("BG31_HERO_801ptc4"));
    assert_eq!(e.ctx().price(&s, *s.shop.last().unwrap()), 2);

    // combat: Yamato twice at the highest-Health enemy, Ballistics, Caduceus, full Reborn
    let mut friend = wall(2, 5);
    friend.atk = 1;
    let mut c = Combat::new(db(), Side::new(vec![s.board[0].clone(), friend], 4), Side::new(vec![wall(90, 30), wall(91, 100)], 1), 1);
    c.start_of_combat(0);
    assert_eq!(c.sides[1].board.iter().find(|x| x.eid == 91).unwrap().hp, 64);
    c.sides[0].board[0].doomed = true;
    c.process_deaths(0);
    let f = c.sides[0].board.iter().find(|x| x.eid == 2).unwrap();
    assert_eq!(f.hp, 5 + 7, "Caduceus Reactor on the left-most minion");
    let r = c.sides[0].board.iter().find(|x| starcraft::is_battlecruiser(db(), x.card)).expect("reborn");
    assert_eq!(r.hp, 17, "full Reborn");
}

#[test]
fn artanis_and_protoss() {
    let mut e = Env::new();
    let mut s = e.seat("BG31_HERO_802");
    assert_eq!(s.fx.disc_mode, DISC_PROTOSS);
    assert_eq!(s.discover.len(), 2);
    let pick = s.discover[0];
    e.ctx().apply(&mut s, Action::Discover(0));
    assert_eq!(s.hero.sd[0], pick as i32);
    e.ctx().start_turn(&mut s, 5);
    for _ in 0..14 {
        s.gold = 10;
        s.hand.clear();
        if s.shop.is_empty() {
            e.ctx().refill(&mut s);
        }
        e.ctx().apply(&mut s, Action::Buy(0));
    }
    assert!(s.hand.iter().any(|x| x.card == pick), "the Protoss arrives after 14 buys");

    let enemy = || Side::new(vec![wall(90, 1000)], 1);
    // Immortal: stats of adjacent minions
    let mut a = wall(1, 5);
    a.atk = 3;
    let mut c = Combat::new(db(), Side::new(vec![a.clone(), m("BG31_HERO_802pt4", 2), a.clone()], 4), enemy(), 1);
    c.start_of_combat(0);
    assert_eq!((c.sides[0].board[1].atk, c.sides[0].board[1].hp), (8 + 6, 8 + 10));
    // Void Ray: an attack gives the attacker and the Void Ray +5 Attack (permanently)
    let mut c = Combat::new(db(), Side::new(vec![a.clone(), m("BG31_HERO_802pt5", 2)], 4), enemy(), 1);
    c.forced_attack(0, 1, 90);
    assert_eq!(c.sides[0].board[0].atk, 8);
    assert_eq!(c.sides[0].board[1].atk, 12);
    assert_eq!(c.sides[0].gains.perm.len(), 2);
    // Carrier: Avenge (4) summons a 7/7 Interceptor, then improves
    let mut v = vec![m("BG31_HERO_802pt1", 1)];
    v.extend((2..6).map(|k| wall(k, 1)));
    let mut c = Combat::new(db(), Side::new(v, 4), enemy(), 1);
    for k in 1..5 {
        c.sides[0].board[k].doomed = true;
    }
    c.process_deaths(0);
    let it = c.sides[0].board.iter().find(|x| db().def(x.card).id == "BG31_HERO_802pt1t").expect("Interceptor");
    assert_eq!(it.atk, 7);
    assert_eq!(c.sides[0].board[0].sd[1], 9);
    // Colossus improves with Gold spent
    let mut s = e.seat("BG31_HERO_802");
    s.discover.clear();
    s.board.push(m("BG31_HERO_802pt", 1));
    e.ctx().start_turn(&mut s, 6);
    s.gold = 10;
    e.ctx().apply(&mut s, Action::Refresh);
    e.ctx().apply(&mut s, Action::Refresh);
    e.ctx().apply(&mut s, Action::Refresh);
    e.ctx().apply(&mut s, Action::Refresh);
    e.ctx().apply(&mut s, Action::Refresh);
    assert_eq!(s.board[0].sd[1], 3);
}

#[test]
fn kerrigan_and_zerg() {
    let mut e = Env::new();
    let mut s = e.seat("BG31_HERO_811");
    assert_eq!(db().def(s.board[0].card).id, "BG31_HERO_811t");
    s.board[0].buff(3, 3);
    e.ctx().start_turn(&mut s, 2);
    assert_eq!(s.fx.disc_mode, DISC_MORPH);
    assert_eq!(s.discover.len(), 3);
    let roach = s.discover.iter().position(|&c| db().def(c).id == "BG31_HERO_811t3").unwrap();
    e.ctx().apply(&mut s, Action::Discover(roach as u8));
    let z = &s.board[0];
    assert_eq!((db().def(z.card).id.as_str(), z.atk, z.hp), ("BG31_HERO_811t3", 5, 5));
    assert!(z.has(kw::TAUNT));
    // the power unlocks Tier 2 forms; its cost dropped by 1
    assert_eq!(s.hero.price(), 5);
    s.gold = 10;
    e.ctx().apply(&mut s, Action::HeroPower(0));
    assert_eq!(s.hero.sd[0], 2);
    assert_eq!(db().def(s.hero.power).id, "BG31_HERO_811p2");
    // Roach: end of turn +Health equal to Tier
    let t = s.tier as i32;
    e.ctx().end_of_turn(&mut s);
    assert_eq!(s.board[0].hp, 5 + t);
    // next turn: a Tier 2 form can be offered, and Taunt goes with the Roach form
    let mut seen_t2 = false;
    for turn in 3..12 {
        e.ctx().start_turn(&mut s, turn);
        let k = s.discover.iter().position(|&c| db().def(c).id != "BG31_HERO_811t3").unwrap_or(0);
        seen_t2 |= s.discover.iter().any(|&c| starcraft::ZERG[1].contains(&db().def(c).id.as_str()));
        e.ctx().apply(&mut s, Action::Discover(k as u8));
        if db().def(s.board[0].card).id != "BG31_HERO_811t3" {
            assert!(!s.board[0].has(kw::TAUNT));
        }
    }
    assert!(seen_t2);

    let enemy = || Side::new(vec![wall(90, 1000)], 1);
    // Zergling copies itself; Ultralisk doubles
    let mut c = Combat::new(db(), Side::new(vec![m("BG31_HERO_811t2", 1)], 4), enemy(), 1);
    c.start_of_combat(0);
    assert_eq!(c.sides[0].board.len(), 2);
    let mut c = Combat::new(db(), Side::new(vec![m("BG31_HERO_811t10", 1)], 4), enemy(), 1);
    c.start_of_combat(0);
    assert_eq!(c.sides[0].board[0].atk, 4);
    // Hydralisk: +Tier Attack when it attacks
    let mut c = Combat::new(db(), Side::new(vec![m("BG31_HERO_811t4", 1)], 4), enemy(), 1);
    c.forced_attack(0, 1, 90);
    assert_eq!(c.sides[0].board[0].atk, 6);
    // Viper: Immune while attacking, Venomous kills
    let mut big = wall(90, 50);
    big.atk = 10;
    let mut c = Combat::new(db(), Side::new(vec![m("BG31_HERO_811t8", 1)], 4), Side::new(vec![big], 1), 1);
    c.forced_attack(0, 1, 90);
    assert_eq!(c.sides[0].board[0].hp, 2);
    assert!(c.sides[1].board.iter().all(|x| !x.alive()));
    // Baneling: its Attack to a random enemy when it dies
    let mut b = m("BG31_HERO_811t5", 1);
    b.atk = 9;
    let mut c = Combat::new(db(), Side::new(vec![b], 4), Side::new(vec![wall(90, 20)], 1), 1);
    c.sides[0].board[0].doomed = true;
    c.process_deaths(0);
    assert_eq!(c.sides[1].board[0].hp, 11);
}

#[test]
fn lobbies_with_starcraft_heroes() {
    let heroes = ["BG31_HERO_801", "BG31_HERO_802", "BG31_HERO_811"];
    let mut upgraded = 0;
    for seed in 0..30u64 {
        for duos in [true, false] {
            let mut g = Game::new(db(), duos, seed);
            let picks: Vec<u16> = (0..g.seats.len()).map(|k| db().id(heroes[k % 3])).collect();
            g.set_heroes(&picks);
            let mut bots: Vec<Box<dyn bgsim::game::Bot>> = (0..g.seats.len()).map(|i| if i % 4 < 2 {
                Box::new(bgsim::bots::CurveBot::standard()) as Box<dyn bgsim::game::Bot>
            } else {
                Box::new(bgsim::bots::RandomBot::new(seed * 13 + i as u64)) as Box<dyn bgsim::game::Bot>
            }).collect();
            // seats whose Battlecruiser got an Upgrade at some point (bots may sell it later)
            let mut seen = vec![false; g.seats.len()];
            while !g.over() && g.turn < bgsim::game::MAX_TURNS {
                g.play_turn(&mut bots);
                g.check().unwrap_or_else(|e| panic!("seed {seed} duos {duos} turn {}: {e}", g.turn));
                for (i, s) in g.seats.iter().enumerate() {
                    seen[i] |= s.board.iter().chain(s.hand.iter())
                        .any(|m| starcraft::is_battlecruiser(db(), m.card) && (m.atk + m.hp > 4 || m.sd != [0; 4]));
                }
            }
            upgraded += seen.iter().filter(|&&x| x).count();
        }
    }
    // Raynor is 1 seat in 3: about 160 seats over the 60 lobbies. Measured 60-73 over four
    // seed blocks (the random stream shifts when the hero list changes); bar set by the user.
    assert!(upgraded > 50, "seats with an upgraded Battlecruiser: {upgraded}");
}
