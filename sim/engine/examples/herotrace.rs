//! Debug: trace one seat's turns for a hero name (first lobby where it is dealt).
//!     cargo run --release --example herotrace -- "Galakrond" [duos]
use bgsim::bots::CurveBot;
use bgsim::game::{Bot, Game};
use bgsim::shop::Action;
use bgsim::CardDb;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let name = args.get(1).cloned().unwrap_or_default();
    let duos = args.iter().any(|a| a == "duos");
    let db = CardDb::load_default();
    for seed in 0..500 {
        let g0 = Game::new(&db, duos, seed);
        let Some(seat) = g0.seats.iter().position(|s| s.hero.hero != 0 && db.def(s.hero.hero).name == name) else { continue };
        let mut g = g0;
        let mut bots: Vec<Box<dyn Bot>> = (0..g.seats.len()).map(|_| Box::new(CurveBot::standard()) as Box<dyn Bot>).collect();
        let mut legal = Vec::new();
        while !g.over() && g.turn < 14 {
            let living = g.begin_turn();
            for s in living {
                if s != seat {
                    g.recruit(s, bots[s].as_mut(), &mut legal);
                    continue;
                }
                let mut acts = Vec::new();
                while !g.seats[s].done {
                    g.legal(s, &mut legal);
                    let a = bots[s].act(&g, s, &legal);
                    let ok = legal.contains(&a);
                    acts.push(format!("{:?}{}", a, if ok { "" } else { "!ILLEGAL" }));
                    if !ok || acts.len() > 60 { g.apply(s, Action::EndTurn); break; }
                    g.apply(s, a);
                }
                let st = &g.seats[s];
                println!("turn {} tier {} gold {} board {} hand {} shop {} | {}", g.turn, st.tier, st.gold, st.board.len(), st.hand.len(), st.shop.len(), acts.join(" "));
            }
            g.end_turn();
        }
        println!("team health {}", g.teams[g.seats[seat].team].health);
        return;
    }
}
