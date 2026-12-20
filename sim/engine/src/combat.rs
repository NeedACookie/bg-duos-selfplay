//! Combat resolution.
//!
//! Rules (wiki + replay tests): the side with more minions attacks first (tie: random);
//! sides alternate; each side's attack pointer walks left→right and wraps; minions with
//! 0 Attack are skipped; targets are random among enemies, Taunts first, Stealth not
//! targetable. Damage is simultaneous. Divine Shield absorbs one damage instance.
//! Poisonous/Venomous destroy on unblocked damage. Deaths are processed after each attack:
//! Deathrattles (×Titus), then Reborn. Damage to the loser = winner tier + Σ tiers of
//! surviving winner minions.

use crate::cards::{kw, race, CardDb, CardId};
use crate::effects::{avenge_threshold, cards_to_hand, hero_power_soc, minion_soc, on_attacked, on_avenge, on_excess, on_friendly_death, on_summon, run_deathrattle, Dr, Fx, Secret};
use crate::minion::Minion;
use crate::rng::Rng;

pub const BOARD_MAX: usize = 7;

/// A hero power that acts in combat.
#[derive(Clone, Debug)]
pub struct HeroPower {
    pub card: CardId,
    /// Card counters ({0}/{1}).
    pub sd: [i32; 2],
    /// Avenge progress and threshold (threshold 0 = no Avenge).
    pub avenge: i32,
    pub avenge_max: i32,
}

/// "This game" tribe bonuses of a player: applied to minions summoned in combat.
#[derive(Clone, Copy, Debug, Default)]
pub struct TribeBonus {
    pub undead_atk: i32,
    pub beast_atk: i32,
    pub beast_hp: i32,
    /// "For the rest of this combat, your minions have +N Attack" (Humming Bird).
    pub all_atk: i32,
    /// Ancestral Automatons summoned this game.
    pub automatons: i32,
    /// Tavern spells give an extra +A/+H this game (for spells cast in combat).
    pub spell_atk: i32,
    pub spell_hp: i32,
    /// Blood Gems give an extra +A/+H this game (base 1/1).
    pub gem_atk: i32,
    pub gem_hp: i32,
}

/// Deity (player spell `BG_OldGod`): after `left` more friendly Aberrations die this
/// combat (Deities excepted), awaken `god` with `atk`/`hp` in the slot of the last one.
/// C'Thun then splits its stats among the other friendly minions; N'Zoth's Deathrattle
/// puts it back to sleep; Y'Shaarj's Deathrattle resummons fallen Aberrations.
#[derive(Clone, Copy, Debug)]
pub struct Deity {
    pub god: CardId,
    pub left: i32,
    pub atk: i32,
    pub hp: i32,
    /// The god is on the board (or gone for good): no counting until it sleeps again.
    pub awake: bool,
}

/// What a combat did to the rest of the game for one warband ("this game" bonuses,
/// cards for the hand); `Game` applies it to the seat after the combat.
#[derive(Clone, Debug, Default)]
pub struct Gains {
    pub undead_atk: i32,
    pub beast_atk: i32,
    pub beast_hp: i32,
    /// Friendly minions that died (Crypt Crawler's mission).
    pub deaths: i32,
    /// San'layn Scribes that died (team-wide count).
    pub scribes: i32,
    /// Cards for the hand (Wintergrasp Ghoul: Tomb Turning).
    pub cards: Vec<CardId>,
    /// Random cards drawn from the pool afterwards (for the hand or the teammate).
    pub randoms: Vec<Rand>,
    /// Permanent stat changes of seat minions, by entity id (Catacomb Crasher, Thundering
    /// Abomination "permanently").
    pub perm: Vec<(u32, i32, i32)>,
    /// Counters that persist after the combat, by entity id (missions, Leviathan); the last
    /// entry per minion wins.
    pub sd: Vec<(u32, [i32; 4])>,
    /// Ribbiting Magician: Tavern spells give an extra +A/+H this game.
    pub spell_buff: (i32, i32),
    /// Free Refreshes for you and for the teammate (Feisty Freshwater).
    pub free_refreshes: i32,
    pub partner_refreshes: i32,
    /// "After the Tavern is Refreshed this game, give a random minion in it +A/+H"
    /// (Waveling).
    pub refresh_buffs: Vec<(i32, i32)>,
    /// Fodders added to the next Refreshes (index 0 = the next one; Trapped Clapper).
    pub fodder: [u8; 4],
    /// Bonus Keywords seat minions keep permanently, by entity id (Tarecgosa).
    pub kws: Vec<(u32, u32)>,
    /// Lockboxes: get one, or open the one you have N turns sooner (Locked-up Mutineer).
    pub lockbox: Vec<i32>,
    /// The team's Tavern upgrades cost this much less (Wheeled Crewmate).
    pub tier_disc: i32,
    /// Blood Gems give an extra +A/+H this game (Prickly Piper, Sanguine Champion/Refiner).
    pub gem: (i32, i32),
    /// Cards for the teammate's hand (Generous Geomancer).
    pub partner_cards: Vec<CardId>,
    /// The Deity's stats gained (yours and the teammate's: C'Thrax Wrecker).
    pub deity: (i32, i32),
    pub partner_deity: (i32, i32),
    /// Friendly attacks made (Aranna, Loh).
    pub attacks: i32,
    /// Timewarped minions: Gold next turn (Busker), maximum Gold (Recycler), random
    /// Timewarped cards (set, cost: Traveler), Winners that survived, Boars that died.
    pub gold_next: i32,
    pub max_gold: i32,
    pub tw_cards: Vec<(u8, i32)>,
    pub survivors: Vec<u32>,
    pub boars: i32,
    /// Hand cards to discard from the right (Timewarped Replicator), copies of the last
    /// Tavern spell cast (Timewarped Riplash).
    pub discard_right: i32,
    pub last_spell: i32,
    /// Minions in the Tavern +A/+H this game (Champion of Sargeras).
    pub tavern: (i32, i32),
    /// Damage friendly attacks dealt (Jaraxxus), friendly minions that died (base cards:
    /// Sylvanas), Secrets that triggered (Akazamzarak's are used up).
    pub dealt: i32,
    pub died: Vec<CardId>,
    pub secrets_used: Vec<Secret>,
    /// Quest progress: friendly summons, Taunt minions attacked, Deathrattles triggered,
    /// enemy minions killed.
    pub summons: i32,
    pub taunt_hit: i32,
    pub drs: i32,
    pub kills: i32,
}

/// A random card a combat effect gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rand {
    /// A minion of these tribes, your tier or lower (Deathly Striker, Headhunter Gryphon).
    Race(u16),
    /// A minion of exactly this tier (Loti: Tier 7).
    Tier(u8),
    /// For the teammate: a minion of their most common type (Grave Narrator).
    PartnerCommon,
    /// For the teammate: a Deathrattle minion (Shifty Snake).
    PartnerDeathrattle,
    /// A Magnetic Mech (Scrap Scraper, Bot Launcher).
    Magnetic,
    /// A random Tavern spell, your tier or lower (Nonchalant Napper).
    Spell,
    /// A random Golden minion of these tribes, your tier or lower (Imp-erial).
    Golden(u16),
}

