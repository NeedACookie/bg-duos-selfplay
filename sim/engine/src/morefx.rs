//! Card effects added after the Timewarp sets: tier 7 minions (and, in later batches,
//! other sets). They ride on the Timewarp dispatch (`TwS` / `TwF` variants, reached through
//! `twfx` → `twmajor` → here), so every shop and combat hook is already wired.
//!
//! Tier 7: the Tavern itself stops at Tier 6 this season (measured: tier 7 minions only
//! came from card effects in the logs), so they come from effects only (Hallowed Ritual,
//! Timewarped Ritual / Secrecy / Scout, Thorim).
//!
//! Assumptions (my judgement):
//! - Captain Sanders makes the highest-Tier eligible minion Golden.
//! - Polarizing Beatboxer gets a plain copy of the Magnetic card (not its buffs).
//! - Obsidian Ravager / Jailbird Juggernaut: when the target dies before the attack, the
//!   attack is skipped (as `forced_attack` already does). The Golem's hit and the target's
//!   reply are dealt without a separate attack (no Rally, no Windfury).
//! - Stone Age Slab: the next minion bought gets +30/+30, then its stats double (triple
//!   when golden); the Activate costs 2 (golden 0).
//! - Sandy (and Floop) copy the teammate's board as it was at the start of the combat.

use crate::cards::{race, CardId, CardType};
use crate::combat::{Combat, Rand};
use crate::effects::{cards_to_hand, Fx};
use crate::minion::Minion;
use crate::shop::{Action, Seat, ShopCtx, HAND_MAX};
use crate::shopfx::Sfx;
use crate::twfx::{TwF, TwS};

pub fn classify_sfx(id: &str) -> Option<TwS> {
    use TwS::*;
    Some(match id {
        "BG25_034" => Sanders, "BG26_149" => Beatboxer, "BG27_016" => Sargeras,
        "BG34_145" => Futurefin, "BG34_319" => HighkeeperRa, "BG34_950" => Slab,
        "BG36_111" => ShaOfFear, "BG34_Giant_333" => Scout,
        "BG37_Giant_897" => Tickatus, "BG37_Giant_892" => Wallow, "BG37_Giant_895" => SrScout,
        _ => return crate::starcraft::classify_sfx(id),
    })
}

pub fn classify_fx(base: &str) -> Option<TwF> {
    use TwF::*;
    Some(match base {
        "BG27_016" => Sargeras, "BG27_017" => Ravager, "BG31_999" => Salvager,
        "BG34_319" => HighkeeperRa, "BG34_320" => LastOneStanding, "BG34_322" => Kodo,
        "BG36_333" => Jailbird, "BGDUO_125" => Sandy,
        "BG21_HERO_030t" => Shredder,
        "TB_BaconShop_HP_105t" | "TB_BaconShop_HP_105t_SKIN_A" => NZothFish,
        _ => return crate::starcraft::classify_fx(base),
    })
}

pub fn is_soc(t: TwF) -> bool {
    matches!(t, TwF::Salvager | TwF::Sandy) || crate::starcraft::is_soc(t)
}

fn gk(m: &Minion) -> i32 {
    if m.golden { 2 } else { 1 }
}

pub fn activate_cost(t: TwS, d: &crate::cards::CardDef) -> Option<i32> {
    match t {
        TwS::Slab => Some(if d.is_golden() { 0 } else { 2 }),
        TwS::Tickatus | TwS::Wallow => Some(d.num(0).max(1)),
        _ => None,
    }
}

pub fn has_activate(t: TwS) -> bool {
    matches!(t, TwS::Slab | TwS::Tickatus | TwS::Wallow)
}

pub fn activate_targets(s: &Seat, i: usize, t: TwS, out: &mut Vec<Action>) {
    if t == TwS::Slab && s.hand.len() < HAND_MAX {
        out.push(Action::Activate(i as u8, i as u8));
    }
    if matches!(t, TwS::Tickatus | TwS::Wallow) && s.hand.len() < HAND_MAX && s.discover.is_empty() {
        out.push(Action::Activate(i as u8, i as u8));
    }
}

