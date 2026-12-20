//! Darkmoon Prizes: the `BGS_Treasures_*` spells (Prize Tiers 1–4 in the card data), cast
//! from the hand for free. Prizes are not Tavern spells: they don't take the seat's
//! "your Tavern spells give an extra +A/+H" bonus and don't come from the pool.
//!
//! Sources: Tickatus (hero), Big Winner (a Prize), Timewarped Tickatus (Activate),
//! Timewarped Big Winner (Timewarp spell). Silas Darkmoon's Tickets are here too.
//!
//! Assumptions (my judgement):
//! - Tickatus: Prize Tier 1 on turn 4, 2 on turn 8, 3 on turn 12, 4 from turn 16.
//! - Every Prize with a Prize Tier in the card data can be offered (the live Prize list
//!   isn't in the client data).
//! - New Recruit: the extra Tavern slot only (the extra minion's +2/+2 isn't tracked).
//! - Mageroyal Blossom: a Tavern spell of your Tier or lower (the usual spell Discover).
//! - Friends and Family Discount: Tavern minions cost at most 2.
//! - Silas: each new Tavern (turn start or Refresh) puts a Ticket on one random minion;
//!   buying it gives the Ticket; 3 Tickets Discover a minion of your Tier.

use crate::cards::{kw, CardDb, CardId, CardType};
use crate::shop::{Seat, ShopCtx, HAND_MAX};
use crate::spells::{Aim, Filter};

/// Discover mode: the pick is a Prize (or another generated spell) for the hand.
pub const DISC_PRIZE: u8 = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pz {
    // Prize Tier 1
    PocketChange, GachaGift, Might, GoodStuff, Rocking, NewRecruit, BananaBunch, Codex,
    Crystallization,
    // 2 (Evolving Tavern and Big Brann Play are `Sp` already)
    Gruul, TimeThief, OnTheHouse, UnlimitedCoin, RatInACage, Bouncer, Blossom,
    // 3
    Training, HolyLight, Bananas, TopShelf, RepeatCustomer, Glitters, Goggles, ReservePrices,
    // 4
    RaiseStakes, FriendsFamily, OpenBar, FreshTab, DogBone, BigWinner, Goblet,
    /// Timewarped Big Winner: a Tier 3 Prize now and every 3 turns.
    TwBigWinner,
}

pub fn classify(id: &str) -> Option<Pz> {
    use Pz::*;
    Some(match id {
        "BGS_Treasures_001" => PocketChange, "BGS_Treasures_004" => GachaGift,
        "BGS_Treasures_007" => Might, "BGS_Treasures_013" => GoodStuff,
        "BGS_Treasures_029" => Rocking, "BGS_Treasures_033" => NewRecruit,
        "BGS_Treasures_040" => BananaBunch, "BGS_Treasures_100" => Codex,
        "BGS_Treasures_110" => Crystallization,
        "BGS_Treasures_009" => Gruul, "BGS_Treasures_010" => TimeThief,
        "BGS_Treasures_012" => OnTheHouse, "BGS_Treasures_014" => UnlimitedCoin,
        "BGS_Treasures_018" => RatInACage, "BGS_Treasures_026" => Bouncer,
        "BGS_Treasures_101" => Blossom,
        "BGS_Treasures_011" => Training, "BGS_Treasures_015" => HolyLight,
        "BGS_Treasures_019" => Bananas, "BGS_Treasures_020" => TopShelf,
        "BGS_Treasures_034" => RepeatCustomer, "BGS_Treasures_037" => Glitters,
        "BGS_Treasures_039" => Goggles, "BGS_Treasures_104" => ReservePrices,
        "BGS_Treasures_016" => RaiseStakes, "BGS_Treasures_022" => FriendsFamily,
        "BGS_Treasures_023" => OpenBar, "BGS_Treasures_025" => FreshTab,
        "BGS_Treasures_028" => DogBone, "BGS_Treasures_032" => BigWinner,
        "BGS_Treasures_106" => Goblet,
        "BG34_Treasure_606" => TwBigWinner,
        _ => return None,
    })
}

