//! Heroes and hero powers.
//!
//! A seat has one hero (`Seat.hero`): its hero power, the power's current cost, uses this
//! turn and counters. At the start of the game each player is offered 4 heroes (measured:
//! 4 in every logged game), drawn without repeats across the lobby from the heroes this
//! module implements (`IMPLEMENTED`), so self-play never plays a hero whose power does
//! nothing. Tribe heroes (BACON_SUBSET_*) need their tribe in the lobby; Duos-only heroes
//! appear only in Duos; Murloc Holmes is excluded from Duos (docs/coach/heroes-s15.md).
//!
//! Health and armor: 30 Health (Patchwerk +30). Armor from the card: ARMOR in solo,
//! TAG_3206 in Duos (it matches the Duos armor table in docs/coach/duos.md; heroes without
//! it get solo − 2, my judgement). A Duos team's armor is the sum of both heroes'.
//!
//! Active powers are used with `Action::HeroPower(t)`; `t` is a board index, a hand index
//! (Drest'agath), a Tavern index (Tavern targets), `HP_SHOP + i` for Malygos's Tavern
//! targets, or `a * 8 + b` for Vol'jin's two minions. Untargeted powers use 0.
//!
//! Assumptions (my judgement; check against logs when a game shows the hero):
//! - Powers are once per turn unless the text says otherwise; "Unlocks" gates are the
//!   text's Tier or Turn.
//! - Counters that "get" something repeat after resetting (Flurgl, Guff, Kael'thas,
//!   Ini, Loh, Eudora's Digs, Edwin's improvement, Saurfang's improvement).
//! - C'Thun: 1 + N buffs at the end of turn, N = 1 on turn 1, +1 each turn.
//! - Deryl's hats are +1/+1 each; a sold minion's hats go to a random friendly minion.
//! - Malygos and Jandice replace with plain cards; Jandice's minion goes to the Tavern
//!   with its buffs. Mutanus spits onto the strongest other minion.
//! - Cenarius raises maximum Gold from the next turn. Kragg's Gold starts at 2.
//! - Rat King's type starts random among the lobby's tribes and moves to the next each turn.
//! - Galakrond Discovers from one Tier above the chosen minion; the pick replaces it.
//! - Kurtrus copies the most recently bought of the 3 minions.
//! - Yogg-Saron casts a random Tavern spell of your Tier or lower on a random target.
//! - Aranna's free minion and Tae'thelan's free spell apply to the price shown.
//! - Bot use of active powers follows simple value rules (`choice`).

use crate::cards::{kw, race, CardDb, CardId, CardType};
use crate::minion::Minion;
use crate::rng::Rng;
use crate::shop::{Action, Seat, ShopCtx, BOARD_MAX, HAND_MAX, MAX_TIER};
use crate::shopfx::ToPartner;

/// Eternus's locks last until the Gold is spent (not counted down).
pub const ETERNUS_LOCK: u8 = 250;

/// Offset of Tavern targets for powers that can also target the board (Malygos).
pub const HP_SHOP: u8 = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Hp {
    #[default]
    None,
    // active
    Alexstrasza, Eudora, Hooktusk, Blackthorn, Hollidae, Drestagath, Edwin, Elise, Nobundo,
    Cenarius, George, Toki, Inge, Jandice, Kithix, Bazhial, Goya, Maiev, Malygos,
    Millificent, Mutanus, Patches, Pyramad, Reno, Shudderwock, Kragg, SnakeEyes, Jailer,
    LichKing, RatKing, Vanessa, Xyrella, YShaarj, Zephrys, Zerek, Togwaggle, Tess, Chromie,
    Galakrond, Cookie, Voljin, Teron, Rafaam,
    // passive (shop)
    AFKay, Hoggarr, CThun, Chenvaala, ChoGall, Deryl, Dinotamer, Othaar, Omu, Flurgl, Guff,
    Ini, Kaelthas, Kurtrus, Mukla, Millhouse, Nozdormu, Saurfang, Patchwerk, Rakanishu,
    Ragnaros, Sulfuras, Voone, Sindragosa, Taethelan, Gallywix, Ysera, Yogg, Aranna, Loh,
    Curator,
    // passive (Timewarp)
    Clocksworth, Murozond, Morchie, Eternus,
    // passive (combat)
    AlAkir, Deathwing, Greybough, Illidan, DrekThar, Vanndar, Ozumat, Rokara, Onyxia,
    // later batch (see `heroes2`): active
    Scabbs, Floop, Tavish, Sylvanas, Akazamzarak, NagaConquest, Brukan, Barov, Cariel, Galewing,
    // later batch: passive
    Sneed, NZoth, Thorim, Nameless, Genn, Wagtoggle, Varden, Azshara, Jaraxxus, NetherPortal,
    Finley, Faelin, Nguyen, Bigglesworth, Holmes, Vashj, Tamsin, Enhanceo,
    // Darkmoon (see `darkmoon`)
    Tickatus, Silas,
    // Dark Gifts (see `darkgift`)
    Xavius, Trastath,
    // StarCraft (see `starcraft`)
    Raynor, Artanis, Kerrigan,
    // Quests (see `quests`)
    Denathrius,
    // Buddies (see `buddies`)
    Etc,
    // Trinkets (see `trinkets`)
    Marin, Buttons,
}

