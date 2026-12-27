//! The app's shared state: the database, the data folder and a flag that lets only one import run
//! at a time. No Tauri types here, so it is testable; `main.rs` holds it in an `Arc`.

use crate::commands::{
    self, AnalyseSettings, contact_email, import_pgn_file, list_game_cards, list_games,
    list_study_cards, run_import, search_facets, search_games,
};
use crate::engine;
use crate::settings;
use coach_adapters::chesscom::ChessComSource;
use coach_adapters::lichess::LichessSource;
use coach_adapters::sqlite::{SqliteStore, default_db_path};
use coach_adapters::stockfish::{StockfishConfig, StockfishEngine};
use coach_api::screens::{
    AnalysisProgress, AnalysisSummary, AppInfo, Dashboard, DrillAnswer, DrillLineView, DrillLines,
    ExploreStep, GameReview, LegalMove, MapContext, MoveHistory, MoveMapView, OpeningFamilies,
    OpeningRow, OpeningTree, ProgressPage, PuzzleAnswer, PuzzleHint, PuzzleList, PuzzleSolution,
    PuzzleView, Trap, WeaknessProfile,
};
use coach_api::screens::{MomentFacets, MomentList};
use coach_api::{ApiError, GameList, GamePage, ImportProgress, Settings};
use coach_core::config::Config;
use coach_core::model::{Fen, LOCAL_USER, Limits, Strength, UserId};
use coach_core::ports::{Engine, Store};
use coach_core::puzzles;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use time::{Date, Month, OffsetDateTime};

/// The label of the first window (tauri.conf.json); the review, the queue and every old command use it.
pub const MAIN_WINDOW: &str = "main";

/// The database file inside the data folder.
pub const DB_FILE: &str = "coach.db";

/// Where the sites are asked, so tests and the real-app test can point at a local server.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Endpoints {
    pub lichess: Option<String>,
    pub chesscom: Option<String>,
    /// Used when the settings have no contact email.
    pub contact_email: Option<String>,
}

impl Endpoints {
    /// `COACH_LICHESS_URL`, `COACH_CHESSCOM_URL` and `COACH_CONTACT_EMAIL`, as `coach import` reads them.
    pub fn from_env() -> Self {
        Self {
            lichess: std::env::var("COACH_LICHESS_URL").ok(),
            chesscom: std::env::var("COACH_CHESSCOM_URL").ok(),
            contact_email: std::env::var("COACH_CONTACT_EMAIL").ok(),
        }
    }
}

/// Held while an import runs; dropping it lets the next one start.
#[derive(Debug)]
pub struct ImportGuard(Arc<AtomicBool>);

impl Drop for ImportGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

pub struct AppState {
    dir: PathBuf,
    pub(crate) store: SqliteStore,
    importing: Arc<AtomicBool>,
    analysing: Arc<AtomicBool>,
    pub(crate) engine_program: PathBuf,
    pub(crate) engine: StockfishEngine,
    /// The background analysis queue (Step 10b).
    pub(crate) queue: crate::queue::QueueHandle,
    /// Fixed "today" (tests, the real-app test); the clock when `None`.
    today: Option<Date>,
    /// The first run's engine check, kept so Settings does not start the engine on every visit.
    engine_check: tokio::sync::OnceCell<Option<String>>,
    /// Counts move-map requests, one counter for each window (Step 10j: two windows must not
    /// cancel each other's search). A new request or a cancel from the same window bumps its
    /// counter, and the search of an older request, which waits for a change, is dropped (the
    /// engine process with it).
    map_turns: std::sync::Mutex<std::collections::HashMap<String, tokio::sync::watch::Sender<u64>>>,
    /// What the engine said about captures that look free (Step 10bq).
    takes: commands::TakeCache,
    /// The one game being played against the engine (Step 10k), loaded from the store on first use.
    pub(crate) live: tokio::sync::Mutex<crate::play::LiveSlot>,
    /// The replies he meets, counted once per run for book practice (Step 10ae).
    pub(crate) seen: std::sync::OnceLock<std::sync::Arc<coach_core::book::Seen>>,
    /// The endgame tablebase files and their download (Step 10al).
    pub(crate) tables: crate::tables::Tables,
    /// Counts the changes that make an engine reply in progress worthless (Step 10af).
    pub(crate) reply_turn: tokio::sync::watch::Sender<u64>,
    /// The game clock's time: milliseconds since the app opened, plus what a test skipped.
    pub(crate) opened: std::time::Instant,
    pub(crate) skipped_ms: std::sync::atomic::AtomicU64,
    /// The engine's random picks: from the clock, or from a seed a test fixed (B-143).
    pub(crate) picks: crate::play::PickSeed,
    /// How the Remake of the human levels' profile stands (Step 10aj).
    pub(crate) remake: Arc<std::sync::Mutex<crate::human::RemakeState>>,
    /// An engine the screens do not offer, for the tests of its code; Settings' when unset.
    pub(crate) played_as: std::sync::Mutex<Option<coach_core::levels::HumanEngine>>,
}

