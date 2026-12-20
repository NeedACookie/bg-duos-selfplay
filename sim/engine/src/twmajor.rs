//! Major Timewarp minions (see `twfx` for the dispatch and the Minor set).
//!
//! Assumptions (my judgement; check against logs when they show up):
//! - "Improved by each X" adds +1/+1 per X (Murky, Nalaa, Converter); "improve this" adds
//!   the card's own numbers again (Molten Rock, Painter, Phalanx); Jungle King improves by
//!   +1/+1 per spell.
//! - "?" amounts come from the card's hidden numbers: Imp-filtrator +4/+4 per 7 Gold,
//!   Mystic +2/+1 per 3 Murlocs sold. Kil'jaeden's Demons start at +11/+11 and grow +2/+2
//!   per turn (my judgement).
//! - Unknown Activate costs "(?)": Bandit 1, Bloodbinder 2, Gem Smuggler 2.
//! - Bubblebot's "takes 2 more hits" isn't modelled (only the Divine Shields).
//! - Replicator: its Deathrattle needs {0} cards in the hand and discards them (from the
//!   combat's copy of the hand; the seat's hand loses them after the combat). With fewer,
//!   nothing is summoned (my judgement of "discard … to summon").
//! - Interpreter doesn't count itself; Mecherel regains its shield only from another
//!   minion's.
//!
//! - Pioneer gives one of the four Timewarped Spellcraft spells. Greenskeeper (Minor)
//!   only triggers the right-most Deathrattle.
//! - Golden cards: the card data already doubles a golden's numbers; code that multiplies by
//!   2 for golden uses the base numbers (`bnum`).
//!
//! Not modelled (left out of the pool): Archimonde (hero damage rewind), Astrogill (stat
//! gains in hand), Huhuran (Deathrattles in the shop), Tickatus (Darkmoon),
//! Wallow (Dark Gift), Murozond (3 Chronum).

use crate::cards::{kw, race, CardId, CardType};
use crate::combat::{Combat, Rand};
use crate::effects::{buff_deity, cards_to_hand, undead_this_game, Fx};
use crate::minion::{Attached, Minion};
use crate::shop::{Action, Seat, ShopCtx, HAND_MAX};
use crate::shopfx::Sfx;
use crate::twfx::{TwF, TwS};

/// Major shop effects (variants of `TwS`).
pub fn classify_sfx(id: &str) -> Option<TwS> {
    use TwS::*;
    Some(match id {
        "BG34_PreMadeChamp_083" => Anubarak, "BG37_Giant_901" => BallOfMinions,
        "BG34_PreMadeChamp_078" => Bandit, "BG34_Giant_777" => Behemoth,
        "BG34_PreMadeChamp_076" => Bloodbinder, "BG34_PreMadeChamp_200" => Centurion,
        "BG37_Giant_533" => Clunker, "BG37_Giant_231" => Concierge, "BG37_Giant_528" => Converter,
        "BG37_Giant_232" => Deliverer, "BG37_Giant_811" => Endurer, "BG37_Giant_401" => Engineer,
        "BG37_Giant_810" => FlatTusk, "BG37_Giant_402" => FutureFighter,
        "BG37_Giant_812" => GemSmuggler, "BG34_Giant_035" => Glowscale,
        "BG34_PreMadeChamp_013" => ImpFiltrator, "BG34_Giant_120" => Interpreter,
        "BG34_PreMadeChamp_004" => JungleKing, "BG37_Giant_526" => KThir,
        "BG34_Giant_313" => Kiljaeden, "BG34_Giant_678" => LavaLurker, "BG37_Giant_233" => Looter,
        "BG37_Giant_826" => MirrorMage, "BG34_Giant_006" => MoltenRock, "BG37_Giant_502" => Mosher,
        "BG37_Giant_400" => Mount, "BG34_Giant_318" => MurkEye, "BG34_Giant_206" => Murky,
        "BG34_Giant_320" => Mystic, "BG34_Giant_205" => Nalaa, "BG37_Giant_831" => NetherConstruct,
        "BG34_Giant_032" => Nomi, "BG34_PreMadeChamp_011" => Overfiend, "BG34_Giant_319" => Painter,
        "BG34_Giant_327" => Peggy, "BG37_Giant_894" => Phalanx, "BG34_PreMadeChamp_022" => Prismscale,
        "BG34_PreMadeChamp_065" => Raider, "BG37_Giant_171" => Sanctifier,
        "BG34_Giant_323" => Secretary, "BG34_Giant_311" => Shivarra, "BG34_PreMadeChamp_058" => Siren,
        "BG37_Giant_801" => Slinger, "BG34_PreMadeChamp_049" => Squallfin,
        "BG34_PreMadeChamp_032" => Substrate, "BG34_Giant_324" => Summoner,
        "BG37_Giant_535" => SweetTooth, "BG37_Giant_503" => Terrorguard,
        "BG37_Giant_830" => ThunderKnight, "BG37_Giant_902" => TourGroup, "BG34_Giant_322" => Pioneer,
        "BG34_Giant_676" => Trumpeter, "BG37_Giant_529" => Voidpriest, "BG34_Giant_677" => Wargear,
        _ => return crate::morefx::classify_sfx(id),
    })
}

/// Major combat effects (variants of `TwF`), by base id.
pub fn classify_fx(base: &str) -> Option<TwF> {
    use TwF::*;
    Some(match base {
        "BG37_Giant_900" => Amalgadon, "BG34_Giant_618" => Caretaker, "BG37_Giant_528" => Converter,
        "BG34_Giant_608" => LilQuilboar, "BG37_Giant_894" => Phalanx, "BG34_PreMadeChamp_067" => Plunderer,
        "BG37_515" => Replicator, "BG34_Giant_325" => Riplash, "BG34_PreMadeChamp_031" => Stormcloud,
        "BG37_Giant_535" => SweetTooth, "BG34_Giant_328" => TideRazor, "BG37_Giant_830" => ThunderKnight,
        "BG37_Giant_400" => Mount, "BG37_Giant_822" => Nightmare, "BG37_Giant_531" => SpawnOfNzoth,
        "BG34_Giant_331" => Warghoul, "BG34_Giant_680" => Collector, "BG34_Giant_110" => SeaGlass,
        "BG34_Giant_102" => Bonker, "BG37_Giant_303" => CageGnawer, "BG34_Giant_342" => Hag,
        "BG34_Giant_597" => Immortal, "BG34_Giant_684" => Mythrax, "BG37_Giant_172" => Bubblebot,
        "BG34_Giant_042" => Chameleon, "BG37_Giant_534" => EyeOfGorath, "BG34_Giant_370" => Hawkstrider,
        "BG34_Giant_321" => Mrrrglr, "BG34_Giant_644" => Gemsplitter, "BG37_181" => Mecherel,
        "BG37_176" => Hardlight, "BG37_Giant_823" => Sabercat, "BG34_Giant_609" => Ghoulacabra,
        "BG34_PreMadeChamp_004" => JungleKing, "BG34_Giant_314" => Poet, "BG34_Giant_041" => Greenskeeper,
        _ => return crate::morefx::classify_fx(base),
    })
}

