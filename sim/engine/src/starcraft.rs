//! StarCraft heroes and their minions: Jim Raynor (Battlecruiser + Upgrades), Artanis
//! (Warp Gate: a Protoss minion after 14 buys), Kerrigan (Larva that morphs into Zerg).
//! Minion effects ride on the Timewarp dispatch (`TwS` / `TwF`, reached through
//! `twfx` → `twmajor` → `morefx` → here). Their buddies (Tychus, Probius, Broken Horn)
//! come with the Buddies batch.
//!
//! Assumptions (my judgement unless marked; the wiki gives no numbers for them):
//! - Lift Off: only the Refresh action adds an Upgrade (not the new Tavern of a turn). The
//!   kind is uniform among those available at your Tier, at your Tier's level.
//! - Upgrades stack (two Yamato Cannons add their damage). They go to the Battlecruiser on
//!   the board, else in the hand; without one they do nothing.
//! - Colossus: +1 damage (golden +2) per 5 Gold spent while it is on the board or in hand.
//! - Carrier: each Avenge improves the Interceptor by +2/+2 (golden +4/+4).
//! - Void Ray attacking itself gets +5 once.
//! - Larva / Zerg: one Discover a turn for the left-most morphing Zerg, 3 options from the
//!   unlocked tiers (current form excluded); other morphing Zerg morph at random. The
//!   form's own keywords (Taunt, Windfury, Stealth, Venomous) go with the form.
//! - Spawning Pool / Evolution Chamber: the cost drops by 1 at the start of each turn from
//!   turn 2.

use crate::cards::{kw, race, CardDb, CardId};
use crate::combat::Combat;
use crate::effects::{cards_to_hand, Fx};
use crate::heroes::Hp;
use crate::minion::Minion;
use crate::shop::{Seat, ShopCtx, BOARD_MAX, HAND_MAX};
use crate::shopfx::Sfx;
use crate::twfx::{TwF, TwS};

/// Discover modes: a Zerg form (Larva), a Protoss minion for later (Warp Gate).
pub const DISC_MORPH: u8 = 18;
pub const DISC_PROTOSS: u8 = 19;

pub const PROTOSS: [&str; 5] = ["BG31_HERO_802pt", "BG31_HERO_802pt1", "BG31_HERO_802pt4", "BG31_HERO_802pt5", "BG31_HERO_802pt7"];

/// Zerg forms by unlock level (Spawning Pool → Tier 2, Evolution Chamber → Tier 3).
pub const ZERG: [[&str; 3]; 3] = [
    ["BG31_HERO_811t2", "BG31_HERO_811t3", "BG31_HERO_811t4"],
    ["BG31_HERO_811t5", "BG31_HERO_811t6", "BG31_HERO_811t7"],
    ["BG31_HERO_811t8", "BG31_HERO_811t9", "BG31_HERO_811t10"],
];

pub const BATTLECRUISER: &str = "BG31_HERO_801pt";
const LARVA: &str = "BG31_HERO_811t";

/// Battlecruiser `sd[3]` flags.
const F_CONSTRUCTION: i32 = 1;
const F_BUNKER: i32 = 2;
const F_MISSILES: i32 = 4;
const F_CAPACITOR: i32 = 8;

pub fn classify_sfx(id: &str) -> Option<TwS> {
    use TwS::*;
    Some(match id {
        "BG31_HERO_811t3" => Roach, "BG31_HERO_811t9" => Infestor, "BG31_HERO_802pt" => Colossus,
        _ => return crate::buddies::classify_sfx(id),
    })
}

pub fn classify_fx(base: &str) -> Option<TwF> {
    use TwF::*;
    Some(match base {
        "BG31_HERO_801pt" => Battlecruiser, "BG31_HERO_802pt" => Colossus, "BG31_HERO_802pt1" => Carrier,
        "BG31_HERO_802pt4" => PImmortal, "BG31_HERO_802pt5" => VoidRay,
        "BG31_HERO_802pt7" | "BG34_Giant_598" => Mothership,
        "BG31_HERO_811t2" => Zergling, "BG31_HERO_811t4" => Hydralisk, "BG31_HERO_811t5" => Baneling,
        "BG31_HERO_811t6" => Mutalisk, "BG31_HERO_811t7" => Lurker, "BG31_HERO_811t8" => Viper,
        "BG31_HERO_811t10" => Ultralisk,
        _ => return crate::buddies::classify_fx(base),
    })
}