/// Held while an analysis runs; dropping it lets the next one start.
#[derive(Debug)]
pub struct AnalysisGuard(Arc<AtomicBool>);

impl Drop for AnalysisGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// The engine program: `COACH_STOCKFISH`, else the sidecar next to the app, else `vendor/stockfish`
/// (what `make stockfish` makes), else `stockfish` from the PATH. See `engine::resolve`.
pub fn engine_program(env_value: Option<String>) -> PathBuf {
    engine::resolve_here(env_value)
}

/// `COACH_TODAY=2026-11-17` as a date: the app then behaves as if it were that day.
pub fn parse_today(text: Option<String>) -> Result<Option<Date>, ApiError> {
    let Some(text) = text.filter(|t| !t.trim().is_empty()) else {
        return Ok(None);
    };
    let bad = || ApiError::new("bad_today", "COACH_TODAY must look like 2026-11-17.");
    let parts: Vec<&str> = text.trim().split('-').collect();
    let [y, m, d] = parts[..] else {
        return Err(bad());
    };
    let month = m
        .parse::<u8>()
        .ok()
        .and_then(|v| Month::try_from(v).ok())
        .ok_or_else(bad)?;
    let year = y.parse::<i32>().map_err(|_| bad())?;
    let day = d.parse::<u8>().map_err(|_| bad())?;
    Date::from_calendar_date(year, month, day)
        .map(Some)
        .map_err(|_| bad())
}

/// The pool always has at least 2 engines: the background queue uses one at a time, so one is
/// always free for the screen in front of the user (the review, the move map in Step 10d).
fn with_spare_engine(mut config: StockfishConfig) -> StockfishConfig {
    config.pool_size = config.pool_size.max(2);
    config
}

pub(crate) fn local() -> UserId {
    UserId(LOCAL_USER.into())
}

impl AppState {
    /// The data folder: `COACH_DATA_DIR` if set (tests, the real-app test), else the folder of the
    /// CLI's database, so the app and `coach` share their games.
    pub fn data_dir(env_value: Option<String>) -> Result<PathBuf, ApiError> {
        if let Some(dir) = env_value.filter(|d| !d.trim().is_empty()) {
            return Ok(PathBuf::from(dir));
        }
        default_db_path()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .ok_or_else(|| {
                ApiError::new(
                    "no_data_dir",
                    "Cannot find your home folder; set COACH_DATA_DIR to a folder for the app's data.",
                )
            })
    }

    /// Opens (and creates) the database in `dir`.
    pub async fn open(dir: PathBuf) -> Result<Self, ApiError> {
        let store = SqliteStore::open(&dir.join(DB_FILE)).await.map_err(|e| {
            ApiError::new(
                "store_failed",
                format!("Cannot open the database in {}: {e}", dir.display()),
            )
        })?;
        let program = engine_program(std::env::var("COACH_STOCKFISH").ok());
        let tables = crate::tables::Tables::new(&dir);
        Ok(Self {
            tables,
            dir,
            store,
            importing: Arc::new(AtomicBool::new(false)),
            analysing: Arc::new(AtomicBool::new(false)),
            engine: StockfishEngine::new(with_spare_engine(StockfishConfig::new(&program))),
            queue: crate::queue::QueueHandle::default(),
            engine_program: program,
            today: parse_today(std::env::var("COACH_TODAY").ok())?,
            engine_check: tokio::sync::OnceCell::new(),
            map_turns: std::sync::Mutex::new(std::collections::HashMap::new()),
            takes: commands::TakeCache::default(),
            live: tokio::sync::Mutex::default(),
            seen: std::sync::OnceLock::new(),
            reply_turn: tokio::sync::watch::channel(0).0,
            opened: std::time::Instant::now(),
            skipped_ms: std::sync::atomic::AtomicU64::new(0),
            picks: crate::play::PickSeed::default(),
            remake: Arc::default(),
            played_as: std::sync::Mutex::new(None),
        })
    }

