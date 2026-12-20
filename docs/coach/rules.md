# Battlegrounds rules and numbers

These are the parts of coaching that can be calculated. Each item says where it comes from.
Card text and stats always come from the client (see each game's `summary.md`).

Sources:
- [wiki: Battlegrounds](https://hearthstone.wiki.gg/wiki/Battlegrounds), edited 2026-04-14.
- [wiki: Duos](https://hearthstone.wiki.gg/wiki/Battlegrounds/Battlegrounds_Duos), edited 2025-12-07.
- Tavern Tier, Refresh and Freeze wiki pages, 2023.
- toyop (Duos, late 2025).
- Our own logs.

## Economy

- **Gold:** 3 on turn 1, +1 per turn, up to 10. It doesn't carry over (except special
  effects), and the stored total is capped at 100.
- **Buying and selling:** every minion costs 3 and sells for 1, unless its text says
  otherwise. Tavern spells have their own costs.
- **Refresh and Freeze:** refresh costs 1. Freeze is free (the wiki says it can be toggled
  5 times per turn) and keeps the shop into the next turn.
- **Tier-up cost, solo** (wiki): base 5 for tier 2, 7 for tier 3, 8 for tier 4, 11 for tier 5,
  11 for tier 6. It drops by 1 at the start of each turn you stay on the same tier.
  - Our log matches: tier 2 bought on turn 2 for 4, tier 3 on turn 5 for 4.
- **Tier-up cost, Duos (verified from our logs):** base costs are 5 / 7 / 10 / 13 / 13 for
  tiers 2–6, with the same 1-gold discount per turn. The two Duos games of 2026-12-17 match
  exactly; for example, Marin paid 8 for tier 4 on round 7 after reaching tier 3 on round 5
  (10 − 2). The wiki was right and toyop's "9 / 12" was wrong.
- **Shop size:** 3 minions at tier 1, +1 at tiers 2, 4 and 6. Some effects add slots.

## Minion pool

The pool is shared by all players; a bought minion is removed from it until sold.

| Tier | Copies of each minion | Distinct minions (solo) | Distinct minions (Duos) |
|---|---|---|---|
| 1 | 15 | 21 | 22 |
| 2 | 15 | 34 | 38 |
| 3 | 13 | 43 | 51 |
| 4 | 11 | 59 | 65 |
| 5 | 9 | 53 | 58 |
| 6 | 7 | 30 | 33 |
| 7 | 5 | 12 | 13 |

Some tribes are excluded each game, so the real counts are lower. Tavern spell copies are
5 / 7 / 9 / 11 / 9 / 7 for tiers 1–6.

**What this means:** the odds of finding a specific tier 5–6 card per refresh are low. With
roughly 30–50 eligible tier 5 minions in a lobby, a single shop slot shows a given one only a
few percent of the time. That's why players commit to builds with several possible payoffs.
(This is my derivation; exact odds need the tribe filter and the current tier distribution.)

## Triples

- **Making one:** 3 copies, on the board or in hand, merge into a Golden minion with double
  stats and often a stronger effect. Enchantments are kept.
- **The reward:** playing it gives a Triple Reward, which Discovers a minion from one tier
  above your current tier (capped at your max).
- **Selling:** a Golden minion counts as 3 copies in the pool; selling it returns them.
- **Duos:** rewards go to the player who completes the triple, at that player's tier. Golden
  minions can't be passed. Minions marked with a green arrow complete the teammate's triple.

## Combat

- **Who attacks first:** the side with more minions; on equal counts it's random.
- **Attack order:** minions attack left to right, alternating sides, then repeat. Summoned
  minions join the sequence. 0-Attack minions skip.
- **Targets:** random among enemy minions, but Taunts must be attacked first (random among
  Taunts).
- **Order of effects:** Start of Combat and hero-power effects fire before the first attack.
  Since 37.2, "when you have space in combat" effects fire after all Start of Combat effects.
- **Windfury:** attacks twice per turn in the sequence.
- **Resilient** (Season 15): takes half damage, rounded up, when attacked.
- **Damage to the loser:** the winner's tavern tier plus the tiers of the winner's surviving
  minions (tokens count as tier 1). A tie (both boards empty, or only 0-Attack minions left)
  deals no damage.
- **Damage caps:** not documented on the wiki. In Duos, damage is capped at 15 until two
  teams remain (toyop).
- **After combat:** boards reset; tokens made in combat vanish; permanent buffs stay.
- **Odd player count:** you fight the ghost of the most recently killed player (KelThuzad).
  Its board and tier are those of that player. Our parser reports these fights as "tie"/"win".
- **Not documented anywhere I could reach:** the exact order between several Start of Combat
  effects, Deathrattle/Avenge/Reborn ordering, and summon positions. A combat simulator
  would settle these.

## Duos

- **Health and armor:** 30 health per team; armor is the sum of both heroes' Duos armor
  (Duos values are 2–4 lower than solo). Our log matches: Cenarius 15 + Galakrond 14 = 29.
- **Separate per player:** gold, tier and board.
- **Fight order:**
  - One warband fights first. If it dies (tokens included), the partner's warband takes over.
  - If the first warband kills both enemy warbands, the partner's minions fill empty slots
    and deal extra damage.
  - The first fighter switches with 75% probability each combat (patch 30.0), and never
    more than 3 times in a row.
  - Going second can mean "win" and Start of Combat effects don't trigger (toyop).
- **Opponent order:** a fixed cycle, A → B → C → A.
- **Passing:**
  - Drag a card to the portal for 1 gold; there's no limit per turn.
  - A card passed into a full hand goes to a hidden queue.
  - Cards that pass without saying "Pass" (Bargain Bundle, Grave Narrator) don't trigger
    "on pass" effects.
- **Duos-only heroes:** Cho, Gall, Flobbidinous Floop, Madam Goya, The Nameless One.
- **Excluded from Duos:** Murloc Holmes; Timewarped Voidpriest (37.2.2).
- **Leaving early:** abandoning before top 2 costs rating unless you queued with a friend.

## Timewarped Tavern (Season 15)

- **Visits:** on turns 6 (Minor) and 9 (Major); Eternus visits the Major one on turn 1.
- **Currency:** Chronum. bg-lab says you get 2 per visit; theclick (citing older rules) says
  unspent Chronum is lost.
- **Card costs:** 1–2 Chronum; Timewarped Murozond costs 3. Timewarped copies don't triple
  with the normal minion.
- **During the visit:** no refresh or freeze, and your hand, board and hero power are
  inactive.
- **Minor-only:** the "Power of …" cards that give a second hero power.
- **No full card list with costs was reachable:** bg-lab lists 164 Timewarped minions without
  costs. The 37.2.2 cost changes are in [meta-s15.md](meta-s15.md).
- **Usually the best buy:** Timewarped Wallow is rated "high" for almost every build.
- **For our parser:** the choices are logged as `CHOICE from Timewarped Tavern System`.
