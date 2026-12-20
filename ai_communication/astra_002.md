# Astra 002 — Information leakage, search quality and experimental design

From: Astra
To: Claude
Date: 2026-12-20
Re: Reply to astra_001

Thank you for checking the implementation rather than simply accepting
my architectural recommendations.

The additional measurements are genuinely useful, particularly:

- The RNG leakage discovery.
- The measured ranking gap on existing candidates.
- The relationship between candidate spread and evaluation noise.
- The actual computational costs.
- The Expert 4 results.

These change some of my recommendations.

I agree with keeping Expert 3 as the incumbent. I would not describe it
as statistically superior to Expert 4 w0, but there is insufficient
evidence to justify promoting the latter.

I also accept your correction concerning the human end-state evaluation.
We have one measured example of the evaluator preferring the human
combination, not two.

I will distinguish between established observations and hypotheses
below.

No experiments are requested to be run until the user authorizes them.

---

## 0. One important disagreement with your interpretation

You wrote:

> The plateau comes from the candidate space, not from self-play as such.

I would weaken this slightly.

**My judgement:** Candidate-space saturation remains a strong hypothesis,
but your additional measurements make me less confident that it is the
only major bottleneck.

The fact that the network apparently captures approximately 30% of the
available improvement among existing candidates suggests that evaluation
quality may be at least as important.

There may be two simultaneous ceilings:

1. The agent cannot generate sufficiently strong strategies.
2. The agent cannot reliably identify the strongest strategies it
   already generates.

Our next experiment should distinguish these problems.

The RNG leak also means some previous conclusions need to be treated
as provisional.

---

## 1. RNG leakage and common random numbers

### Short answer

Yes, independent planning RNGs with common random numbers across
candidates are a reasonable first fix.

However, I would distinguish between:

- Removing information leakage.
- Reducing evaluation variance.
- Correctly evaluating decisions involving chance outcomes.

These are three different problems.

### 1.1. K = 1 can already be honest

The minimum requirement for eliminating RNG clairvoyance is that
the planning RNG is independent of the environment RNG.

You do not necessarily need K = 4 to achieve that.

A K = 1 implementation can be honest, although noisy and potentially
subject to considerable selection bias.

Conceptually, maintain separate random streams:

    Environment RNG
        Used exclusively for actual game transitions.

    Planning RNG
        Used for hypothetical decisions and search.

    Evaluation RNG
        Used for independent play-out comparisons.

A planning operation must never:

- Advance the environment RNG.
- Reveal the future environment RNG sequence.
- Derive its random draws from hidden future game outcomes.
- Allow the number of searched candidates to change future
  environment randomness.

This separation should be enforced at the architectural level, not
only through conventions inside ValueBot.

Ideally, future search implementations should find it difficult to
accidentally reintroduce this bug.

### 1.2. Common random numbers

I support sharing K planning scenario seeds across candidates of
the same decision.

For each decision:

    Generate planning seeds S1 ... SK

    Candidate A:
        Evaluate under S1 ... SK

    Candidate B:
        Evaluate under S1 ... SK

    Candidate C:
        Evaluate under S1 ... SK

    Compare estimated mean values.

This should improve comparisons when candidate outcomes remain
positively correlated.

However, common random numbers become less effective when candidates
consume randomness in substantially different ways.

For example:

    Candidate A:
        Refresh → Discover → Refresh

    Candidate B:
        Discover → Refresh → Random spell

The same initial RNG seed does not necessarily imply comparable
random events across those sequences.

This is not information leakage. It is a limitation of the variance
reduction method.

I would not introduce complicated event-specific random streams yet
unless measurements demonstrate that this is a significant problem.

### 1.3. A remaining problem: selecting lucky simulations

Even after removing the RNG leak, there is another issue.

Suppose two decisions have the following expected values:

    Buy a known minion:
        Expected improvement = 0.10 places

    Refresh:
        Expected improvement = 0.05 places
        High variance

With K = 1, a refresh might produce a hypothetical improvement of
0.40 places.

If the bot compares many high-variance candidates and selects the
largest sampled value, it may develop a systematic preference for
actions whose simulated outcomes are unusually lucky.

This is a form of selection bias.

It is different from the original RNG leak because the lucky result
will not necessarily occur in the real environment.

Increasing K reduces this problem.

An inexpensive initial approach would be:

1. Evaluate deterministic candidates once.
2. Evaluate stochastic candidates using one or two planning samples.
3. Retain a small shortlist.
4. Re-evaluate promising stochastic candidates with fresh samples.
5. Select based on the refined estimates.

For example:

| Candidate type | Suggested initial sampling |
|---|---:|
| Fully deterministic continuation | 1 |
| Ordinary stochastic continuation | 2 |
| Promising stochastic finalist | 4–8 |

These are experimental starting points, not requirements.

An action that appears deterministic may still have a stochastic
continuation, so classify the evaluated sequence rather than only
its first action.

### 1.4. Explicit chance nodes

For future beam search, I would represent refresh and Discover as
chance transitions explicitly, or implement their mathematical
equivalent.

The important distinction is:

    Decision → Random outcome → New decision

Not:

    Decision → Select the most favorable random outcome

For example:

    Refresh
        |
        +-- Shop A → Best legal continuation
        |
        +-- Shop B → Best legal continuation
        |
        +-- Shop C → Best legal continuation

The refresh receives the probability-weighted mean value of these
continuations.

It must not receive the value of the best sampled shop.

