//! Shop phase: the shared minion pool and one seat's recruit turn.
//!
//! Numbers (docs/coach/rules.md): gold 3 on turn 1, +1 per turn up to 10, no carry-over;
//! minions cost 3 and sell for 1; refresh 1; freeze free; tier-up base 5/7/8/11/11 (solo)
//! or 5/7/10/13/13 (Duos, verified from logs), −1 at the start of every turn on the same
//! tier; shop size 3/4/4/5/5/6; pool copies 15/15/13/11/9/7/5 by tier; a golden minion holds
//! 3 copies. Duos: passing a hand card costs 1 gold; into a full hand it waits in a queue.
//!
//! Shop-phase card effects are in `shopfx.rs`, Tavern spells in `spells.rs` (see there
//! for what is and isn't modelled). Heroes: `heroes`. Timewarped Tavern: `timewarp`. Not
//! modelled yet: card cost changes.

use crate::cards::{race, CardDb, CardId, CardType};
use crate::spells::{Pending, Sp, SPELL_COPIES};
use crate::minion::Minion;
use crate::shopfx::{SeatFx, Sfx, ToPartner};
use crate::rng::Rng;

pub const COPIES: [u32; 7] = [15, 15, 13, 11, 9, 7, 5];
pub const SHOP_SIZE: [usize; 6] = [3, 4, 4, 5, 5, 6];
pub const HAND_MAX: usize = 10;
pub const BOARD_MAX: usize = 7;
pub const BUY_COST: i32 = 3;
pub const SELL_GOLD: i32 = 1;
pub const REFRESH_COST: i32 = 1;
pub const PASS_COST: i32 = 1;
pub const MAX_TIER: u8 = 6;
/// Tribes with a full set of minions this season (Naga only appears on dual-tribe cards).
pub const LOBBY_TRIBES: [u16; 10] = [
    race::BEAST, race::DEMON, race::DRAGON, race::ELEMENTAL, race::MECH, race::MURLOC,
    race::PIRATE, race::QUILBOAR, race::UNDEAD, race::ABERRATION,
];

/// Base cost to reach tier `to` (2..=6).
pub fn tier_up_base(duos: bool, to: u8) -> i32 {
    const SOLO: [i32; 5] = [5, 7, 8, 11, 11];
    const DUOS: [i32; 5] = [5, 7, 10, 13, 13];
    let i = (to.clamp(2, 6) - 2) as usize;
    if duos { DUOS[i] } else { SOLO[i] }
}

/// Copies of `card`'s base minion that a card holds (golden = 3; tokens = 0).
pub fn copies_of(db: &CardDb, card: CardId) -> (CardId, u32) {
    let d = db.def(card);
    match d.base {
        Some(b) => (b, 3),
        None => (card, 1),
    }
}

/// The shared pool: remaining copies per base minion. Cards in shops, hands, boards,
/// queues and Discover offers are out of the pool.
#[derive(Clone)]
pub struct Pool {
    pub counts: Vec<u32>,
    pub initial: Vec<u32>,
    /// Eligible minions per tier (index tier-1).
    pub by_tier: Vec<Vec<CardId>>,
    /// The lobby's tribes (bit set).
    pub tribes: u16,
    /// Modelled Tavern spells per tier (index tier-1), gated by the lobby's tribes.
    pub spells_by_tier: Vec<Vec<CardId>>,
    /// The lobby's Timewarped cards (unlimited copies; see `timewarp`).
    pub tw: Vec<CardId>,
}

impl Pool {
    /// Pool minions for this lobby: Duos-only cards only in Duos; a tribal minion is in if
    /// any of its tribes is (measured: 5 tribes per lobby; dual-tribe minions bring their
    /// other tribe into shops).
    pub fn new(db: &CardDb, duos: bool, tribes: u16) -> Self {
        let mut counts = vec![0u32; db.defs.len()];
        let mut by_tier = vec![Vec::new(); 7];
        let mut spells_by_tier = vec![Vec::new(); 6];
        for (i, d) in db.defs.iter().enumerate() {
            if d.spell_pool && d.ctype == CardType::Spell && d.spell != Sp::Unmodelled && (1..=6).contains(&d.tier)
                && (!d.duos_only || duos) && (d.subset == 0 || d.subset & tribes != 0) {
                let t = d.tier as usize;
                counts[i] = SPELL_COPIES[t - 1];
                spells_by_tier[t - 1].push(i as CardId);
                continue;
            }
            if !d.pool || d.ctype != CardType::Minion || d.is_golden() || (d.duos_only && !duos) {
                continue;
            }
            if d.races != 0 && d.races & tribes == 0 {
                continue;
            }
            let t = d.tier.clamp(1, 7) as usize;
            counts[i] = COPIES[t - 1];
            by_tier[t - 1].push(i as CardId);
        }
        let tw = crate::timewarp::pool_cards(db, duos, tribes);
        Pool { initial: counts.clone(), counts, by_tier, tribes, spells_by_tier, tw }
    }

