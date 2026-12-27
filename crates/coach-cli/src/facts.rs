//! `coach facts` (Step 10an): the stored move facts of one game, the reasons the user's weak
//! moves went wrong, and how long making the facts takes. Player names are never printed.

use crate::db;
use anyhow::{Context, Result};
use coach_adapters::sqlite::SqliteStore;
use coach_core::details::Origin;
use coach_core::error::StoreError;
use coach_core::grades::grade_game_with;
use coach_core::labels::first_mover;
use coach_core::model::{Color, Eval, GameId, LOCAL_USER, Page, PlyEval, StoredGame, UserId};
use coach_core::movefacts::{FACTS_VERSION, MoveFacts, Summary, bucket, facts_of, summary};
use coach_core::ports::Store;
use coach_core::search::{SearchQuery, Sort};
use coach_core::winchance::GradeThresholds;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

pub enum Action {
    Game(i64),
    Summary,
    Time,
}

pub struct Args {
    pub action: Action,
    pub config: PathBuf,
    pub db: Option<PathBuf>,
}

/// One line per move: the number, the move, its grade and its facts.
pub fn render_game(
    id: GameId,
    game: &StoredGame,
    rows: &[PlyEval],
    facts: &[MoveFacts],
    thresholds: &GradeThresholds,
) -> String {
    if game.plies.is_empty() || rows.len() != game.plies.len() + 1 || facts.is_empty() {
        return format!(
            "game {n} is not fully analysed yet. Run: coach analyze --game {n}\n",
            n = id.0
        );
    }
    let first = first_mover(&game.plies);
    let seconds: Vec<Option<Eval>> = rows.iter().map(|r| r.second).collect();
    let graded = grade_game_with(rows, &game.plies, first, &seconds, thresholds);
    let side = match game.my_color {
        Some(Color::White) => "you are White",
        Some(Color::Black) => "you are Black",
        None => "your side is not known",
    };
    let result = match game.result {
        coach_core::model::GameResult::WhiteWins => "1-0",
        coach_core::model::GameResult::BlackWins => "0-1",
        coach_core::model::GameResult::Draw => "1/2-1/2",
        coach_core::model::GameResult::Unfinished => "*",
    };
    let mut out = format!(
        "game {}: {side}, {result}, time control {}\n\n",
        id.0,
        game.time_control.as_pgn()
    );
    let _ = writeln!(
        out,
        "{:<7} {:<8} {:<10} {:<6} {:<14} {:<10} {:>5} {:>5} {:<10} reason and marks",
        "move", "played", "grade", "piece", "kind", "phase", "clock", "gap", "difficulty"
    );
    for ((ply, f), g) in game.plies.iter().zip(facts).zip(&graded) {
        let number = ply.fen_before.0.split_whitespace().nth(5).unwrap_or("?");
        let dots = if ply.fen_before.white_to_move() {
            "."
        } else {
            "..."
        };
        let share = f
            .clock_share
            .map_or_else(|| "-".to_owned(), |s| format!("{:.0}%", s * 100.0));
        let gap = f.gap.map_or_else(|| "-".to_owned(), |g| format!("{g:.1}"));
        let mut marks: Vec<String> = f.reason.map(|r| r.label().to_owned()).into_iter().collect();
        if f.only_move {
            marks.push("[only move]".to_owned());
        }
        if f.turning_point {
            marks.push("[turning point]".to_owned());
        }
        // what the better move's line held (Step 10o), only on a weak move
        let theme_words = coach_core::themes::Themes(f.themes).labels();
        if !theme_words.is_empty() {
            marks.push(format!("[better: {}]", theme_words.join(", ")));
        }
        let line = format!(
            "{:<7} {:<8} {:<10} {:<6} {:<14} {:<10} {:>5} {:>5} {:<10} {}",
            format!("{number}{dots}"),
            ply.san,
            g.grade.name(),
            f.piece.name(),
            f.kinds.words(),
            f.phase.name(),
            share,
            gap,
            format!("{} {}", f.difficulty, bucket(f.difficulty)),
            marks.join(" ")
        );
        let _ = writeln!(out, "{}", line.trim_end());
    }
    out
}