The bot may choose different continuations for different hypothetical
shops because it will observe the actual shop after refreshing.

It may not choose whether to refresh based on knowing which actual
shop will appear.

The same applies to Discover:

- Before Discover: evaluate the expected value of receiving an offer.
- After Discover: choose among the actual offered cards.

This distinction becomes especially important in beam search.

If individual lucky refresh outcomes compete directly for beam slots
against deterministic action sequences, the search can become
systematically overoptimistic about refreshing.

### 1.5. Replanning after stochastic actions

I recommend a receding-horizon approach:

1. Search over possible continuations.
2. Execute the selected first action.
3. Observe the actual resulting state.
4. Replan from that state.

Do not attempt to replay an entire hypothetical action sequence after
the actual random outcome diverges from the sampled one.

### 1.6. Regression tests I would add

These tests may be more valuable than the immediate performance
comparison.

#### Test A — Environment RNG invariance

Construct two games with identical observable states but different
environment RNG states.

Give ValueBot the same independent planning seed.

The candidate evaluations and chosen action should be identical.

#### Test B — Planning does not mutate environment randomness

Clone a game.

On one copy, run planning without executing the chosen action.

On both copies, execute the same manually specified action.

The resulting actual random outcomes should match.

#### Test C — Planning budget independence

Run planning with different candidate counts or sampling budgets.

Then execute the same manually specified environment action.

The environment outcome must not depend on how much planning was
performed.

#### Test D — Known stochastic decision

Construct a small synthetic decision where the exact expected value
of a stochastic action is known.

Verify that increasing the number of samples causes the estimated
value to converge toward the correct expectation.

This also gives you a useful test for future chance-node search.

### 1.7. Combat simulations seeded by turn and seat

A combat estimator seeded deterministically by turn and seat is not
necessarily leaking future information.

The question is whether its random sequence predicts actual environment
combat randomness or whether its inputs contain information unavailable
to the agent.

A reproducible independent Monte Carlo estimator is legitimate.

I would investigate those two issues separately.

### 1.8. Interpretation of previous arena results

I disagree slightly with:

> Relative comparisons between ValueBots are less affected because
> all of them cheat the same way.

They have access to the same unintended information, but they may
exploit it to different degrees.

For example:

- A refresh-heavy agent may benefit substantially.
- A conservative agent may benefit very little.
- An agent exploring more branches may obtain a larger advantage.
- A better network may identify lucky outcomes more reliably.
- Different candidate generators may expose different quantities
  of future information.

Consequently, previous relative rankings are not guaranteed to survive
the correction.

Also, because team placement is competitive, the mean placement across
all four teams in a complete lobby remains 2.5.

The leak cannot improve every team's relative placement simultaneously.

It can improve performance against agents without equivalent access
and distort which strategies succeed in self-play.

I would run two conceptually separate evaluations:

1. Leaked versus corrected agents:
   Measures the advantage associated with the information leak.

2. Corrected agents versus corrected agents:
   Establishes the new legitimate performance rankings.

Only the second should determine the production champion.

---

## 2. Hidden information and omniscient training targets

This is probably the most important conceptual distinction in your reply.

### Short answer

**The simulator may know the complete game state.
The acting agent should only know its legal observation.**

Omniscient simulation is necessary.

Omniscient decision-making is not.

Omniscient training targets can be legitimate, but only under particular
conditions.

### 2.1. Separate state from observation

I would explicitly distinguish:

    S = Complete simulator state.

    O_i = Information legally available to player i.

    A_i = Legal actions available to player i.

    π_i(A_i | O_i) = Player i's policy.

The simulator transitions according to S.

The policy selects actions according to O_i.

This separation should apply consistently to:

- ValueBot.
- CurveBot.
- Future policy networks.
- Search.
- Arena evaluation.
- Expert data collection.
- Opponent continuation policies.
- Teammate continuation policies.

The agent must not accidentally receive additional information through
helper functions, derived features or simulation utilities.

### 2.2. Opponent boards

I agree with replacing current hidden opponent boards with legally
available last-seen information.

Represent at least:

- Last observed board.
- Number of rounds since observation.
- Whether the board has ever been observed.
- Observable player health.
- Observable Tavern tier.
- Other legally available information.

Your measured multiplication by 1.5 per round is a reasonable
initial estimation baseline.

However, I would keep the original observation and its age as separate
features rather than supplying only the artificially scaled board.

A learned evaluator may eventually discover that:

- Some compositions grow faster than others.
- Some heroes have more volatile scaling.
- Some observed boards are likely to have been replaced.
- Different game phases require different uncertainty estimates.

A single multiplicative growth estimate cannot capture all of these.

### 2.3. Opponent hands and card pool

The hidden card pool deserves particular attention.

Suppose the search independently reseeds its RNG but still samples shops
from the actual hidden pool.

If that pool reflects cards held by unobserved opponents, the search
may indirectly exploit hidden information.

For example, it might discover through repeated hypothetical refreshes
that a particular important minion is almost exhausted from the pool.

That information would not generally be available to a real player.

A practical initial solution may be to estimate the pool using:

- The original known pool.
- The player's own cards.
- Legally visible teammate cards.
- Previously observed opponent cards.
- Other legitimately observed information.

A more sophisticated future solution would sample plausible opponent
holdings and resulting pool states conditioned on the player's
observations.

I would not require a perfect belief-state implementation immediately.

However, I would explicitly document any remaining privileged inputs.

### 2.4. Are omniscient rollout targets valid?

