//! M6 building blocks: the MLP learns, features are well-formed, value bots play legal
//! games and record labelled samples.

use bgsim::bots::CurveBot;
use bgsim::features;
use bgsim::game::{Bot, Game};
use bgsim::nn::{Mlp, Train};
use bgsim::rng::Rng;
use bgsim::value::{self_play, Player, ValueBot};
use bgsim::CardDb;
use std::sync::{Arc, OnceLock};

fn db() -> &'static CardDb {
    static DB: OnceLock<CardDb> = OnceLock::new();
    DB.get_or_init(CardDb::load_default)
}

#[test]
fn mlp_learns_a_nonlinear_function_and_round_trips() {
    let mut rng = Rng::new(3);
    let f = |a: f32, b: f32| if (a > 0.5) ^ (b > 0.5) { 0.85 } else { 0.15 }; // XOR-like
    let mut xs = Vec::new();
    let mut ys = Vec::new();
    for _ in 0..4000 {
        let (a, b) = (rng.below(1000) as f32 / 1000.0, rng.below(1000) as f32 / 1000.0);
        xs.push(vec![a, b, 0.3]);
        ys.push(f(a, b));
    }
    let mut net = Mlp::new(&[3, 32, 32, 1], 1);
    net.fit_norm(&xs);
    let before = net.mse(&xs, &ys);
    let hist = net.train(&xs, &ys, Train { epochs: 40, batch: 64, lr: 3e-3, threads: 4, ..Train::default() });
    let after = *hist.last().unwrap();
    assert!(after < 0.02 && after < before / 5.0, "mse {before:.4} -> {after:.4}");
    let dir = std::env::temp_dir().join(format!("bgsim_nn_{}.json", std::process::id()));
    net.save(&dir).unwrap();
    let back = Mlp::load(&dir).unwrap();
    std::fs::remove_file(&dir).ok();
    assert_eq!(net.predict(&xs[0]), back.predict(&xs[0]));
}

#[test]
fn sparse_inputs_learn_and_a_widened_network_starts_unchanged() {
    // target depends only on which of 20 "cards" are present
    let mut rng = Rng::new(4);
    let mut xs = Vec::new();
    let mut ys = Vec::new();
    for _ in 0..4000 {
        let mut x = vec![rng.below(1000) as f32 / 1000.0];
        let a = rng.below(20);
        let b = rng.below(20);
        x.push(a as f32);
        x.push(b as f32);
        let good = [a, b].iter().filter(|&&c| c < 5).count();
        xs.push(x);
        ys.push(0.2 + 0.3 * good as f32);
    }
    let dense = Mlp::new(&[1, 16, 1], 2);
    let mut net = dense.with_sparse((0..20).map(|i| i.to_string()).collect());
    for x in &xs[..50] {
        assert_eq!(net.predict(x), dense.predict(x), "zero sparse weights change nothing");
        assert_eq!(dense.predict(x), dense.predict(&x[..1]), "a dense network ignores indices");
    }
    let before = net.mse(&xs, &ys);
    let hist = net.train(&xs, &ys, Train { epochs: 20, batch: 64, lr: 3e-3, threads: 4, ..Train::default() });
    let after = *hist.last().unwrap();
    assert!(after < 0.005 && after < before / 5.0, "mse {before:.4} -> {after:.4}");
    let path = std::env::temp_dir().join(format!("bgsim_sparse_{}.json", std::process::id()));
    net.save(&path).unwrap();
    let back = Mlp::load(&path).unwrap();
    std::fs::remove_file(&path).ok();
    assert_eq!((back.n_sparse, net.predict(&xs[0])), (20, back.predict(&xs[0])));
}

