//! Dark Gifts: bonuses a Discovered minion comes with (`BG36_MidGameEffect_000t{N}` in the
//! card data; `N` is the Gift's code here, 1 for the bare `_000t`). A Gift rides on the
//! minion as `Attached::Gift { g, n }` (`n`: a per-minion counter).
//!
//! Sources: Xavius and Tras'tath (heroes), Timewarped Telescope / Fuel / Rite of Atrocity
//! (spells), Timewarped Wallow (Activate) and Sr. Scout (sold).
//!
//! The validation harness maps the logged Gift enchantments (`..._000t{N}e*`, see
//! `code_logged`) to the same Gifts, so the combat Gifts are checked against real games.
//!
//! Assumptions (my judgement):
//! - A Gift Discover offers 3 minions with a random modelled Gift each; the bot picks by
//!   stats plus a Gift value. "Tier N" means exactly N; "a minion" means your Tier or lower.
//! - Xavius: on turns 4, 8, 12, …; Tras'tath's Tier 5 pick is locked in the hand until
//!   turn 7.
//! - Timewarped Rite of Atrocity: a plain copy of the target with the best of 3 Gifts.
//! - Timewarped Sr. Scout: Tier {0} = 2 and +1 each turn, up to 6.
//! - Gift Start of Combat effects resolve in board order with the minions' own (measured
//!   once); a minion's own effect goes before its Gift's (my judgement).
//! - Battle Scars / Spell Siphon / Desecration count the seat's Battlecries, spells cast
//!   (Prizes included) and discards; the bonus is added when the warband goes into combat.
//!
//! Not modelled (never offered): Toreth's Blessing (multi-hit Divine Shield), Time
//! Turning, Amalgamation (all types), Death's Embrace (no seat Deathrattle count),
//! Tarecgosa's Blessing, Invulnerability, Sunken Persistence, Polarization, Efficiency.

use crate::cards::{kw, race, CardDb, CardId};
use crate::combat::{Combat, Rand};
use crate::effects::cards_to_hand;
use crate::minion::{Attached, Minion};
use crate::shop::{Seat, ShopCtx, HAND_MAX};

/// Discover mode: a minion that comes with the Gift in `Seat.dg.offer` (same slot).
pub const DISC_GIFT: u8 = 17;

/// Gifts the engine models (and offers).
pub const GIFTS: [u8; 33] = [1, 2, 3, 4, 5, 7, 9, 10, 11, 12, 13, 14, 16, 18, 28, 30, 51, 52, 61, 64,
    66, 69, 71, 72, 73, 74, 75, 79, 80, 81, 82, 88, 89];

/// Code of a Gift card or enchantment id (`BG36_MidGameEffect_000t{N}[e…]`).
pub fn code(id: &str) -> Option<u8> {
    let rest = id.strip_prefix("BG36_MidGameEffect_000t")?;
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    let tail = &rest[digits.len()..];
    if !(tail.is_empty() || tail.starts_with('e')) {
        return None; // the `…t` token variants (Battle Scars 2/2 etc.)
    }
    if digits.is_empty() { Some(1) } else { digits.parse().ok() }
}

/// Gift of a logged enchantment, leaving out the ones that record a Gift's result on a
/// minion (measured in the logs: `te3` sits on minions that received Offensive Sacrifice's
/// Attack, `t61e2` on Golemancy's Golems, `t81e2` / `t9e2` / `t89e` next to their Gift's
/// own enchantment after Start of Combat; checked against the card text: the `+{0}/+{1}`
/// result is `t81e2` but `t9e` / `t89e2`, the Gift itself `t81e` but `t9e2` / `t89e`).
pub fn code_logged(id: &str) -> Option<u8> {
    if matches!(id, "BG36_MidGameEffect_000te3" | "BG36_MidGameEffect_000t61e" | "BG36_MidGameEffect_000t61e2"
        | "BG36_MidGameEffect_000t81e2" | "BG36_MidGameEffect_000t9e" | "BG36_MidGameEffect_000t89e2") {
        return None;
    }
    code(id)
}

pub fn card_id(g: u8) -> String {
    if g == 1 { "BG36_MidGameEffect_000t".to_string() } else { format!("BG36_MidGameEffect_000t{g}") }
}

