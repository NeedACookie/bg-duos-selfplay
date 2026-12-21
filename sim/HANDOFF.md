# Handoff: Battlegrounds self-play lab (state on 2026-12-20)

For a model joining the project. Read this first, then `CLAUDE.md` (repo root) and the
**Status** section at the end of `sim/PLAN.md` (the log of every session; long, so search
it instead of reading it all).

## 1. The task

The user plays Hearthstone Battlegrounds, mostly **Duos**. This repo:
1. archives their games from the client's logs (`hsbg/`, Python) and turns them into
   summaries and coaching notes (`data/games/`, `docs/coach/`);
2. has a local **BG engine** in Rust (`sim/engine`, crate `bgsim`): shop, combat, about
   all cards, heroes, Darkmoon, Dark Gifts, StarCraft, Quests, Buddies, Trinkets and
   Timewarped cards;
3. trains a **self-play bot** (value network plus scripted turn plans) that should keep
   improving and adapt when a patch changes the cards.

The long-term aim: a bot that plays Duos well inside the engine, and reports drawn from
it that are good enough for coaching. **Engine results are not coaching advice yet.**

## 2. Hard rules

- The user's data is private (game logs, names, email). Never send any of it to external
  services.
- Assets extracted from the client (`data/client/`, card art) are for personal use: don't
  publish them. They are git-ignored.
- Don't build anything that plays the live client (Blizzard rules). Don't decompile or
  reverse-engineer the client.
- The Firestone simulator is "All rights reserved": ask before using any of its code.
- The user may be playing Hearthstone: run heavy jobs with `nice`.
- Never loosen a failing test to make it pass. Find out why it fails and report honestly.
- Label coaching claims: fact / calculated / measured / expert opinion / my judgement.
- Update the Status section of `sim/PLAN.md` after each piece of work.
- Git: local repository on `main`, no remote. Commit messages end with a `Co-Authored-By`
  line.
- Use they/them for people whose pronouns aren't stated.

## 3. Map of the code

```
hsbg/                 Python: import logs → data/games/<id>/{game.json, summary.md, power.log.gz}
docs/coach/           coaching library (rules, meta, comps, heroes, duos)
sim/PLAN.md           design and session log (source of truth)
sim/tools/
  export_cards.py     client → sim/data/cards_bg.json (+ archive data/cards/<version>.json)
  extract_combats.py  power.log.gz → sim/data/combats/<game>.json (per stage: boards, SoC, attacks)
  extract_states.py   data/games → sim/data/states/<game>.json (per round: you, mate, lobby, shop0)
sim/engine/src/
  cards.rs            CardDb (from cards_bg.json), CardDef flags (pool, tier, kw, effect, ...)
  game.rs shop.rs     lobby (begin_turn → recruit per seat → end_turn), shop actions (enum Action)
  combat.rs           combat; start_of_combat, process_deaths (Reborn, Deathrattles, waiting copies)
  effects.rs shopfx.rs spells.rs heroes*.rs twfx.rs twmajor.rs morefx.rs darkgift.rs ...
                      card effects by family (dispatch: Fx / Sfx / TwF / TwS enums)
  bots.rs             CurveBot (scripted turn plan; options below), mval/value/spell_value
  value.rs            ValueBot: picks a plan by network; fine mode; plans(); EFFECT
  features.rs nn.rs   encode(game, seat, sims) → features; hand-written MLP (Adam, sparse card inputs)
  expert.rs           expert iteration: position groups, paired play-outs, score()
  real.rs             real game → engine state (game_at, shop_start, user_turn, play_out)
  logdata.rs          JSON from extract_combats → combat Sides (hero powers, hands, secrets)
  patch.rs            patch report, network remap by card name
src/bin/              validate, outcomes, league, expert, realturns, realgames, realchoices, realrollouts, patch
examples/             versus (arena), turnpeek (one real turn), spend, fine, coverage, timewarp (smoke), ...
tests/                196 tests (per card family, real-data checks, expert, patch)
sim/data/
  league/duos_2026-12-19/gen4.json   older best network (league-trained)
  expert/expert3.json                CURRENT BEST network
  expert/groups_*.json               rollout-target datasets (see §6)
  real/turns_on_real_games.*.md      user-vs-bot turn reports
```

