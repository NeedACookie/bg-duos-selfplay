//! Heroes of the "everything missing" batch whose power needs only its own effect (or the
//! systems built before: Discover, Secrets, the teammate's board, Spellcraft spells).
//! The `heroes` hooks fall through to the functions here (`_ => self.h2_*`).
//!
//! Assumptions (my judgement unless marked):
//! - Scabbs: the next opponent isn't known in the shop phase, so I Spy offers the last
//!   opponent's warband (what Tess sees).
//! - Sylvanas: "a minion that died last combat" counts both sides' Tavern minions (tokens
//!   left out).
//! - Akazamzarak: up to 5 Secrets, no repeats; offered from the 8 the engine models; a
//!   Secret stays until it triggers (as in the logs).
//! - Floop: the chosen minion stays chosen until it leaves; the transform lasts the combat.
//! - Tavish (Lock and Load): the removed minion hits a random enemy minion for its Attack
//!   at Start of Combat (no "space" check).
//! - Queen Wagtoggle: +1/+1, and +1/+1 more per 10 Gold spent (no game of hers in the logs
//!   to measure the scaling).
//! - Bru'kan: the Element is chosen each turn (free); the bot picks by the board.
//! - Varden: every Refresh copies the highest-Tier minion; the frozen pair stays through
//!   later Refreshes and into the next turn's Tavern (at most 6 frozen cards).
//! - Enhance-o: the Bonus Keywords (Taunt, Divine Shield, Windfury, Reborn, Venomous) are
//!   kept by card in the Tavern and applied when that card is bought.
//! - Jaraxxus: "damage dealt" = the Attack of each friendly attack (no overkill check).
//! - Finley / Nguyen / Genn: hero powers from the implemented heroes, minus the ones that
//!   only act at the start of the game; Genn's second power is the bot's pick.
//! - Faelin: the three Discovers are made at the start (rule pick: most stats).
//! - Thorim: the tier 7 pick is the one with most stats of 3 offered.
//! - Barov: the guess is right 60% of the time; Holmes: 75% (no other seats' data here).
//! - Bigglesworth: the pick (most stats of 3 random) keeps its enchantments.
//! - Cariel: improvements go to "an extra minion" until it covers the board, then +1
//!   Attack and +1 Health in turn.
//! - Galewing: the three flightpaths in the card data (Westfall, Ironforge, Eastern
//!   Plaguelands); a new one can be chosen once the last is complete.
//!
//! Tickatus and Silas are here too (their Prizes and Tickets: see `darkmoon`).
//!
//! Heroes whose sets live in their own modules are classified here and call into them:
//! E.T.C. (`buddies`), Jim Raynor, Artanis, Kerrigan (`starcraft`), Marin, Buttons
//! (`trinkets`), Tras'tath, Xavius (`darkgift`), Denathrius (`quests`). Not implemented:
//! Putricide (the Creation parts aren't in the card data).

use crate::cards::{kw, race, CardDb, CardDef, CardId, CardType};
use crate::combat::{Combat, HeroPower};
use crate::heroes::{HeroState, Hp};
use crate::minion::{Attached, Minion};
use crate::shop::{Seat, ShopCtx, BOARD_MAX, HAND_MAX};

/// Discover modes: a plain copy (not from the pool: the others aren't returned), and a
/// Secret for Akazamzarak.
pub const DISC_COPY: u8 = 14;
pub const DISC_SECRET: u8 = 15;

/// Secrets Akazamzarak offers (those `effects::secret_from` models).
pub const SECRETS: [&str; 8] = [
    "TB_Bacon_Secrets_15", "TB_Bacon_Secrets_04", "TB_Bacon_Secrets_01", "TB_Bacon_Secrets_02",
    "TB_Bacon_Secrets_07", "TB_Bacon_Secrets_08", "TB_Bacon_Secrets_10", "TB_Bacon_Secrets_14",
];

/// Spellcraft spells Lady Vashj can give (the ones the engine models).
const VASHJ: [&str; 5] = ["BGDUO_120t", "BG34_Giant_212t", "BG34_Giant_210t", "BG34_Giant_035t", "BG34_Giant_324t"];

