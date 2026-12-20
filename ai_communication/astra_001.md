# Can self-play beat average Battlegrounds Duos players?

## Independent technical review of the project

**Based on project handoff dated 2026-12-20.**

This review assesses the current architecture, experimental results,
limitations, and recommended research direction.

The conclusions are based on the supplied project handoff, not an
independent inspection of the source code or reproduction of experiments.

All measurements mentioned below are reported project results.
Recommendations and assessments are technical judgments.

---

## 1. Executive summary

**Yes, beating average Hearthstone Battlegrounds Duos players through
self-play alone is a realistic research goal.**

Human gameplay demonstrations are not necessarily required for training
a strong agent, provided that:

- The simulator is sufficiently accurate.
- The agent can explore sufficiently diverse strategies.
- The learning algorithm can identify and retain successful strategies.
- The agent learns cooperative decision-making.
- The evaluation methodology prevents misleading improvements.

The current project already has most of the infrastructure required to
pursue this goal.

The primary concern is not whether self-play is theoretically capable
of producing a strong Battlegrounds agent.

The primary concern is whether the current architecture allows self-play
to discover sufficiently novel strategies.

My recommendation is to continue the project, preserve the existing
simulator and rollout-based training infrastructure, and investigate
action-level exploration before investing significantly more computation
in repeated generations of the current training loop.

---

## 2. Assessment of the current project

| Component | Assessment |
|---|---|
| Engineering approach | Excellent |
| Experimental methodology | Excellent |
| Simulator foundation | Very promising |
| Combat simulation | Good foundation, requires continued validation |
| Value network | Useful but limited |
| Early-game decisions | Competitive in current measurements |
| Mid-game decisions | Promising |
| Late-game combinations | Major weakness |
| Duos cooperation | Requires dedicated learning and evaluation |
| Current self-play loop | Showing signs of saturation |
| Above-average human strength | Not demonstrated yet |
| Long-term potential | High |

The project is approaching the problem in a scientifically reasonable
and technically mature way.

It is particularly encouraging that the project has prioritized
simulator accuracy, measurable improvements, and controlled experiments
rather than immediately attempting to train a very large neural network.

---

## 3. What the project is doing correctly

### 3.1. Building the simulator first

Building a fast, independent Rust simulator was probably the most
important engineering decision in the project.

Battlegrounds is a complicated learning environment because it combines:

- Random combat.
- Hidden information.
- Random shops.
- Economic decisions.
- Long-term scaling.
- Multiple competing teams.
- Cooperative decision-making.
- Complex card interactions.
- Frequent balance changes.

A reliable simulator makes it possible to:

- Generate effectively unlimited training data.
- Compare alternative decisions.
- Estimate counterfactual outcomes.
- Perform large-scale arena evaluations.
- Investigate unexpected behavior.
- Train without interacting with the live client.
- Replace the learning architecture without rebuilding the environment.

The simulator is arguably more valuable than the current neural network.

The learning architecture can be replaced relatively easily compared
with the effort required to rebuild the simulator.

### 3.2. Using paired play-outs

Using shared random seeds to compare alternative decisions is an
excellent choice.

Battlegrounds has a large amount of outcome variance.

For example, a good decision may result in an unlucky combat loss,
while a poor decision may result in an unexpectedly favorable sequence
of shops and combats.

Comparing alternative decisions under shared randomness can substantially
reduce the variance of their estimated difference.

This is especially important when attempting to measure improvements
of only a few hundredths of a placement.

Independent evaluation seeds should still be retained to avoid selecting
strategies that happen to perform well on particular random samples.

### 3.3. Measuring actual playing strength

The decision to prioritize arena performance over offline prediction
metrics is correct.

The ultimate objective is not to predict final placement accurately.

The objective is to make decisions that improve final placement.

These are related but different problems.

A network can have a better prediction loss while making worse decisions.

The observation that the offline benchmark failed to detect Expert 1's
measured improvement is an important experimental result.

Offline metrics should remain diagnostic tools, not the final
promotion criterion.

### 3.4. Recording negative experimental results

The project has already tested several reasonable ideas that did not
produce improvements:

- Additional expert iteration.
- Difference-based loss.
- League training using single-game outcomes.
- Two-step search.
- Additional activation evaluation.
- Offline ranking benchmarks.