#[derive(Clone, Debug)]
pub struct Side {
    pub board: Vec<Minion>,
    pub tier: u8,
    /// Index of the minion that attacks next.
    pub next: usize,
    /// Excess summons this combat (for Catacomb Crasher style effects later).
    pub excess: u32,
    pub bonus: TribeBonus,
    pub hero_power: Option<HeroPower>,
    /// Second hero power ("Power of …").
    pub hero_power2: Option<HeroPower>,
    /// Exact copies waiting for a free slot (Teron's Rapid Reanimation): (minion, slot,
    /// entity id of the minion it copies). When that minion dies, the slot moves past
    /// what its death summons there (log: Deathrattle tokens and its Reborn copy come
    /// first, then the copy).
    pub waiting: Vec<(Minion, usize, u32)>,
    pub deity: Option<Deity>,
    /// Akazamzarak Secrets still in play (each triggers once).
    pub secrets: Vec<Secret>,
    /// The first Aberrations (not Deities) that died this combat, for Y'Shaarj.
    pub aber_dead: Vec<Minion>,
    /// The first Mechs that died this combat, for Kangor's Apprentice.
    pub mech_dead: Vec<CardId>,
    /// Start of Combat Tavern spells cast this turn (Brood of Nozdormu, Upper Hand).
    pub soc_spells: Vec<CardId>,
    pub gains: Gains,
    /// Minions that keep the stats and Bonus Keywords they gain in this combat
    /// (Tarecgosa, Persistent Poet): (eid, Attack, max Health, keywords at the start, factor).
    pub keep: Vec<(u32, i32, i32, u32, i32)>,
    /// The seat's hand minions (combat copies; buffs to them also go to `gains.perm`).
    pub hand: Vec<Minion>,
    /// Enemy minions killed by this side's attacks (Timewarped Henchman).
    pub kills: i32,
    /// Minions that come back with full Health and enchantments (Timewarped Hag).
    pub full_reborn: Vec<u32>,
    /// Quest Rewards in combat and their Avenge counters (Boom Squad, Cycle of Energy).
    pub rewards: Vec<crate::quests::Rw>,
    pub qavenge: [i32; 2],
    /// Trinkets in combat and their per-combat counters (`trinkets`).
    pub tk: Vec<(crate::trinkets::Tk, i32, i32)>,
    pub tkc: [i32; 4],
    /// Golden Persistent Poet: stats last seen per minion (eid, Attack, max Health); gains
    /// of adjacent Dragons since then are doubled at the next check (`poet_sync`).
    pub poet: Vec<(u32, i32, i32)>,
    /// Stitched Salvager: (its eid, an exact copy of a minion it destroyed).
    pub salvaged: Vec<(u32, Minion)>,
    /// The teammate's board at the start of the combat (Sandy, Flobbidinous Floop).
    pub mate: Vec<Minion>,
    /// Tamsin's chosen minion (its Deathrattle gives the others its stats).
    pub tamsin: u32,
}

impl Side {
    pub fn new(board: Vec<Minion>, tier: u8) -> Self {
        Side { board, tier, next: 0, excess: 0, bonus: TribeBonus::default(), hero_power: None, hero_power2: None, waiting: Vec::new(), deity: None, secrets: Vec::new(), aber_dead: Vec::new(), mech_dead: Vec::new(), soc_spells: Vec::new(), gains: Gains::default(), keep: Vec::new(), hand: Vec::new(), kills: 0, full_reborn: Vec::new(), salvaged: Vec::new(), mate: Vec::new(), tamsin: 0, rewards: Vec::new(), qavenge: [0; 2], tk: Vec::new(), tkc: [0; 4], poet: Vec::new() }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Side 0 or 1 won, dealing `damage` to the other hero.
    Win { side: usize, damage: i32 },
    Tie,
}

pub struct Combat<'a> {
    pub db: &'a CardDb,
    pub sides: [Side; 2],
    pub rng: Rng,
    next_eid: u32,
    /// Safety valve against infinite loops.
    pub steps: u32,
    /// Minions that "attack immediately" (side, eid), resolved after the current attack.
    pub immediate: Vec<(usize, u32)>,
    /// C'Thun awoke (side, eid): its stats split after this death pass (Reborn copies share).
    split: Vec<(usize, u32)>,
    /// Most damage a hero can take from this combat (Duos: 15 until two teams remain).
    pub damage_cap: Option<i32>,
    /// Deathrattles resolved in the shop (a minion destroyed during the recruit turn):
    /// Plaguerunner uses its "outside combat" number.
    pub in_shop: bool,
}

impl<'a> Combat<'a> {
    pub fn new(db: &'a CardDb, a: Side, b: Side, seed: u64) -> Self {
        let next_eid = a.board.iter().chain(b.board.iter()).map(|m| m.eid).max().unwrap_or(0) + 1;
        let mut c = Combat { db, sides: [a, b], rng: Rng::new(seed), next_eid, steps: 0, immediate: Vec::new(), split: Vec::new(), damage_cap: None, in_shop: false };
        c.init_keep(0);
        c.init_keep(1);
        c
    }

    /// Who keeps what they gain this combat: Tarecgosa itself, Dragons next to a Persistent
    /// Poet (golden: double stats).
    fn init_keep(&mut self, s: usize) {
        let db = self.db;
        let b = &self.sides[s].board;
        let mut keep = Vec::new();
        for (i, m) in b.iter().enumerate() {
            let k = if m.golden { 2 } else { 1 };
            let mut f = if db.def(m.card).fx == Fx::Tarecgosa { k } else { 0 };
            if db.def(m.card).races & race::DRAGON != 0 {
                for j in [i.wrapping_sub(1), i + 1] {
                    if let Some(p) = b.get(j) {
                        if db.def(p.card).fx == Fx::PersistentPoet {
                            // golden: the doubling happens in combat (`poet_sync`), so the
                            // kept amount is the (already doubled) gain
                            f = f.max(1);
                        }
                    }
                }
                f = f.max(crate::twmajor::poet_factor(db, b));
            }
            if f > 0 {
                keep.push((m.eid, m.atk, m.max_hp, m.kw, f));
            }
        }
        self.sides[s].keep = keep;
        let golden_poet = b.iter().any(|m| m.golden && db.def(m.card).fx == Fx::PersistentPoet);
        self.sides[s].poet = if golden_poet { b.iter().map(|m| (m.eid, m.atk, m.max_hp)).collect() } else { Vec::new() };
    }

    /// Golden Persistent Poet ("Adjacent Dragons … double stats gained in combat";
    /// measured in the logs: each gain is matched right away): Dragons next to an alive
    /// golden Poet gain again what they gained since the last check.
    pub fn poet_sync(&mut self, s: usize) {
        if self.sides[s].poet.is_empty() {
            return;
        }
        let db = self.db;
        let b = &self.sides[s].board;
        let alive: Vec<usize> = (0..b.len()).filter(|&i| b[i].alive()).collect();
        let mut adj: Vec<u32> = Vec::new();
        for (k, &i) in alive.iter().enumerate() {
            if b[i].golden && db.def(b[i].card).fx == Fx::PersistentPoet {
                for n in [k.wrapping_sub(1), k + 1] {
                    if let Some(&j) = alive.get(n) {
                        if db.def(b[j].card).races & race::DRAGON != 0 {
                            adj.push(b[j].eid);
                        }
                    }
                }
            }
        }
        let side = &mut self.sides[s];
        for m in side.board.iter_mut() {
            match side.poet.iter_mut().find(|x| x.0 == m.eid) {
                Some(seen) => {
                    if adj.contains(&m.eid) {
                        let (da, dh) = (m.atk - seen.1, m.max_hp - seen.2);
                        if da > 0 {
                            m.atk += da;
                        }
                        if dh > 0 {
                            m.hp += dh;
                            m.max_hp += dh;
                        }
                    }
                    *seen = (m.eid, m.atk, m.max_hp);
                }
                None => side.poet.push((m.eid, m.atk, m.max_hp)),
            }
        }
    }

