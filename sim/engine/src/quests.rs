//! Quests and Quest Rewards (Sire Denathrius: "At the start of the game, choose one of two
//! Quests"). A Quest is paired with a Reward; completing the Quest gives the Reward for the
//! rest of the game.
//!
//! Facts / measured:
//! - Each Quest's requirement is its QUEST_PROGRESS_TOTAL in the card data. In the two logged
//!   Denathrius games the total matched the card data (Dust for Prints 23 with Hidden
//!   Treasure Vault, Invite the Guests 6). Whether other Rewards change it is unknown.
//!
//! Assumptions (my judgement):
//! - The 18 Quests below are offered (Find the Murder Weapon and Close the Case are left
//!   out: stat-increase events aren't tracked, and "win the game" never pays out here).
//! - Only the 37 modelled Rewards are offered; pairs are random. Quaint Boutique and Jumbo
//!   Warehouse open a Trinket shop next turn (`trinkets`).
//! - "Summon" counts minions played plus minions summoned in combat. "Add cards to your
//!   hand" counts every card added. Sort It All Out checks the board after the combat.
//! - Stolen Gold acts as the warband goes into combat (before other Start of Combat effects).
//! - Cooked Book improves by +1/+1. Smelting Chamber improves only after it made a minion
//!   Golden. Mirror Shield's Divine Shield is applied when the buffed card is bought.
//! - Victim's Specter copies the last friendly minion that died (base card).
//! - Perpetual Incantation gives +2/+1 and is earned again (the Quest restarts), like
//!   Another Hidden Body.

use crate::cards::{kw, race, CardDb, CardId, CardType};
use crate::combat::Combat;
use crate::minion::Minion;
use crate::shop::{Seat, ShopCtx, HAND_MAX, LOBBY_TRIBES};

/// Discover mode: a Quest + Reward pair.
pub const DISC_QUEST: u8 = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Qu {
    Refresh, Summon, LoseTie, Deaths, Sort, SpendGold, Duo, Battlecries, BuyMinions, AddCards,
    TauntHit, Deathrattles, Unspent, Attacks, Sell, Attack, Kills, Spells,
}