Recording these results honestly is extremely valuable.

The project is following a proper experimental research methodology
rather than assuming that theoretically attractive ideas must work.

---

## 4. Interpretation of current results

### 4.1. Arena improvements

Reported improvements include:

| Change | Before | After | Improvement |
|---|---:|---:|---:|
| Spend leftover Gold | 2.203 | 2.136 | 0.067 |
| Expert 1 vs Gen 4 | 2.321 | 2.224 | 0.097 |
| Expert 3 vs Expert 1 | 2.103 | 2.074 | 0.029 |
| Carry plans | 2.039 | 1.959 | 0.080 |
| Effect weight 3 | 2.180 | 2.027 | 0.153 |

Lower mean placement is better.

These improvements were measured against different arena fields and
should not be added together.

An interesting observation is that several substantial improvements
have come from changing the available decision-making strategies rather
than simply retraining the value network.

This suggests that candidate generation and strategy representation
may currently be more limiting than raw network capacity.

This is a hypothesis, not a confirmed conclusion.

### 4.2. Comparison against the human player

Reported results from 182 real turns, each evaluated using 256 paired
play-outs:

| Rounds | Bot better | Human better | Mean advantage |
|---|---:|---:|---:|
| 1–5 | 6 | 6 | -0.002 |
| 6–9 | 12 | 17 | +0.066 |
| 10+ | 3 | 20 | -0.079 |
| All | 21 | 43 | 0.000 |

Positive mean advantage favors the bot.

The most interesting observation is not that the overall mean is zero.

The most interesting observation is that the agent appears to have
a specific weakness rather than being uniformly poor at the game.

The bot appears competitive during the early and middle stages of
the measured games.

Its performance deteriorates relative to the human player during
the late game.

This is encouraging because it identifies a concrete research problem.

However, these results do not establish equal human playing strength.

Important limitations include:

- Only one human player's decisions were evaluated.
- The number of independent games is relatively small.
- Multiple turns from the same game are correlated.
- The evaluation uses simulated continuations.
- The positions were generated by human gameplay.
- The simulator may favor certain strategies.
- The human player's skill relative to the population is not established
  by this experiment.

The results should be interpreted as diagnostic evidence rather than
a human skill benchmark.

---

## 5. The most important observation: search versus evaluation

The following observation from the project handoff is particularly
important:

> The network itself rates the user's end states better.
> The bot's search just never reaches them.

This suggests that at least part of the agent's weakness is related
to strategy discovery rather than strategy evaluation.

Consider the Terrorguard example.

| Decision sequence | Final total stats |
|---|---:|
| Initial board | 192 |
| Bot's result | 280 |
| Human's result | 799 |

The human player:

1. Preserved resource-generating minions.
2. Cast multiple tavern-buffing spells.
3. Refreshed the tavern to find suitable resources.
4. Used generated consumption effects.
5. Concentrated the resulting scaling onto a target minion.

The bot instead sold important synergy pieces in favor of immediately
valuable shop minions.

The successful sequence required understanding relationships between
multiple future actions.

Several individual actions may have appeared weak when evaluated
independently, even though the complete sequence was excellent.

The second reported example involving Timewarped Ball of Minions
demonstrates a similar issue.

| Decision sequence | Final total stats |
|---|---:|
| Initial board | 857 |
| Bot's result | Approximately 1,133 |
| Human's result | 1,854 |

Total stats are not the ultimate objective, and these examples alone
do not establish the general quality of the evaluator.

Nevertheless, the fact that the network reportedly preferred the
human end states is highly informative.

It suggests a distinction between three different capabilities:

| Capability | Current assessment |
|---|---|
| Recognizing a strong board | Some demonstrated ability |
| Choosing between available strategies | Demonstrated ability |
| Constructing a strong board through novel action sequences | Limited |

The third capability is where much of the intelligence of a strong
Battlegrounds player resides.

**A better evaluator alone cannot solve a search algorithm that never
generates the winning sequence.**

---

## 6. Why the current self-play loop may be saturating

The current architecture is approximately:

    Game state
        |
        v
    Generate scripted plans
        |
        v
    Explore individual alternative actions
        |
        v
    Evaluate resulting end-of-turn states
        |
        v
    Select the highest-rated result

This is a reasonable initial architecture.

