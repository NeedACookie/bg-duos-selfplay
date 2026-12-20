//! A whole lobby: solo (8 teams of 1) or Duos (4 teams of 2).
//!
//! Each turn every living seat recruits (a bot picks shop actions), then teams are paired
//! and fight. Rules (docs/coach/rules.md, measured where noted):
//! - Team health 30 (Duos: one pool per team; Patchwerk +30) plus the heroes' armor (see
//!   `heroes`). A team is out at 0 or less; teams out in the same round are placed by health.
//! - Damage: the winning warband's tier + its survivors' tiers. Duos: if the winner's partner
//!   never fought, the partner's minions join the final hit, filling up to 7 (measured, 5 of
//!   6 cases); capped at 15 until two teams remain (measured from logs).
//! - Duos fight order: one warband per team fights first; if it dies the partner's warband
//!   takes over against the surviving enemy warband, which keeps its attack pointer
//!   (measured). The first fighter switches with 75% chance and never fights first 3 times
//!   in a row (wiki/toyop).
//! - Pairing: Duos cycles through the 3 pairings of 4 teams (fixed cycle A→B→C); solo pairs
//!   at random, avoiding last turn's opponent when possible. With an odd number of teams,
//!   one fights the ghost of the most recently eliminated team (its last boards; a ghost
//!   takes no damage).

use crate::cards::CardDb;
use crate::cards::{race, CardId};
use crate::combat::{Combat, Gains, Outcome, Side, TribeBonus};
use crate::minion::Minion;
use crate::rng::Rng;
use crate::shop::{Action, Pool, Seat, ShopCtx, LOBBY_TRIBES};
use crate::shopfx::{self, ToPartner};

pub const START_HEALTH: i32 = 30;
pub const DUOS_CAP: i32 = 15;
/// Safety valve: actions a seat may take in one turn before it is forced to end.
pub const MAX_ACTIONS: u32 = 60;
pub const MAX_TURNS: u32 = 60;

/// Who chooses a seat's actions.
pub trait Bot {
    /// Pick one of `legal` (never empty) for `seat`.
    fn act(&mut self, g: &Game, seat: usize, legal: &[Action]) -> Action;
    /// Called once `seat`'s recruit turn is over (after its EndTurn), with the real state.
    fn turn_done(&mut self, _g: &Game, _seat: usize) {}
}

#[derive(Clone)]
pub struct Team {
    pub seats: Vec<usize>,
    pub health: i32,
    pub armor: i32,
    /// 0 while alive; final place (1 = best) once out or at the end.
    pub place: u8,
    /// Duos: which seat (index into `seats`) fights first, and how many times in a row.
    pub first: usize,
    pub first_streak: u32,
    pub last_opponent: Option<usize>,
    /// What this team saw of each other team (by team index): the warbands it last fought.
    /// The honest value features use these instead of the opponents' current boards.
    pub seen: Vec<Option<std::sync::Arc<Seen>>>,
}

/// Another team's warbands as seen in a combat on `turn`.
#[derive(Clone)]
pub struct Seen {
    pub turn: u32,
    pub warbands: Vec<Warband>,
}

impl Team {
    pub fn alive(&self) -> bool { self.place == 0 }
}

/// One seat's board as it goes into combat. `board` already includes the "this game"
/// tribe bonuses (as the client's boards do); `bonus` applies to minions summoned later.
#[derive(Clone, Debug)]
pub struct Warband {
    pub board: Vec<Minion>,
    pub tier: u8,
    pub bonus: TribeBonus,
    /// Start of Combat Tavern spells cast this turn.
    pub soc: Vec<CardId>,
    /// Minions in the hand (Choral Mrrrglr, Diremuck Forager, Flighty Scout, ...).
    pub hand: Vec<Minion>,
    /// The seat's sleeping Deity.
    pub deity: Option<crate::combat::Deity>,
    /// The hero power, if it acts in this combat.
    pub hero_power: Option<crate::combat::HeroPower>,
    pub hero_power2: Option<crate::combat::HeroPower>,
    /// The teammate's board (Duos; Sandy, Flobbidinous Floop).
    pub mate: Vec<Minion>,
    /// Akazamzarak's Secrets.
    pub secrets: Vec<crate::effects::Secret>,
    /// Quest Rewards that act in combat.
    pub rewards: Vec<crate::quests::Rw>,
    /// Trinkets that act in combat: (behaviour, A, H).
    pub tk: Vec<(crate::trinkets::Tk, i32, i32)>,
}

impl Warband {
    /// Without "this game" bonuses (tests, simple callers).
    pub fn plain(board: Vec<Minion>, tier: u8) -> Self {
        Warband { board, tier, bonus: TribeBonus::default(), soc: Vec::new(), hand: Vec::new(), deity: None, hero_power: None, hero_power2: None, mate: Vec::new(), secrets: Vec::new(), rewards: Vec::new(), tk: Vec::new() }
    }