    /// Draw up to `n` cards of tier ≤ `max_tier`, weighted by remaining copies.
    pub fn draw(&mut self, rng: &mut Rng, max_tier: u8, n: usize, out: &mut Vec<CardId>) {
        for _ in 0..n {
            let total: u32 = self.by_tier[..max_tier as usize].iter().flatten().map(|&c| self.counts[c as usize]).sum();
            if total == 0 {
                return;
            }
            let mut k = rng.below(total as usize) as u32;
            'pick: for tier in &self.by_tier[..max_tier as usize] {
                for &c in tier {
                    let n = self.counts[c as usize];
                    if k < n {
                        self.counts[c as usize] -= 1;
                        out.push(c);
                        break 'pick;
                    }
                    k -= n;
                }
            }
        }
    }

    /// Draw up to `n` *different* cards of exactly tier `tier` (Discover offers).
    pub fn draw_distinct(&mut self, rng: &mut Rng, tier: u8, n: usize) -> Vec<CardId> {
        let mut out = Vec::new();
        let mut cands: Vec<CardId> = self.by_tier[(tier.clamp(1, 7) - 1) as usize]
            .iter().copied().filter(|&c| self.counts[c as usize] > 0).collect();
        while out.len() < n && !cands.is_empty() {
            let i = rng.below(cands.len());
            let c = cands.swap_remove(i);
            self.counts[c as usize] -= 1;
            out.push(c);
        }
        out
    }

    /// Return a card's copies (golden returns 3 of its base). Tokens return nothing;
    /// generated copies can't fill the pool beyond its start.
    pub fn put_back(&mut self, db: &CardDb, card: CardId) {
        let (base, n) = copies_of(db, card);
        let b = base as usize;
        if self.initial[b] > 0 {
            self.counts[b] = (self.counts[b] + n).min(self.initial[b]);
        }
    }

    /// Draw one Tavern spell of tier ≤ `max_tier`, weighted by remaining copies.
    pub fn draw_spell(&mut self, rng: &mut Rng, max_tier: u8) -> Option<CardId> {
        let c = self.pick_spell(rng, max_tier, |_| true)?;
        self.counts[c as usize] -= 1;
        Some(c)
    }

    /// A random spell matching `pred` (tier ≤ `max_tier`, weighted by copies), not taken.
    pub fn random_spell(&self, db: &CardDb, rng: &mut Rng, max_tier: u8, pred: impl Fn(&crate::cards::CardDef) -> bool) -> Option<CardId> {
        self.pick_spell(rng, max_tier, |c| pred(db.def(c)))
    }

    fn pick_spell(&self, rng: &mut Rng, max_tier: u8, pred: impl Fn(CardId) -> bool) -> Option<CardId> {
        let t = max_tier.clamp(1, 6) as usize;
        let total: u32 = self.spells_by_tier[..t].iter().flatten().filter(|&&c| pred(c)).map(|&c| self.counts[c as usize]).sum();
        if total == 0 {
            return None;
        }
        let mut k = rng.below(total as usize) as u32;
        for &c in self.spells_by_tier[..t].iter().flatten().filter(|&&c| pred(c)) {
            let n = self.counts[c as usize];
            if k < n {
                return Some(c);
            }
            k -= n;
        }
        None
    }
}

/// A shop-phase action. Indices refer to the seat's shop, hand or board.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Buy(u8),
    Sell(u8),
    /// Play hand card `.0` to board position `.1`.
    Play(u8, u8),
    /// Move board minion `.0` to position `.1`.
    Move(u8, u8),
    Refresh,
    Freeze,
    TierUp,
    /// Duos: pass hand card to the teammate (1 gold).
    Pass(u8),
    /// Magnetize hand card `.0` onto board minion `.1`.
    Magnetize(u8, u8),
    /// Pick Discover option.
    Discover(u8),
    /// Use board minion `.0`'s Activate ability on board minion `.1` (Graveyard Skulker,
    /// Scaretaker).
    Activate(u8, u8),
    /// Use the hero power on a target (see `heroes`).
    HeroPower(u8),
    /// Use the second hero power ("Power of …", see `timewarp`).
    HeroPower2(u8),
    EndTurn,
}

