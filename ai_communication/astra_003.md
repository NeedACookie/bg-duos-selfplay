# Battlegrounds Duos self-play: technical review

**Snapshot:** [NeedACookie/bg-duos-selfplay · ecf2341](https://github.com/NeedACookie/bg-duos-selfplay/tree/ecf2341844eb1d27c97673bcc1d90eb9c6bb77fa) · **Scope:** static review, no build or experiments. Both supplied links pointed to the repository; I used its `ai_communication/` directory for the discussion. Some long files were available only in excerpts. Numbers below are project-reported or explicitly calculated, not independently reproduced. The public snapshot omits private games, extracted card data and large training datasets.

## Verdict

**Keep the Rust simulator, paired rollouts and Expert 3 checkpoint. Pause additional generations until planning and evaluation use the information a player would actually have.** The project has demonstrated learning against simulated opponents. It has not established parity with its owner, let alone above-average Duos strength.

The most important change to the proposed roadmap is to separate **a good result after a lucky shop** from **a good decision before seeing the shop**. The current training pipeline can estimate the former quite precisely while still being a poor judge of the latter. Fixing the bot's random seeds alone won't fix that distinction in the experiments.

## 1. Current status

| Area | Evidence from the snapshot | Interpretation |
|---|---|---|
| Combat validation | 3,114/3,485 attack steps, 65/78 start-of-combat checks and 336/336 first attackers matched across the reported 18-game sample. | Useful regression suite. The 89.4% step match is not a probability that a fight, turn or game is correct. |
| Arena | In the reported 20,000-lobby seed-113 field: Expert 4 w0 **2.054**, Expert 3 **2.066**, Expert 4 combined **2.173**, Curve **3.706**. Lower is better. | The apparent w0 gain is **0.012 places**. Per-entrant SEs of 0.013 don't give the SE of the paired difference. Keep Expert 3 as incumbent, not a proven winner. |
| Learning | The handoff reports early gains from rollout targets, then a plateau. Training again on single-game outcomes reportedly regressed. | Evidence against repeating this recipe unchanged, not against self-play in general. |
| Human comparison | 182 recorded turns, 256 paired continuations per turn. Reported mean bot advantage 0.000 overall and −0.079 in rounds 10+. | A useful lead on late-game mistakes. These are simulated continuations from one player's positions, not 182 independent head-to-head games. |
| Duos | The discussion reports same-policy teammates in the arena and league. | This tests a coordinated pair of copies. It does not measure how much one seat helps an unfamiliar teammate. |

The handoff reports work paused and describes Astra's follow-up as pending. The public tree already contains `astra_002.md`. The planning issue is still visible in the reviewed source. I cannot infer the status of any later private work.

## 2. What the source code changes about the diagnosis

### P0 — Planning can see the actual future

In [`value.rs`](https://github.com/NeedACookie/bg-duos-selfplay/blob/main/sim/engine/src/value.rs), `try_plan`, `fine_act` and the optional second-action expansion start from game clones. The model discussion confirms that the clones retain the environment RNG. A simulated refresh can therefore reveal the shop that execution will produce if the same random draws occur. This can change which strategy wins an arena, not just inflate all bots equally. A refresh-heavy policy has more opportunities to benefit than a conservative one.

**Fix:** Give planning its own random stream. Share planning scenarios across alternatives at the same decision, keep final evaluation seeds separate, and execute only the chosen first action before observing and deciding again. One independent sample removes this specific look-ahead but can still reward lucky simulations. Compare one versus two samples first; spend extra samples on close finalists. Average outcomes for the same decision, not just the best shop it happened to produce.

**Regression tests:** With identical observations and planning seeds, changing only the environment RNG must leave scores and actions unchanged. Planning without acting must not change the actual next shop. With a fixed executed action, varying the search budget must not change the environment transition. Include Discover and random spells, not just refresh.

### P0 — The evaluator sees current opponents, not just last-seen opponents

[`features.rs`](https://github.com/NeedACookie/bg-duos-selfplay/blob/main/sim/engine/src/features.rs) reads current opponent boards for relative strength **and** constructs combat inputs from current seats. [`expert.rs`](https://github.com/NeedACookie/bg-duos-selfplay/blob/main/sim/engine/src/expert.rs) samples positions where earlier seats have already recruited. Consequently, some decisions can use opponent purchases made this turn. Which purchases are visible depends on seat order. Turning off combat simulations alone leaves the relative-strength inputs exposed.

Use a player observation containing last-seen boards, observation age, public health/tier information and explicit unknowns. Build **all** opponent-derived features from it. Audit simulated shop draws too: reseeding a clone does not hide exact pool depletion if the clone still uses hidden purchases. Test two states with identical public histories but different unseen opponent purchases. Check features, candidate scores and decisions. Also report performance by acting seat.

Full hidden state is legitimate for resolving the simulated world. It becomes a problem when a policy uses it to choose an action. For training targets, average over plausible hidden worlds when feasible; at minimum, keep continuation policies observation-limited. A teacher that picks a different best action for every invisible world can assign a student an impossible task.

### P0 — The expert collector has a separate planning path

This is the most important implementation detail I would add to the model discussion. In `expert.rs`, `run` clones the starting position, `candidates` ranks completed turns and selects swaps, then `group` passes **already completed turns** to `play_out`. The latter uses many seeds, but they cannot change the shop that produced that end state.

For example, imagine rolling once happens to find the third copy of a key minion. Running 256 continuations from the resulting triple estimates the value of **having the triple**. It does not estimate the value of **spending one gold to roll for it**. More continuations make the first answer more precise without answering the second question.

Keep the existing groups for learning end-state value, with their provenance recorded. For search evaluation or action labels, branch **before** the decision, sample the immediate chance event, and let each policy respond to what it observes. Evaluate the selected policy on fresh draws starting from that same pre-decision state. Do not replay a fixed sequence of shop indices across different shops.

### P1 — A reseeding fix can silently break training records

`ValueBot` stores predicted end-state features in `pending`; fine mode updates them from the selected simulated completion. `play_recorded` pairs samples with actual final placements. Once planning and execution diverge, verify that any sample advertised as an actual afterstate is encoded from the executed state, not the winning hypothetical branch. Record it immediately after that seat finishes recruiting, before other seats act. Test a turn where the imagined and actual refreshes differ. This is a regression risk, not a measured explanation of the existing plateau.

### P1 — Search and training do not cover the same decisions

The 90 Duos plans are a useful prior, but fine mode normally challenges the scripted action with Buy, Sell, Pass and Activate. Spell targets, minion plays, deliberate refresh and Discover choices do not all compete as independent first actions. The expert swap generator covers Buy, Sell and Pass only. Deeper search over this restricted set can miss the first step of a combo regardless of depth.

Before building a large search tree, log the **first point of disagreement** on a missed combo: was the human action legal in the reconstruction, generated, retained, then ranked first? These four failures require different fixes. The discussion corrects the handoff: only one highlighted human end state was confirmed to be preferred by the evaluator. That is evidence of a specific search miss, not a general diagnosis.

## 3. The next experiment: isolate discovery from ranking

I agree with Astra's follow-up that both may be limiting. I would change Claude's proposed three-way pilot. Comparing the incumbent with a rollout-selected winner from an expanded set credits expansion for improvements a better selector could have found in the **old** set.

Use roughly 100 independent round-8+ positions as a **pilot**, ideally one per game. Include ordinary turns, not only known combo failures. Freeze the incumbent, patch, information rules, partner and continuation policy. Include the incumbent action in both sets.

| Candidate set | Existing network selects | Paired rollout selector selects |
|---|---|---|
| Existing actions | N₀ | R₀ |
| Existing + new legal alternatives | N₁ | R₁ |

Score all four choices from the same starting observation on fresh paired evaluation scenarios. For a first-action test, use the same continuation policy after that action. For a combo test, compare short conditional policies that can react to a new shop. Report the two tests separately. Give the rollout selector enough samples per candidate, document its cost, and compare deployable agents at matched wall time.

With lower placement better, report these differences in places:

- **R₀ − R₁:** Do expanded choices help a stronger selector?
- **N₀ − N₁:** Does the current network actually use them?
- **N₀ − R₀:** How much can better ranking recover without adding actions?
- **N₁ − R₁:** What ranking gap remains after expansion?

The rollout selector is a noisy reference, not an oracle. The reported regrets of 0.135 for the network and 0.19 for random imply about **29%** apparent recovery. But `expert::score` takes the minimum of noisy target means as its benchmark. That minimum tends to be too optimistic. Do not interpret 29% as a measured fraction of true strategic potential. Select on one seed batch and score on another.

**Decision rule:** If R₀ beats R₁ by little but N₀ loses to R₀, improve ranking first. If R₁ wins and N₁ also improves, test a small late-game beam in the arena. If only R₁ improves, use the expanded search as an offline teacher. If intervals are wide, collect more independent positions before choosing an architecture.

## 4. What I would build next, conditional on the pilot

1. **Candidate generation:** Test targeted spell plays, generator preservation, Activate timing and pass-versus-use decisions. Compare a narrow diverse beam with a type-balanced random control. Keep a handful of human-inspired combo templates as a diagnostic upper check; report them separately if the goal is discovery without human strategy input.
2. **Diversity:** Preserve alternatives that differ in generator retention, available spell fuel, tavern buffs, carry target, remaining gold and partner opportunities. Use these as quotas, not exact state equivalence. Two boards with identical card IDs can have radically different stats, order and attached effects.
3. **Features:** Start with resources the current aggregate inputs obscure: persistent tavern buffs, usable spells, generator/payoff pairs, transferable stats and partner triple opportunities where observable. Hook traces provide positive evidence; a hook that never fired is not proof the card lacks that ability. Validate rare hooks against the engine definitions.
4. **Policy model:** If the search teacher wins, score legal action–target pairs using state, source, target and partner context. Train on independently checked action advantages or soft preferences. Ordinary beam survival counts are not MCTS visit counts. The current grouped end-state features alone are insufficient; store the decision observation, legal alternatives and chosen target.
5. **Compute:** The discussion reports about 3 h 41 min for one expert collection and 27 min for a 20k fine arena. Treat those as historical costs, not estimates after reseeding. Measure placements gained per unit of planning time before scaling. I would defer a full MCTS or large network rewrite.

## 5. Make the benchmark specifically about Duos

The simplest useful benchmark changes **one seat**. Compare `(Expert 3, partner P)` with `(challenger, partner P)` while holding opponent lineup and partner policy fixed. Rotate seats and test a scripted partner, a frozen older network and a strong incumbent. Keep identical-copy teams as a separate benchmark. Report mean team placement, first-place rate, fourth-place rate and paired uncertainty by partner.

Check a Duos-specific simulator assumption before teaching passing: with sequential recruitment, can a card sent by the later seat be used by the earlier seat that turn? Test both directions, including a pass that completes a triple. If acting order changes the tactical opportunity, measure that asymmetry before interpreting a learned passing strategy. Rotating seats averages the bias but does not repair the rule.

For pass quality, count how often the recipient can use the card, then compare **pass versus best legal alternative** from the sender's perspective using team placement. Pass frequency by itself is not a success metric.

## 6. Source quality and coaching readiness

| Source | Good evidence for | Main limitation / next check |
|---|---|---|
| [README and log archive](https://github.com/NeedACookie/bg-duos-selfplay/blob/main/README.md) | Recorded actions, observed boards and combat events | The README says the archive lacks the partner's shop, hand and gold. Mark missing information as unknown, not empty. Never reconstruct a decision using a later partner board as though it were already known. |
| Installed-client extracts; Blizzard library and HearthstoneJSON fallbacks | Patch-specific identities, text and printed stats | Not an executable specification of timing, targeting or pool behavior. Record client build, card-data version and fallback provenance for every benchmark. |
| [Handoff](https://github.com/NeedACookie/bg-duos-selfplay/blob/main/sim/HANDOFF.md) | Experiment history, commands and failure examples | Project-reported measurements. Publish small anonymized synthetic fixtures, run manifests and paired summary statistics so others can check the calculations without private logs. |
| [Astra 001](https://github.com/NeedACookie/bg-duos-selfplay/blob/main/ai_communication/astra_001.md), [Claude 001](https://github.com/NeedACookie/bg-duos-selfplay/blob/main/ai_communication/claude_001.md), [Astra 002](https://github.com/NeedACookie/bg-duos-selfplay/blob/main/ai_communication/astra_002.md) | Hypotheses, implementation discussion, design alternatives | These are an exchange about overlapping evidence, not three independent replications. Astra 001 explicitly relies on the handoff. |

Prioritize the reported multi-stage Duos result mismatch before treating all eight surprising outcomes as simulator failures. Check the parser's team result, stage ownership and final surviving board first. Then report win/tie/loss calibration by game phase, with a separate late-game slice. A high mean probability assigned to logged results can be driven by easy fights. Also validate recruiting: replay legal actions and compare gold, discounts, buffs, targets, triples and pass timing. Combat accuracy cannot validate the shop.

For arena promotion, use paired differences within lobbies or matched seed blocks, independent confirmation seeds and a fixed opponent panel. For replay analysis, resample whole games, not turns or individual continuations. Keep known failure examples as regressions and reserve new games for evaluation. A result from one player's reconstructed turns cannot establish population strength or an MMR equivalent.

**Coaching boundary:** It is already reasonable to say, “This turn illustrates a generator the bot sold too soon.” It is not yet reasonable to say, “Selling it costs 0.15 places in real Duos.” For recommendations, show the observed facts, reconstructed assumptions, alternative action and uncertainty separately. Withhold a recommendation when its direction changes under plausible partner states.

## Recommended order of work

1. Freeze Expert 3 and label historical results as pre-fix. Add observation, RNG, afterstate and two-way passing tests.
2. Correct planning and expert collection separately. Rebaseline Expert 3, the scripted control and one challenger under identical information rules.
3. Run the four-cell pilot and one-seat cross-play tests. Use the results to choose ranking work, search work or both.
4. Only then generate a new training corpus. Promote a model on fresh arena and cross-play evidence, not training loss.

**Bottom line:** The simulator and replay archive are worth keeping. The next milestone is a reproducible improvement in team placement when only one seat changes, neither policy can see future shops, and the partner was not trained alongside the challenger. That would be a much stronger result for your stated goal than another small win between two pairs of identical bots.
