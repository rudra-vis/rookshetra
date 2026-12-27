//! One pick and One pick + control (Step 10as, part 4). Every legal move of a turn carries a few
//! numbers, its tags, and its chance is `e^(weights · tags)` over the same of every legal move: one
//! function for every level, only the weights differ, counted from the level's own games.
//!
//! The tags and the fit are those of the Python in the datasets folder (`tools/choice.py`:
//! `FEATS`, `features`, `fit`, `softmax`; `tools/control.py`: `control_feats`; the kept 9 of
//! `tools/worth4.py`). Where the two differ, the Python wins; `coach profile pick-check` compares
//! them. Pure: no I/O.

use super::habits::{self, Band};
use super::{Faced, OptKind, Piece, Profile2, Turn, default_profile, stage_of};
use crate::grades::Grade;
use crate::human::{HumanError, Tier};
use crate::levels::SplitMix64;
use crate::material::{find_move, position};
use crate::model::Fen;
use shakmaty::{Bitboard, Board, Chess, Color, Position, Role, Square, attacks};

/// The names of the tags, in the order of a row: the 31 of One pick, then the 9 control numbers
/// One pick + control adds.
pub const TAGS: [&str; 40] = [
    "g_exc",
    "g_good",
    "g_great",
    "k_missed_mate",
    "k_hung_piece",
    "k_ignored_threat",
    "k_missed_only_move",
    "k_missed_win",
    "k_greedy_capture",
    "k_pawn_takes_capture",
    "k_pawn_takes_quiet",
    "k_slip_better",
    "k_slip_worse",
    "p_N",
    "p_B",
    "p_R",
    "p_Q",
    "p_K",
    "takes_back",
    "hits_mover",
    "capture",
    "check",
    "escape",
    "same_piece",
    "threat",
    "capture_ahead",
    "underpromote",
    "castle",
    "weak_after_weak",
    "weak_mid",
    "weak_end",
    "control_unsafe",
    "control_focus",
    "control_new_piece",
    "control_own_ctrl",
    "control_opp_ctrl",
    "control_space",
    "control_escape",
    "control_my_danger",
    "control_material",
];

/// The three tags One pick + habits adds after the 40: two drops and the habit score.
pub const HABIT_TAGS: [&str; 3] = ["drops_3", "drops_5", "habit"];

/// Every tag name of the widest picker, in the order of a row (the first 31 are One pick's).
pub fn tag_names() -> impl Iterator<Item = &'static str> {
    TAGS.into_iter().chain(HABIT_TAGS)
}

/// Where the tag called `name` stands in a row of the widest picker.
pub fn tag_at(name: &str) -> Option<usize> {
    tag_names().position(|t| t == name)
}

// where each tag stands in a row
const G_EXC: usize = 0;
const G_GOOD: usize = 1;
const G_GREAT: usize = 2;
/// The ten mistake kinds follow in the order of `OptKind::ALL`.
const KINDS: usize = 3;
/// Knight, bishop, rook, queen, king follow; a pawn is the base.
const PIECES: usize = 13;
const TAKES_BACK: usize = 18;
const HITS_MOVER: usize = 19;
const CAPTURE: usize = 20;
const CHECK: usize = 21;
const ESCAPE: usize = 22;
const SAME_PIECE: usize = 23;
const THREAT: usize = 24;
const CAPTURE_AHEAD: usize = 25;
const UNDERPROMOTE: usize = 26;
const CASTLE: usize = 27;
const WEAK_AFTER_WEAK: usize = 28;
const WEAK_MID: usize = 29;
const WEAK_END: usize = 30;
const ONE: usize = 31;
/// One pick + control weighs these 40 tags and no more, whatever a row holds after them.
const CONTROL_WIDTH: usize = 40;
const DROPS_3: usize = 40;
const DROPS_5: usize = 41;
const HABIT: usize = 42;
const HABITS_WIDTH: usize = 43;

