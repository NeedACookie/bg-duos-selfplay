//! Shop-phase card effects (Battlecries, "after you play", end/start of turn, "when you
//! sell", "whenever a card is added to your hand", Duos passing), for the common tier 1–3
//! minions. Combat effects live in `effects.rs`; a card can have both (Electric
//! Synthesizer: Battlecry here, Start of Combat there).
//!
//! Numbers come from the minion's `sd` counters (golden cards carry their own defaults);
//! cards without numbers double when golden, as their golden text says. A magnetized
//! minion's shop effect keeps working on its host (`Attached::Magnet`).
//!
//! Assumptions (not measured unless noted; check against logs when a game shows them):
//! - Self-damage in the shop (Wrath Weaver) can't take a team below 1 health.
//! - "Improve your future Ballers": each Baller sold gives later Ballers +1 to their number
//!   (Fire: Attack, Snow: Health); golden Ballers get double.
//! - Patron Gatherer gives +{1}/+{2} = nums[1]/nums[0] (the template's fallback rule).
//! - Tad and Bottom Feeder draw from the pool (your tier or lower; Bottom Feeder tier 1).
//! - Peggy, Patient Scout and Tad skip a full hand: the card is lost, as in the client.
//! - Tavern Coins (Friendly Saloonkeeper) are plain gold for the teammate, not hand cards.
//!
//! - Activate abilities (Graveyard Skulker, Scaretaker) can be used once per turn each
//!   (measured: INTERACTABLE_OBJECT goes 1→0 after a use; the 2026-12-18 Toki game).
//! - A minion destroyed in the shop (Tomb Turning, Maw Caster, Skulker) resolves its
//!   Deathrattles and Reborn as in combat (a one-sided `Combat` with `in_shop` set).
//! - Maw Caster destroys your weakest other Undead (the client lets you choose).
//! - Mirror Monster's extra copies are generated (not taken from the pool).
//! - Demons: "your hero takes damage" covers shop and combat damage; Soul Rewinder and
//!   Ashen Corruptor only rewind shop damage, and rewound damage still counts for Pain
//!   Promoter and Tichondrius. Tichondrius improves by +1/+1 (golden +2/+2) a turn. Ashen
//!   Corruptor's "this turn" buff goes to the current Tavern only. Batty Terrorguard eats
//!   a random Tavern minion (back to the pool). Fodders come only with player Refreshes
//!   (measured, 2026-12-17 A. F. Kay game).
//! - Dragons: Reverber Drake casts Echoing Roar on the strongest other minion (the client
//!   lets you choose). Battlecry and Activate "Cast" spells count as casting a Tavern spell.
//!   Timecap'n Hooktail gives Attack only (its normal text). Efficient Engineer and Scaled
//!   Sovereign can Activate once per turn (Sovereign again after you play a Dragon).
//!   Future Fighter discounts add up and carry over until a Battlecry minion is bought.
//!   Tarecgosa / Persistent Poet keep what they gained even if they died.
//! - Murlocs: Ambitious Recruit's numbers are base × (1 + Tavern spells cast this turn)
//!   (measured: 6 → 12 → 18 → 24, 2026-12-17 17:16 game); it buffs the strongest hand
//!   minion (the client lets you choose). Squirky's Activate costs 2 (assumption). Young
//!   Murk-Eye repeats Battlecries only, not "when played" effects. Primitive Painter
//!   counts Tavern spells cast as cards played; Gorloc Gardener counts minions only.
//! - Pirates: Lovesick Balladist gives {1} × (1 + Gold spent this turn) Health (measured:
//!   2 → 28 in the 2026-12-18 10:36 game) to the strongest other Pirate. Hooktusk improves
//!   +1/+1 per Golden minion played (golden +2/+2; the log shows steps of 1). Crooked
//!   Banker's Activate is once per turn. Proud Privateers don't add up (the best counts).
//!   Lockboxes open into a Golden minion of your tier or lower.
//! - Quilboar (no logged Quilboar lobby yet: all from card text): a Blood Gem is +1/+1
//!   plus `SeatFx.gem_atk/hp` (in combat `TribeBonus.gem_atk/hp`); Gems from the hand are
//!   spells cast on a minion but not Tavern spells. Geomagus Roogug chains stop after 4
//!   hops. Dauntless Adventurer: {0} + 1 per different Bonus Keyword (golden +2). Earthsong
//!   Shaman repeats once per Bonus Keyword it has (Windfury counts). Loyal Mobster's Gems
//!   use its owner's Gem bonus. Mangled Bandit's Activate is once per turn.
//! - Aberrations: the lobby's god (measured: one for all players, 1/1 at the start) is
//!   picked at random from C'Thun, N'Zoth and Y'Shaarj; the seat keeps it in
//!   `SeatFx.god/deity`, and Deity buffs gained in combat stay (my judgement). Brain
//!   Rotter's Activate costs 2; the other discard Activates cost 0; all are once per turn.
//!   A Growing Ooze improves by its base numbers per Ooze discarded before. Voidpriest
//!   Cloner skips Timewarped ("Giant") cards. A discarded card goes back to the pool.
//!   The bot discards its least useful hand card.
//! - No tribe: Brann, Drakkari Enchanter and Balinda don't add up (the best one counts).
//!   Drakkari repeats each end of turn effect in place (Echoing Roar growth included).
//!   Balinda repeats spells cast on a friendly minion, Blood Gems included. Targeted or
//!   Choose One Battlecries pick by rule: Disguised Graverobber destroys an Undead with a
//!   Battlecry first, then the weakest; Orc-estra Conductor buffs the strongest other
//!   minion, improved by its base numbers per Orc-estra the team played before; Intrepid
//!   Botanist takes the smaller of the two spell bonuses. Reef Explorer offers minions
//!   with no type you control. Decoy Conjurer and Temple Keeper Activate once per turn.
//!   Eclectic Musician improves by its own base numbers. Mantid King picks a keyword it
//!   lacks; the golden one keeps it (its text has no "until next turn"). Well Wishes
//!   Passes the minion itself (it leaves your board) and goes at the end of the turn; the
//!   bot never casts it. A Triple Reward card Discovers from your Tier + 1 when cast.
//!
//! Not modelled: Choose One minions (Fearless Foodie picks by rule), other targeted Battlecries (Orc-estra
//! Conductor, Disguised Graverobber). Tavern spells are in
//! `spells.rs`.

use crate::cards::{kw, race, CardDb, CardId};
use crate::effects::BONUS_KEYWORDS;
use crate::minion::{Attached, Minion};
use crate::shop::{Seat, ShopCtx, BOARD_MAX, HAND_MAX, MAX_TIER};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sfx {
    None,
    /// Timewarped minions (`twfx`).
    Tw(crate::twfx::TwS),
    // ---- Aberrations ----
    /// Whenever you discard a card, your other minions +{0}/+{1}.
    Ghursha,
    /// Activate (2): discard a card to give your Deity +{0}/+{1}.
    BrainRotter,
    /// When sold: get 2 random Tavern spells (golden 4); after you cast one, the rest go.
    Willbreaker,
    /// Whenever you discard a card, this and your Deity +{0}/+{1}.
    KThir,
    /// Battlecry: your Deity +{0}/+{1}.
    Joyous,
    /// When sold: get 2 random Aberrations (golden 4); after you play one, the rest go.
    FacelessOperative,
    /// Activate (0): discard a card to get a random Tavern spell (golden 2).
    AbyssalEnvoy,
    /// Activate (0): discard a card to get a random Aberration (golden 2).
    MindbendingRecruiter,
    /// Whenever you summon an Aberration, give it +{0} Attack (improved by discards).
    TaintedTormentor,
    /// Activate (0): discard a card and its neighbours; 1 Gold each (golden 2).
    ShamblingShadowfiend,
    /// Activate (0): discard a card; your left-most Aberration (golden: 2) gets Reborn
    /// until next turn.
    FacelessNecromancer,
    /// Battlecry (and Deathrattle): get a Growing Ooze (golden 2).
    OminousOoze,
    /// After you discard a card, Pass a plain copy ({0} per turn).
    VoidpriestCloner,
    /// Battlecry (Deathrattle, Rally): your team's Deities +{0}/+{1}.
    CThraxWrecker,
    /// Whenever you discard a card, your Deity +{0}/+{1}; improve this.
    Aphlass,
    // ---- no tribe ----
    /// Battlecry: Discover a minion of a type you don't control (golden: 2).
    ReefExplorer,
    /// Sells for 5 Gold (golden 10) if you lost your last combat.
    TortollanBlueShell,
    /// Your end of turn effects trigger twice (golden: three times).
    DrakkariEnchanter,
    /// Battlecry: get {0} Fortify.
    IronGroundskeeper,
    /// Battlecry: destroy a friendly Undead to get a plain copy (golden 2).
    DisguisedGraverobber,
    /// Battlecry: Discover a Tavern spell (golden: 2).
    RodeoPerformer,
    /// Choose One: Tavern spells give an extra +{0} Attack, or +{0} Health, this game.
    IntrepidBotanist,
    /// Battlecry: get a Divine Shield Blood Gem (golden 2).
    HogWatcher,
    /// Spells that target friendly minions cast twice (golden: three times).
    Balinda,
    /// Activate ({0}): steal the highest-Attack Tavern minion (golden: 2).
    DecoyConjurer,
    /// Mission: buy {1} cards to Discover a Tier 4 minion (golden: 2).
    ObsessiveArtisan,
    /// Activate (0): another minion gets {1} random Bonus Keywords until next turn.
    TempleKeeper,
    /// End of turn: a friendly minion of each type +{0}/+{1}; improve this.
    EclecticMusician,
    /// After your team Passes, gain Venomous, Taunt or Divine Shield until next turn.
    MantidKing,
    /// Battlecry: a minion +{0}/+{1}, improved by each Orc-estra the team played.
    OrcestraConductor,
    /// Spellcraft: Well Wishes (Pass a non-Golden minion).
    WellWisher,
    /// Your Battlecries trigger twice (golden: three times).
    Brann,
    // ---- Quilboar ----
    /// Battlecry: get 2 Blood Gems (golden 4).
    RazorfenGeomancer,
    /// Battlecry (and Deathrattle): Blood Gems give an extra +{0}/+{1} this game.
    SanguineChampion,
    /// Battlecry: Blood Gems give an extra +1 Health this game (golden +2).
    MoonBaconJazzer,
    /// Activate ({1}): discard a card to get {0} Blood Gems.
    MangledBandit,
    /// Choose One: Blood Gems give an extra +{0}/+{1} this game; or get {2} Blood Gems.
    FearlessFoodie,
    /// End of turn: plays a Blood Gem (golden 2) on your other minions, once more per Bonus
    /// Keyword this has.
    EarthsongShaman,
    /// End of turn: get a Blood Gem that also gives a Quilboar Reborn (golden 2).
    RedtuskThornraiser,
    /// Whenever a friendly minion gains a Bonus Keyword, plays {0} Blood Gems on the others.
    Geopriestess,
    /// Activate ({1}): plays {0} Blood Gems on another minion (+1 per different Bonus
    /// Keyword in your warband).
    DauntlessAdventurer,
    /// Mission: once {1} spells are cast on this, Blood Gems give an extra +{2}/+{3}.
    ThornWitch,
    /// After you spend {2} Gold, a random Bonus Keyword until next turn (golden two).
    BrutalBristlethorn,
    /// End of turn: plays a Blood Gem (golden 2) on all your teammate's minions.
    LoyalMobster,
    // ---- Pirates ----
    /// Whenever you spend 5 Gold, your Pirates +{2}/+{3} (golden twice); `sd[0]` left.
    GunpowderCourier,
    /// Battlecry: a Pirate +{1} Health, improved by each Gold spent this turn (golden twice).
    LovesickBalladist,
    /// Always Golden, no Triple Reward.
    AureateLaureate,
    /// Battlecry (and Deathrattle): get a random Bounty (golden 2).
    ShipwreckedRascal,
    /// After you spend {2} Gold, get a random Bounty (golden two); `sd[0]` left.
    SkyAdmiralRogers,
    /// Your Bounties cast twice (golden: three times).
    ProudPrivateer,
    /// Whenever you cast a Tavern spell, your Pirates +{0}/+{1} (golden twice).
    WizenedCaptain,
    /// After you Discover a card, your other Pirates +{0}/+{1}; improved by Golden minions
    /// played this game.
    Hooktusk,
    /// Battlecry: get a Lockbox, or open yours {0} turns sooner.
    BilgewaterBreakout,
    /// Start of turn: two random Tavern cards cost ({0}) less.
    HostileHaggler,
    /// Whenever you buy a card that costs (2) or less, your Pirates +{0}/+{1} (golden twice).
    FreedomFighter,
    /// Activate ({0}): Tavern cards cost ({1}) less.
    CrookedBanker,
    /// When sold: Refresh with {0} extra Bounties that cost (1).
    RuthlessPursuer,
    /// Costs (2).
    CutRateCrewman,
    // ---- Murlocs ----
    /// End of turn: trigger the Battlecries of adjacent minions (golden twice).
    YoungMurkEye,
    /// In the hand: after you play a Murloc, gain +{0}/+{1}.
    BreamCounter,
    /// Battlecry: other minions +{0}/+{1}, once more per different Bonus Keyword.
    Hackerfin,
    /// End of turn: +{0}/+{1} and a random Bonus Keyword (golden two).
    ApprenticeOfSefin,
    /// Battlecry (and Deathrattle): get a Seafood Stew (golden 2).
    GormlingGourmet,
    /// When sold: Tavern spells give an extra +{0}/+{1} this game.
    ShoalfinMystic,
    /// After you play a card of Tier {2} or below, your Murlocs +{0}/+{1}.
    PrimitivePainter,
    /// Battlecry (and Deathrattle): get a Deepwater Clan (golden 2).
    DeepwaterChieftain,
    /// Whenever you cast a spell on a Murloc, Murlocs in hand and board +{0}/+{1}.
    ShamanicTidecaller,
    /// After you play {1} minions, get a random Tier {2} Tavern spell (golden two).
    GorlocGardener,
    /// End of turn: cast a copy of the left-most Tavern spell in your hand (golden twice).
    BloodfinScholar,
    /// Activate (2): a stat Tavern spell in your hand gives an extra +{0}/+{1}.
    Squirky,
    /// Battlecry: a minion in your hand +{0}/+{1} × (1 + Tavern spells cast this turn).
    AmbitiousRecruit,
    /// Battlecry: if you control another Murloc, Discover a Murloc (golden 2).
    PrimalfinLookout,
    // ---- Dragons ----
    /// End of turn: Dragons +{0}/+{1}; improve this.
    NetherDrake,
    /// Whenever you cast a Tavern spell, your minions +{0} Attack (golden twice).
    Hooktail,
    /// End of turn: get 2 random Tavern spells (golden 4).
    IgnitionSpecialist,
    /// Battlecry: cast Echoing Roar on a friendly minion (golden twice).
    ReverberDrake,
    /// Activate ({1}): trigger another friendly minion's end of turn effects (golden twice).
    EfficientEngineer,
    /// Battlecry (and Deathrattle): get a Shiny Ring (golden 2).
    FirescaleHoarder,
    /// Battlecry (and Deathrattle): get a random Chromadrake (golden 2).
    DraconicWarden,
    /// End of turn: the next Battlecry minion you buy costs ({0}) less (golden: next two).
    FutureFighter,
    /// Activate ({0}): cast Dragonstorm (golden twice); after you play a Dragon, refresh.
    ScaledSovereign,
    /// End of turn: get a random Chromadrake (golden 2).
    TwilightTraverser,
    /// Battlecry: your team's maximum Gold +1 (golden 2).
    SelflessSightseer,
    /// After you trigger a Battlecry, your Dragons +{0}/+{1}.
    Kalecgos,
    /// Chromadrake Battlecries: Blue: get a random {0}-Cost Tavern spell (golden 2);
    /// Black / Red: Tavern spells give an extra +{0} Health / Attack this game;
    /// Green / Bronze: other Dragons +{0}/+{1}.
    BlueChromadrake,
    BlackChromadrake,
    RedChromadrake,
    GreenChromadrake,
    // ---- Demons ----
    /// Battlecry: the next Tavern spell you buy costs (1) less (golden 2).
    OminousSeer,
    /// Battlecry: add a Fodder (golden: two) to your next {0} Refreshes.
    LabAssistant,
    /// After your hero takes damage, rewind it and give this +{2} Health.
    SoulRewinder,
    /// {0} Refreshes each turn cost Health instead of Gold (`sd[0]` left this turn).
    Malchezaar,
    /// After your hero takes damage, rewind it and give Tavern minions +{0}/+{1} this turn.
    AshenCorruptor,
    /// Battlecry: Discover a Demon (golden: 2); damage to your hero equal to its tier.
    Percussionist,
    /// +{0}/+{1} for each damage your hero has taken this game (wherever this is).
    PainPromoter,
    /// Whenever you cast a spell on this, Tavern minions +{0}/+{1} this game.
    DevilishDistractor,
    /// Whenever you cast a Tavern spell: 1 damage to your hero, Demons +{0}/+{1} (golden twice).
    DreamInquisitor,
    /// Battlecry: minions in your team's Taverns +{0}/+{1} this game.
    ManariMessenger,
    /// Battlecry: Tavern minions of Tier 3 and below +{0}/+{1} this game.
    VoidPupTrainer,
    /// After you cast a Tavern spell, another friendly Demon eats a Tavern minion (golden: double).
    BattyTerrorguard,
    /// After your teammate sells a minion, gain its stats ({0} per turn; `sd[3]` used).
    DarkDazzler,
    /// End of turn: Tavern spells give an extra +{0}/+{1} this game.
    FelfireConjurer,
    /// After your hero takes damage, Demons +{0}/+{1}; end of turn: improve this.
    Tichondrius,
    /// After you sell a minion, add a Fodder (golden: two) to your next Refresh.
    TwistedWrathguard,
    // ---- Battlecry ----
    /// Gain a random Bonus Keyword (golden: 2).
    BubbleGunner,
    /// Elementals in the Tavern have +{0}/+{1} this game (golden: twice).
    DuneDweller,
    /// Summon a 1/1 Cat (golden: a 2/2 Cat).
    Alleycat,
    /// Your Undead have +1 Attack this game (golden +2).
    Deathswarmer,
    /// Give your other Dragons +1/+1 (golden +2/+2).
    ElectricSynthesizer,
    /// Your teammate gets a Tavern Coin (golden: 2).
    Saloonkeeper,
    // ---- after you play ----
    /// After you play a Demon, deal 1 damage to your hero and gain +{0}/+{1} (golden twice).
    WrathWeaver,
    /// Whenever you play or Magnetize a Mech, give it +{0}/+{1}.
    Interpreter,
    /// +4/+2 for each other Ancestral Automaton summoned this game (golden +8/+4).
    Automaton,
    /// Mission: fill your warband to give your minions +{1}/+{2} permanently.
    PatronGatherer,
    // ---- end of turn ----
    /// Gain +1 Health (golden +2). Magnetic.
    Lullabot,
    /// Gain +{0}/+{1}.
    ProtoWhelp,
    /// Adjacent minions +{0} Attack; repeat for each friendly Golden minion.
    Sylvar,
    /// Your teammate's minions +1 Attack (golden +2).
    Dracthyr,
    /// You and your teammate each get a random Tier 1 card (golden: two).
    BottomFeeder,
    /// Mission: end your turn with this at {0} Attack or more: maximum Gold +{1}.
    Cannoneer,
    /// Mission: once this reaches {0} Attack, gain Divine Shield permanently.
    ScarletSurvivor,
    // ---- start of turn ----
    /// Gain 1 Gold (golden 2). Magnetic.
    AccordOTron,
    /// You and your teammate each gain 1 Gold (golden 2).
    PlunderPal,
    // ---- when you sell this ----
    /// Get a 1/1 Tentacle (golden: two).
    Zoatroid,
    /// Get a random Murloc (golden: two).
    Tad,
    /// Get a 3/3 Elemental (golden: two).
    Sellemental,
    /// Discover a Tier N minion; N starts at 1 and improves each turn (golden: two).
    PatientScout,
    /// Your minions +{0} Attack; improve future Ballers.
    FireBaller,
    /// Your minions +{1} Health; improve future Ballers.
    SnowBaller,
    /// Your teammate gains N Gold; N improves each turn.
    Stormer,
    /// After the first time this is sold, Pass it.
    JumpingJack,
    // ---- other triggers ----
    /// Whenever a card is added to your hand, another friendly Pirate +{0}/+{1} (golden twice).
    Peggy,
    /// One Pass each turn is free (golden: two).
    Cho,
    /// After this is Passed, gain +4/+4 (golden +8/+8).
    Prancer,
    /// The first time your team Passes each turn, gain +1/+2 (golden +2/+4).
    Passenger,
    // ---- Undead ----
    /// Battlecry: get an Unholy Ritual (golden: 2).
    Gargoyle,
    /// Battlecry: destroy a friendly Undead to Discover an Undead (golden: 2 Discovers).
    MawCaster,
    /// When you buy or Discover this, get an extra copy (golden: 2) and Pass it.
    MirrorMonster,
    /// Whenever you cast a spell on this, summon a 1/1 Skeleton (golden: 2); {0} per turn.
    Ossifier,
    /// After you cast a Tavern spell, your Undead have +{0} Attack this game.
    ForsakenWeaver,
    /// Whenever you cast a spell on this, it casts Misplaced Tea Set (golden: twice).
    Gatekeeper,
    /// Activate ({0}): destroy another friendly Undead to gain {1} Gold.
    Skulker,
    /// Activate ({0}): cast Unholy Ritual on another Undead (golden: twice).
    Scaretaker,
    /// Mission: once {0} friendly minions die, your Undead +{1} Attack this game.
    CryptCrawler,
    // ---- Beasts ----
    /// Battlecry: get {0} Tavern Dish Bananas.
    YoungMukla,
    /// Battlecry: get a Goldrinn's Blessing (golden: 2).
    GreatWolfCub,
    /// Choose One Battlecry on a Beast: +{0}/+{1} and Reborn; or +{2} Attack and Windfury.
    SprightlyScarab,
    /// Activate ({0}): Discover a Deathrattle minion and copy its Deathrattle until next
    /// turn (golden: 2).
    CunningChameleon,
    /// Whenever you cast a spell on this, your Beasts +{0}/+{1} this game.
    ElderMoonbeast,
    /// U'cha: its Monkey grows with each Tavern spell cast this game.
    Ucha,
    // ---- Mechs ----
    /// Battlecry (and Deathrattle, in combat): get a Repair Job (golden: 2).
    RescueBot,
    /// After you Magnetize a minion, give your minions +{0}/+{1}.
    JunkJouster,
    /// After you Magnetize, improve this (+{0}/+{1} per Divine Shield lost, in combat).
    HammerHero,
    /// Magnetic. Your Tavern spells give an extra +{1}/+{2}.
    EnchantedSentinel,
    /// After you cast a spell on this, cast Sanctify (golden: twice).
    SurgingSanctifier,
    /// At the end of your turn, give a minion in your teammate's warband Divine Shield.
    SupportSystem,
    /// Magnetic. Has +{1}/+{2} for each time your team has Passed this game.
    TransportReactor,
    /// Battlecry: choose a friendly Mech; Discover a Mech to Magnetize to it (golden: 2).
    ClunkerJunker,
    // ---- Elementals ----
    /// At the end of your turn, get a random Elemental Invocation (golden: 2).
    TsunamiSurfer,
    /// When you sell this, give your minions +{0}/+{1}. Improve your future Ballers.
    AirBaller,
    /// Battlecry (and Deathrattle): get a random Elemental Invocation (golden: 2).
    EffusiveDancer,
    /// Battlecry: after the Tavern is Refreshed this game, a random minion in it +{0}/+{1}.
    EnDjinnBlazer,
    /// At the end of your turn, consume the highest-Health Tavern minion (golden: double).
    FlamingEnforcer,
    /// Battlecry (and Deathrattle): get an Arcane Absorption (golden: 2).
    LeylineSurfacer,
    /// Battlecry: get a random Elemental (golden: 2).
    TavernTempest,
    /// After you spend {2} Gold, cast Easterly Winds (golden: two).
    AirRevenant,
    /// Whenever you cast a Tavern spell, Elementals in the Tavern +{0}/+{1} this game.
    LivingAzerite,
    /// When you sell this, get a Command the Elements (golden: 2).
    ThunderKnight,
    /// End of turn: your Elementals +{0}/+{1}, repeated per different Bonus Keyword.
    WaveWatcher,
    /// Whenever a friendly minion gains a Bonus Keyword, your minions +{0}/+{1}.
    DesertDuelist,
    /// Mission: Bonus Keywords gained {1} times → an Elemental of Surprise.
    CraftyCookfire,
    /// Whenever a friendly minion gains a Bonus Keyword, gain +{0}/+{1}.
    DriftawayDjinni,
    /// After you play {1} Elementals, gain the stats of the highest-Health Tavern minion.
    UnboundTempest,
    /// Deathrattle numbers grow with each Elemental played this game (×(1 + played)).
    LandUpheaver,
}

