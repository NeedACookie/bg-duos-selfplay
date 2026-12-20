//! M3: random-bot games run to the end with the invariants holding.

use bgsim::bots::RandomBot;
use bgsim::game::{Bot, Game};
use bgsim::shop::{tier_up_base, Action, Pool, Seat, ShopCtx};
use bgsim::{CardDb, Minion};
use bgsim::rng::Rng;
use std::sync::OnceLock;

fn db() -> &'static CardDb {
    static DB: OnceLock<CardDb> = OnceLock::new();
    DB.get_or_init(CardDb::load_default)
}

/// Checks the whole game before every action, then acts randomly.
struct Checked(RandomBot);
impl Bot for Checked {
    fn act(&mut self, g: &Game, seat: usize, legal: &[Action]) -> Action {
        if let Err(e) = g.check() {
            panic!("turn {} seat {seat}: {e}", g.turn);
        }
        self.0.act(g, seat, legal)
    }
}

fn play(duos: bool, seed: u64) -> Game<'static> {
    let mut g = Game::new(db(), duos, seed);
    let mut bots: Vec<Box<dyn Bot>> = (0..g.seats.len()).map(|i| Box::new(Checked(RandomBot::new(seed * 31 + i as u64))) as Box<dyn Bot>).collect();
    let mut health: Vec<i32> = g.teams.iter().map(|t| t.health).collect();
    while !g.over() && g.turn < bgsim::game::MAX_TURNS {
        g.play_turn(&mut bots);
        g.check().unwrap_or_else(|e| panic!("after combat, turn {}: {e}", g.turn));
        for (k, t) in g.teams.iter().enumerate() {
            assert!(t.health <= health[k], "team {k} health went up");
            health[k] = t.health;
        }
    }
    let places = g.run(&mut bots);
    let mut sorted = places.clone();
    sorted.sort();
    let want: Vec<u8> = (1..=g.teams.len() as u8).collect();
    assert_eq!(sorted, want, "places must be 1..=n, got {places:?}");
    g
}

#[test]
fn random_duos_games_finish_with_invariants() {
    for seed in 0..40 {
        let g = play(true, seed);
        assert!(g.over(), "seed {seed}: no winner by turn {}", g.turn);
        assert_eq!(g.teams.iter().filter(|t| t.place == 1).count(), 1);
    }
}

#[test]
fn random_solo_games_finish_with_invariants() {
    for seed in 0..40 {
        let g = play(false, seed);
        assert!(g.over(), "seed {seed}: no winner by turn {}", g.turn);
    }
}

#[test]
fn duos_damage_cap_until_two_teams_remain() {
    let mut big = 0;
    for seed in 0..40 {
        let g = play(true, seed);
        for c in &g.log {
            if c.alive > 2 {
                assert!(c.damage <= 15, "seed {seed} turn {}: {} above the cap", c.turn, c.damage);
            } else if c.damage > 15 {
                big += 1;
            }
        }
    }
    assert!(big > 0, "with two teams left, damage above 15 should happen sometimes");
}

fn minions(s: &Seat) -> usize {
    bgsim::spells::shop_minions(db(), s)
}

#[test]
fn economy_numbers() {
    let mut pool = Pool::new(db(), true, u16::MAX);
    let mut rng = Rng::new(1);
    let mut eid = 0;
    let mut ctx = ShopCtx::new(db(), &mut pool, &mut rng, &mut eid, true);
    let mut s = Seat::new(0, true);
    ctx.start_turn(&mut s, 1);
    // minion slots plus one spell slot (measured from logs)
    assert_eq!((s.gold, s.tier_cost, minions(&s)), (3, 5, 3));
    assert_eq!(s.shop.len(), 4);
    ctx.apply(&mut s, Action::EndTurn);
    ctx.start_turn(&mut s, 2);
    assert_eq!((s.gold, s.tier_cost), (4, 4), "tier 2 costs 4 on turn 2");
    ctx.apply(&mut s, Action::TierUp);
    assert_eq!((s.gold, s.tier, s.tier_cost), (0, 2, tier_up_base(true, 3)));
    ctx.start_turn(&mut s, 3);
    assert_eq!((s.gold, s.tier_cost, minions(&s)), (5, 6, 4));
    // freeze keeps the same shop
    let before = s.shop.clone();
    ctx.apply(&mut s, Action::Freeze);
    ctx.start_turn(&mut s, 4);
    assert_eq!(s.shop, before);
    assert_eq!(s.gold, 6);
}

#[test]
fn three_copies_make_a_golden_with_a_reward() {
    let d = db();
    let mut pool = Pool::new(d, true, u16::MAX);
    let mut rng = Rng::new(2);
    let mut eid = 100;
    let mut ctx = ShopCtx::new(d, &mut pool, &mut rng, &mut eid, true);
    let mut s = Seat::new(0, true);
    let card = d.id("BG26_800"); // Manasaber
    for k in 0..2 {
        let mut m = Minion::new(d, card, k + 1);
        m.atk += 1; // a buff survives the merge
        s.board.push(m);
    }
    s.shop = vec![card];
    ctx.pool.counts[card as usize] -= 3; // the three copies are out of the pool
    s.gold = 3;
    ctx.apply(&mut s, Action::Buy(0));
    assert!(s.board.is_empty());
    let g = &s.hand[0];
    assert!(g.golden && g.card == d.golden_of(card));
    assert_eq!(g.atk, d.def(g.card).atk + 2);
    ctx.apply(&mut s, Action::Play(0, 0));
    assert_eq!(s.discover.len(), 3, "Triple Reward: Discover from tier 2");
    assert!(s.discover.iter().all(|&c| d.def(c).tier == 2));
    ctx.apply(&mut s, Action::Discover(0));
    assert_eq!(s.hand.len(), 1);
    // selling the golden returns 3 copies
    let before = ctx.pool.counts[card as usize];
    ctx.apply(&mut s, Action::Sell(0));
    assert_eq!(ctx.pool.counts[card as usize], before + 3);
}