/// A capture counts as one made ahead when the best move leaves this many centipawns or more.
const AHEAD_CP: i32 = 300;
/// How far the fit leans towards "no effect".
pub const LEAN: f64 = 0.1;
const NEWTON_STEPS: u32 = 30;

/// Which of the pickers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picker {
    /// One pick: the 31 tags.
    One,
    /// One pick + control: the same and the 9 control numbers.
    Control,
    /// One pick + habits: the same and two drops tags and the habit score of a rating band, which
    /// has its finishing part on a turn far ahead (`habits::finish`).
    Habits,
    /// One pick + habits without the finishing part, as it was in Step 10ay. The same weights.
    HabitsPlain,
}

impl Picker {
    pub const ALL: [Picker; 4] = [
        Picker::One,
        Picker::Control,
        Picker::Habits,
        Picker::HabitsPlain,
    ];

    /// Those a profile keeps weights for, in the order of its file. `HabitsPlain` plays with the
    /// weights of `Habits`.
    pub const FITTED: [Picker; 3] = [Picker::One, Picker::Control, Picker::Habits];

    /// The word in the profile file, in the settings and with a saved game.
    pub fn name(self) -> &'static str {
        match self {
            Picker::One => "one-pick",
            Picker::Control => "one-pick-control",
            Picker::Habits => "one-pick-habits",
            Picker::HabitsPlain => "one-pick-habits-plain",
        }
    }

    pub fn from_name(name: &str) -> Option<Picker> {
        Picker::ALL.into_iter().find(|p| p.name() == name)
    }

    /// How many tags it weighs.
    pub fn width(self) -> usize {
        match self {
            Picker::One => ONE,
            Picker::Control => CONTROL_WIDTH,
            Picker::Habits | Picker::HabitsPlain => HABITS_WIDTH,
        }
    }

    /// Whether it reads the habits of a rating band.
    pub fn has_band(self) -> bool {
        matches!(self, Picker::Habits | Picker::HabitsPlain)
    }
}

/// A level's weights, one for each tag of each picker.
#[derive(Debug, Clone, PartialEq)]
pub struct Weights {
    pub one: Vec<f64>,
    pub control: Vec<f64>,
    /// Empty in a profile made before One pick + habits.
    pub habits: Vec<f64>,
}

impl Weights {
    pub fn of(&self, picker: Picker) -> &[f64] {
        match picker {
            Picker::One => &self.one,
            Picker::Control => &self.control,
            Picker::Habits | Picker::HabitsPlain => &self.habits,
        }
    }
}

/// What came before a turn.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Before {
    /// The last move of the game, the other side's: the position before it and the move.
    pub prev: Option<(Fen, String)>,
    /// The mover's own last move.
    pub own: Option<String>,
    /// Whether that move was a mistake.
    pub own_weak: bool,
}

/// Pawn 1, knight and bishop 3, rook 5, queen 9; a king is 0.
fn value(role: Role) -> i32 {
    match role {
        Role::Pawn => 1,
        Role::Knight | Role::Bishop => 3,
        Role::Rook => 5,
        Role::Queen => 9,
        Role::King => 0,
    }
}

/// The two squares of a move written as UCI.
fn squares(uci: &str) -> Option<(Square, Square)> {
    Some((uci.get(0..2)?.parse().ok()?, uci.get(2..4)?.parse().ok()?))
}

/// Whether the move from `from` to `to` takes something: `to` is occupied, or a pawn changes file.
fn takes(board: &Board, from: Square, to: Square) -> bool {
    board.piece_at(to).is_some()
        || (board.role_at(from) == Some(Role::Pawn) && from.file() != to.file())
}

/// The squares the piece on `square` attacks (pins are not looked at).
fn attacks_of(board: &Board, square: Square) -> Bitboard {
    board.piece_at(square).map_or(Bitboard::EMPTY, |piece| {
        attacks::attacks(square, piece, board.occupied())
    })
}

