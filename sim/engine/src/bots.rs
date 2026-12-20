//! Scripted baseline bots (M4 adds stronger ones).

use crate::game::{Bot, Game};
use crate::rng::Rng;
use crate::shop::Action;

/// Uniformly random over action *kinds* (buy, sell, play, move, refresh, freeze, tier up,
/// pass, end turn), then over the actions of that kind. Keeps turns short and varied.
pub struct RandomBot {
    pub rng: Rng,
}

impl RandomBot {
    pub fn new(seed: u64) -> Self {
        RandomBot { rng: Rng::new(seed) }
    }
}

fn kind(a: &Action) -> u8 {
    match a {
        Action::Buy(_) => 0,
        Action::Sell(_) => 1,
        Action::Play(..) => 2,
        Action::Move(..) => 3,
        Action::Refresh => 4,
        Action::Freeze => 5,
        Action::TierUp => 6,
        Action::Pass(_) => 7,
        Action::Discover(_) => 8,
        Action::EndTurn => 9,
        Action::Magnetize(..) => 10,
        Action::Activate(..) => 11,
        Action::HeroPower(_) | Action::HeroPower2(_) => 12,
    }
}

impl Bot for RandomBot {
    fn act(&mut self, _g: &Game, _seat: usize, legal: &[Action]) -> Action {
        let mut kinds: Vec<u8> = legal.iter().map(kind).collect();
        kinds.dedup();
        let k = kinds[self.rng.below(kinds.len())];
        let of_kind: Vec<&Action> = legal.iter().filter(|a| kind(a) == k).collect();
        *of_kind[self.rng.below(of_kind.len())]
    }
}

// ---------------------------------------------------------------------------------------
// Scripted baselines
// ---------------------------------------------------------------------------------------

use crate::cards::{kw, race, CardDb, CardId, CardType};
use crate::minion::Minion;
use crate::shop::{BOARD_MAX, BUY_COST, HAND_MAX, PASS_COST, REFRESH_COST};

/// Rough combat value of a minion (my judgement, for scripted bots only): stats plus
/// keyword bonuses.
pub fn value(db: &CardDb, card: CardId, atk: i32, hp: i32) -> f32 {
    let d = db.def(card);
    let mut v = (atk + hp) as f32;
    let k = d.kw;
    if k & kw::DIVINE_SHIELD != 0 { v += atk as f32; }
    if k & kw::WINDFURY != 0 { v += atk as f32 * 0.7; }
    if k & (kw::POISONOUS | kw::VENOMOUS) != 0 { v += 6.0; }
    if k & kw::REBORN != 0 { v += (atk + 1) as f32 * 0.5; }
    if k & kw::TAUNT != 0 { v += 1.0; }
    if k & kw::CLEAVE != 0 { v += atk as f32 * 0.5; }
    if k & kw::DEATHRATTLE != 0 { v += d.tier as f32 * 1.5; }
    v
}

pub fn mval(db: &CardDb, m: &Minion) -> f32 {
    if db.def(m.card).ctype == CardType::Spell {
        return 0.0;
    }
    let mut v = value(db, m.card, m.atk, m.hp);
    // hero minions that carry the power's investment (Battlecruiser Upgrades, Zerg morphs)
    if crate::starcraft::is_battlecruiser(db, m.card) {
        v += 15.0 + (m.sd[0] + 2 * m.sd[1] + m.sd[2]) as f32 + 10.0 * m.sd[3].count_ones() as f32;
    } else if crate::starcraft::morphs(db, m.card) {
        v += 8.0;
    }
    v
}

