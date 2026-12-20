//! Full-combat outcome check: simulate each logged round from its starting boards with
//! many seeds and compare win/tie/loss odds and damage with what happened.
//!
//!     cargo run --release --bin outcomes [-- N]      (N seeds per round, default 2000)
//!
//! Duos: a round is a chain of stages. When a warband's board is empty, that team's next
//! warband (as first seen in the log) takes over and the survivor keeps its state and
//! attack pointer. A team with no warband left loses. If the engine needs a warband the
//! log never showed (its partner never had to fight, or was dead), that seed counts as
//! "unknown" and is left out of the odds.

use bgsim::cards::CardDb;
use bgsim::combat::{Combat, Outcome, Side};
use bgsim::logdata::*;

/// A warband's starting state, as first seen in the log.
struct Warband<'a> {
    board: &'a [LM],
    tier: u8,
    penc: Option<&'a [(String, i32, i32)]>,
    hp: Option<&'a LHp>,
    wait: Option<&'a [LM]>,
    sec: Option<&'a [LSec]>,
    /// Minions in hand (Start of Combat hand effects).
    hand: Option<&'a [LM]>,
}

impl Warband<'_> {
    fn build(&self, db: &CardDb) -> Option<Side> {
        let mut s = side_from(db, self.board, self.tier)?;
        if let Some(pe) = self.penc { s.bonus = bonus_from(pe); }
        s.hero_power = hero_power_from(db, &self.hp.cloned());
        if let Some(v) = self.sec { apply_secrets(&db, &mut s, v); }
        if let Some(h) = self.hand { s.hand = side_from(db, h, self.tier).map(|x| x.board).unwrap_or_default(); }
        if let Some(w) = self.wait {
            for lm in w {
                if let Some(m) = to_minion(db, lm) { s.waiting.push((m, usize::MAX, 0)); }
            }
        }
        Some(s)
    }
}

fn db_tier(card: &str) -> Option<i32> {
    use std::sync::OnceLock;
    static DB: OnceLock<CardDb> = OnceLock::new();
    let db = DB.get_or_init(CardDb::load_default);
    db.idx.get(card).map(|&c| db.def(c).tier as i32)
}

fn pick<'a, T>(side: usize, a: &'a T, b: &'a T) -> &'a T { if side == 0 { a } else { b } }

struct Round<'a> {
    game: &'a str,
    round: u32,
    result: &'a str,
    taken: Option<i32>,
    cap: Option<i32>,
    teams: [Vec<Warband<'a>>; 2],
    soc: bool,
    first_logged: Option<usize>,
    /// Duos: tiers of the partner minions that joined the final hit in the log, for a team
    /// whose partner never fought (the partner's board fills the hit up to 7 minions).
    join: [Option<Vec<i32>>; 2],
}

