# Replayer art assets: generation spec

Everything the web replayer draws as UI chrome (gems, frames, keyword effects, board backgrounds).
Card **portraits** are not in this list: they come from the game client and stay as they are.

Put finished files in `web/assets/` using the exact file names below. The replayer will be wired to
prefer these files and fall back to today's drawn/extracted versions when one is missing, so they
can be delivered in any order.

## Global rules (apply to every asset)

- **Style:** original art for a cosy fantasy-tavern card game. Hand-painted look, chunky readable
  shapes, warm brass/gold trim, carved wood and stone, soft bevels, gentle rim light.
  Light comes from the **top-left**. It must read clearly at small size (a 30 px gem must still be
  recognisable). Use original designs: don't copy any existing game's exact assets, logos or fonts.
- **No text, numbers, letters or watermarks.** The replayer draws every number and name itself.
- **Transparent background:** PNG, RGBA, sRGB, straight (not premultiplied) alpha, no matte or
  halo. Exceptions are marked "opaque".
- **Centered** in its canvas, with roughly 4% empty padding unless the spec says the art must
  touch an edge. No baked drop shadow, because the code adds shadows. The only exceptions are
  effects that are themselves glows.
- **Window cut-outs** (frames that sit around a portrait) must be **fully transparent**
  (alpha = 0) inside the window. The window size and position are given in canvas pixels.
- Canvas sizes are about 3–4× the largest on-screen size, for retina displays and zoom. Keep exact
  canvas dimensions so the code's alignment works.
- Variants marked *golden* are the same shape repainted in polished gold with a warm glow.

Shared prompt suffix (append to every prompt):
> original fantasy tavern card-game UI asset, hand-painted, chunky bevelled shapes, warm lighting
> from top-left, isolated on fully transparent background, centered, no text, no numbers, no
> letters, no watermark, no drop shadow, crisp edges, game-ready sprite

---

## 1. Stat gems (highest priority)

Numbers are drawn on top in white bold with a black outline, so leave the **central 60 % calm and
mid-dark**: no strong highlights or busy detail there.

| File | Canvas | Shown at | Description |
|---|---|---|---|
| `gem_attack.png` | 256×256 | 24–64 px | **Attack gem.** Round faceted amber/gold gem set in a dark bronze bezel. A short broad sword blade pokes out diagonally behind it (hilt bottom-left, tip top-right), so the silhouette reads as "attack". Warm yellow-orange core. |
| `gem_health.png` | 256×256 | 24–64 px | **Health gem: red blood drop.** A plump teardrop with its point upward, deep crimson glass with an inner glow and a small specular highlight top-left, in a thin dark-bronze rim. |
| `gem_health_damaged.png` | 256×256 | 24–64 px | Same drop, darker and desaturated (maroon), with a faint crack line near the edge; used when a minion or hero is damaged. Same outline as `gem_health.png` so they swap cleanly. |
| `gem_armor.png` | 256×200 | 28×24 px | **Armor plate.** A small heater-shaped steel shield seen head-on, brushed grey metal with rivets at the corners and a cool blue-grey sheen. Wide rather than tall. |
| `gem_tier.png` | 256×256 | 30 px | **Tavern-tier crest.** Purple amethyst diamond (a square rotated 45°) in a silver-lilac frame; a number sits in the middle. |
| `tier_star.png` | 64×64 | 8–14 px | Small five-point gold star with a dark-brown outline, slightly embossed. Used repeatedly (one per tier) on the card's tier banner. |
| `coin_gold.png` | 128×128 | 18–24 px | Gold coin seen slightly from above, thick rim, simple embossed tankard or crown motif (no letters). Used in the gold counter. |

Prompt example (`gem_health.png`):
> single crimson blood-drop shaped gem, teardrop with point upward, glossy deep red glass with inner
> glow, small highlight at upper left, thin dark bronze rim, front view + suffix

---

## 2. Minion token on the board (high priority)

Board minion = an **oval portrait** with gems at its lower corners. On screen it is 92×118 px
(hand: 70×90 px).

**Shared registration for every file in this section:** canvas **1024×1024**, oval centre at
**(512, 512)**, oval size **400 × 512** (width × height). Frames hug that oval; effects may spill
outside it up to the canvas edge.