pub fn classify(id: &str) -> Hp {
    use Hp::*;
    match id {
        "TB_BaconShop_HP_064" => Alexstrasza, "TB_BaconShop_HP_074" => Eudora,
        "TB_BaconShop_HP_075" => Hooktusk, "BG20_HERO_103p" => Blackthorn,
        "BG28_HERO_801p" => Hollidae, "BG36_HERO_000p" => Drestagath,
        "TB_BaconShop_HP_001" => Edwin, "TB_BaconShop_HP_047" => Elise,
        "BG31_HERO_003p" => Nobundo, "BG32_HERO_001p" => Cenarius,
        "TB_BaconShop_HP_010" => George, "TB_BaconShop_HP_028" => Toki,
        "BG26_HERO_102p" => Inge, "TB_BaconShop_HP_084" => Jandice,
        "BG36_HERO_002p" => Kithix, "TB_BaconShop_HP_049" => Bazhial,
        "BGDUO_HERO_104p" => Goya, "TB_BaconShop_HP_068" => Maiev,
        "TB_BaconShop_HP_052" => Malygos, "TB_BaconShop_HP_015" => Millificent,
        "BG20_HERO_301p" => Mutanus, "TB_BaconShop_HP_072" => Patches,
        "TB_BaconShop_HP_040" => Pyramad, "TB_BaconShop_HP_046" => Reno,
        "TB_BaconShop_HP_022" => Shudderwock, "TB_BaconShop_HP_076" => Kragg,
        "BG28_HERO_400p" => SnakeEyes, "TB_BaconShop_HP_702t" => Jailer,
        "TB_BaconShop_HP_024" => LichKing, "TB_BaconShop_HP_041" => RatKing,
        "BG37_HERO_300p" => Vanessa, "BG20_HERO_101p" => Xyrella,
        "TB_BaconShop_HP_103" => YShaarj, "TB_BaconShop_HP_102" => Zephrys,
        "BG31_HERO_005p" => Zerek, "BG23_HERO_305p" => Togwaggle,
        "TB_BaconShop_HP_077" => Tess, "BG34_HERO_001p" => Chromie,
        "TB_BaconShop_HP_011" => Galakrond, "BG21_HERO_020p" => Cookie,
        "BG20_HERO_201p" => Voljin, "BG25_HERO_103p" => Teron, "TB_BaconShop_HP_053" => Rafaam,
        "TB_BaconShop_HP_044" => AFKay, "BG26_HERO_101p" => Hoggarr,
        "TB_BaconShop_HP_104" => CThun, "TB_BaconShop_HP_088" => Chenvaala,
        "BGDUO_HERO_222p" | "BGDUO_HERO_223p" => ChoGall, "TB_BaconShop_HP_042" => Deryl,
        "TB_BaconShop_HP_048" => Dinotamer, "BG31_HERO_006p" => Othaar,
        "TB_BaconShop_HP_082" => Omu, "TB_BaconShop_HP_056" => Flurgl,
        "BG20_HERO_242p" => Guff, "BG22_HERO_200p" => Ini, "TB_BaconShop_HP_066" => Kaelthas,
        "BG20_HERO_280p5" => Kurtrus, "TB_BaconShop_HP_038" => Mukla,
        "TB_BaconShop_HP_054" => Millhouse, "TB_BaconShop_HP_063" => Nozdormu,
        "BG20_HERO_102p" => Saurfang, "TB_BaconShop_HP_035" => Patchwerk,
        "TB_BaconShop_HP_085t" => Rakanishu, "TB_BaconShop_HP_087" => Ragnaros,
        "TB_BaconShop_HP_087t" => Sulfuras, "BG26_HERO_104p" => Voone,
        "TB_BaconShop_HP_014" => Sindragosa, "BG28_HERO_800p" => Taethelan,
        "TB_BaconShop_HP_008" => Gallywix, "TB_BaconShop_HP_062" => Ysera,
        "TB_BaconShop_HP_039t" => Yogg, "TB_BaconShop_HP_065" => Aranna,
        "BG33_HERO_001p_ALT" => Loh, "TB_BaconShop_HP_033" => Curator,
        "BG34_HERO_002p" => Clocksworth, "BG34_HERO_000p" => Murozond,
        "BG34_HERO_004p" => Morchie, "BG37_HERO_301p" => Eternus,
        "TB_BaconShop_HP_086" => AlAkir, "TB_BaconShop_HP_061" => Deathwing,
        "TB_BaconShop_HP_107" => Greybough, "TB_BaconShop_HP_069" => Illidan,
        "BG22_HERO_002p" => DrekThar, "BG22_HERO_003p" => Vanndar,
        "BG23_HERO_201p" => Ozumat, "BG20_HERO_100p" => Rokara, "BG22_HERO_305p" => Onyxia,
        _ => crate::heroes2::classify(id),
    }
}

/// Is the power used with `Action::HeroPower`?
pub fn is_active(hp: Hp) -> bool {
    use Hp::*;
    matches!(hp, Alexstrasza | Eudora | Hooktusk | Blackthorn | Hollidae | Drestagath | Edwin
        | Elise | Nobundo | Cenarius | George | Toki | Inge | Jandice | Kithix | Bazhial | Goya
        | Maiev | Malygos | Millificent | Mutanus | Patches | Pyramad | Reno | Shudderwock
        | Kragg | SnakeEyes | Jailer | LichKing | RatKing | Vanessa | Xyrella | YShaarj
        | Zephrys | Zerek | Togwaggle | Tess | Chromie | Galakrond | Cookie | Voljin | Teron
        | Rafaam) || crate::heroes2::is_active(hp)
}

/// Uses per turn.
fn uses_per_turn(hp: Hp) -> u8 {
    match hp {
        Hp::Blackthorn | Hp::Inge | Hp::Malygos => 2,
        _ => 1,
    }
}

/// Community ratings (bg-lab, 2026-12-11; expert opinion, not win rates) used by the
/// rule bot's hero pick. Unlisted heroes count 6.0.
pub fn rating(name: &str) -> f32 {
    match name {
        "Madam Goya" => 8.5, "Master Nguyen" => 8.4, "Morchie" => 8.3,
        "Sylvanas Windrunner" => 7.8, "Forest Lord Cenarius" => 7.7, "Aranna Starseeker" => 7.6,
        "Zerek, Master Cloner" => 7.4, "The Lich King" => 7.4, "Trade Prince Gallywix" => 7.3,
        "Sindragosa" => 7.3, "Teron Gorefiend" => 7.3, "Rock Master Voone" => 7.2,
        "Dinotamer Brann" => 7.2, "The Jailer" => 7.2, "A. F. Kay" => 7.2,
        "Drest'agath" => 7.0, "Forest Warden Omu" => 7.0, "Reno Jackson" => 6.9,
        "Kith'ix" => 6.9, "Vanessa the Ringleader" => 6.9, "Patchwerk" => 6.8,
        "Yogg-Saron, Hope's End" => 6.8, "Skycap'n Kragg" => 6.6, "Galakrond" => 5.9,
        "Captain Eudora" => 5.4, "Gall" => 4.3, "Cho" => 4.2, "Malygos" => 3.5,
        "Patches the Pirate" => 3.4, "King Mukla" => 2.9, "C'Thun" => 2.3,
        "Millhouse Manastorm" => 2.2, "Rokara" => 2.1,
        _ => 6.0,
    }
}

/// A seat's hero and hero-power state.
#[derive(Clone, Debug, Default)]
pub struct HeroState {
    /// 0: no hero (tests, tools).
    pub hero: CardId,
    pub power: CardId,
    pub hp: Hp,
    /// Current Gold cost of the power (before `disc`).
    pub cost: i32,
    /// Cost reduction for the next use (Patches, Nobundo, Togwaggle).
    pub disc: i32,
    pub uses: u8,
    /// Per-hero counters (see the functions below).
    pub sd: [i32; 4],
    /// Once per game: used.
    pub spent: bool,
    /// Minions bought this turn (Vanessa, Kurtrus) and the last one's card.
    pub bought_turn: i32,
    pub last_bought: CardId,
    /// Deryl's hats: entity ids wearing one (a minion can wear several).
    pub hats: Vec<u32>,
    /// Vol'jin: Attack changes to undo at the start of the next turn.
    pub voljin: Vec<(u32, i32)>,
    /// Tess: the last opponent's board (card ids).
    pub last_opp: Vec<CardId>,
    /// Maiev: locked hand cards (eid, turns left).
    pub locked: Vec<(u32, u8)>,
    /// The power was used this turn (Y'Shaarj and Rafaam act in the next combat).
    pub armed: bool,
    /// Akazamzarak's Secrets (they stay until they trigger).
    pub secrets: Vec<crate::effects::Secret>,
    /// Minions that died last combat, both sides (Sylvanas).
    pub died: Vec<CardId>,
    /// Varden's frozen Tavern cards (Silas: the Tavern cards with a Ticket); Enhance-o's Tavern cards with their Bonus Keywords.
    pub kept: Vec<CardId>,
    pub marks: Vec<(CardId, u32)>,
}

