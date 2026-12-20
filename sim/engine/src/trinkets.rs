//! Trinkets: Marin ("On Turn 5, choose a Lesser Trinket to buy"), Buttons ("On Turn 8,
//! choose a Greater Trinket to buy"), and the Quest Rewards Quaint Boutique / Jumbo
//! Warehouse ("At the start of your next turn, gain 4 Gold and choose a … Trinket to buy").
//!
//! Facts (card data / logs):
//! - A Trinket shop offers 4 Trinkets ("Buy a Lesser Trinket: Choose from 4 Lesser Trinkets
//!   to buy"; measured: the logged Marin offer had 4). The price is the Trinket's COST.
//! - Lesser = SPELL_SCHOOL 11, Greater = 12; pooled Trinkets carry BACON_TRINKET; a
//!   BACON_SUBSET_<tribe> Trinket needs that tribe in the lobby. Some are Duos-only.
//! - Marin's logged offer mixed Trinkets from four card sets, so every tagged Trinket is taken
//!   as poolable.
//!
//! Only the modelled Trinkets (`TRINKETS`, 140 of 241) are offered. Not modelled: those that
//! need Spellcraft, the Yogg wheel, Health-instead-of-Gold buying, the teammate's Trinket or
//! warband, a second Hero Power, Undead Creations, Dark Gift Discovers, Timewarp Discovers,
//! "trigger an extra time" rules, hero damage outside combat, and Portraits whose card or
//! twist isn't modelled.
//!
//! Assumptions (my judgement):
//! - A Trinket shop opens at the start of the turn, with full Gold, so its price is paid at
//!   once (min(price, Gold)). The 4 offered are different and not ones you already have.
//! - "Get / Discover" Trinkets that would Discover a minion get a random one instead
//!   (Portable Factory, Innkeeper's Hearth); Book of Medivh and Azeroth Model Globe
//!   Discover. Colorful Compass and Minion Bait use your most common type when bought.
//! - Numbers missing from the card text: Nerglish Phrasebook +5/+5 (Greater +10/+10);
//!   Gold Mallet, Hammer of Twilight and Charming Panpipes improve by their base numbers
//!   per golden minion / discard / spell; Inductive Gyroblade +2/+2 (Greater +5/+5) per
//!   Tavern spell this turn; Dalaran Cheese Wheel +1/+1 per 4 Refreshes.
//! - Goldenizer Supply gives the Timewarped Goldenizer (same text).
//! - Reinforced Shield and Mama Bear Sticker also act on minions played in the shop
//!   (Reinforced Shield's limit counts per combat only).
//! - Ornate Clock (with no Greater shop pending) opens a Greater shop next turn.
//! - Warband Whistle's Refresh takes the copies from the pool (skipped when none are left).
//! - Multilayered Shield counts the types on the board after each card played.

use crate::cards::{kw, race, CardDb, CardId, CardType};
use crate::combat::Combat;
use crate::minion::Minion;
use crate::shop::{Seat, ShopCtx, BOARD_MAX, HAND_MAX, LOBBY_TRIBES};
use crate::shopfx::ToPartner;

/// Discover mode: a Trinket shop (`TState::greater` says which).
pub const DISC_TRINKET: u8 = 21;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tk {
    BookMedivh, Lorewalker, InnStein, ModelGlobe, Compass, MusicBox, GoldenizerSupply, StaffScourge, NomiSticker, ComfyCoffin, Oilcan, Pendant, TickatusSticker, BleedingHeart, FishPortrait, GlowingGauntlet, GoblinWallet, TripVouchers, Glider, HolyMallet, Phrasebook, BootyBrew, LuckyTabby, TrainingCert, MinionBait, EyeDalaran, GreatBoar, Bobblehead, OrnateClock, Headstone, Batteries, Splinter, Incense, Factory, Shrine, TreasureMap, Earrings, Rendle, SellementalPortrait, Binoculars, Flippers, ArchaicScroll, GoldPendant, CursedCrystal, ScraperSticker, Stormcoil, ConchPortrait, CoinPurse, TopHat, OrbUnknown, MysteriousOrb, ChromaticTear, PocketCyclone, WaterWheel, MamaBear, SunkenAnchor, Typewriter, WarcryTotem, DragonSkull, GlowingCrystal, FrigidBlossom, LockboxPortrait, GoldMallet, RuneTransmutation, Wand, BallerPortrait, CoinPortrait, Hammer, Baton, DragonheadStaff, QmHook, RubyTusk, SoulBattery, RascalSticker, Sleeve, Bloodletter, Gyroblade, DefShell, CommonThread, OrcestraPortrait, RivendarePortrait, Anvil, Slamma, CheeseWheel, ReinforcedShield, MechaJaraxxus, LavaLamp, Urn, PagleRod, Timepiece, TipJar, AggemSticker, Hearth, FaerieScale, PoetPortrait, GuidingCandle, Recycling, Panpipes, FangAnklet, MiniShip, ProtRing, PrivateerPortrait, BeatboxerPortrait, AccordPortrait, Attractor, MurkEye, Dramaloc, UpstartEmbers, Ribbon, Whistle, Lightfeather, Myrmidon, Honeycomb, Sphere, Multilayer, WeightedGauntlet, TomeAncients, TablewarePortrait, Schematic, StirringRod, RoadSign,
}

