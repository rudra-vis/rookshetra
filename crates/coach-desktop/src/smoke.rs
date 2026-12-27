//! `coach-desktop --smoke-test`: proof that the parts behind the window work, without a window.
//! It saves one bundled game in a database and has the engine look at the first few positions.

use coach_core::model::{
    Eval, Fen, LOCAL_USER, Limits, PlyEval, RawGame, SourceName, StoredGame, Strength, UserId,
};
use coach_core::pgn::parse_games;
use coach_core::ports::{Engine, Store};
use serde::Serialize;
use time::OffsetDateTime;

/// The game the smoke test imports.
pub const BUNDLED_PGN: &str = include_str!("../assets/smoke.pgn");

/// What the smoke test prints, as JSON.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SmokeReport {
    pub ok: bool,
    pub games_saved: u32,
    pub plies_analysed: u32,
    /// The engine's best move in the first position, in UCI notation.
    pub first_best_move: String,
    /// What went wrong, when `ok` is false.
    pub error: Option<String>,
}

impl SmokeReport {
    /// A failed run with its reason.
    pub fn failed(why: impl Into<String>) -> Self {
        Self {
            ok: false,
            games_saved: 0,
            plies_analysed: 0,
            first_best_move: String::new(),
            error: Some(why.into()),
        }
    }
}

/// Imports `BUNDLED_PGN` into `store` and analyses its first `plies` positions with `engine`.
pub async fn run<S: Store, E: Engine>(
    store: &S,
    engine: &E,
    plies: usize,
    depth: u8,
) -> SmokeReport {
    match try_run(store, engine, plies, depth).await {
        Ok(report) => report,
        Err(why) => SmokeReport::failed(why),
    }
}

async fn try_run<S: Store, E: Engine>(
    store: &S,
    engine: &E,
    plies: usize,
    depth: u8,
) -> Result<SmokeReport, String> {
    let parsed = parse_games(BUNDLED_PGN)
        .into_iter()
        .next()
        .ok_or("the bundled game is missing")?
        .map_err(|e| format!("the bundled game cannot be read: {e:?}"))?;
    let raw = RawGame {
        source_id: "smoke-test".into(),
        pgn: BUNDLED_PGN.to_owned(),
        played_at: OffsetDateTime::UNIX_EPOCH,
    };
    let user = UserId(LOCAL_USER.into());
    let game = StoredGame::from_raw(&user, SourceName::Lichess, &raw, &parsed.white)
        .map_err(|e| format!("the bundled game cannot be stored: {e}"))?;
    let saved = store
        .save_game(&game)
        .await
        .map_err(|e| format!("cannot save the game: {e}"))?;
    let fens: Vec<Fen> = game
        .plies
        .iter()
        .take(plies)
        .map(|p| p.fen_before.clone())
        .collect();
    let mut rows = Vec::new();
    let mut first_best_move = String::new();
    for (i, fen) in fens.iter().enumerate() {
        let analysis = engine
            .analyse(
                fen,
                Limits {
                    depth,
                    multipv: 1,
                    strength: Strength::Full,
                    nodes: None,
                },
            )
            .await
            .map_err(|e| format!("the engine failed: {e}"))?;
        let line = analysis
            .lines
            .into_iter()
            .next()
            .ok_or("the engine gave no line")?;
        if i == 0 {
            first_best_move = line.pv.first().cloned().unwrap_or_default();
        }
        let eval: Eval = line.eval.to_white_view(fen.white_to_move());
        rows.push(PlyEval {
            best_uci: line.pv.first().cloned(),
            pv: line.pv,
            depth,
            ..PlyEval::bare(u32::try_from(i).unwrap_or(u32::MAX), eval)
        });
    }
    store
        .save_ply_evals(saved.id, &rows)
        .await
        .map_err(|e| format!("cannot save the evals: {e}"))?;
    let saved_back = store
        .ply_evals(saved.id)
        .await
        .map_err(|e| format!("cannot read the evals back: {e}"))?;
    if saved_back.len() != rows.len() || first_best_move.is_empty() {
        return Err(format!(
            "expected {} saved evals with a best move, found {}",
            rows.len(),
            saved_back.len()
        ));
    }
    Ok(SmokeReport {
        ok: true,
        games_saved: u32::from(saved.is_new),
        plies_analysed: u32::try_from(rows.len()).unwrap_or(u32::MAX),
        first_best_move,
        error: None,
    })
}
