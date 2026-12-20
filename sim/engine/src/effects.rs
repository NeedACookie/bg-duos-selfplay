//! Card behaviour. Each implemented card id maps to an `Fx`; the combat/shop code calls
//! the hooks below. Cards without an entry behave as vanilla (keywords still work).
//! Numbers ({0}/{1} in the card text) come from the minion's `sd` counters, which start
//! at the card's defaults (golden cards carry their own doubled defaults).

use crate::cards::{kw, race, CardDb, CardId};
use crate::combat::{Combat, Rand};
use crate::minion::{Attached, Minion};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fx {
    None,
    /// Timewarped minions (`twfx`).
    Tw(crate::twfx::TwF),
    /// Deities (awakened by the player's `BG_OldGod`): C'Thun splits its stats on waking;
    /// N'Zoth's Deathrattle returns it to sleep; Y'Shaarj's resummons fallen Aberrations.
    CThun,
    NZoth,
    YShaarj,
    /// Rally: get a Growing Ooze (golden: 2) — a card added to hand.
    SicklyOoze,
    /// Whenever a card is added to your hand, give your Deity +{0}/+{1}.
    ShadowOfDoubt,
    /// Deathrattle: give your Deity +{0}/+{1}.
    DriftingSacrifice,
    /// Whenever you summon an Aberration, give this and your Deity +{0}/+{1}.
    EruptingEyestalk,
    /// Avenge ({0}): give your Deity +{1}/+{2}.
    VindictivePreacher,
    /// Deathrattle: summon N copies of a token (token id, count).
    SummonTokens(&'static str, u8),
    /// Rally: trigger your left-most other Deathrattle (golden: twice).
    MonstrousMacaw,
    /// Your Deathrattles trigger an extra time (golden: two extra).
    TitusRivendare,
    /// Reborn + Deathrattle: give a friendly Undead +1/+2 (golden +2/+4).
    ScarletSkull,
    /// Deathrattle: your Beasts have +{0}/+{1} this game (board and future summons).
    Goldrinn,
    /// Deathrattle: summon two (golden: four) Tentacles with this minion's Attack.
    UnderrotInfestor,
    /// Deathrattle: summon a {0}/{1} Monkey.
    Ucha,
    /// Deathrattle: summon a {0}/{1} Golem.
    AridAtrocity,
    /// Deathrattle: give your other minions +{0} Health.
    TimewarpedSergeant,
    /// Whenever you summon an Undead, gain +{0}/+{1}.
    ThunderingAbomination,
    /// Whenever you would summon an excess minion, your minions +{0}/+{1}.
    CatacombCrasher,
    /// Whenever you would summon an excess minion, your highest-Health minion +{0}/+{1}.
    SaroniteColossus,
    /// After you summon a minion in combat, double (golden: triple) its stats.
    TimewarpedTamuzo,
    /// Avenge ({0}): deal damage equal to this minion's Attack to the highest-Health
    /// enemy minion (golden: twice).
    MercilessWarden,
    /// Whenever a friendly minion gains a Bonus Keyword, gain +{0}/+{1}.
    DriftawayDjinni,
    /// Has +4/+2 (golden +8/+4) for each other Ancestral Automaton the player summoned this
    /// game (count: `TribeBonus::automatons`, logged as player enchantment BG_TTN_401pe).
    Automaton,
    /// Deathrattle: cast Goldrinn's Blessing twice (golden: four times); one cast gives
    /// your Beasts +{0}/+{1} this game (logged 6/6).
    TimewarpedGoldrinn,
    /// Deathrattle: give your Elementals +{0}/+{1} (golden: twice).
    LandUpheaver,
    /// Also damages the enemies next to whomever this attacks (like Cleave).
    BladeCollector,
    /// Taunt. Whenever this is attacked, give a different friendly minion (golden: 2)
    /// Divine Shield.
    DefenseMechanism,
    /// Deathrattle: destroy the minion that killed this.
    Leeroy,
    /// Has +1 Attack (golden +2) for each friendly minion that died this combat.
    RotHideGnoll,
    /// Whenever a friendly Deathrattle minion dies, your Undead +{0} Attack this game.
    ShackledShade,
    /// +4/+4 (golden +8/+8) per San'layn Scribe of the team that died this game.
    SanlaynScribe,
    /// Deathrattle: your Undead have +{0} Attack this game (+{1} outside combat).
    Plaguerunner,
    /// Deathrattle: get a Tomb Turning (golden: 2).
    WintergraspGhoul,
    /// Deathrattle: give a different friendly Undead (golden: 2) Reborn.
    Mummifier,
    /// Avenge (3): your teammate gets a random minion of their most common type (golden 2).
    GraveNarrator,
    /// Avenge ({0}): get a random Undead (golden 2). (Its Deathrattle isn't modelled.)
    DeathlyStriker,
    /// After you summon a Beast in combat, double (golden: triple) its Attack.
    BananaSlamma,
    /// Whenever you summon a Beast, give it +{1} Attack and improve this permanently.
    LurkingLeviathan,
    /// Deathrattle: summon {0} random Deathrattle minions.
    Ghastcoiler,
    /// Deathrattle: your teammate gets a random Deathrattle minion (golden: 2).
    ShiftySnake,
    /// Deathrattle: get {0} Tavern Dish Bananas.
    FlyingMonkey,
    /// Rally: get a Goldrinn's Blessing (golden: 2).
    GreatDirewolf,
    /// Rally: get a random Beast (golden: 2).
    HeadhunterGryphon,
    /// Avenge ({0}): your Tavern spells give an extra +{1}/+{2} this game.
    RibbitingMagician,
    /// Mission: once this deals {1} damage, get a Golden Touch (golden: 2).
    TreasureParrot,
    /// Mission: once this deals {1} damage, get a random Tier 7 minion (golden: 2).
    Loti,
    /// Mission: once {1} friendly minions lose Divine Shield, get two (golden: four) random
    /// Magnetic Mechs.
    BotLauncher,
    /// Whenever you summon a Mech during combat, gain +{0} Attack and Divine Shield.
    DeflectOBot,
    /// Deathrattle: get a Sanctify (golden: 2).
    DivineSparkbot,
    /// Deathrattle: get a Staff of Enrichment (golden: 2).
    Shadowdancer,
    /// Keeps Bonus Keywords and stats gained in combat (golden: double stats).
    Tarecgosa,
    /// Adjacent Dragons keep Bonus Keywords and stats gained in combat.
    PersistentPoet,
    /// Rally: Tavern spells give an extra +{0} Health this game.
    BlueWhelp,
    /// Deathrattle and Rally: get an Echoing Roar (golden: 2).
    TimelessMount,
    /// Battlecry and Deathrattle: get a Shiny Ring (golden: 2).
    FirescaleHoarder,
    /// Battlecry and Deathrattle: get a random Chromadrake (golden: 2).
    DraconicWarden,
    /// Start of Combat: cast Shiny Ring twice (golden: 4 times).
    RunicArcanist,
    /// Start of Combat: gain the stats of all minions in your hand (golden twice).
    ChoralMrrrglr,
    /// Start of Combat: gain the Attack of the highest-Attack hand minion (golden double).
    CostumeEnthusiast,
    /// Once you have space each combat, summon the {0} highest-Attack Murlocs from your hand.
    DiremuckForager,
    /// Whenever this takes damage, a minion in your hand +{0}/+{1}.
    Winterfinner,
    /// Start of Combat: if in your hand, summon a copy (golden: double stats).
    FlightyScout,
    /// Deathrattle (and Battlecry): get a Seafood Stew / Deepwater Clan (golden 2).
    GormlingGourmet,
    DeepwaterChieftain,
    /// Mission: once this deals {1} damage, get a Big Brann Play (golden: two).
    GreymistInfiltrator,
    /// Deathrattle (and Battlecry): get a random Bounty (golden 2).
    ShipwreckedRascal,
    /// Rally: get a random Bounty (golden 2).
    BigwigBandit,
    /// Deathrattle: get a Lockbox, or open yours {0} turns sooner.
    LockedUpMutineer,
    /// Deathrattle: your team's Tavern upgrades cost (1) less (golden 2).
    WheeledCrewmate,
    // ---- Quilboar (Blood Gems) ----
    /// Rally: get a Blood Gem (golden 2).
    Roadboar,
    /// Rally: plays {0} Blood Gems on all your other minions.
    Bonker,
    /// Deathrattle (and Battlecry): Blood Gems give an extra +{0}/+{1} this game.
    SanguineChampion,
    /// Deathrattle: Blood Gems give an extra +1 Attack this game (golden +2).
    PricklyPiper,
    /// Deathrattle: plays 3 (golden 6) Blood Gems on all your Quilboar.
    ThreeLilQuilboar,
    /// Gems played on this pass on to a different friendly minion.
    GeomagusRoogug,
    /// Rally: plays {0} permanent Blood Gems on itself.
    RazorfenVineweaver,
    /// Whenever a friendly Rally minion attacks, plays {0} Blood Gems on all your minions.
    BloodsnoutWarlord,
    /// Rally: Blood Gems give an extra +{0}/+{1} this game.
    SanguineRefiner,
    /// Rally: plays a Blood Gem (golden 2) on itself.
    TuskedCamper,
    /// Deathrattle: get a Blood Gem that also gives a Quilboar Taunt (golden 2).
    BristlebackBully,
    /// Whenever a friendly minion gains a Bonus Keyword, plays {0} Blood Gems on the others.
    Geopriestess,
    /// Deathrattle: you and your teammate each get a Blood Gem (golden 2).
    GenerousGeomancer,
    // ---- Aberrations ----
    /// Deathrattle: summon a 1/1 Tentacle (golden two); your minions +{0} Attack.
    UnderrotSpawn,
    /// Battlecry, Deathrattle and Rally: your team's Deities +{0}/+{1}.
    CThraxWrecker,
    /// Deathrattle (and Battlecry): get a Growing Ooze (golden 2).
    OminousOoze,
    /// Whenever you summon an Aberration, give it +{0} Attack.
    TaintedTormentor,
    /// Mission: once this survives combat, get a Triple Reward (golden 2).
    FreeTravelWinner,
    /// Rally: remove Taunt, Reborn and Resilient from the target.
    SindoreiStraightShot,
    /// Rally: gain the target's Attack (golden: double).
    HeroicUnderdog,
    /// Deathrattle: summon plain copies of the first 2 (golden 4) Mechs that died.
    KangorsApprentice,
    /// Deathrattle: get {0} Methodical Madness.
    ImpLusionist,
    /// Deathrattle: add a Fodder (golden: two) to your next {0} Refreshes.
    TrappedClapper,
    /// Whenever this is attacked, get a random Tavern spell (golden: 2).
    NonchalantNapper,
    /// Mission: once this is attacked {1} times, get a random Golden Demon (golden: two).
    ImpErial,
    /// After a friendly minion loses Divine Shield, your minions +{0}/+{1}.
    HammerHero,
    /// Once you have space each combat, summon an Ancestral Automaton.
    PrototypeBuilder,
    /// Deathrattle: get a Repair Job (golden: 2). (Battlecry in the shop.)
    RescueBot,
    /// Deathrattle: get a random Magnetic Mech (golden: 2).
    ScrapScraper,
    /// After a friendly minion loses Divine Shield, Tavern spells +{0} Attack this game.
    LightGenerator,
    /// After this attacks and kills a minion, excess damage to an adjacent enemy (golden:
    /// both).
    WildfireElemental,
    /// Whenever a friendly minion gains a Bonus Keyword, your minions +{0}/+{1}.
    DesertDuelist,
    /// Mission: once friendly minions gain Bonus Keywords {1} times, get an Elemental of
    /// Surprise (golden: 2).
    CraftyCookfire,
    /// Deathrattle (and Battlecry): get a random Elemental Invocation (golden: 2).
    EffusiveDancer,
    /// Deathrattle (and Battlecry): get an Arcane Absorption (golden: 2).
    LeylineSurfacer,
    /// Deathrattle: get a random Elemental (golden: 2).
    GentleDjinni,
    /// Deathrattle: you and your teammate each gain two (golden: four) free Refreshes.
    FeistyFreshwater,
    /// Deathrattle: after the Tavern is Refreshed this game, a random minion in it
    /// +{0}/+{1} (golden: twice).
    Waveling,
    // ---- Start of Combat ----
    /// For each of your minion types, gain +{0}/+{1} and a random Bonus Keyword (golden: twice).
    MantidQueen,
    /// For the rest of this combat, your minions have +1 Attack (golden +2).
    HummingBird,
    /// Give your other Dragons +1/+1 (golden +2/+2).
    ElectricSynthesizer,
    /// Give another friendly Dragon (golden: two) +{0}/+{1} and Divine Shield.
    AmberGuardian,
    /// Deal {0} damage to all other minions (golden: twice).
    BoomInABox,
    /// Give your Dragons +{0}/+{1}.
    FireForgedEvoker,
}

impl Fx {
    pub fn is_deity(self) -> bool {
        matches!(self, Fx::CThun | Fx::NZoth | Fx::YShaarj)
    }

    pub fn is_soc(self) -> bool {
        matches!(self, Fx::MantidQueen | Fx::HummingBird | Fx::ElectricSynthesizer
            | Fx::AmberGuardian | Fx::BoomInABox | Fx::FireForgedEvoker | Fx::RunicArcanist
            | Fx::ChoralMrrrglr | Fx::CostumeEnthusiast)
            || matches!(self, Fx::Tw(t) if t == crate::twfx::TwF::Ragnaros || crate::twmajor::is_soc(t))
    }
}

/// Whether the engine models this card's / hero power's Start of Combat effect.
pub fn soc_supported(id: &str) -> bool {
    classify(id).is_soc() || matches!(id, "BG25_HERO_103p" | "TB_BaconShop_HP_103")
}

/// The five Chromadrakes (Draconic Warden, Twilight Traverser).
pub const CHROMADRAKES: [&str; 5] = ["BG34_634t", "BG34_635t", "BG34_636t", "BG34_637t", "BG34_638t"];

/// Season 15 Bonus Keywords (Resilient replaced Stealth).
pub const BONUS_KEYWORDS: [u32; 6] = [kw::TAUNT, kw::DIVINE_SHIELD, kw::REBORN, kw::WINDFURY,
    kw::VENOMOUS, kw::RESILIENT];

/// A random Bonus Keyword the minion doesn't have yet (assumption: duplicates are skipped).
fn random_bonus_keyword(c: &mut Combat, side: usize, i: usize) {
    let have = c.sides[side].board[i].kw;
    let missing: Vec<u32> = BONUS_KEYWORDS.iter().copied().filter(|&k| have & k == 0).collect();
    if let Some(&k) = c.rng.pick(&missing) {
        c.sides[side].board[i].kw |= k;
        on_bonus_keyword(c, side);
    }
}

/// "Whenever a friendly minion gains a Bonus Keyword" triggers.
pub fn on_bonus_keyword(c: &mut Combat, side: usize) {
    // Voidtouched Geopriestess: Blood Gems on the other minions
    let pr: Vec<(u32, i32)> = c.sides[side].board.iter()
        .filter(|x| x.alive() && c.db.def(x.card).fx == Fx::Geopriestess).map(|x| (x.eid, x.sd[0])).collect();
    for (e, n) in pr {
        c.gems_on_all(side, n, Some(e), |_, _| true);
    }
    let mut all = (0, 0);
    for i in 0..c.sides[side].board.len() {
        let x = &mut c.sides[side].board[i];
        if !x.alive() {
            continue;
        }
        let k = if x.golden { 2 } else { 1 }; // golden: "twice" (same numbers)
        match c.db.def(x.card).fx {
            Fx::DriftawayDjinni => {
                let (a, h) = (x.sd[0] * k, x.sd[1] * k);
                x.buff(a, h);
            }
            Fx::DesertDuelist => {
                all.0 += x.sd[0] * k;
                all.1 += x.sd[1] * k;
            }
            Fx::CraftyCookfire if x.sd[3] == 0 => {
                x.sd[0] -= 1;
                if x.sd[0] <= 0 {
                    x.sd[0] = 0;
                    x.sd[3] = 1;
                    let t = c.db.id("BG26_175");
                    for _ in 0..k {
                        c.sides[side].gains.cards.push(t);
                    }
                }
                let (e, sd) = (c.sides[side].board[i].eid, c.sides[side].board[i].sd);
                c.sides[side].gains.sd.push((e, sd));
            }
            _ => {}
        }
    }
    if all != (0, 0) {
        for x in c.sides[side].board.iter_mut().filter(|x| x.alive()) {
            x.buff(all.0, all.1);
        }
    }
}

/// Number of minion types among `side`'s other minions (each "All" minion fills one
/// type not yet counted).
fn minion_types(c: &Combat, side: usize, except: u32) -> i32 {
    let mut mask: u16 = 0;
    let mut wild = 0;
    for m in &c.sides[side].board {
        if m.eid == except || !m.alive() { continue; }
        let r = c.db.def(m.card).races;
        if r == race::ALL { wild += 1 } else { mask |= r }
    }
    let n = mask.count_ones() as i32;
    (n + wild).min(race::ALL.count_ones() as i32)
}

/// Run a minion's Start of Combat effect (minion at index `i`).
pub fn minion_soc(c: &mut Combat, side: usize, i: usize) {
    let m = c.sides[side].board[i].clone();
    let dragons = |c: &Combat| -> Vec<usize> {
        (0..c.sides[side].board.len())
            .filter(|&j| c.sides[side].board[j].alive() && c.sides[side].board[j].eid != m.eid
                && c.db.def(c.sides[side].board[j].card).races & race::DRAGON != 0)
            .collect()
    };
    if let Fx::Tw(t) = c.db.def(m.card).fx {
        crate::twfx::start_of_combat(c, side, i, t);
        return;
    }
    match c.db.def(m.card).fx {
        Fx::MantidQueen => {
            let times = if m.golden { 2 } else { 1 };
            let n = minion_types(c, side, m.eid);
            for _ in 0..times {
                for _ in 0..n {
                    c.sides[side].board[i].buff(m.sd[0], m.sd[1]);
                    random_bonus_keyword(c, side, i);
                }
            }
        }
        Fx::ChoralMrrrglr => {
            let (a, h) = c.sides[side].hand.iter().fold((0, 0), |(a, h), x| (a + x.atk, h + x.hp));
            let k = if m.golden { 2 } else { 1 };
            c.sides[side].board[i].buff(a * k, h * k);
        }
        Fx::CostumeEnthusiast => {
            let a = c.sides[side].hand.iter().map(|x| x.atk).max().unwrap_or(0);
            let k = if m.golden { 2 } else { 1 };
            c.sides[side].board[i].atk += a * k;
        }
        Fx::RunicArcanist => {
            let ring = c.db.def(c.db.id("BG28_168"));
            let b = c.sides[side].bonus;
            let (a, h) = (ring.num(0) + b.spell_atk, ring.num(1) + b.spell_hp);
            for _ in 0..if m.golden { 4 } else { 2 } {
                for x in c.sides[side].board.iter_mut().filter(|x| x.alive()) {
                    x.buff(a, h);
                }
                // each Shiny Ring is a Tavern spell: Fire-forged Evokers improve (permanently)
                let ev: Vec<usize> = (0..c.sides[side].board.len())
                    .filter(|&j| c.sides[side].board[j].alive() && c.db.def(c.sides[side].board[j].card).fx == Fx::FireForgedEvoker).collect();
                for j in ev {
                    let d = c.db.def(c.sides[side].board[j].card);
                    let x = &mut c.sides[side].board[j];
                    x.sd[0] += d.num(0);
                    x.sd[1] += d.num(1);
                    let (e, sd) = (x.eid, x.sd);
                    c.sides[side].gains.sd.push((e, sd));
                }
            }
        }
        Fx::HummingBird => {
            let a = if m.golden { 2 } else { 1 };
            c.sides[side].bonus.all_atk += a;
            for x in c.sides[side].board.iter_mut() { x.atk += a; }
        }
        Fx::ElectricSynthesizer => {
            let a = if m.golden { 2 } else { 1 };
            for j in dragons(c) { c.sides[side].board[j].buff(a, a); }
        }
        Fx::AmberGuardian => {
            let n = if m.golden { 2 } else { 1 };
            let mut pool = dragons(c);
            for _ in 0..n {
                if pool.is_empty() { break; }
                let k = c.rng.below(pool.len());
                let j = pool.swap_remove(k);
                let x = &mut c.sides[side].board[j];
                x.buff(m.sd[0], m.sd[1]);
                x.kw |= kw::DIVINE_SHIELD;
            }
        }
        Fx::BoomInABox => {
            let times = if m.golden { 2 } else { 1 };
            for _ in 0..times {
                for s in [side, 1 - side] {
                    for j in 0..c.sides[s].board.len() {
                        if c.sides[s].board[j].eid != m.eid && c.sides[s].board[j].alive() {
                            c.damage(s, j, m.sd[0], false, false);
                        }
                    }
                }
            }
        }
        Fx::FireForgedEvoker => {
            let mut all = dragons(c);
            all.push(i); // "your Dragons" includes itself
            for j in all { c.sides[side].board[j].buff(m.sd[0], m.sd[1]); }
        }
        _ => {}
    }
}

/// Hero power Start of Combat effects.
pub fn hero_power_soc(c: &mut Combat, side: usize) {
    let Some(h) = c.sides[side].hero_power.clone() else { return };
    match c.db.def(h.card).id.as_str() {
        // Teron, Rapid Reanimation: destroy the chosen minion; an exact copy returns once
        // there is space. The copy's "this game" tribe bonus is re-applied on summon.
        "BG25_HERO_103p" => {
            let Some(i) = c.sides[side].board.iter().position(|m| m.marked && m.alive()) else { return };
            let mut copy = c.sides[side].board[i].clone();
            let b = c.sides[side].bonus;
            let races = c.db.def(copy.card).races;
            if races & race::UNDEAD != 0 { copy.atk -= b.undead_atk; }
            if races & race::BEAST != 0 { copy.atk -= b.beast_atk; copy.hp -= b.beast_hp; copy.max_hp -= b.beast_hp; }
            copy.atk -= b.all_atk;
            copy.marked = false;
            copy.eid = c.new_eid();
            c.sides[side].board[i].doomed = true;
            let origin = c.sides[side].board[i].eid;
            c.sides[side].waiting.push((copy, i, origin));
        }
        // Embrace Your Rage: summon a random minion of your Tier (and get one: from the
        // pool after the combat)
        "TB_BaconShop_HP_103" => {
            let t = c.sides[side].tier;
            let pool: Vec<CardId> = c.db.pooled.iter().copied()
                .filter(|&k| { let d = c.db.def(k); d.pool && d.tier == t && !d.is_golden() })
                .collect();
            if let Some(&k) = c.rng.pick(&pool) {
                let x = c.make(k);
                let pos = c.sides[side].board.len();
                c.summon(side, pos, x);
            }
            if c.sides[side].gains.randoms.len() < 16 && c.db.def(h.card).hp_fx == crate::heroes::Hp::YShaarj {
                c.sides[side].gains.randoms.push(Rand::Tier(t));
            }
        }
        _ => hero_soc_more(c, side, &h),
    }
}

/// Start of Combat of the other hero powers (by effect).
fn hero_soc_more(c: &mut Combat, side: usize, h: &crate::combat::HeroPower) {
    use crate::heroes::Hp;
    let alive: Vec<usize> = (0..c.sides[side].board.len()).filter(|&i| c.sides[side].board[i].alive()).collect();
    match c.db.def(h.card).hp_fx {
        Hp::AlAkir => {
            if let Some(&i) = alive.first() {
                c.sides[side].board[i].kw |= kw::WINDFURY | kw::DIVINE_SHIELD | kw::TAUNT;
            }
        }
        Hp::Deathwing => {
            // ALL minions +2 Attack, permanently (each seat keeps its own)
            for s in 0..2 {
                for i in 0..c.sides[s].board.len() {
                    c.sides[s].board[i].atk += 2;
                    let e = c.sides[s].board[i].eid;
                    c.sides[s].gains.perm.push((e, 2, 0));
                }
            }
        }
        Hp::Illidan => {
            let mut ends: Vec<usize> = Vec::new();
            if let Some(&a) = alive.first() { ends.push(a); }
            if let Some(&b) = alive.last() { if !ends.contains(&b) { ends.push(b); } }
            for &i in &ends {
                c.sides[side].board[i].buff(2, 1);
                let e = c.sides[side].board[i].eid;
                c.immediate.push((side, e));
            }
        }
        Hp::DrekThar | Hp::Vanndar => {
            let pick = if c.db.def(h.card).hp_fx == Hp::DrekThar {
                alive.iter().copied().max_by_key(|&i| (c.sides[side].board[i].atk, std::cmp::Reverse(i)))
            } else {
                alive.iter().copied().max_by_key(|&i| (c.sides[side].board[i].hp, std::cmp::Reverse(i)))
            };
            if let Some(i) = pick {
                let mut x = c.sides[side].board[i].clone();
                x.eid = c.new_eid();
                let slot = c.sides[side].board.len();
                c.sides[side].waiting.push((x, slot, 0));
            }
        }
        Hp::Ozumat => {
            let n = h.sd[0].max(1);
            let mut x = c.make(c.db.id("BG23_HERO_201pt"));
            x.atk = n;
            x.hp = n;
            x.max_hp = n;
            x.kw |= kw::TAUNT;
            let slot = c.sides[side].board.len();
            c.sides[side].waiting.push((x, slot, 0));
        }
        _ => crate::heroes2::soc(c, side, h),
    }
}

/// Hero power effects (by hero power card id).
pub fn hero_power_avenge(id: &str) -> Option<i32> {
    match id {
        // Onyxia, Broodmother: Avenge (4): summon a {0}/{0} Whelp that attacks immediately
        "BG22_HERO_305p" => Some(4),
        _ => None,
    }
}

/// Avenge threshold of a minion, if it has an implemented Avenge.
pub fn avenge_threshold(db: &CardDb, m: &Minion) -> Option<i32> {
    match db.def(m.card).fx {
        Fx::Tw(t) => crate::twfx::avenge_threshold(db, m, t),
        Fx::MercilessWarden | Fx::VindictivePreacher | Fx::DeathlyStriker => Some(db.def(m.card).num(0).max(1)),
        Fx::GraveNarrator => Some(3),
        Fx::RibbitingMagician => Some(db.def(m.card).num(0).max(1)),
        _ => None,
    }
}

/// An Avenge fired: by minion `m`, or by the side's hero power when `m` is None.
/// `pos`: board slot of the death that completed the Avenge (summons go there).
pub fn on_avenge(c: &mut Combat, side: usize, pos: usize, m: Option<&Minion>) {
    match m {
        Some(m) => match c.db.def(m.card).fx {
            Fx::Tw(t) => crate::twfx::avenge(c, side, m, t),
            Fx::MercilessWarden => {
                let times = if m.golden { 2 } else { 1 };
                for _ in 0..times {
                    let e = &c.sides[1 - side].board;
                    let Some(j) = (0..e.len()).filter(|&j| e[j].alive())
                        .max_by_key(|&j| (e[j].hp, std::cmp::Reverse(j))) else { break };
                    c.damage(1 - side, j, m.atk, false, false);
                }
            }
            Fx::GraveNarrator => {
                for _ in 0..if m.golden { 2 } else { 1 } {
                    c.sides[side].gains.randoms.push(Rand::PartnerCommon);
                }
            }
            Fx::DeathlyStriker => {
                let k = if m.golden { 2 } else { 1 };
                for _ in 0..k {
                    c.sides[side].gains.randoms.push(Rand::Race(race::UNDEAD));
                }
                cards_to_hand(c, side, k);
            }
            Fx::RibbitingMagician => {
                let g = &mut c.sides[side].gains.spell_buff;
                g.0 += m.sd[1];
                g.1 += m.sd[2];
            }
            // {2} falls back to the default of {0} when NUM_3 is unset (card text rule)
            Fx::VindictivePreacher => {
                let h = if m.sd[2] != 0 { m.sd[2] } else { c.db.def(m.card).num(0) };
                buff_deity(c, side, m.sd[1], h);
            }
            _ => {}
        },
        None => {
            let Some(h) = c.sides[side].hero_power.clone() else { return };
            if c.db.def(h.card).id == "BG22_HERO_305p" {
                let t = c.db.id("BG22_HERO_305t");
                let mut x = c.make(t);
                x.atk = h.sd[0];
                x.hp = h.sd[0];
                x.max_hp = h.sd[0];
                let eid = x.eid;
                if c.summon(side, pos, x) {
                    c.immediate.push((side, eid));
                }
                if let Some(hp) = c.sides[side].hero_power.as_mut() { hp.sd[0] += 1; }
            }
        }
    }
}

/// Goldrinn-style: your Beasts have +a/+h this game (board now, summons later).
pub fn beasts_this_game(c: &mut Combat, side: usize, a: i32, h: i32) {
    let s = &mut c.sides[side];
    s.bonus.beast_atk += a;
    s.bonus.beast_hp += h;
    s.gains.beast_atk += a;
    s.gains.beast_hp += h;
    for i in 0..s.board.len() {
        if c.db.def(s.board[i].card).races & race::BEAST != 0 {
            s.board[i].buff(a, h);
        }
    }
}

/// Your Undead have +a Attack this game (board now, summons later, and the seat's bonus).
pub fn undead_this_game(c: &mut Combat, side: usize, a: i32) {
    let s = &mut c.sides[side];
    s.bonus.undead_atk += a;
    s.gains.undead_atk += a;
    for i in 0..s.board.len() {
        if s.board[i].alive() && c.db.def(s.board[i].card).races & race::UNDEAD != 0 {
            s.board[i].atk += a;
        }
    }
}

/// Start of Combat Tavern spells cast during the recruit turn (in the order cast).
pub fn spell_soc(c: &mut Combat, side: usize) {
    let spells = std::mem::take(&mut c.sides[side].soc_spells);
    for sp in spells {
        crate::morefx::spell_soc(c, side, c.db.def(sp).spell);
        match c.db.def(sp).spell {
            crate::spells::Sp::BroodOfNozdormu => {
                if let Some(m) = c.sides[side].board.iter_mut().find(|m| m.alive()) {
                    m.atk *= 2;
                }
            }
            crate::spells::Sp::UpperHand => {
                let e = &c.sides[1 - side].board;
                let alive: Vec<usize> = (0..e.len()).filter(|&j| e[j].alive()).collect();
                if let Some(&j) = c.rng.pick(&alive) {
                    let m = &mut c.sides[1 - side].board[j];
                    m.hp = 1;
                    m.max_hp = 1;
                }
            }
            _ => {}
        }
    }
}

/// Defense Mechanism at `ti` is being attacked: Divine Shield to 1 (golden: 2) other random
/// friendly minions that lack it (assumption: shielded ones aren't picked).
pub fn defense_mechanism(c: &mut Combat, side: usize, ti: usize) {
    let me = &c.sides[side].board[ti];
    let n = if me.golden { 2 } else { 1 };
    let eid = me.eid;
    for _ in 0..n {
        let cand: Vec<usize> = (0..c.sides[side].board.len())
            .filter(|&i| {
                let x = &c.sides[side].board[i];
                x.eid != eid && x.alive() && !x.has(kw::DIVINE_SHIELD)
            })
            .collect();
        let Some(&i) = c.rng.pick(&cand) else { break };
        c.sides[side].board[i].kw |= kw::DIVINE_SHIELD;
        on_bonus_keyword(c, side);
    }
}

/// Map a card id (normal or golden) to its effect.
pub fn classify(id: &str) -> Fx {
    if let Some(x) = crate::twfx::classify_fx(id) {
        return x;
    }
    match id {
        "BGFYM_000" | "BGFYM_000_G" => Fx::CThun,
        "BGFYM_009" | "BGFYM_009_G" => Fx::NZoth,
        "BGFYM_011" | "BGFYM_011_G" => Fx::YShaarj,
        "BG37_521" | "BG37_521_G" => Fx::SicklyOoze,
        "BG36_109" | "BG36_109_G" => Fx::ShadowOfDoubt,
        "BG36_113" | "BG36_113_G" => Fx::DriftingSacrifice,
        "BG37_050" | "BG37_050_G" => Fx::EruptingEyestalk,
        "BG37_054" | "BG37_054_G" => Fx::VindictivePreacher,
        // Harmless Bonehead: two 1/1 Skeletons (golden: four)
        "BG28_300" => Fx::SummonTokens("BG_ICC_026t", 2),
        "BG28_300_G" => Fx::SummonTokens("BG_ICC_026t", 4),
        // Manasaber: two 0/1 Cublings with Taunt (golden: four)
        "BG26_800" => Fx::SummonTokens("BG26_800t", 2),
        "BG26_800_G" => Fx::SummonTokens("BG26_800t", 4),
        // Sewer Rat: a 2/3 Half-Shell with Taunt
        "BG19_010" => Fx::SummonTokens("BG19_010t", 1),
        "BG19_010_G" => Fx::SummonTokens("BG19_010_Gt", 1),
        // Sewer Lord: two Sewer Rats
        "BG35_604" => Fx::SummonTokens("BG19_010", 2),
        "BG35_604_G" => Fx::SummonTokens("BG19_010_G", 2),
        // Imprisoner: a 1/1 Imp
        "BGS_014" => Fx::SummonTokens("BG_BRM_006t", 1),
        "TB_BaconUps_113" => Fx::SummonTokens("TB_BaconUps_030t", 1),
        // Cord Puller: a Microbot
        "BG29_611" => Fx::SummonTokens("BG_BOT_312t", 1),
        "BG29_611_G" => Fx::SummonTokens("TB_BaconUps_032t", 1),
        // Auto Assembler: an Ancestral Automaton (golden: a Golden one; log 2026-12-17)
        "BG32_172" => Fx::SummonTokens("BG_TTN_401", 1),
        "BG32_172_G" => Fx::SummonTokens("BG_TTN_401_G", 1),
        "BG_TTN_401" | "BG_TTN_401_G" => Fx::Automaton,
        "BG34_Giant_362" | "BG34_Giant_362_G" => Fx::TimewarpedGoldrinn,
        "BG37_014" | "BG37_014_G" => Fx::LandUpheaver,
        "BG26_817" | "BG26_817_G" => Fx::BladeCollector,
        "BG37_182" | "BG37_182_G" => Fx::DefenseMechanism,
        "BG23_318" | "BG23_318_G" => Fx::Leeroy,
        "BG25_010" => Fx::SummonTokens("BG25_010t", 1),
        "BG25_010_G" => Fx::SummonTokens("BG25_010_Gt", 2),
        "BG25_013" | "BG25_013_G" => Fx::RotHideGnoll,
        "BG37_876" | "BG37_876_G" => Fx::ShackledShade,
        "BGDUO31_208" | "BGDUO31_208_G" => Fx::SanlaynScribe,
        "BG34_690" | "BG34_690_G" => Fx::Plaguerunner,
        "BG34_694" | "BG34_694_G" => Fx::WintergraspGhoul,
        "BG28_309" | "BG28_309_G" => Fx::Mummifier,
        "BGDUO_112" | "BGDUO_112_G" => Fx::GraveNarrator,
        "BG31_835" | "BG31_835_G" => Fx::DeathlyStriker,
        "BG26_802" | "BG26_802_G" => Fx::BananaSlamma,
        "BG37_180" | "BG37_180_G" => Fx::BotLauncher,
        "BGS_126" | "TB_BaconUps_166" => Fx::WildfireElemental,
        "BG37_888" | "BG37_888_G" => Fx::DesertDuelist,
        "BG37_886" | "BG37_886_G" => Fx::CraftyCookfire,
        "BG37_016" | "BG37_016_G" => Fx::EffusiveDancer,
        "BG35_881" | "BG35_881_G" => Fx::LeylineSurfacer,
        "BGS_121" | "TB_BaconUps_165" => Fx::GentleDjinni,
        "BGDUO_110" | "BGDUO_110_G" => Fx::FeistyFreshwater,
        "BG34_856" | "BG34_856_G" => Fx::Waveling,
        "BGS_071" | "TB_BaconUps_123" => Fx::DeflectOBot,
        "BG33_809" | "BG33_809_G" => Fx::DivineSparkbot,
        "BG37_019" | "BG37_019_G" => Fx::HammerHero,
        "BG37_018" | "BG37_018_G" => Fx::PrototypeBuilder,
        "BG36_854" | "BG36_854_G" => Fx::RescueBot,
        "BG32_891" | "BG32_891_G" => Fx::Shadowdancer,
        "BG21_015" | "BG21_015_G" => Fx::Tarecgosa,
        "BG36_116" | "BG36_116_G" => Fx::UnderrotSpawn,
        "BGDUO_701" | "BGDUO_701_G" => Fx::CThraxWrecker,
        "BG37_514" | "BG37_514_G" => Fx::OminousOoze,
        "BG37_049" | "BG37_049_G" => Fx::TaintedTormentor,
        "BG30_103" | "BG30_103_G" => Fx::FreeTravelWinner,
        "BG25_016" | "BG25_016_G" => Fx::SindoreiStraightShot,
        "BG34_604" | "BG34_604_G" => Fx::HeroicUnderdog,
        "BGS_012" | "TB_BaconUps_087" => Fx::KangorsApprentice,
        "BG20_101" | "BG20_101_G" => Fx::Roadboar,
        "BG20_104" | "BG20_104_G" => Fx::Bonker,
        "BG23_017" | "BG23_017_G" => Fx::SanguineChampion,
        "BG26_160" | "BG26_160_G" => Fx::PricklyPiper,
        "BG26_867" | "BG26_867_G" => Fx::ThreeLilQuilboar,
        "BG28_583" | "BG28_583_G" => Fx::GeomagusRoogug,
        "BG33_883" | "BG33_883_G" => Fx::RazorfenVineweaver,
        "BG33_884" | "BG33_884_G" => Fx::BloodsnoutWarlord,
        "BG33_885" | "BG33_885_G" => Fx::SanguineRefiner,
        "BG33_886" | "BG33_886_G" => Fx::TuskedCamper,
        "BG35_432" | "BG35_432_G" => Fx::BristlebackBully,
        "BG37_034" | "BG37_034_G" => Fx::Geopriestess,
        "BGDUO_111" | "BGDUO_111_G" => Fx::GenerousGeomancer,
        "BG33_821" | "BG33_821_G" => Fx::ShipwreckedRascal,
        "BG33_822" | "BG33_822_G" => Fx::BigwigBandit,
        "BG36_521" | "BG36_521_G" => Fx::LockedUpMutineer,
        "BGDUO31_207" | "BGDUO31_207_G" => Fx::WheeledCrewmate,
        "BG26_354" | "BG26_354_G" => Fx::ChoralMrrrglr,
        "BG34_142" | "BG34_142_G" => Fx::CostumeEnthusiast,
        "BG27_556" | "BG27_556_G" => Fx::DiremuckForager,
        "BG29_300" | "BG29_300_G" => Fx::Winterfinner,
        "BG32_330" | "BG32_330_G" => Fx::FlightyScout,
        "BG32_336" | "BG32_336_G" => Fx::GormlingGourmet,
        "BG35_143" | "BG35_143_G" => Fx::DeepwaterChieftain,
        "BG37_863" | "BG37_863_G" => Fx::GreymistInfiltrator,
        "BG29_813" | "BG29_813_G" => Fx::PersistentPoet,
        "BG33_924" | "BG33_924_G" => Fx::BlueWhelp,
        "BG37_304" | "BG37_304_G" => Fx::TimelessMount,
        "BG32_820" | "BG32_820_G" => Fx::FirescaleHoarder,
        "BG34_633" | "BG34_633_G" => Fx::DraconicWarden,
        "BG36_245" | "BG36_245_G" => Fx::RunicArcanist,
        "BG36_731" | "BG36_731_G" => Fx::ImpLusionist,
        "BG36_730" | "BG36_730_G" => Fx::TrappedClapper,
        "BG37_006" | "BG37_006_G" => Fx::NonchalantNapper,
        "BG37_008" | "BG37_008_G" => Fx::ImpErial,
        "BG26_148" | "BG26_148_G" => Fx::ScrapScraper,
        "BG37_178" | "BG37_178_G" => Fx::LightGenerator,
        "BG35_602" | "BG35_602_G" => Fx::LurkingLeviathan,
        "BGS_008" | "TB_BaconUps_057" => Fx::Ghastcoiler,
        "BGDUO31_203" | "BGDUO31_203_G" => Fx::ShiftySnake,
        "BG37_326" | "BG37_326_G" => Fx::FlyingMonkey,
        "BG37_327" | "BG37_327_G" => Fx::GreatDirewolf,
        "BG36_204" | "BG36_204_G" => Fx::HeadhunterGryphon,
        "BG37_323" | "BG37_323_G" => Fx::RibbitingMagician,
        "BG36_763" | "BG36_763_G" => Fx::TreasureParrot,
        "BG37_324" | "BG37_324_G" => Fx::Loti,
        "BGS_078" | "TB_BaconUps_135" => Fx::MonstrousMacaw,
        "BGS_018" | "TB_BaconUps_085" => Fx::Goldrinn,
        "BG37_051" | "BG37_051_G" => Fx::UnderrotInfestor,
        "BG37_330" | "BG37_330_G" => Fx::Ucha,
        "BG29_864" | "BG29_864_G" => Fx::AridAtrocity,
        "BG37_Giant_820" | "BG37_Giant_820_G" => Fx::TimewarpedSergeant,
        "BG30_124" | "BG30_124_G" => Fx::ThunderingAbomination,
        "BG30_129" | "BG30_129_G" => Fx::CatacombCrasher,
        "BG37_039" | "BG37_039_G" => Fx::SaroniteColossus,
        "BG34_Giant_595" | "BG34_Giant_595_G" | "BG23_HERO_201_Buddy" | "BG23_HERO_201_Buddy_G" => Fx::TimewarpedTamuzo,
        "BG37_510" | "BG37_510_G" => Fx::MercilessWarden,
        "BG22_402" | "BG22_402_G" => Fx::MantidQueen,
        "BG37_887" | "BG37_887_G" => Fx::DriftawayDjinni,
        "BG26_805" | "BG26_805_G" => Fx::HummingBird,
        "BG26_963" | "BG26_963_G" => Fx::ElectricSynthesizer,
        "BG24_500" | "BG24_500_G" => Fx::AmberGuardian,
        "BG36_620" | "BG36_620_G" => Fx::BoomInABox,
        "BG32_822" | "BG32_822_G" => Fx::FireForgedEvoker,
        _ => match id.trim_end_matches("_G") {
            "BG25_354" => Fx::TitusRivendare,
            "BG25_022" => Fx::ScarletSkull,
            _ => Fx::None,
        },
    }
}

/// One Deathrattle "instance" to resolve: whose, which effect, where to summon.
#[derive(Clone, Debug)]
pub enum Dr {
    Card,
    Attached(Attached),
}

fn is_race(c: &Combat, card: CardId, r: u16) -> bool {
    c.db.def(card).races & r != 0
}

/// Resolve one deathrattle instance of minion `m` for `side`, summoning at `pos`.
/// Returns how many minions were placed (so later summons go further right).
pub fn run_deathrattle(c: &mut Combat, side: usize, pos: usize, m: &Minion, dr: &Dr) -> usize {
    match dr {
        Dr::Card => match c.db.def(m.card).fx {
            Fx::Tw(t) => crate::twfx::deathrattle(c, side, pos, m, t),
            Fx::NZoth => {
                // back to sleep: reawakens after sd[1] more friendly Aberrations die
                if let Some(d) = c.sides[side].deity.as_mut() {
                    if d.god == m.card && d.awake {
                        d.awake = false;
                        d.left = m.sd[1].max(1);
                    }
                }
                0
            }
            Fx::DriftingSacrifice => {
                buff_deity(c, side, m.sd[0], m.sd[1]);
                0
            }
            Fx::KangorsApprentice => {
                let n = if m.golden { 4 } else { 2 };
                let list: Vec<CardId> = c.sides[side].mech_dead.iter().copied().take(n).collect();
                let mut placed = 0;
                for card in list {
                    placed += c.summon_n(side, pos + placed, card, 1);
                }
                placed
            }
            Fx::YShaarj => {
                // the first sd[1] Aberrations that died this combat, with their max stats
                let n = (m.sd[1].max(0) as usize).min(c.sides[side].aber_dead.len());
                let list: Vec<Minion> = c.sides[side].aber_dead[..n].to_vec();
                let mut placed = 0;
                for a in list {
                    let mut x = c.make(a.card);
                    x.atk = a.atk;
                    x.hp = a.max_hp;
                    x.max_hp = a.max_hp;
                    x.sd = a.sd;
                    if c.summon(side, pos + placed, x) {
                        placed += 1;
                    }
                }
                placed
            }
            Fx::SummonTokens(tok, n) => {
                let t = c.db.id(tok);
                c.summon_n(side, pos, t, n as usize)
            }
            Fx::ScarletSkull => {
                let (a, h) = if m.golden { (2, 4) } else { (1, 2) };
                let undead: Vec<usize> = (0..c.sides[side].board.len())
                    .filter(|&i| c.sides[side].board[i].alive() && is_race(c, c.sides[side].board[i].card, race::UNDEAD))
                    .collect();
                if let Some(&i) = c.rng.pick(&undead) {
                    c.sides[side].board[i].buff(a, h);
                }
                0
            }
            Fx::Goldrinn => {
                beasts_this_game(c, side, m.sd[0], m.sd[1]);
                0
            }
            Fx::TimewarpedGoldrinn => {
                // per cast: the minion's logged counters, else the card default (6/6)
                let (a, h) = if m.sd[0] > 0 || m.sd[1] > 0 { (m.sd[0], m.sd[1]) } else { (6, 6) };
                let casts = if m.golden { 4 } else { 2 };
                for _ in 0..casts {
                    beasts_this_game(c, side, a, h);
                }
                0
            }
            Fx::LandUpheaver => {
                let times = if m.golden { 2 } else { 1 };
                for _ in 0..times {
                    for x in c.sides[side].board.iter_mut() {
                        if x.alive() && c.db.def(x.card).races & race::ELEMENTAL != 0 {
                            x.buff(m.sd[0], m.sd[1]);
                        }
                    }
                }
                0
            }
            Fx::Leeroy => {
                // destroy the killer if it is still in play (deaths by effects record none)
                if m.killer != 0 {
                    if let Some(x) = c.sides[1 - side].board.iter_mut().find(|x| x.eid == m.killer && x.alive()) {
                        x.doomed = true;
                    }
                }
                0
            }
            Fx::UnderrotSpawn => {
                let n = if m.golden { 2 } else { 1 };
                let placed = c.summon_n(side, pos, c.db.id("BGFYM_002t"), n);
                let a = m.sd[0];
                for x in c.sides[side].board.iter_mut().filter(|x| x.alive()) {
                    x.atk += a;
                }
                placed
            }
            Fx::CThraxWrecker => {
                buff_deity(c, side, m.sd[0], m.sd[1]);
                c.sides[side].gains.partner_deity.0 += m.sd[0];
                c.sides[side].gains.partner_deity.1 += m.sd[1];
                0
            }
            Fx::OminousOoze => {
                let k = if m.golden { 2 } else { 1 };
                let ooze = c.db.id("BG36_305");
                for _ in 0..k {
                    c.sides[side].gains.cards.push(ooze);
                }
                cards_to_hand(c, side, k);
                0
            }
            Fx::UnderrotInfestor => {
                let n = if m.golden { 4 } else { 2 };
                let t = c.db.id("BGFYM_002t");
                let mut placed = 0;
                for _ in 0..n {
                    let mut x = c.make(t);
                    x.atk += m.atk;
                    if c.summon(side, pos + placed, x) { placed += 1; }
                }
                placed
            }
            Fx::Ucha => {
                let t = c.db.id(if m.golden { "BG37_330_Gt" } else { "BG37_330t" });
                let mut x = c.make(t);
                x.atk = m.sd[0];
                x.hp = m.sd[1];
                x.max_hp = m.sd[1];
                c.summon(side, pos, x) as usize
            }
            Fx::AridAtrocity => {
                let t = c.db.id("BG29_864t");
                let mut x = c.make(t);
                x.atk = m.sd[0];
                x.hp = m.sd[1];
                x.max_hp = m.sd[1];
                c.summon(side, pos, x) as usize
            }
            Fx::Plaguerunner => {
                let a = if c.in_shop { m.sd[1] } else { m.sd[0] };
                undead_this_game(c, side, a);
                0
            }
            Fx::WintergraspGhoul => {
                let k = if m.golden { 2 } else { 1 };
                let t = c.db.id("BG34_888");
                for _ in 0..k {
                    c.sides[side].gains.cards.push(t);
                }
                cards_to_hand(c, side, k);
                0
            }
            Fx::Mummifier => {
                let k = if m.golden { 2 } else { 1 };
                for _ in 0..k {
                    let cand: Vec<usize> = (0..c.sides[side].board.len()).filter(|&i| {
                        let x = &c.sides[side].board[i];
                        x.alive() && x.eid != m.eid && !x.has(kw::REBORN) && is_race(c, x.card, race::UNDEAD)
                    }).collect();
                    let Some(&i) = c.rng.pick(&cand) else { break };
                    c.sides[side].board[i].kw |= kw::REBORN;
                }
                0
            }
            Fx::Ghastcoiler => {
                let mut placed = 0;
                for _ in 0..m.sd[0].max(0) {
                    let Some(&card) = c.rng.pick(&c.db.dr_pool) else { break };
                    let x = c.make(card);
                    if c.summon(side, pos + placed, x) { placed += 1; }
                }
                placed
            }
            Fx::EffusiveDancer | Fx::LeylineSurfacer => {
                let k = if m.golden { 2 } else { 1 };
                for _ in 0..k {
                    let id = if c.db.def(m.card).fx == Fx::LeylineSurfacer {
                        "BG35_911"
                    } else {
                        *c.rng.pick(&["BG37_891", "BG37_892", "BG37_893", "BG37_890"]).unwrap()
                    };
                    let t = c.db.id(id);
                    c.sides[side].gains.cards.push(t);
                }
                cards_to_hand(c, side, k);
                0
            }
            Fx::GentleDjinni => {
                let k = if m.golden { 2 } else { 1 };
                for _ in 0..k {
                    c.sides[side].gains.randoms.push(Rand::Race(race::ELEMENTAL));
                }
                cards_to_hand(c, side, k);
                0
            }
            Fx::FeistyFreshwater => {
                let n = if m.golden { 4 } else { 2 };
                c.sides[side].gains.free_refreshes += n;
                c.sides[side].gains.partner_refreshes += n;
                0
            }
            Fx::Waveling => {
                for _ in 0..if m.golden { 2 } else { 1 } {
                    c.sides[side].gains.refresh_buffs.push((m.sd[0], m.sd[1]));
                }
                0
            }
            Fx::DivineSparkbot | Fx::RescueBot => {
                let k = if m.golden { 2 } else { 1 };
                // Rescue Bot: Repair Job; Divine Sparkbot: Sanctify
                let spell = c.db.id(if c.db.def(m.card).fx == Fx::RescueBot { "BG36_624" } else { "BG33_817" });
                for _ in 0..k {
                    c.sides[side].gains.cards.push(spell);
                }
                cards_to_hand(c, side, k);
                0
            }
            Fx::Shadowdancer | Fx::ImpLusionist => {
                let (id, k) = if c.db.def(m.card).fx == Fx::Shadowdancer {
                    ("BG28_886", if m.golden { 2 } else { 1 })
                } else {
                    ("BG36_880", m.sd[0].max(1) as usize)
                };
                let spell = c.db.id(id);
                for _ in 0..k {
                    c.sides[side].gains.cards.push(spell);
                }
                cards_to_hand(c, side, k);
                0
            }
            Fx::TimelessMount | Fx::FirescaleHoarder | Fx::DraconicWarden | Fx::GormlingGourmet | Fx::DeepwaterChieftain => {
                let k = if m.golden { 2 } else { 1 };
                for _ in 0..k {
                    let id = match c.db.def(m.card).fx {
                        Fx::TimelessMount => "BG28_814",
                        Fx::FirescaleHoarder => "BG28_168",
                        Fx::GormlingGourmet => "BG32_337",
                        Fx::DeepwaterChieftain => "BG35_149",
                        _ => *c.rng.pick(&CHROMADRAKES).unwrap(),
                    };
                    let card = c.db.id(id);
                    c.sides[side].gains.cards.push(card);
                }
                cards_to_hand(c, side, k);
                0
            }
            Fx::SanguineChampion | Fx::PricklyPiper => {
                let (a, h) = if c.db.def(m.card).fx == Fx::SanguineChampion {
                    (m.sd[0], m.sd[1])
                } else {
                    (if m.golden { 2 } else { 1 }, 0)
                };
                c.sides[side].bonus.gem_atk += a;
                c.sides[side].bonus.gem_hp += h;
                c.sides[side].gains.gem.0 += a;
                c.sides[side].gains.gem.1 += h;
                0
            }
            Fx::ThreeLilQuilboar => {
                let n = if m.golden { 6 } else { 3 };
                c.gems_on_all(side, n, None, |db, x| db.def(x.card).races & race::QUILBOAR != 0);
                0
            }
            Fx::BristlebackBully | Fx::GenerousGeomancer => {
                let k = if m.golden { 2 } else { 1 };
                let bully = c.db.def(m.card).fx == Fx::BristlebackBully;
                let gem = c.db.id(if bully { "BG20_GEM_Taunt" } else { "BG20_GEM" });
                for _ in 0..k {
                    c.sides[side].gains.cards.push(gem);
                    if !bully {
                        c.sides[side].gains.partner_cards.push(gem);
                    }
                }
                cards_to_hand(c, side, k);
                0
            }
            Fx::ShipwreckedRascal => {
                let k = if m.golden { 2 } else { 1 };
                for _ in 0..k {
                    let id = *c.rng.pick(&crate::spells::BOUNTIES).unwrap();
                    let card = c.db.id(id);
                    c.sides[side].gains.cards.push(card);
                }
                cards_to_hand(c, side, k);
                0
            }
            Fx::LockedUpMutineer => {
                c.sides[side].gains.lockbox.push(m.sd[0].max(1));
                cards_to_hand(c, side, 1);
                0
            }
            Fx::WheeledCrewmate => {
                c.sides[side].gains.tier_disc += if m.golden { 2 } else { 1 };
                0
            }
            Fx::TrappedClapper => {
                let k = if m.golden { 2 } else { 1 };
                for r in 0..(m.sd[0].clamp(0, 4) as usize) {
                    c.sides[side].gains.fodder[r] += k;
                }
                0
            }
            Fx::ScrapScraper => {
                let k = if m.golden { 2 } else { 1 };
                for _ in 0..k {
                    c.sides[side].gains.randoms.push(Rand::Magnetic);
                }
                cards_to_hand(c, side, k);
                0
            }
            Fx::ShiftySnake => {
                for _ in 0..if m.golden { 2 } else { 1 } {
                    c.sides[side].gains.randoms.push(Rand::PartnerDeathrattle);
                }
                0
            }
            Fx::FlyingMonkey => {
                let t = c.db.id("BG28_897");
                for _ in 0..m.sd[0].max(0) {
                    c.sides[side].gains.cards.push(t);
                }
                cards_to_hand(c, side, m.sd[0].max(0) as usize);
                0
            }
            Fx::TimewarpedSergeant => {
                let h = m.sd[0];
                for x in c.sides[side].board.iter_mut() {
                    if x.eid != m.eid { x.buff(0, h); }
                }
                0
            }
            _ => 0,
        },
        Dr::Attached(Attached::RitualSkeleton) => {
            let t = c.db.id("BG_ICC_026t");
            c.summon_n(side, pos, t, 1)
        }
        Dr::Attached(Attached::Magnet { card, .. } | Attached::TempDr { card }) => {
            // a magnetized minion's Deathrattle, resolved as if the magnet itself died here
            let mut x = m.clone();
            x.card = *card;
            x.golden = c.db.def(*card).is_golden();
            let d = c.db.def(*card);
            x.sd = [d.num(0), d.num(1), d.num(2), d.num(3)];
            run_deathrattle(c, side, pos, &x, &Dr::Card)
        }
        Dr::Attached(Attached::Grow { .. } | Attached::SpellExtra { .. } | Attached::Linked { .. }) => 0,
        Dr::Attached(Attached::TempSummon { card }) => {
            // Timewarped Graverobber: "Deathrattle: Summon that minion" (a fresh copy)
            c.summon_n(side, pos, *card, 1)
        }
        Dr::Attached(Attached::Gift { g, .. }) => crate::darkgift::deathrattle(c, side, m, *g),
        Dr::Attached(Attached::Golemancy) => {
            let t = c.db.id("BG29_864t");
            let mut x = c.make(t);
            x.atk = m.atk;
            x.hp = m.max_hp;
            x.max_hp = m.max_hp;
            c.summon(side, pos, x) as usize
        }
    }
}

/// "Whenever you summon" triggers, after `side` summoned the minion now at `pos`.
pub fn on_summon(c: &mut Combat, side: usize, pos: usize) {
    let card = c.sides[side].board[pos].card;
    let eid = c.sides[side].board[pos].eid;
    if is_race(c, card, race::ABERRATION) {
        let add: i32 = c.sides[side].board.iter()
            .filter(|w| w.eid != eid && w.alive() && c.db.def(w.card).fx == Fx::TaintedTormentor).map(|w| w.sd[0]).sum();
        c.sides[side].board[pos].atk += add;
    }
    let undead = is_race(c, card, race::UNDEAD);
    let aberration = is_race(c, card, race::ABERRATION);
    let beast = is_race(c, card, race::BEAST);
    let mech = is_race(c, card, race::MECH);
    for i in 0..c.sides[side].board.len() {
        let (fx, sd, g, weid) = {
            let w = &c.sides[side].board[i];
            if w.eid == eid || !w.alive() { continue; }
            (c.db.def(w.card).fx, w.sd, w.golden, w.eid)
        };
        match fx {
            Fx::ThunderingAbomination if undead => {
                c.sides[side].board[i].buff(sd[0], sd[1]);
                c.sides[side].gains.perm.push((weid, sd[0], sd[1]));
            }
            Fx::DeflectOBot if mech => {
                let w = &mut c.sides[side].board[i];
                w.atk += sd[0];
                w.kw |= kw::DIVINE_SHIELD;
            }
            Fx::BananaSlamma if beast => {
                let k = if g { 2 } else { 1 };
                let s = &mut c.sides[side].board[pos];
                s.atk += s.atk * k;
            }
            // assumption: "improve this" = +{1} grows by the card's base {1} (3; golden 6)
            Fx::LurkingLeviathan if beast => {
                c.sides[side].board[pos].atk += sd[1];
                let w = &mut c.sides[side].board[i];
                w.sd[1] += c.db.def(w.card).num(1);
                let s2 = w.sd;
                c.sides[side].gains.sd.push((weid, s2));
            }
            Fx::EruptingEyestalk if aberration => {
                c.sides[side].board[i].buff(sd[0], sd[1]);
                buff_deity(c, side, sd[0], sd[1]);
            }
            Fx::TimewarpedTamuzo => {
                let k = if g { 2 } else { 1 };
                let s = &mut c.sides[side].board[pos];
                // doubles its Health stat, not the damage (measured: 84 with 5 damage
                // became 168 with 5 damage)
                let (a, h) = (s.atk * k, s.max_hp * k);
                s.buff(a, h);
            }
            _ => {}
        }
    }
}

/// "Whenever you would summon an excess minion" triggers.
pub fn on_excess(c: &mut Combat, side: usize, card: CardId) {
    let undead = is_race(c, card, race::UNDEAD);
    for i in 0..c.sides[side].board.len() {
        let (fx, sd) = {
            let w = &c.sides[side].board[i];
            if !w.alive() { continue; }
            (c.db.def(w.card).fx, w.sd)
        };
        match fx {
            Fx::CatacombCrasher => {
                for x in c.sides[side].board.iter_mut() {
                    x.buff(sd[0], sd[1]);
                    c.sides[side].gains.perm.push((x.eid, sd[0], sd[1]));
                }
            }
            Fx::SaroniteColossus => {
                let b = &mut c.sides[side].board;
                if let Some(j) = (0..b.len()).filter(|&j| b[j].alive()).max_by_key(|&j| (b[j].hp, std::cmp::Reverse(j))) {
                    b[j].buff(sd[0], sd[1]);
                }
            }
            // "(+{2}/+{3} if it doesn't fit!)": NUM_3/NUM_4, 3x the normal gain in the log
            Fx::ThunderingAbomination if undead => {
                let (a, h) = if sd[2] > 0 { (sd[2], sd[3]) } else { (sd[0] * 3, sd[1] * 3) };
                c.sides[side].board[i].buff(a, h);
                let e = c.sides[side].board[i].eid;
                c.sides[side].gains.perm.push((e, a, h));
            }
            _ => {}
        }
    }
}

// ---------------------------------------------------------------------------------------
// Akazamzarak Secrets (hero power Prestidigitation). Each triggers once per combat.
// Log (16:01): Pack Tactics puts its copy just right of the attacked minion (tribe bonus
// applies, keywords are kept, stats set to 3/3); Venomstrike Trap's Cobra goes to the far
// right; neither triggers while the board is full (the Secret stays).
// ---------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Secret {
    /// When a friendly minion is attacked, summon a 3/3 copy (Better: a full copy).
    PackTactics { full: bool },
    /// When a friendly minion is attacked, summon a copy of it.
    SplittingImage,
    /// When attacked, summon a 2/3 Poisonous Cobra (Better: with Reborn).
    Venomstrike { reborn: bool },
    /// When attacked, summon three 1/1 Snakes.
    SnakeTrap,
    /// When attacked, give it Divine Shield.
    Autodefense,
    /// When a friendly minion dies, give a random friendly minion +3/+2.
    Avenge,
    /// When a friendly minion dies, return it to life with 1 Health (Better: full copy).
    Redemption { full: bool },
    /// After an enemy minion deals 3+ damage, destroy it.
    Reckoning,
}

