//! Timewarped minion effects (see `timewarp`): shop effects (`Sfx::Tw`) here, combat
//! effects (`Fx::Tw`) dispatched from `effects` / `combat`.
//!
//! Minor Timewarp minions. Assumptions (my judgement; check against logs when they show up):
//! - Activates are once per turn, like the other Activates. Costs shown as "(?)" are taken
//!   as 1 (Devourer, Graverobber) or 0 (Avalanche Caller, which sells a minion).
//! - Golden versions do the effect twice (or double the numbers).
//! - "The Tavern offers an extra X whenever it is Refreshed" also applies to the start-of-turn
//!   Refresh; Snow Elemental's extra Elemental isn't frozen.
//! - Cutlassier's reward is +{2}/+{2} (TAG_SCRIPT_DATA_NUM_3 = 5).
//! - Spellcraft (Archer, Commander): the spell is given at the start of the turn and is gone
//!   at its end (like Well Wisher); its buff is permanent (the text has no "until next turn").
//! - Pashmar's Spellcraft spell isn't modelled: only the Tavern spell.
//! - Boar counts Timewarped Boar deaths over the game.
//!
//! Not modelled (left out of the Timewarp pool): Acolyte (Wheel of Yogg-Saron), Holmes
//! (guessing), Mothership (Protoss), Rewinder (hero damage rewind), Rylak and Greenskeeper
//! (Battlecries in combat), Lei (Buddies), Mycologist, Sr. Scout (Dark Gift), Traverser,
//! Zerus, Soldier, Whelp Smuggler, Nellie's Ship, Festergut (Undead Creations).

use crate::cards::{kw, race, CardId};
use crate::effects::{Fx, BONUS_KEYWORDS};
use crate::minion::{Attached, Minion};
use crate::shop::{Action, Seat, ShopCtx, BOARD_MAX, HAND_MAX, SELL_GOLD};
use crate::shopfx::Sfx;

/// Shop effects of Timewarped minions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TwS {
    Alleycat, Archer, Assistant, Avalanche, Breakout, Busker, Devourer, Duke, FruitVendor,
    Graverobber, Lubber, Muscle, Picky, Prophet, Reflector, Reverber, Sailor, Shadowdancer,
    SnowElemental, Tipper, Tumor, Willbreaker, Winner, Botani, Amalgam, ClanTrainer, Commander,
    Cutlassier, Elise, Morchie, Necromancer, Outpourer, Recyclebot, Rot, Scrapsmith,
    Sellemental, Sensei, Skipper,
    // Major (see `twmajor`)
    Anubarak, BallOfMinions, Bandit, Behemoth, Bloodbinder, Centurion, Clunker, Concierge,
    Converter, Deliverer, Endurer, Engineer, FlatTusk, FutureFighter, GemSmuggler, Glowscale,
    ImpFiltrator, Interpreter, JungleKing, KThir, Kiljaeden, LavaLurker, Looter, MirrorMage,
    MoltenRock, Mosher, Mount, MurkEye, Murky, Mystic, Nalaa, NetherConstruct, Nomi, Overfiend,
    Painter, Peggy, Phalanx, Prismscale, Raider, Sanctifier, Secretary, Shivarra, Siren, Slinger,
    Squallfin, Substrate, Summoner, SweetTooth, Terrorguard, ThunderKnight, TourGroup, Trumpeter,
    Voidpriest, Wargear, Pioneer,
    // later sets (see `morefx`)
    Tickatus, Wallow, SrScout,
    // StarCraft (see `starcraft`)
    Roach, Infestor, Colossus,
    // Buddies (see `buddies`)
    BElekk, BSaurfang, BNightmare, BFrostwolf, BStormpike, BScrubber, BSubChef, BMedico, BAkali,
    BBoxCars, BReliquary, BFrogs, BSunbeam, BArchive, BMalorne, BChu, BHalfusM, BHalfusW, BSi7,
    BApostle, BMogul, BSnack, BTuskarr, BMuck, BClockwork, BLei, BMaxwell, BMagnus, BSklibb,
    BDagwik, BLantern, BYShaarj, BNZoth, BTicket, BTalent, BMiniZerek, BTychus, BProbius,
    BBrokenHorn, BFriend, BBarovApp, BSharkbait,
    Sanders, Beatboxer, Sargeras, Futurefin, HighkeeperRa, Slab, ShaOfFear, Scout,
}

/// Combat effects of Timewarped minions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TwF {
    Bassgill, Boar, Breakout, Busker, Chimera, Deathswarmer, Geomancer, Henchman, Hyena,
    Kilrek, Murcules, Ragnaros, Saurolisk, Scourfin, Traveler, Vaelastrasz, Assistant,
    Contortionist, Copter, Cub, Jazzer, Pagle, Pashmar, Pillager, Piper, Recycler, Sapper,
    Scrapsmith, Winner,
    // Major (see `twmajor`)
    Amalgadon, Caretaker, Converter, LilQuilboar, Phalanx, Plunderer, Replicator, Riplash,
    Stormcloud, SweetTooth, TideRazor, ThunderKnight, Mount, Nightmare, SpawnOfNzoth, Warghoul,
    Collector, SeaGlass, Bonker, CageGnawer, Hag, Immortal, Mythrax, Bubblebot, Chameleon,
    EyeOfGorath, Hawkstrider, Mrrrglr, Gemsplitter, Mecherel, Hardlight, Sabercat, Ghoulacabra,
    JungleKing, Poet, Greenskeeper,
    // later sets (see `morefx`)
    Sargeras, Ravager, Salvager, HighkeeperRa, LastOneStanding, Kodo, Jailbird, Sandy,
    // hero tokens (see `heroes2`)
    Shredder, NZothFish,
    // StarCraft (see `starcraft`)
    Battlecruiser, Colossus, Carrier, PImmortal, VoidRay, Mothership, Zergling, Hydralisk,
    Baneling, Mutalisk, Lurker, Viper, Ultralisk,
    // Buddies (see `buddies`)
    BIcesnarl, BGadrin, BMonstrosity, BShadowy, BTaggawag, BSquirrel, BTuskarr, BTombDiver, BEgg,
    BSoulkeeper, BSpiritAir, BTreant,
}