However, it is fundamentally a learned evaluator operating inside
a human-designed strategy space.

Initially, the network has many opportunities to improve by learning
which available plans perform better.

As the network improves, fewer opportunities remain.

Eventually, the learning process can become:

    Better network
        |
        v
    Better selection among existing plans
        |
        v
    Better training examples
        |
        v
    Better network
        |
        v
    Already selecting most of the best available plans
        |
        v
    Few meaningfully different training examples
        |
        v
    Plateau

This may explain why additional expert iteration has produced limited
improvement.

The learning algorithm may not be fundamentally failing.

It may be exhausting the possibilities offered by its current
action-generation system.

**Self-play can only discover strategies that its exploration mechanism
allows it to discover.**

The failure of two-step search does not eliminate search as a potential
bottleneck.

Many meaningful Battlegrounds combinations require substantially more
than two coordinated actions.

It is also possible that the evaluator itself is limiting performance.

The reported correlation of approximately 0.3–0.5 between predicted
and played-out differences leaves significant room for improvement.

The two bottlenecks should be measured independently.

---

## 7. Recommended architectural direction

I would gradually move toward an architecture inspired by expert
iteration and AlphaZero-style policy improvement, adapted to the
stochastic, partially observable, cooperative and multiplayer nature
of Battlegrounds.

The proposed architecture is:

                      SELF-PLAY
                          |
                          v
                      Game state
                          |
                +---------+---------+
                |                   |
                v                   v
           Policy network      Value network
           What to try?        How good is it?
                |                   |
                +---------+---------+
                          |
                          v
                 Within-turn search
                          |
                          v
                 Improved decisions
                          |
                          v
                   Training dataset
                          |
                          v
                   Updated networks
                          |
                          v
                   Arena evaluation
                          |
                          v
                        Repeat

The important difference is that the agent learns both:

1. Which actions are worth exploring.
2. How to evaluate the consequences of those actions.

The current value network and simulator can remain useful components
of this architecture.

A complete rewrite is not recommended.

---

## 8. Recommended first experiment: diverse beam search

I would investigate beam search before immediately implementing full
Monte Carlo Tree Search.

Beam search is conceptually simpler, easier to inspect and relatively
straightforward to integrate with the existing Rust engine.

Instead of retaining only the highest-rated individual action,
retain multiple promising partial action sequences.

### 8.1. Suggested initial experiment

| Parameter | Initial experimental value |
|---|---|
| Beam width | 8–16 |
| Candidate actions per state | 6–12 |
| Maximum search depth | 8–16 actions |
| Earliest enabled round | 8–10 |
| Evaluation network | Frozen Expert 3 or confirmed best checkpoint |
| Existing scripted plans | Retained as fallback |

These are proposed starting values, not established optimal settings.

### 8.2. Strategic diversity

The search should preserve strategically different possibilities.

For example:

- Sell a resource generator for immediate stats.
- Preserve the generator and produce resources.
- Improve the tavern before consuming minions.
- Refresh to find additional synergy pieces.
- Pass a useful card to the teammate.
- Delay an activation until additional scaling is available.
- Temporarily accept a weaker board to complete a stronger sequence.

A beam containing sixteen nearly identical boards is considerably
less useful than a beam containing several fundamentally different
strategies.

Consider diversity mechanisms based on:

- Board composition.
- Remaining Gold.
- Hand contents.
- Preserved engine pieces.
- Tavern modification state.
- Teammate resources.
- Action history.
- Remaining scaling opportunities.

### 8.3. Avoiding premature pruning

A critical concern is that an end-of-turn evaluator may incorrectly
reject useful intermediate states.

For example, a player may temporarily sell a large minion, purchase
a utility card and then execute a sequence that produces a much
stronger final board.

The intermediate state may appear terrible.

Possible approaches include:

- Complete partial sequences using several existing scripted policies.
- Evaluate the potential of remaining resources.
- Train a separate intermediate-state evaluator.
- Retain some exploratory branches independently of value ranking.
- Use policy scores to guide partial sequences.
- Preserve branches that represent different strategic intentions.

### 8.4. Avoiding information leakage

Search must not exploit knowledge of future random events.

The agent must not be allowed to inspect:

- The actual unseen results of future refreshes.
- Future randomly generated cards.
- Hidden opponent information.
- Random combat outcomes before committing decisions.