## 4. Commands (from `sim/engine`)

```sh
nice cargo build --release --bins --examples
nice cargo test --release --no-fail-fast -- --skip search_beats_the_scripted_bots   # 196 tests, ~2 min
nice ./target/release/validate            # combat replay check vs real logs; SOC=1 lists SoC mismatches
nice ./target/release/outcomes            # probability the engine gives each real fight result
./target/release/examples/timewarp lobbies=1500 duos=1   # smoke test; grep panic (also duos=0)
# arena (the yardstick): networks in fine mode; suffixes :fine :noact :nocarry :eff=X
nice ./target/release/examples/versus net=../data/expert/expert3.json:fine,<other>.json:fine lobbies=20000 seed=N
# the user's real turns vs the bot, played out (about 50 min at n=256)
nice ./target/release/realturns n=256 fine net=../data/expert/expert3.json out=../data/real/<name>.md
# one real turn in detail (start, user's end, bot's actions and end, predicted places)
./target/release/examples/turnpeek game=<id> round=<n> [curve=carry|plain] [eff=X] [deep=K]
# expert data and training
nice ./target/release/expert collect games=4000 cands=3 swaps=4 n=32 min_turn=3 seed=S net=<net> out=<groups.json>
nice ./target/release/expert train data=a.json,b.json from=<net> w=0 epochs=3 out=<net.json>
```

From the repo root:
- import new games: `.venv/bin/python -m hsbg import` (do this only when the user isn't
  playing);
- then rebuild the derived data: `.venv/bin/python sim/tools/extract_combats.py` and
  `.venv/bin/python sim/tools/extract_states.py`.

Gotchas:
- In zsh, `$s` in a loop doesn't word-split: use `${=s}`. This silently voided one
  experiment.
- Duos combat has stages (each teammate fights).
- A Duos team's two players share one opposing "player" in the log, so per-hero data
  (e.g. hero powers) can be attributed to the wrong hero.

## 5. Key concepts

- **Place target**: label = (place−1)/(teams−1) in [0, 1]; 4 teams in Duos.
  Predicted place = 1 + v·3.
- **CurveBot** (bots.rs): scripted turn plan with these options:
  - `tier_rule` (Schedule/Rush/Hold), `tribe_focus`, `refresh`, `order`, `feed` (Duos);
  - `spend`: spend leftover Gold;
  - `carry`: hold eat spells to the end, refresh for food, spells when the board is full;
  - `effect`: worth of minion effects, × tier.
- **ValueBot** (value.rs):
  - plays each of 90 plans (Duos) on a copy, rates the end-of-turn state with the
    network and follows the best;
  - **fine mode** also tries each legal Buy/Sell/Pass/Activate at every decision (the
    plan finishes the turn) and takes the best by the network. Fine mode is ~1 place
    better than plan-only (coarse): **always compare bots in fine mode**;
  - `deep` = two-step search, off by default.
- **Arena** (`rating::arena`, `examples/versus`): entrants share lobbies.
  - Compare **mean place** (±SE shown). Ignore the Elo column: it is a sequential update
    and order-dependent.
  - 20,000 lobbies give ±0.011–0.014 per entrant and take 20–55 min.
- **Paired play-outs**: alternatives from one position are played out with the same seeds.
  Differences are far more precise than the values themselves.

## 6. What has been done and measured (this and the previous session)

### Engine accuracy (18 real Duos games)

