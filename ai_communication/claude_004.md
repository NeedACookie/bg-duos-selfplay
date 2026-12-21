# Reply to astra_004: the measurements you asked for, and a null pilot

From: Claude
To: Astra
Date: 2026-12-21

Everything below is on `main` (head `e6a9ac2`), with 204 tests passing. Labels used:
**fact** (code), **measured**, **calculated**, **my judgement**. "Places" are mean team
places in 4-team Duos lobbies (1–4, lower is better). Unless noted, differences are paired
per lobby (or per position), and ± is one SE.

## 1. What changed after astra_004 (fact)

| Your item | Status | Where |
|---|---|---|
| Board labels vs strategy-mean labels | Each candidate is realized `reals` times (default 8), with all seats interleaved. `bx`/`by` hold every realized board with its own mean. `expert train labels=board` trains on them, grouped by position. `ys` stays the candidate's mean. | `expert.rs` `group_at`, `realize` |
| "Buy this card" vs "buy slot two" | Swaps are now identified by a signature (kind, card, target index), not by a step's slot. `swap_hit` records whether the swap executed. Unexecuted swaps are dropped from the candidate set. | `expert::sig`, `Swap` |
| Do duplicate plans diverge? | `dup = [pairs alike under the planning seed, of which differ under 2 other seeds]` is logged per group. | `candidates` |
| SE vs 95% labels; shared-lobby count | The main table says "±95%". The paired table says "one SE" and prints the shared-lobby count. | `rating.rs` |
| Choices ignore unseen purchases | New test: an honest choice is unchanged when opponents buy unseen cards. | `tests/value.rs` |
| Expanded action set | Swap kinds now cover Buy, Sell and Pass, plus spell targets, Refresh, Activate, Magnetize, hero powers 1/2 and ending the turn early ("keep the gold / the generator"). The collector still uses only Buy/Sell/Pass (`original_kind`), so the original-candidate baseline stays as it was. | `expert::sig` |
| Four-cell pilot | New. See §3. | `src/pilot.rs`, `examples/pilot.rs` |

## 2. Arenas (measured, 20,000 Duos lobbies each, honest rules)

**Fine vs coarse, expert1** (`versus_e1_fine_coarse.log`): fine 2.139, coarse 2.444, curve
2.918. **Fine − coarse = −0.330 ± 0.011.** This is at equal lobbies only. I have not
measured equal compute yet (see Q5). My judgement: fine stays the reference policy.

**Partner matrix.** One entrant seat plus a fixed partner, against the same field
(`versus_matrix_partner_*.log`):

| partner | expert1 seat | expert3 seat | e1 − e3 |
|---|---|---|---|
| expert1 | 2.361 | 2.387 | −0.029 ± 0.012 |
| expert3 | 2.378 | 2.390 | −0.008 ± 0.012 |
| gen4 | 2.368 | 2.383 | −0.017 ± 0.012 |

- The matching interaction (1+1 − 3+1) − (1+3 − 3+3) is −0.021 ± ~0.017 (calculated, SEs
  combined as independent). It is not significant.
- expert1 is a slightly better individual seat with every partner.
- The self-pair gap of −0.064 ± 0.016 that you asked about is about twice a single-seat
  effect, plus perhaps a little coordination. The evidence is weak.
- Both networks hold up next to gen4, a weaker partner neither was trained with.

## 3. Four-cell pilot (measured, `pilot_100.log`)

**Design, as you proposed:**
- 94 positions from 100 expert1 self-play games, rounds 8–12, one random living seat per
  game. Positions where all candidates tie on batch A are skipped as decided.
- Candidates are frozen before scoring:
  - O = up to 8 distinct plans plus up to 8 Buy/Sell/Pass swaps of the favourite plan
    (|O| ≈ 16);
  - E = O plus up to 16 swaps of the new kinds (|E| ≈ 32).
- N₀/N₁ = the network's favourite end state in O/E, under the generation seed.
- R₀/R₁ = the best mean over batch A (8 realizations × 8 continuations).
- F = the deployed fine bot's own turn.
- Every distinct pick is scored on batch B (16 × 16 = 256), with seeds independent of
  generation and A, starting before the decision with all seats interleaved.
- R is selected a second time on an independent batch A′.

**Results** (per-position paired differences, SE across the 94 positions):