    pub fn of(db: &CardDb, s: &Seat) -> Self {
        let bonus = TribeBonus {
            undead_atk: s.fx.undead_atk, beast_atk: s.fx.beast_atk, beast_hp: s.fx.beast_hp,
            automatons: s.fx.automatons, spell_atk: s.fx.spell_atk, spell_hp: s.fx.spell_hp,
            gem_atk: s.fx.gem_atk, gem_hp: s.fx.gem_hp,
            ..TribeBonus::default()
        };
        let mut board = s.board.clone();
        crate::quests::warband(db, s, &mut board);
        crate::trinkets::warband(db, s, &mut board);
        for m in board.iter_mut() {
            crate::darkgift::combat_bonus(s, m);
            let d = db.def(m.card);
            if d.races & race::UNDEAD != 0 {
                m.atk += bonus.undead_atk;
            }
            if d.races & race::BEAST != 0 {
                m.buff(bonus.beast_atk, bonus.beast_hp);
            }
            if d.fx == crate::effects::Fx::SanlaynScribe {
                let k = if m.golden { 8 } else { 4 } * s.fx.scribes;
                m.buff(k, k);
            }
            // Transport Reactor (own or magnetized; assumption: the host keeps scaling)
            if s.fx.team_passes > 0 {
                let reactors: Vec<CardId> = std::iter::once(m.card)
                    .chain(m.attached.iter().filter_map(|a| match a { crate::minion::Attached::Magnet { card, .. } => Some(*card), _ => None }))
                    .filter(|&c| db.def(c).sfx == crate::shopfx::Sfx::TransportReactor).collect();
                for c in reactors {
                    let r = db.def(c);
                    m.buff(r.num(1) * s.fx.team_passes, r.num(2) * s.fx.team_passes);
                }
            }
        }
        let hand = s.hand.iter().filter(|m| db.def(m.card).ctype == crate::cards::CardType::Minion).cloned().collect();
        let deity = (s.fx.god != 0).then(|| crate::combat::Deity {
            god: s.fx.god, left: db.def(s.fx.god).num(0).max(1), atk: s.fx.deity.0, hp: s.fx.deity.1, awake: false,
        });
        let hero_power = crate::heroes::combat_power(db, s);
        let hero_power2 = crate::timewarp::as_hero2(s).and_then(|t| crate::heroes::combat_power(db, &t));
        let secrets = s.hero.secrets.iter().chain(s.hero2.iter().flat_map(|h| h.secrets.iter())).copied().collect();
        Warband { board, tier: s.tier, bonus, soc: s.soc_spells.clone(), hand, deity, hero_power, hero_power2, mate: Vec::new(), secrets, rewards: crate::quests::combat_rewards(s), tk: crate::trinkets::combat_trinkets(db, s) }
    }

    pub fn side(&self) -> Side {
        let mut s = Side::new(self.board.clone(), self.tier);
        s.bonus = self.bonus;
        s.soc_spells = self.soc.clone();
        s.hand = self.hand.clone();
        s.deity = self.deity;
        s.hero_power = self.hero_power.clone();
        s.hero_power2 = self.hero_power2.clone();
        s.mate = self.mate.clone();
        s.secrets = self.secrets.clone();
        s.rewards = self.rewards.clone();
        s.tk = self.tk.clone();
        s
    }
}

/// A defeated team's last warbands (for ghost fights).
#[derive(Clone)]
pub struct Ghost {
    pub warbands: Vec<Warband>,
}

/// One combat for the records.
#[derive(Clone, Debug)]
pub struct CombatLog {
    pub turn: u32,
    pub teams: [usize; 2],
    /// Winner team (None = tie), damage dealt to the loser.
    pub winner: Option<usize>,
    pub damage: i32,
    pub ghost: bool,
    /// Teams alive when the combat started.
    pub alive: usize,
}

#[derive(Clone)]
pub struct Game<'a> {
    pub db: &'a CardDb,
    pub duos: bool,
    pub pool: Pool,
    pub seats: Vec<Seat>,
    pub teams: Vec<Team>,
    pub turn: u32,
    pub rng: Rng,
    pub eid: u32,
    pub ghost: Option<Ghost>,
    pub log: Vec<CombatLog>,
    /// Duos pairing cycle position.
    cycle: usize,
}

impl<'a> Game<'a> {
    /// `duos`: 4 teams × 2 seats; otherwise 8 × 1. Five random tribes per lobby (measured).
    pub fn new(db: &'a CardDb, duos: bool, seed: u64) -> Self {
        let mut rng = Rng::new(seed);
        let mut tribes = LOBBY_TRIBES;
        rng.shuffle(&mut tribes);
        let mask = tribes[..5].iter().fold(0u16, |m, t| m | t);
        let picks = crate::heroes::deal(db, &mut rng, duos, mask, 8);
        let (n_teams, per) = if duos { (4, 2) } else { (8, 1) };
        let mut seats = Vec::new();
        let mut teams = Vec::new();
        for t in 0..n_teams {
            let ids: Vec<usize> = (0..per).map(|k| t * per + k).collect();
            for _ in 0..per {
                seats.push(Seat::new(t, duos));
            }
            teams.push(Team {
                seats: ids, health: START_HEALTH, armor: 0, place: 0,
                first: rng.below(per), first_streak: 1, last_opponent: None,
                seen: vec![None; n_teams],
            });
        }
        // Aberration lobbies: one Deity for everyone (measured: the same god for all players,
        // 1/1 at the start; which god is random here)
        if mask & race::ABERRATION != 0 {
            let gods = ["BGFYM_000", "BGFYM_009", "BGFYM_011"];
            let god = db.id(gods[rng.below(3)]);
            for s in seats.iter_mut() {
                s.fx.god = god;
                s.fx.deity = (1, 1);
            }
        }
        let mut g = Game {
            db, duos, pool: Pool::new(db, duos, mask), seats, teams, turn: 0, rng,
            eid: 0, ghost: None, log: Vec::new(), cycle: 0,
        };
        g.set_heroes(&picks);
        g
    }

