//! The Timewarped Tavern (Season 12+ mechanic): visits where Chronum buys Timewarped cards.
//!
//! Measured from the user's logs (7 games, 13 offers):
//! - Visits on round 6 (Minor Timewarp) and round 9 (Major). The GameEntity has
//!   BACON_TOTAL_TIMEWARPS_FOR_GAME = 2.
//! - A visit is a choice from "Timewarped Tavern System" (BG34_BlackMarket) of 5 cards: two
//!   that cost 2 Chronum and three that cost 1 (each with BACON_OVERRIDE_BG_COST). Every Minor
//!   offer had exactly one "Power of …" card (always a 1-cost one). With 2 Chronum: a 2-cost
//!   pick ends the visit; a 1-cost pick is followed by a choice between the other two 1-cost
//!   cards.
//! - Offered cards are BACON_TIMEWARPED cards with TAG_4408 (the current pool, 215 cards),
//!   TAG_4466 = Minor / TAG_4467 = Major, and their tribe (BACON_SUBSET_*) is in the lobby.
//! - The chosen card goes to the hand (MAXHANDSIZE is 99 during the visit); "Casts When
//!   Bought" cards resolve at once.
//!
//! From docs/coach: 2 Chronum per visit, unspent Chronum is lost, Timewarped copies don't
//! triple with the normal minion, Timewarped Voidpriest is banned in Duos.
//!
//! Assumptions (my judgement):
//! - The visit opens at the start of the round's shop phase, before other actions; every
//!   seat visits; the picks are mandatory (the client's choice has CountMin=1).
//! - Copies are unlimited (no Timewarp pool counts) and offers are uniform over the cards.
//! - A card that doesn't fit in a full hand waits in the pass queue (next turn).
//! - 2-cost "Power of …" cards appear in the 2-cost slots.
//! - Cards whose effects are not modelled (Dark Gifts, Darkmoon Prizes, Trinkets, Spellcraft,
//!   tier 7, last game's warband) are left out of the pool.

use crate::cards::{CardDb, CardDef, CardId, CardType};
use crate::heroes::HeroState;
use crate::shop::{Action, Seat, ShopCtx, HAND_MAX};
use crate::spells::Sp;

/// Rounds with a visit: (turn, 1 = Minor / 2 = Major).
pub const VISITS: [(u32, u8); 2] = [(6, 1), (9, 2)];
/// Chronum per visit.
pub const CHRONUM: i32 = 2;
/// Discover mode of a visit's offer (see `Action::Discover`).
pub const DISC_VISIT: u8 = 7;

/// A seat's Timewarp state.
#[derive(Clone, Debug, Default)]
pub struct TwState {
    /// Chronum left in the current visit.
    pub chronum: i32,
    /// The current offer's cards not bought yet (the open Discover shows the affordable
    /// ones).
    pub rest: Vec<CardId>,
    /// Timewarped Investment: extra Chronum at the next visit.
    pub invest: i32,
    /// "Repeat at the start of each turn": Enchanted Lassos and Evolving Taverns to get.
    pub lasso: i32,
    pub evolving: i32,
    /// Timewarped New Recruit: the Tavern always has 7 cards.
    pub seven: bool,
    /// Discovers waiting after the open one (see `Wait`).
    pub more: Vec<Wait>,
    /// The friendly minion a Discover acts on (Timewarped Evolution).
    pub target: u32,
    /// Visits made this game.
    pub visits: u32,
    /// The counter of the hand card being cast (Timewarped Piggy Bank's improvement).
    pub cast_sd: i32,
    /// Cards bought in visits this game (reports).
    pub bought: Vec<CardId>,
    /// Timewarped Winners that survived the last combat (eids).
    pub survived: Vec<u32>,
    /// Timewarped Boars that died this game.
    pub boars: i32,
    /// Battlecries triggered this game (Timewarped Murky).
    pub battlecries: i32,
    /// Stone Age Slab: the next minion bought this turn (stat factors, one per Activate).
    pub slab: Vec<i32>,
}

/// Queued Timewarp Discovers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wait {
    /// 3 Timewarped cards of a set (1 Minor / 2 Major) and Chronum cost; `lock`: the pick is
    /// locked in the hand for a turn (Beanstalk).
    Tw { set: u8, cost: i32, lock: bool, minions: bool },
    /// 3 minions of exactly your Tier (Timewarped On the House).
    Tier,
    /// 3 Magnetic Mechs (Timewarped Clunker).
    Magnetic,
    /// 3 Tier 7 minions (Timewarped Ritual's second Discover).
    Tier7,
}