| File | Description |
|---|---|
| `token_frame.png` | Ring around the oval: carved dark wood with a thin brass inner lip, ring thickness about 28 px. Inside the oval is fully transparent. |
| `token_frame_golden.png` | Same ring in ornate polished gold with small filigree and a soft golden glow just outside the ring (glow may extend to about 60 px). |
| `fx_taunt.png` | **Taunt.** A big **five-cornered stone/iron shield** standing *behind* the oval: point at the bottom, flat-topped shoulders at the top corners. About 620 px wide × 720 px tall, centred on the oval and nudged about 30 px lower. Grey stone with an iron rim. The centre is hidden by the portrait, so detail belongs on the rim. |
| `fx_taunt_golden.png` | Same shield in gold. |
| `fx_divine_shield.png` | **Divine shield.** Translucent golden-yellow bubble enclosing the oval: about 560×680 px, bright rim, thin glassy body (alpha about 25 % in the middle, 80 % at the edge), small light glints. Drawn *in front* of the portrait. |
| `fx_reborn.png` | **Reborn.** A ghostly white-blue **cracked eggshell/porcelain shell** overlaid on the oval: about 440×560 px, thin semi-transparent shards following the oval's edge, with crack lines and a soft cold glow. The middle stays mostly see-through (alpha ≤ 30 %) so the portrait shows. |
| `fx_windfury.png` | **Windfury.** A ring of swirling pale-cyan wind streaks circling the oval in a clockwise motion, about 760 px across. Soft wispy alpha. It is rotated by code, so make it rotation-friendly (roughly radially even). |
| `fx_windfury_mega.png` | Same as `fx_windfury.png` but thicker, with violet-blue lightning flecks in the streaks. |
| `fx_stealth.png` | **Stealth.** Dark smoky veil filling the oval exactly (400×512), wispy edges, alpha about 55 %, with subtle purple-black smoke curls. |
| `fx_frozen.png` | **Frozen.** Ice crust over the oval: frosted pale-blue rim with icicles hanging off the lower edge and frost crystals creeping inward. The centre is light frost, alpha ≤ 35 %. |
| `fx_poisonous.png` | **Poisonous badge.** Small round glass vial of bubbling bright-green liquid, cork stopper, about 150×190 px, centred horizontally with its centre at y ≈ 860 (bottom middle of the oval). |
| `fx_venomous.png` | **Venomous badge.** Same vial with purple-magenta liquid and a tiny fang motif on the glass. Same position. |
| `icon_deathrattle.png` | **Deathrattle badge.** Small skull in a dark round medallion, about 150×150, centre at (512, 860). |
| `icon_trigger.png` | **Trigger / passive badge.** Lightning bolt in an amber round medallion, about 150×150, centre at (512, 860). |
| `icon_avenge.png` | Optional. Crossed blades in a red medallion, same size and position. |
| `fx_locked.png` | **Locked in hand.** Two heavy iron chains crossing the oval in an X from corner to corner (spilling about 40 px past the oval edge), with a chunky brass padlock where they cross at the centre (about 180×200 px). The art underneath stays visible between the links; the code also dims it. |

Prompt example (`fx_taunt.png`):
> large five-cornered heraldic shield, flat top with two shoulder corners and a pointed bottom, grey
> carved stone face with dark iron rim and rivets, front view, symmetrical + suffix

---

## 3. Heroes, hero powers, trinkets

| File | Canvas | Window (transparent) | Description |
|---|---|---|---|
| `hero_frame.png` | 512×576 | x 48–464, y 40–490 (416×450): top is a round arch, bottom corners slightly rounded | **Hero portrait frame.** Heavy carved-wood frame with brass trim, arched top, flat base with a small plinth/ledge under the window. On screen 96×104. |
| `hero_frame_golden.png` | 512×576 | same | Gold variant (used for golden heroes and highlighting). |
| `hero_power_frame.png` | 256×256 | circle centre (128,128), r = 100 | Round stone-and-brass ring with four small rivets. On screen 40×40. |
| `hero_power_used.png` | 256×256 | same circle | Same ring, dull and dark grey with a crack. The code also greys out the art. |
| `trinket_frame.png` | 256×256 | rounded square x 36–220, y 36–220, corner radius 28 | Small slate-blue jewelled plaque frame for trinkets and quest rewards. On screen 40×40. |

---

## 4. Full card frames (hover tooltip, choice screen)

Cards are drawn at **250×350** on screen. Generate frames at **1000×1400** (4×). Coordinates below
are in the 1000×1400 canvas. The window must be transparent; the code puts the portrait **behind**
the frame. Leave the **name ribbon** and **text box** as plain painted surfaces, because the code writes
the name along the ribbon curve and the card text inside the box. **Don't paint gems**: they are
separate files placed by code at the bottom-left (attack) and bottom-right (health), each about
256×256 at x 0–256 / 744–1000, y 1136–1392.