/// Shop effect of a (non-golden) card id; golden versions inherit their base's
/// (`CardDb` copies it over).
pub fn classify(id: &str) -> Sfx {
    if let Some(x) = crate::twfx::classify_sfx(id) {
        return x;
    }
    match id {
        "BG31_149" => Sfx::BubbleGunner,
        "BG31_815" => Sfx::DuneDweller,
        "BG_CFM_315" => Sfx::Alleycat,
        "BG25_011" => Sfx::Deathswarmer,
        "BG26_963" => Sfx::ElectricSynthesizer,
        "BGDUO_104" => Sfx::Saloonkeeper,
        "BGS_004" => Sfx::WrathWeaver,
        "BG31_177" => Sfx::Interpreter,
        "BG_TTN_401" => Sfx::Automaton,
        "BG37_400" => Sfx::PatronGatherer,
        "BG26_146" => Sfx::Lullabot,
        "BG28_590" => Sfx::ProtoWhelp,
        "BG32_235" => Sfx::Sylvar,
        "BGDUO_107" => Sfx::Dracthyr,
        "BGDUO33_140" => Sfx::BottomFeeder,
        "BG37_314" => Sfx::Cannoneer,
        "BG35_814" => Sfx::ScarletSurvivor,
        "BG26_147" => Sfx::AccordOTron,
        "BGDUO_118" => Sfx::PlunderPal,
        "BG36_098" => Sfx::Zoatroid,
        "BG22_202" => Sfx::Tad,
        "BGS_115" => Sfx::Sellemental,
        "BG24_715" => Sfx::PatientScout,
        "BG31_816" => Sfx::FireBaller,
        "BG31_818" => Sfx::SnowBaller,
        "BGDUO31_201" => Sfx::Stormer,
        "BGDUO_115" => Sfx::JumpingJack,
        "BG25_032" => Sfx::Peggy,
        "BGDUO_100" => Sfx::Cho,
        "BGDUO_117" => Sfx::Prancer,
        "BGDUO_114" => Sfx::Passenger,
        "BG37_041" => Sfx::Gargoyle,
        "BG32_340" => Sfx::MawCaster,
        "BGDUO_108" => Sfx::MirrorMonster,
        "BG37_110" => Sfx::Ossifier,
        "BG34_692" => Sfx::ForsakenWeaver,
        "BG36_640" => Sfx::Gatekeeper,
        "BG37_870" => Sfx::Skulker,
        "BG37_871" => Sfx::Scaretaker,
        "BG37_042" => Sfx::CryptCrawler,
        "BG37_325" => Sfx::YoungMukla,
        "BG37_322" => Sfx::GreatWolfCub,
        "BG27_084" => Sfx::SprightlyScarab,
        "BG37_321" => Sfx::CunningChameleon,
        "BG37_328" => Sfx::ElderMoonbeast,
        "BG37_330" => Sfx::Ucha,
        "BG36_854" => Sfx::RescueBot,
        "BG34_175" => Sfx::JunkJouster,
        "BG37_019" => Sfx::HammerHero,
        "BG35_341" => Sfx::EnchantedSentinel,
        "BG37_173" => Sfx::SurgingSanctifier,
        "BGDUO_109" => Sfx::SupportSystem,
        "BGDUO31_211" => Sfx::TransportReactor,
        "BG29_503" => Sfx::ClunkerJunker,
        "BG37_015" => Sfx::TsunamiSurfer,
        "BG36_181" => Sfx::AirBaller,
        "BG37_016" => Sfx::EffusiveDancer,
        "BG34_865" => Sfx::EnDjinnBlazer,
        "BG34_500" => Sfx::FlamingEnforcer,
        "BG35_881" => Sfx::LeylineSurfacer,
        "BGS_123" => Sfx::TavernTempest,
        "BG34_858" => Sfx::AirRevenant,
        "BG28_707" => Sfx::LivingAzerite,
        "BG37_013" => Sfx::ThunderKnight,
        "BG37_883" => Sfx::WaveWatcher,
        "BG37_888" => Sfx::DesertDuelist,
        "BG37_886" => Sfx::CraftyCookfire,
        "BG37_887" => Sfx::DriftawayDjinni,
        "BG36_352" => Sfx::UnboundTempest,
        "BG37_014" => Sfx::LandUpheaver,
        "BG31_330" => Sfx::OminousSeer,
        "BG24_003" => Sfx::NetherDrake,
        "BG22_403" => Sfx::YoungMurkEye,
        "BG36_097" => Sfx::Ghursha,
        "BG36_099" => Sfx::BrainRotter,
        "BG36_100" => Sfx::Willbreaker,
        "BG36_106" => Sfx::KThir,
        "BG36_110" => Sfx::Joyous,
        "BG36_308" => Sfx::FacelessOperative,
        "BG36_311" => Sfx::AbyssalEnvoy,
        "BG36_312" => Sfx::MindbendingRecruiter,
        "BG37_049" => Sfx::TaintedTormentor,
        "BG37_052" => Sfx::ShamblingShadowfiend,
        "BG37_512" => Sfx::FacelessNecromancer,
        "BG37_514" => Sfx::OminousOoze,
        "BGDUO_700" => Sfx::VoidpriestCloner,
        "BGDUO_701" => Sfx::CThraxWrecker,
        "BGFYM_005" => Sfx::Aphlass,
        "BG23_016" => Sfx::ReefExplorer,
        "BG24_018" => Sfx::TortollanBlueShell,
        "BG26_ICC_901" => Sfx::DrakkariEnchanter,
        "BG27_000" => Sfx::IronGroundskeeper,
        "BG28_303" => Sfx::DisguisedGraverobber,
        "BG28_550" => Sfx::RodeoPerformer,
        "BG32_237" => Sfx::IntrepidBotanist,
        "BG33_888" => Sfx::HogWatcher,
        "BG35_883" => Sfx::Balinda,
        "BG36_354" => Sfx::DecoyConjurer,
        "BG37_001" => Sfx::ObsessiveArtisan,
        "BG37_312" => Sfx::TempleKeeper,
        "BG37_318" => Sfx::EclecticMusician,
        "BGDUO31_212" => Sfx::MantidKing,
        "BGDUO_119" => Sfx::OrcestraConductor,
        "BGDUO_120" => Sfx::WellWisher,
        "BG_LOE_077" => Sfx::Brann,
        "BG20_100" => Sfx::RazorfenGeomancer,
        "BG23_017" => Sfx::SanguineChampion,
        "BG26_159" => Sfx::MoonBaconJazzer,
        "BG28_582" => Sfx::MangledBandit,
        "BG30_123" => Sfx::FearlessFoodie,
        "BG35_431" => Sfx::EarthsongShaman,
        "BG35_433" => Sfx::RedtuskThornraiser,
        "BG37_034" => Sfx::Geopriestess,
        "BG37_035" => Sfx::DauntlessAdventurer,
        "BG37_037" => Sfx::ThornWitch,
        "BG37_038" => Sfx::BrutalBristlethorn,
        "BGDUO31_202" => Sfx::LoyalMobster,
        "BG26_810" => Sfx::GunpowderCourier,
        "BG26_814" => Sfx::LovesickBalladist,
        "BG32_236" | "BG32_236_G" => Sfx::AureateLaureate,
        "BG33_821" => Sfx::ShipwreckedRascal,
        "BG33_823" => Sfx::SkyAdmiralRogers,
        "BG33_825" => Sfx::ProudPrivateer,
        "BG33_826" => Sfx::WizenedCaptain,
        "BG36_344" => Sfx::Hooktusk,
        "BG36_520" => Sfx::BilgewaterBreakout,
        "BG37_031" => Sfx::HostileHaggler,
        "BG37_033" => Sfx::FreedomFighter,
        "BG37_231" => Sfx::CrookedBanker,
        "BG37_232" => Sfx::RuthlessPursuer,
        "BG37_238" => Sfx::CutRateCrewman,
        "BG26_137" => Sfx::BreamCounter,
        "BG31_148" => Sfx::Hackerfin,
        "BG32_332" => Sfx::ApprenticeOfSefin,
        "BG32_336" => Sfx::GormlingGourmet,
        "BG32_860" => Sfx::ShoalfinMystic,
        "BG33_893" => Sfx::PrimitivePainter,
        "BG35_143" => Sfx::DeepwaterChieftain,
        "BG36_704" => Sfx::ShamanicTidecaller,
        "BG37_022" => Sfx::GorlocGardener,
        "BG37_023" => Sfx::BloodfinScholar,
        "BG37_862" => Sfx::Squirky,
        "BG37_864" => Sfx::AmbitiousRecruit,
        "BGS_020" => Sfx::PrimalfinLookout,
        "BG27_005" => Sfx::Hooktail,
        "BG28_595" => Sfx::IgnitionSpecialist,
        "BG31_300" => Sfx::ReverberDrake,
        "BG31_301" => Sfx::EfficientEngineer,
        "BG32_820" => Sfx::FirescaleHoarder,
        "BG34_633" => Sfx::DraconicWarden,
        "BG37_009" => Sfx::FutureFighter,
        "BG37_011" => Sfx::ScaledSovereign,
        "BG37_012" => Sfx::TwilightTraverser,
        "BGDUO31_205" => Sfx::SelflessSightseer,
        "BGS_041" => Sfx::Kalecgos,
        "BG34_634t" => Sfx::BlueChromadrake,
        "BG34_635t" => Sfx::BlackChromadrake,
        "BG34_638t" => Sfx::RedChromadrake,
        "BG34_636t" | "BG34_637t" => Sfx::GreenChromadrake,
        "BG35_150" => Sfx::LabAssistant,
        "BG26_174" => Sfx::SoulRewinder,
        "BG26_524" => Sfx::Malchezaar,
        "BG32_873" => Sfx::AshenCorruptor,
        "BG26_525" => Sfx::Percussionist,
        "BG37_007" => Sfx::PainPromoter,
        "BG36_762" => Sfx::DevilishDistractor,
        "BG32_892" => Sfx::DreamInquisitor,
        "BGDUO_121" => Sfx::ManariMessenger,
        "BG35_152" => Sfx::VoidPupTrainer,
        "BG31_871" => Sfx::BattyTerrorguard,
        "BGDUO33_150" => Sfx::DarkDazzler,
        "BG32_821" => Sfx::FelfireConjurer,
        "BG26_523" => Sfx::Tichondrius,
        "BG35_155" => Sfx::TwistedWrathguard,
        _ => Sfx::None,
    }
}

