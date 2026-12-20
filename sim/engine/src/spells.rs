//! Tavern spells: the shop's spell slot, buying at the card's cost, casting from the hand.
//!
//! Shop structure (measured from the user's logs, 199 shops): the minion slots plus one
//! spell slot. Spell copies per tier 5/7/9/11/9/7 (docs/coach/rules.md). A spell with a
//! tribe tag (BACON_SUBSET_*) only appears when that tribe is in the lobby, like minions.
//!
//! A spell in the hand is a `Minion` entry whose card is a spell (0/0). It is cast with
//! `Action::Play(hand, t)`: `t` is the target's board index, a Tavern index (Portal in a
//! Fountain), a mode (Time Management: 0 = now, 1 = next turn) or `BOARD_MAX` for Forest's
//! Bounty's "all minions" mode; untargeted spells use 0. A cast spell goes back to the pool.
//!
//! Assumptions (my judgement; check against logs when a game shows them):
//! - The spell slot offers tier ≤ your Tavern tier; a Refresh redraws it too.
//! - Discover / "get a random" effects without a tier use your Tavern tier and lower.
//! - "Until next turn" keywords (Invocations) last through the next combat, then go.
//! - Gem Confiscation: +3/+3 (Blood Gems aren't tracked, so nothing is stolen).
//! - Misplaced Tea Set: one random minion per type; an "All" minion counts for every type.
//! - Casting spells "on" a minion triggers Ossifier / Gatekeeper Amalgam; Activate effects
//!   that cast Unholy Ritual count as casts.
//!
//! Spellcraft: only Well Wisher's Well Wishes (given at the start of the turn, gone at its end).
//!
//! Not modelled (left out of the pool): Spitescale Special (Spellcraft), Weapons Forge
//! (Pointy Arrows), the tier 7 spells; Search Through Time's lock; Corrupted Coin's discard.

use crate::cards::{kw, race, CardId, CardType};
use crate::effects::BONUS_KEYWORDS;
use crate::minion::{Attached, Minion};
use crate::shop::{Seat, ShopCtx, BOARD_MAX, HAND_MAX, MAX_TIER};
use crate::shopfx::{most_common_tribe, Sfx, ToPartner};

/// Spell copies in the pool by tier.
pub const SPELL_COPIES: [u32; 6] = [5, 7, 9, 11, 9, 7];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sp {
    /// Not a spell, or not modelled.
    Unmodelled,
    // tier 1
    NewSprout, Lasso, Fortify, RecruitTrainee, Coin, Banana, ThemApples,
    // tier 2
    ChefsChoice, HastyExcavation, InvEarth, LeafThrough, MightOfStormwind, SearchThroughTime,
    StrikeOil, WinnersBread,
    // tier 3
    CarefulInvestment, EchoingRoar, FriendlyBounty, HealthyBounty, HostileBounty, InvFire,
    Overconfidence, PlanarTelescope, PortalFountain, RepairJob, RobustEvolution, SeafoodStew,
    SelfishBounty, ShinyRing, StaffOfEnrichment, TimeManagement, TrickyTrousers, UnholyRitual,
    WealthyBounty,
    // tier 4
    ArcaneAbsorption, CloningConch, DeepwaterClan, DefendersRites, EasterlyWinds, EonarsFavor,
    GemConfiscation, GoldrinnsBlessing, InvAir, MethodicalMadness, MisplacedTeaSet,
    NaturalBlessing, Sanctify, ShiftingTide, TemperatureShift, TombTurning, TumultuousGrowth,
    // tier 5
    ArmorStash, BargainBundle, BroodOfNozdormu, CommandTheElements, ContractedCorpse,
    CorruptedCoin, CorruptedCupcakes, ForestsBounty, GoldenTouch, HiredHeadhunter, InvWater,
    PortalCrystal, QueensCommand, SaloonsFinest, UpperHand, WaveOfGold,
    // tier 6
    AzeriteEmpowerment, Dragonstorm, PerfectVision,
    // not in the pool
    BigBrannPlay, Lockbox,
    /// Well Wisher's Spellcraft: Pass a non-Golden friendly minion (not a Well Wisher).
    WellWishes,
    /// Discover a minion from one Tier higher (Free Travel Winner's reward).
    TripleReward,
    /// Blood Gems (not Tavern spells): +1/+1 plus the seat's Blood Gem bonus; the variants
    /// also give a Quilboar Taunt / Reborn / Divine Shield.
    BloodGem, GemTaunt, GemReborn, GemShield,
    /// Spellcraft of Timewarped Archer (+{0} Attack) and Commander (+{0}/+{1} per Naga).
    TwEelectrify, TwShoal,
    /// Spellcraft of Timewarped Glowscale (Divine Shield) and Summoner (the Tavern turns into
    /// the target's type).
    TwCrown, TwSummoning,
    /// Evolving Tavern (from Timewarped Evolving Tavern): Tavern cards one Tier higher.
    EvolvingTavern,
    /// Tier 7 spells (only from effects), and pool spells with `EBG_` ids (see `morefx`).
    SacredGift, SharingIsCaring, HallowedRitual, MenagerieTableware, SpitescaleSpecial,
    WeaponsForge, PointyArrow, EyesOfEarthMother, ChannelDevourer, LostStaff, UnmaskedIdentity,
    TwRitual,
    /// Timewarped Dark Gift spells (see `darkgift`).
    TwTelescope, TwFuel, TwRite,
    // Timewarped Tavern spells (see `timewarp`)
    /// "Power of …": a second hero power (`CardDef::evolves`).
    PowerOf,
    TwEvolvingTavern, TwInvestment, TwLasso, TwNewRecruit, TwPiggyBank, TwTrainee, TwBeanstalk,
    TwArmorStash, TwChefsChoice, TwCorpse, TwEvolution, TwRatInACage, TwRevelation, TwStory,
    TwThief, TwBananas, TwGoldenizer, TwOnTheHouse, TwStrikeOil,
    /// Darkmoon Prizes (see `darkmoon`).
    Prize(crate::darkmoon::Pz),
    /// Battlecruiser Upgrades (see `starcraft`).
    BcUpgrade,
}

