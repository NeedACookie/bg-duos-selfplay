# HsReplays

Archive + analysis of the user's Hearthstone Battlegrounds games. See README.md for commands.

## Analyzing games
- Start from `data/index.md`, then read `data/games/<id>/summary.md`. Use `game.json` only for
  details the summary omits (e.g. the combat attack sequence).
- `summary.md` ends with a "Card reference" section containing card text from the installed
  game client (default values), so use it rather than memory, since BG cards change every patch. If it has
  a "⚠ Stats differ from the card library" section, trust the in-game stats over the library.
- Rounds: Round N = shop phase (TURN 2N-1) followed by combat (TURN 2N). "Board at end of turn" is
  the board that went into combat. Gold "unspent" is gold left when the shop phase ended.
- Combat result is inferred from hero damage (fallback: surviving minions). "tie" can also be a
  win vs. a dead player's ghost.

- For coaching, use `docs/coach/` (start at README.md): rules/numbers, fundamentals checklist,
  Season-15 meta, per-comp guides, heroes, Duos. Label each claim fact / calculated / measured /
  expert opinion / my judgement. Refresh the library when the patch changes.
- Duos passes are recorded as actions: `pass` (your `BLOCK_START BlockType=DECK_ACTION` on a hand
  card; costs 1 gold) and `received_pass` (a copy marked by unnamed tag 4784=1, then moved to
  your hand by BaconShop8PlayerEnchant). The teammate's own shop isn't in your log.

## Parser notes
- Only `GameState.*` lines are interpreted; raw logs are kept in `power.log.gz` so outputs can be
  regenerated with `python3 -m hsbg reprocess` after fixing the parser.
- Shop actions are detected via the hidden button cards in BLOCK_START entities:
  `TB_BaconShop_DragBuy`, `TB_BaconShop_DragSell`, `TB_BaconShop_8p_Reroll_Button`,
  `TB_BaconShopTechUp0N_Button`, `TB_BaconShopLockAll_Button`.
- Parser was initially written against a synthetic log; verify assumptions against real
  `power.log.gz` files when outputs look wrong.
- Card text templates (client CARD table): `{N}` = TAG_SCRIPT_DATA_NUM_(N+1) (fallback for N>=2:
  default of {N-2}), `@` = counter (builder 7) or normal/alternate-text separator, `|4(a, b)`
  plural. Implemented twice: `fill_text` in hsbg/cards.py and `fillText` in web/cards.js.
- Duos (GT_BATTLEGROUNDS_DUO) still has only two Player entities: you, plus a shared "tavern /
  opponent" player that is renamed to each opponent's name (unknown names bind to it).
  During combat your HERO_ENTITY points at whichever teammate is fighting (fresh hero copies;
  the teammate's minions are copies you control), so "your" hero = HERO_ENTITY outside combat
  (`my_hero()`). Teams share a leaderboard place. Combat is split into `stages`; result
  comes from the log itself: our player's first DAMAGE_DEALT_TO_HERO_LAST_TURN → loss with that
  damage; else the closing hero attack's side wins; a closing minion attack → tie. Damage dealt
  on a win still comes from effective-HP endpoints (only the local player gets that tag).
- Tags the client logs by number get HearthSim's name when it has one (`hsbg/tag_names.json`,
  from `sim/tools/export_tag_names.py`, python-hearthstone, MIT). Most numbers (1068, 1037,
  479, 3085, 1254, ...) are unnamed there too and stay numeric. `sim/tools/guess_tags.py`
  guesses their meaning from correlations across all logs → `sim/data/tag_meanings.md`
  (e.g. 479 ≈ ATK, 3085 ≈ HEALTH, 1037 ≈ CONTROLLER, 1254 ≈ CREATOR; these are guesses, so
  check one in the raw log before relying on it).
- ATTACK blocks often log Target=0: the defender arrives as GameEntity PROPOSED_DEFENDER.
- The client sometimes never logs BLOCK_END (after ARTIFICIAL_HISTORY_INTERRUPT); the parser
  closes blocks by indentation (4 spaces per level).
- `/Applications/Hearthstone/Logs` is a symlink to `hs_logs/` (made by `python3 -m hsbg link-logs`).

## Self-play lab
- `sim/` holds the local BG engine (Rust crate `sim/engine`, `cargo test --release`) and the
  self-learning roadmap. Read `sim/PLAN.md` first; update its Status section after each session.
- Card data for the engine: `.venv/bin/python sim/tools/export_cards.py` (re-run on each patch).
- Reconnects: the client starts a new log folder and re-dumps the game state. `import` joins
  segments with the same server game id (GotoGameServe ... reconnecting=True in
  Hearthstone.log/GameNetLogger.log); merged games store `segments` (line counts) in game.json
  so `reprocess` can split the concatenated power.log.gz again.