    /// Uses another engine program (tests point it at a scripted fake).
    #[must_use]
    pub fn with_engine(mut self, config: StockfishConfig) -> Self {
        self.engine_program = config.program.clone();
        self.engine = StockfishEngine::new(with_spare_engine(config));
        self.engine_check = tokio::sync::OnceCell::new();
        self
    }

    /// Takes the tablebase files from another server (tests, the real-app test).
    #[must_use]
    pub fn with_tables_from(
        mut self,
        base_url: &str,
        files: Vec<coach_adapters::syzygy::TableFile>,
    ) -> Self {
        self.tables = self.tables.from_source(base_url, files);
        self
    }

    /// Fixes today's date (tests).
    #[must_use]
    pub fn with_today(mut self, today: Date) -> Self {
        self.today = Some(today);
        self
    }

    pub(crate) fn today(&self) -> Date {
        self.today.unwrap_or_else(coach_adapters::clock::today)
    }

    pub(crate) fn thresholds() -> coach_core::winchance::Thresholds {
        Config::default().thresholds()
    }

    pub(crate) fn depth(&self) -> Result<u8, ApiError> {
        Ok(self.get_settings()?.engine_depth)
    }

    pub(crate) fn puzzle_options(&self) -> Result<puzzles::Options, ApiError> {
        Ok(puzzles::Options::from_config(
            &Config::default(),
            self.depth()?,
        ))
    }

    /// Where things are, the version, and (first run) whether the engine starts: the engine is
    /// started once (the first time Settings asks; the answer is kept) with a depth-1 search, and a friendly sentence says what is wrong if it fails.
    pub async fn app_info(&self) -> AppInfo {
        let found = self.engine_program.exists() || which_on_path(&self.engine_program);
        let problem = if found {
            self.engine_check
                .get_or_init(|| self.engine_start_error())
                .await
                .clone()
        } else {
            Some(engine::friendly_problem(&self.engine_program, false, None))
        };
        AppInfo {
            data_dir: self.dir.display().to_string(),
            engine_path: self.engine_program.display().to_string(),
            engine_found: found,
            version: env!("CARGO_PKG_VERSION").to_owned(),
            build: option_env!("COACH_BUILD").map(str::to_owned),
            engine_problem: problem,
        }
    }

    /// `Some(sentence)` when the engine is there but cannot answer a depth-1 search.
    pub(crate) async fn engine_start_error(&self) -> Option<String> {
        let start = Fen("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1".into());
        let limits = Limits {
            depth: 1,
            multipv: 1,
            strength: Strength::Full,
            nodes: None,
        };
        let run = self.engine.analyse(&start, limits);
        match tokio::time::timeout(std::time::Duration::from_secs(25), run).await {
            Ok(Ok(_)) => None,
            Ok(Err(e)) => Some(engine::friendly_problem(
                &self.engine_program,
                true,
                Some(&e.to_string()),
            )),
            Err(_) => Some(engine::friendly_problem(
                &self.engine_program,
                true,
                Some("it did not answer in time"),
            )),
        }
    }

    /// Download PGN (Step 10aw): the game's file in `dir`; the answer is where it is.
    pub async fn save_pgn(&self, id: i64, dir: &std::path::Path) -> Result<String, ApiError> {
        commands::save_pgn(&self.store, &local(), id, dir).await
    }

    /// Delete (Step 10ax): the game leaves the analysis queue first (it holds the game's claim, so
    /// the background worker cannot start it meanwhile), then the game goes. A game that is being
    /// analysed this moment is not deleted: it says so.
    pub async fn delete_game(&self, id: i64) -> Result<(), ApiError> {
        let game = coach_core::model::GameId(id);
        let _claim = self.queue.claims.claim(game).ok_or_else(|| {
            ApiError::new(
                "analysis_running",
                "This game is being analysed right now. Try again when it is done.",
            )
        })?;
        commands::delete_game(&self.store, &local(), id).await?;
        self.queue.claims.forget(game);
        Ok(())
    }