/// (card id, behaviour, Greater?) — generated from the card data.
pub const TRINKETS: [(&str, Tk, bool); 140] = [
    ("BG30_MagicItem_420", Tk::BookMedivh, false),
    ("BG30_MagicItem_422", Tk::Lorewalker, false),
    ("BG30_MagicItem_423", Tk::InnStein, false),
    ("BG30_MagicItem_425", Tk::ModelGlobe, false),
    ("BG30_MagicItem_426", Tk::Compass, false),
    ("BG30_MagicItem_430", Tk::MusicBox, false),
    ("BG30_MagicItem_435", Tk::GoldenizerSupply, false),
    ("BG30_MagicItem_437", Tk::StaffScourge, false),
    ("BG30_MagicItem_544", Tk::NomiSticker, false),
    ("BG30_MagicItem_547", Tk::ComfyCoffin, false),
    ("BG30_MagicItem_705", Tk::Oilcan, false),
    ("BG30_MagicItem_706", Tk::Pendant, false),
    ("BG30_MagicItem_707", Tk::TickatusSticker, false),
    ("BG30_MagicItem_713", Tk::BleedingHeart, false),
    ("BG30_MagicItem_821", Tk::FishPortrait, false),
    ("BG30_MagicItem_841", Tk::GlowingGauntlet, false),
    ("BG30_MagicItem_847", Tk::GoblinWallet, false),
    ("BG30_MagicItem_891", Tk::TripVouchers, false),
    ("BG30_MagicItem_900", Tk::Glider, false),
    ("BG30_MagicItem_902", Tk::HolyMallet, false),
    ("BG30_MagicItem_914", Tk::Phrasebook, false),
    ("BG30_MagicItem_924", Tk::BootyBrew, false),
    ("BG30_MagicItem_931", Tk::LuckyTabby, false),
    ("BG30_MagicItem_962", Tk::TrainingCert, false),
    ("BG30_MagicItem_973", Tk::MinionBait, false),
    ("BG30_MagicItem_981", Tk::EyeDalaran, false),
    ("BG30_MagicItem_988", Tk::GreatBoar, false),
    ("BG30_MagicItem_998", Tk::Bobblehead, false),
    ("BG32_MagicItem_271", Tk::OrnateClock, false),
    ("BG32_MagicItem_276", Tk::Headstone, false),
    ("BG32_MagicItem_278", Tk::Batteries, false),
    ("BG32_MagicItem_350", Tk::Splinter, false),
    ("BG32_MagicItem_360", Tk::Incense, false),
    ("BG32_MagicItem_361", Tk::Factory, false),
    ("BG32_MagicItem_400", Tk::Shrine, false),
    ("BG32_MagicItem_428", Tk::TreasureMap, false),
    ("BG32_MagicItem_808", Tk::Earrings, false),
    ("BG32_MagicItem_817", Tk::Rendle, false),
    ("BG32_MagicItem_831", Tk::SellementalPortrait, false),
    ("BG32_MagicItem_858", Tk::Binoculars, false),
    ("BG32_MagicItem_893", Tk::Flippers, false),
    ("BG32_MagicItem_930", Tk::ArchaicScroll, false),
    ("BG32_MagicItem_951", Tk::GoldPendant, false),
    ("BG35_MagicItem_150", Tk::CursedCrystal, false),
    ("BG35_MagicItem_301", Tk::ScraperSticker, false),
    ("BG35_MagicItem_302", Tk::Stormcoil, false),
    ("BG35_MagicItem_305", Tk::ConchPortrait, false),
    ("BG35_MagicItem_814", Tk::CoinPurse, false),
    ("BG35_MagicItem_815", Tk::TopHat, false),
    ("BG35_MagicItem_816", Tk::OrbUnknown, false),
    ("BG35_MagicItem_818", Tk::MysteriousOrb, false),
    ("BG35_MagicItem_840", Tk::ChromaticTear, false),
    ("BG35_MagicItem_850", Tk::PocketCyclone, false),
    ("BG35_MagicItem_851", Tk::WaterWheel, false),
    ("BG35_MagicItem_871", Tk::MamaBear, false),
    ("BG35_MagicItem_890", Tk::SunkenAnchor, false),
    ("BG35_MagicItem_931", Tk::Typewriter, false),
    ("BG36_MagicItem_202", Tk::WarcryTotem, false),
    ("BG36_MagicItem_203", Tk::DragonSkull, false),
    ("BG36_MagicItem_220", Tk::GlowingCrystal, false),
    ("BG36_MagicItem_300", Tk::FrigidBlossom, false),
    ("BG36_MagicItem_301", Tk::LockboxPortrait, false),
    ("BG36_MagicItem_302", Tk::GoldMallet, false),
    ("BG36_MagicItem_305", Tk::RuneTransmutation, false),
    ("BG36_MagicItem_307", Tk::Wand, false),
    ("BG36_MagicItem_390", Tk::BallerPortrait, false),
    ("BG36_MagicItem_400", Tk::CoinPortrait, false),
    ("BG36_MagicItem_403", Tk::Hammer, false),
    ("BG36_MagicItem_404", Tk::Baton, false),
    ("BG36_MagicItem_407", Tk::DragonheadStaff, false),
    ("BG36_MagicItem_408", Tk::QmHook, false),
    ("BG36_MagicItem_409", Tk::RubyTusk, false),
    ("BG36_MagicItem_410", Tk::SoulBattery, false),
    ("BG36_MagicItem_424", Tk::RascalSticker, false),
    ("BG36_MagicItem_609", Tk::Sleeve, false),
    ("BG36_MagicItem_800", Tk::Bloodletter, false),
    ("BG36_MagicItem_810", Tk::Gyroblade, false),
    ("BG36_MagicItem_811", Tk::DefShell, false),
    ("BGDUO_MagicItem_001", Tk::CommonThread, false),
    ("BGDUO_MagicItem_007", Tk::OrcestraPortrait, false),
    ("BG30_MagicItem_310", Tk::RivendarePortrait, true),
    ("BG30_MagicItem_403", Tk::Anvil, true),
    ("BG30_MagicItem_420t", Tk::BookMedivh, true),
    ("BG30_MagicItem_422t", Tk::Lorewalker, true),
    ("BG30_MagicItem_426t", Tk::Compass, true),
    ("BG30_MagicItem_540", Tk::Slamma, true),
    ("BG30_MagicItem_544t", Tk::NomiSticker, true),
    ("BG30_MagicItem_547t", Tk::ComfyCoffin, true),
    ("BG30_MagicItem_879t", Tk::CheeseWheel, true),
    ("BG30_MagicItem_886", Tk::ReinforcedShield, true),
    ("BG30_MagicItem_914t", Tk::Phrasebook, true),
    ("BG30_MagicItem_924t", Tk::BootyBrew, true),
    ("BG30_MagicItem_942", Tk::MechaJaraxxus, true),
    ("BG30_MagicItem_951", Tk::LavaLamp, true),
    ("BG30_MagicItem_988t", Tk::GreatBoar, true),
    ("BG30_MagicItem_989t", Tk::Urn, true),
    ("BG30_MagicItem_993", Tk::PagleRod, true),
    ("BG30_MagicItem_995", Tk::Timepiece, true),
    ("BG30_MagicItem_996", Tk::TipJar, true),
    ("BG32_MagicItem_284", Tk::AggemSticker, true),
    ("BG32_MagicItem_361t", Tk::Factory, true),
    ("BG32_MagicItem_362t", Tk::Hearth, true),
    ("BG32_MagicItem_363", Tk::FaerieScale, true),
    ("BG32_MagicItem_364", Tk::PoetPortrait, true),
    ("BG32_MagicItem_366", Tk::GuidingCandle, true),
    ("BG32_MagicItem_808t", Tk::Earrings, true),
    ("BG32_MagicItem_888", Tk::Recycling, true),
    ("BG32_MagicItem_922", Tk::Panpipes, true),
    ("BG35_MagicItem_701", Tk::FangAnklet, true),
    ("BG35_MagicItem_710", Tk::MiniShip, true),
    ("BG35_MagicItem_711", Tk::ProtRing, true),
    ("BG35_MagicItem_712", Tk::PrivateerPortrait, true),
    ("BG35_MagicItem_741", Tk::BeatboxerPortrait, true),
    ("BG35_MagicItem_742", Tk::AccordPortrait, true),
    ("BG35_MagicItem_743", Tk::Attractor, true),
    ("BG35_MagicItem_752", Tk::MurkEye, true),
    ("BG35_MagicItem_754", Tk::Dramaloc, true),
    ("BG35_MagicItem_816t", Tk::OrbUnknown, true),
    ("BG35_MagicItem_840t", Tk::ChromaticTear, true),
    ("BG35_MagicItem_850t", Tk::PocketCyclone, true),
    ("BG35_MagicItem_861", Tk::BallerPortrait, true),
    ("BG35_MagicItem_862", Tk::UpstartEmbers, true),
    ("BG35_MagicItem_923", Tk::Ribbon, true),
    ("BG35_MagicItem_930", Tk::Whistle, true),
    ("BG35_MagicItem_931t", Tk::Typewriter, true),
    ("BG36_MagicItem_213", Tk::Lightfeather, true),
    ("BG36_MagicItem_302t", Tk::GoldMallet, true),
    ("BG36_MagicItem_361", Tk::Myrmidon, true),
    ("BG36_MagicItem_371", Tk::Honeycomb, true),
    ("BG36_MagicItem_372", Tk::Sphere, true),
    ("BG36_MagicItem_373", Tk::Multilayer, true),
    ("BG36_MagicItem_403t", Tk::Hammer, true),
    ("BG36_MagicItem_404t", Tk::Baton, true),
    ("BG36_MagicItem_414", Tk::WeightedGauntlet, true),
    ("BG36_MagicItem_418", Tk::TomeAncients, true),
    ("BG36_MagicItem_611", Tk::TablewarePortrait, true),
    ("BG36_MagicItem_810t", Tk::Gyroblade, true),
    ("BG36_MagicItem_840", Tk::Schematic, true),
    ("BG36_MagicItem_850", Tk::StirringRod, true),
    ("BGDUO_MagicItem_006", Tk::RoadSign, true),
];

pub fn trinket_of(id: &str) -> Option<(Tk, bool)> {
    TRINKETS.iter().find(|t| t.0 == id).map(|t| (t.1, t.2))
}

/// The modelled Trinkets offered in a lobby: Lesser or Greater, gated by the client's pool
/// flag, tribes and Duos.
pub fn offered(db: &CardDb, greater: bool, tribes: u16, duos: bool) -> Vec<CardId> {
    TRINKETS.iter().filter(|t| t.2 == greater).filter_map(|t| db.try_id(t.0))
        // only those the client still pools (a patch can remove one; the table stays)
        .filter(|&c| db.def(c).trinket != 0)
        .filter(|&c| { let d = db.def(c); (d.subset == 0 || d.subset & tribes != 0) && (!d.duos_only || duos) })
        .collect()
}

/// One Trinket a seat owns, with two counters.
#[derive(Clone, Debug)]
pub struct Tr {
    pub card: CardId,
    pub tk: Tk,
    pub greater: bool,
    pub n: i32,
    pub m: i32,
}

/// Trinket state of a seat.
#[derive(Clone, Debug, Default)]
pub struct TState {
    pub have: Vec<Tr>,
    /// Trinket shops waiting for the Discover slot (true: Greater).
    pub queue: Vec<bool>,
    /// The open shop is Greater.
    pub greater: bool,
    /// Shops that open at the start of a later turn: (turns left, Greater, Gold gained).
    pub delayed: Vec<(i32, bool, i32)>,
    /// Per-turn counters.
    pub bought: i32,
    pub bc_bought: i32,
    pub played: i32,
    pub refreshes: i32,
    pub sold: i32,
    pub wheel: i32,
    pub batteries: i32,
    pub spells_turn: i32,
    /// Spell bonuses this module added to `fx.spell_atk/hp` (Multilayered Shield, the
    /// Honeycomb Ring "this turn" part).
    pub layer: (i32, i32),
    pub honey: (i32, i32),
    /// Glowing Gauntlet: the Tavern always has 7 cards.
    pub seven: bool,
}