pub fn is_soc(t: TwF) -> bool {
    matches!(t, TwF::Battlecruiser | TwF::PImmortal | TwF::Zergling | TwF::Ultralisk) || crate::buddies::is_soc(t)
}

fn ck(m: &Minion) -> i32 {
    if m.golden { 2 } else { 1 }
}

fn base_id(db: &CardDb, c: CardId) -> &str {
    let d = db.def(c);
    match d.base { Some(b) => &db.def(b).id, None => &d.id }
}

pub fn is_battlecruiser(db: &CardDb, c: CardId) -> bool {
    base_id(db, c) == BATTLECRUISER
}

/// Larva and the Zerg forms (they morph each turn).
pub fn morphs(db: &CardDb, c: CardId) -> bool {
    let b = base_id(db, c);
    b == LARVA || ZERG.iter().flatten().any(|&z| z == b)
}

/// Battlecruiser Upgrade spells: `BG31_HERO_801pt` + kind letter (+ level).
pub fn upgrade_kind(id: &str) -> Option<u8> {
    let rest = id.strip_prefix(BATTLECRUISER)?;
    let k = *rest.as_bytes().first()?;
    (b'a'..=b'j').contains(&k).then_some(k)
}

/// Upgrade card ids available at Tier `t`.
pub fn upgrades_at(t: u8) -> Vec<String> {
    let t = t.clamp(1, 7);
    let lvl = |k: char, l: u8| if l <= 1 { format!("{BATTLECRUISER}{k}") } else { format!("{BATTLECRUISER}{k}{l}") };
    let mut v: Vec<String> = ['a', 'b', 'c', 'd', 'e'].iter().map(|&k| lvl(k, t)).collect();
    if t >= 4 { v.push(lvl('f', t - 3)); }
    if t >= 5 { v.push(lvl('h', t - 4)); }
    if t >= 6 {
        v.push(lvl('i', t - 5));
        v.push(lvl('j', t - 5));
    }
    v
}

/// The seat's Battlecruiser: board first, then hand.
fn bc_ref<'a>(db: &CardDb, s: &'a Seat) -> Option<&'a Minion> {
    s.board.iter().chain(s.hand.iter()).find(|m| is_battlecruiser(db, m.card))
}

fn bc_mut<'a>(db: &CardDb, s: &'a mut Seat) -> Option<&'a mut Minion> {
    if let Some(i) = s.board.iter().position(|m| is_battlecruiser(db, m.card)) {
        return s.board.get_mut(i);
    }
    s.hand.iter_mut().find(|m| is_battlecruiser(db, m.card))
}

/// Advanced Construction: is an Upgrade free now?
pub fn upgrade_free(db: &CardDb, s: &Seat) -> bool {
    s.hero.sd[1] == 0 && bc_ref(db, s).map(|m| m.sd[3] & F_CONSTRUCTION != 0).unwrap_or(false)
}

/// Rule-bot value of an Upgrade (stat points).
pub fn upgrade_value(db: &CardDb, s: &Seat, card: CardId) -> f32 {
    let Some(bc) = bc_ref(db, s) else { return 0.0 };
    let d = db.def(card);
    let n = d.num(0).max(d.num(1)) as f32;
    match upgrade_kind(&d.id).unwrap_or(0) {
        b'a' | b'b' => n,
        b'c' => n * 1.2,
        b'd' => n * s.board.len().saturating_sub(1).max(1) as f32 * 0.6,
        b'e' => n * 1.4,
        b'f' => if bc.sd[3] & F_CONSTRUCTION != 0 { 0.0 } else { 8.0 },
        b'h' => if bc.sd[3] & F_BUNKER != 0 { 0.0 } else { 10.0 },
        b'i' => if bc.sd[3] & F_MISSILES != 0 { 0.0 } else { bc.sd[0] as f32 },
        b'j' => if bc.sd[3] & F_CAPACITOR != 0 { 0.0 } else { (bc.atk + bc.max_hp) as f32 * 0.6 },
        _ => 0.0,
    }
}

