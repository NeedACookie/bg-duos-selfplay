//! Reading the combat records written by `sim/tools/extract_combats.py`
//! (sim/data/combats/*.json) and turning logged minions into engine minions.
//! Shared by the `validate` and `outcomes` tools.

use crate::cards::{kw, CardDb};
use crate::combat::{Deity, HeroPower, Side, TribeBonus};
use crate::minion::{Attached, Minion};
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Deserialize, Clone)]
pub struct LM {
    pub id: u32,
    pub card: String,
    pub atk: i32,
    pub hp: i32,
    pub max_hp: i32,
    pub kw: Vec<String>,
    pub ench: Vec<String>,
    #[serde(default)]
    pub sd: Option<Vec<i32>>,
    #[serde(default)]
    pub av: Option<[i32; 2]>,
}

#[derive(Deserialize, Clone)]
pub struct LHp { pub card: String, pub sd: [i32; 2], pub av: [i32; 2] }

#[derive(Deserialize, Default)]
pub struct Hps { pub a: Option<LHp>, pub b: Option<LHp> }

pub fn hero_power_from(db: &CardDb, h: &Option<LHp>) -> Option<HeroPower> {
    let h = h.as_ref()?;
    // Bru'kan: the log shows the chosen Element as its own hero power
    // (BG22_HERO_001p_t1..t4 = Earth, Fire, Water, Lightning); the engine keeps
    // Embrace the Elements with the Element in sd[0]
    if let Some(n) = h.card.strip_prefix("BG22_HERO_001p_t").and_then(|t| t.parse::<i32>().ok()) {
        let card = *db.idx.get("BG22_HERO_001p")?;
        return Some(HeroPower { card, sd: [n, 0], avenge: 0, avenge_max: 0 });
    }
    let card = *db.idx.get(&h.card)?;
    let max = crate::effects::hero_power_avenge(&h.card).unwrap_or(0);
    let avenge_max = if max == 0 { 0 } else if h.av[0] > 0 { h.av[0] } else { max };
    Some(HeroPower { card, sd: h.sd, avenge: h.av[1], avenge_max })
}

#[derive(Deserialize, Clone)]
pub struct Boards { pub a: Vec<LM>, pub b: Vec<LM> }

#[derive(Deserialize, Default)]
pub struct PEnc { pub a: Vec<(String, i32, i32)>, pub b: Vec<(String, i32, i32)> }

