//! Which Buy / Sell / Pass choices fine mode prefers over its turn plan, per card and per
//! situation. Every seat plays fine mode with the same network (no exploration).
//!     cargo run --release --example choices [-- solo] [lobbies=400] [net=path] [out=path]
//! Writes a Markdown report (default: next to the network, `choices.md`).
use bgsim::cards::{race, CardId};
use bgsim::game::{Bot, Game, MAX_TURNS};
use bgsim::rng::Rng;
use bgsim::nn::Mlp;
use bgsim::shop::Action;
use bgsim::value::{play_recorded, FineChoice, Player, ValueBot};
use bgsim::CardDb;
use std::collections::HashMap;
use std::fmt::Write;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Instant;

fn kind(a: Action) -> &'static str {
    match a {
        Action::Buy(_) => "buy",
        Action::Sell(_) => "sell",
        Action::Pass(_) => "pass",
        Action::Play(..) => "play",
        Action::Move(..) => "move",
        Action::Refresh => "refresh",
        Action::Freeze => "freeze",
        Action::TierUp => "level",
        Action::Magnetize(..) => "magnetize",
        Action::Discover(_) => "discover",
        Action::Activate(..) => "activate",
        Action::EndTurn => "end turn",
        Action::HeroPower(_) | Action::HeroPower2(_) => "hero power",
    }
}

fn phase(turn: u32) -> &'static str {
    // game.turn counts recruit phases from 1
    match turn {
        0..=3 => "turns 1-3",
        4..=6 => "turns 4-6",
        7..=9 => "turns 7-9",
        _ => "turns 10+",
    }
}

const PHASES: [&str; 4] = ["turns 1-3", "turns 4-6", "turns 7-9", "turns 10+"];

fn tribes(r: u16) -> String {
    if r == race::ALL {
        return "All".into();
    }
    let names = ["Beast", "Demon", "Dragon", "Elemental", "Mech", "Murloc", "Naga", "Pirate", "Quilboar", "Undead", "Aberration"];
    let v: Vec<&str> = (0..names.len()).filter(|i| r & (1 << i) != 0).map(|i| names[i]).collect();
    if v.is_empty() { "-".into() } else { v.join("/") }
}

/// Per card and action kind: the plan's choice kept, added by the network, vetoed by it.
#[derive(Default, Clone, Copy)]
struct Count {
    kept: u32,
    added: u32,
    vetoed: u32,
    gain: f64,
}

/// Groups of overrides for the outcome check.
fn category(db: &CardDb, c: &FineChoice) -> String {
    let d = kind(c.default);
    let other = |k: &str| if matches!(k, "play" | "level" | "refresh" | "end turn" | "buy" | "sell" | "pass") { k.to_string() } else { "move/magnetize/freeze".into() };
    match c.chosen {
        Action::Buy(_) if d == "buy" => "buy: a different shop card".into(),
        Action::Buy(_) => format!("buy: instead of {}", other(d)),
        Action::Sell(_) => {
            let def = c.chosen_card.map(|x| db.def(x));
            match def {
                Some(x) if x.is_golden() => "sell: a golden minion".into(),
                Some(x) if x.tier >= 4 => "sell: a tier 4+ minion".into(),
                _ => format!("sell: tier 1-3, instead of {}", other(d)),
            }
        }
        _ => format!("pass: instead of {}", other(d)),
    }
}

/// Play the game out from `g` after `seat` takes `a`; every seat then plays the coarse
/// value bot. Returns `seat`'s team place.
fn rollout(g: &Game, seat: usize, a: Action, net: &Arc<Mlp>, duos: bool, seed: u64) -> u8 {
    let mut g1 = g.clone();
    g1.log.clear();
    g1.rng = Rng::new(seed);
    g1.apply(seat, a);
    let mut bots: Vec<ValueBot> = (0..g1.seats.len())
        .map(|s| ValueBot::new(Some(net.clone()), duos, 0.0, seed ^ (s as u64 + 1) * 0x9E37)).collect();
    let mut legal = Vec::new();
    for s in g1.waiting_seats() {
        g1.recruit(s, &mut bots[s], &mut legal);
    }
    g1.end_turn();
    while !g1.over() && g1.turn < MAX_TURNS {
        for s in g1.begin_turn() {
            g1.recruit(s, &mut bots[s], &mut legal);
        }
        g1.end_turn();
    }
    g1.finish();
    g1.teams[g1.seats[seat].team].place
}

/// A fine-mode seat that checks a sample of its own overrides by paired playouts.
struct Spy {
    v: ValueBot,
    net: Arc<Mlp>,
    duos: bool,
    /// Sampling probability (per million overrides).
    p: usize,
    pairs: usize,
    rng: Rng,
    /// (category, predicted gain, measured gain) in places; positive = the override helped.
    out: Vec<(String, f32, f32)>,
}