/// Rule-bot Zerg form pick (my judgement).
pub fn morph_pick(db: &CardDb, offer: &[CardId]) -> usize {
    let rank = |c: CardId| match base_id(db, c) {
        "BG31_HERO_811t10" => 9, "BG31_HERO_811t9" => 8, "BG31_HERO_811t2" => 7, "BG31_HERO_811t4" => 6,
        "BG31_HERO_811t8" => 5, "BG31_HERO_811t5" => 4, "BG31_HERO_811t6" => 3, "BG31_HERO_811t7" => 3,
        _ => 1,
    };
    (0..offer.len()).max_by_key(|&k| rank(offer[k])).unwrap_or(0)
}

/// Rule-bot Protoss pick (my judgement).
pub fn protoss_pick(db: &CardDb, offer: &[CardId]) -> usize {
    let rank = |c: CardId| PROTOSS.iter().position(|&p| p == base_id(db, c)).map(|k| [3, 5, 4, 2, 1][k]).unwrap_or(0);
    (0..offer.len()).max_by_key(|&k| rank(offer[k])).unwrap_or(0)
}

impl ShopCtx<'_> {
    /// Start of the game.
    pub(crate) fn sc_given(&mut self, s: &mut Seat) {
        match s.hero.hp {
            Hp::Raynor if s.board.len() < BOARD_MAX => {
                let x = self.token(BATTLECRUISER);
                s.board.push(x);
            }
            Hp::Kerrigan if s.board.len() < BOARD_MAX => {
                let x = self.token(LARVA);
                s.board.push(x);
            }
            Hp::Artanis => {
                let db = self.db;
                let mut c: Vec<CardId> = PROTOSS.iter().map(|id| db.id(id)).collect();
                self.rng.shuffle(&mut c);
                c.truncate(2);
                if s.discover.is_empty() {
                    s.discover = c;
                    s.fx.disc_mode = DISC_PROTOSS;
                } else {
                    s.hero.sd[0] = c[0] as i32;
                }
            }
            _ => {}
        }
    }

    pub(crate) fn sc_every_turn(&mut self, s: &mut Seat) {
        if s.hero.hp == Hp::Raynor { s.hero.sd[1] = 0; }
        if s.hero.hp == Hp::Kerrigan && s.hero.sd[0] < 3 && s.turn > 1 {
            s.hero.cost = (s.hero.cost - 1).max(0);
        }
    }

    pub(crate) fn sc_targets(&self, s: &Seat) -> Vec<usize> {
        if s.hero.hp == Hp::Kerrigan && s.hero.sd[0] < 3 { vec![0] } else { Vec::new() }
    }

    /// Kerrigan: unlock the next Zerg tier; the power becomes the next one.
    pub(crate) fn sc_power(&mut self, s: &mut Seat) {
        if s.hero.hp != Hp::Kerrigan {
            return;
        }
        s.hero.sd[0] = (s.hero.sd[0] + 1).min(3);
        let id = if s.hero.sd[0] == 2 { "BG31_HERO_811p2" } else { "BG31_HERO_811p3" };
        let p = self.db.id(id);
        s.hero.power = p;
        s.hero.cost = self.db.def(p).cost;
    }

    pub(crate) fn sc_refreshed(&mut self, s: &mut Seat) {
        if s.hero.hp != Hp::Raynor {
            return;
        }
        let ids = upgrades_at(s.tier);
        let Some(id) = self.rng.pick(&ids).cloned() else { return };
        let Some(c) = self.db.try_id(&id) else { return };
        s.shop.push(c);
        s.shop_buff.push((0, 0));
        s.shop_disc.push(0);
    }

    pub(crate) fn sc_bought(&mut self, s: &mut Seat, card: CardId) {
        let db = self.db;
        match s.hero.hp {
            Hp::Raynor if upgrade_kind(&db.def(card).id).is_some() => {
                if bc_ref(db, s).map(|m| m.sd[3] & F_CONSTRUCTION != 0).unwrap_or(false) {
                    s.hero.sd[1] = 1;
                }
            }
            Hp::Artanis if s.hero.sd[1] > 0 => {
                s.hero.sd[1] -= 1;
                if s.hero.sd[1] == 0 && s.hero.sd[0] != 0 {
                    let c = std::mem::take(&mut s.hero.sd[0]) as CardId;
                    let x = self.fresh(c);
                    self.give(s, x);
                    self.gained(s, c);
                }
            }
            _ => {}
        }
    }

    pub(crate) fn sc_end_turn(&mut self, s: &mut Seat) {
        let db = self.db;
        let bunker = s.board.iter().any(|m| is_battlecruiser(db, m.card) && m.sd[3] & F_BUNKER != 0);
        if bunker && s.hand.len() < HAND_MAX {
            let t = s.tier;
            if let Some(c) = self.random_card(t, |d| d.races & race::MECH != 0 && d.kw & kw::MAGNETIC != 0) {
                let x = self.bought(s, c);
                self.give(s, x);
            }
        }
    }

    /// Cast a Battlecruiser Upgrade.
    pub(crate) fn sc_cast(&mut self, s: &mut Seat, card: CardId) {
        let db = self.db;
        let d = db.def(card);
        let Some(k) = upgrade_kind(&d.id) else { return };
        let (n0, n1) = (d.num(0), d.num(1));
        let Some(bc) = bc_mut(db, s) else { return };
        match k {
            b'a' => bc.atk += n0,
            b'b' => bc.buff(0, n1),
            b'c' => bc.sd[0] += n0.max(1),
            b'd' => bc.sd[1] += n0.max(1),
            b'e' => {
                bc.sd[2] += n0.max(1);
                bc.kw |= kw::DEATHRATTLE;
            }
            b'f' => bc.sd[3] |= F_CONSTRUCTION,
            b'h' => bc.sd[3] |= F_BUNKER,
            b'i' => bc.sd[3] |= F_MISSILES,
            b'j' => {
                bc.sd[3] |= F_CAPACITOR;
                bc.kw |= kw::REBORN;
            }
            _ => {}
        }
    }

    /// A Discover of this module was picked.
    pub(crate) fn sc_picked(&mut self, s: &mut Seat, mode: u8, c: CardId) {
        if mode == DISC_PROTOSS {
            s.hero.sd[0] = c as i32;
            return;
        }
        let db = self.db;
        if let Some(i) = s.board.iter().position(|m| morphs(db, m.card) && m.sd[3] != 1) {
            self.morph(s, i, c);
        }
    }

    /// Minion `i` becomes Zerg form `form` (golden stays golden), keeping its stats and
    /// enchantments.
    fn morph(&mut self, s: &mut Seat, i: usize, form: CardId) {
        let db = self.db;
        let m = &mut s.board[i];
        let card = if m.golden { db.golden_of(form) } else { form };
        let old = db.def(m.card).kw;
        m.kw = (m.kw & !old) | db.def(card).kw;
        m.card = card;
        m.sd = [0; 4];
    }

    fn zerg_offer(&mut self, s: &Seat, cur: CardId, n: usize) -> Vec<CardId> {
        let db = self.db;
        let lvl = if s.hero.hp == Hp::Kerrigan { s.hero.sd[0].clamp(1, 3) as usize } else { 1 };
        let curb = base_id(db, cur).to_string();
        let mut c: Vec<CardId> = ZERG[..lvl].iter().flatten().filter(|&&z| z != curb).map(|z| db.id(z)).collect();
        self.rng.shuffle(&mut c);
        c.truncate(n);
        c
    }

    /// Start of turn: morphing Zerg pick their form.
    pub(crate) fn sc_start_turn(&mut self, s: &mut Seat) {
        let db = self.db;
        // Broken Horn's Zerg (`sd[3] = 1`) don't morph
        let zs: Vec<usize> = (0..s.board.len()).filter(|&i| morphs(db, s.board[i].card) && s.board[i].sd[3] != 1).collect();
        for (k, &i) in zs.iter().enumerate() {
            let cur = s.board[i].card;
            if k == 0 && s.discover.is_empty() {
                let o = self.zerg_offer(s, cur, 3);
                if !o.is_empty() {
                    s.discover = o;
                    s.fx.disc_mode = DISC_MORPH;
                }
            } else if let Some(&c) = self.zerg_offer(s, cur, 1).first() {
                self.morph(s, i, c);
            }
        }
    }

    /// End of turn of minion `i` (Roach).
    pub(crate) fn sc_eot(&mut self, s: &mut Seat, i: usize, t: TwS, k: i32) {
        if t == TwS::Roach {
            let h = s.tier as i32 * k;
            s.board[i].buff(0, h);
        }
    }

    /// A card was played (Infestor). `me`: the minion played, if any.
    pub(crate) fn sc_card_played(&mut self, s: &mut Seat, me: Option<u32>) {
        let db = self.db;
        let n: i32 = s.board.iter().filter(|m| Some(m.eid) != me && db.def(m.card).sfx == Sfx::Tw(TwS::Infestor)).map(ck).sum();
        if n > 0 {
            for m in s.board.iter_mut() {
                m.buff(n, n);
            }
        }
    }

    /// Gold was spent (Colossus).
    pub(crate) fn sc_gold_spent(&mut self, s: &mut Seat, n: i32) {
        let db = self.db;
        for m in s.board.iter_mut().chain(s.hand.iter_mut()) {
            if db.def(m.card).sfx == Sfx::Tw(TwS::Colossus) {
                m.sd[2] += n;
                while m.sd[2] >= 5 {
                    m.sd[2] -= 5;
                    m.sd[1] += ck(m);
                }
            }
        }
    }
}