    pub async fn review_game(&self, id: i64) -> Result<GameReview, ApiError> {
        let mut review =
            commands::review_game(&self.store, &local(), id, &Self::thresholds()).await?;
        review.book_note = self.book_note(&review).await?;
        // Step 10ba: "games ahead" counts the games the queue will take, so a game older than the
        // window says nothing about waiting (it can be analysed by hand)
        if !review.analysed {
            let queue = self
                .store
                .games_to_analyse_newest(&local(), self.analyse_window()?)
                .await
                .map_err(|e| ApiError::new("store_failed", e.to_string()))?;
            review.queue_ahead = queue
                .iter()
                .position(|q| q.id.0 == id)
                .and_then(|n| u32::try_from(n).ok());
        }
        Ok(review)
    }

    /// Why the capture that looks free after move `ply` of a game is not (Step 10bq).
    pub async fn can_take(&self, id: i64, ply: u32) -> Result<Option<Trap>, ApiError> {
        commands::can_take(
            &self.store,
            &self.engine,
            &local(),
            (id, ply),
            &Self::thresholds(),
            &self.takes,
        )
        .await
    }

    /// Cards of games older than the window say so instead of "Waiting" (Step 10ba).
    async fn mark_older(&self, cards: &mut [coach_api::GameCard]) -> Result<(), ApiError> {
        let Some(window) = self.analyse_window()? else {
            return Ok(());
        };
        if !cards
            .iter()
            .any(|c| c.state == coach_api::CardState::Waiting)
        {
            return Ok(());
        }
        let queued = self
            .store
            .games_to_analyse_newest(&local(), Some(window))
            .await
            .map_err(|e| ApiError::new("store_failed", e.to_string()))?;
        for card in cards
            .iter_mut()
            .filter(|c| c.state == coach_api::CardState::Waiting)
        {
            if !queued.iter().any(|q| q.id.0 == card.id) {
                card.state = coach_api::CardState::Older;
            }
        }
        Ok(())
    }

    /// Where a saved practice game left its book line (Step 10ae); `None` for every other game.
    async fn book_note(&self, review: &GameReview) -> Result<Option<String>, ApiError> {
        if !review.game.engine {
            return Ok(None);
        }
        let Some(info) = self.engine_game_info(review.game.id).await? else {
            return Ok(None);
        };
        let Some(name) = info.book_line.clone() else {
            return Ok(None);
        };
        // by its moves when kept (Step 10ak), else the first line of the name (older games)
        let line = coach_core::book::line_saved(info.book_moves.as_deref(), Some(&name))
            .map(|l| l.moves.clone())
            .unwrap_or_default();
        let moves: Vec<String> = review.moves.iter().map(|m| m.uci.clone()).collect();
        let me = if review.game.my_color.as_deref() == Some("black") {
            coach_core::model::Color::Black
        } else {
            coach_core::model::Color::White
        };
        Ok(Some(match coach_core::book::left_book(&moves, &line, me) {
            Some(left) => format!("Practised {name}. {}", coach_core::book::left_words(&left)),
            None => format!("Practised {name}. You never left the book."),
        }))
    }

    /// The move map of a position, asked from the main window.
    pub async fn move_map(
        &self,
        fen: &str,
        context: Option<MapContext>,
    ) -> Result<MoveMapView, ApiError> {
        self.move_map_in(MAIN_WINDOW, fen, context, None).await
    }

    /// The move map of a position, asked from the window called `window`. A newer request (or
    /// `cancel_move_map_in`) from the same window stops this one: the call then ends with the code
    /// `cancelled` and the engine search is dropped. Other windows are not touched. The saved map
    /// is read first, so a seen position answers at once.
    pub async fn move_map_in(
        &self,
        window: &str,
        fen: &str,
        context: Option<MapContext>,
        history: Option<&MoveHistory>,
    ) -> Result<MoveMapView, ApiError> {
        // refused on the live game's own position while its level has no move map (Step 10ak)
        self.allow_helper_at(coach_core::assist::Helper::Map, fen)
            .await?;
        self.map_search(window, fen, context, history).await
    }

