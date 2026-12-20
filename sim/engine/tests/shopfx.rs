//! Shop-phase card effects (tier 1–3): Battlecries, end/start of turn, sell triggers,
//! Magnetic, Duos passing.

use bgsim::bots::RandomBot;
use bgsim::game::{Bot, Game, Warband};
use bgsim::rng::Rng;
use bgsim::shop::{Action, Pool, Seat, ShopCtx, PASS_COST};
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

fn ids(s: &Seat) -> Vec<String> {
    s.board.iter().map(|x| db().def(x.card).id.clone()).collect()
}

#[test]
fn alleycat_summons_a_cat_to_its_right() {
    let mut e = Env::new();
    let mut s = Seat::new(0, true);
    s.board.push(m("BG26_146", 1));
    s.hand.push(m("BG_CFM_315", 2));
    e.ctx().apply(&mut s, Action::Play(0, 0));
    assert_eq!(ids(&s), ["BG_CFM_315", "BG_CFM_315t", "BG26_146"]);
    // golden: a 2/2 Cat
    s.hand.push(m("TB_BaconUps_093", 3));
    e.ctx().apply(&mut s, Action::Play(0, 3));
    assert_eq!(db().def(s.board[4].card).id, "TB_BaconUps_093t");
    assert_eq!((s.board[4].atk, s.board[4].hp), (2, 2));
}

#[test]
fn wrath_weaver_grows_and_hurts_its_hero() {
    let mut e = Env::new();
    let mut s = Seat::new(0, true);
    s.board.push(m("BGS_004", 1));
    s.hand.push(m("BG37_005", 2)); // Hardy Felhound, a Demon
    s.hand.push(m("BG26_146", 3)); // Lullabot, not a Demon
    e.ctx().apply(&mut s, Action::Play(0, 1));
    e.ctx().apply(&mut s, Action::Play(0, 2));
    assert_eq!((s.board[0].atk, s.board[0].hp), (1 + 2, 3 + 2));
    assert_eq!(s.fx.hero_dmg, 1);
}

#[test]
fn end_of_turn_effects() {
    let mut e = Env::new();
    let mut s = Seat::new(0, true);
    s.board.push(m("BG28_590", 1)); // Emerald Proto-Whelp 0/3: +1/+1
    s.board.push(m("BG32_235", 2)); // Surfing Sylvar: adjacent +2 Attack, per golden again
    s.board.push(m("BG26_146", 3)); // Lullabot 2/2: +1 Health
    s.board.push(m("TB_BaconUps_093t", 4)); // a golden token: Sylvar repeats once
    e.ctx().apply(&mut s, Action::EndTurn);
    assert!(s.done);
    assert_eq!((s.board[0].atk, s.board[0].hp), (0 + 1 + 4, 3 + 1));
    assert_eq!((s.board[2].atk, s.board[2].hp), (2 + 4, 2 + 1));
    assert_eq!(s.board[3].atk, 2, "not adjacent to the Sylvar");
}

#[test]
fn sell_triggers() {
    let mut e = Env::new();
    let mut s = Seat::new(0, true);
    s.board.push(m("BGS_115", 1)); // Sellemental
    s.board.push(m("BG36_098", 2)); // Zoatroid
    s.board.push(m("BG31_816", 3)); // Fire Baller (+1 Attack)
    s.board.push(m("BG26_146", 4));
    e.ctx().apply(&mut s, Action::Sell(0));
    e.ctx().apply(&mut s, Action::Sell(0));
    let hand: Vec<String> = s.hand.iter().map(|x| db().def(x.card).id.clone()).collect();
    assert_eq!(hand, ["BGS_115t", "BGFYM_002t"]);
    e.ctx().apply(&mut s, Action::Sell(0));
    assert_eq!(s.board[0].atk, 2 + 1, "Fire Baller: your minions +1 Attack");
    assert_eq!(s.fx.ballers, 1);
    // the next Baller bought is improved
    s.shop = vec![db().id("BG31_816")];
    s.gold = 3;
    e.ctx().apply(&mut s, Action::Buy(0));
    assert_eq!(s.hand.last().unwrap().sd[0], 2);
}