/// Secrets the engine knows; others (Effigy, Hand of Salvation, Ice Block, Competitive
/// Spirit) return None and are ignored.
pub fn secret_from(id: &str) -> Option<Secret> {
    Some(match id {
        "TB_Bacon_Secrets_15" => Secret::PackTactics { full: false },
        "TB_Bacon_Secrets_15b" => Secret::PackTactics { full: true },
        "TB_Bacon_Secrets_04" => Secret::SplittingImage,
        "TB_Bacon_Secrets_01" => Secret::Venomstrike { reborn: false },
        "TB_Bacon_Secrets_01b" => Secret::Venomstrike { reborn: true },
        "TB_Bacon_Secrets_02" => Secret::SnakeTrap,
        "TB_Bacon_Secrets_07" | "TB_Bacon_Secrets_07b" => Secret::Autodefense,
        "TB_Bacon_Secrets_08" => Secret::Avenge,
        "TB_Bacon_Secrets_10" => Secret::Redemption { full: false },
        "TB_Bacon_Secrets_10b" => Secret::Redemption { full: true },
        "TB_Bacon_Secrets_14" => Secret::Reckoning,
        _ => return None,
    })
}

/// Summon an exact copy (stats as they are now; the tribe bonus isn't added twice).
fn summon_copy(c: &mut Combat, side: usize, pos: usize, src: &Minion, atk: i32, hp: i32) -> bool {
    let mut x = src.clone();
    x.eid = c.new_eid();
    x.doomed = false;
    x.atk = atk;
    x.hp = hp;
    x.max_hp = hp;
    let eid = x.eid;
    if !c.summon(side, pos, x) {
        return false;
    }
    if let Some(m) = c.sides[side].board.iter_mut().find(|m| m.eid == eid) {
        m.atk = atk;
        m.hp = hp;
        m.max_hp = hp;
    }
    true
}