    /// The search behind `move_map_in`, without the guard: the card of his own last move uses it.
    pub(crate) async fn map_search(
        &self,
        window: &str,
        fen: &str,
        context: Option<MapContext>,
        history: Option<&MoveHistory>,
    ) -> Result<MoveMapView, ApiError> {
        let depth = self.get_settings()?.move_map_depth;
        let mut mine = 0;
        let mut turn = self.map_turn(window, |n| {
            *n += 1;
            mine = *n;
        });
        let (user, thresholds) = (local(), Self::thresholds());
        let work = commands::move_map(
            &self.store,
            &self.engine,
            &user,
            commands::MapAsk {
                fen,
                context,
                history,
            },
            depth,
            &thresholds,
        );
        tokio::select! {
            result = work => result,
            _ = turn.wait_for(|n| *n != mine) => Err(ApiError::new(
                "cancelled",
                "The move map was stopped because you moved on.",
            )),
        }
    }

    /// Changes the counter of `window` with `change` and returns a receiver that sees later changes.
    fn map_turn(
        &self,
        window: &str,
        change: impl FnOnce(&mut u64),
    ) -> tokio::sync::watch::Receiver<u64> {
        let mut turns = self
            .map_turns
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let sender = turns
            .entry(window.to_owned())
            .or_insert_with(|| tokio::sync::watch::channel(0).0);
        sender.send_modify(change);
        sender.subscribe()
    }

    /// Stops the main window's move map search in progress, if any.
    pub fn cancel_move_map(&self) {
        self.cancel_move_map_in(MAIN_WINDOW);
    }

    /// Stops the move map search of `window`, if any.
    pub fn cancel_move_map_in(&self, window: &str) {
        drop(self.map_turn(window, |n| *n += 1));
    }

    /// A closed window has no search to keep and no counter to remember.
    pub fn forget_window(&self, window: &str) {
        self.cancel_move_map_in(window);
        self.map_turns
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(window);
    }

    pub fn legal_moves(fen: &str) -> Result<Vec<LegalMove>, ApiError> {
        commands::legal_moves(fen)
    }

    /// The positions along `line` from `fen` (Step 10j).
    pub fn explore_steps(fen: &str, line: &[String]) -> Result<Vec<ExploreStep>, ApiError> {
        coach_api::screens::explore_steps(&Fen(fen.to_owned()), line)
    }

    pub async fn list_puzzles(&self) -> Result<PuzzleList, ApiError> {
        commands::list_puzzles(&self.store, &local(), self.today()).await
    }

    pub async fn get_puzzle(&self, id: i64) -> Result<PuzzleView, ApiError> {
        commands::get_puzzle(&self.store, &local(), id, self.today()).await
    }

    pub async fn puzzle_hint(
        &self,
        id: i64,
        step: u32,
        look: Option<&str>,
    ) -> Result<PuzzleHint, ApiError> {
        commands::puzzle_hint(&self.store, &local(), id, step, self.today(), look).await
    }

    pub async fn puzzle_solution(
        &self,
        id: i64,
        look: Option<&str>,
    ) -> Result<PuzzleSolution, ApiError> {
        commands::puzzle_solution(&self.store, &local(), id, self.today(), look).await
    }

    pub async fn practice_hub(&self) -> Result<coach_api::screens::PracticeHub, ApiError> {
        crate::practice::practice_hub(&self.store, &local()).await
    }

    pub async fn practice_next(&self, theme: &str) -> Result<String, ApiError> {
        crate::practice::practice_next(&self.store, &local(), theme).await
    }

    pub async fn get_practice_puzzle(
        &self,
        id: &str,
        theme: &str,
    ) -> Result<coach_api::screens::PracticeView, ApiError> {
        crate::practice::get_practice_puzzle(&self.store, &local(), id, theme).await
    }

    pub fn practice_hint(&self, id: &str, step: u32) -> Result<PuzzleHint, ApiError> {
        crate::practice::practice_hint(id, step)
    }

    pub fn practice_solution(&self, id: &str) -> Result<PuzzleSolution, ApiError> {
        crate::practice::practice_solution(id)
    }

    pub async fn answer_practice(
        &self,
        id: &str,
        theme: &str,
        mv: &str,
        step: u32,
        misses: u32,
    ) -> Result<PuzzleAnswer, ApiError> {
        crate::practice::answer_practice(
            &self.store,
            &local(),
            id,
            theme,
            mv,
            step,
            misses,
            self.today(),
        )
        .await
    }