    /// Record what a keeping minion gained (when it leaves the board or the fight ends).
    fn settle_one(&mut self, s: usize, m: &Minion) {
        let Some(k) = self.sides[s].keep.iter().position(|x| x.0 == m.eid) else { return };
        let (eid, a0, h0, kw0, f) = self.sides[s].keep.swap_remove(k);
        let (da, dh) = ((m.atk - a0).max(0) * f, (m.max_hp - h0).max(0) * f);
        if da > 0 || dh > 0 {
            self.sides[s].gains.perm.push((eid, da, dh));
        }
        let new = m.kw & !kw0 & crate::effects::BONUS_KEYWORDS.iter().fold(0, |x, &b| x | b);
        if new != 0 {
            self.sides[s].gains.kws.push((eid, new));
        }
    }

    /// The fight is over for side `s`: settle the keeping minions still on the board.
    /// A minion of side `ks` (entity `ke`) killed an enemy `victim` in an attack: Rokara
    /// (+1 Attack, permanently) and Rafaam (a plain copy of the first kill).
    fn hero_kill(&mut self, ks: usize, ke: u32, victim: CardId) {
        let Some(h) = self.sides[ks].hero_power.as_mut() else { return };
        match self.db.def(h.card).hp_fx {
            crate::heroes::Hp::Rokara => {
                if let Some(m) = self.sides[ks].board.iter_mut().find(|m| m.eid == ke) {
                    m.atk += 1;
                }
                self.sides[ks].gains.perm.push((ke, 1, 0));
            }
            crate::heroes::Hp::Rafaam if h.sd[1] == 0 => {
                h.sd[1] = 1;
                let c = self.db.def(victim).base.unwrap_or(victim);
                self.sides[ks].gains.cards.push(c);
            }
            _ => {}
        }
    }

    /// The combat is over for side `s`: missions done by surviving (Free Travel Winner).
    pub fn end_of_combat(&mut self, s: usize) {
        crate::twfx::end_of_combat(self, s);
        let reward = self.db.id("TB_BaconShop_Triples_01");
        let done: Vec<(u32, [i32; 4], bool)> = self.sides[s].board.iter()
            .filter(|m| m.alive() && m.sd[3] == 0 && self.db.def(m.card).fx == Fx::FreeTravelWinner)
            .map(|m| (m.eid, m.sd, m.golden)).collect();
        for (eid, mut sd, golden) in done {
            sd[3] = 1;
            self.sides[s].gains.sd.push((eid, sd));
            for _ in 0..if golden { 2 } else { 1 } {
                self.sides[s].gains.cards.push(reward);
            }
        }
    }

    pub fn settle_keep(&mut self, s: usize) {
        self.poet_sync(s);
        let board = self.sides[s].board.clone();
        for m in &board {
            self.settle_one(s, m);
        }
        self.sides[s].keep.clear();
    }

    /// Entity ids handed out from now on are above `floor` (shop deaths: the game's ids).
    pub fn reserve_eids(&mut self, floor: u32) {
        self.next_eid = self.next_eid.max(floor);
    }

    /// A minion destroyed in the shop (already off side 0's board, which was at `pos`):
    /// death counters, Deathrattles, Reborn, then any further deaths.
    pub fn shop_death(&mut self, pos: usize, m: &Minion) {
        self.deaths_seen(0, &[(pos, m.clone())]);
        let before = self.sides[0].board.len();
        self.trigger_deathrattles(0, pos, m);
        let added = self.sides[0].board.len() - before;
        if m.has(kw::REBORN) {
            let mut r = self.make(m.card);
            r.hp = 1;
            r.kw &= !kw::REBORN;
            r.sd = m.sd;
            self.summon(0, pos + added, r);
        }
        self.process_deaths(0);
    }

    /// The last entity id handed out.
    pub fn last_eid(&self) -> u32 {
        self.next_eid
    }

    pub fn new_eid(&mut self) -> u32 {
        self.next_eid += 1;
        self.next_eid
    }

    /// A fresh minion of `card` with a new entity id (not yet on the board).
    pub fn make(&mut self, card: CardId) -> Minion {
        let eid = self.new_eid();
        Minion::new(self.db, card, eid)
    }

    /// Summon `m` for `side` at `pos`: applies the side's tribe bonuses and "whenever you
    /// summon" triggers. A full board makes it an excess summon. Returns whether it fit.
    pub fn summon(&mut self, side: usize, pos: usize, mut m: Minion) -> bool {
        if self.sides[side].board.len() >= BOARD_MAX {
            self.sides[side].excess += 1;
            on_excess(self, side, m.card);
            return false;
        }
        let races = self.db.def(m.card).races;
        let b = self.sides[side].bonus;
        if races & race::UNDEAD != 0 {
            m.atk += b.undead_atk;
        }
        if races & race::BEAST != 0 {
            m.buff(b.beast_atk, b.beast_hp);
        }
        m.atk += b.all_atk;
        // Greybough: minions summoned in combat get +1/+2 and Taunt
        if self.sides[side].hero_power.as_ref().map(|h| self.db.def(h.card).hp_fx) == Some(crate::heroes::Hp::Greybough) {
            m.buff(1, 2);
            m.kw |= kw::TAUNT;
        }
        if self.db.def(m.card).fx == Fx::Automaton {
            // +4/+2 (golden +8/+4) per Automaton summoned before; the others grow by one step
            let n = b.automatons;
            let k = if m.golden { 2 } else { 1 };
            m.buff(4 * k * n, 2 * k * n);
            for x in self.sides[side].board.iter_mut() {
                if self.db.def(x.card).fx == Fx::Automaton {
                    let k = if x.golden { 2 } else { 1 };
                    x.buff(4 * k, 2 * k);
                }
            }
            self.sides[side].bonus.automatons += 1;
        }
        let pos = pos.min(self.sides[side].board.len());
        self.insert(side, pos, m);
        on_summon(self, side, pos);
        crate::twmajor::on_summon(self, side, pos);
        crate::trinkets::summoned(self, side, pos);
        self.sides[side].gains.summons += 1;
        true
    }

    /// Summon up to `n` copies of `card` for `side` at `pos`. Returns how many fit.
    pub fn summon_n(&mut self, side: usize, pos: usize, card: CardId, n: usize) -> usize {
        let mut placed = 0;
        for _ in 0..n {
            let m = self.make(card);
            if self.summon(side, pos + placed, m) {
                placed += 1;
            }
        }
        placed
    }

    /// Insert keeping the attack pointer on the same minion.
    pub fn insert(&mut self, side: usize, pos: usize, m: Minion) {
        let s = &mut self.sides[side];
        let pos = pos.min(s.board.len());
        if pos < s.next || (pos == s.next && false) {
            s.next += 1;
        }
        s.board.insert(pos, m);
    }

    fn remove(&mut self, side: usize, pos: usize) -> Minion {
        let s = &mut self.sides[side];
        if pos < s.next {
            s.next -= 1;
        }
        let m = s.board.remove(pos);
        if !self.sides[side].keep.is_empty() {
            self.settle_one(side, &m);
        }
        m
    }

    fn titus_extra(&self, side: usize) -> usize {
        self.sides[side]
            .board
            .iter()
            .filter(|m| m.alive() && self.db.def(m.card).fx == Fx::TitusRivendare)
            .map(|m| if m.golden { 2 } else { 1 })
            .sum()
    }

    fn deathrattles_of(&self, m: &Minion) -> Vec<Dr> {
        let mut v = Vec::new();
        if m.has(kw::DEATHRATTLE) {
            v.push(Dr::Card);
        }
        for a in m.attached.iter().filter(|a| a.is_deathrattle()) {
            v.push(Dr::Attached(a.clone()));
        }
        v
    }