Random events should be represented through sampled possible outcomes
and decisions should be based on expected consequences.

Otherwise, the search may learn to exploit simulator randomness in a
way that is impossible during legitimate gameplay.

---

## 9. Introduce a learned action policy

The current value network estimates the quality of a resulting state.

A policy network should estimate which legal actions deserve
consideration in the current state.

For every legal action, the policy could estimate its relative
probability or priority.

### 9.1. Suggested policy inputs

| Feature family | Examples |
|---|---|
| Action type | Buy, sell, play, refresh, pass, activate |
| Card identity | Card ID or learned embedding |
| Card properties | Tier, stats, tribes, keywords |
| Functional effects | Generates spells, consumes minions, transfers stats |
| Board synergy | Compatible generators and payoffs |
| Economy | Gold, refresh cost, remaining purchasing power |
| Tavern | Buff level, available resources |
| Hand | Spells, playable combinations, available space |
| Teammate | Composition, engine pieces, available space |
| Game phase | Round, health, elimination risk |
| Action target | Affected minion, board or teammate |

The policy does not need to be a large language model.

A relatively small neural network operating on structured game
information is a reasonable starting point.

### 9.2. Training the policy

Initially, generate policy targets from stronger decisions discovered
through search.

For example:

1. Generate a position through self-play.
2. Explore multiple candidate sequences.
3. Evaluate promising candidates through paired play-outs.
4. Identify high-quality initial actions.
5. Train the policy to prioritize those actions.
6. Use the improved policy to guide future exploration.

The policy should improve the efficiency of strategy discovery.

It should not completely eliminate exploration.

If the policy is allowed to permanently exclude unfamiliar actions,
the system may develop another form of self-play saturation.

---

## 10. Feature representation and generalization

Feature representation deserves substantial attention.

It may be more important at this stage than the exact optimizer,
network depth or loss function.

Battlegrounds requires generalization across:

- Different cards.
- Different combinations.
- Different heroes.
- Different game phases.
- Different patches.

Consider a patch containing:

- Card A, which generates spells.
- Card B, which benefits from casting spells.

A later patch replaces them with:

- Card C, which generates different spells.
- Card D, which benefits from casting spells.

An agent that primarily learns card identities may need to relearn
the interaction from scratch.

An agent that represents functional properties has a better opportunity
to transfer its knowledge.

### 10.1. Recommended mechanical concepts

The network should have access to representations of:

- Resource generators.
- Resource consumers.
- Scaling engines.
- Trigger sources.
- Trigger multipliers.
- Permanent buffs.
- Temporary buffs.
- Immediate value.
- Delayed value.
- Board-space requirements.
- Economy generation.
- Tavern modifications.
- Target restrictions.
- Spell production.
- Stat transfer.
- Consumption effects.
- Repeated activation opportunities.
- Synergy dependencies.
- Teammate compatibility.

These properties should describe what cards do rather than manually
dictating their strategic value.

For example, it is preferable for the model to learn that a spell
generator is valuable on a particular board rather than assigning every
spell generator a fixed strategic score.

### 10.2. Long-term network architecture

Longer term, consider an entity-based network in which:

- Each board minion is represented as an entity.
- Each hand card is represented as an entity.
- Each shop card is represented as an entity.
- Teammate entities are represented separately.
- Global game information is represented independently.
- Relationships between entities are learned through attention or
  another interaction mechanism.

A small attention-based architecture may eventually represent complex
relationships better than a flat MLP.

However, replacing the current MLP should not be the first priority
without evidence that representation is the primary bottleneck.

### 10.3. Guiding principle

**Program what a card does, not necessarily how the card should be used.**

The long-term objective should be to implement the mechanics of a new
card and allow the agent to discover its strategic applications.

This is especially important if automatic adaptation to new patches
is a central project objective.

---

## 11. Preserve rollout-averaged training targets

The existing experiments provide useful evidence:

- Initial expert iteration improved playing strength.
- Training on single-game outcomes performed worse.
- Additional training using similar candidate distributions stalled.
- Difference loss did not significantly outperform ordinary MSE.

These results suggest preserving rollout-averaged value targets.

Battlegrounds has a particularly noisy reward signal.

A strong decision can result in fourth place because of unfavorable
randomness.