#[test]
fn features_have_a_fixed_dense_part_and_valid_card_indices() {
    for duos in [true, false] {
        let mut g = Game::new(db(), duos, 9);
        let mut bots: Vec<Box<dyn Bot>> = (0..g.seats.len()).map(|_| Box::new(CurveBot::standard()) as Box<dyn Bot>).collect();
        for _ in 0..8 {
            g.play_turn(&mut bots);
            for s in 0..g.seats.len() {
                let x = features::encode(&g, s, 1);
                assert!(x.iter().all(|v| v.is_finite()), "{x:?}");
                // one card index per minion on the own and partner boards and in hand (+1 per golden)
                let seat = &g.seats[s];
                let mut ms: Vec<&bgsim::Minion> = seat.board.iter().chain(&seat.hand).collect();
                if let Some(p) = g.partner(s) {
                    ms.extend(&g.seats[p].board);
                }
                // every minion has a slot ("other" if not a pool card); spells: pool and Timewarped ones
                let want = ms.iter().filter(|m| db().slot[m.card as usize] != bgsim::cards::NO_SLOT)
                    .map(|m| 1 + m.golden as usize).sum::<usize>();
                assert!(ms.iter().filter(|m| db().def(m.card).ctype == bgsim::cards::CardType::Minion)
                    .all(|m| db().slot[m.card as usize] != bgsim::cards::NO_SLOT));
                assert_eq!(x.len(), features::N + want);
                let k = features::card_names(db()).len() as f32;
                assert!(x[features::N..].iter().all(|&j| j >= 0.0 && j < k && j.fract() == 0.0));
            }
        }
    }
}

#[test]
fn value_bots_play_legal_games_and_record_labelled_samples() {
    // an untrained network (random weights) and random-plan bots
    let net = Arc::new(Mlp::new(&[features::N, 16, 1], 5));
    for duos in [true, false] {
        let net = net.clone();
        let make = move |seed: u64, team: usize, _seat: usize| {
            let n = if team % 2 == 0 { Some(net.clone()) } else { None };
            let mut b = ValueBot::new(n, duos, 0.1, seed);
            b.record = true;
            Player::Value(b)
        };
        let data = self_play(db(), duos, 6, 1, 3, &make);
        assert!(data.len() > 50);
        assert!(data.iter().all(|(s, y)| (0.0..=1.0).contains(y) && s.x.len() >= features::N));
        // the same games on one thread give the same data
        let again = self_play(db(), duos, 6, 1, 1, &make);
        assert_eq!(data.len(), again.len());
        assert!(data.iter().zip(&again).all(|(a, b)| a.0.x == b.0.x && a.1 == b.1));
    }
}

#[test]
fn value_network_predicts_places_on_unseen_games() {
    let duos = true;
    let make = move |seed: u64, _team: usize, seat: usize| {
        let mut b = ValueBot::new(None, duos, 1.0, seed ^ seat as u64);
        b.record = true;
        Player::Value(b)
    };
    let data = self_play(db(), duos, 300, 4, 4, &make);
    let split = data.len() * 4 / 5;
    let xs: Vec<Vec<f32>> = data[..split].iter().map(|d| d.0.x.clone()).collect();
    let ys: Vec<f32> = data[..split].iter().map(|d| d.1).collect();
    let vx: Vec<Vec<f32>> = data[split..].iter().map(|d| d.0.x.clone()).collect();
    let vy: Vec<f32> = data[split..].iter().map(|d| d.1).collect();
    let mut net = Mlp::new(&[features::N, 32, 1], 2);
    net.fit_norm(&xs);
    net.train(&xs, &ys, Train { epochs: 5, threads: 4, ..Train::default() });
    let mean = vy.iter().sum::<f32>() / vy.len() as f32;
    let var: f64 = vy.iter().map(|y| ((y - mean) as f64).powi(2)).sum::<f64>() / vy.len() as f64;
    let mse = net.mse(&vx, &vy);
    assert!(mse < var * 0.95, "held-out MSE {mse:.4} vs variance {var:.4}");
}

