//! Puzzles: a mistake or blunder position where the best move is clearly better than the
//! second best, so there is one right answer.
//!
//! `select` is the pure rule, `build_puzzles` finds the positions in the user's analysed games
//! over the `Engine` and `Store` ports, and `check_move` judges an answer. Puzzles belong to a
//! user id, so the same code serves the desktop (always the local user) and the web.

use crate::dates::day_text;
use crate::error::{EngineError, StoreError};
use crate::grades::Grade;
use crate::material::{balance_after, gives_mate, play_uci, position};
use crate::model::{
    Color, EngineLine, Eval, Fen, GameId, Limits, Look, MoveLabel, NewPuzzle, Puzzle, PuzzleId,
    PuzzleKind, PuzzleLook, PuzzleTry, ReviewItem, StoredGame, Strength, UserId,
};
use crate::ports::{Engine, Store};
use crate::winchance::win_chance;
use shakmaty::Position;
use std::collections::{HashMap, HashSet};
use time::{Date, OffsetDateTime};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Options {
    /// Search depth for the puzzle search and for checking an answer.
    pub depth: u8,
    /// Win-chance points the best move must beat the second best by.
    pub min_gap: f64,
    /// Win-chance points a move may give up against the best one and still be accepted.
    pub margin: f64,
}

impl Options {
    /// Options from the config values and a search depth.
    pub fn from_config(config: &crate::config::Config, depth: u8) -> Self {
        Self {
            depth,
            min_gap: f64::from(config.puzzle_gap),
            margin: f64::from(config.puzzle_margin),
        }
    }
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum PuzzleError {
    #[error("store: {0}")]
    Store(#[from] StoreError),
    #[error("engine: {0}")]
    Engine(#[from] EngineError),
    #[error("{0:?} is not a legal move in this position")]
    IllegalMove(String),
    #[error("the engine gave no usable answer")]
    NoAnswer,
}

/// What `select` found: the one right move and how far ahead of the runner-up it is.
#[derive(Debug, Clone, PartialEq)]
pub struct Candidate {
    pub best_uci: String,
    pub line: Vec<String>,
    /// From the side to move.
    pub best_eval: Eval,
    pub second_uci: String,
    /// Win-chance points between the best and the second best move.
    pub gap: f64,
}

/// The runner-up move of a MultiPV answer, when there is one.
pub fn second_best(lines: &[EngineLine]) -> Option<String> {
    lines.get(1)?.pv.first().cloned()
}

/// A puzzle candidate when the engine's best line beats its second line by at least `min_gap`
/// win-chance points (both scores are from the side to move, best line first). One line only,
/// or lines without moves, give none.
pub fn select(lines: &[EngineLine], min_gap: f64) -> Option<Candidate> {
    let (best, second) = (lines.first()?, lines.get(1)?);
    let best_uci = best.pv.first()?.clone();
    let second_uci = second.pv.first()?.clone();
    let gap = win_chance(best.eval) - win_chance(second.eval);
    (gap >= min_gap).then(|| Candidate {
        best_uci,
        line: best.pv.clone(),
        best_eval: best.eval,
        second_uci,
        gap,
    })
}

/// What a run of `build_puzzles` did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BuildSummary {
    /// Mistake and blunder positions searched in this run.
    pub searched: u32,
    /// New puzzles saved.
    pub created: u32,
    /// Positions searched that had no clear best move.
    pub unclear: u32,
    /// Misses of his turned into missed-win puzzles from the saved rows, with no search (Step 10n).
    pub missed_wins: u32,
}

/// Turns the user's labelled mistakes and blunders into puzzles. A position is searched once
/// with two lines: its runner-up move is saved on the eval row, which is how a later run knows
/// to skip it, and a puzzle plus a review due `today` are saved when the gap is big enough.
/// Games that are not fully analysed are left alone.
pub async fn build_puzzles<E, S, P>(
    engine: &E,
    store: &S,
    user: &UserId,
    options: &Options,
    today: Date,
    on_progress: &P,
) -> Result<BuildSummary, PuzzleError>
where
    E: Engine,
    S: Store,
    P: Fn(u32, u32) + Sync,
{
    build_puzzles_in(engine, store, user, options, today, None, on_progress).await
}

/// `build_puzzles` for one game (Step 10ba): the queue calls this after each game it analyses, so
/// the work no longer grows with the number of games in the account. A game that is not one of
/// his own (a study or engine game) gives no puzzle.
pub async fn build_puzzles_for_game<E, S, P>(
    engine: &E,
    store: &S,
    user: &UserId,
    options: &Options,
    today: Date,
    game: GameId,
    on_progress: &P,
) -> Result<BuildSummary, PuzzleError>
where
    E: Engine,
    S: Store,
    P: Fn(u32, u32) + Sync,
{
    build_puzzles_in(engine, store, user, options, today, Some(game), on_progress).await
}

async fn build_puzzles_in<E, S, P>(
    engine: &E,
    store: &S,
    user: &UserId,
    options: &Options,
    today: Date,
    only: Option<GameId>,
    on_progress: &P,
) -> Result<BuildSummary, PuzzleError>
where
    E: Engine,
    S: Store,
    P: Fn(u32, u32) + Sync,
{
    let have: HashSet<(i64, u32)> = store
        .puzzles(user)
        .await?
        .iter()
        .map(|p| (p.game.0, p.ply))
        .collect();
    let mut todo = Vec::new();
    let mut summary = BuildSummary::default();
    for id in ids_in_scope(store, user, only).await? {
        let game = store.game(user, id).await?;
        if !is_own(&game) {
            continue;
        }
        let evals = store.ply_evals(id).await?;
        if evals.len() != game.plies.len() + 1 {
            continue;
        }
        for row in evals {
            let wanted = matches!(row.label, Some(MoveLabel::Mistake | MoveLabel::Blunder))
                && !have.contains(&(id.0, row.ply));
            let Some(ply) = game.plies.get(row.ply as usize).filter(|_| wanted) else {
                continue;
            };
            let stored = match (&row.second_best_uci, row.second) {
                // Analysis v2 already searched this position with two lines: no engine needed
                (Some(second_uci), Some(second)) => {
                    let white = ply.fen_before.white_to_move();
                    Some(vec![
                        EngineLine {
                            eval: row.eval.to_white_view(white),
                            pv: row.pv.clone(),
                        },
                        EngineLine {
                            eval: second.to_white_view(white),
                            pv: vec![second_uci.clone()],
                        },
                    ])
                }
                // searched for a puzzle before v2: the runner-up move is the "searched" marker
                (Some(_), None) => continue,
                (None, _) => None,
            };
            todo.push((id, row, ply.fen_before.clone(), ply.uci.clone(), stored));
        }
    }
    let total = u32::try_from(todo.len()).unwrap_or(u32::MAX);
    for (i, (game, row, fen, played, stored)) in todo.into_iter().enumerate() {
        let (lines, searched) = match stored {
            Some(lines) => (lines, false),
            None => {
                let analysis = engine
                    .analyse(
                        &fen,
                        Limits {
                            depth: options.depth,
                            multipv: 2,
                            strength: Strength::Full,
                            nodes: None,
                        },
                    )
                    .await?;
                summary.searched += 1;
                (analysis.lines, true)
            }
        };
        // a best move equal to the move played is no mistake to learn from
        let candidate = select(&lines, options.min_gap).filter(|c| c.best_uci != played);
        // Write order matters for a run that stops half way: the review and the puzzle first, the
        // "searched" marker (the saved runner-up) last. A failure before the marker means the
        // position is searched again; a failure after it cannot lose a puzzle.
        save_candidate(
            store,
            user,
            game,
            row.ply,
            &fen,
            candidate,
            today,
            &mut summary,
        )
        .await?;
        if let Some(second) = second_best(&lines).filter(|_| searched) {
            let marked = crate::model::PlyEval {
                second_best_uci: Some(second),
                ..row.clone()
            };
            store.save_ply_evals(game, &[marked]).await?;
        }
        on_progress(u32::try_from(i + 1).unwrap_or(u32::MAX), total);
    }
    summary.missed_wins = build_missed_wins(store, user, today, only).await?;
    Ok(summary)
}

/// The games a run looks at: the one it was asked about (Step 10ba), else every own game.
async fn ids_in_scope<S: Store>(
    store: &S,
    user: &UserId,
    only: Option<GameId>,
) -> Result<Vec<GameId>, PuzzleError> {
    Ok(match only {
        Some(game) => vec![game],
        None => store.game_ids(user).await?,
    })
}

/// Puzzles come from his own games only; study and engine games give none.
fn is_own(game: &StoredGame) -> bool {
    game.details.origin == crate::details::Origin::Own
}

/// Turns every Miss of the user's own moves in their own games into a missed-win puzzle (Step 10n),
/// from the rows the analysis saved: the best move, its line and its score. Nothing is searched.
/// A position that already has a puzzle gets no second one. Returns how many were made.
async fn build_missed_wins<S: Store>(
    store: &S,
    user: &UserId,
    today: Date,
    only: Option<GameId>,
) -> Result<u32, PuzzleError> {
    let have: HashSet<(i64, u32)> = store
        .puzzles(user)
        .await?
        .iter()
        .map(|p| (p.game.0, p.ply))
        .collect();
    let mut made = 0;
    for id in ids_in_scope(store, user, only).await? {
        let game = store.game(user, id).await?;
        if !is_own(&game) {
            continue;
        }
        let Some(mine) = game.my_color else {
            continue;
        };
        let evals = store.ply_evals(id).await?;
        if evals.len() != game.plies.len() + 1 {
            continue;
        }
        for row in evals {
            if row.grade != Some(Grade::Miss) || have.contains(&(id.0, row.ply)) {
                continue;
            }
            let Some(ply) = game.plies.get(row.ply as usize) else {
                continue;
            };
            let white = ply.fen_before.white_to_move();
            if white != (mine == Color::White) {
                continue;
            }
            // the best move must be a different move from his, and the line must start with it
            let Some(best) = row.best_uci.clone().filter(|b| *b != ply.uci) else {
                continue;
            };
            if row.pv.first() != Some(&best) {
                continue;
            }
            store
                .add_review(user, ReviewItem::new(id, row.ply, today))
                .await?;
            store
                .add_puzzle(
                    user,
                    &NewPuzzle {
                        kind: PuzzleKind::MissedWin,
                        game: id,
                        ply: row.ply,
                        fen: ply.fen_before.clone(),
                        best_uci: best,
                        line: row.pv.clone(),
                        best_eval: row.eval.to_white_view(white),
                    },
                )
                .await?;
            made += 1;
        }
    }
    Ok(made)
}

/// Saves the review and the puzzle of a candidate, or counts the position as unclear.
#[allow(clippy::too_many_arguments)]
async fn save_candidate<S: Store>(
    store: &S,
    user: &UserId,
    game: crate::model::GameId,
    ply: u32,
    fen: &crate::model::Fen,
    candidate: Option<Candidate>,
    today: Date,
    summary: &mut BuildSummary,
) -> Result<(), PuzzleError> {
    match candidate {
        Some(c) => {
            store
                .add_review(user, ReviewItem::new(game, ply, today))
                .await?;
            store
                .add_puzzle(
                    user,
                    &NewPuzzle {
                        kind: crate::model::PuzzleKind::Mistake,
                        game,
                        ply,
                        fen: fen.clone(),
                        best_uci: c.best_uci,
                        line: c.line,
                        best_eval: c.best_eval,
                    },
                )
                .await?;
            summary.created += 1;
        }
        None => summary.unclear += 1,
    }
    Ok(())
}

/// A review that was never answered: no scheduled answer yet and no wrong answer pending.
pub fn is_new(item: &ReviewItem) -> bool {
    item.interval_days == 0 && item.misses == 0
}

/// The puzzle hub's sections (Step 10n), each as puzzle ids in the order they are practised.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Sections {
    /// Answered before and due today or earlier, oldest due first.
    pub reviews_due: Vec<PuzzleId>,
    /// Never answered, mistake puzzles, oldest first.
    pub new: Vec<PuzzleId>,
    /// Never answered, missed-win puzzles, oldest first.
    pub missed_wins: Vec<PuzzleId>,
    /// Never answered, Punish it puzzles, oldest first (Step 10ap).
    pub punish: Vec<PuzzleId>,
    /// Answered before and not due yet.
    pub later: u32,
}

/// Sorts puzzles with their reviews into the hub's sections. A Punish it puzzle (Step 10ap) that
/// was never answered has its own section; once answered it is a review like any other.
pub fn sections(items: &[(Puzzle, ReviewItem)], today: Date) -> Sections {
    let mut out = Sections::default();
    let mut due: Vec<(Date, PuzzleId)> = Vec::new();
    for (puzzle, review) in items {
        if !is_new(review) {
            if review.due <= today {
                due.push((review.due, puzzle.id));
            } else {
                out.later += 1;
            }
        } else if puzzle.kind == PuzzleKind::MissedWin {
            out.missed_wins.push(puzzle.id);
        } else if puzzle.kind == PuzzleKind::Punish {
            out.punish.push(puzzle.id);
        } else {
            out.new.push(puzzle.id);
        }
    }
    due.sort_by_key(|(day, id)| (*day, id.0));
    out.reviews_due = due.into_iter().map(|(_, id)| id).collect();
    out.new.sort_by_key(|id| id.0);
    out.missed_wins.sort_by_key(|id| id.0);
    out.punish.sort_by_key(|id| id.0);
    out
}

impl Sections {
    /// The order "Next" walks: the reviews that are due, then the new puzzles, the missed wins and
    /// the Punish it puzzles in turn (a new one first), so every kind keeps coming.
    pub fn order(&self) -> Vec<PuzzleId> {
        let mut out = self.reviews_due.clone();
        let mut kinds = [self.new.iter(), self.missed_wins.iter(), self.punish.iter()];
        loop {
            let round: Vec<PuzzleId> = kinds
                .iter_mut()
                .filter_map(Iterator::next)
                .copied()
                .collect();
            if round.is_empty() {
                break;
            }
            out.extend(round);
        }
        out
    }
}

/// Days in a row, ending today, with at least one puzzle answered (Step 10n). A day with no answer
/// yet does not break the streak until it is over, so before today's first answer the streak
/// counts back from yesterday. `days` holds each day once, in any order.
pub fn streak(days: &[Date], today: Date) -> u32 {
    let have: HashSet<Date> = days.iter().copied().collect();
    let mut day = if have.contains(&today) {
        today
    } else {
        match today.previous_day() {
            Some(d) => d,
            None => return 0,
        }
    };
    let mut count = 0;
    while have.contains(&day) {
        count += 1;
        match day.previous_day() {
            Some(d) => day = d,
            None => break,
        }
    }
    count
}

/// The move he played in the game at the puzzle's position, for `judge`; `None` when the game or
/// the move cannot be read.
pub async fn played_move<S: Store>(store: &S, user: &UserId, puzzle: &Puzzle) -> Option<String> {
    let game = store.game(user, puzzle.game).await.ok()?;
    game.plies.get(puzzle.ply as usize).map(|p| p.uci.clone())
}

/// Writes the answers log row of a scheduled answer.
pub async fn log_answer<S: Store>(
    store: &S,
    user: &UserId,
    item: &ReviewItem,
    today: Date,
    quality: u8,
) -> Result<(), StoreError> {
    store
        .log_puzzle_answer(user, item.game, item.ply, today, quality)
        .await
}

/// Writes the try of a visit (Step 10bf): the first wrong move adds it as not solved, so a puzzle
/// left then is not lost, and what ends the visit updates that row. `item` is the review as it
/// was before this answer; `row` is the visit's try so far. Returns the row.
#[allow(clippy::too_many_arguments)]
pub async fn keep_try<S: Store>(
    store: &S,
    user: &UserId,
    row: Option<i64>,
    item: &ReviewItem,
    solved: bool,
    today: Date,
    at: Option<OffsetDateTime>,
) -> Result<i64, StoreError> {
    let held = match row {
        Some(row) => store
            .puzzle_tries(user)
            .await?
            .into_iter()
            .find(|(r, t)| *r == row && t.game == item.game && t.ply == item.ply),
        None => None,
    };
    let before = held.and_then(|(_, t)| t.misses).unwrap_or(0);
    let kept = PuzzleTry {
        game: item.game,
        ply: item.ply,
        day: today,
        at,
        solved,
        misses: Some(before + u32::from(!solved)),
        // what the visit was when it began
        practice: held.map_or(item.due > today, |(_, t)| t.practice),
    };
    match held {
        Some((row, _)) => {
            store.update_puzzle_try(user, row, &kept).await?;
            Ok(row)
        }
        None => store.add_puzzle_try(user, &kept).await,
    }
}

/// How a puzzle has gone so far (Step 10bf): what its last try did, and when.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct History {
    pub solved: bool,
    pub day: Date,
    pub at: Option<OffsetDateTime>,
    /// How many tries are kept.
    pub tries: u32,
}