/// Discover modes used here (`SeatFx::disc_mode`).
pub const DISC_REBORN: u8 = 8;
pub const DISC_EVOLVE: u8 = 9;
pub const DISC_THIEF: u8 = 10;
pub const DISC_LOCK: u8 = 11;
/// The pick comes Golden (Timewarped Deliverer).
pub const DISC_GOLDEN: u8 = 12;

/// Minions whose text is only keywords (nothing to model).
const VANILLA: [&str; 2] = ["BG34_Giant_007", "BG37_Giant_532"];

/// Is a Timewarped card's effect modelled (so it may be offered)?
pub fn modelled(db: &CardDb, d: &CardDef) -> bool {
    match d.ctype {
        CardType::Spell => match d.spell {
            Sp::Unmodelled => false,
            Sp::PowerOf => d.evolves.map(|p| db.def(p).hp_fx != crate::heroes::Hp::None).unwrap_or(false),
            _ => true,
        },
        CardType::Minion => {
            d.sfx != crate::shopfx::Sfx::None || d.fx != crate::effects::Fx::None || VANILLA.contains(&d.id.as_str())
        }
        _ => false,
    }
}

/// The lobby's Timewarp pool: modelled current-pool cards whose tribe is in the lobby.
pub fn pool_cards(db: &CardDb, duos: bool, tribes: u16) -> Vec<CardId> {
    (0..db.defs.len() as CardId).filter(|&c| {
        let d = db.def(c);
        d.tw != 0 && d.base.is_none() && (d.subset == 0 || d.subset & tribes != 0)
            && !(duos && d.id == "BG37_Giant_529") && (1..=2).contains(&d.cost) && modelled(db, d)
    }).collect()
}

fn is_power(d: &CardDef) -> bool {
    d.spell == Sp::PowerOf
}