pub fn activate_value(s: &Seat, t: TwS) -> f32 {
    match t {
        // worth it when a buy follows (some Gold left after the Activate)
        TwS::Slab => if s.gold >= 5 { 8.0 } else { -1.0 },
        // a Tier 3 Prize (two when golden) for 3 Gold
        TwS::Tickatus => 6.0,
        // a Tier 4+ minion of your type with a Gift for 3 Gold
        TwS::Wallow => if s.tier >= 4 { 6.0 } else { 3.0 },
        _ => -1.0,
    }
}

/// Discover mode: the pick becomes the seat's Hero Power (Unmasked Identity).
pub const DISC_POWER: u8 = 13;

/// Hero powers of the implemented heroes (for "Discover a Hero Power").
pub fn power_pool(db: &crate::cards::CardDb) -> Vec<CardId> {
    crate::heroes::implemented(db).into_iter().filter_map(|h| db.def(h).hero_power)
        .filter(|&p| crate::heroes2::poolable(db.def(p).hp_fx)).collect()
}

/// Rule-bot pick among offered hero powers: the best-rated hero's.
pub fn power_pick(db: &crate::cards::CardDb, offer: &[CardId]) -> usize {
    let heroes = crate::heroes::implemented(db);
    let rate = |p: CardId| heroes.iter().find(|&&h| db.def(h).hero_power == Some(p))
        .map(|&h| crate::heroes::rating(&db.def(h).name)).unwrap_or(0.0);
    (0..offer.len()).max_by(|&a, &b| rate(offer[a]).total_cmp(&rate(offer[b]))).unwrap_or(0)
}