pub fn is_soc(t: TwF) -> bool {
    use TwF::*;
    matches!(t, Ragnaros | Hag | Immortal | Mythrax | Bubblebot | Chameleon | EyeOfGorath | Hawkstrider | Mrrrglr)
        || crate::morefx::is_soc(t)
}

fn gk(m: &Minion) -> i32 {
    if m.golden { 2 } else { 1 }
}

fn sfx_of(db: &crate::cards::CardDb, m: &Minion) -> Option<TwS> {
    if let Sfx::Tw(t) = db.def(m.card).sfx { Some(t) } else { None }
}

/// Spellcraft spells Pioneer can give (the Timewarped ones).
pub const SPELLCRAFT: [&str; 4] = ["BG34_Giant_212t", "BG34_Giant_210t", "BG34_Giant_035t", "BG34_Giant_324t"];

/// Spellcraft spells (for Lava Lurker, Secretary and the end-of-turn removal).
pub fn is_spellcraft(sp: crate::spells::Sp) -> bool {
    use crate::spells::Sp::*;
    matches!(sp, WellWishes | TwEelectrify | TwShoal | TwCrown | TwSummoning)
}

/// Activates of the Major set (once per turn).
pub fn activate_cost(t: TwS, d: &crate::cards::CardDef) -> Option<i32> {
    use TwS::*;
    Some(match t {
        Bandit => 1,
        NetherConstruct | Mosher => d.bnum(0).max(1),
        Bloodbinder | GemSmuggler => 2,
        Clunker | Deliverer => d.bnum(0).max(2),
        BallOfMinions => d.bnum(0).max(3),
        Engineer => d.bnum(1).max(3),
        MirrorMage | KThir => 0,
        _ => return crate::morefx::activate_cost(t, d),
    })
}

pub fn has_activate(t: TwS) -> bool {
    use TwS::*;
    matches!(t, Bandit | NetherConstruct | Mosher | Bloodbinder | GemSmuggler | Clunker | Deliverer
        | BallOfMinions | Engineer | MirrorMage | KThir) || crate::morefx::has_activate(t)
}

/// "N times per turn" counters (`sd[3]`) reset at the start of the turn.
pub fn per_turn(t: TwS) -> bool {
    use TwS::*;
    has_activate(t) || matches!(t, Centurion | Endurer | LavaLurker | Voidpriest)
}

pub fn activate_targets(ctx: &ShopCtx, s: &Seat, i: usize, t: TwS, out: &mut Vec<Action>) {
    let db = ctx.db;
    let push = |out: &mut Vec<Action>, j: usize| out.push(Action::Activate(i as u8, j as u8));
    let room = s.hand.len() < HAND_MAX;
    use TwS::*;
    match t {
        NetherConstruct | Engineer | GemSmuggler | KThir => push(out, i),
        Bloodbinder | Clunker | Deliverer | MirrorMage if room => push(out, i),
        Bandit => (0..s.hand.len()).for_each(|j| push(out, j)),
        BallOfMinions => (0..s.board.len()).filter(|&j| j != i).for_each(|j| push(out, j)),
        Mosher => (0..s.board.len()).filter(|&j| j != i && db.def(s.board[j].card).races & race::DEMON != 0).for_each(|j| push(out, j)),
        _ => crate::morefx::activate_targets(s, i, t, out),
    }
}

/// Rule-bot value of a Major Activate (my judgement; Gold-equivalents).
pub fn activate_value(db: &crate::cards::CardDb, s: &Seat, i: usize, j: usize, t: TwS) -> f32 {
    use TwS::*;
    let n = s.board.len() as f32;
    match t {
        NetherConstruct => 0.5 * crate::spells::shop_minions(db, s) as f32,
        Engineer => 0.8 * n,
        GemSmuggler => 0.4 * n * (2 + s.fx.gem_atk + s.fx.gem_hp) as f32,
        KThir => if s.hand.iter().filter(|x| db.def(x.card).ctype == CardType::Spell).count() == s.hand.len() && !s.hand.is_empty() { 0.3 * n * s.hand.len() as f32 } else { -1.0 },
        Bloodbinder => 4.0,
        Clunker => 6.0,
        Deliverer => 5.0,
        MirrorMage => if s.board.iter().any(|m| db.def(m.card).tw == 0) { 3.0 } else { -1.0 },
        Bandit => {
            let x = &s.hand[j];
            if db.def(x.card).ctype == CardType::Spell { 0.4 * n * 3.0 - 2.0 } else { 0.4 * n * 3.0 - crate::bots::mval(db, x) * 0.2 }
        }
        // gives its own stats (×2 golden): worth them at about 2.5 stats per Gold, like
        // Squirky (a flat 4.0 left a 399/422 Ball unused, real game 2026-12-18_18-39-21 r12);
        // onto the strongest other minion
        BallOfMinions => {
            let b = &s.board[i];
            let k = if b.golden { 2.0 } else { 1.0 };
            (b.atk + b.hp) as f32 * k / 2.5 - 2.0 + 0.01 * crate::bots::mval(db, &s.board[j])
        }
        Mosher => 3.0,
        _ => { let _ = i; crate::morefx::activate_value(s, t) }
    }
}

