//! Card definitions loaded from sim/data/cards_bg.json (exported from the game client).

use serde::Deserialize;
use std::collections::HashMap;

use crate::effects::{classify, Fx};

pub type CardId = u16;

/// Keyword bits (static keywords from card tags; minions carry their own copy).
pub mod kw {
    pub const TAUNT: u32 = 1 << 0;
    pub const DIVINE_SHIELD: u32 = 1 << 1;
    pub const WINDFURY: u32 = 1 << 2;
    pub const MEGA_WINDFURY: u32 = 1 << 3;
    pub const REBORN: u32 = 1 << 4;
    pub const POISONOUS: u32 = 1 << 5;
    pub const VENOMOUS: u32 = 1 << 6;
    pub const STEALTH: u32 = 1 << 7;
    pub const CLEAVE: u32 = 1 << 8;
    pub const RESILIENT: u32 = 1 << 9;
    pub const DEATHRATTLE: u32 = 1 << 10;
    pub const BATTLECRY: u32 = 1 << 11;
    pub const MAGNETIC: u32 = 1 << 12;
    pub const START_OF_COMBAT: u32 = 1 << 13;
    pub const AVENGE: u32 = 1 << 14;
    pub const RALLY: u32 = 1 << 15;
    pub const END_OF_TURN: u32 = 1 << 16;
}

pub mod race {
    pub const BEAST: u16 = 1 << 0;
    pub const DEMON: u16 = 1 << 1;
    pub const DRAGON: u16 = 1 << 2;
    pub const ELEMENTAL: u16 = 1 << 3;
    pub const MECH: u16 = 1 << 4;
    pub const MURLOC: u16 = 1 << 5;
    pub const NAGA: u16 = 1 << 6;
    pub const PIRATE: u16 = 1 << 7;
    pub const QUILBOAR: u16 = 1 << 8;
    pub const UNDEAD: u16 = 1 << 9;
    pub const ABERRATION: u16 = 1 << 10;
    pub const ALL: u16 = 0x7FF;

