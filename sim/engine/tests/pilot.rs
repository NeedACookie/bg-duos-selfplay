//! The four-cell pilot (src/pilot.rs) and action signatures (expert::sig).
use bgsim::nn::Mlp;
use bgsim::pilot::{row, Pilot};
use bgsim::{features, CardDb};
use std::sync::Arc;

/// Small pilot rows are deterministic, picks index the frozen candidate set (O a prefix of
/// E, N₀/R₀ inside O), and places are in 1..=4.
#[test]
fn pilot_rows_are_deterministic_and_picks_respect_the_sets() {
    let db = CardDb::load_default();
    let path = format!("{}/../data/league/duos_2026-12-19/gen4.json", env!("CARGO_MANIFEST_DIR"));
    let net = Arc::new(features::fit_network(Mlp::load(std::path::Path::new(&path)).unwrap(), &db));
    let c = Pilot {
        duos: true, cands: 3, swaps0: 2, swaps1: 3, a: (1, 1), b: (2, 1), stab: true,
        min_turn: 5, max_turn: 7, eps: 0.1, seed: 4,
    };
    let mut n = 0;
    for i in 0..6 {
        let Some(r) = row(&db, &net, &c, i) else { continue };
        n += 1;
        let r2 = row(&db, &net, &c, i).unwrap();
        assert_eq!(r.picks, r2.picks);
        assert_eq!(r.val, r2.val);
        assert!(r.n_o >= 2 && r.n_e >= r.n_o);
        assert!(r.picks[0] < r.n_o && r.picks[2] < r.n_o, "N0/R0 must come from O: {r:?}");
        assert!(r.picks[1] < r.n_e && r.picks[3] < r.n_e);
        assert!(r.picks_stab.unwrap()[0] < r.n_o);
        for v in r.val {
            assert!((1.0..=4.0).contains(&v), "place {v}");
        }
        for (k, &p) in r.picks.iter().enumerate() {
            assert_eq!(r.kind[k] >= 3, p >= r.n_o, "only E's extra swaps have the new kinds: {r:?}");
        }
    }
    assert!(n >= 2, "too few positions ({n})");
}