/// Rough worth of a Tavern spell for `s` in stat points (my judgement, scripted bots only;
/// 1 Gold ≈ 2.5 stats).
pub fn spell_value(db: &CardDb, s: &crate::shop::Seat, card: CardId) -> f32 {
    use crate::spells::Sp::*;
    let d = db.def(card);
    let (a, h) = (d.num(0) as f32, d.num(1) as f32);
    let n = s.board.len() as f32;
    let tier_minion = 4.0 + 2.5 * s.tier as f32; // a fresh minion of about your tier
    let count = |r: u16| s.board.iter().filter(|m| db.def(m.card).races & r != 0).count() as f32;
    let empty = s.board.is_empty();
    match d.spell {
        Unmodelled | Lockbox => 0.0,
        EvolvingTavern => 6.0,
        Prize(p) => crate::darkmoon::value(db, s, p, card),
        BcUpgrade => crate::starcraft::upgrade_value(db, s, card),
        TwEelectrify | TwShoal | TwCrown | TwSummoning if empty => 0.0,
        TwCrown => 3.0,
        SacredGift | EyesOfEarthMother | ChannelDevourer | LostStaff if empty => 0.0,
        SacredGift => 3.0,
        SharingIsCaring => 3.0,
        HallowedRitual => 2.0 * tier_minion,
        MenagerieTableware => {
            let types = s.board.iter().fold(0u16, |m, x| m | db.def(x.card).races).count_ones() as f32;
            (a + h) * n * (1.0 + types.min(11.0))
        }
        SpitescaleSpecial => 4.0,
        WeaponsForge => 3.0 * 4.0,
        PointyArrow => a,
        EyesOfEarthMother => 8.0,
        ChannelDevourer => 1.0,
        LostStaff => 1.5,
        UnmaskedIdentity => 3.0,
        TwSummoning => 1.0,
        TwEelectrify => a,
        TwShoal => (a + h) * count(race::NAGA),
        TwChefsChoice | TwEvolution | TwRatInACage | TwStory | TwGoldenizer if empty => 0.0,
        PowerOf | TwEvolvingTavern | TwInvestment | TwLasso | TwNewRecruit | TwPiggyBank | TwTrainee
        | TwBeanstalk | TwArmorStash | TwChefsChoice | TwCorpse | TwEvolution | TwRatInACage
        | TwRevelation | TwStory | TwThief | TwBananas | TwGoldenizer | TwOnTheHouse
        | TwStrikeOil | TwRitual | TwTelescope | TwFuel | TwRite => crate::timewarp::value(db, s, card),
        BloodGem | GemTaunt | GemReborn | GemShield if empty => 0.0,
        BloodGem | GemTaunt | GemReborn | GemShield => (2 + s.fx.gem_atk + s.fx.gem_hp) as f32 + 0.5,
        BigBrannPlay => 2.0 * s.hand.iter().filter(|m| m.has(kw::BATTLECRY)).count() as f32 + 3.0,
        Banana | RepairJob | InvEarth | InvFire | InvAir | InvWater | Fortify | TrickyTrousers
        | DefendersRites | PerfectVision if empty => 0.0,
        Banana | RepairJob | InvEarth | InvFire | InvAir | InvWater | Fortify | TrickyTrousers => a + h,
        DefendersRites => a + h + 1.0,
        PerfectVision => 40.0 - s.board.iter().map(|m| (m.atk + m.hp) as f32).fold(f32::MAX, f32::min).min(40.0),
        WinnersBread => (a + h) * 1.5,
        ShiftingTide => 2.0 * (a + h),
        SeafoodStew => 2.0 * (a + h),
        GemConfiscation => 6.0,
        SelfishBounty => if empty { 0.0 } else { a + h },
        DeepwaterClan => a + h + (a + h) * count(race::MURLOC),
        ShinyRing => (a + h) * n,
        AzeriteEmpowerment => 2.0 * (a + h) * n,
        WaveOfGold => (a + h) * (n + s.board.iter().filter(|m| m.golden).count() as f32),
        QueensCommand => (a + h) * (n + count(race::NAGA)),
        ForestsBounty => (2.0 * (a + h)).max((a + h) * n),
        TimeManagement => (a + h) * n,
        MightOfStormwind | HealthyBounty => (a + h) * n.min(4.0),
        HostileBounty => a * n.min(4.0),
        MisplacedTeaSet => (a + h) * n.min(4.0),
        NaturalBlessing => (a + h) * n * 0.6,
        Sanctify => (a + h) * s.board.iter().filter(|m| m.has(kw::DIVINE_SHIELD)).count() as f32,
        EchoingRoar => (a + h) * 3.0,
        Dragonstorm => (a + h) * 3.0 * count(race::DRAGON),
        GoldrinnsBlessing => (a + h) * 2.0 * count(race::BEAST),
        UnholyRitual => if count(race::UNDEAD) > 0.0 { 3.0 } else { 0.0 },
        ArcaneAbsorption => if count(race::ELEMENTAL) > 0.0 { 8.0 } else { 0.0 },
        MethodicalMadness | CorruptedCupcakes => if count(race::DEMON) > 0.0 { 2.5 * tier_minion } else { 0.0 },
        RecruitTrainee => 5.0,
        NewSprout => 7.0,
        Lasso | FriendlyBounty | ChefsChoice => tier_minion,
        SearchThroughTime | PlanarTelescope | ContractedCorpse | HiredHeadhunter | BargainBundle => tier_minion + 3.0,
        TombTurning => if count(race::UNDEAD) > 0.0 { tier_minion } else { 0.0 },
        CloningConch => 2.0 * tier_minion,
        RobustEvolution => 5.0,
        TemperatureShift => 8.0,
        CommandTheElements => 30.0,
        TumultuousGrowth => 12.0,
        GoldenTouch => 2.0 * tier_minion,
        Coin => 2.5,
        WealthyBounty | CorruptedCoin => 5.0,
        CarefulInvestment => 5.0,
        HastyExcavation => 0.0,
        Overconfidence => 3.0,
        StrikeOil => if s.max_gold < 10 { 2.5 * (12 - s.max_gold).max(0) as f32 / 2.0 } else { 0.0 },
        LeafThrough => 3.0,
        ThemApples | StaffOfEnrichment | EonarsFavor | EasterlyWinds | SaloonsFinest => 2.0,
        ArmorStash => 3.0,
        BroodOfNozdormu => s.board.first().map(|m| m.atk as f32).unwrap_or(0.0),
        UpperHand => 6.0,
        // passing a board minion away: only the network could judge it
        PortalFountain | PortalCrystal | WellWishes => 0.0,
        TripleReward => tier_minion + 5.5,
    }
}