    pub fn from_name(s: &str) -> u16 {
        match s {
            "Beast" => BEAST, "Demon" => DEMON, "Dragon" => DRAGON, "Elemental" => ELEMENTAL,
            "Mech" => MECH, "Murloc" => MURLOC, "Naga" => NAGA, "Pirate" => PIRATE,
            "Quilboar" => QUILBOAR, "Undead" => UNDEAD, "Aberration" => ABERRATION, "All" => ALL,
            _ => 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CardType { Minion, Spell, Hero, HeroPower, Other }

#[derive(Clone, Debug)]
pub struct CardDef {
    pub id: String,
    pub name: String,
    pub ctype: CardType,
    pub tier: u8,
    pub atk: i32,
    pub hp: i32,
    pub cost: i32,
    pub races: u16,
    pub kw: u32,
    pub pool: bool,
    pub spell_pool: bool,
    pub duos_only: bool,
    pub golden: Option<CardId>,
    pub base: Option<CardId>,
    pub nums: Vec<i32>,
    /// The base card's numbers (a golden card's `nums` are already doubled).
    pub bnums: Vec<i32>,
    pub text: String,
    pub fx: Fx,
    /// Tavern spells: the tribe a spell belongs to (BACON_SUBSET_* tags; 0 = any lobby).
    pub subset: u16,
    /// Tavern spell effect.
    pub spell: crate::spells::Sp,
    /// Shop-phase effect (golden cards inherit their base's).
    pub sfx: crate::shopfx::Sfx,
    /// Heroes: the hero power, starting armor (solo / Duos: ARMOR / TAG_3206) and whether
    /// it can be drafted. Hero powers: passive (HIDE_COST) and the effect.
    pub hero_power: Option<CardId>,
    pub armor: i32,
    pub armor_duos: i32,
    pub drafted: bool,
    pub passive: bool,
    pub hp_fx: crate::heroes::Hp,
    /// Timewarped Tavern cards in the current pool (BACON_TIMEWARPED + TAG_4408, measured):
    /// 1 = Minor set (TAG_4466), 2 = Major set (TAG_4467); 0 otherwise. Their Chronum cost is
    /// `cost`.
    pub tw: u8,
    /// The card this one turns into (BACON_EVOLUTION_CARD_ID; "Power of …" spells: the
    /// hero power they grant).
    pub evolves: Option<CardId>,
    /// Trinkets in the current pool (BACON_TRINKET; SPELL_SCHOOL 11 / 12): 1 = Lesser,
    /// 2 = Greater; 0 otherwise.
    pub trinket: u8,
    /// Text beyond keywords (an effect: Battlecry, Deathrattle, triggers, ...).
    pub effect: bool,
}

impl CardDef {
    pub fn is_golden(&self) -> bool { self.base.is_some() }
    pub fn num(&self, i: usize) -> i32 { self.nums.get(i).copied().unwrap_or(0) }
    /// The base card's number {i} (for "× 2 if golden" code).
    pub fn bnum(&self, i: usize) -> i32 { self.bnums.get(i).copied().unwrap_or(0) }
}

pub struct CardDb {
    pub defs: Vec<CardDef>,
    pub idx: HashMap<String, CardId>,
    pub version: String,
    /// Card-identity slot of each card for the value network: shop-pool minions, Timewarped
    /// cards and pool Tavern spells by card id (sorted; goldens share their base's slot),
    /// other minions the last slot, `NO_SLOT` otherwise (other spells).
    pub slot: Vec<u16>,
    /// Names of the slots: the card ids, then "other".
    pub slot_names: Vec<String>,
    /// Pool minions with Deathrattle (Ghastcoiler's summons), non-golden.
    pub dr_pool: Vec<CardId>,
    /// Every card with the pool flag, in id order (combat effects that pick a random pool
    /// minion filter this instead of all ~6,000 cards).
    pub pooled: Vec<CardId>,
}

pub const NO_SLOT: u16 = u16::MAX;

#[derive(Deserialize)]
struct RawFile { version: String, cards: HashMap<String, RawCard> }

#[derive(Deserialize)]
struct RawCard {
    name: String,
    #[serde(rename = "type")] ctype: Option<String>,
    tier: Option<u8>,
    atk: i32,
    hp: i32,
    cost: i32,
    races: Vec<String>,
    text: String,
    nums: Vec<i32>,
    pool: bool,
    spell_pool: bool,
    duos_only: bool,
    tags: HashMap<String, i64>,
    golden_id: Option<String>,
    base_id: Option<String>,
    #[serde(default)]
    dbf: Option<i64>,
}

impl CardDb {
    pub fn load(path: &str) -> Result<Self, String> {
        let s = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
        Self::from_json(&s)
    }

    pub fn load_default() -> Self {
        let p = concat!(env!("CARGO_MANIFEST_DIR"), "/../data/cards_bg.json");
        Self::load(p).expect("cards_bg.json (run sim/tools/export_cards.py)")
    }

    pub fn from_json(s: &str) -> Result<Self, String> {
        let raw: RawFile = serde_json::from_str(s).map_err(|e| e.to_string())?;
        let mut ids: Vec<&String> = raw.cards.keys().collect();
        ids.sort();
        let idx: HashMap<String, CardId> =
            ids.iter().enumerate().map(|(i, k)| ((*k).clone(), i as CardId)).collect();
        let by_dbf: HashMap<i64, CardId> = ids.iter().filter_map(|k| raw.cards[*k].dbf.map(|d| (d, idx[*k]))).collect();
        let mut defs = Vec::with_capacity(ids.len());
        for id in &ids {
            let r = &raw.cards[*id];
            let t = |n: &str| r.tags.get(n).copied().unwrap_or(0);
            let mut k = 0u32;
            for (tag, bit) in [
                ("TAUNT", kw::TAUNT), ("DIVINE_SHIELD", kw::DIVINE_SHIELD),
                ("WINDFURY", kw::WINDFURY), ("MEGA_WINDFURY", kw::MEGA_WINDFURY),
                ("REBORN", kw::REBORN), ("POISONOUS", kw::POISONOUS), ("VENOMOUS", kw::VENOMOUS),
                ("STEALTH", kw::STEALTH), ("CLEAVE", kw::CLEAVE), ("KEYWORD_RESILIENT", kw::RESILIENT),
                ("DEATHRATTLE", kw::DEATHRATTLE), ("BATTLECRY", kw::BATTLECRY),
                ("MAGNETIC", kw::MAGNETIC), ("START_OF_COMBAT", kw::START_OF_COMBAT),
                ("AVENGE", kw::AVENGE), ("BACON_RALLY", kw::RALLY),
                ("END_OF_TURN_TRIGGER", kw::END_OF_TURN),
            ] {
                if t(tag) != 0 { k |= bit; }
            }
            if t("WINDFURY") >= 3 { k |= kw::MEGA_WINDFURY; }
            let ctype = match r.ctype.as_deref() {
                Some("MINION") => CardType::Minion,
                Some("SPELL") | Some("BATTLEGROUND_SPELL") => CardType::Spell,
                Some("HERO") => CardType::Hero,
                Some("HERO_POWER") => CardType::HeroPower,
                _ => CardType::Other,
            };
            defs.push(CardDef {
                id: (*id).clone(),
                name: r.name.clone(),
                ctype,
                tier: r.tier.unwrap_or(1),
                atk: r.atk,
                hp: r.hp,
                cost: r.cost,
                races: r.races.iter().map(|x| race::from_name(x)).fold(0, |a, b| a | b),
                kw: k,
                pool: r.pool,
                spell_pool: r.spell_pool,
                duos_only: r.duos_only,
                golden: r.golden_id.as_ref().and_then(|g| idx.get(g).copied()),
                base: r.base_id.as_ref().and_then(|g| idx.get(g).copied()),
                // {0}..{3}: the export's numbers, completed from TAG_SCRIPT_DATA_NUM_1..4
                nums: {
                    let mut v = r.nums.clone();
                    for i in 0..4 {
                        let x = t(&format!("TAG_SCRIPT_DATA_NUM_{}", i + 1)) as i32;
                        if x != 0 {
                            if v.len() <= i { v.resize(i + 1, 0); }
                            if v[i] == 0 { v[i] = x; }
                        }
                    }
                    v
                },
                bnums: Vec::new(),
                text: r.text.clone(),
                fx: classify(id),
                subset: [
                    ("BACON_SUBSET_BEAST", race::BEAST), ("BACON_SUBSET_DEMON", race::DEMON),
                    ("BACON_SUBSET_DRAGON", race::DRAGON), ("BACON_SUBSET_ELEMENTALS", race::ELEMENTAL),
                    ("BACON_SUBSET_MECH", race::MECH), ("BACON_SUBSET_MURLOC", race::MURLOC),
                    ("BACON_SUBSET_NAGA", race::NAGA), ("BACON_SUBSET_PIRATE", race::PIRATE),
                    ("BACON_SUBSET_QUILLBOAR", race::QUILBOAR), ("BACON_SUBSET_UNDEAD", race::UNDEAD),
                    ("BACON_SUBSET_ABERRATION", race::ABERRATION),
                ].iter().filter(|(n, _)| t(n) != 0).fold(0, |a, (_, b)| a | b),
                spell: crate::spells::classify(id),
                sfx: crate::shopfx::classify(id),
                hero_power: by_dbf.get(&t("HERO_POWER")).copied(),
                armor: t("ARMOR") as i32,
                armor_duos: if r.duos_only { t("ARMOR") as i32 } else if r.tags.contains_key("TAG_3206") { t("TAG_3206") as i32 } else { (t("ARMOR") as i32 - 2).max(0) },
                drafted: t("BACON_HERO_CAN_BE_DRAFTED") != 0,
                passive: t("HIDE_COST") != 0,
                hp_fx: crate::heroes::classify(id),
                tw: if t("BACON_TIMEWARPED") != 0 && t("TAG_4408") != 0 {
                    if t("TAG_4466") != 0 { 1 } else if t("TAG_4467") != 0 { 2 } else { 0 }
                } else { 0 },
                evolves: by_dbf.get(&t("BACON_EVOLUTION_CARD_ID")).copied(),
                trinket: if t("BACON_TRINKET") != 0 {
                    match t("SPELL_SCHOOL") { 11 => 1, 12 => 2, _ => 0 }
                } else { 0 },
                effect: !keyword_only(&r.text),
            });
        }
        for i in 0..defs.len() {
            // Timewarped Collector: "Also damages adjacent minions" has no CLEAVE tag
            if defs[i].id.starts_with("BG34_Giant_680") || defs[i].id.starts_with("BG31_HERO_811t10") {
                defs[i].kw |= kw::CLEAVE;
            }
            defs[i].bnums = match defs[i].base { Some(b) => defs[b as usize].nums.clone(), None => defs[i].nums.clone() };
            if let Some(b) = defs[i].base {
                if defs[i].sfx == crate::shopfx::Sfx::None {
                    defs[i].sfx = defs[b as usize].sfx;
                }
            }
        }
        // shop-pool minions, Timewarped cards and pool Tavern spells (a hand can hold spells)
        let mut slot_names: Vec<String> = defs.iter()
            .filter(|d| d.base.is_none() && ((d.ctype == CardType::Minion && d.pool) || d.tw != 0
                || (d.ctype == CardType::Spell && d.spell_pool)))
            .map(|d| d.id.clone()).collect();
        slot_names.sort();
        let other = slot_names.len() as u16;
        let pos: HashMap<&str, u16> = slot_names.iter().enumerate().map(|(i, n)| (n.as_str(), i as u16)).collect();
        let slot = defs.iter().map(|d| {
            let base = d.base.map(|b| &defs[b as usize]).unwrap_or(d);
            match pos.get(base.id.as_str()) {
                Some(&p) => p,
                None if d.ctype == CardType::Minion => other,
                None => NO_SLOT,
            }
        }).collect();
        slot_names.push("other".into());
        let dr_pool = (0..defs.len() as CardId).filter(|&i| {
            let d = &defs[i as usize];
            d.pool && d.ctype == CardType::Minion && d.base.is_none() && d.kw & kw::DEATHRATTLE != 0 && d.id != "BGS_008"
        }).collect();
        let pooled = (0..defs.len() as CardId).filter(|&i| defs[i as usize].pool).collect();
        Ok(CardDb { defs, idx, version: raw.version, slot, slot_names, dr_pool, pooled })
    }

    #[inline]
    pub fn def(&self, c: CardId) -> &CardDef { &self.defs[c as usize] }

    pub fn id(&self, s: &str) -> CardId {
        *self.idx.get(s).unwrap_or_else(|| panic!("unknown card id {s}"))
    }

    /// Like `id`, but `None` for an id the card data doesn't have.
    pub fn try_id(&self, s: &str) -> Option<CardId> { self.idx.get(s).copied() }

    /// Golden version of a card (or itself if none).
    pub fn golden_of(&self, c: CardId) -> CardId { self.def(c).golden.unwrap_or(c) }
}

/// Text that is only keywords (handled by the combat engine's keyword flags), or a rule
/// the engine handles outside Fx/Sfx (Prosthetic Hand's Magnetize to Undead:
/// `ShopCtx::can_magnetize`).
pub fn keyword_only(text: &str) -> bool {
    if text.contains("Mechs or Undead") {
        return true;
    }
    let mut t = String::new();
    let mut tag = false;
    for c in text.chars() {
        match c {
            '<' => tag = true,
            '>' => tag = false,
            _ if !tag => t.push(c),
            _ => {}
        }
    }
    let mut t = t.replace("[x]", " ");
    for k in ["Mega-Windfury", "Magnetic", "Divine Shield", "Windfury", "Taunt", "Reborn", "Venomous", "Poisonous", "Stealth", "Cleave", "Resilient"] {
        t = t.replace(k, " ");
    }
    t.chars().all(|c| !c.is_alphanumeric())
}
