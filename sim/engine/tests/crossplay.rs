//! One-seat cross-play (rating::play_lobby_with): with a partner, every Duos team has one
//! entrant seat and one partner seat, and the entrant's seat varies.

use bgsim::bots::CurveBot;
use bgsim::game::{Bot, Game};
use bgsim::rating::{play_lobby_with, Entrant};
use bgsim::shop::Action;
use bgsim::CardDb;
use std::sync::{Arc, Mutex};

/// Plays like the curve bot and records (tag, seat) on its first action.
struct Tagged {
    tag: char,
    log: Arc<Mutex<Vec<(char, usize)>>>,
    seen: bool,
    bot: CurveBot,
}

impl Bot for Tagged {
    fn act(&mut self, g: &Game, seat: usize, legal: &[Action]) -> Action {
        if !self.seen {
            self.seen = true;
            self.log.lock().unwrap().push((self.tag, seat));
        }
        self.bot.act(g, seat, legal)
    }
}

fn entrant(tag: char, log: &Arc<Mutex<Vec<(char, usize)>>>) -> Entrant {
    let log = log.clone();
    Entrant { name: tag.to_string(), make: Box::new(move |_| Box::new(Tagged { tag, log: log.clone(), seen: false, bot: CurveBot::standard() })) }
}

#[test]
fn each_team_has_one_entrant_seat_and_one_partner_seat() {
    let db = CardDb::load_default();
    let log = Arc::new(Mutex::new(Vec::new()));
    let es = vec![entrant('A', &log), entrant('B', &log)];
    let partner = entrant('P', &log);
    let mut entrant_seat_parity = [0; 2];
    for seed in 0..12u64 {
        log.lock().unwrap().clear();
        let r = play_lobby_with(&db, true, &es, Some(&partner), seed);
        assert_eq!(r.len(), 4);
        let l = log.lock().unwrap().clone();
        for t in 0..4 {
            let tags: Vec<char> = l.iter().filter(|(_, s)| s / 2 == t).map(|(c, _)| *c).collect();
            assert_eq!(tags.len(), 2, "lobby {seed} team {t}: {l:?}");
            assert_eq!(tags.iter().filter(|&&c| c == 'P').count(), 1, "lobby {seed} team {t}: {l:?}");
        }
        for (c, s) in &l {
            if *c != 'P' {
                entrant_seat_parity[s % 2] += 1;
            }
        }
    }
    assert!(entrant_seat_parity[0] > 0 && entrant_seat_parity[1] > 0, "{entrant_seat_parity:?}");
}