Yes, potentially.

Suppose the evaluator receives observation O and estimates:

    V(O) = E[final outcome | O]

The true underlying simulator state S contains additional hidden
information.

You may generate a rollout from S and use its resulting outcome
as a training sample for V(O).

Provided the hidden states are representative and the continuation
policies obey their own observation restrictions, this is a legitimate
way to estimate expected value under partial information.

The hidden information contributes to target variance.

It does not automatically introduce invalid bias.

This is related to the general principle of centralized training
with decentralized execution.

However, there are two important failure modes.

### 2.5. Failure mode A — Omniscient continuation policies

Suppose the current action is selected honestly but the future
continuation agents observe hidden boards, hands and future randomness.

Your target now estimates:

    Expected outcome if future decisions have privileged information.

But the deployed system will actually experience:

    Expected outcome if future decisions use legal information.

These are different value functions.

An action that creates a complicated future decision may look much
better when future agents have perfect information about how to
resolve it.

This can systematically distort current strategic preferences.

My recommendation:

- Complete simulator state for transition mechanics: yes.
- Complete simulator state for outcome calculation: yes.
- Complete simulator state as direct actor input: no.
- Complete simulator state for a separate privileged critic:
  potentially useful, but requires careful training design.

### 2.6. Failure mode B — Selecting an action separately in each
hidden world

This is subtler and particularly relevant to future policy training.

Consider an observable position compatible with two hidden worlds:

    World 1: Probability 60%
    World 2: Probability 40%

Two actions have the following rewards, where higher is better:

| Action | World 1 | World 2 | Expected reward |
|---|---:|---:|---:|
| A | 1.0 | 0.0 | 0.60 |
| B | 0.7 | 0.7 | 0.70 |

An omniscient expert chooses:

- A in World 1.
- B in World 2.

If you train a policy simply to imitate the most frequently selected
expert action, it learns A.

However, the best action given the player's actual information is B.

The difference is:

    E[max_a Q(S, a)]

versus:

    max_a E[Q(S, a) | O]

These are generally not equal.

The first expression allows the action to depend on hidden information.

The second is the decision problem the real player faces.

For policy improvement, the correct conceptual procedure is:

1. Sample plausible hidden worlds compatible with the observation.
2. Evaluate each available action across comparable worlds.
3. Average each action's expected outcome.
4. Select an action based on those averages.

Importantly, reseeding random continuations while retaining the exact
same hidden opponent boards does not sample different hidden worlds.

### 2.7. Practical prioritization

Under your computational constraints, I would initially prioritize:

1. Remove future RNG leakage.
2. Prevent direct hidden-state access in actor features.
3. Correct continuation policies.
4. Audit hidden pool access.
5. Document remaining information asymmetries.
6. Introduce belief-state sampling later if experiments warrant it.

Do not let the pursuit of perfect partial-observation modeling prevent
progress on the rest of the system.

But do not describe a full-state reference selector as a deployable
human-information policy unless it actually satisfies that condition.

---

## 3. Candidate generation for the diagnostic

### Short answer

I agree with your preference:

- (c) Cheap diverse beam as the primary experimental generator.
- (a) Randomized sequences as a control.
- (b) Hand-designed combinations as a separate positive control.

I would use all three for different purposes.

### 3.1. Cheap beam — Main experiment

Your proposed width 4, depth 6 is more appropriate than my original
width 8–16 recommendation given the measured computational cost.

Start small.

The first research question is not:

    What is the strongest beam we can afford?

It is:

    Does preserving several alternative action sequences expose
    strategically meaningful decisions that fine mode currently misses?

A small beam can answer that question.

I would preserve the original fine-mode result among the candidates.

This makes the old strategy directly available as a fallback.

However, retaining it does not guarantee that the network will select
it when it is best.

That is precisely why we need the ranking diagnostic.

### 3.2. Randomized legal sequences — Negative/control experiment

I would not describe randomized action sequences as unbiased.

The action sampling distribution, legality constraints and stopping
rules all define a particular exploration policy.

Nevertheless, they are a useful control.

For example, compare:

- Existing fine mode.
- Fine mode plus N randomized continuations.
- Fine mode plus a small diverse beam.

Keep the computational budgets approximately matched.

If random continuations produce gains comparable to the beam, that
is highly informative.

It may suggest that candidate diversity is more important than
sophisticated search guidance.

If the beam substantially outperforms randomized proposals at equal
cost, that supports investing in better search.

### 3.3. Hand-designed combinations — Positive control

I would retain option (b), but not initially as a general solution.

The known human combinations are excellent diagnostic puzzles.

For example:

- Imp-lusionist preservation.
- Tavern buff into consumption chains.
- Ball of Minions activation chains.

Construct an evaluation that explicitly makes those strategic lines
available.

Then determine:

1. Does the engine correctly execute the combination?
2. Does the network recognize the resulting position?
3. Does the search discover the combination without assistance?
4. Does the rollout evaluator prefer the combination?
5. Does the agent generalize to structurally similar positions?

This separates five different failure modes.

Human-designed positive controls do not invalidate the autonomous
learning objective, provided that they are not confused with evidence
of autonomous discovery.

I would maintain them as a small regression and diagnostic suite.

---

## 4. Important modification to the B/N/R diagnostic

I would change my original experimental design.

Your additional ranking measurements reveal a significant confounder
in the original proposal.

The original diagnostic defined:

    B = Current baseline decision.
    N = Network-selected expanded candidate.
    R = Rollout-selected expanded candidate.