#[test]
fn fine_mode_plays_legal_games_and_records_each_turns_end_state() {
    // check() before every action, fine bots with an untrained network on every seat
    struct Checked(ValueBot);
    impl Bot for Checked {
        fn act(&mut self, g: &Game, seat: usize, legal: &[bgsim::shop::Action]) -> bgsim::shop::Action {
            if let Err(e) = g.check() {
                panic!("turn {} seat {seat}: {e}", g.turn);
            }
            let a = self.0.act(g, seat, legal);
            assert!(legal.contains(&a));
            a
        }
        fn turn_done(&mut self, g: &Game, seat: usize) {
            self.0.turn_done(g, seat);
        }
    }
    let net = Arc::new(Mlp::new(&[features::N, 16, 1], 8));
    for duos in [true, false] {
        let mut g = Game::new(db(), duos, 21);
        let mut bots: Vec<Checked> = (0..g.seats.len()).map(|i| {
            let mut b = ValueBot::new(Some(net.clone()), duos, 0.0, i as u64);
            b.fine = true;
            b.record = true;
            Checked(b)
        }).collect();
        let mut legal = Vec::new();
        let mut turns = vec![0u32; g.seats.len()];
        while !g.over() && g.turn < bgsim::game::MAX_TURNS {
            for s in g.begin_turn() {
                g.recruit(s, &mut bots[s], &mut legal);
                turns[s] += 1;
                // the recorded end state is the real one
                if let Some(x) = bots[s].0.take_samples().last() {
                    assert_eq!(x.x, features::encode(&g, s, 2), "turn {} seat {s}", g.turn);
                }
            }
            g.end_turn();
        }
        assert!(bots.iter().map(|b| b.0.fine_stats.decisions).sum::<u64>() > 100);
    }
}

#[test]
fn fine_mode_logs_its_card_choices() {
    // the log names the action actually taken, the card it concerns, and the plan's action
    use bgsim::shop::Action;
    use bgsim::value::action_card;
    struct Logged(ValueBot);
    impl Bot for Logged {
        fn act(&mut self, g: &Game, seat: usize, legal: &[Action]) -> Action {
            let n0 = self.0.choice_log.as_ref().unwrap().len();
            let a = self.0.act(g, seat, legal);
            let log = self.0.choice_log.as_ref().unwrap();
            let card = |a: Action| matches!(a, Action::Buy(_) | Action::Sell(_) | Action::Pass(_));
            if card(a) {
                assert_eq!(log.len(), n0 + 1, "a buy/sell/pass is always logged");
            }
            if log.len() > n0 {
                let c = log.last().unwrap();
                assert_eq!(c.chosen, a);
                assert!(legal.contains(&c.default));
                assert!(card(c.chosen) || card(c.default));
                assert_eq!(c.chosen_card, action_card(g, seat, a));
                assert_eq!(c.chosen_card.is_some(), card(a));
                assert!(c.gain >= 0.0 && (c.chosen != c.default || c.gain == 0.0));
                assert_eq!((c.turn, c.tier), (g.turn, g.seats[seat].tier));
            }
            a
        }
    }
    let net = Arc::new(Mlp::new(&[features::N, 16, 1], 9));
    let mut g = Game::new(db(), true, 33);
    let mut bots: Vec<Logged> = (0..g.seats.len()).map(|i| {
        let mut b = ValueBot::new(Some(net.clone()), true, 0.0, i as u64);
        b.fine = true;
        b.choice_log = Some(Vec::new());
        Logged(b)
    }).collect();
    let mut legal = Vec::new();
    while !g.over() && g.turn < bgsim::game::MAX_TURNS {
        for s in g.begin_turn() {
            g.recruit(s, &mut bots[s], &mut legal);
        }
        g.end_turn();
    }
    let logged: usize = bots.iter().map(|b| b.0.choice_log.as_ref().unwrap().len()).sum();
    let overrides: usize = bots.iter().map(|b| b.0.choice_log.as_ref().unwrap().iter().filter(|c| c.chosen != c.default).count()).sum();
    assert!(logged > 100 && overrides > 0, "{logged} logged, {overrides} overrides");
}