#[test]
fn patient_scout_improves_each_turn_and_discovers() {
    let mut e = Env::new();
    let mut s = Seat::new(0, true);
    s.tier = 3;
    s.board.push(m("BG24_715", 1));
    e.ctx().start_turn(&mut s, 7);
    e.ctx().start_turn(&mut s, 8);
    assert_eq!(s.board[0].sd[0], 3);
    e.ctx().apply(&mut s, Action::Sell(0));
    assert_eq!(s.discover.len(), 3);
    assert!(s.discover.iter().all(|&c| db().def(c).tier == 3));
}

#[test]
fn magnetic_merges_into_a_mech_and_keeps_its_effect() {
    let mut e = Env::new();
    let mut s = Seat::new(0, true);
    s.board.push(m("BG26_146", 1)); // Lullabot (Mech)
    s.board.push(m("BG37_005", 2)); // a Demon
    s.hand.push(m("BG26_147", 3)); // Accord-o-Tron: Magnetic, +1 Gold at start of turn
    let mut legal = Vec::new();
    e.ctx().legal(&s, false, &mut legal);
    assert!(legal.contains(&Action::Magnetize(0, 0)));
    assert!(!legal.contains(&Action::Magnetize(0, 1)), "only onto Mechs");
    let accord = db().id("BG26_147");
    e.pool.counts[accord as usize] -= 1; // as if bought (returns can't overfill the pool)
    let before = e.pool.counts[accord as usize];
    e.ctx().apply(&mut s, Action::Magnetize(0, 0));
    assert_eq!(s.board.len(), 2);
    assert_eq!((s.board[0].atk, s.board[0].hp), (2 + 3, 2 + 3));
    assert_eq!(e.pool.counts[accord as usize], before + 1, "the magnet goes back to the pool");
    e.ctx().start_turn(&mut s, 4);
    assert_eq!(s.gold, 6 + 1);
    // the host's own Lullabot effect and the carried one both work
    e.ctx().apply(&mut s, Action::EndTurn);
    assert_eq!(s.board[0].hp, 5 + 1);
}

#[test]
fn mechagnome_interpreter_buffs_played_mechs() {
    let mut e = Env::new();
    let mut s = Seat::new(0, true);
    s.board.push(m("BG31_177", 1));
    s.hand.push(m("BG26_146", 2));
    e.ctx().apply(&mut s, Action::Play(0, 1));
    assert_eq!((s.board[1].atk, s.board[1].hp), (2 + 3, 2 + 1));
}

#[test]
fn deathswarmer_gives_undead_attack_in_combat() {
    let mut e = Env::new();
    let mut s = Seat::new(0, true);
    s.board.push(m("BG25_001", 1)); // Risen Rider 2/1 Undead
    s.hand.push(m("BG25_011", 2));
    e.ctx().apply(&mut s, Action::Play(0, 1));
    assert_eq!(s.fx.undead_atk, 1);
    let w = Warband::of(db(), &s);
    assert_eq!(w.board[0].atk, 3, "Risen Rider +1");
    assert_eq!(w.board[1].atk, 2, "Deathswarmer 1/4 is Undead too");
    assert_eq!(w.bonus.undead_atk, 1, "and for Undead summoned in combat");
    assert_eq!(s.board[0].atk, 2, "the shop board keeps base stats");
}

#[test]
fn peggy_buffs_another_pirate_when_a_card_arrives() {
    let mut e = Env::new();
    let mut s = Seat::new(0, true);
    s.board.push(m("BG25_032", 1)); // Peggy 2/2
    s.board.push(m("BG32_236", 2)); // Aureate Laureate, a Pirate
    s.shop = vec![db().id("BG26_146")];
    s.gold = 3;
    e.ctx().apply(&mut s, Action::Buy(0));
    assert_eq!((s.board[0].atk, s.board[1].atk), (2, 2 + 2));
}