impl HeroState {
    pub fn new(db: &CardDb, hero: CardId) -> Self {
        let power = db.def(hero).hero_power.unwrap_or(0);
        HeroState::with_power(db, hero, power)
    }

    /// A hero power on its own (`hero` may be 0: a second power from "Power of …").
    pub fn with_power(db: &CardDb, hero: CardId, power: CardId) -> Self {
        let d = db.def(power);
        let mut h = HeroState { hero, power, hp: d.hp_fx, cost: d.cost, ..Default::default() };
        h.sd = match h.hp {
            Hp::Edwin => [4, 2, 0, 0],
            Hp::Eudora => [4, 0, 0, 0],
            Hp::Kragg => [2, 0, 0, 0],
            Hp::Zephrys => [3, 0, 0, 0],
            Hp::CThun => [1, 0, 0, 0],
            Hp::ChoGall => [3, 0, 0, 0],
            Hp::Chenvaala | Hp::Kaelthas => [3, 0, 0, 0],
            Hp::Dinotamer => [4, 0, 0, 0],
            Hp::Flurgl => [5, 0, 0, 0],
            Hp::Guff => [20, 0, 0, 0],
            Hp::Ini => [9, 0, 0, 0],
            Hp::Saurfang => [3, 1, 0, 0],
            Hp::Rakanishu => [3, 1, 0, 0],
            Hp::Ragnaros => [12, 0, 0, 0],
            Hp::Voone => [3, 0, 0, 0],
            Hp::Taethelan => [2, 0, 0, 0],
            Hp::Aranna => [14, 0, 0, 0],
            Hp::Loh => [15, 0, 0, 0],
            Hp::Ozumat => [2, 0, 0, 0],
            Hp::Vanessa => [1, 0, 0, 0],
            Hp::Eternus => [d.num(0).max(1), 0, 0, 0],
            _ => crate::heroes2::initial_sd(h.hp, d),
        };
        h
    }

    pub fn price(&self) -> i32 {
        (self.cost - self.disc).max(0)
    }
}

/// Heroes the engine implements: drafted heroes whose power is classified.
pub fn implemented(db: &CardDb) -> Vec<CardId> {
    (0..db.defs.len() as CardId)
        .filter(|&c| {
            let d = db.def(c);
            d.ctype == CardType::Hero && d.drafted && d.hero_power.map(|p| db.def(p).hp_fx != Hp::None).unwrap_or(false)
        })
        .collect()
}

/// Deal 4 heroes to each seat (no repeats in the lobby) and pick one per seat by rating
/// plus noise (so self-play sees every hero). Returns the picks.
pub fn deal(db: &CardDb, rng: &mut Rng, duos: bool, tribes: u16, seats: usize) -> Vec<CardId> {
    let mut cands: Vec<CardId> = implemented(db).into_iter().filter(|&c| {
        let d = db.def(c);
        (d.subset == 0 || d.subset & tribes != 0) && (duos || !d.duos_only)
            && !(duos && d.name == "Murloc Holmes")
    }).collect();
    rng.shuffle(&mut cands);
    let mut picks = Vec::with_capacity(seats);
    for k in 0..seats {
        let offer: Vec<CardId> = cands.iter().copied().skip(k * 4).take(4).collect();
        let offer = if offer.is_empty() { cands.iter().copied().take(4).collect() } else { offer };
        let pick = offer.iter().copied().max_by(|&a, &b| {
            let ra = rating(&db.def(a).name) + rng.below(1000) as f32 / 500.0;
            let rb = rating(&db.def(b).name) + rng.below(1000) as f32 / 500.0;
            ra.total_cmp(&rb)
        }).unwrap_or(0);
        picks.push(pick);
    }
    picks
}

/// Starting Health bonus (Patchwerk) and armor of a hero.
pub fn health_bonus(db: &CardDb, hero: CardId) -> i32 {
    if hero == 0 { 0 } else { db.def(hero).hp - 30 }
}

pub fn armor(db: &CardDb, hero: CardId, duos: bool) -> i32 {
    if hero == 0 { 0 } else if duos { db.def(hero).armor_duos } else { db.def(hero).armor }
}

fn tier_of(db: &CardDb, c: CardId) -> u8 {
    db.def(c).tier.clamp(1, 7)
}