fn rounds<'a>(stages: &'a [Stage], archive_disagrees: &mut Vec<String>) -> Vec<Round<'a>> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < stages.len() {
        let mut j = i;
        while j < stages.len() && stages[j].game == stages[i].game && stages[j].round == stages[i].round { j += 1; }
        let group = &stages[i..j];
        i = j;
        let last = &group[group.len() - 1];
        let (result, taken) = logged_result(group);
        if last.result.as_deref() != Some(result) { archive_disagrees.push(format!("{} r{}: archive {:?}, log {result}", last.game, last.round, last.result.as_deref())); }
        let mut teams: [Vec<Warband>; 2] = [Vec::new(), Vec::new()];
        let mut soc = false;
        let mut first_logged = None;
        let mut prev_heroes: [Option<&str>; 2] = [None, None];
        for (k, st) in group.iter().enumerate() {
            let Some(a0) = st.attacks.first() else { continue };
            let ma = minion_attacks(st);
            let fa = ma.first().copied().unwrap_or(a0);
            for s in 0..2 {
                let key = if s == 0 { "a" } else { "b" };
                let hero = st.heroes.get(key).and_then(|h| h.as_deref());
                let new = k == 0 || hero != prev_heroes[s];
                prev_heroes[s] = hero;
                if !new { continue; }
                let tier = st.tiers.get(key).copied().flatten().unwrap_or(1);
                // stage 1 with Start of Combat triggers: boards from before them
                // (unsupported effects, e.g. Sandy, need data the log lacks: start after them)
                let soc_pre = (k == 0).then_some(()).and(st.soc.as_ref())
                    .filter(|x| !x.triggers.is_empty()
                        && x.triggers.iter().all(|t| bgsim::effects::soc_supported(&t.card)))
                    .and_then(|x| x.pre.as_ref().map(|p| (x, p)));
                let w = match soc_pre {
                    Some((x, p)) => {
                        soc = true;
                        Warband {
                            board: pick(s, &p.a, &p.b).as_slice(),
                            tier,
                            penc: x.penc.as_ref().map(|pe| pick(s, &pe.a, &pe.b).as_slice()),
                            hp: x.hp.as_ref().and_then(|h| pick(s, &h.a, &h.b).as_ref()),
                            wait: None,
                            sec: x.sec.as_ref().map(|v| pick(s, &v.a, &v.b).as_slice()),
                            hand: x.hand.as_ref().map(|h| pick(s, &h.a, &h.b).as_slice()),
                        }
                    }
                    None => Warband {
                        board: pick(s, &fa.pre.a, &fa.pre.b).as_slice(),
                        tier,
                        penc: Some(pick(s, &fa.penc.a, &fa.penc.b).as_slice()),
                        hp: pick(s, &fa.hp.a, &fa.hp.b).as_ref(),
                        wait: fa.wait.as_ref().map(|w| pick(s, &w.a, &w.b).as_slice()),
                        sec: fa.sec.as_ref().map(|v| pick(s, &v.a, &v.b).as_slice()),
                        hand: None,
                    },
                };
                teams[s].push(w);
            }
            if k == 0 && !ma.is_empty() {
                first_logged = Some(if ma[0].side == "a" { 0 } else { 1 });
            }
        }
        if teams[0].is_empty() || teams[1].is_empty() { continue; }
        let cap = last.cap.filter(|c| c.enabled != 0 && c.value > 0).map(|c| c.value);
        // partner minions at the closing hero attack: new ids vs the last minion attack
        let mut join: [Option<Vec<i32>>; 2] = [None, None];
        if let (Some(hit), Some(lm)) = (last.attacks.last(), minion_attacks(last).last()) {
            for s in 0..2 {
                let key = if s == 0 { "a" } else { "b" };
                if hit.side != key || teams[s].len() != 1 { continue; }
                let before: Vec<u32> = pick(s, &lm.pre.a, &lm.pre.b).iter().map(|m| m.id).collect();
                let tiers: Vec<i32> = pick(s, &hit.pre.a, &hit.pre.b).iter()
                    .filter(|m| !before.contains(&m.id))
                    .filter_map(|m| db_tier(&m.card)).collect();
                join[s] = Some(tiers);
            }
        }
        out.push(Round {
            game: &last.game, round: last.round, result, taken, cap,
            teams, soc, first_logged, join,
        });
    }
    out
}

#[derive(Default)]
struct Tally { win: u32, tie: u32, loss: u32, unknown: u32, loss_dmg: Vec<i32> }

fn show(db: &CardDb, c: &Combat, label: &str) {
    for s in 0..2 {
        let v: Vec<String> = c.sides[s].board.iter()
            .map(|m| format!("{} {}/{}", db.def(m.card).name, m.atk, m.hp)).collect();
        eprintln!("  {label} side {}: [{}]", if s == 0 { "a" } else { "b" }, v.join(", "));
    }
}

/// DEBUG="<game> <round>": print each stage's boards for the first seeds.
fn simulate(db: &CardDb, r: &Round, seed: u64) -> Option<Outcome> {
    let dbg = std::env::var("DEBUG").ok().is_some_and(|d| d == format!("{} {}", r.game, r.round)) && seed < 3;
    let a = r.teams[0][0].build(db)?;
    let b = r.teams[1][0].build(db)?;
    let mut c = Combat::new(db, a, b, seed);
    c.damage_cap = r.cap;
    let mut idx = [0usize; 2];
    let mut first = true;
    loop {
        if dbg { eprintln!("seed {seed} stage start"); show(db, &c, "start"); }
        let decided = c.fight(first && r.soc);
        first = false;
        if dbg { show(db, &c, "end  "); }
        if !decided { return Some(Outcome::Tie); }
        let mut out = [false; 2];
        for s in 0..2 {
            if !c.sides[s].board.is_empty() { continue; }
            idx[s] += 1;
            match r.teams[s].get(idx[s]) {
                Some(w) => { let side = w.build(db)?; c.replace_side(s, side); }
                // partner never seen in the log: can't tell how this ends
                None if idx[s] < 2 => return None,
                None => out[s] = true,
            }
        }
        // damage: winner's tier + its survivors' tiers, plus (Duos) the partner's minions
        // when the partner never fought, filling up to 7; then the cap
        let dmg = |c: &Combat, w: usize| {
            let side = &c.sides[w];
            let mut d = side.tier as i32 + side.board.iter().map(|m| db.def(m.card).tier as i32).sum::<i32>();
            if idx[w] == 0 {
                if let Some(j) = &r.join[w] {
                    let room = 7usize.saturating_sub(side.board.len());
                    d += j.iter().take(room).sum::<i32>();
                }
            }
            match r.cap { Some(cap) => d.min(cap), None => d }
        };
        match out {
            [true, true] => return Some(Outcome::Tie),
            [true, false] => return Some(Outcome::Win { side: 1, damage: dmg(&c, 1) }),
            [false, true] => return Some(Outcome::Win { side: 0, damage: dmg(&c, 0) }),
            _ => {} // a fresh warband came in: next stage
        }
    }
}