#[test]
fn plunder_pal_and_saloonkeeper_give_the_teammate_gold() {
    let mut e = Env::new();
    let mut s = Seat::new(0, true);
    s.board.push(m("BGDUO_118", 1));
    let ev = e.ctx().start_turn(&mut s, 3);
    assert_eq!(s.gold, 5 + 1);
    assert!(matches!(ev[..], [ToPartner::Gold(1)]));
    s.hand.push(m("BGDUO_104", 2));
    let ev = e.ctx().apply(&mut s, Action::Play(0, 1));
    assert!(matches!(ev[..], [ToPartner::Gold(1)]));
}

#[test]
fn cho_makes_a_pass_free_and_passes_trigger_passenger_and_prancer() {
    let d = db();
    let mut g = Game::new(d, true, 3);
    let mut bots: Vec<Box<dyn Bot>> = (0..8).map(|i| Box::new(RandomBot::new(i)) as Box<dyn Bot>).collect();
    g.play_turn(&mut bots);
    let (a, b) = (0, g.partner(0).unwrap());
    // set up a fresh turn by hand
    g.seats[a].board = vec![m("BGDUO_100", 1)]; // Wanderer Cho
    g.seats[b].board = vec![m("BGDUO_114", 2)]; // Passenger 2/2
    g.seats[a].hand = vec![m("BGDUO_117", 3)]; // Puddle Prancer 4/4
    g.seats[b].hand.clear();
    g.seats[b].queue.clear();
    g.seats[a].fx.free_passes = 1;
    g.seats[a].fx.team_passed = false;
    g.seats[b].fx.team_passed = false;
    g.seats[a].gold = 0;
    let mut legal = Vec::new();
    g.legal(a, &mut legal);
    assert!(legal.contains(&Action::Pass(0)), "free pass with 0 gold");
    g.apply(a, Action::Pass(0));
    assert_eq!(g.seats[a].gold, 0);
    let got = &g.seats[b].hand[0];
    assert_eq!((got.atk, got.hp), (8, 8), "Prancer +4/+4 after being passed");
    assert_eq!((g.seats[b].board[0].atk, g.seats[b].board[0].hp), (3, 4), "Passenger +1/+2");
    assert_eq!(g.seats[a].pass_cost(), PASS_COST, "only one free pass");
}

#[test]
fn games_with_shop_effects_keep_the_invariants() {
    // every implemented card shows up in random games; check() runs before each action
    struct Checked(RandomBot);
    impl Bot for Checked {
        fn act(&mut self, g: &Game, seat: usize, legal: &[Action]) -> Action {
            if let Err(e) = g.check() {
                panic!("turn {} seat {seat}: {e}", g.turn);
            }
            self.0.act(g, seat, legal)
        }
    }
    for seed in 0..100 {
        for duos in [true, false] {
            let mut g = Game::new(db(), duos, seed);
            let mut bots: Vec<Box<dyn Bot>> = (0..g.seats.len())
                .map(|i| Box::new(Checked(RandomBot::new(seed * 17 + i as u64))) as Box<dyn Bot>).collect();
            g.run(&mut bots);
            g.check().unwrap();
        }
    }
}

#[test]
fn bottom_feeder_gift_can_complete_a_triple_at_end_of_turn() {
    // the gift takes two board copies mid-loop (this used to index past the board's end)
    let mut e = Env::new();
    let cyclone = db().id("BGS_119");
    for c in e.pool.by_tier[0].clone() {
        if c != cyclone {
            e.pool.counts[c as usize] = 0;
        }
    }
    let mut s = Seat::new(0, true);
    s.board.push(m("BGS_119", 1));
    s.board.push(m("BGS_119", 2));
    s.board.push(m("BGDUO33_140", 3)); // Bottom Feeder
    s.board.push(m("BG28_590", 4));
    let ev = e.ctx().apply(&mut s, Action::EndTurn);
    assert_eq!(ids(&s), ["BGDUO33_140", "BG28_590"]);
    assert!(s.hand[0].golden, "a golden Crackling Cyclone");
    assert!(matches!(ev[..], [ToPartner::Card(_)]), "the teammate's card");
}
