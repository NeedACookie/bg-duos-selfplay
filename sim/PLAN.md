# Self-play Battlegrounds lab: plan

The goal is a local Battlegrounds engine and a bot that improves by playing against itself,
finding strong builds, economy plans and positioning on its own. What it learns gets
written up as reports for coaching (see `docs/coach/`).

This is a long, multi-session project. This file is the source of truth for the design
and the progress; update the **Status** section at the end of every session.

## Principles

1. **Trust the engine first.** A bot trained in a wrong simulation learns wrong lessons
   with full confidence. Every card behaviour has a unit test. The combat engine is
   checked against real logged combats (`data/games/*/power.log.gz`) before any training
   result counts.
2. **Measure, don't feel.** Progress means rating gains of new versions against frozen
   older versions and the scripted baselines, over enough games to separate signal from
   luck. A single 8-player lobby gives a place of about ±2.3; telling 0.2 places apart
   needs about 1,000 games per side.
3. **Start small, grow the card pool.** A smaller pool that's right beats a full pool
   that's wrong. Tribes are added one at a time, each with tests.
4. **Card data comes from the client; behaviour is code.** Stats, tiers, keywords and
   pool flags are exported from the installed client (`tools/export_cards.py`). Effects
   are written by hand in the engine.

## Architecture

```
sim/
  PLAN.md                 this file
  tools/export_cards.py   client -> data/cards_bg.json (pool flags, stats, keywords, tags)
  data/cards_bg.json      generated (data/cards/<version>.json: every export kept)
  tools/extract_states.py data/games -> data/states/<game>.json (per-round lobby states, M7)
  engine/ (Rust crate)    game rules: state, shop, combat, card effects, seeded RNG
    src/cards/…           one module per tribe; effect hooks
    src/combat.rs         combat resolution
    src/shop.rs           shop phase: gold, pool, buy/sell/roll/freeze/level/triples
    src/game.rs           8-player lobby: pairing, damage, deaths, placement
    tests/                unit tests per card, plus replay tests from real logs
  bots/                   scripted baselines (Rust): curve bots, greedy, build-focused
  learn/ (Python+PyTorch) training: encode state, value/policy networks, self-play league
  reports/                what the bot learned: leveling curves, builds, economy, position
```

- **Speed target:** at least 2,000 full 8-player games a minute across 12 cores, so that
  millions of games fit into a day.
- **Python link:** the engine is exposed to Python through PyO3 (a `bgsim` module) for
  training.

## Learning design

- **Actions:**
  - Shop actions: buy slot, sell, play hand card to a position, reorder, refresh, freeze,
    tier up, hero power, end turn.
  - Choices: Discover and Timewarped picks.
  - Each turn is a sequence of actions; illegal actions are masked out.