impl ShopCtx<'_> {
    fn tw_cards(&self, set: u8, pred: impl Fn(&CardDef) -> bool) -> Vec<CardId> {
        self.pool.tw.iter().copied().filter(|&c| { let d = self.db.def(c); d.tw == set && pred(d) }).collect()
    }

    /// `n` different random cards from `cands`.
    fn tw_pick(&mut self, mut cands: Vec<CardId>, n: usize, out: &mut Vec<CardId>) {
        cands.retain(|c| !out.contains(c));
        while out.len() < n && !cands.is_empty() {
            let i = self.rng.below(cands.len());
            out.push(cands.swap_remove(i));
        }
    }

    /// A visit's offer: two 2-cost cards, then three 1-cost cards (Minor: one of them a
    /// "Power of …").
    pub fn tw_offer(&mut self, set: u8) -> Vec<CardId> {
        let mut out = Vec::new();
        let two = self.tw_cards(set, |d| d.cost == 2);
        self.tw_pick(two, 2, &mut out);
        let k = out.len();
        if set == 1 {
            let p = self.tw_cards(set, |d| d.cost == 1 && is_power(d));
            self.tw_pick(p, k + 1, &mut out);
        }
        let one = self.tw_cards(set, |d| d.cost == 1 && !is_power(d));
        self.tw_pick(one, k + 3, &mut out);
        out
    }

    /// Open a visit to the Minor (1) or Major (2) Timewarp.
    pub fn tw_visit(&mut self, s: &mut Seat, set: u8) {
        s.tw.visits += 1;
        s.tw.chronum = CHRONUM + std::mem::take(&mut s.tw.invest);
        s.tw.rest = self.tw_offer(set);
        self.tw_next(s);
    }

    /// Show the affordable rest of the visit's offer, or end the visit.
    fn tw_next(&mut self, s: &mut Seat) {
        let db = self.db;
        let ch = s.tw.chronum;
        let opts: Vec<CardId> = s.tw.rest.iter().copied().filter(|&c| db.def(c).cost <= ch).collect();
        if opts.is_empty() {
            s.tw.rest.clear();
            s.tw.chronum = 0;
            self.next_discover(s);
            return;
        }
        if s.discover.is_empty() {
            s.discover = opts;
            s.fx.disc_mode = DISC_VISIT;
        }
    }

    /// The visit's pick `c` (from `Action::Discover`).
    pub(crate) fn tw_bought(&mut self, s: &mut Seat, c: CardId) {
        let d = self.db.def(c);
        s.tw.chronum -= d.cost;
        s.tw.bought.push(c);
        if let Some(k) = s.tw.rest.iter().position(|&x| x == c) {
            s.tw.rest.remove(k);
        }
        self.tw_get(s, c);
        if s.discover.is_empty() {
            self.tw_next(s);
        }
    }

    /// Get a Timewarped card: "Casts When Bought" spells resolve, others go to the hand
    /// (or the queue when it is full).
    pub fn tw_get(&mut self, s: &mut Seat, c: CardId) {
        let d = self.db.def(c);
        if matches!(d.spell, Sp::PowerOf | Sp::TwInvestment | Sp::TwArmorStash) {
            self.cast(s, c, 0);
            return;
        }
        let m = self.bought(s, c);
        if s.hand.len() < HAND_MAX {
            self.give(s, m);
            self.gained(s, c);
        } else {
            s.queue.push(m);
        }
    }

    /// Start of the seat's turn: "repeat at the start of each turn" cards, Piggy Banks
    /// improve, and the round's visit opens.
    pub fn tw_start_turn(&mut self, s: &mut Seat) {
        for _ in 0..s.tw.lasso {
            self.get_fresh(s, "BG28_512");
        }
        for _ in 0..s.tw.evolving {
            self.get_fresh(s, "BGS_Treasures_006");
        }
        for m in s.hand.iter_mut() {
            if self.db.def(m.card).spell == Sp::TwPiggyBank {
                m.sd[0] += 1;
            }
        }
        self.tw_minions_start_turn(s);
        if let Some(&(_, set)) = VISITS.iter().find(|v| v.0 == s.turn) {
            self.tw_visit(s, set);
        }
    }

    /// Evolving Tavern: each Tavern minion is replaced by a random one of a Tier higher
    /// (the spell slot stays).
    pub(crate) fn evolve_tavern(&mut self, s: &mut Seat) {
        let n = crate::spells::shop_minions(self.db, s);
        for i in 0..n {
            let old = s.shop[i];
            let t = (self.db.def(old).tier + 1).min(6);
            if let Some(c) = self.random_card(t, |x| x.tier == t) {
                s.shop[i] = c;
                self.pool.put_back(self.db, old);
                s.shop_buff[i] = self.tavern_buff(s, c);
            }
        }
    }

    /// Open the next queued Timewarp Discover (called by `next_discover`); a visit that
    /// waited for another Discover resumes first.
    pub(crate) fn tw_more(&mut self, s: &mut Seat) -> bool {
        if s.discover.is_empty() && !s.tw.rest.is_empty() {
            self.tw_next(s);
            if !s.discover.is_empty() {
                return true;
            }
        }
        while s.discover.is_empty() {
            let Some(w) = (if s.tw.more.is_empty() { None } else { Some(s.tw.more.remove(0)) }) else { return false };
            match w {
                Wait::Tw { set, cost, lock, minions } => {
                    let cands = self.tw_cards(set, |d| d.cost == cost && (!minions || d.ctype == CardType::Minion));
                    let mut out = Vec::new();
                    self.tw_pick(cands, 3, &mut out);
                    if !out.is_empty() {
                        s.discover = out;
                        s.fx.disc_mode = if lock { DISC_LOCK } else { 0 };
                    }
                }
                Wait::Tier => {
                    let t = s.tier;
                    self.discover_where(s, t, |x| x.tier == t);
                }
                Wait::Magnetic => {
                    let t = s.tier;
                    self.discover_where(s, t, |x| x.races & crate::cards::race::MECH != 0 && x.kw & crate::cards::kw::MAGNETIC != 0);
                }
                Wait::Tier7 => self.discover_where(s, 7, |x| x.tier == 7),
            }
        }
        true
    }

    /// "Power of …": make the spell's hero power the seat's second one.
    pub(crate) fn power_of(&mut self, s: &mut Seat, card: CardId) {
        let Some(p) = self.db.def(card).evolves else { return };
        let h = HeroState::with_power(self.db, 0, p);
        s.hero2 = Some(Box::new(h));
        self.on_hero2(s, |c, s| c.hero_given(s));
    }

    /// Run `f` with the second hero power in `s.hero` (no-op without one).
    pub fn on_hero2(&mut self, s: &mut Seat, f: impl FnOnce(&mut Self, &mut Seat)) {
        if let Some(mut h2) = s.hero2.take() {
            std::mem::swap(&mut s.hero, &mut h2);
            f(self, s);
            std::mem::swap(&mut s.hero, &mut h2);
            s.hero2 = Some(h2);
        }
    }

    /// Legal `HeroPower2` actions (the second hero power's targets).
    pub fn hero2_targets(&self, s: &Seat, can_pass: bool, out: &mut Vec<Action>) {
        if let Some(h2) = &s.hero2 {
            self.power_targets(s, h2, true, can_pass, out);
        }
    }
}

