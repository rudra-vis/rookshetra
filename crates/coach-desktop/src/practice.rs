//! Practice on Lichess puzzles (Step 10aq): the hub's "Train this theme", the puzzle itself, its
//! answers, and "More like this" on one of his own puzzles.
//!
//! These puzzles are kept apart from his own on purpose (the way study games are): they are never
//! due, never in Reviews due, and nothing here writes a review, a puzzle or a line of the answers
//! log. Only `outside_answers` and `outside_level` change.

use coach_api::ApiError;
use coach_api::screens::{
    PracticeBand, PracticeHub, PracticeLink, PracticeTheme, PracticeView, PuzzleAnswer, PuzzleHint,
    PuzzleSolution,
};
use coach_core::model::{Date, Fen, UserId};
use coach_core::movefacts::MistakeReason;
use coach_core::outside::{
    self, Answer, BANDS, Judgement, Level, MISSES_ALLOWED, OutsidePuzzle, OutsideTheme, THEMES,
    level_after,
};
use coach_core::ports::Store;

fn store_failed(e: coach_core::error::StoreError) -> ApiError {
    ApiError::new("store_failed", format!("Cannot read your data: {e}"))
}

fn not_found() -> ApiError {
    ApiError::new(
        "puzzle_not_found",
        "That practice puzzle does not exist. Go back and pick a theme again.",
    )
}

fn find(id: &str) -> Result<&'static OutsidePuzzle, ApiError> {
    outside::embedded()
        .puzzles
        .iter()
        .find(|p| p.id == id)
        .ok_or_else(not_found)
}

fn theme_of(key: &str) -> Result<OutsideTheme, ApiError> {
    OutsideTheme::from_key(key)
        .ok_or_else(|| ApiError::new("practice_theme", "That theme has no practice puzzles."))
}

/// His band in a theme: the first band before any answer.
async fn level_of<S: Store>(
    store: &S,
    user: &UserId,
    theme: OutsideTheme,
) -> Result<Level, ApiError> {
    Ok(store
        .outside_level(user, theme)
        .await
        .map_err(store_failed)?
        .unwrap_or(Level::START))
}

/// "Train this theme": for each of the five themes, how many he solved in each band.
pub async fn practice_hub<S: Store>(store: &S, user: &UserId) -> Result<PracticeHub, ApiError> {
    let answers = store.outside_answers(user).await.map_err(store_failed)?;
    let set = &outside::embedded().puzzles;
    let mut themes = Vec::new();
    for theme in THEMES {
        let level = level_of(store, user, theme).await?;
        let counts = outside::counts(set, theme, &answers);
        let bands = BANDS
            .iter()
            .zip(counts)
            .map(|(band, c)| PracticeBand {
                label: band.label(),
                solved: c.solved as u32,
                total: c.total as u32,
                current: *band == level.band,
            })
            .collect();
        themes.push(PracticeTheme {
            key: theme.key().to_owned(),
            label: theme.label().to_owned(),
            bands,
        });
    }
    Ok(PracticeHub { themes })
}

/// The next puzzle of a theme in his band: the id to open.
pub async fn practice_next<S: Store>(
    store: &S,
    user: &UserId,
    theme_key: &str,
) -> Result<String, ApiError> {
    let theme = theme_of(theme_key)?;
    let level = level_of(store, user, theme).await?;
    let answers = store.outside_answers(user).await.map_err(store_failed)?;
    outside::next_in(&outside::embedded().puzzles, theme, level.band, &answers)
        .map(|p| p.id.clone())
        .ok_or_else(|| {
            ApiError::new(
                "practice_empty",
                "There are no puzzles for that theme in this band.",
            )
        })
}

/// How many of the theme's latest answers the card lists (Step 10bi).
const RECENT: usize = 10;

