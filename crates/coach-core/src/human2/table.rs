//! The counts of Step 10as and the chances read from them.

use super::{Opt, OptKind, Piece, SHRINK, Turn};
use std::collections::BTreeMap;

/// Turns on which something was possible, and how many of them it was done on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Tally {
    pub possible: u32,
    pub made: u32,
}

/// `(made + 20 * parent) / (possible + 20)`; the parent itself where nothing was counted.
pub fn shrunk(tally: Option<&Tally>, parent: f64) -> f64 {
    tally.map_or(parent, |t| {
        (f64::from(t.made) + SHRINK * parent) / (f64::from(t.possible) + SHRINK)
    })
}

/// The counts over all of a profile's games together, for each option and for the two coarser
/// things it leans on: the kind with the piece, and the kind alone.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AllGames {
    pub options: BTreeMap<Opt, Tally>,
    pub pairs: BTreeMap<(OptKind, Piece), Tally>,
    pub kinds: BTreeMap<OptKind, Tally>,
}

/// Adds one turn to the tally of `key`.
fn add<K: Ord>(map: &mut BTreeMap<K, Tally>, key: K, made: bool) {
    let tally = map.entry(key).or_default();
    tally.possible += 1;
    tally.made += u32::from(made);
}

impl AllGames {
    /// Counts a turn on which `played` was chosen: every option possible on it once, and every
    /// kind with a piece, and every kind, once.
    pub fn count(&mut self, turn: &Turn, played: usize) {
        let chosen = turn.moves.get(played).and_then(|m| m.option);
        let options: Vec<Opt> = turn.options().into_iter().map(|(o, _)| o).collect();
        let mut pairs: Vec<(OptKind, Piece)> = options.iter().map(|o| (o.kind, o.piece)).collect();
        pairs.sort_unstable();
        pairs.dedup();
        let mut kinds: Vec<OptKind> = options.iter().map(|o| o.kind).collect();
        kinds.sort_unstable();
        kinds.dedup();
        for o in options {
            add(&mut self.options, o, chosen == Some(o));
        }
        for p in pairs {
            add(
                &mut self.pairs,
                p,
                chosen.map(|o| (o.kind, o.piece)) == Some(p),
            );
        }
        for k in kinds {
            add(&mut self.kinds, k, chosen.map(|o| o.kind) == Some(k));
        }
    }

    /// The chance of an option over all the games: the option leans on its kind and piece, which
    /// lean on its kind.
    pub fn chance(&self, option: Opt) -> f64 {
        let kind = self
            .kinds
            .get(&option.kind)
            .filter(|t| t.possible > 0)
            .map_or(0.0, |t| f64::from(t.made) / f64::from(t.possible));
        let pair = shrunk(self.pairs.get(&(option.kind, option.piece)), kind);
        shrunk(self.options.get(&option), pair)
    }
}

/// How often a level chose something among its good moves, and how often an even pick would have.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Weight {
    pub chosen: u32,
    pub expected: f64,
}

impl Weight {
    /// `(chosen + 1) / (expected + 1)`.
    pub fn ratio(self) -> f64 {
        (f64::from(self.chosen) + 1.0) / (self.expected + 1.0)
    }
}

/// The numbers of a level that come from replaying its own positions.
#[derive(Debug, Clone, PartialEq)]
pub struct Calib {
    /// Steadiness.
    pub kappa: u32,
    /// The reversed PRNG's depth in moves.
    pub depth: u32,
    /// Its step, in hundredths.
    pub step: u32,
    /// Holds the bot's share of weak moves at the opponents'.
    pub scale: f64,
    /// By the group of pieces in danger: 0-1, 2, 3, 4 or more.
    pub danger: [f64; 4],
}

impl Default for Calib {
    fn default() -> Self {
        Calib {
            kappa: 0,
            depth: 3,
            step: 0,
            scale: 1.0,
            danger: [1.0; 4],
        }
    }
}