impl Bot for Spy {
    fn turn_done(&mut self, g: &Game, seat: usize) {
        self.v.turn_done(g, seat);
    }
    fn act(&mut self, g: &Game, seat: usize, legal: &[Action]) -> Action {
        let n0 = self.v.choice_log.as_ref().map_or(0, |l| l.len());
        let a = self.v.act(g, seat, legal);
        let log = self.v.choice_log.as_ref().unwrap();
        if log.len() > n0 {
            let c = *log.last().unwrap();
            if c.chosen != c.default && self.rng.below(1_000_000) < self.p {
                let mut diff = 0.0;
                for _ in 0..self.pairs {
                    let rs = self.rng.next_u64();
                    let pd = rollout(g, seat, c.default, &self.net, self.duos, rs) as f32;
                    let pc = rollout(g, seat, c.chosen, &self.net, self.duos, rs) as f32;
                    diff += pd - pc;
                }
                self.out.push((category(g.db, &c), c.gain, diff / self.pairs as f32));
            }
        }
        a
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let duos = !args.iter().any(|a| a == "solo");
    let lobbies: usize = args.iter().filter_map(|a| a.strip_prefix("lobbies=").and_then(|x| x.parse().ok()))
        .next().unwrap_or(400);
    let root = format!("{}/../data/league/{}", env!("CARGO_MANIFEST_DIR"), if duos { "duos_fine" } else { "solo_fine" });
    let path = args.iter().find_map(|a| a.strip_prefix("net=").map(String::from))
        .unwrap_or_else(|| format!("{root}/gen4.json"));
    let out = args.iter().find_map(|a| a.strip_prefix("out=").map(String::from)).unwrap_or_else(|| {
        let p = std::path::Path::new(&path);
        p.with_file_name("choices.md").to_string_lossy().into_owned()
    });
    let db = CardDb::load_default();
    let net = Arc::new(bgsim::features::fit_network(Mlp::load(std::path::Path::new(&path)).expect("network file"), &db));
    let verify: usize = args.iter().filter_map(|a| a.strip_prefix("verify=").and_then(|x| x.parse().ok()))
        .next().unwrap_or(0);
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    let t0 = Instant::now();

    // play
    let next = AtomicUsize::new(0);
    let logs: Vec<FineChoice> = std::thread::scope(|sc| {
        let hs: Vec<_> = (0..threads).map(|_| sc.spawn(|| {
            let mut mine = Vec::new();
            loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                if i >= lobbies {
                    return mine;
                }
                let seed = 9_000 + i as u64;
                let mut g = Game::new(&db, duos, seed);
                let mut players: Vec<Player> = (0..g.seats.len()).map(|s| {
                    let mut v = ValueBot::new(Some(net.clone()), duos, 0.0, seed * 31 + s as u64);
                    v.fine = true;
                    v.choice_log = Some(Vec::new());
                    Player::Value(v)
                }).collect();
                play_recorded(&mut g, &mut players);
                for p in players {
                    if let Player::Value(v) = p {
                        mine.extend(v.choice_log.unwrap());
                    }
                }
            }
        })).collect();
        hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });

    // aggregate
    let mut pairs: HashMap<(&str, &str), (u32, f64)> = HashMap::new();
    let mut by_phase: HashMap<&str, (u32, u32)> = HashMap::new();
    let mut cards: HashMap<(CardId, &str), Count> = HashMap::new();
    let mut swaps: HashMap<(CardId, CardId), u32> = HashMap::new();
    let mut overrides = 0u32;
    for c in &logs {
        let ph = by_phase.entry(phase(c.turn)).or_default();
        ph.0 += 1;
        if c.chosen == c.default {
            if let Some(card) = c.default_card {
                cards.entry((card, kind(c.default))).or_default().kept += 1;
            }
            continue;
        }
        overrides += 1;
        ph.1 += 1;
        if let (Action::Buy(_), Action::Buy(_), Some(a), Some(b)) = (c.default, c.chosen, c.default_card, c.chosen_card) {
            *swaps.entry((b, a)).or_default() += 1;
        }
        let e = pairs.entry((kind(c.default), kind(c.chosen))).or_default();
        e.0 += 1;
        e.1 += c.gain as f64;
        if let Some(card) = c.default_card {
            let e = cards.entry((card, kind(c.default))).or_default();
            e.vetoed += 1;
            e.gain += c.gain as f64;
        }
        if let Some(card) = c.chosen_card {
            let e = cards.entry((card, kind(c.chosen))).or_default();
            e.added += 1;
            e.gain += c.gain as f64;
        }
    }

