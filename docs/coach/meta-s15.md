# Season 15 meta (patch 37.2.2), collected 2026-12-17
Only sources about the current patch are used here. **Card text and stats: trust each game's
`summary.md`**, which is read from the installed client. Use this file for season mechanics,
meta builds and Duos numbers. Rebuild it when the patch changes; check with
`python3 -m hsbg extract`, which picks up a new client build.

There is no Duos strategy guide for this patch yet. Duos coaching therefore uses the general
principles below plus the Duos rules shown in the client's card text.

Sources:
- [Blizzard 37.2 preview](https://hearthstone.blizzard.com/en-us/news/24316976/an-early-look-at-patch-372-battlegrounds-season-15-2v2-tavern-brawl-and-more), 2026-11-23
- [hsbg.cards 37.2.2 notes](https://hsbg.cards/patch-notes/37.2.2), 2026-12-10
- [bg-lab 37.2](https://bg-lab.jp/en/patches/37.2) and [bg-lab Season 15 comps](https://bg-lab.jp/en/patches/37.2/decks)
- [HS Pulse comps, Dec 2026](https://hspulse.net/bg/comps)
- [theclick.gg Timewarped Tavern guide](https://www.theclick.gg/hearthstone-battlegrounds-timewarped-tavern/), 2026-12-01

The 37.2.2 balance changes match the client's card text (Ambitious Cannoneer needs 6 Attack;
Shackled Shade gives +3), so the installed client is on 37.2.2.

## Season mechanics

### Timewarped Tavern

It replaces Trinkets. Visits happen on turn 6 (the Minor Timewarp) and turn 9 (the Major
Timewarp). You pay in Chronum instead of gold; cards cost 1–2 Chronum, and Timewarped
Murozond costs 3.

Rules during a visit:
- You can't refresh or freeze the shop.
- Your hand, board and hero power are inactive.
- Unspent Chronum is lost. (theclick says so, citing the original rules.)

What each visit offers:
- **Minor visit (turn 6):** the only place to buy hero powers, as "Power of …" cards that
  give a second hero power. Examples: Double Time, Lucky Roll, Growing Collection,
  Alternate Timeline, Cloning Gallery, Swatting Insects. Also Mission minions and
  economy spells such as Timewarped Investment.
- **Major visit (turn 9):** big bodies and build-defining cards, for example:
  - Amalgadon
  - Mosher (Demon health)
  - Thunder Knight (Command the Elements)
  - Engineer (triggers all your end-of-turn effects)
  - Murozond
  - Kil'jaeden 11/11

How to choose (theclick):
- Pick what fits your current build over raw stats.
- Compare one expensive card with two cheap ones.
- Timewarped copies don't count towards triples with the normal minion.

### New keywords and spells

- **Resilient:** takes half damage, rounded up, when attacked. It's in the Bonus Keyword
  pool, replacing Stealth, and mostly on Demons. Resilient minions can soak hits.
- **Mission:** a one-time objective with a reward. Notable:
  - Patron Gatherer (T1): fill your board for +2/+1 permanently.
  - Ambitious Cannoneer: end your turn at 6 Attack for +1 max gold.
  - Obsessive Artisan: buy 5 cards to Discover a tier 4 minion.
  - Crypt Crawler: 15 deaths for Undead +10 Attack.
  - Loti: deal 40 damage for a tier 7 minion.
  - Imp-erial: be attacked 5 times for a Golden Demon.
- **Elemental Invocations (1-gold Tavern spells):**
  - Earth (T2) +3/+3; Taunt if Elemental.
  - Fire (T3) +4/+4; Reborn if Elemental.
  - Air (T4) +5/+5; Windfury if Elemental.
  - Water (T5) +6/+6; Divine Shield if Elemental.
  - Command the Elements (T5, 3 gold) gives all four.
  - Tsunami Surfer and Effusive Dancer generate them.

### Other changes

- **New heroes:**
  - Eternus skips turn 1 to visit the Major Timewarp. Those cards stay locked until you
    have spent 45 gold.
  - Vanessa the Ringleader Discovers a tier 1 minion, improved for each minion bought
    this turn.
- **Deities:** C'Thun and Y'Shaarj need 4 Aberration deaths, N'Zoth needs 3. They appear
  where the last Aberration died.
- **Combat timing:** "when you have space in combat" effects now trigger after all
  Start of Combat effects.

## Meta builds (based on solo games)

There are no Duos-specific statistics for this patch. HS Pulse's tiers don't follow the
average placements it shows, so treat both as rough signals.

### S tier (HS Pulse)

| Build | Core cards | Avg place |
|---|---|---|
| Quilboar Bonus Keyword | Voidtouched Geopriestess, Earthsong Shaman, Sanguine Refiner, Temple Keeper | 3.45 |
| Undead Attack | Sky Admiral Rogers, Proud Privateer, Forsaken Weaver | 3.49 |
| Murloc APM | Brann, Gorloc Gardener, Ambitious Recruit | 3.81 |

### A tier (HS Pulse)

| Build | Core cards | Avg place |
|---|---|---|
| Aberration Ooze | Ominous Ooze, Titus Rivendare, Shambling Shadowfiend | 3.24 |
| Mech Divine Shield | Defense Mechanism, Surging Sanctifier, Light Generator | 3.29 |
| Demon Shop Buff | Devilish Distractor, Imp-lusionist, Batty Terrorguard | 3.50 |
| Undead Overflow | Catacomb Crasher, Titus, Scaretaker / Monstrous Macaw | 3.51 |
| Dragon Bounty Evoker | Fire-forged Evoker, Persistent Poet, Sky Admiral Rogers | 3.53 |
| Beast Goldrinn's Blessing | — | 3.69 |
| Dragon End of Turn | Scaled Sovereign, Drakkari Enchanter, Felfire Conjurer | 3.72 |
| Elemental Azerite | — | 3.78 |
| Demon Self Damage | Tichondrius, Ashen Corruptor, Soul Rewinder | 3.83 |
| Neutral Tea Set | — | 3.84 |

### B tier (HS Pulse)

| Build | Core cards | Avg place |
|---|---|---|
| Elemental Deathrattle | Land Upheaver, Gentle Djinni, Titus | 3.01 |
| Beast Goldrinn | Goldrinn, Monstrous Macaw, Titus | 3.17 |
| Pirate Bounty | Proud Privateer, Rogers, Wizened Captain | 3.34 |
| Eclectic Musician | — | 3.38 |
| Mech Automaton | Ancestral Automaton, Prototype Builder, Auto Assembler | 3.45 |
| Elemental Bonus Keyword | Desert Duelist, Brann, Temple Keeper | 3.46 |

### Builds bg-lab also lists

- Timewarped Clan Trainer: keep two Clan Trainers and Activate them repeatedly to double
  their stats.
- Shackled Shade Undead.
- Kalecgos Battlecry Dragons.
- Reverber Drake.
- Bloodfin Scholar / Shamanic Tidecaller Murlocs.
- Freedom Fighter cheap-buy Pirates.
- Catacomb Crasher Battlecry.

### 37.2.2 direction

- **Buffed:**
  - Quilboar: Earthsong Shaman, Dauntless Adventurer (now tier 4, Activate), Thorn-witch.
  - Undead: Shade, Plaguerunner, Catacomb Crasher, Saronite Colossus, Crypt Crawler.
  - Goldrinn and Elder Moonbeast.
  - Elementals: Land Upheaver, Wave Watcher.
  - Sky Admiral Rogers 6/10; Eclectic Musician; Temple Keeper (now T5 6/8).
  - Many Timewarped cards.
- **Nerfed:**
  - Sickly Ooze (moved to tier 4), Unholy Ritual (1 Skeleton), Imp-erial.
  - Nether Drake, The Last One Standing, Monstrous Macaw (moved to tier 4).
  - Eyes of the Earth Mother (costs 5).
  - Timewarped Clan Trainer (Activate costs 3).

## Chinese high-rating community (NetEase 大神, Season 15)

Sources: two posts by 猪猪灾灾 on NetEase's community site, plus one by M轩乐T, who says they
were a 10,000+ rating player last season:
- [Season 15 tier chart, 2026-12-04](https://ds.163.com/article/6b12678df80e8820a51a7cd6/)
- [Season 15 starter guide, 2026-12-01](https://ds.163.com/article/6b0e98bc398c850cfcad55d7/)
- [Season 15 one-page overview, 2026-12-02](https://ds.163.com/article/6b0f819341ead96191aba1fa/)

The pages load their content with JavaScript, so they were read through headless Chrome. The
players use nicknames for cards; these were matched to official names through the zhCN card
names in the client's CARD table (`m_name.m_locValues[12]`). These are expert opinions, not
measured statistics.

**General approach (M轩乐T):** keep your health stable early. Decide the game's build at the
Minor and Major Timewarps (turns 6 and 9), based on which Timewarped cards are offered.
Getting a strong Major Timewarp card that fits your build is "half the win". Play what
Bob's shop offers instead of forcing a build. Several builds become top tier only with the
right Timewarped card.

### T0 builds

- **Unholy Ritual Overflow (仪式挤爆流).** Pile Unholy Ritual onto **Wintergrasp Ghoul**.
  Monstrous Macaw and Titus Rivendare then trigger the Ghoul's Deathrattles repeatedly. That
  produces Skeletons, whose excess summons trigger Catacomb Crasher's permanent buffs, and
  Tomb Turnings, which Discover more Undead. Graveyard Skulker destroys the stockpiled Undead
  for gold. Balinda Stonehearth works too.
  - Early: keep Unholy Rituals in hand to build up the count, and take good early minions.
- **Storm Dragons (风暴打铁龙 / 法术打铁龙).**
  - Engine: Felfire Conjurer and the Chromadrakes raise Tavern spell power. Scaled Sovereign
    casts Dragonstorm. Efficient Engineer triggers Felfire. Twilight Hatchling and Brann
    help too.
  - Early: Dragons are strong early. Grow spell power on Blue Whelp and hold your spells
    until the build is complete.
- **Tempest Elementals (雷暴元素流).** Young Murk-Eye plus Brann double-trigger effects.
  Tavern Tempest and the Djinnis buff your Elementals, and Unbound Tempest grows as you play
  Elementals. Drakkari Enchanter fills the last slot.
- **Azerite Spell Elementals (元魔法术流).** Balinda Stonehearth doubles targeted spells.
  Living Azerite buffs Elementals in the shop, Batty Terrorguard eats shop minions, and Brann
  helps. Command the Elements (all four Invocations) is the best spell to find.
- **Bounty economy (电表 = "meter running backwards").** Sky Admiral Rogers plus Proud
  Privateer cast Bounties twice for an economy loop. Variants:
  - Wizened Captain buffs Pirates (apm-heavy).
  - Living Azerite triggers multiply (元魔电表).
  - Batty Terrorguard eats shop minions.
  - Forsaken Weaver Undead; Deity.

  Rush to tier 5–6. Sin'dorei Straight Shot removes the enemy's keywords; add a Venomous
  minion before combat.
- **Self-damage Demons (自伤恶魔流).** Drakkari Enchanter doubles Tichondrius's end-of-turn
  effect. Nonchalant Napper plus Taunt gives a steady supply of spells, and Dream Inquisitor
  makes them damage your hero. Always run a Demon that prevents damage to your hero.
- **Mixed Bonus Keyword (关键词混合流).** Macaw, Rivendare and Champions improve Blood Gems.
  Effusive Dancer gives Invocations. Voidtouched Geopriestess and Desert Duelist convert
  keywords into stats. A Minor Timewarp card lifts the whole build.
- **N'Zoth Deity (恩佐斯神明).** Discard Growing Oozes to grow N'Zoth and the team.
  Tainted Tormentor provides high Attack and revives N'Zoth; Timewarped Replicator adds a
  discard loop. Protect the Tormentor with Taunts.

### T1 builds

- Goldrinn Macaw Beasts: Goldrinn, Macaw and Titus, finished with Banana Slamma.
- Spell Beasts: Balinda, Elder Moonbeast. Commenters call it "trash, no economy".
- Spell Demons: Devilish Distractor, Ashen Corruptor, Imp-lusionist.
- Bounty Undead and Bounty Pirates.
- Squirky / Bloodfin Scholar spell-power Murlocs.
- Shamanic Tidecaller hand Murlocs.
- Hackerfin Keyword Murlocs.
- Gorloc Gardener Murlocs.
- Spell-power Mechs: Light Generator, Surging Sanctifier.
- Magnetic Automaton Mechs.
- Keyword Gem Quilboar: Earthsong Shaman, Temple Keeper, Brutal Bristlethorn.
- Amalgam Tea Set: Misplaced Tea Set.
  - The chart says Reborn on the Amalgam in Y'Shaarj games. A commenter replies: never give
    it Reborn; build Infestors instead.
- Eclectic Musician.
- C'Thun / N'Zoth Deity.
- Growing Ooze / Merciless Warden.

### T2 builds

- Quilboar gem variants.
- Wave Watcher.
- Land Upheaver Elementals.
- Goldrinn spell.
- Ancestral Automaton.
- N'Zoth spam.

### Comments under the tier chart

- "Mechs are roadkill now."
- Aberrations questioned.
- "Timewarp builds beat all of these."

