//! One move of Step 10as: the game's memory, the chances of a turn and the roll.

use super::habits;
use super::pick1::{self, Before, Picker};
use super::{AllGames, OptKind};
use super::{
    CAP, Calib, Level, Opt, PRNG_FLOOR, Piece, Profile2, STEADY_LAG, STEADY_PRIOR, TENDENCY_BOOST,
    TENDENCY_KEEP, Turn, turn,
};
use crate::book;
use crate::error::EngineError;
use crate::human::{self, HumanError, Tier};
use crate::levels::SplitMix64;
use crate::material::{find_move, position};
use crate::model::{Color, Fen};
use crate::ports::Engine;
use serde::{Deserialize, Serialize};

/// What the app keeps of one move of the bot, so a game's memory can be rebuilt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mark {
    /// The move's place in the game, from 0.
    pub ply: u32,
    /// Whether the move was a mistake; `None` when it was not rolled (a book or only move).
    pub weak: Option<bool>,
}

/// What a game remembers of the bot's own moves.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Memory {
    tendency: [f64; 6],
    /// The rolled moves, oldest first: true for a mistake.
    rolled: Vec<bool>,
    /// Moves since the last mistake: 1 right after it.
    since: Option<u32>,
}

impl Memory {
    pub fn tendency(&self, piece: Piece) -> f64 {
        self.tendency.get(piece.index()).copied().unwrap_or(0.0)
    }

    pub fn rolled(&self) -> &[bool] {
        &self.rolled
    }

    /// Moves since the last mistake of this game; `None` before the first.
    pub fn since_mistake(&self) -> Option<u32> {
        self.since
    }

    /// Takes in a move of the bot made with `piece`. `rolled` says whether a rolled move was a
    /// mistake; `None` for a book move or the only legal one.
    pub fn record(&mut self, piece: Piece, rolled: Option<bool>) {
        for h in &mut self.tendency {
            *h *= TENDENCY_KEEP;
        }
        if let Some(h) = self.tendency.get_mut(piece.index()) {
            *h += TENDENCY_BOOST;
        }
        if let Some(weak) = rolled {
            self.rolled.push(weak);
        }
        self.since = if rolled == Some(true) {
            Some(1)
        } else {
            self.since.map(|n| n.saturating_add(1))
        };
    }

    /// The memory of the side `bot` in a game: `positions` has the position before each of
    /// `moves`, and `marks` what the bot kept of its moves. A mark past the moves (left by a move
    /// that was taken back) is not read.
    pub fn recall(positions: &[Fen], moves: &[String], bot: Color, marks: &[Mark]) -> Memory {
        let mut memory = Memory::default();
        for (ply, (fen, uci)) in (0_u32..).zip(positions.iter().zip(moves)) {
            if fen.white_to_move() != (bot == Color::White) {
                continue;
            }
            let rolled = marks.iter().find(|m| m.ply == ply).and_then(|m| m.weak);
            memory.record(piece_of(fen, uci), rolled);
        }
        memory
    }
}

/// The piece `uci` moves in `fen`.
fn piece_of(fen: &Fen, uci: &str) -> Piece {
    position(fen)
        .and_then(|pos| find_move(&pos, uci))
        .map_or(Piece::Nothing, |m| Piece::of(m.role()))
}

/// The reversed Dota PRNG: right after a mistake the chance of the next is the level's; it falls
/// by `step` with every move as the player gets careful, and after `depth` moves climbs back by the
/// same step. `since` is the moves since the last mistake (1 = the move right after it).
pub fn prng(since: Option<u32>, depth: u32, step: f64) -> f64 {
    let steps = match since {
        None => 0,
        Some(n) if n <= depth => n.saturating_sub(1),
        Some(n) => depth.saturating_mul(2).saturating_sub(1).saturating_sub(n),
    };
    (1.0 - step * f64::from(steps)).max(PRNG_FLOOR)
}