pub fn classify_sfx(id: &str) -> Option<Sfx> {
    use TwS::*;
    let t = match id {
        "BG34_Giant_009" => Alleycat, "BG34_Giant_212" => Archer, "BG37_Giant_304" => Assistant,
        "BG37_Giant_836" => Avalanche, "BG37_Giant_230" => Breakout, "BG34_Giant_001" => Busker,
        "BG34_Giant_583" => Devourer, "BG37_Giant_523" => Duke, "BG37_Giant_301" => FruitVendor,
        "BG37_Giant_825" => Graverobber, "BG34_Giant_066" => Lubber, "BG37_170" => Muscle,
        "BG37_Giant_305" => Picky, "BG37_Giant_815" => Prophet, "BG37_Giant_896" => Reflector,
        "BG37_Giant_306" => Reverber, "BG34_Giant_589" | "BG26_HERO_101_Buddy" => Sailor, "BG34_Giant_360" => Shadowdancer,
        "BG34_Giant_586" | "TB_BaconShop_HERO_78_Buddy" => SnowElemental, "BG34_Giant_604" => Tipper, "BG37_Giant_525" => Tumor,
        "BG37_Giant_522" => Willbreaker, "BG34_Giant_039" => Winner, "BG34_Giant_594" | "TB_BaconShop_HERO_74_Buddy" => Botani,
        "BG37_Giant_911" => Amalgam, "BG37_Giant_891" => ClanTrainer, "BG34_Giant_210" => Commander,
        "BG37_516" => Cutlassier, "BG34_Giant_038" => Elise, "BG37_Giant_899" => Morchie,
        "BG37_Giant_520" => Necromancer, "BG37_Giant_835" => Outpourer, "BG37_Giant_170" => Recyclebot,
        "BG37_Giant_524" => Rot, "BG37_Giant_816" => Scrapsmith, "BG34_Giant_067" => Sellemental,
        "BG34_Giant_209" => Sensei, "BG34_Giant_072" => Skipper,
        _ => return crate::twmajor::classify_sfx(id).map(Sfx::Tw),
    };
    Some(Sfx::Tw(t))
}

/// Combat effect of a card id (golden "_G" ids included).
pub fn classify_fx(id: &str) -> Option<Fx> {
    use TwF::*;
    let base = id.strip_suffix("_G").unwrap_or(id);
    let t = match base {
        "BG34_Giant_071" => Bassgill, "BG34_Giant_201" => Boar, "BG37_Giant_230" => Breakout,
        "BG34_Giant_001" => Busker, "BG34_Giant_679" => Chimera, "BG34_Giant_081" => Deathswarmer,
        "BG34_Giant_305" => Geomancer, "BG34_Giant_593" | "TB_BaconShop_HERO_45_Buddy" => Henchman, "BG34_Giant_581" => Hyena,
        "BG34_Giant_584" | "TB_BaconShop_HERO_37_Buddy" => Kilrek, "BG34_Giant_207" => Murcules, "BG34_Giant_580" => Ragnaros,
        "BG34_Giant_202" => Saurolisk, "BG34_Giant_017" => Scourfin, "BG34_Giant_605" => Traveler,
        "BG34_Giant_585" | "TB_BaconShop_HERO_56_Buddy" => Vaelastrasz, "BG37_Giant_304" => Assistant, "BG37_Giant_806" => Contortionist,
        "BG34_Giant_302" => Copter, "BG37_Giant_302" => Cub, "BG34_Giant_306" => Jazzer,
        "BG34_Giant_208" => Pagle, "BG34_Giant_211" => Pashmar, "BG34_Giant_204" => Pillager,
        "BG34_Giant_069" => Piper, "BG34_Giant_082" => Recycler, "BG34_Giant_304" => Sapper,
        "BG37_Giant_816" => Scrapsmith, "BG34_Giant_039" => Winner,
        _ => return crate::twmajor::classify_fx(base).map(Fx::Tw),
    };
    Some(Fx::Tw(t))
}

fn tw(s: Sfx) -> Option<TwS> {
    if let Sfx::Tw(t) = s { Some(t) } else { None }
}

fn gk(m: &Minion) -> i32 {
    if m.golden { 2 } else { 1 }
}

fn has_activate(t: TwS) -> bool {
    use TwS::*;
    matches!(t, Tipper | Willbreaker | Amalgam | ClanTrainer | Morchie | Devourer | Graverobber
        | FruitVendor | Reverber | Picky | Avalanche | Necromancer) || crate::twmajor::has_activate(t)
}

/// Activate costs (once per turn: `sd[3]` marks the use).
pub fn activate_cost(t: TwS, m: &Minion, d: &crate::cards::CardDef) -> Option<i32> {
    if m.sd[3] != 0 {
        return None;
    }
    use TwS::*;
    Some(match t {
        Tipper | Willbreaker | Amalgam => d.bnum(0).max(1),
        ClanTrainer => d.bnum(0).max(3),
        Morchie => d.bnum(0).max(2),
        Devourer | Graverobber => 1,
        FruitVendor | Reverber | Picky | Avalanche | Necromancer => 0,
        _ => return crate::twmajor::activate_cost(t, d),
    })
}