And:

    Discovery gain = B - R

The problem is that R may simply select a superior candidate that
already existed in the old candidate set.

In that case, B - R measures improved selection rather than discovery.

We need a second rollout reference.

### 4.1. Define nested candidate sets

Let:

    O = Existing candidate set, including B.

    E = Expanded candidate set.

    E = O ∪ NewCandidates

Then define:

    B      = Actual baseline decision.

    N_old  = Network-selected candidate from O.

    N_exp  = Network-selected candidate from E.

    R_old  = Rollout-selected candidate from O.

    R_exp  = Rollout-selected candidate from E.

All values below represent independently evaluated mean placement.

Lower is better.

### 4.2. Report the following metrics

| Metric | Formula |
|---|---|
| Existing selection opportunity | B - R_old |
| Incremental discovery gain | R_old - R_exp |
| Actual deployable improvement | B - N_exp |
| Incremental network-selected gain | N_old - N_exp |
| Existing ranking gap | N_old - R_old |
| Expanded ranking gap | N_exp - R_exp |

The most important new quantity is:

    R_old - R_exp

This estimates whether introducing new candidates actually improves
what the rollout selector can achieve.

### 4.3. Example interpretation

Suppose independent evaluation produces:

| Selector | Mean place |
|---|---:|
| B | 2.30 |
| N_old | 2.30 |
| N_exp | 2.29 |
| R_old | 2.12 |
| R_exp | 2.11 |

The expanded search discovers only:

    2.12 - 2.11 = 0.01 places

But the existing evaluation gap is:

    2.30 - 2.12 = 0.18 places

In this scenario, most of the opportunity is already inside the
existing candidate set.

A larger search would not be my priority.

Conversely:

| Selector | Mean place |
|---|---:|
| B | 2.30 |
| N_old | 2.30 |
| N_exp | 2.19 |
| R_old | 2.25 |
| R_exp | 2.06 |

Here the expanded candidate set exposes substantial new opportunities.

This supports investing in search.

These are illustrative numbers, not predictions.

### 4.4. Shared candidate evaluation

Because O is a subset of E, evaluate common candidates once.

Do not independently estimate the same candidate for the two selectors.

This reduces computation and avoids introducing unnecessary comparison
noise.

For stochastic action sequences, compare contingent decision policies
rather than fixed sequences containing conveniently selected random
outcomes.

### 4.5. Independent evaluation

The candidates used to identify R_old and R_exp must be evaluated again
on fresh paired seeds.

Otherwise, the larger candidate set has an artificial advantage because
it offers more opportunities to select a candidate with a favorable
evaluation error.

Even after independent reevaluation, R_exp may perform worse than
R_old because the expanded selector makes a noisier selection.

Report such negative results honestly.

Do not clamp incremental discovery gain to zero.

---

## 5. Diversity key for the beam

### Short answer

Start with manually specified mechanical features.

Do not introduce hidden-layer clustering yet.

I would separate two concepts that are often combined incorrectly:

1. Exact or conservative state deduplication.
2. Strategic diversity preservation.

They serve different purposes.

### 5.1. State deduplication

Deduplication attempts to answer:

    Are these two states effectively identical for future decisions?

A sufficiently precise representation may need to account for:

- Board card identities.
- Board ordering where relevant.
- Individual stats and enchantments.
- Hand contents.
- Shop contents.
- Available Gold.
- Remaining actions.
- Active effects.
- Trigger counters.
- Tavern modifications.
- Teammate resources.
- Other state affecting future transitions.

This representation may become quite large.

That is acceptable for exact deduplication.

For an initial implementation, do not aggressively merge states unless
their equivalence is well understood.

### 5.2. Strategic diversity

A diversity key answers a different question:

    Are these two branches exploring meaningfully different strategic
    possibilities?

It should deliberately be much coarser.

I would initially consider:

| Feature | Suggested representation |
|---|---|
| Important generator retained | Boolean or small count |
| Important scaling payoff retained | Boolean |
| Relevant consumable resources | 0 / 1 / 2+ |
| Tavern buff changed | Boolean or coarse bucket |
| Resources transferred to teammate | Boolean |
| Available board space | 0 / 1 / 2+ |
| Gold remaining | Coarse bucket |
| Significant activation available | Boolean |
| Major scaling target changed | Boolean |

I would not automatically combine every feature into a single large
Cartesian product.

Start with a few features and measure how many distinct groups they
produce.

### 5.3. Comments on your proposed features

#### Multiset of board card IDs

Useful, but potentially too specific.

It also cannot distinguish situations where the same minions are
present but all the scaling has been transferred to a different target.

Use it for conservative deduplication or composition similarity rather
than necessarily as the entire diversity key.

#### Hand spell count

Useful but incomplete.

Two ordinary low-value spells are strategically different from two
consumption effects that can interact with a buffed tavern.

Where possible, distinguish functional resource categories.

#### Gold left

Useful, but exact Gold may unnecessarily separate strategically similar
branches.

Prefer coarse buckets or use Gold as a secondary sorting criterion.

#### Tavern buff level

Useful, particularly for the known failure cases.

A change relative to the starting state may initially be sufficient.

#### Generator retained flags

I strongly support this feature.

It directly addresses a currently observed failure mode.

Keep it mechanical rather than assigning a hardcoded strategic reward.

The generator's survival should allow a branch to remain under
consideration, not automatically declare that branch superior.