// ---------------------------------------------------------------- combat

fn perm(c: &mut Combat, side: usize, e: u32, a: i32, h: i32) {
    if let Some(x) = c.sides[side].board.iter_mut().find(|x| x.eid == e) {
        x.buff(a, h);
    }
    c.sides[side].gains.perm.push((e, a, h));
}

pub fn start_of_combat(c: &mut Combat, side: usize, i: usize, t: TwF) {
    let m = c.sides[side].board[i].clone();
    let k = ck(&m);
    match t {
        TwF::Battlecruiser => {
            if m.sd[3] & F_CAPACITOR != 0 && !c.sides[side].full_reborn.contains(&m.eid) {
                c.sides[side].full_reborn.push(m.eid);
            }
            if m.sd[0] > 0 {
                let times = if m.sd[3] & F_MISSILES != 0 { 2 } else { 1 };
                for _ in 0..times {
                    let e = &c.sides[1 - side].board;
                    let Some(j) = (0..e.len()).filter(|&j| e[j].alive()).max_by_key(|&j| (e[j].hp, std::cmp::Reverse(j))) else { break };
                    c.damage(1 - side, j, m.sd[0], false, false);
                }
            }
        }
        TwF::PImmortal => {
            let b = &c.sides[side].board;
            let (mut a, mut h) = (0, 0);
            for j in [i.wrapping_sub(1), i + 1] {
                if let Some(x) = b.get(j).filter(|x| x.alive()) {
                    a += x.atk;
                    h += x.hp;
                }
            }
            c.sides[side].board[i].buff(a * k, h * k);
        }
        TwF::Zergling => {
            for r in 0..k as usize {
                let mut x = m.clone();
                x.eid = c.new_eid();
                if !c.summon(side, i + 1 + r, x) {
                    break;
                }
            }
        }
        TwF::Ultralisk => {
            let x = &mut c.sides[side].board[i];
            let f = k + 1;
            x.atk *= f;
            x.hp *= f;
            x.max_hp *= f;
        }
        _ => crate::buddies::start_of_combat(c, side, i, t),
    }
}