/// Something one seat's effect does to its teammate; `Game` delivers it.
#[derive(Clone, Debug)]
pub enum ToPartner {
    /// A card for the teammate's hand.
    Card(Minion),
    /// A Pass (counts for Passenger / Puddle Prancer).
    Pass(Minion),
    Gold(i32),
    /// +N Attack to the teammate's board minions.
    Atk(i32),
    /// Divine Shield to N random teammate minions without it (Support System).
    Shield(i32),
    /// Free Refreshes for the teammate (Feisty Freshwater).
    Refreshes(i32),
    /// The teammate's Tavern minions +A/+H this game (Man'ari Messenger).
    TavernBuff(i32, i32),
    /// This seat sold a minion with these stats (Dark Dazzler).
    Sold(i32, i32),
    /// The teammate's maximum Gold +N (Selfless Sightseer).
    MaxGold(i32),
    /// N Blood Gems of A/H on each of the teammate's minions (Loyal Mobster).
    Gems(i32, i32, i32),
    /// The teammate's Deity +A/+H (C'Thrax Wrecker).
    Deity(i32, i32),
    /// The teammate played an Orc-estra Conductor.
    Orcestra,
}

/// "This game" bonuses and per-turn state of one seat.
#[derive(Clone, Copy, Debug, Default)]
pub struct SeatFx {
    /// Nerubian Deathswarmer: Undead +N Attack wherever they are (applied in combat).
    pub undead_atk: i32,
    /// Dune Dweller: Elementals bought from the Tavern get +A/+H.
    pub elem_atk: i32,
    pub elem_hp: i32,
    /// Ballers sold so far (improves future Ballers).
    pub ballers: i32,
    /// Ancestral Automatons summoned so far.
    pub automatons: i32,
    /// Permanent maximum Gold increase (Ambitious Cannoneer).
    pub extra_gold: i32,
    /// Free Passes left this turn (Wanderer Cho).
    pub free_passes: i32,
    /// Has the team passed this turn (Passenger)?
    pub team_passed: bool,
    /// Damage to this seat's hero during the shop (Wrath Weaver), applied by `Game`.
    pub hero_dmg: i32,
    /// Further Discovers waiting after the current one (tiers).
    pub more_discovers: [u8; 2],
    /// Further Undead Discovers waiting (golden Maw Caster).
    pub more_undead: u8,
    /// Goldrinn's Blessing / Goldrinn: Beasts +A/+H this game (applied in combat).
    pub beast_atk: i32,
    pub beast_hp: i32,
    /// San'layn Scribes of the team that died this game.
    pub scribes: i32,
    /// Free Refreshes left (Leaf Through the Pages).
    pub free_refreshes: i32,
    /// "This game" buffs of Tavern minions (Staff of Enrichment) and per tribe bit (Eonar's
    /// Favor).
    pub tavern_atk: i32,
    pub tavern_hp: i32,
    pub tribe_tavern: [(i32, i32); 11],
    /// Last combat: 1 win, 0 tie, -1 loss.
    pub last_result: i8,
    /// Armor Stash: set the team's Armor at the end of the turn.
    pub set_armor: Option<i32>,
    /// Timewarped Armor Stash: Armor to gain at the end of the turn.
    pub gain_armor: i32,
    /// Minions from Tomb Turning that die if played this turn (eids).
    pub tomb: [u32; 4],
    /// The open Discover: 0 normal, 1 Tomb Turning, 2 Bargain Bundle, 3 Cunning Chameleon.
    pub disc_mode: u8,
    /// Ribbiting Magician: Tavern spells give an extra +A/+H this game.
    pub spell_atk: i32,
    pub spell_hp: i32,
    /// Tavern spells cast this game (U'cha).
    pub spells_cast: i32,
    /// Cunning Chameleon waiting for its Discover (eid) and further Discovers.
    pub chameleon: u32,
    pub more_chameleon: u8,
    /// Clunker Junker's target (eid) and further Discovers.
    pub junker: u32,
    pub more_junker: u8,
    /// Passes by the team this game (Transport Reactor).
    pub team_passes: i32,
    /// Elementals played this game (Land Upheaver).
    pub elementals_played: i32,
    /// Damage this seat's hero took this game, shop and combat (Pain Promoter).
    pub damage_taken: i32,
    /// The next Tavern spell bought costs this much less (Ominous Seer).
    pub spell_discount: i32,
    /// Fodders added to the next Refreshes (index 0 = the next one).
    pub fodder: [u8; 4],
    /// Void Pup Trainer: Tavern minions of Tier 3 and below +A/+H this game.
    pub low_tavern: (i32, i32),
    /// Further Demon Discovers waiting (golden Imposing Percussionist).
    pub more_demon: u8,
    /// Future Fighter: discounts of the next two Battlecry minions bought.
    pub bc_disc: [i32; 2],
    /// Big Brann Play: Battlecries trigger this many extra times this turn.
    pub extra_bc: i32,
    /// Tavern spells cast this turn (Ambitious Recruit).
    pub spells_turn: i32,
    /// Further Murloc Discovers waiting (golden Primalfin Lookout).
    pub more_murloc: u8,
    /// Squirky's extra for the spell being cast (read once by `cast`).
    pub cast_extra: (i32, i32),
    /// Gold spent this turn (Lovesick Balladist).
    pub gold_turn: i32,
    /// Golden minions played this game (Hooktusk).
    pub goldens_played: i32,
    /// Blood Gems give an extra +A/+H this game (base 1/1).
    pub gem_atk: i32,
    pub gem_hp: i32,
    /// The lobby's Deity (card id; 0 = none) and this seat's Deity stats.
    pub god: CardId,
    pub deity: (i32, i32),
    /// Cards discarded this game (Tainted Tormentor) and Growing Oozes discarded.
    pub discards: i32,
    pub oozes: i32,
    /// Next id for linked card groups (Wandering Willbreaker, Faceless Operative).
    pub link_id: u32,
    /// Discovers still to come: Reef Explorer's, Tavern spells (Rodeo Performer).
    pub more_reef: u8,
    pub more_spells: u8,
    /// Orc-estra Conductors the team has played this game.
    pub orcestras: i32,
    /// The last Tavern spell cast (Farseer Nobundo).
    pub last_spell: CardId,

    /// Galakrond: Tavern slot (+1) the Discover replaces.
    pub galakrond: u8,
}

/// The tribe with the most minions on the board ("All" minions don't decide; 0 if none).
pub fn most_common_tribe(db: &CardDb, s: &Seat) -> u16 {
    let mut best = (0, 0u16);
    for b in 0..11 {
        let r = 1u16 << b;
        let n = s.board.iter().filter(|m| { let x = db.def(m.card).races; x != race::ALL && x & r != 0 }).count();
        if n > best.0 {
            best = (n, r);
        }
    }
    best.1
}

#[inline]
fn gold_k(m: &Minion) -> i32 {
    if m.golden { 2 } else { 1 }
}

/// Shop effects a board minion carries: its own plus its magnets' (card, golden).
fn carried<'a>(db: &'a CardDb, m: &'a Minion) -> impl Iterator<Item = (Sfx, CardId)> + 'a {
    std::iter::once((db.def(m.card).sfx, m.card))
        .chain(m.attached.iter().filter_map(|a| match a {
            Attached::Magnet { card, .. } => Some((db.def(*card).sfx, *card)),
            _ => None,
        }))
        .filter(|(f, _)| *f != Sfx::None)
}

/// Board positions with effect `f` (own or magnetized), with the card that carries it.
pub(crate) fn holders(db: &CardDb, board: &[Minion], f: Sfx) -> Vec<(usize, CardId)> {
    let mut v = Vec::new();
    for (i, m) in board.iter().enumerate() {
        for (g, c) in carried(db, m) {
            if g == f {
                v.push((i, c));
            }
        }
    }
    v
}

/// Cards on the board with effect `f`, counting golden ones twice.
pub fn count_fx(db: &CardDb, board: &[Minion], f: Sfx) -> i32 {
    holders(db, board, f).iter().map(|&(_, c)| if db.def(c).is_golden() { 2 } else { 1 }).sum()
}