    /// Every team sees every other team's current warbands now (for states built from
    /// real games, whose other boards are already the last seen ones, aged).
    pub fn see_all_now(&mut self) {
        let wbs: Vec<Vec<Warband>> = self.teams.iter()
            .map(|t| t.seats.iter().map(|&s| Warband::of(self.db, &self.seats[s])).collect()).collect();
        for t in 0..self.teams.len() {
            for o in 0..self.teams.len() {
                if o != t {
                    self.teams[t].seen[o] = Some(std::sync::Arc::new(Seen { turn: self.turn, warbands: wbs[o].clone() }));
                }
            }
        }
    }

    /// Give each seat its hero (`picks[seat]`; 0 = none): health and armor of its team.
    pub fn set_heroes(&mut self, picks: &[CardId]) {
        let db = self.db;
        let duos = self.duos;
        for t in self.teams.iter_mut() {
            t.health = START_HEALTH;
            t.armor = 0;
        }
        for s in 0..self.seats.len() {
            let h = picks.get(s).copied().unwrap_or(0);
            let (mut ctx, seats) = self.ctx();
            for m in seats[s].board.drain(..) {
                ctx.pool.put_back(db, m.card);
            }
            if h != 0 {
                ctx.set_hero(&mut seats[s], h);
            } else {
                seats[s].hero = crate::heroes::HeroState::default();
            }
            let t = self.seats[s].team;
            self.teams[t].health += crate::heroes::health_bonus(db, h);
            self.teams[t].armor += crate::heroes::armor(db, h, duos);
        }
        // The Nameless One: Start of Game, copy the teammate's Hero Power
        for s in 0..self.seats.len() {
            if self.seats[s].hero.hp != crate::heroes::Hp::Nameless {
                continue;
            }
            let Some(p) = self.partner(s) else { continue };
            let power = self.seats[p].hero.power;
            if power == 0 || self.seats[p].hero.hp == crate::heroes::Hp::Nameless {
                continue;
            }
            let (mut ctx, seats) = self.ctx();
            let hero = seats[s].hero.hero;
            seats[s].hero = crate::heroes::HeroState::with_power(db, hero, power);
            ctx.hero_given(&mut seats[s]);
        }
    }

    /// Mr. Bigglesworth: after another hero dies, the best of 3 random minions from their
    /// warband (with its enchantments); a Tavern Coin when they had none.
    fn bigglesworth(&mut self, dead: &[usize]) {
        use crate::heroes::Hp;
        let biggs: Vec<usize> = (0..self.seats.len()).filter(|&s| {
            let st = &self.seats[s];
            self.teams[st.team].alive() && !dead.contains(&st.team)
                && (st.hero.hp == Hp::Bigglesworth || st.hero2.as_ref().map(|h| h.hp == Hp::Bigglesworth).unwrap_or(false))
        }).collect();
        for &b in &biggs {
            for &t in dead {
                for ds in self.teams[t].seats.clone() {
                    if self.seats[b].hand.len() >= crate::shop::HAND_MAX {
                        continue;
                    }
                    let n = self.seats[ds].board.len();
                    if n == 0 {
                        let (mut ctx, seats) = self.ctx();
                        ctx.get_fresh(&mut seats[b], "BG28_810");
                        continue;
                    }
                    let mut idx: Vec<usize> = (0..n).collect();
                    self.rng.shuffle(&mut idx);
                    idx.truncate(3);
                    let Some(&k) = idx.iter().max_by_key(|&&k| { let m = &self.seats[ds].board[k]; m.atk + m.hp }) else { continue };
                    let m = self.seats[ds].board.remove(k);
                    self.seats[b].hand.push(m);
                }
            }
        }
    }

    pub fn alive_teams(&self) -> Vec<usize> {
        (0..self.teams.len()).filter(|&t| self.teams[t].alive()).collect()
    }

    pub fn over(&self) -> bool {
        self.alive_teams().len() <= 1
    }

    /// The teammate of `seat` (Duos), if any.
    pub fn partner(&self, seat: usize) -> Option<usize> {
        let t = &self.teams[self.seats[seat].team];
        t.seats.iter().copied().find(|&s| s != seat)
    }

    fn ctx(&mut self) -> (ShopCtx<'_>, &mut Vec<Seat>) {
        (
            ShopCtx::new(self.db, &mut self.pool, &mut self.rng, &mut self.eid, self.duos),
            &mut self.seats,
        )
    }