/// One player's recruit-phase state.
#[derive(Clone)]
pub struct Seat {
    pub team: usize,
    pub tier: u8,
    pub tier_cost: i32,
    pub gold: i32,
    pub max_gold: i32,
    /// The Tavern: minions first, then spells.
    pub shop: Vec<CardId>,
    /// Stat buffs of each Tavern card (Them Apples, Staff of Enrichment, ...).
    pub shop_buff: Vec<(i32, i32)>,
    /// Cost reductions of each Tavern card (Hostile Haggler, Crooked Banker, Ruthless
    /// Pursuer's Bounties); kept in step with `shop` by `apply` and `refill`.
    pub shop_disc: Vec<i32>,
    pub frozen: bool,
    pub hand: Vec<Minion>,
    pub board: Vec<Minion>,
    /// Discover offer waiting for a pick (cards are out of the pool meanwhile).
    pub discover: Vec<CardId>,
    /// Goldens (eids) whose Triple Reward fires when played from hand.
    pub rewards: Vec<u32>,
    /// Passed cards waiting for hand space.
    pub queue: Vec<Minion>,
    pub done: bool,
    pub actions: u32,
    /// Counters for reports and tests.
    pub stats: SeatStats,
    /// Card-effect state ("this game" bonuses, per-turn flags).
    pub fx: SeatFx,
    /// Gold from the teammate's effects, added when this seat next acts.
    pub bank: i32,
    /// Spell effects due at the start of the next turn.
    pub pending: Vec<Pending>,
    /// Start of Combat spells cast this turn.
    pub soc_spells: Vec<CardId>,
    /// "After the Tavern is Refreshed this game, give a random minion in it +A/+H"
    /// (Easterly Winds, Waveling, En-Djinn Blazer), one entry per effect.
    pub refresh_buffs: Vec<(i32, i32)>,
    /// The hero and its power.
    pub hero: crate::heroes::HeroState,
    /// The current turn (set at its start).
    pub turn: u32,
    /// Second hero power from a Timewarped "Power of …" spell.
    pub hero2: Option<Box<crate::heroes::HeroState>>,
    /// Timewarped Tavern state.
    pub tw: crate::timewarp::TwState,
    /// Darkmoon Prize state.
    pub dm: crate::darkmoon::DmState,
    /// Dark Gift state.
    pub dg: crate::darkgift::DgState,
    /// Quest state (see `quests`).
    pub qs: crate::quests::QState,
    /// Trinket state (see `trinkets`).
    pub tk: crate::trinkets::TState,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SeatStats {
    pub buys: u32,
    pub sells: u32,
    pub refreshes: u32,
    pub tier_ups: u32,
    pub passes: u32,
    pub triples: u32,
    pub gold_spent: i32,
    pub spells: u32,
    pub hero_powers: u32,
}

impl Seat {
    pub fn new(team: usize, duos: bool) -> Self {
        Seat {
            team, tier: 1, tier_cost: tier_up_base(duos, 2) + 1, gold: 0, max_gold: 0,
            shop: Vec::new(), shop_buff: Vec::new(), shop_disc: Vec::new(), frozen: false, hand: Vec::new(), board: Vec::new(),
            discover: Vec::new(), rewards: Vec::new(), queue: Vec::new(), done: false, actions: 0,
            stats: SeatStats::default(), fx: SeatFx::default(), bank: 0,
            pending: Vec::new(), soc_spells: Vec::new(), refresh_buffs: Vec::new(),
            hero: crate::heroes::HeroState::default(), turn: 0, hero2: None,
            tw: crate::timewarp::TwState::default(),
            dm: crate::darkmoon::DmState::default(),
            dg: crate::darkgift::DgState::default(),
            qs: crate::quests::QState::default(),
            tk: crate::trinkets::TState::default(),
        }
    }

    pub fn shop_size(&self) -> usize {
        let n = SHOP_SIZE[(self.tier.clamp(1, 6) - 1) as usize];
        // Timewarped New Recruit: 7 cards = 6 minions + the spell (my judgement)
        let n = if self.tw.seven { n.max(6) } else { n };
        let n = (n + self.dm.extra).min(7);
        // Glowing Gauntlet: the Tavern always has 7 cards (6 minions + the spell)
        let n = if self.tk.seven { n.max(6) } else { n };
        if self.hero.hp == crate::heroes::Hp::Sindragosa { n - 1 } else { n }
    }

    /// What the next Pass costs (Wanderer Cho makes some free).
    pub fn pass_cost(&self) -> i32 {
        if self.fx.free_passes > 0 { 0 } else { PASS_COST }
    }
}

/// Shop-phase rules on one seat. `eid` hands out game-unique entity ids.
pub struct ShopCtx<'a> {
    pub db: &'a CardDb,
    pub pool: &'a mut Pool,
    pub rng: &'a mut Rng,
    pub eid: &'a mut u32,
    pub duos: bool,
    /// Effects on the teammate produced by the last call (`Game` delivers them).
    pub out: Vec<ToPartner>,
}

impl<'a> ShopCtx<'a> {
    pub fn new(db: &'a CardDb, pool: &'a mut Pool, rng: &'a mut Rng, eid: &'a mut u32, duos: bool) -> Self {
        ShopCtx { db, pool, rng, eid, duos, out: Vec::new() }
    }

    pub(crate) fn fresh(&mut self, card: CardId) -> Minion {
        *self.eid += 1;
        Minion::new(self.db, card, *self.eid)
    }