impl ShopCtx<'_> {
    /// Spells of this batch (`Sp::SacredGift` …). Returns false when the target left the
    /// board (no "cast on a friendly minion" triggers).
    pub(crate) fn mo_cast(&mut self, s: &mut Seat, card: CardId, ti: usize, n0: i32, n1: i32) -> bool {
        use crate::spells::Sp::*;
        let db = self.db;
        let d = db.def(card);
        match d.spell {
            SacredGift => s.board[ti].kw |= crate::cards::kw::DIVINE_SHIELD,
            PointyArrow => s.board[ti].atk += n0,
            SharingIsCaring => s.soc_spells.push(card),
            HallowedRitual => self.discover_where(s, 7, |x| x.tier == 7),
            TwRitual => {
                s.tw.more.push(crate::timewarp::Wait::Tier7);
                s.tw.more.push(crate::timewarp::Wait::Tier7);
                self.tw_more(s);
            }
            MenagerieTableware => {
                let types = s.board.iter().fold(0u16, |m, x| m | db.def(x.card).races).count_ones().min(11) as i32;
                for _ in 0..1 + types {
                    for m in s.board.iter_mut() {
                        m.buff(n0, n1);
                    }
                }
            }
            SpitescaleSpecial => {
                for _ in 0..3 {
                    let id = *self.rng.pick(&crate::twmajor::SPELLCRAFT).unwrap();
                    self.get_fresh(s, id);
                }
            }
            WeaponsForge => (0..d.num(0).max(3)).for_each(|_| self.get_fresh(s, "EBG_Spell_014")),
            EyesOfEarthMother => self.make_golden(s, ti),
            ChannelDevourer => {
                let x = s.board.remove(ti);
                s.rewards.retain(|&r| r != x.eid);
                s.gold = (s.gold + crate::shop::SELL_GOLD).min(100);
                s.stats.sells += 1;
                self.sold(s, &x);
                self.after_sell(s);
                let n = s.board.len();
                if n > 0 {
                    let j = self.rng.below(n);
                    s.board[j].buff(x.atk, x.hp);
                }
                self.pool.put_back(db, x.card);
                return false;
            }
            LostStaff => {
                let r = db.def(s.board[ti].card).races;
                for c in s.shop.drain(..) {
                    self.pool.put_back(db, c);
                }
                let tier = s.tier;
                for _ in 0..s.shop_size() {
                    if let Some(c) = self.random_card(tier, |x| x.races & r != 0) {
                        s.shop.push(c);
                    }
                }
                if let Some(c) = self.pool.draw_spell(self.rng, tier) {
                    s.shop.push(c);
                }
                s.shop_buff = s.shop.iter().map(|&c| self.tavern_buff(s, c)).collect();
                s.shop_disc = vec![0; s.shop.len()];
            }
            TwTelescope => {
                let r = crate::shopfx::most_common_tribe(db, s);
                let t = s.tier;
                self.gift_discover(s, 1, t, r);
            }
            TwFuel => (0..2).for_each(|_| self.gift_discover(s, 6, 6, 0)),
            TwRite => {
                // a plain copy of the target with the best of 3 Gifts (bot pick)
                let card = db.def(s.board[ti].card).base.unwrap_or(s.board[ti].card);
                let tier = db.def(card).tier;
                let mut x = self.fresh(card);
                let mut gs: Vec<u8> = crate::darkgift::GIFTS.to_vec();
                self.rng.shuffle(&mut gs);
                gs.truncate(3);
                let g = gs.into_iter().max_by(|&a, &b| crate::darkgift::value(a, tier).total_cmp(&crate::darkgift::value(b, tier))).unwrap();
                self.grant_gift(s, &mut x, g);
                self.give(s, x);
            }
            UnmaskedIdentity => {
                let mut cands: Vec<CardId> = power_pool(db).into_iter().filter(|&p| p != s.hero.power).collect();
                self.rng.shuffle(&mut cands);
                cands.truncate(3);
                if !cands.is_empty() && s.discover.is_empty() {
                    s.discover = cands;
                    s.fx.disc_mode = DISC_POWER;
                }
            }
            _ => {}
        }
        true
    }

    /// The Discover pick of a `DISC_POWER` offer.
    pub(crate) fn power_picked(&mut self, s: &mut Seat, p: CardId) {
        let hero = s.hero.hero;
        s.hero = crate::heroes::HeroState::with_power(self.db, hero, p);
        self.hero_given(s);
    }

    /// Give every minion in the Tavern +a/+h this game.
    pub(crate) fn tavern_all(&mut self, s: &mut Seat, a: i32, h: i32) {
        s.fx.tavern_atk += a;
        s.fx.tavern_hp += h;
        for i in 0..crate::spells::shop_minions(self.db, s) {
            s.shop_buff[i].0 += a;
            s.shop_buff[i].1 += h;
        }
    }

    pub(crate) fn mo_battlecry(&mut self, s: &mut Seat, pos: usize, t: TwS, k: i32) {
        let db = self.db;
        let me = s.board[pos].eid;
        let d = db.def(s.board[pos].card);
        match t {
            TwS::Sanders => {
                for _ in 0..k {
                    let best = (0..s.board.len()).filter(|&j| {
                        let x = &s.board[j];
                        x.eid != me && !x.golden && db.def(x.card).tier <= 6 && db.def(x.card).golden.is_some()
                    }).max_by_key(|&j| (db.def(s.board[j].card).tier, std::cmp::Reverse(j)));
                    if let Some(j) = best {
                        self.make_golden(s, j);
                    }
                }
            }
            TwS::Sargeras => {
                let (a, h) = (d.num(0).max(12), d.num(1).max(12));
                self.tavern_all(s, a, h);
            }
            TwS::HighkeeperRa => {
                for _ in 0..k {
                    if let Some(c) = self.random_card(6, |x| x.tier == 6) {
                        let x = self.bought(s, c);
                        self.give(s, x);
                    }
                }
            }
            _ => self.bd_battlecry(s, pos, t, k),
        }
    }

    pub(crate) fn mo_eot(&mut self, s: &mut Seat, i: usize, t: TwS, k: i32) {
        self.sc_eot(s, i, t, k);
        self.bd_eot(s, i, t, k);
        if t == TwS::Futurefin {
            let (a, h) = (s.board[i].atk * k, s.board[i].hp * k);
            let db = self.db;
            if let Some(x) = s.hand.iter_mut().find(|x| db.def(x.card).ctype == CardType::Minion) {
                x.buff(a, h);
            }
        }
    }

    pub(crate) fn mo_activate(&mut self, s: &mut Seat, i: usize, t: TwS) {
        if t == TwS::Slab {
            s.tw.slab.push(if s.board[i].golden { 3 } else { 2 });
        }
        if t == TwS::Wallow {
            let d = self.db.def(s.board[i].card);
            let lo = d.bnum(1).clamp(1, 7) as u8;
            let hi = s.tier.max(lo);
            let r = crate::shopfx::most_common_tribe(self.db, s);
            for _ in 0..gk(&s.board[i]) {
                self.gift_discover(s, lo, hi, r);
            }
        }
        if t == TwS::Tickatus {
            let tier = self.db.def(s.board[i].card).bnum(1).clamp(1, 4) as u8;
            for _ in 0..gk(&s.board[i]) {
                self.prize_discover(s, tier);
            }
        }
    }

    /// A board minion was sold: Timewarped Scout gets `sd[0]` Tier 7 minions.
    pub(crate) fn mo_sold(&mut self, s: &mut Seat, m: &Minion) {
        self.bd_sold(s, m);
        if self.db.def(m.card).sfx == Sfx::Tw(TwS::SrScout) {
            // Tier {0}, improving each turn (sd[0] counts the turns; my judgement: up to 6)
            let t = (self.db.def(m.card).bnum(0).max(2) + m.sd[1]).clamp(1, 6) as u8;
            for _ in 0..gk(m) {
                self.gift_discover(s, t, t, 0);
            }
        }
        if self.db.def(m.card).sfx == Sfx::Tw(TwS::Scout) {
            for _ in 0..m.sd[0].max(1) * gk(m) {
                if let Some(c) = self.random_card(7, |x| x.tier == 7) {
                    let x = self.bought(s, c);
                    self.give(s, x);
                }
            }
        }
    }

    /// Start of turn: Timewarped Scout improves (+1 minion; my judgement).
    pub(crate) fn mo_start_turn(&mut self, s: &mut Seat) {
        self.sc_start_turn(s);
        self.bd_start_turn(s);
        for m in s.board.iter_mut().chain(s.hand.iter_mut()) {
            if self.db.def(m.card).sfx == Sfx::Tw(TwS::SrScout) {
                m.sd[1] += 1;
            }
        }
        let db = self.db;
        for m in s.board.iter_mut().chain(s.hand.iter_mut()) {
            if db.def(m.card).sfx == Sfx::Tw(TwS::Scout) {
                m.sd[0] += 1;
            }
        }
    }

    /// A card was bought (the last hand card if it fit): Stone Age Slab.
    pub(crate) fn mo_bought(&mut self, s: &mut Seat, card: CardId) {
        self.bd_bought(s, card);
        let db = self.db;
        if s.tw.slab.is_empty() || db.def(card).ctype != CardType::Minion {
            return;
        }
        let Some(x) = s.hand.last_mut().filter(|x| x.card == card) else { return };
        for f in std::mem::take(&mut s.tw.slab) {
            x.buff(30, 30);
            let (a, h) = (x.atk, x.hp);
            x.buff(a * (f - 1), h * (f - 1));
        }
    }

    /// A Tavern spell was cast from the hand: Sha of Fear.
    pub(crate) fn mo_spell_cast(&mut self, s: &mut Seat) {
        let db = self.db;
        let (mut a, mut h) = (0, 0);
        for m in s.board.iter().filter(|m| db.def(m.card).sfx == Sfx::Tw(TwS::ShaOfFear)) {
            a += db.def(m.card).num(0).max(3);
            h += db.def(m.card).num(1).max(3);
        }
        if a == 0 && h == 0 {
            return;
        }
        for m in s.board.iter_mut() {
            m.buff(a, h);
        }
        s.fx.deity.0 += a;
        s.fx.deity.1 += h;
    }

    /// A Magnetic minion went onto board minion `pos`: Polarizing Beatboxers get a copy.
    pub(crate) fn mo_magnetized(&mut self, s: &mut Seat, pos: usize, magnet: CardId) {
        self.bd_magnetized(s, pos, magnet);
        let db = self.db;
        if pos >= s.board.len() || db.def(s.board[pos].card).sfx == Sfx::Tw(TwS::Beatboxer) {
            return;
        }
        let boxes: Vec<(u32, i32)> = s.board.iter().filter(|m| db.def(m.card).sfx == Sfx::Tw(TwS::Beatboxer))
            .map(|m| (m.eid, gk(m))).collect();
        for (e, k) in boxes {
            for _ in 0..k {
                let Some(p) = s.board.iter().position(|m| m.eid == e) else { break };
                let x = self.fresh(magnet);
                self.magnetize(s, x, p);
            }
        }
    }
}

