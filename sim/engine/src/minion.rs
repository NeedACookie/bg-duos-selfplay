//! A minion instance (in shop, hand, board or combat).

use crate::cards::{kw, CardDb, CardId};

/// Extra effects attached by enchantments (not part of the card's own text).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Attached {
    /// Unholy Ritual: "Deathrattle: Summon one 1/1 Skeleton."
    RitualSkeleton,
    /// Golemancy: "Deathrattle: Summon a Golem with this minion's stats."
    Golemancy,
    /// A Magnetic minion merged into this one (its shop effects keep working; `dr`: it has
    /// a Deathrattle).
    Magnet { card: CardId, dr: bool },
    /// Echoing Roar / Dragonstorm: "At the end of your turn, gain +a/+h."
    Grow { a: i32, h: i32 },
    /// Cunning Chameleon: a copied Deathrattle (of `card`) until next turn.
    TempDr { card: CardId },
    /// Squirky: this Tavern spell (in the hand) gives an extra +a/+h.
    SpellExtra { a: i32, h: i32 },
    /// Wandering Willbreaker / Faceless Operative: after `keep` cards of this group are
    /// played (or Passed), the rest are discarded.
    Linked { group: u32, keep: u8 },
    /// Timewarped Graverobber: "Deathrattle: Summon `card`" until next turn.
    TempSummon { card: CardId },
    /// A Dark Gift (code `g`, see `darkgift`) and its counter.
    Gift { g: u8, n: u8 },
}

impl Attached {
    pub fn is_deathrattle(&self) -> bool {
        match self {
            Attached::Gift { g, .. } => crate::darkgift::is_dr(*g),
            _ => !matches!(self, Attached::Magnet { dr: false, .. } | Attached::Grow { .. } | Attached::SpellExtra { .. } | Attached::Linked { .. }),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Minion {
    /// Unique per game/combat (stable identity while positions shift).
    pub eid: u32,
    pub card: CardId,
    pub atk: i32,
    pub hp: i32,
    pub max_hp: i32,
    pub kw: u32,
    pub golden: bool,
    pub attached: Vec<Attached>,
    /// Combat-only: has this minion been marked destroyed (e.g. poison) regardless of hp.
    pub doomed: bool,
    /// Card counters ({0}/{1} in the text, e.g. U'cha's Monkey stats).
    pub sd: [i32; 4],
    /// Avenge progress (friendly deaths counted since the last trigger).
    pub avenge: i32,
    /// Chosen by Teron's Rapid Reanimation: destroyed at Start of Combat, then resummoned.
    pub marked: bool,
    /// Combat-only: entity id of the enemy minion whose attack killed this (0: none).
    pub killer: u32,
    /// Keywords given "until next turn" (Elemental Invocations), removed at the start of
    /// the next recruit turn.
    pub temp: u32,
}

impl Minion {
    pub fn new(db: &CardDb, card: CardId, eid: u32) -> Self {
        let d = db.def(card);
        Minion {
            eid,
            card,
            atk: d.atk,
            hp: d.hp,
            max_hp: d.hp,
            kw: d.kw,
            golden: d.is_golden(),
            attached: Vec::new(),
            doomed: false,
            sd: [d.num(0), d.num(1), d.num(2), d.num(3)],
            avenge: 0,
            marked: false,
            killer: 0,
            temp: 0,
        }
    }

    #[inline] pub fn has(&self, k: u32) -> bool { self.kw & k != 0 }
    #[inline] pub fn alive(&self) -> bool { self.hp > 0 && !self.doomed }

    pub fn has_deathrattle(&self) -> bool {
        self.has(kw::DEATHRATTLE) || self.attached.iter().any(Attached::is_deathrattle)
    }

    /// Attacks per attack turn.
    pub fn attacks_per_turn(&self) -> u8 {
        if self.has(kw::MEGA_WINDFURY) { 4 } else if self.has(kw::WINDFURY) { 2 } else { 1 }
    }

    pub fn buff(&mut self, a: i32, h: i32) {
        self.atk += a;
        self.hp += h;
        self.max_hp += h;
    }
}