/// Bonus Keywords (Enhance-o).
const BONUS_KW: [u32; 5] = [kw::TAUNT, kw::DIVINE_SHIELD, kw::WINDFURY, kw::REBORN, kw::VENOMOUS];

pub fn classify(id: &str) -> Hp {
    use Hp::*;
    match id {
        "BG21_HERO_010p" => Scabbs, "BGDUO_HERO_101p" => Floop, "BG22_HERO_000p_Alt" => Tavish,
        "BG23_HERO_306p" => Sylvanas, "TB_BaconShop_HP_020" => Akazamzarak,
        "BG22_HERO_007p2" => NagaConquest, "BG22_HERO_001p" => Brukan,
        "TB_BaconShop_HP_081" => Barov, "BG21_HERO_000p" => Cariel, "BG20_HERO_283p" => Galewing,
        "BG21_HERO_030p" => Sneed, "TB_BaconShop_HP_105" => NZoth, "BG27_HERO_801p2" => Thorim,
        "BGDUO_HERO_100p" => Nameless, "BG35_HERO_001p" => Genn, "TB_BaconShop_HP_037a" => Wagtoggle,
        "BG22_HERO_004p" => Varden, "BG22_HERO_007p" => Azshara, "TB_BaconShop_HP_036" => Jaraxxus,
        "TB_BaconShop_HP_036t" => NetherPortal, "TB_BaconShop_HP_057" => Finley,
        "BG22_HERO_201p" => Faelin, "BG20_HERO_202p" => Nguyen, "TB_BaconShop_HP_080" => Bigglesworth,
        "BG23_HERO_303p2" => Holmes, "BG23_HERO_304p" => Vashj, "BG20_HERO_282p" => Tamsin,
        "BG24_HERO_204p" => Enhanceo,
        "TB_BaconShop_HP_106" => Tickatus, "TB_BaconShop_HP_101" => Silas,
        "BG36_HERO_105p" => Xavius, "BG36_HERO_101p" => Trastath,
        "BG24_HERO_100p" => Denathrius, "BG25_HERO_105p" => Etc,
        "BG30_HERO_304p" => Marin, "BG32_HERO_002p" => Buttons,
        "BG31_HERO_801p" => Raynor, "BG31_HERO_802p" => Artanis,
        "BG31_HERO_811p" | "BG31_HERO_811p2" | "BG31_HERO_811p3" => Kerrigan,
        _ => None,
    }
}

pub fn is_active(hp: Hp) -> bool {
    use Hp::*;
    matches!(hp, Scabbs | Floop | Tavish | Sylvanas | Akazamzarak | NagaConquest | Brukan | Barov | Cariel | Galewing | Kerrigan | Etc)
}

/// May "Discover a Hero Power" offer this one? (Not the ones that only act at the start
/// of the game or that hand out powers themselves.)
pub fn poolable(hp: Hp) -> bool {
    use Hp::*;
    !matches!(hp, Sneed | NZoth | Thorim | Nameless | Genn | Finley | Faelin | Nguyen | AFKay | Curator | Raynor | Artanis | Kerrigan | Denathrius | Marin | Buttons | None)
}

pub fn initial_sd(hp: Hp, d: &CardDef) -> [i32; 4] {
    match hp {
        Hp::Thorim => [0, d.num(0).max(60), 0, 0],
        Hp::Jaraxxus => [d.num(0).max(150), 0, 0, 0],
        Hp::Azshara => [d.num(1).max(30), 0, 0, 0],
        Hp::Kerrigan => [1, 0, 0, 0],
        Hp::Artanis => [0, d.num(0).max(14), 0, 0],
        _ => [0; 4],
    }
}

/// The power in combat (Start of Combat), if it acts this combat.
pub fn combat_power(db: &CardDb, s: &Seat) -> Option<HeroPower> {
    let h = &s.hero;
    let sd = match h.hp {
        Hp::Floop if h.sd[0] != 0 => [h.sd[0], 0],
        Hp::Tavish if h.sd[0] > 0 => [h.sd[0], 0],
        Hp::Brukan if h.sd[0] > 0 => [h.sd[0], 0],
        Hp::Wagtoggle => [1 + s.stats.gold_spent / 10, 0],
        Hp::Tamsin => [0, 0],
        _ => return Option::None,
    };
    let _ = db;
    Some(HeroPower { card: h.power, sd, avenge: 0, avenge_max: 0 })
}

