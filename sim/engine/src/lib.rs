//! bgsim — a local Hearthstone Battlegrounds engine for self-play research.
//! See sim/PLAN.md.

pub mod cards;
pub mod combat;
pub mod effects;
pub mod logdata;
pub mod minion;
pub mod rng;
pub mod shop;
pub mod shopfx;
pub mod spells;
pub mod heroes;
pub mod timewarp;
pub mod twfx;
pub mod twmajor;
pub mod morefx;
pub mod heroes2;
pub mod darkmoon;
pub mod darkgift;
pub mod starcraft;
pub mod quests;
pub mod buddies;
pub mod trinkets;
pub mod patch;
pub mod game;
pub mod bots;
pub mod rating;
pub mod search;
pub mod nn;
pub mod features;
pub mod value;
pub mod real;
pub mod expert;
pub mod pilot;

pub use cards::{CardDb, CardId};
pub use combat::{Combat, Outcome, Side};
pub use minion::Minion;

/// mimalloc instead of the system allocator: combat makes many small short-lived
/// allocations, and the macOS allocator spent about 28% of self-play time in malloc/free
/// (measured with `sample`, 2026-12-19).
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;