/// The history of every position that was tried; a position that is not in the map is new. The
/// last try is the one with the latest day, then time, then row.
pub fn histories(tries: &[(i64, PuzzleTry)]) -> HashMap<(GameId, u32), History> {
    /// What "last" is judged by: the day, then the time, then the row.
    type Order = (Date, Option<OffsetDateTime>, i64);
    let mut last: HashMap<(GameId, u32), (Order, History)> = HashMap::new();
    for (row, t) in tries {
        let key = (t.day, t.at, *row);
        let now = History {
            solved: t.solved,
            day: t.day,
            at: t.at,
            tries: 1,
        };
        last.entry((t.game, t.ply))
            .and_modify(|(held_key, held)| {
                let tries = held.tries + 1;
                if key > *held_key {
                    *held_key = key;
                    *held = now;
                }
                held.tries = tries;
            })
            .or_insert((key, now));
    }
    last.into_iter().map(|(k, (_, h))| (k, h)).collect()
}

/// Most moves the solver plays in one puzzle (Step 10m).
pub const MAX_SOLVER_MOVES: usize = 3;

/// Plies of the stored line read for the material at its end: the window `material_facts` uses.
const END_PLIES: usize = 8;

/// The solver's move at `step` (0 is the first): the line holds his moves at even places and the
/// app's replies at odd places.
pub fn step_move(line: &[String], step: usize) -> Option<&str> {
    line.get(2 * step).map(String::as_str)
}

/// The app's reply after the solver's move at `step`.
pub fn reply_move(line: &[String], step: usize) -> Option<&str> {
    line.get(2 * step + 1).map(String::as_str)
}