/// Start of Combat of these powers.
pub fn soc(c: &mut Combat, side: usize, h: &HeroPower) {
    let alive: Vec<usize> = (0..c.sides[side].board.len()).filter(|&i| c.sides[side].board[i].alive()).collect();
    match c.db.def(h.card).hp_fx {
        Hp::Floop => {
            let e = h.sd[0] as u32;
            let Some(i) = c.sides[side].board.iter().position(|m| m.eid == e && m.alive()) else { return };
            let mate = &c.sides[side].mate;
            let Some(b) = (0..mate.len()).max_by_key(|&j| (c.db.def(mate[j].card).tier, mate[j].atk + mate[j].hp, std::cmp::Reverse(j))) else { return };
            let src = mate[b].clone();
            let x = &mut c.sides[side].board[i];
            x.card = src.card;
            x.golden = src.golden;
            x.atk = src.atk;
            x.hp = src.max_hp;
            x.max_hp = src.max_hp;
            x.kw = src.kw;
            x.sd = src.sd;
            x.attached = src.attached;
        }
        Hp::Tavish => {
            let e = 1 - side;
            let t: Vec<usize> = (0..c.sides[e].board.len()).filter(|&j| c.sides[e].board[j].alive()).collect();
            if let Some(&j) = c.rng.pick(&t) {
                c.damage(e, j, h.sd[0], false, false);
            }
        }
        Hp::Wagtoggle => {
            let n = h.sd[0].max(1);
            for r in crate::shop::LOBBY_TRIBES.iter().copied().chain([race::ABERRATION]) {
                let cands: Vec<usize> = alive.iter().copied().filter(|&i| c.db.def(c.sides[side].board[i].card).races & r != 0).collect();
                if let Some(&i) = c.rng.pick(&cands) {
                    c.sides[side].board[i].buff(n, n);
                }
            }
        }
        Hp::Brukan => match h.sd[0] {
            1 => {
                let el = c.db.id("BG22_HERO_001p_t1et");
                let mut a = alive.clone();
                for _ in 0..4 {
                    if a.is_empty() {
                        break;
                    }
                    let k = c.rng.below(a.len());
                    let i = a.swap_remove(k);
                    c.sides[side].board[i].attached.push(Attached::TempSummon { card: el });
                }
            }
            2 => {
                if let Some(&i) = alive.first() {
                    let a = c.sides[side].board[i].atk;
                    c.sides[side].board[i].atk += a;
                }
            }
            3 => {
                if let Some(&i) = alive.last() {
                    c.sides[side].board[i].kw |= kw::DIVINE_SHIELD | kw::TAUNT;
                }
            }
            _ => {
                let e = 1 - side;
                let mut t: Vec<usize> = (0..c.sides[e].board.len()).filter(|&j| c.sides[e].board[j].alive()).collect();
                for _ in 0..5 {
                    if t.is_empty() {
                        break;
                    }
                    let k = c.rng.below(t.len());
                    let j = t.swap_remove(k);
                    c.damage(e, j, 1, false, false);
                }
            }
        },
        Hp::Tamsin => {
            if let Some(&i) = alive.iter().min_by_key(|&&i| (c.sides[side].board[i].atk, i)) {
                c.sides[side].tamsin = c.sides[side].board[i].eid;
            }
        }
        _ => {}
    }
}

/// Deaths of `side`'s minions this step: Tamsin's chosen minion, N'Zoth's Fish.
pub fn deaths(c: &mut Combat, side: usize, dead: &[(usize, Minion)]) {
    let db = c.db;
    for (_, m) in dead {
        if m.eid != 0 && m.eid == c.sides[side].tamsin {
            c.sides[side].tamsin = 0;
            for x in c.sides[side].board.iter_mut() {
                if x.alive() {
                    x.buff(m.atk.max(0), m.max_hp.max(0));
                }
            }
        }
        let fish = |d: &CardDef| d.fx == crate::effects::Fx::Tw(crate::twfx::TwF::NZothFish);
        if fish(db.def(m.card)) || !m.has_deathrattle() {
            continue;
        }
        for x in c.sides[side].board.iter_mut() {
            if x.alive() && fish(db.def(x.card)) && x.attached.len() < 12 {
                for _ in 0..if x.golden { 2 } else { 1 } {
                    x.attached.push(Attached::TempDr { card: m.card });
                }
            }
        }
    }
}