/// A piece they can win by the first picker's reading: not a king, attacked by `own`'s enemy, and
/// by something cheaper or not covered at all.
fn in_danger(board: &Board, square: Square, own: Color) -> bool {
    let Some(role) = board.role_at(square).filter(|r| *r != Role::King) else {
        return false;
    };
    let cheapest = board
        .attacks_to(square, !own, board.occupied())
        .into_iter()
        .filter_map(|from| board.role_at(from))
        .map(|r| if r == Role::King { 50 } else { value(r) })
        .min();
    cheapest.is_some_and(|a| {
        a < value(role) || board.attacks_to(square, own, board.occupied()).is_empty()
    })
}

/// For each side, every square it controls with its cheapest attacker (a king counts 100).
struct Control {
    white: [u8; 64],
    black: [u8; 64],
}

const FREE: u8 = u8::MAX;

impl Control {
    fn of(board: &Board) -> Control {
        let mut maps = Control {
            white: [FREE; 64],
            black: [FREE; 64],
        };
        for from in board.occupied() {
            let Some(piece) = board.piece_at(from) else {
                continue;
            };
            let cost = match piece.role {
                Role::King => 100,
                other => u8::try_from(value(other)).unwrap_or(FREE),
            };
            let map = match piece.color {
                Color::White => &mut maps.white,
                Color::Black => &mut maps.black,
            };
            for to in attacks_of(board, from) {
                if let Some(found) = map.get_mut(usize::from(to))
                    && cost < *found
                {
                    *found = cost;
                }
            }
        }
        maps
    }

    /// The cheapest attacker `side` has on `square`.
    fn cheapest(&self, side: Color, square: Square) -> Option<u8> {
        let map = match side {
            Color::White => &self.white,
            Color::Black => &self.black,
        };
        map.get(usize::from(square)).copied().filter(|v| *v != FREE)
    }

    /// The squares `side` controls.
    fn held(&self, side: Color) -> impl Iterator<Item = Square> {
        Square::ALL
            .into_iter()
            .filter(move |s| self.cheapest(side, *s).is_some())
    }

    /// How many it controls, and how many of them in the other half.
    fn counts(&self, side: Color) -> (i32, i32) {
        self.held(side).fold((0, 0), |(all, far), s| {
            let rank = u32::from(s.rank());
            let theirs = match side {
                Color::White => rank >= 4,
                Color::Black => rank <= 3,
            };
            (all + 1, far + i32::from(theirs))
        })
    }

    /// A piece they can win by the control numbers' reading.
    fn danger(&self, board: &Board, square: Square) -> bool {
        let Some(piece) = board.piece_at(square).filter(|p| p.role != Role::King) else {
            return false;
        };
        self.cheapest(!piece.color, square).is_some_and(|a| {
            i32::from(a) < value(piece.role) || self.cheapest(piece.color, square).is_none()
        })
    }

    /// In the fight: it attacks an enemy piece, or an enemy piece attacks it.
    fn fight(&self, board: &Board, square: Square) -> bool {
        board.color_at(square).is_some_and(|color| {
            self.cheapest(!color, square).is_some()
                || (attacks_of(board, square) & board.by_color(!color)).any()
        })
    }

    /// The pieces of `side` that are in danger.
    fn in_danger(&self, board: &Board, side: Color) -> Bitboard {
        board
            .by_color(side)
            .into_iter()
            .filter(|s| self.danger(board, *s))
            .collect()
    }
}

/// The 9 control numbers of a position, ready to be read for each move.
struct Numbers<'a> {
    board: &'a Board,
    side: Color,
    maps: Control,
    own: (i32, i32),
    other: i32,
    mine: Bitboard,
}