impl ShopCtx<'_> {
    /// Give the seat its hero (start of the game): starting minions and fixed effects.
    pub fn set_hero(&mut self, s: &mut Seat, hero: CardId) {
        s.hero = HeroState::new(self.db, hero);
        self.hero_given(s);
    }

    /// A hero power was gained (start of the game, or "Power of …" with it in `s.hero`):
    /// starting minions and fixed effects.
    pub fn hero_given(&mut self, s: &mut Seat) {
        match s.hero.hp {
            Hp::Curator => {
                let x = self.token("TB_BaconShop_HP_033t");
                s.board.push(x);
            }
            Hp::Millhouse => s.tier_cost += 1,
            Hp::Rakanishu => {
                s.fx.spell_atk += 1;
                s.fx.spell_hp += 1;
            }
            Hp::RatKing => {
                let t: Vec<u16> = crate::shop::LOBBY_TRIBES.iter().copied().filter(|&r| self.pool.tribes & r != 0).collect();
                s.hero.sd[0] = self.rng.pick(&t).copied().unwrap_or(race::BEAST) as i32;
            }
            _ => self.h2_given(s),
        }
    }

    /// Legal `HeroPower` targets now.
    pub fn hero_targets(&self, s: &Seat, can_pass: bool, out: &mut Vec<Action>) {
        self.power_targets(s, &s.hero, false, can_pass, out);
    }

    /// Targets of power `h` (`second`: the "Power of …" one, as `HeroPower2`).
    pub fn power_targets(&self, s: &Seat, h: &HeroState, second: bool, can_pass: bool, out: &mut Vec<Action>) {
        if !is_active(h.hp) || h.uses >= uses_per_turn(h.hp) || s.gold < h.price() {
            return;
        }
        let db = self.db;
        let nb = s.board.len();
        let shop_n = crate::spells::shop_minions(db, s);
        let turn = s.turn;
        let push = |out: &mut Vec<Action>, t: usize| out.push(if second { Action::HeroPower2(t as u8) } else { Action::HeroPower(t as u8) });
        use Hp::*;
        match h.hp {
            Alexstrasza | Millificent if s.tier < 4 => {}
            Jailer if s.tier < 2 => {}
            Shudderwock if turn < 3 => {}
            Reno | Kragg | Zerek if h.spent => {}
            SnakeEyes if h.sd[0] > 0 => {}
            Zephrys if h.sd[0] <= 0 => {}
            Goya if !can_pass => {}
            Alexstrasza | Millificent | Eudora | Blackthorn | Hollidae | Elise | Nobundo | Cenarius
            | Toki | Patches | Pyramad | Kragg | SnakeEyes | RatKing | Vanessa | YShaarj
            | Togwaggle | Tess | Chromie | Rafaam => {
                if matches!(h.hp, Nobundo) && s.fx.last_spell == 0 {
                    return;
                }
                if matches!(h.hp, Pyramad) && shop_n == 0 {
                    return;
                }
                if matches!(h.hp, Tess) && h.last_opp.is_empty() {
                    return;
                }
                push(out, 0);
            }
            Hooktusk | Edwin | Inge | Cookie => (0..nb).for_each(|i| push(out, i)),
            George => (0..nb).filter(|&i| !s.board[i].has(kw::DIVINE_SHIELD)).for_each(|i| push(out, i)),
            LichKing => (0..nb).filter(|&i| !s.board[i].has(kw::REBORN)).for_each(|i| push(out, i)),
            Teron => (0..nb).filter(|&i| !s.board[i].marked).for_each(|i| push(out, i)),
            Reno => (0..nb).filter(|&i| !s.board[i].golden && db.def(s.board[i].card).golden.is_some()).for_each(|i| push(out, i)),
            Jandice if shop_n > 0 => (0..nb).filter(|&i| !s.board[i].golden).for_each(|i| push(out, i)),
            Goya => (0..nb).filter(|&i| !s.board[i].golden).for_each(|i| push(out, i)),
            Shudderwock => (0..nb).filter(|&i| db.def(s.board[i].card).kw & kw::BATTLECRY != 0).for_each(|i| push(out, i)),
            Jailer => (0..nb).filter(|&i| db.def(s.board[i].card).races & race::UNDEAD != 0).for_each(|i| push(out, i)),
            Mutanus if nb >= 2 => (0..nb).for_each(|i| push(out, i)),
            Zerek if nb < BOARD_MAX => (0..nb).filter(|&i| !db.def(s.board[i].card).id.contains("Giant")).for_each(|i| push(out, i)),
            Drestagath => (0..s.hand.len()).for_each(|i| push(out, i)),
            Kithix if s.hand.len() < HAND_MAX => push(out, 0),
            Bazhial | Xyrella | Maiev | Galakrond if s.hand.len() < HAND_MAX || matches!(h.hp, Galakrond) => {
                let n = if matches!(h.hp, Bazhial | Maiev) { s.shop.len() } else { shop_n };
                (0..n).for_each(|i| push(out, i));
            }
            Malygos => {
                (0..nb).for_each(|i| push(out, i));
                (0..shop_n).for_each(|i| push(out, HP_SHOP as usize + i));
            }
            Voljin if nb >= 2 => {
                for a in 0..nb.min(8) {
                    for b in (a + 1)..nb.min(8) {
                        push(out, a * 8 + b);
                    }
                }
            }
            _ => self.h2_targets(s, h).into_iter().for_each(|t| push(out, t)),
        }
        let _ = (shop_n, HAND_MAX);
    }

    /// Use the hero power on target `t` (see the module doc).
    pub fn hero_power(&mut self, s: &mut Seat, t: u8) {
        let db = self.db;
        let price = s.hero.price();
        s.gold -= price;
        s.stats.gold_spent += price;
        s.hero.uses += 1;
        s.hero.disc = 0;
        s.stats.hero_powers += 1;
        let ti = t as usize;
        let tier = s.tier;
        use Hp::*;
        match s.hero.hp {
            Alexstrasza => self.discover_where(s, tier, |x| x.races & race::DRAGON != 0),
            Millificent => self.discover_where(s, tier, |x| x.kw & kw::MAGNETIC != 0 && x.races & race::MECH != 0),
            Eudora => {
                s.hero.sd[0] -= 1;
                if s.hero.sd[0] <= 0 {
                    s.hero.sd[0] = 4;
                    if let Some(c) = self.random_card(tier, |x| x.golden.is_some()) {
                        let g = db.golden_of(c);
                        self.pool.put_back(db, c);
                        let x = self.fresh(g);
                        self.give(s, x);
                    }
                }
            }
            Hooktusk => {
                let m = s.board.remove(ti);
                s.rewards.retain(|&e| e != m.eid);
                let t = tier_of(db, m.card).saturating_sub(1).max(1);
                self.pool.put_back(db, m.card);
                if s.discover.is_empty() {
                    s.discover = self.pool.draw_distinct(self.rng, t, 3);
                }
            }
            Blackthorn => {
                for _ in 0..2 {
                    self.get_fresh(s, "BG20_GEM");
                }
            }
            Hollidae => {
                if let Some(c) = self.pool.random_spell(db, self.rng, tier, |_| true) {
                    let x = self.fresh(c);
                    self.give(s, x);
                }
            }
            Drestagath => {
                self.discard(s, ti);
                if let Some(c) = self.random_card(tier, |x| x.races & race::ABERRATION != 0) {
                    let x = self.bought(s, c);
                    self.give(s, x);
                }
            }
            Edwin => {
                let n = s.hero.sd[1];
                s.board[ti].buff(n, n);
            }
            Elise => {
                s.hero.cost += 1;
                if s.discover.is_empty() {
                    s.discover = self.pool.draw_distinct(self.rng, tier, 3);
                }
            }
            Nobundo => {
                let c = s.fx.last_spell;
                let x = self.fresh(c);
                self.give(s, x);
            }
            Cenarius => s.fx.extra_gold += 1,
            George => s.board[ti].kw |= kw::DIVINE_SHIELD,
            Toki => {
                self.refill(s);
                // two of the minions from a Tier higher
                let up = (tier + 1).min(MAX_TIER);
                let n = crate::spells::shop_minions(db, s);
                for k in 0..2.min(n) {
                    let mut got = Vec::new();
                    self.pool.draw(self.rng, up, 1, &mut got);
                    if let Some(&c) = got.first() {
                        let old = std::mem::replace(&mut s.shop[k], c);
                        self.pool.put_back(db, old);
                        s.shop_buff[k] = self.tavern_buff(s, c);
                    }
                }
            }
            Inge => {
                let n = tier as i32;
                if s.hero.sd[0] == 0 { s.board[ti].buff(n, 0) } else { s.board[ti].buff(0, n) }
            }
            Jandice => {
                let n = crate::spells::shop_minions(db, s);
                let j = self.rng.below(n);
                let mine = s.board[ti].clone();
                let x = self.take_shop(s, j);
                s.rewards.retain(|&e| e != mine.eid);
                let d = db.def(mine.card);
                let p = crate::spells::shop_minions(db, s);
                s.shop.insert(p, mine.card);
                s.shop_buff.insert(p, (mine.atk - d.atk, mine.hp - d.hp));
                s.shop_disc.insert(p, 0);
                s.board[ti] = x;
            }
            Kithix => {
                s.fx.link_id += 1;
                let group = s.fx.link_id;
                for _ in 0..2 {
                    if let Some(c) = self.random_card(tier, |_| true) {
                        let mut x = self.bought(s, c);
                        x.attached.push(crate::minion::Attached::Linked { group, keep: 1 });
                        self.give(s, x);
                    }
                }
            }
            Bazhial | Xyrella | Maiev => {
                if ti < s.shop.len() {
                    let mut x = self.take_shop(s, ti);
                    match s.hero.hp {
                        Bazhial => self.hurt(s, 2),
                        Xyrella => {
                            x.atk = 2;
                            x.hp = 2;
                            x.max_hp = 2;
                        }
                        _ => s.hero.locked.push((x.eid, 2)),
                    }
                    let c = x.card;
                    self.give(s, x);
                    self.gained(s, c);
                }
            }
            Goya => {
                let m = s.board.remove(ti);
                s.rewards.retain(|&e| e != m.eid);
                self.out.push(ToPartner::Pass(m));
            }
            Malygos => {
                if ti >= HP_SHOP as usize {
                    let i = ti - HP_SHOP as usize;
                    let old = s.shop[i];
                    let t = tier_of(db, old);
                    let new = self.pool.draw_distinct(self.rng, t, 1);
                    if let Some(&c) = new.first() {
                        s.shop[i] = c;
                        s.shop_buff[i] = self.tavern_buff(s, c);
                        self.pool.put_back(db, old);
                    }
                } else {
                    let old = s.board[ti].clone();
                    let t = tier_of(db, old.card);
                    let new = self.pool.draw_distinct(self.rng, t, 1);
                    if let Some(&c) = new.first() {
                        let x = self.bought(s, c);
                        s.rewards.retain(|&e| e != old.eid);
                        s.board[ti] = x;
                        self.pool.put_back(db, old.card);
                    }
                }
            }
            Mutanus => {
                let m = s.board.remove(ti);
                s.rewards.retain(|&e| e != m.eid);
                s.gold = (s.gold + crate::shop::SELL_GOLD).min(100);
                s.stats.sells += 1;
                self.sold(s, &m);
                self.after_sell(s);
                if let Some(j) = (0..s.board.len()).max_by_key(|&j| s.board[j].atk + s.board[j].hp) {
                    s.board[j].buff(m.atk, m.hp);
                }
                self.pool.put_back(db, m.card);
            }
            Patches => {
                if let Some(c) = self.random_card(tier, |x| x.races & race::PIRATE != 0) {
                    let x = self.bought(s, c);
                    self.give(s, x);
                }
            }
            Pyramad => {
                let n = crate::spells::shop_minions(db, s);
                let i = self.rng.below(n);
                let mut x = self.take_shop(s, i);
                x.hp *= 2;
                x.max_hp *= 2;
                let c = x.card;
                self.give(s, x);
                self.gained(s, c);
            }
            Reno => {
                s.hero.spent = true;
                self.make_golden(s, ti);
            }
            Shudderwock => self.battlecry(s, ti),
            Kragg => {
                s.hero.spent = true;
                s.gold = (s.gold + s.hero.sd[0]).min(100);
            }
            SnakeEyes => {
                let n = 1 + self.rng.below(6) as i32;
                s.gold = (s.gold + n).min(100);
                s.hero.sd[0] = n;
            }
            Jailer => {
                self.shop_kill(s, ti);
                if let Some(c) = self.random_card(tier, |x| x.races & race::UNDEAD != 0) {
                    let x = self.bought(s, c);
                    self.give(s, x);
                }
            }
            LichKing => {
                s.board[ti].kw |= kw::REBORN;
                s.board[ti].temp |= kw::REBORN;
            }
            RatKing => {
                let r = s.hero.sd[0] as u16;
                self.discover_where(s, tier, |x| x.races & r != 0);
            }
            Vanessa => {
                let t = (s.hero.sd[0] + s.hero.bought_turn).clamp(1, MAX_TIER as i32) as u8;
                if s.discover.is_empty() {
                    s.discover = self.pool.draw_distinct(self.rng, t, 3);
                }
            }
            YShaarj | Rafaam => s.hero.armed = true,
            Zephrys => {
                // the third copy of a pair (hand + board, not golden)
                let mut pair: Option<CardId> = Option::None;
                for x in s.board.iter().chain(s.hand.iter()) {
                    if x.golden || db.def(x.card).ctype != CardType::Minion {
                        continue;
                    }
                    let n = s.board.iter().chain(s.hand.iter()).filter(|y| y.card == x.card && !y.golden).count();
                    if n >= 2 {
                        pair = Some(x.card);
                        break;
                    }
                }
                if let Some(c) = pair {
                    s.hero.sd[0] -= 1;
                    let x = if self.pool.counts[c as usize] > 0 {
                        self.pool.counts[c as usize] -= 1;
                        self.bought(s, c)
                    } else {
                        self.fresh(c)
                    };
                    self.give(s, x);
                } else {
                    // nothing to wish for: the Gold comes back
                    s.gold += price;
                    s.stats.gold_spent -= price;
                    s.hero.uses -= 1;
                }
            }
            Zerek => {
                s.hero.spent = true;
                let mut x = s.board[ti].clone();
                *self.eid += 1;
                x.eid = *self.eid;
                s.board.insert(ti + 1, x);
            }
            Togwaggle => {
                while s.hand.len() < HAND_MAX && !s.shop.is_empty() {
                    let x = self.take_shop(s, 0);
                    let c = x.card;
                    self.give(s, x);
                    self.gained(s, c);
                }
            }
            Tess => {
                for c in s.shop.drain(..) {
                    self.pool.put_back(db, c);
                }
                s.shop = s.hero.last_opp.iter().copied().take(7).collect();
                s.shop_buff = s.shop.iter().map(|&c| self.tavern_buff(s, c)).collect();
                s.shop_disc = vec![0; s.shop.len()];
            }
            Chromie => {
                for c in s.shop.drain(..) {
                    self.pool.put_back(db, c);
                }
                for _ in 0..s.shop_size() {
                    if let Some(c) = self.pool.draw_spell(self.rng, tier) {
                        s.shop.push(c);
                    }
                }
                s.shop_buff = vec![(0, 0); s.shop.len()];
                s.shop_disc = vec![0; s.shop.len()];
            }
            Galakrond => {
                let t = (tier_of(db, s.shop[ti]) + 1).min(MAX_TIER);
                s.fx.galakrond = ti as u8 + 1;
                if s.discover.is_empty() {
                    s.discover = self.pool.draw_distinct(self.rng, t, 3);
                    s.fx.disc_mode = 6;
                }
            }
            Cookie => {
                let m = s.board.remove(ti);
                s.rewards.retain(|&e| e != m.eid);
                s.hero.sd[0] += 1;
                s.hero.sd[1] |= db.def(m.card).races as i32;
                self.pool.put_back(db, m.card);
                if s.hero.sd[0] >= 3 {
                    let r = s.hero.sd[1] as u16;
                    s.hero.sd[0] = 0;
                    s.hero.sd[1] = 0;
                    self.discover_where(s, tier, |x| r == 0 || x.races & r != 0);
                }
            }
            Voljin => {
                let (a, b) = (ti / 8, ti % 8);
                let (aa, ba) = (s.board[a].atk, s.board[b].atk);
                s.board[a].atk = ba;
                s.board[b].atk = aa;
                s.hero.voljin.push((s.board[a].eid, aa - ba));
                s.hero.voljin.push((s.board[b].eid, ba - aa));
            }
            Teron => {
                for m in s.board.iter_mut() {
                    m.marked = false;
                }
                s.board[ti].marked = true;
            }
            _ => self.h2_power(s, ti),
        }
    }

    /// Make board minion `i` Golden (Reno): the golden card plus the buffs it had.
    // Hooks run for the hero power and then the second one ("Power of …").
    pub fn hero_start_turn(&mut self, s: &mut Seat) {
        self.hero_start_turn_1(s);
        self.h2_every_turn(s);
        self.on_hero2(s, |c, s| c.hero_start_turn_1(s));
    }

    pub fn hero_end_turn(&mut self, s: &mut Seat) {
        self.hero_end_turn_1(s);
        self.on_hero2(s, |c, s| c.hero_end_turn_1(s));
    }

    pub fn hero_bought(&mut self, s: &mut Seat, card: CardId) {
        self.hero_bought_1(s, card);
        self.on_hero2(s, |c, s| c.hero_bought_1(s, card));
    }

    pub fn hero_sold(&mut self, s: &mut Seat, m: &Minion) {
        self.hero_sold_1(s, m);
        self.on_hero2(s, |c, s| c.hero_sold_1(s, m));
    }

    pub fn hero_played(&mut self, s: &mut Seat, pos: usize) {
        self.hero_played_1(s, pos);
        self.on_hero2(s, |c, s| c.hero_played_1(s, pos));
    }

    pub fn hero_tier_up(&mut self, s: &mut Seat) {
        self.hero_tier_up_1(s);
        self.on_hero2(s, |c, s| c.hero_tier_up_1(s));
    }

    pub fn hero_after_combat(&mut self, s: &mut Seat, attacks: i32, deaths: i32) {
        self.hero_after_combat_1(s, attacks, deaths);
        self.on_hero2(s, |c, s| c.hero_after_combat_1(s, attacks, deaths));
    }

    pub fn hero_reset_turn_flags(s: &mut Seat) {
        ShopCtx::hero_reset_turn_flags_1(s);
        if let Some(mut h2) = s.hero2.take() {
            std::mem::swap(&mut s.hero, &mut h2);
            ShopCtx::hero_reset_turn_flags_1(s);
            std::mem::swap(&mut s.hero, &mut h2);
            s.hero2 = Some(h2);
        }
    }

    pub fn make_golden(&mut self, s: &mut Seat, i: usize) {
        let db = self.db;
        let old = s.board[i].clone();
        let d = db.def(old.card);
        let g = db.golden_of(old.card);
        let mut x = Minion::new(db, g, old.eid);
        x.buff(old.atk - d.atk, old.hp - d.hp);
        x.kw |= old.kw;
        x.attached = old.attached;
        x.sd = old.sd;
        s.board[i] = x;
    }

    /// Start of the seat's turn (after the shop and the start-of-turn card effects).
    fn hero_start_turn_1(&mut self, s: &mut Seat) {
        let db = self.db;
        let h = &mut s.hero;
        h.uses = 0;
        h.bought_turn = 0;
        h.armed = false;
        for (e, d) in std::mem::take(&mut h.voljin) {
            if let Some(m) = s.board.iter_mut().find(|m| m.eid == e) {
                m.atk += d;
            }
        }
        let h = &mut s.hero;
        for l in h.locked.iter_mut() {
            if l.1 < ETERNUS_LOCK {
                l.1 = l.1.saturating_sub(1);
            }
        }
        h.locked.retain(|l| l.1 > 0);
        let turn = s.turn;
        // Timewarp heroes: extra visits (Murozond turn 8 Major, Morchie turn 5 Minor; Eternus
        // skips turn 1 for a Major visit)
        match (h.hp, turn) {
            (Hp::Murozond, 8) => self.tw_visit(s, 2),
            (Hp::Morchie, 5) => self.tw_visit(s, 1),
            (Hp::Eternus, 1) => {
                s.gold = 0;
                s.tier_cost += 1; // assumption: the skipped turn's tier discount is lost too
                self.tw_visit(s, 2);
            }
            _ => {}
        }
        let h = &mut s.hero;
        use Hp::*;
        match h.hp {
            Nobundo | Togwaggle if turn > 1 => h.disc += 1,
            Inge => h.sd[0] = 1 - h.sd[0],
            Kragg if turn > 1 => h.sd[0] += 1,
            SnakeEyes => h.sd[0] = (h.sd[0] - 1).max(0),
            RatKing if turn > 1 => {
                let t: Vec<u16> = crate::shop::LOBBY_TRIBES.iter().copied().filter(|&r| self.pool.tribes & r != 0).collect();
                let cur = h.sd[0] as u16;
                let k = t.iter().position(|&r| r == cur).map(|k| (k + 1) % t.len().max(1)).unwrap_or(0);
                h.sd[0] = t.get(k).copied().unwrap_or(race::BEAST) as i32;
            }
            CThun if turn > 1 => h.sd[0] += 1,
            Nozdormu => s.fx.free_refreshes += 1,
            Othaar if turn >= 3 => s.fx.spell_discount = s.fx.spell_discount.max(1),
            Gallywix => {
                s.gold += std::mem::take(&mut h.sd[0]);
            }
            Rakanishu if turn > 1 => {
                h.sd[0] -= 1;
                if h.sd[0] <= 0 {
                    h.sd[0] = 3;
                    s.fx.spell_atk += 1;
                    s.fx.spell_hp += 1;
                }
            }
            Aranna if h.sd[1] == 1 => h.sd[2] = 1,
            AFKay if turn <= 2 => {
                s.gold = 0;
                s.done = true;
            }
            AFKay if turn == 3 => {
                if s.discover.is_empty() {
                    s.discover = self.pool.draw_distinct(self.rng, 3, 3);
                    s.fx.more_discovers[0] = 4;
                }
            }
            Mukla => {
                for _ in 0..2 {
                    self.get_fresh(s, "BG28_897");
                }
            }
            Yogg if turn >= 3 => {
                let tier = s.tier;
                if let Some(c) = self.pool.random_spell(db, self.rng, tier, |d| crate::spells::aim(d.spell) != crate::spells::Aim::Shop
                    && !matches!(d.spell, crate::spells::Sp::PortalCrystal | crate::spells::Sp::PortalFountain)) {
                    let mut ts = Vec::new();
                    self.spell_targets(s, c, false, &mut ts);
                    if let Some(&t) = self.rng.pick(&ts) {
                        self.cast(s, c, t);
                    }
                }
            }
            _ => self.h2_start_turn(s),
        }
    }

    /// End of the seat's turn.
    fn hero_end_turn_1(&mut self, s: &mut Seat) {
        let db = self.db;
        let turn = s.turn;
        match s.hero.hp {
            Hp::CThun => {
                let n = 1 + s.hero.sd[0];
                for _ in 0..n {
                    let k = s.board.len();
                    if k == 0 {
                        break;
                    }
                    let i = self.rng.below(k);
                    s.board[i].buff(1, 1);
                }
            }
            Hp::Sulfuras => {
                let n = s.board.len();
                if n > 0 {
                    s.board[0].buff(8, 8);
                    if n > 1 {
                        s.board[n - 1].buff(8, 8);
                    }
                }
            }
            Hp::Voone => {
                s.hero.sd[0] -= 1;
                if s.hero.sd[0] <= 0 {
                    s.hero.sd[0] = 3;
                    if let Some(x) = s.hand.first() {
                        let c = x.card;
                        let y = self.fresh(c);
                        self.give(s, y);
                    }
                }
            }
            Hp::Sindragosa => s.frozen = true,
            _ => self.h2_end_turn(s),
        }
        let _ = (db, turn);
    }

    /// A card was bought for `cost` Gold.
    fn hero_bought_1(&mut self, s: &mut Seat, card: CardId) {
        let db = self.db;
        // Eternus: bought cards stay locked until 45 Gold has been spent
        if s.hero.hp == Hp::Eternus {
            if let Some(m) = s.hand.last() {
                if m.card == card && !s.hero.spent {
                    let e = m.eid;
                    s.hero.locked.push((e, ETERNUS_LOCK));
                }
            }
            if s.stats.gold_spent >= s.hero.sd[0] {
                s.hero.spent = true;
                s.hero.locked.retain(|l| l.1 != ETERNUS_LOCK);
            }
        }
        let d = db.def(card);
        let minion = d.ctype == CardType::Minion;
        let h = &mut s.hero;
        if minion {
            h.bought_turn += 1;
            h.last_bought = card;
        }
        use Hp::*;
        match h.hp {
            Edwin => {
                h.sd[0] -= 1;
                if h.sd[0] <= 0 {
                    h.sd[0] = 4;
                    h.sd[1] += 1;
                }
            }
            Hoggarr if d.races & race::PIRATE != 0 => s.gold = (s.gold + 1).min(100),
            Patches if d.races & race::PIRATE != 0 => h.disc += 1,
            Dinotamer if minion && d.kw & kw::BATTLECRY != 0 && !h.spent => {
                h.sd[0] -= 1;
                if h.sd[0] <= 0 {
                    h.spent = true;
                    if self.pool.counts[db.id("BG_LOE_077") as usize] > 0 {
                        self.pool.counts[db.id("BG_LOE_077") as usize] -= 1;
                    }
                    self.get_fresh(s, "BG_LOE_077");
                }
            }
            Guff => {
                h.sd[0] -= d.tier.clamp(1, 7) as i32;
                if h.sd[0] <= 0 {
                    h.sd[0] += 20;
                    self.get_fresh(s, "TB_BaconShop_Triples_01");
                }
            }
            Kaelthas if minion => {
                h.sd[0] -= 1;
                if h.sd[0] <= 0 {
                    h.sd[0] = 3;
                    self.get_fresh(s, "BG28_810");
                }
            }
            Kurtrus if minion && h.sd[1] == 0 => {
                h.sd[0] += 1;
                if h.sd[0] >= 3 {
                    h.sd[0] = 0;
                    h.sd[1] = 1;
                    let x = self.fresh(card);
                    self.give(s, x);
                }
            }
            Saurfang if minion => {
                h.sd[0] -= 1;
                if h.sd[0] <= 0 {
                    h.sd[0] = 3;
                    h.sd[1] += 1;
                }
            }
            Ragnaros => {
                h.sd[0] -= 1;
                if h.sd[0] <= 0 {
                    let p = db.id("TB_BaconShop_HP_087t");
                    h.power = p;
                    h.hp = Sulfuras;
                }
            }
            Taethelan if d.ctype == CardType::Spell => {
                if h.sd[0] <= 0 {
                    h.sd[0] = 2;
                } else {
                    h.sd[0] -= 1;
                }
            }
            Aranna if minion && h.sd[2] == 1 => h.sd[2] = 0,
            _ => self.h2_bought(s, card),
        }
    }

    /// Kurtrus's per-turn flag resets at the start of each turn.
    fn hero_reset_turn_flags_1(s: &mut Seat) {
        if s.hero.hp == Hp::Kurtrus {
            s.hero.sd[1] = 0;
            s.hero.sd[0] = 0;
        }
    }

    /// Board minion `m` was sold.
    fn hero_sold_1(&mut self, s: &mut Seat, m: &Minion) {
        let h = &mut s.hero;
        match h.hp {
            Hp::Flurgl => {
                h.sd[0] -= 1;
                if h.sd[0] <= 0 {
                    h.sd[0] = 5;
                    let tier = s.tier;
                    if let Some(c) = self.random_card(tier, |x| x.races & race::MURLOC != 0) {
                        let x = self.bought(s, c);
                        self.give(s, x);
                    }
                }
            }
            Hp::Gallywix => h.sd[0] += 1,
            Hp::Ozumat => h.sd[0] += 1,
            Hp::Deryl => {
                let n = h.hats.iter().filter(|&&e| e == m.eid).count();
                h.hats.retain(|&e| e != m.eid);
                for _ in 0..n {
                    let k = s.board.len();
                    if k == 0 {
                        break;
                    }
                    let i = self.rng.below(k);
                    s.board[i].buff(1, 1);
                    s.hero.hats.push(s.board[i].eid);
                }
            }
            _ => {}
        }
    }

    /// A minion was played to board position `pos`.
    fn hero_played_1(&mut self, s: &mut Seat, pos: usize) {
        let db = self.db;
        let Some(m) = s.board.get(pos) else { return };
        let (eid, card, golden) = (m.eid, m.card, m.golden);
        let h = &mut s.hero;
        match h.hp {
            Hp::Deryl => {
                s.board[pos].buff(1, 1);
                h.hats.push(eid);
            }
            Hp::Chenvaala if db.def(card).races & race::ELEMENTAL != 0 => {
                h.sd[0] -= 1;
                if h.sd[0] <= 0 {
                    h.sd[0] = 3;
                    s.tier_cost = (s.tier_cost - 3).max(0);
                }
            }
            Hp::ChoGall if golden && h.sd[0] > 0 => {
                h.sd[0] -= 1;
                self.get_fresh(s, "TB_BaconShop_Triples_01");
                let x = self.token("TB_BaconShop_Triples_01");
                self.out.push(ToPartner::Card(x));
            }
            _ => {}
        }
    }

    /// The Tavern was upgraded.
    fn hero_tier_up_1(&mut self, s: &mut Seat) {
        match s.hero.hp {
            Hp::Omu => s.gold = (s.gold + 2).min(100),
            Hp::Millhouse if s.tier < MAX_TIER => s.tier_cost += 1,
            _ => self.h2_tier_up(s),
        }
    }

    /// After a combat: counters fed by the combat (attacks, deaths).
    fn hero_after_combat_1(&mut self, s: &mut Seat, attacks: i32, deaths: i32) {
        let h = &mut s.hero;
        match h.hp {
            Hp::Aranna if h.sd[1] == 0 => {
                h.sd[0] -= attacks;
                if h.sd[0] <= 0 {
                    h.sd[0] = 0;
                    h.sd[1] = 1;
                }
            }
            Hp::Loh => {
                h.sd[0] -= attacks;
                let mut n = 0;
                while h.sd[0] <= 0 {
                    h.sd[0] += 15;
                    n += 1;
                }
                for _ in 0..n {
                    self.get_fresh(s, "TB_BaconShop_Triples_01");
                }
            }
            Hp::Ini => {
                h.sd[0] -= deaths;
                let mut n = 0;
                while h.sd[0] <= 0 {
                    h.sd[0] += 9;
                    n += 1;
                }
                for _ in 0..n {
                    let tier = s.tier;
                    if let Some(c) = self.random_card(tier, |x| x.races & race::MECH != 0) {
                        let x = self.bought(s, c);
                        self.give(s, x);
                    }
                }
            }
            _ => self.h2_after_combat(s),
        }
    }

    /// Is hand card `eid` locked (Maiev)?
    pub fn locked(s: &Seat, eid: u32) -> bool {
        s.hero.locked.iter().any(|l| l.0 == eid)
    }

    /// Price changes from the hero for Tavern card `c` (applied after the card's own).
    pub fn hero_price(&self, s: &Seat, c: CardId, base: i32) -> i32 {
        let d = self.db.def(c);
        let minion = d.ctype == CardType::Minion;
        match s.hero.hp {
            Hp::Millhouse | Hp::Sindragosa if minion => 2,
            Hp::Taethelan if !minion && s.hero.sd[0] <= 0 => 0,
            Hp::Aranna if minion && s.hero.sd[2] == 1 => 0,
            _ if minion && s.dm.ff => base.min(2),
            _ => base,
        }
    }

    pub fn refresh_cost(s: &Seat) -> i32 {
        if s.hero.hp == Hp::Millhouse { 2 } else { crate::shop::REFRESH_COST }
    }

    /// Tavern minions' buff from the hero (Saurfang).
    pub fn hero_tavern_buff(s: &Seat) -> (i32, i32) {
        if s.hero.hp == Hp::Saurfang { (s.hero.sd[1], s.hero.sd[1]) } else { (0, 0) }
    }
}

