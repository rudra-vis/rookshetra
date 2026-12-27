//! The habit score (Step 10ay): how usual a move is for players of one rating, counted from
//! 583,891 Lichess games (CC0, `data/habits/README.md`), as one number for every legal move. The
//! best move of a turn scores 0 and every other one less. One pick + habits uses it as one more tag
//! beside its 40 and the two drops tags; the player's own games decide how much it counts.
//!
//! A band is one file of the study's format (`HABITS1`): fitted weights for the numbers a move
//! carries, and three counted habits: how often a piece goes from a square to a square in this
//! part of the game, as a reply to their last move, and as a follow-up to one's own last move.
//! Pure: the files are compiled in; nothing is read from a disk.

mod feats;
mod finish;

use coach_core::human2::Faced;
use coach_core::human2::pick1::Before;
use coach_core::human::HumanError;
use coach_core::material::material;
use crate::mat::{find_move, position};
use coach_core::model::Fen;
use feats::{Ctx, NF, NKEY, Pre, move_feats};
use finish::Finish;
use shakmaty::uci::UciMove;
use shakmaty::{CastlingMode, Chess, Move, Position, Role};
use std::sync::OnceLock;

/// The six bands, by the rating of both players, lowest first.
pub const BANDS: [&str; 6] = [
    "600-700",
    "900-1000",
    "1300-1400",
    "1650-1750",
    "2000-2100",
    "2350-2450",
];

/// The file of a band, compiled in; `None` for a name that is not one of the six.
fn file(name: &str) -> Option<&'static [u8]> {
    Some(match name {
        "600-700" => include_bytes!("../../../../../crates/coach-core/data/habits/habits-600-700.bin"),
        "900-1000" => include_bytes!("../../../../../crates/coach-core/data/habits/habits-900-1000.bin"),
        "1300-1400" => include_bytes!("../../../../../crates/coach-core/data/habits/habits-1300-1400.bin"),
        "1650-1750" => include_bytes!("../../../../../crates/coach-core/data/habits/habits-1650-1750.bin"),
        "2000-2100" => include_bytes!("../../../../../crates/coach-core/data/habits/habits-2000-2100.bin"),
        "2350-2450" => include_bytes!("../../../../../crates/coach-core/data/habits/habits-2350-2450.bin"),
        _ => return None,
    })
}

/// Why a band's file could not be read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum HabitError {
    #[error("the habit file ends too soon")]
    Short,
    #[error("the habit file does not start with HABITS1")]
    Header,
    #[error("the habit file has {0} bytes left over")]
    Left(usize),
    #[error("the habit file names its band in something that is not text")]
    Name,
    #[error("the habit file has {0} weights, {NF} expected")]
    Weights(usize),
    #[error("a table of the habit file is out of order or too big")]
    Table,
    #[error("line {0} of the finishing table is not the one expected")]
    Finish(usize),
    #[error("there is no habit band called {0}")]
    Unknown(String),
}

impl From<HabitError> for HumanError {
    fn from(e: HabitError) -> HumanError {
        HumanError::Damaged(e.to_string())
    }
}

/// What is left to read of a file.
struct Cursor<'a>(&'a [u8]);

impl<'a> Cursor<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], HabitError> {
        if self.0.len() < n {
            return Err(HabitError::Short);
        }
        let (head, rest) = self.0.split_at(n);
        self.0 = rest;
        Ok(head)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], HabitError> {
        self.take(N)?.try_into().map_err(|_| HabitError::Short)
    }

    fn u32(&mut self) -> Result<u32, HabitError> {
        Ok(u32::from_le_bytes(self.array()?))
    }

    /// A number of 7 bits a byte, low bits first.
    fn leb(&mut self) -> Result<u32, HabitError> {
        let mut value = 0_u32;
        for shift in [0, 7, 14, 21, 28] {
            let [byte] = self.array::<1>()?;
            let bits = u32::from(byte & 0x7f);
            if shift == 28 && bits > 0xf {
                return Err(HabitError::Table);
            }
            value |= bits << shift;
            if byte & 0x80 == 0 {
                return Ok(value);
            }
        }
        Err(HabitError::Table)
    }

    fn table(&mut self) -> Result<Table, HabitError> {
        let rows = usize::try_from(self.u32()?).map_err(|_| HabitError::Table)?;
        // a row takes three bytes at least: a key, a made and a possible
        if rows > self.0.len() / 3 {
            return Err(HabitError::Short);
        }
        let mut keys = Vec::with_capacity(rows);
        let mut key = 0_u32;
        for _ in 0..rows {
            key = key.checked_add(self.leb()?).ok_or(HabitError::Table)?;
            keys.push(key);
        }
        if keys.windows(2).any(|w| w.first() >= w.get(1)) {
            return Err(HabitError::Table);
        }
        let made = (0..rows).map(|_| self.leb()).collect::<Result<_, _>>()?;
        let possible = (0..rows).map(|_| self.leb()).collect::<Result<_, _>>()?;
        Ok(Table {
            keys,
            made,
            possible,
        })
    }
}

