//! Expert iteration (src/expert.rs) and the group loss (Mlp::train_groups).
use bgsim::expert::{group, group_at, score, Collect};
use bgsim::game::{Bot, Game};
use bgsim::value::ValueBot;
use bgsim::nn::{Mlp, Train};
use bgsim::rng::Rng;
use bgsim::{features, CardDb};
use std::sync::Arc;

/// Within-group differences are learnt even when the groups' levels are noise that the
/// inputs can't explain.
#[test]
fn group_loss_learns_the_difference_inside_groups() {
    let mut r = Rng::new(3);
    let (mut xs, mut ys, mut groups) = (Vec::new(), Vec::new(), Vec::new());
    for _ in 0..4000 {
        let level = 0.2 + 0.6 * (r.below(1000) as f32 / 1000.0);
        let start = xs.len();
        for s in [-1.0f32, 1.0] {
            xs.push(vec![s, r.below(1000) as f32 / 1000.0]);
            ys.push(level + 0.05 * s);
        }
        groups.push(vec![start, start + 1]);
    }
    let mut net = Mlp::new(&[2, 8, 1], 5);
    net.fit_norm(&xs);
    net.train_groups(&xs, &ys, &groups, 4.0, Train { epochs: 6, batch: 32, lr: 3e-3, threads: 2, seed: 1, ..Train::default() });
    // averaged over the noise input (a small net fits some of the noise in it)
    let gap = (0..9).map(|k| { let u = 0.1 * (k + 1) as f32; net.predict(&[1.0, u]) - net.predict(&[-1.0, u]) }).sum::<f32>() / 9.0;
    assert!((gap - 0.1).abs() < 0.03, "learnt gap {gap}");
}

/// A group from a short self-play game: distinct candidates, targets in [0, 1], and the
/// network's favourite first. Run with `branch = false`, where `xs` are the end states the
/// favourite was chosen on (with `branch`, `xs` come from play-out 0's random state).
#[test]
fn a_group_holds_distinct_scored_candidates() {
    let db = CardDb::load_default();
    let path = format!("{}/../data/league/duos_2026-12-19/gen4.json", env!("CARGO_MANIFEST_DIR"));
    let net = Arc::new(features::fit_network(Mlp::load(std::path::Path::new(&path)).unwrap(), &db));
    let c = Collect { duos: true, cands: 3, swaps: 2, n: 2, eps: 0.1, min_turn: 1, max_turn: 4, seed: 11, threads: 1, branch: false, reals: 1 };
    let gs: Vec<_> = (0..4).filter_map(|i| group(&db, &net, &c, i)).collect();
    assert!(!gs.is_empty());
    for g in &gs {
        assert!(g.xs.len() >= 2 && g.xs.len() <= 5 && g.ys.len() == g.xs.len() && g.swap.len() == g.xs.len());
        assert!(g.ys.iter().all(|y| (0.0..=1.0).contains(y)));
        let p: Vec<f32> = g.xs.iter().map(|x| net.predict(x)).collect();
        // the favourite is the best of the plans (a swap of it may score better)
        assert!(p.iter().zip(&g.swap).all(|(v, w)| *w || *v >= p[0] - 1e-6), "favourite first: {p:?}");
        let mut pl: Vec<u16> = g.plans.iter().zip(&g.swap).filter(|(_, w)| !**w).map(|(k, _)| *k).collect();
        let n_plans = pl.len();
        pl.sort();
        pl.dedup();
        assert_eq!(pl.len(), n_plans);
        // swaps follow the favourite plan
        assert!(g.plans.iter().zip(&g.swap).all(|(k, w)| !*w || *k == g.plans[0]));
    }
    // repeatable
    let ys = |i| group(&db, &net, &c, i).map(|g| g.ys);
    assert_eq!(ys(0), ys(0));
    let s = score(&net, &gs, 4);
    assert!(s.corr.is_finite() && s.regret >= 0.0);
}

/// Honest collection: the group of a position (candidates, targets, features) is the same
/// when only the game's own random state differs, i.e. neither the candidates nor the
/// play-outs see the real future shops.
#[test]
fn honest_groups_ignore_the_games_hidden_random_state() {
    let db = CardDb::load_default();
    let path = format!("{}/../data/league/duos_2026-12-19/gen4.json", env!("CARGO_MANIFEST_DIR"));
    let net = Arc::new(features::fit_network(Mlp::load(std::path::Path::new(&path)).unwrap(), &db));
    let c = Collect { duos: true, cands: 3, swaps: 2, n: 2, eps: 0.0, min_turn: 1, max_turn: 4, seed: 11, threads: 1, branch: true, reals: 2 };
    let mut checked = 0;
    for gseed in 0..3u64 {
        let mut g = Game::new(&db, true, 500 + gseed);
        let mut bots: Vec<ValueBot> = (0..g.seats.len()).map(|s| ValueBot::new(Some(net.clone()), true, 0.0, s as u64)).collect();
        let mut legal = Vec::new();
        while g.turn < 4 {
            for s in g.begin_turn() {
                g.recruit(s, &mut bots[s] as &mut dyn Bot, &mut legal);
            }
            g.end_turn();
        }
        g.begin_turn();
        let mut other = g.clone();
        other.rng = Rng::new(0xBEEF + gseed);
        let a = group_at(&net, &c, &g, 0, 77 + gseed);
        let b = group_at(&net, &c, &other, 0, 77 + gseed);
        match (a, b) {
            (Some(a), Some(b)) => {
                assert!(a.branch);
                assert_eq!(a.plans, b.plans);
                assert_eq!(a.swap, b.swap);
                assert_eq!(a.ys, b.ys);
                assert_eq!(a.xs, b.xs);
                // per-board labels: every realized board with its own mean; the candidate's
                // mean is the mean of its boards' means (equal continuations per board)
                assert_eq!(a.bx.len(), a.xs.len());
                for k in 0..a.xs.len() {
                    assert_eq!(a.bx[k].len(), 2);
                    assert_eq!(a.bx[k][0], a.xs[k]);
                    let m = a.by[k].iter().sum::<f32>() / a.by[k].len() as f32;
                    assert!((m - a.ys[k]).abs() < 1e-5, "candidate {k}: {m} vs {}", a.ys[k]);
                    assert!((0.0..=1.0).contains(&a.swap_hit[k]));
                    if !a.swap[k] {
                        assert_eq!(a.swap_hit[k], 1.0);
                    }
                }
                assert!(a.dup[1] <= a.dup[0]);
                checked += 1;
            }
            (None, None) => {}
            _ => panic!("a group exists for one rng only"),
        }
    }
    assert!(checked > 0);
}
