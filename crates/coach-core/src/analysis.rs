//! Analyse a stored game (Analysis v2, Step 10b): ask the engine for two lines at every position,
//! save each answer as it arrives, then label the user's moves, grade both players' moves (the
//! 10a grades) and mark the game as version 2. Generic over the `Engine` and `Store` ports; no
//! I/O of its own.
//!
//! A game with n plies has n + 1 positions (see `PlyEval`). A run that stopped half way is
//! resumed by asking the store which positions are already done.

use crate::cards::GameStats;
use crate::error::{EngineError, StoreError};
use crate::grades::{Grade, grade_game_with};
use crate::history;
use crate::labels::judge_rows;
use crate::model::{
    ANALYSIS_VERSION, Color, Eval, Fen, GameId, GameResult, Limits, MoveLabel, PlyEval, Strength,
    UserId,
};
use crate::movefacts;
use crate::ports::{Engine, Store};
use crate::winchance::{GradeThresholds, Thresholds};
use std::collections::HashSet;

#[derive(Debug, Clone, Copy)]
pub struct Options {
    /// Search depth for every position.
    pub depth: u8,
    pub thresholds: Thresholds,
}

/// Where a run is: `done` of `total` positions have an eval.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    pub done: u32,
    pub total: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Summary {
    pub positions: u32,
    /// Positions the engine searched in this run.
    pub searched: u32,
    /// Positions that already had an eval from an earlier run.
    pub reused: u32,
    pub inaccuracies: u32,
    pub mistakes: u32,
    pub blunders: u32,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum AnalysisError {
    #[error("store: {0}")]
    Store(#[from] StoreError),
    #[error("engine: {0}")]
    Engine(#[from] EngineError),
    #[error("game cannot be analysed: {0}")]
    BadGame(String),
}

/// The FEN of every position of the game: before each ply, then after the last one.
fn positions(plies: &[crate::model::Ply]) -> Result<Vec<Fen>, AnalysisError> {
    let mut fens: Vec<Fen> = plies.iter().map(|p| p.fen_before.clone()).collect();
    if let Some(last) = plies.last() {
        let after = last.fen_before.after_uci(&last.uci).ok_or_else(|| {
            AnalysisError::BadGame(format!("last move {} is not legal", last.uci))
        })?;
        fens.push(after);
    }
    Ok(fens)
}

/// True when a saved row needs no new search: it was searched at least as deep as asked now, and
/// it holds the runner-up (or the position has no second move to hold). A row from before
/// Analysis v2 has no runner-up score, so it is searched again.
fn row_is_done(row: &PlyEval, fen: &Fen, depth: u8) -> bool {
    row.depth >= depth && (row.second.is_some() || fen.legal_ucis().len() < 2)
}

/// True when a saved row from the second occurrence of a position on was searched without the
/// moves before it, so the engine could not see the repetition (Step 10am).
pub fn blind_to_repetition(game: &crate::model::StoredGame, rows: &[PlyEval]) -> bool {
    let Ok(fens) = positions(&game.plies) else {
        return false;
    };
    history::first_repeat(&fens).is_some_and(|from| {
        rows.iter()
            .any(|r| r.ply as usize >= from && !r.with_history)
    })
}

/// The depth to search `ply` at: the one asked for, or the saved row's when that is deeper, so
/// searching a row again (a repetition it could not see) never makes it shallower.
fn depth_for(saved: &[PlyEval], ply: u32, options: &Options) -> u8 {
    saved
        .iter()
        .find(|r| r.ply == ply)
        .map_or(options.depth, |r| r.depth.max(options.depth))
}

/// A row with no engine answer in it yet.
fn blank_row(ply: u32, depth: u8) -> PlyEval {
    PlyEval {
        depth,
        ..PlyEval::bare(ply, Eval::Cp(0))
    }
}

/// The row of a position drawn by repetition: even, with no move to play and no line. The
/// ply, depth, grade and label of `from` are kept.
fn drawn_row(from: &PlyEval) -> PlyEval {
    PlyEval {
        grade: from.grade,
        label: from.label,
        with_history: true,
        ..blank_row(from.ply, from.depth)
    }
}

/// Analyses one game of `user`. Safe to run again: positions that were searched with two lines
/// are not searched again, and the labels and grades are always recomputed from the saved evals
/// (so a changed threshold relabels without the engine). Ends by setting the game's analysis
/// version to 2, only after every row, label and grade is saved.
pub async fn analyse_game<E, S, P>(
    engine: &E,
    store: &S,
    user: &UserId,
    id: GameId,
    options: &Options,
    on_progress: &P,
) -> Result<Summary, AnalysisError>
where
    E: Engine,
    S: Store,
    P: Fn(Progress) + Sync,
{
    let game = store.game(user, id).await?;
    let fens = positions(&game.plies)?;
    let total = u32::try_from(fens.len()).unwrap_or(u32::MAX);
    // from the second occurrence of any position on, a search needs the moves before it
    let repeated_from = history::first_repeat(&fens);
    // a draw whose last position is there for the third time is even: the engine, asked about
    // that position, would go on playing
    let drawn_at = (game.result == GameResult::Draw && history::third_occurrence(&fens))
        .then(|| fens.len().saturating_sub(1));
    let moves: Vec<String> = game.plies.iter().map(|p| p.uci.clone()).collect();
    // a position counts as done when it was searched at least as deep as asked now, with two
    // lines; a deeper request searches again, a shallower one reuses what is there
    let saved = store.ply_evals(id).await?;
    let done_plies: HashSet<u32> = saved
        .iter()
        .filter(|e| {
            let at = e.ply as usize;
            if drawn_at == Some(at) {
                return e.depth >= options.depth && **e == drawn_row(e);
            }
            let told = repeated_from.is_some_and(|from| at >= from);
            fens.get(at)
                .is_some_and(|fen| (e.with_history || !told) && row_is_done(e, fen, options.depth))
        })
        .map(|e| e.ply)
        .collect();
    let mut summary = Summary {
        positions: total,
        ..Summary::default()
    };
    for (i, fen) in fens.iter().enumerate() {
        let ply = u32::try_from(i).unwrap_or(u32::MAX);
        if done_plies.contains(&ply) {
            summary.reused += 1;
        } else if drawn_at == Some(i) {
            let row = drawn_row(&blank_row(ply, depth_for(&saved, ply, options)));
            store.save_ply_evals(id, &[row]).await?;
            summary.searched += 1;
        } else {
            let depth = depth_for(&saved, ply, options);
            let analysis = history::search(
                engine,
                fens.get(..=i).unwrap_or_default(),
                moves.get(..i).unwrap_or_default(),
                Limits {
                    depth,
                    multipv: 2,
                    strength: Strength::Full,
                    nodes: None,
                },
            )
            .await?;
            let mut lines = analysis.lines.into_iter();
            let line = lines.next().ok_or_else(|| {
                AnalysisError::Engine(EngineError::Failed("engine returned no line".into()))
            })?;
            let white = fen.white_to_move();
            let second_line = lines.next();
            let row = PlyEval {
                ply,
                eval: line.eval.to_white_view(white),
                best_uci: line.pv.first().cloned(),
                pv: line.pv,
                second_best_uci: second_line.as_ref().and_then(|l| l.pv.first().cloned()),
                second: second_line.map(|l| l.eval.to_white_view(white)),
                depth,
                label: None,
                grade: None,
                with_history: repeated_from.is_some_and(|from| i >= from),
            };
            store.save_ply_evals(id, &[row]).await?;
            summary.searched += 1;
        }
        on_progress(Progress {
            done: ply + 1,
            total,
        });
    }
    label_game(store, id, &game, options, &mut summary).await?;
    store
        .set_analysis_version(user, id, ANALYSIS_VERSION)
        .await?;
    Ok(summary)
}

/// Writes the labels of the user's moves and the grades of both players' moves (and clears stale
/// ones) from the saved evals.
async fn label_game<S: Store>(
    store: &S,
    id: GameId,
    game: &crate::model::StoredGame,
    options: &Options,
    summary: &mut Summary,
) -> Result<(), AnalysisError> {
    let Some(first) = game.plies.first() else {
        return Ok(());
    };
    let first_color = if first.fen_before.white_to_move() {
        Color::White
    } else {
        Color::Black
    };
    let rows = store.ply_evals(id).await?;
    if rows.len() != game.plies.len() + 1 {
        return Err(AnalysisError::BadGame(format!(
            "{} saved evals for {} positions",
            rows.len(),
            game.plies.len() + 1
        )));
    }
    let judgements = judge_rows(
        &rows,
        &game.plies,
        first_color,
        game.my_color,
        &options.thresholds,
    );
    let seconds: Vec<Option<Eval>> = rows.iter().map(|r| r.second).collect();
    let grade_thresholds = GradeThresholds {
        labels: options.thresholds,
        ..GradeThresholds::default()
    };
    let graded = grade_game_with(&rows, &game.plies, first_color, &seconds, &grade_thresholds);
    // the move facts come from the same graded moves (Step 10an)
    let facts = movefacts::facts_graded(&rows, game, &graded);
    if let Some(facts) = &facts {
        store
            .save_move_facts(id, movefacts::FACTS_VERSION, facts)
            .await?;
    }
    // the card numbers come from the same graded moves, saved with the grades (Step 10g); the
    // missed-theme bits come from the facts (Step 10o)
    if !graded.is_empty() {
        let stats = match &facts {
            Some(facts) => GameStats::of_graded_with_facts(&graded, facts),
            None => GameStats::of_graded(&graded),
        };
        store.save_game_stats(id, &stats).await?;
    }
    let mut changed = Vec::new();
    for row in &rows {
        let want: Option<MoveLabel> = judgements
            .iter()
            .find(|j| j.ply == row.ply)
            .and_then(|j| j.label);
        match want {
            Some(MoveLabel::Inaccuracy) => summary.inaccuracies += 1,
            Some(MoveLabel::Mistake) => summary.mistakes += 1,
            Some(MoveLabel::Blunder) => summary.blunders += 1,
            None => {}
        }
        let want_grade: Option<Grade> = graded.iter().find(|g| g.ply == row.ply).map(|g| g.grade);
        if row.label != want || row.grade != want_grade {
            changed.push(PlyEval {
                label: want,
                grade: want_grade,
                ..row.clone()
            });
        }
    }
    if !changed.is_empty() {
        store.save_ply_evals(id, &changed).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Eval;

    fn row(depth: u8, second: Option<Eval>) -> PlyEval {
        PlyEval {
            depth,
            second,
            ..PlyEval::bare(0, Eval::Cp(0))
        }
    }

    #[test]
    fn b062_a_row_is_done_only_when_deep_enough_and_holding_a_runner_up_or_needing_none() {
        let two_moves = Fen("r6k/8/8/8/8/8/8/K7 w - - 0 1".into());
        let one_move = Fen("1r6/8/8/8/8/2k5/8/K7 w - - 0 1".into());
        assert_eq!(two_moves.legal_ucis().len(), 2);
        assert_eq!(one_move.legal_ucis().len(), 1);
        let held = Some(Eval::Cp(5));
        assert!(row_is_done(&row(12, held), &two_moves, 12));
        assert!(!row_is_done(&row(11, held), &two_moves, 12), "too shallow");
        assert!(
            !row_is_done(&row(12, None), &two_moves, 12),
            "two moves to choose from: the runner-up is missing"
        );
        assert!(
            row_is_done(&row(12, None), &one_move, 12),
            "one legal move has no runner-up"
        );
    }
}