/// Prizes of Prize Tier `t` (1–4).
pub fn prizes(db: &CardDb, t: u8) -> Vec<CardId> {
    (0..db.defs.len() as CardId).filter(|&c| {
        let d = db.def(c);
        d.id.starts_with("BGS_Treasures_") && d.ctype == CardType::Spell && d.tier == t
            && d.spell != crate::spells::Sp::Unmodelled
    }).collect()
}

pub fn aim(p: Pz) -> Aim {
    use Pz::*;
    match p {
        Gruul | RatInACage | Bouncer | HolyLight | DogBone => Aim::Board(Filter::Any),
        RepeatCustomer | RaiseStakes => Aim::Board(Filter::NotGolden),
        _ => Aim::Nothing,
    }
}

/// Needs hand space to do anything.
pub fn needs_hand(p: Pz) -> bool {
    use Pz::*;
    matches!(p, PocketChange | GachaGift | BananaBunch | Codex | TimeThief | OnTheHouse | Blossom
        | Bananas | TopShelf | RepeatCustomer | RaiseStakes | Goblet | BigWinner | TwBigWinner)
}

/// Rule-bot value (stat points, like `bots::spell_value`).
pub fn value(db: &CardDb, s: &Seat, p: Pz, card: CardId) -> f32 {
    use Pz::*;
    let d = db.def(card);
    let (a, h) = (d.num(0) as f32, d.num(1) as f32);
    let n = s.board.len() as f32;
    let tier_minion = 4.0 + 2.5 * s.tier as f32;
    let room = (HAND_MAX - s.hand.len().min(HAND_MAX)) as f32;
    let empty = s.board.is_empty();
    let best = s.board.iter().map(|m| m.atk).max().unwrap_or(0) as f32;
    match p {
        _ if matches!(aim(p), Aim::Board(_)) && empty => 0.0,
        _ if needs_hand(p) && room < 1.0 => 0.0,
        PocketChange => 4.0,
        GachaGift => 4.0,
        Might => n * s.tier as f32,
        GoodStuff => 6.0,
        Rocking => 2.0 * (16.0 - s.turn as f32).max(1.0),
        NewRecruit => 6.0,
        BananaBunch => 4.0,
        Codex => 5.0,
        Crystallization => 2.0 * (16.0 - s.turn as f32).max(1.0),
        Gruul => a + h * 2.0,
        TimeThief => tier_minion,
        OnTheHouse => tier_minion + 1.0,
        UnlimitedCoin => 2.0,
        RatInACage => best + 4.0,
        Bouncer => s.board.iter().map(|m| m.hp).max().unwrap_or(0) as f32,
        Blossom => 5.0,
        Training => 8.0,
        HolyLight => a + 4.0,
        Bananas => 2.0 * room,
        TopShelf => tier_minion + 4.0,
        RepeatCustomer => 12.0,
        Glitters => 6.0,
        Goggles => 3.0 * room.min(6.0),
        ReservePrices => 2.0,
        RaiseStakes => tier_minion,
        FriendsFamily => 3.0 * (16.0 - s.turn as f32).max(1.0),
        OpenBar => 15.0,
        FreshTab => 3.0 * a,
        DogBone => a + h + 10.0,
        BigWinner => 25.0,
        Goblet => 4.0 * room,
        TwBigWinner => 20.0,
    }
}

/// Seat state of the Prizes cast ("this game" / "this turn" effects) and the Prize
/// Discovers waiting.
#[derive(Clone, Debug, Default)]
pub struct DmState {
    /// Free Refreshes at the start of each turn (Rocking and Rolling, Open Bar).
    pub refreshes: i32,
    /// Unlimited Coins that come back at the end of the turn.
    pub coins: i32,
    /// Friends and Family Discount.
    pub ff: bool,
    /// Tavern spells cost this much less this turn (Reserve Prices).
    pub spell_disc: i32,
    /// Extra Tavern slots (New Recruit).
    pub extra: usize,
    /// Prize Tiers of Discovers waiting.
    pub queue: Vec<u8>,
    /// Timewarped Big Winner: turns left until each repeats.
    pub repeat: Vec<i32>,
}