// ---------------------------------------------------------------------------------------
// Combat
// ---------------------------------------------------------------------------------------

fn ck(m: &Minion) -> usize {
    if m.golden { 2 } else { 1 }
}

fn get_random(c: &mut Combat, side: usize, r: Rand, n: usize) {
    for _ in 0..n {
        c.sides[side].gains.randoms.push(r);
    }
    cards_to_hand(c, side, n);
}

pub fn deathrattle(c: &mut Combat, side: usize, pos: usize, m: &Minion, t: TwF) -> usize {
    let k = ck(m);
    match t {
        TwF::Sargeras => {
            let d = c.db.def(m.card);
            c.sides[side].gains.tavern.0 += d.num(0).max(12);
            c.sides[side].gains.tavern.1 += d.num(1).max(12);
        }
        TwF::HighkeeperRa => get_random(c, side, Rand::Tier(6), k),
        TwF::Shredder => return crate::heroes2::shredder(c, side, pos, m),
        TwF::Salvager => {
            // exact copies of the minions it destroyed at Start of Combat
            let mine: Vec<Minion> = c.sides[side].salvaged.iter().filter(|(e, _)| *e == m.eid).map(|(_, x)| x.clone()).collect();
            let mut placed = 0;
            for x in mine {
                let mut y = x;
                y.eid = c.new_eid();
                y.hp = y.max_hp;
                y.doomed = false;
                y.killer = 0;
                if c.summon(side, pos + placed, y) {
                    placed += 1;
                }
            }
            return placed;
        }
        _ => {}
    }
    0
}