    /// Trigger all deathrattles of a minion (dead or alive, e.g. Macaw) at `pos`.
    pub fn trigger_deathrattles(&mut self, side: usize, pos: usize, m: &Minion) {
        let times = 1 + self.titus_extra(side);
        let drs = self.deathrattles_of(m);
        let mut off = 0;
        // each Deathrattle repeats in place (A, A, B, B), as in the log
        for dr in &drs {
            for _ in 0..times {
                off += run_deathrattle(self, side, pos + off, m, dr);
            }
        }
        crate::twfx::deathrattles_triggered(self, side, (drs.len() * times) as i32);
    }

    /// Deal damage from an attack or effect. `attacked`: the target is being attacked
    /// (Resilient halves). Returns damage actually dealt (0 if shielded).
    pub fn damage(&mut self, side: usize, i: usize, amount: i32, poison: bool, attacked: bool) -> i32 {
        if amount <= 0 {
            return 0;
        }
        let m = &mut self.sides[side].board[i];
        if m.has(kw::DIVINE_SHIELD) {
            m.kw &= !kw::DIVINE_SHIELD;
            self.lost_shield(side);
            crate::twmajor::shield_popped(self, side, i, amount);
            return 0;
        }
        let amt = if attacked && m.has(kw::RESILIENT) { (amount + 1) / 2 } else { amount };
        m.hp -= amt;
        if poison {
            m.doomed = true;
        }
        if amt > 0 && matches!(self.db.def(self.sides[side].board[i].card).fx, Fx::Tw(_)) {
            crate::twfx::damaged(self, side, i);
        }
        if amt > 0 && self.db.def(self.sides[side].board[i].card).fx == Fx::Winterfinner {
            // "give a minion in your hand +A/+H" (random; permanent)
            let (a, h) = (self.sides[side].board[i].sd[0], self.sides[side].board[i].sd[1]);
            let n = self.sides[side].hand.len();
            if n > 0 {
                let j = self.rng.below(n);
                let x = &mut self.sides[side].hand[j];
                x.buff(a, h);
                let e = x.eid;
                self.sides[side].gains.perm.push((e, a, h));
            }
        }
        amt
    }

    /// Play `n` Blood Gems on `side`'s minion `i` (combat only); Geomagus Roogug passes
    /// them on (`depth` caps chains between Roogugs).
    pub fn play_gems(&mut self, side: usize, i: usize, n: i32, depth: u8) {
        if n <= 0 || i >= self.sides[side].board.len() {
            return;
        }
        let b = self.sides[side].bonus;
        let (a, h) = (1 + b.gem_atk, 1 + b.gem_hp);
        let m = &mut self.sides[side].board[i];
        m.buff(a * n, h * n);
        if self.db.def(m.card).fx == Fx::GeomagusRoogug && depth < 4 {
            let (eid, k) = (m.eid, if m.golden { 2 } else { 1 });
            for _ in 0..n {
                let others: Vec<usize> = (0..self.sides[side].board.len())
                    .filter(|&j| self.sides[side].board[j].eid != eid && self.sides[side].board[j].alive()).collect();
                let Some(&j) = self.rng.pick(&others) else { break };
                self.play_gems(side, j, k, depth + 1);
            }
        }
    }

    /// Play `n` Blood Gems on each living minion of `side` matching `pred` (except `skip`).
    pub fn gems_on_all(&mut self, side: usize, n: i32, skip: Option<u32>, pred: impl Fn(&CardDb, &Minion) -> bool) {
        let db = self.db;
        let eids: Vec<u32> = self.sides[side].board.iter()
            .filter(|m| m.alive() && Some(m.eid) != skip && pred(db, m)).map(|m| m.eid).collect();
        for e in eids {
            if let Some(j) = self.sides[side].board.iter().position(|m| m.eid == e) {
                self.play_gems(side, j, n, 0);
            }
        }
    }

    /// Start of Combat effects from the hand: Flighty Scout summons a copy of itself
    /// (golden: double stats).
    pub fn hand_soc(&mut self, side: usize) {
        let scouts: Vec<Minion> = self.sides[side].hand.iter()
            .filter(|m| self.db.def(m.card).fx == Fx::FlightyScout).cloned().collect();
        for m in scouts {
            if self.sides[side].board.len() >= BOARD_MAX {
                break;
            }
            let mut x = self.make(m.card);
            let f = if m.golden { 2 } else { 1 };
            x.atk = m.atk * f;
            x.hp = m.hp * f;
            x.max_hp = m.max_hp * f;
            x.kw = m.kw;
            let at = self.sides[side].board.len();
            self.summon(side, at, x);
        }
    }

    /// Random target: Taunts first; Stealth only if nothing else is targetable.
    /// (Allocation-free: candidates are kept in a fixed array.)
    fn pick_target(&mut self, side: usize) -> Option<usize> {
        let b = &self.sides[side].board;
        let any_visible = b.iter().any(|m| m.alive() && !m.has(kw::STEALTH));
        let in_pool = |m: &Minion| m.alive() && (!any_visible || !m.has(kw::STEALTH));
        let any_taunt = b.iter().any(|m| in_pool(m) && m.has(kw::TAUNT));
        let mut cand = [0usize; 16];
        let mut n = 0;
        for (i, m) in b.iter().enumerate() {
            if in_pool(m) && (!any_taunt || m.has(kw::TAUNT)) && n < cand.len() {
                cand[n] = i;
                n += 1;
            }
        }
        if n == 0 { None } else { Some(cand[self.rng.below(n)]) }
    }

    /// Find the next attacker for `side` starting at its pointer (skips 0-Attack).
    fn next_attacker(&mut self, side: usize) -> Option<usize> {
        let n = self.sides[side].board.len();
        if n == 0 {
            return None;
        }
        let start = if self.sides[side].next >= n { 0 } else { self.sides[side].next };
        for k in 0..n {
            let i = (start + k) % n;
            let m = &self.sides[side].board[i];
            if m.alive() && m.atk > 0 {
                return Some(i);
            }
        }
        None
    }

    /// One attack (with its windfury follow-ups) by side `s`. Returns false if `s` had no attacker.
    fn attack_turn(&mut self, s: usize) -> bool {
        let Some(i) = self.next_attacker(s) else { return false };
        let eid = self.sides[s].board[i].eid;
        let swings = self.sides[s].board[i].attacks_per_turn();
        for _ in 0..swings {
            let Some(ai) = self.sides[s].board.iter().position(|m| m.eid == eid && m.alive()) else { break };
            let Some(t) = self.pick_target(1 - s) else { break };
            self.sides[s].gains.attacks += 1;
            let te = self.sides[1 - s].board[t].eid;
            self.rally(s, ai, t);
            // a Rally can kill the target first: then this swing doesn't happen
            let Some(t) = self.sides[1 - s].board.iter().position(|m| m.eid == te && m.alive()) else {
                self.process_deaths(s);
                continue;
            };
            let t = self.attacked(1 - s, t);
            let Some(ai) = self.sides[s].board.iter().position(|m| m.eid == eid && m.alive()) else { break };
            let a = self.sides[s].board[ai].atk.max(0);
            self.sides[s].gains.dealt += a;
            self.single_attack(s, ai, t);
            crate::quests::after_attack(self, s, eid);
            self.process_deaths(s);
            if self.sides[0].board.is_empty() || self.sides[1].board.is_empty() {
                break;
            }
        }
        // advance pointer past the attacker if it still exists
        if let Some(ai) = self.sides[s].board.iter().position(|m| m.eid == eid) {
            self.sides[s].next = ai + 1;
        }
        true
    }