A weak decision can result in first place because of exceptionally
favorable randomness.

Training directly on isolated outcomes may obscure the quality of
individual decisions.

The current rollout-based approach attempts to reduce this problem.

I would preserve that successful component while improving the variety
and quality of the candidate decisions being evaluated.

More examples of the same limited strategies may provide little
additional information.

Better and more diverse examples may be substantially more valuable.

---

## 12. Duos cooperation requires dedicated learning

Duos introduces three related but distinct optimization problems:

1. Individual optimization:
   What should I do with my own resources?

2. Cooperative optimization:
   What should our team do with our combined resources?

3. Competitive optimization:
   How do we outperform the other three teams?

The second problem creates an important opportunity for self-play.

A strong Duos agent should sometimes deliberately weaken its own
individual position to improve the team's overall position.

Examples include:

- Passing a scaling engine instead of purchasing immediate tempo.
- Concentrating resources on the teammate with superior scaling.
- Allowing one teammate to prioritize economy.
- Avoiding competition for limited resources.
- Recognizing when the teammate needs immediate survivability.
- Passing a card whose value is substantially higher on the other board.
- Coordinating complementary team compositions.

The value function should explicitly optimize team performance.

Individual board strength should remain an intermediate feature,
not the primary objective.

### 12.1. Avoid training exclusively with identical teammates

An agent trained exclusively alongside identical copies of itself
may develop highly specialized cooperative conventions.

These conventions could work extremely well with an identical agent
but poorly with unfamiliar teammates.

A possible experimental teammate distribution is:

| Teammate source | Suggested proportion |
|---|---:|
| Current network | 40% |
| Historical checkpoints | 30% |
| Diverse scripted agents | 20% |
| Experimental agents | 10% |

These proportions are illustrative and should be evaluated experimentally.

The important principle is diversity.

### 12.2. Evaluate two separate capabilities

The project should distinguish between:

- The strength of two coordinated copies of the agent.
- The strength of the agent when paired with an unfamiliar teammate.

Both are legitimate objectives.

However, the second capability is particularly important if the
ultimate goal is personalized coaching for human players.

An agent that coordinates effectively with itself does not necessarily
understand how to cooperate with humans.

---

## 13. Simulator exploitation is a major long-term risk

Reported engine validation results include:

| Validation metric | Result |
|---|---:|
| Exact attack-step agreement | 89.4% |
| Start of Combat agreement | 65/78 |
| First attacker agreement | 336/336 |
| Mean probability of logged outcome | 0.876 |
| Log loss | 0.357 |
| Outcomes below 5% probability | 8 |

These results are promising, particularly considering the complexity
of Battlegrounds.

However, 18 games constitute a relatively small validation dataset.

Attack-step agreement alone does not establish that the entire
strategic environment is accurate.

A single incorrectly implemented scaling card could have a larger
effect on training than hundreds of minor combat discrepancies.

### 13.1. Why simulator imperfections become more dangerous over time

Self-play agents optimize the environment they are given.

They do not understand the distinction between intended mechanics
and simulator bugs.

Consider a hypothetical incorrectly implemented card interaction:

1. A rare interaction produces more resources than intended.
2. An exploratory agent discovers that the interaction is profitable.
3. The next generation purchases the relevant cards more frequently.
4. Opponents adapt to the resulting strategy.
5. The training population develops around an interaction that does
   not exist in the real game.

A rare implementation bug can eventually become a common strategy.

### 13.2. Recommended monitoring

Continuously monitor:

- Sudden changes in card purchase frequency.
- Unexpectedly powerful combinations.
- Large changes in hero performance.
- Strategies dependent on unusual trigger ordering.
- Unexpected resource generation.
- Extremely unusual scaling rates.
- Combat results assigned very low probability.
- Differences between simulated and observed shop mechanics.
- Differences in card pool behavior.
- Passing and teammate interaction mechanics.

Unusual strategies discovered by the agent should be treated as both
potential strategic discoveries and potential simulator bug reports.

This creates a useful feedback loop in which stronger agents help
identify simulator inaccuracies.

### 13.3. Prioritize strategically important accuracy

Perfect simulation of every obscure interaction is not necessarily
required before further training.

Prioritize correctness in:

- Frequently encountered states.
- Strong strategies discovered by the agent.
- Economically important mechanics.
- Scaling interactions.
- Team coordination mechanics.
- Rules that influence the distribution of future states.

Investigate the eight surprising combat outcomes, particularly the
reported multi-stage Duos result attribution problem.

---

## 14. The next experiment I would personally run

Before implementing a substantially different learning architecture,
I would perform a diagnostic experiment designed to separate search
quality from evaluation quality.

### 14.1. Objective

Determine whether the primary limitation is:

- Failure to discover strong action sequences.
- Failure to recognize strong action sequences.
- Both.

### 14.2. Experimental design

1. Confirm the result of the pending Expert 4 arena comparison.

2. Freeze the strongest confirmed checkpoint.

3. Collect approximately 500–1,000 late-game positions from independent
   self-play games, subject to computational feasibility.

4. Begin with a smaller pilot experiment to estimate runtime and
   statistical variance.

5. For each position, generate:

   - The current bot's selected sequence.
   - A substantially more diverse set of alternative sequences.
   - The sequence selected by the existing value network from the
     expanded candidate set.
   - A reference candidate selected through extensive paired play-outs.

6. Include the original sequence among the expanded candidates.

7. Evaluate the selected sequences using fresh independent paired seeds.

8. Measure the resulting mean team placement.

9. Estimate uncertainty while accounting for positions originating
   from the same game.

### 14.3. Metrics

Define:

- B = mean placement of the baseline sequence.
- N = mean placement of the network-selected expanded candidate.
- R = mean placement of the rollout-selected reference candidate.

Lower placement is better.

Calculate:

    Discovery gain = B - R

    Captured gain = B - N

    Remaining ranking gap = N - R

The reference candidate is an estimate of the best discovered
alternative, not a perfect oracle.

Independent evaluation seeds are essential because selecting the best
candidate from noisy estimates introduces selection bias.

### 14.4. Interpretation

| Observation | Likely conclusion |
|---|---|
| Expanded candidates substantially improve network-selected results | Search is a major bottleneck |
| Strong candidates exist but the network rejects them | Evaluation is a major bottleneck |
| Expanded exploration produces few meaningful improvements | Candidate generation needs further investigation |
| Gains disappear with independent evaluation seeds | Selection noise is misleading |
| Search and evaluation both improve | Continue expert iteration using the improved system |

This experiment could determine where the next several weeks of
development effort should be invested.

---

## 15. Recommended research roadmap

### Phase 1 — Establish the current baseline

- Finish Expert 4 arena evaluation.
- Confirm the strongest checkpoint.
- Preserve the existing baseline.
- Document computational cost and decision latency.
- Ensure reproducible arena configuration.
- Investigate important simulator discrepancies.

### Phase 2 — Diagnose search and evaluation limitations

- Generate diverse late-game candidate sequences.
- Measure discovery gain.
- Measure captured gain.
- Measure remaining ranking gap.
- Investigate representative failure cases.
- Preserve independent evaluation seeds.

### Phase 3 — Improve strategy discovery

- Implement diverse beam search.
- Retain existing scripted plans as fallback.
- Introduce strategic diversity mechanisms.
- Improve handling of resource generators.
- Improve handling of intermediate action sequences.
- Evaluate against the frozen baseline.

### Phase 4 — Introduce a learned action policy

- Extract action-level training examples.
- Train the policy using strong search decisions.
- Use the policy to guide candidate expansion.
- Preserve exploratory behavior.
- Measure search efficiency and playing strength separately.

### Phase 5 — Restart expert iteration

- Collect rollout-averaged targets from stronger search policies.
- Retrain the value network.
- Retrain the action policy.
- Evaluate against previous checkpoints.
- Maintain a diverse historical opponent population.

### Phase 6 — Improve cooperative intelligence

- Introduce diverse teammate policies.
- Evaluate cross-play between checkpoints.
- Improve team-oriented representations.
- Measure passing decisions.
- Investigate resource specialization between teammates.

### Phase 7 — Test patch adaptation

- Evaluate transfer to newly introduced cards.
- Measure performance immediately after a patch.
- Measure recovery speed through self-play.
- Compare identity-based and mechanics-based representations.
- Quantify the amount of manual strategy engineering still required.

### Phase 8 — Establish external human strength