    /// Legal actions for `seat` right now.
    pub fn legal(&mut self, seat: usize, out: &mut Vec<Action>) {
        let can_pass = self.duos && self.partner(seat).is_some();
        let (ctx, seats) = self.ctx();
        ctx.legal(&seats[seat], can_pass, out);
    }

    /// Apply a (legal) action for `seat`; effects on the teammate are delivered.
    pub fn apply(&mut self, seat: usize, a: Action) {
        let (mut ctx, seats) = self.ctx();
        let ev = ctx.apply(&mut seats[seat], a);
        self.deliver(seat, ev);
    }

    /// Deliver `seat`'s effects on its teammate (passes, cards, gold, Attack).
    fn deliver(&mut self, seat: usize, ev: Vec<ToPartner>) {
        if ev.is_empty() {
            return;
        }
        let partner = self.partner(seat).filter(|&p| self.teams[self.seats[p].team].alive());
        let db = self.db;
        let (mut ctx, seats) = self.ctx();
        for e in ev {
            match (e, partner) {
                (ToPartner::Pass(mut m), Some(p)) => {
                    shopfx::on_passed(db, &mut m);
                    ctx.receive(&mut seats[p], m);
                    shopfx::team_passed(db, &mut seats[seat], ctx.rng);
                    shopfx::team_passed(db, &mut seats[p], ctx.rng);
                }
                (ToPartner::Card(m), Some(p)) => ctx.receive(&mut seats[p], m),
                (ToPartner::Pass(m) | ToPartner::Card(m), None) => ctx.pool.put_back(db, m.card),
                (ToPartner::Gold(n), Some(p)) => seats[p].bank += n,
                (ToPartner::Refreshes(n), Some(p)) => seats[p].fx.free_refreshes += n,
                (ToPartner::TavernBuff(a, h), Some(p)) => shopfx::tavern_bonus(db, &mut seats[p], a, h),
                (ToPartner::Sold(a, h), Some(p)) => shopfx::partner_sold(db, &mut seats[p], a, h),
                (ToPartner::MaxGold(n), Some(p)) => seats[p].fx.extra_gold += n,
                (ToPartner::Orcestra, Some(p)) => seats[p].fx.orcestras += 1,
                (ToPartner::Deity(a, h), Some(p)) => {
                    seats[p].fx.deity.0 += a;
                    seats[p].fx.deity.1 += h;
                }
                (ToPartner::Gems(n, a, h), Some(p)) => {
                    for m in seats[p].board.iter_mut() {
                        m.buff(n * a, n * h);
                    }
                }
                (ToPartner::Shield(n), Some(p)) => {
                    for _ in 0..n {
                        let cand: Vec<usize> = (0..seats[p].board.len())
                            .filter(|&i| !seats[p].board[i].has(crate::cards::kw::DIVINE_SHIELD)).collect();
                        let Some(&i) = ctx.rng.pick(&cand) else { break };
                        seats[p].board[i].kw |= crate::cards::kw::DIVINE_SHIELD;
                    }
                }
                (ToPartner::Atk(n), Some(p)) => {
                    for x in seats[p].board.iter_mut() {
                        x.atk += n;
                    }
                }
                _ => {}
            }
        }
    }