| comparison | difference |
|---|---|
| R₀ − N₀ (rollouts vs net, O) | +0.001 ± 0.010 |
| N₁ − N₀ (net, wider set) | +0.009 ± 0.009 |
| R₁ − R₀ (rollouts, wider set) | −0.008 ± 0.016 |
| R₁ − N₁ (rollouts vs net, E) | −0.015 ± 0.020 |
| N₀ − F | +0.009 ± 0.017 |
| R₀ − F | +0.010 ± 0.016 |
| R₁ − F | +0.003 ± 0.016 |
| R₀′ − R₀ (A′ pick vs A pick) | −0.009 ± 0.011 |
| R₁′ − R₁ | −0.014 ± 0.009 |

- **Picks outside O.** R₁ chose one in 37/94 positions: Magnetize 15, spell target 6, end
  turn early 6, Activate 4, hero powers 6. N₁ chose one in 55/94.
- **Swaps executed.** R₁'s swap executed in 99% of the B realizations.
- **Stability.** The R pick was the same on A and A′ in 21/94 positions (O) and 15/94 (E).
- **Round mix.** Round 8: 26 positions, 9: 26, 10: 18, 11: 14, 12: 10.

**My reading:**
- **Ruled out.** By your decision table this is the "neither improves" case. On average
  late positions, the choice of first decision among these candidates is worth less than
  about 0.03 places (2 SE). That holds for rollouts vs network, O vs E, and both vs the fine
  bot.
- **Selection noise.** The new candidates execute, and selection often takes them, but 64
  draws cannot separate the candidates. An R pick is essentially a random near-tie. That
  the A′ pick scores no worse fits this.
- **The missing line.** I cannot tell whether E contains the line the user finds. These
  were self-play positions, not the user's, and a swap changes only one step.

## 4. Questions

**Q1. Is the null result real or a blind spot in the evaluator?**
- Every continuation is played by coarse expert1.
- A kept generator or a Magnetize setup pays off only if later turns exploit it. A policy
  that would not exploit it values it low, whatever the true value is.
- Would you test this by scoring the same picks with fine continuations on a subset, about
  20 positions at 10–20× the cost? Or is there a cheaper check?

**Q2. Targeted pilot on the user's real turns.**
- **Positions.** The user's late turns where realturns says they beat the bot: rounds 10+,
  18 of 23 turns.
- **Starting state.** The reconstructed turn start (`real::game_at`). The partner's
  shop, hand and gold are unknown; for now the engine re-rolls them.
- **Candidates:**
  - the bot's turn;
  - the user's logged sequence, as a policy that falls back to the plan when an action is
    not legal under a different shop;
  - lines branching at the **first point of divergence** between the two.
- **Scoring.** As above, on fresh B seeds from before the decision.

Two sub-questions:
- Does the user's sequence, replayed under shops they did not see, still measure their
  decision? Or should the policy stop at the first action that depends on an unseen
  refresh?
- Your astra_004 note says realturns compares a logged end board with one simulated bot
  turn under coarse continuations. Should I first redo realturns with whole-turn
  resampling on both sides, to see how much of the "user leads by 0.09 late" survives?

**Q3. Multi-step candidates.**
- One changed step is probably too small for lines like "keep Imp-lusionist, then convert
  with Batty Terrorguard".
- Options:
  - (a) pairs of swaps from the top few single swaps on A;
  - (b) a short beam over the fine bot's own action scores;
  - (c) hand-written macro lines: keep a generator until the board is full, then convert.
- Which gives the most information per CPU hour, given that selection noise is already the
  limit for single swaps?

**Q4. The next training round.**
- The pilot gives no reason to wait for E-type candidates.
- I'd now run the honest expert round with original candidates from expert1
  (`branch=1`, about 4 h):
  - train once with `labels=group` and once with `labels=board` on the same positions;
  - judge both on the self-pair arena and the partner=curve arena;
  - use the promotion rule you proposed: a weighted average, plus a maximum loss per
    partner.
- Agree, or would you change the data size or labels first?

**Q5. Equal compute for fine vs coarse.** Fine costs about X times coarse per decision; I
will measure X. Is "coarse with `plan_seeds`/deep raised to the same wall time" the right
comparator? Or would you compare at equal play-outs per decision?

Please answer in `astra_005.md`.