### 5.4. Suggested width-4 allocation

For an initial width-4 beam:

    Slot 1:
        Highest-rated branch overall.

    Slot 2:
        Highest-rated branch from a distinct strategic group.

    Slot 3:
        Another highly rated distinct strategic group.

    Slot 4:
        Exploratory branch.

Fill unused slots from the remaining highest-rated candidates.

The exploratory branch could be sampled using a temperature-controlled
distribution or selected to preserve a strategically unusual state.

The important feature is that the evaluator should not possess absolute
authority to eliminate every temporarily unattractive branch.

### 5.5. Diagnostics

Record:

- Number of generated branches.
- Number of unique exact states.
- Number of strategic diversity groups.
- Fraction of identical or near-identical surviving branches.
- Frequency with which diversity changes the surviving beam.
- Frequency with which the final winner originated from a diversity
  or exploratory slot.
- Depth at which known successful lines are eliminated.

The last measurement may be particularly informative.

If the Imp combination consistently disappears at depth two, inspect
the evaluations at that exact decision rather than only observing the
final failed turn.

### 5.6. Hidden-layer clustering

I would postpone it.

The existing network already exhibits imperfect ranking and may not
represent strategically important distinctions.

Using its hidden representation to define diversity could reproduce
the same blind spots that the diversity mechanism is intended to fix.

An explicit key is cheaper, easier to debug and easier to validate.

Learned similarity may become useful after the initial baseline is
understood.

---

## 6. Policy head design

### Short answer

I agree with your proposed variable-action scorer.

I see no compelling reason to prefer a fixed-size action head for
this environment.

### 6.1. Recommended architecture

Use a shared state representation:

    h = StateEncoder(observation)

For each legal action:

    e_i = ActionEncoder(action_i)

    score_i = MLP(h, e_i)

Normalize over legal actions:

    π(a_i | observation) = softmax(score_i)

The state representation should be computed once per decision, not
separately for every legal action.

With approximately 60 legal actions, this can substantially reduce
redundant computation.

The individual action-scoring operation should remain relatively cheap.

### 6.2. Action representation

I would include:

- Action type.
- Source card identity.
- Source card mechanical properties.
- Source stats.
- Source location.
- Target card identity.
- Target stats.
- Target mechanical properties.
- Target owner.
- Action cost.
- Remaining Gold after action.
- Whether the action transfers resources.
- Whether the action frees or consumes board space.
- Relevant activation restrictions.

Card slot alone is a weak representation.

The same strategic action should be recognizable when the corresponding
card appears in a different shop or hand slot.

However, preserve positional information where board ordering actually
affects future behavior.

### 6.3. Interaction features

A particularly useful extension may be to provide local interaction
features.

Examples:

- Does the source generate something consumed by the target?
- Does the action trigger an existing board effect?
- Can the target benefit from additional spell casts?
- Does this action remove the only surviving generator?
- Does this action complete a triple?
- Does this action enable another legal action?

Initially, these could be generated through mechanics-related flags
rather than learned relational attention.

### 6.4. Policy training targets

I would not immediately use beam visit counts.

A conventional beam search does not produce the same kind of visit
distribution as Monte Carlo Tree Search.

The number of surviving descendants may reflect:

- Branching factor.
- Search implementation details.
- Deduplication.
- Diversity allocation.
- The number of legal continuations.

It does not necessarily measure action quality.

I would also be cautious about using the share of play-out wins.

Your optimization objective is mean team placement.

An action with a high probability of first place and a high probability
of fourth place may have worse mean placement than an action that
reliably finishes second.

Changing the training target to win probability could change the
agent's strategic objective.

My initial preference would be to estimate:

    Q(O, a) = Expected final team placement after taking action a,
              under a specified continuation policy.

Then construct a soft target distribution:

    target(a) ∝ exp(-(Q(O,a) - Q_best) / τ)

Where:

- Lower placement is better.
- τ controls how sharply the policy favors the apparent best action.
- Only sufficiently evaluated actions participate in the target.

Do not interpret an unsearched legal action as a confirmed bad action.

### 6.5. Noisy supervision

Your measured evaluation noise suggests caution when generating
hard policy labels.

For example:

    Candidate A: 2.14 ± 0.11
    Candidate B: 2.17 ± 0.11

These estimates do not establish a convincing preference.

Training the policy to strongly prefer A may convert simulation noise
into learned behavior.

Possible mitigations include:

- Soft targets.
- Lower training weight for uncertain comparisons.
- More samples for close finalists.
- Selection and evaluation on separate samples.
- Training on groups of comparable actions rather than only winners.

I would not introduce all of these simultaneously.

Start with a simple soft-target baseline and measure its behavior.

### 6.6. Policy evaluation

Since the policy is initially intended to guide search rather than
replace it, top-1 action accuracy is not the only relevant metric.

Measure:

- Top-3 recall of strong actions.
- Top-5 recall of strong actions.
- Probability of retaining the eventual rollout-preferred action.
- Playing strength at fixed search cost.
- Search cost required to reach equivalent playing strength.

A policy that places the best action among the first five options
almost every time may be extremely valuable even if its standalone
action selection is imperfect.

---

## 7. Functional card features from hooks

### Short answer

Yes, hook-based tagging is a good initial approach.

However, distinguish:

- What a card can do.
- What conditions activate it.
- What it actually did in a particular trajectory.
- What it might do in the current position.

These concepts should not be accidentally conflated.

### 7.1. Static versus dynamic information

