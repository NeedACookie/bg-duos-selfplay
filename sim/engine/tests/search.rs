//! M5: the search bot (rollouts with the full engine) beats the scripted bots.

use bgsim::bots::CurveBot;
use bgsim::game::{Bot, Game};
use bgsim::rating::{arena, Entrant};
use bgsim::search::SearchBot;
use bgsim::shop::Action;
use bgsim::CardDb;
use std::sync::OnceLock;

fn db() -> &'static CardDb {
    static DB: OnceLock<CardDb> = OnceLock::new();
    DB.get_or_init(CardDb::load_default)
}

fn entrants(rollouts: usize) -> Vec<Entrant> {
    let curve = |name: &str, schedule: [u32; 5], tribe: bool| Entrant {
        name: name.into(),
        make: Box::new(move |_| Box::new(CurveBot::new(schedule, tribe))),
    };
    vec![
        Entrant { name: "search".into(), make: Box::new(move |s| Box::new(SearchBot::new(s, rollouts))) },
        curve("curve", [2, 5, 7, 9, 11], false),
        curve("curve+tribe", [2, 5, 7, 9, 11], true),
        curve("slow", [3, 6, 8, 10, 12], false),
    ]
}

#[test]
fn search_beats_the_scripted_bots() {
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    for (duos, lobbies) in [(true, 500), (false, 300)] {
        let (st, _) = arena(db(), duos, &entrants(8), lobbies, 11, threads);
        let s = st.iter().find(|x| x.name == "search").unwrap();
        for o in st.iter().filter(|x| x.name != "search") {
            assert!(s.mean_place + s.ci95 < o.mean_place - o.ci95,
                "duos={duos}: search {:.3}±{:.3} vs {} {:.3}±{:.3}", s.mean_place, s.ci95, o.name, o.mean_place, o.ci95);
        }
    }
}

/// The plan is chosen on a copy of the game; the real turn must replay it exactly
/// (same state, same rng), or the search judged a different turn than it played.
#[test]
fn the_real_turn_matches_the_simulated_plan() {
    struct Watch {
        bot: SearchBot,
        turn: u32,
        done: Vec<Action>,
        checked: u32,
    }
    impl Bot for Watch {
        fn act(&mut self, g: &Game, seat: usize, legal: &[Action]) -> Action {
            if g.turn != self.turn {
                self.done.clear();
                self.turn = g.turn;
            }
            let a = self.bot.act(g, seat, legal);
            self.done.push(a);
            if a == Action::EndTurn || self.done.len() == self.bot.expected.len() {
                assert_eq!(self.done, self.bot.expected[..self.done.len()], "turn {}", g.turn);
                self.checked += 1;
            }
            a
        }
    }
    for duos in [true, false] {
        let mut g = Game::new(db(), duos, 5);
        let mut w = Watch { bot: SearchBot::new(1, 4), turn: 0, done: Vec::new(), checked: 0 };
        let mut curve = CurveBot::standard();
        let mut legal = Vec::new();
        while !g.over() && g.turn < bgsim::game::MAX_TURNS {
            for s in g.begin_turn() {
                if s == 0 { g.recruit(s, &mut w, &mut legal) } else { g.recruit(s, &mut curve, &mut legal) }
            }
            g.end_turn();
        }
        assert!(w.checked >= 5, "checked {} turns", w.checked);
    }
}