/// `side`'s minion at `ti` is about to be attacked.
pub fn on_attacked(c: &mut Combat, side: usize, ti: usize) {
    let mut k = 0;
    while k < c.sides[side].secrets.len() {
        let sec = c.sides[side].secrets[k];
        let full = c.sides[side].board.len() >= crate::combat::BOARD_MAX;
        if ti >= c.sides[side].board.len() { return; }
        let t = c.sides[side].board[ti].clone();
        let end = c.sides[side].board.len();
        let fired = match sec {
            Secret::PackTactics { full: f } if !full => {
                // stats set to 3/3; the summon adds the tribe bonus (log: 4/3 Rider)
                if f {
                    summon_copy(c, side, ti + 1, &t, t.atk, t.hp.max(1))
                } else {
                    let mut x = t.clone();
                    x.eid = c.new_eid();
                    x.doomed = false;
                    x.atk = 3;
                    x.hp = 3;
                    x.max_hp = 3;
                    c.summon(side, ti + 1, x)
                }
            }
            Secret::SplittingImage if !full => summon_copy(c, side, ti + 1, &t, t.atk, t.hp.max(1)),
            Secret::Venomstrike { reborn } if !full => {
                let mut x = c.make(c.db.id("BG_EX1_170"));
                if reborn { x.kw |= kw::REBORN; }
                c.summon(side, end, x)
            }
            Secret::SnakeTrap if !full => {
                let snake = c.db.id("BG_EX1_554t");
                c.summon_n(side, end, snake, 3) > 0
            }
            Secret::Autodefense => {
                c.sides[side].board[ti].kw |= kw::DIVINE_SHIELD;
                true
            }
            _ => false,
        };
        if fired {
            c.sides[side].gains.secrets_used.push(sec);
            c.sides[side].secrets.remove(k);
        } else {
            k += 1;
        }
    }
}

