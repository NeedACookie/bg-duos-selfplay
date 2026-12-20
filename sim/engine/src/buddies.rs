//! Buddies: each hero's companion minion (`*_Buddy`, plus a few Buddy-tagged cards). In
//! normal games they only come from E.T.C., Band Manager ("Sign a New Artist": Discover a
//! Buddy, from Tier 2) and from other Buddies (Lei, Maxwell, Friend of a Friend).
//!
//! Effects ride on the Timewarp dispatch (`TwS` / `TwF`, reached via `starcraft`). Buddies
//! whose Timewarped copy was already modelled reuse it (Kil'rek, Vaelastrasz, Loyal
//! Henchman, Tamuzo, Shining Sailor, Snow Elemental, Evergreen Botani).
//!
//! Not modelled (so E.T.C. doesn't offer them): the Buddies that only work with their own
//! hero's power (Flight Trainer, Crabby, Watfin, Street Magician, Nexus Lord, ...), and those
//! that need state the engine lacks (hero damage, stat-gain events, the teammate's hero, the
//! Yogg wheel, "helpful cards", hats, Frozen Tavern cards, Undead Creations).
//!
//! Assumptions (my judgement):
//! - E.T.C. offers 3 different modelled Buddies of your Tier or lower; the pick is a plain
//!   copy (Buddies aren't in the Tavern pool).
//! - Lei / Timewarped Lei / Maxwell: "the Buddy of your Hero Power" is the hero's `_Buddy`
//!   card, modelled or not.
//! - Halfus: a 50% chance the Discover is replaced by Passing a random card of your Tier
//!   (Duos); otherwise a normal Discover.
//! - Broken Horn: the bot's pick among 3 random Zerg (no Discover), set to 6/6, and it no
//!   longer morphs (`sd[3] = 1`).
//! - Ticket Collector: the Prize Tier is the one Tickatus would get next.
//! - Malorne: +1/+1 (golden +2/+2) per 3 Gold spent this game, applied as Gold is spent.
//! - Shadowy Construct, Monstrosity, Gadrin, Taggawag: combat-only gains.

use crate::cards::{kw, race, CardDb, CardId, CardType};
use crate::combat::Combat;
use crate::effects::{cards_to_hand, Fx};
use crate::minion::Minion;
use crate::shop::{Seat, ShopCtx, HAND_MAX};
use crate::shopfx::{Sfx, ToPartner};
use crate::twfx::{TwF, TwS};

pub fn classify_sfx(id: &str) -> Option<TwS> {
    use TwS::*;
    Some(match id {
        "BG20_HERO_101_Buddy" => BElekk, "BG20_HERO_102_Buddy" => BSaurfang, "BG20_HERO_280_Buddy" => BNightmare,
        "BG22_HERO_002_Buddy" => BFrostwolf, "BG22_HERO_003_Buddy" => BStormpike, "BG22_HERO_200_Buddy" => BScrubber,
        "BG22_HERO_201_Buddy" => BSubChef, "BG24_HERO_204_Buddy" => BMedico, "BG26_HERO_104_Buddy" => BAkali,
        "BG28_HERO_400_Buddy" => BBoxCars, "BG28_HERO_800_Buddy" => BReliquary, "BG28_HERO_801_Buddy" => BFrogs,
        "BG31_HERO_003_Buddy" => BSunbeam, "BG31_HERO_006_Buddy" => BArchive, "BG32_HERO_001_Buddy" => BMalorne,
        "BGDUO_HERO_104_Buddy" => BChu, "BGDUO_HERO_222_Buddy" => BHalfusM, "BGDUO_HERO_223_Buddy" => BHalfusW,
        "TB_BaconShop_HERO_01_Buddy" => BSi7, "TB_BaconShop_HERO_02_Buddy" => BApostle,
        "TB_BaconShop_HERO_10_Buddy" => BMogul, "TB_BaconShop_HERO_16_Buddy" => BSnack,
        "TB_BaconShop_HERO_18_Buddy" => BTuskarr, "TB_BaconShop_HERO_23_Buddy" => BMuck,
        "TB_BaconShop_HERO_28_Buddy" => BClockwork, "BG20_HERO_202_Buddy" | "BG34_Giant_602" => BLei,
        "TB_BaconShop_HERO_40_Buddy" => BMaxwell, "TB_BaconShop_HERO_49_Buddy" => BMagnus,
        "TB_BaconShop_HERO_59_Buddy" => BSklibb, "TB_BaconShop_HERO_64_Buddy" => BDagwik,
        "TB_BaconShop_HERO_75_Buddy" => BLantern, "TB_BaconShop_HERO_92_Buddy" => BYShaarj,
        "TB_BaconShop_HERO_93_Buddy" => BNZoth, "TB_BaconShop_HERO_94_Buddy" => BTicket,
        "BG25_HERO_105_Buddy" => BTalent, "BG31_HERO_005_Buddy" => BMiniZerek, "BG31_HERO_801_Buddy" => BTychus,
        "BG31_HERO_802_Buddy" | "BG34_Giant_121" => BProbius, "BG31_HERO_811_Buddy" => BBrokenHorn,
        "BG22_404" => BFriend, "TB_BaconShop_HERO_72_Buddy" => BBarovApp, "TB_BaconShop_HERO_68_Buddy" => BSharkbait,
        _ => return None,
    })
}