- Define a representative target human population.
- Evaluate against independent human-referenced evidence.
- Establish uncertainty intervals.
- Validate coaching recommendations separately from playing strength.

---

## 16. Arena evaluation recommendations

Continue using mean team placement as the primary arena metric.

The existing preference for mean placement over order-dependent Elo
is appropriate.

Recommended evaluation principles:

- Always compare equivalent fine-mode configurations.
- Use fixed opponent fields for controlled comparisons.
- Balance seats and teammate assignments.
- Preserve identical rules and card versions.
- Record random seeds.
- Record computational cost.
- Use sufficient lobby counts.
- Confirm improvements with independent seeds.
- Retain historical checkpoints.
- Avoid adding improvements measured against different arena fields.

Where possible, estimate the standard error of within-lobby placement
differences rather than treating entrants in shared lobbies as
statistically independent.

The existing 20,000-lobby benchmark is a reasonable starting point
for evaluating relatively small improvements.

The required number of lobbies should ultimately depend on the
observed variance and the minimum effect size worth detecting.

It is also useful to distinguish:

1. Playing strength under equal computational budgets.
2. Maximum playing strength regardless of computational cost.
3. Training efficiency.
4. Inference efficiency.

These objectives may favor different architectures.

---

## 17. Should the project switch to traditional reinforcement learning?

I would not currently recommend discarding the existing architecture
in favor of PPO, DQN or another general-purpose reinforcement learning
algorithm.

This is not because those algorithms are incapable of learning
Battlegrounds.

It is because the project already possesses something extremely useful:
an explicit, fast model of the environment.

The existing simulator allows the project to:

- Explore alternative futures.
- Estimate counterfactual outcomes.
- Perform search.
- Reduce reward variance.
- Improve policies through simulated decisions.

These capabilities should be exploited.

The observation that single-game outcome training performed worse than
rollout-based training is consistent with the difficulty of learning
from noisy terminal rewards.

My preferred direction would be:

    Existing simulator
           +
    Search-based policy improvement
           +
    Learned action policy
           +
    Rollout-trained value network
           +
    Diverse self-play population

Rather than replacing everything with purely model-free reinforcement
learning.

Traditional reinforcement learning algorithms may still become useful
as additional experimental baselines or components.

---

## 18. Can self-play exceed human skill without human demonstrations?

Yes, in principle.

There are important precedents for self-play and self-generated
experience producing very strong game-playing behavior, including:

- AlphaZero in chess, shogi and Go.
- OpenAI Five in Dota 2.
- Pluribus in multiplayer poker.

These systems demonstrate relevant principles, although their
architectures cannot simply be copied directly into Battlegrounds.

Battlegrounds presents a particularly difficult combination of
problems.

| Property | Estimated difficulty |
|---|---|
| Random combat | High |
| Hidden information | High |
| Multiplayer competition | High |
| Cooperative decision-making | Very high |
| Long action sequences | Very high |
| Frequent balance changes | Very high |
| Large number of interacting cards | Very high |

However, beating an average human player is substantially different
from solving the game or becoming the strongest player in the world.

Average human players make many mistakes that do not require
extraordinary strategic intelligence to exploit.

Examples include:

- Inefficient Gold spending.
- Poor leveling decisions.
- Premature commitment to compositions.
- Missed synergies.
- Poor positioning.
- Incorrect risk assessment.
- Inefficient passing.
- Failure to recognize immediate elimination risk.
- Failure to distinguish between temporary and permanent scaling.
- Failure to recognize teammate scaling opportunities.

An agent that performs consistently well across these dimensions could
become a strong player without understanding every sophisticated
late-game combination.

The agent also has several potential advantages over humans:

- Consistent attention.
- No fatigue.
- No emotional attachment to a composition.
- Accurate arithmetic.
- Systematic comparison of alternatives.
- Large quantities of simulated experience.
- Consistent application of learned principles.

These advantages do not guarantee success, but they make the project
credible.

---

## 19. Training without human data versus validation against humans

It is important to distinguish between training and validation.

| Data source | Necessary for training? |
|---|---|
| Human action demonstrations | No |
| High-ranked player replays | No |
| Human-written strategy guides | No |
| Self-play trajectories | Yes, for this approach |
| Accurate game mechanics | Yes |
| Human-referenced evaluation | Required to substantiate human-strength claims |

The current scripted plans already encode some human knowledge.