/// (card id, quest, QUEST_PROGRESS_TOTAL from the card data)
pub const QUESTS: [(&str, Qu, i32); 18] = [
    ("BG24_Quest_112", Qu::Refresh, 8), ("BG24_Quest_114", Qu::Summon, 16),
    ("BG24_Quest_120", Qu::LoseTie, 3), ("BG24_Quest_124", Qu::Deaths, 17),
    ("BG24_Quest_125", Qu::Sort, 4), ("BG24_Quest_126", Qu::SpendGold, 27),
    ("BG24_Quest_151", Qu::Duo, 4), ("BG24_Quest_311", Qu::Battlecries, 4),
    ("BG24_Quest_313", Qu::BuyMinions, 6), ("BG24_Quest_314", Qu::AddCards, 23),
    ("BG24_Quest_318", Qu::TauntHit, 7), ("BG24_Quest_320", Qu::Deathrattles, 6),
    ("BG24_Quest_351", Qu::Unspent, 3), ("BG24_Quest_352", Qu::Attacks, 9),
    ("BG27_Quest_800", Qu::Sell, 6), ("BG27_Quest_801", Qu::Attack, 28),
    ("BG27_Quest_802", Qu::Kills, 17), ("BG28_Quest_500", Qu::Spells, 11),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rw {
    Snacks, StolenGold, EvilTwin, RitualDagger, Parasol, SmokingGun, MirrorShield, RedHand,
    Friends, Henchmen, Specter, AnimaBribe, CookedBook, TealTiger, Devils, HiddenBody, Staff,
    AlterEgo, Menagerie, Vault, Venom, Sinfall,
    BoomSquad, InvConch, SturdyShard, MapUnknown, Tome, BloodMoon,
    Mirage, CycleEnergy, DoubleHeaded, Smelting, Stash, UntoldRiches, Incantation,
    Boutique, Warehouse,
}

pub const REWARDS: [(&str, Rw); 37] = [
    ("BG24_Reward_107", Rw::Snacks), ("BG24_Reward_109", Rw::StolenGold), ("BG24_Reward_111", Rw::EvilTwin),
    ("BG24_Reward_113", Rw::RitualDagger), ("BG24_Reward_115", Rw::Parasol), ("BG24_Reward_125", Rw::SmokingGun),
    ("BG24_Reward_128", Rw::MirrorShield), ("BG24_Reward_131", Rw::RedHand), ("BG24_Reward_134", Rw::Friends),
    ("BG24_Reward_136", Rw::Henchmen), ("BG24_Reward_138", Rw::Specter), ("BG24_Reward_305", Rw::AnimaBribe),
    ("BG24_Reward_306", Rw::CookedBook), ("BG24_Reward_308", Rw::TealTiger), ("BG24_Reward_309", Rw::Devils),
    ("BG24_Reward_311", Rw::HiddenBody), ("BG24_Reward_312", Rw::Staff), ("BG24_Reward_321", Rw::AlterEgo),
    ("BG24_Reward_331", Rw::Menagerie), ("BG24_Reward_361", Rw::Vault), ("BG24_Reward_364", Rw::Venom),
    ("BG24_Reward_712", Rw::Sinfall),
    ("BG27_Reward_502", Rw::BoomSquad), ("BG27_Reward_503", Rw::InvConch), ("BG27_Reward_804", Rw::SturdyShard),
    ("BG27_Reward_810", Rw::MapUnknown), ("BG27_Reward_811", Rw::Tome), ("BG27_Reward_815", Rw::BloodMoon),
    ("BG28_Reward_500", Rw::Mirage), ("BG28_Reward_504", Rw::CycleEnergy), ("BG28_Reward_506", Rw::DoubleHeaded),
    ("BG28_Reward_509", Rw::Smelting), ("BG28_Reward_515", Rw::Stash), ("BG33_Reward_012", Rw::UntoldRiches),
    ("BG33_Reward_020", Rw::Incantation), ("BG33_Reward_014", Rw::Boutique), ("BG33_Reward_015", Rw::Warehouse),
];

pub fn quest_of(id: &str) -> Option<(Qu, i32)> {
    QUESTS.iter().find(|q| q.0 == id).map(|q| (q.1, q.2))
}

pub fn reward_of(id: &str) -> Option<Rw> {
    REWARDS.iter().find(|r| r.0 == id).map(|r| r.1)
}

/// Rule-bot value of a Reward (stat points over the rest of a game; my judgement).
pub fn reward_value(r: Rw) -> f32 {
    use Rw::*;
    match r {
        Staff | Venom | Vault | Stash | Menagerie | AlterEgo => 60.0,
        SmokingGun | StolenGold | EvilTwin | Henchmen | CookedBook | Smelting | DoubleHeaded | Tome => 45.0,
        Friends | RedHand | Devils | Sinfall | TealTiger | Incantation | UntoldRiches | HiddenBody => 35.0,
        _ => 25.0,
    }
}

/// Rough turns a Quest takes (my judgement), to weigh the Rewards.
fn quest_turns(q: Qu, total: i32) -> f32 {
    let per_turn = match q {
        Qu::Refresh => 1.5, Qu::Summon => 2.5, Qu::LoseTie => 0.45, Qu::Deaths => 3.5, Qu::Sort => 0.7,
        Qu::SpendGold => 7.0, Qu::Duo => 0.6, Qu::Battlecries => 0.8, Qu::BuyMinions => 1.8,
        Qu::AddCards => 2.5, Qu::TauntHit => 1.5, Qu::Deathrattles => 1.2, Qu::Unspent => 0.4,
        Qu::Attacks => 3.0, Qu::Sell => 1.0, Qu::Attack => 6.0, Qu::Kills => 3.0, Qu::Spells => 1.0,
    };
    total as f32 / per_turn
}

/// Quest state of a seat.
#[derive(Clone, Debug, Default)]
pub struct QState {
    /// The active Quest (0: none), its progress and requirement, and its Reward.
    pub quest: CardId,
    pub progress: i32,
    pub total: i32,
    pub reward: CardId,
    /// Rewards earned, with a counter each (Vault Gold, Cooked Book, Smelting tier, ...).
    pub rewards: Vec<(Rw, i32)>,
    /// The Discover's Reward for each offered Quest.
    pub offer: Vec<CardId>,
    /// Unlikely Duo's two types.
    pub duo: u16,
    /// Refreshes this turn (Teal Tiger Sapphire); first buy done (Double-Headed Reward).
    pub refreshes: i32,
    pub bought: bool,
    /// Alter Ego: the parity buffed this turn (0 even, 1 odd).
    pub parity: u8,
    /// Mirror Shield: Tavern cards that give Divine Shield when bought.
    pub shields: Vec<CardId>,
}

impl QState {
    pub fn has(&self, r: Rw) -> bool {
        self.rewards.iter().any(|x| x.0 == r)
    }
    fn count(&self, r: Rw) -> i32 {
        self.rewards.iter().filter(|x| x.0 == r).count() as i32
    }
    fn quest(&self, db: &CardDb) -> Option<Qu> {
        if self.quest == 0 { None } else { quest_of(&db.def(self.quest).id).map(|q| q.0) }
    }
}

/// Rule-bot pick of a Quest + Reward pair: the best Reward per turn of work.
pub fn pick(db: &CardDb, s: &Seat) -> usize {
    let v = |k: usize| {
        let (q, t) = quest_of(&db.def(s.discover[k]).id).unwrap_or((Qu::Refresh, 99));
        let r = s.qs.offer.get(k).and_then(|&r| reward_of(&db.def(r).id)).map(reward_value).unwrap_or(0.0);
        r / (2.0 + quest_turns(q, t))
    };
    (0..s.discover.len()).max_by(|&a, &b| v(a).total_cmp(&v(b))).unwrap_or(0)
}

impl ShopCtx<'_> {
    /// Denathrius: Discover one of two Quest + Reward pairs.
    pub(crate) fn quest_discover(&mut self, s: &mut Seat) {
        let db = self.db;
        let mut q: Vec<CardId> = QUESTS.iter().filter_map(|q| db.try_id(q.0)).collect();
        let mut r: Vec<CardId> = REWARDS.iter().filter_map(|r| db.try_id(r.0)).collect();
        self.rng.shuffle(&mut q);
        self.rng.shuffle(&mut r);
        q.truncate(2);
        r.truncate(q.len());
        if s.qs.duo == 0 {
            let t: Vec<u16> = LOBBY_TRIBES.iter().copied().filter(|&x| self.pool.tribes & x != 0).collect();
            let a = self.rng.pick(&t).copied().unwrap_or(race::BEAST);
            let rest: Vec<u16> = t.into_iter().filter(|&x| x != a).collect();
            s.qs.duo = a | self.rng.pick(&rest).copied().unwrap_or(race::MURLOC);
        }
        if s.discover.is_empty() {
            s.discover = q;
            s.qs.offer = r;
            s.fx.disc_mode = DISC_QUEST;
        } else if let (Some(&qq), Some(&rr)) = (q.first(), r.first()) {
            self.quest_taken(s, qq, rr);
        }
    }

    pub(crate) fn quest_picked(&mut self, s: &mut Seat, opts: &[CardId], i: usize) {
        let offer = std::mem::take(&mut s.qs.offer);
        if let (Some(&q), Some(&r)) = (opts.get(i), offer.get(i)) {
            self.quest_taken(s, q, r);
        }
    }

    fn quest_taken(&mut self, s: &mut Seat, q: CardId, r: CardId) {
        let total = quest_of(&self.db.def(q).id).map(|x| x.1).unwrap_or(10);
        s.qs.quest = q;
        s.qs.reward = r;
        s.qs.progress = 0;
        s.qs.total = total;
        self.quest_check(s);
    }

    /// Progress `n` on Quest kind `q` (if it is the active one).
    pub(crate) fn quest_step(&mut self, s: &mut Seat, q: Qu, n: i32) {
        if n <= 0 || s.qs.quest(self.db) != Some(q) {
            return;
        }
        s.qs.progress += n;
        self.quest_check(s);
    }

    fn quest_check(&mut self, s: &mut Seat) {
        if s.qs.quest == 0 {
            return;
        }
        if s.qs.quest(self.db) == Some(Qu::Attack) {
            s.qs.progress = s.board.iter().map(|m| m.atk).sum();
        }
        if s.qs.progress < s.qs.total {
            return;
        }
        let Some(r) = reward_of(&self.db.def(s.qs.reward).id) else { s.qs.quest = 0; return };
        // endless Rewards: the Quest restarts
        if matches!(r, Rw::HiddenBody | Rw::Incantation) {
            s.qs.progress = 0;
        } else {
            s.qs.quest = 0;
        }
        self.reward_gained(s, r);
    }

    fn reward_gained(&mut self, s: &mut Seat, r: Rw) {
        let start = match r { Rw::Vault => 1, Rw::CookedBook => 2, Rw::Smelting => 1, _ => 0 };
        if !matches!(r, Rw::HiddenBody | Rw::Incantation | Rw::UntoldRiches | Rw::Boutique | Rw::Warehouse) {
            s.qs.rewards.push((r, start));
        }
        match r {
            Rw::HiddenBody => {
                let t = s.tier;
                self.discover_where(s, t, |x| x.tier == t);
            }
            Rw::Incantation => {
                s.fx.spell_atk += 2;
                s.fx.spell_hp += 1;
            }
            Rw::UntoldRiches => {
                s.gold = (s.gold + 5).min(100);
                s.fx.extra_gold += 5;
                s.max_gold += 5;
            }
            // Trinket shops at the start of the next turn (see `trinkets`)
            Rw::Boutique | Rw::Warehouse => s.tk.delayed.push((1, r == Rw::Warehouse, 4)),
            Rw::BloodMoon => {
                s.fx.gem_atk += 1;
                s.fx.gem_hp += 1;
            }
            Rw::Friends => {
                let t = crate::shopfx::most_common_tribe(self.db, s);
                if let Some(x) = s.qs.rewards.last_mut() {
                    x.1 = if t == 0 { race::BEAST as i32 } else { t as i32 };
                }
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------ shop hooks

    pub(crate) fn qs_start_turn(&mut self, s: &mut Seat) {
        if s.qs.rewards.is_empty() {
            return;
        }
        let db = self.db;
        s.qs.refreshes = 0;
        s.qs.bought = false;
        s.qs.parity ^= 1;
        let tier = s.tier;
        let rewards = s.qs.rewards.clone();
        for (k, (r, n)) in rewards.into_iter().enumerate() {
            match r {
                Rw::Vault => {
                    s.gold = (s.gold + n).min(100);
                    s.qs.rewards[k].1 += 1;
                }
                Rw::RedHand => {
                    let ms: Vec<usize> = (0..s.hand.len()).filter(|&i| db.def(s.hand[i].card).ctype == CardType::Minion).collect();
                    if let Some(&i) = self.rng.pick(&ms) {
                        s.hand[i].buff(12, 12);
                    }
                }
                Rw::Friends => {
                    let t = n as u16;
                    for _ in 0..2 {
                        if let Some(c) = self.random_card(tier, |d| d.races & t != 0) {
                            let x = self.bought(s, c);
                            self.give(s, x);
                        }
                    }
                }
                Rw::Smelting => {
                    let t = n.clamp(1, 6) as u8;
                    let cands: Vec<usize> = (0..s.board.len()).filter(|&i| !s.board[i].golden && db.def(s.board[i].card).tier == t && db.def(s.board[i].card).golden.is_some()).collect();
                    if let Some(&i) = self.rng.pick(&cands) {
                        self.make_golden(s, i);
                        s.qs.rewards[k].1 += 1;
                    }
                }
                Rw::Stash => {
                    for _ in 0..3 {
                        if let Some(c) = self.pool.random_spell(db, self.rng, tier, |_| true) {
                            let x = self.fresh(c);
                            self.give(s, x);
                        }
                    }
                }
                Rw::BloodMoon => {
                    for _ in 0..2 {
                        self.get_fresh(s, "BG20_GEM");
                    }
                }
                _ => {}
            }
        }
    }

    pub(crate) fn qs_end_turn(&mut self, s: &mut Seat) {
        if s.gold > 0 {
            self.quest_step(s, Qu::Unspent, 1);
        }
        self.quest_check(s);
        if s.qs.rewards.is_empty() {
            return;
        }
        let db = self.db;
        let rewards = s.qs.rewards.clone();
        for (r, _) in rewards {
            let n = s.board.len();
            match r {
                Rw::Snacks => {
                    let bc: Vec<u32> = s.board.iter().filter(|m| db.def(m.card).kw & kw::BATTLECRY != 0).map(|m| m.eid).collect();
                    let mut bc = bc;
                    self.rng.shuffle(&mut bc);
                    for e in bc.into_iter().take(2) {
                        if let Some(p) = s.board.iter().position(|m| m.eid == e) {
                            self.battlecry(s, p);
                        }
                    }
                }
                Rw::Parasol if n > 0 => {
                    let m = &mut s.board[n - 1];
                    m.buff(0, 8);
                    if !m.has(kw::STEALTH) {
                        m.kw |= kw::STEALTH;
                        m.temp |= kw::STEALTH;
                    }
                }
                Rw::Henchmen => {
                    let mut c: Vec<usize> = (0..n).filter(|&i| db.def(s.board[i].card).tier <= 3).collect();
                    self.rng.shuffle(&mut c);
                    for i in c.into_iter().take(3) {
                        s.board[i].buff(3, 3);
                    }
                }
                Rw::Menagerie => {
                    let types = s.board.iter().fold(0u16, |m, x| m | db.def(x.card).races).count_ones().min(11) as i32;
                    for m in s.board.iter_mut() {
                        m.buff(types, types);
                    }
                }
                Rw::SturdyShard => {
                    let t = s.board.iter().filter(|m| m.has(kw::TAUNT)).count() as i32;
                    for m in s.board.iter_mut().filter(|m| !m.has(kw::TAUNT)) {
                        m.buff(t, 2 * t);
                    }
                }
                Rw::Devils if n > 0 => {
                    let mut ends = vec![0];
                    if n > 1 {
                        ends.push(n - 1);
                    }
                    for i in ends {
                        let k = crate::spells::shop_minions(db, s);
                        if k == 0 {
                            break;
                        }
                        let j = self.rng.below(k);
                        let c = s.shop.remove(j);
                        let b = if j < s.shop_buff.len() { s.shop_buff.remove(j) } else { (0, 0) };
                        if j < s.shop_disc.len() {
                            s.shop_disc.remove(j);
                        }
                        s.board[i].buff(db.def(c).atk + b.0, db.def(c).hp + b.1);
                        self.pool.put_back(db, c);
                    }
                }
                _ => {}
            }
        }
    }

    /// The Refresh action.
    pub(crate) fn qs_refreshed(&mut self, s: &mut Seat) {
        self.quest_step(s, Qu::Refresh, 1);
        if s.qs.rewards.is_empty() {
            return;
        }
        let db = self.db;
        s.qs.refreshes += 1;
        let n = crate::spells::shop_minions(db, s);
        let tiger = s.qs.count(Rw::TealTiger) * s.qs.refreshes;
        if tiger > 0 {
            for i in 0..n {
                s.shop_buff[i].0 += tiger;
                s.shop_buff[i].1 += tiger;
            }
        }
        if s.qs.has(Rw::MirrorShield) && n > 0 {
            let i = self.rng.below(n);
            s.shop_buff[i].0 += 6;
            s.shop_buff[i].1 += 6;
            s.qs.shields.push(s.shop[i]);
        }
    }

    /// After every new Tavern (start of turn and Refresh): Alter Ego.
    pub(crate) fn qs_refill(&mut self, s: &mut Seat) {
        if !s.qs.has(Rw::AlterEgo) {
            return;
        }
        let db = self.db;
        let par = s.qs.parity;
        for i in 0..crate::spells::shop_minions(db, s) {
            if (db.def(s.shop[i]).tier % 2) == par {
                s.shop_buff[i].0 += 7;
                s.shop_buff[i].1 += 7;
            }
        }
    }

    pub(crate) fn qs_bought(&mut self, s: &mut Seat, card: CardId) {
        let db = self.db;
        let d = db.def(card);
        let minion = d.ctype == CardType::Minion;
        if minion {
            self.quest_step(s, Qu::BuyMinions, 1);
            if d.races & s.qs.duo != 0 {
                self.quest_step(s, Qu::Duo, 1);
            }
        }
        if s.qs.rewards.is_empty() {
            return;
        }
        let first = !s.qs.bought;
        s.qs.bought = true;
        let last = s.hand.len().checked_sub(1).filter(|&h| s.hand[h].card == card);
        if let Some(h) = last {
            if minion {
                if let Some(k) = s.qs.shields.iter().position(|&c| c == card) {
                    s.qs.shields.remove(k);
                    s.hand[h].kw |= kw::DIVINE_SHIELD;
                }
                for k in 0..s.qs.rewards.len() {
                    if s.qs.rewards[k].0 == Rw::CookedBook {
                        let n = s.qs.rewards[k].1;
                        s.hand[h].buff(n, n);
                        s.qs.rewards[k].1 += 1;
                    }
                }
                if s.qs.has(Rw::InvConch) && !s.board.is_empty() {
                    let (a, hp) = (s.hand[h].atk, s.hand[h].hp);
                    let j = self.rng.below(s.board.len());
                    s.board[j].buff(a, hp);
                }
            }
            if first && s.qs.has(Rw::DoubleHeaded) && s.hand.len() < HAND_MAX {
                let x = self.fresh(card);
                self.give(s, x);
            }
        }
    }

    pub(crate) fn qs_sold(&mut self, s: &mut Seat, m: &Minion) {
        self.quest_step(s, Qu::Sell, 1);
        if s.qs.has(Rw::AnimaBribe) {
            let n = crate::spells::shop_minions(self.db, s);
            if n > 0 {
                let i = self.rng.below(n);
                s.shop_buff[i].0 += m.atk;
                s.shop_buff[i].1 += m.hp;
            }
        }
    }

    /// A card was played (`me`: the minion, if any).
    pub(crate) fn qs_card_played(&mut self, s: &mut Seat, card: CardId, me: Option<u32>) {
        let db = self.db;
        let d = db.def(card);
        if d.ctype == CardType::Spell {
            self.quest_step(s, Qu::Spells, 1);
        }
        let Some(e) = me else { return };
        self.quest_step(s, Qu::Summon, 1);
        if d.kw & kw::BATTLECRY != 0 {
            self.quest_step(s, Qu::Battlecries, 1);
        }
        self.quest_check(s);
        if s.qs.rewards.is_empty() {
            return;
        }
        let tier = d.tier;
        for _ in 0..s.qs.count(Rw::Sinfall) {
            let mut c: Vec<usize> = (0..s.board.len()).filter(|&i| s.board[i].eid != e && db.def(s.board[i].card).tier == tier).collect();
            self.rng.shuffle(&mut c);
            for i in c.into_iter().take(2) {
                s.board[i].buff(4, 4);
            }
        }
        if s.qs.has(Rw::MapUnknown) && d.races != 0 {
            let others = s.board.iter().filter(|m| m.eid != e).fold(0u16, |r, m| r | db.def(m.card).races);
            if d.races & !others != 0 {
                for r in LOBBY_TRIBES.iter().copied().chain([race::ABERRATION]) {
                    let c: Vec<usize> = (0..s.board.len()).filter(|&i| db.def(s.board[i].card).races & r != 0).collect();
                    if let Some(&i) = self.rng.pick(&c) {
                        s.board[i].buff(2, 2);
                    }
                }
            }
        }
    }

    pub(crate) fn qs_card_added(&mut self, s: &mut Seat) {
        self.quest_step(s, Qu::AddCards, 1);
    }

    pub(crate) fn qs_gold_spent(&mut self, s: &mut Seat, n: i32) {
        self.quest_step(s, Qu::SpendGold, n);
    }

    /// After a combat (`s.fx.last_result` is set).
    pub(crate) fn qs_after_combat(&mut self, s: &mut Seat, g: &crate::combat::Gains) {
        let db = self.db;
        if s.fx.last_result <= 0 {
            self.quest_step(s, Qu::LoseTie, 1);
        }
        self.quest_step(s, Qu::Deaths, g.deaths);
        self.quest_step(s, Qu::Summon, g.summons);
        self.quest_step(s, Qu::TauntHit, g.taunt_hit);
        self.quest_step(s, Qu::Deathrattles, g.drs);
        self.quest_step(s, Qu::Attacks, g.attacks);
        self.quest_step(s, Qu::Kills, g.kills);
        if !s.board.is_empty() && s.board.windows(2).all(|w| w[0].atk <= w[1].atk) {
            self.quest_step(s, Qu::Sort, 1);
        }
        if s.qs.has(Rw::Specter) {
            if let Some(&c) = g.died.last() {
                if s.hand.len() < HAND_MAX {
                    let base = db.def(c).base.unwrap_or(c);
                    let x = self.fresh(base);
                    self.give(s, x);
                }
            }
        }
    }

    /// Tavern price changes (Bloodsoaked Tome, Beyond the Mirage). `p`: the price so far.
    pub(crate) fn qs_price(&self, s: &Seat, c: CardId, p: i32) -> i32 {
        if s.qs.rewards.is_empty() {
            return p;
        }
        let d = self.db.def(c);
        if d.ctype == CardType::Minion && s.qs.has(Rw::Tome) {
            p.min(2)
        } else if d.ctype == CardType::Spell && s.qs.has(Rw::Mirage) {
            (p - 1).max(0)
        } else {
            p
        }
    }
}

// ---------------------------------------------------------------- combat

/// Going into combat: "your minions have" Rewards and Stolen Gold.
pub fn warband(db: &CardDb, s: &Seat, board: &mut [Minion]) {
    if s.qs.rewards.is_empty() {
        return;
    }
    let (mut a, mut h) = (0, 0);
    if s.qs.has(Rw::SmokingGun) {
        a += 4;
    }
    if s.qs.has(Rw::Venom) {
        a += 7;
        h += 7;
    }
    for m in board.iter_mut() {
        m.buff(a, h);
    }
    if s.qs.has(Rw::StolenGold) && !board.is_empty() {
        let n = board.len();
        for i in if n > 1 { vec![0, n - 1] } else { vec![0] } {
            let m = &mut board[i];
            let d = db.def(m.card);
            if m.golden || d.golden.is_none() {
                continue;
            }
            let g = db.golden_of(m.card);
            m.atk += d.atk;
            m.buff(0, d.hp);
            m.card = g;
            m.golden = true;
        }
    }
}

/// Start of Combat Rewards.
pub fn soc(c: &mut Combat, side: usize) {
    let rewards = c.sides[side].rewards.clone();
    for r in rewards {
        match r {
            Rw::Staff => {
                for m in c.sides[side].board.iter_mut().filter(|m| m.alive()) {
                    m.buff(12, 12);
                }
            }
            Rw::EvilTwin => {
                let b = &c.sides[side].board;
                let Some(i) = (0..b.len()).filter(|&i| b[i].alive()).max_by_key(|&i| (b[i].hp, std::cmp::Reverse(i))) else { continue };
                let mut x = b[i].clone();
                x.eid = c.new_eid();
                c.summon(side, i + 1, x);
            }
            _ => {}
        }
    }
}

/// After a friendly attack: Volatile Venom destroys the attacker.
pub fn after_attack(c: &mut Combat, side: usize, eid: u32) {
    if c.sides[side].rewards.contains(&Rw::Venom) {
        if let Some(m) = c.sides[side].board.iter_mut().find(|m| m.eid == eid && m.alive()) {
            m.doomed = true;
        }
    }
}

/// Friendly minions died: Ritual Dagger, Boom Squad, Cycle of Energy.
pub fn deaths(c: &mut Combat, side: usize, dead: &[(usize, Minion)]) {
    if c.sides[side].rewards.is_empty() {
        return;
    }
    let rewards = c.sides[side].rewards.clone();
    for r in rewards {
        match r {
            Rw::RitualDagger => {
                for (_, m) in dead.iter().filter(|(_, m)| m.has_deathrattle()) {
                    c.sides[side].gains.perm.push((m.eid, 5, 5));
                }
            }
            Rw::BoomSquad | Rw::CycleEnergy => {
                let k = if r == Rw::BoomSquad { 0 } else { 1 };
                c.sides[side].qavenge[k] += dead.len() as i32;
                while c.sides[side].qavenge[k] >= 3 {
                    c.sides[side].qavenge[k] -= 3;
                    if r == Rw::BoomSquad {
                        let e = &c.sides[1 - side].board;
                        if let Some(j) = (0..e.len()).filter(|&j| e[j].alive()).max_by_key(|&j| (e[j].hp, std::cmp::Reverse(j))) {
                            c.damage(1 - side, j, 10, false, false);
                        }
                    } else {
                        c.sides[side].gains.randoms.push(crate::combat::Rand::Spell);
                        crate::effects::cards_to_hand(c, side, 1);
                    }
                }
            }
            _ => {}
        }
    }
}

/// The Rewards a warband takes into combat.
pub fn combat_rewards(s: &Seat) -> Vec<Rw> {
    s.qs.rewards.iter().map(|r| r.0).filter(|r| matches!(r,
        Rw::Staff | Rw::EvilTwin | Rw::Venom | Rw::RitualDagger | Rw::BoomSquad | Rw::CycleEnergy)).collect()
}