    /// Rally effects of the attacker (before damage).
    /// `ti`: the target (defender) on the other side.
    fn rally(&mut self, s: usize, ai: usize, ti: usize) {
        let m = self.sides[s].board[ai].clone();
        crate::darkgift::rally(self, s, &m);
        crate::starcraft::attack(self, s, ai, ti);
        crate::buddies::attack(self, s, ai);
        crate::trinkets::attack(self, s, ai);
        if !m.has(kw::RALLY) {
            return;
        }
        if self.db.def(m.card).fx == Fx::SicklyOoze {
            cards_to_hand(self, s, if m.golden { 2 } else { 1 });
        }
        // Bloodsnout Warlord: Blood Gems on all your minions
        let warlords: Vec<i32> = self.sides[s].board.iter()
            .filter(|w| w.alive() && self.db.def(w.card).fx == Fx::BloodsnoutWarlord).map(|w| w.sd[0]).collect();
        for n in warlords {
            self.gems_on_all(s, n, None, |_, _| true);
        }
        let k = if m.golden { 2 } else { 1 };
        if let Fx::Tw(t) = self.db.def(m.card).fx {
            crate::twfx::rally(self, s, &m, t);
            crate::morefx::rally(self, s, &m, ti, t);
        }
        match self.db.def(m.card).fx {
            Fx::GreatDirewolf => {
                let c = self.db.id("BG37_320");
                for _ in 0..k {
                    self.sides[s].gains.cards.push(c);
                }
                cards_to_hand(self, s, k);
            }
            Fx::HeadhunterGryphon => {
                for _ in 0..k {
                    self.sides[s].gains.randoms.push(Rand::Race(race::BEAST));
                }
                cards_to_hand(self, s, k);
            }
            Fx::CThraxWrecker => {
                crate::effects::buff_deity(self, s, m.sd[0], m.sd[1]);
                self.sides[s].gains.partner_deity.0 += m.sd[0];
                self.sides[s].gains.partner_deity.1 += m.sd[1];
            }
            Fx::Roadboar => {
                let c = self.db.id("BG20_GEM");
                for _ in 0..k {
                    self.sides[s].gains.cards.push(c);
                }
                cards_to_hand(self, s, k);
            }
            Fx::Bonker => {
                let n = m.sd[0].max(1);
                self.gems_on_all(s, n, Some(m.eid), |_, _| true);
            }
            Fx::RazorfenVineweaver => {
                // permanent: the seat minion keeps them
                let b = self.sides[s].bonus;
                let n = m.sd[0];
                self.play_gems(s, ai, n, 0);
                self.sides[s].gains.perm.push((m.eid, n * (1 + b.gem_atk), n * (1 + b.gem_hp)));
            }
            Fx::SanguineRefiner => {
                self.sides[s].bonus.gem_atk += m.sd[0];
                self.sides[s].bonus.gem_hp += m.sd[1];
                self.sides[s].gains.gem.0 += m.sd[0];
                self.sides[s].gains.gem.1 += m.sd[1];
            }
            Fx::TuskedCamper => self.play_gems(s, ai, k as i32, 0),
            Fx::SindoreiStraightShot => {
                if let Some(d) = self.sides[1 - s].board.get_mut(ti) {
                    d.kw &= !(kw::TAUNT | kw::REBORN | kw::RESILIENT);
                }
            }
            Fx::HeroicUnderdog => {
                let a = self.sides[1 - s].board.get(ti).map(|d| d.atk).unwrap_or(0);
                self.sides[s].board[ai].atk += a * k as i32;
            }
            Fx::BigwigBandit => {
                for _ in 0..k {
                    let id = *self.rng.pick(&crate::spells::BOUNTIES).unwrap();
                    let c = self.db.id(id);
                    self.sides[s].gains.cards.push(c);
                }
                cards_to_hand(self, s, k);
            }
            Fx::BlueWhelp => {
                self.sides[s].gains.spell_buff.1 += m.sd[0];
                self.sides[s].bonus.spell_hp += m.sd[0];
            }
            Fx::TimelessMount => {
                let c = self.db.id("BG28_814");
                for _ in 0..k {
                    self.sides[s].gains.cards.push(c);
                }
                cards_to_hand(self, s, k);
            }
            _ => {}
        }
        if self.db.def(m.card).fx == Fx::MonstrousMacaw {
            let times = if m.golden { 2 } else { 1 };
            for _ in 0..times {
                let target = self.sides[s]
                    .board
                    .iter()
                    .enumerate()
                    .find(|(_, x)| x.eid != m.eid && x.alive() && x.has_deathrattle())
                    .map(|(i, x)| (i, x.clone()));
                if let Some((pos, dm)) = target {
                    self.trigger_deathrattles(s, pos + 1, &dm);
                    self.process_deaths(s);
                }
            }
        }
    }

    fn single_attack(&mut self, s: usize, ai: usize, ti: usize) {
        let (a_atk, a_kw) = {
            let a = &self.sides[s].board[ai];
            (a.atk, a.kw)
        };
        let (d_atk, d_kw) = {
            let d = &self.sides[1 - s].board[ti];
            (d.atk, d.kw)
        };
        let a_poison = a_kw & (kw::POISONOUS | kw::VENOMOUS) != 0;
        let d_poison = d_kw & (kw::POISONOUS | kw::VENOMOUS) != 0;
        // attacker hits defender (and neighbours with Cleave)
        let mut targets = vec![ti];
        let a_eid = self.sides[s].board[ai].eid;
        let d_eid = self.sides[1 - s].board[ti].eid;
        if a_kw & kw::CLEAVE != 0 || self.db.def(self.sides[s].board[ai].card).fx == Fx::BladeCollector {
            if ti > 0 { targets.push(ti - 1); }
            if ti + 1 < self.sides[1 - s].board.len() { targets.push(ti + 1); }
        }
        let mut a_dealt = false;
        let mut a_most = 0;
        let mut a_sum = 0;
        for &t in &targets {
            let d = self.damage(1 - s, t, a_atk, a_poison, t == ti);
            if d > 0 {
                a_dealt = true;
                a_most = a_most.max(d);
                a_sum += d;
            }
        }
        // Wildfire Elemental: a kill's excess damage goes to an adjacent enemy (golden: both)
        if self.db.def(self.sides[s].board[ai].card).fx == Fx::WildfireElemental {
            let t = &self.sides[1 - s].board[ti];
            if a_most > 0 && t.hp <= 0 {
                let excess = -t.hp;
                let golden = self.sides[s].board[ai].golden;
                let n = self.sides[1 - s].board.len();
                let adj: Vec<usize> = [ti.checked_sub(1), Some(ti + 1)].into_iter().flatten()
                    .filter(|&j| j < n && self.sides[1 - s].board[j].alive()).collect();
                let hit: Vec<usize> = if golden { adj } else { self.rng.pick(&adj).copied().into_iter().collect() };
                for j in hit {
                    self.damage(1 - s, j, excess, false, false);
                }
            }
        }
        let d_amt = if crate::starcraft::immune_attacking(self.db, &self.sides[s].board[ai]) { 0 } else { self.damage(s, ai, d_atk, d_poison, false) };
        let d_dealt = d_amt > 0;
        self.mission_damage(s, ai, a_sum);
        self.mission_damage(1 - s, ti, d_amt);
        // who killed whom (Leeroy)
        let mut kills: Vec<(usize, u32, CardId)> = Vec::new();
        for &t in &targets {
            let x = &mut self.sides[1 - s].board[t];
            if !x.alive() && x.killer == 0 {
                x.killer = a_eid;
                kills.push((s, a_eid, x.card));
            }
        }
        let x = &mut self.sides[s].board[ai];
        if !x.alive() && x.killer == 0 {
            x.killer = d_eid;
            kills.push((1 - s, d_eid, x.card));
        }
        for (ks, ke, victim) in kills {
            self.hero_kill(ks, ke, victim);
            crate::twfx::kill(self, ks, ke, victim);
            crate::starcraft::kill(self, ks);
        }
        if a_dealt && a_kw & kw::VENOMOUS != 0 {
            self.sides[s].board[ai].kw &= !kw::VENOMOUS;
        }
        if d_dealt && d_kw & kw::VENOMOUS != 0 {
            self.sides[1 - s].board[ti].kw &= !kw::VENOMOUS;
        }
        // attacking removes stealth
        self.sides[s].board[ai].kw &= !kw::STEALTH;
        // Reckoning: an enemy minion that dealt 3+ damage is destroyed
        if a_most >= 3 {
            if let Some(k) = self.sides[1 - s].secrets.iter().position(|x| *x == Secret::Reckoning) {
                self.sides[1 - s].secrets.remove(k);
                self.sides[1 - s].gains.secrets_used.push(Secret::Reckoning);
                self.sides[s].board[ai].doomed = true;
            }
        }
    }