impl<'a> Numbers<'a> {
    fn of(board: &'a Board, side: Color) -> Numbers<'a> {
        let maps = Control::of(board);
        Numbers {
            board,
            side,
            own: maps.counts(side),
            other: maps.counts(!side).0,
            mine: maps.in_danger(board, side),
            maps,
        }
    }

    /// In the order of the last 9 names of `TAGS`.
    fn read(&self, uci: &str, from: Square, to: Square, after: &Board) -> [f64; 9] {
        let maps = Control::of(after);
        let gained = match self.board.role_at(to) {
            Some(taken) => value(taken),
            None => {
                i32::from(self.board.role_at(from) == Some(Role::Pawn) && from.file() != to.file())
            }
        };
        let promoted = uci
            .get(4..5)
            .and_then(|c| c.chars().next())
            .and_then(Role::from_char)
            .map_or(0, |r| value(r) - 1);
        let unsafe_there = maps.danger(after, to);
        let lost = if unsafe_there {
            after.role_at(to).map_or(0, value)
        } else {
            0
        };
        let (own, far) = maps.counts(self.side);
        let other = maps.counts(!self.side).0;
        let mut mine = maps.in_danger(after, self.side);
        mine.discard(to);
        let mut was = self.mine;
        was.discard(from);
        let fighting = self.maps.fight(self.board, from);
        let count = |b: Bitboard| i32::try_from(b.count()).unwrap_or(0);
        [
            i32::from(unsafe_there),
            i32::from(fighting),
            i32::from(!fighting && maps.fight(after, to)),
            own - self.own.0,
            other - self.other,
            far - self.own.1,
            i32::from(self.mine.contains(from)),
            count(mine) - count(was),
            gained + promoted - lost,
        ]
        .map(f64::from)
    }
}

/// What the last move of the game left to answer: the square it landed on, and whether it took.
fn last_move(before: &Before) -> Option<(Square, bool)> {
    let (fen, uci) = before.prev.as_ref()?;
    let pos: Chess = position(fen)?;
    let (from, to) = squares(uci)?;
    Some((to, takes(pos.board(), from, to)))
}

fn put(row: &mut [f64], at: usize, on: bool) {
    if on && let Some(cell) = row.get_mut(at) {
        *cell = 1.0;
    }
}

/// The tags of every move of a turn of the position `fen`, in the turn's order: `picker.width()`
/// numbers a move. `None` when the position or one of the moves cannot be read, and for One pick +
/// habits, which needs a band (`habit_tags`).
pub fn tags(picker: Picker, fen: &Fen, turn: &Turn, before: &Before) -> Option<Vec<Vec<f64>>> {
    rows_of(picker, fen, turn, before, None)
}

/// The 43 tags of One pick + habits for every move of a turn, with the habit score of `band`: with
/// its finishing part for `Picker::Habits`, without it for `Picker::HabitsPlain`.
pub fn habit_tags(
    picker: Picker,
    fen: &Fen,
    turn: &Turn,
    before: &Before,
    band: &Band,
) -> Option<Vec<Vec<f64>>> {
    rows_of(picker, fen, turn, before, Some(band))
}

fn rows_of(
    picker: Picker,
    fen: &Fen,
    turn: &Turn,
    before: &Before,
    band: Option<&Band>,
) -> Option<Vec<Vec<f64>>> {
    let pos: Chess = position(fen)?;
    let habit = match (picker, band) {
        (Picker::Habits, Some(band)) => Some(band.finishing_scores(fen, before)?),
        (Picker::HabitsPlain, Some(band)) => Some(band.scores(fen, before)?),
        (Picker::Habits | Picker::HabitsPlain, None) => return None,
        _ => None,
    };
    let board = pos.board();
    let side = pos.turn();
    let last = last_move(before);
    let own_to = before.own.as_deref().and_then(squares).map(|(_, to)| to);
    let stage = stage_of(turn.number);
    let numbers = (picker != Picker::One).then(|| Numbers::of(board, side));
    turn.moves
        .iter()
        .map(|m| {
            let (from, to) = squares(&m.uci)?;
            let after = pos.clone().play(find_move(&pos, &m.uci)?).ok()?;
            let next = after.board();
            let mut row = vec![0.0; ONE];
            if let Some(option) = m.option {
                let kind = OptKind::ALL.iter().position(|k| *k == option.kind)?;
                put(&mut row, KINDS + kind, true);
                put(&mut row, WEAK_AFTER_WEAK, before.own_weak);
                put(&mut row, WEAK_MID, stage == 1);
                put(&mut row, WEAK_END, stage == 2);
            } else {
                put(&mut row, G_EXC, m.grade == Grade::Excellent);
                put(&mut row, G_GOOD, m.grade == Grade::Good);
                put(
                    &mut row,
                    G_GREAT,
                    matches!(m.grade, Grade::Great | Grade::Brilliant),
                );
            }
            // a pawn is the base: it has no tag
            if !matches!(m.piece, Piece::Pawn | Piece::Nothing) {
                put(&mut row, PIECES + m.piece.index() - 1, true);
            }
            let capture = takes(board, from, to);
            let answered = last.filter(|(at, _)| capture && *at == to);
            put(&mut row, TAKES_BACK, answered.is_some_and(|(_, took)| took));
            put(
                &mut row,
                HITS_MOVER,
                answered.is_some_and(|(_, took)| !took),
            );
            put(&mut row, CAPTURE, capture);
            put(&mut row, CHECK, after.is_check());
            put(
                &mut row,
                ESCAPE,
                in_danger(board, from, side) && !in_danger(next, to, side),
            );
            put(&mut row, SAME_PIECE, own_to == Some(from));
            let threat = (attacks_of(next, to) & next.by_color(!side) & !next.kings())
                .into_iter()
                .any(|t| in_danger(next, t, !side) && !in_danger(board, t, !side));
            put(&mut row, THREAT, threat);
            put(&mut row, CAPTURE_AHEAD, capture && turn.best >= AHEAD_CP);
            put(
                &mut row,
                UNDERPROMOTE,
                m.uci.len() == 5 && !m.uci.ends_with('q'),
            );
            put(
                &mut row,
                CASTLE,
                m.piece == Piece::King
                    && u32::from(from.file()).abs_diff(u32::from(to.file())) == 2,
            );
            if let Some(numbers) = &numbers {
                row.extend(numbers.read(&m.uci, from, to, next));
            }
            if let Some(habit) = &habit {
                row.resize(HABITS_WIDTH, 0.0);
                put(&mut row, DROPS_3, m.drops_3);
                put(&mut row, DROPS_5, m.drops_5);
                let score = habit.iter().find(|(uci, _)| *uci == m.uci)?.1;
                *row.get_mut(HABIT)? = score;
            }
            Some(row)
        })
        .collect()
}

/// A turn as the fit reads it: the tags of every move, and the one played.
#[derive(Debug, Clone, PartialEq)]
pub struct Example {
    pub rows: Vec<Vec<f64>>,
    pub chosen: usize,
}

impl Example {
    /// The turn a profile counted, with all 43 tags when there is a band to score the habits
    /// with, else the 40 of One pick + control. The habit score is the one without its finishing
    /// part: both kinds of One pick + habits play with these weights, and the finishing part was
    /// tested on top of weights fitted without it.
    pub fn of(faced: &Faced, band: Option<&Band>) -> Option<Example> {
        let rows = match band {
            Some(band) => habit_tags(
                Picker::HabitsPlain,
                &faced.fen,
                &faced.turn,
                &faced.before,
                band,
            )?,
            None => tags(Picker::Control, &faced.fen, &faced.turn, &faced.before)?,
        };
        Some(Example {
            rows,
            chosen: faced.played,
        })
    }
}

fn dot(row: &[f64], weights: &[f64]) -> f64 {
    row.iter().zip(weights).map(|(x, w)| x * w).sum()
}

/// `e^(weights · tags)` of every move over their sum. A row longer than `weights` is read as far
/// as they go.
pub fn softmax(rows: &[Vec<f64>], weights: &[f64]) -> Vec<f64> {
    let scores: Vec<f64> = rows.iter().map(|r| dot(r, weights)).collect();
    let top = scores.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let e: Vec<f64> = scores.iter().map(|s| (s - top).exp()).collect();
    let all: f64 = e.iter().sum();
    e.into_iter().map(|v| v / all).collect()
}

/// One move as the few of its tags that are not zero: the tag's place and its number.
type Cells = Vec<(usize, f64)>;

/// The turns a fit reads, each as its moves and the one played.
struct Sparse {
    turns: Vec<(Vec<Cells>, usize)>,
    width: usize,
}

impl Sparse {
    fn of(examples: &[&Example], width: usize) -> Sparse {
        let turns = examples
            .iter()
            .filter(|e| e.chosen < e.rows.len())
            .map(|e| {
                let rows = e
                    .rows
                    .iter()
                    .map(|r| {
                        r.iter()
                            .take(width)
                            .copied()
                            .enumerate()
                            .filter(|(_, v)| *v != 0.0)
                            .collect()
                    })
                    .collect();
                (rows, e.chosen)
            })
            .collect();
        Sparse { turns, width }
    }