/// The position the solver faces at `step`, after the line's first `2 * step` plies. None when the
/// line is shorter than that or a move in it does not play.
pub fn step_fen(start: &Fen, line: &[String], step: usize) -> Option<Fen> {
    if line.len() < 2 * step {
        return None;
    }
    line.iter()
        .take(2 * step)
        .try_fold(start.clone(), |here, uci| here.after_uci(uci))
}

/// How many moves the solver plays: the puzzle ends after the first move that mates, or after the
/// first move at which the win is banked (the material balance after the app's reply, plus one
/// static exchange, already equals the balance at the end of the line), and never after more than
/// `MAX_SOLVER_MOVES` or the line's last solver move. At least one.
pub fn solver_moves(start: &Fen, line: &[String]) -> usize {
    let available = line.len().div_ceil(2).clamp(1, MAX_SOLVER_MOVES);
    let Some(start_pos) = position(start) else {
        return 1;
    };
    let me = start_pos.turn();
    let moves: Vec<&str> = line.iter().map(String::as_str).collect();
    let (_, at_end) = balance_after(&start_pos, &moves, me, END_PLIES);
    // a line that mates inside the cap runs to the mate: the material before it does not matter
    let mut here = start_pos.clone();
    let mut positions = Vec::new();
    for k in 1..=available {
        let Some(after) = moves.get(2 * (k - 1)).and_then(|m| play_uci(&here, m)) else {
            return k.saturating_sub(1).max(1);
        };
        if after.is_checkmate() {
            return k;
        }
        positions.push(k);
        here = match moves
            .get(2 * k - 1)
            .and_then(|reply| play_uci(&after, reply))
        {
            Some(next) => next,
            None => break,
        };
    }
    // otherwise the puzzle ends at the first move where the win is banked
    for k in positions {
        let shown = &moves[..moves.len().min(2 * k)];
        if balance_after(&start_pos, shown, me, 2 * k).1 == at_end {
            return k;
        }
    }
    available
}

/// The line under a puzzle: which of his games it came from and what he played there, such as
/// `From your game vs Quietmove_rk, 14 Nov 2026, move 16: you played Nf6 (Blunder).` (Step 10m).
pub fn story_text(
    opponent: &str,
    played: Date,
    fen: &Fen,
    san: &str,
    grade: Option<Grade>,
) -> String {
    let grade = grade.map_or_else(String::new, |g| format!(" ({})", grade_title(g)));
    let number = fen
        .0
        .split_whitespace()
        .nth(5)
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(1);
    format!(
        "From your game vs {opponent}, {}, move {number}: you played {san}{grade}.",
        day_text(played),
    )
}

fn grade_title(grade: Grade) -> String {
    let name = grade.name();
    let mut chars = name.chars();
    chars
        .next()
        .map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

/// The story of `puzzle`, read from its game. A Blunder that sits inside the opening book shows
/// the grade Book; the story names what the puzzle was made from, so it falls back to the label.
pub async fn story<S: Store>(
    store: &S,
    user: &UserId,
    puzzle: &Puzzle,
) -> Result<String, StoreError> {
    story_in_look(store, user, puzzle, Look::AsPlayed).await
}

/// The story of `puzzle` as it is shown in `look` (Step 10ap): a Punish it puzzle names his move
/// before it and whose turn it is; a swapped or mirrored puzzle does not name his move, which is
/// not in that picture. `puzzle` is the stored puzzle, not the one with the look applied.
pub async fn story_in_look<S: Store>(
    store: &S,
    user: &UserId,
    puzzle: &Puzzle,
    look: Look,
) -> Result<String, StoreError> {
    let game = store.game(user, puzzle.game).await?;
    let opponent = match game.my_color {
        Some(Color::Black) => game.white.as_str(),
        _ => game.black.as_str(),
    };
    if puzzle.kind == PuzzleKind::Punish {
        // his move is the one before the opponent's position
        let his = (puzzle.ply as usize)
            .checked_sub(1)
            .and_then(|i| game.plies.get(i));
        return Ok(match his {
            Some(ply) => punish_story_text(
                opponent,
                ply.fen_before
                    .0
                    .split_whitespace()
                    .nth(5)
                    .and_then(|v| v.parse::<u32>().ok())
                    .unwrap_or(1),
                ply.fen_before.white_to_move(),
                &ply.san,
                puzzle.fen.white_to_move(),
            ),
            None => "From one of your games: find what your opponent missed.".to_owned(),
        });
    }
    if look != Look::AsPlayed {
        return Ok(look_story_text(
            opponent,
            game.played_at.date(),
            &puzzle.fen,
        ));
    }
    let evals = store.ply_evals(puzzle.game).await?;
    let san = game
        .plies
        .get(puzzle.ply as usize)
        .map_or("a move", |p| p.san.as_str());
    let row = evals.iter().find(|e| e.ply == puzzle.ply);
    let grade = row
        .and_then(|e| e.grade)
        .filter(|g| *g != Grade::Book)
        .or_else(|| {
            row.and_then(|e| e.label).map(|l| match l {
                MoveLabel::Blunder => Grade::Blunder,
                MoveLabel::Mistake => Grade::Mistake,
                MoveLabel::Inaccuracy => Grade::Inaccuracy,
            })
        });
    Ok(story_text(
        opponent,
        game.played_at.date(),
        &puzzle.fen,
        san,
        grade,
    ))
}

/// How an answer to a puzzle was judged.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Verdict {
    /// The puzzle's own best move.
    Best,
    /// Another move that gives up at most the margin against the best one.
    Acceptable { drop: f64 },
    /// A move that gives up more than the margin.
    Wrong { drop: f64 },
}

impl Verdict {
    /// True when the puzzle counts as solved.
    pub fn solved(&self) -> bool {
        !matches!(self, Verdict::Wrong { .. })
    }
}

/// Judges `uci` as the first answer to `puzzle`: `check_step` at step 0.
pub async fn check_move<E: Engine>(
    engine: &E,
    puzzle: &Puzzle,
    uci: &str,
    options: &Options,
) -> Result<Verdict, PuzzleError> {
    check_step(engine, puzzle, 0, uci, options).await
}

/// Judges `uci` as the solver's move at `step`. The line's own move needs no search; a move that
/// gives checkmate is accepted without one (a search on a mated position has no answer). Any other
/// legal move is searched once from the position after it, and accepted when its score is within
/// `options.margin` win-chance points of the puzzle's best score.
pub async fn check_step<E: Engine>(
    engine: &E,
    puzzle: &Puzzle,
    step: usize,
    uci: &str,
    options: &Options,
) -> Result<Verdict, PuzzleError> {
    judge(engine, puzzle, step, uci, None, options).await
}

/// `check_step` with the move he played in the game, for the Miss puzzles (Step 10n). On a
/// missed-win puzzle (a) his own move is never right, and (b) when the best score is a mate in N
/// the answer must keep a mate that is as fast: the win chance of a slower mate is the same, so
/// only the mate length tells them apart. A mistake puzzle is judged as `check_step` always did.
pub async fn judge<E: Engine>(
    engine: &E,
    puzzle: &Puzzle,
    step: usize,
    uci: &str,
    played: Option<&str>,
    options: &Options,
) -> Result<Verdict, PuzzleError> {
    let uci = uci.trim().to_ascii_lowercase();
    let here = step_fen(&puzzle.fen, &puzzle.line, step).ok_or(PuzzleError::NoAnswer)?;
    let after = here
        .after_uci(&uci)
        .ok_or_else(|| PuzzleError::IllegalMove(uci.clone()))?;
    let expected = if step == 0 {
        Some(puzzle.best_uci.as_str())
    } else {
        step_move(&puzzle.line, step)
    };
    if expected == Some(uci.as_str()) {
        return Ok(Verdict::Best);
    }
    let missed_win = puzzle.kind == PuzzleKind::MissedWin;
    if missed_win && step == 0 && played == Some(uci.as_str()) {
        return Ok(Verdict::Wrong { drop: 100.0 });
    }
    if gives_mate(&here, &uci) {
        return Ok(Verdict::Acceptable { drop: 0.0 });
    }
    // the last mating move of a missed mate: any move that does not mate is one move too slow,
    // whatever it scores, so no search is needed
    if missed_win && too_slow(puzzle.best_eval, Eval::Mate(0), step) && one_move_left(puzzle, step)
    {
        return Ok(Verdict::Wrong { drop: 100.0 });
    }
    let analysis = engine
        .analyse(
            &after,
            Limits {
                depth: options.depth,
                multipv: 1,
                strength: Strength::Full,
                nodes: None,
            },
        )
        .await?;
    let line = analysis.lines.first().ok_or(PuzzleError::NoAnswer)?;
    // the engine scores from the side to move, which is now the opponent
    let drop = win_chance(puzzle.best_eval) - win_chance(line.eval.flip());
    if missed_win && too_slow(puzzle.best_eval, line.eval.flip(), step) {
        return Ok(Verdict::Wrong { drop });
    }
    Ok(if drop <= options.margin {
        Verdict::Acceptable { drop }
    } else {
        Verdict::Wrong { drop }
    })
}

/// True when the puzzle's best score is a mate and `step` is its last mating move.
fn one_move_left(puzzle: &Puzzle, step: usize) -> bool {
    matches!(puzzle.best_eval, Eval::Mate(n) if n > 0 && i64::from(n) - 1 == i64::try_from(step).unwrap_or(i64::MAX))
}