    /// Start of a recruit turn (turn ≥ 1): gold, tier discount, new shop unless frozen,
    /// queued passes into the hand.
    pub fn start_turn(&mut self, s: &mut Seat, turn: u32) -> Vec<ToPartner> {
        s.turn = turn;
        s.max_gold = (2 + turn as i32).min(10) + s.fx.extra_gold;
        s.gold = s.max_gold;
        if s.tier < MAX_TIER {
            s.tier_cost = (s.tier_cost - 1).max(0);
        }
        if s.frozen {
            s.frozen = false;
            // Sindragosa freezes every turn: empty minion slots are filled (my judgement)
            if s.hero.hp == crate::heroes::Hp::Sindragosa {
                let have = crate::spells::shop_minions(self.db, s);
                let mut more = Vec::new();
                self.pool.draw(self.rng, s.tier, s.shop_size().saturating_sub(have), &mut more);
                for (k, c) in more.into_iter().enumerate() {
                    let b = self.tavern_buff(s, c);
                    s.shop.insert(have + k, c);
                    s.shop_buff.insert(have + k, b);
                    s.shop_disc.insert(have + k, 0);
                }
            }
        } else {
            self.refill(s);
        }
        while s.hand.len() < HAND_MAX && !s.queue.is_empty() {
            let m = s.queue.remove(0);
            s.hand.push(m);
        }
        self.check_triples(s);
        s.done = false;
        s.actions = 0;
        self.resolve_pending(s);
        self.start_of_turn(s);
        ShopCtx::hero_reset_turn_flags(s);
        self.hero_start_turn(s);
        self.tw_start_turn(s);
        std::mem::take(&mut self.out)
    }

    /// Return the shop to the pool and draw a fresh one: minions, then one spell.
    pub fn refill(&mut self, s: &mut Seat) {
        for c in s.shop.drain(..) {
            self.pool.put_back(self.db, c);
        }
        let n = s.shop_size();
        self.pool.draw(self.rng, s.tier, n, &mut s.shop);
        // Ysera: an extra Dragon
        if s.hero.hp == crate::heroes::Hp::Ysera {
            if let Some(c) = self.random_card(s.tier, |d| d.races & race::DRAGON != 0) {
                s.shop.push(c);
            }
        }
        self.tw_refill_minions(s);
        if let Some(c) = self.pool.draw_spell(self.rng, s.tier) {
            s.shop.push(c);
        }
        self.tw_refill_spells(s);
        s.shop_buff = s.shop.iter().map(|&c| self.tavern_buff(s, c)).collect();
        s.shop_disc = vec![0; s.shop.len()];
        self.mj_after_refill(s);
        self.qs_refill(s);
        self.tk_refill(s);
        if !s.refresh_buffs.is_empty() {
            self.easterly(s);
        }
    }

    /// Price of Tavern card `c` for seat `s` (minions 3; spells their cost, less Ominous
    /// Seer's discount).
    pub fn price(&self, s: &Seat, c: CardId) -> i32 {
        let p = self.card_price(s, c);
        let p = self.qs_price(s, c, p);
        let p = self.tk_price(s, c, p);
        self.hero_price(s, c, p)
    }

    fn card_price(&self, s: &Seat, c: CardId) -> i32 {
        let d = self.db.def(c);
        let tw = self.mj_discount(s, c);
        if d.spell == Sp::BcUpgrade && crate::starcraft::upgrade_free(self.db, s) {
            0
        } else if d.ctype == CardType::Spell {
            (d.cost - s.fx.spell_discount - s.dm.spell_disc - tw).max(0)
        } else if d.sfx == Sfx::CutRateCrewman {
            2
        } else if d.kw & crate::cards::kw::BATTLECRY != 0 {
            (BUY_COST - s.fx.bc_disc[0] - tw).max(0)
        } else {
            BUY_COST
        }
    }

    /// Price of Tavern slot `i`, with its own cost reduction.
    pub fn price_at(&self, s: &Seat, i: usize) -> i32 {
        (self.price(s, s.shop[i]) - s.shop_disc.get(i).copied().unwrap_or(0)).max(0)
    }

    /// Can the seat afford Tavern slot `i`? (Hasty Excavation costs Health instead.)
    fn affordable(&self, s: &Seat, i: usize) -> bool {
        self.db.def(s.shop[i]).spell == Sp::HastyExcavation || s.gold >= self.price_at(s, i)
    }