pub fn classify_fx(base: &str) -> Option<TwF> {
    use TwF::*;
    Some(match base {
        "BG20_HERO_100_Buddy" => BIcesnarl, "BG20_HERO_201_Buddy" => BGadrin, "BG20_HERO_282_Buddy" => BMonstrosity,
        "BG25_HERO_103_Buddy" => BShadowy, "TB_BaconShop_HERO_14_Buddy" => BTaggawag,
        "TB_BaconShop_HERO_17_Buddy" => BSquirrel, "TB_BaconShop_HERO_18_Buddy" => BTuskarr,
        "TB_BaconShop_HERO_41_Buddy" => BTombDiver, "TB_BaconShop_HERO_43_Buddy" => BEgg,
        "TB_BaconShop_HERO_702_Buddy" => BSoulkeeper, "TB_BaconShop_HERO_76_Buddy" | "BG34_Giant_592" => BSpiritAir,
        "TB_BaconShop_HERO_95_Buddy" => BTreant,
        _ => return None,
    })
}

/// Buddies that reuse an effect modelled before (their Timewarped copies).
pub const REUSED: [&str; 7] = [
    "TB_BaconShop_HERO_37_Buddy", "TB_BaconShop_HERO_56_Buddy", "TB_BaconShop_HERO_45_Buddy",
    "BG23_HERO_201_Buddy", "BG26_HERO_101_Buddy", "TB_BaconShop_HERO_78_Buddy", "TB_BaconShop_HERO_74_Buddy",
];

pub fn is_soc(t: TwF) -> bool {
    matches!(t, TwF::BGadrin | TwF::BTaggawag)
}

fn ck(m: &Minion) -> i32 {
    if m.golden { 2 } else { 1 }
}

pub fn is_buddy(db: &CardDb, c: CardId) -> bool {
    let d = db.def(c);
    let id = match d.base { Some(b) => &db.def(b).id, None => &d.id };
    id.ends_with("_Buddy") || id == "BG22_404"
}

/// The Buddies E.T.C. can offer: the modelled ones (non-golden).
pub fn modelled(db: &CardDb) -> Vec<CardId> {
    (0..db.defs.len() as CardId).filter(|&c| {
        let d = db.def(c);
        d.ctype == CardType::Minion && d.base.is_none() && is_buddy(db, c)
            && (classify_sfx(&d.id).is_some() || classify_fx(&d.id).is_some() || REUSED.contains(&d.id.as_str()))
    }).collect()
}

const BONUS_KW: u32 = kw::TAUNT | kw::DIVINE_SHIELD | kw::WINDFURY | kw::REBORN | kw::VENOMOUS;