/// Follows a leveling schedule, buys the best-value minion, replaces the weakest one when
/// the board is full, keeps 3 gold for a buy before refreshing, freezes a good unaffordable
/// shop. In Duos it passes a card that completes the partner's triple.
/// `tribe_focus`: values minions of its most collected tribe 50% higher.
#[derive(Clone, Debug)]
pub struct CurveBot {
    /// Turn from which it tiers up to tier 2, 3, 4, 5, 6 (if affordable).
    pub schedule: [u32; 5],
    pub tribe_focus: bool,
    /// Override of the schedule (the search bot's turn plans use it).
    pub tier_rule: TierRule,
    /// Refresh while a buy stays affordable.
    pub refresh: bool,
    /// Duos: with a full board, buy and pass to the teammate; pass leftover hand cards.
    pub feed: bool,
    /// Board order at the end of the turn.
    pub order: Order,
    /// Before ending the turn, spend leftover Gold: tier up if affordable, else refresh
    /// while a buy stays affordable (Gold doesn't carry over). Off: the old behaviour,
    /// which left Gold unspent with a full board (measured on the user's games: 224 Gold
    /// over 76 turns, against the user's 7).
    pub spend: bool,
    /// Late-game "carry" play (2026-12-20, from the user's real turns): eat spells
    /// (Methodical Madness, Corrupted Cupcakes) wait until the end of the turn, after the
    /// tavern buffs and other spells, with a Refresh for fresh food when the shop is eaten
    /// out; with a full board the Gold goes into spells. Single-target stat spells already
    /// go to the strongest minion.
    pub carry: bool,
    /// Worth of a minion's effect when keeping, selling or buying: `effect` × tier (×2
    /// golden) on top of its stats, for minions whose text is more than keywords (0: stats
    /// only, as before 2026-12-20). Late shops' buffed vanilla minions otherwise always look
    /// better than engine pieces (the user kept Imp-lusionists that make a Methodical
    /// Madness every combat; the bots sold them).
    pub effect: f32,
}

/// An eat spell: a Demon consumes Tavern minions (better after tavern buffs and with a
/// full shop).
pub fn is_eat(sp: crate::spells::Sp) -> bool {
    matches!(sp, crate::spells::Sp::MethodicalMadness | crate::spells::Sp::CorruptedCupcakes)
}

/// Board order a `CurveBot` sets before ending its turn (by `value`, ties by entity id).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    /// Leave minions where they were played (to the right).
    Keep,
    /// Strongest on the left (attack first).
    StrongFirst,
    /// Strongest on the right.
    StrongLast,
}

/// When a `CurveBot` tiers up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TierRule {
    /// Follow `schedule`.
    Schedule,
    /// Tier up whenever affordable, before anything else.
    Rush,
    /// Don't tier up.
    Hold,
}

impl CurveBot {
    /// Default curve from docs/coach/fundamentals.md: tiers 3–4 in turns 5–8, tier 5 by
    /// about turn 8–9.
    pub fn standard() -> Self {
        CurveBot::new([2, 5, 7, 9, 11], false)
    }