/// The hero power in combat (Start of Combat and combat passives), if it acts this combat.
pub fn combat_power(db: &CardDb, s: &Seat) -> Option<crate::combat::HeroPower> {
    let h = &s.hero;
    let on = match h.hp {
        Hp::AlAkir | Hp::Deathwing | Hp::Greybough | Hp::Illidan | Hp::Ozumat | Hp::Rokara | Hp::Onyxia | Hp::Teron => true,
        Hp::DrekThar | Hp::Vanndar => s.turn >= 7,
        Hp::YShaarj | Hp::Rafaam => h.armed,
        _ => return crate::heroes2::combat_power(db, s),
    };
    if !on {
        return None;
    }
    let avenge_max = crate::effects::hero_power_avenge(&db.def(h.power).id).unwrap_or(0);
    let sd = match h.hp {
        Hp::Ozumat => [h.sd[0], 0],
        Hp::Onyxia => [db.def(h.power).num(0).max(1), 0],
        _ => [0, 0],
    };
    Some(crate::combat::HeroPower { card: h.power, sd, avenge: 0, avenge_max })
}

/// Rule bot: the hero power use worth most now, if any (value in Gold-equivalents must beat
/// its price). `free_only`: only a power that costs nothing (paid ones wait until the bot
/// has bought what it wanted).
pub fn choice(db: &CardDb, s: &Seat, legal: &[Action], free_only: bool) -> Option<Action> {
    let h = &s.hero;
    if free_only && h.price() > 0 {
        return Option::None;
    }
    let price = h.price() as f32;
    let tier = s.tier as f32;
    let mval = |m: &Minion| crate::bots::mval(db, m);
    let mut best: Option<(f32, Action)> = None;
    for &a in legal {
        let Action::HeroPower(t) = a else { continue };
        let t = t as usize;
        use Hp::*;
        let v: f32 = match h.hp {
            // a card about your Tier: ~3 Gold
            Alexstrasza | Millificent | Elise | RatKing | Patches | Pyramad | Hollidae => 3.5,
            Vanessa => 2.0 + h.bought_turn as f32,
            Eudora => 1.5,
            Blackthorn => 2.0,
            Edwin => 0.4 * h.sd[1] as f32 * 2.0 + mval(&s.board[t]) * 0.01,
            Nobundo => 3.0,
            Cenarius => if s.max_gold < 10 { 2.0 } else { 4.0 },
            George => 2.5 + mval(&s.board[t]) * 0.02,
            LichKing => 1.0 + mval(&s.board[t]) * 0.02,
            Teron => if s.board[t].has(kw::DEATHRATTLE) { 1.0 + mval(&s.board[t]) * 0.02 } else { -1.0 },
            Toki => if s.gold >= h.price() + crate::shop::BUY_COST { 2.0 } else { -1.0 },
            Inge => 0.4 * tier + mval(&s.board[t]) * 0.01,
            Jandice => 1.5 - mval(&s.board[t]) * 0.05,
            Kithix => 4.0,
            Bazhial => if t < s.shop.len() { 3.0 } else { -1.0 },
            Xyrella | Maiev => 2.5,
            Goya => -1.0,
            Malygos => if t < HP_SHOP as usize { 0.5 - mval(&s.board[t]) * 0.05 } else { -1.0 },
            Mutanus => 2.0 - mval(&s.board[t]) * 0.05,
            Reno => 4.0 + mval(&s.board[t]) * 0.05,
            Shudderwock => 3.0,
            Kragg => if s.turn >= 6 { h.sd[0] as f32 } else { -1.0 },
            SnakeEyes => 3.5,
            Jailer => 3.0 - mval(&s.board[t]) * 0.05,
            YShaarj => 4.0,
            Rafaam => 2.0,
            Zephrys => 8.0,
            Zerek => if s.turn >= 6 { 2.0 + mval(&s.board[t]) * 0.1 } else { -1.0 },
            Togwaggle => s.shop.len() as f32 * 3.0,
            Tess => 1.0,
            Chromie => -1.0,
            Galakrond => 1.5,
            Hooktusk => 1.0 - mval(&s.board[t]) * 0.05,
            Cookie => if s.board.len() >= BOARD_MAX { 1.5 - mval(&s.board[t]) * 0.05 } else { -1.0 },
            Drestagath => {
                let x = &s.hand[t];
                if db.def(x.card).ctype == CardType::Spell { -1.0 } else { 3.5 - mval(x) * 0.3 }
            }
            Voljin => {
                let (a, b) = (t / 8, t % 8);
                ((s.board[a].atk - s.board[b].atk).abs() as f32 * 0.2).min(3.0) - 0.5
            }
            _ => crate::heroes2::value(db, s, t),
        };
        let net = v - price;
        if net > 0.0 && best.map(|(b, _)| net > b).unwrap_or(true) {
            best = Some((net, a));
        }
    }
    best.map(|(_, a)| a)
}