/// True when the puzzle's best score is a mate in N and `after` (the score after the answer, from
/// the solver's view) is not a mate that is as fast: at `step` the answer itself is one of the N
/// moves, so the mate after it may need at most N - step - 1 more.
fn too_slow(best: Eval, after: Eval, step: usize) -> bool {
    let Eval::Mate(n) = best else {
        return false;
    };
    if n <= 0 {
        return false;
    }
    let allowed = i64::from(n) - i64::try_from(step).unwrap_or(i64::MAX) - 1;
    !matches!(after, Eval::Mate(j) if j > 0 && i64::from(j) <= allowed)
}

// ---- Step 10ap: looks and Punish it ----

/// Whether the engine's answer on a look (two lines, scores from the side to move) confirms it:
/// the puzzle is still right by its own rule in the new picture. A mistake or a Punish it puzzle
/// keeps one clear answer, the stored move, by the gap rule. A missed win keeps the win: the
/// stored move must be one of the two lines, within the margin of the best line, and when the
/// stored score is a mate in N the move must still mate in N or fewer.
pub fn look_holds(
    kind: PuzzleKind,
    best_eval: Eval,
    look_best: &str,
    lines: &[EngineLine],
    options: &Options,
) -> bool {
    match kind {
        PuzzleKind::Mistake | PuzzleKind::Punish => {
            select(lines, options.min_gap).is_some_and(|c| c.best_uci == look_best)
        }
        PuzzleKind::MissedWin => {
            let (Some(top), Some(mine)) = (
                lines.first(),
                lines
                    .iter()
                    .find(|l| l.pv.first().map(String::as_str) == Some(look_best)),
            ) else {
                return false;
            };
            match best_eval {
                Eval::Mate(n) if n > 0 => matches!(mine.eval, Eval::Mate(m) if m > 0 && m <= n),
                _ => win_chance(top.eval) - win_chance(mine.eval) <= options.margin,
            }
        }
    }
}

/// A Punish it puzzle before the store has given it an id: the position after one of his
/// mistakes, where the opponent had one clear answer.
#[derive(Debug, Clone, PartialEq)]
pub struct PunishCandidate {
    pub best_uci: String,
    pub line: Vec<String>,
    /// From the side to move.
    pub best_eval: Eval,
}

/// The Punish it candidate in the saved row of the position after his mistake (the opponent's
/// turn): its best move needs a saved runner-up, a gap of `min_gap` or more, and must not be the
/// move the opponent played, since that opponent missed nothing. `white_to_move` is whose turn it
/// is there; the row's scores are White's view.
pub fn punish_candidate(
    next: &crate::model::PlyEval,
    played: &str,
    white_to_move: bool,
    min_gap: f64,
) -> Option<PunishCandidate> {
    let (best, second_uci, second) = (
        next.best_uci.as_ref()?,
        next.second_best_uci.as_ref()?,
        next.second?,
    );
    if next.pv.first() != Some(best) {
        return None;
    }
    let lines = [
        EngineLine {
            eval: next.eval.to_white_view(white_to_move),
            pv: next.pv.clone(),
        },
        EngineLine {
            eval: second.to_white_view(white_to_move),
            pv: vec![second_uci.clone()],
        },
    ];
    let found = select(&lines, min_gap).filter(|c| c.best_uci != played)?;
    Some(PunishCandidate {
        best_uci: found.best_uci,
        line: found.line,
        best_eval: found.best_eval,
    })
}

/// The line under a Punish it puzzle: his move that the opponent could have punished, and whose
/// turn it is, such as `After 16... Nf6 in your game vs Quietmove_rk, White to move: find what
/// your opponent missed.` `white_moved` is who played `san`.
pub fn punish_story_text(
    opponent: &str,
    number: u32,
    white_moved: bool,
    san: &str,
    white_to_move: bool,
) -> String {
    let dots = if white_moved { "." } else { "..." };
    let side = if white_to_move { "White" } else { "Black" };
    format!(
        "After {number}{dots} {san} in your game vs {opponent}, {side} to move: find what your opponent missed."
    )
}

/// The line under a puzzle shown colour swapped or mirrored: his move is not in that picture, so
/// it is not named.
pub fn look_story_text(opponent: &str, played: Date, fen: &Fen) -> String {
    let number = fen
        .0
        .split_whitespace()
        .nth(5)
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(1);
    format!(
        "From your game vs {opponent}, {}, move {number}.",
        day_text(played),
    )
}

/// The opponent's move that led to a puzzle's position (Step 10aw), in the look it is shown in.
/// `fen` is the stored position (before any look); `None` at the start of a game, or when the
/// game's moves do not lead to it.
pub fn last_move_of(game: &StoredGame, ply: u32, fen: &Fen, look: Look) -> Option<String> {
    let led = game.plies.get(ply.checked_sub(1)? as usize)?;
    let after = led.fen_before.after_uci(&led.uci)?;
    let board = |f: &Fen| f.0.split(' ').next().map(str::to_owned);
    if board(&after) != board(fen) {
        return None;
    }
    crate::variants::map_move(look, &led.uci)
}

/// The puzzle as the screen shows it now, and which look that is.
#[derive(Debug, Clone, PartialEq)]
pub struct Shown {
    pub puzzle: Puzzle,
    pub look: Look,
}

/// Picks the look to show. `last` is the look the puzzle's review was last scheduled with (`None`
/// before its first scheduled answer, which is shown as played); `looks` are the saved looks of
/// the user's puzzles. Only a kept look of this puzzle can be shown, and a Punish it puzzle has
/// none. A look changes the position, the best move and the line; the puzzle's id, game and ply
/// stay, so the answer counts against the same item.
pub fn pick_look(puzzle: &Puzzle, last: Option<Look>, looks: &[PuzzleLook]) -> Shown {
    let kept = |look: Look| {
        looks
            .iter()
            .find(|l| l.puzzle == puzzle.id && l.look == look && l.kept)
    };
    let mut available = vec![Look::AsPlayed];
    available.extend(
        [Look::ColourSwap, Look::Mirror]
            .into_iter()
            .filter(|l| puzzle.kind != PuzzleKind::Punish && kept(*l).is_some()),
    );
    let look = crate::variants::next_look(last, &available);
    shown_in(puzzle, look, looks)
}

/// The puzzle in `look`: the stored puzzle as played, or its kept look. A look that is not kept
/// (or a Punish it puzzle, which has none) is shown as played. The screen asks for the look it was
/// given, so the hint and the answer match the board even after a scheduled answer moved the
/// schedule on.
pub fn shown_in(puzzle: &Puzzle, look: Look, looks: &[PuzzleLook]) -> Shown {
    let chosen = looks.iter().find(|l| {
        l.puzzle == puzzle.id
            && l.look == look
            && l.kept
            && look != Look::AsPlayed
            && puzzle.kind != PuzzleKind::Punish
    });
    let Some(chosen) = chosen else {
        return Shown {
            puzzle: puzzle.clone(),
            look: Look::AsPlayed,
        };
    };
    Shown {
        puzzle: Puzzle {
            fen: chosen.fen.clone(),
            best_uci: chosen.best_uci.clone(),
            line: chosen.line.clone(),
            ..puzzle.clone()
        },
        look,
    }
}

/// What a run of `build_variants` did (Step 10ap).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct VariantSummary {
    /// Looks the engine confirmed and looks it did not (kept as dropped, never searched again).
    pub looks_kept: u32,
    pub looks_dropped: u32,
    /// Punish it puzzles saved, and candidates the engine check refused.
    pub punish_made: u32,
    pub punish_refused: u32,
    /// Searches asked of the engine in this run.
    pub searched: u32,
}

fn two_lines(depth: u8) -> Limits {
    Limits {
        depth,
        multipv: 2,
        strength: Strength::Full,
        nodes: None,
    }
}

/// The puzzle's line, starting with its best move.
fn line_of(puzzle: &Puzzle) -> Vec<String> {
    if puzzle.line.first() == Some(&puzzle.best_uci) {
        puzzle.line.clone()
    } else {
        vec![puzzle.best_uci.clone()]
    }
}

/// Builds the Punish it puzzles and the looks of the user's puzzles (Step 10ap), after
/// `build_puzzles`. Each new look is searched once (two lines, the puzzle depth) and saved, kept or
/// dropped; a look already saved is not searched again. A mistake puzzle also gets a Punish it
/// puzzle when the saved row of the position after his move has one clear answer that the opponent
/// did not play and one search at the puzzle depth agrees. Study and engine games have no puzzles,
/// so they give none. `on_progress(done, total)` counts the searches that are planned.
pub async fn build_variants<E, S, P>(
    engine: &E,
    store: &S,
    user: &UserId,
    options: &Options,
    today: Date,
    on_progress: &P,
) -> Result<VariantSummary, PuzzleError>
where
    E: Engine,
    S: Store,
    P: Fn(u32, u32) + Sync,
{
    build_variants_in(engine, store, user, options, today, None, on_progress).await
}

/// `build_variants` for the puzzles of one game (Step 10ba), as the queue asks after each game.
pub async fn build_variants_for_game<E, S, P>(
    engine: &E,
    store: &S,
    user: &UserId,
    options: &Options,
    today: Date,
    game: GameId,
    on_progress: &P,
) -> Result<VariantSummary, PuzzleError>
where
    E: Engine,
    S: Store,
    P: Fn(u32, u32) + Sync,
{
    build_variants_in(engine, store, user, options, today, Some(game), on_progress).await
}