    // report
    let mut r = String::new();
    let mode = if duos { "Duos" } else { "solo" };
    writeln!(r, "# Fine-mode choices ({mode})\n").unwrap();
    writeln!(r, "Network `{}`, {lobbies} lobbies, every seat in fine mode without exploration \
        (cards {}). Measured inside the engine only: this is how *this* bot plays its own lobbies, \
        not advice for real games yet.\n", std::path::Path::new(&path).file_name().unwrap().to_string_lossy(), db.version).unwrap();
    writeln!(r, "Logged: {} decisions where the plan's action or the network's pick was a buy, sell or \
        pass; the network overrode the plan in {overrides} ({:.1}%). \"Gain\" is the network's own \
        estimate of the team place it saves (places; an estimate, not a measurement).\n",
        logs.len(), 100.0 * overrides as f64 / logs.len().max(1) as f64).unwrap();

    writeln!(r, "## Overrides by game phase\n\n| phase | logged | overridden |\n|---|---:|---:|").unwrap();
    for p in PHASES {
        let (n, o) = by_phase.get(p).copied().unwrap_or_default();
        writeln!(r, "| {p} | {n} | {o} ({:.1}%) |", 100.0 * o as f64 / n.max(1) as f64).unwrap();
    }

    writeln!(r, "\n## What replaced what\n\n| plan wanted | network chose | times | share | mean gain |\n|---|---|---:|---:|---:|").unwrap();
    let mut pv: Vec<_> = pairs.into_iter().collect();
    pv.sort_by(|a, b| b.1 .0.cmp(&a.1 .0));
    for ((d, c), (n, g)) in pv {
        writeln!(r, "| {d} | {c} | {n} | {:.1}% | {:.3} |", 100.0 * n as f64 / overrides.max(1) as f64, g / n as f64).unwrap();
    }

    let name = |c: CardId| {
        let d = db.def(c);
        format!("{}{}", d.name, if d.is_golden() { " (golden)" } else { "" })
    };
    // per tribe (a multi-tribe card counts for each of its tribes)
    writeln!(r, "\n## By tribe\n\nShift = (added − vetoed) / plan's choices of that kind (kept + vetoed).\n\n\
        | tribe | buys (plan) | buy shift | sells (plan) | sell shift | passes (plan) | pass shift |\n|---|---:|---:|---:|---:|---:|---:|").unwrap();
    let tribe_names = ["Beast", "Demon", "Dragon", "Elemental", "Mech", "Murloc", "Naga", "Pirate", "Quilboar", "Undead", "Aberration"];
    for (i, t) in tribe_names.iter().enumerate().chain([(usize::MAX, &"none")]) {
        let mut row = format!("| {t} |");
        for k in ["buy", "sell", "pass"] {
            let n = cards.iter().filter(|((c, kk), _)| {
                let rc = db.def(*c).races;
                *kk == k && if i == usize::MAX { rc == 0 } else { rc & (1 << i) != 0 }
            }).fold(Count::default(), |a, (_, n)| Count { kept: a.kept + n.kept, added: a.added + n.added, vetoed: a.vetoed + n.vetoed, gain: 0.0 });
            let plan = n.kept + n.vetoed;
            write!(row, " {plan} | {:+.0}% |", 100.0 * (n.added as f64 - n.vetoed as f64) / plan.max(1) as f64).unwrap();
        }
        writeln!(r, "{row}").unwrap();
    }

    writeln!(r, "\n## Buy swaps\n\nThe plan's buy replaced by another buy from the same shop (most frequent pairs).\n\n\
        | network bought | instead of | times |\n|---|---|---:|").unwrap();
    let mut sw: Vec<_> = swaps.into_iter().collect();
    sw.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    for ((b, a), n) in sw.into_iter().take(25) {
        writeln!(r, "| {} | {} | {n} |", name(b), name(a)).unwrap();
    }