/// A friendly minion of side `s` (index `ai`) attacks enemy `ti` (before Rally checks):
/// Void Ray, and the attacker's own Rally-like effects here.
pub fn attack(c: &mut Combat, s: usize, ai: usize, ti: usize) {
    let db = c.db;
    let m = c.sides[s].board[ai].clone();
    // Void Ray: the attacker and the Void Ray gain Attack permanently
    let rays: Vec<(u32, i32)> = c.sides[s].board.iter().filter(|x| x.alive() && db.def(x.card).fx == Fx::Tw(TwF::VoidRay))
        .map(|x| (x.eid, 5 * ck(x))).collect();
    for (e, a) in rays {
        perm(c, s, m.eid, a, 0);
        if e != m.eid {
            perm(c, s, e, a, 0);
        }
    }
    let Fx::Tw(t) = db.def(m.card).fx else { return };
    match t {
        TwF::Battlecruiser if m.sd[1] > 0 => {
            for x in c.sides[s].board.iter_mut().filter(|x| x.alive() && x.eid != m.eid) {
                x.atk += m.sd[1];
            }
        }
        TwF::Hydralisk => {
            let a = c.sides[s].tier as i32 * ck(&m);
            perm(c, s, m.eid, a, 0);
        }
        TwF::Colossus => {
            let e = 1 - s;
            let n = c.sides[e].board.len();
            for j in [ti.wrapping_sub(1), ti + 1] {
                if j < n && c.sides[e].board[j].alive() {
                    c.damage(e, j, m.sd[1].max(1), false, false);
                }
            }
        }
        _ => {}
    }
}