    /// `side`'s minion at `ti` is about to be attacked: "when attacked" Secrets fire.
    /// Returns the defender's index afterwards (summons may shift it).
    fn attacked(&mut self, side: usize, ti: usize) -> usize {
        if self.sides[side].board[ti].has(kw::TAUNT) {
            self.sides[side].gains.taunt_hit += 1;
            crate::buddies::taunt_attacked(self, side);
        }
        match self.db.def(self.sides[side].board[ti].card).fx {
            Fx::DefenseMechanism => crate::effects::defense_mechanism(self, side, ti),
            Fx::NonchalantNapper => {
                let k = if self.sides[side].board[ti].golden { 2 } else { 1 };
                for _ in 0..k {
                    self.sides[side].gains.randoms.push(Rand::Spell);
                }
                crate::effects::cards_to_hand(self, side, k);
            }
            Fx::ImpErial => {
                let m = &mut self.sides[side].board[ti];
                if m.sd[3] == 0 {
                    m.sd[0] -= 1;
                    let (eid, golden) = (m.eid, m.golden);
                    if m.sd[0] <= 0 {
                        m.sd[3] = 1;
                        let k = if golden { 2 } else { 1 };
                        for _ in 0..k {
                            self.sides[side].gains.randoms.push(Rand::Golden(crate::cards::race::DEMON));
                        }
                        crate::effects::cards_to_hand(self, side, k);
                    }
                    let sd = self.sides[side].board[ti].sd;
                    self.sides[side].gains.sd.push((eid, sd));
                }
            }
            _ => {}
        }
        if self.sides[side].secrets.is_empty() {
            return ti;
        }
        let eid = self.sides[side].board[ti].eid;
        on_attacked(self, side, ti);
        self.sides[side].board.iter().position(|m| m.eid == eid).unwrap_or(ti)
    }

    /// Remove dead minions and resolve deathrattles / reborn until stable.
    /// `first`: side whose deaths resolve first (the attacking side).
    pub fn process_deaths(&mut self, first: usize) {
        self.poet_sync(0);
        self.poet_sync(1);
        loop {
            // fast path: nothing dead and nothing waiting
            if self.sides.iter().all(|s| s.waiting.is_empty() && s.board.iter().all(|m| m.alive())) {
                break;
            }
            self.steps += 1;
            let mut any = false;
            for s in [first, 1 - first] {
                // collect dead in left→right order with their slot among survivors
                let mut dead: Vec<(usize, Minion)> = Vec::new();
                let mut i = 0;
                while i < self.sides[s].board.len() {
                    if !self.sides[s].board[i].alive() {
                        let m = self.remove(s, i);
                        dead.push((i, m));
                    } else {
                        i += 1;
                    }
                }
                if dead.is_empty() {
                    continue;
                }
                any = true;
                // Kangor's Apprentice sees Mechs that die with it
                for (_, m) in &dead {
                    if self.db.def(m.card).races & race::MECH != 0 && self.sides[s].mech_dead.len() < 4 {
                        self.sides[s].mech_dead.push(m.card);
                    }
                }
                self.deaths_seen(s, &dead);
                crate::twfx::deaths(self, s, &dead);
                crate::quests::deaths(self, s, &dead);
                crate::buddies::deaths(self, s, &dead);
                crate::trinkets::deaths(self, s, &dead);
                crate::heroes2::deaths(self, s, &dead);
                for (_, m) in &dead {
                    if self.sides[s].gains.died.len() < 16 {
                        let b = self.db.def(m.card).base.unwrap_or(m.card);
                        self.sides[s].gains.died.push(b);
                    }
                }
                // deathrattles, left to right; later slots shift by what earlier ones summoned
                let mut shift = 0usize;
                let mut slots = Vec::with_capacity(dead.len());
                for (pos, m) in &dead {
                    let before = self.sides[s].board.len();
                    let p = pos + shift;
                    self.trigger_deathrattles(s, p, m);
                    let added = self.sides[s].board.len() - before;
                    slots.push(p + added);
                    let _ = p;
                    shift += added;
                }
                // Avenge: each friendly death advances the counters (summons go to its slot)
                for &slot in &slots {
                    self.advance_avenge(s, slot);
                }
                // per death: Secrets (Redemption, Avenge) and the Deity (Aberrations only);
                // what they summon sits left of that minion's Reborn copy (log: C'Thun, then
                // the reborn Aberration)
                let mut extra = 0usize;
                for k in 0..dead.len() {
                    let before = self.sides[s].board.len();
                    slots[k] += extra;
                    let slot = slots[k];
                    let m = &dead[k].1;
                    if !self.sides[s].secrets.is_empty() {
                        on_friendly_death(self, s, slot, m);
                    }
                    let d = self.db.def(m.card);
                    if d.races & race::ABERRATION != 0 && !d.fx.is_deity() {
                        if self.sides[s].aber_dead.len() < 8 {
                            self.sides[s].aber_dead.push(m.clone());
                        }
                        let after_secrets = self.sides[s].board.len() - before;
                        self.deity_death(s, slot + after_secrets);
                    }
                    let added = self.sides[s].board.len() - before;
                    slots[k] += added;
                    extra += added;
                }
                // reborn: a copy with 1 Health, at the slot after its deathrattle summons
                let mut rshift = 0usize;
                for ((_, m), slot) in dead.iter().zip(slots.iter().copied()) {
                    if m.has(kw::REBORN) {
                        let mut r = self.make(m.card);
                        // 1 Health left of its card Health (the log keeps HEALTH and sets
                        // DAMAGE; doubling "Health" doubles the max, not the damage)
                        r.hp = 1;
                        r.kw &= !kw::REBORN;
                        r.sd = m.sd;
                        if self.sides[s].full_reborn.contains(&m.eid) {
                            r.atk = m.atk;
                            r.hp = m.max_hp;
                            r.max_hp = m.max_hp;
                            r.kw |= m.kw & !(kw::REBORN | kw::DIVINE_SHIELD);
                            r.attached = m.attached.clone();
                        }
                        if self.summon(s, slot + rshift, r) {
                            rshift += 1;
                        }
                    }
                    // a waiting exact copy of this minion returns right of all that
                    // (its deathrattle summons and its Reborn copy)
                    let end = slot + rshift;
                    for w in self.sides[s].waiting.iter_mut() {
                        if w.2 == m.eid {
                            w.1 = end;
                        }
                    }
                }
                if !self.split.is_empty() {
                    self.resolve_split();
                }
            }
            for s in [first, 1 - first] {
                self.builders(s);
            }
            // waiting copies return once there is space (log: they get the tribe bonus too)
            for s in [first, 1 - first] {
                while !self.sides[s].waiting.is_empty() && self.sides[s].board.len() < BOARD_MAX {
                    let (m, slot, _) = self.sides[s].waiting.remove(0);
                    let slot = slot.min(self.sides[s].board.len());
                    self.summon(s, slot, m);
                    any = true;
                }
            }
            if !any || self.steps > 10_000 {
                break;
            }
        }
    }