/// One practice puzzle to solve.
pub async fn get_practice_puzzle<S: Store>(
    store: &S,
    user: &UserId,
    id: &str,
    theme_key: &str,
) -> Result<PracticeView, ApiError> {
    let puzzle = find(id)?;
    let theme = theme_of(theme_key)?;
    let answers = store.outside_answers(user).await.map_err(store_failed)?;
    let mine: Vec<bool> = answers
        .iter()
        .filter(|a| a.theme == theme)
        .map(|a| a.solved)
        .collect();
    let recent = mine[mine.len().saturating_sub(RECENT)..].to_vec();
    let start = puzzle.start().ok_or_else(not_found)?;
    Ok(PracticeView {
        id: puzzle.id.clone(),
        theme: theme.key().to_owned(),
        theme_label: theme.label().to_owned(),
        band: puzzle.band().map(|b| b.label()).unwrap_or_default(),
        fen: start.0.clone(),
        side: if start.white_to_move() {
            "White"
        } else {
            "Black"
        }
        .to_owned(),
        story: format!("From the Lichess puzzle database, puzzle {}.", puzzle.id),
        solver_moves: puzzle.solver_moves() as u32,
        misses_allowed: MISSES_ALLOWED,
        last_move: puzzle.moves.first().cloned(),
        goal: coach_core::goal::of_lichess(&start, puzzle.solution(), &puzzle.tags).words(),
        recent,
    })
}

/// The square of the piece that should move at `step`.
pub fn practice_hint(id: &str, step: u32) -> Result<PuzzleHint, ApiError> {
    let puzzle = find(id)?;
    let wanted = puzzle.solution().get(step as usize * 2).ok_or_else(|| {
        ApiError::new(
            "puzzle_step",
            "That puzzle has no such move. Open it again from the list.",
        )
    })?;
    Ok(PuzzleHint {
        from: wanted.chars().take(2).collect(),
    })
}

fn line_in_san(fen: &Fen, line: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut here = fen.clone();
    for uci in line {
        let (Some(san), Some(next)) = (here.san_of(uci), here.after_uci(uci)) else {
            break;
        };
        out.push(san);
        here = next;
    }
    out
}

/// The answer to a practice puzzle, for someone who gives up.
pub fn practice_solution(id: &str) -> Result<PuzzleSolution, ApiError> {
    let puzzle = find(id)?;
    let start = puzzle.start().ok_or_else(not_found)?;
    let best_uci = puzzle.solution().first().cloned().unwrap_or_default();
    Ok(PuzzleSolution {
        best_san: start.san_of(&best_uci).unwrap_or_else(|| best_uci.clone()),
        best_uci,
        line_san: line_in_san(&start, puzzle.solution()),
        themes: Vec::new(),
    })
}