fn main() {
    let n: u64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(2000);
    let db = CardDb::load_default();
    let stages = load_stages();
    let mut disagree = Vec::new();
    let rs = rounds(&stages, &mut disagree);

    println!("{:<20} {:>3}  {:<5} {:>6} {:>6} {:>6} {:>5}  {:>7}  damage taken (log | engine on loss)",
        "game", "rnd", "log", "win%", "tie%", "loss%", "unk%", "P(log)");
    let (mut n_known, mut sum_p, mut logloss, mut surprises) = (0u32, 0.0f64, 0.0f64, 0u32);
    let (mut exp_w, mut exp_l, mut act_w, mut act_l) = (0.0f64, 0.0f64, 0u32, 0u32);
    let (mut dmg_n, mut dmg_hit) = (0u32, 0.0f64);
    for r in &rs {
        let mut t = Tally::default();
        for seed in 0..n {
            match simulate(&db, r, seed) {
                None => t.unknown += 1,
                Some(Outcome::Tie) => t.tie += 1,
                Some(Outcome::Win { side: 0, .. }) => t.win += 1,
                Some(Outcome::Win { damage, .. }) => { t.loss += 1; t.loss_dmg.push(damage); }
            }
        }
        let known = (t.win + t.tie + t.loss) as f64;
        let pct = |x: u32| if known > 0.0 { 100.0 * x as f64 / known } else { f64::NAN };
        let p_log = if known > 0.0 {
            (match r.result { "win" => t.win, "loss" => t.loss, _ => t.tie }) as f64 / known
        } else { f64::NAN };
        let dmg = if t.loss_dmg.is_empty() { String::from("-") } else {
            let mean = t.loss_dmg.iter().sum::<i32>() as f64 / t.loss_dmg.len() as f64;
            let (mn, mx) = (t.loss_dmg.iter().min().unwrap(), t.loss_dmg.iter().max().unwrap());
            format!("mean {mean:.1} ({mn}-{mx})")
        };
        let taken = if r.result == "loss" { r.taken.map(|x| x.to_string()).unwrap_or("?".into()) } else { "-".into() };
        let flag = if p_log < 0.05 { "  <-- surprise" } else { "" };
        println!("{:<20} {:>3}  {:<5} {:>6.1} {:>6.1} {:>6.1} {:>5.1}  {:>7.3}  {} | {}{}{}",
            r.game, r.round, r.result, pct(t.win), pct(t.tie), pct(t.loss),
            100.0 * t.unknown as f64 / n as f64, p_log, taken, dmg,
            if r.soc { "  [SoC]" } else { "" }, flag);
        let _ = r.first_logged;
        if known > 0.0 {
            n_known += 1;
            sum_p += p_log;
            logloss -= p_log.max(1e-3).ln();
            if p_log < 0.05 { surprises += 1; }
            exp_w += t.win as f64 / known;
            exp_l += t.loss as f64 / known;
            if r.result == "win" { act_w += 1 }
            if r.result == "loss" { act_l += 1 }
            if r.result == "loss" && !t.loss_dmg.is_empty() {
                if let Some(taken) = r.taken {
                    dmg_n += 1;
                    dmg_hit += t.loss_dmg.iter().filter(|&&d| d == taken).count() as f64 / t.loss_dmg.len() as f64;
                }
            }
        }
    }
    println!();
    println!("rounds simulated: {} ({} seeds each); with known odds: {n_known}", rs.len(), n);
    println!("mean probability the engine gave the logged result: {:.3}", sum_p / n_known.max(1) as f64);
    println!("log-loss per round: {:.3}  (coin flip between 2 results = 0.693)", logloss / n_known.max(1) as f64);
    println!("surprises (logged result had < 5%): {surprises}");
    println!("calibration: expected wins {exp_w:.1} vs actual {act_w}; expected losses {exp_l:.1} vs actual {act_l}");
    println!("damage on logged losses: engine hits the exact value {:.0}% of the time (over {dmg_n} losses)",
        100.0 * dmg_hit / dmg_n.max(1) as f64);
    if !disagree.is_empty() {
        println!("\nresults taken from the log where the archive (game.json) disagrees:");
        for d in &disagree { println!("  {d}"); }
    }
}