pub fn classify(id: &str) -> Sp {
    use Sp::*;
    match id {
        "BG33_101" => NewSprout, "BG28_512" => Lasso, "BG28_503" => Fortify,
        "BG28_504" => RecruitTrainee, "BG28_810" => Coin, "BG28_897" => Banana,
        "BG28_966" => ThemApples,
        "BG28_518" => ChefsChoice, "BG28_571" => HastyExcavation, "BG37_891" => InvEarth,
        "BG28_827" => LeafThrough, "BG35_951" => MightOfStormwind, "BG34_330" => SearchThroughTime,
        "BG28_805" => StrikeOil, "BG36_883" => WinnersBread,
        "BG28_800" => CarefulInvestment, "BG28_814" => EchoingRoar, "BG33_814" => FriendlyBounty,
        "BG33_811" => HealthyBounty, "BG33_812" => HostileBounty, "BG37_892" => InvFire,
        "BG28_884" => Overconfidence, "BG28_521" => PlanarTelescope, "BG31_243" => PortalFountain,
        "BG36_624" => RepairJob, "BG30_804" => RobustEvolution, "BG32_337" => SeafoodStew,
        "BG33_813" => SelfishBounty, "BG28_168" => ShinyRing, "BG28_886" => StaffOfEnrichment,
        "BG31_881" => TimeManagement, "BG28_520" => TrickyTrousers, "BG37_900" => UnholyRitual,
        "BG33_815" => WealthyBounty,
        "BG35_911" => ArcaneAbsorption, "BG28_601" => CloningConch, "BG35_149" => DeepwaterClan,
        "BG28_825" => DefendersRites, "BG34_444" => EasterlyWinds, "BG35_912" => EonarsFavor,
        "BG28_698" => GemConfiscation, "BG37_320" => GoldrinnsBlessing, "BG37_893" => InvAir,
        "BG36_880" => MethodicalMadness, "BG28_888" => MisplacedTeaSet, "BG28_845" => NaturalBlessing,
        "BG33_817" => Sanctify, "BG32_815" => ShiftingTide, "BG31_819" => TemperatureShift,
        "BG34_888" => TombTurning, "BG37_901" => TumultuousGrowth,
        "BG28_500" => ArmorStash, "BG31_242" => BargainBundle, "BG34_889" => BroodOfNozdormu,
        "BG37_894" => CommandTheElements, "BG28_882" => ContractedCorpse, "BG36_303" => CorruptedCoin,
        "BG28_607" => CorruptedCupcakes, "BG31_886" => ForestsBounty, "BG28_830" => GoldenTouch,
        "BG28_GIL_836" => HiredHeadhunter, "BG37_890" => InvWater, "BG31_244" => PortalCrystal,
        "BG35_922" => QueensCommand, "BG28_849" => SaloonsFinest, "BG28_573" => UpperHand,
        "BG34_990" => WaveOfGold,
        "BG28_169" => AzeriteEmpowerment, "BG37_311" => Dragonstorm, "BG28_838" => PerfectVision,
        "BGS_Treasures_030" => BigBrannPlay, "BG36_520t" => Lockbox,
        "BGDUO_120t" | "BGDUO_120_Gt" => WellWishes, "TB_BaconShop_Triples_01" => TripleReward,
        "BG20_GEM" => BloodGem, "BG20_GEM_Taunt" => GemTaunt, "BG20_GEM_Reborn" => GemReborn,
        "BG20_GEM_DivineShield" => GemShield,
        "BGS_Treasures_006" => EvolvingTavern,
        "BG28_507" => SacredGift, "BG31_889" => SharingIsCaring, "BG31_896" => HallowedRitual,
        "BG34_272" => MenagerieTableware, "BG28_606" => SpitescaleSpecial, "BG36_884" => WeaponsForge,
        "EBG_Spell_014" => PointyArrow, "EBG_Spell_017" => EyesOfEarthMother,
        "BG37_Giant_882" => TwTelescope, "BG37_Giant_885" => TwFuel, "BG37_Giant_886" => TwRite,
        "BG34_Treasure_919" => TwRitual, "EBG_Spell_032" => ChannelDevourer, "EBG_Spell_038" => LostStaff, "EBG_Spell_037" => UnmaskedIdentity,
        "BG34_Giant_212t" | "BG34_Giant_212_Gt" => TwEelectrify,
        "BG34_Giant_210t" | "BG34_Giant_210_Gt" => TwShoal,
        "BG34_Giant_035t" | "BG34_Giant_035t_G" => TwCrown,
        "BG34_Giant_324t" | "BG34_Giant_324_Gt" => TwSummoning,
        "BG34_Treasure_900" => TwEvolvingTavern, "BG34_Treasure_300" => TwInvestment,
        "BG34_Treasure_609" => TwLasso, "BG34_Treasure_917" => TwNewRecruit,
        "BG37_Giant_880" => TwPiggyBank, "BG34_Treasure_607" => TwTrainee,
        "BG34_Treasure_301" => TwBeanstalk, "BG34_Treasure_934" => TwArmorStash,
        "BG34_Treasure_940" => TwChefsChoice, "BG34_Treasure_937" => TwCorpse,
        "BG34_Treasure_933" => TwEvolution, "BG34_Treasure_905" => TwRatInACage,
        "BG34_Treasure_953" => TwRevelation, "BG37_Giant_889" => TwStory,
        "BG34_Treasure_966" => TwThief, "BG34_Treasure_912" => TwBananas,
        "BG34_Treasure_955" => TwGoldenizer, "BG34_Treasure_903" => TwOnTheHouse,
        "BG34_Treasure_932" => TwStrikeOil,
        x if crate::starcraft::upgrade_kind(x).is_some() => BcUpgrade,
        x if crate::darkmoon::classify(x).is_some() => Prize(crate::darkmoon::classify(x).unwrap()),
        x if x.starts_with("BG34_HeroPowerSpell_") || x.starts_with("BG37_HeroPowerSpell_") => PowerOf,
        _ => Unmodelled,
    }
}

/// What a spell is cast on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aim {
    Nothing,
    /// A friendly minion matching the filter.
    Board(Filter),
    /// A minion in the Tavern.
    Shop,
    /// One of `n` modes.
    Modes(u8),
    /// A friendly minion, or `BOARD_MAX` for the second mode.
    BoardOrAll,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter { Any, Typed, Race(u16), Upgradable, NotGolden, Wishable, Tier4Golden }