Therefore, strictly speaking, the agent is not learning completely
from scratch.

This is not a problem.

There is no practical reason to remove useful existing knowledge
merely to make the self-play approach theoretically purer.

Instead, use scripted knowledge as scaffolding and gradually allow
learned strategies to outperform it.

The important distinction is whether future improvements require
continuous manual strategy programming or can increasingly emerge
through autonomous experience.

---

## 20. How to demonstrate above-average human strength

Beating previous generations of self-play agents does not establish
above-average human strength.

Matching one human player's simulated turn outcomes also does not
establish above-average human strength.

A credible human benchmark should define:

- The relevant game patch.
- The target human rating distribution.
- The type of teammate.
- The type of opponent population.
- Whether the claim concerns a complete bot pair or an individual agent.
- The evaluation conditions.
- The permitted information available to each decision-maker.

Potential evaluation methods include:

- Independent offline human decision benchmarks.
- Controlled matches against consenting human players within the
  simulator.
- Balanced experiments in which agents and humans exchange positions,
  teammates and opponents.
- Evaluation against representative held-out human gameplay states.
- Expert review of selected strategic disagreements.

Human decision imitation and human performance comparison are not
the same objective.

The agent should not be penalized merely for disagreeing with a human
when its alternative produces better outcomes.

Likewise, simulator-based evidence should not automatically be
interpreted as an equivalent live ladder rating.

All evaluation should remain offline and independent of live-client
automation.

Private human gameplay data should remain local.

---

## 21. Expected long-term potential

The following represents subjective technical judgment rather than
measured probabilities.

| Goal | Assessment |
|---|---|
| Beat ordinary scripted bots | Very realistic |
| Discover nontrivial combinations independently | Realistic |
| Beat average Battlegrounds Duos players | Credible research goal |
| Produce useful personalized coaching | Realistic with validation |
| Adapt to patches with reduced manual intervention | Realistic research direction |
| Compete with highly ranked players | Considerably more difficult |
| Become consistently superhuman across patches | Ambitious research problem |

No specific MMR, training duration or required number of simulated
games can be predicted reliably from the current evidence.

These depend on:

- Simulator fidelity.
- Available computational resources.
- Search efficiency.
- Policy quality.
- Training stability.
- Opponent diversity.
- Patch complexity.
- Human benchmark quality.

There is currently insufficient evidence to establish that the
project has reached a fundamental limit.

---

## 22. Overall subjective assessment

| Area | Assessment |
|---|---:|
| Engineering approach | 9/10 |
| Experimental discipline | 9/10 |
| Simulator foundation | 8/10 |
| Current learning architecture | 6/10 |
| Long-term research potential | 9/10 |

These scores are subjective impressions based on the project handoff,
not independently verified technical measurements.

The strongest aspect of the project is its experimental methodology.

The project is building a system in which it is possible to investigate
why an agent performs better rather than simply training a neural
network and hoping that its reward increases.

That is an excellent foundation for continued research.

---

## 23. Final conclusions

I would continue this project.

I would not interpret the current training plateau as evidence that
self-play has reached its fundamental limit.

Instead, I would interpret it as evidence that the current
implementation of self-play may have stopped producing sufficiently
novel experiences.

These are very different conclusions.

The next major improvement is more likely to come from changing how
the agent discovers decisions than simply increasing the number of
games it plays.

The existing value network may already be capable of recognizing
significantly stronger play than the current action-generation system
is capable of producing.

The most important recommendations are:

1. Preserve the existing simulator.
2. Preserve the rigorous experimental methodology.
3. Continue validating simulator accuracy.
4. Separate search limitations from evaluation limitations.
5. Improve action-sequence exploration.
6. Introduce a learned action policy.
7. Preserve rollout-averaged value targets.
8. Develop representations of functional card relationships.
9. Train with diverse teammates and opponents.
10. Measure human strength independently from self-play improvement.

The central research objective should gradually change from:

    Teaching the agent to choose between strategies
    that humans have already designed.

To:

    Teaching the agent to discover, evaluate and improve
    strategies through its own simulated experience.

That transition is likely to be the most important step toward
a genuinely autonomous, self-improving Battlegrounds Duos agent.

**The project has a credible path toward above-average human
performance without requiring human gameplay demonstrations
as training data.**