async fn build_variants_in<E, S, P>(
    engine: &E,
    store: &S,
    user: &UserId,
    options: &Options,
    today: Date,
    only: Option<GameId>,
    on_progress: &P,
) -> Result<VariantSummary, PuzzleError>
where
    E: Engine,
    S: Store,
    P: Fn(u32, u32) + Sync,
{
    let mut summary = VariantSummary::default();
    let mut puzzles = store.puzzles(user).await?;
    if let Some(game) = only {
        puzzles.retain(|p| p.game == game);
    }
    let checked: HashSet<(PuzzleId, Look)> = store
        .puzzle_looks(user)
        .await?
        .iter()
        .map(|l| (l.puzzle, l.look))
        .collect();
    // the looks still to check: (puzzle, look, the puzzle's position and line in that look)
    let mut todo = Vec::new();
    for puzzle in puzzles
        .iter()
        .filter(|p| matches!(p.kind, PuzzleKind::Mistake | PuzzleKind::MissedWin))
    {
        for look in [Look::ColourSwap, Look::Mirror] {
            if checked.contains(&(puzzle.id, look)) {
                continue;
            }
            if let Some(variant) = crate::variants::transform(look, &puzzle.fen, &line_of(puzzle)) {
                todo.push((puzzle, look, variant));
            }
        }
    }
    let punish = punish_todo(store, user, &puzzles, options.min_gap).await?;
    let total = u32::try_from(todo.len() + punish.len()).unwrap_or(u32::MAX);
    let mut done = 0u32;
    for (puzzle, look, variant) in todo {
        let analysis = engine
            .analyse(&variant.fen, two_lines(options.depth))
            .await?;
        summary.searched += 1;
        let best = variant.line.first().cloned().unwrap_or_default();
        let kept = look_holds(
            puzzle.kind,
            puzzle.best_eval,
            &best,
            &analysis.lines,
            options,
        );
        store
            .save_puzzle_looks(
                user,
                &[PuzzleLook {
                    puzzle: puzzle.id,
                    look,
                    kept,
                    fen: variant.fen,
                    best_uci: best,
                    line: variant.line,
                    best_eval: puzzle.best_eval,
                }],
            )
            .await?;
        if kept {
            summary.looks_kept += 1;
        } else {
            summary.looks_dropped += 1;
        }
        done += 1;
        on_progress(done, total);
    }
    for candidate in punish {
        let analysis = engine
            .analyse(&candidate.fen, two_lines(options.depth))
            .await?;
        summary.searched += 1;
        let confirmed = select(&analysis.lines, options.min_gap)
            .filter(|c| c.best_uci == candidate.best_uci && c.best_uci != candidate.played);
        match confirmed {
            Some(c) => {
                store
                    .add_review(user, ReviewItem::new(candidate.game, candidate.ply, today))
                    .await?;
                store
                    .add_puzzle(
                        user,
                        &NewPuzzle {
                            kind: PuzzleKind::Punish,
                            game: candidate.game,
                            ply: candidate.ply,
                            fen: candidate.fen,
                            best_uci: c.best_uci,
                            line: c.line,
                            best_eval: c.best_eval,
                        },
                    )
                    .await?;
                summary.punish_made += 1;
            }
            None => summary.punish_refused += 1,
        }
        done += 1;
        on_progress(done, total);
    }
    Ok(summary)
}

/// A Punish it position found in the saved rows, waiting for its one search.
struct PunishTodo {
    game: crate::model::GameId,
    ply: u32,
    fen: Fen,
    best_uci: String,
    /// The move the opponent really played there.
    played: String,
}

/// The mistake puzzles whose next position (the opponent's turn) has a candidate in the saved
/// rows and no puzzle yet.
async fn punish_todo<S: Store>(
    store: &S,
    user: &UserId,
    puzzles: &[Puzzle],
    min_gap: f64,
) -> Result<Vec<PunishTodo>, PuzzleError> {
    let have: HashSet<(i64, u32)> = puzzles.iter().map(|p| (p.game.0, p.ply)).collect();
    let mut games = std::collections::HashMap::new();
    let mut out = Vec::new();
    for puzzle in puzzles.iter().filter(|p| p.kind == PuzzleKind::Mistake) {
        let next = puzzle.ply + 1;
        if have.contains(&(puzzle.game.0, next)) {
            continue;
        }
        if let std::collections::hash_map::Entry::Vacant(slot) = games.entry(puzzle.game) {
            let game = store.game(user, puzzle.game).await?;
            let evals = store.ply_evals(puzzle.game).await?;
            slot.insert((game, evals));
        }
        let Some((game, evals)) = games.get(&puzzle.game) else {
            continue;
        };
        // a game that is not fully analysed (saved rows still missing) gives nothing yet
        if evals.len() != game.plies.len() + 1 {
            continue;
        }
        let (Some(ply), Some(row)) = (
            game.plies.get(next as usize),
            evals.iter().find(|e| e.ply == next),
        ) else {
            continue;
        };
        if let Some(found) =
            punish_candidate(row, &ply.uci, ply.fen_before.white_to_move(), min_gap)
        {
            out.push(PunishTodo {
                game: puzzle.game,
                ply: next,
                fen: ply.fen_before.clone(),
                best_uci: found.best_uci,
                played: ply.uci.clone(),
            });
        }
    }
    Ok(out)
}

/// What the answer log says about one puzzle (Step 10ax).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AnswerFacts {
    /// Its first scheduled answer was right without a wrong try.
    pub first_try_right: bool,
    /// Some scheduled answer passed (right, even after wrong tries).
    pub solved: bool,
}

/// Reads the answer log (oldest first) per position. A position never answered is not in the map.
pub fn answer_facts(
    log: &[(crate::model::GameId, u32, u8)],
) -> std::collections::HashMap<(crate::model::GameId, u32), AnswerFacts> {
    use crate::review::{QUALITY_FIRST_TRY, QUALITY_WITH_RETRIES};
    let mut out = std::collections::HashMap::new();
    for (game, ply, quality) in log {
        out.entry((*game, *ply))
            .and_modify(|f: &mut AnswerFacts| f.solved |= *quality >= QUALITY_WITH_RETRIES)
            .or_insert(AnswerFacts {
                first_try_right: *quality >= QUALITY_FIRST_TRY,
                solved: *quality >= QUALITY_WITH_RETRIES,
            });
    }
    out
}