pub fn aim(sp: Sp) -> Aim {
    use Sp::*;
    match sp {
        Fortify | Banana | InvEarth | InvFire | InvAir | InvWater | WinnersBread | EchoingRoar
        | RepairJob | SeafoodStew | TrickyTrousers | DeepwaterClan | DefendersRites
        | GemConfiscation | ShiftingTide | PerfectVision | TumultuousGrowth
        | BloodGem | GemTaunt | GemReborn | GemShield => Aim::Board(Filter::Any),
        ChefsChoice | EonarsFavor | NaturalBlessing | TwChefsChoice => Aim::Board(Filter::Typed),
        TwEvolution | TwRatInACage | TwStory | TwEelectrify | TwShoal | TwCrown | TwSummoning => Aim::Board(Filter::Any),
        TwGoldenizer => Aim::Board(Filter::NotGolden),
        SacredGift | PointyArrow | ChannelDevourer | TwRite => Aim::Board(Filter::Any),
        LostStaff => Aim::Board(Filter::Typed),
        EyesOfEarthMother => Aim::Board(Filter::Tier4Golden),
        UnholyRitual => Aim::Board(Filter::Race(race::UNDEAD)),
        ArcaneAbsorption => Aim::Board(Filter::Race(race::ELEMENTAL)),
        MethodicalMadness | CorruptedCupcakes => Aim::Board(Filter::Race(race::DEMON)),
        RobustEvolution => Aim::Board(Filter::Upgradable),
        PortalCrystal => Aim::Board(Filter::NotGolden),
        WellWishes => Aim::Board(Filter::Wishable),
        PortalFountain => Aim::Shop,
        TimeManagement => Aim::Modes(2),
        ForestsBounty => Aim::BoardOrAll,
        Prize(p) => crate::darkmoon::aim(p),
        _ => Aim::Nothing,
    }
}

/// Spells that need a teammate.
fn needs_partner(sp: Sp) -> bool {
    matches!(sp, Sp::PortalFountain | Sp::PortalCrystal | Sp::WellWishes)
}

/// Spells cast on a friendly minion (Balinda Stonehearth casts them again).
pub fn targets_friendly(sp: Sp) -> bool {
    matches!(aim(sp), Aim::Board(_) | Aim::BoardOrAll)
}

/// Something a spell does at the start of the next recruit turn.
#[derive(Clone, Copy, Debug)]
pub enum Pending {
    /// Careful Investment.
    Gold(i32),
    /// Overconfidence: 3 Gold after a win, 1 after a tie.
    Overconfidence,
    /// Winner's Bread: +a/+h again to minion `eid` after a win.
    Bread { eid: u32, a: i32, h: i32 },
    /// Time Management's second mode: your minions +a/+h twice.
    Twice { a: i32, h: i32 },
}

#[inline]
fn is_race(db: &crate::cards::CardDb, card: CardId, r: u16) -> bool {
    db.def(card).races & r != 0
}

/// Number of minions (not spells) at the front of the shop.
pub fn shop_minions(db: &crate::cards::CardDb, s: &Seat) -> usize {
    s.shop.iter().take_while(|&&c| db.def(c).ctype == CardType::Minion).count()
}