#[derive(Deserialize)]
pub struct Attack { pub att: u32, pub def: u32, pub side: String, pub pre: Boards, #[serde(default)] pub penc: PEnc, #[serde(default)] pub hp: Hps, #[serde(default)] pub wait: Option<Boards>, #[serde(default)] pub sec: Option<Secs> }

/// A Secret or Deity in a side's SECRET zone (see `secrets()` in extract_combats.py).
#[derive(Deserialize, Clone)]
pub struct LSec {
    pub card: String,
    #[serde(default)]
    pub sd: Vec<i32>,
    /// Deity: Aberrations dead so far / needed, C'Thun stats, already awakened.
    #[serde(default)]
    pub qp: i32,
    #[serde(default)]
    pub qt: i32,
    #[serde(default)]
    pub ov: [i32; 2],
    #[serde(default)]
    pub done: i32,
    #[serde(default)]
    pub god: String,
}

#[derive(Deserialize, Default, Clone)]
pub struct Secs { pub a: Vec<LSec>, pub b: Vec<LSec> }

/// Put a side's logged Deity and Secrets on an engine side.
pub fn apply_secrets(db: &CardDb, s: &mut Side, v: &[LSec]) {
    s.deity = None;
    s.secrets.clear();
    for x in v {
        if x.card == "BG_OldGod" {
            // counters: NUM_1 = deaths left, NUM_2/3 = the god's stats (current)
            let sd = |i: usize| x.sd.get(i).copied().unwrap_or(0);
            let god = db.idx.get(if x.god.is_empty() { "BGFYM_000" } else { &x.god }).copied();
            let (atk, hp) = if sd(1) > 0 { (sd(1), sd(2)) } else { (x.ov[0], x.ov[1]) };
            if let (Some(god), true) = (god, atk > 0 && hp > 0) {
                s.deity = Some(Deity { god, left: sd(0), atk, hp, awake: sd(0) <= 0 || x.done != 0 });
            }
        } else if let Some(sec) = crate::effects::secret_from(&x.card) {
            s.secrets.push(sec);
        }
    }
}

/// Player-level "this game" bonuses from the logged player enchantments.
pub fn bonus_from(pe: &[(String, i32, i32)]) -> TribeBonus {
    let mut b = TribeBonus::default();
    for (id, n1, n2) in pe {
        match id.as_str() {
            "BG25_011pe" => b.undead_atk += n1,
            "BG34_Giant_362pe" => { b.beast_atk += n1; b.beast_hp += n2; }
            "BG_TTN_401pe" => b.automatons += n1,
            _ => {}
        }
    }
    b
}

#[derive(Deserialize)]
pub struct Stage {
    pub game: String,
    pub round: u32,
    pub stage: u32,
    pub tiers: HashMap<String, Option<u8>>,
    pub attacks: Vec<Attack>,
    #[allow(dead_code)]
    pub end: Option<Boards>,
    #[serde(default)]
    pub soc: Option<Soc>,
    #[serde(default)]
    pub cap: Option<Cap>,
    #[serde(default)]
    pub result: Option<String>,
    #[serde(default)]
    pub damage_taken: Option<i32>,
    #[serde(default)]
    pub heroes: HashMap<String, Option<String>>,
    /// Damage our hero took at the end of a lost combat (from the log itself).
    #[serde(default)]
    pub hero_hit: Option<HeroHit>,
}

#[derive(Deserialize, Clone, Copy)]
pub struct HeroHit { pub damage: i32 }

/// The round's result for our team, from the log: our hero was hit → loss (with damage);
/// otherwise the closing hero attack's side wins; no hero attack → tie.
/// `group`: the round's stages in order.
pub fn logged_result(group: &[Stage]) -> (&'static str, Option<i32>) {
    if let Some(h) = group.iter().find_map(|s| s.hero_hit) {
        return ("loss", Some(h.damage));
    }
    let Some(last) = group.last().and_then(|s| s.attacks.last()) else { return ("tie", None) };
    let own = if last.side == "a" { &last.pre.a } else { &last.pre.b };
    if own.iter().any(|m| m.id == last.att) {
        ("tie", None) // ended on a minion attack: both boards died
    } else if last.side == "a" {
        ("win", None)
    } else {
        ("loss", None)
    }
}

/// All extracted combats (sim/data/combats/*.json), file order then stage order.
pub fn load_stages() -> Vec<Stage> {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../data/combats");
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .expect("run sim/tools/extract_combats.py first")
        .flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "json")).collect();
    files.sort();
    let mut out = Vec::new();
    for f in files {
        let v: Vec<Stage> = serde_json::from_str(&std::fs::read_to_string(&f).unwrap()).unwrap();
        out.extend(v);
    }
    out
}

/// Only attacks by minions on the board (hero attacks close a stage).
pub fn minion_attacks(st: &Stage) -> Vec<&Attack> {
    st.attacks.iter().filter(|a| {
        let own = if a.side == "a" { &a.pre.a } else { &a.pre.b };
        own.iter().any(|m| m.id == a.att)
    }).collect()
}

#[derive(Deserialize, Clone, Copy)]
pub struct Cap { pub value: i32, pub enabled: i32 }