impl ShopCtx<'_> {
    fn bd_holders(&self, s: &Seat, t: TwS) -> Vec<(u32, i32)> {
        s.board.iter().filter(|m| self.db.def(m.card).sfx == Sfx::Tw(t)).map(|m| (m.eid, ck(m))).collect()
    }

    fn pos(s: &Seat, e: u32) -> Option<usize> {
        s.board.iter().position(|m| m.eid == e)
    }

    fn get_minion(&mut self, s: &mut Seat, max_tier: u8, pred: impl Fn(&crate::cards::CardDef) -> bool) {
        if let Some(c) = self.random_card(max_tier, pred) {
            let x = self.bought(s, c);
            self.give(s, x);
        }
    }

    fn get_spell(&mut self, s: &mut Seat, max_tier: u8, pred: impl Fn(&crate::cards::CardDef) -> bool) {
        if let Some(c) = self.pool.random_spell(self.db, self.rng, max_tier, pred) {
            let x = self.fresh(c);
            self.give(s, x);
        }
    }

    /// Discover 3 different Tavern spells matching `pred` (Tier ≤ `max_tier`).
    fn discover_spell_where(&mut self, s: &mut Seat, max_tier: u8, pred: impl Fn(&crate::cards::CardDef) -> bool) {
        let db = self.db;
        let mut offer: Vec<CardId> = Vec::new();
        while offer.len() < 3 {
            let taken = offer.clone();
            let Some(c) = self.pool.random_spell(db, self.rng, max_tier, |d| pred(d) && !taken.iter().any(|&o| db.def(o).id == d.id)) else { break };
            self.pool.counts[c as usize] -= 1;
            offer.push(c);
        }
        if s.discover.is_empty() && !offer.is_empty() {
            s.discover = offer;
        } else {
            for c in offer {
                self.pool.put_back(db, c);
            }
        }
    }

    /// E.T.C.: Discover a Buddy (a plain copy).
    pub(crate) fn buddy_discover(&mut self, s: &mut Seat) {
        let db = self.db;
        let t = s.tier;
        let mut c: Vec<CardId> = modelled(db).into_iter().filter(|&b| db.def(b).tier <= t).collect();
        self.rng.shuffle(&mut c);
        c.truncate(3);
        if s.discover.is_empty() && !c.is_empty() {
            s.discover = c;
            s.fx.disc_mode = crate::heroes2::DISC_COPY;
        }
    }

    /// The hero's own Buddy (Lei, Maxwell).
    fn own_buddy(&mut self, s: &mut Seat) {
        let id = format!("{}_Buddy", self.db.def(s.hero.hero).id);
        let Some(c) = self.db.try_id(&id) else { return };
        if s.hand.len() < HAND_MAX {
            let x = self.fresh(c);
            self.give(s, x);
        }
    }

    pub(crate) fn bd_battlecry(&mut self, s: &mut Seat, pos: usize, t: TwS, k: i32) {
        let db = self.db;
        let tier = s.tier;
        let me = s.board[pos].eid;
        for _ in 0..k {
            match t {
                TwS::BSubChef => {
                    for tt in [1u8, 3, 5] {
                        self.get_minion(s, tt, |d| d.tier == tt);
                    }
                }
                TwS::BTuskarr => {
                    let id = *self.rng.pick(&crate::spells::BOUNTIES).unwrap();
                    self.get_fresh(s, id);
                }
                TwS::BMuck => self.get_minion(s, tier, |d| d.kw & kw::BATTLECRY != 0),
                TwS::BClockwork => {
                    let t2 = (tier + 1).min(6);
                    self.discover_where(s, t2, |x| x.tier == t2);
                }
                TwS::BSunbeam => self.discover_spell_where(s, 7, |d| d.cost >= 3),
                TwS::BApostle => {
                    let n = crate::spells::shop_minions(db, s);
                    for i in 0..n {
                        let old = s.shop[i];
                        let t2 = (db.def(old).tier + 1).min(6);
                        if let Some(c) = self.random_card(t2, |d| d.tier == t2) {
                            self.pool.put_back(db, old);
                            s.shop[i] = c;
                            s.shop_buff[i] = self.tavern_buff(s, c);
                        }
                    }
                }
                TwS::BNZoth => {
                    let best = (0..s.board.len()).filter(|&j| {
                        let x = &s.board[j];
                        x.eid != me && !x.golden && x.has_deathrattle() && db.def(x.card).golden.is_some()
                    }).max_by_key(|&j| (db.def(s.board[j].card).tier, std::cmp::Reverse(j)));
                    if let Some(j) = best {
                        self.make_golden(s, j);
                    }
                }
                TwS::BTalent => {
                    let best = (0..s.board.len()).filter(|&j| {
                        let x = &s.board[j];
                        x.eid != me && !x.golden && is_buddy(db, x.card) && db.def(x.card).golden.is_some()
                    }).max_by_key(|&j| (db.def(s.board[j].card).tier, std::cmp::Reverse(j)));
                    if let Some(j) = best {
                        self.make_golden(s, j);
                    }
                }
                TwS::BMiniZerek => {
                    let n = crate::spells::shop_minions(db, s);
                    let Some(i) = (0..n).max_by_key(|&i| (db.def(s.shop[i]).tier, db.def(s.shop[i]).atk + db.def(s.shop[i]).hp + s.shop_buff[i].0 + s.shop_buff[i].1)) else { continue };
                    let (c, b) = (s.shop[i], s.shop_buff[i]);
                    let Some(p) = Self::pos(s, me) else { continue };
                    let mut x = Minion::new(db, c, me);
                    x.buff(b.0, b.1);
                    s.board[p] = x;
                }
                _ => {}
            }
        }
    }

    pub(crate) fn bd_eot(&mut self, s: &mut Seat, i: usize, t: TwS, k: i32) {
        let db = self.db;
        let n = s.board.len();
        let tier = s.tier;
        match t {
            TwS::BFrostwolf if n > 0 => s.board[0].atk += 10 * k,
            TwS::BStormpike if n > 0 => s.board[n - 1].buff(0, 10 * k),
            TwS::BMogul => {
                s.fx.extra_gold += k;
            }
            TwS::BSnack => {
                let (a, h) = (s.board[i].atk, s.board[i].hp);
                let c: Vec<usize> = (0..n).filter(|&j| j != i && db.def(s.board[j].card).tier == 3).collect();
                for _ in 0..k {
                    if let Some(&j) = self.rng.pick(&c) {
                        s.board[j].buff(a, h);
                    }
                }
            }
            TwS::BDagwik => {
                for _ in 0..k {
                    let g: Vec<usize> = (0..s.board.len()).filter(|&j| s.board[j].golden).collect();
                    if let Some(&j) = self.rng.pick(&g) {
                        s.board[j].buff(5, 5);
                    }
                }
            }
            TwS::BLantern => {
                for _ in 0..2 * k {
                    self.get_spell(s, tier, crate::spells::gives_stats);
                }
            }
            TwS::BAkali => {
                s.board[i].sd[0] -= 1;
                if s.board[i].sd[0] <= 0 {
                    s.board[i].sd[0] = db.def(s.board[i].card).num(0).max(2);
                    if let Some(c) = s.hand.first().map(|x| x.card) {
                        for _ in 0..k {
                            if s.hand.len() < HAND_MAX {
                                let base = db.def(c).base.unwrap_or(c);
                                let x = self.fresh(base);
                                self.give(s, x);
                            }
                        }
                    }
                }
            }
            TwS::BChu if self.duos => {
                for _ in 0..k {
                    let m = crate::spells::shop_minions(db, s);
                    let Some(j) = (0..m).max_by_key(|&j| db.def(s.shop[j]).tier) else { break };
                    let c = s.shop.remove(j);
                    let b = s.shop_buff.remove(j);
                    if j < s.shop_disc.len() {
                        s.shop_disc.remove(j);
                    }
                    let mut x = self.fresh(c);
                    x.buff(b.0, b.1);
                    self.out.push(ToPartner::Pass(x));
                }
            }
            _ => {}
        }
    }

    pub(crate) fn bd_start_turn(&mut self, s: &mut Seat) {
        let db = self.db;
        let tier = s.tier;
        for m in s.board.iter_mut() {
            if db.def(m.card).sfx == Sfx::Tw(TwS::BReliquary) {
                m.sd[3] = 0;
            }
        }
        for (_, k) in self.bd_holders(s, TwS::BMagnus) {
            s.fx.free_refreshes += 2 * k;
        }
        for (_, k) in self.bd_holders(s, TwS::BLei) {
            for _ in 0..k {
                self.own_buddy(s);
            }
        }
        for (_, k) in self.bd_holders(s, TwS::BBoxCars) {
            for _ in 0..k {
                let t = 1 + self.rng.below(6) as u8;
                self.discover_spell_where(s, t, |d| d.tier == t);
            }
        }
        for t in [TwS::BHalfusM, TwS::BHalfusW] {
            for (_, k) in self.bd_holders(s, t) {
                for _ in 0..k {
                    if self.duos && self.rng.chance(1, 2) {
                        let c = if t == TwS::BHalfusM { self.random_card(tier, |d| d.tier == tier) } else { self.pool.random_spell(db, self.rng, tier, |d| d.tier == tier) };
                        if let Some(c) = c {
                            let x = self.fresh(c);
                            self.out.push(ToPartner::Pass(x));
                        }
                    } else if t == TwS::BHalfusM {
                        self.discover_where(s, tier, |x| x.tier == tier);
                    } else {
                        self.discover_spell_where(s, tier, |d| d.tier == tier);
                    }
                }
            }
        }
    }

    pub(crate) fn bd_bought(&mut self, s: &mut Seat, card: CardId) {
        let db = self.db;
        let d = db.def(card);
        let minion = d.ctype == CardType::Minion;
        let last = s.hand.len().checked_sub(1).filter(|&h| s.hand[h].card == card);
        let (ba, bh, bkw) = last.map(|h| (s.hand[h].atk, s.hand[h].hp, s.hand[h].kw)).unwrap_or((d.atk, d.hp, d.kw));
        for (e, k) in self.bd_holders(s, TwS::BSi7) {
            if let Some(p) = Self::pos(s, e) {
                s.board[p].buff(2 * k, 2 * k);
            }
        }
        for (_, k) in self.bd_holders(s, TwS::BNightmare) {
            for i in 0..crate::spells::shop_minions(db, s) {
                s.shop_buff[i].0 += 2 * k;
                s.shop_buff[i].1 += 2 * k;
            }
        }
        if minion {
            for (e, k) in self.bd_holders(s, TwS::BSaurfang) {
                if let Some(p) = Self::pos(s, e) {
                    s.board[p].buff(ba / 2 * k, bh / 2 * k);
                }
            }
            let kws = (bkw & BONUS_KW).count_ones() as i32;
            for (e, k) in self.bd_holders(s, TwS::BMedico) {
                if let Some(p) = Self::pos(s, e) {
                    s.board[p].buff(3 * kws * k, 3 * kws * k);
                }
            }
            for (e, k) in self.bd_holders(s, TwS::BFrogs) {
                let Some(p) = Self::pos(s, e) else { continue };
                if s.board[p].sd[0] <= 0 {
                    continue;
                }
                s.board[p].sd[0] -= 1;
                let t = d.tier.clamp(1, 6);
                for _ in 0..k {
                    self.get_spell(s, t, |x| x.tier == t);
                }
            }
            if d.sfx == Sfx::Tw(TwS::BMalorne) {
                self.bd_gold_spent(s, 0);
            }
        } else if d.ctype == CardType::Spell && d.cost == 0 {
            for (_, k) in self.bd_holders(s, TwS::BArchive) {
                for _ in 0..k {
                    let x = self.fresh(card);
                    self.give(s, x);
                }
            }
        }
    }

    pub(crate) fn bd_sold(&mut self, s: &mut Seat, m: &Minion) {
        let db = self.db;
        let k = ck(m);
        let Sfx::Tw(t) = db.def(m.card).sfx else { return };
        match t {
            TwS::BMaxwell => (0..k).for_each(|_| self.own_buddy(s)),
            TwS::BFriend => self.buddy_discover(s),
            TwS::BSharkbait => s.hero.uses = 0,
            TwS::BTicket => {
                let pt = ((s.turn / 4) + 1).clamp(1, 4) as u8;
                for _ in 0..k {
                    self.prize_discover(s, pt);
                }
            }
            TwS::BBrokenHorn => {
                for _ in 0..k {
                    let mut c: Vec<CardId> = crate::starcraft::ZERG.iter().flatten().map(|z| db.id(z)).collect();
                    self.rng.shuffle(&mut c);
                    c.truncate(3);
                    let pick = c[crate::starcraft::morph_pick(db, &c)];
                    let mut x = self.fresh(pick);
                    x.atk = 6;
                    x.hp = 6;
                    x.max_hp = 6;
                    x.sd[3] = 1;
                    self.give(s, x);
                }
            }
            _ => {}
        }
    }

    /// A card was played (`me`: the minion, if any).
    pub(crate) fn bd_card_played(&mut self, s: &mut Seat, card: CardId, me: Option<u32>) {
        let db = self.db;
        let d = db.def(card);
        let Some(e) = me else {
            if d.ctype != CardType::Spell {
                return;
            }
            // a spell cast from the hand
            if d.id == "BG28_810" {
                for (_, k) in self.bd_holders(s, TwS::BBarovApp) {
                    s.gold = (s.gold + k).min(100);
                }
            }
            if d.spell_pool {
                for (r, k) in self.bd_holders(s, TwS::BReliquary) {
                    let Some(p) = Self::pos(s, r) else { continue };
                    if s.board[p].sd[3] == 0 {
                        s.board[p].sd[3] = 1;
                        for _ in 0..k {
                            let x = self.fresh(card);
                            self.give(s, x);
                        }
                    }
                }
                for (r, k) in self.bd_holders(s, TwS::BTychus) {
                    let Some(p) = Self::pos(s, r) else { continue };
                    s.board[p].sd[0] -= 1;
                    if s.board[p].sd[0] <= 0 {
                        s.board[p].sd[0] = 2;
                        let ids = crate::starcraft::upgrades_at(s.tier);
                        for _ in 0..k {
                            if let Some(id) = self.rng.pick(&ids).cloned() {
                                self.get_fresh(s, &id);
                            }
                        }
                    }
                }
            }
            return;
        };
        let Some(pp) = Self::pos(s, e) else { return };
        let (pa, tier) = (s.board[pp].atk, d.tier);
        for (r, k) in self.bd_holders(s, TwS::BElekk) {
            let Some(p) = Self::pos(s, r) else { continue };
            if r == e || pa >= s.board[p].atk {
                continue;
            }
            let (a, h) = (s.board[p].sd[0].max(1), s.board[p].sd[1].max(1));
            s.board[pp].buff(a * k, h * k);
            s.board[p].sd[0] = a + 1;
            s.board[p].sd[1] = h + 1;
        }
        if d.races & race::MECH != 0 {
            for (r, k) in self.bd_holders(s, TwS::BScrubber) {
                if r != e {
                    if let Some(p) = Self::pos(s, r) {
                        s.board[p].buff(3 * k, 3 * k);
                    }
                }
            }
        }
        if tier == s.tier {
            let n: i32 = self.bd_holders(s, TwS::BYShaarj).iter().filter(|x| x.0 != e).map(|x| x.1).sum();
            for m in s.board.iter_mut() {
                m.buff(n, n);
            }
        }
    }

    /// A Magnetic card went onto board minion `pos`: Probius makes a Mech Golden.
    pub(crate) fn bd_magnetized(&mut self, s: &mut Seat, pos: usize, magnet: CardId) {
        let db = self.db;
        if pos < s.board.len() && db.def(magnet).sfx == Sfx::Tw(TwS::BProbius)
            && db.def(s.board[pos].card).races & race::MECH != 0 && !s.board[pos].golden && db.def(s.board[pos].card).golden.is_some() {
            self.make_golden(s, pos);
        }
    }

    /// Gold was spent (Malorne: +1/+1 per 3 Gold this game).
    pub(crate) fn bd_gold_spent(&mut self, s: &mut Seat, _n: i32) {
        let db = self.db;
        let target = s.stats.gold_spent / 3;
        for m in s.board.iter_mut().chain(s.hand.iter_mut()) {
            if db.def(m.card).sfx == Sfx::Tw(TwS::BMalorne) && m.sd[0] < target {
                let d = (target - m.sd[0]) * ck(m);
                m.buff(d, d);
                m.sd[0] = target;
            }
        }
    }

    /// The Refresh action: Sklibb's extra higher-Tier minion.
    pub(crate) fn bd_refreshed(&mut self, s: &mut Seat) {
        let t = (s.tier + 1).min(6);
        for (_, k) in self.bd_holders(s, TwS::BSklibb) {
            for _ in 0..k {
                if let Some(c) = self.random_card(t, |d| d.tier == t) {
                    let n = crate::spells::shop_minions(self.db, s);
                    let b = self.tavern_buff(s, c);
                    s.shop.insert(n, c);
                    s.shop_buff.insert(n, b);
                    s.shop_disc.insert(n, 0);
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

fn random_pool(c: &mut Combat, side: usize, pred: impl Fn(&crate::cards::CardDef) -> bool) -> Option<CardId> {
    let db = c.db;
    let tier = c.sides[side].tier;
    let v: Vec<CardId> = db.pooled.iter().copied().filter(|&x| {
        let d = db.def(x);
        d.pool && d.ctype == CardType::Minion && d.base.is_none() && d.tier <= tier && pred(d)
    }).collect();
    c.rng.pick(&v).copied()
}

pub fn start_of_combat(c: &mut Combat, side: usize, i: usize, t: TwF) {
    let m = c.sides[side].board[i].clone();
    let k = ck(&m);
    match t {
        TwF::BGadrin => {
            if let Some(l) = i.checked_sub(1).filter(|&l| c.sides[side].board[l].alive()) {
                let a = c.sides[side].board[l].atk;
                c.sides[side].board[l].buff(0, a * k);
            }
        }
        TwF::BTaggawag => {
            let db = c.db;
            let b = &c.sides[side].board;
            let types = b.iter().filter(|x| x.alive()).fold(0u16, |r, x| r | db.def(x.card).races).count_ones();
            let alive = b.iter().filter(|x| x.alive()).count();
            if types >= 4 && alive >= 4 {
                let a = b.iter().filter(|x| x.alive()).map(|x| x.atk).max().unwrap_or(0);
                let h = b.iter().filter(|x| x.alive()).map(|x| x.hp).max().unwrap_or(0);
                c.sides[side].board[i].buff(a * k, h * k);
            }
        }
        _ => {}
    }
}

pub fn deathrattle(c: &mut Combat, side: usize, pos: usize, m: &Minion, t: TwF) -> usize {
    let k = ck(m);
    let db = c.db;
    match t {
        TwF::BSquirrel => {
            let mechs = c.sides[side].mech_dead.len() as i32;
            for _ in 0..k {
                for _ in 0..mechs {
                    let e = &c.sides[1 - side].board;
                    let alive: Vec<usize> = (0..e.len()).filter(|&j| e[j].alive()).collect();
                    let Some(&j) = c.rng.pick(&alive) else { break };
                    c.damage(1 - side, j, 4, false, false);
                }
            }
        }
        TwF::BTuskarr => tuskarr(c, side, k),
        TwF::BTombDiver => {
            for _ in 0..k {
                let b = &c.sides[side].board;
                let Some(j) = (0..b.len()).rev().find(|&j| b[j].alive() && !b[j].golden && db.def(b[j].card).golden.is_some()) else { break };
                let x = &mut c.sides[side].board[j];
                let d = db.def(x.card);
                x.atk += d.atk;
                x.buff(0, d.hp);
                x.card = db.golden_of(x.card);
                x.golden = true;
            }
        }
        TwF::BEgg => {
            let mut placed = 0;
            for _ in 0..k {
                let Some(card) = random_pool(c, side, |d| d.kw & kw::BATTLECRY != 0) else { break };
                placed += c.summon_n(side, pos + placed, card, 1);
                c.sides[side].gains.cards.push(card);
                cards_to_hand(c, side, 1);
            }
            return placed;
        }
        TwF::BSoulkeeper => {
            let mut placed = 0;
            for _ in 0..2 * k {
                let Some(card) = random_pool(c, side, |d| d.races & race::UNDEAD != 0) else { break };
                placed += c.summon_n(side, pos + placed, card, 1);
            }
            return placed;
        }
        TwF::BSpiritAir => {
            for _ in 0..k {
                let b = &c.sides[side].board;
                let alive: Vec<usize> = (0..b.len()).filter(|&j| b[j].alive() && b[j].eid != m.eid).collect();
                if let Some(&j) = c.rng.pick(&alive) {
                    c.sides[side].board[j].kw |= kw::WINDFURY | kw::DIVINE_SHIELD | kw::TAUNT;
                }
            }
        }
        _ => {}
    }
    0
}

fn tuskarr(c: &mut Combat, side: usize, k: i32) {
    for _ in 0..k {
        let id = *c.rng.pick(&crate::spells::BOUNTIES).unwrap();
        let card = c.db.id(id);
        c.sides[side].gains.cards.push(card);
    }
    cards_to_hand(c, side, k as usize);
}

/// An attacker of `s` (Rally of Tuskarr Raider).
pub fn attack(c: &mut Combat, s: usize, ai: usize) {
    let m = &c.sides[s].board[ai];
    if c.db.def(m.card).fx == Fx::Tw(TwF::BTuskarr) {
        let k = ck(m);
        tuskarr(c, s, k);
    }
}

/// A friendly minion of `ks` killed an enemy: Icesnarl.
pub fn kill(c: &mut Combat, ks: usize) {
    let db = c.db;
    let v: Vec<(u32, i32)> = c.sides[ks].board.iter().filter(|x| x.alive() && db.def(x.card).fx == Fx::Tw(TwF::BIcesnarl))
        .map(|x| (x.eid, 3 * ck(x))).collect();
    for (e, h) in v {
        perm(c, ks, e, 0, h);
    }
}

/// Friendly minions died: Monstrosity, Shadowy Construct.
pub fn deaths(c: &mut Combat, side: usize, dead: &[(usize, Minion)]) {
    let db = c.db;
    let atk: i32 = dead.iter().map(|(_, m)| m.atk.max(0)).sum();
    for x in c.sides[side].board.iter_mut().filter(|x| x.alive()) {
        match db.def(x.card).fx {
            Fx::Tw(TwF::BMonstrosity) => x.atk += atk * ck(x),
            Fx::Tw(TwF::BShadowy) if x.sd[3] == 0 => {
                if let Some((_, d)) = dead.iter().find(|(_, d)| d.eid != x.eid) {
                    x.sd[3] = 1;
                    let k = ck(x);
                    x.buff(d.atk.max(0) * k, d.max_hp.max(0) * k);
                }
            }
            _ => {}
        }
    }
}

/// A friendly Taunt minion of `side` was attacked: Wandering Treant.
pub fn taunt_attacked(c: &mut Combat, side: usize) {
    let db = c.db;
    let n: i32 = c.sides[side].board.iter().filter(|x| x.alive() && db.def(x.card).fx == Fx::Tw(TwF::BTreant)).map(ck).sum();
    if n == 0 {
        return;
    }
    let es: Vec<u32> = c.sides[side].board.iter().filter(|x| x.alive()).map(|x| x.eid).collect();
    for e in es {
        perm(c, side, e, n, n);
    }
}