impl ShopCtx<'_> {
    fn mj_holders(&self, s: &Seat, t: TwS) -> Vec<(u32, i32)> {
        s.board.iter().filter(|m| self.db.def(m.card).sfx == Sfx::Tw(t)).map(|m| (m.eid, gk(m))).collect()
    }

    fn pos_of(s: &Seat, e: u32) -> Option<usize> {
        s.board.iter().position(|m| m.eid == e)
    }

    pub(crate) fn mj_battlecry(&mut self, s: &mut Seat, pos: usize, t: TwS, k: i32) {
        let db = self.db;
        let me = s.board[pos].eid;
        use TwS::*;
        match t {
            Slinger => {
                for _ in 0..k {
                    let c: Vec<usize> = (0..s.board.len()).filter(|&j| s.board[j].eid != me && !s.board[j].golden
                        && db.def(s.board[j].card).races & race::MURLOC != 0 && db.def(s.board[j].card).golden.is_some()).collect();
                    if let Some(&j) = self.rng.pick(&c) {
                        self.make_golden(s, j);
                    }
                }
            }
            ThunderKnight => (0..k).for_each(|_| self.get_fresh(s, "BG37_894")),
            Mount => (0..k).for_each(|_| self.get_fresh(s, "BG37_311")),
            SweetTooth => (0..k).for_each(|_| self.get_fresh(s, "BG36_303")),
            GemSmuggler => self.mj_gems_others(s, me, 2 * k),
            _ => self.mo_battlecry(s, pos, t, k),
        }
    }

    fn mj_gems_others(&mut self, s: &mut Seat, me: u32, n: i32) {
        let ids: Vec<u32> = s.board.iter().filter(|m| m.eid != me).map(|m| m.eid).collect();
        for e in ids {
            if let Some(j) = ShopCtx::pos_of(s, e) {
                self.play_gems(s, j, n, 0);
            }
        }
    }

    /// After a minion was played (at `pos`).
    pub(crate) fn mj_played(&mut self, s: &mut Seat, pos: usize) {
        let db = self.db;
        let me = s.board[pos].eid;
        let r = db.def(s.board[pos].card).races;
        let others = |t: TwS, s: &Seat| -> Vec<(u32, i32)> {
            s.board.iter().filter(|m| m.eid != me && db.def(m.card).sfx == Sfx::Tw(t)).map(|m| (m.eid, gk(m))).collect()
        };
        if r & race::ELEMENTAL != 0 {
            for (e, _) in others(TwS::MoltenRock, s) {
                let Some(j) = ShopCtx::pos_of(s, e) else { continue };
                let d = db.def(s.board[j].card);
                let (a, h) = (s.board[j].sd[0], s.board[j].sd[1]);
                s.board[j].buff(a, h);
                s.board[j].sd[0] += d.num(0).max(1);
                s.board[j].sd[1] += d.num(1).max(1);
            }
            for (_, k) in others(TwS::Nomi, s) {
                let n = 6 * k;
                s.fx.tavern_atk += n;
                s.fx.tavern_hp += n;
                for i in 0..crate::spells::shop_minions(db, s) {
                    s.shop_buff[i].0 += n;
                    s.shop_buff[i].1 += n;
                }
            }
        }
        if r & race::UNDEAD != 0 {
            for (_, k) in others(TwS::Anubarak, s) {
                s.fx.undead_atk += 5 * k;
            }
        }
        if r & race::NAGA != 0 {
            for (_, k) in others(TwS::Siren, s) {
                for m in s.board.iter_mut().filter(|m| db.def(m.card).races & race::NAGA != 0) {
                    m.buff(6 * k, 10 * k);
                }
            }
        }
        if r & race::MURLOC != 0 {
            for (_, k) in others(TwS::Squallfin, s) {
                for m in s.board.iter_mut().chain(s.hand.iter_mut()) {
                    if db.def(m.card).ctype == CardType::Minion {
                        m.buff(3 * k, 2 * k);
                    }
                }
            }
        }
        if r == 0 {
            for (e, _) in others(TwS::Phalanx, s) {
                let Some(j) = ShopCtx::pos_of(s, e) else { continue };
                let d = db.def(s.board[j].card);
                s.board[j].sd[0] += d.num(0).max(2);
                s.board[j].sd[1] += d.num(1).max(2);
            }
        }
    }

    /// Any card was played (a spell from the hand, or a minion `me`).
    pub(crate) fn mj_card_played(&mut self, s: &mut Seat, card: CardId, me: Option<u32>) {
        let db = self.db;
        let d = db.def(card);
        let tier = d.tier as i32;
        let spell = d.ctype == CardType::Spell;
        for (e, k) in self.mj_holders(s, TwS::TourGroup) {
            if Some(e) == me {
                continue;
            }
            for m in s.board.iter_mut() {
                if db.def(m.card).tier as i32 >= tier {
                    m.buff(2 * k, 2 * k);
                }
            }
        }
        if tier >= 4 {
            for (e, k) in self.mj_holders(s, TwS::Raider) {
                if Some(e) == me {
                    continue;
                }
                for m in s.board.iter_mut().filter(|m| db.def(m.card).races & race::PIRATE != 0) {
                    m.buff(5 * k, 4 * k);
                }
            }
        }
        if tier <= 3 {
            for (e, _) in self.mj_holders(s, TwS::Painter) {
                if Some(e) == me {
                    continue;
                }
                if let Some(j) = ShopCtx::pos_of(s, e) {
                    let d = db.def(s.board[j].card);
                    s.board[j].sd[0] += d.num(0).max(1);
                    s.board[j].sd[1] += d.num(1).max(1);
                }
            }
        }
        if !spell {
            return;
        }
        if me.is_none() {
            self.mo_spell_cast(s);
        }
        for (e, k) in self.mj_holders(s, TwS::JungleKing) {
            if let Some(j) = ShopCtx::pos_of(s, e) {
                s.board[j].sd[0] += k;
                s.board[j].sd[1] += k;
            }
        }
        if d.spell_pool {
            for (_, k) in self.mj_holders(s, TwS::Terrorguard) {
                s.fx.fodder[0] = s.fx.fodder[0].saturating_add(2 * k as u8);
            }
            for (e, k) in self.mj_holders(s, TwS::Centurion) {
                let Some(j) = ShopCtx::pos_of(s, e) else { continue };
                if s.board[j].sd[3] >= 3 {
                    continue;
                }
                s.board[j].sd[3] += 1;
                for _ in 0..k {
                    let x = self.fresh(card);
                    self.give(s, x);
                }
            }
        }
        if is_spellcraft(d.spell) {
            for (e, k) in self.mj_holders(s, TwS::Secretary) {
                let Some(j) = ShopCtx::pos_of(s, e) else { continue };
                s.board[j].sd[2] += 1;
                if s.board[j].sd[2] >= 2 {
                    s.board[j].sd[2] = 0;
                    for _ in 0..k {
                        if let Some(c) = self.pool.random_spell(db, self.rng, s.tier, |_| true) {
                            let x = self.fresh(c);
                            self.give(s, x);
                        }
                    }
                }
            }
            for (e, k) in self.mj_holders(s, TwS::LavaLurker) {
                let Some(j) = ShopCtx::pos_of(s, e) else { continue };
                if s.board[j].sd[3] >= 2 || crate::spells::aim(d.spell) != crate::spells::Aim::Board(crate::spells::Filter::Any) {
                    continue;
                }
                s.board[j].sd[3] += 1;
                for _ in 0..k {
                    if let Some(j) = ShopCtx::pos_of(s, e) {
                        self.cast(s, card, j as u8);
                    }
                }
            }
        }
    }

    pub(crate) fn mj_eot(&mut self, s: &mut Seat, i: usize, t: TwS, k: i32, gifts: &mut Vec<Minion>) {
        let db = self.db;
        let me = s.board[i].eid;
        use TwS::*;
        match t {
            MurkEye => {
                for _ in 0..k {
                    let ids: Vec<u32> = s.board.iter().filter(|m| m.eid != me && m.has(kw::BATTLECRY)).map(|m| m.eid).collect();
                    for e in ids {
                        if let Some(j) = ShopCtx::pos_of(s, e) {
                            self.battlecry(s, j);
                        }
                    }
                }
            }
            Murky => {
                let d = db.def(s.board[i].card);
                let b = s.tw.battlecries;
                s.board[i].buff((d.bnum(0).max(2) + b) * k, (d.bnum(1).max(2) + b) * k);
            }
            Nalaa => {
                let n = (db.def(s.board[i].card).bnum(0).max(3) + s.fx.spells_turn) * k;
                for r in crate::shop::LOBBY_TRIBES.iter().copied().chain([race::ABERRATION]) {
                    let c: Vec<usize> = (0..s.board.len()).filter(|&j| db.def(s.board[j].card).races & r != 0).collect();
                    if let Some(&j) = self.rng.pick(&c) {
                        s.board[j].buff(n, n);
                    }
                }
            }
            Painter => {
                let (a, h) = (s.board[i].sd[0], s.board[i].sd[1]);
                for m in s.board.iter_mut() {
                    m.buff(a, h);
                }
            }
            Prismscale => {
                let c = db.id("BG28_169");
                for _ in 0..2 * k {
                    self.cast(s, c, 0);
                }
            }
            Sanctifier => {
                let c = db.id("BG33_817");
                let n = 1 + s.board.iter().filter(|m| m.has(kw::DIVINE_SHIELD)).count() as i32;
                for _ in 0..n * k {
                    self.cast(s, c, 0);
                }
            }
            Substrate => (0..k).for_each(|_| gifts.push(self.token("BG31_819"))),
            _ => self.mo_eot(s, i, t, k),
        }
    }

    pub(crate) fn mj_activate(&mut self, s: &mut Seat, i: usize, j: usize, t: TwS, k: i32) {
        let db = self.db;
        let me = s.board[i].eid;
        use TwS::*;
        match t {
            NetherConstruct => {
                for _ in 0..k {
                    for x in 0..crate::spells::shop_minions(db, s) {
                        let d = db.def(s.shop[x]);
                        let (a, h) = (d.atk + s.shop_buff[x].0, d.hp + s.shop_buff[x].1);
                        s.shop_buff[x].0 += a;
                        s.shop_buff[x].1 += h;
                    }
                }
            }
            Engineer => {
                let goldens = s.board.iter().filter(|m| m.golden).count() as i32;
                let mut gifts = Vec::new();
                let mut summons = Vec::new();
                for _ in 0..k {
                    let ids: Vec<u32> = s.board.iter().filter(|m| m.eid != me).map(|m| m.eid).collect();
                    for e in ids {
                        if let Some(p) = ShopCtx::pos_of(s, e) {
                            self.eot_minion(s, p, goldens, &mut gifts);
                        }
                        if let Some(p) = ShopCtx::pos_of(s, e) {
                            self.tw_eot(s, p, &mut gifts, &mut summons);
                        }
                    }
                }
                self.tw_eot_summons(s, summons);
                for x in gifts {
                    self.give(s, x);
                }
            }
            GemSmuggler => self.mj_gems_others(s, me, 2 * k),
            KThir => {
                let n = s.hand.len() as i32;
                while !s.hand.is_empty() {
                    let h = s.hand.len() - 1;
                    self.discard(s, h);
                }
                for m in s.board.iter_mut() {
                    m.buff(3 * n * k, 3 * n * k);
                }
            }
            Bloodbinder => (0..5 * k).for_each(|_| self.get_fresh(s, "BG20_GEM")),
            Clunker => {
                for _ in 0..3 * k {
                    s.tw.more.push(crate::timewarp::Wait::Magnetic);
                }
                self.tw_more(s);
            }
            Deliverer => {
                let free = s.discover.is_empty();
                self.discover_where(s, 4, |x| x.tier == 4 && x.golden.is_some());
                if free && !s.discover.is_empty() {
                    s.fx.disc_mode = crate::timewarp::DISC_GOLDEN;
                }
            }
            MirrorMage => {
                for _ in 0..k {
                    let c: Vec<CardId> = s.board.iter().filter(|m| db.def(m.card).tw == 0 && db.def(db.def(m.card).base.unwrap_or(m.card)).tw == 0)
                        .map(|m| db.def(m.card).base.unwrap_or(m.card)).collect();
                    if let Some(&c) = self.rng.pick(&c) {
                        let x = self.fresh(c);
                        self.give(s, x);
                    }
                }
            }
            Bandit => {
                if j < s.hand.len() {
                    self.discard(s, j);
                }
                let n = db.def(s.board[i].card).bnum(0).max(3) * k;
                for p in 0..s.board.len() {
                    self.play_gems(s, p, n, 0);
                }
            }
            BallOfMinions => {
                let (a, h) = (s.board[i].atk, s.board[i].hp);
                s.board[j].buff(a * k, h * k);
            }
            Mosher => {
                let h = db.def(s.board[i].card).bnum(1).max(30) * k;
                s.board[j].buff(0, h);
                s.board[j].kw |= kw::RESILIENT;
            }
            _ => self.mo_activate(s, i, t),
        }
    }

    pub(crate) fn mj_sold(&mut self, s: &mut Seat, m: &Minion) {
        self.mo_sold(s, m);
        let db = self.db;
        let r = db.def(m.card).races;
        for (t, race_) in [(TwS::Mystic, race::MURLOC), (TwS::Trumpeter, race::ELEMENTAL)] {
            if r & race_ == 0 {
                continue;
            }
            for (e, k) in self.mj_holders(s, t) {
                let Some(j) = ShopCtx::pos_of(s, e) else { continue };
                // "(N left!)" counts down in sd[1]
                let d = db.def(s.board[j].card);
                s.board[j].sd[1] -= 1;
                if s.board[j].sd[1] > 0 {
                    continue;
                }
                s.board[j].sd[1] = d.bnum(0).max(1);
                if t == TwS::Mystic {
                    s.fx.spell_atk += d.bnum(2).max(1) * k;
                    s.fx.spell_hp += d.bnum(3).max(1) * k;
                } else {
                    for _ in 0..k {
                        if let Some(c) = self.random_card(s.tier, |d| d.races & race::ELEMENTAL != 0) {
                            let x = self.bought(s, c);
                            self.give(s, x);
                        }
                    }
                }
            }
        }
    }

    /// A card was bought (it's the last hand card if it fit).
    pub(crate) fn mj_bought(&mut self, s: &mut Seat, card: CardId) {
        self.mo_bought(s, card);
        let db = self.db;
        for (_, k) in self.mj_holders(s, TwS::Overfiend) {
            for m in s.board.iter_mut().filter(|m| db.def(m.card).races & race::DEMON != 0) {
                m.buff(5 * k, 5 * k);
            }
        }
        if db.def(card).races & race::ELEMENTAL != 0 {
            let (a, h) = match s.hand.last() { Some(x) if x.card == card => (x.atk, x.hp), _ => (db.def(card).atk, db.def(card).hp) };
            for (e, k) in self.mj_holders(s, TwS::Behemoth) {
                if let Some(j) = ShopCtx::pos_of(s, e) {
                    s.board[j].buff(a * k, h * k);
                }
            }
        }
    }

    pub(crate) fn mj_gold_spent(&mut self, s: &mut Seat, n: i32) {
        self.sc_gold_spent(s, n);
        let db = self.db;
        for t in [TwS::FlatTusk, TwS::ImpFiltrator] {
            for (e, k) in self.mj_holders(s, t) {
                let Some(j) = ShopCtx::pos_of(s, e) else { continue };
                // Gold spent so far in sd[1]; every {0} Gold triggers
                let d = db.def(s.board[j].card);
                let per = d.bnum(0).max(1);
                let (ba, bh) = (d.bnum(2).max(1), d.bnum(3).max(1));
                s.board[j].sd[1] += n;
                while s.board[j].sd[1] >= per {
                    s.board[j].sd[1] -= per;
                    if t == TwS::FlatTusk {
                        let q: Vec<u32> = s.board.iter().filter(|m| db.def(m.card).races & race::QUILBOAR != 0).map(|m| m.eid).collect();
                        for x in q {
                            if let Some(p) = ShopCtx::pos_of(s, x) {
                                self.play_gems(s, p, k, 0);
                            }
                        }
                    } else {
                        let (a, h) = (ba * k, bh * k);
                        s.fx.tavern_atk += a;
                        s.fx.tavern_hp += h;
                        for x in 0..crate::spells::shop_minions(db, s) {
                            s.shop_buff[x].0 += a;
                            s.shop_buff[x].1 += h;
                        }
                    }
                    if ShopCtx::pos_of(s, e) != Some(j) {
                        break;
                    }
                }
            }
        }
    }

    /// A Mech was played or Magnetized at `pos` (Interpreter).
    pub(crate) fn mj_mech_played(&mut self, s: &mut Seat, pos: usize) {
        let db = self.db;
        let me = s.board.get(pos).map(|m| m.eid).unwrap_or(0);
        for (e, k) in self.mj_holders(s, TwS::Interpreter) {
            if e == me {
                continue;
            }
            for m in s.board.iter_mut().filter(|m| db.def(m.card).races & race::MECH != 0) {
                m.buff(6 * k, 6 * k);
            }
        }
    }

    /// Wargear was magnetized onto `pos`: the target's stats double.
    pub(crate) fn mj_magnetized(&mut self, s: &mut Seat, pos: usize, magnet: CardId) {
        self.mo_magnetized(s, pos, magnet);
        if pos < s.board.len() && self.db.def(magnet).sfx == Sfx::Tw(TwS::Wargear) {
            let k = if self.db.def(magnet).is_golden() { 2 } else { 1 };
            for _ in 0..k {
                let (a, h) = (s.board[pos].atk, s.board[pos].hp);
                s.board[pos].buff(a, h);
            }
        }
    }

    /// After a Refresh filled the Tavern (buffs set): Kil'jaeden's Demons, Looter's Bounties.
    pub(crate) fn mj_after_refill(&mut self, s: &mut Seat) {
        let db = self.db;
        for (e, k) in self.mj_holders(s, TwS::Kiljaeden) {
            let b = ShopCtx::pos_of(s, e).map(|j| s.board[j].sd[0]).unwrap_or(11);
            for _ in 0..2 * k {
                if let Some(c) = self.random_card(s.tier, |d| d.races & race::DEMON != 0) {
                    let at = crate::spells::shop_minions(db, s);
                    let tb = self.tavern_buff(s, c);
                    s.shop.insert(at, c);
                    s.shop_buff.insert(at, (tb.0 + b, tb.1 + b));
                    s.shop_disc.insert(at, 0);
                }
            }
        }
        if !self.mj_holders(s, TwS::Looter).is_empty() {
            let mut i = 0;
            let mut bounties = 0;
            while i < crate::spells::shop_minions(db, s) {
                if db.def(s.shop[i]).tier <= 2 {
                    let c = s.shop.remove(i);
                    s.shop_buff.remove(i);
                    s.shop_disc.remove(i);
                    self.pool.put_back(db, c);
                    bounties += 1;
                } else {
                    i += 1;
                }
            }
            for _ in 0..bounties {
                let id = *self.rng.pick(&crate::spells::BOUNTIES).unwrap();
                s.shop.push(db.id(id));
                s.shop_buff.push((0, 0));
                s.shop_disc.push(0);
            }
        }
    }

    /// Price changes from Timewarped auras: Concierge (stat spells), Future Fighter
    /// (Battlecry minions).
    pub fn mj_discount(&self, s: &Seat, c: CardId) -> i32 {
        let db = self.db;
        let d = db.def(c);
        let t = if d.ctype == CardType::Minion && d.kw & kw::BATTLECRY != 0 {
            TwS::FutureFighter
        } else if d.ctype == CardType::Spell && crate::spells::gives_stats(d) {
            TwS::Concierge
        } else {
            return 0;
        };
        s.board.iter().filter(|m| db.def(m.card).sfx == Sfx::Tw(t)).map(gk).sum()
    }

    /// A card `x` was discarded: Voidpriest copies it, Converter improves.
    pub(crate) fn mj_discarded(&mut self, s: &mut Seat, x: &Minion) {
        let db = self.db;
        for m in s.board.iter_mut().chain(s.hand.iter_mut()) {
            if db.def(m.card).sfx == Sfx::Tw(TwS::Converter) {
                let k = gk(m);
                m.sd[0] += k;
                m.sd[1] += k;
            }
        }
        for (e, k) in self.mj_holders(s, TwS::Voidpriest) {
            let Some(j) = ShopCtx::pos_of(s, e) else { continue };
            if s.board[j].sd[3] >= 3 {
                continue;
            }
            s.board[j].sd[3] += 1;
            for _ in 0..k {
                if s.hand.len() < HAND_MAX {
                    let c = self.fresh(x.card);
                    s.hand.push(c);
                }
            }
        }
    }

    /// The player Refreshed: Pioneer's countdown (`sd[0]` left of every {1}).
    pub(crate) fn mj_refreshed(&mut self, s: &mut Seat) {
        let db = self.db;
        for (e, k) in self.mj_holders(s, TwS::Pioneer) {
            let Some(j) = ShopCtx::pos_of(s, e) else { continue };
            s.board[j].sd[0] -= 1;
            if s.board[j].sd[0] > 0 {
                continue;
            }
            s.board[j].sd[0] = db.def(s.board[j].card).bnum(1).max(1);
            for _ in 0..k {
                let id = *self.rng.pick(&SPELLCRAFT).unwrap();
                self.get_fresh(s, id);
            }
        }
    }

    /// Converter made now: the discards so far.
    pub(crate) fn mj_dynamic(&self, s: &Seat, m: &mut Minion) {
        if self.db.def(m.card).sfx == Sfx::Tw(TwS::Converter) {
            let k = gk(m);
            m.sd[0] += k * s.fx.discards;
            m.sd[1] += k * s.fx.discards;
        }
    }

    pub(crate) fn mj_consumed(&mut self, s: &mut Seat, x: &Minion) {
        for (e, k) in self.mj_holders(s, TwS::Shivarra) {
            if let Some(j) = ShopCtx::pos_of(s, e) {
                s.board[j].buff(x.atk * k, x.hp * k);
            }
        }
    }

    /// A Blood Gem was played on board minion `i` (Endurer: Resilient until next turn).
    pub(crate) fn mj_gem_played(&mut self, s: &mut Seat, i: usize) {
        let db = self.db;
        if !s.board.iter().any(|m| db.def(m.card).sfx == Sfx::Tw(TwS::Endurer)) {
            return;
        }
        for (e, _) in self.mj_holders(s, TwS::Endurer) {
            let Some(j) = ShopCtx::pos_of(s, e) else { continue };
            if s.board[j].sd[3] >= 3 || i >= s.board.len() {
                continue;
            }
            s.board[j].sd[3] += 1;
            if !s.board[i].has(kw::RESILIENT) {
                s.board[i].kw |= kw::RESILIENT;
                s.board[i].temp |= kw::RESILIENT;
            }
        }
    }

    /// Start of turn: per-turn counters, Kil'jaeden upgrades, Spellcraft spells.
    pub(crate) fn mj_start_turn(&mut self, s: &mut Seat) {
        let db = self.db;
        s.tw.slab.clear();
        self.mo_start_turn(s);
        let mut get = Vec::new();
        for m in s.board.iter_mut() {
            let Some(t) = sfx_of(db, m) else { continue };
            if per_turn(t) {
                m.sd[3] = 0;
            }
            match t {
                TwS::Kiljaeden => m.sd[0] += 2 * gk(m),
                TwS::Glowscale => get.push(if m.golden { "BG34_Giant_035t_G" } else { "BG34_Giant_035t" }),
                TwS::Summoner => get.push(if m.golden { "BG34_Giant_324_Gt" } else { "BG34_Giant_324t" }),
                _ => {}
            }
        }
        for id in get {
            if db.idx.contains_key(id) {
                self.get_fresh(s, id);
            }
        }
    }

    /// Timewarped Summoning: Tavern minions become ones of the target's type (same Tier).
    pub(crate) fn mj_summoning(&mut self, s: &mut Seat, ti: usize) {
        let db = self.db;
        let r = db.def(s.board[ti].card).races;
        if r == 0 {
            return;
        }
        for i in 0..crate::spells::shop_minions(db, s) {
            let old = s.shop[i];
            let t = db.def(old).tier;
            if db.def(old).races & r != 0 {
                continue;
            }
            if let Some(c) = self.random_card(t, |x| x.tier == t && x.races & r != 0) {
                s.shop[i] = c;
                self.pool.put_back(db, old);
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

fn get_cards(c: &mut Combat, side: usize, id: &str, n: usize) {
    let card = c.db.id(id);
    for _ in 0..n {
        c.sides[side].gains.cards.push(card);
    }
    cards_to_hand(c, side, n);
}

/// "A friendly minion of each type" (random per type; All counts for each).
fn each_type(c: &mut Combat, side: usize, except: u32) -> Vec<usize> {
    let mut out = Vec::new();
    for r in crate::shop::LOBBY_TRIBES.iter().copied().chain([race::ABERRATION]) {
        let cands: Vec<usize> = (0..c.sides[side].board.len())
            .filter(|&j| c.sides[side].board[j].alive() && c.sides[side].board[j].eid != except && c.db.def(c.sides[side].board[j].card).races & r != 0).collect();
        if let Some(&j) = c.rng.pick(&cands) {
            out.push(j);
        }
    }
    out
}

pub fn deathrattle(c: &mut Combat, side: usize, pos: usize, m: &Minion, t: TwF) -> usize {
    let k = ck(m);
    let db = c.db;
    use TwF::*;
    match t {
        Amalgadon => {
            let p = c.db.id("BG_UNG_999t2t1");
            return c.summon_n(side, pos, p, 2 * k);
        }
        Caretaker => {
            let sk = c.db.id(if m.golden { "BG_ICC_026t_G" } else { "BG_ICC_026t" });
            let placed = c.summon_n(side, pos, sk, 5);
            let left = 5 - placed as i32;
            if left > 0 {
                undead_this_game(c, side, left * k as i32);
            }
            return placed;
        }
        Converter => buff_deity(c, side, m.sd[0], m.sd[1]),
        LilQuilboar => c.gems_on_all(side, 3 * k as i32, None, |db, x| db.def(x.card).races & race::QUILBOAR != 0),
        Phalanx => {
            let (a, h) = (m.sd[0], m.sd[1]);
            for j in each_type(c, side, m.eid) {
                let x = &mut c.sides[side].board[j];
                x.buff(a, h);
                let e = x.eid;
                c.sides[side].gains.perm.push((e, a, h));
            }
        }
        Plunderer => c.sides[side].gains.max_gold += db.def(m.card).bnum(0).max(2) * k as i32,
        Replicator => {
            // "Discard your {0} right-most cards to summon a (Golden) Replicator": the
            // discard pays for the summon, so an emptied hand ends the chain (two
            // Replicators trading used to loop until the step limit). Golden: one golden copy.
            let n = db.def(m.card).bnum(0).max(1) as usize;
            if c.sides[side].hand.len() < n {
                return 0;
            }
            let keep = c.sides[side].hand.len() - n;
            c.sides[side].hand.truncate(keep);
            c.sides[side].gains.discard_right += n as i32;
            return c.summon_n(side, pos, m.card, 1);
        }
        Riplash => {
            c.sides[side].gains.last_spell += k as i32;
            cards_to_hand(c, side, k);
        }
        Stormcloud => get_cards(c, side, "BGS_123", k),
        SweetTooth => get_cards(c, side, "BG36_303", k),
        ThunderKnight => get_cards(c, side, "BG37_894", k),
        Mount => get_cards(c, side, "BG37_311", k),
        TideRazor => {
            let tier = c.sides[side].tier;
            let pirates: Vec<CardId> = db.pooled.iter().copied().filter(|&x| {
                let d = db.def(x);
                d.pool && d.ctype == CardType::Minion && d.base.is_none() && d.races & race::PIRATE != 0 && d.tier <= tier
            }).collect();
            let n = db.def(m.card).bnum(0).max(4) as usize * k;
            let mut placed = 0;
            for _ in 0..n {
                if let Some(&p) = c.rng.pick(&pirates) {
                    placed += c.summon_n(side, pos + placed, p, 1);
                }
                c.sides[side].gains.randoms.push(Rand::Race(race::PIRATE));
            }
            cards_to_hand(c, side, n);
            return placed;
        }
        Nightmare => {
            let base = db.def(m.card).base.unwrap_or(m.card);
            for _ in 0..k {
                let cands: Vec<usize> = (0..c.sides[side].board.len()).filter(|&j| {
                    let x = &c.sides[side].board[j];
                    x.alive() && x.eid != m.eid && db.def(x.card).races & race::UNDEAD != 0
                }).collect();
                if let Some(&j) = c.rng.pick(&cands) {
                    c.sides[side].board[j].attached.push(Attached::TempSummon { card: base });
                }
            }
        }
        TwF::Sargeras | TwF::HighkeeperRa | TwF::Salvager | TwF::Shredder => return crate::morefx::deathrattle(c, side, pos, m, t),
        SpawnOfNzoth => buff_deity(c, side, m.atk * k as i32, 0),
        Warghoul => {
            for _ in 0..k {
                let adj: Vec<usize> = [pos.wrapping_sub(1), pos].iter().copied().filter(|&j| {
                    c.sides[side].board.get(j).map(|x| x.alive() && x.has_deathrattle() && c.db.def(x.card).fx != Fx::Tw(Warghoul)).unwrap_or(false)
                }).collect();
                if let Some(&j) = c.rng.pick(&adj) {
                    let x = c.sides[side].board[j].clone();
                    c.trigger_deathrattles(side, j + 1, &x);
                }
            }
        }
        _ => return crate::starcraft::deathrattle(c, side, pos, m, t),
    }
    0
}

pub fn rally(c: &mut Combat, s: usize, m: &Minion, t: TwF) {
    let k = ck(m);
    let db = c.db;
    let Some(ai) = c.sides[s].board.iter().position(|x| x.eid == m.eid) else { return };
    use TwF::*;
    match t {
        Collector => {
            if c.sides[s].board.iter().any(|x| x.eid != m.eid && x.alive() && x.golden) {
                c.sides[s].board[ai].kw |= kw::DIVINE_SHIELD;
            }
        }
        SeaGlass => {
            if c.sides[s].board[ai].sd[3] < db.def(m.card).bnum(1).max(2) {
                c.sides[s].board[ai].sd[3] += 1;
                for _ in 0..k {
                    let x = &mut c.sides[s].board[ai];
                    let (a, h) = (x.atk, x.hp);
                    x.buff(a, h);
                }
            }
        }
        Bonker => {
            let n = db.def(m.card).bnum(0).max(2) * k as i32;
            let b = c.sides[s].bonus;
            let (a, h) = (n * (1 + b.gem_atk), n * (1 + b.gem_hp));
            c.gems_on_all(s, n, Some(m.eid), |_, _| true);
            let ids: Vec<u32> = c.sides[s].board.iter().filter(|x| x.eid != m.eid && x.alive()).map(|x| x.eid).collect();
            for e in ids {
                c.sides[s].gains.perm.push((e, a, h));
            }
        }
        Mount => get_cards(c, s, "BG37_311", k),
        Greenskeeper => {
            // the Deathrattle half only (Battlecries don't run in combat)
            for _ in 0..k {
                let b = &c.sides[s].board;
                let Some(j) = (0..b.len()).rev().find(|&j| b[j].alive() && b[j].eid != m.eid && b[j].has_deathrattle()) else { break };
                let x = c.sides[s].board[j].clone();
                c.trigger_deathrattles(s, j + 1, &x);
            }
        }
        _ => {}
    }
}

pub fn avenge_threshold(db: &crate::cards::CardDb, m: &Minion, t: TwF) -> Option<i32> {
    match t {
        TwF::CageGnawer | TwF::Stormcloud => Some(db.def(m.card).bnum(0).max(3)),
        _ => crate::starcraft::avenge_threshold(db, m, t),
    }
}

pub fn avenge(c: &mut Combat, side: usize, m: &Minion, t: TwF) {
    let k = ck(m);
    match t {
        TwF::CageGnawer => {
            let b = c.sides[side].bonus;
            for _ in 0..k {
                crate::effects::beasts_this_game(c, side, 2 + b.spell_atk, 2 + b.spell_hp);
            }
        }
        TwF::Stormcloud => get_cards(c, side, "BGS_123", k),
        _ => crate::starcraft::avenge(c, side, m, t),
    }
}

pub fn start_of_combat(c: &mut Combat, side: usize, i: usize, t: TwF) {
    let m = c.sides[side].board[i].clone();
    let k = ck(&m) as i32;
    let db = c.db;
    let n = c.sides[side].board.len();
    use TwF::*;
    match t {
        Hag => {
            if let Some(x) = c.sides[side].board.get_mut(i + 1) {
                if db.def(x.card).races & race::UNDEAD != 0 {
                    x.kw |= kw::REBORN;
                    let e = x.eid;
                    c.sides[side].full_reborn.push(e);
                }
            }
        }
        Immortal => {
            let (mut a, mut h) = (0, 0);
            for j in [i.wrapping_sub(1), i + 1] {
                if let Some(x) = c.sides[side].board.get(j) {
                    a += x.atk;
                    h += x.hp;
                }
            }
            c.sides[side].board[i].buff(a * k, h * k);
        }
        Mythrax => {
            let mut used = 0u16;
            let (mut a, mut h, mut got) = (0, 0, 0);
            for j in 0..n {
                let x = &c.sides[side].board[j];
                let r = db.def(x.card).races;
                if got == 3 || j == i || r == 0 || db.def(x.card).fx == Fx::Tw(Mythrax) {
                    continue;
                }
                let new = r & !used;
                if new == 0 {
                    continue;
                }
                used |= new & new.wrapping_neg();
                a += x.atk;
                h += x.hp;
                got += 1;
            }
            c.sides[side].board[i].buff(a * k, h * k);
        }
        Bubblebot => {
            for _ in 0..k {
                for j in [i.wrapping_sub(1), i + 1] {
                    if let Some(x) = c.sides[side].board.get_mut(j) {
                        x.kw |= kw::DIVINE_SHIELD;
                    }
                }
            }
        }
        Chameleon => {
            if i > 0 {
                let src = c.sides[side].board[i - 1].clone();
                let x = &mut c.sides[side].board[i];
                x.card = src.card;
                x.golden = src.golden;
                x.atk = src.atk;
                x.hp = src.hp;
                x.max_hp = src.max_hp;
                x.kw = src.kw;
                x.sd = src.sd;
                x.attached = src.attached;
            }
        }
        EyeOfGorath => {
            if let Some(d) = c.sides[side].deity {
                c.sides[side].board[i].buff(d.atk * k, d.hp * k);
            }
        }
        Hawkstrider => {
            for _ in 0..k {
                let ids: Vec<u32> = c.sides[side].board.iter().filter(|x| x.eid != m.eid && x.alive() && x.has_deathrattle()).map(|x| x.eid).collect();
                for e in ids {
                    if let Some(j) = c.sides[side].board.iter().position(|x| x.eid == e) {
                        let x = c.sides[side].board[j].clone();
                        c.trigger_deathrattles(side, j + 1, &x);
                    }
                }
            }
        }
        Mrrrglr => {
            let (a, h) = c.sides[side].hand.iter().fold((0, 0), |(a, h), x| (a + x.atk, h + x.hp));
            for j in [i.wrapping_sub(1), i + 1] {
                if let Some(x) = c.sides[side].board.get_mut(j) {
                    if db.def(x.card).races & race::MURLOC != 0 {
                        x.buff(a * k, h * k);
                    }
                }
            }
        }
        _ => crate::morefx::start_of_combat(c, side, i, t),
    }
}

/// Minion `i` of `side` lost its Divine Shield, which blocked `amount` damage.
pub fn shield_popped(c: &mut Combat, side: usize, i: usize, amount: i32) {
    let db = c.db;
    let popped = c.sides[side].board[i].eid;
    let mut gem = 0;
    for x in c.sides[side].board.iter_mut() {
        if !x.alive() {
            continue;
        }
        let k = ck(x) as i32;
        match db.def(x.card).fx {
            Fx::Tw(TwF::Hardlight) => x.atk += amount * k,
            Fx::Tw(TwF::Gemsplitter) => gem += db.def(x.card).bnum(0).max(1) * k,
            Fx::Tw(TwF::Mecherel) if x.eid != popped => x.kw |= kw::DIVINE_SHIELD,
            _ => {}
        }
    }
    if gem > 0 {
        c.sides[side].bonus.gem_atk += gem;
        c.sides[side].gains.gem.0 += gem;
    }
}

/// Friendly minions died: Sabercat.
pub fn deaths(c: &mut Combat, side: usize, dead: &[(usize, Minion)]) {
    let dr = dead.iter().filter(|(_, m)| m.has_deathrattle()).count() as i32;
    if dr == 0 {
        return;
    }
    let db = c.db;
    let n: i32 = c.sides[side].board.iter().filter(|x| x.alive() && db.def(x.card).fx == Fx::Tw(TwF::Sabercat))
        .map(|x| db.def(x.card).bnum(0).max(2) * ck(x) as i32).sum();
    if n > 0 {
        c.sides[side].gains.spell_buff.0 += n * dr;
        c.sides[side].bonus.spell_atk += n * dr;
    }
}

/// `n` Deathrattles triggered: Ghoul-acabra.
pub fn deathrattles_triggered(c: &mut Combat, side: usize, n: i32) {
    let db = c.db;
    let mut total = (0, 0);
    for x in c.sides[side].board.iter() {
        if x.alive() && db.def(x.card).fx == Fx::Tw(TwF::Ghoulacabra) {
            let d = db.def(x.card);
            let k = ck(x) as i32;
            total.0 += d.bnum(0).max(4) * k * n;
            total.1 += d.bnum(1).max(3) * k * n;
        }
    }
    if total == (0, 0) {
        return;
    }
    let mut perm = Vec::new();
    for x in c.sides[side].board.iter_mut().filter(|x| x.alive()) {
        x.buff(total.0, total.1);
        perm.push((x.eid, total.0, total.1));
    }
    c.sides[side].gains.perm.extend(perm);
}

/// `side` summoned the minion at `pos`: Jungle King buffs Beasts.
pub fn on_summon(c: &mut Combat, side: usize, pos: usize) {
    crate::morefx::on_summon(c, side, pos);
    let db = c.db;
    if db.def(c.sides[side].board[pos].card).races & race::BEAST == 0 {
        return;
    }
    let e = c.sides[side].board[pos].eid;
    let (a, h) = c.sides[side].board.iter().filter(|x| x.eid != e && x.alive() && db.def(x.card).fx == Fx::Tw(TwF::JungleKing))
        .fold((0, 0), |(a, h), x| (a + x.sd[0], h + x.sd[1]));
    c.sides[side].board[pos].buff(a, h);
}

/// Timewarped Poet on the board: all friendly Dragons keep what they gain (factor).
pub fn poet_factor(db: &crate::cards::CardDb, board: &[Minion]) -> i32 {
    board.iter().filter(|m| db.def(m.card).fx == Fx::Tw(TwF::Poet)).map(|m| ck(m) as i32).max().unwrap_or(0)
}