/// Steadiness: `e^(-kappa (run - share))`, where `run` is the share of mistakes among the rolled
/// moves older than the last four, starting as six moves at the level's own `share`.
pub fn steadiness(rolled: &[bool], share: f64, kappa: f64) -> f64 {
    let old = rolled
        .get(..rolled.len().saturating_sub(STEADY_LAG))
        .unwrap_or_default();
    let weak = old.iter().filter(|w| **w).count();
    let run = (weak as f64 + STEADY_PRIOR * share) / (old.len() as f64 + STEADY_PRIOR);
    (-kappa * (run - share)).exp()
}

/// The chance of one option on a turn, after everything that multiplies it and the cap.
#[derive(Debug, Clone, PartialEq)]
pub struct Chance {
    pub option: Opt,
    pub chance: f64,
    /// The turn's moves of the option.
    pub moves: Vec<usize>,
}

/// What the roll said.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rolled {
    Good,
    Mistake(Opt),
}

/// A level ready to roll: its tables and its calibrated numbers.
#[derive(Debug, Clone, Copy)]
pub struct Player<'a> {
    all: &'a AllGames,
    level: &'a Level,
    calib: &'a Calib,
    /// The level's mistakes against what all games' chances expect on its turns.
    factor: f64,
    /// The share of the level's rolled moves that were mistakes.
    share: f64,
}

impl<'a> Player<'a> {
    pub fn new(all: &'a AllGames, level: &'a Level) -> Player<'a> {
        Player::with(all, level, &level.calib, level.factor(all))
    }

    pub(super) fn with(
        all: &'a AllGames,
        level: &'a Level,
        calib: &'a Calib,
        factor: f64,
    ) -> Player<'a> {
        Player {
            all,
            level,
            calib,
            factor,
            share: level.weak_share(),
        }
    }

    /// The chance of every option rolled on the turn: the counted chance, times the scale, the
    /// danger factor, steadiness and the reversed PRNG; a slip also times its piece's tendency.
    /// Together at most 95%. On move 1 no slip from the worse half is rolled.
    pub fn chances(&self, turn: &Turn, memory: &Memory) -> Vec<Chance> {
        let c = self.calib;
        let boost = c.scale
            * c.danger.get(turn.danger()).copied().unwrap_or(1.0)
            * steadiness(memory.rolled(), self.share, f64::from(c.kappa))
            * prng(memory.since_mistake(), c.depth, f64::from(c.step) / 100.0);
        let mut chances: Vec<Chance> = turn
            .options()
            .into_iter()
            // the worse half of the first move holds 1.g4, and nobody opens a game by slipping so
            .filter(|(option, _)| !(turn.number <= 1 && option.kind == OptKind::SlipWorse))
            .map(|(option, moves)| {
                let tendency = if option.kind.slip() {
                    memory.tendency(option.piece).exp()
                } else {
                    1.0
                };
                Chance {
                    option,
                    chance: self.level.chance(self.all, self.factor, option) * boost * tendency,
                    moves,
                }
            })
            .collect();
        let total: f64 = chances.iter().map(|c| c.chance).sum();
        if total > CAP {
            for c in &mut chances {
                c.chance *= CAP / total;
            }
        }
        chances
    }

    /// The weight of a good move: its piece's, its grade's and its piece's tendency.
    fn weight(&self, turn: &Turn, at: usize, memory: &Memory) -> f64 {
        turn.moves.get(at).map_or(0.0, |m| {
            let piece = self
                .level
                .pieces
                .get(&(super::stage_of(turn.number), m.piece))
                .map_or(1.0, |w| w.ratio());
            let grade = self.level.grades.get(&m.grade).map_or(1.0, |w| w.ratio());
            piece * grade * memory.tendency(m.piece).exp()
        })
    }

    /// One roll over the options possible on the turn: a hit plays any move of that option, each
    /// as likely; else a good-or-better move by weight (any move by weight when none is good).
    /// The move's place in the turn; `None` for a turn without moves.
    pub fn roll(
        &self,
        turn: &Turn,
        memory: &Memory,
        rng: &mut SplitMix64,
    ) -> Option<(usize, Rolled)> {
        let mut at = rng.next_f64();
        for c in self.chances(turn, memory) {
            if at < c.chance {
                let chosen = *c.moves.get(rng.below(c.moves.len()))?;
                return Some((chosen, Rolled::Mistake(c.option)));
            }
            at -= c.chance;
        }
        let pool = turn.pool();
        let weights: Vec<f64> = pool.iter().map(|m| self.weight(turn, *m, memory)).collect();
        let mut at = rng.next_f64() * weights.iter().sum::<f64>();
        let mut chosen = None;
        for (m, w) in pool.iter().zip(&weights) {
            chosen = Some(*m);
            if at < *w {
                break;
            }
            at -= w;
        }
        let chosen = chosen?;
        let rolled = turn
            .moves
            .get(chosen)
            .and_then(|m| m.option)
            .map_or(Rolled::Good, Rolled::Mistake);
        Some((chosen, rolled))
    }
}