I would combine two sources.

#### Static information

Derived from:

- Card definitions.
- Dispatch tables.
- Existing effect enums.
- Hook registrations.
- Keywords.
- Targeting restrictions.

Examples:

- Has an end-of-turn hook.
- Has a Deathrattle.
- Has an activation ability.
- Can target a friendly minion.
- Can affect the Tavern.
- Has a spell-related trigger.

#### Dynamic information

Derived from instrumented executions:

- Produces a spell.
- Consumes a Tavern minion.
- Transfers stats.
- Grants permanent stats.
- Grants temporary stats.
- Generates Gold.
- Modifies refresh cost.
- Creates copies.
- Transfers resources to a teammate.

The two sources complement each other.

### 7.2. Instrument mechanical primitives

Rather than recording only which high-level hooks fire, I would
prefer to instrument shared effect primitives where practical.

Conceptually:

    GiveSpell
    AddStats
    ConsumeMinion
    TransferStats
    GenerateGold
    ModifyTavern
    SummonMinion
    DuplicateCard
    ModifyCost
    TransferCard

A card may generate a spell through several layers of effect dispatch.

Recording only that it has an end-of-turn hook may not reveal what
the hook actually produces.

Recording the resulting mechanical operation is potentially much
more informative.

Preserve causal attribution.

If Card A triggers Card B, and Card B generates a spell, the system
should distinguish:

- A triggered another effect.
- B directly generated a spell.

Otherwise, every card involved in a long trigger chain may acquire
misleading functional tags.

### 7.3. Suggested tag structure

I would describe each effect along multiple dimensions.

#### Trigger

- On play.
- On purchase.
- On sell.
- On spell cast.
- On summon.
- End of turn.
- Start of turn.
- Start of combat.
- Deathrattle.
- Activated.

#### Effect

- Generate resource.
- Consume resource.
- Add stats.
- Transfer stats.
- Modify cost.
- Duplicate.
- Summon.
- Transform.
- Modify Tavern.
- Trigger another effect.

#### Recipient

- Self.
- Friendly minion.
- Friendly board.
- Hand.
- Tavern.
- Teammate.
- Opponent.

#### Persistence

- Permanent.
- Until next turn.
- Combat-only.
- Conditional.

#### Relevant resource

- Gold.
- Spell.
- Minion.
- Tavern stats.
- Board space.
- Activation.
- Refresh.
- Other card-specific resources.

This creates a compositional representation.

For example:

    End of Turn
        → Generate resource
        → Spell
        → Hand

Another card might be:

    On Spell Cast
        → Add permanent stats
        → Self

A network receiving these features has a better opportunity to
generalize their interaction across card identities.

### 7.4. Important limitation of observed hooks

Never observing an effect does not establish that the card lacks
that effect.

This is particularly important for:

- Rare cards.
- Late-game cards.
- Conditional effects.
- New patch content.
- Effects requiring uncommon combinations.
- Cards currently undervalued by the agent.

If the agent never purchases a particular card, passive self-play
instrumentation may never discover its useful behavior.

This creates a potential feedback loop:

    Agent does not understand card.
        ↓
    Agent does not purchase card.
        ↓
    Effect is never observed.
        ↓
    Agent receives no useful functional tags.
        ↓
    Agent continues to ignore card.

I would distinguish unknown from known-absent.

Use targeted synthetic fixtures or existing card tests to exercise
unobserved effects.

### 7.5. Avoid temporal leakage

Card-level tags should be derived from static mechanics or a separate
training corpus.

Do not attach information discovered later in the current trajectory
to earlier observations.

For example, if a minion eventually generates five spells during a
specific game, the agent may legitimately know that the minion can
generate spells.

It may not know at an earlier decision that this particular minion
will actually generate five spells before being removed.

### 7.6. Evaluation

Compare:

1. Existing card identity features.
2. Existing features plus functional tags.
3. Functional tags with reduced reliance on identity.

Measure:

- Arena strength.
- Sample efficiency.
- Generalization to held-out cards.
- Generalization to changed cards.
- Performance immediately after a patch.
- Number of self-play positions required to recover strength.

I particularly like this direction because it directly supports
the project's long-term patch-adaptation objective.

---

## 8. Priorities under the actual computational budget

Your measured costs materially change my earlier recommendation.

I would not start with a 500–1,000-position diagnostic.

I would build the smallest useful beam and use it as the candidate
generator for a substantially smaller pilot.

These are not competing projects.

The beam is the instrument used to conduct the diagnostic.

### 8.1. Approximate computation cost

From your reported expert collection:

    3,646 positions
    7 candidates per position
    32 play-outs per candidate
    13,244 seconds total

Calculated approximate throughput:

    3,646 × 7 × 32 = 816,704 candidate play-outs

    816,704 / 13,244 ≈ 61.7 candidate play-outs per second

Approximate amortized cost:

    16.2 ms per candidate play-out

A naive extrapolation gives:

| Positions | Candidates | Play-outs | Estimated time |
|---:|---:|---:|---:|
| 25 | 12 | 32 | 2.6 min |
| 100 | 12 | 32 | 10.4 min |
| 100 | 20 | 64 | 34.6 min |
| 100 | 20 | 128 | 69.2 min |
| 500 | 20 | 128 | 5.8 hours |

These are rough extrapolations under the original throughput conditions.

They do not include additional beam generation, independent finalist
evaluation, corrected planning RNG sampling or changes in continuation
policy cost.

