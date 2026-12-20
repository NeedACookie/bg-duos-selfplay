//! M7: real games as engine states (`sim/data/states`, from tools/extract_states.py).
use bgsim::real::{game_at, RealGame};
use bgsim::{features, CardDb};
use std::sync::OnceLock;

fn db() -> &'static CardDb {
    static DB: OnceLock<CardDb> = OnceLock::new();
    DB.get_or_init(CardDb::load_default)
}

#[test]
fn every_logged_round_becomes_a_valid_engine_state() {
    let games = RealGame::load_all();
    assert!(!games.is_empty(), "run tools/extract_states.py first");
    let mut rounds = 0;
    for rg in &games {
        for i in 0..rg.rounds.len() {
            let r = &rg.rounds[i];
            let (g, seat, gaps) = game_at(db(), rg, i, 1);
            assert_eq!(seat, 0);
            assert_eq!(g.duos, rg.duos);
            assert_eq!(g.turn, r.round);
            let s = &g.seats[0];
            // the user's board and hand come over card for card (none unknown in these logs)
            assert!(gaps.unknown_cards.is_empty(), "{}: {:?}", rg.game, gaps.unknown_cards);
            assert_eq!(s.board.len(), r.me.board.len().min(7), "{} r{}", rg.game, r.round);
            assert_eq!(s.hand.len(), r.me.hand.len());
            for (m, x) in s.board.iter().zip(&r.me.board) {
                assert_eq!((db().def(m.card).id.as_str(), m.atk, m.hp), (x.card.as_str(), x.atk, x.hp.max(1)));
            }
            assert_eq!(s.tier, r.me.tier);
            assert!(s.tier_cost >= 0 && s.tier_cost <= 13);
            // team health from the log, and the right teams alive
            let mine = r.teams.iter().find(|t| t.mine).unwrap();
            assert_eq!((g.teams[0].health, g.teams[0].armor), (mine.hp, mine.armor));
            assert_eq!(g.alive_teams().len(), r.teams.iter().filter(|t| t.alive).count());
            if rg.duos {
                assert_eq!(g.partner(0), Some(1));
            }
            let x = features::encode(&g, 0, 1);
            assert!(x.iter().all(|v| v.is_finite()));
            rounds += 1;
        }
    }
    assert!(rounds >= 80, "{rounds} rounds");
}

#[test]
fn tier_up_cost_follows_the_rounds_since_the_last_upgrade() {
    // the user's cost at the end of a round they upgraded is the next tier's base price
    for rg in RealGame::load_all() {
        for i in 1..rg.rounds.len() {
            let (prev, now) = (&rg.rounds[i - 1], &rg.rounds[i]);
            if now.me.tier > prev.me.tier && now.me.tier < 6 {
                let (g, _, _) = game_at(db(), &rg, i, 1);
                assert_eq!(g.seats[0].tier_cost, bgsim::shop::tier_up_base(rg.duos, now.me.tier + 1),
                    "{} r{}", rg.game, now.round);
            }
        }
    }
}

#[test]
fn shop_start_rebuilds_the_logged_shop_and_allows_the_first_move() {
    use bgsim::shop::Action;
    let (mut rounds, mut legal_first) = (0, 0);
    for rg in RealGame::load_all() {
        for i in 1..rg.rounds.len() {
            let r = &rg.rounds[i];
            let Some((g, seat, _)) = bgsim::real::shop_start(db(), &rg, i, 1) else { continue };
            let s = &g.seats[seat];
            // the logged shop, slot for slot; gold and turn from this round; no open Discover
            let ids: Vec<&str> = s.shop.iter().map(|&c| db().def(c).id.as_str()).collect();
            assert_eq!(ids, r.shop0.iter().map(|x| x.as_str()).collect::<Vec<_>>());
            assert_eq!(s.max_gold, r.me.gold_max);
            assert_eq!(g.turn, r.round);
            assert!(s.discover.is_empty());
            let mut legal = Vec::new();
            let mut g0 = g.clone();
            g0.legal(seat, &mut legal);
            assert!(!legal.iter().any(|a| matches!(a, Action::Discover(_))));
            // the user's first buy is of a card in this shop, and legal
            let first = r.actions.iter().find(|a| a.kind != "gain" && a.kind != "received_pass");
            if let Some(a) = first {
                rounds += 1;
                let ok = match a.kind.as_str() {
                    "buy" => a.card.as_ref().and_then(|c| r.shop0.iter().position(|x| x == c))
                        .is_some_and(|k| legal.contains(&Action::Buy(k as u8))),
                    "upgrade" => legal.contains(&Action::TierUp),
                    "reroll" => legal.contains(&Action::Refresh),
                    _ => true,
                };
                legal_first += ok as u32;
            }
        }
    }
    assert!(rounds >= 60);
    // gold and cost come from the log and the tier rule: nearly every first buy / upgrade /
    // refresh must be possible
    assert!(legal_first as f32 >= 0.95 * rounds as f32, "{legal_first}/{rounds}");
}

#[test]
fn first_moves_are_scored_sorted_and_repeatable() {
    let net = bgsim::nn::Mlp::new(&[features::N, 8, 1], 4);
    let rg = RealGame::load_all().into_iter().find(|g| g.rounds.len() > 5).unwrap();
    let (g, seat, _) = bgsim::real::shop_start(db(), &rg, 4, 1).unwrap();
    let a = bgsim::real::score_moves(&g, seat, &net, 3, 1, 9);
    let b = bgsim::real::score_moves(&g, seat, &net, 3, 1, 9);
    assert!(a.len() >= 3);
    assert!(a.windows(2).all(|w| w[0].mean <= w[1].mean));
    assert!(a.iter().any(|x| x.name == "end turn"));
    // one entry per move group, and the same scores from the same seeds
    let mut names: Vec<&str> = a.iter().map(|x| x.name.as_str()).collect();
    names.dedup();
    assert_eq!(names.len(), a.len());
    assert_eq!(a.iter().map(|x| x.mean).collect::<Vec<_>>(), b.iter().map(|x| x.mean).collect::<Vec<_>>());
    // the scoring leaves the state untouched
    assert_eq!(g.seats[seat].shop, bgsim::real::shop_start(db(), &rg, 4, 1).unwrap().0.seats[seat].shop);
}