    let min = (lobbies / 40).max(5) as u32;
    for (k, title, more, less) in [
        ("buy", "Buys", "bought more often than the plan", "bought less often than the plan"),
        ("sell", "Sells", "sold more often than the plan", "sold less often than the plan"),
        ("pass", "Passes", "passed more often than the plan", "passed less often than the plan"),
    ] {
        let mut v: Vec<(CardId, Count)> = cards.iter().filter(|((_, kk), _)| *kk == k).map(|((c, _), n)| (*c, *n)).collect();
        if v.is_empty() {
            continue;
        }
        let tot: (u32, u32, u32) = v.iter().fold((0, 0, 0), |a, (_, n)| (a.0 + n.kept, a.1 + n.added, a.2 + n.vetoed));
        writeln!(r, "\n## {title}\n\nAll cards: plan's {k} kept {}, added by the network {}, vetoed {}. \
            Shift = (added − vetoed) / plan's {k}s (kept + vetoed); cards with at least {min} logged \
            {k}s.\n", tot.0, tot.1, tot.2).unwrap();
        v.retain(|(_, n)| n.kept + n.added + n.vetoed >= min);
        let shift = |n: &Count| (n.added as f64 - n.vetoed as f64) / (n.kept + n.vetoed).max(1) as f64;
        v.sort_by(|a, b| shift(&b.1).partial_cmp(&shift(&a.1)).unwrap().then(a.0.cmp(&b.0)));
        for (head, rows) in [(more, v.iter().filter(|x| shift(&x.1) > 0.0).take(20).collect::<Vec<_>>()),
                             (less, v.iter().rev().filter(|x| shift(&x.1) < 0.0).take(20).collect::<Vec<_>>())] {
            if rows.is_empty() {
                continue;
            }
            writeln!(r, "**{}**\n\n| card | tier | tribe | kept | added | vetoed | shift |\n|---|---:|---|---:|---:|---:|---:|", head[..1].to_uppercase() + &head[1..]).unwrap();
            for (c, n) in rows {
                let d = db.def(*c);
                writeln!(r, "| {} | {} | {} | {} | {} | {} | {:+.0}% |", name(*c), d.tier, tribes(d.races),
                    n.kept, n.added, n.vetoed, 100.0 * shift(n)).unwrap();
            }
            writeln!(r).unwrap();
        }
    }
    if verify > 0 {
        // outcome check: a sample of overrides, each played out both ways with the same
        // random numbers (8 pairs), all seats continuing with the coarse value bot
        let t1 = Instant::now();
        let next = AtomicUsize::new(0);
        let res: Vec<(String, f32, f32)> = std::thread::scope(|sc| {
            let hs: Vec<_> = (0..threads).map(|_| sc.spawn(|| {
                let mut mine = Vec::new();
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    if i >= verify {
                        return mine;
                    }
                    let seed = 77_000 + i as u64;
                    let mut g = Game::new(&db, duos, seed);
                    let mut spies: Vec<Spy> = (0..g.seats.len()).map(|s| {
                        let mut v = ValueBot::new(Some(net.clone()), duos, 0.0, seed * 31 + s as u64);
                        v.fine = true;
                        v.choice_log = Some(Vec::new());
                        Spy { v, net: net.clone(), duos, p: 30_000, pairs: 8, rng: Rng::new(seed ^ (s as u64) << 20), out: Vec::new() }
                    }).collect();
                    let mut legal = Vec::new();
                    while !g.over() && g.turn < MAX_TURNS {
                        for s in g.begin_turn() {
                            g.recruit(s, &mut spies[s], &mut legal);
                        }
                        g.end_turn();
                    }
                    for s in spies {
                        mine.extend(s.out);
                    }
                }
            })).collect();
            hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
        });
        let mut cats: HashMap<String, Vec<(f32, f32)>> = HashMap::new();
        for (c, p, m) in &res {
            cats.entry(c.clone()).or_default().push((*p, *m));
        }
        let mut cv: Vec<_> = cats.into_iter().collect();
        cv.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then(a.0.cmp(&b.0)));
        let all: Vec<(f32, f32)> = res.iter().map(|x| (x.1, x.2)).collect();
        writeln!(r, "\n## Do the overrides pay off? (outcome check)\n\n{} overrides sampled from {verify} \
            further fine-mode lobbies. Each was played to the end both ways from the same state with the \
            same random numbers, 8 times; afterwards every seat plays the coarse value bot (plans only), \
            so this measures the choice itself, not the rest of fine mode. Gain = team place with the \
            plan's action minus place with the network's (positive = the override helped). ± is one \
            standard error.\n\n| override | n | predicted gain | measured gain | helped / hurt |\n|---|---:|---:|---:|---:|",
            res.len()).unwrap();
        let row = |name: &str, v: &[(f32, f32)]| {
            let n = v.len() as f64;
            let pm = v.iter().map(|x| x.0 as f64).sum::<f64>() / n;
            let mm = v.iter().map(|x| x.1 as f64).sum::<f64>() / n;
            let var = v.iter().map(|x| (x.1 as f64 - mm).powi(2)).sum::<f64>() / (n - 1.0).max(1.0);
            let up = v.iter().filter(|x| x.1 > 0.0).count();
            let down = v.iter().filter(|x| x.1 < 0.0).count();
            format!("| {name} | {} | {pm:.3} | {mm:+.3} ± {:.3} | {up} / {down} |", v.len(), (var / n).sqrt())
        };
        writeln!(r, "{}", row("**all**", &all)).unwrap();
        for (c, v) in &cv {
            writeln!(r, "{}", row(c, v)).unwrap();
        }
        println!("outcome check: {} overrides in {:.0}s", res.len(), t1.elapsed().as_secs_f64());
    }
    std::fs::write(&out, &r).expect("write report");
    println!("{} decisions logged, {overrides} overrides, {:.0}s → {out}", logs.len(), t0.elapsed().as_secs_f64());
}
