# HsReplays — Hearthstone Battlegrounds game archive for LLM analysis

Captures every Battlegrounds game from Hearthstone's `Power.log`, archives it,
and converts it into compact, LLM-readable files.

## What this repository contains

- `hsbg/`: a parser and archiver for Battlegrounds games from the client's `Power.log`.
- `sim/`: a local Battlegrounds Duos engine (Rust, `sim/engine`) and a self-play
  learning lab. Start with `sim/HANDOFF.md`, then `sim/PLAN.md`.
- `docs/coach/`: coaching notes.
- `ai_communication/`: design discussion between AI assistants working on the project.

**Not included:**
- personal game data (`data/`, `sim/data/{combats,states,real}`);
- card data and images taken from the installed game client (`sim/data/cards_bg.json`,
  `web/assets/`);
- large generated training data.

To regenerate the card data from your own Hearthstone install, run
`.venv/bin/python sim/tools/export_cards.py`. The engine and its tests need that file.

This is an unofficial fan project, not affiliated with or endorsed by Blizzard
Entertainment. Hearthstone is a trademark of Blizzard Entertainment. No bot here plays
the live game.

## Setup (once)

1. Logging is enabled by `~/Library/Preferences/Blizzard/Hearthstone/log.config`
   (verbose `[Power]` section). Recreate it any time with:
   `python3 -m hsbg enable-logs`
   It also writes `/Applications/Hearthstone/client.config` (`[Log] FileSizeLimit.Int`),
   because Hearthstone otherwise truncates each log at 10 MB — mid-game in Battlegrounds.
2. **Restart Hearthstone** after the config changes. The logs then appear in
   `/Applications/Hearthstone/Logs/Hearthstone_<date>/Power.log`.

3. Optional: `python3 -m hsbg link-logs` (Hearthstone must be closed) moves
   `/Applications/Hearthstone/Logs` to `hs_logs/` on this drive and leaves a symlink.
   Hearthstone has no setting for the log location. If the drive is not connected when
   Hearthstone starts, that session is not logged. A game update may recreate a real `Logs`
   folder; `import` warns about both cases, and re-running `link-logs` fixes the second.

Hearthstone keeps only its last few session folders, so import regularly.

## Usage

```sh
python3 -m hsbg import          # archive new BG games (safe to run repeatedly)
python3 -m hsbg watch           # import every 60s while you play
python3 -m hsbg install-agent   # optional: launchd job, imports every 10 min
python3 -m hsbg reprocess       # rebuild all outputs from archived raw logs (after parser changes)
python3 -m hsbg cards --refresh # refresh card database (new patch)
python3 -m hsbg serve           # web replayer at http://127.0.0.1:8765/web/
.venv/bin/python -m hsbg extract  # card data + art from the game client (auto-run by import)
```

## Cards from the game client

`.venv/bin/python -m hsbg extract` reads the installed client's asset bundles
(read-only; ~15 s) using UnityPy, installed only in `.venv`
(`python3 -m venv .venv && .venv/bin/pip install UnityPy`). It writes `data/client/`:
`cards.json` (names, text templates, stats, tiers, tribes, classes for all cards),
`textures.json` (art index), `art/*.webp` (art for cards in archived games) and `ui/`
(gem textures). It re-extracts automatically after a game patch; `import` and
`reprocess` call it when `.venv` exists. Extracted assets are for personal use only.

The replayer draws cards itself (`web/cards.js`) from client art and text, using the
log's values: attack/health, and the card's `TAG_SCRIPT_DATA_NUM_*` values for numbers
in its text (a spell that scaled to +20/+14 reads "+20/+14"). Text template rules live
in `fill_text()` (`hsbg/cards.py`) and `fillText()` (`web/cards.js`); keep them in sync.

## Web replayer

`python3 -m hsbg serve` opens a step-by-step replay of any archived game:
play/pause, step back/forward (←/→), previous/next round (Shift+←/→), speed
0.25×–16×, and a seek bar colored by recruit/combat phase with round markers
(click or drag to jump, hover to preview). Hover a card to see its full image.

- **Stats are always taken from the game log**: what you see is what the minion
  actually had at that moment. On hover images, the printed attack/health gems are
  covered with this game's values.
- **Cards** are generated from game-client art and text (see below); hover any
  minion, spell, hero power or hero to see its card as it was at that moment.
- **Animations** when stepping forward or playing: bought cards fly tavern → hand,
  played cards hand → board, sold cards fly to Bob, attackers lunge at their target,
  dead minions crumble. Off while dragging the seek bar, above 8× or with reduced motion.
- **Duos**: switch between *My screen* and *Partner's screen* (button or `T`; URL
  `&v=mate`). Your log only contains your partner's hero and the warband they took
  into each combat — not their tavern, hand or gold — so that is what their screen shows.
  Combat is shared, so both views show the same fight.
- The play area scales to fit the window.

## Card data and stale-patch detection

Card text/tier/stats come from the game client (above). Blizzard's official card
library and HearthstoneJSON are only fallbacks for cards missing from the extract.
Each game also compares the lowest stats each minion had when first seen in the
tavern against the library; differences are listed in `summary.md` and flagged
in the replayer (⚠), since either the library is outdated or the shop was buffed.

No dependencies beyond Python 3.10+.

## Output (`data/`)

```
data/
  index.md               table of all games + avg placement / top-4 rate
  index.jsonl            same, one JSON object per game
  games/<YYYY-MM-DD_HH-MM-SS>/
    summary.md           turn-by-turn narrative: shop, buys/sells, boards, combats, lobby HP,
                         plus a card-text reference for every card in the game
    game.json            full structured data (same content + more detail, attack log)
    replay.json          frame-by-frame timeline for the web replayer
    power.log.gz         raw Power.log lines for this game (source of truth)
  client/                card data + art extracted from the game client
  cards/                 fallback card data (Blizzard library + HearthstoneJSON)
```

## Code (`hsbg/`)

- `powerlog.py` — splits Power.log into games; entity/tag state machine over `GameState` lines
- `bg.py` — Battlegrounds extraction (rounds, shop actions, combat, lobby)
- `render.py` — `summary.md` rendering
- `archive.py` — discovery, dedup (by raw SHA-1), index
- `replay.py` — frame timeline for the replayer (`replay.json`)
- `cards.py` — card database (client extract, then Blizzard library + HearthstoneJSON)
- `client.py` — game-client extraction (needs `.venv` with UnityPy)
- `web/` — static replayer (no build step); `web/cards.js` draws the cards