    /// Play one full turn: every living seat recruits (interleaved, see `recruit_seats`),
    /// then the combats. `bots[seat]` chooses for each seat.
    pub fn play_turn(&mut self, bots: &mut [Box<dyn Bot>]) {
        let living = self.begin_turn();
        let mut legal = Vec::new();
        let mut bs: Vec<&mut (dyn Bot + 'static)> = bots.iter_mut().map(|b| b.as_mut()).collect();
        self.recruit_seats(&living, &mut bs, &mut legal);
        self.end_turn();
    }

    /// Start a turn: gold, shops, start-of-turn effects. Returns the living seats in the
    /// order they recruit.
    pub fn begin_turn(&mut self) -> Vec<usize> {
        self.turn += 1;
        let turn = self.turn;
        let living: Vec<usize> = (0..self.seats.len()).filter(|&s| self.teams[self.seats[s].team].alive()).collect();
        for &s in &living {
            let (mut ctx, seats) = self.ctx();
            let ev = ctx.start_turn(&mut seats[s], turn);
            self.deliver(s, ev);
        }
        // King Mukla: everyone else gets a Banana
        let muklas = living.iter().filter(|&&s| self.seats[s].hero.hp == crate::heroes::Hp::Mukla).count();
        for _ in 0..muklas {
            for &s in &living {
                if self.seats[s].hero.hp != crate::heroes::Hp::Mukla {
                    let (mut ctx, seats) = self.ctx();
                    ctx.get_fresh(&mut seats[s], "BG28_897");
                }
            }
        }
        living
    }

    /// Seats that still have to recruit this turn (in order).
    pub fn waiting_seats(&self) -> Vec<usize> {
        (0..self.seats.len()).filter(|&s| self.teams[self.seats[s].team].alive() && !self.seats[s].done).collect()
    }

    /// Let `bot` play seat `s`'s recruit phase until it ends its turn (the other seats
    /// don't act meanwhile; planning copies and tests use this).
    pub fn recruit(&mut self, s: usize, bot: &mut dyn Bot, legal: &mut Vec<Action>) {
        if self.seats[s].done {
            bot.turn_done(self, s);
            return;
        }
        while self.recruit_step(s, bot, legal) {}
    }

    /// One action of seat `s`'s recruit phase. Returns false once its turn is over (then
    /// `bot.turn_done` has been called), or if it already was.
    pub fn recruit_step(&mut self, s: usize, bot: &mut dyn Bot, legal: &mut Vec<Action>) -> bool {
        if self.seats[s].done {
            return false;
        }
        let seat = &mut self.seats[s];
        seat.gold += std::mem::take(&mut seat.bank);
        if self.seats[s].actions >= MAX_ACTIONS && self.seats[s].discover.is_empty() {
            self.apply(s, Action::EndTurn);
        } else {
            self.legal(s, legal);
            let a = bot.act(self, s, legal);
            debug_assert!(legal.contains(&a), "illegal action {a:?}");
            self.apply(s, if legal.contains(&a) { a } else { Action::EndTurn });
        }
        if self.seats[s].done {
            bot.turn_done(self, s);
            return false;
        }
        true
    }

    /// The recruit phase of `seats` (`bots` indexed by seat number), interleaved: one
    /// action per seat in turn, the starting seat rotating each turn, until all have ended
    /// their turns. In the real game everyone shops at the same time, so a Pass can be used
    /// by the teammate in the same turn in either direction; recruiting one seat after the
    /// other would let only the later seat use it (and give earlier seats the first pick of
    /// the shared pool).
    pub fn recruit_seats<'b>(&mut self, seats: &[usize], bots: &mut [&mut (dyn Bot + 'b)], legal: &mut Vec<Action>) {
        let n = seats.len();
        if n == 0 {
            return;
        }
        let mut active: Vec<bool> = seats.iter().map(|_| true).collect();
        for (i, &s) in seats.iter().enumerate() {
            if self.seats[s].done {
                bots[s].turn_done(self, s);
                active[i] = false;
            }
        }
        let start = self.turn as usize % n;
        while active.iter().any(|&a| a) {
            for k in 0..n {
                let i = (start + k) % n;
                if active[i] {
                    let s = seats[i];
                    active[i] = self.recruit_step(s, &mut *bots[s], legal);
                }
            }
        }
    }

    /// After recruiting: shop self-damage, then the combats.
    pub fn end_turn(&mut self) {
        // self-damage taken in the shop (assumption: it can't take a team below 1)
        for s in 0..self.seats.len() {
            let d = std::mem::take(&mut self.seats[s].fx.hero_dmg);
            if d > 0 && self.teams[self.seats[s].team].alive() {
                let team = &mut self.teams[self.seats[s].team];
                let from_armor = d.min(team.armor);
                team.armor -= from_armor;
                team.health = (team.health - (d - from_armor)).max(1);
            }
            // Armor Stash: "Set your Armor to 5"
            if let Some(a) = self.seats[s].fx.set_armor.take() {
                let t = self.seats[s].team;
                if self.teams[t].alive() {
                    self.teams[t].armor = a;
                }
            }
            let a = std::mem::take(&mut self.seats[s].fx.gain_armor);
            let t = self.seats[s].team;
            if a > 0 && self.teams[t].alive() {
                self.teams[t].armor += a;
            }
        }
        self.combats();
    }

    /// Run until one team is left (or the turn limit). Returns the final places by team.
    pub fn run(&mut self, bots: &mut [Box<dyn Bot>]) -> Vec<u8> {
        while !self.over() && self.turn < MAX_TURNS {
            self.play_turn(bots);
        }
        self.finish();
        self.teams.iter().map(|t| t.place).collect()
    }

    /// Place whoever is still alive (the winner, or several at the turn limit by health).
    pub fn finish(&mut self) {
        let mut alive = self.alive_teams();
        alive.sort_by_key(|&t| std::cmp::Reverse(self.teams[t].health + self.teams[t].armor));
        for (k, t) in alive.into_iter().enumerate() {
            self.teams[t].place = (k + 1) as u8;
        }
    }

    // ---------------------------------------------------------------- combat

    fn pairings(&mut self) -> (Vec<(usize, usize)>, Option<usize>) {
        let mut alive = self.alive_teams();
        let mut pairs = Vec::new();
        let mut vs_ghost = None;
        if self.duos && alive.len() == 4 {
            // fixed cycle through the 3 pairings
            let m = [[(0, 1), (2, 3)], [(0, 2), (1, 3)], [(0, 3), (1, 2)]][self.cycle % 3];
            self.cycle += 1;
            for (a, b) in m {
                pairs.push((alive[a], alive[b]));
            }
            return (pairs, None);
        }
        if alive.len() % 2 == 1 {
            // the ghost goes to someone who didn't just fight it, rotating
            let k = self.cycle % alive.len();
            self.cycle += 1;
            vs_ghost = Some(alive.remove(k));
        }
        // random pairing, avoiding last turn's opponents where possible
        let mut best = alive.clone();
        for _ in 0..8 {
            self.rng.shuffle(&mut alive);
            let repeats = alive.chunks(2).filter(|p| self.teams[p[0]].last_opponent == Some(p[1])).count();
            best = alive.clone();
            if repeats == 0 {
                break;
            }
        }
        for p in best.chunks(2) {
            pairs.push((p[0], p[1]));
        }
        (pairs, vs_ghost)
    }

    /// Warbands of a team in fight order, with their seats.
    fn warbands(&mut self, t: usize) -> (Vec<Warband>, Vec<usize>) {
        let team = &mut self.teams[t];
        if team.seats.len() == 2 {
            // 75% switch; never first 3 times in a row
            let switch = team.first_streak >= 2 || self.rng.chance(3, 4);
            if switch {
                team.first = 1 - team.first;
                team.first_streak = 1;
            } else {
                team.first_streak += 1;
            }
        }
        let order: Vec<usize> = if team.seats.len() == 2 {
            vec![team.seats[team.first], team.seats[1 - team.first]]
        } else {
            team.seats.clone()
        };
        let mut w: Vec<Warband> = order.iter().map(|&s| Warband::of(self.db, &self.seats[s])).collect();
        if w.len() == 2 {
            w[0].mate = self.seats[order[1]].board.clone();
            w[1].mate = self.seats[order[0]].board.clone();
        }
        (w, order)
    }

    /// After a combat: apply what it did to each fighting seat ("this game" bonuses, cards,
    /// the result for next-turn effects, Crypt Crawler's mission).
    fn apply_gains(&mut self, seats: &[usize], gains: &[Gains], result: i8) {
        for (k, &s) in seats.iter().enumerate() {
            self.seats[s].fx.last_result = result;
            self.seats[s].soc_spells.clear();
            let Some(g) = gains.get(k) else { continue };
            let p = self.partner(s);
            if let Some(p) = p {
                self.seats[p].fx.scribes += g.scribes;
                self.seats[p].fx.free_refreshes += g.partner_refreshes;
                self.seats[p].tier_cost = (self.seats[p].tier_cost - g.tier_disc).max(0);
                self.seats[p].fx.deity.0 += g.partner_deity.0;
                self.seats[p].fx.deity.1 += g.partner_deity.1;
            }
            let (mut ctx, seats_v) = self.ctx();
            let rs = ctx.take_gains(&mut seats_v[s], g);
            if let Some(p) = p {
                for &c in &g.partner_cards {
                    let x = ctx.fresh(c);
                    ctx.receive(&mut seats_v[p], x);
                }
                for r in rs {
                    if let Some(x) = ctx.partner_random(&seats_v[p], r) {
                        ctx.receive(&mut seats_v[p], x);
                    }
                }
            }
        }
    }

    fn combats(&mut self) {
        let alive_n = self.alive_teams().len();
        let two_left = alive_n <= 2;
        let cap = if self.duos && !two_left { Some(DUOS_CAP) } else { None };
        let (pairs, vs_ghost) = self.pairings();
        let mut dealt: Vec<(usize, i32)> = Vec::new();
        for (a, b) in pairs {
            let (wa, sa) = self.warbands(a);
            let (wb, sb) = self.warbands(b);
            let seed = self.rng.next_u64();
            let (out, ga, gb) = team_combat_full(self.db, &wa, &wb, cap, seed);
            // what each side saw (assumption: both of the other team's warbands, as they went
            // into the combat; in the real game a warband that never fought stays unseen)
            self.teams[a].seen[b] = Some(std::sync::Arc::new(Seen { turn: self.turn, warbands: wb.clone() }));
            self.teams[b].seen[a] = Some(std::sync::Arc::new(Seen { turn: self.turn, warbands: wa.clone() }));
            // Tess: the last opponent's warband (plain copies, the first fighter's)
            let plain = |w: &[Warband]| -> Vec<CardId> { w.first().map(|w| w.board.iter().map(|m| self.db.def(m.card).base.unwrap_or(m.card)).collect()).unwrap_or_default() };
            let (pa, pb) = (plain(&wb), plain(&wa));
            for &s in &sa { self.seats[s].hero.last_opp = pa.clone(); }
            for &s in &sb { self.seats[s].hero.last_opp = pb.clone(); }
            // Sylvanas: what died in this combat (both sides)
            let died: Vec<CardId> = ga.iter().chain(gb.iter()).flat_map(|g| g.died.iter().copied()).collect();
            for &s in sa.iter().chain(sb.iter()) { self.seats[s].hero.died = died.clone(); }
            let res = |side: usize| match out { Outcome::Win { side: w, .. } => if w == side { 1 } else { -1 }, Outcome::Tie => 0 };
            self.apply_gains(&sa, &ga, res(0));
            self.apply_gains(&sb, &gb, res(1));
            self.teams[a].last_opponent = Some(b);
            self.teams[b].last_opponent = Some(a);
            let (winner, damage) = match out {
                Outcome::Win { side, damage } => (Some(if side == 0 { a } else { b }), damage),
                Outcome::Tie => (None, 0),
            };
            if let Some(w) = winner {
                dealt.push((if w == a { b } else { a }, damage));
            }
            self.log.push(CombatLog { turn: self.turn, teams: [a, b], winner, damage, ghost: false, alive: alive_n });
        }
        if let (Some(t), Some(g)) = (vs_ghost, self.ghost.clone()) {
            let (wa, sa) = self.warbands(t);
            let seed = self.rng.next_u64();
            let (out, ga, gg) = team_combat_full(self.db, &wa, &g.warbands, cap, seed);
            let died: Vec<CardId> = ga.iter().chain(gg.iter()).flat_map(|g| g.died.iter().copied()).collect();
            for &s in &sa { self.seats[s].hero.died = died.clone(); }
            let r = match out { Outcome::Win { side: 0, .. } => 1, Outcome::Win { .. } => -1, Outcome::Tie => 0 };
            self.apply_gains(&sa, &ga, r);
            let (winner, damage) = match out {
                Outcome::Win { side: 1, damage } => (None, damage), // the ghost won
                Outcome::Win { .. } => (Some(t), 0),
                Outcome::Tie => (None, 0),
            };
            if damage > 0 {
                dealt.push((t, damage));
            }
            self.log.push(CombatLog { turn: self.turn, teams: [t, t], winner, damage, ghost: true, alive: alive_n });
        }
        for &(t, d) in &dealt {
            for &si in &self.teams[t].seats {
                shopfx::hero_damaged(self.db, &mut self.seats[si], d);
            }
        }
        for (t, d) in dealt {
            let team = &mut self.teams[t];
            let from_armor = d.min(team.armor);
            team.armor -= from_armor;
            team.health -= d - from_armor;
        }
        // eliminations: worst health gets the worst place
        let mut dead: Vec<usize> = self.alive_teams().into_iter().filter(|&t| self.teams[t].health <= 0).collect();
        if dead.is_empty() {
            return;
        }
        dead.sort_by_key(|&t| self.teams[t].health);
        let mut place = self.alive_teams().len() as u8;
        for &t in &dead {
            self.teams[t].place = place;
            place -= 1;
        }
        // the most recently eliminated team (best of this round) leaves the ghost
        let last = *dead.last().unwrap();
        let ws = self.teams[last].seats.iter().map(|&s| Warband::of(self.db, &self.seats[s])).collect();
        self.ghost = Some(Ghost { warbands: ws });
        // Mr. Bigglesworth: a minion from each eliminated warband
        self.bigglesworth(&dead);
        // their cards go back to the pool
        for &t in &dead {
            for s in self.teams[t].seats.clone() {
                let seat = &mut self.seats[s];
                seat.shop_buff.clear();
                seat.shop_disc.clear();
                seat.pending.clear();
                seat.soc_spells.clear();
                let cards: Vec<_> = seat.shop.drain(..)
                    .chain(seat.hand.drain(..).map(|m| m.card))
                    .chain(seat.board.drain(..).map(|m| m.card))
                    .chain(seat.queue.drain(..).map(|m| m.card))
                    .chain(seat.discover.drain(..))
                    .collect();
                for c in cards {
                    self.pool.put_back(self.db, c);
                }
                seat.rewards.clear();
                seat.bank = 0;
            }
        }
    }

    /// Check the game's invariants; Err describes the first broken one.
    pub fn check(&self) -> Result<(), String> {
        // pool conservation: pool + everything held == initial, per base minion
        let mut held = vec![0u32; self.pool.counts.len()];
        let mut add = |card| {
            let (b, n) = crate::shop::copies_of(self.db, card);
            if self.pool.initial[b as usize] > 0 {
                held[b as usize] += n;
            }
        };
        for s in &self.seats {
            for &c in s.shop.iter().chain(s.discover.iter()) { add(c); }
            for m in s.hand.iter().chain(s.board.iter()).chain(s.queue.iter()) { add(m.card); }
        }
        // generated copies (Mirror Monster, Golden Touch, "get a ..." effects) are held on
        // top of the pool, and returning them can't overfill it
        for (i, &init) in self.pool.initial.iter().enumerate() {
            if init > 0 && (self.pool.counts[i] > init || self.pool.counts[i] + held[i] < init) {
                return Err(format!("pool: {} has {} in pool + {} held vs {}", self.db.defs[i].id, self.pool.counts[i], held[i], init));
            }
        }
        for (k, s) in self.seats.iter().enumerate() {
            if s.shop.len() != s.shop_buff.len() { return Err(format!("seat {k}: shop buffs out of step")); }
        }
        for (k, s) in self.seats.iter().enumerate() {
            if s.gold < 0 || s.gold > 100 { return Err(format!("seat {k}: gold {}", s.gold)); }
            if s.board.len() > crate::shop::BOARD_MAX { return Err(format!("seat {k}: board {}", s.board.len())); }
            if s.hand.len() > crate::shop::HAND_MAX { return Err(format!("seat {k}: hand {} (power {}, hand {:?})", s.hand.len(), self.db.def(s.hero.power).id,
                s.hand.iter().map(|m| self.db.def(m.card).id.as_str()).collect::<Vec<_>>())); }
            if !(1..=6).contains(&s.tier) { return Err(format!("seat {k}: tier {}", s.tier)); }
            if s.tier_cost < 0 { return Err(format!("seat {k}: tier cost {}", s.tier_cost)); }
        }
        for (k, t) in self.teams.iter().enumerate() {
            if t.alive() && t.health <= 0 { return Err(format!("team {k} alive at {} health", t.health)); }
            if t.health > START_HEALTH * 3 || t.armor < 0 { return Err(format!("team {k}: health {} armor {}", t.health, t.armor)); }
        }
        Ok(())
    }
}

