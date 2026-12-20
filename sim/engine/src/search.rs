//! M5: a search bot whose value comes from playing the game out with the full engine.
//!
//! At the start of each of its turns the bot plays several candidate turn plans on copies
//! of the game (scripted policies: tier up on schedule / now / not, with or without tribe
//! focus). For each distinct plan it finishes the game `rollouts` times with a scripted
//! policy for every seat (its own later turns included) and averages its team's final
//! place. It then follows the plan with the best average. Every rollout reuses the same
//! seeds across plans (common random numbers), so plans are compared on the same futures.
//!
//! This is one step of policy improvement over the rollout policy: the bot should beat
//! the scripted bot it rolls out with. Limits (fine for M5, to be fixed by M6's learned
//! value): rollouts see the true hidden state (opponents' hands, the pool), and the
//! rollout policy plays everyone, so plans are judged against scripted opponents.

use crate::bots::{CurveBot, TierRule};
use crate::game::{Bot, Game};
use crate::rng::Rng;
use crate::shop::Action;

/// Records the actions a policy takes (to spot plans that act identically).
struct Recorder<'b> {
    inner: &'b mut dyn Bot,
    actions: Vec<Action>,
}

impl Bot for Recorder<'_> {
    fn act(&mut self, g: &Game, seat: usize, legal: &[Action]) -> Action {
        let a = self.inner.act(g, seat, legal);
        self.actions.push(a);
        a
    }
}

#[derive(Clone, Debug, Default)]
pub struct SearchStats {
    /// Turns planned.
    pub decisions: u64,
    /// How often each plan was chosen (index into `plans`).
    pub chosen: Vec<u64>,
    /// Rollouts played.
    pub rollouts: u64,
    /// Per decision: (turn, tier before the turn, chosen plan, its mean place, the
    /// schedule plan's mean place).
    pub log: Vec<(u32, u8, usize, f64, f64)>,
}

pub struct SearchBot {
    /// Rollouts per distinct plan.
    pub rollouts: usize,
    /// Candidate turn plans.
    pub plans: Vec<CurveBot>,
    /// Policy for every seat in the rollouts.
    pub rollout_policy: CurveBot,
    pub stats: SearchStats,
    /// The actions the chosen plan took on the copy (the real turn should match them).
    pub expected: Vec<Action>,
    seed: u64,
    planned: Option<(u32, usize)>,
}

impl SearchBot {
    /// Plan names, in `plans` order.
    pub fn plan_name(&self, k: usize) -> String {
        let p = &self.plans[k];
        format!("{:?}{}", p.tier_rule, if p.tribe_focus { "+tribe" } else { "" })
    }

    /// Six plans: {schedule, rush, hold} × {no tribe focus, tribe focus}; rollouts with the
    /// standard curve bot.
    pub fn new(seed: u64, rollouts: usize) -> Self {
        let mut plans = Vec::new();
        for tribe in [false, true] {
            for rule in [TierRule::Schedule, TierRule::Rush, TierRule::Hold] {
                let mut p = CurveBot::standard();
                p.tribe_focus = tribe;
                p.tier_rule = rule;
                plans.push(p);
            }
        }
        let n = plans.len();
        SearchBot {
            rollouts, plans, rollout_policy: CurveBot::standard(),
            stats: SearchStats { chosen: vec![0; n], ..Default::default() }, expected: Vec::new(), seed, planned: None,
        }
    }

    /// Mean final place of `seat`'s team for each plan (`None` = acts like an earlier plan).
    pub fn evaluate(&mut self, g: &Game, seat: usize) -> Vec<Option<f64>> {
        self.evaluate_with_actions(g, seat).0
    }

    /// `evaluate`, plus each plan's actions on the copy.
    fn evaluate_with_actions(&mut self, g: &Game, seat: usize) -> (Vec<Option<f64>>, Vec<Vec<Action>>) {
        let team = g.seats[seat].team;
        let mut seen: Vec<(Vec<Action>, usize)> = Vec::new();
        let mut out = vec![None; self.plans.len()];
        let mut acts = vec![Vec::new(); self.plans.len()];
        let mut legal = Vec::new();
        for k in 0..self.plans.len() {
            // play this seat's turn with plan k (deterministic: same state, same rng)
            let mut g1 = g.clone();
            g1.log.clear();
            let mut plan = self.plans[k].clone();
            let mut rec = Recorder { inner: &mut plan, actions: Vec::new() };
            g1.recruit(seat, &mut rec, &mut legal);
            if seen.iter().any(|(a, _)| *a == rec.actions) {
                continue;
            }
            seen.push((rec.actions.clone(), k));
            acts[k] = rec.actions;
            let mut total = 0u64;
            for i in 0..self.rollouts {
                let mut g2 = g1.clone();
                g2.rng = Rng::new(self.seed ^ (g.turn as u64) << 32 ^ (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
                let mut bots: Vec<Box<dyn Bot>> = (0..g2.seats.len())
                    .map(|_| Box::new(self.rollout_policy.clone()) as Box<dyn Bot>).collect();
                for w in g2.waiting_seats() {
                    g2.recruit(w, bots[w].as_mut(), &mut legal);
                }
                g2.end_turn();
                let places = g2.run(&mut bots);
                total += places[team] as u64;
            }
            self.stats.rollouts += self.rollouts as u64;
            out[k] = Some(total as f64 / self.rollouts as f64);
        }
        (out, acts)
    }

    fn plan(&mut self, g: &Game, seat: usize) -> usize {
        let (scores, mut acts) = self.evaluate_with_actions(g, seat);
        let mut best = 0;
        for (k, s) in scores.iter().enumerate() {
            if let (Some(s), Some(b)) = (s, scores[best]) {
                if *s < b {
                    best = k;
                }
            }
        }
        self.expected = std::mem::take(&mut acts[best]);
        self.stats.decisions += 1;
        self.stats.chosen[best] += 1;
        self.stats.log.push((g.turn, g.seats[seat].tier, best, scores[best].unwrap_or(0.0), scores[0].unwrap_or(0.0)));
        best
    }
}

impl Bot for SearchBot {
    fn act(&mut self, g: &Game, seat: usize, legal: &[Action]) -> Action {
        let k = match self.planned {
            Some((t, k)) if t == g.turn => k,
            _ => {
                let k = self.plan(g, seat);
                self.planned = Some((g.turn, k));
                k
            }
        };
        self.plans[k].act(g, seat, legal)
    }
}