/// The rows of a counted table, by key: how often a move was made, how often it was possible.
/// A row that is not there says nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Table {
    keys: Vec<u32>,
    made: Vec<u32>,
    possible: Vec<u32>,
}

impl Table {
    fn get(&self, key: u64) -> Option<(u32, u32)> {
        let key = u32::try_from(key).ok()?;
        let at = self.keys.binary_search(&key).ok()?;
        Some((*self.made.get(at)?, *self.possible.get(at)?))
    }
}

/// One rating band's habits.
#[derive(Debug, Clone, PartialEq)]
pub struct Band {
    pub name: String,
    pub games: u32,
    pub positions: u64,
    weights: Vec<f64>,
    /// The rate of piece-from-to in each of the three parts of the game.
    rsq: Vec<f32>,
    reply: Table,
    follow: Table,
    exact_reply: Table,
    exact_follow: Table,
    finish: Finish,
}

impl Band {
    /// A band from the bytes of its file; an error, never a panic, for any other bytes.
    pub fn read(bytes: &[u8]) -> Result<Band, HabitError> {
        let mut c = Cursor(bytes);
        if c.take(8)? != b"HABITS1\n" {
            return Err(HabitError::Header);
        }
        let games = c.u32()?;
        let positions = u64::from_le_bytes(c.array()?);
        let size = usize::try_from(c.u32()?).map_err(|_| HabitError::Short)?;
        let name = String::from_utf8(c.take(size)?.to_vec()).map_err(|_| HabitError::Name)?;
        let count = usize::try_from(c.u32()?).map_err(|_| HabitError::Short)?;
        if count != NF {
            return Err(HabitError::Weights(count));
        }
        let weights = (0..NF)
            .map(|_| Ok(f64::from_le_bytes(c.array()?)))
            .collect::<Result<Vec<f64>, HabitError>>()?;
        let rsq = (0..3 * NKEY)
            .map(|_| Ok(f32::from_le_bytes(c.array()?)))
            .collect::<Result<Vec<f32>, HabitError>>()?;
        let band = Band {
            finish: Finish::of(&name)?,
            name,
            games,
            positions,
            weights,
            rsq,
            reply: c.table()?,
            follow: c.table()?,
            exact_reply: c.table()?,
            exact_follow: c.table()?,
        };
        match c.0.len() {
            0 => Ok(band),
            left => Err(HabitError::Left(left)),
        }
    }

    /// The band called `name`, read from the compiled-in file again each time (a choice between
    /// the six reads each in turn and drops it); `cached` keeps one.
    pub fn load(name: &str) -> Result<Band, HabitError> {
        let bytes = file(name).ok_or_else(|| HabitError::Unknown(name.to_owned()))?;
        Band::read(bytes)
    }

    /// The rate of the move `key` in part `phase` of the game.
    fn rate(&self, phase: usize, key: usize) -> f64 {
        f64::from(self.rsq.get(phase * NKEY + key).copied().unwrap_or(1.0))
    }

    fn reply(&self, key: usize) -> (u32, u32) {
        self.reply.get(key as u64).unwrap_or((0, 0))
    }

    fn follow(&self, key: usize) -> (u32, u32) {
        self.follow.get(key as u64).unwrap_or((0, 0))
    }

    fn exact_reply(&self, key: u64) -> Option<(u32, u32)> {
        self.exact_reply.get(key)
    }

    fn exact_follow(&self, key: u64) -> Option<(u32, u32)> {
        self.exact_follow.get(key)
    }