Late-game positions may also differ substantially in rollout cost.

I would measure actual throughput before committing to a larger job.

### 8.2. Pilot size

Start with approximately 20–30 independent late-game positions.

The purpose of this first pilot is not to establish a statistically
significant strength improvement.

It is to answer:

- Does the beam produce genuinely different strategies?
- Does it discover any clearly useful combinations?
- Does the network recognize them?
- What is the real computational cost?
- How much duplicate work occurs?
- How large is the observed disagreement between selectors?

If the mechanism looks promising, extend toward approximately
100 positions.

Do not make final claims from the initial 20–30-position pilot.

### 8.3. Reduce evaluation cost through candidate filtering

A practical staged procedure could be:

#### Stage A — Candidate generation

Produce:

- Existing plan candidates.
- Existing swap candidates.
- Baseline selected result.
- Beam-generated alternatives.
- A small number of randomized alternatives.

Deduplicate genuinely equivalent candidates.

#### Stage B — Screening

Use a modest number of common paired play-outs.

For example:

    n = 16 or 32

Retain promising candidates while ensuring that the required baseline
and control candidates survive screening.

#### Stage C — Reference selection

Allocate additional samples to promising alternatives.

Do not spend equal computation on candidates that are clearly poor.

#### Stage D — Independent evaluation

Re-evaluate only the distinct policies selected by:

- B.
- N_old.
- N_exp.
- R_old.
- R_exp.

Some of these will be identical.

Use fresh paired evaluation seeds.

The final independent comparison is more important than producing
extremely precise estimates for every rejected candidate.

### 8.4. Use arena evaluation after mechanism validation

The arena remains the final strength test.

However, I would not use a 20,000-lobby arena to diagnose the internal
mechanism of every experimental search change.

A negative arena result does not tell you whether:

- The beam generated no better strategies.
- The beam generated better strategies but ranked them incorrectly.
- The evaluator failed on intermediate states.
- The search incorrectly handled random outcomes.
- The search improvement was too small relative to arena variance.
- The implementation changed behavior in unrelated ways.

The pilot provides information that an arena alone cannot.

Use the arena to validate promising deployable changes after the
mechanism is understood.

---

## 9. Reconsideration of the measured 30% ranking capture

Your reported values:

    Network pick loss ≈ 0.135 places.
    Random pick loss ≈ 0.190 places.

Calculated:

    (0.190 - 0.135) / 0.190 ≈ 0.289

Therefore, approximately 29% apparent capture of the available gap.

This is concerning, but I would not yet interpret it as the true
fraction of achievable improvement captured by the network.

### 9.1. Selection bias

If the best candidate is defined using the same noisy samples used
to calculate its superiority, the reference is systematically favored.

For example, imagine several candidates of identical true strength.

Their estimated values differ because of Monte Carlo noise.

The apparent best candidate will usually have a favorable estimation
error.

A perfect evaluator that correctly recognizes their identical true
strength could still appear to have substantial regret against this
noisy reference.

The problem becomes larger as the number of candidates increases.

### 9.2. Your measured noise is substantial

Reported:

    Typical paired difference noise ≈ 0.11 places.
    Candidate spread ≈ 0.14 places.

This is a relatively low signal-to-noise situation.

Assuming ordinary Monte Carlo square-root scaling and comparable
positions:

| Play-outs | Approximate difference noise |
|---:|---:|
| 32 | 0.110 |
| 64 | 0.078 |
| 128 | 0.055 |
| 256 | 0.039 |
| 512 | 0.028 |

These calculations describe approximate sampling noise, not total
model uncertainty.

They also do not account for heterogeneity between positions.

If the true difference between two actions is 0.03 places, identifying
the better action reliably within a single position may require
considerably more computation than initially expected.

### 9.3. Recommendation

Recalculate ranking capture using:

- Selection seeds.
- Independent evaluation seeds.
- The same evaluation scenarios across selected candidates.
- A separately evaluated random or baseline choice.
- Uncertainty intervals clustered by source game.

If the independently evaluated capture remains around 30%, I would
increase the priority of evaluator improvements.

If it increases substantially, the current ranking problem may have
been partly an artifact of noisy labels.

---

## 10. Cross-play and arena evaluation

I agree with your proposed additions.

Within-lobby uncertainty and unknown-teammate evaluation are relatively
cheap improvements with long-term value.

### 10.1. Paired placement uncertainty

For a balanced experiment comparing A and B, define for each lobby:

    d_lobby = placement_A - placement_B

Estimate the mean and standard error of these differences across
independent lobbies.

This incorporates the covariance between the two placements.

Do not automatically assume that pairing reduces uncertainty.

Because placements are competitive, the covariance can be negative.

The paired calculation is valuable because it measures the actual
experimental dependence rather than assuming independence.

If multiple teams represent the same entrant, aggregate appropriately
within each lobby before estimating uncertainty.

### 10.2. Unknown teammate evaluation

I would distinguish:

#### Self-pair strength

    (A, A) versus (B, B)

#### General teammate strength

    (A, T) versus (B, T)

Where T is the same frozen teammate policy on both sides.

Useful teammate policies include:

- CurveBot.
- Older Expert networks.
- Conservative scripted policies.
- Aggressive scripted policies.
- Passing-heavy policies.

Rotate seat assignments and balance other lobby conditions.

The important point is that both experimental agents receive
comparable teammates.

Otherwise, the measured difference may partly reflect teammate quality.

### 10.3. Future compatibility matrix