impl ShopCtx<'_> {
    /// Is `card` a spell?
    pub fn is_spell(&self, card: CardId) -> bool {
        self.db.def(card).ctype == CardType::Spell
    }

    /// Legal targets (`Play` second index) of hand spell `card`.
    pub fn spell_targets(&self, s: &Seat, card: CardId, can_pass: bool, out: &mut Vec<u8>) {
        let db = self.db;
        let sp = db.def(card).spell;
        if needs_partner(sp) && !can_pass {
            return;
        }
        let ok = |f: Filter, m: &Minion| {
            let d = db.def(m.card);
            match f {
                Filter::Any => true,
                Filter::Typed => d.races != 0,
                Filter::Race(r) => d.races & r != 0,
                Filter::Upgradable => d.tier.clamp(1, 7) < MAX_TIER,
                Filter::NotGolden => !m.golden,
                Filter::Wishable => !m.golden && d.sfx != Sfx::WellWisher,
                Filter::Tier4Golden => !m.golden && d.tier <= 4 && d.golden.is_some(),
            }
        };
        if sp == Sp::Lockbox {
            return; // Unplayable
        }
        match aim(sp) {
            Aim::Nothing => out.push(0),
            Aim::Board(f) => out.extend((0..s.board.len()).filter(|&i| ok(f, &s.board[i])).map(|i| i as u8)),
            Aim::Shop => out.extend((0..shop_minions(db, s)).map(|i| i as u8)),
            Aim::Modes(n) => out.extend(0..n),
            Aim::BoardOrAll => {
                out.extend((0..s.board.len()).map(|i| i as u8));
                out.push(BOARD_MAX as u8);
            }
        }
    }

    /// A minion card from the pool for the hand (returns whether one was found).
    fn get_random(&mut self, s: &mut Seat, max_tier: u8, pred: impl Fn(&crate::cards::CardDef) -> bool) -> bool {
        match self.random_card(max_tier, pred) {
            Some(c) => {
                let m = self.bought(s, c);
                self.give(s, m);
                true
            }
            None => false,
        }
    }

    /// A fresh (generated) card for the hand.
    pub fn get_fresh(&mut self, s: &mut Seat, id: &str) {
        let m = self.token(id);
        self.give(s, m);
    }

    /// Start a Discover of 3 different minions (tier ≤ `max_tier`) matching `pred`.
    pub fn discover_where(&mut self, s: &mut Seat, max_tier: u8, pred: impl Fn(&crate::cards::CardDef) -> bool) {
        let db = self.db;
        let mut cands: Vec<CardId> = self.pool.by_tier[..max_tier.clamp(1, 7) as usize].iter().flatten()
            .copied().filter(|&c| self.pool.counts[c as usize] > 0 && pred(db.def(c))).collect();
        let mut offer = Vec::new();
        while offer.len() < 3 && !cands.is_empty() {
            let i = self.rng.below(cands.len());
            let c = cands.swap_remove(i);
            self.pool.counts[c as usize] -= 1;
            offer.push(c);
        }
        if s.discover.is_empty() {
            s.discover = offer;
        } else {
            for c in offer {
                self.pool.put_back(db, c);
            }
        }
    }

    /// Start a Discover of 3 different Tavern spells (your tier or lower), taken from the
    /// pool like minion Discovers.
    pub fn discover_spells(&mut self, s: &mut Seat) {
        let db = self.db;
        let mut offer: Vec<CardId> = Vec::new();
        while offer.len() < 3 {
            let taken = offer.clone();
            let Some(c) = self.pool.random_spell(db, self.rng, s.tier, |d| !taken.iter().any(|&o| db.def(o).id == d.id)) else { break };
            self.pool.counts[c as usize] -= 1;
            offer.push(c);
        }
        if s.discover.is_empty() {
            s.discover = offer;
        } else {
            for c in offer {
                self.pool.put_back(db, c);
            }
        }
    }

    fn buff_all(&self, s: &mut Seat, a: i32, h: i32) {
        for m in s.board.iter_mut() {
            m.buff(a, h);
        }
    }

    /// `n` random different friendly minions +a/+h.
    fn buff_random(&mut self, s: &mut Seat, n: usize, a: i32, h: i32) {
        let mut idx: Vec<usize> = (0..s.board.len()).collect();
        self.rng.shuffle(&mut idx);
        for &i in idx.iter().take(n) {
            s.board[i].buff(a, h);
        }
    }

    /// Give a keyword until next turn (kept if the minion already had it).
    fn temp_kw(m: &mut Minion, k: u32) {
        if m.kw & k == 0 {
            m.kw |= k;
            m.temp |= k;
        }
    }

    /// Take shop minion `i` out of the Tavern with its buffs (not yet in the hand).
    pub fn take_shop(&mut self, s: &mut Seat, i: usize) -> Minion {
        let c = s.shop.remove(i);
        let (a, h) = s.shop_buff.remove(i);
        if i < s.shop_disc.len() {
            s.shop_disc.remove(i);
        }
        let mut m = self.bought(s, c);
        m.buff(a, h);
        m
    }

    /// Stats of shop minion `i` as it would be bought.
    fn shop_stats(&self, s: &Seat, i: usize) -> (i32, i32) {
        let d = self.db.def(s.shop[i]);
        (d.atk + s.shop_buff[i].0, d.hp + s.shop_buff[i].1)
    }

    /// Cast spell `card` with target `t` (see the module doc). The card is already out of
    /// the hand; the caller returns it to the pool.
    pub fn cast(&mut self, s: &mut Seat, card: CardId, t: u8) {
        let db = self.db;
        let d = db.def(card);
        if let Some(k) = gem_keyword(d.spell) {
            // a Blood Gem from the hand: not a Tavern spell (no "after you cast" triggers)
            let ti = t as usize;
            if ti < s.board.len() {
                let e = s.board[ti].eid;
                self.play_gems(s, ti, 1, 0);
                if k != 0 {
                    if let Some(j) = s.board.iter().position(|m| m.eid == e) {
                        if db.def(s.board[j].card).races & race::QUILBOAR != 0 {
                            self.give_kw(s, j, k);
                        }
                    }
                }
                self.spell_on(s, e);
            }
            return;
        }
        // Ribbiting Magician: "your Tavern spells give an extra +A/+H this game"
        let stats = gives_stats(d);
        // Enchanted Sentinel (on the board or magnetized): an extra +{1}/+{2}
        let (mut ea, mut eh) = (s.fx.spell_atk, s.fx.spell_hp);
        let (la, lh) = self.tw_spell_extra(s);
        ea += la;
        eh += lh;
        for (_, c) in crate::shopfx::holders(db, &s.board, Sfx::EnchantedSentinel) {
            ea += db.def(c).num(1);
            eh += db.def(c).num(2);
        }
        // Squirky's extra on this card (set by the caller for one cast)
        let (xa, xh) = std::mem::take(&mut s.fx.cast_extra);
        ea += xa;
        eh += xh;
        let (n0, n1) = if stats { (d.num(0) + ea, d.num(1) + eh) } else { (d.num(0), d.num(1)) };
        let ti = t as usize;
        let mut on: Option<u32> = None; // eid of the friendly minion it was cast on
        if let Aim::Board(_) = aim(d.spell) {
            if ti >= s.board.len() {
                return;
            }
            on = Some(s.board[ti].eid);
        }
        if d.spell == Sp::ForestsBounty && ti < s.board.len() {
            on = Some(s.board[ti].eid);
        }
        use Sp::*;
        match d.spell {
            Unmodelled => {}
            EvolvingTavern => self.evolve_tavern(s),
            BcUpgrade => self.sc_cast(s, card),
            Prize(p) => {
                if !self.dm_cast(s, card, p, ti) {
                    on = None;
                }
            }
            SacredGift | SharingIsCaring | HallowedRitual | MenagerieTableware | SpitescaleSpecial
            | WeaponsForge | PointyArrow | EyesOfEarthMother | ChannelDevourer | LostStaff
            | UnmaskedIdentity | TwRitual | TwTelescope | TwFuel | TwRite => {
                if !self.mo_cast(s, card, ti, n0, n1) {
                    on = None;
                }
            }
            TwEelectrify => s.board[ti].atk += d.num(0),
            TwCrown => s.board[ti].kw |= crate::cards::kw::DIVINE_SHIELD,
            TwSummoning => self.mj_summoning(s, ti),
            TwShoal => {
                let n = s.board.iter().filter(|m| is_race(db, m.card, race::NAGA)).count() as i32;
                s.board[ti].buff(d.num(0) * n, d.num(1) * n);
            }
            PowerOf => self.power_of(s, card),
            TwInvestment => s.tw.invest += 1,
            TwArmorStash => s.fx.gain_armor += d.num(0).max(10),
            TwEvolvingTavern => {
                s.tw.evolving += 1;
                self.get_fresh(s, "BGS_Treasures_006");
            }
            TwLasso => {
                s.tw.lasso += 1;
                self.get_fresh(s, "BG28_512");
            }
            TwNewRecruit => {
                s.tw.seven = true;
                s.fx.tavern_atk += n0;
                s.fx.tavern_hp += n1;
                for i in 0..shop_minions(db, s) {
                    s.shop_buff[i].0 += n0;
                    s.shop_buff[i].1 += n1;
                }
            }
            // the hand card's counter starts at {0} Gold and improves each turn
            TwPiggyBank => s.gold += std::mem::take(&mut s.tw.cast_sd).max(d.num(0)),
            TwTrainee => {
                for t in 1..=3u8 {
                    self.get_random(s, t, |x| x.tier == t);
                }
            }
            TwBeanstalk => {
                s.tw.more.push(crate::timewarp::Wait::Tw { set: 2, cost: 1, lock: true, minions: false });
                self.tw_more(s);
            }
            TwChefsChoice => {
                let r = db.def(s.board[ti].card).races;
                for t in 4..=6u8 {
                    self.get_random(s, t, |x| x.tier == t && x.races & r != 0);
                }
            }
            TwCorpse | TwThief | TwEvolution => {
                let free = s.discover.is_empty();
                let (mode, lo, hi) = match d.spell {
                    // Corpse: a Deathrattle minion of Tier 5+, given Reborn
                    TwCorpse => (crate::timewarp::DISC_REBORN, 5, 6),
                    // Thief: "your warband last game" isn't known: Tier 4–6 minions as a proxy
                    // (my judgement), set to 20/20
                    TwThief => (crate::timewarp::DISC_THIEF, 4, 6),
                    _ => (crate::timewarp::DISC_EVOLVE, 6, 6),
                };
                let dr = d.spell == TwCorpse;
                self.discover_where(s, hi, |x| x.tier >= lo && (!dr || x.kw & kw::DEATHRATTLE != 0));
                if free && !s.discover.is_empty() {
                    s.fx.disc_mode = mode;
                    if mode == crate::timewarp::DISC_EVOLVE {
                        s.tw.target = s.board[ti].eid;
                    }
                }
            }
            TwRatInACage => {
                s.board[ti].buff(n0, n1);
                let (a, h) = (s.board[ti].atk, s.board[ti].hp);
                s.board[ti].buff(a, h);
            }
            TwRevelation => {
                s.tw.more.push(crate::timewarp::Wait::Tw { set: 1, cost: 1, lock: false, minions: true });
                s.tw.more.push(crate::timewarp::Wait::Tw { set: 1, cost: 2, lock: false, minions: true });
                self.tw_more(s);
            }
            TwStory => {
                for k in BONUS_KEYWORDS {
                    if ti < s.board.len() {
                        self.give_kw(s, ti, k);
                    }
                }
            }
            TwBananas => {
                s.fx.spell_atk += d.num(0).max(3);
                s.fx.spell_hp += d.num(1).max(3);
                while s.hand.len() < HAND_MAX {
                    self.get_fresh(s, "BG28_897");
                }
            }
            TwGoldenizer => {
                if db.def(s.board[ti].card).golden.is_some() {
                    self.make_golden(s, ti);
                }
            }
            TwOnTheHouse => {
                for _ in 0..3 {
                    s.tw.more.push(crate::timewarp::Wait::Tier);
                }
                self.tw_more(s);
            }
            TwStrikeOil => {
                let n = d.num(0).max(4);
                s.fx.extra_gold += n;
                s.max_gold += n;
                s.gold += n;
            }
            NewSprout => self.discover_where(s, 1, |_| true),
            WellWishes => {
                // assumption: the minion itself leaves the board for the teammate's hand
                let m = s.board.remove(ti);
                s.rewards.retain(|&e| e != m.eid);
                on = None;
                self.out.push(ToPartner::Pass(m));
            }
            TripleReward => {
                // assumption: one Tier above your Tavern Tier when cast
                let t = (s.tier + 1).min(MAX_TIER);
                if s.discover.is_empty() {
                    s.discover = self.pool.draw_distinct(self.rng, t, 3);
                } else if s.fx.more_discovers[0] == 0 {
                    s.fx.more_discovers[0] = t;
                } else {
                    s.fx.more_discovers[1] = t;
                }
            }
            Lasso => {
                let n = shop_minions(db, s);
                if n > 0 {
                    let i = self.rng.below(n);
                    let m = self.take_shop(s, i);
                    self.give(s, m);
                }
            }
            Fortify => {
                s.board[ti].buff(n0, n1);
                self.give_kw(s, ti, kw::TAUNT);
            }
            RecruitTrainee => { self.get_random(s, 1, |_| true); }
            Coin => s.gold += 1,
            Banana | RepairJob => s.board[ti].buff(n0, n1),
            ThemApples => {
                for i in 0..shop_minions(db, s) {
                    s.shop_buff[i].0 += n0;
                    s.shop_buff[i].1 += n1;
                }
            }
            ChefsChoice => {
                let (r, own) = (db.def(s.board[ti].card).races, s.board[ti].card);
                let base = db.def(own).base.unwrap_or(own);
                let tier = s.tier;
                self.get_random(s, tier, |x| x.races & r != 0 && x.id != db.def(base).id);
            }
            HastyExcavation => s.gold += 1,
            InvEarth | InvFire | InvAir | InvWater => {
                s.board[ti].buff(n0, n1);
                if is_race(db, s.board[ti].card, race::ELEMENTAL) {
                    let k = match d.spell {
                        InvEarth => kw::TAUNT, InvFire => kw::REBORN,
                        InvAir => kw::WINDFURY, _ => kw::DIVINE_SHIELD,
                    };
                    if !s.board[ti].has(k) {
                        Self::temp_kw(&mut s.board[ti], k);
                        self.kw_gained(s, 1);
                    }
                }
            }
            LeafThrough => s.fx.free_refreshes += 2,
            MightOfStormwind => self.buff_random(s, 4, n0, n1),
            SearchThroughTime => { let t = s.tier; self.discover_where(s, t, |x| x.tier == t); }
            StrikeOil => s.fx.extra_gold += 1,
            WinnersBread => {
                s.board[ti].buff(n0, n1);
                // {2}/{3} fall back to {0}/{1}
                let (a, h) = (if d.num(2) != 0 { d.num(2) } else { n0 }, if d.num(3) != 0 { d.num(3) } else { n1 });
                s.pending.push(Pending::Bread { eid: s.board[ti].eid, a, h });
            }
            CarefulInvestment => s.pending.push(Pending::Gold(2)),
            EchoingRoar => s.board[ti].attached.push(Attached::Grow { a: n0, h: n1 }),
            FriendlyBounty => {
                let r = most_common_tribe(db, s);
                let tier = s.tier;
                self.get_random(s, tier, |x| r == 0 || x.races & r != 0);
            }
            HealthyBounty => self.buff_random(s, 4, n0, n1),
            HostileBounty => self.buff_random(s, 4, n0, 0),
            Overconfidence => s.pending.push(Pending::Overconfidence),
            PlanarTelescope => {
                let r = most_common_tribe(db, s);
                let tier = s.tier;
                self.discover_where(s, tier, |x| r == 0 || x.races & r != 0);
            }
            PortalFountain => {
                if ti < shop_minions(db, s) {
                    let m = self.take_shop(s, ti);
                    self.out.push(ToPartner::Pass(m));
                }
            }
            RobustEvolution => {
                let m = &s.board[ti];
                let to = (db.def(m.card).tier.clamp(1, 6) + 1).min(MAX_TIER);
                let cands: Vec<CardId> = self.pool.by_tier[(to - 1) as usize].iter().copied()
                    .filter(|&c| self.pool.counts[c as usize] > 0).collect();
                if let Some(&c) = self.rng.pick(&cands) {
                    self.pool.counts[c as usize] -= 1;
                    let old = s.board[ti].clone();
                    let mut x = self.fresh(c);
                    x.atk = old.atk;
                    x.hp = old.hp;
                    x.max_hp = old.max_hp;
                    s.board[ti] = x;
                    s.rewards.retain(|&e| e != old.eid);
                    self.pool.put_back(db, old.card);
                    on = Some(s.board[ti].eid);
                }
            }
            SeafoodStew => {
                let have = s.board.iter().fold(0u32, |a, m| a | m.kw);
                let reps = 1 + BONUS_KEYWORDS.iter().filter(|&&k| have & k != 0).count() as i32;
                s.board[ti].buff(n0 * reps, n1 * reps);
            }
            SelfishBounty => {
                if let Some(m) = s.board.first_mut() {
                    m.buff(n0, n1);
                }
            }
            ShinyRing => self.buff_all(s, n0, n1),
            StaffOfEnrichment => {
                s.fx.tavern_atk += n0;
                s.fx.tavern_hp += n1;
                for i in 0..shop_minions(db, s) {
                    s.shop_buff[i].0 += n0;
                    s.shop_buff[i].1 += n1;
                }
            }
            TimeManagement => {
                if t == 0 {
                    self.buff_all(s, n0, n1);
                } else {
                    s.pending.push(Pending::Twice { a: n0, h: n1 });
                }
            }
            TrickyTrousers => {
                s.board[ti].buff(n0, n1);
                if s.board[ti].has(kw::TAUNT) {
                    s.board[ti].kw &= !kw::TAUNT;
                } else {
                    self.give_kw(s, ti, kw::TAUNT);
                }
            }
            UnholyRitual => s.board[ti].attached.push(Attached::RitualSkeleton),
            WealthyBounty => s.gold += 2,
            ArcaneAbsorption => {
                let n = shop_minions(db, s);
                if let Some(j) = (0..n).max_by_key(|&j| self.shop_stats(s, j).1) {
                    let (a, h) = self.shop_stats(s, j);
                    s.board[ti].buff(a / 2, h / 2);
                }
            }
            CloningConch => {
                let tier = s.tier;
                if let Some(c) = self.random_card(tier, |x| x.races & race::MURLOC != 0) {
                    let a = self.bought(s, c);
                    let mut b = a.clone();
                    *self.eid += 1;
                    b.eid = *self.eid;
                    self.give(s, a);
                    self.give(s, b);
                }
            }
            DeepwaterClan => {
                s.board[ti].buff(n0, n1);
                for m in s.board.iter_mut() {
                    if db.def(m.card).races & race::MURLOC != 0 {
                        m.buff(n0, n1);
                    }
                }
            }
            DefendersRites => {
                s.board[ti].buff(n0, n1);
                self.give_kw(s, ti, kw::TAUNT);
            }
            EasterlyWinds => s.refresh_buffs.push((n0, n1)),
            EonarsFavor => {
                let r = db.def(s.board[ti].card).races;
                for b in 0..11 {
                    if r & (1 << b) != 0 {
                        s.fx.tribe_tavern[b].0 += n0;
                        s.fx.tribe_tavern[b].1 += n1;
                    }
                }
                for i in 0..shop_minions(db, s) {
                    if db.def(s.shop[i]).races & r != 0 {
                        s.shop_buff[i].0 += n0;
                        s.shop_buff[i].1 += n1;
                    }
                }
            }
            GemConfiscation => s.board[ti].buff(3, 3),
            GoldrinnsBlessing => {
                s.fx.beast_atk += n0;
                s.fx.beast_hp += n1;
            }
            MethodicalMadness | CorruptedCupcakes => {
                let (n, kws) = if d.spell == MethodicalMadness { (2, true) } else { (3, false) };
                for _ in 0..n {
                    let k = shop_minions(db, s);
                    if k == 0 {
                        break;
                    }
                    let j = self.rng.below(k);
                    let x = self.take_shop(s, j);
                    s.board[ti].buff(x.atk, x.hp);
                    if kws {
                        s.board[ti].kw |= x.kw & BONUS_KEYWORDS.iter().fold(0, |a, &b| a | b);
                    }
                    self.pool.put_back(db, x.card);
                }
            }
            MisplacedTeaSet => self.tea_set(s, n0, n1),
            NaturalBlessing => {
                let r = db.def(s.board[ti].card).races;
                for m in s.board.iter_mut() {
                    if db.def(m.card).races & r != 0 {
                        m.buff(n0, n1);
                    }
                }
            }
            Sanctify => {
                for m in s.board.iter_mut() {
                    if m.has(kw::DIVINE_SHIELD) {
                        m.buff(n0, n1);
                    }
                }
            }
            ShiftingTide => {
                let reps = if is_race(db, s.board[ti].card, race::NAGA) { 4 } else { 2 };
                s.board[ti].buff(n0 * reps, n1 * reps);
            }
            TemperatureShift => {
                self.get_fresh(s, "BG31_816");
                self.get_fresh(s, "BG31_818");
            }
            TombTurning => {
                let tier = s.tier;
                self.discover_where(s, tier, |x| x.races & race::UNDEAD != 0);
                s.fx.disc_mode = 1;
            }
            TumultuousGrowth => {
                for _ in 0..n0.max(1) {
                    let tier = s.tier;
                    let Some(c) = self.pool.random_spell(self.db, self.rng, tier, |x| x.spell != TumultuousGrowth) else { break };
                    let eid = s.board.get(ti).map(|m| m.eid);
                    let sub = match aim(db.def(c).spell) {
                        Aim::Nothing => Some(0),
                        Aim::Modes(_) => Some(0),
                        Aim::BoardOrAll => eid.and_then(|e| s.board.iter().position(|m| m.eid == e)).map(|i| i as u8),
                        Aim::Board(_) => {
                            let mut v = Vec::new();
                            self.spell_targets(s, c, false, &mut v);
                            let here = eid.and_then(|e| s.board.iter().position(|m| m.eid == e)).map(|i| i as u8);
                            match here { Some(h) if v.contains(&h) => Some(h), _ => self.rng.pick(&v).copied() }
                        }
                        Aim::Shop => None,
                    };
                    if let Some(st) = sub {
                        self.cast(s, c, st);
                    }
                }
            }
            ArmorStash => s.fx.set_armor = Some(5),
            BargainBundle => {
                let tier = s.tier;
                self.discover_where(s, tier, |_| true);
                if self.duos {
                    s.fx.disc_mode = 2;
                }
            }
            BroodOfNozdormu | UpperHand => s.soc_spells.push(card),
            CommandTheElements => {
                for id in ["BG37_891", "BG37_892", "BG37_893", "BG37_890"] {
                    self.get_fresh(s, id);
                }
            }
            ContractedCorpse => { let t = s.tier; self.discover_where(s, t, |x| x.kw & kw::DEATHRATTLE != 0); }
            CorruptedCoin => s.gold += 2,
            ForestsBounty => {
                if ti < s.board.len() {
                    s.board[ti].buff(2 * n0, 2 * n1);
                } else {
                    let (a, h) = (if d.num(2) != 0 { d.num(2) } else { n0 }, if d.num(3) != 0 { d.num(3) } else { n1 });
                    self.buff_all(s, a, h);
                }
            }
            GoldenTouch => {
                let n = shop_minions(db, s);
                let cands: Vec<usize> = (0..n).filter(|&i| db.def(s.shop[i]).golden.is_some()).collect();
                if let Some(&i) = self.rng.pick(&cands) {
                    s.shop[i] = db.golden_of(s.shop[i]);
                }
            }
            HiredHeadhunter => { let t = s.tier; self.discover_where(s, t, |x| x.kw & kw::BATTLECRY != 0); }
            PortalCrystal => {
                let m = s.board.remove(ti);
                s.rewards.retain(|&e| e != m.eid);
                on = Option::None;
                self.out.push(ToPartner::Pass(m));
            }
            QueensCommand => {
                for m in s.board.iter_mut() {
                    let k = if db.def(m.card).races & race::NAGA != 0 { 2 } else { 1 };
                    m.buff(k * n0, k * n1);
                }
            }
            SaloonsFinest => {
                for c in s.shop.drain(..) {
                    self.pool.put_back(db, c);
                }
                s.shop_buff.clear();
                s.shop_disc.clear();
                let tier = s.tier;
                for _ in 0..s.shop_size() + 1 {
                    if let Some(c) = self.pool.draw_spell(self.rng, tier) {
                        s.shop.push(c);
                        s.shop_buff.push((0, 0));
                    }
                }
            }
            WaveOfGold => {
                for m in s.board.iter_mut() {
                    let k = if m.golden { 2 } else { 1 };
                    m.buff(k * n0, k * n1);
                }
            }
            AzeriteEmpowerment => self.buff_all(s, 2 * n0, 2 * n1),
            Dragonstorm => {
                for m in s.board.iter_mut() {
                    if db.def(m.card).races & race::DRAGON != 0 {
                        m.attached.push(Attached::Grow { a: n0, h: n1 });
                    }
                }
            }
            BigBrannPlay => s.fx.extra_bc += 1,
            Lockbox | BloodGem | GemTaunt | GemReborn | GemShield => {}
            PerfectVision => {
                let m = &mut s.board[ti];
                m.atk = n0;
                m.hp = n1;
                m.max_hp = n1;
            }
        }
        s.stats.spells += 1;
        if let Some(e) = on {
            self.spell_on(s, e);
        }
        self.after_spell(s);
    }

    /// Give board minion `i` keyword `k`; a new Bonus Keyword triggers `kw_gained`.
    pub(crate) fn give_kw(&mut self, s: &mut Seat, i: usize, k: u32) {
        if !s.board[i].has(k) {
            s.board[i].kw |= k;
            if BONUS_KEYWORDS.contains(&k) {
                self.kw_gained(s, 1);
            }
        }
    }

    /// Misplaced Tea Set: a random friendly minion of each type +a/+h.
    pub fn tea_set(&mut self, s: &mut Seat, a: i32, h: i32) {
        for b in 0..11 {
            let cands: Vec<usize> = (0..s.board.len())
                .filter(|&i| self.db.def(s.board[i].card).races & (1 << b) != 0).collect();
            if let Some(&i) = self.rng.pick(&cands) {
                s.board[i].buff(a, h);
            }
        }
    }

    /// A spell was cast on friendly minion `eid` (Ossifier, Gatekeeper Amalgam).
    fn spell_on(&mut self, s: &mut Seat, eid: u32) {
        self.tw_spell_on(s, eid);
        self.tk_spell_on(s, eid);
        let Some(i) = s.board.iter().position(|m| m.eid == eid) else { return };
        let k = if s.board[i].golden { 2 } else { 1 };
        if self.db.def(s.board[i].card).races & race::MURLOC != 0 {
            self.spell_on_murloc(s);
        }
        match self.db.def(s.board[i].card).sfx {
            Sfx::Ossifier if s.board[i].sd[0] > 0 => {
                s.board[i].sd[0] -= 1;
                for j in 0..k {
                    if s.board.len() >= BOARD_MAX {
                        break;
                    }
                    let sk = self.token("BG_ICC_026t");
                    s.board.insert(i + 1 + j, sk);
                }
            }
            Sfx::SurgingSanctifier => {
                let sanctify = self.db.id("BG33_817");
                for _ in 0..k {
                    self.cast(s, sanctify, 0);
                }
            }
            Sfx::ThornWitch if s.board[i].sd[0] > 0 => {
                s.board[i].sd[0] -= 1;
                if s.board[i].sd[0] == 0 {
                    s.fx.gem_atk += s.board[i].sd[2];
                    s.fx.gem_hp += s.board[i].sd[3];
                }
            }
            Sfx::DevilishDistractor => {
                let (a, h) = (s.board[i].sd[0], s.board[i].sd[1]);
                crate::shopfx::tavern_bonus(self.db, s, a, h);
            }
            Sfx::ElderMoonbeast => {
                let (a, h) = (s.board[i].sd[0], s.board[i].sd[1]);
                s.fx.beast_atk += a;
                s.fx.beast_hp += h;
            }
            Sfx::Gatekeeper => {
                let tea = self.db.id("BG28_888");
                let (a, h) = (self.db.def(tea).num(0), self.db.def(tea).num(1));
                for _ in 0..k {
                    self.tea_set(s, a, h);
                }
            }
            _ => {}
        }
    }

    /// "After you cast a Tavern spell" (Forsaken Weaver); the game's spell count (U'cha:
    /// +2/+2 per spell to its Monkey, golden +4/+4, wherever it is; measured 2026-12-18).
    fn after_spell(&mut self, s: &mut Seat) {
        let n: i32 = s.board.iter().filter(|m| self.db.def(m.card).sfx == Sfx::ForsakenWeaver).map(|m| m.sd[0]).sum();
        s.fx.undead_atk += n;
        s.fx.spells_cast += 1;
        s.fx.spells_turn += 1;
        self.demon_after_spell(s);
        let az: i32 = s.board.iter().filter(|m| self.db.def(m.card).sfx == Sfx::LivingAzerite)
            .map(|m| if m.golden { 2 } else { 1 }).sum();
        if az > 0 {
            let d = self.db.def(self.db.id("BG28_707"));
            s.fx.elem_atk += az * d.num(0);
            s.fx.elem_hp += az * d.num(1);
        }
        for m in s.board.iter_mut().chain(s.hand.iter_mut()) {
            if self.db.def(m.card).sfx == Sfx::Ucha {
                let k = if m.golden { 4 } else { 2 };
                m.sd[0] += k;
                m.sd[1] += k;
            }
        }
    }

    /// Start of turn: resolve last turn's pending spell effects and drop "until next turn"
    /// keywords.
    pub fn resolve_pending(&mut self, s: &mut Seat) {
        for m in s.board.iter_mut().chain(s.hand.iter_mut()) {
            m.kw &= !m.temp;
            m.temp = 0;
            m.attached.retain(|a| !matches!(a, Attached::TempDr { .. } | Attached::TempSummon { .. }));
        }
        let won = s.fx.last_result;
        for p in std::mem::take(&mut s.pending) {
            match p {
                Pending::Gold(n) => s.gold += n,
                Pending::Overconfidence => s.gold += match won { 1 => 3, 0 => 1, _ => 0 },
                Pending::Bread { eid, a, h } if won == 1 => {
                    if let Some(m) = s.board.iter_mut().chain(s.hand.iter_mut()).find(|m| m.eid == eid) {
                        m.buff(a, h);
                    }
                }
                Pending::Bread { .. } => {}
                Pending::Twice { a, h } => self.buff_all(s, 2 * a, 2 * h),
            }
        }
    }

    /// Fresh shop buffs for a newly drawn Tavern minion ("this game" Tavern bonuses).
    pub fn tavern_buff(&self, s: &Seat, card: CardId) -> (i32, i32) {
        let d = self.db.def(card);
        if d.ctype != CardType::Minion {
            return (0, 0);
        }
        let (mut a, mut h) = (s.fx.tavern_atk, s.fx.tavern_hp);
        let hb = ShopCtx::hero_tavern_buff(s);
        a += hb.0;
        h += hb.1;
        if d.tier <= 3 {
            a += s.fx.low_tavern.0;
            h += s.fx.low_tavern.1;
        }
        for b in 0..11 {
            if d.races & (1 << b) != 0 {
                a += s.fx.tribe_tavern[b].0;
                h += s.fx.tribe_tavern[b].1;
            }
        }
        (a, h)
    }

    /// After the Tavern is Refreshed: each refresh buff (Easterly Winds, Waveling, En-Djinn
    /// Blazer) gives a random minion in it its stats.
    pub fn easterly(&mut self, s: &mut Seat) {
        let n = shop_minions(self.db, s);
        if n == 0 {
            return;
        }
        for k in 0..s.refresh_buffs.len() {
            let (a, h) = s.refresh_buffs[k];
            let i = self.rng.below(n);
            s.shop_buff[i].0 += a;
            s.shop_buff[i].1 += h;
        }
    }
}