/// Rally of attacker `m` against enemy minion `ti`.
pub fn rally(c: &mut Combat, s: usize, m: &Minion, ti: usize, t: TwF) {
    let k = ck(m);
    let e = 1 - s;
    match t {
        TwF::HighkeeperRa => get_random(c, s, Rand::Tier(6), k),
        TwF::LastOneStanding => {
            let Some(ai) = c.sides[s].board.iter().position(|x| x.eid == m.eid) else { return };
            let d = c.db.def(m.card);
            for _ in 0..k {
                let (a, h) = (c.sides[s].board[ai].sd[0], c.sides[s].board[ai].sd[1]);
                let mut perm = Vec::new();
                for r in crate::shop::LOBBY_TRIBES.iter().copied().chain([race::ABERRATION]) {
                    let cands: Vec<usize> = (0..c.sides[s].board.len())
                        .filter(|&j| c.sides[s].board[j].alive() && c.db.def(c.sides[s].board[j].card).races & r != 0).collect();
                    if let Some(&j) = c.rng.pick(&cands) {
                        c.sides[s].board[j].buff(a, h);
                        perm.push((c.sides[s].board[j].eid, a, h));
                    }
                }
                c.sides[s].gains.perm.extend(perm);
                let x = &mut c.sides[s].board[ai];
                x.sd[0] += d.bnum(0).max(8);
                x.sd[1] += d.bnum(1).max(8);
            }
            let x = &c.sides[s].board[ai];
            let (eid, sd) = (x.eid, x.sd);
            c.sides[s].gains.sd.push((eid, sd));
        }
        TwF::Ravager => {
            if ti >= c.sides[e].board.len() {
                return;
            }
            let a = c.sides[s].board.iter().find(|x| x.eid == m.eid).map(|x| x.atk).unwrap_or(m.atk);
            let n = c.sides[e].board.len();
            let mut hit = vec![ti];
            let adj: Vec<usize> = [ti.wrapping_sub(1), ti + 1].into_iter().filter(|&j| j < n && c.sides[e].board[j].alive()).collect();
            if m.golden {
                hit.extend(adj);
            } else if let Some(&j) = c.rng.pick(&adj) {
                hit.push(j);
            }
            for j in hit {
                c.damage(e, j, a, false, false);
            }
        }
        TwF::Jailbird => {
            if ti >= c.sides[e].board.len() || !c.sides[e].board[ti].alive() {
                return;
            }
            let Some(ai) = c.sides[s].board.iter().position(|x| x.eid == m.eid) else { return };
            let (a, h) = (c.sides[s].board[ai].atk * k as i32, c.sides[s].board[ai].max_hp * k as i32);
            let mut g = c.make(c.db.id("BG29_864t"));
            g.atk = a;
            g.hp = h;
            g.max_hp = h;
            let ge = g.eid;
            if !c.summon(s, ai + 1, g) {
                return;
            }
            let Some(gi) = c.sides[s].board.iter().position(|x| x.eid == ge) else { return };
            let (ga, ta) = (c.sides[s].board[gi].atk, c.sides[e].board[ti].atk);
            c.damage(e, ti, ga, false, true);
            c.damage(s, gi, ta, false, false);
        }
        _ => {}
    }
}