/// A random Blood Gem token with a keyword for a Quilboar (Scrapsmith).
pub fn keyword_gem(rng: &mut crate::rng::Rng) -> &'static str {
    ["BG20_GEM_Taunt", "BG20_GEM_DivineShield", "BG20_GEM_Reborn"][rng.below(3)]
}

const INVOCATIONS: [&str; 4] = ["BG37_891", "BG37_892", "BG37_893", "BG37_890"];

impl ShopCtx<'_> {
    fn tw_holders(&self, s: &Seat, t: TwS) -> Vec<(usize, i32)> {
        (0..s.board.len()).filter(|&i| self.db.def(s.board[i].card).sfx == Sfx::Tw(t)).map(|i| (i, gk(&s.board[i]))).collect()
    }

    /// Battlecries.
    pub(crate) fn tw_battlecry(&mut self, s: &mut Seat, pos: usize) {
        let Some(t) = tw(self.db.def(s.board[pos].card).sfx) else { return };
        let k = gk(&s.board[pos]);
        match t {
            TwS::Assistant => {
                // a Fodder in each of the next 3 Refreshes
                for r in 0..3 {
                    s.fx.fodder[r] = s.fx.fodder[r].saturating_add(k as u8);
                }
            }
            TwS::Breakout => {
                let n = self.db.def(s.board[pos].card).bnum(0).max(1);
                for _ in 0..k {
                    self.lockbox(s, n);
                }
            }
            TwS::Busker => s.pending.push(crate::spells::Pending::Gold(k)),
            TwS::Scrapsmith => {
                for _ in 0..k {
                    let id = keyword_gem(self.rng);
                    self.get_fresh(s, id);
                }
            }
            _ => self.mj_battlecry(s, pos, t, k),
        }
    }

    /// "After you play" effects of Timewarped minions on the board (the played minion is
    /// at `pos`).
    pub(crate) fn tw_played(&mut self, s: &mut Seat, pos: usize) {
        let db = self.db;
        let me = s.board[pos].eid;
        let r = db.def(s.board[pos].card).races;
        if r & race::QUILBOAR != 0 {
            let prophets: Vec<(u32, i32)> = self.tw_holders(s, TwS::Prophet).into_iter()
                .map(|(i, k)| (s.board[i].eid, k)).filter(|&(e, _)| e != me).collect();
            for (e, k) in prophets {
                for _ in 0..k {
                    self.get_fresh(s, "BG20_GEM");
                    if let Some(j) = s.board.iter().position(|x| x.eid == e) {
                        self.play_gems(s, j, 1, 0);
                    }
                }
            }
        }
        if r & race::ELEMENTAL != 0 {
            for (_, k) in self.tw_holders(s, TwS::Outpourer) {
                for _ in 0..k {
                    let id = *self.rng.pick(&INVOCATIONS).unwrap();
                    let c = db.id(id);
                    if let Some(p) = s.board.iter().position(|x| x.eid == me) {
                        self.cast(s, c, p as u8);
                    }
                }
            }
        }
        if let Some(p) = s.board.iter().position(|x| x.eid == me) {
            self.mj_played(s, p);
            if db.def(s.board[p].card).races & race::MECH != 0 {
                self.mj_mech_played(s, p);
            }
        }
    }

    /// End-of-turn effects of board minion `i`. Summons wait in `summons` (after the loop).
    pub(crate) fn tw_eot(&mut self, s: &mut Seat, i: usize, gifts: &mut Vec<Minion>, summons: &mut Vec<(u32, Minion)>) {
        let db = self.db;
        let Some(t) = tw(db.def(s.board[i].card).sfx) else { return };
        let k = gk(&s.board[i]);
        match t {
            TwS::Alleycat => {
                for _ in 0..k {
                    let mut cat = self.token("BG_CFM_315t");
                    cat.atk = s.board[i].atk;
                    cat.hp = s.board[i].hp;
                    cat.max_hp = s.board[i].hp;
                    summons.push((s.board[i].eid, cat));
                }
            }
            TwS::Botani => {
                let t = s.tier;
                for _ in 0..k {
                    if let Some(c) = self.random_card(t, |x| x.tier == t) {
                        gifts.push(self.bought(s, c));
                    }
                }
            }
            TwS::Sellemental => {
                for _ in 0..k {
                    gifts.push(self.token("BGS_115"));
                }
            }
            TwS::Shadowdancer => {
                let staff = db.id("BG28_886");
                for _ in 0..k {
                    self.cast(s, staff, 0);
                }
            }
            TwS::Sensei => {
                let repair = db.id("BG36_624");
                let me = s.board[i].eid;
                for _ in 0..k {
                    let Some(p) = s.board.iter().position(|x| x.eid == me) else { break };
                    let adj: Vec<u32> = [p.wrapping_sub(1), p + 1].iter().filter_map(|&j| s.board.get(j))
                        .filter(|x| db.def(x.card).races & race::MECH != 0).map(|x| x.eid).collect();
                    for e in adj {
                        if let Some(j) = s.board.iter().position(|x| x.eid == e) {
                            self.cast(s, repair, j as u8);
                        }
                    }
                }
            }
            _ => self.mj_eot(s, i, t, k, gifts),
        }
    }

    /// Summons from `tw_eot`, each to the right of its source.
    pub(crate) fn tw_eot_summons(&mut self, s: &mut Seat, summons: Vec<(u32, Minion)>) {
        for (src, m) in summons {
            if s.board.len() >= BOARD_MAX {
                break;
            }
            let p = s.board.iter().position(|x| x.eid == src).map(|p| p + 1).unwrap_or(s.board.len());
            s.board.insert(p, m);
        }
    }

    /// Start of turn: Spellcraft spells, Winner's reward, per-turn counters.
    pub(crate) fn tw_minions_start_turn(&mut self, s: &mut Seat) {
        let db = self.db;
        let survived = std::mem::take(&mut s.tw.survived);
        let mut get: Vec<&'static str> = Vec::new();
        for m in s.board.iter_mut() {
            let Some(t) = tw(db.def(m.card).sfx) else { continue };
            if has_activate(t) || t == TwS::Rot {
                m.sd[3] = 0;
            }
            match t {
                TwS::Archer => get.push(if m.golden { "BG34_Giant_212_Gt" } else { "BG34_Giant_212t" }),
                TwS::Commander => get.push(if m.golden { "BG34_Giant_210_Gt" } else { "BG34_Giant_210t" }),
                TwS::Winner if survived.contains(&m.eid) => {
                    for _ in 0..gk(m) {
                        get.push("TB_BaconShop_Triples_01");
                    }
                }
                _ => {}
            }
        }
        for id in get {
            self.get_fresh(s, id);
        }
        self.mj_start_turn(s);
    }

    /// Legal `Activate` targets of Timewarped board minion `i` (Gold already checked).
    pub(crate) fn tw_activate_targets(&self, s: &Seat, i: usize, out: &mut Vec<Action>) {
        let db = self.db;
        let Some(t) = tw(db.def(s.board[i].card).sfx) else { return };
        let push = |out: &mut Vec<Action>, j: usize| out.push(Action::Activate(i as u8, j as u8));
        let room = s.hand.len() < HAND_MAX;
        match t {
            TwS::Tipper | TwS::ClanTrainer => push(out, i),
            TwS::FruitVendor | TwS::Willbreaker | TwS::Morchie if room => push(out, i),
            TwS::Reverber | TwS::Devourer | TwS::Graverobber | TwS::Avalanche => {
                (0..s.board.len()).filter(|&j| j != i).for_each(|j| push(out, j));
            }
            TwS::Amalgam if room => {
                (0..s.board.len()).filter(|&j| j != i && db.def(s.board[j].card).races != 0).for_each(|j| push(out, j));
            }
            TwS::Necromancer => (0..s.hand.len()).for_each(|j| push(out, j)),
            TwS::Picky => (0..crate::spells::shop_minions(db, s)).for_each(|j| push(out, j)),
            _ => crate::twmajor::activate_targets(self, s, i, t, out),
        }
    }

    /// Use Timewarped board minion `i`'s Activate on `j` (cost paid, use marked).
    pub(crate) fn tw_activate(&mut self, s: &mut Seat, i: usize, j: usize) {
        let db = self.db;
        let Some(t) = tw(db.def(s.board[i].card).sfx) else { return };
        let k = gk(&s.board[i]);
        let me = s.board[i].eid;
        let d = db.def(s.board[i].card);
        match t {
            TwS::Tipper => {
                let n = d.bnum(1).max(1) * k;
                s.fx.extra_gold += n;
                s.max_gold += n;
            }
            TwS::FruitVendor => {
                for _ in 0..d.bnum(1).max(3) * k {
                    self.get_fresh(s, "BG28_897");
                }
            }
            TwS::Reverber => {
                let roar = db.id("BG28_814");
                let other = s.board[j].eid;
                for _ in 0..k {
                    for e in [me, other] {
                        if let Some(p) = s.board.iter().position(|x| x.eid == e) {
                            self.cast(s, roar, p as u8);
                        }
                    }
                }
            }
            TwS::Devourer => {
                let x = s.board.remove(j);
                s.rewards.retain(|&r| r != x.eid);
                self.consumed(s, &x);
                if let Some(p) = s.board.iter().position(|y| y.eid == me) {
                    s.board[p].buff(x.atk * k, x.hp * k);
                }
                s.gold = (s.gold + d.bnum(0).max(3) * k).min(100);
                self.pool.put_back(db, x.card);
            }
            TwS::Picky => {
                let c = s.shop[j];
                let x = self.take_shop(s, j);
                self.consumed(s, &x);
                let bonus = x.kw & BONUS_KEYWORDS.iter().fold(0, |a, &b| a | b);
                if let Some(p) = s.board.iter().position(|y| y.eid == me) {
                    s.board[p].buff(x.atk * k, x.hp * k);
                    s.board[p].kw |= bonus;
                }
                self.pool.put_back(db, c);
            }
            TwS::Avalanche => {
                let x = s.board.remove(j);
                s.rewards.retain(|&r| r != x.eid);
                s.gold = (s.gold + SELL_GOLD).min(100);
                s.stats.sells += 1;
                self.sold(s, &x);
                self.after_sell(s);
                let bonus = x.kw & BONUS_KEYWORDS.iter().fold(0, |a, &b| a | b);
                if let Some(p) = s.board.iter().position(|y| y.eid == me) {
                    s.board[p].buff(x.atk * k, x.hp * k);
                    s.board[p].kw |= bonus;
                }
                self.pool.put_back(db, x.card);
            }
            TwS::Graverobber => {
                let victim = s.board[j].card;
                self.shop_kill(s, j);
                if let Some(p) = s.board.iter().position(|y| y.eid == me) {
                    for _ in 0..k {
                        s.board[p].attached.push(Attached::TempSummon { card: victim });
                    }
                }
            }
            TwS::Willbreaker => {
                s.fx.link_id += 1;
                let group = s.fx.link_id;
                for _ in 0..d.bnum(1).max(3) * k {
                    if let Some(c) = self.pool.random_spell(db, self.rng, s.tier, |_| true) {
                        let mut x = self.fresh(c);
                        x.attached.push(Attached::Linked { group, keep: k as u8 });
                        self.give(s, x);
                    }
                }
            }
            TwS::Necromancer => {
                if j < s.hand.len() {
                    self.discard(s, j);
                }
                for _ in 0..k {
                    if let Some(x) = s.board.iter_mut().find(|x| db.def(x.card).races & race::ABERRATION != 0 && !x.has(kw::REBORN)) {
                        x.kw |= kw::REBORN;
                    }
                }
            }
            TwS::ClanTrainer => {
                for _ in 0..k {
                    let mut idx: Vec<usize> = (0..s.board.len()).collect();
                    idx.sort_by_key(|&x| (s.board[x].atk, x));
                    for &x in idx.iter().take(2) {
                        let (a, h) = (s.board[x].atk, s.board[x].hp);
                        s.board[x].buff(a, h);
                    }
                }
            }
            TwS::Morchie => {
                for _ in 0..k {
                    s.tw.more.push(crate::timewarp::Wait::Tw { set: 1, cost: 2, lock: false, minions: true });
                }
                self.tw_more(s);
            }
            TwS::Amalgam => {
                let r = db.def(s.board[j].card).races;
                let t = s.tier;
                self.discover_where(s, t, |x| x.races & r != 0);
            }
            _ => self.mj_activate(s, i, j, t, k),
        }
    }

    /// A minion was consumed (Timewarped Shivarra in the Major set).
    pub(crate) fn consumed(&mut self, s: &mut Seat, m: &Minion) {
        self.mj_consumed(s, m);
    }

    /// A board minion `m` was sold (before it goes back to the pool).
    pub(crate) fn tw_sold(&mut self, s: &mut Seat, m: &Minion) {
        let db = self.db;
        let d = db.def(m.card);
        if d.sfx == Sfx::Tw(TwS::Recyclebot) {
            for _ in 0..2 {
                let mut x = self.token(if m.golden { "BG31_171_Gt" } else { "BG31_171t" });
                x.atk = m.atk;
                x.hp = m.max_hp;
                x.max_hp = m.max_hp;
                x.kw |= m.kw & BONUS_KEYWORDS.iter().fold(0, |a, &b| a | b);
                self.give(s, x);
            }
        }
        if d.tier == 2 {
            for (_, k) in self.tw_holders(s, TwS::Skipper) {
                for _ in 0..k {
                    if let Some(c) = self.random_card(1, |x| x.tier == 1) {
                        let x = self.bought(s, c);
                        self.give(s, x);
                    }
                }
            }
        }
        self.mj_sold(s, m);
    }

    /// Extra Tavern cards on each Refresh: Pirates (Sailor) and Elementals (Snow Elemental)
    /// before the spell slot.
    pub(crate) fn tw_refill_minions(&mut self, s: &mut Seat) {
        for (t, r) in [(TwS::Sailor, race::PIRATE), (TwS::SnowElemental, race::ELEMENTAL)] {
            for (_, k) in self.tw_holders(s, t) {
                for _ in 0..k {
                    if let Some(c) = self.random_card(s.tier, |d| d.races & r != 0) {
                        s.shop.push(c);
                    }
                }
            }
        }
    }

    /// Lubber: extra Tavern spells after the spell slot.
    pub(crate) fn tw_refill_spells(&mut self, s: &mut Seat) {
        for (_, k) in self.tw_holders(s, TwS::Lubber) {
            for _ in 0..k {
                if let Some(c) = self.pool.draw_spell(self.rng, s.tier) {
                    s.shop.push(c);
                }
            }
        }
    }

    /// Lubber's "Your Tavern spells give an extra +2/+2" (while on the board).
    pub fn tw_spell_extra(&self, s: &Seat) -> (i32, i32) {
        let n: i32 = self.tw_holders(s, TwS::Lubber).iter().map(|&(_, k)| 2 * k).sum();
        (n, n)
    }

    /// The player Refreshed: Elise's countdown.
    pub(crate) fn tw_refreshed(&mut self, s: &mut Seat) {
        let db = self.db;
        self.mj_refreshed(s);
        for (i, k) in self.tw_holders(s, TwS::Elise) {
            s.board[i].sd[0] -= 1;
            if s.board[i].sd[0] > 0 {
                continue;
            }
            s.board[i].sd[0] = db.def(s.board[i].card).bnum(0).max(1);
            for _ in 0..k {
                let n = crate::spells::shop_minions(db, s);
                let best = (0..n).filter(|&j| !db.def(s.shop[j]).is_golden() && db.def(s.shop[j]).golden.is_some())
                    .max_by_key(|&j| db.def(s.shop[j]).tier);
                if let Some(j) = best {
                    s.shop[j] = db.golden_of(s.shop[j]);
                }
            }
        }
    }

    /// A spell was cast on friendly minion `eid` (Rot).
    pub(crate) fn tw_spell_on(&mut self, s: &mut Seat, eid: u32) {
        let Some(i) = s.board.iter().position(|m| m.eid == eid) else { return };
        if self.db.def(s.board[i].card).sfx == Sfx::Tw(TwS::Rot) && s.board[i].sd[3] < 2 {
            s.board[i].sd[3] += 1;
            for _ in 0..gk(&s.board[i]) {
                self.give_ooze(s);
            }
        }
    }

    /// Reflector: after a Tavern spell is cast on a friendly minion, cast it again on the
    /// minion to the left of each Reflector.
    pub(crate) fn tw_reflect(&mut self, s: &mut Seat, card: CardId) {
        let refl: Vec<(u32, i32)> = self.tw_holders(s, TwS::Reflector).into_iter().map(|(i, k)| (s.board[i].eid, k)).collect();
        for (e, k) in refl {
            for _ in 0..k {
                let Some(p) = s.board.iter().position(|x| x.eid == e) else { break };
                if p > 0 {
                    self.cast(s, card, (p - 1) as u8);
                }
            }
        }
    }

    /// A card was discarded (`x`, a minion or spell): Tumor gains a minion's stats and
    /// Bonus Keywords; Duke grows.
    pub(crate) fn tw_discarded(&mut self, s: &mut Seat, x: &Minion) {
        let db = self.db;
        let minion = db.def(x.card).ctype == crate::cards::CardType::Minion;
        let bonus = x.kw & BONUS_KEYWORDS.iter().fold(0, |a, &b| a | b);
        for m in s.board.iter_mut().chain(s.hand.iter_mut()) {
            let k = gk(m);
            match db.def(m.card).sfx {
                Sfx::Tw(TwS::Tumor) if minion => {
                    m.buff(x.atk * k, x.max_hp * k);
                    m.kw |= bonus;
                }
                Sfx::Tw(TwS::Duke) => {
                    let d = db.def(m.card);
                    m.buff(d.bnum(0).max(3) * k, d.bnum(1).max(3) * k);
                }
                _ => {}
            }
        }
        self.mj_discarded(s, x);
    }

    /// Duke bought or made now: the discards so far.
    pub(crate) fn tw_dynamic(&self, s: &Seat, m: &mut Minion) {
        if self.db.def(m.card).sfx == Sfx::Tw(TwS::Duke) {
            let d = self.db.def(m.card);
            let k = gk(m);
            m.buff(d.bnum(0).max(3) * k * s.fx.discards, d.bnum(1).max(3) * k * s.fx.discards);
        }
        self.mj_dynamic(s, m);
    }

    /// A card was added to the hand: Cutlassier's mission.
    pub(crate) fn tw_card_added(&mut self, s: &mut Seat) {
        let db = self.db;
        let peggy: i32 = self.tw_holders(s, TwS::Peggy).iter().map(|x| x.1).sum();
        if peggy > 0 {
            for m in s.board.iter_mut().filter(|m| db.def(m.card).races & race::PIRATE != 0) {
                m.buff(2 * peggy, 3 * peggy);
            }
        }
        for (i, k) in self.tw_holders(s, TwS::Cutlassier) {
            let m = &mut s.board[i];
            if m.sd[0] <= 0 {
                continue;
            }
            m.sd[0] -= 1;
            if m.sd[0] == 0 {
                let r = self.db.def(m.card).bnum(2).max(5) * k;
                s.fx.spell_atk += r;
                s.fx.spell_hp += r;
            }
        }
    }

    /// A Magnetic minion went onto board minion `pos`: Muscle-o-Tron's mission.
    pub(crate) fn tw_magnetized(&mut self, s: &mut Seat, pos: usize, magnet: CardId) {
        self.mj_magnetized(s, pos, magnet);
        if pos < s.board.len() && self.db.def(magnet).races & race::MECH != 0 {
            self.mj_mech_played(s, pos);
        }
        if pos >= s.board.len() || self.db.def(magnet).races & race::MECH == 0 {
            return;
        }
        let m = &mut s.board[pos];
        if self.db.def(m.card).sfx == Sfx::Tw(TwS::Muscle) && m.sd[2] < 3 {
            m.sd[2] += 1;
            if m.sd[2] == 3 {
                let (a, h) = (m.atk, m.hp);
                m.buff(a, h);
            }
        }
    }
}