    pub async fn more_like_this(
        &self,
        id: i64,
    ) -> Result<Option<coach_api::screens::PracticeLink>, ApiError> {
        crate::practice::more_like_this(&self.store, &local(), id).await
    }

    pub async fn answer_puzzle(
        &self,
        id: i64,
        mv: &str,
        step: u32,
        look: Option<&str>,
        try_id: Option<i64>,
    ) -> Result<PuzzleAnswer, ApiError> {
        let options = self.puzzle_options()?;
        let visit = commands::Visit {
            look,
            try_id,
            at: Some(OffsetDateTime::now_utc()),
        };
        commands::answer_puzzle_visit(
            &self.store,
            &self.engine,
            &local(),
            id,
            mv,
            step,
            self.today(),
            &options,
            visit,
        )
        .await
    }

    pub async fn openings_report(&self) -> Result<Vec<OpeningRow>, ApiError> {
        commands::openings_report(&self.store, &local(), &Self::thresholds()).await
    }

    pub async fn search_moments(&self, text: &str, page: GamePage) -> Result<MomentList, ApiError> {
        commands::search_moments(&self.store, &local(), text, page, &Self::thresholds()).await
    }

    pub async fn moment_facets(&self, text: &str) -> Result<MomentFacets, ApiError> {
        commands::moment_facets(&self.store, &local(), text).await
    }

    pub async fn weakness_profile(&self, all: bool) -> Result<WeaknessProfile, ApiError> {
        commands::weakness_profile(&self.store, &local(), all).await
    }

    pub async fn opening_families(&self) -> Result<OpeningFamilies, ApiError> {
        commands::opening_families(&self.store, &local(), &Self::thresholds()).await
    }

    pub async fn opening_page(
        &self,
        family: &str,
        side: &str,
    ) -> Result<coach_api::screens::OpeningPage, ApiError> {
        commands::opening_page(&self.store, &local(), family, side, &Self::thresholds()).await
    }

    pub async fn opening_find(
        &self,
        text: &str,
        side: &str,
    ) -> Result<Vec<coach_api::screens::OpeningHit>, ApiError> {
        commands::opening_find(&self.store, &local(), text, side, &Self::thresholds()).await
    }

    pub async fn opening_tree(&self, family: &str, side: &str) -> Result<OpeningTree, ApiError> {
        commands::opening_tree(&self.store, &local(), family, side).await
    }

    pub async fn drill_lines(&self) -> Result<DrillLines, ApiError> {
        commands::drill_lines(&self.store, &local(), self.today()).await
    }

    pub async fn drill_line(&self, id: &str) -> Result<DrillLineView, ApiError> {
        commands::drill_line(&self.store, &local(), id, self.today()).await
    }

    pub async fn answer_drill(&self, id: &str, misses: u32) -> Result<DrillAnswer, ApiError> {
        commands::answer_drill(&self.store, &local(), id, misses, self.today()).await
    }

    pub async fn lessons(&self) -> Result<Vec<coach_api::screens::LessonRow>, ApiError> {
        commands::lessons(&self.store, &local(), self.today()).await
    }

    pub async fn lesson(&self, id: &str) -> Result<coach_api::screens::LessonView, ApiError> {
        commands::lesson(&self.store, &local(), id, self.today()).await
    }

    pub async fn finish_lesson(&self, id: &str, misses: u32) -> Result<DrillAnswer, ApiError> {
        commands::finish_lesson(&self.store, &local(), id, misses, self.today()).await
    }

    pub async fn progress_page(&self, all: bool) -> Result<ProgressPage, ApiError> {
        // Step 10bb: the size of each pile is a setting, changed on the page itself
        let kept = settings::load(&self.dir)?;
        commands::progress_page(
            &self.store,
            &local(),
            self.today(),
            &Self::thresholds(),
            all,
            kept.progress_window as usize,
            &kept.progress_speed,
        )
        .await
    }

    pub async fn today_page(&self) -> Result<coach_api::screens::TodayPage, ApiError> {
        commands::today_page(&self.store, &local(), self.today(), &Self::thresholds()).await
    }