pub fn has(m: &Minion, g: u8) -> bool {
    m.attached.iter().any(|a| matches!(a, Attached::Gift { g: x, .. } if *x == g))
}

fn gifts_of(m: &Minion) -> Vec<u8> {
    m.attached.iter().filter_map(|a| if let Attached::Gift { g, .. } = a { Some(*g) } else { None }).collect()
}

/// Is Gift `g` a Deathrattle?
pub fn is_dr(g: u8) -> bool {
    matches!(g, 1 | 2 | 5 | 52)
}

/// Rule-bot value of a Gift (stat points; my judgement).
pub fn value(g: u8, tier: u8) -> f32 {
    let t = tier as f32;
    match g {
        72 => 60.0,
        81 => 8.0 + 4.0 * t,
        71 | 7 => 30.0,
        14 => 6.0 + 3.0 * t,
        90 | 12 => 6.0 + 2.0 * t,
        4 => 20.0,
        1 | 2 => 18.0,
        13 => 12.0,
        28 | 30 | 88 => 15.0,
        61 | 89 | 16 => 10.0,
        11 | 18 | 82 | 3 => 10.0,
        64 | 74 | 75 | 51 => 12.0,
        73 => 10.0,
        69 | 9 | 10 => 8.0,
        5 | 52 | 66 | 80 | 79 => 4.0,
        _ => 0.0,
    }
}

/// Dark Gift state of a seat: the Gifts on the open offer, Gift Discovers waiting.
#[derive(Clone, Debug, Default)]
pub struct DgState {
    pub offer: Vec<u8>,
    /// (lowest Tier, highest Tier, types or 0) of each Discover waiting.
    pub queue: Vec<(u8, u8, u16)>,
    /// The next pick is locked in the hand until this turn (Tras'tath).
    pub lock_until: u32,
}