/// Rule-bot value of a Timewarped Activate on `j` (my judgement; Gold-equivalents).
pub fn activate_value(db: &crate::cards::CardDb, s: &Seat, i: usize, j: usize) -> f32 {
    let Some(t) = tw(db.def(s.board[i].card).sfx) else { return -1.0 };
    let mv = |m: &Minion| crate::bots::mval(db, m);
    match t {
        TwS::Tipper => if s.max_gold < 10 { 1.5 } else { 3.0 },
        TwS::FruitVendor => 3.0,
        TwS::Reverber => 2.0,
        TwS::Willbreaker => 2.5,
        TwS::Morchie => 4.0,
        TwS::Amalgam => 2.5,
        TwS::ClanTrainer => 4.0,
        TwS::Devourer | TwS::Avalanche => 3.0 - mv(&s.board[j]) * 0.05,
        TwS::Graverobber => -1.0,
        TwS::Picky => if j < s.shop.len() { 1.0 + 0.05 * (db.def(s.shop[j]).atk + db.def(s.shop[j]).hp) as f32 } else { -1.0 },
        TwS::Necromancer => -1.0,
        _ => crate::twmajor::activate_value(db, s, i, j, t),
    }
}

// ---------------------------------------------------------------------------------------
// Combat
// ---------------------------------------------------------------------------------------

