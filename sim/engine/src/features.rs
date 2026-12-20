//! State features for the value network (M6): what one seat's team looks like after its
//! recruit turn, compared with the rest of the lobby. My judgement of what matters; the
//! network learns the weights.
//!
//! Information: own and teammate's full state; opponents' tiers and health (the
//! leaderboard), and their boards as last seen in a combat with them (`Team::seen`), aged
//! by `real::AGE_GROWTH` per round since; never seen = empty. `encode_with(.., false)`
//! uses their current boards instead (omniscient; the behaviour before 2026-12-20).
//! Opponents' hands and the pool are not used.
//!
//! After the N dense values, `encode` appends card identity as sparse indices (see
//! `nn::Mlp::n_sparse`): which pool minions, Timewarped cards and Tavern spells are on the
//! own board, the partner's board and in the own hand (goldens count twice). Networks
//! without sparse inputs ignore them. The inputs are named by card id, so a network
//! carries over to a changed card set (`fit_network`).

use crate::bots::value;
use crate::cards::{kw, race, CardDb, NO_SLOT};
use crate::game::{team_combat, Game, Warband, DUOS_CAP};
use crate::minion::Minion;
use crate::combat::Outcome;
use crate::shop::{Seat, LOBBY_TRIBES};

/// Seat block size.
const SEAT_N: usize = 18 + LOBBY_TRIBES.len();
/// Total feature count.
pub const N: usize = 2 * SEAT_N + 12;

#[inline]
fn ln1(x: f32) -> f32 {
    (1.0 + x.max(0.0)).ln()
}

fn board_value(db: &CardDb, b: &[Minion]) -> f32 {
    b.iter().map(|m| value(db, m.card, m.atk, m.hp)).sum()
}

fn seat_block(db: &CardDb, s: &Seat, out: &mut Vec<f32>) {
    let b = &s.board;
    let n = b.len() as f32;
    let atk: f32 = b.iter().map(|m| m.atk as f32).sum();
    let hp: f32 = b.iter().map(|m| m.hp as f32).sum();
    let count = |k: u32| b.iter().filter(|m| m.has(k)).count() as f32 / 7.0;
    out.extend([
        s.tier as f32 / 6.0,
        s.max_gold as f32 / 10.0,
        s.tier_cost as f32 / 10.0,
        n / 7.0,
        s.hand.len() as f32 / 10.0,
        ln1(atk),
        ln1(hp),
        ln1(board_value(db, b)),
        ln1(board_value(db, &s.hand)),
        b.iter().map(|m| m.atk).max().map(|x| ln1(x as f32)).unwrap_or(0.0),
        count(kw::TAUNT),
        count(kw::DIVINE_SHIELD),
        count(kw::REBORN),
        count(kw::WINDFURY | kw::MEGA_WINDFURY),
        count(kw::POISONOUS | kw::VENOMOUS),
        count(kw::DEATHRATTLE) + b.iter().filter(|m| !m.attached.is_empty()).count() as f32 / 7.0,
        b.iter().filter(|m| m.golden).count() as f32 / 7.0 + s.rewards.len() as f32 / 3.0,
        (s.fx.undead_atk + s.fx.elem_atk + s.fx.elem_hp + s.fx.extra_gold) as f32 / 5.0,
    ]);
    for t in LOBBY_TRIBES {
        let k = b.iter().filter(|m| {
            let r = db.def(m.card).races;
            r != 0 && (r == race::ALL || r & t != 0)
        }).count();
        out.push(k as f32 / 7.0);
    }
}

/// Features of `seat`'s team now. `sims`: combats against each opponent team for the
/// win-rate feature (0 = skip; seeded by turn and seat, so plans compare on equal terms).
pub fn encode(g: &Game, seat: usize, sims: usize) -> Vec<f32> {
    encode_with(g, seat, sims, true)
}

/// Team `o`'s warbands as `team` knows them: last seen, aged (`honest`), or current.
pub fn opponent_warbands(g: &Game, team: usize, o: usize, honest: bool) -> Vec<Warband> {
    if !honest {
        return g.teams[o].seats.iter().map(|&s| Warband::of(g.db, &g.seats[s])).collect();
    }
    let Some(seen) = g.teams[team].seen.get(o).and_then(|s| s.as_ref()) else { return Vec::new() };
    let age = g.turn.saturating_sub(seen.turn).min(8) as i32;
    let f = crate::real::AGE_GROWTH.powi(age);
    let mut ws = seen.warbands.clone();
    if age > 0 {
        for w in ws.iter_mut() {
            for m in w.board.iter_mut() {
                m.atk = (m.atk as f32 * f).round() as i32;
                m.hp = (m.hp as f32 * f).round().max(1.0) as i32;
                m.max_hp = m.max_hp.max(m.hp);
            }
        }
    }
    ws
}