impl ShopCtx<'_> {
    /// Discover a Prize of Prize Tier `t` (queued if another Discover is open).
    pub fn prize_discover(&mut self, s: &mut Seat, t: u8) {
        if !s.discover.is_empty() {
            s.dm.queue.push(t);
            return;
        }
        let mut c = prizes(self.db, t.clamp(1, 4));
        self.rng.shuffle(&mut c);
        c.truncate(3);
        if !c.is_empty() {
            s.discover = c;
            s.fx.disc_mode = DISC_PRIZE;
        }
    }

    /// The pick of a `DISC_PRIZE` offer: a fresh copy for the hand.
    pub(crate) fn prize_picked(&mut self, s: &mut Seat, c: CardId) {
        let x = self.fresh(c);
        self.give(s, x);
        self.prize_next(s);
    }

    fn prize_next(&mut self, s: &mut Seat) {
        if s.discover.is_empty() && !s.dm.queue.is_empty() {
            let t = s.dm.queue.remove(0);
            self.prize_discover(s, t);
        }
    }

    /// Cast Prize `p`. Returns false when the target left the board.
    pub(crate) fn dm_cast(&mut self, s: &mut Seat, card: CardId, p: Pz, ti: usize) -> bool {
        use Pz::*;
        let db = self.db;
        let d = db.def(card);
        let (n0, n1) = (d.num(0), d.num(1));
        let tier = s.tier;
        match p {
            PocketChange => (0..2).for_each(|_| self.get_fresh(s, "BG28_810")),
            GachaGift => self.discover_where(s, 1, |x| x.tier == 1),
            Might => s.board.iter_mut().for_each(|m| m.atk += tier as i32),
            GoodStuff => self.tavern_all(s, n0.max(1), n1.max(1)),
            Rocking => {
                s.dm.refreshes += 1;
                s.fx.free_refreshes += 1;
            }
            NewRecruit => s.dm.extra = (s.dm.extra + 1).min(1),
            BananaBunch => (0..2).for_each(|_| self.get_fresh(s, "BG28_897")),
            Codex => {
                let k = n0.max(2);
                if let Some(c) = self.pool.random_spell(db, self.rng, 6, |x| x.cost >= k) {
                    let x = self.fresh(c);
                    self.give(s, x);
                }
            }
            Crystallization => {
                s.fx.spell_atk += n0.max(1);
                s.fx.spell_hp += n1.max(1);
            }
            Gruul => s.board[ti].attached.push(crate::minion::Attached::Grow { a: n0.max(4), h: n1.max(4) }),
            TimeThief => {
                let mut c: Vec<CardId> = s.hero.last_opp.iter().map(|&c| db.def(c).base.unwrap_or(c))
                    .filter(|&c| db.def(c).pool && db.def(c).ctype == CardType::Minion).collect();
                c.sort_unstable();
                c.dedup();
                self.rng.shuffle(&mut c);
                c.truncate(3);
                if !c.is_empty() && s.discover.is_empty() {
                    s.discover = c;
                    s.fx.disc_mode = crate::heroes2::DISC_COPY;
                }
            }
            OnTheHouse => self.discover_where(s, tier, |x| x.tier == tier),
            UnlimitedCoin => {
                s.gold = (s.gold + 1).min(100);
                s.dm.coins += 1;
            }
            RatInACage => {
                let m = &mut s.board[ti];
                m.atk += 2;
                m.atk *= 2;
            }
            Bouncer => {
                let h = s.board[ti].hp;
                s.board[ti].buff(0, h);
                self.give_kw(s, ti, kw::TAUNT);
            }
            Blossom => self.discover_spells(s),
            Training => {
                let cur = s.hero.power;
                let mut c: Vec<CardId> = crate::morefx::power_pool(db).into_iter().filter(|&p| p != cur).collect();
                self.rng.shuffle(&mut c);
                c.truncate(3);
                if !c.is_empty() && s.discover.is_empty() {
                    s.discover = c;
                    s.fx.disc_mode = crate::morefx::DISC_POWER;
                }
            }
            HolyLight => {
                s.board[ti].atk += n0.max(10);
                self.give_kw(s, ti, kw::DIVINE_SHIELD);
            }
            Bananas => {
                while s.hand.len() < HAND_MAX {
                    self.get_fresh(s, "BG28_897");
                }
            }
            TopShelf => {
                let t = (tier + 1).min(7);
                self.discover_where(s, t, |x| x.tier == t);
            }
            RepeatCustomer | RaiseStakes => {
                if p == RaiseStakes {
                    self.make_golden(s, ti);
                }
                let mut m = s.board.remove(ti);
                s.rewards.retain(|&e| e != m.eid);
                if p == RepeatCustomer {
                    m.buff(n0.max(6), n1.max(6));
                }
                self.give(s, m);
                return false;
            }
            Glitters => {
                let n = crate::spells::shop_minions(db, s);
                let cands: Vec<usize> = (0..n).filter(|&i| db.def(s.shop[i]).golden.is_some()).collect();
                if let Some(&i) = self.rng.pick(&cands) {
                    s.shop[i] = db.golden_of(s.shop[i]);
                }
            }
            Goggles => {
                while s.hand.len() < HAND_MAX && crate::spells::shop_minions(db, s) > 0 {
                    let x = self.take_shop(s, 0);
                    let c = x.card;
                    self.give(s, x);
                    self.gained(s, c);
                }
                // the spells too (fresh copies; the Tavern's go back to the pool on refill)
                let spells: Vec<CardId> = s.shop.iter().copied().filter(|&c| db.def(c).ctype == CardType::Spell).collect();
                for c in spells {
                    if s.hand.len() < HAND_MAX {
                        let x = self.fresh(c);
                        self.give(s, x);
                    }
                }
                self.refill(s);
            }
            ReservePrices => s.dm.spell_disc += n0.max(1),
            FriendsFamily => s.dm.ff = true,
            OpenBar => {
                let k = n0.max(5);
                s.fx.free_refreshes += k;
                s.dm.refreshes += k;
            }
            FreshTab => s.gold = (s.gold + n0.max(12)).min(100),
            DogBone => {
                s.board[ti].buff(n0.max(15), n1.max(15));
                self.give_kw(s, ti, kw::DIVINE_SHIELD | kw::WINDFURY);
            }
            BigWinner => (1..=3).for_each(|t| self.prize_discover(s, t)),
            Goblet => {
                for _ in 0..HAND_MAX {
                    if s.hand.len() >= HAND_MAX {
                        break;
                    }
                    let Some(c) = self.pool.random_spell(db, self.rng, tier, |_| true) else { break };
                    let x = self.fresh(c);
                    self.give(s, x);
                }
            }
            TwBigWinner => {
                self.prize_discover(s, 3);
                s.dm.repeat.push(3);
            }
        }
        true
    }

    /// Start of the seat's turn: free Refreshes, Timewarped Big Winner's repeats, waiting
    /// Prize Discovers.
    pub(crate) fn dm_start_turn(&mut self, s: &mut Seat) {
        s.dm.spell_disc = 0;
        s.fx.free_refreshes += s.dm.refreshes;
        let mut due = 0;
        for r in s.dm.repeat.iter_mut() {
            *r -= 1;
            if *r <= 0 {
                *r = 3;
                due += 1;
            }
        }
        for _ in 0..due {
            self.prize_discover(s, 3);
        }
        self.prize_next(s);
    }

    /// End of the seat's turn: Unlimited Coins come back.
    pub(crate) fn dm_end_turn(&mut self, s: &mut Seat) {
        for _ in 0..std::mem::take(&mut s.dm.coins) {
            self.get_fresh(s, "BGS_Treasures_014");
        }
    }
}