impl ShopCtx<'_> {
    /// A new minion as it arrives from the Tavern (Dune Dweller, Ballers, Automatons).
    pub fn bought(&mut self, s: &Seat, card: CardId) -> Minion {
        // Aureate Laureate is always Golden (and has no Triple Reward)
        let card = match self.db.def(card) {
            d if d.sfx == Sfx::AureateLaureate => d.golden.unwrap_or(card),
            _ => card,
        };
        let mut m = self.fresh(card);
        let d = self.db.def(card);
        if d.races & race::ELEMENTAL != 0 {
            m.buff(s.fx.elem_atk, s.fx.elem_hp);
        }
        self.adjust_dynamic(s, &mut m);
        m
    }

    /// Stats that depend on game counters "wherever this is".
    fn adjust_dynamic(&self, s: &Seat, m: &mut Minion) {
        self.tw_dynamic(s, m);
        let k = gold_k(m);
        match self.db.def(m.card).sfx {
            Sfx::FireBaller => m.sd[0] += s.fx.ballers * k,
            Sfx::SnowBaller => m.sd[1] += s.fx.ballers * k,
            Sfx::Automaton => m.buff(4 * k * s.fx.automatons, 2 * k * s.fx.automatons),
            Sfx::Ucha => {
                m.sd[0] += 2 * k * s.fx.spells_cast;
                m.sd[1] += 2 * k * s.fx.spells_cast;
            }
            Sfx::AirBaller => {
                m.sd[0] += s.fx.ballers * k;
                m.sd[1] += s.fx.ballers * k;
            }
            // measured: 3/2 × (1 + Elementals played), e.g. 12/8 and 105/70 in logs
            Sfx::LandUpheaver => {
                let d = self.db.def(m.card);
                m.sd[0] = d.num(0) * (1 + s.fx.elementals_played);
                m.sd[1] = d.num(1) * (1 + s.fx.elementals_played);
            }
            Sfx::TaintedTormentor => m.sd[0] += s.fx.discards * k,
            Sfx::Hooktusk => {
                m.sd[0] += s.fx.goldens_played * k;
                m.sd[1] += s.fx.goldens_played * k;
            }
            Sfx::PainPromoter => {
                let d = self.db.def(m.card);
                m.buff(d.num(0) * s.fx.damage_taken, d.num(1) * s.fx.damage_taken);
            }
            _ => {}
        }
    }

    /// Put a card into the hand ("a card is added to your hand"); lost if the hand is full.
    pub fn give(&mut self, s: &mut Seat, m: Minion) {
        if s.hand.len() >= HAND_MAX {
            self.pool.put_back(self.db, m.card);
            return;
        }
        s.hand.push(m);
        self.card_added(s);
        self.check_triples(s);
    }

    /// Draw one random minion from the pool matching `pred` (tier ≤ `max_tier`).
    pub(crate) fn random_card(&mut self, max_tier: u8, pred: impl Fn(&crate::cards::CardDef) -> bool) -> Option<CardId> {
        let db = self.db;
        let cands: Vec<CardId> = self.pool.by_tier[..max_tier.clamp(1, 7) as usize].iter().flatten()
            .copied().filter(|&c| self.pool.counts[c as usize] > 0 && pred(db.def(c))).collect();
        let total: u32 = cands.iter().map(|&c| self.pool.counts[c as usize]).sum();
        if total == 0 {
            return None;
        }
        let mut k = self.rng.below(total as usize) as u32;
        for c in cands {
            let n = self.pool.counts[c as usize];
            if k < n {
                self.pool.counts[c as usize] -= 1;
                return Some(c);
            }
            k -= n;
        }
        None
    }

    pub(crate) fn token(&mut self, id: &str) -> Minion {
        let c = self.db.id(id);
        self.fresh(c)
    }

    /// Whenever a card is added to your hand (Peggy Sturdybone).
    pub(crate) fn card_added(&mut self, s: &mut Seat) {
        self.tw_card_added(s);
        self.qs_card_added(s);
        for (i, c) in holders(self.db, &s.board, Sfx::Peggy) {
            let m = &s.board[i];
            let (a, h, k) = (m.sd[0], m.sd[1], if self.db.def(c).is_golden() { 2 } else { 1 });
            for _ in 0..k {
                let pirates: Vec<usize> = (0..s.board.len())
                    .filter(|&j| j != i && self.db.def(s.board[j].card).races & race::PIRATE != 0).collect();
                if let Some(&j) = self.rng.pick(&pirates) {
                    s.board[j].buff(a, h);
                }
            }
        }
    }

    /// The Battlecry (and "when played" effect) of board minion `pos`; then "after you
    /// trigger a Battlecry" (Kalecgos). Young Murk-Eye and Big Brann Play call it again.
    pub fn battlecry(&mut self, s: &mut Seat, pos: usize) {
        let db = self.db;
        let card = s.board[pos].card;
        let me = s.board[pos].eid;
        let d = db.def(card);
        let k = gold_k(&s.board[pos]);
        let _ = (card, me);
        s.tw.battlecries += 1;
        self.tw_battlecry(s, pos);
        self.tk_battlecry(s);
        match d.sfx {
            Sfx::BubbleGunner => {
                for _ in 0..k {
                    let have = s.board[pos].kw;
                    let missing: Vec<u32> = BONUS_KEYWORDS.iter().copied().filter(|&x| have & x == 0).collect();
                    if let Some(&x) = self.rng.pick(&missing) {
                        s.board[pos].kw |= x;
                        self.kw_gained(s, 1);
                    }
                }
            }
            Sfx::DuneDweller => {
                let m = &s.board[pos];
                s.fx.elem_atk += m.sd[0] * k;
                s.fx.elem_hp += m.sd[1] * k;
            }
            Sfx::Alleycat => {
                if s.board.len() < BOARD_MAX {
                    let cat = self.token(if k == 2 { "TB_BaconUps_093t" } else { "BG_CFM_315t" });
                    s.board.insert(pos + 1, cat);
                }
            }
            Sfx::Deathswarmer => s.fx.undead_atk += k,
            Sfx::OminousSeer => s.fx.spell_discount += k,
            Sfx::Joyous => {
                s.fx.deity.0 += s.board[pos].sd[0];
                s.fx.deity.1 += s.board[pos].sd[1];
            }
            Sfx::CThraxWrecker => {
                let (a, h) = (s.board[pos].sd[0], s.board[pos].sd[1]);
                s.fx.deity.0 += a;
                s.fx.deity.1 += h;
                self.out.push(ToPartner::Deity(a, h));
            }
            Sfx::OminousOoze => {
                for _ in 0..k {
                    self.give_ooze(s);
                }
            }
            Sfx::ReefExplorer => {
                s.fx.more_reef += k as u8;
                self.next_discover(s);
            }
            Sfx::RodeoPerformer => {
                s.fx.more_spells += k as u8;
                self.next_discover(s);
            }
            Sfx::IronGroundskeeper => {
                for _ in 0..s.board[pos].sd[0].max(0) {
                    self.get_fresh(s, "BG28_503");
                }
            }
            Sfx::HogWatcher => {
                for _ in 0..k {
                    self.get_fresh(s, "BG20_GEM_DivineShield");
                }
            }
            Sfx::IntrepidBotanist => {
                // Choose One by rule: the smaller of the two bonuses
                let n = s.board[pos].sd[0];
                if s.fx.spell_atk <= s.fx.spell_hp {
                    s.fx.spell_atk += n;
                } else {
                    s.fx.spell_hp += n;
                }
            }
            Sfx::DisguisedGraverobber => {
                // by rule: an Undead with a Battlecry first, then the weakest
                let pick = (0..s.board.len()).filter(|&j| s.board[j].eid != me && db.def(s.board[j].card).races & race::UNDEAD != 0)
                    .min_by_key(|&j| {
                        let x = &s.board[j];
                        ((db.def(x.card).kw & kw::BATTLECRY == 0) as i32, x.atk + x.hp)
                    });
                if let Some(j) = pick {
                    let c = s.board[j].card;
                    self.shop_kill(s, j);
                    for _ in 0..k {
                        let x = self.fresh(c);
                        self.give(s, x);
                    }
                }
            }
            Sfx::OrcestraConductor => {
                // by rule: the strongest other minion (itself if alone)
                let (a, h) = (s.board[pos].sd[0], s.board[pos].sd[1]);
                let m = 1 + s.fx.orcestras;
                let j = (0..s.board.len()).filter(|&j| s.board[j].eid != me).max_by_key(|&j| s.board[j].atk + s.board[j].hp).unwrap_or(pos);
                s.board[j].buff(a * m, h * m);
            }
            Sfx::RazorfenGeomancer => {
                for _ in 0..2 * k {
                    self.get_fresh(s, "BG20_GEM");
                }
            }
            Sfx::SanguineChampion => {
                s.fx.gem_atk += s.board[pos].sd[0];
                s.fx.gem_hp += s.board[pos].sd[1];
            }
            Sfx::MoonBaconJazzer => s.fx.gem_hp += k,
            Sfx::FearlessFoodie => {
                // Choose One (my judgement): the bonus with 2+ other Quilboar, else the Gems
                let q = s.board.iter().filter(|m| m.eid != me && db.def(m.card).races & race::QUILBOAR != 0).count();
                if q >= 2 {
                    s.fx.gem_atk += s.board[pos].sd[0];
                    s.fx.gem_hp += s.board[pos].sd[1];
                } else {
                    for _ in 0..db.def(card).num(2).max(1) {
                        self.get_fresh(s, "BG20_GEM");
                    }
                }
            }
            Sfx::ShipwreckedRascal => {
                for _ in 0..k {
                    let id = *self.rng.pick(&crate::spells::BOUNTIES).unwrap();
                    self.get_fresh(s, id);
                }
            }
            Sfx::BilgewaterBreakout => {
                let n = s.board[pos].sd[0].max(1);
                self.lockbox(s, n);
            }
            Sfx::LovesickBalladist => {
                // measured: {1} goes 2 → 28, i.e. +2 per Gold spent this turn; the client
                // lets you choose the Pirate: the strongest other one (else itself)
                let h = s.board[pos].sd[1] * (1 + s.fx.gold_turn);
                let t = (0..s.board.len()).filter(|&j| s.board[j].eid != me && db.def(s.board[j].card).races & race::PIRATE != 0)
                    .max_by_key(|&j| (s.board[j].atk + s.board[j].hp, s.board[j].eid)).unwrap_or(pos);
                for _ in 0..k {
                    s.board[t].buff(0, h);
                }
            }
            Sfx::Hackerfin => {
                let have = s.board.iter().fold(0u32, |x, m| x | m.kw);
                let reps = 1 + BONUS_KEYWORDS.iter().filter(|&&b| have & b != 0).count() as i32;
                let (a, h) = (s.board[pos].sd[0], s.board[pos].sd[1]);
                for x in s.board.iter_mut() {
                    if x.eid != me {
                        x.buff(a * reps, h * reps);
                    }
                }
            }
            Sfx::GormlingGourmet | Sfx::DeepwaterChieftain => {
                let id = if d.sfx == Sfx::GormlingGourmet { "BG32_337" } else { "BG35_149" };
                for _ in 0..k {
                    self.get_fresh(s, id);
                }
            }
            Sfx::AmbitiousRecruit => {
                // measured: 6 → 12 → 18 → 24, base × (1 + spells cast this turn); the
                // client lets you choose: the strongest hand minion (assumption)
                let n = 1 + s.fx.spells_turn;
                let (a, h) = (s.board[pos].sd[0] * n, s.board[pos].sd[1] * n);
                let t = (0..s.hand.len()).filter(|&j| !self.is_spell(s.hand[j].card))
                    .max_by_key(|&j| (s.hand[j].atk + s.hand[j].hp, s.hand[j].eid));
                if let Some(j) = t {
                    s.hand[j].buff(a, h);
                }
            }
            Sfx::PrimalfinLookout => {
                let other = s.board.iter().any(|m| m.eid != me && db.def(m.card).races & race::MURLOC != 0);
                if other {
                    let t = s.tier;
                    self.discover_where(s, t, |x| x.races & race::MURLOC != 0);
                    if k == 2 {
                        s.fx.more_murloc += 1;
                    }
                }
            }
            Sfx::ReverberDrake => {
                // the client lets you choose: the strongest other minion (else itself)
                let roar = db.id("BG28_814");
                let me = s.board[pos].eid;
                let t = (0..s.board.len()).filter(|&j| s.board[j].eid != me)
                    .max_by_key(|&j| (s.board[j].atk + s.board[j].hp, s.board[j].eid)).unwrap_or(pos);
                for _ in 0..k {
                    self.cast(s, roar, t as u8);
                }
            }
            Sfx::FirescaleHoarder => {
                for _ in 0..k {
                    self.get_fresh(s, "BG28_168");
                }
            }
            Sfx::DraconicWarden => {
                for _ in 0..k {
                    let id = *self.rng.pick(&crate::effects::CHROMADRAKES).unwrap();
                    let t = self.token(id);
                    self.give(s, t);
                }
            }
            Sfx::SelflessSightseer => {
                s.fx.extra_gold += k;
                self.out.push(ToPartner::MaxGold(k));
            }
            Sfx::BlueChromadrake => {
                let cost = s.board[pos].sd[0];
                for _ in 0..k {
                    if let Some(sp) = self.pool.random_spell(db, self.rng, MAX_TIER, |x| x.cost == cost) {
                        let x = self.fresh(sp);
                        self.give(s, x);
                    }
                }
            }
            Sfx::BlackChromadrake => s.fx.spell_hp += s.board[pos].sd[0],
            Sfx::RedChromadrake => s.fx.spell_atk += s.board[pos].sd[0],
            Sfx::GreenChromadrake => {
                let (a, h, me) = (s.board[pos].sd[0], s.board[pos].sd[1], s.board[pos].eid);
                for x in s.board.iter_mut() {
                    if x.eid != me && db.def(x.card).races & race::DRAGON != 0 {
                        x.buff(a, h);
                    }
                }
            }
            Sfx::LabAssistant => {
                for r in 0..(s.board[pos].sd[0].clamp(0, 4) as usize) {
                    s.fx.fodder[r] += k as u8;
                }
            }
            Sfx::Percussionist => {
                let open = s.discover.is_empty();
                let t = s.tier;
                self.discover_where(s, t, |x| x.races & race::DEMON != 0);
                if open && !s.discover.is_empty() {
                    s.fx.disc_mode = 5;
                    if k == 2 {
                        s.fx.more_demon += 1;
                    }
                }
            }
            Sfx::VoidPupTrainer => {
                let (a, h) = (s.board[pos].sd[0], s.board[pos].sd[1]);
                s.fx.low_tavern.0 += a;
                s.fx.low_tavern.1 += h;
                for j in 0..shop_minion_count(db, s) {
                    if db.def(s.shop[j]).tier <= 3 {
                        s.shop_buff[j].0 += a;
                        s.shop_buff[j].1 += h;
                    }
                }
            }
            Sfx::ManariMessenger => {
                let (a, h) = (s.board[pos].sd[0], s.board[pos].sd[1]);
                tavern_bonus(db, s, a, h);
                self.out.push(ToPartner::TavernBuff(a, h));
            }
            Sfx::ElectricSynthesizer => {
                for (j, x) in s.board.iter_mut().enumerate() {
                    if j != pos && db.def(x.card).races & race::DRAGON != 0 {
                        x.buff(k, k);
                    }
                }
            }
            Sfx::Saloonkeeper => self.out.push(ToPartner::Gold(k)),
            Sfx::Gargoyle => {
                for _ in 0..k {
                    self.get_fresh(s, "BG37_900");
                }
            }
            Sfx::EffusiveDancer => {
                for _ in 0..k {
                    let id = *self.rng.pick(&["BG37_891", "BG37_892", "BG37_893", "BG37_890"]).unwrap();
                    self.get_fresh(s, id);
                }
            }
            Sfx::LeylineSurfacer => {
                for _ in 0..k {
                    self.get_fresh(s, "BG35_911");
                }
            }
            Sfx::TavernTempest => {
                for _ in 0..k {
                    let t = s.tier;
                    if let Some(c) = self.random_card(t, |x| x.races & race::ELEMENTAL != 0) {
                        let x = self.bought(s, c);
                        self.give(s, x);
                    }
                }
            }
            Sfx::EnDjinnBlazer => {
                let (a, h) = (s.board[pos].sd[0], s.board[pos].sd[1]);
                for _ in 0..k {
                    s.refresh_buffs.push((a, h));
                }
            }
            Sfx::RescueBot => {
                for _ in 0..k {
                    self.get_fresh(s, "BG36_624");
                }
            }
            Sfx::ClunkerJunker => {
                let eid = s.board[pos].eid;
                let t = (0..s.board.len())
                    .filter(|&j| s.board[j].eid != eid && db.def(s.board[j].card).races & race::MECH != 0)
                    .max_by_key(|&j| (s.board[j].atk + s.board[j].hp, s.board[j].eid));
                if let Some(j) = t {
                    s.fx.junker = s.board[j].eid;
                    let tier = s.tier;
                    self.discover_where(s, tier, |x| x.kw & kw::MAGNETIC != 0);
                    s.fx.disc_mode = 4;
                    s.fx.more_junker = (k - 1) as u8;
                }
            }
            Sfx::YoungMukla => {
                for _ in 0..s.board[pos].sd[0] {
                    self.get_fresh(s, "BG28_897");
                }
            }
            Sfx::GreatWolfCub => {
                for _ in 0..k {
                    self.get_fresh(s, "BG37_320");
                }
            }
            Sfx::SprightlyScarab => {
                // auto target (the client lets you choose): the strongest other Beast; Reborn
                // mode unless it already has Reborn
                let eid = s.board[pos].eid;
                let sd = s.board[pos].sd;
                let t = (0..s.board.len())
                    .filter(|&j| s.board[j].eid != eid && db.def(s.board[j].card).races & race::BEAST != 0)
                    .max_by_key(|&j| (s.board[j].atk + s.board[j].hp, s.board[j].eid));
                if let Some(j) = t {
                    let x = &mut s.board[j];
                    let gained = if !x.has(kw::REBORN) {
                        x.buff(sd[0], sd[1]);
                        x.kw |= kw::REBORN;
                        true
                    } else {
                        x.atk += if sd[2] != 0 { sd[2] } else { sd[0] };
                        let new = !x.has(kw::WINDFURY);
                        x.kw |= kw::WINDFURY;
                        new
                    };
                    if gained {
                        self.kw_gained(s, 1);
                    }
                }
            }
            Sfx::Automaton => {
                // this one already has its bonus; the others gain one more
                let eid = s.board[pos].eid;
                for x in s.board.iter_mut().chain(s.hand.iter_mut()) {
                    if x.eid != eid && db.def(x.card).sfx == Sfx::Automaton {
                        let kk = gold_k(x);
                        x.buff(4 * kk, 2 * kk);
                    }
                }
                s.fx.automatons += 1;
            }
            _ => {}
        }
        if d.kw & kw::BATTLECRY != 0 {
            let kal: Vec<(i32, i32)> = s.board.iter().filter(|m| db.def(m.card).sfx == Sfx::Kalecgos)
                .map(|m| (m.sd[0], m.sd[1])).collect();
            for (a, h) in kal {
                for x in s.board.iter_mut() {
                    if db.def(x.card).races & race::DRAGON != 0 {
                        x.buff(a, h);
                    }
                }
            }
        }
    }

    /// Battlecry and "after you play" triggers for the minion just played at `pos`.
    pub fn played(&mut self, s: &mut Seat, pos: usize) {
        let db = self.db;
        let card = s.board[pos].card;
        let me = s.board[pos].eid;
        let d = db.def(card);
        let k = gold_k(&s.board[pos]);
        // "whenever you play" (before the Battlecry)
        if d.races & race::MECH != 0 {
            self.mech_played(s, pos);
        }
        if d.races & race::ELEMENTAL != 0 {
            self.elemental_played(s, pos);
        }
        // Battlecry (Big Brann Play: extra times); "when played" effects run once
        let times = if d.kw & kw::BATTLECRY != 0 { brann(db, &s.board) + s.fx.extra_bc } else { 1 };
        for _ in 0..times {
            let Some(p) = s.board.iter().position(|m| m.eid == me) else { break };
            self.battlecry(s, p);
        }
        // a card the Battlecry gave can complete a triple that takes board minions (this
        // one included): find it again
        let Some(pos) = s.board.iter().position(|m| m.eid == me) else {
            self.check_missions(s);
            return;
        };
        // "after you play"
        if d.sfx == Sfx::OrcestraConductor {
            s.fx.orcestras += 1;
            self.out.push(ToPartner::Orcestra);
        }
        if d.races & race::DRAGON != 0 {
            for x in s.board.iter_mut() {
                if x.eid != me && db.def(x.card).sfx == Sfx::ScaledSovereign {
                    x.sd[3] = 0;
                }
            }
        }
        if s.board[pos].golden {
            s.fx.goldens_played += 1;
            for m in s.board.iter_mut().chain(s.hand.iter_mut()) {
                if db.def(m.card).sfx == Sfx::Hooktusk {
                    let kk = gold_k(m);
                    m.sd[0] += kk;
                    m.sd[1] += kk;
                }
            }
        }
        if d.races & race::MURLOC != 0 {
            for m in s.hand.iter_mut() {
                if db.def(m.card).sfx == Sfx::BreamCounter {
                    let (a, h) = (m.sd[0], m.sd[1]);
                    m.buff(a, h);
                }
            }
        }
        if d.races & race::ABERRATION != 0 {
            let add: i32 = s.board.iter().filter(|m| m.eid != me && db.def(m.card).sfx == Sfx::TaintedTormentor).map(|m| m.sd[0]).sum();
            if let Some(x) = s.board.iter_mut().find(|m| m.eid == me) {
                x.atk += add;
            }
        }
        self.tw_played(s, pos);
        if !s.board.iter().any(|m| m.eid == me) {
            self.check_missions(s);
            return;
        }
        self.card_played(s, card, Some(me));
        // a card given by a "whenever you play" effect (Trinkets) can complete a triple
        // that takes board minions: find it again
        let Some(pos) = s.board.iter().position(|m| m.eid == me) else {
            self.check_missions(s);
            return;
        };
        if d.races & race::DEMON != 0 {
            for (i, c) in holders(db, &s.board, Sfx::WrathWeaver) {
                if i == pos {
                    continue;
                }
                let times = if db.def(c).is_golden() { 2 } else { 1 };
                let (a, h) = (s.board[i].sd[0], s.board[i].sd[1]);
                for _ in 0..times {
                    self.hurt(s, 1);
                    if let Some(w) = s.board.get_mut(i) {
                        w.buff(a, h);
                    }
                }
            }
        }
        // destroyed after its Battlecry: Maw Caster's victim, Tomb Turning's minion
        let eid = s.board[pos].eid;
        if d.sfx == Sfx::MawCaster {
            let victim = (0..s.board.len())
                .filter(|&j| s.board[j].eid != eid && db.def(s.board[j].card).races & race::UNDEAD != 0)
                .min_by_key(|&j| (s.board[j].atk + s.board[j].hp, s.board[j].eid));
            if let Some(j) = victim {
                self.shop_kill(s, j);
                let t = s.tier;
                self.discover_where(s, t, |x| x.races & race::UNDEAD != 0);
                if k == 2 {
                    s.fx.more_undead += 1;
                }
            }
        }
        if let Some(slot) = s.fx.tomb.iter_mut().find(|e| **e == eid) {
            *slot = 0;
            if let Some(j) = s.board.iter().position(|m| m.eid == eid) {
                self.shop_kill(s, j);
            }
        }
        self.check_missions(s);
    }

    /// An Elemental was played at `pos`: the game count (Land Upheaver), Unbound Tempest.
    fn elemental_played(&mut self, s: &mut Seat, pos: usize) {
        let db = self.db;
        s.fx.elementals_played += 1;
        let n = shop_minion_count(db, s);
        let best = (0..n).max_by_key(|&j| db.def(s.shop[j]).hp + s.shop_buff.get(j).map_or(0, |b| b.1))
            .map(|j| (db.def(s.shop[j]).atk + s.shop_buff.get(j).map_or(0, |b| b.0), db.def(s.shop[j]).hp + s.shop_buff.get(j).map_or(0, |b| b.1)));
        for m in s.hand.iter_mut() {
            let d = db.def(m.card);
            if d.sfx == Sfx::LandUpheaver {
                m.sd[0] += d.num(0);
                m.sd[1] += d.num(1);
            }
        }
        for (i, m) in s.board.iter_mut().enumerate() {
            let d = db.def(m.card);
            match d.sfx {
                Sfx::LandUpheaver => {
                    m.sd[0] += d.num(0);
                    m.sd[1] += d.num(1);
                }
                Sfx::UnboundTempest if i != pos => {
                    m.sd[0] -= 1;
                    if m.sd[0] <= 0 {
                        m.sd[0] = d.num(1).max(1);
                        if let Some((a, h)) = best {
                            let k = if m.golden { 2 } else { 1 };
                            m.buff(a * k, h * k);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    /// Friendly minions gained `n` Bonus Keywords in the shop (Driftaway Djinni, Desert
    /// Duelist, Crafty Cookfire's mission).
    pub fn kw_gained(&mut self, s: &mut Seat, n: i32) {
        let pr: Vec<(u32, i32)> = s.board.iter().filter(|m| self.db.def(m.card).sfx == Sfx::Geopriestess)
            .map(|m| (m.eid, m.sd[0])).collect();
        for (e, g) in pr {
            for j in 0..s.board.len() {
                if s.board[j].eid != e {
                    self.play_gems(s, j, g * n, 0);
                }
            }
        }
        let db = self.db;
        for _ in 0..n {
            let mut all = (0, 0);
            let mut cards = 0;
            for m in s.board.iter_mut() {
                let k = if m.golden { 2 } else { 1 };
                match db.def(m.card).sfx {
                    Sfx::DriftawayDjinni => m.buff(m.sd[0] * k, m.sd[1] * k),
                    Sfx::DesertDuelist => {
                        all.0 += m.sd[0] * k;
                        all.1 += m.sd[1] * k;
                    }
                    Sfx::CraftyCookfire if m.sd[3] == 0 => {
                        m.sd[0] -= 1;
                        if m.sd[0] <= 0 {
                            m.sd[0] = 0;
                            m.sd[3] = 1;
                            cards += k;
                        }
                    }
                    _ => {}
                }
            }
            for m in s.board.iter_mut() {
                m.buff(all.0, all.1);
            }
            for _ in 0..cards {
                self.get_fresh(s, "BG26_175");
            }
        }
    }

    /// Gold was spent (Air Revenant: every {2} Gold, cast Easterly Winds).
    pub fn gold_spent(&mut self, s: &mut Seat, n: i32) {
        self.mj_gold_spent(s, n);
        self.qs_gold_spent(s, n);
        self.tk_gold_spent(s, n);
        self.bd_gold_spent(s, n);
        let db = self.db;
        s.fx.gold_turn += n;
        'board: for i in 0..s.board.len() {
            if i >= s.board.len() {
                // a card gained here can complete a triple that takes board minions
                break;
            }
            if db.def(s.board[i].card).sfx != Sfx::BrutalBristlethorn {
                continue;
            }
            let every = db.def(s.board[i].card).num(2).max(1);
            s.board[i].sd[0] -= n;
            while i < s.board.len() && s.board[i].sd[0] <= 0 {
                s.board[i].sd[0] += every;
                for _ in 0..gold_k(&s.board[i]) {
                    // a keyword gained can set off effects that take board minions
                    if i >= s.board.len() {
                        break 'board;
                    }
                    let have = s.board[i].kw;
                    let missing: Vec<u32> = BONUS_KEYWORDS.iter().copied().filter(|&x| have & x == 0).collect();
                    if let Some(&x) = self.rng.pick(&missing) {
                        s.board[i].kw |= x;
                        s.board[i].temp |= x;
                        self.kw_gained(s, 1);
                    }
                }
            }
        }
        let mut pirate_buffs = Vec::new();
        let mut bounties = 0;
        for m in s.board.iter_mut() {
            let sfx = db.def(m.card).sfx;
            if !matches!(sfx, Sfx::GunpowderCourier | Sfx::SkyAdmiralRogers) {
                continue;
            }
            let every = db.def(m.card).num(if sfx == Sfx::GunpowderCourier { 0 } else { 2 }).max(1);
            m.sd[0] -= n;
            while m.sd[0] <= 0 {
                m.sd[0] += every;
                if sfx == Sfx::GunpowderCourier {
                    for _ in 0..gold_k(m) {
                        pirate_buffs.push((m.sd[2], m.sd[3]));
                    }
                } else {
                    bounties += gold_k(m);
                }
            }
        }
        for (a, h) in pirate_buffs {
            for x in s.board.iter_mut() {
                if db.def(x.card).races & race::PIRATE != 0 {
                    x.buff(a, h);
                }
            }
        }
        for _ in 0..bounties {
            let id = *self.rng.pick(&crate::spells::BOUNTIES).unwrap();
            self.get_fresh(s, id);
        }
        let mut casts = 0;
        for m in s.board.iter_mut() {
            if db.def(m.card).sfx != Sfx::AirRevenant {
                continue;
            }
            let every = if m.sd[2] > 0 { m.sd[2] } else { 7 };
            m.sd[0] -= n;
            while m.sd[0] <= 0 {
                m.sd[0] += every;
                casts += if m.golden { 2 } else { 1 };
            }
        }
        let e = db.id("BG34_444");
        for _ in 0..casts {
            self.cast(s, e, 0);
        }
    }

    /// A card was bought or Discovered (Mirror Monster).
    pub fn gained(&mut self, _s: &mut Seat, card: CardId) {
        if self.db.def(card).sfx == Sfx::MirrorMonster && self.duos {
            let k = if self.db.def(card).is_golden() { 2 } else { 1 };
            for _ in 0..k {
                let m = self.fresh(card);
                self.out.push(ToPartner::Pass(m));
            }
        }
    }

    /// Gold cost of minion `m`'s Activate ability, if it can be used now.
    pub fn activate_cost(&self, m: &Minion) -> Option<i32> {
        match self.db.def(m.card).sfx {
            Sfx::Tw(t) => crate::twfx::activate_cost(t, m, self.db.def(m.card)),
            Sfx::Skulker | Sfx::Scaretaker | Sfx::CunningChameleon | Sfx::ScaledSovereign | Sfx::CrookedBanker if m.sd[3] == 0 => Some(m.sd[0]),
            Sfx::EfficientEngineer | Sfx::MangledBandit | Sfx::DauntlessAdventurer if m.sd[3] == 0 => Some(m.sd[1]),
            // assumption: Brain Rotter's "({2})" is 2; the others cost 0
            Sfx::BrainRotter if m.sd[3] == 0 => Some(2),
            // assumption: once per turn, like the other Activates
            Sfx::DecoyConjurer if m.sd[3] == 0 => Some(m.sd[0]),
            Sfx::TempleKeeper if m.sd[3] == 0 => Some(m.sd[0]),
            Sfx::AbyssalEnvoy | Sfx::MindbendingRecruiter | Sfx::ShamblingShadowfiend | Sfx::FacelessNecromancer
                if m.sd[3] == 0 => Some(0),
            // assumption: the Activate costs 2 ("({2})" has no number of its own)
            Sfx::Squirky if m.sd[3] == 0 => Some(2),
            _ => None,
        }
    }

    /// Use board minion `i`'s Activate ability on board minion `j`.
    pub fn activate(&mut self, s: &mut Seat, i: usize, j: usize) {
        let cost = self.activate_cost(&s.board[i]).unwrap_or(0);
        let m = &mut s.board[i];
        m.sd[3] = 1;
        let (sfx, gold, k) = (self.db.def(m.card).sfx, m.sd[1], gold_k(m));
        s.gold -= cost;
        s.stats.gold_spent += cost;
        match sfx {
            Sfx::Tw(_) => self.tw_activate(s, i, j),
            Sfx::Skulker => {
                self.shop_kill(s, j);
                s.gold = (s.gold + gold).min(100);
            }
            Sfx::CunningChameleon => {
                s.fx.chameleon = s.board[i].eid;
                let t = s.tier;
                self.discover_where(s, t, |x| x.kw & kw::DEATHRATTLE != 0);
                s.fx.disc_mode = 3;
                s.fx.more_chameleon = (k - 1) as u8;
            }
            Sfx::MangledBandit => {
                // `j` is a hand index: discard it for {0} Blood Gems
                if j < s.hand.len() {
                    let n = s.board[i].sd[0];
                    self.discard(s, j);
                    for _ in 0..n {
                        self.get_fresh(s, "BG20_GEM");
                    }
                }
            }
            Sfx::DecoyConjurer => {
                for _ in 0..k {
                    let n = crate::spells::shop_minions(self.db, s);
                    if n == 0 || s.hand.len() >= HAND_MAX {
                        break;
                    }
                    let best = (0..n).max_by_key(|&x| self.db.def(s.shop[x]).atk + s.shop_buff[x].0).unwrap();
                    let x = self.take_shop(s, best);
                    let c = x.card;
                    self.give(s, x);
                    self.gained(s, c);
                }
            }
            Sfx::TempleKeeper if j < s.board.len() => {
                let n = s.board[i].sd[1].max(1);
                for _ in 0..n {
                    let have = s.board[j].kw;
                    let missing: Vec<u32> = BONUS_KEYWORDS.iter().copied().filter(|&x| have & x == 0).collect();
                    let Some(&x) = self.rng.pick(&missing) else { break };
                    s.board[j].kw |= x;
                    s.board[j].temp |= x;
                    self.kw_gained(s, 1);
                }
            }
            Sfx::BrainRotter if j < s.hand.len() => {
                let (a, h) = (s.board[i].sd[0], s.board[i].sd[1]);
                self.discard(s, j);
                s.fx.deity.0 += a;
                s.fx.deity.1 += h;
            }
            Sfx::AbyssalEnvoy | Sfx::MindbendingRecruiter if j < s.hand.len() => {
                self.discard(s, j);
                for _ in 0..k {
                    if sfx == Sfx::AbyssalEnvoy {
                        if let Some(c) = self.pool.random_spell(self.db, self.rng, s.tier, |_| true) {
                            let x = self.fresh(c);
                            self.give(s, x);
                        }
                    } else if let Some(c) = self.random_card(s.tier, |d| d.races & race::ABERRATION != 0) {
                        let x = self.bought(s, c);
                        self.give(s, x);
                    }
                }
            }
            Sfx::ShamblingShadowfiend if j < s.hand.len() => {
                // the card and its neighbours, right to left so indices hold
                let mut idx: Vec<usize> = [j.wrapping_sub(1), j, j + 1].into_iter().filter(|&x| x < s.hand.len()).collect();
                idx.sort_unstable_by(|a, b| b.cmp(a));
                let n = idx.len() as i32;
                for x in idx {
                    if x < s.hand.len() {
                        self.discard(s, x);
                    }
                }
                s.gold = (s.gold + n * k).min(100);
            }
            Sfx::FacelessNecromancer if j < s.hand.len() => {
                self.discard(s, j);
                let ab: Vec<usize> = (0..s.board.len()).filter(|&x| self.db.def(s.board[x].card).races & race::ABERRATION != 0).take(k as usize).collect();
                for x in ab {
                    if !s.board[x].has(kw::REBORN) {
                        s.board[x].kw |= kw::REBORN;
                        s.board[x].temp |= kw::REBORN;
                    }
                }
            }
            Sfx::DauntlessAdventurer => {
                let have = s.board.iter().fold(0u32, |x, m| x | m.kw);
                let n = s.board[i].sd[0] + k * BONUS_KEYWORDS.iter().filter(|&&b| have & b != 0).count() as i32;
                self.play_gems(s, j, n, 0);
            }
            Sfx::CrookedBanker => {
                let d = s.board[i].sd[1];
                s.shop_disc.resize(s.shop.len(), 0);
                for x in s.shop_disc.iter_mut() {
                    *x += d;
                }
            }
            Sfx::Squirky => {
                // `j` is a hand index here
                let (a, h) = (s.board[i].sd[0], s.board[i].sd[1]);
                if let Some(x) = s.hand.get_mut(j) {
                    x.attached.push(Attached::SpellExtra { a, h });
                }
            }
            Sfx::ScaledSovereign => {
                let storm = self.db.id("BG37_311");
                for _ in 0..k {
                    self.cast(s, storm, 0);
                }
            }
            Sfx::EfficientEngineer => {
                let goldens = s.board.iter().filter(|m| m.golden).count() as i32;
                let mut gifts = Vec::new();
                for _ in 0..k {
                    self.eot_minion(s, j, goldens, &mut gifts);
                }
                for x in gifts {
                    self.give(s, x);
                }
            }
            Sfx::Scaretaker => {
                let ritual = self.db.id("BG37_900");
                let eid = s.board[j].eid;
                for _ in 0..k {
                    if let Some(t) = s.board.iter().position(|m| m.eid == eid) {
                        self.cast(s, ritual, t as u8);
                    }
                }
            }
            _ => {}
        }
        self.check_missions(s);
    }

    /// Friendly minions died (in combat or the shop): Crypt Crawler's mission.
    pub fn friendly_deaths(&mut self, s: &mut Seat, n: i32) {
        if n <= 0 {
            return;
        }
        for m in s.board.iter_mut() {
            if self.db.def(m.card).sfx == Sfx::CryptCrawler && m.sd[3] == 0 {
                m.sd[0] -= n;
                if m.sd[0] <= 0 {
                    m.sd[0] = 0;
                    m.sd[3] = 1;
                    s.fx.undead_atk += m.sd[1];
                }
            }
        }
    }

    /// Destroy board minion `pos` during the recruit turn: its Deathrattles (and Reborn)
    /// resolve as in combat, on a one-sided `Combat`; what they gain applies to the seat.
    pub fn shop_kill(&mut self, s: &mut Seat, pos: usize) {
        use crate::combat::{Combat, Side};
        let db = self.db;
        let m = s.board.remove(pos);
        s.rewards.retain(|&e| e != m.eid);
        let mut side = Side::new(std::mem::take(&mut s.board), s.tier);
        side.bonus.automatons = s.fx.automatons;
        let seed = self.rng.next_u64();
        let mut c = Combat::new(db, side, Side::new(Vec::new(), 1), seed);
        c.reserve_eids(*self.eid);
        c.in_shop = true;
        c.shop_death(pos, &m);
        *self.eid = (*self.eid).max(c.last_eid());
        let [mine, _] = std::mem::replace(&mut c.sides, [Side::new(Vec::new(), 1), Side::new(Vec::new(), 1)]);
        s.board = mine.board;
        s.board.truncate(BOARD_MAX);
        s.fx.automatons = mine.bonus.automatons;
        let g = mine.gains;
        self.pool.put_back(db, m.card);
        if g.partner_refreshes > 0 {
            self.out.push(ToPartner::Refreshes(g.partner_refreshes));
        }
        for r in self.take_gains(s, &g) {
            // the teammate's seat isn't at hand here: its most common type is guessed from ours
            if let Some(x) = self.partner_random(s, r) {
                self.out.push(ToPartner::Card(x));
            }
        }
    }

    /// Apply what a combat (or a shop death) gained to the seat; returns the random cards
    /// meant for the teammate. (San'layn Scribe deaths count for the teammate too: the
    /// caller adds them there.)
    pub fn take_gains(&mut self, s: &mut Seat, g: &crate::combat::Gains) -> Vec<crate::combat::Rand> {
        use crate::combat::Rand;
        crate::heroes2::after_gains(self.db, &mut s.hero, g);
        self.qs_after_combat(s, g);
        self.tk_after_combat(s, g);
        if let Some(h2) = s.hero2.as_mut() {
            crate::heroes2::after_gains(self.db, h2, g);
        }
        s.fx.undead_atk += g.undead_atk;
        s.fx.beast_atk += g.beast_atk;
        s.fx.beast_hp += g.beast_hp;
        s.fx.scribes += g.scribes;
        s.fx.spell_atk += g.spell_buff.0;
        s.fx.spell_hp += g.spell_buff.1;
        for &(eid, a, h) in &g.perm {
            if let Some(m) = s.board.iter_mut().chain(s.hand.iter_mut()).find(|m| m.eid == eid) {
                m.buff(a, h);
            }
        }
        for &(eid, k) in &g.kws {
            if let Some(m) = s.board.iter_mut().find(|m| m.eid == eid) {
                m.kw |= k;
            }
        }
        for &(eid, sd) in &g.sd {
            if let Some(m) = s.board.iter_mut().find(|m| m.eid == eid) {
                m.sd = sd;
            }
        }
        for _ in 0..g.discard_right {
            if let Some(h) = s.hand.len().checked_sub(1) {
                self.discard(s, h);
            }
        }
        for &c in &g.cards {
            let x = self.fresh(c);
            self.give(s, x);
        }
        for _ in 0..g.last_spell {
            if s.fx.last_spell != 0 {
                let x = self.fresh(s.fx.last_spell);
                self.give(s, x);
            }
        }
        s.fx.free_refreshes += g.free_refreshes;
        s.fx.tavern_atk += g.tavern.0;
        s.fx.tavern_hp += g.tavern.1;
        s.tier_cost = (s.tier_cost - g.tier_disc).max(0);
        s.fx.gem_atk += g.gem.0;
        s.fx.gem_hp += g.gem.1;
        s.fx.deity.0 += g.deity.0;
        s.fx.deity.1 += g.deity.1;
        for &n in &g.lockbox {
            self.lockbox(s, n);
        }
        for r in 0..4 {
            s.fx.fodder[r] = s.fx.fodder[r].saturating_add(g.fodder[r]);
        }
        s.refresh_buffs.extend(g.refresh_buffs.iter().copied());
        let mut partner = Vec::new();
        for &r in &g.randoms {
            let c = match r {
                Rand::Race(race) => self.random_card(s.tier, |d| d.races & race != 0),
                Rand::Tier(t) => self.random_card(t, |d| d.tier == t),
                Rand::Spell => {
                    // generated, not taken from the pool (cast spells go back capped)
                    if let Some(c) = self.pool.random_spell(self.db, self.rng, s.tier, |_| true) {
                        let x = self.fresh(c);
                        self.give(s, x);
                    }
                    continue;
                }
                Rand::Golden(race) => {
                    let db = self.db;
                    if let Some(c) = self.random_card(s.tier, |d| d.races & race != 0 && d.golden.is_some()) {
                        let x = self.fresh(db.def(c).golden.unwrap());
                        self.give(s, x);
                    }
                    continue;
                }
                _ => {
                    partner.push(r);
                    continue;
                }
            };
            if let Some(c) = c {
                let x = self.bought(s, c);
                self.give(s, x);
            }
        }
        if g.gold_next > 0 {
            s.pending.push(crate::spells::Pending::Gold(g.gold_next));
        }
        s.fx.extra_gold += g.max_gold;
        s.max_gold += g.max_gold;
        for &(set, cost) in &g.tw_cards {
            let cands: Vec<CardId> = self.pool.tw.iter().copied().filter(|&c| { let d = self.db.def(c); d.tw == set && d.cost == cost }).collect();
            if let Some(&c) = self.rng.pick(&cands) {
                self.tw_get(s, c);
            }
        }
        s.tw.survived = g.survivors.clone();
        // Timewarped Boar: every third one that dies gets a random Golden Beast
        let before = s.tw.boars / 3;
        s.tw.boars += g.boars;
        for _ in before..s.tw.boars / 3 {
            let db = self.db;
            if let Some(c) = self.random_card(s.tier, |d| d.races & race::BEAST != 0 && d.golden.is_some()) {
                let x = self.fresh(db.def(c).golden.unwrap());
                self.give(s, x);
            }
        }
        self.friendly_deaths(s, g.deaths);
        self.hero_after_combat(s, g.attacks, g.deaths);
        partner
    }

    /// A random card for the teammate whose seat is `p`.
    pub fn partner_random(&mut self, p: &Seat, r: crate::combat::Rand) -> Option<Minion> {
        use crate::combat::Rand;
        let c = match r {
            Rand::PartnerCommon => {
                let t = most_common_tribe(self.db, p);
                self.random_card(p.tier, |d| t == 0 || d.races & t != 0)
            }
            Rand::PartnerDeathrattle => self.random_card(p.tier, |d| d.kw & kw::DEATHRATTLE != 0),
            _ => None,
        }?;
        Some(self.bought(p, c))
    }

    /// A Mech was played or magnetized onto the minion at `pos` (Mechagnome Interpreter).
    pub fn mech_played(&mut self, s: &mut Seat, pos: usize) {
        for (i, _) in holders(self.db, &s.board, Sfx::Interpreter) {
            if i != pos {
                let (a, h) = (s.board[i].sd[0], s.board[i].sd[1]);
                s.board[pos].buff(a, h);
            }
        }
    }

    /// Missions that complete on a board state (Patron Gatherer, Scarlet Survivor).
    /// `sd[3]` = 1 marks a completed mission.
    pub(crate) fn check_missions(&mut self, s: &mut Seat) {
        let db = self.db;
        for i in 0..s.board.len() {
            let m = &s.board[i];
            if m.sd[3] != 0 {
                continue;
            }
            match db.def(m.card).sfx {
                Sfx::PatronGatherer if s.board.len() >= BOARD_MAX => {
                    let (a, h) = (m.sd[1], m.sd[0]);
                    s.board[i].sd[3] = 1;
                    for x in s.board.iter_mut() {
                        x.buff(a, h);
                    }
                }
                Sfx::ScarletSurvivor if m.atk >= m.sd[0] => {
                    s.board[i].sd[3] = 1;
                    s.board[i].kw |= kw::DIVINE_SHIELD;
                }
                _ => {}
            }
        }
    }

    /// "When you sell this" for minion `m` (already off the board).
    pub fn sold(&mut self, s: &mut Seat, m: &Minion) {
        self.tw_sold(s, m);
        let k = gold_k(m);
        match self.db.def(m.card).sfx {
            Sfx::Zoatroid => {
                for _ in 0..k {
                    let t = self.token("BGFYM_002t");
                    self.give(s, t);
                }
            }
            Sfx::Sellemental => {
                for _ in 0..k {
                    let t = self.token("BGS_115t");
                    self.give(s, t);
                }
            }
            Sfx::Tad => {
                for _ in 0..k {
                    if s.hand.len() >= HAND_MAX {
                        break;
                    }
                    if let Some(c) = self.random_card(s.tier, |d| d.races & race::MURLOC != 0) {
                        let x = self.bought(s, c);
                        self.give(s, x);
                    }
                }
            }
            Sfx::PatientScout => {
                let t = (m.sd[0].clamp(1, MAX_TIER as i32)) as u8;
                if s.discover.is_empty() {
                    s.discover = self.pool.draw_distinct(self.rng, t, 3);
                    if k == 2 {
                        s.fx.more_discovers[0] = t;
                    }
                } else {
                    s.fx.more_discovers[0] = t;
                    if k == 2 {
                        s.fx.more_discovers[1] = t;
                    }
                }
            }
            Sfx::FireBaller => {
                let a = m.sd[0];
                for x in s.board.iter_mut() {
                    x.buff(a, 0);
                }
                s.fx.ballers += 1;
            }
            Sfx::SnowBaller => {
                let h = m.sd[1];
                for x in s.board.iter_mut() {
                    x.buff(0, h);
                }
                s.fx.ballers += 1;
            }
            Sfx::Stormer => self.out.push(ToPartner::Gold(m.sd[0] * k)),
            Sfx::AirBaller => {
                let (a, h) = (m.sd[0], m.sd[1]);
                for x in s.board.iter_mut() {
                    x.buff(a, h);
                }
                s.fx.ballers += 1;
            }
            Sfx::RuthlessPursuer => {
                self.refill(s);
                let n = m.sd[0].max(0);
                for _ in 0..n {
                    let id = *self.rng.pick(&crate::spells::BOUNTIES).unwrap();
                    let c = self.db.id(id);
                    if self.pool.counts[c as usize] > 0 {
                        self.pool.counts[c as usize] -= 1;
                        s.shop.push(c);
                        s.shop_buff.push((0, 0));
                        s.shop_disc.push(self.db.def(c).cost - 1);
                    }
                }
            }
            Sfx::Willbreaker | Sfx::FacelessOperative => {
                s.fx.link_id += 1;
                let group = s.fx.link_id;
                for _ in 0..2 * k {
                    let x = if self.db.def(m.card).sfx == Sfx::Willbreaker {
                        self.pool.random_spell(self.db, self.rng, s.tier, |_| true).map(|c| self.fresh(c))
                    } else {
                        self.random_card(s.tier, |d| d.races & race::ABERRATION != 0).map(|c| self.bought(s, c))
                    };
                    if let Some(mut x) = x {
                        x.attached.push(Attached::Linked { group, keep: k as u8 });
                        self.give(s, x);
                    }
                }
            }
            Sfx::ShoalfinMystic => {
                s.fx.spell_atk += m.sd[0];
                s.fx.spell_hp += m.sd[1];
            }
            Sfx::ThunderKnight => {
                for _ in 0..k {
                    self.get_fresh(s, "BG37_894");
                }
            }
            _ => {}
        }
        self.check_missions(s);
    }

    /// Next queued Discover (golden Patient Scout), after a pick.
    pub fn next_discover(&mut self, s: &mut Seat) {
        self.tk_next(s);
        if !s.discover.is_empty() {
            return;
        }
        // Dark Gift and Prize Discovers that waited for this one
        if s.discover.is_empty() && !s.dg.queue.is_empty() {
            let (lo, hi, r) = s.dg.queue.remove(0);
            self.gift_discover(s, lo, hi, r);
            if !s.discover.is_empty() {
                return;
            }
        }
        if s.discover.is_empty() && !s.dm.queue.is_empty() {
            let t = s.dm.queue.remove(0);
            self.prize_discover(s, t);
            if !s.discover.is_empty() {
                return;
            }
        }
        if s.discover.is_empty() && s.fx.more_reef > 0 {
            s.fx.more_reef -= 1;
            let have = s.board.iter().fold(0u16, |r, m| r | self.db.def(m.card).races);
            let t = s.tier;
            self.discover_where(s, t, |x| x.races != 0 && x.races & !have & race::ALL != 0 && x.races != race::ALL);
            if !s.discover.is_empty() {
                return;
            }
        }
        if s.discover.is_empty() && s.fx.more_spells > 0 {
            s.fx.more_spells -= 1;
            self.discover_spells(s);
            if !s.discover.is_empty() {
                return;
            }
        }
        if s.discover.is_empty() && s.fx.more_murloc > 0 {
            s.fx.more_murloc -= 1;
            let t = s.tier;
            self.discover_where(s, t, |x| x.races & race::MURLOC != 0);
            return;
        }
        if s.discover.is_empty() && s.fx.more_demon > 0 {
            s.fx.more_demon -= 1;
            let t = s.tier;
            self.discover_where(s, t, |x| x.races & race::DEMON != 0);
            if !s.discover.is_empty() {
                s.fx.disc_mode = 5;
            }
            return;
        }
        if s.discover.is_empty() && s.fx.more_junker > 0 {
            s.fx.more_junker -= 1;
            let t = s.tier;
            self.discover_where(s, t, |x| x.kw & kw::MAGNETIC != 0);
            s.fx.disc_mode = 4;
            return;
        }
        if s.discover.is_empty() && s.fx.more_chameleon > 0 {
            s.fx.more_chameleon -= 1;
            let t = s.tier;
            self.discover_where(s, t, |x| x.kw & kw::DEATHRATTLE != 0);
            s.fx.disc_mode = 3;
            return;
        }
        if s.discover.is_empty() && s.fx.more_undead > 0 {
            s.fx.more_undead -= 1;
            let t = s.tier;
            self.discover_where(s, t, |x| x.races & race::UNDEAD != 0);
            return;
        }
        if s.discover.is_empty() && s.fx.more_discovers[0] != 0 {
            let t = s.fx.more_discovers[0];
            s.fx.more_discovers = [s.fx.more_discovers[1], 0];
            s.discover = self.pool.draw_distinct(self.rng, t, 3);
        }
        if s.discover.is_empty() {
            self.tw_more(s);
        }
    }

    /// End of the seat's recruit turn (before combat).
    pub fn end_of_turn(&mut self, s: &mut Seat) {
        let goldens = s.board.iter().filter(|m| m.golden).count() as i32;
        // cards for the hand wait until the loop is done (a triple can take board minions)
        let mut gifts = Vec::new();
        let mut summons = Vec::new();
        let times = drakkari(self.db, &s.board);
        for i in 0..s.board.len() {
            for _ in 0..times {
                if i < s.board.len() {
                    self.eot_minion(s, i, goldens, &mut gifts);
                }
                if i < s.board.len() {
                    self.tw_eot(s, i, &mut gifts, &mut summons);
                }
            }
        }
        self.tw_eot_summons(s, summons);
        self.hero_end_turn(s);
        self.dm_end_turn(s);
        self.dg_end_turn(s);
        self.qs_end_turn(s);
        self.tk_end_turn(s);
        // Spellcraft spells last until the end of the turn
        let db = self.db;
        while let Some(h) = s.hand.iter().position(|x| db.def(x.card).ctype == crate::cards::CardType::Spell
            && crate::twmajor::is_spellcraft(db.def(x.card).spell)) {
            s.hand.remove(h);
        }
        for x in gifts {
            self.give(s, x);
        }
        self.check_missions(s);
    }

    /// End-of-turn effects of board minion `i` (also Efficient Engineer's Activate),
    /// including Echoing Roar / Dragonstorm growth. Cards for the hand go to `gifts`.
    pub fn eot_minion(&mut self, s: &mut Seat, i: usize, goldens: i32, gifts: &mut Vec<Minion>) {
        let db = self.db;
        {
            let fx: Vec<(Sfx, CardId)> = carried(db, &s.board[i]).collect();
            for (f, c) in fx {
                // a triggered Battlecry can remove board minions
                if i >= s.board.len() {
                    break;
                }
                let k = if db.def(c).is_golden() { 2 } else { 1 };
                let own = c == s.board[i].card;
                let (a, h) = if own { (s.board[i].sd[0], s.board[i].sd[1]) } else { (db.def(c).num(0), db.def(c).num(1)) };
                match f {
                    Sfx::Lullabot => s.board[i].buff(0, k),
                    Sfx::EarthsongShaman if own => {
                        let have = s.board[i].kw;
                        let reps = 1 + BONUS_KEYWORDS.iter().filter(|&&b| have & b != 0).count() as i32;
                        let me = s.board[i].eid;
                        for j in 0..s.board.len() {
                            if s.board[j].eid != me {
                                self.play_gems(s, j, k * reps, 0);
                            }
                        }
                    }
                    Sfx::RedtuskThornraiser => {
                        for _ in 0..k {
                            gifts.push(self.token("BG20_GEM_Reborn"));
                        }
                    }
                    Sfx::LoyalMobster if own => {
                        self.out.push(ToPartner::Gems(k, 1 + s.fx.gem_atk, 1 + s.fx.gem_hp));
                    }
                    Sfx::EclecticMusician if own => {
                        self.tea_set(s, a, h);
                        // assumption: improves by its own base numbers
                        s.board[i].sd[0] += db.def(c).num(0);
                        s.board[i].sd[1] += db.def(c).num(1);
                    }
                    Sfx::ApprenticeOfSefin if own => {
                        s.board[i].buff(a, h);
                        for _ in 0..k {
                            let have = s.board[i].kw;
                            let missing: Vec<u32> = BONUS_KEYWORDS.iter().copied().filter(|&x| have & x == 0).collect();
                            if let Some(&x) = self.rng.pick(&missing) {
                                s.board[i].kw |= x;
                                self.kw_gained(s, 1);
                            }
                        }
                    }
                    Sfx::YoungMurkEye if own => {
                        for _ in 0..k {
                            let Some(me) = s.board.get(i).map(|m| m.eid) else { break };
                            let Some(p) = s.board.iter().position(|m| m.eid == me) else { break };
                            let adj: Vec<u32> = [p.wrapping_sub(1), p + 1].iter()
                                .filter_map(|&j| s.board.get(j)).filter(|m| m.has(kw::BATTLECRY)).map(|m| m.eid).collect();
                            for e in adj {
                                if let Some(q) = s.board.iter().position(|m| m.eid == e) {
                                    self.battlecry(s, q);
                                }
                            }
                        }
                    }
                    Sfx::BloodfinScholar if own => {
                        let me = s.board[i].eid;
                        if let Some(h) = s.hand.iter().position(|m| self.is_spell(m.card)) {
                            let sp = s.hand[h].card;
                            for _ in 0..k {
                                let Some(p) = s.board.iter().position(|m| m.eid == me) else { break };
                                let mut ts = Vec::new();
                                self.spell_targets(s, sp, false, &mut ts);
                                let t = if ts.contains(&(p as u8)) { Some(p as u8) } else { ts.first().copied() };
                                if let Some(t) = t {
                                    self.cast(s, sp, t);
                                }
                            }
                        }
                    }
                    Sfx::NetherDrake if own => {
                        for x in s.board.iter_mut() {
                            if db.def(x.card).races & race::DRAGON != 0 {
                                x.buff(a, h);
                            }
                        }
                        // measured: 2/1 → 6/3 → 10/5 in steps of the base numbers
                        let d = db.def(c);
                        s.board[i].sd[0] += d.num(0);
                        s.board[i].sd[1] += d.num(1);
                    }
                    Sfx::FutureFighter if own => {
                        s.fx.bc_disc[0] += a;
                        if k == 2 {
                            s.fx.bc_disc[1] += a;
                        }
                    }
                    Sfx::IgnitionSpecialist => {
                        for _ in 0..2 * k {
                            if let Some(sp) = self.pool.random_spell(db, self.rng, s.tier, |_| true) {
                                gifts.push(self.fresh(sp));
                            }
                        }
                    }
                    Sfx::TwilightTraverser => {
                        for _ in 0..k {
                            let id = *self.rng.pick(&crate::effects::CHROMADRAKES).unwrap();
                            gifts.push(self.token(id));
                        }
                    }
                    Sfx::FelfireConjurer if own => {
                        s.fx.spell_atk += a;
                        s.fx.spell_hp += h;
                    }
                    Sfx::Tichondrius if own => {
                        // assumption: "improve" = +1/+1 (golden +2/+2)
                        s.board[i].sd[0] += k;
                        s.board[i].sd[1] += k;
                    }
                    Sfx::ProtoWhelp => s.board[i].buff(a, h),
                    Sfx::Sylvar => {
                        for _ in 0..(1 + goldens) {
                            if i > 0 { s.board[i - 1].buff(a, 0); }
                            if i + 1 < s.board.len() { s.board[i + 1].buff(a, 0); }
                        }
                    }
                    Sfx::Dracthyr => self.out.push(ToPartner::Atk(k)),
                    Sfx::SupportSystem => self.out.push(ToPartner::Shield(k)),
                    Sfx::TsunamiSurfer => {
                        for _ in 0..k {
                            let id = *self.rng.pick(&["BG37_891", "BG37_892", "BG37_893", "BG37_890"]).unwrap();
                            let t = self.token(id);
                            gifts.push(t);
                        }
                    }
                    Sfx::WaveWatcher if own => {
                        let have = s.board.iter().fold(0u32, |x, m| x | m.kw);
                        let reps = k * (1 + BONUS_KEYWORDS.iter().filter(|&&b| have & b != 0).count() as i32);
                        for x in s.board.iter_mut() {
                            if db.def(x.card).races & race::ELEMENTAL != 0 {
                                x.buff(a * reps, h * reps);
                            }
                        }
                    }
                    Sfx::FlamingEnforcer if own => {
                        let n = shop_minion_count(db, s);
                        let best = (0..n).max_by_key(|&j| db.def(s.shop[j]).hp + s.shop_buff.get(j).map_or(0, |b| b.1));
                        if let Some(j) = best {
                            let x = self.take_shop(s, j);
                            s.board[i].buff(x.atk * k, x.hp * k);
                            self.pool.put_back(db, x.card);
                        }
                    }
                    Sfx::BottomFeeder => {
                        for _ in 0..k {
                            if let Some(c) = self.random_card(1, |_| true) {
                                let x = self.bought(s, c);
                                gifts.push(x);
                            }
                            if let Some(c) = self.random_card(1, |_| true) {
                                let x = self.bought(s, c);
                                self.out.push(ToPartner::Card(x));
                            }
                        }
                    }
                    Sfx::Cannoneer if own && s.board[i].sd[3] == 0 && s.board[i].atk >= a => {
                        s.board[i].sd[3] = 1;
                        s.fx.extra_gold += h;
                    }
                    _ => {}
                }
            }
        }
        // Echoing Roar / Dragonstorm
        if i >= s.board.len() {
            // a card gained above completed a triple that took board minions
            return;
        }
        let m = &mut s.board[i];
        let (mut a, mut h) = (0, 0);
        for x in &m.attached {
            if let Attached::Grow { a: da, h: dh } = x {
                a += da;
                h += dh;
            }
        }
        m.buff(a, h);
    }

    /// Start of the seat's recruit turn, after gold is set.
    pub fn start_of_turn(&mut self, s: &mut Seat) {
        let db = self.db;
        s.fx.team_passed = false;
        s.fx.free_passes = count_fx(db, &s.board, Sfx::Cho);
        let accord = count_fx(db, &s.board, Sfx::AccordOTron);
        let pal = count_fx(db, &s.board, Sfx::PlunderPal);
        s.gold += accord + pal;
        if pal > 0 {
            self.out.push(ToPartner::Gold(pal));
        }
        s.fx.tomb = [0; 4];
        // Spellcraft: Well Wisher's spell for this turn
        let wishes: Vec<bool> = s.board.iter().filter(|m| db.def(m.card).sfx == Sfx::WellWisher).map(|m| m.golden).collect();
        for g in wishes {
            if s.hand.len() < HAND_MAX {
                let x = self.token(if g { "BGDUO_120_Gt" } else { "BGDUO_120t" });
                self.give(s, x);
            }
        }
        s.fx.extra_bc = 0;
        s.fx.spells_turn = 0;
        s.fx.gold_turn = 0;
        // Lockboxes count down; at 0 they open into a random Golden minion with a type
        for h in 0..s.hand.len() {
            if db.def(s.hand[h].card).spell != crate::spells::Sp::Lockbox {
                continue;
            }
            s.hand[h].sd[0] -= 1;
            if s.hand[h].sd[0] <= 0 {
                self.open_lockbox(s, h);
            }
        }
        // Hostile Haggler: two random Tavern cards cost less
        s.shop_disc.resize(s.shop.len(), 0);
        let hag: Vec<i32> = s.board.iter().filter(|m| db.def(m.card).sfx == Sfx::HostileHaggler).map(|m| m.sd[0]).collect();
        for d in hag {
            let mut idx: Vec<usize> = (0..s.shop.len()).collect();
            for _ in 0..2 {
                if idx.is_empty() {
                    break;
                }
                let j = idx.swap_remove(self.rng.below(idx.len()));
                s.shop_disc[j] += d;
            }
        }
        // "improves each turn" (wherever they are); per-turn counters reset
        for m in s.board.iter_mut().chain(s.hand.iter_mut()) {
            match db.def(m.card).sfx {
                Sfx::Ossifier => m.sd[0] = db.def(m.card).num(0),
                Sfx::Skulker | Sfx::Scaretaker | Sfx::CunningChameleon | Sfx::DarkDazzler
                | Sfx::ScaledSovereign | Sfx::EfficientEngineer | Sfx::Squirky | Sfx::CrookedBanker
                | Sfx::MangledBandit | Sfx::DauntlessAdventurer | Sfx::BrainRotter | Sfx::AbyssalEnvoy
                | Sfx::MindbendingRecruiter | Sfx::ShamblingShadowfiend | Sfx::FacelessNecromancer
                | Sfx::VoidpriestCloner | Sfx::DecoyConjurer | Sfx::TempleKeeper => m.sd[3] = 0,
                Sfx::Malchezaar => m.sd[0] = db.def(m.card).num(0),
                Sfx::PatientScout => m.sd[0] = (m.sd[0] + 1).min(MAX_TIER as i32),
                Sfx::Stormer => m.sd[0] += 1,
                _ => {}
            }
        }
    }

    /// Magnetize hand card `m` onto board minion `pos`: stats and keywords merge; the
    /// magnet's own effects ride along. The magnet card itself goes back to the pool.
    pub fn magnetize(&mut self, s: &mut Seat, m: Minion, pos: usize) {
        let d = self.db.def(m.card);
        let host = &mut s.board[pos];
        host.buff(m.atk, m.hp);
        host.kw |= m.kw & !kw::MAGNETIC;
        if d.sfx != Sfx::None || d.kw & kw::DEATHRATTLE != 0 {
            host.attached.push(Attached::Magnet { card: m.card, dr: d.kw & kw::DEATHRATTLE != 0 });
        }
        host.attached.extend(m.attached);
        self.pool.put_back(self.db, m.card);
        self.tw_magnetized(s, pos, m.card);
        self.mech_played(s, pos);
        // "after you Magnetize": Junk Jouster, Hammer Hero improves
        let db = self.db;
        let mut all = (0, 0);
        for (i, c) in holders(db, &s.board, Sfx::JunkJouster) {
            let k = if db.def(c).is_golden() && c != s.board[i].card { 2 } else { 1 };
            let own = c == s.board[i].card;
            let (a, h) = if own { (s.board[i].sd[0], s.board[i].sd[1]) } else { (db.def(c).num(0) * k, db.def(c).num(1) * k) };
            all.0 += a;
            all.1 += h;
        }
        for x in s.board.iter_mut() {
            x.buff(all.0, all.1);
            if db.def(x.card).sfx == Sfx::HammerHero {
                let d = db.def(x.card);
                x.sd[0] += d.num(0);
                x.sd[1] += d.num(1);
            }
        }
        self.check_missions(s);
    }

    /// Can hand minion `m` magnetize onto `host`?
    pub fn can_magnetize(&self, m: &Minion, host: &Minion) -> bool {
        if !m.has(kw::MAGNETIC) {
            return false;
        }
        let r = self.db.def(host.card).races;
        let undead_ok = self.db.def(m.card).id.starts_with("BG_DEEP_015");
        r & race::MECH != 0 || (undead_ok && r & race::UNDEAD != 0)
    }
}

/// How many times Battlecries trigger: 2 with Brann Bronzebeard, 3 with a golden one
/// (they don't add up).
pub fn brann(db: &CardDb, board: &[Minion]) -> i32 {
    board.iter().filter(|m| db.def(m.card).sfx == Sfx::Brann).map(|m| 1 + gold_k(m)).max().unwrap_or(1)
}

/// How many times end of turn effects trigger (Drakkari Enchanter; they don't add up).
pub fn drakkari(db: &CardDb, board: &[Minion]) -> i32 {
    board.iter().filter(|m| db.def(m.card).sfx == Sfx::DrakkariEnchanter).map(|m| 1 + gold_k(m)).max().unwrap_or(1)
}

/// How many times spells on friendly minions cast (Balinda Stonehearth; don't add up).
pub fn balinda(db: &CardDb, board: &[Minion]) -> i32 {
    board.iter().filter(|m| db.def(m.card).sfx == Sfx::Balinda).map(|m| 1 + gold_k(m)).max().unwrap_or(1)
}

/// A team Pass happened: each seat's Passengers trigger on the team's first Pass of a turn.
pub fn team_passed(db: &CardDb, s: &mut Seat, rng: &mut crate::rng::Rng) {
    s.fx.team_passes += 1;
    // Mantid King: a random one of Venomous / Taunt / Divine Shield it lacks, until next
    // turn (golden: kept; its text has no "until next turn")
    for m in s.board.iter_mut().filter(|m| db.def(m.card).sfx == Sfx::MantidKing) {
        let missing: Vec<u32> = [kw::VENOMOUS, kw::TAUNT, kw::DIVINE_SHIELD].into_iter().filter(|&x| m.kw & x == 0).collect();
        if let Some(&x) = rng.pick(&missing) {
            m.kw |= x;
            if !m.golden {
                m.temp |= x;
            }
        }
    }
    if s.fx.team_passed {
        return;
    }
    s.fx.team_passed = true;
    for (i, c) in holders(db, &s.board, Sfx::Passenger) {
        let k = if db.def(c).is_golden() { 2 } else { 1 };
        s.board[i].buff(k, 2 * k);
    }
}

/// A Passed minion's own "after this is Passed" (Puddle Prancer).
pub fn on_passed(db: &CardDb, m: &mut Minion) {
    if db.def(m.card).sfx == Sfx::Prancer {
        let k = gold_k(m);
        m.buff(4 * k, 4 * k);
    }
}

fn shop_minion_count(db: &CardDb, s: &Seat) -> usize {
    crate::spells::shop_minions(db, s)
}

/// "Minions in the Tavern have +A/+H this game": future Tavern minions and the current ones.
pub fn tavern_bonus(db: &CardDb, s: &mut Seat, a: i32, h: i32) {
    s.fx.tavern_atk += a;
    s.fx.tavern_hp += h;
    s.shop_buff.resize(s.shop.len(), (0, 0));
    for j in 0..shop_minion_count(db, s) {
        s.shop_buff[j].0 += a;
        s.shop_buff[j].1 += h;
    }
}

/// The seat's hero took `n` damage (shop or combat, rewound or not): the game count
/// (Pain Promoter, wherever it is) and Tichondrius.
pub fn hero_damaged(db: &CardDb, s: &mut Seat, n: i32) {
    if n <= 0 {
        return;
    }
    s.fx.damage_taken += n;
    for m in s.board.iter_mut().chain(s.hand.iter_mut()) {
        if db.def(m.card).sfx == Sfx::PainPromoter {
            let (a, h) = (m.sd[0], m.sd[1]);
            m.buff(a * n, h * n);
        }
    }
    let tich: Vec<(i32, i32)> = s.board.iter().filter(|m| db.def(m.card).sfx == Sfx::Tichondrius)
        .map(|m| (m.sd[0], m.sd[1])).collect();
    for (a, h) in tich {
        for m in s.board.iter_mut() {
            if db.def(m.card).races & race::DEMON != 0 {
                m.buff(a, h);
            }
        }
    }
}

/// The teammate sold a minion with stats `a`/`h` (Dark Dazzler, `sd[0]` times per turn).
pub fn partner_sold(db: &CardDb, s: &mut Seat, a: i32, h: i32) {
    for m in s.board.iter_mut() {
        if db.def(m.card).sfx == Sfx::DarkDazzler && m.sd[3] < m.sd[0] {
            m.sd[3] += 1;
            m.buff(a, h);
        }
    }
}

impl ShopCtx<'_> {
    /// Shop-phase damage to this seat's hero (Wrath Weaver, Dream Inquisitor, Imposing
    /// Percussionist, Malchezaar, Hasty Excavation). Soul Rewinder / Ashen Corruptor rewind
    /// it (assumption: they only rewind shop damage).
    pub fn hurt(&mut self, s: &mut Seat, n: i32) {
        if n <= 0 {
            return;
        }
        let db = self.db;
        let mut rewound = false;
        for i in 0..s.board.len() {
            match db.def(s.board[i].card).sfx {
                Sfx::SoulRewinder => {
                    rewound = true;
                    let h = db.def(s.board[i].card).num(2);
                    s.board[i].buff(0, h);
                }
                Sfx::AshenCorruptor => {
                    rewound = true;
                    let (a, h) = (s.board[i].sd[0], s.board[i].sd[1]);
                    s.shop_buff.resize(s.shop.len(), (0, 0));
                    for j in 0..shop_minion_count(db, s) {
                        s.shop_buff[j].0 += a;
                        s.shop_buff[j].1 += h;
                    }
                }
                _ => {}
            }
        }
        if !rewound {
            s.fx.hero_dmg += n;
        }
        hero_damaged(db, s, n);
    }

    /// Fodders arrive with a Refresh: each feeds itself (2/2 plus Tavern bonuses) to a
    /// random friendly Demon and the slot refills (measured: Laboratory Assistant 3/4 → 5/6,
    /// 2026-12-17 A. F. Kay game; only player Refreshes bring them). With no Demon it
    /// stays in the Tavern as a 2/2 Demon to buy.
    pub fn feed_fodder(&mut self, s: &mut Seat, n: u8) {
        let db = self.db;
        let f = db.id("BG35_150t");
        for _ in 0..n {
            let (a, h) = self.tavern_buff(s, f);
            let demons: Vec<usize> = (0..s.board.len()).filter(|&j| db.def(s.board[j].card).races & race::DEMON != 0).collect();
            if let Some(&j) = self.rng.pick(&demons) {
                s.board[j].buff(db.def(f).atk + a, db.def(f).hp + h);
            } else {
                let at = shop_minion_count(db, s);
                s.shop.insert(at, f);
                s.shop_buff.insert(at, (a, h));
                if at <= s.shop_disc.len() {
                    s.shop_disc.insert(at, 0);
                }
            }
        }
    }

    /// After a Tavern spell: Dream Inquisitor, Batty Terrorguard.
    pub fn demon_after_spell(&mut self, s: &mut Seat) {
        let db = self.db;
        // Wizened Captain
        let cap: Vec<(i32, i32, i32)> = s.board.iter().filter(|m| db.def(m.card).sfx == Sfx::WizenedCaptain)
            .map(|m| (m.sd[0], m.sd[1], gold_k(m))).collect();
        for (a, h, k) in cap {
            for x in s.board.iter_mut() {
                if db.def(x.card).races & race::PIRATE != 0 {
                    x.buff(a * k, h * k);
                }
            }
        }
        // Timecap'n Hooktail (the card's normal text: Attack only)
        let hook: i32 = s.board.iter().filter(|m| db.def(m.card).sfx == Sfx::Hooktail).map(|m| m.sd[0] * gold_k(m)).sum();
        if hook > 0 {
            for m in s.board.iter_mut() {
                m.buff(hook, 0);
            }
        }
        let inq: Vec<(i32, i32, i32)> = s.board.iter().filter(|m| db.def(m.card).sfx == Sfx::DreamInquisitor)
            .map(|m| (m.sd[0], m.sd[1], gold_k(m))).collect();
        for (a, h, k) in inq {
            for _ in 0..k {
                self.hurt(s, 1);
                for m in s.board.iter_mut() {
                    if db.def(m.card).races & race::DEMON != 0 {
                        m.buff(a, h);
                    }
                }
            }
        }
        let bats: Vec<(u32, i32)> = s.board.iter().filter(|m| db.def(m.card).sfx == Sfx::BattyTerrorguard)
            .map(|m| (m.eid, gold_k(m))).collect();
        for (eid, k) in bats {
            let demons: Vec<usize> = (0..s.board.len())
                .filter(|&j| s.board[j].eid != eid && db.def(s.board[j].card).races & race::DEMON != 0).collect();
            let n = shop_minion_count(db, s);
            if demons.is_empty() || n == 0 {
                continue;
            }
            let j = demons[self.rng.below(demons.len())];
            s.shop_buff.resize(s.shop.len(), (0, 0));
            let pick = self.rng.below(n);
            let m = self.take_shop(s, pick);
            self.pool.put_back(db, m.card);
            s.board[j].buff(k * m.atk, k * m.hp);
        }
    }

    /// After this seat sold a minion: Twisted Wrathguard.
    pub fn after_sell(&mut self, s: &mut Seat) {
        let db = self.db;
        for m in &s.board {
            if db.def(m.card).sfx == Sfx::TwistedWrathguard {
                s.fx.fodder[0] += gold_k(m) as u8;
            }
        }
    }

    /// Malchezaar with Refreshes left that cost Health this turn (board index).
    pub fn malchezaar(&self, s: &Seat) -> Option<usize> {
        s.board.iter().position(|m| self.db.def(m.card).sfx == Sfx::Malchezaar && m.sd[0] > 0)
    }
}

impl ShopCtx<'_> {
    /// A card was played (a minion, or a Tavern spell cast from the hand): Primitive
    /// Painter, Gorloc Gardener (minions only). `me`: the minion played, if any.
    pub fn card_played(&mut self, s: &mut Seat, card: CardId, me: Option<u32>) {
        self.mj_card_played(s, card, me);
        self.dg_card_played(s, me);
        self.sc_card_played(s, me);
        self.qs_card_played(s, card, me);
        self.tk_card_played(s, card, me);
        self.bd_card_played(s, card, me);
        let db = self.db;
        // Fire-forged Evoker: improves permanently after you cast a Tavern spell (by its
        // numbers: +2/+2, golden +4/+4; measured in the logs: 2 -> 4 -> 6)
        if me.is_none() && db.def(card).ctype == crate::cards::CardType::Spell && !db.def(card).id.starts_with("BG20_GEM") {
            for x in s.board.iter_mut().filter(|x| db.def(x.card).fx == crate::effects::Fx::FireForgedEvoker) {
                let d = db.def(x.card);
                x.sd[0] += d.num(0);
                x.sd[1] += d.num(1);
            }
        }
        let tier = db.def(card).tier as i32;
        let paint: Vec<(i32, i32)> = if tier < 1 { Vec::new() } else { s.board.iter()
            .filter(|m| Some(m.eid) != me && db.def(m.card).sfx == Sfx::PrimitivePainter && tier <= db.def(m.card).num(2).max(1))
            .map(|m| (m.sd[0], m.sd[1])).collect() };
        for (a, h) in paint {
            for x in s.board.iter_mut() {
                if db.def(x.card).races & race::MURLOC != 0 {
                    x.buff(a, h);
                }
            }
        }
        if me.is_none() {
            return;
        }
        let mut spells = 0;
        for m in s.board.iter_mut() {
            if Some(m.eid) != me && db.def(m.card).sfx == Sfx::GorlocGardener {
                m.sd[0] -= 1;
                if m.sd[0] <= 0 {
                    m.sd[0] = m.sd[1].max(1);
                    spells += gold_k(m);
                }
            }
        }
        for _ in 0..spells {
            let t = db.def(db.id("BG37_022")).num(2).clamp(1, 6) as u8;
            if let Some(sp) = self.pool.random_spell(db, self.rng, t, |x| x.tier == t) {
                let x = self.fresh(sp);
                self.give(s, x);
            }
        }
    }

    /// A spell was cast on Murloc `eid`: Shamanic Tidecaller.
    pub fn spell_on_murloc(&mut self, s: &mut Seat) {
        let db = self.db;
        let tide: Vec<(i32, i32)> = s.board.iter().filter(|m| db.def(m.card).sfx == Sfx::ShamanicTidecaller)
            .map(|m| (m.sd[0], m.sd[1])).collect();
        for (a, h) in tide {
            for x in s.board.iter_mut().chain(s.hand.iter_mut()) {
                if db.def(x.card).races & race::MURLOC != 0 {
                    x.buff(a, h);
                }
            }
        }
    }
}

impl ShopCtx<'_> {
    /// Get a Lockbox, or make the one in the hand open `n` turns sooner.
    pub fn lockbox(&mut self, s: &mut Seat, n: i32) {
        let db = self.db;
        if let Some(h) = s.hand.iter().position(|m| db.def(m.card).spell == crate::spells::Sp::Lockbox) {
            s.hand[h].sd[0] -= n;
            if s.hand[h].sd[0] <= 0 {
                self.open_lockbox(s, h);
            }
        } else {
            self.get_fresh(s, "BG36_520t");
        }
    }

    /// Lockbox at hand index `h` opens: a random Golden minion with a type (your tier or
    /// lower; assumption).
    fn open_lockbox(&mut self, s: &mut Seat, h: usize) {
        let db = self.db;
        s.hand.remove(h);
        if let Some(c) = self.random_card(s.tier, |d| d.races != 0 && d.golden.is_some()) {
            let x = self.fresh(db.def(c).golden.unwrap());
            s.hand.insert(h, x);
            self.card_added(s);
        }
    }

    /// A Tavern card was bought for `cost` Gold: Freedom Fighter.
    /// A card was bought: Obsessive Artisan's mission.
    pub fn artisan(&mut self, s: &mut Seat) {
        let db = self.db;
        let mut done = 0;
        for m in s.board.iter_mut().filter(|m| db.def(m.card).sfx == Sfx::ObsessiveArtisan && m.sd[3] == 0) {
            m.sd[0] -= 1;
            if m.sd[0] <= 0 {
                m.sd[0] = 0;
                m.sd[3] = 1;
                done += gold_k(m);
            }
        }
        for _ in 0..done {
            if s.discover.is_empty() {
                s.discover = self.pool.draw_distinct(self.rng, 4, 3);
            } else if s.fx.more_discovers[0] == 0 {
                s.fx.more_discovers[0] = 4;
            } else {
                s.fx.more_discovers[1] = 4;
            }
        }
    }

    pub fn bought_for(&mut self, s: &mut Seat, cost: i32) {
        if cost > 2 {
            return;
        }
        let db = self.db;
        let ff: Vec<(i32, i32, i32)> = s.board.iter().filter(|m| db.def(m.card).sfx == Sfx::FreedomFighter)
            .map(|m| (m.sd[0], m.sd[1], gold_k(m))).collect();
        for (a, h, k) in ff {
            for x in s.board.iter_mut() {
                if db.def(x.card).races & race::PIRATE != 0 {
                    x.buff(a * k, h * k);
                }
            }
        }
    }

    /// Extra casts of Bounties (Proud Privateer: +1, golden +2; assumption: the best one
    /// counts, they don't add up).
    pub fn privateer(&self, s: &Seat) -> i32 {
        s.board.iter().filter(|m| self.db.def(m.card).sfx == Sfx::ProudPrivateer).map(gold_k).max().unwrap_or(0)
    }

    /// After you Discover a card: Hooktusk.
    pub fn discovered(&mut self, s: &mut Seat) {
        let db = self.db;
        let hk: Vec<(u32, i32, i32)> = s.board.iter().filter(|m| db.def(m.card).sfx == Sfx::Hooktusk)
            .map(|m| (m.eid, m.sd[0], m.sd[1])).collect();
        for (e, a, h) in hk {
            for x in s.board.iter_mut() {
                if x.eid != e && db.def(x.card).races & race::PIRATE != 0 {
                    x.buff(a, h);
                }
            }
        }
    }
}

impl ShopCtx<'_> {
    /// Play `n` Blood Gems on board minion `i` in the shop (+1/+1 each plus the seat's
    /// bonus); Geomagus Roogug passes them on (`depth` caps chains).
    pub fn play_gems(&mut self, s: &mut Seat, i: usize, n: i32, depth: u8) {
        if n <= 0 || i >= s.board.len() {
            return;
        }
        let (a, h) = (1 + s.fx.gem_atk, 1 + s.fx.gem_hp);
        s.board[i].buff(a * n, h * n);
        self.mj_gem_played(s, i);
        let m = &s.board[i];
        if self.db.def(m.card).fx == crate::effects::Fx::GeomagusRoogug && depth < 4 {
            let (eid, k) = (m.eid, gold_k(m));
            for _ in 0..n {
                let others: Vec<usize> = (0..s.board.len()).filter(|&j| s.board[j].eid != eid).collect();
                let Some(&j) = self.rng.pick(&others) else { break };
                self.play_gems(s, j, k, depth + 1);
            }
        }
    }
}