/// Sneed's Shredder: summon the highest-Health hand minion(s) with Divine Shield.
pub fn shredder(c: &mut Combat, side: usize, pos: usize, m: &Minion) -> usize {
    let mut placed = 0;
    for _ in 0..if m.golden { 2 } else { 1 } {
        let hand = &c.sides[side].hand;
        let Some(j) = (0..hand.len()).max_by_key(|&j| (hand[j].hp, std::cmp::Reverse(j))) else { break };
        let mut x = c.sides[side].hand.remove(j);
        x.eid = c.new_eid();
        x.kw |= kw::DIVINE_SHIELD;
        if c.summon(side, pos + placed, x) {
            placed += 1;
        }
    }
    placed
}

/// After a combat (`take_gains`): Jaraxxus's damage, the Secrets that triggered.
pub fn after_gains(db: &CardDb, h: &mut HeroState, g: &crate::combat::Gains) {
    for sec in &g.secrets_used {
        if let Some(k) = h.secrets.iter().position(|x| x == sec) {
            h.secrets.remove(k);
        }
    }
    if h.hp == Hp::Jaraxxus {
        h.sd[0] -= g.dealt;
        if h.sd[0] <= 0 {
            h.power = db.id("TB_BaconShop_HP_036t");
            h.hp = Hp::NetherPortal;
            h.cost = db.def(h.power).cost;
        }
    }
}

/// Rule bot: value of using the power on `t` (Gold-equivalents, before its price).
pub fn value(db: &CardDb, s: &Seat, t: usize) -> f32 {
    let h = &s.hero;
    let mval = |m: &Minion| crate::bots::mval(db, m);
    match h.hp {
        Hp::Scabbs => 2.5,
        Hp::Sylvanas => 2.6,
        Hp::NagaConquest => 3.5,
        Hp::Akazamzarak => 2.0,
        Hp::Barov => 2.0,
        Hp::Cariel => 1.0 + 0.3 * (h.sd[0] + h.sd[1] + h.sd[2]) as f32,
        Hp::Floop => {
            let chosen = s.board.iter().any(|m| m.eid as i32 == h.sd[0]);
            if chosen || s.board.is_empty() { -1.0 } else { 2.0 - mval(&s.board[t]) * 0.05 }
        }
        Hp::Tavish => {
            let Some(&c) = s.shop.get(t) else { return -1.0 };
            let a = db.def(c).atk + s.shop_buff.get(t).map(|b| b.0).unwrap_or(0);
            0.5 + a as f32 * 0.25
        }
        Hp::Brukan => match t {
            0 => 0.8 + 0.2 * s.board.len().min(4) as f32,
            1 => s.board.first().map(|m| m.atk as f32 * 0.15).unwrap_or(0.0),
            2 => 1.2,
            _ => 1.0,
        },
        Hp::Galewing => [1.0, 1.5, 2.0].get(t).copied().unwrap_or(0.0),
        Hp::Kerrigan => if h.sd[0] == 1 { 5.0 } else { 7.0 },
        Hp::Etc => 3.5,
        _ => -1.0,
    }
}

/// Rule-bot Secret pick (my judgement: the board-saving ones first).
pub fn secret_pick(db: &CardDb, offer: &[CardId]) -> usize {
    let rank = |c: CardId| SECRETS.iter().position(|&x| x == db.def(c).id).map(|k| [5, 4, 3, 2, 6, 1, 7, 0][k]).unwrap_or(0);
    (0..offer.len()).max_by_key(|&k| rank(offer[k])).unwrap_or(0)
}