| File | Portrait window | Name ribbon | Text box (keep calm, parchment) | Notes |
|---|---|---|---|---|
| `card_minion.png` | ellipse centre (500, 468), 624×800 | curved banner spanning x 56–944, y 740–980, arching upward in the middle | x 104–896, y 900–1310 | Neutral colours: dark walnut body, brass rim around the oval. Leave the top-left (x 40–200, y 0–260) clear for the tier banner, and the bottom centre x 248–752, y 1200–1310 clear for the tribe plate. |
| `card_minion_golden.png` | same | same | same (deep brown parchment, gold text area) | Polished gold body, ornate filigree. |
| `card_spell.png` | arch: x 148–852, y 104–720 (rounded top, flat bottom) | x 56–944, y 670–900 | x 104–896, y 856–1290 | Tavern spell: teal-blue body, brass trim. |
| `card_power.png` | circle centre (500, 440), r 320 | x 56–944, y 670–900 | x 104–896, y 856–1290 | Hero power card: slate/stone body. |
| `card_hero.png` | arch: x 144–856, y 88–1200 | curved banner x 56–944, y 1000–1232 | none (heroes have no text box) | Tall arched hero card, carved wood with brass trim. |
| `card_trinket.png` | like spell | like spell | like spell | Deep-blue body with small gems along the rim. |
| `card_anomaly.png` | like spell | like spell | like spell | Purple-black body with arcane swirl engraving. |
| `card_reward.png` | like spell | like spell | like spell | Green-gold body (quest reward). |

Pieces the code assembles on top of the frames:

| File | Canvas | Description |
|---|---|---|
| `tier_banner.png` | 160×640 | Vertical purple cloth/enamel pennant with a gold edge and a **pointed bottom**. Made to stretch vertically: top 120 px = cap, middle = plain repeatable cloth, bottom 120 px = point. Stars are added by code. |
| `tier_banner_golden.png` | 160×640 | Same in amber/gold. |
| `tribe_plate.png` | 512×112 | Small horizontal plaque with pointed ends (like a stretched hexagon), parchment-tan with a dark edge; the tribe word is written in the middle. |
| `name_ribbon.png` | 1000×260 | Optional. A standalone curved banner (arching upward in the middle), tan parchment with darker folded ends. Only used if the frames above come without a ribbon. |

---

## 5. Board and effects

| File | Canvas | Description |
|---|---|---|
| `board_recruit.jpg` | 2560×1440, **opaque**, JPG | Top-down view of a big warm wooden tavern table. The centre 70 % stays calm and evenly lit (cards sit on it); details such as mugs, coins and candles only near the edges, with a soft vignette. |
| `board_combat.jpg` | 2560×1440, opaque | The same table at dusk: red-orange glow, darker, a few scorch marks near the edges. Calm centre. |
| `board_partner.jpg` | 2560×1440, opaque | The same table in cool blue moonlight (used for the Duos partner screen). |
| `splash_damage.png` | 256×256 | Red jagged starburst explosion, bright core; a damage number is written on it. |
| `splash_heal.png` | 256×256 | Soft green leafy/sparkle burst for heals. |
| `impact.png` | 512×512 | Orange-white impact flash with radial streaks, alpha fading to 0 at the edges (attack hits). |
| `death_puff.png` | 1024×256 | Sprite sheet: **4 frames** of 256×256 side by side, a minion crumbling into grey dust and smoke, frame 1 dense to frame 4 almost gone. |
| `sell_coins.png` | 256×256 | Small burst of 3–4 gold coins flying up (played when a card is sold to the tavern). |

---

## Checklist (47 files: 31 core plus the bracketed extras and optional avenge)

Gems: gem_attack, gem_health, gem_health_damaged, gem_armor, gem_tier, tier_star, coin_gold
Token: token_frame, token_frame_golden, fx_taunt, fx_taunt_golden, fx_divine_shield, fx_reborn,
fx_windfury, fx_windfury_mega, fx_stealth, fx_frozen, fx_poisonous, fx_venomous,
icon_deathrattle, icon_trigger (icon_avenge optional)
Heroes: hero_frame, hero_frame_golden, hero_power_frame, hero_power_used, trinket_frame
Cards: card_minion, card_minion_golden, card_spell, card_power, card_hero (+ card_trinket,
card_anomaly, card_reward, tier_banner, tier_banner_golden, tribe_plate, name_ribbon)
Board/FX: board_recruit, board_combat, board_partner, splash_damage, splash_heal, impact,
death_puff, sell_coins

Before handing over, check each file: right canvas size, transparent background, no text, the window
fully transparent where specified, and the oval-registered overlays (section 2) lining up when
stacked on top of each other.
