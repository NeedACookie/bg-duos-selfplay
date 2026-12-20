# Data sources and tools

What's available to back up coaching advice, and what isn't (checked 2026-12-17).

## Combat simulator

The [Firestone simulator](https://www.npmjs.com/package/@firestone-hs/simulate-bgs-battle)
is at version 2.1.5, published around 2026-12-17, so it's up to date.

**Licence:** the latest versions say **"All rights reserved"**. Only the early 1.0.x versions
were MIT, and those are far too old for the current patch. Running it on your own machine for
personal analysis is a grey area; redistributing it isn't allowed. It's the user's call
before we use it.

**What it takes:**
- `simulateBattle(battleInput, cards, cardsData)`, where `battleInput` holds:
  - `playerBoard` and `opponentBoard`, each with a hero (`cardId`, `hpLeft`, `tavernTier`,
    `heroPowers`) and a list of minions (`entityId`, `cardId`, `attack`, `health`,
    keywords, `enchantments`).
  - Optional teammate boards for Duos.
  - `gameState` (`currentTurn`, `validTribes`, `anomalies`).
  - `options.numberOfSimulations`.
- It also needs `@firestone-hs/reference-data`. Its README says there is "no guide" for using
  it on its own.

**What it returns:** win/tie/loss percentages and damage ranges.

**Fitting it to our data:** we already record each combat's boards with card ids, stats and
keywords (`game.json`), so mapping them to its input looks straightforward. Enchantments
and `scriptDataNum` values would need care.

**Alternative:** write our own simulator. That's a big job, because it needs every card's
combat behaviour.

## Statistics sources

| Source | What | Access |
|---|---|---|
| [Battlebytes](https://battlebytes.net/comps/) | Average place by main tribe on 37.2.2, plus card inclusion rates | Readable; small early sample |
| [HS Pulse](https://hspulse.net/bg/comps) | Build tiers with 1st / top 4 / average place | Readable; no patch label |
| [bg-lab](https://bg-lab.jp/en/tier-list) | Build and hero tiers from votes, plus per-build guides | Readable |
| HSReplay | Hero, build and minion win rates, Duos included | Bot wall; needs a browser or account |
| 炉石盒子 (Lushi Box) / NGA | Chinese tracker data filtered by rating, and the main Chinese forum | Not reached |
| Firestone stats | Hero and build statistics | Not checked |

## Our own data

The strongest source over time. Statistics worth building once there are about 30 or more
games:
- Average place by hero, build and tier-up timing.
- Gold efficiency.
- In Duos, pass usage.
- Prediction scoring, to test whether my calls are right (see the conversation of
  2026-12-17).

## Gemini CLI

Can be run with `npx -y @google/gemini-cli` (the sign-in is in `~/.gemini`). On 2026-12-17
the account's quota was exhausted (429), so it wasn't usable for parallel research.