- **Value estimate:** a network predicts the final place from (my state, a summary of
  opponents' boards, turn, health). The combat simulator also provides a short-term value:
  the chance of winning the next combat against the lobby's boards.
- **Policy:** search over candidate shop actions, scored by the combat simulator plus the
  learned value estimate (expert iteration / AlphaZero style). The network is trained to
  imitate what the search chooses and to predict final places. Search plus network get
  better together.
- **League:** a pool of frozen past versions plus the scripted bots. New versions train
  against the league to avoid forgetting and overfitting.
- **Rating:** TrueSkill or Elo over 8-player lobbies, plus average place against fixed
  benchmark lobbies.
- **Interpretable output:** after each generation, the per-turn stats of the policy:
  tier-up turns, refreshes per turn, build frequencies and win rates, gold efficiency,
  board-position patterns. These become reports in `reports/`.

## Duos is the primary target (decided 2026-12-17)

The user plays Duos, so the engine and the learner are built for Duos from the start. Solo
is the special case: one seat per team.
- **Lobby:** 4 teams × 2 seats.
  - Each seat has its own gold, tier, shop, hand and board.
  - Each team has one health pool of 30 and armor equal to the sum of its heroes' Duos armor.
- **Economy:** tier-up base costs 5/7/10/13/13 (verified from logs); the Duos pool
  (Duos-only cards and copy counts, see docs/coach/rules.md).
- **Passing:** 1 gold per card through the portal; a full hand puts the card in a hidden
  queue; golden cards can't be passed; Wanderer Cho makes one pass a turn free.
- **Combat:** team against team.
  - One warband fights first. The first fighter switches with 75% chance and never 3+ times
    in a row.
  - If the first warband dies, the partner's warband takes over.
  - A full wipe brings in the partner's minions for bonus damage.
  - Damage per combat is capped at 15 until two teams remain.
  - Opponents come in a fixed cycle (A → B → C).
- **Learning:**
  - Both seats of a team share one reward: the team's place.
  - Each seat sees its partner's board, hand size, gold and tier.
  - Carry/support roles, feeding and passing are not scripted; the bot has to discover them.
    Reports should show *whether and when* it learns to pass and to split roles.
- **Validation data:** the user's Duos logs, which also cover the takeover and bonus-damage
  rules. Combats are recorded per stage.

## Card pool roadmap

| Stage | Content |
|---|---|
| 0 | Neutral minions; no hero powers, no Timewarped, no spells |
| 1 | + Beasts + Undead: Deathrattle core (Macaw, Titus, Goldrinn, Catacomb Crasher) |
| 2 | + Mechs + Demons: Divine Shield/Magnetic, shop consumption, health as a resource |
| 3 | Tavern spells (bounties, invocations), simple hero powers |
| 4 | Remaining tribes, Timewarped Tavern, more heroes |
| 5 | (moved) Duos rules are part of stages 0–1; Duos-only cards come in with their tribes |

## Milestones (each has a test that proves it's done)

| ID | Milestone | Done when |
|---|---|---|
| M1 | Card export and engine skeleton | `cargo test` passes; cards load |
| M2 | Combat core | Keyword and per-card tests pass; logged combats reproduced |
| M3 | Shop phase and full Duos lobby (4×2) plus solo | A random-bot game runs to the end; invariants hold (pool counts, gold, team health) |
| M4 | Scripted baselines and the rating harness | Curve bot clearly beats random; ratings stable |
| M5 | Search bot with the combat simulator as value | Beats the scripted bots |
| M6 | Learned value/policy and self-play league | Each generation beats the previous one; ratings rise |
| M7 | Reports | Learned curves and builds written to `reports/` |
| M8+ | Card pool growth (stages 2–5) | Repeat M2 → M7 per stage |

## Patch workflow (decided 2026-12-19)

The user wants the engine to keep up with patches and new seasons: cards updated, removed
or added. What follows a patch by itself and what needs work:

| Changes with the export (no code) | Needs code |
|---|---|
| stats, tiers, costs, tribes, keywords | a new card's effect |
| pool flags: minions, Tavern spells, Timewarped, Trinkets (BACON_TRINKET), draftable heroes | a card whose rule text changed |
| numbers in card text (`{0}`…, read via `CardDef::num`) | a new mechanic (a new season) |

Steps after a patch:
1. `.venv/bin/python sim/tools/export_cards.py`. It keeps each client version in
   `data/cards/<version>.json`, including the previous one.
2. `cargo run --release --bin patch` writes `data/patches/<old>_to_<new>.md`:
   - new lobby cards without code (a minion plays as stats + keywords until coded; a
     spell, Timewarped card, Trinket or hero isn't offered);
   - cards gone from the lobby;
   - **text changed** on cards with code (the code may be wrong now);
   - number-only changes (automatic);
   - card ids in the code that the export no longer has.
3. `cargo test --release`: `tests/patch.rs` checks the card ids in the code against the
   export, and the Trinket table against the pool flags.
4. Code the flagged cards, most played first. Then validate against games played on
   the new patch.
5. Keep training from the last network. Card inputs are matched by card id
   (`Mlp::remap_sparse`, `features::fit_network`): new cards start at zero, removed ones
   are dropped, the rest keep their weights.
- Limits:
  - Quests, Rewards, Dark Gifts and Buddies have no known pool tag, so their tables in
    the code are the pool.
  - A changed number that the code hard-codes, instead of reading `num()`, is missed
    unless the text changed too.

## Known limits

- Lessons transfer to real Battlegrounds only as far as the card pool and rules match.
  General principles (economy, curves, tempo against greed, positioning) should transfer;
  specific builds only when the pool is complete.
- Every patch changes cards, so the card data and the affected effects need updating each
  patch (see Patch workflow).
- Undocumented combat details (Start of Combat ordering, Deathrattle ordering, summon
  positions) are settled by the replay tests against real logs.

## Status

- 2026-12-17: plan written. Hardware: M4 Pro, 12 cores, 24 GB; Rust installed; PyTorch
  not yet installed. The client marks 280 pool minions (T1 22, T2 38, T3 51, T4 65, T5 58,
  T6 33, T7 13; about 24–25 per tribe plus 33 with no tribe). Starting M1.
- 2026-12-17: **M1 done.**
  - `tools/export_cards.py` writes 6,204 BG cards (281 pool minions, 76 pool spells,
    28 Duos-only) with named tags; it uses the `hearthstone` package in .venv for tag names.
  - Rust crate `engine/` (`bgsim`):
    - card loading, keyword bits, seeded xoshiro RNG;
    - combat: attack order and pointer, Taunt/Stealth targeting, Divine Shield, Windfury and
      Mega Windfury, Poisonous/Venomous, Cleave, Resilient, Deathrattles ×Titus, Reborn,
      board limit with excess count, damage formula;
    - first effects: token summoners (Bonehead, Manasaber, Sewer Rat, Imprisoner),
      Monstrous Macaw Rally, Titus, Scarlet Skull, Unholy Ritual attachment.
  - 10 tests pass. Speed: 4.7 µs per 7v7 combat, 214k/s on one core.
  - **M2 next:**
    1. `tools/extract_combats.py`: from power.log.gz, per combat: entity-level starting
       boards (stats, keywords, attached enchantments), first attacker, (attacker, defender)
       entity sequence, survivors, damage.
    2. A Rust "forced replay" test that applies the logged targets and compares the state
       after each attack. Settles the order of simultaneous deaths and Deathrattles (assumed
       for now: attacking side first, left to right), summon positions, and the pointer after
       a death.
    3. Start of Combat and Avenge hooks. Damage caps (the log has
       `TB_BaconShop_UpdateDmgCap`; read the values from the GameEntity tags).
  - Validation data is scarce (one Duos game, 6 rounds). Solo games give cleaner combats.
- 2026-12-17 (later): switched to **Duos first**.
  - The importer now joins reconnect segments: same server game id from GotoGameServe,
    `reconnecting=True`.
  - The 16:01 Marin game was split across 3 logs; it's now one complete game (2nd, 13
    rounds).
  - Duos tier-up costs verified: 5/7/10/13/13.
  - Duos games in the archive: 16:01 (Marin, 2nd), 16:36 (Patches, 2nd), and 10:06
    (Tras'tath, incomplete). Passes per game: 3 and 2.
- 2026-12-17 (M2 session): **combat validation against the logs.**
  - Workflow:
    `.venv/bin/python sim/tools/extract_combats.py`, then
    `cd sim/engine && cargo run --release --bin validate [-- --verbose]`
    (`ORDER=1` prints attack-order misses).
  - The validator forces each logged attack and compares both boards after it. It re-syncs
    to the log each step and reports differences per card (+ only in log, − only in
    engine, ~ stats).
  - Results on 3 Duos games (82 stages, 615 minion attacks):
    - first attacker 49/49;
    - attack pointer 596/602;
    - boards exact after 552/615 steps (89.8%, up from 66%).
  - Facts learned from the logs (now in the engine):
    - **"This game" tribe bonuses** are player enchantments:
      - `BG25_011pe` NUM_1 = Undead Attack;
      - `BG34_Giant_362pe` NUM_1/2 = Beast stats (Goldrinn's Blessing; Goldrinn's
        Deathrattle adds to it).
      - Every combat summon of that tribe gets them, including Reborn copies.
    - **Card counters** are TAG_SCRIPT_DATA_NUM_1..4 on the entity (U'cha's Monkey,
      Sergeant, Arid Atrocity's Golem). Thundering Abomination's excess bonus is
      NUM_3/NUM_4, 3x the normal gain.
    - **Avenge:** SCORE_VALUE_1 = threshold, SCORE_VALUE_2 = progress, on minions and on
      hero powers.
    - **Deathrattles × Titus** repeat in place: A, A, B, B. Attached Deathrattles (Unholy
      Ritual, Golemancy) come after the card's own.
    - Golden Bonehead/Manasaber summon **four normal** tokens, not golden ones.
    - Underrot Tentacles get **+** the Infestor's Attack (1 + Attack).
    - Onyxia's Whelp appears in the slot of the death that completed the Avenge and attacks
      immediately, outside the attack rotation.
    - **Duos:** a warband that survives into the next stage keeps its attack pointer.
    - After the attacker dies, the pointer goes just right of its last surviving left
      neighbour, so tokens from its slot attack next.
    - Teron's Rapid Reanimation copy waits in SETASIDE (CREATOR_DBID 98728) and returns once
      there's space, with tribe bonuses.
  - New effects:
    - Goldrinn, Cord Puller, Sewer Lord, Underrot Infestor, U'cha, Arid Atrocity,
      Timewarped Sergeant;
    - Thundering Abomination, Catacomb Crasher, Saronite Colossus, Timewarped Tamuzo;
    - Merciless Warden (Avenge), Broodmother hero power, Golemancy, Rapid Reanimation.
    - Engine hooks: `summon()`, `on_summon`, `on_excess`, Avenge, "attacks immediately"
      queue.
  - Speed: 3.1 µs per combat on the mixed test board, about 320k/s on one core
    (`cargo run --release --example bench`). Allocation-free targeting and a
    death-check fast path brought it down from 23 µs.
  - **Remaining mismatches (long tail):**
    - the Deity mechanic: `BG_OldGod` in the SECRET zone, NUM_2/3 = stats, NUM_4 =
      Aberration deaths needed. Its "split stats" and progress aren't understood yet.
    - attack-doubling effects (e.g. ×2 Attack mid-combat);
    - minions arriving from hand or the teammate;
    - a Risen Rider copy in round 1 (unknown hero effect);
    - Tamuzo's doubling shows one block late in the log (the engine is right);
    - Start of Combat effects aren't modelled yet: the validator starts after them.
  - **M2 still open:** see the next entry.
- 2026-12-17 (M2, Start of Combat and damage caps):
  - **Damage cap (fact, from logs):**
    - Duos sets GameEntity `BACON_COMBAT_DAMAGE_CAP`=15 on turn 1.
    - It sets `BACON_COMBAT_DAMAGE_CAP_ENABLED`=0 when two teams remain.
    - In the engine: `Combat::damage_cap`; `damage_from` applies it.
    - The extractor stores `cap`, `result` and `damage_taken` per stage.
    - Validator: damage taken on all 12 logged losses = winner tier + Σ surviving minion
      tiers, capped. "Damage dealt" in Duos summaries isn't reliable.
  - **Start of Combat (from logs):**
    - It's the top-level TRIGGER blocks by combat minions/hero powers before the first
      ATTACK. There's no START_OF_COMBAT trigger keyword.
    - The extractor snapshots both boards at the first such trigger of a Start of Combat card
      (`soc.pre`) and records the trigger order.
    - Observed order: hero powers before minions.
    - Engine `start_of_combat(first)`: hero powers (first attacker's side first), then
      minions, first attacker's side left to right, then the other side. Deaths resolve after
      each effect. The minion order between sides is **assumed**; one data point so far.
    - Implemented:
      - Mantid Queen (Bonus Keywords: Taunt, Divine Shield, Reborn, Windfury, Venomous,
        Resilient; picks one the minion lacks: assumption);
      - Humming Bird (`all_atk` aura, also for later summons); Electric Synthesizer; Amber
        Guardian; Boom-in-a-Box; Fire-forged Evoker;
      - Teron's Rapid Reanimation (target marked by enchantment `BG25_HERO_103pe`);
        Embrace Your Rage;
      - Driftaway Djinni ("gains a Bonus Keyword" trigger; golden = twice).
    - Validator Start of Combat check: 2/6 stages exact. The misses:
      - random Mantid keywords;
      - Teron copy stats, which depend on each minion's own share of the Beast bonus
        (`BG34_Giant_362e2` values, not extracted);
      - the opponent's Teron target, which isn't visible;
      - Sandy, which needs the teammate's board.
    - First-attacker rule judged on boards before Start of Combat: 1/1. Not enough data to
      tell whether it's decided before or after it.
    - The Deity (`BG_OldGod`) trigger fires before the combat boards exist, so it doesn't
      show up as a Start of Combat trigger.
  - Not done: Stitched Salvager, Costume Enthusiast, Choral Mrrrglr, Flighty Scout (need
    the hand), Runic Arcanist (spells), Sandy (needs the teammate's board).
  - 14 tests pass.
  - Benchmarks are noisy while Hearthstone runs: the same binary gives 3.2 or 15 µs per
    combat depending on which core it lands on. Best case is unchanged, ~3.2 µs.
  - **Next:**
    1. Full-combat outcome check: simulate each logged combat from its starting boards
       with many seeds; compare win/tie/loss frequencies and damage with the logged result.
    2. Deity/C'Thun.
    3. Then M3: shop phase, Duos lobby.
- **2026-12-17, full-combat outcome check** (`cargo run --release --bin outcomes [seeds]`):
  - What it does: simulates each logged round (all Duos stages chained) from its starting
    boards over many seeds. It compares the win/tie/loss odds and the damage with the result
    taken from the log. `DEBUG="<game> <round>"` traces the stages for seeds below 3.
  - Shared log types and converters moved to `src/logdata.rs`; validate and outcomes both
    use it.
  - Result (32 rounds, 31 with known odds):
    - mean P(logged result) = 0.926; log-loss 0.135 (a coin flip is 0.693);
    - 0 surprises (logged result under 5%);
    - calibration: wins 18.0 expected vs 17 actual; losses 10.4 vs 12;
    - exact damage on 58% of the 12 losses.
  - Rules learned (measured):
    - Duos stages: the side with more minions attacks first (ties random); the surviving
      warband keeps its attack pointer.
    - Partner join: if the winning team's partner never fought, the partner's minions join
      the final hero hit, filling up to 7, and their tiers add to the damage. 5 of 6 cases;
      16:01 r1 is the exception.
    - Damage = hero tier + Σ surviving tiers, capped (`BACON_COMBAT_DAMAGE_CAP`).
  - Fixes:
    - The hsbg archive results are wrong for 10-06-07 r1 and r2 (tie, not win) and for
      16-01-26 r8 (a 9-damage loss, not a win). The outcome tool uses the log instead: the
      first `DAMAGE_DEALT_TO_HERO_LAST_TURN`, else the closing hero attack. The hsbg Duos
      parser fix is still TODO.
    - Hidden Teron copies (no card id until revealed) are now found by CREATOR_DBID after
      parsing.
    - Stages with Start of Combat effects the engine doesn't support (e.g. Sandy) start
      from the boards after Start of Combat.
  - Known gaps:
    - 16:01 r1: Akazamzarak Secrets are missing (an extra Risen Rider copy), so the odds
      are unknown.
    - 16:36 r15: damage 30 vs 11. The boards have 11,000+ stats, keywords granted
      mid-combat (Macaw gains Windfury and Reborn) and Health gains in stage 2 that the
      engine misses.
    - 16:01 r4 (12.5% for the logged loss) and 16:36 r9 (26.5%).
    - Deity/C'Thun; damage-doubling effects; minions coming from the hand or the teammate.
  - **Next:**
    1. Deity/C'Thun and Akazamzarak Secrets.
    2. Fix the hsbg Duos result/damage parser and record passes (DECK_ACTION).
    3. M3: shop phase, Duos lobby.
- **2026-12-17, Deities and Akazamzarak Secrets:**
  - Extractor: each attack and Start of Combat snapshot has `sec` per side. That is
    every spell in the SECRET zone: Deity `BG_OldGod` with NUM_1..4 = deaths left / god
    Attack / god Health / threshold, `god` = the evolution card id; plus Secrets. Hidden
    opponent Secrets get their card id after parsing.
  - Log facts (measured):
    - Every warband has its own Deity; its progress carries across Duos stages with the
      warband.
    - Thresholds: 3 (N'Zoth, 16:01) and 4 (C'Thun, 16:36).
    - The god is summoned in the slot of the Aberration whose death completed it; that
      minion's Reborn copy goes to its right.
    - C'Thun's stats split, rounded down, among all other minions *after* the Reborn copy
      is back (164/155 over 6 → +27/+25).
    - Pack Tactics: 3/3 copy just right of the attacked minion. It keeps its keywords and
      gets the tribe bonus.
    - Venomstrike: Cobra (`BG_EX1_170`) at the far right.
    - Neither Secret triggers on a full board (it stays).
    - The Deity counter can update a step late in the log (16:36 r5: one death showed as
      two increments), so single-step checks there can mismatch; whole-combat runs are
      fine.
  - Engine:
    - `Deity {god, left, atk, hp, awake}` on `Side`.
    - C'Thun split (deferred to the end of the death pass); N'Zoth (Taunt; Deathrattle:
      back to sleep, reawakens after {1} deaths); Y'Shaarj (Deathrattle: first {1} dead
      Aberrations with max stats). Deities don't count toward a Deity.
    - Deity buffers: Drifting Sacrifice, Erupting Eyestalk, Vindictive Preacher; The
      Shadow of Doubt with Sickly Ooze's Rally (a card to hand; the hand isn't modelled,
      assumed not full).
    - Secrets (`effects::Secret`): Pack Tactics (+Better), Splitting Image, Venomstrike
      (+Better), Snake Trap, Autodefense Matrix (Better = normal), Avenge, Redemption
      (+Better), Reckoning. Ignored: Effigy, Hand of Salvation, Ice Block, Competitive
      Spirit.
  - Results:
    - validate: steps exact 560/615 (was 552); attack order 596/602; damage 12/12.
    - outcomes: all 32 rounds known (16:01 r1 fixed); mean P(logged) 0.977 (was 0.926);
      log-loss 0.028 (was 0.135); 0 surprises; calibration wins 16.5 vs 17, losses 13.0
      vs 13; exact damage 62% of 13 losses.
    - 18 tests; ~3.2 µs per combat.
  - Gaps:
    - 16:36 r15 damage (30 vs 11).
    - Small extra +1/+1 on C'Thun shares in 16:36 r9 (source unknown).
    - Plants and Faceless Necromancer's granted Reborn.
    - Golden gods; Effigy/Hand of Salvation.
  - **Next:**
    1. Fix the hsbg Duos result/damage parser and record passes (DECK_ACTION).
    2. M3: shop phase, Duos lobby.
- **2026-12-17, hsbg Duos results and passes:**
  - Duos round results now come from the log: the first DAMAGE_DEALT_TO_HERO_LAST_TURN on
    our player → loss; else the closing hero attack; else tie. This fixed 10:06 r1/r2 (tie)
    and 16:01 r8 (9-damage loss) and dropped spurious "damage dealt" on 4 losses; the other
    rounds are unchanged. The archive and the log now agree on all 32 rounds.
  - Passes are recorded as actions: `pass` (DECK_ACTION, 1 gold) and `received_pass` (tag
    4784=1). 7 made and 3 received across the 3 games; they appear in summary.md.
  - Tag tools: `export_tag_names.py` (HearthSim names) and `guess_tags.py`
    (→ data/tag_meanings.md).
  - **Next:** M3, the shop phase and Duos lobby (passing is now visible as data for
    the Duos model).
- **2026-12-17, M3 done: shop phase and full lobby (Duos 4×2 and solo 8×1):**
  - `src/shop.rs`:
    - Pool: copies 15/15/13/11/9/7/5; Duos-only cards only in Duos; 5 random tribes
      (measured: shops showed single-tribe minions of exactly 5 tribes; dual-tribe cards
      come in if either tribe is in).
    - Seat economy: gold 3+turn up to 10; buy 3, sell 1, refresh 1, freeze; tier-up
      5/7/8/11/11 solo, 5/7/10/13/13 Duos, −1 per turn; shop size 3/4/4/5/5/6.
    - Hand 10, board 7. Triples become a golden in hand (base golden stats plus the
      copies' buffs) with a Triple Reward: Discover one of 3 minions from tier+1 when it
      is played.
    - Passing: 1 gold, goldens can't be passed, a full hand queues the card.
    - Actions: Buy, Sell, Play(pos), Move, Refresh, Freeze, TierUp, Pass, Discover,
      EndTurn; `legal()` masks illegal ones.
  - `src/game.rs`:
    - `Game` runs turns: recruit for every living seat, then pairings and combats.
    - Duos pairing cycles through the 3 pairings of 4 teams; solo is random, avoiding a
      repeat of last turn's opponent. Odd counts fight the ghost of the latest eliminated
      team.
    - `team_combat` chains the warbands: the surviving enemy keeps its pointer, the
      partner joins the final hit up to 7, damage is capped at 15 until 2 teams remain.
      The first warband switches 75% of the time and never fights first 3 times in a row.
    - Team health 30 (armor 0: heroes aren't modelled). Eliminations are placed by
      health, and the dead team's cards go back to the pool.
    - `check()` tests the invariants: pool conservation (pool + shops + hands + boards +
      queues + Discover offers = initial), gold 0..100, hand ≤ 10, board ≤ 7, tier 1–6,
      dead teams at ≤ 0 health.
  - `src/bots.rs`: `RandomBot` picks a random action kind, then a random action of that
    kind. `game::Bot` is the trait future bots implement.
  - Tests (`tests/lobby.rs`):
    - 40 Duos and 40 solo random games run to the end with `check()` before every
      action; health only falls; places are 1..n.
    - The Duos cap holds while more than 2 teams are alive.
    - Economy numbers; triple + reward + selling a golden returns 3 copies.
    - 23 tests in total.
  - Speed (`cargo run --release --example lobby [-- solo]`): random-bot Duos games
    ~545k/min on one core (15 turns, 28 combats per game); solo ~450k/min. Far above the
    2,000/min target, but random boards are small. Smarter bots will be slower.
  - Not modelled yet:
    - shop-phase card effects (Battlecries, end of turn, …), Tavern spells, hero powers
      and armor, Timewarped Tavern, trinkets, quests;
    - the real solo pairing algorithm (approximated);
    - Duos green-arrow triples (a teammate's minion completing your triple).
    - Minions are vanilla in the shop but keep their combat effects.
  - **Next (M4):**
    1. Scripted baselines (curve bot: buy, tier up on a schedule, play best stats;
       tribe-focused bot).
    2. A rating harness (average place and TrueSkill over many lobbies) showing the
       curve bot clearly beats random.
    3. Then shop effects for the most common tier 1–3 minions.
- **2026-12-17, M4 done: scripted baselines and the rating harness:**
  - `bots::CurveBot { schedule, tribe_focus }`:
    - It tiers up from the scheduled turn (default 2-5-7-9-11, from
      docs/coach/fundamentals.md); plays its best hand card; on a full board sells the
      weakest minion for a better one.
    - It buys the best value (stats + keyword bonuses, my judgement) with a bonus for
      triple pieces; refreshes while 3 gold stays for a buy; freezes a strong
      unaffordable shop.
    - Duos: it passes a card that completes the partner's triple.
    - `tribe_focus` values its most collected tribe 1.5×.
  - `rating::arena`: parallel lobbies (deterministic per seed, independent of thread
    count). Reports mean place ±95%, 1st %, and a multiplayer Elo (pairwise per lobby,
    K = 16/(teams−1)) with the halfway value as a stability check. `examples/arena.rs`
    prints the table.
  - Results (20,000 lobbies each; ~2.5M games/min on 12 threads):

    | bot | Duos mean place (of 4) | solo mean place (of 8) |
    |---|---|---|
    | curve 2-5-7-9-11 | 1.83 ± 0.01 | 3.19 ± 0.02 |
    | curve + tribe | 2.04 | 3.53 |
    | slow 3-6-8-10-12 | 2.12 | 3.55 |
    | fast 2-4-6-8-10 | 2.50 | 4.62 |
    | random | 4.00 | 7.61 |

    - Scripted bots' Elo moves ≤ ~80 between halfway and the end; random's keeps falling
      because it never wins (Elo is unbounded for a bot that always loses).
    - Caution: these rankings hold only in this engine (vanilla shop, no hero powers,
      spells or armor). They are not coaching advice yet.
  - Tests (`tests/baselines.rs`): curve-bot games keep the invariants and never choose
    illegal actions; curve beats random by > 0.5 places beyond the intervals in Duos and
    solo (Elo gap > 200); arena results are identical on 1 and 7 threads. 26 tests in
    total.
  - **Next:**
    1. Shop-phase effects for the common tier 1–3 minions (Battlecries, end of turn,
       "whenever you buy/sell"); without them tribal builds can't exist and the
       baselines measure only stats and curves.
    2. Then M5: a search bot that uses the combat simulator as its value.
- **2026-12-18, shop-phase effects for tier 1–3 minions:**
  - New `shopfx.rs`: a `Sfx` per card (golden cards inherit their base's; separate from
    the combat `Fx`, so a card can have both). Hooks: Battlecry / "after you play"
    (`played`), "when you sell" (`sold`), end of turn (on `EndTurn`, also when a turn is
    forced to end), start of turn, "a card is added to your hand" (`give`), and Duos
    passing. Cross-seat effects come back as `ToPartner` events that `Game` delivers
    (cards, Passes, gold into the teammate's `bank`, Attack).
  - New action `Magnetize(hand, board)`: stats and keywords merge onto a Mech (Prosthetic
    Hand also onto Undead). The magnet rides along as `Attached::Magnet` (its shop effect
    keeps working; a Deathrattle magnet resolves in combat), and its card goes back to the
    pool.
  - Cards (31): Bubble Gunner, Dune Dweller, Alleycat, Nerubian Deathswarmer, Electric
    Synthesizer (Battlecry), Friendly Saloonkeeper, Wrath Weaver, Mechagnome Interpreter,
    Ancestral Automaton, Patron Gatherer, Lullabot, Emerald Proto-Whelp, Surfing Sylvar,
    Doting Dracthyr, Bottom Feeder, Ambitious Cannoneer, Scarlet Survivor, Accord-o-Tron,
    Plunder Pal, Zoatroid, Tad, Sellemental, Patient Scout, Fire/Snow Baller, Gathering
    Stormer, Jumping Jack, Peggy Sturdybone, Wanderer Cho, Puddle Prancer, Passenger.
    In combat, Auto Assembler's Deathrattle (golden Automaton) was added.
  - "This game" bonuses live in `Seat.fx`. Combat gets them through `game::Warband`
    (replaces the old `(board, tier)` pair): board Undead include Deathswarmer's Attack,
    and `bonus.undead_atk` covers Undead summoned in combat.
  - Assumptions (not measured; listed in shopfx.rs): shop self-damage can't take a team
    below 1; Ballers improve by +1 per Baller sold; Patron Gatherer gives
    +nums[1]/+nums[0]; Tad draws a Murloc of your tier or lower; Tavern Coins are plain
    gold.
  - Not modelled: Tavern spells and everything that makes them (Blood Gems, Bananas,
    Fortify, Lockboxes, Fodder…), cost changes, Activate, Choose One, targeted
    Battlecries, the Deity in the shop (Joyous).
  - Bug found by the Duos lobby run: a Bottom Feeder gift could complete a triple and pull
    board minions out mid-loop. Fixed (gifts are handed out after the loop), with a
    regression test that fails without the fix.
  - Checks: combat validation unchanged (91.1% steps, attack order 596/602); outcome
    check unchanged (0.977, log-loss 0.028). 39 tests pass (`tests/shopfx.rs`: 13).
    Lobby: about 511k Duos games/min on one core.
  - Arena after the change (20,000 lobbies; the bots don't value the effects yet, so this
    measures the environment, not strategy):

    | bot | Duos | solo |
    |---|---|---|
    | curve 2-5-7-9-11 | 1.91 ± 0.01 | 3.30 ± 0.02 |
    | slow 3-6-8-10-12 | 1.93 | 3.28 |
    | curve + tribe | 2.01 | 3.50 |
    | fast 2-4-6-8-10 | 2.64 | 4.82 |
    | random | 4.00 | 7.60 |

    The slow curve caught up (measured). Why is my guess, not yet tested: the economy
    cards (Accord-o-Tron, Plunder Pal, Ballers) and end-of-turn growth may reward
    staying on low tiers longer.
  - **Next:** M5, a search bot that uses the combat simulator as its value. It can
    score shop effects by simulating, rather than by the hand-made value function.
- **2026-12-18, M5 done: search bot with the engine as its value:**
  - `search::SearchBot`: at the start of each of its turns it plays 6 candidate turn plans
    (`CurveBot` with `TierRule::{Schedule, Rush, Hold}` × tribe focus) on copies of the
    game. Plans that act identically are scored once. For each distinct plan it finishes
    the game `rollouts` times with the standard curve bot playing every seat (its own
    later turns too) and averages its team's final place. It follows the best plan.
    The rollouts reuse the same seeds across plans (common random numbers).
  - Each rollout costs about 35 µs. 32 rollouts: about 60 s for 1,000 Duos lobbies on
    12 threads.
  - Engine changes: `Game` is `Clone`; `play_turn` is split into `begin_turn` /
    `recruit(seat, bot)` / `end_turn` (so a rollout can resume mid-turn); `waiting_seats`;
    `finish` is public. `CurveBot::new` and `tier_rule`.
  - Results (`cargo run --release --example search [-- solo] [lobbies] [rollouts]`;
    4,000 Duos / 2,000 solo lobbies, 32 rollouts; one entrant per team in rotation):

    | bot | Duos mean place (of 4) | 1st % | solo mean place (of 8) | 1st % |
    |---|---|---|---|---|
    | search | 1.86 ± 0.03 | 52.7% | 3.54 ± 0.07 | 27.6% |
    | slow 3-6-8-10-12 | 2.61 | 16.4% | 4.66 | 8.6% |
    | curve 2-5-7-9-11 | 2.70 | 17.7% | 4.83 | 7.6% |
    | curve + tribe | 2.83 | 13.2% | 4.97 | 6.2% |

  - What it chose (measured, 100 Duos games, one search team against 3 curve teams):
    mostly the schedule, but it skips the scheduled tier-up often on turn 5 (34%) and
    turn 7 (38%); it almost never rushes a tier. Valid only inside this engine and
    against curve bots, so not coaching advice yet.
  - Limits:
    - Rollouts see hidden information (opponents' hands, the pool).
    - Opponents in the rollouts are curve bots.
    - The plans only vary tiering and tribe focus. Buying, selling, positioning and
      passing come from the curve bot.
    - The "gain vs schedule" column of the example is biased upward, because the best of
      several noisy estimates looks better than it is.
  - Tests (`tests/search.rs`):
    - The search beats every scripted bot beyond the 95% intervals (300 Duos / 150 solo
      lobbies, 8 rollouts).
    - The real turn replays exactly the plan simulated on the copy.

    41 tests in total.
  - **Next (M6):**
    1. Encode the state, and generate training data from search games: state → rollout
       mean place, plus the chosen plan.
    2. Train a value network (PyTorch over a PyO3 `bgsim` module, or a small Rust MLP
       first). Use it to cut rollouts and to judge finer plans (buy/sell/position/pass
       choices).
    3. A league of frozen versions.
- **2026-12-18, M6 (first version): learned value network and self-play league:**
  - Everything is in Rust; there's no ML framework or PyTorch.
    - `nn.rs`: a hand-written MLP (ReLU, sigmoid output, MSE, Adam, minibatch gradients
      on threads, input normalisation, JSON save/load).
    - `features.rs`: 68 features of a team's state after its recruit turn:
      - own and teammate's tier, gold, board stats, keywords, tribes, hand;
      - team health, health rank, turn, opponents' board values and health;
      - the win rate of 2 sims against each opponent team's current boards (seeded by
        turn and seat, so plans compare on the same combats).
      - Opponents' hands and the pool are not used.
    - `value.rs`:
      - `ValueBot` plays every plan on a copy of the game and asks the network for the
        expected final place; it follows the best plan (`eps` = random plan).
      - Plans are curve-bot variants: `TierRule` × tribe focus × refresh on/off × board
        order (`Order::{Keep, StrongFirst, StrongLast}`) × Duos `feed`. That's 72 in
        Duos and 36 in solo.
      - `self_play` records (features, team's final place) on threads, deterministically.
  - `bin/league.rs` runs the generations:
    - Gen 0 learns from random-plan games.
    - Gen k+1 learns from 10,000 games: 70% of teams play gen k (10% exploration), 15%
      an older generation, 15% the curve bot.
    - Training uses the last two generations' data, warm-started from the previous net.
    - Each new generation is rated in 3,000 lobbies against the previous one and the
      scripted bots. At the end all generations play together.
    - Output: `data/league/duos/gen*.json` and `log.md`.
    - About 25 min for 7 generations.
  - Speed: arena and self-play now hand out lobbies from a shared counter, and plan
    states are encoded only for plans with distinct actions. That made self-play about
    20× faster.
  - Results, Duos (measured, inside this engine):

    | generation | held-out R² | vs previous gen (mean place, ± ~0.03) | vs curve bot |
    |---|---|---|---|
    | 0 | 0.29 | — | 1.75 vs 2.97 |
    | 1 | 0.34 | **1.73 vs 1.96** | 3.23 |
    | 2 | 0.37 | **1.68 vs 1.87** | 3.31 |
    | 3 | 0.39 | **1.72 vs 1.77** | 3.35 |
    | 4 | 0.39 | 1.75 vs 1.72 (level) | 3.34 |
    | 5 | 0.39 | 1.74 vs 1.74 (level) | 3.34 |
    | 6 | 0.39 | 1.74 vs 1.73 (level) | 3.35 |

    - All generations together (3,000 teams each): gen 6 2.10, gen 5 2.27, gen 2 2.29,
      gen 4 2.36, gen 1 2.36, gen 3 2.41, gen 0 2.60, curve 3.60. The newest is the
      strongest, but the order is not monotonic (gen 3 beat gen 2 head to head, yet did
      worse in the mixed field).
  - So the M6 test is **partly met**:
    - Generations 1–3 each beat their predecessor and the ratings rose; then it
      plateaued.
    - My reading: the limit is the plan space, not the network. It can only choose among
      72 scripted turn macros, and R² stopped rising at 0.39.
  - What the learned bots chose (measured; greedy choices plus 10% exploration):
    - Hold (skip a scheduled tier-up) rose from 20% to about 30% of turns, and Schedule
      fell from 36% to about 17%.
    - Feeding the partner rose to about 15% of turns (Hold+feed and Schedule+feed).
    - Board order and no-refresh are rarely chosen.
    - This agrees with M5's search (skip some scheduled tier-ups).
  - Tests (`tests/value.rs`, 4):
    - the MLP learns an XOR-like function and round-trips through JSON;
    - features have a fixed length and are finite;
    - value bots play legal games, record labelled samples, and are thread-count
      deterministic;
    - a network trained on 300 random-plan games beats the variance on unseen games.

    45 tests in total.
  - Note: at the end of the session the machine ran about 5× slower than usual
    (Hearthstone open; the combat bench took 18 µs vs 3.2 µs), so the session's timings
    are rough.
  - **Next (M6, part 2: break the plateau):**
    1. Finer choices: score single actions or short action sequences with the value
       network (which minion to buy, sell, where to place it, what to pass), instead of
       picking whole scripted macros.
    2. Better targets: TD(λ) or n-step bootstrapped targets instead of the noisy final
       place; more training data per generation.
    3. A solo league run (`-- solo`); a search bot with value-network leaves (M5 + M6).
- **2026-12-18, M6 part 2: the network judges single Buy / Sell / Pass choices:**
  - `ValueBot.fine`: the turn's plan still sets tiering, refreshing and board order.
    - At every decision the bot also tries each legal Buy, Sell and Pass on a copy. The
      plan finishes the turn, and the network rates the end-of-turn state.
    - It takes the best; the plan's own next action wins ties.
    - Discover picks and exploration turns follow the plan.
    - Samples are the turn's real end state (test: recorded = actual, every turn).
    - `examples/fine.rs` compares fine and coarse mode with one network.
    - `league -- fine from=<net>` runs a league that starts from a network (output in
      `data/league/duos_fine/`).
  - Same network (coarse gen 6), fine vs coarse (3,000 Duos lobbies, measured): **1.65 ±
    0.03 vs 2.36**; curve 3.49.
    - Fine mode overrode the plan in about 22% of decisions: a sell 9.8%, a pass 8.4%, a
      buy 4.0%.
  - Fine league from gen 6 (10,000 games per generation; about 8 min per generation):

    | gen | held-out R² | vs previous gen (± ~0.03) | coarse gen 6 | curve |
    |---|---|---|---|---|
    | 1 | 0.34 | **1.34 vs 1.93** | 2.36 | 3.52 |
    | 2 | 0.36 | 1.50 vs 1.52 (level) | 2.49 | 3.55 |
    | 3 | 0.38 | **1.48 vs 1.53** | 2.54 | 3.52 |
    | 4 | 0.37 | 1.50 vs 1.51 (level) | 2.52 | 3.55 |

    - All together: fine gen 4 1.97, gen 1 2.13, gen 2 2.14, gen 3 2.21, gen 0 2.70,
      curve 3.83.
  - Reading:
    - Single choices were the bottleneck. Judging them with the same network gained
      0.7 places; retraining on such games gained about 0.6 more against gen 0.
    - After that it plateaus again, with R² about 0.37. The newest generation is still
      the strongest in the mixed field.
  - Duos play choices (measured): Hold about 30% of turns; feeding the partner (plan
    `feed`) 13–17% in some generations; fine-mode passes on 8% of decisions.
  - 46 tests.
  - **Next:**
    1. Log *which* buys/sells/passes fine mode prefers (for M7 reports and coaching).
    2. Bootstrapped (TD / n-step) targets and a bigger network to raise R².
    3. Let the network also pick Discover options and board positions.
    4. A solo fine league.
- **2026-12-18, M6 part 3: which buys, sells and passes fine mode prefers, and whether
  they pay off:**
  - `ValueBot.choice_log` (`FineChoice`: turn, tier, gold, board size, the plan's action and
    card, the chosen action and card, the network's predicted gain in places) logs every
    fine decision that involves a Buy / Sell / Pass. Test `fine_mode_logs_its_card_choices`.
  - `cargo run --release --example choices -- [solo] [lobbies=400] [net=path] [verify=N]`
    writes `data/league/<mode>_fine/choices.md`. It contains overrides by phase, which action
    replaced which, shift per tribe, buy swaps, cards bought/sold/passed more or less than the
    plan, and, with `verify`, an outcome check.
  - Outcome check: sampled overrides, each played to the end both ways from the same state
    with common random numbers (8 pairs), all seats continuing with the coarse bot.
  - Run: fine gen 4, 2,000 Duos lobbies (837k logged decisions, 38% overridden; 59% on
    turns 1-3), plus 3,829 checked overrides from 800 lobbies, 5 min:
    - All overrides: measured **+0.038 ± 0.005 places** against +0.054 predicted. The
      choices help, but the network is about 30% over-optimistic (winner's curse over
      noisy estimates).
    - Confirmed:
      - buy a different shop card +0.113 ± 0.015 (the strongest);
      - buy instead of levelling +0.083 ± 0.028;
      - pass instead of playing +0.050 ± 0.014;
      - sell instead of playing +0.045 ± 0.021;
      - sell a golden +0.040 ± 0.023 (borderline).
    - Not confirmed:
      - sell instead of buy +0.012 ± 0.013 (predicted 0.070);
      - sell instead of refresh;
      - pass instead of buy, refresh or level (about 0).
    - Harmful: sell instead of a move/magnetize −0.094 ± 0.044.
  - Preferences (measured in self-play; the network sees no card identity, only totals,
    so these come from stats, keywords, tribes and what the plan does next):
    - Early it takes tier-1 cards that grow (Passenger, Patron Gatherer, Emerald
      Proto-Whelp, Dune Dweller) over cards with only printed stats (Scarlet Survivor,
      Manasaber, Crackling Cyclone).
    - It buys more tier 2-3 utility (Patient Scout, Mechagnome Interpreter, Young Mukla,
      Accord-o-Tron, Prosthetic Hand) and fewer tier 4-5 cards (about −30%).
    - It sells about 1.9× as often as the plan, especially golden tier-1 and spare tier 4-5
      minions, and passes about 1.6× as often. It passes cheap Beasts / Aberrations (Alleycat, Aberrant Tentacle) and tier 2-4
      utility to the partner more.
  - Not coaching advice yet: the measurements are inside the engine, against copies of
    the same bot.
  - 47 tests.
  - **Next:**
    1. Shrink the winner's curse: only override when the predicted gain clears a margin, or
       re-evaluate the top 2 with more combat sims. Then drop the unconfirmed sells.
    2. Card-identity features (tribe/keyword alone can't tell Passenger from a vanilla 2/2).
    3. TD / n-step targets and a bigger network to raise R².
    4. Discover and position choices; a solo fine league.
- **2026-12-18, M6 part 4: override margins:**
  - `ValueBot.margin: [buy, sell, pass]` in team places. An alternative replaces the plan's
    action only if its predicted gain clears its own margin; the best such alternative wins.
    The default `value::DEFAULT_MARGIN = [0.02, 0.05, 0.02]`; `[0.0; 3]` gives the old
    behaviour.
  - `cargo run --release --example margin -- [lobbies]` compares settings, all using fine
    gen 4.
  - 10,000 Duos lobbies, one team of each setting per lobby (measured):
    - sells 0.05 with buys/passes 0.02: 2.462 ± 0.022;
    - sells 0.05: 2.472;
    - sells 0.03: 2.489;
    - no margin: **2.576**.
    - Any margin gains about 0.1 place; the margin settings are indistinguishable from
      each other. First places are 25% for all, so the margin removes bad placements
      rather than adding wins.
    - An earlier 4,000-lobby run: a uniform 0.10 margin is worse (2.63, 17% firsts),
      because it blocks good buys.
  - Outcome check with the default margin (`choices_margin.md`, 1,000 + 800 lobbies):
    - The share of decisions overridden halved (38% → 19%), and the measured gain per
      override doubled: **+0.074 ± 0.010** (predicted 0.121; was +0.038).
    - Sell instead of buy is now positive (+0.068 ± 0.027, was +0.012).
    - Buy swaps: +0.138; pass instead of play: +0.106.
    - Still unproductive:
      - golden sells +0.005 ± 0.035;
      - pass instead of buy or refresh (about −0.03 to −0.06);
      - sell instead of play (+0.009).
  - Networks were not retrained with the margin yet: a fine league with margins should
    produce cleaner training data.
  - **Next:**
    1. A fine league with margins on.
    2. Card-identity features.
    3. TD / n-step targets and a bigger network.
    4. Discover and position choices; a solo fine league.
- **2026-12-18, M6 part 5: fine league with margins:**
  - `league -- gens=4 games=10000 eval=3000 fine from=../data/league/duos_fine/gen4.json
    dir=duos_fine_margin`: the new `dir=` option, and log.md records the margins. About
    3.7 min per generation; self-play is 2–2.5× faster than without margins, since fewer
    overrides need evaluating.
  - Results, measured (± about 0.03):

    | gen | R² | vs previous gen | coarse gen 0 | curve |
    |---|---|---|---|---|
    | 1 | 0.38 | 1.48 vs 1.49 (level) | 2.55 | 3.59 |
    | 2 | 0.37 | **1.45 vs 1.49** | 2.56 | 3.56 |
    | 3 | 0.39 | 1.51 vs 1.46 (**worse**) | 2.55 | 3.55 |
    | 4 | 0.37 | **1.45 vs 1.50** | 2.55 | 3.57 |

    - All together (6,000 lobbies): **gen 4 2.06**, gen 0 (= old fine gen 4) 2.19,
      gen 2 2.23, gen 1 2.28, gen 3 2.30, curve 3.92.
  - Reading:
    - The new gen 4 is the best network so far, about 0.13 places ahead of where it
      started.
    - Progress is noisy (gen 3 regressed), and R² is still stuck at about 0.38.
    - The value target and the network size are now the limit, not the data:
      TD / n-step targets are the next step.
  - Best network: `data/league/duos_fine_margin/gen4.json`.
- **2026-12-18, M6 part 6: TD(λ) targets and bigger networks (offline check, negative):**
  - `value::lambda_targets(data, net, λ, threads)`: working backwards,
    G_t = (1 − λ)·V(x_{t+1}) + λ·G_{t+1}, with G = the final place at a seat's last sample.
    `Sample.step` links a seat's consecutive turns.
  - League options `lambda=` and `hidden=` (e.g. `hidden=128,128`; a new size starts
    untrained). The held-out score is always against the final place.
  - `cargo run --release --example td`: 12,000 fine self-play games of
    duos_fine_margin/gen4 (1.0M samples), every variant scored on unseen games against
    the final place (measured):

    | variant | R² | t1-3 | t4-6 | t7-9 | t10+ |
    |---|---:|---:|---:|---:|---:|
    | current network, untrained | 0.391 | 0.08 | 0.30 | 0.58 | 0.60 |
    | 64×64 warm, final place | 0.391 | | | | |
    | 64×64 warm, λ 0.75 / 0.5 | 0.387 / 0.385 | | | | |
    | 128×128 new, final place / λ 0.75 / λ 0.5 | 0.385 / 0.388 / 0.386 | | | | |
    | 256×256×128 new, λ 0.75 | 0.387 | | | | |

    - All variants are within 0.006 of each other: neither the targets nor the network
      size is the limit.
    - Early turns are barely predictable (R² 0.08 on turns 1-3), partly from luck that's
      still to come.
    - The limit is the inputs: aggregates without card identity, and a win-rate
      feature from only 2 sims.
  - League run with these options: not done; the offline check predicts no gain.
  - **Next:**
    1. Richer features: card identity (counts of each card or an embedding), more combat
       sims for the win-rate feature, partner synergy.
    2. Discover and position choices; a solo fine league.
    3. M7: a log-to-engine state converter for the user's real games (to check the
       network on real boards and to compare the user's choices with the bot's).
- **2026-12-18, accuracy check on 7 real games** (`tools/extract_combats.py` re-run after
  importing 4 new games; `examples/coverage.rs` added):
  - validate (1,350 attack steps from 7 games):
    - first attacker 124/124;
    - attack order 1338/1353;
    - damage formula on losses 38/38;
    - exact steps **1182/1350 (87.6%)**, down from 91.1% on 3 games: the new games have
      more unimplemented cards;
    - Start of Combat 6/14 stages.
  - outcomes (81 rounds): mean P(logged result) **0.935**, log-loss 0.171.
    - 1 surprise: 2026-12-18_10-36-02 r10, a loss the engine gives 0%.
    - Calibration: expected wins 41.1 vs 39 actual.
    - Exact damage on losses 59%.
  - Card coverage (`coverage` example): 62/281 pool minions fully modelled (keyword-only or
    effect implemented).
    - By tier: tier 1 15/23, tier 2 17/38, tier 3 14/51, tier 4 7/65, tier 5 3/58,
      tier 6 6/33, tier 7 0/13.
    - Every other minion plays as its stats and keywords.
  - The self-play world also lacks Tavern spells, hero powers, Timewarped, armor, trinkets
    and quests.
- **2026-12-18, card-identity league** (`league -- ... fine cards from=duos_fine_margin/gen4
  dir=duos_cards`):
  - Inputs: `features::encode` appends sparse card indices (own board, partner's board, own
    hand; 282 slots each = 281 pool minions + "other"; goldens count twice).
    - `nn::Mlp` gained `n_sparse` / `sparse_names` / `with_sparse` (zero columns, so a
      widened network predicts as before). `CardDb.slot` / `slot_names` hold the index.
    - Tests: `sparse_inputs_learn_and_a_widened_network_starts_unchanged` and the card
      index part of the feature test.
  - Offline (`examples/td.rs only=cards`): R² 0.391 → 0.400; turns 4-6 0.293 → 0.317.
  - League, measured:
    - gen 1 worse than the start (1.52 vs 1.43);
    - gen 2 better than gen 1 (1.42 vs 1.52); gen 3 1.47 vs 1.42; gen 4 1.44 vs 1.46;
    - R² 0.38–0.39;
    - all together: gen 4 2.07, gen 0 2.17, gen 2 2.20, gen 3 2.26, gen 1 2.34.
  - Reading: +0.10 over the start, about the same as the margin league without cards
    (+0.13). Not a clear gain while 78% of cards play as vanilla.
- **2026-12-18, tier 4–6 combat effects from the replay mismatches:**
  - New combat effects (tests in `tests/combat_t456.rs`):
    - Timewarped Goldrinn: per cast the minion's counters (logged 6/6), twice; golden four
      times.
    - Land Upheaver: +{0}/+{1} to Elementals; golden twice.
    - Blade Collector: hits the target's neighbours too.
    - Defense Mechanism: when attacked, Divine Shield to 1 (golden 2) random other friendly
      minion without it. The choice is an assumption, and it triggers Djinni.
    - Leeroy: destroys the minion whose attack killed it. `Minion.killer` is set in
      `single_attack`; deaths from effects aren't tracked.
  - Ancestral Automaton fix:
    - Auto Assembler summons a normal Automaton (golden: a Golden one). My earlier guess of
      golden was wrong.
    - Each new Automaton gets +4/+2 (golden +8/+4) per earlier one, and the others grow by
      one step.
    - The count is `TribeBonus.automatons`, from the player enchantment BG_TTN_401pe in
      logs and from `SeatFx.automatons` in self-play.
  - validate: exact steps 1182 → **1225/1350 (90.7%)**.
  - outcomes: mean P(logged) 0.935 → **0.945**; log-loss 0.171 → **0.077**; surprises
    1 → 0.
  - Top remaining unimplemented cards in mismatches:
    - Wildfire Elemental (T3, 14);
    - Faceless Necromancer (T3, 10);
    - Timewarped Cub / Botani;
    - Onyxian Whelp (a hero token).
    - Several more on that list act only in the shop.
  - The networks were trained on the old rules (these cards as vanilla), so they should be
    retrained before new strategy results.
  - Open question for the user: should self-play offer only fully modelled cards (a
    smaller but correct game) or all cards (vanilla where unmodelled)?
- **2026-12-18, Tavern spells and Undead (card pool stages 1 and 3, partly):**
  - Decision (user): model card families completely, tribe by tribe with their spells;
    Tavern spells and Undead first, then Beasts, Mechs, Elementals.
  - Tavern spells (`src/spells.rs`):
    - The shop has its minion slots plus one spell slot (measured: 199 shops in the logs).
      A Refresh redraws it. Spell copies per tier are 5/7/9/11/9/7.
    - A spell with a tribe tag (BACON_SUBSET_*, now `CardDef.subset`) appears only when
      that tribe is in the lobby.
    - Buying costs the card's cost; Hasty Excavation costs Health instead.
    - A spell in the hand is cast with `Play(hand, target)`: the target is a board index,
      a Tavern index, a mode, or `BOARD_MAX` for Forest's Bounty's "all" mode. Spells can be
      cast with a full board.
    - 70/76 pool spells are modelled. Left out of the pool: Spitescale Special, Weapons
      Forge and the four tier 7 spells.
    - Next-turn effects sit in `Seat.pending`: Careful Investment, Overconfidence, Winner's
      Bread, Time Management.
    - Tavern buffs: `Seat.shop_buff` per Tavern card, plus "this game" Tavern bonuses in
      `SeatFx` (Staff of Enrichment, Eonar's Favor, Easterly Winds).
    - Start of Combat spells (Brood of Nozdormu, Upper Hand) go through `Warband.soc` to
      `Side.soc_spells`.
    - "Until next turn" keywords (Invocations) use `Minion.temp`.
    - The assumptions are listed in the module doc.
  - Combat now feeds back into the game: `combat::Gains` per warband, returned by
    `game::team_combat_full` and applied by `Game::apply_gains`. It carries:
    - "this game" Undead Attack and Beast stats (Goldrinn's bonus used to be lost after the
      combat);
    - friendly deaths, for Crypt Crawler's mission;
    - San'layn Scribe deaths, counted for the whole team;
    - cards for the hand: Wintergrasp Ghoul's Tomb Turning, Deathly Striker's random
      Undead, Grave Narrator's minion for the teammate;
    - the combat result, for Winner's Bread and Overconfidence.
  - Undead (26/29 pool minions covered; the other 3 are 2 tier-7 cards and Prosthetic
    Hand, which `can_magnetize` handles and the coverage tool now counts):
    - Combat: Rot Hide Gnoll, Shackled Shade, San'layn Scribe, Plaguerunner, Wintergrasp
      Ghoul, Mummifier, Handless Forsaken, Grave Narrator, Deathly Striker. Deathly
      Striker's Deathrattle isn't modelled.
    - Shop: Patrolling Gargoyle, Maw Caster (destroys your weakest other Undead; the
      client lets you choose), Mirror Monster, Ossifier, Forsaken Weaver, Gatekeeper
      Amalgam, Crypt Crawler (counted after each combat).
    - `Action::Activate(src, target)` for Graveyard Skulker and Scaretaker. Once per turn
      per minion, measured: INTERACTABLE_OBJECT goes 1→0 after a use, in the user's
      2026-12-18 Toki game.
    - Shop deaths (Tomb Turning, Maw Caster, Skulker) run the Deathrattles and Reborn on a
      one-sided `Combat` with `in_shop` set, so every modelled Deathrattle works in the
      shop. Plaguerunner uses its outside-combat number there.
  - Pool accounting: returned cards can't overfill the pool, because generated copies
    (Mirror Monster, Golden Touch, "get a ..." effects) exist on top of it.
    `Game::check` tests counts ≤ start and pool + held ≥ start.
  - Bots:
    - CurveBot values spells (`bots::spell_value`, my judgement: 1 Gold ≈ 2.5 stats). It
      buys a spell when it is worth 1.3× the best minion per Gold, and casts it on the
      best target (`cast_choice`).
    - It uses Activates (`activate_choice`): Skulker on cheap or Deathrattle Undead.
  - Measured (`examples/spells.rs`, 400 lobbies):
    - CurveBots that use spells average place **1.77 vs 3.23** for spell-blind ones in
      Duos, and **3.41 vs 5.59** in solo.
    - A seat buys about 0.6 spells per turn.
    - So spells are a large part of the game; this gap measures the model, not the live
      game.
  - Checks after the change:
    - 67 tests pass (13 new in `tests/spells.rs`). The search test now uses 300 solo
      lobbies; with 150, the 95% intervals touched.
    - validate: 1227/1350 exact steps (90.9%).
    - outcomes: P 0.946, log-loss 0.077, 0 surprises.
    - Coverage: 84/281 pool minions.
  - Next:
    - **Retrain the networks.** All gens were trained without spells; the feature size is
      unchanged, so old nets still load, but they judge a different game.
    - The features don't yet see spells in the hand (no card slot): add a spell block when
      retraining.
    - Then Beasts, Mechs, Elementals.
- **2026-12-18, Beasts:**
  - Card numbers: the export's `nums` stopped at {1}. `CardDb` now completes {2}/{3}
    from TAG_SCRIPT_DATA_NUM_3/4, which are in `cards_bg.json`. That replaced two
    fallback guesses with real numbers:
    - Winner's Bread gives +4/+6 after a win;
    - Forest's Bounty's "all minions" mode is +2/+2.
    - It also confirms Thundering Abomination's 9/9 when the summon doesn't fit.
  - Combat changes that persist now reach the seat:
    - `Gains.perm`: Catacomb Crasher and Thundering Abomination "permanently", which were
      lost before;
    - `Gains.sd`: counters by entity id (missions, Leviathan);
    - `Gains.randoms` (`combat::Rand`): random cards for the hand or the teammate;
    - `Gains.spell_buff`.
    - `ShopCtx::take_gains` applies them, both after combat and for shop deaths.
  - Beasts: 26/28 pool minions covered; the two missing are tier 7.
    - Combat:
      - Banana Slamma;
      - Lurking Leviathan (assumption: +{1} Attack per Beast summoned, then {1} grows by
        its base 3, permanently);
      - Ghastcoiler (random pool Deathrattle minions, any tier and tribe; an assumption);
      - Shifty Snake, Flying Monkey;
      - Great Direwolf and Headhunter Gryphon (Rally);
      - Ribbiting Magician (Avenge: Tavern spells give extra stats this game, applied to
        the spell's {0}/{1});
      - Treasure Parrot and Loti (damage missions; Loti gets a random tier 7 minion).
    - Shop:
      - Young Mukla, Great Wolf Cub;
      - Sprightly Scarab (auto-target: the strongest other Beast; Reborn mode unless it
        already has Reborn);
      - Cunning Chameleon (`Activate(i, i)`: Discover a Deathrattle minion and copy its
        Deathrattle until next turn as `Attached::TempDr`);
      - Elder Moonbeast;
      - U'cha: its Monkey grows +2/+2 per Tavern spell cast this game (golden +4/+4),
        wherever it is. Measured in the 2026-12-18 Rakanishu game: 20 → 22 after Chef's
        Choice; a late U'cha starts at 2 + 2 × spells cast.
  - Checks:
    - 76 tests pass (9 new in `tests/beasts.rs`).
    - validate: exact steps 1227 → **1234/1350 (91.4%)**.
    - outcomes: P 0.945, log-loss 0.077, 0 surprises.
    - Coverage: 99/281 pool minions.
    - The spells arena is unchanged (1.76 vs 3.24).
  - Top remaining mismatch cards:
    - Wildfire Elemental and Faceless Necromancer (T3);
    - Shipwrecked Rascal;
    - Timewarped Botani / Cub;
    - Living Azerite.
  - Next: Mechs, then Elementals; the network retrain is still due.
- **2026-12-18, Mechs:**
  - Mechs: 26/28 pool minions covered; the two missing are tier 7.
  - New combat hooks:
    - `Combat::lost_shield`: whenever a friendly minion loses Divine Shield. Used by Bot
      Launcher (mission: random Magnetic Mechs via `Rand::Magnetic`, progress kept with
      `Gains.sd`), Hammer Hero (+{0}/+{1} to your minions) and Light Generator (Tavern
      spells +{0} Attack this game, via `Gains.spell_buff`).
    - `Combat::builders`: Prototype Builder summons an Automaton (golden: a Golden one)
      with its Bonus Keywords, once per combat, as soon as there is space: after the
      Start of Combat phase and after each death pass. The timing is an assumption.
  - Other combat effects:
    - Deflect-o-Bot: +{0} Attack and Divine Shield when you summon a Mech;
    - Deathrattles of Divine Sparkbot (Sanctify), Rescue Bot (Repair Job) and Scrap
      Scraper (Magnetic Mech).
  - Shop effects:
    - Rescue Bot Battlecry;
    - Junk Jouster and Hammer Hero after you Magnetize (assumption: Hammer Hero improves by
      its base +1/+1);
    - Enchanted Sentinel: on the board or magnetized, your spells give an extra +{1}/+{2};
    - Surging Sanctifier: a spell on it casts Sanctify;
    - Support System: end of turn, Divine Shield to a random teammate minion
      (`ToPartner::Shield`);
    - Transport Reactor: +{1}/+{2} per team Pass this game (`SeatFx.team_passes`, applied
      in `Warband::of`). Assumption: when magnetized, the host keeps scaling.
    - Clunker Junker: auto-targets the strongest other Mech; Discovers a Magnetic minion
      that magnetizes to it (Discover mode 4).
  - Fixes:
    - The coverage tool now counts Magnetic as a keyword. Its Prosthetic Hand check never
      matched (markup and line breaks), so last session's Undead figure was really 26;
      it is now 27/29.
    - The features test now ignores spells in the hand (they have no card slot): Mech
      Deathrattles can leave spells in the hand when features are read.
  - Checks:
    - 83 tests pass (7 new in `tests/mechs.rs`).
    - validate: 1235/1350 exact steps (91.5%).
    - outcomes: P 0.945, log-loss 0.077, 0 surprises.
    - Coverage: 115/281 pool minions.
    - The spells arena is unchanged (1.75 vs 3.25).
  - Next: Elementals; the network retrain is still due.
- **2026-12-18, Elementals:**
  - Elementals: 29/31 pool minions covered; the two missing are tier 7.
  - Combat:
    - Wildfire Elemental: after it attacks and kills, the excess damage goes to a random
      adjacent enemy (golden: both). It was the top mismatch card.
    - Desert Duelist and Crafty Cookfire (mission: an Elemental of Surprise) join
      Driftaway Djinni on Bonus Keyword gains.
    - Deathrattles: Effusive Dancer (random Invocation), Leyline Surfacer (Arcane
      Absorption), Gentle Djinni (random Elemental), Feisty Freshwater (free Refreshes for
      you and the teammate: `Gains.free_refreshes` / `partner_refreshes`,
      `ToPartner::Refreshes`), Waveling (`Gains.refresh_buffs`).
  - Shop:
    - "After the Tavern is Refreshed this game" buffs are now a list,
      `Seat.refresh_buffs`, shared by Easterly Winds, Waveling and En-Djinn Blazer.
    - Battlecries: Effusive Dancer, Leyline Surfacer, Tavern Tempest, En-Djinn Blazer.
    - When sold: Air Baller (shares the Ballers' improvement), Thunder Knight.
    - End of turn: Tsunami Surfer; Wave Watcher (repeats once per different Bonus Keyword,
      plus one); Flaming Enforcer (consumes the highest-Health Tavern minion).
    - Air Revenant: `ShopCtx::gold_spent` after each action; every {2} Gold casts Easterly
      Winds.
    - Living Azerite: each Tavern spell gives Tavern Elementals +3/+3 this game.
    - Unbound Tempest: every {1} other Elementals played, it gains the stats of the
      highest-Health Tavern minion.
    - Land Upheaver: measured, its numbers are 3/2 × (1 + Elementals played this game).
      Logs show 12/8 and 105/70; the count is `SeatFx.elementals_played`.
    - Shop Bonus Keyword gains (`kw_gained`: Bubble Gunner, Invocations, Taunt spells,
      Sprightly Scarab) trigger Djinni, Duelist and Cookfire.
  - Bug fixed: a Battlecry that hands you a card can complete a triple that takes board
    minions, so `played()` now finds the minion again by entity id. It crashed a search
    test game.
  - Checks:
    - 91 tests pass (8 new in `tests/elementals.rs`).
    - validate: exact steps 1235 → **1243/1350 (92.1%)**.
    - outcomes: mean P 0.945 → **0.952**; log-loss 0.077 → **0.067**; 0 surprises.
    - Coverage: 133/281 pool minions.
  - Four tribes are now done (Undead 27/29, Beasts 26/28, Mechs 26/28, Elementals
    29/31), all except tier 7.
  - Next:
    - **Retrain the networks** on these rules, with a spell block in the features.
    - Then the remaining tribes: Demons, Dragons, Murlocs, Pirates, Quilboar, Naga and
      Aberrations.
- **Session: Demons** (2026-12-18)
  - Demons covered 6 → **27/29** (the two left are tier 7).
  - Hero damage in the shop now goes through `ShopCtx::hurt`, used by Wrath Weaver,
    Hasty Excavation, Dream Inquisitor, Imposing Percussionist and Malchezaar.
    - Soul Rewinder and Ashen Corruptor rewind it.
    - `shopfx::hero_damaged` runs on shop and combat damage. It feeds Pain Promoter
      (`SeatFx.damage_taken`, wherever the card is) and Tichondrius.
    - Assumptions: rewinds only work on shop damage, and rewound damage still counts.
  - Fodder: `SeatFx.fodder` counts the Fodders due on the next 4 Refreshes.
    - Sources: Laboratory Assistant, Trapped Clapper (via `Gains.fodder`) and Twisted
      Wrathguard.
    - Each Fodder gives a random friendly Demon 2/2 plus Tavern bonuses. With no Demon on
      the board it stays in the Tavern.
    - Measured (2026-12-17 A. F. Kay game): Fodders come only with player Refreshes, and
      a Laboratory Assistant went 3/4 → 5/6.
  - Shop:
    - Malchezaar: Refreshes that cost Health, `sd[0]` per turn.
    - Ominous Seer: `SeatFx.spell_discount`; `price()` now takes the seat.
    - Spell triggers: Dream Inquisitor, Batty Terrorguard (eats a random Tavern minion)
      and Devilish Distractor (a spell cast on it).
    - Tavern bonuses: Void Pup Trainer (`SeatFx.low_tavern`, tier ≤ 3) and Man'ari
      Messenger (also the teammate, via `ToPartner::TavernBuff`).
    - Dark Dazzler: `ToPartner::Sold` on each sale.
    - Imposing Percussionist: Discover mode 5.
    - End of turn: Felfire Conjurer; Tichondrius improves by +1/+1 (assumption).
  - Combat:
    - Nonchalant Napper: `Rand::Spell`. Imp-erial: mission on being attacked,
      `Rand::Golden(DEMON)`.
    - Shadowdancer and Imp-lusionist Deathrattles give spells; Trapped Clapper gives
      Fodders.
  - Checks:
    - 101 tests pass (10 new in `tests/demons.rs`).
    - validate is unchanged at 1243/1350 (92.1%), and so are outcomes (P 0.952): no
      logged combat mismatch involved these Demons.
    - Spells arena: Duos 1.77 vs 3.23, solo 3.33 vs 5.67.
    - Coverage: 154/281 pool minions.
  - Next: Dragons, Murlocs, Pirates, Quilboar, Naga and Aberrations, then retrain the
    networks (with a spell block in the features).
- **Session: Dragons** (2026-12-18)
  - Dragons covered 9 → **27/29** (the two left are tier 7).
  - Keeping combat gains: `Side.keep` lists Tarecgosa and the Dragons next to a
    Persistent Poet when the side is set up.
    - What they gain is recorded when they leave the board or when the fight ends for that
      side (`Combat::settle_keep`).
    - It reaches the seat as `Gains.perm` for stats and `Gains.kws` for Bonus Keywords.
      Golden doubles the stats.
  - End of turn: the loop is now `ShopCtx::eot_minion`, so Efficient Engineer can trigger
    one minion's end of turn, Echoing Roar growth included.
    - Nether Drake improves by its base numbers. Measured: 2/1 → 6/3 → 10/5 in the
      2026-12-18 10:36 game.
    - Future Fighter: `SeatFx.bc_disc`, used in `price()` for Battlecry minions.
    - Ignition Specialist and Twilight Traverser give cards at the end of turn.
  - Activates: Efficient Engineer (cost {1}, targets end-of-turn or growing minions) and
    Scaled Sovereign (Dragonstorm; refreshed after you play a Dragon).
  - Battlecries:
    - Kalecgos (after any Battlecry), Reverber Drake, Firescale Hoarder, Draconic Warden,
      Selfless Sightseer (`ToPartner::MaxGold`).
    - The five Chromadrakes (`effects::CHROMADRAKES`).
  - Timecap'n Hooktail: +Attack per spell.
  - Combat:
    - Blue Whelp's Rally adds `Gains.spell_buff`.
    - Timeless Mount's Rally and Deathrattle give Echoing Roar.
    - Firescale Hoarder and Draconic Warden Deathrattles give cards.
    - Runic Arcanist's Start of Combat Shiny Rings use the new `TribeBonus.spell_atk/hp`.
  - Checks:
    - 107 tests pass (6 new in `tests/dragons.rs`).
    - validate and outcomes are unchanged (1243/1350 steps; P 0.952): these effects act
      between combats.
    - Coverage: 171/281 pool minions.
  - Next: Murlocs, Pirates, Quilboar, Naga and Aberrations, then retrain the networks.
- **Session: Murlocs** (2026-12-18)
  - Murlocs covered 7 → **27/29** (the two left are tier 7).
  - The hand goes into combat: `Warband.hand` → `Side.hand` (minion cards only).
    - Start of Combat: Choral Mrrrglr, Costume Enthusiast, and Flighty Scout from the hand
      (`Combat::hand_soc`).
    - Diremuck Forager summons the top-Attack hand Murlocs for that combat (in `builders`).
    - Winterfinner buffs a random hand minion; this goes into `Gains.perm`, which
      `take_gains` now also looks up in the hand.
  - Battlecries:
    - `ShopCtx::battlecry` is split out of `played`, so Young Murk-Eye and Big Brann Play
      can repeat it. Big Brann Play is now a modelled spell (`Sp::BigBrannPlay`, from
      Greymist Infiltrator's mission).
    - Kalecgos now fires on every Battlecry trigger, repeats included.
    - Hackerfin, Gormling Gourmet, Deepwater Chieftain, Primalfin Lookout.
    - Ambitious Recruit is measured: base × (1 + spells cast this turn).
  - "After you play": `card_played` handles Primitive Painter (spells count too) and Gorloc
    Gardener; Bream Counter works from the hand.
  - Spells:
    - Shamanic Tidecaller (spell on a Murloc).
    - Bloodfin Scholar (end of turn, casts a copy of the left-most spell).
    - Squirky (Activate on a hand spell; `Attached::SpellExtra`, then `SeatFx.cast_extra`
      for the cast).
    - Shoalfin Mystic when sold.
    - `spells::gives_stats`.
  - Apprentice of Sefin: end of turn.
  - Checks:
    - 113 tests pass (6 new in `tests/murlocs.rs`).
    - validate and outcomes are unchanged (1243/1350; P 0.952). The logged combats have no
      hands, so the hand-based Murlocs can't be checked against them yet. Extracting the
      local player's hand from the log would fix that.
    - Coverage: 191/281.
  - Next: Pirates, Quilboar, Naga and Aberrations, then retrain the networks.
- **Session: Pirates** (2026-12-18)
  - Pirates covered 9 → **27/29** (the two left are tier 7).
  - Per-card Tavern costs: `Seat.shop_disc` runs alongside `shop`, and `price_at()` is
    used for Buy and for legality.
    - Sources: Hostile Haggler (start of turn), Crooked Banker (Activate), Ruthless
      Pursuer's 1-cost Bounties.
    - Cut-rate Crewman costs 2.
  - Gold spent: `SeatFx.gold_turn` drives Gunpowder Courier, Sky Admiral Rogers and
    Lovesick Balladist. The Balladist is measured: +2 per Gold.
  - Bounties: `spells::BOUNTIES` and `is_bounty`.
    - Proud Privateer casts them extra times.
    - Freedom Fighter triggers on buys that cost 2 or less.
    - Shipwrecked Rascal (Battlecry and Deathrattle) and Bigwig Bandit (Rally) give random
      Bounties.
  - Lockboxes (`Sp::Lockbox`, unplayable):
    - They count down at the start of each turn and open into a random Golden minion with
      a type.
    - Bilgewater Breakout and Locked-up Mutineer (`Gains.lockbox`) give one, or open the
      one you have sooner.
  - Others:
    - Aureate Laureate is bought Golden and has no Triple Reward.
    - Hooktusk: after a Discover, improved by `SeatFx.goldens_played`.
    - Wizened Captain.
    - Wheeled Crewmate: `Gains.tier_disc`, which also goes to the teammate.
  - Checks:
    - 118 tests pass (5 new in `tests/pirates.rs`).
    - validate and outcomes are unchanged (1243/1350; P 0.952).
    - Coverage: 208/281.
  - Next: Quilboar, Naga and Aberrations, then retrain the networks.
- **Session: Quilboar / Blood Gems** (2026-12-18)
  - Quilboar covered 3 → **26/28** (the two left are tier 7).
  - No logged game had a Quilboar lobby, so everything comes from card text.
  - Blood Gems:
    - Hand cards `BG20_GEM` plus the Taunt, Reborn and Divine Shield variants (`Sp::BloodGem`
      and the others; `spells::gem_keyword`).
    - Each Gem gives +1/+1 plus the seat's `SeatFx.gem_atk/hp`; combat uses
      `TribeBonus.gem_atk/hp`.
    - "Plays Gems on" uses `ShopCtx::play_gems` and `Combat::play_gems`/`gems_on_all`.
      Geomagus Roogug passes Gems on, up to 4 hops.
    - Gem bonuses gained in combat go back through `Gains.gem`.
    - Casting a Gem is a spell on a minion (Thorn-witch counts it) but not a Tavern spell.
  - Shop:
    - Battlecries: Razorfen Geomancer, Sanguine Champion, Moon-Bacon Jazzer, Fearless
      Foodie (Choose One by rule).
    - Activates: Mangled Bandit (discard → Gems; targets are hand cards), Dauntless
      Adventurer.
    - End of turn: Earthsong Shaman, Redtusk Thornraiser, Loyal Mobster (`ToPartner::Gems`).
    - Others: Voidtouched Geopriestess (shop `kw_gained` and combat `on_bonus_keyword`),
      Tenacious Thorn-witch, Brutal Bristlethorn.
  - Combat:
    - Rally: Roadboar, Bonker, Razorfen Vineweaver (permanent, through `Gains.perm`),
      Sanguine Refiner, Tusked Camper.
    - Bloodsnout Warlord triggers on every Rally attack.
    - Deathrattles: Prickly Piper, Sanguine Champion, Three Lil' Quilboar, Bristleback
      Bully, Generous Geomancer (`Gains.partner_cards` for the teammate).
  - Checks:
    - 122 tests pass (4 new in `tests/quilboar.rs`).
    - validate and outcomes are unchanged.
    - Spells arena: Duos 1.71 vs 3.29, solo 3.19 vs 5.81. The gap grew because the
      spell-blind bot also ignores Blood Gems.
    - Coverage: 231/281.
  - Next: Naga and Aberrations, then retrain the networks.
- 2026-12-18: Naga: nothing new. Its only two pool minions, Ominous Seer and Firescale
  Hoarder, were done with Demons and Dragons. Only the tier-7 card is missing.
- 2026-12-18: Aberrations.
  - Deity on the seat:
    - An Aberration lobby gets one god for all seats, picked at random (C'Thun, N'Zoth,
      Y'Shaarj), at 1/1 (`SeatFx.god/deity`).
    - `Warband.deity` takes it into combat (threshold = the god's {0}).
    - Combat buffs come back through `Gains.deity`, and the teammate's through
      `Gains.partner_deity` / `ToPartner::Deity`.
  - Discards (`ShopCtx::discard`):
    - Effects: Growing Ooze (`give_ooze`, improved per Ooze discarded), Mindbender Ghur'sha,
      Cutthroat K'Thir, Harbinger Aph'lass, Tainted Tormentor (improves in hand and on the
      board), Voidpriest Cloner (Passes a plain copy).
    - The discarded card goes back to the pool.
  - Discard Activates: Brain Rotter, Abyssal Envoy, Mindbending Recruiter, Shambling
    Shadowfiend, Faceless Necromancer (Reborn until next turn). Each targets a hand index;
    the bot discards its least useful card.
  - Linked cards (`Attached::Linked`): Wandering Willbreaker and Faceless Operative give two
    linked cards when sold; using one, by playing, casting or Passing it, discards the
    other.
  - Other shop cards: Joyous, C'Thrax Wrecker (Battlecry, Deathrattle and Rally, for the
    whole team), Ominous Ooze (Battlecry and Deathrattle).
  - Combat: Underrot Spawn, C'Thrax Wrecker, Ominous Ooze, Tainted Tormentor on summon.
    The 16:36 log confirms the Tormentor's behaviour:
    - Tentacles are 1 + Tormentor 9 + Infestor's Attack.
    - A Reborn Necromancer gets the +9.
    - An Ooze reborn after the Tormentor died gets nothing.
  - Checks:
    - 127 tests pass (5 new in `tests/aberrations.rs`).
    - validate: 1246/1350 (92.3%, was 92.1%).
    - outcomes: mean P 0.949, log-loss 0.071 (was 0.952 / 0.067). Nearly all of the change
      is one round, 16:36 round 8 (0.92 → 0.63). There the opponent's Tormentor buffs are
      now modelled; the log confirms them, and our logged win had been made too easy.
    - Spells arena: Duos 1.72 vs 3.28, solo 3.18 vs 5.82.
    - Coverage: 247/281. Every tribe is covered except its tier-7 cards.
  - Next: retrain the networks on the full card set, with a spell block in the features.
- 2026-12-18: the 21 pool minions with no tribe (the tribe-by-tribe plan had skipped them;
  `coverage -- missing=Any` lists every uncovered pool minion).
  - Aura effects: Brann Bronzebeard (Battlecries ×2, golden ×3), Drakkari Enchanter (end
    of turn), Balinda Stonehearth (spells on a friendly minion). They don't add up.
  - Battlecries: Reef Explorer, Iron Groundskeeper, Disguised Graverobber (in the shop a
    Reborn Undead comes back), Rodeo Performer (new `discover_spells`), Intrepid Botanist,
    Hog Watcher, Orc-estra Conductor (team count via `ToPartner::Orcestra`).
  - Activates: Decoy Conjurer, Temple Keeper.
  - Other shop cards: Tortollan Blue Shell (sell price), Obsessive Artisan (buy mission),
    Eclectic Musician.
  - Duos:
    - Mantid King (`team_passed` now takes the rng).
    - Well Wisher: Spellcraft, with a Well Wishes card each turn.
  - Combat:
    - Rally now gets its target: Sin'dorei Straight Shot and Heroic Underdog. The 10:36
      log confirms Underdog: 19 + 25 → 44 Attack.
    - Kangor's Apprentice (`Side.mech_dead`).
    - Free Travel Winner (`Combat::end_of_combat` → a `TB_BaconShop_Triples_01` card,
      `Sp::TripleReward`).
  - Checks:
    - 133 tests pass (6 new in `tests/neutral.rs`).
    - validate: 1249/1350 (92.5%).
    - outcomes are unchanged (P 0.949, log-loss 0.071).
    - Spells arena: Duos 1.69 vs 3.31, solo 3.17 vs 5.83.
    - Coverage: 268/281. All 13 missing minions are tier 7.
  - Still missing:
    - Hero powers in the shop (in combat, only a few Start of Combat ones).
    - Timewarped Tavern.
    - Tier 7.
    - Spitescale Special and Weapons Forge.
- 2026-12-18: heroes and hero powers (`src/heroes.rs`, `tests/heroes.rs`).
  - Framework:
    - Each player is offered 4 heroes (measured: 4 in every logged game), with no repeats
      in a lobby. Only implemented heroes are offered.
    - Tribe heroes need their tribe in the lobby. Duos-only heroes appear only in Duos;
      Murloc Holmes is excluded from Duos.
    - The rule bot picks by community rating (bg-lab, expert opinion) plus up to 2 points
      of noise. So the lowest-rated heroes (Malygos, Patches, C'Thun, Millhouse, Mukla,
      Rokara, Cho, Gall) are almost never played.
  - Health and armor:
    - Solo armor is the ARMOR tag; Duos armor is TAG_3206, which matches the
      docs/coach/duos.md table. Without that tag, solo − 2 is used (my judgement).
    - A Duos team's armor is the sum of both heroes'. Patchwerk gives +30 Health.
  - Mechanics:
    - `Action::HeroPower(t)`, with per-turn uses, once-per-game powers, cost changes
      (Elise, Patches, Nobundo, Togwaggle) and unlock gates.
    - Shop hooks: buy, sell, play, Refresh, Tier up, start and end of turn, after combat
      (`Gains.attacks`, deaths).
    - Combat: `heroes::combat_power` → `Side.hero_power`, covering Start of Combat,
      Greybough on summon, and Rokara and Rafaam on kills (`Combat::hero_kill`).
  - 83 of 125 heroes are implemented; `coverage -- missing=Heroes` lists the rest. The
    missing 42 need new systems:
    - Trinkets (Marin, Buttons), Timewarp visits (Morchie, Murozond, Eternus), quests
      (Denathrius), buddies (E.T.C.).
    - Hero-power Discover (Nguyen, Finley, Genn, Nameless One).
    - Dark Gifts (Xavius, Tras'tath), StarCraft heroes, Darkmoon (Silas, Tickatus).
    - Secrets in the shop (Akazamzarak), guessing games, the teammate's board (Floop).
    - Sylvanas, Scabbs, Tavish, Tamsin, Wagtoggle, N'Zoth, Sneed, Varden, Enhance-o,
      Vashj, Azshara, Galewing, Cariel, Bru'kan, Putricide, Jaraxxus, Clocksworth,
      Bigglesworth, Barov.
    - Several of these are rated highly (Nguyen, Xavius, Morchie, Marin, Sylvanas), so
      they matter.
  - Bot:
    - Free powers are used early; paid powers only with Gold no buy used. The values are
      simple rules.
    - Powers that Pass a board minion (Goya) and Tess/Chromie Refreshes are never used.
  - Fix: two loops over the board (`gold_spent`, end of turn) now stop when a gained card
    completes a triple that takes board minions. The search test had exposed this.
  - Checks:
    - 137 tests pass (4 new).
    - validate and outcomes are unchanged.
    - Spells arena: Duos 1.61 vs 3.39, solo 3.04 vs 5.96.
    - `examples/heroes.rs` reports per-hero places with CurveBots. These measure the rule
      bot's use of each hero, not hero strength.
- 2026-12-18: Timewarped Tavern framework (`src/timewarp.rs`, `tests/timewarp.rs`).
  - Measured from the user's logs (7 games, 13 offers):
    - Visits on round 6 (Minor) and round 9 (Major).
    - Each offer is 5 cards from `BG34_BlackMarket`: two cost 2 Chronum, three cost 1. Every
      Minor offer had exactly one "Power of …" card.
    - Chronum is 2 per visit. A 1-cost pick is followed by a choice between the other two
      1-cost cards.
    - Pool = `BACON_TIMEWARPED` + `TAG_4408` (current pool, 215 cards), with `TAG_4466` Minor /
      `TAG_4467` Major and the tribe tag filtered by the lobby's tribes. All 65 offered cards
      fit this rule. "Power of …" grants the power in `BACON_EVOLUTION_CARD_ID`.
  - Model:
    - The visit is Discover mode 7 at the start of the shop phase. Picks cost Chronum, are
      mandatory, and go to the hand (or the queue when the hand is full).
    - "Casts When Bought" cards resolve at once.
    - The Timewarp pool has unlimited copies and uniform offers (my judgement).
    - Only modelled cards are offered.
  - Second hero power:
    - `Seat.hero2`, `Action::HeroPower2`, every shop hook run for both (swap in
      `on_hero2`), and `Side.hero_power2` at Start of Combat.
    - New heroes: Clocksworth (2-copy triples give a Tavern Coin), Murozond (Major visit on
      turn 8), Morchie (Minor visit on turn 5), Eternus (turn 1 Major visit with no Gold;
      bought cards stay locked until 45 Gold is spent). Heroes: 87/125.
  - Spells: 31/42 modelled, including 11 of 14 "Power of …". Left out: Buttons (Trinkets),
    Dark Gifts (Telescope, Fuel, Rite), Big Winner (Darkmoon), Special (Spellcraft), Ritual
    and Secrecy (tier 7), Master Thief, Wisdomball. Thief uses Tier 4–6 minions as a proxy
    for "your warband last game".
  - Minions: 5/173 modelled (Annoy-o-Tron, Bronze Gatekeeper, and the Sergeant, Tamuzo and
    Goldrinn from earlier sessions). `coverage -- missing=Timewarp` lists the rest. These
    are the next batch.
  - Bot: the visit pick takes a 2-cost card only if it beats the best two 1-cost cards.
    Values are hand-set in `timewarp::value` (my judgement). `examples/timewarp.rs` reports
    picks and buyer places; these measure rule-bot picks, not card strength.
  - Checks:
    - 143 tests pass (6 new; two older tests moved off turn 6 because of the visit).
    - validate (92.5%) and outcomes (0.949 / 0.071) are unchanged.
    - Spells arena (Duos): 1.54 vs 3.46.
    - Random-bot lobbies: about 125k Duos games/min (was 151k without visits).
- 2026-12-18: Minor Timewarped minions (`src/twfx.rs`; 2 new tests in `tests/timewarp.rs`).
  - Structure: `Sfx::Tw(TwS)` for shop effects and `Fx::Tw(TwF)` for combat effects. Each
    hook in `shopfx` / `spells` / `combat` / `effects` makes one call into `twfx`.
  - 63 of 78 Minor minions are modelled, by mechanic:
    - End of turn: Alleycat, Botani, Sellemental, Shadowdancer, Sensei.
    - Activates (once per turn): Tipper, Fruit Vendor, Reverber Drake, Devourer, Picky Eater,
      Avalanche Caller, Graverobber (new `Attached::TempSummon`), Willbreaker (linked
      spells), Necromancer, Clan Trainer, Morchie, Amalgam of the Deep.
    - Battlecry / Deathrattle / Rally: Assistant, Breakout, Busker, Scrapsmith, Kil'rek,
      Cub, Pillager, Sapper, Jazzer, Scourfin and Bassgill (summon a hand minion for this
      combat), Vaelastrasz, Contortionist.
    - Avenge: Geomancer, Traveler (a random 1-cost Minor card), Copter, Pashmar (Tavern spell
      only), Recycler.
    - Combat triggers: Ragnaros (Start of Combat), Chimera, Deathswarmer and Piper (on
      damage), Hyena (Beast deaths), Murcules, Pagle and Henchman (kills; `Side.kills`),
      Saurolisk (Deathrattles triggered), Winner (survivors → a Triple Reward next turn),
      Boar (every third Boar death this game → a Golden Beast).
    - Shop rules: Sailor and Snow Elemental (an extra Tavern minion per Refresh), Lubber (an
      extra spell, +2/+2 on spells), Elise (5 Refreshes → a Golden Tavern minion), Skipper,
      Recyclebot, Prophet of the Boar, Outpourer, Reflector, Rot, Tumor, Duke, Cutlassier,
      Muscle-o-Tron.
    - Spellcraft: Archer and Commander get their spell each turn (gone at the end of it).
  - New `Gains` fields: gold next turn, maximum Gold, random Timewarped cards, survivors,
    Boar deaths.
  - Not modelled (left out of the pool): Acolyte, Holmes, Mothership, Rewinder, Rylak,
    Greenskeeper, Lei, Mycologist, Sr. Scout, Traverser, Zerus, Soldier, Whelp Smuggler,
    Nellie's Ship, Festergut. Assumptions are listed at the top of `twfx.rs`.
  - Checks:
    - 145 tests pass.
    - validate (92.5%) and outcomes (0.949 / 0.071) are unchanged.
    - The rule bot now buys every new Minor minion in visits (`examples/timewarp.rs`).
    - Speed wasn't measured: the Hearthstone client was running at the same time.
  - Next: the Major Timewarped minions (4/95 so far).

- 2026-12-18: Major Timewarped minions (`src/twmajor.rs`; 2 new tests in `tests/timewarp.rs`).
  - Coverage: Major minions 88/95 (was 4/95), Minor 64/78 (Greenskeeper added, Deathrattle
    half only). New hooks:
    - Shop: played (Molten Rock, Nomi, Anub'arak, Siren, Squallfin, Phalanx, Interpreter),
      any card played (Tour Group, Raider, Painter, Jungle King, Terrorguard, Centurion,
      Secretary, Lava Lurker), bought (Overfiend, Behemoth), Gold spent (Flat Tusk,
      Imp-filtrator), sold (Mystic, Trumpeter), Refresh (Kil'jaeden, Looter, Pioneer),
      prices (Concierge, Future Fighter), discards (Converter, Voidpriest), consumed
      (Shivarra), Blood Gems played (Endurer), Magnetize (Wargear, Interpreter), card added
      (Peggy).
    - End of turn: Murk-Eye, Murky (`TwState.battlecries`), Nalaa, Painter, Prismscale,
      Sanctifier, Substrate.
    - Activates: Bandit, Bloodbinder, Gem Smuggler, Clunker (`Wait::Magnetic`), Deliverer
      (`DISC_GOLDEN`), Mirror Mage, Nether Construct, Engineer, K'Thir, Ball of Minions,
      Mosher.
    - Spellcraft spells: Glowscale (`Sp::TwCrown`), Summoner (`Sp::TwSummoning`).
    - Combat: Deathrattles (Amalgadon, Caretaker, Converter, Lil' Quilboar, Phalanx,
      Plunderer, Replicator, Riplash, Stormcloud, Sweet Tooth, Thunder Knight, Mount, Tide
      Razor, Nightmare, Spawn of N'Zoth, Warghoul).
    - Combat: Rallies (Collector with a CLEAVE patch, Sea Glass, Bonker, Mount).
    - Combat: Avenge (Cage Gnawer, Stormcloud).
    - Combat: Start of Combat (Hag with `Side.full_reborn`, Immortal, Mythrax, Bubblebot,
      Chameleon, Eye of Go'rath, Hawkstrider, Mrrrglr).
    - Combat: other triggers. Shield lost (Gemsplitter, Mecherel, Hardlight), Sabercat,
      Ghoul-acabra, Jungle King (summoned Beasts), Poet (Dragons keep their stats).
  - New `Gains` fields: `discard_right` (Replicator), `last_spell` (Riplash).
  - Fixed: golden Timewarped minions counted twice. The card data already doubles a
    golden's numbers, so the Minor code gave goldens 4×; `CardDef::bnum` now gives the base
    numbers.
  - Fixed: two stale-index panics, one in `eot_minion` (a triggered Battlecry shrank the
    board), one in Reflector.
  - Not modelled (left out of the pool): Archimonde, Astrogill, Huhuran, Scout (tier 7),
    Tickatus, Wallow, and Murozond (3 Chronum). Assumptions are at the top of
    `twmajor.rs`.
  - Checks:
    - validate went from 92.5% to 92.7%.
    - outcomes went from 0.949 / 0.071 to 0.945 / 0.075. Almost all of it is one round
      (2026-12-17_17-16-41 r9). Now that Eye of Go'rath is supported, the harness uses that
      stage's pre-Start-of-Combat boards. In them, a copied teammate minion (Balinda 6/6 →
      18/18 at the first attack) hasn't received its stats yet.
    - To do: take such minions' stats from the first-attack board in `outcomes`.
  - Checks: no panics in 1,500 Duos and 1,500 solo lobbies (`examples/timewarp.rs`).
  - Checks: `search_beats_the_scripted_bots` FAILS. Search still places best, but the 95%
    intervals overlap: at 300 Duos lobbies 2.36 vs curve 2.60 (overlap 0.015), at 500
    (test now uses 500) 2.29±0.10 vs slow 2.47±0.09 (overlap 0.006). The search's edge
    over the scripted bots is smaller with the full Timewarp set. Open: find out why (the
    bots' value of the new cards, or noise in the 8 rollouts) instead of loosening the
    test.
  - Next: Timewarp heroes left, the 14 Minor cards left, and retraining the networks on the
    full card set.
- **2026-12-18, "everything missing" batch, phases 1–2: tier 7, the last spells, 26 heroes:**
  - Phase 1 (`src/morefx.rs`, `tests/more.rs`):
    - All 13 tier 7 minions. The Tavern stops at Tier 6, so they come only from effects
      (Hallowed Ritual, Timewarped Ritual/Scout, Thorim).
    - The 5 `EBG_` pool spells. `tools/export_cards.py` now exports the `EBG_` prefix;
      re-exported 6211 cards, 81 pool spells.
    - New Discover mode `DISC_POWER`: the pick becomes the Hero Power.
    - Coverage: spells 81/81.
  - Phase 2 (`src/heroes2.rs`, `tests/heroes2.rs`): heroes 87 → 113 of 125.
    - Start of game: Sneed (Shredder), N'Zoth (Fish), Thorim, Finley, Faelin, Nameless One.
    - Every turn: Nguyen, Genn (turn 4: a second power in `hero2`).
    - Discover a copy (`DISC_COPY`): Scabbs (last opponent), Sylvanas (`Gains.died`).
    - Akazamzarak: Secrets kept by the seat (`HeroState.secrets` → `Warband.secrets`; used
      ones come back in `Gains.secrets_used`).
    - Shop powers: Varden, Enhance-o, Azshara → Naga Conquest, Jaraxxus (`Gains.dealt`) →
      Nether Portal, Vashj, Holmes, Barov, Cariel, Galewing, Tavish.
    - Combat powers: Floop (`Side.mate`), Wagtoggle, Bru'kan (4 Elements), Tamsin
      (`Side.tamsin`).
    - Bigglesworth: gets a minion from each eliminated warband (`Game::bigglesworth`).
    - Assumptions are at the top of `heroes2.rs`. The ones with least support: Wagtoggle's
      scaling (no game of hers in the logs), Scabbs using the last opponent instead of the
      next one, and Barov 60% / Holmes 75% guess rates.
  - Fixed (older bug, exposed by the new hero draws): a triple whose three copies were all
    on the board put the golden into a full hand (11 cards). The triple now waits for hand
    space (assumption).
  - Checks:
    - All tests pass, including `search_beats_the_scripted_bots`, which failed in the last
      entry. That run was at 500 lobbies; its margin is still small, so it may fail again
      on noise.
    - validate 92.7% and outcomes 0.945, both unchanged.
    - No panics in 1,500 Duos and 1,500 solo lobbies. `tests/heroes2.rs` plays 48 lobbies
      with only the new heroes; the bots used the new powers 1,539 times.
  - Left: 12 heroes, which wait for the sets they need. E.T.C. needs Buddies; Tickatus and
    Silas need Darkmoon Prizes; Raynor, Artanis and Kerrigan need StarCraft; Marin and
    Buttons need Trinkets; Tras'tath and Xavius need Dark Gifts; Denathrius needs Quests.
    Putricide needs the Creation parts, which aren't in the card data.
  - Next: phase 3, Darkmoon Prizes, then Dark Gifts.
- **2026-12-18, phase 3: Darkmoon Prizes** (`src/darkmoon.rs`, `tests/darkmoon.rs`):
  - All 33 Prize spells (`BGS_Treasures_*` with a Prize Tier, 1–4) work, through one new
    variant, `Sp::Prize(Pz)`. Evolving Tavern and Big Brann Play were already in.
    - Prizes are not Tavern spells: no "+A/+H to Tavern spells" bonus, and they don't come
      from the pool.
    - Seat state for "this game" / "this turn" effects is in `Seat.dm` (`DmState`): free
      Refreshes each turn, Unlimited Coins, Friends and Family, Reserve Prices, New
      Recruit's extra slot, the queue of Prize Discovers, and Timewarped Big Winner's
      repeats.
  - New Discover mode `DISC_PRIZE`: the pick goes to the hand as a fresh card. Several
    Prize Discovers queue up one after another (Big Winner: Tiers 1, 2, 3).
  - Sources:
    - Tickatus (hero): Prize Tier = turn / 4 (assumption).
    - Silas: one Ticket per new Tavern; 3 Tickets Discover a minion of your Tier
      (assumption).
    - Timewarped Tickatus (Activate 3). Timewarped Big Winner (every 3 turns).
  - Real-game link: Fantastic Bellhop's Reserve Prices (2026-12-17 16:01 game) now does
    something. Tickatus' schedule can't be checked: he was only an opponent, and opponents'
    shops aren't in the log.
  - Coverage:
    - Heroes 115/125.
    - Timewarp Minor spells 21/23, Major minions 90/95.
  - Checks:
    - All tests pass, including search.
    - validate 92.7% and outcomes 0.945, both unchanged.
    - No panics in 1,500 Duos and 1,500 solo lobbies.
  - Not yet: the Prize sources in other sets. Ticket Collector and Hand of Fate are
    Buddies; Tickatus Sticker and Triple Prize are Trinkets; A Faire Reward, Up-Prizing and
    Darkmoon Faire Prizes are anomalies, and the engine models no anomalies.
  - Next: Dark Gifts (Xavius, Tras'tath, Telescope, Fuel, Rite, Wallow, Sr. Scout).
- **2026-12-18, phase 4: Dark Gifts** (`src/darkgift.rs`, `tests/darkgift.rs`):
  - Gifts are `Attached::Gift { g, n }`. `g` is the number in `BG36_MidGameEffect_000t{N}`
    (1 for the bare id); `n` is a counter.
  - 33 of the 47 Gifts are modelled and offered. Those with a Deathrattle run through
    `run_deathrattle`.
    - Start of Combat Gifts resolve after the hero powers and before the minions'
      (`darkgift::soc`).
    - Rally Gifts work on any attacker, even without the Rally keyword.
    - Shop hooks: start of turn, end of turn, card played.
    - The "for each … this game" Gifts are added in `Warband::of`.
  - Not modelled: Toreth's Blessing, Time Turning, Amalgamation (32 logged combats have it
    on Balinda, so it's the top candidate), Death's Embrace, Tarecgosa's Blessing,
    Invulnerability, Sunken Persistence, Polarization, Efficiency.
  - New Discover mode `DISC_GIFT`, with each option's Gift in `Seat.dg.offer`. Discovers
    that wait behind another now open from `next_discover`; the Prize queue does too.
  - Sources:
    - Heroes: Xavius (turns 4, 8, …), Tras'tath (Tier 5, locked until turn 7).
    - Timewarp: Telescope, Fuel, Rite of Atrocity (best of 3 Gifts), Wallow (Activate), Sr.
      Scout (sold; Tier 2 +1 per turn).
  - Validation harness: logged Gift enchantments now become Gifts (`code_logged`).
    - Measured: some enchantments record a Gift's result, not the Gift: `te3`, `t61e2`,
      `t81e2`, `t9e2`, `t89e`. Mapping them too dropped validate to 90.3%; they're left out.
    - Fixed my own regression: the harness de-duplicated every attached enchantment, so two
      Unholy Rituals summoned one Skeleton. Only Gifts are de-duplicated now.
  - Coverage:
    - Heroes 117/125.
    - Timewarp Minor 65/78 minions, 22/23 spells; Major 91/95 minions, 15/19 spells.
  - Checks:
    - validate: Start-of-Combat stages that match went from 6/14 to 8/14; steps 92.7%
      (unchanged).
    - outcomes went from 0.945 to 0.944. 2026-12-18_10-10-05 r10/r11 (Offensive Sacrifice
      with 2 Titus) moved 0.977 → 0.929 and 0.849 → 0.745. In the log all three triggers
      went to the same minion (Wallow 164 → 704); the engine picks a random friendly minion
      each time. Open: is the target chosen once per death? One example can't tell.
    - All tests pass. No panics in 1,500 Duos and 1,500 solo lobbies.
  - Next: StarCraft (Raynor, Artanis, Kerrigan), Quests (Denathrius), Buddies (E.T.C.),
    Trinkets (Marin, Buttons).
- **2026-12-19, phase 5: StarCraft** (`src/starcraft.rs`, `tests/starcraft.rs`):
  - Jim Raynor: starts with a 2/2 Battlecruiser. Each Refresh adds a Battlecruiser Upgrade
    (`Sp::BcUpgrade`) of your Tier to the Tavern.
    - The Upgrade state lives on the Battlecruiser: `sd[0]` Yamato damage, `sd[1]`
      Ballistics Attack, `sd[2]` Caduceus amount, `sd[3]` flags (Construction, Bunker,
      Missile Pod, Ultra-Capacitor).
    - Ultra-Capacitor uses the existing `full_reborn`. Advanced Construction makes 1
      Upgrade a turn free (`hero.sd[1]` marks its use).
  - Artanis: Discover 1 of 2 Protoss at the start (`DISC_PROTOSS`); it is given after 14
    buys.
    - Protoss: Colossus (Rally hits the target's neighbours), Carrier (Avenge 4
      Interceptor), Immortal (SoC adjacent stats), Void Ray (every friendly attack: +5
      Attack to it and the attacker, permanently), Mothership and Timewarped Mothership
      (Avenge: a random Protoss).
  - Kerrigan: starts with a Larva. Each turn the left-most morphing Zerg Discovers its
    form (`DISC_MORPH`; 3 options from the unlocked tiers), keeping stats and enchantments.
    - Spawning Pool → Evolution Chamber → Ultralisk Cavern unlock Tiers 2 and 3. The cost
      drops by 1 each turn.
    - All 9 Zerg forms are modelled. Viper is Immune while attacking (`single_attack`),
      Mutalisk triggers on any friendly kill, Ultralisk has Cleave.
  - New hook: `starcraft::attack` runs for every attacker (before the Rally keyword
    check). It handles Void Ray, Battlecruiser Ballistics, Hydralisk and Colossus.
  - Assumptions, because the wiki gives no numbers (my judgement):
    - Colossus: +1 damage per 5 Gold spent.
    - Carrier: the Interceptor gets +2/+2 per Avenge.
    - Lift Off: only the Refresh action adds an Upgrade, not the new Tavern each turn.
    - Upgrade kinds are drawn uniformly.
  - Buddies (Tychus, Probius, Broken Horn) wait for the Buddies batch.
  - Coverage:
    - Heroes 120/125.
    - Timewarp Minor 66/78 minions (Timewarped Mothership).
  - Checks:
    - validate 92.7%, SoC 8/14; outcomes 0.944 (both unchanged: no StarCraft minion fights
      in the logs except one opponent's Mothership).
    - No panics in 1,500 Duos and 1,500 solo lobbies. The 60 StarCraft-only lobbies in
      the tests pass `check()`.
    - All other tests pass. `search_beats_the_scripted_bots` FAILS again, on solo only:
      search 4.112±0.190 vs curve 4.460±0.180. Search still places better, but the
      intervals overlap by 0.02; Duos passed. This is the known small margin (see the
      2026-12-18 entries); the test is unchanged. Open: whether the new heroes' choices
      (Larva, Protoss, Upgrades) are weak in the search rollouts.
  - Next: Quests (Denathrius), Buddies, Trinkets.
- **2026-12-19, phase 6: Quests** (`src/quests.rs`, `tests/quests.rs`):
  - Sire Denathrius: at the start, Discover 1 of 2 Quest + Reward pairs (`DISC_QUEST`,
    the Rewards in `Seat.qs.offer`). Completing the Quest adds the Reward to
    `Seat.qs.rewards`, which also holds per-Reward counters.
  - Requirements: each Quest's QUEST_PROGRESS_TOTAL from the card data. Measured: both
    logged Denathrius Quests used exactly that total (Dust for Prints 23 with Hidden
    Treasure Vault, Invite the Guests 6). Unknown whether any Reward changes it.
  - Quests: 18 of 20. Left out: Find the Murder Weapon (stat-gain events aren't
    tracked) and Close the Case (win the game).
    - Progress comes from shop hooks: Refresh, buy, sell, card played/added, Gold spent,
      end of turn.
    - It also comes from after-combat Gains. New counters: `summons`, `taunt_hit`, `drs`,
      `kills`; existing: `deaths`, `attacks`.
    - Pressure the Authorities reads the warband's total Attack.
  - Rewards: 35 modelled, and only those are offered. Not modelled, so not offered:
    - Buddies or Trinkets: Partner in Crime, Quaint Boutique, Jumbo Warehouse, Open
      Auditions.
    - "Get a copy of X" Rewards: Ghastly Mask, War Horn, Tombs, Rallying Cry, Secret
      Culprit.
    - Yogg wheel, Wisdomball, Ethereal Evidence, Exquisite Conch, Pilfered Lamps, the
      Spellcraft Rewards, Enhance-a-matic, Zerus, Blood Goblet, Accelerators, Gilded
      Rewards, Tumbling Disaster, Stable Amalgamation, Righteous Charge, Grim Freshener,
      Norgannon, Magicfin, Cosmic Reward, Untamed Sorcery, Temporal Tampering, Splitting
      Scroll, Golden Forge, Golden Kobold.
  - Combat:
    - Smoking Gun, Volatile Venom (+7/+7) and Stolen Gold apply in `Warband::of`.
    - Staff of Origination and Evil Twin run at Start of Combat, before the SoC spells.
    - Venom destroys the attacker after each attack (`quests::after_attack`).
    - Ritual Dagger, Boom Squad and Cycle of Energy run from the deaths hook.
  - Assumptions are listed in the module header (Cooked Book +1/+1, Smelting Chamber
    improves only after a Golden, Mirror Shield's Divine Shield applies when bought, …).
  - Bot fix found by the StarCraft lobby test: CurveBot sold its 2/2 Battlecruiser, so
    few Raynor seats ever bought an Upgrade.
    - `bots::mval` now adds the Battlecruiser's Upgrades (+15 base) and +8 for a Zerg.
    - The test now counts seats whose Battlecruiser was upgraded at any point, with a
      stricter bar (>60 seats), instead of upgraded Battlecruisers left at the end.
  - Probe of 80 CurveBot lobbies: every Quest gets completed. Sort It All Out finishes only
    3/32 times (the bots don't order by Attack); Cry for Help 12/34; Track the Footprints
    17/49.
  - Coverage: Heroes 121/125 (left: Putricide, E.T.C., Marin, Buttons).
  - Checks:
    - validate 92.7%, SoC 8/14; outcomes 0.944 (unchanged).
    - All tests pass apart from the search strength test (below). No panics in 1,500
      Duos and 1,500 solo lobbies.
    - Search strength test (solo, after the `mval` change): search 4.187±0.188 vs curve
      4.523±0.184. Still FAILS, by the same small overlap; Duos passes; test unchanged.
  - Next: Buddies (E.T.C.), Trinkets.
- **2026-12-19, phase 7: Buddies** (`src/buddies.rs`, `tests/buddies.rs`):
  - E.T.C. (`Hp::Etc`, BG25_HERO_105p): from Tier 2, Discover 1 of 3 different modelled
    Buddies of your Tier or lower (plain copy, `DISC_COPY`).
  - 60 Buddies are modelled (`buddies::modelled`), and E.T.C. offers only those:
    - 42 shop effects (`TwS::B*`) and 12 combat effects (`TwF::B*`) on the Timewarp
      dispatch (twfx → twmajor → morefx → starcraft → buddies). This also covers
      Timewarped Lei, Timewarped Probius and Timewarped Spirit of Air.
    - 7 reuse an existing Timewarped copy (`buddies::REUSED`): Kil'rek, Vaelastrasz,
      Loyal Henchman, Tamuzo, Shining Sailor, Snow Elemental, Evergreen Botani.
    - Shop hooks: battlecry, end of turn, start of turn, bought, sold, card played,
      magnetized, Gold spent, Refresh.
    - Combat: Start of Combat (Gadrin, Taggawag), deathrattles, Rally (Tuskarr), kill
      (Icesnarl), deaths (Monstrosity, Shadowy Construct), Taunt attacked (Treant).
  - Not modelled:
    - Buddies that only work with their own hero's power.
    - Buddies that need state the engine lacks: hero damage, stat-gain events, the
      teammate's hero, the Yogg wheel, hats, Frozen Tavern cards, Undead Creations.
  - The assumptions are listed in the module header (my judgement). For example:
    - Halfus: 50% Pass.
    - Broken Horn: the bot's pick among 3 random Zerg, which doesn't morph.
    - Ticket Collector: the next Tickatus Prize Tier.
    - Malorne: +1/+1 per 3 Gold spent.
  - Fix: Lei and Maxwell asked for `<hero>_Buddy` with `db.id`, which panics on an
    unknown id (the panic showed up in three existing test binaries). New
    `CardDb::try_id` returns `None` instead. It is now used there, for the Raynor
    Upgrades and for the Quest and Reward lists, where the old `c != 0` check could
    never trigger.
  - Coverage: Heroes 122/125 (left: Putricide, Marin, Buttons).
  - Checks:
    - validate 1253/1350 (92.8%, +1), SoC 8/14; outcomes 0.944.
    - All tests pass, including `search_beats_the_scripted_bots` (passed in 278 s; it
      failed on solo in the two runs before, so the margin is still small). No panics in
      1,500 Duos and 1,500 solo lobbies. The 60 E.T.C.-only lobbies in the tests pass `check()`.
  - Next: Trinkets (Marin, Buttons; Quaint Boutique / Jumbo Warehouse Rewards).
- **2026-12-19, phase 8: Trinkets** (`src/trinkets.rs`, `tests/trinkets.rs`):
  - Marin (`Hp::Marin`, BG30_HERO_304p) opens a Lesser Trinket shop on turn 5. Buttons
    (`Hp::Buttons`, BG32_HERO_002p) opens a Greater one on turn 8. The Quest Rewards Quaint
    Boutique / Jumbo Warehouse give 4 Gold and a shop at the start of the next turn (Quest
    Rewards: 37 modelled).
  - Facts: a shop offers 4 Trinkets ("Buy a Lesser Trinket: Choose from 4…"; measured: the
    logged Marin offer had 4) and the price is the Trinket's COST.
    - In the card data, Lesser = SPELL_SCHOOL 11 and Greater = 12. Pooled Trinkets carry
      BACON_TRINKET (241). A BACON_SUBSET tribe gates a Trinket, and some are Duos-only.
    - The logged offer mixed four card sets, so every tagged Trinket counts as poolable.
  - 140 of 241 are modelled (80 Lesser, 60 Greater; 121 behaviours), and only those are
    offered. The id table is generated from the card data.
    - The shop is the Discover mode `DISC_TRINKET` (21). When a Discover is already open,
      the shop waits in `TState.queue` (handled by `next_discover`).
    - Shop hooks: start/end of turn, Refresh, refill, buy, sell, card played, spell on a
      minion, Battlecry, Gold spent, discard, price, after combat.
    - Combat: `Warband.tk` / `Side.tk` with per-combat counters `Side.tkc`.
      - Start of Combat: Holy Mallet, Training Certificate, Baleful Incense, Anvil, Bronze
        Timepiece, Protective Ring, Lightfeather, Myrmidon, Fang Anklet, Rivendare.
      - Summon: Mama Bear, Slamma, Reinforced Shield. Attack: Faerie Dragon Scale.
        Deaths: Staff of the Scourge.
      - "Your minions have": Artisanal Urn, Hammer of Twilight, Dramaloc (in `Warband::of`).
    - "Replace this with a Greater <tribe> Trinket" (Rune, Dragonhead Staff, Quartermaster's
      Hook, Ruby Tusk, Soul Battery) and Trip Vouchers / Ornate Clock (a later shop).
  - Not modelled (not offered): Trinkets that need Spellcraft, the Yogg wheel,
    Health-instead-of-Gold buying, the teammate's Trinket or warband, a second Hero Power,
    Undead Creations, Dark Gift or Timewarp Discovers, "trigger an extra time" rules, hero
    damage outside combat, or a Portrait card / twist the engine lacks.
  - Assumptions are listed in the module header (my judgement). For example:
    - The price is paid at the start of the turn.
    - Portable Factory and Innkeeper's Hearth pick at random (no Discover).
    - Numbers the card text lacks: Phrasebook, Gyroblade, Cheese Wheel, and how Gold Mallet,
      Hammer and Panpipes improve.
  - Bug found by the lobby test: Shrine of Evolution dropped the replaced minions instead
    of returning them to the pool (the pool check caught it).
  - Rule bot: `trinkets::pick`, the best affordable value (a tribe fit raises it).
  - Lobby test: 413 of 480 Marin/Buttons seats end with a Trinket.
  - Coverage: Heroes 124/125 (left: Putricide, whose Creation parts aren't in the card data).
  - Checks:
    - validate 1253/1350 (92.8%), SoC 8/14; outcomes 0.944 (both unchanged).
    - No panics in 1,500 Duos and 1,500 solo lobbies (they now draft Marin and Buttons).
    - FAILS: `lobbies_with_starcraft_heroes` counts exactly 60 seats with an upgraded
      Battlecruiser and needs >60.
      - Cause: Marin and Buttons joined `heroes::implemented`, so the draft shifts the
        random stream.
      - Measured over other seed blocks: 60, 65, 73, 61. The bar set in phase 6 sits at the
        bottom of that range. Raynor's code is unchanged.
      - The user chose a bar of >50 (2026-12-19); the test passes again.
    - Bug found by the search test: `played()` kept the board position across
      `card_played`, where a Trinket can give a card that completes a triple and removes
      board minions (index out of bounds). It now looks the minion up again.
    - `search_beats_the_scripted_bots` (after the fix): no crash; FAILS on solo again,
      search 4.217±0.193 vs curve 4.482±0.186 (Duos passes). Same small margin as before.
- 2026-12-19: Start of Combat mismatches fixed: validate SoC 8/14 → 13/14.
  - Validator:
    - Passes the logged SoC spells (Upper Hand etc.).
    - Imports the "Tavern spells give extra" player tags (`Soc.spell`; extract_combats.py
      writes them, combat data regenerated).
    - Random SoC effects (Upper Hand's target, Mantid Queen's keyword) can't match one
      seed, so a stage counts as matched if any of 64 seeds reproduces the log. Seed 7 alone
      is reported too: 11/14.
  - Engine fixes (all checked against the log):
    - Fire-forged Evoker improves when a Tavern spell is cast (it never did) and when
      Runic Arcanist casts Shiny Rings in combat.
    - Golden Persistent Poet's doubling happens during combat: Dragons next to it re-gain
      the Attack/Health they gained since the last check (`poet_sync`). It used to be a
      flat keep factor.
    - Reborn keeps the card's max Health and comes back with 1 Health. The log shows
      HEALTH unchanged and DAMAGE = max-1. This fixed Teron's r11 SoC.
    - Timewarped Tamuzo doubles max Health, not current Health.
    - Dark Gifts: `code_logged` had Admiration (9) and Worship (89) the wrong way round.
      Per the card text, the Gift is `t9e2` / `t89e` and the `+{0}/+{1}` result is
      `t9e` / `t89e2`. Logged Admiration and Worship Gifts were being dropped.
    - Gift SoC effects now trigger in board order together with the minions' own SoC.
      Before, they ran in a separate phase before the minions. Measured: an Admiration
      Weaver gained the Attack its left neighbour (a Mantid Queen) had after that Queen's
      own SoC. A minion's own effect goes before its Gift's (my judgement).
  - Left: 2026-12-17_16-01-26 r13, the opponent's Sandy. It copies the teammate's
    highest-Health minion, and that teammate never fought in the combat, so their board
    isn't in the log. This is a data limitation.
  - Checks:
    - Steps 1253 → 1258/1350 (93.2%); first attacker 124/124; outcomes 0.944
      (unchanged).
    - Full suite passes (StarCraft bar now >50).
    - No panics in 1,500 Duos and 1,500 solo lobbies.
    - `search_beats_the_scripted_bots` passes (2 runs, solo and Duos). It failed on solo
      after phase 8. The margin is still narrow: this probably reflects the changed combat
      rules rather than a real gain (my judgement).
- 2026-12-19: patch readiness, self-play speed, retraining.
  - Patch tooling (see "Patch workflow"):
    - `src/patch.rs` and `bin/patch`, the per-version archive in export_cards.py, and
      `CardDef.trinket` from BACON_TRINKET. Trinkets are offered only while the client
      pools them; before, a patch removing one would have left it in the engine.
    - `Mlp::remap_sparse` and `features::fit_network`. The league and the examples load
      networks through it, where they used to assert that the card list was identical.
    - Card inputs now also cover Tavern spells and Timewarped cards. Spells in the hand
      used to have no input. A network gains these inputs at zero.
      - The card-input count went from 846 to 1734 (3 blocks of 578).
    - `cards::keyword_only` moved from the coverage example into the library.
    - `tests/patch.rs` (5 tests) applies a simulated patch to the export: a coded card's
      text changed, a minion removed from the pool, an Attack change, a new minion, a
      Trinket's pool tag removed. It checks the report, the engine's pools, the card inputs
      and that a trained network carries over (the same prediction for unchanged cards).
    - Bug found by the code-id check: golden Timewarped Glowscale gave
      `BG34_Giant_035_Gt`, an id that doesn't exist, so it silently gave nothing. Fixed to
      `BG34_Giant_035t_G`. Also dropped the dead `BGS_012_G` alias.
  - Self-play speed (measured with `sample` and per-fight timing):
    - A 300-game league generation took 513 s of self-play, against about 6 s per 300
      games in December's leagues.
    - Cause: Timewarped Replicator re-summoned itself on every death. Two Replicators
      traded until the 10,000-step limit, and 1% of fights took 74% of the time.
    - Fix: its Deathrattle needs {0} hand cards and discards them from the combat's copy
      of the hand. With fewer cards, nothing is summoned (my judgement of "discard … to
      summon"). A golden one summons one golden copy, not two plain ones.
      - Test: `replicator_pays_its_discard_so_the_chain_ends`.
    - mimalloc as the global allocator: the macOS allocator took about 28% of the time.
      This change alone made the run 24% faster, with identical fight counts.
    - `CardDb.pooled`: random-pool picks in combat filter the pooled cards instead of all
      6,211 (same order, so the same results).
    - Result: mean fight 10 µs → 2.2 µs; the fine example 98 s → 18 s; league self-play
      for 300 games 513 s → 21 s.
  - Checks:
    - Suite 189 passed + 1 new; validate 1258/1350 and SoC 13/14; outcomes 0.944
      (unchanged).
    - No panics in 1,500 + 1,500 lobbies.
  - Old network on the current engine (100 lobbies, rough): the card-input network
    duos_cards/gen4 places 2.33 against curve 2.54. In December it was about 1.5 places
    ahead of curve, so the new mechanics made the old network nearly useless.
  - Retrain started: `league gens=4 games=10000 eval=3000 fine cards
    from=../data/league/duos_cards/gen4.json dir=duos_2026-12-19`.
  - M7, first version: the user's real games as engine states.
    - `tools/extract_states.py` → `data/states/<game>.json`, one state per round:
      - the user's board (stats, golden, 5 logged keywords), hand, tier, gold, health;
      - every player's tier and team health;
      - other players' boards from combat stages: this round's for those who fought,
        else the last one seen;
      - the first shop, the start gold, the actions, and `hand_extra` (cards that came
        into the hand between rounds, inferred up to the first decision).
    - `src/real.rs`:
      - `game_at` builds the end-of-shop state as a `Game`: the user in seat 0, the
        teammate in seat 1, the other teams after.
      - `shop_start` builds the start of the next shop phase with the logged shop.
      - Both clear any Discover opened by hero setup (Marin, Tras'tath).
    - Tier-up costs come from the per-round tiers, using the engine's rule (base price at
      the upgrade, −1 a round). The test checks this against every upgrade round.
    - `bin/realgames` reports the network's expected team place per round, with win
      rates against each team (`data/real/value_on_real_games.md`).
    - `bin/realchoices` scores every legal first move of each round the way the value bot
      judges a choice (apply it, the best plan finishes the turn, network). It reports the
      rank of the user's actual first move (`data/real/choices_on_real_games.md`).
      - Rebuildable: 73 of 75 rounds. The other 2 play a card the log doesn't show
        arriving.
    - `tests/real.rs`, 3 tests:
      - every logged round becomes a valid state, card for card;
      - tier-up costs;
      - shop-start shops match the logged ones, and ≥95% of first buys, upgrades and
        refreshes are legal.
    - Limits (facts of the data):
      - Only the opponent fought this round has a current board; the others are 1+
        rounds stale, so win rates against them are optimistic.
      - No enchantments or counters on minions.
      - The previous combat's effects on the user's board aren't applied at shop start.
    - With the old network (duos_cards/gen4): expected place 3.30 / 3.06 / 2.43 in rounds
      1-4 / 5-8 / 9+, against actual 2.33 / 2.33 / 2.24 (6 complete games).
      - The user's first move was the network's best in 8% of 73 decisions; the moves
        differ by about 0.1 place.
      - Read nothing into this yet: that network is nearly useless on the current engine
        (see above).
  - Retrain result (`data/league/duos_2026-12-19/`, log.md there), measured, ± about 0.04:
    - Self-play took 11–27 min a generation (10,000 Duos games, sharing the CPU).
    - R² is 0.24–0.25, against 0.38–0.39 in December's leagues: outcomes in the current
      world are less predictable from these inputs.

    | gen | vs previous gen | curve |
    |---|---|---|
    | 1 | **1.88 vs 2.35** (gen 0 = duos_cards/gen4) | 2.92 |
    | 2 | **1.58 vs 2.20** | 3.04 |
    | 3 | 1.73 vs 1.68 (level / slightly worse) | 3.18 |
    | 4 | **1.70 vs 1.79** | 3.16 |

    - All together (6,000 lobbies): gen 4 2.00, gen 2 2.01, gen 3 2.17, gen 1 2.61,
      gen 0 2.78, curve 3.41. Gen 4 and gen 2 are level; gen 4 is the default network
      for `realgames` / `realchoices`.
    - Best network: `data/league/duos_2026-12-19/gen4.json`.
  - Real games with gen 4:
    - Expected place 2.46 / 2.15 / 1.81 in rounds 1-4 / 5-8 / 9+, against actual 2.33 /
      2.33 / 2.24. Mean absolute error 0.89 / 0.90 / 0.71 places (6 complete games).
    - Gen 1 was 2.23 / 1.55 / 1.58. Still optimistic late, probably from stale opponent
      boards and bot-trained expectations (my judgement).
    - First moves: the user's move was gen 4's best in 3% of 73 decisions, with a mean
      gap of 0.08 places. The network scores first moves within about 0.1 place of each
      other, so this doesn't separate good and bad decisions yet.
  - **Next:**
    1. Stale opponent boards in `real.rs`: down-weight or age them; check the late-game
       optimism against that.
    2. A sharper choice signal: more combat sims for the win-rate feature, and the
       search instead of single network calls for choices.
    3. Rerun `search_beats_the_scripted_bots` with gen 4 over many lobbies.
  - Follow-up on the real-game reports:
    - Stale opponent boards are aged (`real::AGE_GROWTH` = ×1.5 Attack/Health per round
      since seen).
      - Measured: the mean stats per minion of the same player between sightings grew
        ×1.51 a round (165 pairs); whole boards ×1.7.
      - Rounds 9+: expected place 1.81 → 1.96 (actual 2.24), error 0.71 → 0.64.
      - Per game, the last round's expected place mostly ranks the games right (win 1.02,
        3rd place 2.91).
      - The miss is the A. F. Kay game: at 15 health, the team lost a full 15-damage
        combat and went out 4th, while the network said about 1.8. It underweights lethal
        risk at low health.
    - `shop_start` now runs the engine's start of turn for every seat (gold, shops),
      then sets the user's seat from the log. `real::score_moves`, `group` and `user_move`
      moved from the binary into the library (test:
      `first_moves_are_scored_sorted_and_repeatable`).
    - `realchoices reps= sims=`: scores are means over seeds with a standard error.
      - Seed noise is small (SE ≈ 0.011 places).
      - The rankings are stable: the network's top move is the same with 2 or 16 combats
        per opponent in 68 of 73 decisions.
      - Its preferences are skewed: its first move is never a tier-up (the user's 17 of
        73) and often a sell (21 of 73, even in rounds 3-5).
    - `bin/realrollouts n=256` (about 7 min): the user's first move and the network's
      best, each played out to the end of the game 256 times with paired seeds. Value
      bots (gen 4) play every seat. Result in `data/real/rollouts_on_real_games.md`:
      - 70 decisions differ. The network's move was better beyond 2 SE in 4, the user's
        in 1, and within noise in 65. About 3 such results are expected by chance alone
        among 70 tests.
      - Mean difference +0.016 places in favour of the network's move, though it
        predicted +0.087.
      - **Correlation between predicted and played-out gaps: −0.05.**
      - Reading (my judgement): the network's first-move scores carry no usable signal
        about which move is better. Its gaps of about 0.1 place are mostly bias, not
        effect. The user's first moves are about as good as the network's within this
        engine.
      - So choices can't be judged by single network calls; they need rollouts (search)
        or a network trained on targets where choices matter.
    - **Next:**
      1. Train the network to separate choices: targets from paired rollouts (the
         played-out difference between moves), i.e. expert iteration with rollouts as
         the expert.
      2. Use `realrollouts` as the yardstick. A new network counts as better at choices
         only if its predicted gaps correlate with the played-out ones.
      3. A lethal-risk input (health against the largest likely hit).
      4. Rerun `search_beats_the_scripted_bots` with gen4 over many lobbies.
- 2026-12-19: whole turns compared with real play; the bot now spends leftover Gold.
  - `realturns` (new): the user's logged whole turn vs the ValueBot's turn from the same
    shop, each followed by a paired play-out (value bots on all seats, n=256 per turn).
    Report: `data/real/turns_on_real_games.md`.
  - **Before (gen4, 76 turns, measured):**
    - The user's turn was better beyond 2 SE in 24 turns, the bot's in 3.
    - Mean −0.059 places in the user's favour; the network predicted −0.013.
    - Correlation of predicted and played-out gap: 0.28. That is better than for single
      first moves (−0.05).
    - Control: 7 turns that ended with identical boards gave +0.02 on average (mostly 0.00).
    - From round 6 on: user better in 19 turns, bot in 2.
    - Gold left at the end of turn over 76 turns: bot 224, user 7. The bot ended 24 turns
      with ≥3 Gold.
  - Fix: `CurveBot.spend`. With leftover Gold it tiers up if it can, otherwise it refreshes
    while it can still buy after that. It is on for all `value::plans`; `CurveBot::new()`
    keeps it off.
    - Arena (`examples/spend.rs`, 5,000 Duos lobbies, measured):

      | bot | mean place | 1st % |
      |---|---|---:|
      | value + spend | 2.136 ±0.029 | 34.7% |
      | value | 2.203 ±0.029 | 32.5% |
      | curve + spend | 2.823 ±0.030 | 16.6% |
      | curve | 2.838 ±0.030 | 16.3% |
  - **After (spend on, same network, measured):**
    - User better in 22 turns, bot in 6. Mean −0.048; the network predicted −0.023;
      correlation 0.28.
    - Gold left: bot 94, user 7.
    - The old report is kept as `data/real/turns_on_real_games.nospend.md`.
  - Suite: 194 passed.
  - Reading (my judgement): unspent Gold was a real, simple leak, but it explains only a
    small part of the gap. The rest comes from what the bot buys and keeps, and the value
    network can't rank those choices. Next steps are unchanged: rollout targets
    (expert iteration), then the network is retrained with spend on.
- 2026-12-19: expert iteration, first round (rollouts as the expert).
  - New: `src/expert.rs`, `bin/expert` (collect / train / score), `Mlp::train_groups`
    (values plus differences inside a group, weight `w`), `examples/versus.rs`
    (networks against each other), and `tests/expert.rs`.
  - Data (measured): 3,000 self-play games, one position each at a random round 1–12.
    - Each position has up to 6 distinct candidate turns from `value::plans`: gen4's
      favourite plus random others.
    - Each candidate was played out 32 times with paired seeds.
    - 2,510 positions in 87 minutes: `data/expert/groups_seed1.json`.
  - How much the candidate turns really differ (calculated: observed spread minus the
    noise of the paired play-outs):

    | rounds | true SD between candidates (places) | best possible corr |
    |---|---:|---:|
    | 2–3 | 0.03 | 0.19 |
    | 4–5 | 0.06 | 0.34 |
    | 6–7 | 0.09 | 0.51 |
    | 8–9 | 0.13 | 0.75 |
    | 10–11 | 0.09 | 0.75 |
    | 12–13 | 0.06 | 0.74 |

    The choice among the 72 plans matters little early on and most around rounds 8–9.
  - Yardstick on 251 held-out positions (measured):
    - gen4: corr 0.23. Rounds 1–5: 0.04; rounds 6+: 0.27.
    - gen4's pick loses 0.11 places to the best candidate; a random pick loses 0.15.
  - Training on these 2,259 positions with w 0–16, 2–6 epochs, lr 1e-4…3e-4:
    - Held-out corr 0.23–0.25. That is not a real gain at this sample size.
    - The pick's loss stays at 0.11–0.12.
    - Training MSE falls while held-out doesn't: the network overfits.
  - Reading (my judgement): one round of data is too small for effects this small.
    - On average gen4 is at about 45% of the reachable correlation.
    - Next: collect more data, only at rounds 6–12 (`min_turn=6`, seed 2, running), and
      train on both sets.
    - If that also fails, the network lacks the inputs that tell the plans apart. Then the
      options are:
      - more distinct candidates (single Buy / Sell swaps);
      - rollouts at decision time instead of the network (search).
  - Second data set (measured): 3,000 games at rounds 6–12 gave 2,669 positions in 91 minutes
    (`groups_seed2.json`).
    - Spread within a position 0.111 places; noise of a difference 0.092.
    - Trained on both sets (4,661 positions): held-out corr 0.28 → 0.32 (w=16, 6 epochs,
      lr 3e-4). The pick's loss went 0.125 → 0.131. Offline: no clear gain.
  - **Arena, the real test (measured, `examples/versus.rs`):**
    - 30,000 Duos lobbies: `data/expert/expert1.json` (w=16) 2.224 ±0.010 vs gen4
      2.321 ±0.011. That is about 0.10 places, and 1st place 31.4% vs 29.2%.
    - Comparing training variants in 30,000 lobbies:

      | network | mean place |
      |---|---:|
      | w=16 | 2.313 |
      | w=0, 3 epochs | 2.326 |
      | gen4 | 2.390 |
      | w=4 with lr 1e-3, overfit | 2.411 |

    - So the gain comes from the averaged play-out targets on positions where the bots
      spend leftover Gold. The difference loss adds nothing measurable. Overtraining loses it.
    - The Elo column hardly differs (it is a sequential update); mean place is the measure.
  - Lesson (my judgement): the offline yardstick (correlation and the pick's loss on
    ~250 held-out positions) is too noisy to judge a network. Use the arena (30,000
    lobbies take ~5 minutes).
  - Real turns with expert1 (spend on, n=256):
    - User better in 18 turns, bot in 4. Mean −0.046; predicted −0.031; corr 0.31.
    - Before (gen4): 22 / 6 / −0.048 / 0.28. A marginal change, and the play-outs differ.
  - Suite: 196 passed.
  - Round 2 (running): `expert collect net=expert1.json min_turn=3 seed=3` →
    `groups_seed3_expert1.json`. Then train expert2 from expert1 on all sets and run the
    arena against expert1 and gen4.
  - Round 2 (measured): expert1 produced 3,000 games at rounds 3–12, giving 2,727
    positions in 68 minutes (`groups_seed3_expert1.json`).
    - Arena, 30,000 lobbies (±0.014):

      | network | mean place |
      |---|---:|
      | expert2_new_only (from expert1, new data only) | 2.322 |
      | expert1 | 2.325 |
      | expert2 (from expert1, all three sets) | 2.352 |
      | gen4 | 2.428 |

    - Round 2 brought no gain. The loop levels off after one step. expert1 stays the best
      network; its lead over gen4 was confirmed a second time (0.10 places).
    - Reading (my judgement): the gain was a one-off. Single game results were replaced by
      averaged play-outs, on positions of bots that spend their Gold. Among the 72 fixed
      plans the network already picks about as well as this amount of data allows.
    - Further gains need choices that the plans don't offer, or search at decision time:
      1. candidates with single Buy / Sell swaps (where the user's turns beat the bot's);
      2. rollouts of the top 2–3 plans in the bot itself (slow; for evaluation and
         coaching, not for self-play volume).
- 2026-12-19: git repository started (`main`; local only).
  - `.gitignore` keeps out `.venv`, `sim/engine/target`, the raw `hs_logs/`, and
    `data/client/` (extracted from the game client: personal use).
  - The empty repo that `cargo init` had made in `sim/engine` was removed.
- 2026-12-19: swap candidates for expert data (`expert collect swaps=N`).
  - A swap is the favourite plan's turn with one Buy / Sell / Pass step changed to
    another legal one; the plan then finishes the turn. `Group.swap` marks swap
    candidates.
  - Sample (measured, 89 positions, expert1, 32 paired play-outs):
    - Swaps vs the favourite: RMS 0.24 places, mean +0.04 (worse); 33% come out better.
    - Other plans vs the favourite: RMS 0.21.
    - So single buys move the result at least as much as the plan choice does.
  - Running: `expert collect games=4000 cands=2 swaps=5 n=32 min_turn=3 seed=4
    net=expert1.json` → `groups_seed4_swaps.json` (about 2 h).
  - Then train from expert1 and run the arena in coarse and fine mode:
    `versus net=a.json,b.json:fine`; fine mode = single Buy / Sell / Pass judged by the
    network, which is where a swap-trained network can pay off.
  - Swap data (measured): 3,686 positions from 4,000 games in 125 minutes
    (`groups_seed4_swaps.json`).
    - Spread 0.141 places; noise 0.111.
    - Held-out corr 0.39 → 0.43, pick loss 0.145 → 0.135 (a random pick loses 0.192).
  - Arena, 20,000 lobbies, normal (coarse) and fine mode (measured, ±0.017):

    | network | fine | coarse |
    |---|---:|---:|
    | expert1 | 1.781 | 2.807 |
    | swap-trained, w=0, 3 epochs | 1.754 | 2.911 |
    | swap-trained, w=16, 6 epochs | 1.894 | 2.939 |

    - Fine mode is about 1 place better than coarse with every network. This was already
      known from M6 (1.65 vs 2.36), but the spend arena, the expert data and the
      real-turn comparison since then all used coarse bots, i.e. not the bot's best play.
    - Swap training: in fine mode +0.03 for w=0 (not significant); in coarse mode it is
      worse.
  - Running: a fine-only arena (gen4, expert1, sw_w0), then `realturns fine` (the bot's
    turn in fine mode).
  - Lesson (my judgement): compare and collect with fine bots from now on; coarse mode is
    only a fast default.
  - Fine-only arena, 20,000 lobbies (measured, ±0.013):

    | network (fine mode) | mean place | 1st % |
    |---|---:|---:|
    | expert3 = swap-trained w=0 (`data/expert/expert3.json`) | 2.074 | 33.0% |
    | expert1 | 2.103 | 32.6% |
    | gen4 | 2.176 | 32.2% |

    - expert3 is ahead of expert1 by 0.03 in two independent arenas: about 2 SE
      combined, probably real but small. Its lead over gen4 is 0.10.
  - Real turns with the bot in fine mode (expert1, n=256, measured):
    - The bot's turn was better in 7 turns, the user's in 14. Mean −0.009 (practically
      even); corr 0.42 (coarse: 0.31).
    - Rounds 1–5 (28 turns): bot 3, user 0, mean +0.037 (the bot is better).
    - Rounds 6+ (48 turns): bot 4, user 14, mean −0.036 (the user is better).
    - Coarse, same network: rounds 6+ bot 3, user 16, mean −0.074.
    - Gold left: bot 62 (coarse 73), user 7.
    - Reading (my judgement): in its best mode the bot is about even with the user's
      turns overall. It is better early and still worse from round 6 on, where the
      user's turns beat it in 14 of 48.
- 2026-12-20: fine-mode league from expert3 (`league gens=3 games=10000 eval=3000 fine cards
  from=expert3 dir=duos_fine_2026-12-19`; about 12 minutes per generation; measured).
  - Each generation against the previous one (3,000 lobbies, ±~0.035):
    - gen1 2.017 vs gen0 (expert3) 1.598;
    - gen2 1.652 vs gen1 1.985;
    - gen3 1.712 vs gen2 1.725.
  - All generations together (±0.028): gen0 = expert3 2.057; gen2 2.165; gen3 2.175;
    gen1 2.488.
  - Held-out R² 0.24–0.25.
  - Result: league training on single game outcomes makes the rollout-trained network
    worse (−0.43 places in gen1). Later generations recover only part of that.
  - Reading (my judgement): averaged play-out targets carry information that the noisy
    one-game labels wash out again. Keep expert3 as the best network. Further training
    should use rollout targets, not plain league self-play.
  - Next options:
    1. Expert data with fine-mode bots for positions and play-outs. That is the bot's
       real play, but about 4–5× slower than coarse (about 8–10 h per 3,000 games).
    2. Import the user's new games, then rerun `validate`, `realturns fine` and the
       round 6+ analysis (where the user still beats the bot).
- 2026-12-20: 11 new games imported (18 total; all Duos, same build 258741).
  - Combats and states re-extracted.
  - On 18 games the engine checks looked worse than on 7 (measured):
    - steps 89.4% (was 93.2%);
    - SoC 46/78 (was 13/14);
    - outcomes P(log) 0.874, log-loss 0.401, 9 surprises.
  - SoC fixes (measured, SoC 46 → 65 / 78):
    1. Duos: both opposing heroes' hero powers sit with one player, so
       `extract_combats.hero_power` could pick the one not fighting (Al'Akir missed). A
       hero power that fires at Start of Combat now sets its side's hero power.
    2. Bru'kan: the log shows the chosen Element as its own hero power
       (`BG22_HERO_001p_t1..t4`). `logdata::hero_power_from` maps it to Embrace the
       Elements with sd[0] = 1..4 (Earth, Fire, Water, Lightning).
    3. Hands at Start of Combat: `soc.hand` (extract_combats `hand()`) feeds `Side.hand` in
       validate and outcomes (Flighty Scout, Choral Mrrrglr, Costume Enthusiast). The log
       names the opponent's hand too (32 / 78 stages).
    4. Teron's copy (Rapid Reanimation) returns to the right of what its original's death
       summons: Deathrattle tokens and its Reborn copy (6 log cases).
       `Side.waiting` now holds (minion, slot, origin eid).
  - After the fixes: outcomes P(log) 0.876, log-loss 0.357, 8 surprises. Steps 89.4%
    (unchanged: those mismatches are mid-combat effects). Suite 196 passed.
  - Open:
    - The 8 outcome surprises. One example: 2026-12-18_20-25-03 r6, a three-stage Duos
      combat logged as a tie that the engine wins 100%. The logged end board belongs to
      stage 1, so check the Duos result inference first.
    - Normal Choral Mrrrglr ends +6/+4 short after a golden one (r11 of 17-08-03).
    - The step mismatches (371 / 3,485). The cards most often present are a long tail with
      no clear culprit.
- 2026-12-20: Brutal Bristlethorn panic fixed (`gold_spent`: a keyword gain can set off
  effects that take board minions; the index is now re-checked inside the loop). It was
  hit by `realturns` on a new game. 0 panics in 1,500 + 1,500 smoke lobbies.
- 2026-12-20: real turns on all 18 games (expert3, bot in fine mode, n=256, 182 turns;
  measured; report `data/real/turns_on_real_games.expert3_fine_18games.md`):

  | rounds | turns | bot better | user better | mean (+ = bot better) |
  |---|---:|---:|---:|---:|
  | 1–5 | 68 | 3 | 2 | −0.003 |
  | 6–9 | 63 | 18 | 15 | +0.077 |
  | 10+ | 51 | 1 | 21 | −0.112 |
  | all | 182 | 22 | 38 | −0.006 |

  - Predicted vs played-out gap: corr 0.59. Gold left: bot 110, user 14.
  - New tool `examples/turnpeek.rs` (game=, round=) shows one turn: start, the user's end
    and the bot's end, with stats, the bot's actions and predicted places.
  - Late game, the user's boards double their stats in one turn with spell and Activate
    chains. Example 2026-12-18_18-39-21 r12, totals 857/898:
    - the user's line: Overconfidence; Squirky on Staffs of Enrichment; Iron Groundskeeper's
      Fortify on Timewarped Ball of Minions; the Ball's Activate onto Timewarped
      Terrorguard → 1,854/1,931;
    - the bot: 1,018/1,074, or tier 6 with 851/893;
    - the network rates the user's end state 1.72 against the bot's 2.23, but fine mode
      looks one action ahead and never reaches it.
  - Changes:
    - Ball of Minions' scripted Activate value: (atk+hp)·golden/2.5 − 2, like Squirky
      (was a flat 4.0).
    - Fine mode also judges Activate abilities (`ValueBot.fine_activate`, default on;
      `versus …:fine:noact` turns it off).
    - Arena, 20,000 lobbies: 2.004 vs 2.007 without (±0.011). No measurable effect;
      kept because it is general.
  - Reading (my judgement): the user's late-game edge is multi-step combo play
    (spell / Activate chains). It needs deeper search inside a turn (sequences of 2–3
    actions, or a plan that builds one stat carry), not more training data. Next
    candidate step.
  - Suite: 196 passed.
- 2026-12-20: deeper search and the real shop buff.
  - `ValueBot.deep` / `deep_from` (fine mode): the best `deep` first actions also try every
    second action (Buy, Sell, Activate, Refresh, spell cast) before the plan finishes.
    - Off by default.
    - turnpeek on three late real turns, deep=4: no better end states (Bru'kan r12 1,008
      vs 851–1,018; Imp r11 214 vs 216), predicted places unchanged.
    - Two steps don't reach the user's 8–10-action combo lines.
  - Bug: `real::shop_start` set the shop buffs to 0. Late shops showed e.g. Orc-estra
    Conductor 16/16 (base 4/4), and refreshes did not keep the game-wide buff either.
    - Fix: `extract_states.py` writes `shop0_stats`. `shop_start` keeps each slot's shown
      buff and sets `fx.tavern_atk/hp` to the smallest buff over the shop's minions;
      tribe and tier buffs are not carried over (assumption).
    - Effect on the bot's end board (totals): Imp r11 216 → 280; Bru'kan r12
      1,018 → 1,133. The user had 799 and 1,854.
    - `realturns` 18 games after the fix (measured):
      - rounds 1–5: bot 3, user 2, mean −0.004;
      - rounds 6–9: bot 18, user 17, mean +0.080;
      - rounds 10+: bot 1, user 22, mean −0.102;
      - all: 22 vs 41, mean −0.002, corr 0.55.
  - How the user's late turns work (from the summaries), e.g. Imp r11:
    - Buy a spell, roll for a Clapper triple; Triple Reward gives Batty Terrorguard.
    - Then 4 Staffs of Enrichment (tavern +2/+2 each) and rerolls, then 5 Methodical
      Madness on Batty Terrorguard, each eating 2 tavern minions of 25–30 stats (plus
      Batty's own eat per spell).
    - Order matters: buff the tavern first, cast the eat spells last, and roll between
      them so there are fresh minions to eat.
  - Reading (my judgement): the scripted plans cast spells as soon as they have them,
    on the "best" target. They don't plan a carry or the order (tavern buffs before eat
    spells, rolls between them). Options:
    - a "carry" plan dimension: one target for all stat spells and transfers, tavern
      buffs before eat effects, hold eat spells until the shop is worth eating;
    - or search over whole spell orderings at the end of a turn (cast order × target),
      which is cheap when only spells are left.
  - Suite: see the commit message.
- 2026-12-20: carry plans (`CurveBot.carry`, 18 extra plans in `value::plans`; 90 in Duos).
  - What carry does:
    - eat spells (Methodical Madness, Corrupted Cupcakes; `bots::is_eat`) are held until
      the end of the turn, after tavern buffs and other spells;
    - a Refresh comes first when the shop has fewer than 2 minions (food);
    - with a full board, Gold goes into the best spell (`spell_value` > 0);
    - single-target stat spells already go to the strongest minion.
  - Arena, 20,000 lobbies, expert3 fine (measured): with carry plans 1.959 ±0.011
    (1st 38.7%) vs without 2.039 ±0.011 (33.8%). That is +0.08 places, about 5 SE.
    `versus …:fine:nocarry` drops them.
  - turnpeek on the user's late turns: Bru'kan r12 predicted 2.17 → 2.04 (user 1.72).
  - Imp r11 unchanged. Both the plain and the carry plan sell Imp-lusionists / Trapped
    Clapper for plain bigger shop minions: `mval` ignores what a minion's Deathrattle or
    effect makes (Imp-lusionist: a Methodical Madness every combat). This is the next gap.
  - Suite: 196 passed.
- 2026-12-20: real turns with carry plans (expert3 fine, n=256; the play-outs use carry
  bots too; measured):

  | rounds | bot better | user better | mean (+ = bot better) |
  |---|---:|---:|---:|
  | 1–5 | 5 | 1 | +0.032 |
  | 6–9 | 19 | 18 | +0.077 |
  | 10+ | 3 | 21 | −0.100 |
  | all | 27 | 40 | +0.011 |

  - corr 0.55; gold left by the bot 93 (110 before).
- 2026-12-20: `CurveBot.effect` (effect worth). Minions whose text is more than keywords
  (`CardDef.effect`) count `effect × tier` (×2 golden) on top of their stats when the
  plans buy, keep or sell.
  - Arena, 20,000 lobbies, expert3 fine with carry (measured, ±0.013):

    | effect | mean place | 1st % |
    |---|---:|---:|
    | 3 | 2.027 | 37.3% |
    | 1 | 2.083 | 32.9% |
    | 0 | 2.180 | 28.3% |

  - Running: 3 vs 5 vs 8. The best value becomes the default in `value::plans`.
  - It doesn't fix the Imp r11 turn (the shop minions have effects too); the
    synergy-specific choice is still open.
  - Second arena (measured, ±0.013): effect 3 → 2.089; 5 → 2.099; 8 → 2.135. Default
    `value::EFFECT = 3.0` for all plans; the scripted `CurveBot::new` stays at 0.
  - tests/expert.rs: "favourite first" now holds among plan candidates only. A swap of the
    favourite may score better; with effect 3 one did, and the old check failed.
    Suite: 196 passed.
- 2026-12-20: real turns with carry plans and effect 3 (expert3 fine, n=256; the play-outs
  use the same bots; measured):
  - rounds 1–5: bot 6, user 6, mean −0.002;
  - rounds 6–9: bot 12, user 17, mean +0.066;
  - rounds 10+: bot 3, user 20, mean −0.079 (was −0.100);
  - all: 21 vs 43, mean 0.000, corr 0.49.
  - The arena gain (+0.15) barely shows here. The play-out opponents got stronger too,
    so these runs aren't directly comparable.
  - Next: expert data with the current plans (carry + effect), then retrain from expert3:
    `expert collect games=4000 cands=3 swaps=4 n=32 min_turn=3 seed=5
    net=expert3.json` → `groups_seed5_carry.json`.
- 2026-12-20: seed5 round result (arena, fine, 20,000 lobbies, measured ±0.013):
  expert4_w0 2.054, expert3 2.066, expert4_both 2.173. No significant gain: expert3
  stays the default; expert iteration with fixed plans has stalled. Next: policy plus
  within-turn search, synergy features. Runs paused at the user's request.
- 2026-12-20: information leaks fixed (branch `rng-honest`; from the Astra review).
  - Fact (code): ValueBot's planning copies kept the game's rng (future shops visible), and
    the features used opponents' current boards. Now: per-decision planning seeds
    (`ValueBot.honest`, `plan_seeds`), last-seen aged opponent boards (`Team::seen`,
    `features::encode_with`), training samples from the real end state (`Bot::turn_done`).
  - Tests: honest choices don't depend on the game's rng (leaky ones do); honest features
    don't change when opponents' current boards change. 198 tests pass.
  - `versus` prints paired per-lobby differences with SE; `…:leak` = old behaviour.
  - First check (60 lobbies, measured): leaky expert3 fine 0.94 ± 0.17 places better than
    honest. Earlier ValueBot results are provisional until re-measured.
- 2026-12-20: more fixes after astra_003 (it reviewed `main` before the leak fix and found
  two more problems; both confirmed in the code):
  - Expert collection: candidate turns ran with the game's rng. Now candidates are turn
    policies chosen under a planning seed; with `Collect.branch` (default) the play-outs
    start before the decision (target = value of the decision). Test: groups don't depend
    on the game's rng (fails with the old code).
  - Duos: seats recruited in seat order, so only the later seat could use a Pass the same
    turn. `Game::recruit_seats` interleaves one action per seat; used by play_turn,
    play_recorded, play_out, expert positions. Tests in `tests/duos_timing.rs`.
  - Arena: one-seat cross-play (`rating::arena_with`, `versus partner=`).
  - 202 tests pass; no panics in 1,000 + 1,000 smoke lobbies.
- 2026-12-20: honest re-measurement (20,000 Duos lobbies each, fine; measured):
  - Leak: honest − leaky expert3 = +0.457 ± 0.011 places.
  - Identical teammates: expert1 2.265, expert3 2.329, expert4_w0 2.341, gen4 2.496,
    curve 3.071 (expert1 − expert3 = −0.064 ± 0.016).
  - One seat + curve partner: expert3 2.382, expert1 2.388, expert4_w0 2.394, gen4 2.513
    (expert nets level; −0.13 vs gen4).
  - Real turns (expert3, honest): 1–5 +0.020, 6–9 +0.014, 10+ −0.090, all −0.013 (bot
    better in 27, user in 39 of 182); corr 0.61.
  - Default network → expert1. Next: realturns with expert1, the four-cell pilot, an honest
    expert round.
- 2026-12-21 (e82a058, after astra_004): expert groups get per-board labels (`reals`
  realizations per candidate, all seats interleaved; `train labels=board`), card-based
  swaps with `swap_hit`, a `dup` divergence check, ± labels in arena tables, and a test
  that choices ignore opponents' unseen purchases. 203 tests pass. Running: expert1 fine vs
  coarse; partner matrix (e1/e3 with partners e1, e3, gen4).
- 2026-12-21 results (measured, 20,000 lobbies): expert1 fine − coarse = −0.330 ± 0.011;
  partner matrix e1 vs e3 seat: −0.029 (partner e1), −0.008 (e3), −0.017 (gen4), each
  ± 0.012; matching interaction not significant. Pilot code (d75ed9f): wider swap kinds,
  `examples/pilot`; 204 tests pass.
- 2026-12-21 pilot (94 late positions, measured): no cell differs (all |d| ≤ 0.015 ± 0.02
  places); rollout picks unstable between batches (21/94 equal). One-step swaps on random
  positions don't matter much; next target the user's real late turns and multi-step lines.