use crate::combat::{Combat, Rand};
use crate::effects::cards_to_hand;

fn ck(m: &Minion) -> usize {
    if m.golden { 2 } else { 1 }
}

fn get_cards(c: &mut Combat, side: usize, id: &str, n: usize) {
    let card = c.db.id(id);
    for _ in 0..n {
        c.sides[side].gains.cards.push(card);
    }
    cards_to_hand(c, side, n);
}

fn get_random(c: &mut Combat, side: usize, r: Rand, n: usize) {
    for _ in 0..n {
        c.sides[side].gains.randoms.push(r);
    }
    cards_to_hand(c, side, n);
}

/// A Lockbox, or the one you have opens sooner (Breakout).
fn lockbox(c: &mut Combat, side: usize, m: &Minion) {
    let n = c.db.def(m.card).bnum(0).max(1);
    for _ in 0..ck(m) {
        c.sides[side].gains.lockbox.push(n);
    }
    cards_to_hand(c, side, ck(m));
}

/// Summon a hand minion for this combat only (Scourfin, Bassgill): it leaves the combat
/// hand; the seat keeps its card.
fn summon_from_hand(c: &mut Combat, side: usize, pos: usize, h: usize, a: i32, hp: i32, shield: bool) -> usize {
    let x = c.sides[side].hand.remove(h);
    let mut m = c.make(x.card);
    m.atk = x.atk + a;
    m.hp = x.max_hp + hp;
    m.max_hp = x.max_hp + hp;
    m.kw |= x.kw;
    if shield {
        m.kw |= kw::DIVINE_SHIELD;
    }
    c.summon(side, pos, m) as usize
}

