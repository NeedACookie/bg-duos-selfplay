//! One real turn: your logged end of turn and the value bot's (fine mode), with stats.
//!     cargo run --release --example turnpeek -- game=<id> round=<n> [net=<path>] [deep=K]
use bgsim::game::{Bot, Game};
use bgsim::nn::Mlp;
use bgsim::real::{shop_start, user_turn, RealGame};
use bgsim::value::ValueBot;
use bgsim::{features, CardDb};
use std::sync::Arc;

fn show(g: &Game, seat: usize, who: &str) {
    let s = &g.seats[seat];
    let (mut ta, mut th) = (0, 0);
    let b: Vec<String> = s.board.iter().map(|m| {
        ta += m.atk;
        th += m.hp;
        format!("{}{} {}/{}", if m.golden { "★" } else { "" }, g.db.def(m.card).name, m.atk, m.hp)
    }).collect();
    let h: Vec<String> = s.hand.iter().map(|m| format!("{} {}/{}", g.db.def(m.card).name, m.atk, m.hp)).collect();
    let shop: Vec<String> = s.shop.iter().enumerate().map(|(i, &c)| {
        let d = g.db.def(c);
        let (ba, bh) = s.shop_buff.get(i).copied().unwrap_or((0, 0));
        format!("{} {}/{}", d.name, d.atk + ba, d.hp + bh)
    }).collect();
    println!("{who}: T{} {}g, total {ta}/{th}\n  board: {}\n  hand: {}\n  shop: {}", s.tier, s.gold, b.join(", "), h.join(", "), shop.join(", "));
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let get = |k: &str| args.iter().find_map(|a| a.strip_prefix(&format!("{k}=")).map(String::from));
    let game = get("game").expect("game=");
    let round: u32 = get("round").and_then(|s| s.parse().ok()).expect("round=");
    let path = get("net").unwrap_or_else(|| format!("{}/../data/expert/expert3.json", env!("CARGO_MANIFEST_DIR")));
    let db = CardDb::load_default();
    let net = Arc::new(features::fit_network(Mlp::load(std::path::Path::new(&path)).unwrap(), &db));
    let rg = RealGame::load_all().into_iter().find(|r| r.game == game).expect("game");
    let i = rg.rounds.iter().position(|r| r.round == round).expect("round");
    let (start, seat, _) = shop_start(&db, &rg, i, 11 + i as u64).expect("start");
    show(&start, seat, "start");
    let (yours, _) = user_turn(&db, &rg, i, 11 + i as u64).expect("yours");
    show(&yours, seat, "yours");
    let mut bots = start.clone();
    let mut bot = ValueBot::new(Some(net.clone()), true, 0.0, 5 + i as u64);
    bot.fine = true;
    bot.deep = get("deep").and_then(|v| v.parse().ok()).unwrap_or(0);
    bot.deep_from = 1;
    let eff: f32 = get("eff").and_then(|v| v.parse().ok()).unwrap_or(0.0);
    for p in bot.plans.iter_mut() { p.effect = eff; }
    struct Trace<'b>(&'b mut ValueBot);
    impl Bot for Trace<'_> {
        fn act(&mut self, g: &Game, s: usize, l: &[bgsim::shop::Action]) -> bgsim::shop::Action {
            let a = self.0.act(g, s, l);
            let acts = l.iter().filter(|x| matches!(x, bgsim::shop::Action::Activate(..))).count();
            println!("  {}g: {a:?}  (legal Activates: {acts})", g.seats[s].gold);
            a
        }
    }
    if let Some(c) = get("curve") {
        // a single scripted plan instead of the value bot: curve=carry|plain
        let mut p = bgsim::bots::CurveBot::standard();
        p.spend = true;
        p.carry = c == "carry";
        p.effect = get("eff").and_then(|v| v.parse().ok()).unwrap_or(0.0);
        p.tier_rule = bgsim::bots::TierRule::Hold;
        struct T2(bgsim::bots::CurveBot);
        impl Bot for T2 {
            fn act(&mut self, g: &Game, s: usize, l: &[bgsim::shop::Action]) -> bgsim::shop::Action {
                let a = self.0.act(g, s, l);
                println!("  {}g: {a:?}", g.seats[s].gold);
                a
            }
        }
        bots.recruit(seat, &mut T2(p), &mut Vec::new());
    } else {
        bots.recruit(seat, &mut Trace(&mut bot), &mut Vec::new());
    }
    show(&bots, seat, "bot's");
    let places = (yours.teams.len() - 1) as f32;
    let v = |g: &Game| 1.0 + net.predict(&features::encode(g, seat, 2)) * places;
    println!("predicted place: yours {:.2}, bot's {:.2}", v(&yours), v(&bots));
}