    pub async fn mark_reviewed(&self, game: i64) -> Result<(), ApiError> {
        commands::mark_reviewed(&self.store, &local(), game, self.today()).await
    }

    pub async fn set_star(&self, game: i64, on: bool) -> Result<(), ApiError> {
        commands::set_star(&self.store, &local(), game, on).await
    }

    pub async fn dashboard(&self) -> Result<Dashboard, ApiError> {
        commands::dashboard(&self.store, &local(), self.today(), &Self::thresholds()).await
    }

    /// Claims the single analysis slot, or says one is already running.
    pub fn begin_analysis(&self) -> Result<AnalysisGuard, ApiError> {
        self.analysing
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .map(|_| AnalysisGuard(Arc::clone(&self.analysing)))
            .map_err(|_| ApiError::new("analysis_running", "An analysis is already running."))
    }

    /// Analyses one game and looks for puzzles, sending progress to `emit`, ends with a
    /// `Finished` or `Failed` event, then releases the analysis slot.
    pub async fn analysis_job<P: Fn(AnalysisProgress) + Sync>(
        &self,
        guard: AnalysisGuard,
        game_id: i64,
        emit: &P,
    ) {
        let result = self.analysis_inner(game_id, emit).await;
        emit(match result {
            Ok(summary) => AnalysisProgress::Finished { summary },
            Err(error) => AnalysisProgress::Failed { error },
        });
        drop(guard);
    }

    async fn analysis_inner<P: Fn(AnalysisProgress) + Sync>(
        &self,
        game_id: i64,
        emit: &P,
    ) -> Result<AnalysisSummary, ApiError> {
        // "Analyse this game" runs at once and so jumps the queue; the claim keeps the background
        // worker from analysing the same game at the same time
        let _claim = self
            .queue
            .claims
            .claim(coach_core::model::GameId(game_id))
            .ok_or_else(|| {
                ApiError::new(
                    "analysis_running",
                    "This game is being analysed in the background right now. It will be ready soon.",
                )
            })?;
        let depth = self.depth()?;
        let settings = AnalyseSettings {
            depth,
            thresholds: Self::thresholds(),
            puzzle: self.puzzle_options()?,
        };
        commands::analyse_job(
            &self.store,
            &self.engine,
            &local(),
            game_id,
            &settings,
            self.today(),
            emit,
        )
        .await
        .map_err(|e| {
            tracing::warn!(error = %e, "analysis failed");
            e
        })
    }

    pub fn get_settings(&self) -> Result<Settings, ApiError> {
        settings::load(&self.dir)
    }

    pub fn save_settings(&self, new: &Settings) -> Result<Settings, ApiError> {
        // Step 10ba: a new "Analyse on its own" starts again from that number; what "Analyse more"
        // added belonged to the old one
        let mut new = new.clone();
        if settings::load(&self.dir).is_ok_and(|old| old.analyse_newest != new.analyse_newest) {
            new.analyse_extra = 0;
        }
        let saved = settings::save(&self.dir, &new)?;
        self.wake_queue();
        Ok(saved)
    }

    pub async fn list_games(&self, page: GamePage) -> Result<GameList, ApiError> {
        list_games(&self.store, &local(), page).await
    }

    /// The Games screen: one page of cards; a game whose analysis failed in this run says so.
    pub async fn list_game_cards(
        &self,
        page: GamePage,
    ) -> Result<coach_api::GameCardList, ApiError> {
        let failed = self.queue.claims.failed();
        let mut list = list_game_cards(&self.store, &local(), page, &failed).await?;
        self.mark_older(&mut list.cards).await?;
        Ok(list)
    }

    /// The Games screen's "Study games" list.
    pub async fn list_study_cards(
        &self,
        page: GamePage,
    ) -> Result<coach_api::GameCardList, ApiError> {
        let failed = self.queue.claims.failed();
        list_study_cards(&self.store, &local(), page, &failed).await
    }

    /// The search words of the Games screen. `utc_offset_minutes` is the user's time zone as the
    /// browser reports it (east of UTC is positive), so "today" and "last month" mean the
    /// user's own days; a value outside a real zone is read as UTC.
    pub async fn search_games(
        &self,
        text: &str,
        page: GamePage,
        utc_offset_minutes: i32,
        sort: &str,
    ) -> Result<coach_api::GameSearchResult, ApiError> {
        let failed = self.queue.claims.failed();
        let ctx = search_context(utc_offset_minutes);
        let mut found =
            search_games(&self.store, &local(), text, &ctx, page, sort, &failed).await?;
        self.mark_older(&mut found.cards).await?;
        Ok(found)
    }