    /// Legal actions now. `can_pass`: Duos with a living teammate.
    pub fn legal(&self, s: &Seat, can_pass: bool, out: &mut Vec<Action>) {
        out.clear();
        if !s.discover.is_empty() {
            out.extend((0..s.discover.len()).map(|i| Action::Discover(i as u8)));
            return;
        }
        if s.hand.len() < HAND_MAX {
            out.extend((0..s.shop.len()).filter(|&i| self.affordable(s, i)).map(|i| Action::Buy(i as u8)));
        }
        out.extend((0..s.board.len()).map(|i| Action::Sell(i as u8)));
        for (h, m) in s.hand.iter().enumerate() {
            if m.has(crate::cards::kw::MAGNETIC) && !ShopCtx::locked(s, m.eid) {
                for (b, host) in s.board.iter().enumerate() {
                    if self.can_magnetize(m, host) {
                        out.push(Action::Magnetize(h as u8, b as u8));
                    }
                }
            }
        }
        let mut ts = Vec::new();
        for h in 0..s.hand.len() {
            if ShopCtx::locked(s, s.hand[h].eid) {
                continue;
            }
            if self.is_spell(s.hand[h].card) {
                ts.clear();
                self.spell_targets(s, s.hand[h].card, can_pass, &mut ts);
                out.extend(ts.iter().map(|&t| Action::Play(h as u8, t)));
            } else if s.board.len() < BOARD_MAX {
                for p in 0..=s.board.len() {
                    out.push(Action::Play(h as u8, p as u8));
                }
            }
        }
        for (i, m) in s.board.iter().enumerate() {
            if let Some(cost) = self.activate_cost(m) {
                let sfx = self.db.def(m.card).sfx;
                if let Sfx::Tw(_) = sfx {
                    if s.gold >= cost {
                        self.tw_activate_targets(s, i, out);
                    }
                } else if s.gold >= cost && matches!(sfx, Sfx::CunningChameleon | Sfx::ScaledSovereign | Sfx::CrookedBanker) {
                    out.push(Action::Activate(i as u8, i as u8));
                } else if s.gold >= cost && sfx == Sfx::DecoyConjurer {
                    if s.hand.len() < HAND_MAX && crate::spells::shop_minions(self.db, s) > 0 {
                        out.push(Action::Activate(i as u8, i as u8));
                    }
                } else if s.gold >= cost && matches!(sfx, Sfx::MangledBandit | Sfx::BrainRotter | Sfx::AbyssalEnvoy
                    | Sfx::MindbendingRecruiter | Sfx::ShamblingShadowfiend | Sfx::FacelessNecromancer) {
                    for j in 0..s.hand.len() {
                        out.push(Action::Activate(i as u8, j as u8));
                    }
                } else if s.gold >= cost && matches!(sfx, Sfx::DauntlessAdventurer | Sfx::TempleKeeper) {
                    for j in 0..s.board.len() {
                        if j != i {
                            out.push(Action::Activate(i as u8, j as u8));
                        }
                    }
                } else if s.gold >= cost && sfx == Sfx::Squirky {
                    for (j, x) in s.hand.iter().enumerate() {
                        if crate::spells::gives_stats(self.db.def(x.card)) {
                            out.push(Action::Activate(i as u8, j as u8));
                        }
                    }
                } else if s.gold >= cost && sfx == Sfx::EfficientEngineer {
                    for (j, x) in s.board.iter().enumerate() {
                        if j != i && (x.has(crate::cards::kw::END_OF_TURN) || x.attached.iter().any(|a| matches!(a, crate::minion::Attached::Grow { .. }))) {
                            out.push(Action::Activate(i as u8, j as u8));
                        }
                    }
                } else if s.gold >= cost {
                    for (j, x) in s.board.iter().enumerate() {
                        if j != i && self.db.def(x.card).races & race::UNDEAD != 0 {
                            out.push(Action::Activate(i as u8, j as u8));
                        }
                    }
                }
            }
        }
        for i in 0..s.board.len() {
            for j in 0..s.board.len() {
                if i != j {
                    out.push(Action::Move(i as u8, j as u8));
                }
            }
        }
        self.hero_targets(s, can_pass, out);
        self.hero2_targets(s, can_pass, out);
        if s.gold >= ShopCtx::refresh_cost(s) || s.fx.free_refreshes > 0 || self.malchezaar(s).is_some() {
            out.push(Action::Refresh);
        }
        out.push(Action::Freeze);
        if s.tier < MAX_TIER && s.gold >= s.tier_cost {
            out.push(Action::TierUp);
        }
        if can_pass && s.gold >= s.pass_cost() {
            for (i, m) in s.hand.iter().enumerate() {
                if !m.golden && !ShopCtx::locked(s, m.eid) {
                    out.push(Action::Pass(i as u8));
                }
            }
        }
        out.push(Action::EndTurn);
    }

    /// Apply a legal action. Returns what it does to the teammate (passes, gold, …).
    pub fn apply(&mut self, s: &mut Seat, a: Action) -> Vec<ToPartner> {
        s.actions += 1;
        // callers (tests, tools) may set the shop directly
        s.shop_buff.resize(s.shop.len(), (0, 0));
        s.shop_disc.resize(s.shop.len(), 0);
        let spent0 = s.stats.gold_spent;
        let out = self.apply_inner(s, a);
        let spent = s.stats.gold_spent - spent0;
        if spent > 0 {
            self.gold_spent(s, spent);
        }
        let mut out = out;
        out.extend(std::mem::take(&mut self.out));
        out
    }