pub fn start_of_combat(c: &mut Combat, side: usize, i: usize, t: TwF) {
    let m = c.sides[side].board[i].clone();
    match t {
        TwF::Salvager => {
            let targets: Vec<usize> = if m.golden { vec![i.wrapping_sub(1), i + 1] } else { vec![i.wrapping_sub(1)] };
            for j in targets {
                let Some(x) = c.sides[side].board.get(j) else { continue };
                if !x.alive() || c.db.def(x.card).fx == Fx::Tw(TwF::Salvager) {
                    continue;
                }
                let copy = x.clone();
                c.sides[side].salvaged.push((m.eid, copy));
                c.sides[side].board[j].doomed = true;
            }
        }
        TwF::Sandy => {
            let mate = &c.sides[side].mate;
            let Some(best) = (0..mate.len()).max_by_key(|&j| (mate[j].hp, std::cmp::Reverse(j))) else { return };
            let src = mate[best].clone();
            let card = if m.golden { c.db.golden_of(src.card) } else { src.card };
            let x = &mut c.sides[side].board[i];
            let f = if m.golden && !src.golden { 2 } else { 1 };
            x.card = card;
            x.golden = c.db.def(card).is_golden();
            x.atk = src.atk * f;
            x.hp = src.max_hp * f;
            x.max_hp = src.max_hp * f;
            x.kw = src.kw;
            x.sd = src.sd;
            x.attached = src.attached;
        }
        _ => crate::starcraft::start_of_combat(c, side, i, t),
    }
}

/// `side` summoned the minion at `pos`: Stalwart Kodo (3 times per combat each).
pub fn on_summon(c: &mut Combat, side: usize, pos: usize) {
    let db = c.db;
    let e = c.sides[side].board[pos].eid;
    let mut add = (0, 0);
    for x in c.sides[side].board.iter_mut() {
        if x.eid == e || !x.alive() || db.def(x.card).fx != Fx::Tw(TwF::Kodo) || x.sd[3] >= 3 {
            continue;
        }
        x.sd[3] += 1;
        let f = if x.golden { 3 } else { 2 };
        add.0 += f * x.atk;
        add.1 += f * x.max_hp;
    }
    if add != (0, 0) {
        c.sides[side].board[pos].buff(add.0, add.1);
    }
}

/// Tier 7 / later Tavern spells cast at Start of Combat: Sharing is Caring.
pub fn spell_soc(c: &mut Combat, side: usize, sp: crate::spells::Sp) {
    if sp == crate::spells::Sp::SharingIsCaring {
        let e = &c.sides[1 - side].board;
        let Some(j) = (0..e.len()).find(|&j| e[j].alive()) else { return };
        let (a, h) = (e[j].atk, e[j].hp);
        if let Some(x) = c.sides[side].board.iter_mut().find(|x| x.alive()) {
            x.buff(a, h);
        }
    }
}
