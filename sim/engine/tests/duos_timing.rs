//! Duos shop timing: teammates shop at the same time, so a Pass can be used by the receiver
//! in the same turn in either direction (Astra review, 2026-12-20). Recruiting one seat after
//! the other allowed only the later seat to use a Pass.

use bgsim::game::{Bot, Game};
use bgsim::shop::Action;
use bgsim::{CardDb, Minion};
use std::sync::OnceLock;

fn db() -> &'static CardDb {
    static DB: OnceLock<CardDb> = OnceLock::new();
    DB.get_or_init(CardDb::load_default)
}

const CARD: &str = "BG_CFM_315"; // Alleycat

/// Passer: passes the card if it has it, then ends its turn. Receiver: plays the card once
/// it arrives, waiting (Freeze) a few steps for it. Everyone else ends the turn at once.
struct Scripted {
    role: u8, // 0 idle, 1 passer, 2 receiver
    waited: u32,
}

impl Bot for Scripted {
    fn act(&mut self, g: &Game, seat: usize, legal: &[Action]) -> Action {
        let card = g.db.id(CARD);
        let s = &g.seats[seat];
        let held = s.hand.iter().position(|m| m.card == card);
        match (self.role, held) {
            (1, Some(i)) if legal.contains(&Action::Pass(i as u8)) => Action::Pass(i as u8),
            (2, Some(i)) if legal.contains(&Action::Play(i as u8, 0)) => Action::Play(i as u8, 0),
            (2, None) if self.waited < 6 && legal.contains(&Action::Freeze) => {
                self.waited += 1;
                Action::Freeze
            }
            _ => Action::EndTurn,
        }
    }
}

/// One turn-1 shop phase with `passer` → `receiver` (team 0). `interleaved`: the engine's
/// recruit_seats; else one seat after the other in seat order (the old way). Returns whether
/// the receiver played the passed card this turn.
fn used_this_turn(passer: usize, receiver: usize, interleaved: bool) -> bool {
    let mut g = Game::new(db(), true, 9);
    let living = g.begin_turn();
    let card = db().id(CARD);
    g.seats[passer].hand.clear();
    g.seats[passer].hand.push(Minion::new(db(), card, 90_000));
    g.seats[receiver].hand.clear();
    g.seats[receiver].board.clear();
    let mut bots: Vec<Scripted> = (0..g.seats.len())
        .map(|s| Scripted { role: if s == passer { 1 } else if s == receiver { 2 } else { 0 }, waited: 0 }).collect();
    let mut legal = Vec::new();
    if interleaved {
        let mut bs: Vec<&mut dyn Bot> = bots.iter_mut().map(|b| b as &mut dyn Bot).collect();
        g.recruit_seats(&living, &mut bs, &mut legal);
    } else {
        for &s in &living {
            g.recruit(s, &mut bots[s], &mut legal);
        }
    }
    g.seats[receiver].board.iter().any(|m| m.card == card)
}

#[test]
fn a_pass_can_be_used_the_same_turn_in_both_directions() {
    assert!(used_this_turn(0, 1, true), "seat 0 -> 1");
    assert!(used_this_turn(1, 0, true), "seat 1 -> 0");
}

#[test]
fn recruiting_one_seat_after_the_other_was_one_sided() {
    // documents the old order's bias (why recruit_seats interleaves)
    assert!(used_this_turn(0, 1, false));
    assert!(!used_this_turn(1, 0, false));
}