    fn apply_inner(&mut self, s: &mut Seat, a: Action) -> Vec<ToPartner> {
        match a {
            Action::Buy(i) => {
                let c = s.shop[i as usize];
                let cost = self.price_at(s, i as usize);
                if self.db.def(c).spell == Sp::HastyExcavation {
                    let n = self.db.def(c).cost;
                    self.hurt(s, n);
                } else {
                    if self.db.def(c).ctype == CardType::Spell {
                        s.fx.spell_discount = 0;
                    } else if self.db.def(c).kw & crate::cards::kw::BATTLECRY != 0 {
                        s.fx.bc_disc = [s.fx.bc_disc[1], 0];
                    }
                    s.gold -= cost;
                    s.stats.gold_spent += cost;
                }
                s.stats.buys += 1;
                let m = self.take_shop(s, i as usize);
                let card = m.card;
                self.give(s, m);
                self.gained(s, card);
                self.bought_for(s, cost);
                self.artisan(s);
                self.hero_bought(s, card);
                self.qs_bought(s, card);
                self.tk_bought(s, card);
                self.mj_bought(s, card);
            }
            Action::Sell(i) => {
                let mut m = s.board.remove(i as usize);
                s.rewards.retain(|&e| e != m.eid);
                let price = if self.db.def(m.card).sfx == Sfx::TortollanBlueShell && s.fx.last_result < 0 {
                    5 * if m.golden { 2 } else { 1 }
                } else {
                    SELL_GOLD
                };
                s.gold = (s.gold + price).min(100);
                s.stats.sells += 1;
                self.sold(s, &m);
                self.after_sell(s);
                self.hero_sold(s, &m);
                self.qs_sold(s, &m);
                self.tk_sold(s, &m);
                if self.duos {
                    self.out.push(ToPartner::Sold(m.atk, m.hp));
                }
                if self.db.def(m.card).sfx == Sfx::JumpingJack && m.sd[3] == 0 && self.duos {
                    // "After the first time this is sold, Pass it."
                    m.sd[3] = 1;
                    self.out.push(ToPartner::Pass(m));
                } else {
                    self.pool.put_back(self.db, m.card);
                }
            }
            Action::Play(h, t) if self.is_spell(s.hand[h as usize].card) => {
                let m = s.hand.remove(h as usize);
                self.linked_used(s, &m);
                for a in &m.attached {
                    if let crate::minion::Attached::SpellExtra { a, h } = a {
                        s.fx.cast_extra.0 += a;
                        s.fx.cast_extra.1 += h;
                    }
                }
                // Proud Privateer: Bounties cast twice (golden: three times)
                let mut times = if crate::spells::is_bounty(self.db, m.card) { 1 + self.privateer(s) } else { 1 };
                // Balinda Stonehearth: spells that target a friendly minion cast again on it
                let on = (t as usize) < s.board.len() && crate::spells::targets_friendly(self.db.def(m.card).spell);
                let eid = if on { s.board[t as usize].eid } else { 0 };
                if on {
                    times *= crate::shopfx::balinda(self.db, &s.board);
                }
                s.tw.cast_sd = m.sd[0];
                for r in 0..times {
                    let t = if on && r > 0 {
                        match s.board.iter().position(|x| x.eid == eid) { Some(p) => p as u8, None => break }
                    } else { t };
                    self.cast(s, m.card, t);
                }
                if on && self.db.def(m.card).spell_pool {
                    self.tw_reflect(s, m.card);
                }
                self.card_played(s, m.card, None);
                if self.db.def(m.card).spell_pool {
                    s.fx.last_spell = m.card;
                }
                self.pool.put_back(self.db, m.card);
                self.check_missions(s);
            }
            Action::Play(h, p) => {
                let mut m = s.hand.remove(h as usize);
                self.linked_used(s, &m);
                m.attached.retain(|a| !matches!(a, crate::minion::Attached::Linked { .. }));
                let eid = m.eid;
                let p = (p as usize).min(s.board.len());
                s.board.insert(p, m);
                self.reward(s, eid);
                self.played(s, p);
                if let Some(p) = s.board.iter().position(|x| x.eid == eid) {
                    self.hero_played(s, p);
                }
            }
            Action::Magnetize(h, b) => {
                let m = s.hand.remove(h as usize);
                self.reward(s, m.eid);
                self.magnetize(s, m, b as usize);
            }
            Action::Move(i, j) => {
                let m = s.board.remove(i as usize);
                s.board.insert((j as usize).min(s.board.len()), m);
            }
            Action::Refresh => {
                if s.fx.free_refreshes > 0 {
                    s.fx.free_refreshes -= 1;
                } else if let Some(i) = self.malchezaar(s) {
                    s.board[i].sd[0] -= 1;
                    self.hurt(s, REFRESH_COST);
                } else {
                    let c = ShopCtx::refresh_cost(s);
                    s.gold -= c;
                    s.stats.gold_spent += c;
                }
                s.stats.refreshes += 1;
                self.refill(s);
                self.tw_refreshed(s);
                self.hero_refreshed(s);
                self.qs_refreshed(s);
                self.tk_refreshed(s);
                self.bd_refreshed(s);
                let f = s.fx.fodder[0];
                s.fx.fodder = [s.fx.fodder[1], s.fx.fodder[2], s.fx.fodder[3], 0];
                if f > 0 {
                    self.feed_fodder(s, f);
                }
            }
            Action::Freeze => s.frozen = !s.frozen,
            Action::TierUp => {
                s.gold -= s.tier_cost;
                s.stats.gold_spent += s.tier_cost;
                s.stats.tier_ups += 1;
                s.tier += 1;
                s.tier_cost = if s.tier < MAX_TIER { tier_up_base(self.duos, s.tier + 1) } else { 0 };
                self.hero_tier_up(s);
            }
            Action::Pass(i) => {
                let cost = s.pass_cost();
                if cost == 0 {
                    s.fx.free_passes -= 1;
                }
                s.gold -= cost;
                s.stats.gold_spent += cost;
                s.stats.passes += 1;
                let mut m = s.hand.remove(i as usize);
                self.linked_used(s, &m);
                m.attached.retain(|a| !matches!(a, crate::minion::Attached::Linked { .. }));
                self.out.push(ToPartner::Pass(m));
            }
            Action::Discover(i) => {
                let opts = std::mem::take(&mut s.discover);
                let mode = std::mem::take(&mut s.fx.disc_mode);
                let gk = if mode == 6 { std::mem::take(&mut s.fx.galakrond) as usize } else { 0 };
                if mode == crate::morefx::DISC_POWER {
                    self.power_picked(s, opts[i as usize]);
                    return std::mem::take(&mut self.out);
                }
                if mode == crate::darkgift::DISC_GIFT {
                    self.gift_picked(s, &opts, i as usize);
                    return std::mem::take(&mut self.out);
                }
                if mode == crate::trinkets::DISC_TRINKET {
                    self.trinket_picked(s, &opts, i as usize);
                    self.next_discover(s);
                    return std::mem::take(&mut self.out);
                }
                if mode == crate::quests::DISC_QUEST {
                    self.quest_picked(s, &opts, i as usize);
                    self.next_discover(s);
                    return std::mem::take(&mut self.out);
                }
                if mode == crate::starcraft::DISC_MORPH || mode == crate::starcraft::DISC_PROTOSS {
                    self.sc_picked(s, mode, opts[i as usize]);
                    self.next_discover(s);
                    return std::mem::take(&mut self.out);
                }
                if mode == crate::darkmoon::DISC_PRIZE {
                    self.prize_picked(s, opts[i as usize]);
                    return std::mem::take(&mut self.out);
                }
                if mode == crate::heroes2::DISC_SECRET {
                    if let Some(x) = crate::effects::secret_from(&self.db.def(opts[i as usize]).id) {
                        s.hero.secrets.push(x);
                    }
                    return std::mem::take(&mut self.out);
                }
                if mode == crate::heroes2::DISC_COPY {
                    // a plain copy: the options weren't taken from the pool
                    let c = opts[i as usize];
                    let x = self.fresh(c);
                    self.give(s, x);
                    self.gained(s, c);
                    self.discovered(s);
                    self.next_discover(s);
                    return std::mem::take(&mut self.out);
                }
                if mode == crate::timewarp::DISC_VISIT {
                    // the Timewarp visit: the pick costs Chronum, the rest stays on offer
                    let c = opts[i as usize];
                    self.tw_bought(s, c);
                    return std::mem::take(&mut self.out);
                }
                for (k, &c) in opts.iter().enumerate() {
                    if mode == 6 {
                        // Galakrond: the pick replaces the chosen Tavern minion
                        if k == i as usize && gk >= 1 && gk - 1 < s.shop.len() {
                            let old = std::mem::replace(&mut s.shop[gk - 1], c);
                            self.pool.put_back(self.db, old);
                            s.shop_buff[gk - 1] = self.tavern_buff(s, c);
                        } else {
                            self.pool.put_back(self.db, c);
                        }
                        continue;
                    }
                    if mode == 4 {
                        // Clunker Junker: the chosen Mech magnetizes to the target
                        if k == i as usize {
                            let e = s.fx.junker;
                            let m = self.bought(s, c);
                            match s.board.iter().position(|x| x.eid == e) {
                                Some(p) => self.magnetize(s, m, p),
                                None => self.give(s, m),
                            }
                        } else {
                            self.pool.put_back(self.db, c);
                        }
                    } else if mode == 3 {
                        // Cunning Chameleon copies the chosen Deathrattle; the card goes back
                        if k == i as usize {
                            let e = s.fx.chameleon;
                            if let Some(m) = s.board.iter_mut().find(|m| m.eid == e) {
                                m.attached.push(crate::minion::Attached::TempDr { card: c });
                            }
                        }
                        self.pool.put_back(self.db, c);
                    } else if k == i as usize {
                        let mut m = self.bought(s, c);
                        match mode {
                            crate::timewarp::DISC_REBORN => m.kw |= crate::cards::kw::REBORN,
                            crate::timewarp::DISC_THIEF => {
                                m.atk = 20;
                                m.hp = 20;
                                m.max_hp = 20;
                            }
                            crate::timewarp::DISC_LOCK => s.hero.locked.push((m.eid, 1)),
                            crate::timewarp::DISC_GOLDEN => {
                                let g = self.db.golden_of(c);
                                if g != c {
                                    let mut x = self.fresh(g);
                                    x.eid = m.eid;
                                    m = x;
                                }
                            }
                            crate::timewarp::DISC_EVOLVE => {
                                // Timewarped Evolution: the target turns into the pick, 40/40
                                let e = std::mem::take(&mut s.tw.target);
                                if let Some(p) = s.board.iter().position(|x| x.eid == e) {
                                    m.atk = 40;
                                    m.hp = 40;
                                    m.max_hp = 40;
                                    let old = std::mem::replace(&mut s.board[p], m);
                                    s.rewards.retain(|&r| r != old.eid);
                                    self.pool.put_back(self.db, old.card);
                                    continue;
                                }
                            }
                            _ => {}
                        }
                        if mode == 1 {
                            // Tomb Turning: it dies if played this turn
                            if let Some(slot) = s.fx.tomb.iter_mut().find(|e| **e == 0) {
                                *slot = m.eid;
                            }
                        }
                        self.give(s, m);
                        self.gained(s, c);
                        if mode == 5 {
                            // Imposing Percussionist: damage equal to its Tier
                            let t = self.db.def(c).tier as i32;
                            self.hurt(s, t);
                        }
                    } else if mode == 2 {
                        // Bargain Bundle: the teammate gets the other options
                        let m = self.bought(s, c);
                        self.out.push(ToPartner::Card(m));
                    } else {
                        self.pool.put_back(self.db, c);
                    }
                }
                self.discovered(s);
                self.next_discover(s);
            }
            Action::Activate(i, j) => self.activate(s, i as usize, j as usize),
            Action::HeroPower(t) => self.hero_power(s, t),
            Action::HeroPower2(t) => self.on_hero2(s, |c, s| c.hero_power(s, t)),
            Action::EndTurn => {
                self.end_of_turn(s);
                s.done = true;
            }
        }
        std::mem::take(&mut self.out)
    }