impl ShopCtx<'_> {
    /// Get a Growing Ooze: +{0}/+{1} (2/1) when discarded, improved by each Ooze discarded
    /// before (assumption: by its base numbers).
    pub fn give_ooze(&mut self, s: &mut Seat) {
        let mut x = self.token("BG36_305");
        let n = 1 + s.fx.oozes;
        x.sd[0] *= n;
        x.sd[1] *= n;
        self.give(s, x);
    }

    /// Discard hand card `h`: Growing Ooze, Ghur'sha, K'Thir, Aph'lass, Tainted Tormentor,
    /// Voidpriest Cloner. The card goes back to the pool.
    pub fn discard(&mut self, s: &mut Seat, h: usize) {
        let db = self.db;
        let x = s.hand.remove(h);
        s.fx.discards += 1;
        self.tk_discarded(s);
        if x.card == db.id("BG36_305") {
            let (a, b) = (x.sd[0], x.sd[1]);
            for m in s.board.iter_mut() {
                m.buff(a, b);
            }
            s.fx.deity.0 += a;
            s.fx.deity.1 += b;
            s.fx.oozes += 1;
        }
        let mut deity = (0, 0);
        let mut others: Vec<(u32, i32, i32)> = Vec::new();
        let mut clones = 0;
        for m in s.board.iter_mut() {
            let k = gold_k(m);
            match db.def(m.card).sfx {
                Sfx::Ghursha => others.push((m.eid, m.sd[0], m.sd[1])),
                Sfx::KThir => {
                    let (a, b) = (m.sd[0], m.sd[1]);
                    m.buff(a, b);
                    deity.0 += a;
                    deity.1 += b;
                }
                Sfx::Aphlass => {
                    deity.0 += m.sd[0];
                    deity.1 += m.sd[1];
                    let d = db.def(m.card);
                    m.sd[0] += d.num(0);
                    m.sd[1] += d.num(1);
                }
                Sfx::VoidpriestCloner if m.sd[3] < m.sd[0].max(1) => {
                    m.sd[3] += 1;
                    clones += 1;
                }
                _ => {}
            }
            if db.def(m.card).sfx == Sfx::TaintedTormentor {
                m.sd[0] += k;
            }
        }
        for m in s.hand.iter_mut() {
            if db.def(m.card).sfx == Sfx::TaintedTormentor {
                let k = gold_k(m);
                m.sd[0] += k;
            }
        }
        for (e, a, b) in others {
            for m in s.board.iter_mut() {
                if m.eid != e {
                    m.buff(a, b);
                }
            }
        }
        s.fx.deity.0 += deity.0;
        s.fx.deity.1 += deity.1;
        if clones > 0 && self.duos && !db.def(x.card).id.contains("Giant") {
            for _ in 0..clones {
                let c = self.fresh(x.card);
                self.out.push(ToPartner::Pass(c));
            }
        }
        self.tw_discarded(s, &x);
        self.pool.put_back(db, x.card);
    }

    /// A linked card (Wandering Willbreaker, Faceless Operative) was played or Passed:
    /// after `keep` of its group, the others are discarded.
    pub fn linked_used(&mut self, s: &mut Seat, m: &Minion) {
        let Some(group) = m.attached.iter().find_map(|a| match a { Attached::Linked { group, .. } => Some(*group), _ => None }) else { return };
        let mut done = false;
        for x in s.hand.iter_mut() {
            for a in x.attached.iter_mut() {
                if let Attached::Linked { group: g, keep } = a {
                    if *g == group {
                        *keep = keep.saturating_sub(1);
                        done |= *keep == 0;
                    }
                }
            }
        }
        if !done {
            return;
        }
        while let Some(h) = s.hand.iter().position(|x| x.attached.iter().any(|a| matches!(a, Attached::Linked { group: g, .. } if *g == group))) {
            self.discard(s, h);
        }
    }
}