    /// The score of every legal move of the turn at `fen`, the best of them 0: `(uci, score)` in
    /// the position's order. `None` when the position cannot be read.
    pub fn scores(&self, fen: &Fen, before: &Before) -> Option<Vec<(String, f64)>> {
        let pos = position(fen)?;
        let (opp, own) = last_moves(before);
        let ctx = Ctx::of(&pos, opp, own);
        let pre = Pre::of(&pos);
        let mut feats = Vec::new();
        let found: Vec<(String, f64)> = pos
            .legal_moves()
            .into_iter()
            .map(|m| {
                move_feats(&pos, &ctx, &pre, m, self, &mut feats);
                let score = feats
                    .iter()
                    .map(|(i, v)| {
                        f64::from(*v) * self.weights.get(usize::from(*i)).copied().unwrap_or(0.0)
                    })
                    .sum();
                (
                    UciMove::from_move(m, CastlingMode::Standard).to_string(),
                    score,
                )
            })
            .collect();
        let best = found.iter().map(|s| s.1).fold(f64::NEG_INFINITY, f64::max);
        Some(found.into_iter().map(|(u, s)| (u, s - best)).collect())
    }
}

impl Band {
    /// The habit number of every legal move as One pick + habits reads it: `scores`, and when the
    /// side to move is far ahead also what the finishing facts add (`finish`). On every other turn
    /// it is `scores`, bit for bit.
    pub fn finishing_scores(&self, fen: &Fen, before: &Before) -> Option<Vec<(String, f64)>> {
        let mut found = self.scores(fen, before)?;
        let pos = position(fen)?;
        let (_, own) = last_moves(before);
        // `scores` lists the moves in the position's order
        let moves = pos
            .legal_moves()
            .into_iter()
            .zip(&found)
            .map(|(m, s)| (m, s.1));
        if let Some(added) = self.finish.added(&pos, own, moves) {
            for (score, more) in found.iter_mut().zip(added) {
                score.1 += more;
            }
        }
        Some(found)
    }
}

/// The other side's last move and the mover's own, as the numbers see them: the first from the
/// position before it, the second rebuilt from its squares and the piece that stands on the
/// to-square after it.
fn last_moves(before: &Before) -> (Option<Move>, Option<Move>) {
    let Some((fen, uci)) = &before.prev else {
        return (None, None);
    };
    let Some(prev) = position(fen) else {
        return (None, None);
    };
    let opp = find_move(&prev, uci);
    let own = before.own.as_deref().and_then(|u| own_move(&prev, u));
    (opp, own)
}

/// `uci`, a move of the side that moved before the position `prev` came about.
fn own_move(prev: &Chess, uci: &str) -> Option<Move> {
    let UciMove::Normal {
        from,
        to,
        promotion,
    } = uci.parse::<UciMove>().ok()?
    else {
        return None;
    };
    let role = prev.board().role_at(to)?;
    Some(Move::Normal {
        role: if promotion.is_some() {
            Role::Pawn
        } else {
            role
        },
        from,
        capture: None,
        to,
        promotion,
    })
}

static CACHE: [OnceLock<Result<Band, HabitError>>; 6] = [
    OnceLock::new(),
    OnceLock::new(),
    OnceLock::new(),
    OnceLock::new(),
    OnceLock::new(),
    OnceLock::new(),
];

/// The band called `name`, read on first use and kept for the rest of the run.
pub fn cached(name: &str) -> Result<&'static Band, HabitError> {
    let at = BANDS
        .iter()
        .position(|b| *b == name)
        .ok_or_else(|| HabitError::Unknown(name.to_owned()))?;
    let cell = CACHE.get(at).ok_or(HabitError::Short)?;
    match cell.get_or_init(|| Band::load(name)) {
        Ok(band) => Ok(band),
        Err(e) => Err(e.clone()),
    }
}

/// How well a band's habit score alone, with weight 1, finds the moves played.
#[derive(Debug, Clone, PartialEq)]
pub struct Fit {
    pub band: &'static str,
    /// The share of turns where the played move scored best, 0 to 1.
    pub first: f64,
    /// "1 in N": the chance it gave the moves played, as a geometric mean.
    pub one_in: f64,
    pub turns: usize,
}

