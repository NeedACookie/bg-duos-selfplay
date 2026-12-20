//! Patch readiness: the patch report on a simulated patch, Trinket pool flags, networks
//! carried over to a changed card set, and the card ids in the code.
use bgsim::cards::CardType;
use bgsim::nn::Mlp;
use bgsim::{features, patch, CardDb};
use serde_json::Value;
use std::path::Path;
use std::sync::OnceLock;

fn raw() -> &'static Value {
    static V: OnceLock<Value> = OnceLock::new();
    V.get_or_init(|| {
        let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../data/cards_bg.json");
        serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
    })
}

fn db() -> &'static CardDb {
    static DB: OnceLock<CardDb> = OnceLock::new();
    DB.get_or_init(CardDb::load_default)
}

/// The current export with a simulated patch applied.
struct Patched { db: CardDb, coded: String, removed: String, buffed: String, trinket: String }

fn patched() -> Patched {
    let old = db();
    let pool: Vec<_> = old.defs.iter()
        .filter(|d| d.ctype == CardType::Minion && d.pool && d.base.is_none() && d.tw == 0).collect();
    let coded = pool.iter().find(|d| !matches!(d.fx, bgsim::effects::Fx::None)).unwrap().id.clone();
    let removed = pool.iter().find(|d| d.id != coded).unwrap().id.clone();
    let buffed = pool.iter().rev().find(|d| d.id != coded && d.id != removed).unwrap().id.clone();
    let trinket = bgsim::trinkets::offered(old, false, u16::MAX, true)[0];
    let trinket = old.def(trinket).id.clone();

    let mut v = raw().clone();
    let cards = v["cards"].as_object_mut().unwrap();
    cards.get_mut(&coded).unwrap()["text"] = Value::from("<b>Deathrattle:</b> Something new.");
    cards.get_mut(&removed).unwrap()["pool"] = Value::from(false);
    let a = cards[&buffed]["atk"].as_i64().unwrap();
    cards.get_mut(&buffed).unwrap()["atk"] = Value::from(a + 1);
    cards.get_mut(&trinket).unwrap()["tags"].as_object_mut().unwrap().remove("BACON_TRINKET");
    let mut new = cards[&buffed].clone();
    new["text"] = Value::from("<b>Battlecry:</b> A brand new effect.");
    new["name"] = Value::from("Test Newcomer");
    new.as_object_mut().unwrap().remove("golden_id");
    cards.insert("BG99_TEST_001".into(), new);
    v["version"] = Value::from("99.0.1");
    Patched { db: CardDb::from_json(&v.to_string()).unwrap(), coded, removed, buffed, trinket }
}

#[test]
fn patch_report_flags_what_needs_code() {
    let p = patched();
    let r = patch::report(db(), &p.db, None);
    let section = |h: &str| -> String {
        let i = r.find(h).unwrap_or_else(|| panic!("no section {h}:\n{r}"));
        let rest = &r[i + h.len()..];
        rest[..rest.find("\n## ").unwrap_or(rest.len())].to_string()
    };
    let new = section("## New in the lobby");
    assert!(new.contains("BG99_TEST_001") && new.contains("**needs code**: plays as its stats"), "{new}");
    let gone = section("## Gone from the lobby");
    assert!(gone.contains(&p.removed), "{gone}");
    assert!(gone.contains(&p.trinket), "a Trinket that lost its pool tag is gone: {gone}");
    let text = section("## Text changed");
    assert!(text.contains(&p.coded) && text.contains("**review the code**"), "{text}");
    let nums = section("## Changed numbers only");
    assert!(nums.contains(&p.buffed), "{nums}");
    assert!(!nums.contains(&p.coded));
    assert!(r.contains("# Patch report: 37.") && r.contains("→ 99.0.1"));
}

#[test]
fn engine_follows_the_patched_pool() {
    let p = patched();
    // the stat change is read from the export
    let (a, b) = (db().def(db().id(&p.buffed)), p.db.def(p.db.id(&p.buffed)));
    assert_eq!(b.atk, a.atk + 1);
    // the removed minion leaves the pool, the new one joins it with no effect code
    assert!(!p.db.def(p.db.id(&p.removed)).pool);
    let n = p.db.def(p.db.id("BG99_TEST_001"));
    assert!(n.pool && matches!(n.fx, bgsim::effects::Fx::None));
    // a Trinket that lost its pool tag isn't offered, though the code still knows it
    let offered: Vec<String> = bgsim::trinkets::offered(&p.db, false, u16::MAX, true).iter()
        .map(|&c| p.db.def(c).id.clone()).collect();
    assert!(!offered.contains(&p.trinket));
    assert!(bgsim::trinkets::trinket_of(&p.trinket).is_some());
    // the card-identity inputs follow: the new card has a slot, the removed one doesn't
    let names = features::card_names(&p.db);
    assert!(names.contains(&"board:BG99_TEST_001".to_string()));
    assert!(!names.contains(&format!("board:{}", p.removed)));
}

#[test]
fn a_trained_network_carries_over_to_the_patched_cards() {
    let old_names = features::card_names(db());
    let mut net = Mlp::new(&[features::N, 8, 1], 3).with_sparse(old_names.clone());
    // give every card input a distinct weight, as training would
    let nd = features::N;
    let l = &mut net.layers[0];
    for o in 0..l.n_out {
        for j in 0..old_names.len() {
            l.w[o * l.n_in + nd + j] = ((o * 31 + j * 7) % 13) as f32 / 13.0 - 0.5;
        }
    }
    let p = patched();
    let new_names = features::card_names(&p.db);
    let fitted = features::fit_network(net.clone(), &p.db);
    assert_eq!(fitted.sparse_names, new_names);
    let (_, kept, added, dropped) = net.remap_sparse(&new_names);
    assert_eq!((added, dropped), (3, 3), "one new card and one removed, in 3 blocks each");
    assert_eq!(kept + added, new_names.len());

    let dense = vec![0.3f32; nd];
    let idx = |names: &[String], n: &str| names.iter().position(|x| x == n).unwrap() as f32;
    // a card in both sets: the same prediction before and after
    let keep = format!("board:{}", p.buffed);
    let mut x0 = dense.clone();
    x0.push(idx(&old_names, &keep));
    let mut x1 = dense.clone();
    x1.push(idx(&new_names, &keep));
    assert!((net.predict(&x0) - fitted.predict(&x1)).abs() < 1e-6);
    // the new card starts neutral: as if it weren't there
    let mut x2 = dense.clone();
    x2.push(idx(&new_names, "board:BG99_TEST_001"));
    assert!((fitted.predict(&x2) - fitted.predict(&dense)).abs() < 1e-6);
    // the same card data: unchanged
    assert_eq!(features::fit_network(net.clone(), db()).sparse_names, old_names);
}

#[test]
fn card_ids_in_the_code_exist_in_the_card_data() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let missing = patch::missing_ids(db(), &src);
    assert!(missing.is_empty(), "card ids the export lacks (a patch removed them?): {missing:?}");
}

#[test]
fn trinket_pool_flags_match_the_table() {
    // every modelled Trinket is pooled in the current client, Lesser/Greater as the table says
    let mut n = 0;
    for greater in [false, true] {
        for c in bgsim::trinkets::offered(db(), greater, u16::MAX, true) {
            assert_eq!(db().def(c).trinket, 1 + greater as u8, "{}", db().def(c).id);
            n += 1;
        }
    }
    assert_eq!(n, 140);
}
