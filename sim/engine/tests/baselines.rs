//! M4: scripted baselines and the rating harness.

use bgsim::bots::{CurveBot, RandomBot};
use bgsim::game::{Bot, Game};
use bgsim::rating::{arena, Entrant};
use bgsim::shop::Action;
use bgsim::CardDb;
use std::sync::OnceLock;

fn db() -> &'static CardDb {
    static DB: OnceLock<CardDb> = OnceLock::new();
    DB.get_or_init(CardDb::load_default)
}

struct Checked(CurveBot);
impl Bot for Checked {
    fn act(&mut self, g: &Game, seat: usize, legal: &[Action]) -> Action {
        g.check().unwrap_or_else(|e| panic!("turn {} seat {seat}: {e}", g.turn));
        let a = self.0.act(g, seat, legal);
        assert!(legal.contains(&a), "curve bot chose illegal {a:?}");
        a
    }
}

#[test]
fn curve_bot_games_keep_the_invariants() {
    for (duos, seed) in [(true, 1), (true, 2), (false, 3), (false, 4)] {
        let mut g = Game::new(db(), duos, seed);
        let mut bots: Vec<Box<dyn Bot>> = (0..g.seats.len())
            .map(|i| Box::new(Checked(CurveBot::new([2, 5, 7, 9, 11], i % 2 == 0))) as Box<dyn Bot>)
            .collect();
        g.run(&mut bots);
        assert!(g.over());
        // curve bots reach tier 4+ and keep real boards
        assert!(g.seats.iter().any(|s| s.tier >= 4));
        assert!(g.seats.iter().any(|s| s.stats.buys >= 10));
    }
}

fn entrants() -> Vec<Entrant> {
    vec![
        Entrant { name: "random".into(), make: Box::new(|s| Box::new(RandomBot::new(s))) },
        Entrant { name: "curve".into(), make: Box::new(|_| Box::new(CurveBot::standard())) },
    ]
}

#[test]
fn curve_bot_clearly_beats_random() {
    for duos in [true, false] {
        let (st, _) = arena(db(), duos, &entrants(), 400, 7, 4);
        let (r, c) = (&st[0], &st[1]);
        assert!(c.mean_place + c.ci95 + 0.5 < r.mean_place - r.ci95,
            "duos={duos}: curve {:.2}±{:.2} vs random {:.2}±{:.2}", c.mean_place, c.ci95, r.mean_place, r.ci95);
        assert!(c.elo > r.elo + 200.0);
    }
}

#[test]
fn arena_results_do_not_depend_on_threads() {
    let (_, a) = arena(db(), true, &entrants(), 60, 3, 1);
    let (_, b) = arena(db(), true, &entrants(), 60, 3, 7);
    assert_eq!(a, b);
}