/// The seat as seen by its second hero power (for the bot's choice and combat).
pub fn as_hero2(s: &Seat) -> Option<Seat> {
    let h2 = s.hero2.as_ref()?;
    let mut t = s.clone();
    t.hero = (**h2).clone();
    t.hero2 = None;
    Some(t)
}

/// Rule-bot value of a Timewarped card (my judgement, in stat points like `bots::value`;
/// the learned policy replaces it later).
pub fn value(db: &CardDb, s: &Seat, c: CardId) -> f32 {
    let d = db.def(c);
    if d.ctype == CardType::Minion {
        return crate::bots::value(db, c, d.atk, d.hp) + 6.0;
    }
    let tier = s.tier as f32;
    match d.spell {
        Sp::PowerOf => 22.0,
        Sp::TwInvestment => 10.0,
        Sp::TwArmorStash => 12.0,
        Sp::TwNewRecruit => 20.0,
        Sp::TwPiggyBank => 8.0,
        Sp::TwLasso | Sp::TwEvolvingTavern => 22.0,
        Sp::TwTrainee => 12.0,
        Sp::TwBeanstalk => 24.0,
        Sp::TwChefsChoice => 30.0,
        Sp::TwCorpse | Sp::TwThief => 30.0,
        Sp::TwEvolution => 40.0,
        Sp::TwRatInACage => 16.0 + 2.0 * tier,
        Sp::TwRevelation => 30.0,
        Sp::TwStory => 22.0,
        Sp::TwBananas => 36.0,
        Sp::TwGoldenizer => 40.0,
        Sp::TwOnTheHouse => 45.0,
        Sp::TwStrikeOil => 40.0,
        // Dark Gift spells: a minion with a Gift (my judgement)
        Sp::TwTelescope => 18.0 + 3.0 * tier,
        Sp::TwFuel => 2.0 * (25.0 + 15.0),
        Sp::TwRite => 25.0 + 3.0 * tier,
        _ => 10.0,
    }
}

/// Rule bot: the visit pick. A 2-cost card must beat the best two 1-cost cards together.
pub fn choose(db: &CardDb, s: &Seat) -> usize {
    let opts = &s.discover;
    let v: Vec<f32> = opts.iter().map(|&c| value(db, s, c)).collect();
    let mut ones: Vec<(f32, usize)> = (0..opts.len()).filter(|&i| db.def(opts[i]).cost == 1).map(|i| (v[i], i)).collect();
    ones.sort_by(|a, b| b.0.total_cmp(&a.0));
    let best_two = (0..opts.len()).filter(|&i| db.def(opts[i]).cost == 2).max_by(|&a, &b| v[a].total_cmp(&v[b]));
    let pair = ones.iter().take(2).map(|x| x.0).sum::<f32>();
    match (best_two, ones.first()) {
        (Some(t), Some(o)) if s.tw.chronum >= 2 && v[t] > pair => { let _ = o; t }
        (_, Some(o)) => o.1,
        (Some(t), None) => t,
        (None, None) => 0,
    }
}

/// Rule bot: a second-hero-power use worth its price (see `heroes::choice`).
pub fn choice2(db: &CardDb, s: &Seat, legal: &[Action], free_only: bool) -> Option<Action> {
    let t = as_hero2(s)?;
    let mapped: Vec<Action> = legal.iter().filter_map(|a| match a { Action::HeroPower2(x) => Some(Action::HeroPower(*x)), _ => None }).collect();
    if mapped.is_empty() {
        return None;
    }
    match crate::heroes::choice(db, &t, &mapped, free_only)? {
        Action::HeroPower(x) => Some(Action::HeroPower2(x)),
        _ => None,
    }
}