#[test]
fn honest_planning_ignores_the_games_hidden_random_state() {
    // Astra's test A: two copies of a position that differ only in the game's rng (the future
    // shops, Discovers, random effects). An honest bot with the same seed chooses the same
    // first action and plan in both; the leaky mode (planning copies keep the game's rng)
    // must differ somewhere, else this test couldn't catch the leak.
    // (Tests B/C, "planning doesn't change the real game", hold by type: `act` gets `&Game`.)
    let net = Arc::new(Mlp::new(&[features::N, 16, 1], 8));
    let mut positions = Vec::new();
    for seed in 0..6u64 {
        let mut g = Game::new(db(), true, 300 + seed);
        let mut bots: Vec<CurveBot> = (0..g.seats.len()).map(|_| CurveBot::standard()).collect();
        let mut legal = Vec::new();
        while !g.over() && g.turn < 22 {
            for s in g.begin_turn() {
                if s == 0 && g.turn >= 5 && g.seats[0].discover.is_empty() {
                    positions.push(g.clone());
                }
                g.recruit(s, &mut bots[s], &mut legal);
            }
            g.end_turn();
        }
    }
    assert!(positions.len() > 20);
    let mut leaky_differs = 0;
    for (i, p) in positions.iter().enumerate() {
        let mut other = p.clone();
        other.rng = Rng::new(0xDEAD ^ i as u64);
        let mut legal = Vec::new();
        p.clone().legal(0, &mut legal);
        for honest in [true, false] {
            let pick = |g: &Game| {
                let mut b = ValueBot::new(Some(net.clone()), true, 0.0, 77 + i as u64);
                b.fine = true;
                b.honest = honest;
                b.plan_seeds = 2;
                b.act(g, 0, &legal)
            };
            let (a, b) = (pick(p), pick(&other));
            if honest {
                assert_eq!(a, b, "position {i}: honest choice depends on the hidden rng");
            } else if a != b {
                leaky_differs += 1;
            }
        }
    }
    assert!(leaky_differs > 0, "the leak check is not sensitive: leaky choices never differed");
}

#[test]
fn honest_features_see_only_the_boards_met_in_combat() {
    // after some rounds, buffing every opponent's current board must not change the honest
    // features (they use the boards last met in combat, aged), but changes the omniscient ones
    let mut g = Game::new(db(), true, 41);
    let mut bots: Vec<CurveBot> = (0..g.seats.len()).map(|_| CurveBot::standard()).collect();
    let mut legal = Vec::new();
    while g.turn < 7 {
        for s in g.begin_turn() {
            g.recruit(s, &mut bots[s], &mut legal);
        }
        g.end_turn();
    }
    // every other team has been met (Duos cycles through all three pairings)
    assert!((1..g.teams.len()).all(|o| g.teams[0].seen[o].is_some()));
    let mut buffed = g.clone();
    for s in 2..buffed.seats.len() {
        for m in buffed.seats[s].board.iter_mut() {
            m.atk += 50;
            m.hp += 50;
            m.max_hp += 50;
        }
    }
    assert_eq!(features::encode(&g, 0, 2), features::encode(&buffed, 0, 2));
    assert_ne!(features::encode_with(&g, 0, 2, false), features::encode_with(&buffed, 0, 2, false));
}

#[test]
fn honest_choices_ignore_opponents_unseen_purchases() {
    // astra_004: same public history, different hidden opponent purchases since the last
    // combat (their boards and hands now) -> the same honest decision. Known limit, not
    // tested here: the planning shops still come from the real pool, which those
    // purchases would deplete (documented in HANDOFF §7 problem 0).
    let net = Arc::new(Mlp::new(&[features::N, 16, 1], 8));
    let mut checked = 0;
    for seed in 0..4u64 {
        let mut g = Game::new(db(), true, 700 + seed);
        let mut bots: Vec<CurveBot> = (0..g.seats.len()).map(|_| CurveBot::standard()).collect();
        let mut legal = Vec::new();
        while !g.over() && g.turn < 18 {
            let living = g.begin_turn();
            if g.turn >= 6 && living.contains(&0) && g.seats[0].discover.is_empty() {
                let mut other = g.clone();
                for s in 2..other.seats.len() {
                    for m in other.seats[s].board.iter_mut() {
                        m.atk += 30;
                        m.hp += 30;
                        m.max_hp += 30;
                    }
                    other.seats[s].hand.clear();
                }
                g.clone().legal(0, &mut legal);
                let pick = |x: &Game| {
                    let mut b = ValueBot::new(Some(net.clone()), true, 0.0, 9 + seed);
                    b.fine = true;
                    b.act(x, 0, &legal)
                };
                assert_eq!(pick(&g), pick(&other), "lobby {seed} turn {}", g.turn);
                checked += 1;
            }
            for s in living {
                g.recruit(s, &mut bots[s], &mut legal);
            }
            g.end_turn();
        }
    }
    assert!(checked > 10);
}