/// Each band's fit to the turns, in `BANDS` order. The bands are read one after the other and
/// each is dropped before the next.
pub fn rank(turns: &[&Faced]) -> Result<Vec<Fit>, HumanError> {
    BANDS
        .iter()
        .map(|name| {
            let band = Band::load(name)?;
            let (mut log, mut first, mut counted) = (0.0, 0_usize, 0_usize);
            for f in turns {
                let Some(played) = f.turn.moves.get(f.played) else {
                    continue;
                };
                let Some(scores) = band.scores(&f.fen, &f.before) else {
                    continue;
                };
                let Some(own) = scores.iter().find(|s| s.0 == played.uci).map(|s| s.1) else {
                    continue;
                };
                let all: f64 = scores.iter().map(|s| s.1.exp()).sum();
                log += own - all.ln();
                first += usize::from(own >= 0.0);
                counted += 1;
            }
            let n = counted.max(1) as f64;
            Ok(Fit {
                band: name,
                first: first as f64 / n,
                one_in: (-log / n).exp(),
                turns: counted,
            })
        })
        .collect()
}

/// The band that fits the turns best (the lowest "1 in N"; the lower band of two equal ones).
pub fn choose(turns: &[&Faced]) -> Result<&'static str, HumanError> {
    let fits = rank(turns)?;
    let mut best: Option<&Fit> = None;
    for f in &fits {
        if best.is_none_or(|b| f.one_in < b.one_in) {
            best = Some(f);
        }
    }
    best.map(|f| f.band)
        .ok_or_else(|| HumanError::Damaged("there are no habit bands".to_owned()))
}

/// The moves of `pv` as far as four halfmoves, played from `pos`: the change of material seen
/// from the mover's side after two and after four of them. A shorter line keeps its last value.
fn material_after(pos: &Chess, pv: &[String]) -> (i32, i32) {
    let mover = pos.turn();
    let now = |p: &Chess| material(p, mover) - material(p, !mover);
    let start = now(pos);
    let mut seen = Vec::with_capacity(4);
    let mut current = pos.clone();
    for uci in pv.iter().take(4) {
        let Some(next) = crate::mat::play_uci(&current, uci) else {
            break;
        };
        seen.push(now(&next) - start);
        current = next;
    }
    let at = |n: usize| seen.get(n).or(seen.last()).copied().unwrap_or(0);
    (at(1), at(3))
}

/// Whether the move whose engine line is `pv` drops 3 points of material or more, and 5 or more:
/// both its second and its fourth halfmove leave it that far down. Pawn 1, knight and bishop 3,
/// rook 5, queen 9, promotions counted.
pub fn drops(pos: &Chess, pv: &[String]) -> (bool, bool) {
    let (m2, m4) = material_after(pos, pv);
    (m2 <= -3 && m4 <= -3, m2 <= -5 && m4 <= -5)
}

/// Every part of the habit score of every move: (uci, [(place, value, weight)], [(fact, value, weight)] when far ahead).
#[allow(clippy::type_complexity)]
impl Band {
    pub fn parts(&self, fen: &Fen, before: &Before) -> Option<(usize, Vec<(String, Vec<(u16, f64, f64)>, Option<Vec<(&'static str, f64, f64)>>)>)> {
        let pos = position(fen)?;
        let (opp, own) = last_moves(before);
        let ctx = Ctx::of(&pos, opp, own);
        let pre = Pre::of(&pos);
        let scores = self.scores(fen, before)?;
        let mut feats = Vec::new();
        let out = pos.legal_moves().into_iter().zip(&scores).map(|(m, s)| {
            move_feats(&pos, &ctx, &pre, m, self, &mut feats);
            let list = feats.iter().map(|(i, v)| (*i, f64::from(*v), self.weights[usize::from(*i)])).collect();
            (s.0.clone(), list, self.finish.list(&pos, own, m, s.1))
        }).collect();
        Some((feats::phase_of(&pos), out))
    }
    /// Made and possible of a move: rate by square, as a reply, and the exact reply.
    pub fn counts(&self, fen: &Fen, before: &Before, uci: &str) -> Option<String> {
        let pos = position(fen)?;
        let (opp, _) = last_moves(before);
        let m = find_move(&pos, uci)?;
        let (rate, r, e) = feats::counts_of(&pos, opp, m, self);
        Some(format!("rate {rate:.6} reply {r:?} exact {e:?}"))
    }
}