    /// A golden with a Triple Reward was played: Discover a minion from one tier above.
    fn reward(&mut self, s: &mut Seat, eid: u32) {
        if let Some(k) = s.rewards.iter().position(|&e| e == eid) {
            s.rewards.remove(k);
            let t = (s.tier + 1).min(MAX_TIER);
            let offer = self.pool.draw_distinct(self.rng, t, 3);
            if s.discover.is_empty() {
                s.discover = offer;
            } else {
                for c in offer {
                    self.pool.put_back(self.db, c);
                }
            }
        }
    }

    /// A passed minion arrives: into the hand, or the queue if the hand is full.
    pub fn receive(&mut self, s: &mut Seat, m: Minion) {
        if s.hand.len() < HAND_MAX {
            self.give(s, m);
        } else {
            s.queue.push(m);
        }
    }

    /// Three normal copies (hand + board) merge into a golden in the hand. Its stats are the
    /// golden card's plus the buffs the three copies had; it carries a Triple Reward.
    pub fn check_triples(&mut self, s: &mut Seat) {
        // Mister Clocksworth's Double Time: 2 copies, a Tavern Coin instead of the reward
        let clock = s.hero.hp == crate::heroes::Hp::Clocksworth
            || s.hero2.as_ref().map(|h| h.hp == crate::heroes::Hp::Clocksworth).unwrap_or(false);
        let need = if clock { 2 } else { 3 };
        loop {
            let mut found = None;
            for m in s.hand.iter().chain(s.board.iter()) {
                if m.golden || self.db.def(m.card).golden.is_none() {
                    continue;
                }
                let n = s.hand.iter().chain(s.board.iter()).filter(|x| x.card == m.card).count();
                // the golden goes to the hand: with a full hand (all copies on the board) the
                // triple waits for space (assumption)
                let in_hand = s.hand.iter().filter(|x| x.card == m.card).count().min(need);
                if n >= need && s.hand.len() - in_hand < HAND_MAX {
                    found = Some(m.card);
                    break;
                }
            }
            let Some(card) = found else { return };
            let (mut da, mut dh, mut left) = (0, 0, need);
            let d = self.db.def(card);
            for v in [&mut s.hand, &mut s.board] {
                let mut i = 0;
                while i < v.len() && left > 0 {
                    if v[i].card == card {
                        let m = v.remove(i);
                        da += m.atk - d.atk;
                        dh += m.max_hp - d.hp;
                        left -= 1;
                    } else {
                        i += 1;
                    }
                }
            }
            let mut g = self.fresh(d.golden.unwrap());
            g.atk += da;
            g.hp += dh;
            g.max_hp += dh;
            if clock {
                s.hand.push(g);
                if s.hand.len() < HAND_MAX {
                    let c = self.token("BG28_810");
                    s.hand.push(c);
                }
            } else {
                s.rewards.push(g.eid);
                s.hand.push(g);
            }
            s.stats.triples += 1;
        }
    }
}