    /// The counts behind the filter panel (Step 10ab), with the same time zone rule as the search.
    pub async fn search_facets(
        &self,
        text: &str,
        utc_offset_minutes: i32,
    ) -> Result<coach_api::SearchFacets, ApiError> {
        let ctx = search_context(utc_offset_minutes);
        search_facets(&self.store, &local(), text, &ctx).await
    }

    /// Imports the text of a PGN file as study games and wakes the queue to analyse them.
    pub async fn import_pgn_file(
        &self,
        text: &str,
    ) -> Result<coach_api::PgnImportResult, ApiError> {
        let result =
            import_pgn_file(&self.store, &local(), text, time::OffsetDateTime::now_utc()).await?;
        if result.added > 0 {
            self.wake_queue();
        }
        Ok(result)
    }

    /// Claims the single import slot, or says one is already running.
    pub fn begin_import(&self) -> Result<ImportGuard, ApiError> {
        self.importing
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .map(|_| ImportGuard(Arc::clone(&self.importing)))
            .map_err(|_| ApiError::new("import_running", "An import is already running."))
    }

    /// Runs the import for the saved names, sending progress to `emit`, and ends with a
    /// `Finished` or `Failed` event, then releases the import slot.
    pub async fn import_job<P: Fn(ImportProgress) + Sync>(
        &self,
        guard: ImportGuard,
        endpoints: &Endpoints,
        emit: &P,
    ) {
        let result = self.import_inner(endpoints, emit).await;
        // the last event goes out first and the slot is released after it, so the next import's
        // events can never be mixed up with the end of this one
        emit(match result {
            Ok(summary) => ImportProgress::Finished { summary },
            Err(error) => ImportProgress::Failed { error },
        });
        drop(guard);
        // new games are version 0, so the background queue has work again
        self.wake_queue();
    }

    async fn import_inner<P: Fn(ImportProgress) + Sync>(
        &self,
        endpoints: &Endpoints,
        emit: &P,
    ) -> Result<coach_api::ImportSummary, ApiError> {
        let settings = self.get_settings()?;
        let email = contact_email(&settings, endpoints.contact_email.clone())?;
        let bad = |e: coach_core::error::SourceError| {
            ApiError::new("source_failed", format!("Cannot start the import: {e}"))
        };
        let mut lichess = LichessSource::new(&email).map_err(bad)?;
        if let Some(url) = &endpoints.lichess {
            lichess = lichess.with_base_url(url);
        }
        let mut chesscom = ChessComSource::new(&email).map_err(bad)?;
        if let Some(url) = &endpoints.chesscom {
            chesscom = chesscom.with_base_url(url);
        }
        run_import(&self.store, &local(), &settings, &lichess, &chesscom, emit)
            .await
            .map_err(|e| {
                tracing::warn!(error = %e, "import failed");
                e
            })
    }
}

/// True when `program` (a bare name such as `stockfish`) is in a folder of the PATH.
fn which_on_path(program: &Path) -> bool {
    if program.components().count() != 1 {
        return false;
    }
    std::env::var_os("PATH")
        .is_some_and(|paths| std::env::split_paths(&paths).any(|dir| dir.join(program).is_file()))
}

/// Today and the user's time zone for the search words; an offset outside a real zone is UTC.
fn search_context(utc_offset_minutes: i32) -> coach_core::search::SearchContext {
    let offset = time::UtcOffset::from_whole_seconds(utc_offset_minutes.saturating_mul(60))
        .unwrap_or(time::UtcOffset::UTC);
    coach_core::search::SearchContext {
        today: time::OffsetDateTime::now_utc().to_offset(offset).date(),
        offset,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn s10b_11_the_engine_pool_always_has_a_spare_engine() {
        for asked in [1, 2, 4] {
            let mut config = StockfishConfig::new("stockfish");
            config.pool_size = asked;
            assert!(
                with_spare_engine(config).pool_size >= 2,
                "pool of {asked}: the queue uses one, the screen needs another"
            );
        }
    }
}