/// Judges one move by the listed solution. `misses` is how many wrong answers he has given on
/// this puzzle so far (the screen keeps it: a practice puzzle has no row to keep it in). When the
/// puzzle ends, the answer is saved and his band may move.
#[allow(clippy::too_many_arguments)]
pub async fn answer_practice<S: Store>(
    store: &S,
    user: &UserId,
    id: &str,
    theme_key: &str,
    typed: &str,
    step: u32,
    misses: u32,
    today: Date,
) -> Result<PuzzleAnswer, ApiError> {
    let puzzle = find(id)?;
    let theme = theme_of(theme_key)?;
    let step_no = step as usize;
    let here = puzzle.fen_at(step_no).ok_or_else(|| {
        ApiError::new(
            "puzzle_step",
            "That puzzle has no such move. Open it again from the list.",
        )
    })?;
    let chosen = crate::commands::pick_move(&here, typed).ok_or_else(|| {
        ApiError::new(
            "illegal_move",
            format!("{typed:?} is not a legal move here. That was not counted as an answer."),
        )
    })?;
    let judged = outside::judge_move(puzzle, step_no, &chosen.uci).ok_or_else(not_found)?;
    let best_uci = puzzle
        .solution()
        .get(step_no * 2)
        .cloned()
        .unwrap_or_default();
    let best_san = here.san_of(&best_uci).unwrap_or_else(|| best_uci.clone());
    let (solved, finished, misses_now, reply) = match &judged {
        Judgement::Right { reply } => (true, reply.is_none(), misses, reply.clone()),
        Judgement::Wrong => (false, misses + 1 >= MISSES_ALLOWED, misses + 1, None),
    };
    let mut message = match (&judged, finished) {
        (Judgement::Right { .. }, true) => format!("Correct. {} is the move.", chosen.san),
        (Judgement::Right { .. }, false) => {
            let reply_san = reply
                .as_deref()
                .and_then(|r| here.after_uci(&chosen.uci).and_then(|f| f.san_of(r)));
            match reply_san {
                Some(r) => format!(
                    "Correct. {} keeps the win, and the reply is {r}. Your move again.",
                    chosen.san
                ),
                None => format!("Correct. {} keeps the win. Your move again.", chosen.san),
            }
        }
        (Judgement::Wrong, true) => {
            format!("Not this time. The move was {best_san}. Another puzzle of this theme is next.")
        }
        (Judgement::Wrong, false) => format!(
            "Not quite: {} is not the move. Try again, or ask for a hint.",
            chosen.san
        ),
    };
    // a puzzle already answered is only tried again: nothing is counted twice (Step 10bf)
    let answers = if finished {
        store.outside_answers(user).await.map_err(store_failed)?
    } else {
        Vec::new()
    };
    if answers.iter().any(|a| a.puzzle == puzzle.id) {
        message += " Practice: it was counted the first time.";
    } else if finished {
        // the puzzle is over: solved means no third wrong answer
        let band = puzzle.band().ok_or_else(not_found)?;
        let stored = store
            .outside_level(user, theme)
            .await
            .map_err(store_failed)?;
        let level = stored.unwrap_or(Level::START);
        let seq = store
            .add_outside_answer(
                user,
                &Answer {
                    seq: 0,
                    puzzle: puzzle.id.clone(),
                    theme,
                    band,
                    day: today,
                    solved,
                },
            )
            .await
            .map_err(store_failed)?;
        let mut all: Vec<Answer> = answers.into_iter().filter(|a| a.theme == theme).collect();
        all.push(Answer {
            seq,
            puzzle: puzzle.id.clone(),
            theme,
            band,
            day: today,
            solved,
        });
        let after = level_after(level, &all);
        // the first answer in a theme makes his band a row; a move of the band replaces it
        if stored.is_none() || after != level {
            store
                .set_outside_level(user, theme, after)
                .await
                .map_err(store_failed)?;
        }
        if after.band != level.band {
            let moved = if after.band > level.band {
                "up"
            } else {
                "down"
            };
            message += &format!(
                " You moved {moved} to the {} band in {}.",
                after.band.label(),
                theme.label()
            );
        }
    }
    Ok(PuzzleAnswer {
        verdict: if solved { "best" } else { "wrong" }.to_owned(),
        solved,
        finished,
        scheduled: false,
        misses: misses_now,
        misses_allowed: MISSES_ALLOWED,
        best_san,
        message,
        next_due: None,
        step: if solved && !finished { step + 1 } else { step },
        themes: Vec::new(),
        reply_uci: if solved { reply.clone() } else { None },
        next_fen: if solved && !finished {
            puzzle.fen_at(step_no + 1).map(|f| f.0)
        } else {
            None
        },
        // Lichess practice keeps no tries of its own
        try_id: None,
    })
}

/// "More like this" on one of his own puzzles: shown once it ends when it has a theme (10o) or a
/// missed-mate reason (10an); `None` for a puzzle with neither, so no button rather than a guess.
pub async fn more_like_this<S: Store>(
    store: &S,
    user: &UserId,
    id: i64,
) -> Result<Option<PracticeLink>, ApiError> {
    let puzzle = store
        .puzzle(user, coach_core::model::PuzzleId(id))
        .await
        .map_err(|_| {
            ApiError::new(
                "puzzle_not_found",
                "That puzzle does not exist. Go back to the puzzles and pick another.",
            )
        })?;
    let facts = store.move_facts(puzzle.game).await.map_err(store_failed)?;
    let Some(fact) = facts.iter().find(|f| f.ply == puzzle.ply) else {
        return Ok(None);
    };
    let missed_mate = fact.reason == Some(MistakeReason::MissedMate);
    Ok(
        OutsideTheme::of_own(fact.themes, missed_mate).map(|t| PracticeLink {
            theme: t.key().to_owned(),
            label: t.label().to_owned(),
        }),
    )
}