impl TState {
    pub fn has(&self, t: Tk) -> bool {
        self.have.iter().any(|x| x.tk == t)
    }
}

fn is_tavern_spell(db: &CardDb, c: CardId) -> bool {
    let d = db.def(c);
    d.ctype == CardType::Spell && !d.id.starts_with("BG20_GEM")
}

/// Rule-bot value of a Trinket (stat points over the rest of a game; my judgement).
pub fn value(db: &CardDb, s: &Seat, c: CardId) -> f32 {
    use Tk::*;
    let Some((t, g)) = trinket_of(&db.def(c).id) else { return 0.0 };
    let base = match t {
        WeightedGauntlet | Urn | Hammer | AggemSticker | Anvil | Ribbon | GoldMallet | Panpipes | PagleRod
        | MechaJaraxxus | Factory | Timepiece | FangAnklet | MiniShip | Myrmidon => 70.0,
        Compass | MusicBox | Pendant | GoldPendant | ScraperSticker | SellementalPortrait | ChromaticTear
        | PocketCyclone | SunkenAnchor | BookMedivh | Lorewalker | Bloodletter | NomiSticker | Headstone
        | GoblinWallet | GlowingCrystal | RascalSticker | Gyroblade | Earrings | Glider | BootyBrew
        | Phrasebook | CheeseWheel | GlowingGauntlet | Honeycomb | Multilayer | Sphere | TipJar => 50.0,
        _ => 35.0,
    };
    let d = db.def(c);
    let tribes = s.board.iter().chain(s.hand.iter()).fold(0u16, |r, m| r | db.def(m.card).races);
    let fit = if d.subset == 0 { 1.0 } else if d.subset & tribes != 0 { 1.4 } else { 0.6 };
    base * fit * if g { 1.3 } else { 1.0 } - 4.0 * d.cost as f32
}

/// Rule-bot pick from a Trinket shop: the best affordable one.
pub fn pick(db: &CardDb, s: &Seat) -> usize {
    let v = |k: usize| {
        let c = s.discover[k];
        let afford = db.def(c).cost <= s.gold;
        value(db, s, c) - if afford { 0.0 } else { 1000.0 }
    };
    (0..s.discover.len()).max_by(|&a, &b| v(a).total_cmp(&v(b))).unwrap_or(0)
}

const BOUNTIES: [&str; 5] = ["BG33_811", "BG33_812", "BG33_813", "BG33_814", "BG33_815"];
const CHROMA: [&str; 5] = ["BG34_634t", "BG34_635t", "BG34_636t", "BG34_637t", "BG34_638t"];