/// Why a level played its move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// The only legal move.
    Only,
    /// A book move.
    Book,
    /// The roll said good.
    Good,
    /// The roll landed on a mistake of this kind.
    Mistake(OptKind),
}

/// A move a level chose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pick {
    pub uci: String,
    pub why: Why,
    pub piece: Piece,
    /// Whether a rolled move was a mistake; `None` for a book or only move.
    pub weak: Option<bool>,
}

/// The only legal move, or the book move the level plays here; `None` when a move has to be
/// chosen. A book move is played with the level's chance at this move number if it is
/// good-or-better.
fn forced(
    level: &Level,
    turn: &Turn,
    book: &[String],
    odds: Option<&[f64]>,
    rng: &mut SplitMix64,
) -> Option<Pick> {
    if turn.moves.len() == 1 {
        return picked(turn, 0, Why::Only, None);
    }
    if !book.is_empty() && rng.next_f64() < level.habits.book_chance(turn.number) {
        // evenly, or by how usual each move is for the band (One pick + habits)
        let at = match odds {
            Some(odds) => pick1::draw(odds, rng)?,
            None => rng.below(book.len()),
        };
        let wanted = book.get(at)?;
        let good = turn
            .moves
            .iter()
            .position(|m| m.uci == *wanted && m.option.is_none());
        if let Some(at) = good {
            return picked(turn, at, Why::Book, None);
        }
    }
    None
}

/// The turn's move at `at` as a pick.
fn picked(turn: &Turn, at: usize, why: Why, weak: Option<bool>) -> Option<Pick> {
    turn.moves.get(at).map(|m| Pick {
        uci: m.uci.clone(),
        why,
        piece: m.piece,
        weak,
    })
}

/// The move a level plays on a searched turn, given what its game remembers. `book` are the
/// position's book moves (none while a line is practised). A single move needs no roll; a book
/// move is played with the level's chance at this move number if it is good-or-better; else the
/// roll. The caller records the move in the memory.
pub fn pick(
    profile: &Profile2,
    tier: Tier,
    turn: &Turn,
    book: &[String],
    memory: &Memory,
    rng: &mut SplitMix64,
) -> Option<Pick> {
    let level = profile.level(tier);
    if let Some(found) = forced(level, turn, book, None, rng) {
        return Some(found);
    }
    let (at, rolled) = Player::new(&profile.all, level).roll(turn, memory, rng)?;
    match rolled {
        Rolled::Good => picked(turn, at, Why::Good, Some(false)),
        Rolled::Mistake(option) => picked(turn, at, Why::Mistake(option.kind), Some(true)),
    }
}