    fn scores(rows: &[Cells], w: &[f64]) -> (Vec<f64>, f64) {
        let scores: Vec<f64> = rows
            .iter()
            .map(|r| {
                r.iter()
                    .map(|(i, v)| w.get(*i).map_or(0.0, |w| w * v))
                    .sum()
            })
            .collect();
        let top = scores.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        (scores, top)
    }

    /// The log chance of the moves played, less the lean.
    fn objective(&self, w: &[f64]) -> f64 {
        let (mut chosen, mut all) = (0.0, 0.0);
        for (rows, at) in &self.turns {
            let (scores, top) = Sparse::scores(rows, w);
            chosen += scores.get(*at).copied().unwrap_or(0.0);
            all += top + scores.iter().map(|s| (s - top).exp()).sum::<f64>().ln();
        }
        chosen - all - 0.5 * LEAN * w.iter().map(|v| v * v).sum::<f64>()
    }

    /// The slope of the objective, and the matrix a Newton step solves with it.
    fn slope(&self, w: &[f64]) -> (Vec<f64>, Vec<Vec<f64>>) {
        let n = self.width;
        let mut g: Vec<f64> = w.iter().map(|v| -LEAN * v).collect();
        let mut h = vec![vec![0.0; n]; n];
        for (i, row) in h.iter_mut().enumerate() {
            if let Some(cell) = row.get_mut(i) {
                *cell = LEAN;
            }
        }
        let mut mean = vec![0.0; n];
        for (rows, at) in &self.turns {
            let (scores, top) = Sparse::scores(rows, w);
            let e: Vec<f64> = scores.iter().map(|s| (s - top).exp()).collect();
            let all: f64 = e.iter().sum();
            mean.iter_mut().for_each(|v| *v = 0.0);
            for (row, e) in rows.iter().zip(&e) {
                let p = e / all;
                for &(i, a) in row {
                    if let Some(m) = mean.get_mut(i) {
                        *m += p * a;
                    }
                    if let Some(line) = h.get_mut(i) {
                        for &(j, b) in row {
                            if let Some(cell) = line.get_mut(j) {
                                *cell += p * a * b;
                            }
                        }
                    }
                }
            }
            for &(i, v) in rows.get(*at).into_iter().flatten() {
                if let Some(g) = g.get_mut(i) {
                    *g += v;
                }
            }
            for ((g, line), a) in g.iter_mut().zip(&mut h).zip(&mean) {
                *g -= a;
                if *a != 0.0 {
                    for (cell, b) in line.iter_mut().zip(&mean) {
                        *cell -= a * b;
                    }
                }
            }
        }
        (g, h)
    }
}

/// `x` of `a x = b`, by elimination with the largest pivot first.
fn solve(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Vec<f64> {
    let n = b.len();
    for col in 0..n {
        let pivot = (col..n)
            .max_by(|x, y| {
                let size = |r: usize| a.get(r).and_then(|l| l.get(col)).map_or(0.0, |v| v.abs());
                size(*x).total_cmp(&size(*y))
            })
            .unwrap_or(col);
        a.swap(col, pivot);
        b.swap(col, pivot);
        let (done, rest) = a.split_at_mut((col + 1).min(n));
        let Some(top) = done.last() else { continue };
        let Some(&head) = top.get(col) else { continue };
        let value = b.get(col).copied().unwrap_or(0.0);
        for (line, v) in rest.iter_mut().zip(b.iter_mut().skip(col + 1)) {
            let part = line.get(col).copied().unwrap_or(0.0) / head;
            if part != 0.0 {
                for (cell, t) in line.iter_mut().zip(top).skip(col) {
                    *cell -= part * t;
                }
                *v -= part * value;
            }
        }
    }
    let mut x = vec![0.0; n];
    for col in (0..n).rev() {
        let Some(line) = a.get(col) else { continue };
        let known: f64 = line.iter().zip(&x).skip(col + 1).map(|(a, x)| a * x).sum();
        let found = line.get(col).map_or(0.0, |head| {
            (b.get(col).copied().unwrap_or(0.0) - known) / head
        });
        if let Some(cell) = x.get_mut(col) {
            *cell = found;
        }
    }
    x
}

/// The weights of the first `width` tags: those under which the pick chooses every tag as often as
/// the games did, leaning a little to no effect (a conditional logit; Newton, halving a step that
/// makes it worse). `choice.py`'s `fit`, step for step.
pub fn fit(examples: &[&Example], width: usize) -> Vec<f64> {
    let data = Sparse::of(examples, width);
    let mut w = vec![0.0; width];
    let mut current = data.objective(&w);
    for _ in 0..NEWTON_STEPS {
        let (g, h) = data.slope(&w);
        let step = solve(h, g);
        let along = |t: f64| -> Vec<f64> { w.iter().zip(&step).map(|(w, s)| w + t * s).collect() };
        let mut t = 1.0;
        let mut new = current;
        while t > 1e-6 {
            new = data.objective(&along(t));
            if new >= current {
                break;
            }
            t /= 2.0;
        }
        w = along(t);
        let gain = new - current;
        current = new;
        if gain < 1e-8 {
            break;
        }
    }
    w
}

/// The weights of every picker from a level's games, from the moves a profile counts. Those of
/// One pick + habits need the `band`; without one they are left out.
pub fn level_weights(games: &[&[Faced]], band: Option<&Band>) -> Weights {
    let examples: Vec<Example> = games
        .iter()
        .flat_map(|g| g.iter())
        .filter_map(|f| Example::of(f, band))
        .collect();
    let all: Vec<&Example> = examples.iter().collect();
    Weights {
        one: fit(&all, Picker::One.width()),
        control: fit(&all, Picker::Control.width()),
        habits: if band.is_some() {
            fit(&all, Picker::Habits.width())
        } else {
            Vec::new()
        },
    }
}

/// What a pick fitted on half of the games found on the other half.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Held {
    /// "1 in N": the geometric mean of the chance it gave the moves played.
    pub one_in: f64,
    /// The share of turns where the move played was its first choice, 0 to 1.
    pub first: f64,
    pub turns: usize,
}

/// How likely a pick fitted on half of the games finds the moves of the other half: "1 in N", and
/// the turns scored. The games that have turns, by id, every other one in a half, as
/// `tools/worth4.py` halves them; each half is scored with weights fitted on the other.
pub fn held_out(games: &[(i64, Vec<Example>)], width: usize) -> (f64, usize) {
    let held = held_out_full(games, width);
    (held.one_in, held.turns)
}

/// `held_out`, and how often the move played was the pick's first choice too.
pub fn held_out_full(games: &[(i64, Vec<Example>)], width: usize) -> Held {
    let mut found: Vec<&(i64, Vec<Example>)> = games.iter().filter(|g| !g.1.is_empty()).collect();
    found.sort_by_key(|g| g.0);
    let half = |h: usize| -> Vec<&Example> {
        found.iter().skip(h).step_by(2).flat_map(|g| &g.1).collect()
    };
    let (mut log, mut turns, mut first) = (0.0, 0_usize, 0_usize);
    for h in [0, 1] {
        let weights = fit(&half(1 - h), width);
        for e in half(h) {
            let p = softmax(&e.rows, &weights);
            log += p.get(e.chosen).copied().unwrap_or(0.0).max(1e-12).ln();
            // the first of equal best chances
            let top = p
                .iter()
                .enumerate()
                .fold(None, |best: Option<(usize, f64)>, (i, v)| match best {
                    Some((_, b)) if *v <= b => best,
                    _ => Some((i, *v)),
                });
            first += usize::from(top.is_some_and(|(i, _)| i == e.chosen));
            turns += 1;
        }
    }
    let n = turns.max(1) as f64;
    Held {
        one_in: (-log / n).exp(),
        first: first as f64 / n,
        turns,
    }
}

/// The weights a level plays with: the profile's own, else those of the profile that ships (a
/// profile made before the pickers keeps its book moves and its thinking times).
pub fn weights(profile: &Profile2, tier: Tier) -> Result<&Weights, HumanError> {
    if let Some(own) = &profile.level(tier).weights {
        return Ok(own);
    }
    default_profile()?
        .level(tier)
        .weights
        .as_ref()
        .ok_or_else(|| HumanError::Damaged("the shipped profile has no weights".to_owned()))
}

/// The weights One pick + habits plays a level with, and the band whose habits they were fitted
/// with: the profile's own, or, when it has none (made before this engine), those that ship, both
/// together and never a mix.
pub fn habit_weights(profile: &Profile2, tier: Tier) -> Result<(&Weights, &str), HumanError> {
    let own = profile.band.as_deref().zip(
        profile
            .level(tier)
            .weights
            .as_ref()
            .filter(|w| !w.habits.is_empty()),
    );
    if let Some((band, weights)) = own {
        return Ok((weights, band));
    }
    let shipped = default_profile()?;
    shipped
        .band
        .as_deref()
        .zip(
            shipped
                .level(tier)
                .weights
                .as_ref()
                .filter(|w| !w.habits.is_empty()),
        )
        .map(|(band, weights)| (weights, band))
        .ok_or_else(|| HumanError::Damaged("the shipped profile has no habit weights".to_owned()))
}

/// Whether `profile` carries its own habit weights and band, or One pick + habits would play with
/// those that ship.
pub fn has_habits(profile: &Profile2) -> bool {
    profile.band.is_some()
        && Tier::ALL.iter().all(|t| {
            profile
                .level(*t)
                .weights
                .as_ref()
                .is_some_and(|w| !w.habits.is_empty())
        })
}

/// The band `profile` plays One pick + habits with.
pub fn habit_band(profile: &Profile2, tier: Tier) -> Result<&'static Band, HumanError> {
    let (_, name) = habit_weights(profile, tier)?;
    Ok(habits::cached(name)?)
}

/// The chance of every move of a turn. On move 1 a slip from the worse half gets none.
pub fn chances(turn: &Turn, rows: &[Vec<f64>], weights: &[f64]) -> Vec<f64> {
    let mut found = softmax(rows, weights);
    if turn.number <= 1 {
        let barred = |at: usize| {
            turn.moves
                .get(at)
                .and_then(|m| m.option)
                .is_some_and(|o| o.kind == OptKind::SlipWorse)
        };
        let left: f64 = found
            .iter()
            .enumerate()
            .filter(|(at, _)| !barred(*at))
            .map(|(_, p)| p)
            .sum();
        if left > 0.0 {
            for (at, p) in found.iter_mut().enumerate() {
                *p = if barred(at) { 0.0 } else { *p / left };
            }
        }
    }
    found
}

/// One draw: the place of the move; `None` when there is nothing to draw from.
pub fn draw(chances: &[f64], rng: &mut SplitMix64) -> Option<usize> {
    let mut at = rng.next_f64() * chances.iter().sum::<f64>();
    let mut chosen = None;
    for (i, p) in chances.iter().enumerate() {
        if *p <= 0.0 {
            continue;
        }
        chosen = Some(i);
        if at < *p {
            break;
        }
        at -= p;
    }
    chosen
}