impl ShopCtx<'_> {
    /// Discover a minion of Tier `lo..=hi` (types `r`, 0 = any) with a Dark Gift.
    pub fn gift_discover(&mut self, s: &mut Seat, lo: u8, hi: u8, r: u16) {
        if !s.discover.is_empty() {
            s.dg.queue.push((lo, hi, r));
            return;
        }
        self.discover_where(s, hi, |x| x.tier >= lo && (r == 0 || x.races & r != 0));
        if s.discover.is_empty() {
            return;
        }
        s.fx.disc_mode = DISC_GIFT;
        s.dg.offer = (0..s.discover.len()).map(|_| *self.rng.pick(&GIFTS).unwrap()).collect();
    }

    /// Give minion `m` (not yet placed) Gift `g`: its immediate part.
    pub fn grant_gift(&mut self, s: &mut Seat, m: &mut Minion, g: u8) {
        let db = self.db;
        match g {
            1 => m.atk += 10,
            2 => m.buff(0, 10),
            4 => m.buff(6, 6),
            7 => m.buff(0, 15),
            71 => m.atk += 15,
            72 => m.atk += 1000,
            73 => m.buff(5, 5),
            13 => m.kw |= kw::DIVINE_SHIELD | kw::WINDFURY,
            69 => m.kw |= kw::VENOMOUS,
            79 => m.kw |= kw::STEALTH,
            12 => m.kw |= kw::REBORN,
            14 => {
                let gc = db.golden_of(m.card);
                if gc != m.card {
                    let d = db.def(m.card);
                    let mut x = Minion::new(db, gc, m.eid);
                    x.buff(m.atk - d.atk, m.hp - d.hp);
                    x.kw |= m.kw;
                    x.attached = std::mem::take(&mut m.attached);
                    *m = x;
                }
            }
            11 => {
                let x = self.fresh(m.card);
                self.give(s, x);
            }
            61 => {
                m.attached.push(Attached::Golemancy);
                return;
            }
            _ => {}
        }
        let n = match g { 4 | 18 | 82 => 2, _ => 0 };
        m.attached.push(Attached::Gift { g, n });
    }

    /// The pick of a `DISC_GIFT` offer.
    pub(crate) fn gift_picked(&mut self, s: &mut Seat, opts: &[CardId], i: usize) {
        let gifts = std::mem::take(&mut s.dg.offer);
        for (k, &c) in opts.iter().enumerate() {
            if k != i {
                self.pool.put_back(self.db, c);
                continue;
            }
            let mut m = self.bought(s, c);
            if let Some(&g) = gifts.get(k) {
                self.grant_gift(s, &mut m, g);
            }
            if s.dg.lock_until > s.turn {
                let n = (s.dg.lock_until - s.turn.max(1)) as u8;
                s.hero.locked.push((m.eid, n));
            }
            s.dg.lock_until = 0;
            self.give(s, m);
            self.gained(s, c);
        }
        if s.discover.is_empty() && !s.dg.queue.is_empty() {
            let (lo, hi, r) = s.dg.queue.remove(0);
            self.gift_discover(s, lo, hi, r);
        }
        self.next_discover(s);
    }

    /// Start of the seat's turn: Incubation.
    pub(crate) fn dg_start_turn(&mut self, s: &mut Seat) {
        for m in s.board.iter_mut().chain(s.hand.iter_mut()) {
            let mut double = false;
            for a in m.attached.iter_mut() {
                if let Attached::Gift { g: 4, n } = a {
                    if *n > 0 {
                        *n -= 1;
                        double = *n == 0;
                    }
                }
            }
            if double {
                let (a, h) = (m.atk, m.hp);
                m.buff(a, h);
            }
        }
        if s.dg.queue.is_empty() || !s.discover.is_empty() {
            return;
        }
        let (lo, hi, r) = s.dg.queue.remove(0);
        self.gift_discover(s, lo, hi, r);
    }

    /// End of the seat's turn: Echoing Voice, Replication, Affinity, Steady Growth.
    pub(crate) fn dg_end_turn(&mut self, s: &mut Seat) {
        let db = self.db;
        let eids: Vec<u32> = s.board.iter().filter(|m| m.attached.iter().any(|a| matches!(a, Attached::Gift { .. }))).map(|m| m.eid).collect();
        for e in eids {
            let Some(i) = s.board.iter().position(|m| m.eid == e) else { continue };
            for g in gifts_of(&s.board[i]) {
                let Some(i) = s.board.iter().position(|m| m.eid == e) else { break };
                match g {
                    10 if s.board[i].has(kw::BATTLECRY) || db.def(s.board[i].card).kw & kw::BATTLECRY != 0 => self.battlecry(s, i),
                    51 => {
                        let d = db.def(db.id(&card_id(51)));
                        s.board[i].buff(d.num(1).max(1), d.num(2).max(1));
                    }
                    18 | 82 => {
                        let mut due = false;
                        for a in s.board[i].attached.iter_mut() {
                            if let Attached::Gift { g: x, n } = a {
                                if *x == g {
                                    *n = n.saturating_sub(1);
                                    if *n == 0 {
                                        *n = 2;
                                        due = true;
                                    }
                                }
                            }
                        }
                        if due && s.hand.len() < HAND_MAX {
                            if g == 18 {
                                let x = self.fresh(s.board[i].card);
                                self.give(s, x);
                            } else {
                                let r = db.def(s.board[i].card).races;
                                let tier = s.tier;
                                if r != 0 {
                                    if let Some(c) = self.random_card(tier, |x| x.races & r != 0) {
                                        let x = self.bought(s, c);
                                        self.give(s, x);
                                    }
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    /// A card was played (`me`: the played minion): Dexterity, Sharpened Sword, Toughened
    /// Shield on the other minions.
    pub(crate) fn dg_card_played(&mut self, s: &mut Seat, me: Option<u32>) {
        for m in s.board.iter_mut() {
            if Some(m.eid) == me {
                continue;
            }
            let gs = gifts_of(m);
            for g in gs {
                match g {
                    64 => m.buff(2, 2),
                    74 => m.atk += 3,
                    75 => m.buff(0, 2),
                    _ => {}
                }
            }
        }
    }
}

/// Bonus "for each … this game" Gifts add when the warband goes into combat.
pub fn combat_bonus(s: &Seat, m: &mut Minion) {
    for g in gifts_of(m) {
        match g {
            28 => { let k = s.tw.battlecries; m.buff(3 * k, 3 * k); }
            30 => { let k = s.stats.spells as i32; m.buff(3 * k, 3 * k); }
            88 => { let k = s.fx.discards; m.buff(3 * k, 2 * k); }
            _ => {}
        }
    }
}

/// Start of Combat of minion `e`'s Gifts. They trigger in board order together with the
/// minions' own Start of Combat effects (measured: an opponent's Admiration fired after
/// the two Mantid Queens to its left and gained their boosted Attack). Persisting Horror's
/// full Reborn is set up here too. Deaths are left to the caller.
pub fn soc_one(c: &mut Combat, side: usize, e: u32) {
    {
        let Some(m) = c.sides[side].board.iter().find(|m| m.eid == e).cloned() else { return };
        for g in gifts_of(&m) {
            let Some(i) = c.sides[side].board.iter().position(|x| x.eid == e && x.alive()) else { break };
            match g {
                12 => {
                    if !c.sides[side].full_reborn.contains(&e) {
                        c.sides[side].full_reborn.push(e);
                    }
                }
                7 => { let h = c.sides[side].board[i].hp; c.sides[side].board[i].buff(0, h); }
                71 => c.sides[side].board[i].atk *= 2,
                81 => {
                    let (a, h) = (c.sides[side].board[i].atk, c.sides[side].board[i].hp);
                    c.sides[side].board[i].buff(2 * a, 2 * h);
                }
                9 => {
                    if i > 0 {
                        let a = c.sides[side].board[i - 1].atk;
                        c.sides[side].board[i].atk += a;
                    }
                }
                89 => {
                    if let Some(d) = c.sides[side].deity {
                        c.sides[side].board[i].buff(d.atk, d.hp);
                    }
                }
                16 => {
                    let x = c.sides[side].board[i].clone();
                    c.trigger_deathrattles(side, i + 1, &x);
                }
                90 => {
                    let mut x = c.sides[side].board[i].clone();
                    x.eid = c.new_eid();
                    x.attached.retain(|a| !matches!(a, Attached::Gift { g: 90, .. }));
                    c.summon(side, i + 1, x);
                }
                _ => {}
            }
        }
    }
}

/// Whether minion `m` carries a Gift.
pub fn has_any(m: &Minion) -> bool {
    m.attached.iter().any(|a| matches!(a, Attached::Gift { .. }))
}

/// Rally of the Gifts (any attacker with one; the card itself needn't have Rally).
pub fn rally(c: &mut Combat, side: usize, m: &Minion) {
    for g in gifts_of(m) {
        match g {
            3 => {
                let r = common_type(c.db, &c.sides[side].board);
                if r != 0 {
                    c.sides[side].gains.randoms.push(Rand::Race(r));
                    cards_to_hand(c, side, 1);
                }
            }
            66 => {
                for k in 0..3 {
                    c.sides[side].gains.fodder[k] = c.sides[side].gains.fodder[k].saturating_add(1);
                }
            }
            80 => {
                let gem = c.db.id("BG20_GEM");
                c.sides[side].gains.cards.extend([gem, gem]);
                cards_to_hand(c, side, 2);
            }
            _ => {}
        }
    }
}

fn common_type(db: &CardDb, board: &[Minion]) -> u16 {
    let mut best = (0, 0u16);
    for b in 0..11 {
        let r = 1u16 << b;
        let n = board.iter().filter(|m| m.alive() && db.def(m.card).races & r != 0 && db.def(m.card).races != race::ALL).count();
        if n > best.0 {
            best = (n, r);
        }
    }
    best.1
}

/// A Deathrattle Gift of `m` (dead, at `pos`).
pub fn deathrattle(c: &mut Combat, side: usize, m: &Minion, g: u8) -> usize {
    match g {
        1 | 2 => {
            let alive: Vec<usize> = (0..c.sides[side].board.len()).filter(|&j| c.sides[side].board[j].alive() && c.sides[side].board[j].eid != m.eid).collect();
            if let Some(&j) = c.rng.pick(&alive) {
                if g == 1 { c.sides[side].board[j].atk += m.atk.max(0) } else { c.sides[side].board[j].buff(0, m.max_hp.max(0)) }
            }
        }
        5 => {
            c.sides[side].gains.randoms.push(Rand::Spell);
            cards_to_hand(c, side, 1);
        }
        52 => c.sides[side].gains.free_refreshes += 2,
        _ => {}
    }
    0
}