#[derive(Deserialize)]
pub struct Soc {
    pub pre: Option<Boards>,
    #[serde(default)]
    pub triggers: Vec<SocTrigger>,
    pub penc: Option<PEnc>,
    pub hp: Option<Hps>,
    #[serde(default)]
    pub sec: Option<Secs>,
    /// The sides' Tavern spell bonus (+A/+H).
    #[serde(default)]
    pub spell: Option<SpellBonus>,
    /// The sides' minions in hand (cards the log names).
    #[serde(default)]
    pub hand: Option<Boards>,
}

#[derive(Deserialize)]
pub struct SpellBonus { pub a: [i32; 2], pub b: [i32; 2] }

#[derive(Deserialize)]
pub struct SocTrigger { pub card: String, pub side: String }

pub const DYN_KW: u32 = kw::TAUNT | kw::DIVINE_SHIELD | kw::WINDFURY | kw::MEGA_WINDFURY | kw::REBORN
    | kw::POISONOUS | kw::VENOMOUS | kw::STEALTH | kw::RESILIENT | kw::CLEAVE;

pub fn kw_from(names: &[String]) -> u32 {
    let mut k = 0;
    for n in names {
        k |= match n.as_str() {
            "TAUNT" => kw::TAUNT, "DIVINE_SHIELD" => kw::DIVINE_SHIELD, "WINDFURY" => kw::WINDFURY,
            "MEGA_WINDFURY" => kw::MEGA_WINDFURY, "REBORN" => kw::REBORN, "POISONOUS" => kw::POISONOUS,
            "VENOMOUS" => kw::VENOMOUS, "STEALTH" => kw::STEALTH, "KEYWORD_RESILIENT" => kw::RESILIENT,
            "CLEAVE" => kw::CLEAVE, _ => 0,
        };
    }
    k
}

pub fn to_minion(db: &CardDb, m: &LM) -> Option<Minion> {
    let card = *db.idx.get(&m.card)?;
    let d = db.def(card);
    let mut x = Minion::new(db, card, m.id);
    x.atk = m.atk;
    x.hp = m.hp;
    x.max_hp = m.max_hp;
    x.kw = (d.kw & !DYN_KW) | kw_from(&m.kw);
    if let Some(sd) = &m.sd {
        // a counter of 0 usually means "not set": keep the card default then
        for (i, v) in sd.iter().enumerate().take(4) { if *v != 0 { x.sd[i] = *v; } }
    }
    if let Some(av) = m.av { x.avenge = av[1]; }
    for e in &m.ench {
        if e == "BG25_HERO_103pe" {
            x.marked = true;
        }
        let att = match e.as_str() {
            "BG37_900e" => Some(Attached::RitualSkeleton),
            "BG36_MidGameEffect_000t61e" => Some(Attached::Golemancy),
            _ => None,
        };
        let att = att.or_else(|| crate::darkgift::code_logged(e).filter(|g| crate::darkgift::GIFTS.contains(g))
            .map(|g| Attached::Gift { g, n: 0 }));
        if let Some(a) = att {
            // a Gift logs several enchantments (stats, trigger): one Gift each
            if !(matches!(a, Attached::Gift { .. }) && x.attached.contains(&a)) {
                x.attached.push(a);
            }
        }
    }
    Some(x)
}

pub fn side_from(db: &CardDb, v: &[LM], tier: u8) -> Option<Side> {
    let mut b = Vec::new();
    for m in v {
        b.push(to_minion(db, m)?);
    }
    Some(Side::new(b, tier))
}

/// Comparable view of a board: (card, atk, hp, divine shield) left→right.
pub fn view_engine(db: &CardDb, s: &Side) -> Vec<(String, i32, i32, bool)> {
    s.board.iter().map(|m| (db.def(m.card).id.clone(), m.atk, m.hp, m.has(kw::DIVINE_SHIELD))).collect()
}
pub fn view_log(v: &[LM]) -> Vec<(String, i32, i32, bool)> {
    v.iter().map(|m| (m.card.clone(), m.atk, m.hp, m.kw.iter().any(|k| k == "DIVINE_SHIELD"))).collect()
}