/// Has the hand room for what a spell gives? (Used by bots; casting is legal anyway.)
pub fn hand_room(s: &Seat) -> bool {
    s.hand.len() < HAND_MAX
}

/// Does this Tavern spell give stats (Ribbiting Magician, Enchanted Sentinel, Squirky)?
pub fn gives_stats(d: &crate::cards::CardDef) -> bool {
    if matches!(d.spell, Sp::Prize(_) | Sp::BcUpgrade) {
        return false;
    }
    if d.tw != 0 {
        return matches!(d.spell, Sp::TwRatInACage | Sp::TwNewRecruit);
    }
    if matches!(d.spell, Sp::TwEelectrify | Sp::TwShoal | Sp::TwCrown | Sp::TwSummoning
        | Sp::WeaponsForge | Sp::SpitescaleSpecial | Sp::HallowedRitual | Sp::SacredGift) {
        return false;
    }
    d.ctype == CardType::Spell && gem_keyword(d.spell).is_none()
        && !matches!(d.spell, Sp::TumultuousGrowth | Sp::PerfectVision) && !d.nums.is_empty()
}

/// The five Bounties (BACON_BOUNTY): Healthy, Hostile, Selfish, Friendly, Wealthy.
pub const BOUNTIES: [&str; 5] = ["BG33_811", "BG33_812", "BG33_813", "BG33_814", "BG33_815"];

pub fn is_bounty(db: &crate::cards::CardDb, card: CardId) -> bool {
    BOUNTIES.contains(&db.def(card).id.as_str())
}

/// Blood Gem spells: `Some(keyword for a Quilboar)` (0 = plain); `None` for other spells.
pub fn gem_keyword(sp: Sp) -> Option<u32> {
    match sp {
        Sp::BloodGem => Some(0),
        Sp::GemTaunt => Some(kw::TAUNT),
        Sp::GemReborn => Some(kw::REBORN),
        Sp::GemShield => Some(kw::DIVINE_SHIELD),
        _ => None,
    }
}