/// Deathrattles. Returns the number of minions summoned at `pos`.
pub fn deathrattle(c: &mut Combat, side: usize, pos: usize, m: &Minion, t: TwF) -> usize {
    let k = ck(m);
    match t {
        TwF::Breakout => lockbox(c, side, m),
        TwF::Busker => c.sides[side].gains.gold_next += k as i32,
        TwF::Kilrek => get_random(c, side, Rand::Race(race::DEMON), k),
        TwF::Cub => get_cards(c, side, "BG37_320", k),
        TwF::Pillager => get_cards(c, side, "BG28_810", k),
        TwF::Sapper => get_cards(c, side, "BG28_606", k),
        TwF::Scrapsmith => {
            for _ in 0..k {
                let id = keyword_gem(&mut c.rng);
                get_cards(c, side, id, 1);
            }
        }
        TwF::Jazzer => {
            let h = c.db.def(m.card).bnum(1).max(3) * k as i32;
            c.sides[side].bonus.gem_hp += h;
            c.sides[side].gains.gem.1 += h;
        }
        TwF::Scourfin => {
            let d = c.db.def(m.card);
            let (a, h) = (d.bnum(0).max(10), d.bnum(1).max(10));
            let mut placed = 0;
            for _ in 0..k {
                let n = c.sides[side].hand.len();
                if n == 0 {
                    break;
                }
                let j = c.rng.below(n);
                let x = &mut c.sides[side].hand[j];
                x.buff(a, h);
                let e = x.eid;
                c.sides[side].gains.perm.push((e, a, h));
                placed += summon_from_hand(c, side, pos + placed, j, 0, 0, false);
            }
            return placed;
        }
        TwF::Bassgill => {
            let mut placed = 0;
            for _ in 0..k {
                let hand = &c.sides[side].hand;
                let Some(j) = (0..hand.len()).max_by_key(|&j| (hand[j].hp, std::cmp::Reverse(j))) else { break };
                placed += summon_from_hand(c, side, pos + placed, j, 0, 0, true);
            }
            return placed;
        }
        _ => return crate::twmajor::deathrattle(c, side, pos, m, t),
    }
    0
}