    pub fn new(schedule: [u32; 5], tribe_focus: bool) -> Self {
        CurveBot { schedule, tribe_focus, tier_rule: TierRule::Schedule, refresh: true, feed: false, order: Order::Keep, spend: false, carry: false, effect: 0.0 }
    }

    fn tribe(&self, db: &CardDb, seat: &crate::shop::Seat) -> u16 {
        if !self.tribe_focus {
            return 0;
        }
        let mut best = (0, 0u16);
        for t in crate::shop::LOBBY_TRIBES {
            let n = seat.board.iter().chain(seat.hand.iter())
                .filter(|m| { let r = db.def(m.card).races; r != race::ALL && r & t != 0 }).count();
            if n > best.0 { best = (n, t); }
        }
        if best.0 >= 2 { best.1 } else { 0 }
    }

    /// Effect worth (see `effect`).
    fn eff(&self, db: &CardDb, card: CardId, golden: bool) -> f32 {
        let d = db.def(card);
        if self.effect == 0.0 || !d.effect || d.ctype != CardType::Minion {
            return 0.0;
        }
        self.effect * d.tier as f32 * if golden { 2.0 } else { 1.0 }
    }

    /// A board or hand minion's worth: `mval` plus its effect.
    fn kv(&self, db: &CardDb, m: &Minion) -> f32 {
        mval(db, m) + self.eff(db, m.card, m.golden)
    }

    fn score(&self, db: &CardDb, card: CardId, atk: i32, hp: i32, tribe: u16) -> f32 {
        let v = value(db, card, atk, hp) + self.eff(db, card, db.def(card).is_golden());
        if tribe != 0 && db.def(card).races & tribe != 0 { v * 1.5 } else { v }
    }
}