/// The move a picker draws on a searched turn of `fen`: the only move and the book move as in
/// [`pick`], else one draw over the chances of every legal move, in place of the roll. `before`
/// is what came before the turn. The move is a mistake when it carries a mistake option.
#[allow(clippy::too_many_arguments)]
pub fn pick_drawn(
    profile: &Profile2,
    tier: Tier,
    picker: Picker,
    fen: &Fen,
    before: &Before,
    turn: &Turn,
    book: &[String],
    rng: &mut SplitMix64,
) -> Result<Option<Pick>, HumanError> {
    // both kinds of One pick + habits play with their band and weights, and draw the book move by habit
    let (weights, band) = if picker.has_band() {
        let (weights, name) = pick1::habit_weights(profile, tier)?;
        (weights, Some(habits::cached(name)?))
    } else {
        (pick1::weights(profile, tier)?, None)
    };
    let odds = band
        .filter(|_| !book.is_empty())
        .and_then(|b| b.scores(fen, before))
        .map(|scores| {
            book.iter()
                .map(|u| scores.iter().find(|s| s.0 == *u).map_or(0.0, |s| s.1.exp()))
                .collect::<Vec<f64>>()
        });
    if let Some(found) = forced(profile.level(tier), turn, book, odds.as_deref(), rng) {
        return Ok(Some(found));
    }
    let rows = match band {
        Some(band) => pick1::habit_tags(picker, fen, turn, before, band),
        None => pick1::tags(picker, fen, turn, before),
    };
    let Some(rows) = rows else {
        return Ok(None);
    };
    let Some(at) = pick1::draw(&pick1::chances(turn, &rows, weights.of(picker)), rng) else {
        return Ok(None);
    };
    Ok(match turn.moves.get(at).and_then(|m| m.option) {
        Some(option) => picked(turn, at, Why::Mistake(option.kind), Some(true)),
        None => picked(turn, at, Why::Good, Some(false)),
    })
}

/// What came before the move to make in the last of `positions`, which `moves` lead to from the
/// first; `memory` is the mover's.
pub fn before_of(positions: &[Fen], moves: &[String], memory: &Memory) -> Before {
    let back = |n: usize| moves.len().checked_sub(n);
    Before {
        prev: back(1).and_then(|at| Some((positions.get(at)?.clone(), moves.get(at)?.clone()))),
        own: back(2).and_then(|at| moves.get(at).cloned()),
        own_weak: memory.since_mistake() == Some(1),
    }
}

/// The move a level plays in a game: the last of `positions`, which `moves` lead to from the
/// first. `marks` are what the bot kept of its earlier moves; `picker` chooses the move in place
/// of the roll (`None`: the roll, New); `use_book` is false while a book line is practised. A single legal move needs no search. `Ok(None)` when there is no legal move.
#[allow(clippy::too_many_arguments)]
pub async fn play<E: Engine>(
    engine: &E,
    positions: &[Fen],
    moves: &[String],
    marks: &[Mark],
    profile: &Profile2,
    tier: Tier,
    picker: Option<Picker>,
    use_book: bool,
    rng: &mut SplitMix64,
) -> Result<Option<Pick>, EngineError> {
    let Some(fen) = positions.last() else {
        return Ok(None);
    };
    if let [only] = fen.legal_ucis().as_slice() {
        return Ok(Some(Pick {
            uci: only.clone(),
            why: Why::Only,
            piece: piece_of(fen, only),
            weak: None,
        }));
    }
    let lines = human::search(engine, positions, moves).await?;
    let Some(turn) = turn(fen, &lines) else {
        return Ok(None);
    };
    let bot = if fen.white_to_move() {
        Color::White
    } else {
        Color::Black
    };
    let memory = Memory::recall(positions, moves, bot, marks);
    let book = if use_book {
        book::book_moves(fen, &[], &[])
    } else {
        Vec::new()
    };
    let Some(picker) = picker else {
        return Ok(pick(profile, tier, &turn, &book, &memory, rng));
    };
    let before = before_of(positions, moves, &memory);
    pick_drawn(profile, tier, picker, fen, &before, &turn, &book, rng)
        .map_err(|e| EngineError::Failed(e.to_string()))
}