/// Rally of attacker `m`.
pub fn rally(c: &mut Combat, s: usize, m: &Minion, t: TwF) {
    let k = ck(m);
    match t {
        TwF::Breakout => lockbox(c, s, m),
        TwF::Assistant => {
            for r in 0..3 {
                c.sides[s].gains.fodder[r] = c.sides[s].gains.fodder[r].saturating_add(k as u8);
            }
        }
        TwF::Vaelastrasz => get_random(c, s, Rand::Race(race::DRAGON), k),
        TwF::Contortionist => {
            let d = c.db.def(m.card);
            let (a, h) = (d.bnum(0).max(1) * k as i32, d.bnum(1).max(1) * k as i32);
            c.sides[s].gains.spell_buff.0 += a;
            c.sides[s].gains.spell_buff.1 += h;
            c.sides[s].bonus.spell_atk += a;
            c.sides[s].bonus.spell_hp += h;
        }
        _ => crate::twmajor::rally(c, s, m, t),
    }
}

pub fn avenge_threshold(db: &crate::cards::CardDb, m: &Minion, t: TwF) -> Option<i32> {
    match t {
        TwF::Geomancer | TwF::Traveler | TwF::Copter | TwF::Pashmar | TwF::Recycler => Some(db.def(m.card).bnum(0).max(1)),
        _ => crate::twmajor::avenge_threshold(db, m, t),
    }
}

pub fn avenge(c: &mut Combat, side: usize, m: &Minion, t: TwF) {
    let k = ck(m);
    match t {
        TwF::Geomancer => {
            get_cards(c, side, "BG20_GEM", k);
            c.sides[side].bonus.gem_atk += k as i32;
            c.sides[side].bonus.gem_hp += k as i32;
            c.sides[side].gains.gem.0 += k as i32;
            c.sides[side].gains.gem.1 += k as i32;
        }
        TwF::Traveler => {
            for _ in 0..k {
                c.sides[side].gains.tw_cards.push((1, 1));
            }
            cards_to_hand(c, side, k);
        }
        TwF::Copter => get_random(c, side, Rand::Race(race::MECH), k),
        TwF::Pashmar => get_random(c, side, Rand::Spell, k),
        TwF::Recycler => c.sides[side].gains.max_gold += c.db.def(m.card).bnum(1).max(1) * k as i32,
        _ => crate::twmajor::avenge(c, side, m, t),
    }
}

/// Start of Combat: Ragnaros deals its Attack to the highest-Health enemy minion.
pub fn start_of_combat(c: &mut Combat, side: usize, i: usize, t: TwF) {
    if t != TwF::Ragnaros {
        return crate::twmajor::start_of_combat(c, side, i, t);
    }
    let m = c.sides[side].board[i].clone();
    if t == TwF::Ragnaros {
        for _ in 0..ck(&m) {
            let e = &c.sides[1 - side].board;
            let Some(j) = (0..e.len()).filter(|&j| e[j].alive()).max_by_key(|&j| (e[j].hp, std::cmp::Reverse(j))) else { break };
            let a = c.sides[side].board.iter().find(|x| x.eid == m.eid).map(|x| x.atk).unwrap_or(m.atk);
            c.damage(1 - side, j, a, false, false);
        }
    }
}