impl Bot for CurveBot {
    fn act(&mut self, g: &Game, seat: usize, legal: &[Action]) -> Action {
        let db = g.db;
        let s = &g.seats[seat];
        let has = |a: Action| legal.contains(&a);
        let tribe = self.tribe(db, s);
        let partner_alive = g.partner(seat).map(|p| g.teams[g.seats[p].team].alive()).unwrap_or(false);
        // 1. Discover: the best offer
        if !s.discover.is_empty() && s.fx.disc_mode == crate::timewarp::DISC_VISIT {
            return Action::Discover(crate::timewarp::choose(db, s) as u8);
        }
        if !s.discover.is_empty() && s.fx.disc_mode == crate::morefx::DISC_POWER {
            return Action::Discover(crate::morefx::power_pick(db, &s.discover) as u8);
        }
        if !s.discover.is_empty() && s.fx.disc_mode == crate::darkgift::DISC_GIFT {
            let v = |k: usize| { let d = db.def(s.discover[k]); (d.atk + d.hp) as f32 + s.dg.offer.get(k).map(|&g| crate::darkgift::value(g, d.tier)).unwrap_or(0.0) };
            let i = (0..s.discover.len()).max_by(|&a, &b| v(a).total_cmp(&v(b))).unwrap();
            return Action::Discover(i as u8);
        }
        if !s.discover.is_empty() && s.fx.disc_mode == crate::darkmoon::DISC_PRIZE {
            let i = (0..s.discover.len()).max_by(|&a, &b| spell_value(db, s, s.discover[a]).total_cmp(&spell_value(db, s, s.discover[b]))).unwrap();
            return Action::Discover(i as u8);
        }
        if !s.discover.is_empty() && s.fx.disc_mode == crate::trinkets::DISC_TRINKET {
            return Action::Discover(crate::trinkets::pick(db, s) as u8);
        }
        if !s.discover.is_empty() && s.fx.disc_mode == crate::quests::DISC_QUEST {
            return Action::Discover(crate::quests::pick(db, s) as u8);
        }
        if !s.discover.is_empty() && s.fx.disc_mode == crate::starcraft::DISC_MORPH {
            return Action::Discover(crate::starcraft::morph_pick(db, &s.discover) as u8);
        }
        if !s.discover.is_empty() && s.fx.disc_mode == crate::starcraft::DISC_PROTOSS {
            return Action::Discover(crate::starcraft::protoss_pick(db, &s.discover) as u8);
        }
        if !s.discover.is_empty() && s.fx.disc_mode == crate::heroes2::DISC_SECRET {
            return Action::Discover(crate::heroes2::secret_pick(db, &s.discover) as u8);
        }
        if !s.discover.is_empty() && s.discover.iter().any(|&c| db.def(c).tw != 0) {
            let i = (0..s.discover.len()).max_by(|&a, &b| {
                crate::timewarp::value(db, s, s.discover[a]).total_cmp(&crate::timewarp::value(db, s, s.discover[b]))
            }).unwrap();
            return Action::Discover(i as u8);
        }
        if !s.discover.is_empty() {
            let i = (0..s.discover.len()).max_by(|&a, &b| {
                let (ca, cb) = (s.discover[a], s.discover[b]);
                let (da, dbb) = (db.def(ca), db.def(cb));
                self.score(db, ca, da.atk, da.hp, tribe).total_cmp(&self.score(db, cb, dbb.atk, dbb.hp, tribe))
            }).unwrap();
            return Action::Discover(i as u8);
        }
        // 2. tier up on schedule
        let due = match self.tier_rule {
            TierRule::Schedule => s.tier < 6 && g.turn >= self.schedule[(s.tier - 1) as usize],
            TierRule::Rush => true,
            TierRule::Hold => false,
        };
        if due && has(Action::TierUp) {
            return Action::TierUp;
        }
        // 3a. Magnetic cards go onto the best host once the board is filling up
        if s.board.len() >= 4 {
            let mags: Vec<&Action> = legal.iter().filter(|a| matches!(a, Action::Magnetize(..))).collect();
            if let Some(&&a) = mags.iter().max_by(|x, y| {
                let host = |a: &&&Action| match a { Action::Magnetize(_, b) => mval(db, &s.board[*b as usize]), _ => 0.0 };
                host(x).total_cmp(&host(y))
            }) {
                return a;
            }
        }
        // 3. play the best hand minion (goldens with a reward first); spells are cast after
        // the board is set (below)
        let worst_board = (0..s.board.len()).min_by(|&a, &b| self.kv(db, &s.board[a]).total_cmp(&self.kv(db, &s.board[b])));
        let is_spell = |m: &Minion| db.def(m.card).ctype == CardType::Spell;
        let best_hand = (0..s.hand.len()).filter(|&h| !is_spell(&s.hand[h]) && !crate::shop::ShopCtx::locked(s, s.hand[h].eid)).max_by(|&a, &b| {
            let ra = s.rewards.contains(&s.hand[a].eid) as u8;
            let rb = s.rewards.contains(&s.hand[b].eid) as u8;
            (ra, self.score(db, s.hand[a].card, s.hand[a].atk, s.hand[a].hp, tribe))
                .partial_cmp(&(rb, self.score(db, s.hand[b].card, s.hand[b].atk, s.hand[b].hp, tribe)))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        if let Some(h) = best_hand {
            if s.board.len() < BOARD_MAX {
                return Action::Play(h as u8, s.board.len() as u8);
            }
            // 4. full board: sell the weakest if the hand card is better
            let w = worst_board.unwrap();
            if self.kv(db, &s.hand[h]) > self.kv(db, &s.board[w]) {
                return Action::Sell(w as u8);
            }
        }
        // 4b. cast hand spells (best target), then Activate abilities
        if let Some(a) = cast_choice_x(db, s, legal, self.carry) {
            return a;
        }
        if let Some(a) = activate_choice(db, s, legal) {
            return a;
        }
        if let Some(a) = crate::heroes::choice(db, s, legal, true) {
            return a;
        }
        if let Some(a) = crate::timewarp::choice2(db, s, legal, true) {
            return a;
        }
        // 5. Duos: pass a hand card that completes the partner's triple
        if let Some(p) = g.partner(seat) {
            if s.gold >= PASS_COST && g.teams[g.seats[p].team].alive() {
                let ps = &g.seats[p];
                for (i, m) in s.hand.iter().enumerate() {
                    let n = ps.hand.iter().chain(ps.board.iter()).filter(|x| x.card == m.card).count();
                    if !m.golden && n >= 2 && ps.hand.len() < HAND_MAX && has(Action::Pass(i as u8)) {
                        return Action::Pass(i as u8);
                    }
                }
            }
        }
        // 6a. a spell worth more per Gold than a minion (my judgement: 1.3× a 3-Gold minion)
        if s.hand.len() < HAND_MAX {
            let best_minion = s.shop.iter().enumerate()
                .filter(|(_, c)| db.def(**c).ctype == CardType::Minion)
                .map(|(i, &c)| { let d = db.def(c); self.score(db, c, d.atk + s.shop_buff.get(i).map_or(0, |b| b.0), d.hp + s.shop_buff.get(i).map_or(0, |b| b.1), tribe) })
                .fold(0.0, f32::max);
            let spell = s.shop.iter().enumerate()
                .filter(|(i, c)| db.def(**c).ctype == CardType::Spell && has(Action::Buy(*i as u8)))
                .map(|(i, &c)| (i, spell_value(db, s, c) * BUY_COST as f32 / db.def(c).cost.max(1) as f32))
                .max_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((i, v)) = spell {
                if v > 1.3 * best_minion.max(4.0) {
                    return Action::Buy(i as u8);
                }
            }
        }
        // 6. buy the best shop minion (triple pieces count extra)
        if s.gold >= BUY_COST && s.hand.len() < HAND_MAX && s.shop.iter().any(|&c| db.def(c).ctype == CardType::Minion) {
            let held = |c: CardId| s.hand.iter().chain(s.board.iter()).filter(|m| m.card == c).count();
            let (i, v) = s.shop.iter().enumerate().filter(|(_, c)| db.def(**c).ctype == CardType::Minion).map(|(i, &c)| {
                let d = db.def(c);
                let bonus = match held(c) { 0 => 0.0, 1 => 3.0, _ => 20.0 };
                (i, self.score(db, c, d.atk + s.shop_buff.get(i).map_or(0, |b| b.0), d.hp + s.shop_buff.get(i).map_or(0, |b| b.1), tribe) + bonus)
            }).max_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
            let room = s.board.len() + s.hand.len() < BOARD_MAX;
            let upgrade = worst_board.map(|w| v > self.kv(db, &s.board[w]) + 1.0).unwrap_or(true);
            let feed = self.feed && s.gold >= BUY_COST + PASS_COST && partner_alive;
            if room || upgrade || feed {
                return Action::Buy(i as u8);
            }
        }
        // 6c. carry: a full board puts the Gold into spells
        if self.carry && s.board.len() >= BOARD_MAX && s.hand.len() < HAND_MAX {
            let spell = s.shop.iter().enumerate()
                .filter(|(i, c)| db.def(**c).ctype == CardType::Spell && has(Action::Buy(*i as u8)))
                .map(|(i, &c)| (i, spell_value(db, s, c)))
                .filter(|x| x.1 > 0.0)
                .max_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((i, _)) = spell {
                return Action::Buy(i as u8);
            }
        }
        // 6b. a paid hero power with the Gold no buy used
        if let Some(a) = crate::heroes::choice(db, s, legal, false) {
            return a;
        }
        if let Some(a) = crate::timewarp::choice2(db, s, legal, false) {
            return a;
        }
        // 7. refresh while a buy stays affordable afterwards
        if self.refresh && s.gold >= BUY_COST + REFRESH_COST && has(Action::Refresh) {
            return Action::Refresh;
        }
        // 8. freeze a strong shop we can't afford yet
        if !s.frozen && s.gold < BUY_COST {
            let best = s.shop.iter().filter(|&&c| db.def(c).ctype == CardType::Minion)
                .map(|&c| { let d = db.def(c); value(db, c, d.atk, d.hp) }).fold(0.0, f32::max);
            let weakest = worst_board.map(|w| self.kv(db, &s.board[w])).unwrap_or(0.0);
            if best > weakest + 4.0 && s.tier >= 2 {
                return Action::Freeze;
            }
        }
        // 8a. carry: the held eat spells now (Refresh first when the shop is eaten out)
        if self.carry && s.hand.iter().any(|m| is_eat(db.def(m.card).spell)) {
            let food = s.shop.iter().filter(|&&c| db.def(c).ctype == CardType::Minion).count();
            if food < 2 && s.gold >= REFRESH_COST && has(Action::Refresh) {
                return Action::Refresh;
            }
            if let Some(a) = cast_choice_x(db, s, legal, false) {
                return a;
            }
        }
        // 8b. leftover Gold: tier up, else refresh while a buy stays affordable
        if self.spend {
            if has(Action::TierUp) {
                return Action::TierUp;
            }
            if s.gold >= BUY_COST + REFRESH_COST && has(Action::Refresh) {
                return Action::Refresh;
            }
        }
        // 9. feed: pass the best leftover hand card
        if self.feed && partner_alive {
            let best = (0..s.hand.len()).filter(|&i| has(Action::Pass(i as u8)) && !is_spell(&s.hand[i]))
                .max_by(|&a, &b| mval(db, &s.hand[a]).total_cmp(&mval(db, &s.hand[b])));
            if let Some(i) = best {
                return Action::Pass(i as u8);
            }
        }
        // 10. board order
        if self.order != Order::Keep && s.board.len() > 1 {
            let mut want: Vec<usize> = (0..s.board.len()).collect();
            want.sort_by(|&a, &b| {
                let (va, vb) = (mval(db, &s.board[a]), mval(db, &s.board[b]));
                let c = if self.order == Order::StrongFirst { vb.total_cmp(&va) } else { va.total_cmp(&vb) };
                c.then(s.board[a].eid.cmp(&s.board[b].eid))
            });
            if let Some(i) = (0..want.len()).find(|&i| want[i] != i) {
                let a = Action::Move(want[i] as u8, i as u8);
                if has(a) {
                    return a;
                }
            }
        }
        Action::EndTurn
    }
}

/// A scripted spell cast: the first castable hand spell worth casting, on its best target
/// (buffs on the strongest minion; Robust Evolution / Perfect Vision on the weakest).
pub fn cast_choice(db: &CardDb, s: &crate::shop::Seat, legal: &[Action]) -> Option<Action> {
    cast_choice_x(db, s, legal, false)
}

/// `cast_choice`, optionally holding the eat spells back (`CurveBot.carry`).
pub fn cast_choice_x(db: &CardDb, s: &crate::shop::Seat, legal: &[Action], hold_eat: bool) -> Option<Action> {
    use crate::spells::{aim, Aim, Sp};
    for h in 0..s.hand.len() {
        let card = s.hand[h].card;
        let d = db.def(card);
        if d.ctype != CardType::Spell || (hold_eat && is_eat(d.spell)) {
            continue;
        }
        let ts: Vec<u8> = legal.iter().filter_map(|a| match a {
            Action::Play(x, t) if *x as usize == h => Some(*t),
            _ => None,
        }).collect();
        if ts.is_empty() {
            continue;
        }
        // discovers and cards need hand room (the spell itself frees one slot)
        let t = match aim(d.spell) {
            Aim::Nothing | Aim::Modes(_) => ts[0],
            Aim::Shop => *ts.iter().max_by_key(|&&t| { let c = s.shop[t as usize]; db.def(c).atk + db.def(c).hp })?,
            Aim::BoardOrAll => if s.board.len() >= 3 && ts.contains(&(crate::shop::BOARD_MAX as u8)) {
                crate::shop::BOARD_MAX as u8
            } else {
                *ts.iter().filter(|&&t| (t as usize) < s.board.len())
                    .max_by(|&&a, &&b| mval(db, &s.board[a as usize]).total_cmp(&mval(db, &s.board[b as usize])))
                    .unwrap_or(&ts[0])
            },
            Aim::Board(_) => {
                let weakest = matches!(d.spell, Sp::RobustEvolution | Sp::PerfectVision | Sp::PortalCrystal);
                let key = |t: &u8| mval(db, &s.board[*t as usize]);
                if weakest {
                    *ts.iter().min_by(|a, b| key(a).total_cmp(&key(b)))?
                } else {
                    *ts.iter().max_by(|a, b| key(a).total_cmp(&key(b)))?
                }
            }
        };
        if d.spell == Sp::PortalFountain || d.spell == Sp::PortalCrystal {
            // passing: only for a teammate's triple (not judged here); keep for the feed rule
            continue;
        }
        return Some(Action::Play(h as u8, t));
    }
    None
}

/// Scripted Activate use: Scaretaker on the strongest other Undead; Graveyard Skulker on
/// a token or the weakest Undead when the Gold buys a minion.
pub fn activate_choice(db: &CardDb, s: &crate::shop::Seat, legal: &[Action]) -> Option<Action> {
    use crate::shopfx::Sfx;
    let mut best: Option<(f32, Action)> = None;
    for &a in legal {
        let Action::Activate(i, j) = a else { continue };
        let src = &s.board[i as usize];
        let sfx = db.def(src.card).sfx;
        if matches!(sfx, Sfx::MangledBandit | Sfx::BrainRotter | Sfx::AbyssalEnvoy | Sfx::MindbendingRecruiter
            | Sfx::ShamblingShadowfiend | Sfx::FacelessNecromancer) {
            // discards (j: hand index): what comes back minus what the card was worth
            let worth = |x: &crate::Minion| -> f32 {
                if x.card == db.id("BG36_305") {
                    -((x.sd[0] + x.sd[1]) as f32) * (s.board.len() as f32 + 1.0)
                } else if db.def(x.card).spell == crate::spells::Sp::Lockbox { 8.0 }
                else if db.def(x.card).ctype == CardType::Spell { 6.0 } else { mval(db, x) }
            };
            let x = &s.hand[j as usize];
            let gain = match sfx {
                Sfx::MangledBandit => src.sd[0] as f32 * (2 + s.fx.gem_atk + s.fx.gem_hp) as f32,
                Sfx::BrainRotter => if s.fx.god != 0 { (src.sd[0] + src.sd[1]) as f32 * 0.5 - 5.0 } else { -5.0 },
                Sfx::AbyssalEnvoy => 6.0 * gold_k(src),
                Sfx::MindbendingRecruiter => 4.0 + 2.5 * s.tier as f32,
                Sfx::ShamblingShadowfiend => {
                    let j = j as usize;
                    let near: f32 = [j.wrapping_sub(1), j + 1].iter().filter_map(|&k| s.hand.get(k)).map(|y| 2.5 * gold_k(src) - worth(y)).sum();
                    2.5 * gold_k(src) + near
                }
                _ => if s.board.iter().any(|m| db.def(m.card).races & crate::cards::race::ABERRATION != 0) { 3.0 } else { -1.0 },
            };
            let v = gain - worth(x);
            if v > 0.0 && best.map(|(b, _)| v > b).unwrap_or(true) {
                best = Some((v, a));
            }
            continue;
        }
        if let Sfx::Tw(_) = sfx {
            let v = crate::twfx::activate_value(db, s, i as usize, j as usize);
            if v > 0.0 && best.map(|(b, _)| v > b).unwrap_or(true) {
                best = Some((v, a));
            }
            continue;
        }
        if db.def(src.card).sfx == Sfx::Squirky {
            // +3/+3 (golden +6/+6) on a spell for 2 Gold: about 2.5 stats per Gold
            let v = (src.sd[0] + src.sd[1]) as f32 / 2.5 - 2.0 + 0.5;
            if v > 0.0 && best.map(|(b, _)| v > b).unwrap_or(true) {
                best = Some((v, a));
            }
            continue;
        }
        if sfx == Sfx::DecoyConjurer {
            // the Tavern's highest-Attack minion for {0} Gold instead of 3
            let v = 3.0 * gold_k(src) - src.sd[0] as f32 + 0.5;
            if v > 0.0 && best.map(|(b, _)| v > b).unwrap_or(true) {
                best = Some((v, a));
            }
            continue;
        }
        let tgt = &s.board[j as usize];
        let v = match db.def(src.card).sfx {
            // free Bonus Keywords for the next combat, on the strongest minion
            Sfx::TempleKeeper => 2.0 + mval(db, tgt) * 0.01,
            Sfx::Scaretaker => 3.0 + mval(db, tgt) * 0.01,
            // a copied Deathrattle for the next combat, for 2 Gold
            Sfx::CunningChameleon => 4.0,
            // the whole Tavern cheaper, for 1 Gold (worth it when buying 2+ cards)
            // Blood Gems for 1 Gold, on the strongest minion
            Sfx::DauntlessAdventurer => 3.0 + mval(db, tgt) * 0.01,
            Sfx::CrookedBanker => s.shop.len() as f32 * src.sd[1] as f32 * 0.6 - 1.0,
            // Dragonstorm on the Dragons, for 2 Gold
            Sfx::ScaledSovereign => {
                let n = s.board.iter().filter(|m| db.def(m.card).races & crate::cards::race::DRAGON != 0).count();
                n as f32 * 1.0
            }
            // one more end of turn for 1 Gold: worth it on a scaling minion
            Sfx::EfficientEngineer => 2.5 + mval(db, tgt) * 0.01,
            Sfx::Skulker => {
                let worth = mval(db, tgt);
                let gold = src.sd[1] as f32 * 2.5;
                if worth < gold || (db.def(tgt.card).kw & kw::DEATHRATTLE != 0 && worth < gold * 2.0) { gold - worth * 0.5 } else { -1.0 }
            }
            _ => -1.0,
        };
        if v > 0.0 && best.map(|(b, _)| v > b).unwrap_or(true) {
            best = Some((v, a));
        }
    }
    best.map(|(_, a)| a)
}

fn gold_k(m: &crate::Minion) -> f32 {
    if m.golden { 2.0 } else { 1.0 }
}