/// Team against team. Each team is its warbands in fight order (solo: one). When a
/// warband dies the next one takes over; the surviving enemy keeps its attack pointer.
/// Side 0 = team `a`. Damage: winner tier + survivors' tiers (+ the unused partner's
/// minions joining up to 7), capped.
pub fn team_combat(db: &CardDb, a: &[Warband], b: &[Warband], cap: Option<i32>, seed: u64) -> Outcome {
    team_combat_full(db, a, b, cap, seed).0
}

/// `team_combat` plus what the combat did to each warband (`Gains`, by warband index; a
/// warband that never fought has empty gains).
pub fn team_combat_full(db: &CardDb, a: &[Warband], b: &[Warband], cap: Option<i32>, seed: u64) -> (Outcome, Vec<Gains>, Vec<Gains>) {
    let mut gains = [vec![Gains::default(); a.len()], vec![Gains::default(); b.len()]];
    let out = fight_teams(db, a, b, cap, seed, &mut gains);
    let [ga, gb] = gains;
    (out, ga, gb)
}

fn fight_teams(db: &CardDb, a: &[Warband], b: &[Warband], cap: Option<i32>, seed: u64, gains: &mut [Vec<Gains>; 2]) -> Outcome {
    let teams = [a, b];
    // empty warbands don't fight: skip to the first one with minions
    let mut idx = [0usize; 2];
    for s in 0..2 {
        while idx[s] < teams[s].len() && teams[s][idx[s]].board.is_empty() {
            idx[s] += 1;
        }
    }
    let side = |s: usize, i: usize| -> Option<Side> {
        teams[s].get(i).map(Warband::side)
    };
    let (Some(sa), Some(sb)) = (side(0, idx[0]), side(1, idx[1])) else {
        return match (idx[0] < a.len(), idx[1] < b.len()) {
            (true, false) => Outcome::Win { side: 0, damage: damage(db, teams[0], idx[0], &a[idx[0]].side(), cap) },
            (false, true) => Outcome::Win { side: 1, damage: damage(db, teams[1], idx[1], &b[idx[1]].side(), cap) },
            _ => Outcome::Tie,
        };
    };
    let mut c = Combat::new(db, sa, sb, seed);
    let mut first = true;
    let take = |c: &mut Combat, idx: &[usize; 2], gains: &mut [Vec<Gains>; 2], s: usize| {
        c.end_of_combat(s);
        c.settle_keep(s);
        if let Some(g) = gains[s].get_mut(idx[s]) {
            *g = std::mem::take(&mut c.sides[s].gains);
        }
    };
    loop {
        let decided = c.fight(first);
        first = false;
        if !decided {
            take(&mut c, &idx, gains, 0);
            take(&mut c, &idx, gains, 1);
            return Outcome::Tie;
        }
        let mut out = [false; 2];
        for s in 0..2 {
            if !c.sides[s].board.is_empty() {
                continue;
            }
            take(&mut c, &idx, gains, s);
            idx[s] += 1;
            while idx[s] < teams[s].len() && teams[s][idx[s]].board.is_empty() {
                idx[s] += 1;
            }
            match side(s, idx[s]) {
                Some(next) => c.replace_side(s, next),
                None => out[s] = true,
            }
        }
        if out != [false, false] {
            for s in 0..2 {
                if !out[s] {
                    take(&mut c, &idx, gains, s);
                }
            }
        }
        match out {
            [true, true] => return Outcome::Tie,
            [true, false] => return Outcome::Win { side: 1, damage: damage(db, teams[1], idx[1], &c.sides[1], cap) },
            [false, true] => return Outcome::Win { side: 0, damage: damage(db, teams[0], idx[0], &c.sides[0], cap) },
            _ => {}
        }
    }
}

fn damage(db: &CardDb, team: &[Warband], at: usize, winner: &Side, cap: Option<i32>) -> i32 {
    let tier_of = |m: &Minion| db.def(m.card).tier.max(1) as i32;
    let mut d = winner.tier as i32 + winner.board.iter().map(tier_of).sum::<i32>();
    if at == 0 && team.len() > 1 {
        // the partner never fought: its minions join the final hit, up to 7 in total
        let room = 7usize.saturating_sub(winner.board.len());
        d += team[1].board.iter().take(room).map(tier_of).sum::<i32>();
    }
    match cap { Some(c) => d.min(c), None => d }
}