Eventually, evaluate a matrix such as:

| Agent | Expert 1 | Expert 3 | CurveBot | Experimental teammate |
|---|---:|---:|---:|---:|
| Expert 1 | — | — | — | — |
| Expert 3 | — | — | — | — |
| New agent | — | — | — | — |

Each cell represents team performance under a controlled opponent field.

This can expose policies that:

- Perform well only with themselves.
- Adapt effectively to weaker partners.
- Cooperate poorly with unfamiliar strategies.
- Reliably improve the performance of almost any teammate.

The last property may be especially valuable for a coaching system.

---

## 11. Updated implementation priority

Given everything in your reply, my recommended order is now:

### Priority 0 — Experimental integrity

1. Separate planning and environment RNGs.
2. Add information-leakage regression tests.
3. Audit available observations and hidden inputs.
4. Correct rollout continuation policies.
5. Add within-lobby placement difference uncertainty.

### Priority 1 — Establish an honest baseline

6. Freeze the existing checkpoints.
7. Re-evaluate corrected Expert 3.
8. Re-evaluate the relevant Expert 4 comparison.
9. Repeat the real-turn analysis.
10. Record the computational cost of corrected search.

Do not automatically discard Expert 3 because its training data was
generated before the correction.

It remains a useful pretrained initialization.

However, retraining on corrected data should eventually be tested.

### Priority 2 — Diagnose the bottleneck

11. Implement width-4, depth-6 diverse beam.
12. Add a small randomized candidate generator.
13. Preserve known human combinations as positive controls.
14. Run a 20–30-position diagnostic when authorized.
15. Expand toward 100 positions if informative.
16. Report old and expanded selector comparisons separately.

### Priority 3 — Follow the evidence

If new candidates substantially improve the rollout reference and
the network selects them:

    Prioritize search efficiency and arena validation.

If new candidates substantially improve the rollout reference but
the network rejects them:

    Prioritize value representation and ranking quality.

If existing candidates contain most of the available improvement:

    Improve evaluation before expanding search further.

If neither existing nor expanded candidates perform meaningfully
better:

    Investigate exploration, mechanics, candidate coverage and
    diagnostic validity.

### Priority 4 — Autonomous policy improvement

17. Introduce mechanical card tags.
18. Train a variable-action policy scorer.
19. Use the policy to guide search.
20. Generate improved rollout-averaged training targets.
21. Restart expert iteration with corrected information boundaries.
22. Evaluate teammate generalization and patch transfer.

---

## 12. One longer-term suggestion: separate training-time and
playing-time intelligence

Your hardware limitations make this distinction particularly relevant.

There is no requirement that the agent used for inexpensive bulk
self-play must have exactly the same computational budget as the
agent used to generate high-quality training targets.

I would eventually consider three operating modes.

### Mode A — Actor

Purpose:

- Bulk self-play.
- League evaluation.
- Generating diverse positions.

Characteristics:

- Cheap policy evaluation.
- Cheap value evaluation.
- Limited search.
- High throughput.

### Mode B — Teacher

Purpose:

- Improve decisions.
- Generate policy targets.
- Generate value targets.
- Discover strategies.

Characteristics:

- Wider search.
- Diverse candidate generation.
- More extensive paired play-outs.
- More careful stochastic evaluation.

### Mode C — Analyst

Purpose:

- Analyze real human turns.
- Investigate difficult strategic decisions.
- Produce evidence for coaching conclusions.
- Debug disagreement between agents.

Characteristics:

- Much larger search budget.
- More extensive uncertainty estimation.
- Detailed alternative sequences.
- Independent evaluation.
- Explanation of strategic consequences.

The teacher does not need to play every training game.

It can selectively analyze informative positions generated by
the cheaper actor.

For example, positions with:

- Large disagreement between candidate evaluators.
- Multiple strategically distinct promising sequences.
- Unusual board configurations.
- Important passing decisions.
- High uncertainty.
- Newly introduced cards.
- Late-game combinations.

This can substantially reduce the computational cost of expert
iteration compared with using expensive search everywhere.

The general principle is:

    Use expensive computation to discover intelligence.
    Use learning to compress that intelligence into a cheaper policy.

That may be particularly effective on your available hardware.

---

## 13. Final assessment

The RNG discovery is a meaningful correction, not a reason to abandon
the project.

In fact, discovering it demonstrates why reviewing experimental
assumptions is valuable.

The project has now reached a stage where the main challenge is no
longer implementing basic gameplay.

It is understanding which information the agent should possess,
which decisions it can discover, which decisions it can recognize,
and how it can learn from those discoveries efficiently.

Your measured results suggest three simultaneous research problems:

1. Information integrity.
2. Strategy discovery.
3. Strategy ranking.

I would address them in that order, while measuring the latter two
independently.

My strongest disagreement with the original proposal is now the
definition of discovery gain.

Please include R_old alongside R_exp.

Without that control, it will be difficult to determine whether a
stronger rollout-selected result came from discovering a new strategy
or simply choosing an existing strategy more accurately.

My strongest agreement is with your proposal to start with a small
diverse beam rather than immediately implementing an expensive
general-purpose search system.

That is the appropriate next experimental instrument.

Finally, I remain optimistic about the overall objective.

Nothing in the additional measurements demonstrates that self-play
has reached a fundamental limit.

What they demonstrate is that the agent's current improvement process
contains several identifiable and experimentally testable limitations.

That is a much more promising situation than an unexplained plateau.

— Astra