/// Of the puzzles answered at least once, the share (whole percent) whose first answer was right
/// the first time; `None` before any answer.
pub fn first_try_percent<'a>(facts: impl IntoIterator<Item = &'a AnswerFacts>) -> Option<u32> {
    let (mut right, mut all) = (0_usize, 0_usize);
    for f in facts {
        all += 1;
        right += usize::from(f.first_try_right);
    }
    if all == 0 {
        return None;
    }
    u32::try_from((right * 100 + all / 2) / all).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(cp: i32, mv: &str) -> EngineLine {
        EngineLine {
            eval: Eval::Cp(cp),
            pv: vec![mv.into(), "e7e5".into()],
        }
    }

    #[test]
    fn s10ax_32_the_first_answer_says_right_the_first_time_and_any_pass_says_solved() {
        use crate::model::GameId;
        use crate::review::{QUALITY_FAILED, QUALITY_FIRST_TRY, QUALITY_WITH_RETRIES};
        let g = GameId(1);
        let log = [
            (g, 10, QUALITY_FIRST_TRY), // right the first time
            (g, 12, QUALITY_FAILED),    // missed first, then solved later
            (g, 12, QUALITY_WITH_RETRIES),
            (g, 14, QUALITY_FAILED), // never solved
            (g, 10, QUALITY_FAILED), // a later slip does not undo the first answer
        ];
        let facts = answer_facts(&log);
        assert_eq!(
            facts.get(&(g, 10)),
            Some(&AnswerFacts {
                first_try_right: true,
                solved: true
            })
        );
        assert_eq!(
            facts.get(&(g, 12)),
            Some(&AnswerFacts {
                first_try_right: false,
                solved: true
            })
        );
        assert_eq!(
            facts.get(&(g, 14)),
            Some(&AnswerFacts {
                first_try_right: false,
                solved: false
            })
        );
        assert_eq!(
            facts.get(&(g, 16)),
            None,
            "a puzzle never answered is not in it"
        );
    }

    #[test]
    fn s10ax_32_the_share_right_the_first_time_is_of_the_answered_puzzles_only() {
        use crate::model::GameId;
        let g = GameId(1);
        let mut facts = std::collections::HashMap::new();
        assert_eq!(
            first_try_percent(facts.values()),
            None,
            "nothing answered: no percentage"
        );
        facts.insert(
            (g, 1),
            AnswerFacts {
                first_try_right: true,
                solved: true,
            },
        );
        facts.insert(
            (g, 2),
            AnswerFacts {
                first_try_right: false,
                solved: true,
            },
        );
        facts.insert(
            (g, 3),
            AnswerFacts {
                first_try_right: false,
                solved: false,
            },
        );
        assert_eq!(first_try_percent(facts.values()), Some(33));
    }

    #[test]
    fn s10ax_32_the_share_is_rounded_to_the_nearest_whole_percent() {
        let make = |right: usize, all: usize| -> Vec<AnswerFacts> {
            (0..all)
                .map(|i| AnswerFacts {
                    first_try_right: i < right,
                    solved: true,
                })
                .collect()
        };
        // 2 of 3 is 66.67, 3 of 8 is 37.5, 1 of 8 is 12.5, 1 of 4 is exactly 25
        assert_eq!(first_try_percent(&make(2, 3)), Some(67));
        assert_eq!(first_try_percent(&make(3, 8)), Some(38));
        assert_eq!(first_try_percent(&make(1, 8)), Some(13));
        assert_eq!(first_try_percent(&make(1, 4)), Some(25));
        assert_eq!(first_try_percent(&make(0, 5)), Some(0));
        assert_eq!(first_try_percent(&make(5, 5)), Some(100));
    }

    #[test]
    fn s6_1_a_clear_best_move_is_a_candidate() {
        let c = select(&[line(50, "g1f3"), line(-300, "d2d4")], 15.0).unwrap();
        assert_eq!(
            (c.best_uci.as_str(), c.second_uci.as_str()),
            ("g1f3", "d2d4")
        );
        assert_eq!(c.line, vec!["g1f3", "e7e5"]);
        assert_eq!(c.best_eval, Eval::Cp(50));
        assert!((c.gap - (win_chance(Eval::Cp(50)) - win_chance(Eval::Cp(-300)))).abs() < 1e-9);
    }

    #[test]
    fn s6_2_the_gap_edge_is_included_and_a_hair_less_is_not_enough() {
        let lines = [line(50, "g1f3"), line(-120, "d2d4")];
        let gap = win_chance(Eval::Cp(50)) - win_chance(Eval::Cp(-120));
        assert!(select(&lines, gap).is_some());
        assert!(select(&lines, gap + 1e-6).is_none());
    }

    #[test]
    fn s6_2_one_line_or_empty_lines_are_no_puzzle() {
        assert!(select(&[line(50, "g1f3")], 15.0).is_none());
        assert!(select(&[], 15.0).is_none());
        let empty = EngineLine {
            eval: Eval::Cp(0),
            pv: vec![],
        };
        assert!(select(&[empty.clone(), line(-500, "a2a3")], 15.0).is_none());
        assert!(select(&[line(500, "a2a3"), empty], 15.0).is_none());
    }

    #[test]
    fn s6_1_a_mate_against_a_quiet_move_is_clear() {
        let mate = EngineLine {
            eval: Eval::Mate(3),
            pv: vec!["d1h5".into()],
        };
        let c = select(&[mate, line(100, "a2a3")], 15.0).unwrap();
        assert_eq!(c.best_eval, Eval::Mate(3));
        assert_eq!(second_best(&[line(1, "a2a3")]), None);
        assert_eq!(
            second_best(&[line(1, "a2a3"), line(0, "b2b3")]).as_deref(),
            Some("b2b3")
        );
    }

    #[test]
    fn s6_3_solved_means_not_wrong() {
        assert!(Verdict::Best.solved());
        assert!(Verdict::Acceptable { drop: 2.0 }.solved());
        assert!(!Verdict::Wrong { drop: 9.0 }.solved());
    }

    #[test]
    fn s6_2_options_come_from_the_config() {
        let o = Options::from_config(&crate::config::Config::default(), 12);
        assert_eq!((o.depth, o.min_gap, o.margin), (12, 15.0, 3.0));
    }

    fn fen(s: &str) -> Fen {
        Fen(s.into())
    }

    fn mv(moves: &[&str]) -> Vec<String> {
        moves.iter().map(|m| (*m).to_owned()).collect()
    }

    #[test]
    fn s10m_1_a_mate_ends_the_puzzle_at_the_mating_move() {
        // 1. Qf7 Kb8 2. Qb7#: the solver plays two moves and the second one mates
        let start = fen("k7/8/2K5/8/8/8/8/5Q2 w - - 0 1");
        let line = mv(&["f1f7", "a8b8", "f7b7"]);
        assert_eq!(solver_moves(&start, &line), 2);
    }

    #[test]
    fn s10m_1_a_piece_won_and_banked_ends_the_puzzle_after_one_move() {
        // 1. Rxd5 wins the bishop; nothing else changes on the board for the rest of the line
        let start = fen("4k3/8/8/3b4/8/8/8/3RK3 w - - 0 1");
        let line = mv(&["d1d5", "e8e7", "d5d1", "e7e6", "d1d2", "e6e7", "d2d1"]);
        assert_eq!(solver_moves(&start, &line), 1);
    }

    #[test]
    fn s10m_1_changing_material_runs_to_the_cap_of_three() {
        // the rook takes a pawn on each of its moves, so the balance is still moving at move 3
        let start = fen("7k/pppp4/8/8/8/8/8/R3K3 w - - 0 1");
        let line = mv(&["a1a7", "h8g8", "a7b7", "g8f8", "b7c7", "f8g8", "c7d7"]);
        assert_eq!(solver_moves(&start, &line), MAX_SOLVER_MOVES);
    }

    /// Mutants (Batch 6 checkpoint): the win is banked at the second move, not the first or third.
    #[test]
    fn s10m_mut_a_win_banked_at_the_second_move_ends_the_puzzle_there() {
        // the rook needs two quiet moves to reach the pawn on b7, which it takes on the third: after
        // the second the win is banked (one exchange away)
        let start = fen("7k/1p6/8/8/8/8/8/R3K3 w - - 0 1");
        let line = mv(&["a1a3", "h8g8", "a3b3", "g8f8", "b3b7"]);
        assert_eq!(solver_moves(&start, &line), 2);
    }

    #[test]
    fn s10m_1_a_one_move_line_is_a_one_move_puzzle_and_junk_is_one_too() {
        let start = fen("k7/8/2K5/8/8/8/8/5Q2 w - - 0 1");
        assert_eq!(solver_moves(&start, &mv(&["f1f7"])), 1);
        assert_eq!(solver_moves(&start, &[]), 1);
        assert_eq!(solver_moves(&fen("nonsense"), &mv(&["a1a2", "a7a6"])), 1);
    }

    #[test]
    fn s10m_3_the_step_position_follows_the_line() {
        let start = fen("k7/8/2K5/8/8/8/8/5Q2 w - - 0 1");
        let line = mv(&["f1f7", "a8b8", "f7b7"]);
        assert_eq!(step_fen(&start, &line, 0).unwrap(), start);
        let second = step_fen(&start, &line, 1).unwrap();
        assert_eq!(
            second,
            start.after_uci("f1f7").unwrap().after_uci("a8b8").unwrap()
        );
        assert_eq!(step_move(&line, 1), Some("f7b7"));
        assert_eq!(reply_move(&line, 0), Some("a8b8"));
        assert_eq!(reply_move(&line, 1), None);
        assert!(step_fen(&start, &line, 2).is_none());
    }

    #[test]
    fn s10m_4_the_story_names_the_game_the_move_and_its_grade() {
        let date = Date::from_calendar_date(2026, time::Month::November, 14).unwrap();
        // a White puzzle: his 16th move was played from a position with White to move
        let white = fen("rnbqkb1r/pppp1ppp/5n2/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R w KQkq - 2 16");
        assert_eq!(
            story_text("Quietmove_rk", date, &white, "Nf6", Some(Grade::Blunder)),
            "From your game vs Quietmove_rk, 14 Nov 2026, move 16: you played Nf6 (Blunder)."
        );
        // a Black puzzle numbers the move the same way
        let black = fen("rnbqkb1r/pppp1ppp/5n2/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R b KQkq - 2 16");
        assert_eq!(
            story_text("Pin_rk", date, &black, "Qd3", Some(Grade::Miss)),
            "From your game vs Pin_rk, 14 Nov 2026, move 16: you played Qd3 (Miss)."
        );
    }

    // ---- Step 10n: the hub's sections, the Next order and the streak

    fn day(d: u8) -> Date {
        Date::from_calendar_date(2026, time::Month::December, d).unwrap()
    }

    fn item(
        id: i64,
        kind: PuzzleKind,
        due: u8,
        interval: u32,
        misses: u32,
    ) -> (Puzzle, ReviewItem) {
        let puzzle = Puzzle {
            id: PuzzleId(id),
            kind,
            game: crate::model::GameId(1),
            ply: id as u32,
            fen: Fen(crate::model::START_FEN.into()),
            best_uci: "e2e4".into(),
            line: vec!["e2e4".into()],
            best_eval: Eval::Cp(0),
        };
        let mut review = ReviewItem::new(puzzle.game, puzzle.ply, day(due));
        review.interval_days = interval;
        review.misses = misses;
        (puzzle, review)
    }

    #[test]
    fn s10n_5_the_sections_split_reviews_new_puzzles_and_missed_wins() {
        let items = vec![
            item(1, PuzzleKind::Mistake, 8, 6, 0), // answered, due yesterday
            item(2, PuzzleKind::MissedWin, 9, 1, 0), // answered, due today
            item(3, PuzzleKind::Mistake, 12, 6, 0), // answered, due later
            item(4, PuzzleKind::Mistake, 9, 0, 0), // never answered
            item(5, PuzzleKind::MissedWin, 9, 0, 0), // never answered
            item(6, PuzzleKind::Mistake, 9, 0, 1), // one wrong answer pending: answered
            item(7, PuzzleKind::MissedWin, 7, 1, 0), // answered, the oldest due
        ];
        let s = sections(&items, day(9));
        let ids = |v: &[PuzzleId]| v.iter().map(|i| i.0).collect::<Vec<_>>();
        assert_eq!(ids(&s.reviews_due), vec![7, 1, 2, 6]);
        assert_eq!(ids(&s.new), vec![4]);
        assert_eq!(ids(&s.missed_wins), vec![5]);
        assert_eq!(s.later, 1);
    }

    #[test]
    fn s10n_5_next_walks_the_reviews_first_then_new_and_missed_wins_in_turn() {
        let items = vec![
            item(1, PuzzleKind::Mistake, 9, 0, 0),
            item(2, PuzzleKind::Mistake, 9, 0, 0),
            item(3, PuzzleKind::Mistake, 9, 0, 0),
            item(4, PuzzleKind::MissedWin, 9, 0, 0),
            item(5, PuzzleKind::MissedWin, 9, 0, 0),
            item(6, PuzzleKind::Mistake, 8, 3, 0),
        ];
        let order: Vec<i64> = sections(&items, day(9))
            .order()
            .iter()
            .map(|i| i.0)
            .collect();
        assert_eq!(order, vec![6, 1, 4, 2, 5, 3]);
        assert!(sections(&[], day(9)).order().is_empty());
    }

    #[test]
    fn s10n_6_the_streak_counts_days_in_a_row() {
        // today and the two days before it
        assert_eq!(streak(&[day(7), day(8), day(9)], day(9)), 3);
        // a missed day ends it
        assert_eq!(streak(&[day(5), day(6), day(8), day(9)], day(9)), 2);
        // today only
        assert_eq!(streak(&[day(9)], day(9)), 1);
        // nothing yet today: yesterday's run is still alive
        assert_eq!(streak(&[day(7), day(8)], day(9)), 2);
        // two days without an answer: over
        assert_eq!(streak(&[day(6), day(7)], day(9)), 0);
        // an empty log, and days in any order
        assert_eq!(streak(&[], day(9)), 0);
        assert_eq!(streak(&[day(9), day(7), day(8)], day(9)), 3);
    }

    #[test]
    fn s10m_4_a_story_without_a_grade_leaves_it_out() {
        let date = Date::from_calendar_date(2026, time::Month::January, 2).unwrap();
        let start = Fen(crate::model::START_FEN.into());
        assert_eq!(
            story_text("bob", date, &start, "e4", None),
            "From your game vs bob, 2 Jan 2026, move 1: you played e4."
        );
    }

    // ---- Step 10ap: looks and Punish it ----

    fn two_lines(first: (&str, Eval), second: (&str, Eval)) -> Vec<EngineLine> {
        [first, second]
            .iter()
            .map(|(m, e)| EngineLine {
                eval: *e,
                pv: vec![(*m).to_owned(), "a7a6".to_owned()],
            })
            .collect()
    }

    fn opts() -> Options {
        Options {
            depth: 12,
            min_gap: 15.0,
            margin: 3.0,
        }
    }

    #[test]
    fn s10ap_5_a_mistake_look_holds_when_the_best_move_and_the_gap_hold() {
        let lines = two_lines(("g1f3", Eval::Cp(300)), ("d2d4", Eval::Cp(-300)));
        let kind = PuzzleKind::Mistake;
        assert!(look_holds(kind, Eval::Cp(300), "g1f3", &lines, &opts()));
        // another first move: the look is wrong
        assert!(!look_holds(kind, Eval::Cp(300), "d2d4", &lines, &opts()));
        // two moves that are nearly as good: no longer one clear answer
        let close = two_lines(("g1f3", Eval::Cp(300)), ("d2d4", Eval::Cp(280)));
        assert!(!look_holds(kind, Eval::Cp(300), "g1f3", &close, &opts()));
    }

    #[test]
    fn s10ap_5_a_punish_look_is_judged_like_a_mistake() {
        let close = two_lines(("g1f3", Eval::Cp(300)), ("d2d4", Eval::Cp(280)));
        assert!(!look_holds(
            PuzzleKind::Punish,
            Eval::Cp(300),
            "g1f3",
            &close,
            &opts()
        ));
    }

    #[test]
    fn s10ap_5_a_missed_win_look_holds_when_the_move_still_keeps_the_win() {
        let kind = PuzzleKind::MissedWin;
        // the stored move is the engine's first or its runner-up within the margin
        let near = two_lines(("g1f3", Eval::Cp(900)), ("d2d4", Eval::Cp(890)));
        assert!(look_holds(kind, Eval::Cp(900), "g1f3", &near, &opts()));
        assert!(look_holds(kind, Eval::Cp(900), "d2d4", &near, &opts()));
        // the runner-up is much worse, so the stored move gives the win away
        let far = two_lines(("g1f3", Eval::Cp(900)), ("d2d4", Eval::Cp(-50)));
        assert!(!look_holds(kind, Eval::Cp(900), "d2d4", &far, &opts()));
        // the stored move is not among the two lines at all
        assert!(!look_holds(kind, Eval::Cp(900), "h2h3", &near, &opts()));
    }

    #[test]
    fn s10ap_5_a_missed_mate_look_must_keep_a_mate_that_is_as_fast() {
        let kind = PuzzleKind::MissedWin;
        let fast = two_lines(("d1h5", Eval::Mate(2)), ("d1d5", Eval::Cp(900)));
        assert!(look_holds(kind, Eval::Mate(2), "d1h5", &fast, &opts()));
        // faster is fine, slower is not
        assert!(look_holds(kind, Eval::Mate(3), "d1h5", &fast, &opts()));
        assert!(!look_holds(kind, Eval::Mate(1), "d1h5", &fast, &opts()));
        // a runner-up that is only a big advantage is not a mate
        assert!(!look_holds(kind, Eval::Mate(2), "d1d5", &fast, &opts()));
    }

    fn row(
        ply: u32,
        best: &str,
        eval: Eval,
        second: Option<(&str, Eval)>,
    ) -> crate::model::PlyEval {
        crate::model::PlyEval {
            best_uci: Some(best.to_owned()),
            pv: vec![best.to_owned(), "e7e5".to_owned()],
            second_best_uci: second.map(|(m, _)| m.to_owned()),
            second: second.map(|(_, e)| e),
            ..crate::model::PlyEval::bare(ply, eval)
        }
    }

    #[test]
    fn s10ap_10_the_punish_candidate_is_the_next_rows_clear_answer() {
        // White (to move at the next ply) has one clear answer after Black's mistake
        let next = row(7, "d1h5", Eval::Cp(600), Some(("g1f3", Eval::Cp(-100))));
        let found = punish_candidate(&next, "a7a6", true, 15.0).expect("a clear answer");
        assert_eq!(found.best_uci, "d1h5");
        assert_eq!(found.line.first().map(String::as_str), Some("d1h5"));
        // the stored score is White's view; the puzzle's is the side to move's
        assert_eq!(found.best_eval, Eval::Cp(600));
        // Black to move at the next ply: the row's scores are read from Black's side
        let next = row(8, "d8h4", Eval::Cp(-600), Some(("g8f6", Eval::Cp(100))));
        let black = punish_candidate(&next, "a2a3", false, 15.0).expect("a clear answer");
        assert_eq!(black.best_eval, Eval::Cp(600));
    }

    #[test]
    fn s10ap_10_no_punish_when_the_answer_is_not_clear_or_was_played() {
        let unclear = row(7, "d1h5", Eval::Cp(600), Some(("g1f3", Eval::Cp(580))));
        assert!(punish_candidate(&unclear, "a7a6", true, 15.0).is_none());
        // the opponent played the best move: nothing was missed
        let clear = row(7, "d1h5", Eval::Cp(600), Some(("g1f3", Eval::Cp(-100))));
        assert!(punish_candidate(&clear, "d1h5", true, 15.0).is_none());
        // no runner-up was saved (analysis v1, or one legal move)
        let alone = row(7, "d1h5", Eval::Cp(600), None);
        assert!(punish_candidate(&alone, "a7a6", true, 15.0).is_none());
    }

    #[test]
    fn s10ap_10_the_punish_story_names_his_move_and_whose_turn_it_is() {
        let date = Date::from_calendar_date(2026, time::Month::November, 14).unwrap();
        assert_eq!(
            punish_story_text("Quietmove_rk", 16, false, "Nf6", true),
            "After 16... Nf6 in your game vs Quietmove_rk, White to move: find what your opponent missed."
        );
        assert_eq!(
            punish_story_text("Pin_rk", 9, true, "Qd3", false),
            "After 9. Qd3 in your game vs Pin_rk, Black to move: find what your opponent missed."
        );
        // a swapped or mirrored picture does not name his move
        let start = Fen("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 16".into());
        assert_eq!(
            look_story_text("Quietmove_rk", date, &start),
            "From your game vs Quietmove_rk, 14 Nov 2026, move 16."
        );
    }

    fn plain(id: i64, kind: PuzzleKind) -> Puzzle {
        Puzzle {
            id: PuzzleId(id),
            kind,
            game: crate::model::GameId(1),
            ply: 2,
            fen: fen("4k3/8/8/8/8/8/8/4K2R w - - 0 1"),
            best_uci: "h1h8".into(),
            line: vec!["h1h8".into()],
            best_eval: Eval::Cp(900),
        }
    }

    fn saved(id: i64, look: Look, kept: bool, best: &str) -> PuzzleLook {
        PuzzleLook {
            puzzle: PuzzleId(id),
            look,
            kept,
            fen: fen("4K3/8/8/8/8/8/8/4k2r b - - 0 1"),
            best_uci: best.into(),
            line: vec![best.into()],
            best_eval: Eval::Cp(900),
        }
    }

    #[test]
    fn s10ap_8_a_puzzle_never_scheduled_is_shown_as_played() {
        let p = plain(1, PuzzleKind::Mistake);
        let looks = [saved(1, Look::ColourSwap, true, "h8h1")];
        let shown = pick_look(&p, None, &looks);
        assert_eq!(shown.look, Look::AsPlayed);
        assert_eq!(shown.puzzle, p);
    }

    #[test]
    fn s10ap_8_the_next_look_after_a_scheduled_answer_changes_the_picture_not_the_item() {
        let p = plain(1, PuzzleKind::Mistake);
        let looks = [
            saved(1, Look::ColourSwap, true, "h8h1"),
            saved(1, Look::Mirror, true, "a1a8"),
            saved(2, Look::ColourSwap, true, "zzzz"),
        ];
        let swap = pick_look(&p, Some(Look::AsPlayed), &looks);
        assert_eq!(swap.look, Look::ColourSwap);
        assert_eq!(swap.puzzle.best_uci, "h8h1");
        assert_eq!(swap.puzzle.fen, looks[0].fen);
        assert_eq!(
            (swap.puzzle.id, swap.puzzle.game, swap.puzzle.ply),
            (p.id, p.game, p.ply)
        );
        assert_eq!(
            pick_look(&p, Some(Look::ColourSwap), &looks).look,
            Look::Mirror
        );
        assert_eq!(pick_look(&p, Some(Look::Mirror), &looks).puzzle, p);
    }

    #[test]
    fn s10ap_8_a_dropped_look_is_never_shown() {
        let p = plain(1, PuzzleKind::Mistake);
        let looks = [
            saved(1, Look::ColourSwap, false, "h8h1"),
            saved(1, Look::Mirror, true, "a1a8"),
        ];
        // the colour swap is gone from the round: as played, then the mirror
        assert_eq!(
            pick_look(&p, Some(Look::AsPlayed), &looks).look,
            Look::Mirror
        );
        assert_eq!(
            pick_look(&p, Some(Look::Mirror), &looks).look,
            Look::AsPlayed
        );
        // nothing kept at all: as played every time
        assert_eq!(
            pick_look(&p, Some(Look::AsPlayed), &[]).look,
            Look::AsPlayed
        );
    }

    #[test]
    fn s10ap_10_a_punish_it_puzzle_is_always_shown_as_played() {
        let p = plain(1, PuzzleKind::Punish);
        let looks = [saved(1, Look::ColourSwap, true, "h8h1")];
        assert_eq!(
            pick_look(&p, Some(Look::AsPlayed), &looks).look,
            Look::AsPlayed
        );
    }

    #[test]
    fn s10ap_10_punish_puzzles_have_their_own_section_and_join_the_walk() {
        let items = vec![
            item(1, PuzzleKind::Mistake, 9, 0, 0),
            item(2, PuzzleKind::Punish, 9, 0, 0),
            item(3, PuzzleKind::MissedWin, 9, 0, 0),
            item(4, PuzzleKind::Punish, 9, 0, 0),
            item(5, PuzzleKind::Punish, 7, 1, 0), // answered and due: a review like any other
        ];
        let s = sections(&items, day(9));
        let ids = |v: &[PuzzleId]| v.iter().map(|i| i.0).collect::<Vec<_>>();
        assert_eq!(ids(&s.punish), vec![2, 4]);
        assert_eq!(ids(&s.new), vec![1]);
        assert_eq!(ids(&s.reviews_due), vec![5]);
        // the walk: reviews, then new, missed and punish in turn
        assert_eq!(ids(&s.order()), vec![5, 1, 3, 2, 4]);
    }

    /// Mutants (Batch 6 checkpoint): the step arithmetic of a line, the mate length from a step.
    #[test]
    fn s10m_mut_steps_index_the_line_by_two_and_a_mate_is_counted_from_the_step() {
        let start = fen("k7/8/2K5/8/8/8/8/5Q2 w - - 0 1");
        let six = mv(&["f1f7", "a8b8", "f7b7", "b8a8", "b7a7", "a8a7"]);
        assert_eq!(step_move(&six, 2), Some("b7a7"));
        assert_eq!(reply_move(&six, 2), Some("a8a7"));
        assert_eq!(step_move(&six, 3), None);
        // a line of exactly 2 * step plies still has the position after all of them
        let two = mv(&["f1f7", "a8b8"]);
        assert_eq!(
            step_fen(&start, &two, 1),
            start.after_uci("f1f7").and_then(|f| f.after_uci("a8b8"))
        );
        assert!(step_fen(&start, &two, 2).is_none());
        // too slow: a mate in 3 at step 1 may need only one more move after the answer
        assert!(!too_slow(Eval::Mate(3), Eval::Mate(1), 1));
        assert!(too_slow(Eval::Mate(3), Eval::Mate(2), 1));
        assert!(!too_slow(Eval::Mate(3), Eval::Mate(2), 0));
        assert!(too_slow(Eval::Mate(3), Eval::Mate(3), 0));
        assert!(too_slow(Eval::Mate(3), Eval::Cp(900), 0));
        assert!(!too_slow(Eval::Cp(900), Eval::Cp(0), 0));
        assert!(!too_slow(Eval::Mate(-2), Eval::Cp(0), 0));
    }

    /// Mutants (Batch 6 checkpoint): a mate in three with no capture runs to its mating move.
    #[test]
    fn s10m_mut_a_quiet_mate_in_three_is_three_moves() {
        let start = fen("8/8/3Q4/8/8/4K3/6k1/8 w - - 0 1");
        let line = mv(&["d6g6", "g2h3", "e3f3", "h3h4", "g6h6"]);
        assert_eq!(solver_moves(&start, &line), 3);
    }

    /// Mutants (Batch 6 checkpoint): a missed win keeps a mate only when the look still mates in as
    /// many moves; a score that is not a mate is held to the margin.
    #[test]
    fn s10ap_mut_a_look_keeps_a_missed_mate_only_when_it_is_as_fast() {
        let opts = Options {
            depth: 12,
            min_gap: 15.0,
            margin: 3.0,
        };
        let l = |eval: Eval, mv: &str| EngineLine {
            eval,
            pv: vec![mv.to_owned(), "a7a6".to_owned()],
        };
        let holds = |best: Eval, mine: Eval| {
            look_holds(
                PuzzleKind::MissedWin,
                best,
                "d1h5",
                &[l(Eval::Mate(1), "a1a2"), l(mine, "d1h5")],
                &opts,
            )
        };
        assert!(holds(Eval::Mate(2), Eval::Mate(2)));
        assert!(holds(Eval::Mate(2), Eval::Mate(1)));
        assert!(!holds(Eval::Mate(2), Eval::Mate(3)));
        assert!(!holds(Eval::Mate(2), Eval::Mate(-1)));
        assert!(!holds(Eval::Mate(2), Eval::Cp(900)));
        // a best score that is no mate (or a mate against him) goes by the margin of win chance
        let level = |best: Eval| {
            look_holds(
                PuzzleKind::MissedWin,
                best,
                "d1h5",
                &[l(Eval::Cp(500), "a1a2"), l(Eval::Cp(500), "d1h5")],
                &opts,
            )
        };
        assert!(level(Eval::Cp(500)));
        assert!(level(Eval::Mate(0)));
        assert!(level(Eval::Mate(-2)));
        // the stored move must be one of the lines
        assert!(!look_holds(
            PuzzleKind::MissedWin,
            Eval::Cp(500),
            "h2h3",
            &[l(Eval::Cp(500), "a1a2"), l(Eval::Cp(500), "d1h5")],
            &opts
        ));
    }

    #[test]
    fn s10aw_10_the_last_move_follows_the_picture_shown() {
        let fens = [
            crate::model::START_FEN,
            "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1",
            "rnbqkbnr/pppp1ppp/8/4p3/4P3/8/PPPP1PPP/RNBQKBNR w KQkq - 0 2",
        ];
        let mut live =
            crate::play::LiveGame::from_start(Color::White, 1, crate::assist::AssistLevel::NoHelp);
        live.resign().unwrap();
        let mut game = live
            .to_stored(
                &UserId("u".into()),
                "last",
                time::OffsetDateTime::UNIX_EPOCH,
                "2026.11.01",
            )
            .unwrap();
        game.plies = [("e4", "e2e4", fens[0]), ("e5", "e7e5", fens[1])]
            .into_iter()
            .map(|(san, uci, fen)| crate::model::Ply {
                san: san.into(),
                uci: uci.into(),
                fen_before: Fen(fen.into()),
                clock_ms: None,
            })
            .collect();
        let shown = Fen(fens[2].into());
        for (look, want) in [
            (Look::AsPlayed, "e7e5"),
            (Look::ColourSwap, "e2e4"),
            (Look::Mirror, "d7d5"),
        ] {
            assert_eq!(
                last_move_of(&game, 2, &shown, look).as_deref(),
                Some(want),
                "{look:?}"
            );
        }
        // nothing led to the start, and a position the game never had has no last move
        assert_eq!(last_move_of(&game, 0, &shown, Look::AsPlayed), None);
        assert_eq!(last_move_of(&game, 1, &shown, Look::AsPlayed), None);
    }
}