/// Minion `i` of `side` took damage.
pub fn damaged(c: &mut Combat, side: usize, i: usize) {
    let m = c.sides[side].board[i].clone();
    let Fx::Tw(t) = c.db.def(m.card).fx else { return };
    let k = ck(&m) as i32;
    match t {
        TwF::Deathswarmer => {
            let a = c.db.def(m.card).bnum(0).max(1) * k;
            crate::effects::undead_this_game(c, side, a);
        }
        TwF::Piper if m.sd[3] < c.db.def(m.card).bnum(2).max(3) => {
            c.sides[side].board[i].sd[3] += 1;
            let a = c.db.def(m.card).bnum(1).max(1) * k;
            c.sides[side].bonus.gem_atk += a;
            c.sides[side].gains.gem.0 += a;
        }
        TwF::Chimera => {
            let d = c.db.def(m.card);
            let (a, h) = (d.bnum(0).max(2) * k, d.bnum(1).max(1) * k);
            for r in crate::shop::LOBBY_TRIBES.iter().copied().chain([race::ABERRATION]) {
                let cands: Vec<usize> = (0..c.sides[side].board.len())
                    .filter(|&j| c.sides[side].board[j].alive() && c.db.def(c.sides[side].board[j].card).races & r != 0).collect();
                if let Some(&j) = c.rng.pick(&cands) {
                    let x = &mut c.sides[side].board[j];
                    x.buff(a, h);
                    let e = x.eid;
                    c.sides[side].gains.perm.push((e, a, h));
                }
            }
        }
        _ => {}
    }
}

/// Friendly minions died (before their Deathrattles): Hyena, Boar.
pub fn deaths(c: &mut Combat, side: usize, dead: &[(usize, Minion)]) {
    crate::twmajor::deaths(c, side, dead);
    let db = c.db;
    let beasts = dead.iter().filter(|(_, m)| db.def(m.card).races & race::BEAST != 0).count() as i32;
    let boars = dead.iter().filter(|(_, m)| db.def(m.card).fx == Fx::Tw(TwF::Boar)).count() as i32;
    c.sides[side].gains.boars += boars;
    if beasts == 0 {
        return;
    }
    let mut perm = Vec::new();
    for x in c.sides[side].board.iter_mut() {
        if x.alive() && db.def(x.card).fx == Fx::Tw(TwF::Hyena) {
            let d = db.def(x.card);
            let k = ck(x) as i32;
            let (a, h) = (d.bnum(0).max(3) * k * beasts, d.bnum(1).max(4) * k * beasts);
            x.buff(a, h);
            perm.push((x.eid, a, h));
        }
    }
    c.sides[side].gains.perm.extend(perm);
}

/// A minion of side `ks` (entity `ke`) killed `victim` in an attack.
pub fn kill(c: &mut Combat, ks: usize, ke: u32, victim: CardId) {
    let db = c.db;
    c.sides[ks].kills += 1;
    c.sides[ks].gains.kills += 1;
    let kills = c.sides[ks].kills;
    if let Some(i) = c.sides[ks].board.iter().position(|m| m.eid == ke) {
        let m = c.sides[ks].board[i].clone();
        match db.def(m.card).fx {
            Fx::Tw(TwF::Murcules) => {
                let d = db.def(m.card);
                let (a, h) = (d.bnum(0).max(6) * ck(&m) as i32, d.bnum(1).max(6) * ck(&m) as i32);
                if let Some(x) = c.sides[ks].hand.first_mut() {
                    x.buff(a, h);
                    let e = x.eid;
                    c.sides[ks].gains.perm.push((e, a, h));
                }
            }
            Fx::Tw(TwF::Pagle) if m.sd[3] == 0 => {
                c.sides[ks].board[i].sd[3] = 1;
                get_cards(c, ks, "TB_BaconShop_Triples_01", ck(&m));
            }
            _ => {}
        }
    }
    if kills == 2 {
        let n: usize = c.sides[ks].board.iter().filter(|m| m.alive() && db.def(m.card).fx == Fx::Tw(TwF::Henchman)).map(ck).sum();
        let base = db.def(victim).base.unwrap_or(victim);
        for _ in 0..n {
            c.sides[ks].gains.cards.push(base);
        }
        cards_to_hand(c, ks, n);
    }
}

/// `side` triggered `n` Deathrattles: Saurolisk gains stats permanently.
pub fn deathrattles_triggered(c: &mut Combat, side: usize, n: i32) {
    c.sides[side].gains.drs += n.max(0);
    if n <= 0 {
        return;
    }
    crate::twmajor::deathrattles_triggered(c, side, n);
    let db = c.db;
    let mut perm = Vec::new();
    for x in c.sides[side].board.iter_mut() {
        if x.alive() && db.def(x.card).fx == Fx::Tw(TwF::Saurolisk) {
            let d = db.def(x.card);
            let k = ck(x) as i32;
            let (a, h) = (d.bnum(0).max(5) * k * n, d.bnum(1).max(4) * k * n);
            x.buff(a, h);
            perm.push((x.eid, a, h));
        }
    }
    c.sides[side].gains.perm.extend(perm);
}

/// The combat is over: Winners that survived.
pub fn end_of_combat(c: &mut Combat, s: usize) {
    let db = c.db;
    let v: Vec<u32> = c.sides[s].board.iter().filter(|m| m.alive() && db.def(m.card).fx == Fx::Tw(TwF::Winner)).map(|m| m.eid).collect();
    c.sides[s].gains.survivors.extend(v);
}