impl ShopCtx<'_> {
    fn pick_unpooled(&mut self, tier: u8, exact: bool, n: usize) -> CardId {
        let db = self.db;
        let mut cands: Vec<CardId> = self.pool.by_tier[..tier.clamp(1, 7) as usize].iter().flatten().copied()
            .filter(|&c| self.pool.counts[c as usize] > 0 && (!exact || db.def(c).tier == tier)).collect();
        self.rng.shuffle(&mut cands);
        cands.truncate(n);
        cands.into_iter().max_by_key(|&c| db.def(c).atk + db.def(c).hp).unwrap_or(0)
    }

    /// Get card `c` now: from the pool if a copy is left, else a fresh one.
    fn get_card(&mut self, s: &mut Seat, c: CardId) {
        if c == 0 {
            return;
        }
        let x = if self.pool.counts[c as usize] > 0 {
            self.pool.counts[c as usize] -= 1;
            self.bought(s, c)
        } else {
            self.fresh(c)
        };
        self.give(s, x);
        self.gained(s, c);
    }

    fn offer_powers(&mut self, s: &Seat, n: usize, not: &[CardId]) -> Vec<CardId> {
        let mut c: Vec<CardId> = crate::morefx::power_pool(self.db).into_iter().filter(|p| !not.contains(p)).collect();
        self.rng.shuffle(&mut c);
        c.truncate(n);
        let _ = s;
        c
    }

    pub(crate) fn h2_given(&mut self, s: &mut Seat) {
        self.sc_given(s);
        match s.hero.hp {
            Hp::Denathrius => self.quest_discover(s),
            Hp::Sneed if s.board.len() < BOARD_MAX => {
                let x = self.token("BG21_HERO_030t");
                s.board.push(x);
            }
            Hp::NZoth if s.board.len() < BOARD_MAX => {
                let x = self.token("TB_BaconShop_HP_105t");
                s.board.push(x);
            }
            Hp::Thorim => s.hero.sd[0] = self.pick_unpooled(7, true, 3) as i32,
            Hp::Trastath => {
                s.dg.lock_until = 7;
                self.gift_discover(s, 5, 5, 0);
            }
            Hp::Faelin => {
                for (k, t) in [2u8, 4, 6].into_iter().enumerate() {
                    s.hero.sd[k] = self.pick_unpooled(t, true, 3) as i32;
                }
            }
            Hp::Finley if s.discover.is_empty() => {
                let p = s.hero.power;
                let o = self.offer_powers(s, 3, &[p]);
                if !o.is_empty() {
                    s.discover = o;
                    s.fx.disc_mode = crate::morefx::DISC_POWER;
                }
            }
            _ => {}
        }
    }

    pub(crate) fn h2_targets(&self, s: &Seat, h: &HeroState) -> Vec<usize> {
        let db = self.db;
        let free = s.discover.is_empty();
        match h.hp {
            Hp::Scabbs if free && !h.last_opp.is_empty() && s.hand.len() < HAND_MAX => vec![0],
            Hp::Sylvanas if free && s.turn >= 3 && s.hand.len() < HAND_MAX && h.died.iter().any(|&c| db.def(c).pool) => vec![0],
            Hp::Akazamzarak if free && h.secrets.len() < 5 => vec![0],
            Hp::NagaConquest if free && s.hand.len() < HAND_MAX => vec![0],
            Hp::Floop => (0..s.board.len()).collect(),
            Hp::Tavish if h.sd[0] == 0 => (0..crate::spells::shop_minions(db, s)).collect(),
            Hp::Brukan if h.sd[0] == 0 => vec![0, 1, 2, 3],
            Hp::Barov if h.sd[0] == 0 => vec![0],
            Hp::Cariel if !s.board.is_empty() => vec![0],
            Hp::Galewing if h.sd[1] == 0 => vec![0, 1, 2],
            Hp::Kerrigan => self.sc_targets(s),
            Hp::Etc if free && s.tier >= 2 && s.hand.len() < HAND_MAX => vec![0],
            _ => Vec::new(),
        }
    }

    pub(crate) fn h2_power(&mut self, s: &mut Seat, ti: usize) {
        let db = self.db;
        let tier = s.tier;
        match s.hero.hp {
            Hp::Scabbs | Hp::Sylvanas => {
                let src = if s.hero.hp == Hp::Scabbs { s.hero.last_opp.clone() } else { s.hero.died.clone() };
                let mut c: Vec<CardId> = src.into_iter().map(|c| db.def(c).base.unwrap_or(c)).filter(|&c| db.def(c).pool && db.def(c).ctype == CardType::Minion).collect();
                c.sort_unstable();
                c.dedup();
                self.rng.shuffle(&mut c);
                c.truncate(3);
                if !c.is_empty() {
                    s.discover = c;
                    s.fx.disc_mode = DISC_COPY;
                }
            }
            Hp::Akazamzarak => {
                let held = s.hero.secrets.clone();
                let mut c: Vec<CardId> = SECRETS.iter().filter(|id| crate::effects::secret_from(id).map(|x| !held.contains(&x)).unwrap_or(false))
                    .map(|id| db.id(id)).collect();
                self.rng.shuffle(&mut c);
                c.truncate(3);
                if !c.is_empty() {
                    s.discover = c;
                    s.fx.disc_mode = DISC_SECRET;
                }
            }
            Hp::NagaConquest => self.discover_where(s, tier, |x| x.races & race::NAGA != 0),
            Hp::Floop => s.hero.sd[0] = s.board[ti].eid as i32,
            Hp::Tavish => {
                if ti < s.shop.len() {
                    let c = s.shop.remove(ti);
                    let b = if ti < s.shop_buff.len() { s.shop_buff.remove(ti) } else { (0, 0) };
                    if ti < s.shop_disc.len() {
                        s.shop_disc.remove(ti);
                    }
                    s.hero.sd[0] = (db.def(c).atk + b.0).max(1);
                    self.pool.put_back(db, c);
                }
            }
            Hp::Brukan => s.hero.sd[0] = ti as i32 + 1,
            Hp::Kerrigan => self.sc_power(s),
            Hp::Etc => self.buddy_discover(s),
            Hp::Barov => s.hero.sd[0] = 1,
            Hp::Cariel => {
                let d = db.def(s.hero.power);
                let (n, a, h) = (1 + s.hero.sd[0], d.num(0).max(1) + s.hero.sd[1], d.num(1).max(1) + s.hero.sd[2]);
                let mut idx: Vec<usize> = (0..s.board.len()).collect();
                for _ in 0..n {
                    if idx.is_empty() {
                        break;
                    }
                    let k = self.rng.below(idx.len());
                    let i = idx.swap_remove(k);
                    s.board[i].buff(a, h);
                }
            }
            Hp::Galewing => {
                s.hero.sd[0] = ti as i32 + 1;
                s.hero.sd[1] = ti as i32 + 1;
            }
            _ => {}
        }
    }

    /// Every turn, whatever the current power (Nguyen offers new ones each turn).
    pub(crate) fn h2_every_turn(&mut self, s: &mut Seat) {
        let db = self.db;
        self.dm_start_turn(s);
        self.dg_start_turn(s);
        self.sc_every_turn(s);
        self.qs_start_turn(s);
        self.tk_start_turn(s);
        let base = db.def(s.hero.hero).hero_power.map(|p| db.def(p).hp_fx);
        if base == Some(Hp::Nguyen) && s.hero.hero != 0 && s.discover.is_empty() {
            let p = s.hero.power;
            let o = self.offer_powers(s, 2, &[p]);
            if !o.is_empty() {
                s.discover = o;
                s.fx.disc_mode = crate::morefx::DISC_POWER;
            }
        }
    }

    fn thorim(&mut self, s: &mut Seat) {
        if s.hero.hp == Hp::Thorim && !s.hero.spent && s.stats.gold_spent >= s.hero.sd[1] {
            s.hero.spent = true;
            let c = s.hero.sd[0] as CardId;
            self.get_card(s, c);
        }
    }

    /// Varden: put the frozen cards back into the Tavern (after a Refresh or a new turn).
    fn varden_keep(&mut self, s: &mut Seat) {
        let db = self.db;
        let kept = s.hero.kept.clone();
        for &c in kept.iter().rev() {
            let have = s.shop.iter().filter(|&&x| x == c).count();
            let want = kept.iter().filter(|&&x| x == c).count();
            if have >= want || crate::spells::shop_minions(db, s) >= 7 {
                continue;
            }
            if self.pool.counts[c as usize] > 0 {
                self.pool.counts[c as usize] -= 1;
            }
            let b = self.tavern_buff(s, c);
            s.shop.insert(0, c);
            s.shop_buff.insert(0, b);
            s.shop_disc.insert(0, 0);
        }
    }

    pub(crate) fn h2_start_turn(&mut self, s: &mut Seat) {
        let db = self.db;
        let turn = s.turn;
        let tier = s.tier;
        match s.hero.hp {
            Hp::Genn if turn == 4 && !s.hero.spent => {
                s.hero.spent = true;
                let p = s.hero.power;
                let second = self.offer_powers(s, 3, &[p]);
                if !second.is_empty() {
                    let k = crate::morefx::power_pick(db, &second);
                    let mut h2 = HeroState::with_power(db, 0, second[k]);
                    std::mem::swap(&mut s.hero, &mut h2);
                    self.hero_given(s);
                    std::mem::swap(&mut s.hero, &mut h2);
                    s.hero2 = Some(Box::new(h2));
                    let mut not = second.clone();
                    not.push(p);
                    let o = self.offer_powers(s, 3, &not);
                    if !o.is_empty() && s.discover.is_empty() {
                        s.discover = o;
                        s.fx.disc_mode = crate::morefx::DISC_POWER;
                    }
                }
            }
            Hp::Marin if turn == 5 => self.trinket_shop(s, false),
            Hp::Buttons if turn == 8 => self.trinket_shop(s, true),
            Hp::Faelin if turn == 1 => {
                s.gold = 0;
                s.done = true;
            }
            Hp::NetherPortal => {
                for _ in 0..2 {
                    if let Some(c) = self.random_card(tier, |x| x.races & race::DEMON != 0) {
                        let x = self.bought(s, c);
                        self.give(s, x);
                    }
                }
            }
            Hp::Holmes if turn >= 2 && self.rng.chance(3, 4) => self.get_fresh(s, "BG28_810"),
            Hp::Vashj => {
                let id = *self.rng.pick(&VASHJ).unwrap();
                self.get_fresh(s, id);
            }
            Hp::Brukan => s.hero.sd[0] = 0,
            Hp::Galewing if s.hero.sd[1] > 0 => {
                s.hero.sd[1] -= 1;
                if s.hero.sd[1] == 0 {
                    match s.hero.sd[0] {
                        1 => {
                            if let Some(c) = self.pool.random_spell(db, self.rng, tier, |d| d.cost == 1) {
                                let x = self.fresh(c);
                                self.give(s, x);
                            }
                        }
                        2 => s.gold = (s.gold + 2).min(100),
                        _ => self.discover_where(s, tier, |_| true),
                    }
                }
            }
            Hp::Varden => {
                self.varden_keep(s);
                s.hero.kept.clear();
            }
            Hp::Enhanceo => {
                let shop = s.shop.clone();
                s.hero.marks.retain(|(c, _)| shop.contains(c));
            }
            Hp::Thorim => self.thorim(s),
            Hp::Xavius if turn % 4 == 0 => self.gift_discover(s, 1, tier, 0),
            Hp::Tickatus if turn % 4 == 0 => self.prize_discover(s, (turn / 4).clamp(1, 4) as u8),
            Hp::Silas => self.silas_ticket(s),
            _ => {}
        }
    }

    /// Silas: a new Tavern puts a Darkmoon Ticket on one random minion in it.
    fn silas_ticket(&mut self, s: &mut Seat) {
        s.hero.kept.clear();
        let n = crate::spells::shop_minions(self.db, s);
        if n > 0 {
            let c = s.shop[self.rng.below(n)];
            s.hero.kept.push(c);
        }
    }

    pub(crate) fn h2_end_turn(&mut self, s: &mut Seat) {
        self.sc_end_turn(s);
        let db = self.db;
        match s.hero.hp {
            Hp::Azshara => {
                let total: i32 = s.board.iter().map(|m| m.atk).sum();
                s.hero.sd[1] = total;
                if total >= s.hero.sd[0] {
                    let p = db.id("BG22_HERO_007p2");
                    s.hero.power = p;
                    s.hero.hp = Hp::NagaConquest;
                    s.hero.cost = db.def(p).cost;
                }
            }
            Hp::Thorim => self.thorim(s),
            _ => {}
        }
    }

    pub(crate) fn h2_bought(&mut self, s: &mut Seat, card: CardId) {
        self.sc_bought(s, card);
        match s.hero.hp {
            Hp::Thorim => self.thorim(s),
            Hp::Silas => {
                if let Some(k) = s.hero.kept.iter().position(|&c| c == card) {
                    s.hero.kept.remove(k);
                    s.hero.sd[0] += 1;
                    if s.hero.sd[0] >= 3 {
                        s.hero.sd[0] -= 3;
                        let t = s.tier;
                        self.discover_where(s, t, |x| x.tier == t);
                    }
                }
            }
            Hp::Varden => {
                if let Some(k) = s.hero.kept.iter().position(|&c| c == card) {
                    s.hero.kept.remove(k);
                }
            }
            Hp::Enhanceo => {
                if let Some(k) = s.hero.marks.iter().position(|&(c, _)| c == card) {
                    let (_, k2) = s.hero.marks.remove(k);
                    if let Some(m) = s.hand.last_mut() {
                        if m.card == card {
                            m.kw |= k2;
                        }
                    }
                }
            }
            _ => {}
        }
    }

    pub(crate) fn h2_tier_up(&mut self, s: &mut Seat) {
        if s.hero.hp == Hp::Faelin {
            let k = match s.tier { 2 => 0, 4 => 1, 6 => 2, _ => return };
            let c = std::mem::take(&mut s.hero.sd[k]) as CardId;
            self.get_card(s, c);
        }
    }

    pub(crate) fn h2_after_combat(&mut self, s: &mut Seat) {
        let h = &mut s.hero;
        match h.hp {
            Hp::Tavish => h.sd[0] = 0,
            Hp::Barov if h.sd[0] == 1 => {
                h.sd[0] = 0;
                if self.rng.chance(3, 5) {
                    for _ in 0..3 {
                        self.get_fresh(s, "BG28_810");
                    }
                }
            }
            Hp::Barov => h.sd[0] = 0,
            Hp::Cariel => {
                if 1 + h.sd[0] < s.board.len() as i32 {
                    h.sd[0] += 1;
                } else if h.sd[1] <= h.sd[2] {
                    h.sd[1] += 1;
                } else {
                    h.sd[2] += 1;
                }
            }
            _ => {}
        }
    }

    /// After the Tavern is Refreshed (the Refresh action).
    pub fn hero_refreshed(&mut self, s: &mut Seat) {
        self.h2_refreshed(s);
        self.on_hero2(s, |c, s| c.h2_refreshed(s));
    }

    fn h2_refreshed(&mut self, s: &mut Seat) {
        self.sc_refreshed(s);
        let db = self.db;
        match s.hero.hp {
            Hp::Silas => self.silas_ticket(s),
            Hp::Varden => {
                self.varden_keep(s);
                let n = crate::spells::shop_minions(db, s);
                if n == 0 || n >= 7 || s.hero.kept.len() >= 6 {
                    return;
                }
                let Some(i) = (0..n).max_by_key(|&i| (db.def(s.shop[i]).tier, std::cmp::Reverse(i))) else { return };
                let c = s.shop[i];
                let b = s.shop_buff[i];
                s.shop.insert(i + 1, c);
                s.shop_buff.insert(i + 1, b);
                s.shop_disc.insert(i + 1, 0);
                s.hero.kept.push(c);
                s.hero.kept.push(c);
            }
            Hp::Enhanceo => {
                s.hero.marks.clear();
                let n = crate::spells::shop_minions(db, s);
                for _ in 0..2 {
                    if n == 0 {
                        break;
                    }
                    let c = s.shop[self.rng.below(n)];
                    let k = *self.rng.pick(&BONUS_KW).unwrap();
                    match s.hero.marks.iter_mut().find(|(x, _)| *x == c) {
                        Some(m) => m.1 |= k,
                        None => s.hero.marks.push((c, k)),
                    }
                }
            }
            _ => {}
        }
    }
}