/// A friendly minion `m` of `side` died (its slot among the survivors is `slot`).
pub fn on_friendly_death(c: &mut Combat, side: usize, slot: usize, m: &Minion) {
    let mut k = 0;
    while k < c.sides[side].secrets.len() {
        let fired = match c.sides[side].secrets[k] {
            Secret::Avenge => {
                let alive: Vec<usize> = (0..c.sides[side].board.len()).filter(|&i| c.sides[side].board[i].alive()).collect();
                if alive.is_empty() {
                    false
                } else {
                    let i = alive[c.rng.below(alive.len())];
                    c.sides[side].board[i].buff(3, 2);
                    true
                }
            }
            Secret::Redemption { full } => {
                if full {
                    summon_copy(c, side, slot, m, m.atk, m.max_hp)
                } else {
                    let mut x = c.make(m.card);
                    x.hp = 1;
                    c.summon(side, slot, x)
                }
            }
            _ => false,
        };
        if fired {
            let sec = c.sides[side].secrets.remove(k);
            c.sides[side].gains.secrets_used.push(sec);
            return; // one Secret per death
        }
        k += 1;
    }
}

/// "Give your Deity +a/+h": the sleeping Deity's stats, and the god if it's on the board.
pub fn buff_deity(c: &mut Combat, side: usize, a: i32, h: i32) {
    let Some(d) = c.sides[side].deity.as_mut() else { return };
    d.atk += a;
    d.hp += h;
    // the Deity is the player's: the buff stays (my judgement)
    c.sides[side].gains.deity.0 += a;
    c.sides[side].gains.deity.1 += h;
    let (god, awake) = (d.god, d.awake);
    if awake {
        for m in c.sides[side].board.iter_mut().filter(|m| m.card == god && m.alive()) {
            m.buff(a, h);
        }
    }
}

/// `n` cards were added to `side`'s hand (the hand isn't modelled; assumed not full).
pub fn cards_to_hand(c: &mut Combat, side: usize, n: usize) {
    for i in 0..c.sides[side].board.len() {
        let w = &c.sides[side].board[i];
        if w.alive() && c.db.def(w.card).fx == Fx::ShadowOfDoubt {
            let (a, h) = (w.sd[0], w.sd[1]);
            for _ in 0..n {
                buff_deity(c, side, a, h);
            }
        }
    }
}