    /// A friendly minion of `side` lost Divine Shield: Bot Launcher's mission, Hammer Hero,
    /// Light Generator.
    pub fn lost_shield(&mut self, side: usize) {
        let mut all = (0, 0);
        for i in 0..self.sides[side].board.len() {
            let m = &mut self.sides[side].board[i];
            if !m.alive() {
                continue;
            }
            let k = if m.golden { 2 } else { 1 };
            match self.db.def(m.card).fx {
                Fx::BotLauncher if m.sd[3] == 0 => {
                    m.sd[0] -= 1;
                    if m.sd[0] <= 0 {
                        m.sd[0] = 0;
                        m.sd[3] = 1;
                        for _ in 0..2 * k {
                            self.sides[side].gains.randoms.push(Rand::Magnetic);
                        }
                        cards_to_hand(self, side, 2 * k as usize);
                    }
                    let m = &self.sides[side].board[i];
                    let (e, sd) = (m.eid, m.sd);
                    self.sides[side].gains.sd.push((e, sd));
                }
                Fx::HammerHero => {
                    all.0 += m.sd[0];
                    all.1 += m.sd[1];
                }
                Fx::LightGenerator => {
                    let a = m.sd[0];
                    self.sides[side].gains.spell_buff.0 += a;
                }
                _ => {}
            }
        }
        if all != (0, 0) {
            for m in self.sides[side].board.iter_mut().filter(|m| m.alive()) {
                m.buff(all.0, all.1);
            }
        }
    }

    /// Prototype Builder: once per combat, when there is space, summon an Ancestral
    /// Automaton (golden: a Golden one) with the Builder's Bonus Keywords.
    pub fn builders(&mut self, side: usize) {
        // Diremuck Forager: the highest-Attack Murlocs from the hand, for this combat only
        loop {
            if self.sides[side].board.len() >= BOARD_MAX {
                break;
            }
            let db = self.db;
            let Some(i) = self.sides[side].board.iter().position(|m| {
                m.alive() && m.sd[3] < m.sd[0].max(1) && db.def(m.card).fx == Fx::DiremuckForager
            }) else { break };
            let best = (0..self.sides[side].hand.len())
                .filter(|&j| db.def(self.sides[side].hand[j].card).races & race::MURLOC != 0)
                .max_by_key(|&j| (self.sides[side].hand[j].atk, self.sides[side].hand[j].eid));
            let Some(j) = best else {
                self.sides[side].board[i].sd[3] = self.sides[side].board[i].sd[0].max(1);
                continue;
            };
            self.sides[side].board[i].sd[3] += 1;
            let h = self.sides[side].hand.remove(j);
            let mut x = self.make(h.card);
            x.atk = h.atk;
            x.hp = h.hp;
            x.max_hp = h.max_hp;
            x.kw = h.kw;
            x.sd = h.sd;
            x.attached = h.attached.clone();
            self.summon(side, i + 1, x);
        }
        loop {
            if self.sides[side].board.len() >= BOARD_MAX {
                return;
            }
            let Some(i) = self.sides[side].board.iter().position(|m| {
                m.alive() && m.sd[3] == 0 && self.db.def(m.card).fx == Fx::PrototypeBuilder
            }) else { return };
            let b = &mut self.sides[side].board[i];
            b.sd[3] = 1;
            let kws = b.kw & crate::effects::BONUS_KEYWORDS.iter().fold(0, |a, &k| a | k);
            let id = if b.golden { "BG_TTN_401_G" } else { "BG_TTN_401" };
            let mut x = self.make(self.db.id(id));
            x.kw |= kws;
            self.summon(side, i + 1, x);
        }
    }

    /// "Once this deals N damage" missions (Treasure Parrot, Loti); progress persists.
    fn mission_damage(&mut self, s: usize, i: usize, amount: i32) {
        if amount <= 0 {
            return;
        }
        let m = &mut self.sides[s].board[i];
        let fx = self.db.def(m.card).fx;
        if !matches!(fx, Fx::TreasureParrot | Fx::Loti | Fx::GreymistInfiltrator) || m.sd[3] != 0 {
            return;
        }
        m.sd[0] -= amount;
        let k = if m.golden { 2 } else { 1 };
        let done = m.sd[0] <= 0;
        if done {
            m.sd[0] = 0;
            m.sd[3] = 1;
        }
        let (eid, sd) = (m.eid, m.sd);
        self.sides[s].gains.sd.push((eid, sd));
        if done {
            for _ in 0..k {
                match fx {
                    Fx::TreasureParrot => {
                        let c = self.db.id("BG28_830");
                        self.sides[s].gains.cards.push(c);
                    }
                    Fx::GreymistInfiltrator => {
                        let c = self.db.id("BGS_Treasures_030");
                        self.sides[s].gains.cards.push(c);
                    }
                    _ => self.sides[s].gains.randoms.push(Rand::Tier(7)),
                }
            }
            cards_to_hand(self, s, k);
        }
    }

    /// Death counters (before Deathrattles): Rot Hide Gnoll, Shackled Shade, San'layn
    /// Scribe, the game-wide death count.
    fn deaths_seen(&mut self, s: usize, dead: &[(usize, Minion)]) {
        let n = dead.len() as i32;
        self.sides[s].gains.deaths += n;
        let dr = dead.iter().filter(|(_, m)| m.has_deathrattle()).count() as i32;
        let scribes: i32 = dead.iter().filter(|(_, m)| self.db.def(m.card).fx == Fx::SanlaynScribe).count() as i32;
        let mut undead = 0;
        for m in self.sides[s].board.iter_mut() {
            if !m.alive() { continue; }
            let k = if m.golden { 2 } else { 1 };
            match self.db.def(m.card).fx {
                Fx::RotHideGnoll => m.atk += k * n,
                Fx::ShackledShade => undead += m.sd[0] * dr,
                Fx::SanlaynScribe => m.buff(4 * k * scribes, 4 * k * scribes),
                _ => {}
            }
        }
        self.sides[s].gains.scribes += scribes;
        if undead != 0 {
            crate::effects::undead_this_game(self, s, undead);
        }
    }

    /// One friendly Aberration died: advance the Deity, and awaken C'Thun when done.
    fn deity_death(&mut self, side: usize, slot: usize) {
        let Some(mut d) = self.sides[side].deity else { return };
        if d.awake {
            return;
        }
        d.left -= 1;
        d.awake = d.left <= 0;
        self.sides[side].deity = Some(d);
        if !d.awake {
            return;
        }
        let mut c = self.make(d.god);
        c.atk = d.atk;
        c.hp = d.hp;
        c.max_hp = d.hp;
        let eid = c.eid;
        if self.summon(side, slot, c) && self.db.def(d.god).fx == Fx::CThun {
            self.split.push((side, eid));
        }
    }

    /// C'Thun: "give this minion's stats split amongst your other minions" (rounded down).
    fn resolve_split(&mut self) {
        while let Some((side, eid)) = self.split.pop() {
            let Some(g) = self.sides[side].board.iter().find(|m| m.eid == eid) else { continue };
            let (atk, hp) = (g.atk, g.hp);
            let others: Vec<usize> = (0..self.sides[side].board.len())
                .filter(|&i| self.sides[side].board[i].eid != eid && self.sides[side].board[i].alive())
                .collect();
            if others.is_empty() {
                continue;
            }
            let n = others.len() as i32;
            for i in others {
                self.sides[side].board[i].buff(atk / n, hp / n);
            }
        }
    }