/// `encode`; `honest` = false sees the opponents' current boards.
pub fn encode_with(g: &Game, seat: usize, sims: usize, honest: bool) -> Vec<f32> {
    let db = g.db;
    let mut out = Vec::with_capacity(N);
    let team = g.seats[seat].team;
    seat_block(db, &g.seats[seat], &mut out);
    match g.partner(seat) {
        Some(p) => seat_block(db, &g.seats[p], &mut out),
        None => out.extend(std::iter::repeat_n(0.0, SEAT_N)),
    }
    let t = &g.teams[team];
    let alive = g.alive_teams();
    let others: Vec<usize> = alive.iter().copied().filter(|&o| o != team).collect();
    let mine: f32 = t.seats.iter().map(|&s| board_value(db, &g.seats[s].board)).sum();
    let opp: Vec<Vec<Warband>> = others.iter().map(|&o| opponent_warbands(g, team, o, honest)).collect();
    let theirs: Vec<f32> = opp.iter().map(|ws| ws.iter().map(|w| board_value(db, &w.board)).sum()).collect();
    let health = |o: usize| (g.teams[o].health + g.teams[o].armor) as f32;
    let my_h = health(team);
    let better = others.iter().filter(|&&o| health(o) > my_h).count() as f32;
    let mean = |v: &[f32]| if v.is_empty() { 0.0 } else { v.iter().sum::<f32>() / v.len() as f32 };
    let oh: Vec<f32> = others.iter().map(|&o| health(o)).collect();
    // combat win rate against each opponent team (boards as known)
    let mut win = 0.5;
    if sims > 0 && !others.is_empty() {
        let mine_w: Vec<Warband> = t.seats.iter().map(|&s| Warband::of(db, &g.seats[s])).collect();
        let cap = if g.duos && alive.len() > 2 { Some(DUOS_CAP) } else { None };
        let mut score = 0.0;
        for (k, theirs_w) in opp.iter().enumerate() {
            if theirs_w.is_empty() {
                score += sims as f32; // nothing known: counted as a win (an empty board)
                continue;
            }
            for i in 0..sims {
                let seed = (g.turn as u64) << 40 ^ (seat as u64) << 32 ^ (k * sims + i) as u64;
                score += match team_combat(db, &mine_w, theirs_w, cap, seed) {
                    Outcome::Win { side: 0, .. } => 1.0,
                    Outcome::Tie => 0.5,
                    _ => 0.0,
                };
            }
        }
        win = score / (others.len() * sims) as f32;
    }
    out.extend([
        g.turn as f32 / 20.0,
        my_h / 30.0,
        alive.len() as f32 / g.teams.len() as f32,
        better / g.teams.len() as f32,
        mean(&oh) / 30.0,
        oh.iter().copied().fold(f32::MAX, f32::min).min(40.0) / 30.0,
        ln1(mine),
        ln1(mine) - ln1(mean(&theirs)),
        ln1(mine) - ln1(theirs.iter().copied().fold(0.0, f32::max)),
        win,
        if g.duos { 1.0 } else { 0.0 },
        (g.seats[seat].gold + g.seats[seat].bank) as f32 / 10.0,
    ]);
    debug_assert_eq!(out.len(), N);
    // card identity (sparse): own board, partner's board, own hand
    let k = db.slot_names.len();
    let blocks = [Some(&g.seats[seat].board), g.partner(seat).map(|p| &g.seats[p].board), Some(&g.seats[seat].hand)];
    for (b, ms) in blocks.into_iter().enumerate() {
        for m in ms.into_iter().flatten() {
            let sl = db.slot[m.card as usize];
            if sl != NO_SLOT {
                let j = (b * k + sl as usize) as f32;
                out.push(j);
                if m.golden {
                    out.push(j);
                }
            }
        }
    }
    out
}

/// A loaded network made to fit this card data: card inputs matched by name (see
/// `Mlp::remap_sparse`), so a network trained before a patch still reads the right cards.
/// Networks without card inputs are returned as they are.
pub fn fit_network(net: crate::nn::Mlp, db: &CardDb) -> crate::nn::Mlp {
    let names = card_names(db);
    if net.n_sparse == 0 || net.sparse_names == names {
        return net;
    }
    let (m, kept, added, dropped) = net.remap_sparse(&names);
    eprintln!("network card inputs matched to card data {}: {kept} kept, {added} new (start at 0), {dropped} dropped", db.version);
    m
}

/// Names of the sparse card inputs that `encode` appends (3 blocks of `db.slot_names`).
pub fn card_names(db: &CardDb) -> Vec<String> {
    ["board", "partner", "hand"].iter()
        .flat_map(|b| db.slot_names.iter().map(move |n| format!("{b}:{n}")))
        .collect()
}