/// The reasons of the user's own weak moves.
pub fn render_summary(found: &Summary) -> String {
    let seen = found.games + found.sideless + found.study_left_out + found.engine_left_out;
    if seen == 0 {
        return "no analysed games yet. Run: coach analyze --all\n".to_owned();
    }
    let mut out = format!(
        "Why your weak moves went wrong (your own games, your moves only)\nown games: {}; your moves: {}; weak: {} (Inaccuracy, Mistake, Miss, Blunder)\n\n",
        found.games, found.moves, found.weak
    );
    let _ = writeln!(out, "{:<26} {:>6} {:>7}", "reason", "moves", "share");
    for (reason, n) in &found.reasons {
        let share = if found.weak == 0 {
            0.0
        } else {
            100.0 * f64::from(*n) / f64::from(found.weak)
        };
        let _ = writeln!(out, "{:<26} {n:>6} {share:>6.1}%", reason.label());
    }
    let _ = writeln!(
        out,
        "\nturning points that were your move: {}\nleft out: {} study games, {} games against the engine, {} games where your side is not known",
        found.turning_points, found.study_left_out, found.engine_left_out, found.sideless
    );
    let _ = writeln!(out, "facts version {FACTS_VERSION}");
    out
}

fn text(e: StoreError) -> anyhow::Error {
    anyhow::anyhow!("{e}")
}

/// Every game of the local user: their own, the study games and the games against the engine.
async fn every_id(store: &SqliteStore, user: &UserId) -> Result<Vec<GameId>> {
    let mut ids = store.game_ids(user).await.map_err(text)?;
    for view in [Origin::Study, Origin::Engine] {
        let query = SearchQuery {
            view,
            filters: Vec::new(),
            unknown: Vec::new(),
            sort: Sort::Newest,
            understood_words: 0,
        };
        let all = Page {
            offset: 0,
            limit: 1_000_000,
        };
        let found = store.search_games(user, &query, all).await.map_err(text)?;
        ids.extend(found.cards.iter().map(|c| c.id));
    }
    Ok(ids)
}

async fn go(args: &Args, thresholds: &GradeThresholds) -> Result<String> {
    let store = db::open(args.db.as_deref()).await?;
    let user = UserId(LOCAL_USER.into());
    match args.action {
        Action::Game(n) => {
            let id = GameId(n);
            let game = store.game(&user, id).await.map_err(|e| match e {
                StoreError::NotFound(_) => {
                    anyhow::anyhow!("no game with id {n}. `coach report` shows the ids")
                }
                other => text(other),
            })?;
            let rows = store.ply_evals(id).await.map_err(text)?;
            let facts = store.move_facts(id).await.map_err(text)?;
            Ok(render_game(id, &game, &rows, &facts, thresholds))
        }
        Action::Summary => {
            let mut games = Vec::new();
            for id in every_id(&store, &user).await? {
                let game = store.game(&user, id).await.map_err(text)?;
                // facts are written only when an analysis finishes, so a game without any
                // has not been analysed yet
                let facts = store.move_facts(id).await.map_err(text)?;
                if !facts.is_empty() {
                    games.push((game, facts));
                }
            }
            Ok(render_summary(&summary(
                games.iter().map(|(g, f)| (g, f.as_slice())),
            )))
        }
        Action::Time => {
            // read everything first: only making the facts is timed
            let mut games = Vec::new();
            for id in every_id(&store, &user).await? {
                let game = store.game(&user, id).await.map_err(text)?;
                let rows = store.ply_evals(id).await.map_err(text)?;
                games.push((game, rows));
            }
            let (mut made, mut moves, mut took) = (0u32, 0usize, Duration::ZERO);
            for (game, rows) in &games {
                let start = Instant::now();
                let facts = facts_of(rows, game, thresholds);
                took += start.elapsed();
                if let Some(facts) = facts {
                    made += 1;
                    moves += facts.len();
                }
            }
            let plural = if made == 1 { "game" } else { "games" };
            Ok(format!(
                "facts of {made} {plural} ({moves} moves) made in {:.2} s (not saved; {} of {} games are fully analysed)\n",
                took.as_secs_f64(),
                made,
                games.len()
            ))
        }
    }
}

fn try_run(args: &Args) -> Result<String> {
    let (config, _) = crate::doctor::load_config(&args.config)
        .map_err(|e| anyhow::anyhow!("{e}"))
        .with_context(|| format!("cannot use config {}", args.config.display()))?;
    let thresholds = GradeThresholds {
        labels: config.thresholds(),
        ..GradeThresholds::default()
    };
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(go(args, &thresholds))
}

pub fn run(args: &Args) -> ExitCode {
    match try_run(args) {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("coach facts: {e:#}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn b157_a_summary_of_only_left_out_games_says_so() {
        let found = Summary {
            study_left_out: 2,
            ..Summary::default()
        };
        let text = render_summary(&found);
        assert!(!text.contains("no analysed games yet"), "{text}");
        assert!(text.contains("left out: 2 study games"), "{text}");
        assert!(render_summary(&Summary::default()).contains("no analysed games yet"));
    }
}