    /// Count one friendly death for `side`'s Avenge minions and hero power.
    fn advance_avenge(&mut self, side: usize, pos: usize) {
        let mut fired: Vec<u32> = Vec::new();
        for m in self.sides[side].board.iter_mut() {
            if !m.alive() || !m.has(kw::AVENGE) { continue; }
            let Some(max) = avenge_threshold(self.db, m) else { continue };
            m.avenge += 1;
            if m.avenge >= max {
                m.avenge = 0;
                fired.push(m.eid);
            }
        }
        for eid in fired {
            if let Some(i) = self.sides[side].board.iter().position(|m| m.eid == eid) {
                let m = self.sides[side].board[i].clone();
                on_avenge(self, side, pos, Some(&m));
            }
        }
        let hp_fire = match self.sides[side].hero_power.as_mut() {
            Some(h) if h.avenge_max > 0 => {
                h.avenge += 1;
                if h.avenge >= h.avenge_max { h.avenge = 0; true } else { false }
            }
            _ => false,
        };
        if hp_fire {
            on_avenge(self, side, pos, None);
        }
    }

    /// Resolve queued "attacks immediately" minions (one swing each, random target).
    fn resolve_immediate(&mut self) {
        while !self.immediate.is_empty() {
            let (s, eid) = self.immediate.remove(0);
            if !self.sides[s].board.iter().any(|m| m.eid == eid && m.alive()) { continue }
            let Some(t) = self.pick_target(1 - s) else { continue };
            let t = self.attacked(1 - s, t);
            let Some(ai) = self.sides[s].board.iter().position(|m| m.eid == eid && m.alive()) else { continue };
            self.single_attack(s, ai, t);
            crate::quests::after_attack(self, s, eid);
            self.process_deaths(s);
        }
    }

    /// Damage to the losing hero: winner's tier + tiers of its surviving minions, capped.
    pub fn damage_from(&self, s: usize) -> i32 {
        let side = &self.sides[s];
        let d = side.tier as i32 + side.board.iter().map(|m| self.db.def(m.card).tier as i32).sum::<i32>();
        match self.damage_cap { Some(cap) => d.min(cap), None => d }
    }

    /// Start of Combat: hero powers (first attacker's side first), then minions — first
    /// attacker's side left to right, then the other side. Deaths resolve after each effect.
    pub fn start_of_combat(&mut self, first: usize) {
        for s in [first, 1 - first] {
            hero_power_soc(self, s);
            if self.sides[s].hero_power2.is_some() {
                let main = self.sides[s].hero_power.take();
                self.sides[s].hero_power = self.sides[s].hero_power2.take();
                hero_power_soc(self, s);
                self.sides[s].hero_power2 = self.sides[s].hero_power.take();
                self.sides[s].hero_power = main;
            }
            self.process_deaths(s);
        }
        for s in [first, 1 - first] {
            if !self.sides[s].hand.is_empty() {
                self.hand_soc(s);
            }
        }
        for s in [first, 1 - first] {
            if !self.sides[s].rewards.is_empty() {
                crate::quests::soc(self, s);
                self.process_deaths(s);
            }
            if !self.sides[s].tk.is_empty() {
                crate::trinkets::soc(self, s);
                self.process_deaths(s);
            }
        }
        for s in [first, 1 - first] {
            if !self.sides[s].soc_spells.is_empty() {
                crate::effects::spell_soc(self, s);
                self.process_deaths(s);
            }
        }
        for s in [first, 1 - first] {
            let eids: Vec<u32> = self.sides[s].board.iter().map(|m| m.eid).collect();
            for eid in eids {
                let Some(i) = self.sides[s].board.iter().position(|m| m.eid == eid && m.alive()) else { continue };
                if self.db.def(self.sides[s].board[i].card).fx.is_soc() {
                    minion_soc(self, s, i);
                    self.process_deaths(s);
                }
                if self.sides[s].board.iter().any(|m| m.eid == eid && m.alive() && crate::darkgift::has_any(m)) {
                    crate::darkgift::soc_one(self, s, eid);
                    self.process_deaths(s);
                }
            }
        }
    }

    /// Validation: what the engine would let `side` attack with next (eid).
    pub fn predicted_attacker(&mut self, side: usize) -> Option<u32> {
        self.next_attacker(side).map(|i| self.sides[side].board[i].eid)
    }

    /// Validation: one forced swing (attacker and defender chosen by the log).
    /// Runs Rally, the hit, and death processing. Returns false if either is missing.
    pub fn forced_attack(&mut self, s: usize, att: u32, def: u32) -> bool {
        let Some(ai) = self.sides[s].board.iter().position(|m| m.eid == att) else { return false };
        if self.sides[1 - s].board.iter().all(|m| m.eid != def) {
            return false;
        }
        let ti = self.sides[1 - s].board.iter().position(|m| m.eid == def).unwrap_or(0);
        self.rally(s, ai, ti);
        if !self.sides[s].board.iter().any(|m| m.eid == att && m.alive()) { return true }
        let Some(ti) = self.sides[1 - s].board.iter().position(|m| m.eid == def && m.alive()) else { return true };
        let ti = self.attacked(1 - s, ti);
        let Some(ai) = self.sides[s].board.iter().position(|m| m.eid == att && m.alive()) else { return true };
        self.single_attack(s, ai, ti);
        crate::quests::after_attack(self, s, att);
        self.process_deaths(s);
        if let Some(ai) = self.sides[s].board.iter().position(|m| m.eid == att) {
            self.sides[s].next = ai + 1;
        }
        true
    }

    /// The side that attacks first: more minions, ties random.
    pub fn first_by_count(&mut self) -> usize {
        let (n0, n1) = (self.sides[0].board.len(), self.sides[1].board.len());
        if n0 > n1 { 0 } else if n1 > n0 { 1 } else { self.rng.below(2) }
    }

    /// Fight until a board is empty (one Duos stage, or a whole solo combat). The first
    /// attacker is decided by minion count before Start of Combat (`soc`: run it).
    /// Returns false on a stalemate (no one can attack, or the step limit).
    pub fn fight(&mut self, soc: bool) -> bool {
        let mut s = self.first_by_count();
        if soc {
            self.start_of_combat(s);
            self.process_deaths(s);
        }
        self.builders(s);
        self.builders(1 - s);
        let mut idle = 0;
        while !self.sides[0].board.is_empty() && !self.sides[1].board.is_empty() {
            if self.steps > 10_000 {
                return false;
            }
            self.steps += 1;
            let attacked = self.attack_turn(s);
            self.resolve_immediate();
            if attacked {
                idle = 0;
            } else {
                idle += 1;
                if idle >= 2 {
                    return false; // neither side can attack
                }
            }
            s = 1 - s;
        }
        true
    }

    /// Duos: a fresh warband takes over side `s` (the other side keeps its state and
    /// attack pointer).
    pub fn replace_side(&mut self, s: usize, side: Side) {
        let max = side.board.iter().map(|m| m.eid).max().unwrap_or(0);
        self.next_eid = self.next_eid.max(max + 1);
        self.sides[s] = side;
        self.init_keep(s);
    }

    /// Outcome once a fight is over (`decided`: the fight ended with an empty board).
    pub fn outcome(&self, decided: bool) -> Outcome {
        if !decided {
            return Outcome::Tie;
        }
        match (self.sides[0].board.is_empty(), self.sides[1].board.is_empty()) {
            (false, true) => Outcome::Win { side: 0, damage: self.damage_from(0) },
            (true, false) => Outcome::Win { side: 1, damage: self.damage_from(1) },
            _ => Outcome::Tie,
        }
    }

    /// Run a whole solo combat.
    pub fn run(&mut self) -> Outcome {
        let decided = self.fight(true);
        self.outcome(decided)
    }
}

/// Build a minion from a card id string (tests / tools).
pub fn mk(db: &CardDb, id: &str, eid: u32) -> Minion {
    Minion::new(db, db.id(id), eid)
}
