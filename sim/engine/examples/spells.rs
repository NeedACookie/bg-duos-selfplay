//! Tavern spells in self-play: which spells the scripted bots buy and cast, how often
//! Activate abilities are used, and whether casting spells changes results (arena of
//! spell-using CurveBots against spell-blind ones).
//!
//!   cargo run --release --example spells -- [lobbies=400] [duos=1]

use bgsim::bots::CurveBot;
use bgsim::cards::CardType;
use bgsim::game::{Bot, Game};
use bgsim::rating::{arena, Entrant};
use bgsim::shop::Action;
use bgsim::CardDb;
use std::collections::BTreeMap;

/// CurveBot that never buys or casts spells and never Activates.
struct Blind(CurveBot);

impl Bot for Blind {
    fn act(&mut self, g: &Game, seat: usize, legal: &[Action]) -> Action {
        let s = &g.seats[seat];
        let spell = |c| g.db.def(c).ctype == CardType::Spell;
        let keep: Vec<Action> = legal.iter().copied().filter(|a| match *a {
            Action::Buy(i) => !spell(s.shop[i as usize]),
            Action::Play(h, _) => !spell(s.hand[h as usize].card),
            Action::Activate(..) => false,
            _ => true,
        }).collect();
        self.0.act(g, seat, if keep.is_empty() { legal } else { &keep })
    }
}

/// CurveBot that tallies its spell buys, casts and activations.
struct Counting {
    bot: CurveBot,
    buys: BTreeMap<String, u32>,
    casts: BTreeMap<String, u32>,
    activations: u32,
    turns: u32,
}

impl Bot for Counting {
    fn act(&mut self, g: &Game, seat: usize, legal: &[Action]) -> Action {
        let a = self.bot.act(g, seat, legal);
        let s = &g.seats[seat];
        match a {
            Action::Buy(i) if g.db.def(s.shop[i as usize]).ctype == CardType::Spell => {
                *self.buys.entry(g.db.def(s.shop[i as usize]).name.clone()).or_default() += 1;
            }
            Action::Play(h, _) if g.db.def(s.hand[h as usize].card).ctype == CardType::Spell => {
                *self.casts.entry(g.db.def(s.hand[h as usize].card).name.clone()).or_default() += 1;
            }
            Action::Activate(..) => self.activations += 1,
            Action::EndTurn => self.turns += 1,
            _ => {}
        }
        a
    }
}

fn main() {
    let mut lobbies = 400u64;
    let mut duos = true;
    for a in std::env::args().skip(1) {
        if let Some(v) = a.strip_prefix("lobbies=") { lobbies = v.parse().unwrap(); }
        if let Some(v) = a.strip_prefix("duos=") { duos = v != "0"; }
    }
    let db = CardDb::load_default();
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);

    // 1. what the scripted bots do with spells
    let mut c = Counting { bot: CurveBot::standard(), buys: BTreeMap::new(), casts: BTreeMap::new(), activations: 0, turns: 0 };
    let games = 50;
    for seed in 0..games {
        let mut g = Game::new(&db, duos, seed);
        let n = g.seats.len();
        let mut bots: Vec<Box<dyn Bot>> = (0..n).map(|_| Box::new(CurveBot::standard()) as Box<dyn Bot>).collect();
        // seat 0 is the counting bot; play turn by turn
        while !g.over() && g.turn < bgsim::game::MAX_TURNS {
            let living = g.begin_turn();
            let mut legal = Vec::new();
            for s in living {
                if s == 0 { g.recruit(s, &mut c, &mut legal) } else { g.recruit(s, bots[s].as_mut(), &mut legal) }
            }
            g.end_turn();
            if let Err(e) = g.check() {
                panic!("seed {seed}: {e}");
            }
        }
        let _ = &mut bots;
    }
    let total_b: u32 = c.buys.values().sum();
    let total_c: u32 = c.casts.values().sum();
    println!("## Spells in self-play ({} {} games, seat 0 = CurveBot)\n", games, if duos { "Duos" } else { "solo" });
    println!("spell buys {total_b} ({:.2} per turn), casts {total_c}, activations {}\n", total_b as f64 / c.turns.max(1) as f64, c.activations);
    let mut v: Vec<(&String, &u32)> = c.casts.iter().collect();
    v.sort_by(|a, b| b.1.cmp(a.1));
    println!("| spell | bought | cast |\n|---|---:|---:|");
    for (name, n) in v {
        println!("| {name} | {} | {n} |", c.buys.get(name).copied().unwrap_or(0));
    }

    // 2. does casting spells change results?
    let ents = vec![
        Entrant { name: "curve (spells)".into(), make: Box::new(|_| Box::new(CurveBot::standard())) },
        Entrant { name: "curve (no spells)".into(), make: Box::new(|_| Box::new(Blind(CurveBot::standard()))) },
    ];
    let (st, _) = arena(&db, duos, &ents, lobbies, 5, threads);
    println!("\n## Arena ({lobbies} lobbies; mean place, lower is better)\n");
    for s in &st {
        println!("- {}: {:.3} ± {:.3}", s.name, s.mean_place, s.ci95);
    }
}