impl ShopCtx<'_> {
    /// Open a Trinket shop (or queue it if a Discover is open).
    pub(crate) fn trinket_shop(&mut self, s: &mut Seat, greater: bool) {
        if !s.discover.is_empty() {
            s.tk.queue.push(greater);
            return;
        }
        let have: Vec<CardId> = s.tk.have.iter().map(|t| t.card).collect();
        let mut c: Vec<CardId> = offered(self.db, greater, self.pool.tribes, self.duos).into_iter().filter(|x| !have.contains(x)).collect();
        self.rng.shuffle(&mut c);
        c.truncate(4);
        if !c.is_empty() {
            s.discover = c;
            s.fx.disc_mode = DISC_TRINKET;
            s.tk.greater = greater;
        }
    }

    /// A Trinket shop pick: pay and gain it.
    pub(crate) fn trinket_picked(&mut self, s: &mut Seat, opts: &[CardId], i: usize) {
        let Some(&c) = opts.get(i) else { return };
        let p = self.db.def(c).cost.min(s.gold).max(0);
        s.gold -= p;
        if p > 0 {
            self.gold_spent(s, p);
        }
        self.tk_gain(s, c);
    }

    /// Queued Trinket shops (called from `next_discover`).
    pub(crate) fn tk_next(&mut self, s: &mut Seat) {
        if s.discover.is_empty() && !s.tk.queue.is_empty() {
            let g = s.tk.queue.remove(0);
            self.trinket_shop(s, g);
        }
    }

    fn rand_get(&mut self, s: &mut Seat, max_tier: u8, pred: impl Fn(&crate::cards::CardDef) -> bool) {
        if s.hand.len() >= HAND_MAX {
            return;
        }
        if let Some(c) = self.random_card(max_tier, pred) {
            let m = self.bought(s, c);
            self.give(s, m);
        }
    }

    fn fresh_get(&mut self, s: &mut Seat, id: &str) {
        if s.hand.len() < HAND_MAX {
            if let Some(c) = self.db.try_id(id) {
                let m = self.fresh(c);
                self.give(s, m);
            }
        }
    }

    fn spell_get(&mut self, s: &mut Seat, pred: impl Fn(&crate::cards::CardDef) -> bool) {
        if s.hand.len() >= HAND_MAX {
            return;
        }
        let t = s.tier;
        if let Some(c) = self.pool.random_spell(self.db, self.rng, t, pred) {
            let m = self.fresh(c);
            self.give(s, m);
        }
    }

    fn shop_buff_all(&self, s: &mut Seat, a: i32, h: i32, pred: impl Fn(&crate::cards::CardDef) -> bool) {
        for i in 0..crate::spells::shop_minions(self.db, s) {
            if pred(self.db.def(s.shop[i])) {
                s.shop_buff[i].0 += a;
                s.shop_buff[i].1 += h;
            }
        }
    }

    fn tribe_tavern(&self, s: &mut Seat, r: u16, a: i32, h: i32) {
        let b = r.trailing_zeros() as usize;
        if b < 11 {
            s.fx.tribe_tavern[b].0 += a;
            s.fx.tribe_tavern[b].1 += h;
        }
        self.shop_buff_all(s, a, h, |d| d.races & r != 0);
    }

    fn tk_buff_tribe(&mut self, s: &mut Seat, r: u16, n: usize, a: i32, h: i32) {
        let db = self.db;
        let mut c: Vec<usize> = (0..s.board.len()).filter(|&i| db.def(s.board[i].card).races & r != 0).collect();
        self.rng.shuffle(&mut c);
        for i in c.into_iter().take(n) {
            s.board[i].buff(a, h);
        }
    }

    fn common_tribe(&mut self, s: &Seat) -> u16 {
        let t = crate::shopfx::most_common_tribe(self.db, s);
        if t != 0 {
            return t;
        }
        let ts: Vec<u16> = LOBBY_TRIBES.iter().copied().filter(|&x| self.pool.tribes & x != 0).collect();
        self.rng.pick(&ts).copied().unwrap_or(race::BEAST)
    }

    /// Replace Trinket `k` with a random modelled Greater Trinket of tribe `r`.
    fn tk_replace(&mut self, s: &mut Seat, k: usize, r: u16) {
        let have: Vec<CardId> = s.tk.have.iter().map(|t| t.card).collect();
        let c: Vec<CardId> = offered(self.db, true, self.pool.tribes, self.duos).into_iter()
            .filter(|&c| self.db.def(c).subset & r != 0 && !have.contains(&c)).collect();
        s.tk.have.remove(k);
        if let Some(&x) = self.rng.pick(&c) {
            self.tk_gain(s, x);
        }
    }

    fn satellite(&mut self, s: &mut Seat, a: i32, h: i32) {
        if s.hand.len() >= HAND_MAX {
            return;
        }
        if let Some(c) = self.db.try_id("BG31_171t") {
            let mut m = self.fresh(c);
            m.atk = a;
            m.hp = h;
            m.max_hp = h;
            self.give(s, m);
        }
    }

    /// The Trinket's "get"/repeat part (on gain and at the start of each turn).
    fn tk_get(&mut self, s: &mut Seat, k: usize, first: bool) {
        use Tk::*;
        let db = self.db;
        let tr = s.tk.have[k].clone();
        let d = db.def(tr.card);
        let tier = s.tier;
        let two = if tr.greater { 2 } else { 1 };
        match tr.tk {
            BookMedivh => {
                s.fx.more_spells = s.fx.more_spells.saturating_add(two as u8);
            }
            Compass => {
                let r = tr.m as u16;
                for _ in 0..two {
                    self.rand_get(s, tier, |x| x.races & r != 0);
                }
            }
            MusicBox => self.rand_get(s, tier, |x| x.kw & kw::BATTLECRY != 0),
            Pendant => {
                if let Some(&i) = self.rng.pick(&(0..s.board.len()).collect::<Vec<_>>()) {
                    let c = db.def(s.board[i].card).base.unwrap_or(s.board[i].card);
                    if s.hand.len() < HAND_MAX {
                        let m = self.fresh(c);
                        self.give(s, m);
                    }
                }
            }
            Oilcan => s.tier_cost = (s.tier_cost - 3).max(0),
            SellementalPortrait => self.fresh_get(s, "BGS_115"),
            ScraperSticker => self.rand_get(s, tier, |x| x.kw & kw::MAGNETIC != 0 && x.races & race::MECH != 0),
            GoldPendant => {
                let lim = d.num(0).max(1) as u8;
                let c: Vec<usize> = (0..s.board.len()).filter(|&i| !s.board[i].golden && db.def(s.board[i].card).tier <= lim && db.def(s.board[i].card).golden.is_some()).collect();
                if let Some(&i) = self.rng.pick(&c) {
                    self.make_golden(s, i);
                }
            }
            ChromaticTear if !tr.greater || first => {
                for _ in 0..two {
                    let id = *self.rng.pick(&CHROMA).unwrap();
                    self.fresh_get(s, id);
                }
            }
            PocketCyclone => {
                let n = if tr.greater { if first { 4 } else { 2 } } else { 1 };
                if let Some(e) = db.try_id("BG34_444") {
                    let (a, h) = (db.def(e).num(0), db.def(e).num(1));
                    for _ in 0..n {
                        s.refresh_buffs.push((a, h));
                    }
                }
            }
            SunkenAnchor => {
                for _ in 0..d.num(0).max(1) {
                    let id = *self.rng.pick(&BOUNTIES).unwrap();
                    self.fresh_get(s, id);
                }
            }
            PrivateerPortrait => {
                if first {
                    self.fresh_get(s, "BG33_825");
                }
                for _ in 0..d.num(0).max(1) {
                    let id = *self.rng.pick(&BOUNTIES).unwrap();
                    self.fresh_get(s, id);
                }
            }
            LockboxPortrait => self.lockbox(s, d.num(0).max(1)),
            BallerPortrait if !tr.greater => {
                let id = if self.rng.below(2) == 0 { "BG31_816" } else { "BG31_818" };
                self.fresh_get(s, id);
            }
            BallerPortrait if first => self.fresh_get(s, "BG31_819"),
            RascalSticker => {
                let g = s.board.iter().filter(|m| m.golden).count() as i32;
                s.gold = (s.gold + g * d.num(0).max(1)).min(100);
            }
            OrcestraPortrait => self.fresh_get(s, "BGDUO_119"),
            MechaJaraxxus => {
                for _ in 0..2 {
                    let both = self.random_card(tier, |x| x.kw & kw::MAGNETIC != 0 && x.races & race::MECH != 0 && x.races & race::DEMON != 0);
                    match both {
                        Some(c) if s.hand.len() < HAND_MAX => {
                            let m = self.bought(s, c);
                            self.give(s, m);
                        }
                        Some(c) => self.pool.put_back(db, c),
                        None => self.rand_get(s, tier, |x| x.kw & kw::MAGNETIC != 0 && x.races & race::MECH != 0),
                    }
                }
            }
            PagleRod => self.rand_get(s, 7, |x| x.tier == 7),
            TablewarePortrait => self.fresh_get(s, "BG34_272"),
            Factory => {
                let c = tr.m as CardId;
                if c != 0 && s.hand.len() < HAND_MAX {
                    let m = self.fresh(c);
                    self.give(s, m);
                }
            }
            _ => {}
        }
    }

    /// A Trinket was bought or given.
    pub fn tk_gain(&mut self, s: &mut Seat, c: CardId) {
        use Tk::*;
        let db = self.db;
        let Some((t, g)) = trinket_of(&db.def(c).id) else { return };
        let d = db.def(c);
        let tier = s.tier;
        s.tk.have.push(Tr { card: c, tk: t, greater: g, n: 0, m: 0 });
        let k = s.tk.have.len() - 1;
        // counters
        let n = match t {
            ModelGlobe | TripVouchers | TreasureMap => 2,
            GoldenizerSupply | TickatusSticker => d.num(1).max(d.num(0)).max(1),
            ConchPortrait => d.num(1).max(1),
            BleedingHeart | LuckyTabby | Stormcoil | Earrings | ArchaicScroll | Wand | ChromaticTear
            | BallerPortrait | LavaLamp | Typewriter | DragonheadStaff | RubyTusk | SoulBattery => d.num(1).max(1),
            QmHook => d.num(0).max(1),
            RuneTransmutation => d.num(0).max(18),
            CheeseWheel => 4,
            TomeAncients => d.num(1).max(3),
            StirringRod => d.num(0).max(5),
            _ => 0,
        };
        s.tk.have[k].n = n;
        match t {
            Compass | MinionBait => s.tk.have[k].m = self.common_tribe(s) as i32,
            Factory => {
                let lim = if g { 6 } else { 4 };
                if let Some(x) = self.random_card(lim, |x| x.tier == lim && x.races != 0) {
                    self.pool.put_back(db, x);
                    s.tk.have[k].m = x as i32;
                }
            }
            Panpipes => s.tk.have[k].m = d.num(0).max(1),
            WeightedGauntlet => s.tk.have[k].m = d.num(0).max(1),
            FangAnklet => s.tk.have[k].m = d.num(0).max(1),
            _ => {}
        }
        match t {
            ModelGlobe | Oilcan | TickatusSticker => {}
            _ => self.tk_get(s, k, true),
        }
        match t {
            Oilcan => self.tk_get(s, k, true),
            TickatusSticker => self.prize_discover(s, 3),
            FishPortrait => self.fresh_get(s, "TB_BaconShop_HP_105t"),
            GlowingGauntlet => {
                let (a, h) = (d.num(0), d.num(1));
                s.fx.tavern_atk += a;
                s.fx.tavern_hp += h;
                self.shop_buff_all(s, a, h, |_| true);
                s.tk.seven = true;
            }
            CheeseWheel => {
                let a = d.num(1).max(1);
                s.fx.tavern_atk += a;
                s.fx.tavern_hp += a;
                self.shop_buff_all(s, a, a, |_| true);
            }
            GreatBoar => {
                for _ in 0..if g { 5 } else { 3 } {
                    self.fresh_get(s, "BG20_GEM");
                }
                s.fx.gem_atk += d.num(0);
                s.fx.gem_hp += d.num(1);
            }
            Bobblehead => s.gold = (s.gold + 3).min(100),
            OrnateClock => {
                s.gold = (s.gold + 2).min(100);
                s.tk.delayed.push((1, true, 0));
            }
            Shrine => {
                for i in 0..s.board.len() {
                    if let Some(x) = self.random_card(4, |x| x.tier == 4) {
                        let mut m = self.bought(s, x);
                        m.eid = s.board[i].eid;
                        let old = std::mem::replace(&mut s.board[i], m);
                        self.pool.put_back(db, old.card);
                    }
                }
            }
            Rendle => self.rendle(s),
            Binoculars => {
                for _ in 0..3 {
                    self.rand_get(s, 4, |x| x.tier == 4);
                }
            }
            ConchPortrait => self.fresh_get(s, "BG28_601"),
            TopHat => {
                for t in 1..=3u8 {
                    for _ in 0..2 {
                        self.rand_get(s, t, |x| x.tier == t);
                    }
                }
            }
            OrbUnknown => {
                if g {
                    s.gold = (s.gold + d.num(0).max(4)).min(100);
                }
                let have: Vec<CardId> = s.tk.have.iter().map(|t| t.card).collect();
                let c: Vec<CardId> = offered(db, g, self.pool.tribes, self.duos).into_iter()
                    .filter(|&x| !have.contains(&x) && trinket_of(&db.def(x).id).map(|t| t.0) != Some(OrbUnknown)).collect();
                if let Some(&x) = self.rng.pick(&c) {
                    self.tk_gain(s, x);
                }
            }
            MysteriousOrb => s.gold = (s.gold + d.num(0).max(10)).min(100),
            CoinPortrait => {
                for _ in 0..2 {
                    self.fresh_get(s, "BG36_303");
                }
            }
            RivendarePortrait => self.fresh_get(s, "BG25_354"),
            TipJar => {
                s.gold = (s.gold + 4).min(100);
                s.max_gold += 4;
                s.fx.extra_gold += 4;
            }
            Hearth => {
                let v = d.num(0).max(30);
                for _ in 0..2 {
                    if s.hand.len() >= HAND_MAX {
                        break;
                    }
                    if let Some(x) = self.random_card(6, |x| x.tier == 6) {
                        let mut m = self.bought(s, x);
                        m.atk = v;
                        m.hp = v;
                        m.max_hp = v;
                        self.give(s, m);
                    }
                }
            }
            PoetPortrait => self.fresh_get(s, "BG34_Giant_314"),
            BeatboxerPortrait => self.fresh_get(s, "BG26_149"),
            Whistle => self.whistle(s),
            Honeycomb => {
                s.fx.spell_atk += d.num(0);
                s.fx.spell_hp += d.num(1);
            }
            Multilayer => self.tk_layer(s),
            _ => {}
        }
        let _ = tier;
    }

    /// Rendle Sticker: the highest-Tier minion in the Tavern goes to the hand.
    fn rendle(&mut self, s: &mut Seat) {
        let db = self.db;
        let n = crate::spells::shop_minions(db, s);
        if n == 0 || s.hand.len() >= HAND_MAX {
            return;
        }
        let i = (0..n).max_by_key(|&i| (db.def(s.shop[i]).tier, std::cmp::Reverse(i))).unwrap();
        let c = s.shop.remove(i);
        let b = if i < s.shop_buff.len() { s.shop_buff.remove(i) } else { (0, 0) };
        if i < s.shop_disc.len() {
            s.shop_disc.remove(i);
        }
        let mut m = self.bought(s, c);
        m.buff(b.0, b.1);
        self.give(s, m);
    }

    /// Warband Whistle: a free Refresh of plain copies of your minions (from the pool).
    fn whistle(&mut self, s: &mut Seat) {
        let db = self.db;
        let n = crate::spells::shop_minions(db, s);
        let old: Vec<CardId> = s.shop.drain(..n).collect();
        s.shop_buff.drain(..n.min(s.shop_buff.len()));
        s.shop_disc.drain(..n.min(s.shop_disc.len()));
        for c in old {
            self.pool.put_back(db, c);
        }
        let want: Vec<CardId> = s.board.iter().map(|m| db.def(m.card).base.unwrap_or(m.card)).collect();
        let mut k = 0;
        for c in want.into_iter().take(s.shop_size()) {
            if self.pool.counts.get(c as usize).copied().unwrap_or(0) > 0 {
                self.pool.counts[c as usize] -= 1;
                let b = self.tavern_buff(s, c);
                s.shop.insert(k, c);
                s.shop_buff.insert(k, b);
                s.shop_disc.insert(k, 0);
                k += 1;
            }
        }
    }

    /// Multilayered Shield: keep the spell bonus at +A/+H per different type on the board.
    fn tk_layer(&mut self, s: &mut Seat) {
        let db = self.db;
        let Some(t) = s.tk.have.iter().find(|t| t.tk == Tk::Multilayer) else { return };
        let d = db.def(t.card);
        let types = s.board.iter().fold(0u16, |r, m| r | db.def(m.card).races).count_ones().min(11) as i32;
        let want = (d.num(0) * types, d.num(1) * types);
        s.fx.spell_atk += want.0 - s.tk.layer.0;
        s.fx.spell_hp += want.1 - s.tk.layer.1;
        s.tk.layer = want;
    }

    // ------------------------------------------------------------ shop hooks

    pub(crate) fn tk_start_turn(&mut self, s: &mut Seat) {
        // shops that open this turn
        let mut open = Vec::new();
        s.tk.delayed.retain_mut(|(t, g, gold)| {
            *t -= 1;
            if *t <= 0 {
                open.push((*g, *gold));
                false
            } else {
                true
            }
        });
        for (g, gold) in open {
            s.gold = (s.gold + gold).min(100);
            self.trinket_shop(s, g);
        }
        if s.tk.have.is_empty() {
            return;
        }
        let db = self.db;
        s.tk.bought = 0;
        s.tk.bc_bought = 0;
        s.tk.played = 0;
        s.tk.refreshes = 0;
        s.tk.sold = 0;
        s.tk.wheel = 0;
        s.tk.batteries = 0;
        s.tk.spells_turn = 0;
        let h = std::mem::take(&mut s.tk.honey);
        s.fx.spell_atk -= h.0;
        s.fx.spell_hp -= h.1;
        let mut k = 0;
        while k < s.tk.have.len() {
            let tr = s.tk.have[k].clone();
            let d = db.def(tr.card);
            use Tk::*;
            match tr.tk {
                ModelGlobe => {
                    s.tk.have[k].n -= 1;
                    if s.tk.have[k].n <= 0 {
                        s.tk.have[k].n = 2;
                        s.gold = (s.gold + d.num(1).max(2)).min(100);
                        if s.discover.is_empty() {
                            self.discover_where(s, 6, |x| x.tier == 6);
                        } else if s.fx.more_discovers[0] == 0 {
                            s.fx.more_discovers[0] = 6;
                        }
                    }
                }
                TickatusSticker | ConchPortrait => {
                    s.tk.have[k].n -= 1;
                    if s.tk.have[k].n <= 0 {
                        s.tk.have[k].n = if tr.tk == ConchPortrait { d.num(1).max(1) } else { 3 };
                        if tr.tk == ConchPortrait {
                            self.fresh_get(s, "BG28_601");
                        } else {
                            self.prize_discover(s, 3);
                        }
                    }
                }
                TripVouchers => {
                    s.tk.have[k].n -= 1;
                    if s.tk.have[k].n <= 0 {
                        s.tk.have.remove(k);
                        self.trinket_shop(s, true);
                        continue;
                    }
                }
                TreasureMap if tr.n > 0 => {
                    s.tk.have[k].n -= 1;
                    if s.tk.have[k].n == 0 {
                        s.gold = (s.gold + 10).min(100);
                        s.tk.have[k].n = -1;
                    }
                }
                GlowingCrystal => {
                    let types = s.board.iter().fold(0u16, |r, m| r | db.def(m.card).races).count_ones() as i32;
                    s.gold = (s.gold + types).min(100);
                }
                WeightedGauntlet => s.tk.have[k].m = (s.tk.have[k].m * 2).min(1 << 12),
                _ => self.tk_get(s, k, false),
            }
            k += 1;
        }
        self.tk_splinter(s);
        self.tk_purse(s);
        self.tk_layer(s);
        self.next_discover(s);
    }

    fn tk_splinter(&mut self, s: &mut Seat) {
        let Some(k) = s.tk.have.iter().position(|t| t.tk == Tk::Splinter && t.n == 0) else { return };
        let need = self.db.def(s.tk.have[k].card).num(1).max(15);
        if s.gold >= need && s.hand.len() < HAND_MAX {
            s.tk.have[k].n = 1;
            if let Some(c) = self.random_card(5, |x| x.tier == 5 && x.golden.is_some()) {
                let g = self.db.def(c).golden.unwrap();
                self.pool.put_back(self.db, c);
                let m = self.fresh(g);
                self.give(s, m);
            }
        }
    }

    fn tk_purse(&mut self, s: &mut Seat) {
        let Some(k) = s.tk.have.iter().position(|t| t.tk == Tk::CoinPurse && t.n == 0) else { return };
        let d = self.db.def(s.tk.have[k].card);
        if s.tier as i32 >= d.num(0).max(1) {
            s.tk.have[k].n = 1;
            s.gold = (s.gold + d.num(1)).min(100);
        }
    }

    pub(crate) fn tk_end_turn(&mut self, s: &mut Seat) {
        if s.tk.have.is_empty() {
            return;
        }
        let db = self.db;
        let mut k = 0;
        while k < s.tk.have.len() {
            let tr = s.tk.have[k].clone();
            let d = db.def(tr.card);
            use Tk::*;
            match tr.tk {
                GoldenizerSupply => {
                    s.tk.have[k].n -= 1;
                    if s.tk.have[k].n <= 0 {
                        s.tk.have[k].n = d.num(1).max(1);
                        self.fresh_get(s, "BG34_Treasure_955");
                    }
                }
                GoblinWallet => s.fx.extra_gold += 1,
                Headstone => s.fx.undead_atk += 2,
                Rendle => self.rendle(s),
                GoldMallet => {
                    let gp = s.fx.goldens_played;
                    let (a, h) = (d.num(0) * (1 + gp), d.num(1) * (1 + gp));
                    for m in s.board.iter_mut() {
                        m.buff(a, h);
                    }
                }
                Gyroblade => {
                    let per = if tr.greater { 5 } else { 2 };
                    let x = s.tk.spells_turn * per;
                    self.satellite(s, d.num(0) + x, d.num(1) + x);
                }
                AggemSticker => {
                    for r in LOBBY_TRIBES.iter().copied().chain([race::ABERRATION]) {
                        let c: Vec<usize> = (0..s.board.len()).filter(|&i| db.def(s.board[i].card).races & r != 0).collect();
                        if let Some(&i) = self.rng.pick(&c) {
                            self.play_gems(s, i, d.num(0).max(1), 0);
                        }
                    }
                }
                Panpipes => {
                    let n = tr.m;
                    if let Some(m) = s.board.first_mut() {
                        m.buff(n, n);
                    }
                }
                AccordPortrait => {
                    let mechs: Vec<usize> = (0..s.board.len()).filter(|&i| db.def(s.board[i].card).races & race::MECH != 0).collect();
                    let mut ends = Vec::new();
                    if let Some(&a) = mechs.first() {
                        ends.push(a);
                    }
                    if let Some(&b) = mechs.last() {
                        if !ends.contains(&b) {
                            ends.push(b);
                        }
                    }
                    if let Some(c) = db.try_id("BG26_147") {
                        for i in ends {
                            let m = self.fresh(c);
                            self.magnetize(s, m, i);
                        }
                    }
                }
                MurkEye => {
                    let n = s.board.len();
                    let mut ends = Vec::new();
                    if n > 0 {
                        ends.push(s.board[0].eid);
                    }
                    if n > 1 {
                        ends.push(s.board[n - 1].eid);
                    }
                    for e in ends {
                        if let Some(p) = s.board.iter().position(|m| m.eid == e) {
                            if db.def(s.board[p].card).kw & kw::BATTLECRY != 0 {
                                self.battlecry(s, p);
                            }
                        }
                    }
                }
                Sphere => {
                    let c = s.fx.last_spell;
                    if c != 0 {
                        for _ in 0..d.num(0).max(1) {
                            if s.hand.len() < HAND_MAX {
                                let m = self.fresh(c);
                                self.give(s, m);
                            }
                        }
                    }
                }
                WeightedGauntlet => {
                    let n = tr.m;
                    for m in s.board.iter_mut() {
                        m.buff(n, n);
                    }
                }
                _ => {}
            }
            k += 1;
        }
    }

    /// The Refresh action.
    pub(crate) fn tk_refreshed(&mut self, s: &mut Seat) {
        if s.tk.have.is_empty() {
            return;
        }
        let db = self.db;
        s.tk.refreshes += 1;
        for k in 0..s.tk.have.len() {
            let tr = s.tk.have[k].clone();
            let d = db.def(tr.card);
            match tr.tk {
                Tk::CursedCrystal => self.shop_buff_all(s, d.num(0), d.num(1), |_| true),
                Tk::FrigidBlossom => s.tier_cost = (s.tier_cost - 1).max(0),
                Tk::GuidingCandle if s.tk.refreshes <= 2 => {
                    for i in 0..crate::spells::shop_minions(db, s) {
                        if let Some(c) = self.random_card(6, |x| x.tier == 6) {
                            let old = std::mem::replace(&mut s.shop[i], c);
                            self.pool.put_back(db, old);
                            s.shop_buff[i] = self.tavern_buff(s, c);
                        }
                    }
                }
                Tk::CheeseWheel => {
                    s.tk.have[k].n -= 1;
                    if s.tk.have[k].n <= 0 {
                        s.tk.have[k].n = 4;
                        s.fx.tavern_atk += 1;
                        s.fx.tavern_hp += 1;
                        self.shop_buff_all(s, 1, 1, |_| true);
                    }
                }
                Tk::UpstartEmbers => {
                    let n = crate::spells::shop_minions(db, s);
                    if let Some(i) = (0..n).max_by_key(|&i| db.def(s.shop[i]).hp + s.shop_buff[i].1) {
                        let (a, h) = (db.def(s.shop[i]).atk + s.shop_buff[i].0, db.def(s.shop[i]).hp + s.shop_buff[i].1);
                        s.shop_buff[i].0 += a;
                        s.shop_buff[i].1 += h;
                    }
                }
                _ => {}
            }
        }
    }

    /// After every new Tavern (start of turn and Refresh).
    pub(crate) fn tk_refill(&mut self, s: &mut Seat) {
        if s.tk.have.is_empty() {
            return;
        }
        let db = self.db;
        let tier = s.tier;
        let n0 = crate::spells::shop_minions(db, s);
        let mut extra: Vec<CardId> = Vec::new();
        for tr in s.tk.have.clone() {
            match tr.tk {
                Tk::InnStein => {
                    let t = (tier + 1).min(6);
                    if let Some(c) = self.random_card(t, |x| x.tier == t) {
                        extra.push(c);
                    }
                }
                Tk::MinionBait => {
                    let r = tr.m as u16;
                    for _ in 0..2 {
                        if let Some(c) = self.random_card(tier, |x| x.races & r != 0) {
                            extra.push(c);
                        }
                    }
                }
                Tk::Attractor => {
                    if let Some(c) = self.random_card(tier, |x| x.kw & kw::MAGNETIC != 0 && x.races & race::MECH != 0) {
                        extra.push(c);
                    }
                }
                Tk::Bobblehead if tier >= 3 => {
                    for i in 0..n0 {
                        if db.def(s.shop[i]).tier <= 2 {
                            if let Some(c) = self.random_card(tier, |x| x.tier >= 3) {
                                let old = std::mem::replace(&mut s.shop[i], c);
                                self.pool.put_back(db, old);
                                s.shop_buff[i] = self.tavern_buff(s, c);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        let at = crate::spells::shop_minions(db, s);
        for (j, c) in extra.into_iter().enumerate() {
            let b = self.tavern_buff(s, c);
            s.shop.insert(at + j, c);
            s.shop_buff.insert(at + j, b);
            s.shop_disc.insert(at + j, 0);
        }
    }

    pub(crate) fn tk_bought(&mut self, s: &mut Seat, card: CardId) {
        if s.tk.have.is_empty() {
            return;
        }
        let db = self.db;
        let d = db.def(card);
        let minion = d.ctype == CardType::Minion;
        let first = s.tk.bought == 0;
        s.tk.bought += 1;
        if minion && d.kw & kw::BATTLECRY != 0 {
            s.tk.bc_bought += 1;
        }
        let last = s.hand.len().checked_sub(1).filter(|&h| s.hand[h].card == card);
        for k in 0..s.tk.have.len() {
            let tr = s.tk.have[k].clone();
            match tr.tk {
                Tk::Batteries if minion && s.tk.batteries < 2 => {
                    if let Some(h) = last {
                        s.tk.batteries += 1;
                        let (a, hp) = (s.hand[h].atk, s.hand[h].hp);
                        self.satellite(s, a, hp);
                    }
                }
                Tk::Typewriter if minion && tr.n > 0 && s.hand.len() < HAND_MAX => {
                    s.tk.have[k].n -= 1;
                    let m = self.fresh(card);
                    self.give(s, m);
                }
                Tk::Sleeve => {
                    let want_minion = tr.m == 0;
                    if minion == want_minion {
                        s.gold = (s.gold + db.def(tr.card).num(0).max(1)).min(100);
                        s.tk.have[k].m = 1 - tr.m;
                    }
                }
                Tk::Schematic if minion && d.races & race::MECH != 0 => self.spell_get(s, |x| x.cost >= 2),
                Tk::CommonThread if first && self.duos => {
                    if let Some(h) = last {
                        let mut x = s.hand[h].clone();
                        x.eid = { *self.eid += 1; *self.eid };
                        self.out.push(ToPartner::Pass(x));
                    }
                }
                _ => {}
            }
        }
    }

    pub(crate) fn tk_sold(&mut self, s: &mut Seat, m: &Minion) {
        if s.tk.have.is_empty() {
            return;
        }
        let first = s.tk.sold == 0;
        s.tk.sold += 1;
        for k in 0..s.tk.have.len() {
            match s.tk.have[k].tk {
                Tk::LavaLamp => {
                    s.tk.have[k].n -= 1;
                    if s.tk.have[k].n <= 0 {
                        s.tk.have[k].n = self.db.def(s.tk.have[k].card).num(1).max(1);
                        let t = s.tier;
                        self.rand_get(s, t, |x| x.races & race::ELEMENTAL != 0);
                    }
                }
                Tk::RoadSign if first && self.duos => {
                    let base = self.db.def(m.card).base.unwrap_or(m.card);
                    let mut x = self.fresh(base);
                    x.atk = m.atk;
                    x.hp = m.hp;
                    x.max_hp = m.max_hp;
                    self.out.push(ToPartner::Pass(x));
                }
                _ => {}
            }
        }
        self.tk_splinter(s);
    }

    /// A card was played (`me`: the minion, if any).
    pub(crate) fn tk_card_played(&mut self, s: &mut Seat, card: CardId, me: Option<u32>) {
        if s.tk.have.is_empty() {
            return;
        }
        let db = self.db;
        let d = db.def(card);
        let tier = s.tier;
        let spell = d.ctype == CardType::Spell;
        let tavern = is_tavern_spell(db, card);
        let gem = spell && !tavern;
        if tavern {
            s.tk.spells_turn += 1;
        }
        if me.is_some() {
            s.tk.played += 1;
        }
        let races = if me.is_some() { d.races } else { 0 };
        let mut k = 0;
        while k < s.tk.have.len() {
            let tr = s.tk.have[k].clone();
            let td = db.def(tr.card);
            let (a, h) = (td.num(0), td.num(1));
            use Tk::*;
            match tr.tk {
                Glider => self.tk_buff_tribe(s, race::DRAGON, 1, a, h),
                Phrasebook if me.is_some() => {
                    let v = if tr.greater { 10 } else { 5 };
                    if let Some(x) = s.hand.iter_mut().find(|x| db.def(x.card).ctype == CardType::Minion) {
                        x.buff(v, v);
                    }
                }
                NomiSticker if races & race::ELEMENTAL != 0 => self.tribe_tavern(s, race::ELEMENTAL, a, h),
                ComfyCoffin if tavern => s.fx.undead_atk += if tr.greater { 2 } else { 1 },
                Bloodletter if tavern => {
                    s.fx.tavern_atk += a;
                    s.fx.tavern_hp += h;
                    self.shop_buff_all(s, a, h, |_| true);
                }
                Flippers if tavern => {
                    if let Some(x) = s.hand.iter_mut().find(|x| db.def(x.card).ctype == CardType::Minion) {
                        x.buff(a, h);
                    }
                    if let Some(x) = s.board.first_mut() {
                        x.buff(a, h);
                    }
                }
                MiniShip if tavern => self.tk_buff_tribe(s, race::PIRATE, BOARD_MAX, a, h),
                Baton if tavern => {
                    s.fx.deity.0 += a;
                    s.fx.deity.1 += h;
                }
                Ribbon if spell => {
                    for x in s.board.iter_mut() {
                        x.buff(a, h);
                    }
                }
                Panpipes if spell => s.tk.have[k].m += td.num(0).max(1),
                Earrings | ArchaicScroll | RuneTransmutation if spell => {
                    s.tk.have[k].n -= 1;
                    if s.tk.have[k].n <= 0 {
                        match tr.tk {
                            Earrings => {
                                s.tk.have[k].n = td.num(1).max(1);
                                let g = if tr.greater { 2 } else { 1 };
                                for i in 0..s.board.len() {
                                    self.play_gems(s, i, g, 0);
                                }
                            }
                            ArchaicScroll => {
                                s.tk.have[k].n = td.num(1).max(1);
                                self.rand_get(s, tier, |x| x.races & race::NAGA != 0);
                            }
                            _ => {
                                self.tk_replace(s, k, race::NAGA);
                                continue;
                            }
                        }
                    }
                }
                RubyTusk if gem => {
                    s.tk.have[k].n -= 1;
                    if s.tk.have[k].n <= 0 {
                        self.tk_replace(s, k, race::QUILBOAR);
                        continue;
                    }
                }
                SoulBattery if me.is_some() => {
                    s.tk.have[k].n -= 1;
                    if s.tk.have[k].n <= 0 {
                        self.tk_replace(s, k, race::UNDEAD);
                        continue;
                    }
                }
                WaterWheel if races & race::ELEMENTAL != 0 && s.tk.wheel < 2 => {
                    s.tk.wheel += 1;
                    self.spell_get(s, |_| true);
                }
                Recycling if races & race::ELEMENTAL != 0 => s.fx.free_refreshes += 1,
                BallerPortrait if tr.greater && races & race::ELEMENTAL != 0 => {
                    s.tk.have[k].n -= 1;
                    if s.tk.have[k].n <= 0 {
                        s.tk.have[k].n = td.num(1).max(1);
                        self.fresh_get(s, "BG31_819");
                    }
                }
                ChromaticTear if tr.greater && me.is_some() && d.kw & kw::BATTLECRY != 0 => {
                    s.tk.have[k].n -= 1;
                    if s.tk.have[k].n <= 0 {
                        s.tk.have[k].n = td.num(1).max(1);
                        for _ in 0..2 {
                            let id = *self.rng.pick(&CHROMA).unwrap();
                            self.fresh_get(s, id);
                        }
                    }
                }
                StirringRod if races & race::MURLOC != 0 => {
                    s.tk.have[k].n -= 1;
                    if s.tk.have[k].n <= 0 {
                        s.tk.have[k].n = td.num(0).max(5);
                        for _ in 0..2 {
                            self.spell_get(s, |_| true);
                        }
                    }
                }
                MamaBear if races & race::BEAST != 0 => {
                    if let Some(x) = s.board.iter_mut().find(|x| Some(x.eid) == me) {
                        x.buff(a, h);
                    }
                }
                ReinforcedShield if me.is_some() => {
                    if let Some(x) = s.board.iter_mut().find(|x| Some(x.eid) == me) {
                        x.kw |= kw::DIVINE_SHIELD;
                    }
                }
                FangAnklet if races & race::BEAST != 0 => s.tk.have[k].m += td.num(0).max(1),
                DefShell if me.is_some() && s.tk.played == 1 => {
                    if let Some(x) = s.board.iter_mut().find(|x| Some(x.eid) == me) {
                        x.kw |= kw::DIVINE_SHIELD;
                    }
                }
                _ => {}
            }
            k += 1;
        }
        self.tk_layer(s);
    }

    /// A spell was cast on a friendly minion (`eid`).
    pub(crate) fn tk_spell_on(&mut self, s: &mut Seat, eid: u32) {
        if s.tk.have.is_empty() {
            return;
        }
        let db = self.db;
        for k in 0..s.tk.have.len() {
            let tr = s.tk.have[k].clone();
            let td = db.def(tr.card);
            match tr.tk {
                Tk::Lorewalker => {
                    if let Some(x) = s.board.iter_mut().find(|x| x.eid == eid) {
                        x.buff(td.num(0), td.num(1));
                    }
                }
                Tk::Wand => {
                    s.tk.have[k].n -= 1;
                    if s.tk.have[k].n <= 0 {
                        s.tk.have[k].n = td.num(1).max(1);
                        s.gold = (s.gold + 1).min(100);
                    }
                }
                Tk::Honeycomb => {
                    s.tk.honey.0 += td.num(0);
                    s.tk.honey.1 += td.num(1);
                    s.fx.spell_atk += td.num(0);
                    s.fx.spell_hp += td.num(1);
                }
                _ => {}
            }
        }
    }

    /// A Battlecry triggered (shop).
    pub(crate) fn tk_battlecry(&mut self, s: &mut Seat) {
        for tr in s.tk.have.clone() {
            if tr.tk == Tk::DragonSkull {
                let d = self.db.def(tr.card);
                let n = s.board.len();
                if n > 0 {
                    s.board[0].buff(d.num(0), d.num(1));
                }
                if n > 1 {
                    s.board[n - 1].buff(d.num(0), d.num(1));
                }
            }
        }
    }

    pub(crate) fn tk_gold_spent(&mut self, s: &mut Seat, n: i32) {
        if s.tk.have.is_empty() || n <= 0 {
            return;
        }
        let mut k = 0;
        while k < s.tk.have.len() {
            let tr = s.tk.have[k].clone();
            let d = self.db.def(tr.card);
            match tr.tk {
                Tk::BootyBrew => self.tk_buff_tribe(s, race::PIRATE, 2, d.num(0), d.num(1)),
                Tk::QmHook => {
                    s.tk.have[k].n -= n;
                    if s.tk.have[k].n <= 0 {
                        self.tk_replace(s, k, race::PIRATE);
                        continue;
                    }
                }
                _ => {}
            }
            k += 1;
        }
        self.tk_purse(s);
    }

    /// A card was discarded.
    pub(crate) fn tk_discarded(&mut self, s: &mut Seat) {
        for k in 0..s.tk.have.len() {
            if s.tk.have[k].tk == Tk::TomeAncients {
                s.tk.have[k].n -= 1;
                if s.tk.have[k].n <= 0 {
                    let d = self.db.def(s.tk.have[k].card);
                    s.tk.have[k].n = d.num(1).max(3);
                    s.fx.spell_atk += d.num(0).max(3);
                    s.fx.spell_hp += d.num(0).max(3);
                }
            }
        }
    }

    /// Tavern prices (Warcry Totem, Electrode Attractor).
    pub(crate) fn tk_price(&self, s: &Seat, c: CardId, p: i32) -> i32 {
        if s.tk.have.is_empty() {
            return p;
        }
        let d = self.db.def(c);
        if d.ctype != CardType::Minion {
            return p;
        }
        let mut p = p;
        if s.tk.has(Tk::Attractor) && d.kw & kw::MAGNETIC != 0 && d.races & race::MECH != 0 {
            p = p.min(2);
        }
        if s.tk.has(Tk::WarcryTotem) && d.kw & kw::BATTLECRY != 0 && s.tk.bc_bought < 2 {
            p = 0;
        }
        p
    }

    /// After a combat.
    pub(crate) fn tk_after_combat(&mut self, s: &mut Seat, g: &crate::combat::Gains) {
        if s.tk.have.is_empty() {
            return;
        }
        let db = self.db;
        let tier = s.tier;
        let mut k = 0;
        while k < s.tk.have.len() {
            let tr = s.tk.have[k].clone();
            let td = db.def(tr.card);
            use Tk::*;
            match tr.tk {
                BleedingHeart | LuckyTabby | Stormcoil => {
                    s.tk.have[k].n -= g.deaths;
                    let r = match tr.tk { BleedingHeart => race::UNDEAD, LuckyTabby => race::BEAST, _ => race::MECH };
                    let mut guard = 0;
                    while s.tk.have[k].n <= 0 && guard < 8 {
                        guard += 1;
                        s.tk.have[k].n += td.num(1).max(1);
                        self.rand_get(s, tier, |x| x.races & r != 0);
                    }
                }
                EyeDalaran => {
                    let n = g.died.iter().filter(|&&c| db.def(c).races == 0).count();
                    for _ in 0..n.min(10) {
                        self.spell_get(s, |_| true);
                    }
                }
                DragonheadStaff => {
                    s.tk.have[k].n -= g.attacks;
                    if s.tk.have[k].n <= 0 {
                        self.tk_replace(s, k, race::DRAGON);
                        continue;
                    }
                }
                SoulBattery => {
                    s.tk.have[k].n -= g.summons;
                    if s.tk.have[k].n <= 0 {
                        self.tk_replace(s, k, race::UNDEAD);
                        continue;
                    }
                }
                _ => {}
            }
            k += 1;
        }
    }
}

// ---------------------------------------------------------------- combat

/// Going into combat: "your minions have" Trinkets.
pub fn warband(db: &CardDb, s: &Seat, board: &mut [Minion]) {
    if s.tk.have.is_empty() {
        return;
    }
    for tr in &s.tk.have {
        let d = db.def(tr.card);
        match tr.tk {
            Tk::Urn => {
                for m in board.iter_mut().filter(|m| db.def(m.card).races & race::UNDEAD != 0) {
                    m.atk += d.num(0);
                }
            }
            Tk::Hammer => {
                let k = 1 + s.fx.discards;
                for m in board.iter_mut() {
                    m.buff(d.num(0) * k, d.num(1) * k);
                }
            }
            Tk::Dramaloc => {
                let a = s.hand.iter().filter(|m| db.def(m.card).ctype == CardType::Minion).map(|m| m.atk).max().unwrap_or(0);
                for m in board.iter_mut().filter(|m| db.def(m.card).races & race::MURLOC != 0) {
                    m.atk += a;
                }
            }
            _ => {}
        }
    }
}

/// The Trinkets a warband takes into combat: (behaviour, A, H).
pub fn combat_trinkets(db: &CardDb, s: &Seat) -> Vec<(Tk, i32, i32)> {
    use Tk::*;
    s.tk.have.iter().filter(|t| matches!(t.tk, HolyMallet | TrainingCert | Incense | RivendarePortrait | Anvil
        | Timepiece | ProtRing | Lightfeather | Myrmidon | FangAnklet | StaffScourge | MamaBear | Slamma
        | ReinforcedShield | FaerieScale))
        .map(|t| {
            let d = db.def(t.card);
            match t.tk {
                FangAnklet => (t.tk, t.m, t.m),
                _ => (t.tk, d.num(0), d.num(1)),
            }
        }).collect()
}

fn alive(c: &Combat, side: usize) -> Vec<usize> {
    (0..c.sides[side].board.len()).filter(|&i| c.sides[side].board[i].alive()).collect()
}

fn ends(v: &[usize]) -> Vec<usize> {
    let mut e = Vec::new();
    if let Some(&a) = v.first() {
        e.push(a);
    }
    if let Some(&b) = v.last() {
        if !e.contains(&b) {
            e.push(b);
        }
    }
    e
}

/// Start of Combat Trinkets.
pub fn soc(c: &mut Combat, side: usize) {
    let db = c.db;
    let tks = c.sides[side].tk.clone();
    for (t, a, h) in tks {
        let all = alive(c, side);
        let of = |c: &Combat, r: u16| -> Vec<usize> { all.iter().copied().filter(|&i| db.def(c.sides[side].board[i].card).races & r != 0).collect() };
        match t {
            Tk::HolyMallet => {
                for i in ends(&all) {
                    c.sides[side].board[i].kw |= kw::DIVINE_SHIELD;
                }
            }
            Tk::TrainingCert => {
                let mut v = all.clone();
                v.sort_by_key(|&i| (c.sides[side].board[i].atk, i));
                for i in v.into_iter().take(2) {
                    let m = &mut c.sides[side].board[i];
                    let (x, y) = (m.atk, m.hp);
                    m.buff(x, y);
                }
            }
            Tk::Incense => {
                for i in ends(&of(c, race::UNDEAD)) {
                    c.sides[side].board[i].kw |= kw::REBORN;
                }
            }
            Tk::RivendarePortrait => {
                for i in all.iter().copied() {
                    let m = &mut c.sides[side].board[i];
                    if db.def(m.card).base.map(|b| db.def(b).id.as_str()).unwrap_or(db.def(m.card).id.as_str()) == "BG25_354" {
                        let y = m.hp;
                        m.buff(0, y);
                    }
                }
            }
            Tk::Anvil => {
                for i in all.iter().copied() {
                    let m = &mut c.sides[side].board[i];
                    if db.def(m.card).races == 0 {
                        let (x, y) = (m.atk, m.hp);
                        m.buff(2 * x, 2 * y);
                    }
                }
            }
            Tk::Timepiece => {
                for i in all.iter().copied() {
                    let m = &mut c.sides[side].board[i];
                    let x = m.atk / 2;
                    m.buff(0, x);
                }
            }
            Tk::ProtRing => {
                let mut v = of(c, race::PIRATE);
                c.rng.shuffle(&mut v);
                for i in v.into_iter().take(a.max(1) as usize) {
                    c.sides[side].board[i].kw |= kw::DIVINE_SHIELD;
                }
            }
            Tk::Lightfeather => {
                for i in all.iter().copied() {
                    if c.sides[side].board[i].has(kw::RALLY) {
                        c.sides[side].board[i].kw |= kw::DIVINE_SHIELD;
                    }
                }
            }
            Tk::Myrmidon => {
                for i in ends(&of(c, race::NAGA)) {
                    let m = &mut c.sides[side].board[i];
                    let (x, y) = (m.atk, m.hp);
                    m.buff(x, y);
                }
            }
            Tk::FangAnklet => {
                for i in of(c, race::BEAST) {
                    c.sides[side].board[i].buff(a, h);
                }
            }
            _ => {}
        }
    }
}

/// A minion was summoned in combat at `pos`.
pub fn summoned(c: &mut Combat, side: usize, pos: usize) {
    if c.sides[side].tk.is_empty() || pos >= c.sides[side].board.len() {
        return;
    }
    let db = c.db;
    let races = db.def(c.sides[side].board[pos].card).races;
    for (t, a, h) in c.sides[side].tk.clone() {
        match t {
            Tk::MamaBear if races & race::BEAST != 0 => c.sides[side].board[pos].buff(a, h),
            Tk::Slamma if races & race::BEAST != 0 => {
                let x = c.sides[side].board[pos].atk;
                c.sides[side].board[pos].atk += x;
            }
            Tk::ReinforcedShield if c.sides[side].tkc[0] < h.max(1) => {
                c.sides[side].tkc[0] += 1;
                c.sides[side].board[pos].kw |= kw::DIVINE_SHIELD;
            }
            _ => {}
        }
    }
}

/// A friendly minion attacks (before damage): Faerie Dragon Scale.
pub fn attack(c: &mut Combat, side: usize, ai: usize) {
    if c.sides[side].tk.is_empty() || ai >= c.sides[side].board.len() {
        return;
    }
    let db = c.db;
    for (t, _a, h) in c.sides[side].tk.clone() {
        if t == Tk::FaerieScale && db.def(c.sides[side].board[ai].card).races & race::DRAGON != 0 && c.sides[side].tkc[1] < h.max(1) {
            c.sides[side].tkc[1] += 1;
            c.sides[side].board[ai].kw |= kw::DIVINE_SHIELD;
        }
    }
}

/// Friendly minions died: Staff of the Scourge (Avenge 5).
pub fn deaths(c: &mut Combat, side: usize, dead: &[(usize, Minion)]) {
    if c.sides[side].tk.is_empty() {
        return;
    }
    let db = c.db;
    for (t, _, _) in c.sides[side].tk.clone() {
        if t == Tk::StaffScourge {
            c.sides[side].tkc[2] += dead.len() as i32;
            while c.sides[side].tkc[2] >= 5 {
                c.sides[side].tkc[2] -= 5;
                let v: Vec<usize> = alive(c, side).into_iter()
                    .filter(|&i| db.def(c.sides[side].board[i].card).races & race::UNDEAD != 0 && !c.sides[side].board[i].has(kw::REBORN)).collect();
                if let Some(&i) = c.rng.pick(&v) {
                    c.sides[side].board[i].kw |= kw::REBORN;
                }
            }
        }
    }
}