/// Is this attacker Immune while attacking (Viper)?
pub fn immune_attacking(db: &CardDb, m: &Minion) -> bool {
    db.def(m.card).fx == Fx::Tw(TwF::Viper)
}

pub fn deathrattle(c: &mut Combat, side: usize, _pos: usize, m: &Minion, t: TwF) -> usize {
    match t {
        TwF::Battlecruiser if m.sd[2] > 0 => {
            let n = m.sd[2];
            if let Some(x) = c.sides[side].board.iter_mut().find(|x| x.alive() && x.eid != m.eid) {
                x.buff(n, n);
            }
        }
        TwF::Baneling => {
            for _ in 0..ck(m) {
                let e = &c.sides[1 - side].board;
                let alive: Vec<usize> = (0..e.len()).filter(|&j| e[j].alive()).collect();
                let Some(&j) = c.rng.pick(&alive) else { break };
                c.damage(1 - side, j, m.atk.max(0), false, false);
            }
        }
        _ => return crate::buddies::deathrattle(c, side, _pos, m, t),
    }
    0
}

pub fn avenge_threshold(db: &CardDb, m: &Minion, t: TwF) -> Option<i32> {
    match t {
        TwF::Carrier => Some(4),
        TwF::Mothership => Some(db.def(m.card).bnum(0).max(4)),
        TwF::Lurker => Some(1),
        _ => None,
    }
}

pub fn avenge(c: &mut Combat, side: usize, m: &Minion, t: TwF) {
    let k = ck(m);
    match t {
        TwF::Carrier => {
            let Some(i) = c.sides[side].board.iter().position(|x| x.eid == m.eid) else { return };
            let n = c.sides[side].board[i].sd[1].max(1);
            let id = if m.golden { "BG31_HERO_802pt1t_G" } else { "BG31_HERO_802pt1t" };
            let card = c.db.id(id);
            let mut x = c.make(card);
            x.atk = n;
            x.hp = n;
            x.max_hp = n;
            c.summon(side, i + 1, x);
            if let Some(y) = c.sides[side].board.iter_mut().find(|y| y.eid == m.eid) {
                y.sd[1] += 2 * k;
                let (e, sd) = (y.eid, y.sd);
                c.sides[side].gains.sd.push((e, sd));
            }
        }
        TwF::Mothership => {
            for _ in 0..k {
                let id = *c.rng.pick(&PROTOSS).unwrap();
                let card = c.db.id(id);
                c.sides[side].gains.cards.push(card);
            }
            cards_to_hand(c, side, k as usize);
        }
        TwF::Lurker => perm(c, side, m.eid, k, k),
        _ => {}
    }
}

/// A minion of side `ks` killed an enemy: Mutalisks gain Attack permanently.
pub fn kill(c: &mut Combat, ks: usize) {
    crate::buddies::kill(c, ks);
    let db = c.db;
    let v: Vec<(u32, i32)> = c.sides[ks].board.iter().filter(|x| x.alive() && db.def(x.card).fx == Fx::Tw(TwF::Mutalisk))
        .map(|x| (x.eid, 3 * ck(x))).collect();
    for (e, a) in v {
        perm(c, ks, e, a, 0);
    }
}