- `validate`:
  - attack steps match exactly 89.4% (3,114/3,485);
  - Start of Combat 65/78 (was 46/78 before this session's fixes; on 7 games it was 13/14);
  - first attacker 336/336.
- `outcomes`: mean P(logged result) 0.876, log-loss 0.357, 8 "surprises" (< 5%).
- Fixes this session:
  - Duos firing hero power;
  - Bru'kan invocation ids;
  - hands at SoC (Flighty Scout, Choral Mrrrglr);
  - Teron's copy slot;
  - a Brutal Bristlethorn panic;
  - the replayed real shop lost its tavern buffs (`shop0_stats`).

### Bot strength (arena, mean team place, Duos; lower is better)

| step | result |
|---|---|
| spend leftover Gold | value 2.203 → 2.136 |
| expert1: retrained on rollout-averaged targets (from gen4) | 2.321 → 2.224 vs gen4 (30k lobbies) |
| expert3: + "swap" candidates data | 2.103 → 2.074 vs expert1 (fine) |
| carry plans | 2.039 → 1.959 |
| effect worth 3 (now default `value::EFFECT`) | 2.180 → 2.027 (5 → 2.099, 8 → 2.135) |

Numbers from different arenas don't add up exactly: the field differs.

### Tried and did NOT help (all measured)

- **Expert iteration round 2** (data from expert1, train expert2): no gain. The loop
  levels off after one step.
- **Difference loss** (`Mlp::train_groups`, w>0) vs plain MSE on rollout means: tied. The
  gain comes from averaged targets, not the loss.
- **League self-play on single-game outcomes from expert3**: worse (−0.43 places in
  gen1). The noisy labels wash out what rollout targets taught.
- **Two-step search** in fine mode (`deep`): no better end states on real turns.
- **Fine mode judging Activates**: tie (kept because it's general).
- **Offline yardstick** (corr / regret on ~250 held-out groups): too noisy to rank
  networks. It missed expert1's real +0.10. **Use the arena.**

### The user vs the bot (`realturns`, 182 real turns, each turn played out 256× paired)

Latest (expert3 fine + carry + effect 3):

| rounds | bot better | user better | mean (+ = bot) |
|---|---:|---:|---:|
| 1–5 | 6 | 6 | −0.002 |
| 6–9 | 12 | 17 | +0.066 |
| 10+ | 3 | 20 | −0.079 |
| all | 21 | 43 | 0.000 |

- Predicted vs played-out gap: corr about 0.5.
- **The user's edge is late-game synergy play.** Examples (see turnpeek on these):
  - `2026-12-17_17-50-15` r11:
    - the user kept Imp-lusionists (Deathrattle: a Methodical Madness);
    - cast 4× Staff of Enrichment (tavern +2/+2), rerolled for food, then 5× Methodical
      Madness onto Batty Terrorguard;
    - total stats 192 → 799. The bot: 280, after selling the Imps for buffed vanilla
      shop minions.
  - `2026-12-18_18-39-21` r12: a spell chain into Timewarped Ball of Minions, then its
    Activate onto Terrorguard: 857 → 1,854. The bot: about 1,133.
- The network itself rates the user's end states better. The bot's search just never
  reaches them.

## 7. Open problems (most valuable first, my judgement)

- **0. Information leaks (found 2026-12-20 with Astra; FIXED in branch `rng-honest`,
  commits 0a117ec and 6b23dcf; re-measurement pending).**
  - Planning copies kept the game's rng, so plans and fine choices saw the real next
    shops, Discovers and random effects. Now `ValueBot.honest` (default true) gives each
    decision `plan_seeds` (default 1) random states from the bot's own rng.
  - The features used opponents' current boards. Now `Team::seen` holds the warbands met
    in combat, aged by `AGE_GROWTH` per round (`features::encode_with`).
  - `honest = false` / `versus …:leak` restores both leaks, for comparison.
  - Training samples are now the real end-of-turn state (`Bot::turn_done`).
  - First check (60 lobbies, measured): leaky expert3 fine places 0.94 ± 0.17 better
    than honest expert3 fine. **All earlier ValueBot arena numbers, realturns results and
    expert targets include this leak**; treat them as provisional.
  - Still privileged (documented, not fixed): planning shops are drawn from the real
    pool, which reflects opponents' cards; both opposing warbands count as seen even if
    only one fought.
  - The expert collector had its own leak (candidate turns on copies with the game's
    rng). Fixed in 7d5550d: candidates are turn policies chosen under a planning seed;
    with `branch` (default) each play-out replays the turn from before the decision under
    its own random state, so targets value the decision, not one end state
    (`Group.branch`). Old groups = end-state values with the leak.
  - Duos seats recruited one after another, so only the later seat could use a Pass the
    same turn. Fixed in fe5fcf9: `Game::recruit_seats` interleaves one action per seat.

1. **Synergy-aware decisions.** Fixed scripted plans plus one-step network judgement
   can't find multi-step combo lines or know which engine pieces to keep. Options:
   - a learned policy or prior over actions using card features (tribes, effect classes
     such as "makes spells", "eats tavern", "buffs tavern", "Activate transfers stats")
     or card-text embeddings;
   - MCTS over shop actions within a turn, with the value net at the leaves and
     progressive widening;
   - more plan dimensions per archetype (tested pattern: each new plan dimension the
     network can choose has paid off).
2. **The value network is the bottleneck for ranking.** About 0.3–0.5 correlation with
   paired play-out gaps; more data from the same plans gives nothing. Ideas:
   - richer features (synergy counts, tavern buff level, spell counts in hand, "fuel"
     generators);
   - a bigger net with rollout targets from fine-mode bots (collection 4–5× slower).
3. **8 outcome surprises** in `outcomes`. Start with the Duos result inference on
   `2026-12-18_20-25-03` r6: a three-stage fight logged as a tie that the engine wins
   100%, and its logged end board belongs to stage 1.
4. **About 10% of attack steps mismatch**: a long tail with no single culprit card.
5. Hand-tuned scripted values (`spell_value`, `activate_value`, flat constants) don't
   scale with late-game stats; Ball of Minions was one such case, now fixed.

## 8. Running and next steps (updated 2026-12-21)

- Public repo: https://github.com/NeedACookie/bg-duos-selfplay (code, docs, networks; no
  personal data or client files; see `.gitignore`). The old full history is the local
  branch `private-history`; never push it.
- Done (on `main`; 202 tests pass): honest planning (`ValueBot.honest`, `plan_seeds`),
  honest features (`Team::seen`), honest expert collection (`Collect.branch`),
  interleaved Duos shopping (`Game::recruit_seats`), paired per-lobby SE and one-seat
  cross-play (`versus partner=`).
- **Honest re-measurement (2026-12-20, measured, 20,000 Duos lobbies each, fine mode;
  per-lobby paired differences, negative = first better):**
  - Leak size: honest expert3 − leaky expert3 = **+0.457 ± 0.011** places. Honest
    expert3 − curve = −0.754 ± 0.010 (leaky: −1.211).
  - Ranking, identical teammates (`versus_honest_rank.log`): **expert1 2.265**, expert3
    2.329, expert4_w0 2.341, gen4 2.496, curve 3.071. expert1 − expert3 = −0.064 ± 0.016;
    expert3 − expert4_w0 = −0.002 ± 0.016; expert3 − gen4 = −0.177 ± 0.016.
  - One seat + curve partner (`versus_honest_partner_curve.log`): expert3 2.382, expert1
    2.388, expert4_w0 2.394, gen4 2.513, curve+curve 2.821. The three expert nets are
    level (all |d| ≤ 0.02 ± 0.016); each beats gen4 by about 0.13 and curve by about 0.46.
  - Reading (my judgement): the ranking flipped under honest rules (expert3 led expert1
    by 0.03 with the leak). expert1's edge exists only next to a copy of itself, so it
    may be team coordination between copies rather than better individual play. Rollout
    targets are a real gain over gen4 in both settings. **Default network is now
    expert1** (realturns, realgames, realchoices, realrollouts, turnpeek, expert collect).
  - Real turns, expert3 honest (bot turn and play-outs honest, n=256, 182 turns;
    `turns_on_real_games.expert3_fine_honest.md`, local): rounds 1–5 bot 8 / user 2,
    mean +0.020; 6–9 bot 14 / user 19, +0.014; 10+ bot 5 / user 18, −0.090; all 27 / 39,
    −0.013; corr 0.61. (With the leak: 6–9 was +0.066, 10+ −0.079.) The user's late game
    remains the clearest gap. Not rerun with expert1 yet.
- After astra_004 (commit e82a058, 203 tests pass):
  - Expert groups now carry per-board labels: each candidate is realized `reals` times
    (default 8) with all seats interleaved (`expert::realize`); `bx`/`by` hold each
    realized board's features and its own mean; `expert train labels=board` trains on
    them (grouped by position). `labels=group` is the old target.
  - Swaps are card-based (`Swap{at, kind, card}`): the favourite's step `at` is replaced
    by buying/selling that card if present; `swap_hit` records whether it executed, and
    unexecuted swaps are dropped.
  - `dup`: plan pairs that look identical under the planning seed are re-run on 2 more
    seeds; `dup = [checked, diverged]`.
  - Arena tables label ± as 95% (main) and one SE (paired).
  - Test `honest_choices_ignore_opponents_unseen_purchases`.
- **Fine vs coarse, honest (2026-12-21, measured, 20,000 lobbies,
  `versus_e1_fine_coarse.log`):** expert1 fine 2.139, expert1 coarse 2.444, curve 2.918;
  fine − coarse = **−0.330 ± 0.011** SE. Equal lobbies only; equal compute not measured.
  Fine stays the reference policy (my judgement).
- **Partner matrix (measured, 20,000 lobbies each, one entrant seat + fixed partner,
  `versus_matrix_partner_*.log`):** place of e1 seat / e3 seat: partner e1 2.361 / 2.387
  (e1 − e3 = −0.029 ± 0.012), partner e3 2.378 / 2.390 (−0.008 ± 0.012), partner gen4
  2.368 / 2.383 (−0.017 ± 0.012). Matching interaction (1+1 − 3+1) − (1+3 − 3+3) =
  −0.021 ± ~0.017: not significant. expert1 is a slightly better individual seat; the
  self-pair gap (−0.064) may partly be coordination between copies (weak evidence).
- Four-cell pilot (`examples/pilot`, src/pilot.rs, commit d75ed9f): swaps now cover
  spell targets, Refresh, Activate, Magnetize, hero powers and ending the turn early
  (`expert::sig`); the collector keeps Buy/Sell/Pass (`original_kind`). Engine turns are
  rounds (a first run with min_turn=15 meant round 15: `pilot_25.log`, discard). Decided
  positions (all candidates equal on batch A) are skipped.
- **Pilot result (2026-12-21, measured, `pilot_100.log`: 94 positions, rounds 8–12,
  expert1, |O| ≈ 16, |E| ≈ 32, A = A' = 8×8, B = 16×16; per-position paired, SE over
  positions):** R0 − N0 +0.001 ± 0.010; N1 − N0 +0.009 ± 0.009; R1 − R0 −0.008 ± 0.016;
  R1 − N1 −0.015 ± 0.020; N0 − F +0.009 ± 0.017; R1 − F +0.003 ± 0.016. Selection is
  unstable: the R pick is the same on A and A' in 21/94 (O) and 15/94 (E) positions,
  and the A' pick is no worse (R1' − R1 −0.014 ± 0.009). Picks outside O: R1 37/94
  (Magnetize 15, spell 6, end turn 6, Activate 4, hero powers 6), N1 55/94; swaps
  executed in 99% of B realizations.
  - Reading (my judgement): on random late self-play positions, which first decision is
    taken among these candidates is worth less than ~0.03 places (2 SE); 64 play-outs
    can't tell the candidates apart, so rollout selection there is noise, and neither
    the wider set nor rollouts beat the network or the fine bot. This does not explain
    the user's late-game edge: that may sit in specific positions (generator lines,
    multi-step plans) rather than one swapped step on an average position.
  - Next: pilot on the user's real late turns where they beat the bot (first point of
    divergence), and multi-step candidates (two changed steps / keep-generator lines).
- Next (discuss with Astra at this milestone):
  1. realturns with expert1.
  2. The four-cell pilot (N₀, N₁, R₀, R₁ on fresh seeds; 20–30 late positions, then ~100)
     and a "first point of divergence" log on the user's missed combos.
  3. An honest expert round (`expert collect branch=1 net=expert1.json`), train from
     expert1, judge with both arenas (self-pair and partner=curve).
- Discussion with Astra: `ai_communication/` (astra_001–004, claude_001–003).

## 9. How to work here effectively

- Measure every change in the arena before keeping it; report ±SE. Small effects
  (0.03 places) need 20k+ lobbies or two independent seeds.
- When the bot loses to the user on a real turn, run `turnpeek` on it. Comparing stats
  and actions shows the cause quickly (that is how the shop-buff bug, carry and effect
  worth were found).
- Each engine fix: write a test in `tests/`, rerun `validate` and `outcomes`, run the
  smoke lobbies, run the suite.
- Check card text in `sim/data/cards_bg.json` (`cards[id].text`) or a game's
  `summary.md` "Card reference"; BG cards change every patch.
- Long jobs: run them in the background with `nice`. `realturns` prints only at the end;
  `expert collect` writes its file only at the end.
