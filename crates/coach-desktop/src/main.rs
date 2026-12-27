//! The `coach-desktop` program: `coach-desktop` opens the app window, `coach-desktop --smoke-test`
//! runs the checks behind it without one and prints JSON.

// A Windows release build has no console window; `--smoke-test` still prints when its output is redirected.
#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

use coach_adapters::sqlite::SqliteStore;
use coach_adapters::stockfish::{StockfishConfig, StockfishEngine};
use coach_api::screens::{
    AnalysisProgress, AppInfo, BookLineView, Dashboard, DrillAnswer, DrillLineView, DrillLines,
    DrillList, DrillStart, ExploreStart, ExploreStep, GameReview, HumanStatus, LegalMove,
    MapContext, MoveHistory, MoveMapView, OpeningFamilies, OpeningRow, OpeningTree, OwnOpeningView,
    PlayHint, PlayStart, PlayState, PlaySuggestion, PlayThreat, ProgressPage, PuzzleAnswer,
    PuzzleHint, PuzzleList, PuzzleSolution, PuzzleView, QueueStatus, SquareControl,
    TablebaseStatus, Trap, UpdateInfo, WeaknessProfile,
};
use coach_api::screens::{MomentFacets, MomentList};
use coach_api::{ApiError, GameList, GamePage, ImportProgress, Settings};
use coach_core::human2::speeds::SpeedBot;
use coach_desktop::explore::explore_url;
use coach_desktop::smoke::{self, SmokeReport};
use coach_desktop::state::{AppState, Endpoints};
use std::process::ExitCode;
use std::sync::Arc;
use tauri::{Emitter, Manager, State};

/// How often a running game clock is saved.
const CLOCK_SAVE_EVERY: std::time::Duration = std::time::Duration::from_secs(5);

/// The event the UI listens to for import progress.
const PROGRESS_EVENT: &str = "import-progress";
/// The event the UI listens to for analysis progress.
const ANALYSIS_EVENT: &str = "analysis-progress";
/// The event the UI listens to for the background queue's status line.
const QUEUE_EVENT: &str = "queue-progress";

#[tauri::command]
fn tablebase_status(state: State<'_, Arc<AppState>>) -> TablebaseStatus {
    state.tablebase_status()
}

// async, so the command runs inside the async runtime the download is spawned on
#[tauri::command]
async fn tablebase_download(state: State<'_, Arc<AppState>>) -> Result<TablebaseStatus, ApiError> {
    state.inner().clone().tablebase_download()
}

#[tauri::command]
fn tablebase_cancel(state: State<'_, Arc<AppState>>) -> TablebaseStatus {
    state.tablebase_cancel()
}

#[tauri::command]
fn tablebase_remove(state: State<'_, Arc<AppState>>) -> Result<TablebaseStatus, ApiError> {
    state.tablebase_remove()
}

#[tauri::command]
fn get_settings(state: State<'_, Arc<AppState>>) -> Result<Settings, ApiError> {
    state.get_settings()
}

#[tauri::command]
fn save_settings(
    state: State<'_, Arc<AppState>>,
    settings: Settings,
) -> Result<Settings, ApiError> {
    state.save_settings(&settings)
}

#[tauri::command]
async fn list_games(state: State<'_, Arc<AppState>>, page: GamePage) -> Result<GameList, ApiError> {
    state.list_games(page).await
}

#[tauri::command]
async fn list_game_cards(
    state: State<'_, Arc<AppState>>,
    page: GamePage,
) -> Result<coach_api::GameCardList, ApiError> {
    state.list_game_cards(page).await
}

#[tauri::command]
async fn list_study_cards(
    state: State<'_, Arc<AppState>>,
    page: GamePage,
) -> Result<coach_api::GameCardList, ApiError> {
    state.list_study_cards(page).await
}

#[tauri::command]
async fn search_games(
    state: State<'_, Arc<AppState>>,
    text: String,
    page: GamePage,
    utc_offset_minutes: i32,
    sort: Option<String>,
) -> Result<coach_api::GameSearchResult, ApiError> {
    state
        .search_games(
            &text,
            page,
            utc_offset_minutes,
            sort.as_deref().unwrap_or(""),
        )
        .await
}

/// The counts behind the filter panel on Games (Step 10ab).
#[tauri::command]
async fn search_facets(
    state: State<'_, Arc<AppState>>,
    text: String,
    utc_offset_minutes: i32,
) -> Result<coach_api::SearchFacets, ApiError> {
    state.search_facets(&text, utc_offset_minutes).await
}

/// The text of a PGN file the user picked; its games are saved as study games.
#[tauri::command]
async fn import_pgn_file(
    state: State<'_, Arc<AppState>>,
    text: String,
) -> Result<coach_api::PgnImportResult, ApiError> {
    state.import_pgn_file(&text).await
}

/// Opens a game page in the system browser; anything that is not a game page on Lichess or
/// Chess.com is refused (`coach_desktop::browser`).
#[tauri::command]
fn open_game_link(url: String) -> Result<(), ApiError> {
    coach_desktop::browser::open_game_link(&url, coach_desktop::browser::spawn_opener)
}

/// Opens one of the sites the app's own text links to in the system browser (Step 10bi).
#[tauri::command]
fn open_site_link(url: String) -> Result<(), ApiError> {
    coach_desktop::browser::open_site_link(&url, coach_desktop::browser::spawn_opener)
}

/// F11 (Step 10bs): the window that asks fills the screen, or goes back to its size. The web view has
/// no such key of its own.
#[tauri::command]
fn toggle_full_screen(window: tauri::WebviewWindow) -> Result<(), ApiError> {
    window
        .is_fullscreen()
        .and_then(|on| window.set_fullscreen(!on))
        .map_err(|e| {
            ApiError::new(
                "full_screen",
                format!("The window could not change to full screen: {e}"),
            )
        })
}

/// Returns at once; the import runs in the background and reports through `import-progress` events.
#[tauri::command]
fn start_import(app: tauri::AppHandle, state: State<'_, Arc<AppState>>) -> Result<(), ApiError> {
    let guard = state.begin_import()?;
    let state = Arc::clone(&state);
    tauri::async_runtime::spawn(async move {
        let emit = |p: ImportProgress| {
            if let Err(e) = app.emit(PROGRESS_EVENT, &p) {
                tracing::warn!(error = %e, "cannot send a progress event");
            }
        };
        state.import_job(guard, &Endpoints::from_env(), &emit).await;
    });
    Ok(())
}

#[tauri::command]
async fn get_app_info(state: State<'_, Arc<AppState>>) -> Result<AppInfo, ApiError> {
    Ok(state.app_info().await)
}

#[tauri::command]
async fn review_game(
    state: State<'_, Arc<AppState>>,
    game_id: i64,
) -> Result<GameReview, ApiError> {
    state.review_game(game_id).await
}

/// Why the capture that looks free after a move of the game is not (Step 10bq).
#[tauri::command]
async fn can_take(
    state: State<'_, Arc<AppState>>,
    game_id: i64,
    ply: u32,
) -> Result<Option<Trap>, ApiError> {
    state.can_take(game_id, ply).await
}

/// Writes the game's PGN to the download folder and returns the file's path (Step 10aw).
#[tauri::command]
async fn save_pgn(
    app: tauri::AppHandle,
    state: State<'_, Arc<AppState>>,
    game_id: i64,
) -> Result<String, ApiError> {
    let dir = app.path().download_dir().map_err(|e| {
        ApiError::new(
            "no_download_folder",
            format!("This computer has no download folder: {e}"),
        )
    })?;
    state.save_pgn(game_id, &dir).await
}

/// Deletes a game with everything that hangs on it (Step 10ax).
#[tauri::command]
async fn delete_game(state: State<'_, Arc<AppState>>, game_id: i64) -> Result<(), ApiError> {
    state.delete_game(game_id).await
}

#[tauri::command]
fn legal_moves(fen: String) -> Result<Vec<LegalMove>, ApiError> {
    AppState::legal_moves(&fen)
}

/// The move map of a position; a newer call from the same window or `cancel_move_map` stops the
/// search of an older one (each window has its own, Step 10j).
#[tauri::command]
async fn move_map(
    window: tauri::Window,
    state: State<'_, Arc<AppState>>,
    fen: String,
    context: Option<MapContext>,
    history: Option<MoveHistory>,
) -> Result<MoveMapView, ApiError> {
    state
        .move_map_in(window.label(), &fen, context, history.as_ref())
        .await
}

#[tauri::command]
fn cancel_move_map(window: tauri::Window, state: State<'_, Arc<AppState>>) {
    state.cancel_move_map_in(window.label());
}

/// The positions along a line of moves, for the Explore window (Step 10j).
#[tauri::command]
fn explore_steps(fen: String, line: Vec<String>) -> Result<Vec<ExploreStep>, ApiError> {
    AppState::explore_steps(&fen, &line)
}

/// The game being played against the engine, or nothing (Step 10k).
#[tauri::command]
async fn play_state(state: State<'_, Arc<AppState>>) -> Result<Option<PlayState>, ApiError> {
    state.play_state().await
}

/// The level to suggest, the names of the 16 levels and whether three wins offer the next one.
#[tauri::command]
async fn play_suggestion(state: State<'_, Arc<AppState>>) -> Result<PlaySuggestion, ApiError> {
    state.play_suggestion().await
}

/// Whose games Easy, Mid and Best come from, and how a Remake stands.
#[tauri::command]
async fn human_status(state: State<'_, Arc<AppState>>) -> Result<HumanStatus, ApiError> {
    state.human_status().await
}

/// Makes the bot of `speed` (`bullet`, `blitz`, `rapid`, `classical` or `mixed`). Returns at once; it
/// is made in the background and `human_status` tells how far it is.
#[tauri::command]
fn human_remake(state: State<'_, Arc<AppState>>, speed: String) -> Result<(), ApiError> {
    let bot = SpeedBot::from_text(&speed)
        .ok_or_else(|| ApiError::new("bad_speed", "There is no bot of that speed."))?;
    let guard = state.begin_remake(bot)?;
    let state = Arc::clone(&state);
    tauri::async_runtime::spawn(async move {
        state.remake_job(guard).await;
    });
    Ok(())
}

/// Starts a game; the engine moves first when it is its turn.
#[tauri::command]
async fn play_new(
    state: State<'_, Arc<AppState>>,
    start: PlayStart,
) -> Result<PlayState, ApiError> {
    state.play_new(&start).await
}

/// His move; the answer already holds the engine's reply.
#[tauri::command]
async fn play_move(state: State<'_, Arc<AppState>>, uci: String) -> Result<PlayState, ApiError> {
    state.play_move(&uci).await
}

/// The engine's move again, after it could not answer.
#[tauri::command]
async fn play_engine_move(state: State<'_, Arc<AppState>>) -> Result<PlayState, ApiError> {
    state.play_engine_move().await
}

#[tauri::command]
async fn play_resign(state: State<'_, Arc<AppState>>) -> Result<PlayState, ApiError> {
    state.play_resign().await
}

/// Saves the finished game as an engine game; returns its id.
#[tauri::command]
async fn play_save(state: State<'_, Arc<AppState>>) -> Result<i64, ApiError> {
    state.play_save().await
}

#[tauri::command]
async fn play_discard(state: State<'_, Arc<AppState>>) -> Result<(), ApiError> {
    state.play_discard().await
}

#[tauri::command]
async fn play_set_assist(
    state: State<'_, Arc<AppState>>,
    assist: String,
    custom: Vec<String>,
) -> Result<PlayState, ApiError> {
    state.play_set_assist(&assist, &custom).await
}

#[tauri::command]
async fn play_set_pace(state: State<'_, Arc<AppState>>, on: bool) -> Result<PlayState, ApiError> {
    state.play_set_pace(on).await
}

#[tauri::command]
async fn play_undo(state: State<'_, Arc<AppState>>) -> Result<PlayState, ApiError> {
    state.play_undo().await
}

/// A drill goes back to just before the move that let its result go (Step 10bs).
#[tauri::command]
async fn drill_back(state: State<'_, Arc<AppState>>) -> Result<PlayState, ApiError> {
    state.drill_back().await
}

#[tauri::command]
async fn play_card(state: State<'_, Arc<AppState>>) -> Result<PlayState, ApiError> {
    state.play_card().await
}

#[tauri::command]
async fn play_hint(state: State<'_, Arc<AppState>>) -> Result<PlayHint, ApiError> {
    state.play_hint().await
}

#[tauri::command]
async fn play_threats(state: State<'_, Arc<AppState>>) -> Result<Option<PlayThreat>, ApiError> {
    state.play_threats().await
}

#[tauri::command]
async fn square_control(
    state: State<'_, Arc<AppState>>,
    fen: String,
    side: String,
) -> Result<SquareControl, ApiError> {
    state.square_control(&fen, &side).await
}

#[tauri::command]
async fn play_pause(state: State<'_, Arc<AppState>>) -> Result<PlayState, ApiError> {
    state.play_pause().await
}

#[tauri::command]
async fn play_resume(state: State<'_, Arc<AppState>>) -> Result<PlayState, ApiError> {
    state.play_resume().await
}

#[tauri::command]
async fn drills_list(state: State<'_, Arc<AppState>>) -> Result<DrillList, ApiError> {
    state.drills_list().await
}

#[tauri::command]
async fn drill_start(
    state: State<'_, Arc<AppState>>,
    start: DrillStart,
) -> Result<PlayState, ApiError> {
    state.drill_start(&start).await
}

#[tauri::command]
fn book_lines(state: State<'_, Arc<AppState>>, text: String) -> Vec<BookLineView> {
    state.book_lines(&text)
}

#[tauri::command]
async fn book_openings(state: State<'_, Arc<AppState>>) -> Result<Vec<OwnOpeningView>, ApiError> {
    state.book_openings().await
}

/// Opens an Explore window on a position. The window is built here: the page has no permission
/// to create windows. At most four are open at once (`guard_open_explore`).
#[tauri::command]
async fn open_explore(
    app: tauri::AppHandle,
    state: State<'_, Arc<AppState>>,
    start: ExploreStart,
) -> Result<(), ApiError> {
    let open: Vec<String> = app.webview_windows().keys().cloned().collect();
    let label = state.explore_label(&open, &start.fen).await?;
    tauri::WebviewWindowBuilder::new(
        &app,
        &label,
        tauri::WebviewUrl::App(explore_url(&start).into()),
    )
    .title(&start.title)
    .inner_size(1000.0, 780.0)
    .min_inner_size(360.0, 480.0)
    .build()
    .map_err(|e| ApiError::new("window_failed", format!("Cannot open the window: {e}")))?;
    Ok(())
}

/// Returns at once; the analysis runs in the background and reports through `analysis-progress` events.
#[tauri::command]
fn start_analysis(
    app: tauri::AppHandle,
    state: State<'_, Arc<AppState>>,
    game_id: i64,
) -> Result<(), ApiError> {
    let guard = state.begin_analysis()?;
    let state = Arc::clone(&state);
    tauri::async_runtime::spawn(async move {
        let emit = |p: AnalysisProgress| {
            if let Err(e) = app.emit(ANALYSIS_EVENT, &p) {
                tracing::warn!(error = %e, "cannot send a progress event");
            }
        };
        state.analysis_job(guard, game_id, &emit).await;
    });
    Ok(())
}

#[tauri::command]
async fn queue_status(state: State<'_, Arc<AppState>>) -> Result<QueueStatus, ApiError> {
    state.queue_status().await
}

#[tauri::command]
async fn queue_pause(state: State<'_, Arc<AppState>>) -> Result<QueueStatus, ApiError> {
    state.queue_pause();
    state.queue_status().await
}

#[tauri::command]
async fn queue_resume(state: State<'_, Arc<AppState>>) -> Result<QueueStatus, ApiError> {
    state.queue_resume();
    state.queue_status().await
}

#[tauri::command]
async fn queue_retry(state: State<'_, Arc<AppState>>) -> Result<QueueStatus, ApiError> {
    state.queue_retry();
    state.queue_status().await
}

/// "Analyse more" on Games (Step 10ba): the next N older games join the queue.
#[tauri::command]
async fn analyse_more(state: State<'_, Arc<AppState>>) -> Result<QueueStatus, ApiError> {
    state.analyse_more().await
}

#[tauri::command]
async fn list_puzzles(state: State<'_, Arc<AppState>>) -> Result<PuzzleList, ApiError> {
    state.list_puzzles().await
}

#[tauri::command]
async fn get_puzzle(state: State<'_, Arc<AppState>>, id: i64) -> Result<PuzzleView, ApiError> {
    state.get_puzzle(id).await
}

#[tauri::command]
async fn puzzle_hint(
    state: State<'_, Arc<AppState>>,
    id: i64,
    step: u32,
    look: Option<String>,
) -> Result<PuzzleHint, ApiError> {
    state.puzzle_hint(id, step, look.as_deref()).await
}

#[tauri::command]
async fn puzzle_solution(
    state: State<'_, Arc<AppState>>,
    id: i64,
    look: Option<String>,
) -> Result<PuzzleSolution, ApiError> {
    state.puzzle_solution(id, look.as_deref()).await
}

#[tauri::command]
async fn practice_hub(
    state: State<'_, Arc<AppState>>,
) -> Result<coach_api::screens::PracticeHub, ApiError> {
    state.practice_hub().await
}

#[tauri::command]
async fn practice_next(state: State<'_, Arc<AppState>>, theme: String) -> Result<String, ApiError> {
    state.practice_next(&theme).await
}

#[tauri::command]
async fn get_practice_puzzle(
    state: State<'_, Arc<AppState>>,
    id: String,
    theme: String,
) -> Result<coach_api::screens::PracticeView, ApiError> {
    state.get_practice_puzzle(&id, &theme).await
}

#[tauri::command]
async fn practice_hint(
    state: State<'_, Arc<AppState>>,
    id: String,
    step: u32,
) -> Result<PuzzleHint, ApiError> {
    state.practice_hint(&id, step)
}

#[tauri::command]
async fn practice_solution(
    state: State<'_, Arc<AppState>>,
    id: String,
) -> Result<PuzzleSolution, ApiError> {
    state.practice_solution(&id)
}

#[tauri::command]
async fn answer_practice(
    state: State<'_, Arc<AppState>>,
    id: String,
    theme: String,
    mv: String,
    step: u32,
    misses: u32,
) -> Result<PuzzleAnswer, ApiError> {
    state.answer_practice(&id, &theme, &mv, step, misses).await
}

#[tauri::command]
async fn more_like_this(
    state: State<'_, Arc<AppState>>,
    id: i64,
) -> Result<Option<coach_api::screens::PracticeLink>, ApiError> {
    state.more_like_this(id).await
}

#[tauri::command]
async fn answer_puzzle(
    state: State<'_, Arc<AppState>>,
    id: i64,
    mv: String,
    step: u32,
    look: Option<String>,
    try_id: Option<i64>,
) -> Result<PuzzleAnswer, ApiError> {
    state
        .answer_puzzle(id, &mv, step, look.as_deref(), try_id)
        .await
}

#[tauri::command]
async fn opening_families(state: State<'_, Arc<AppState>>) -> Result<OpeningFamilies, ApiError> {
    state.opening_families().await
}

#[tauri::command]
async fn drill_lines(state: State<'_, Arc<AppState>>) -> Result<DrillLines, ApiError> {
    state.drill_lines().await
}

#[tauri::command]
async fn drill_line(
    state: State<'_, Arc<AppState>>,
    id: String,
) -> Result<DrillLineView, ApiError> {
    state.drill_line(&id).await
}

#[tauri::command]
async fn answer_drill(
    state: State<'_, Arc<AppState>>,
    id: String,
    misses: u32,
) -> Result<DrillAnswer, ApiError> {
    state.answer_drill(&id, misses).await
}

#[tauri::command]
async fn lessons(
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<coach_api::screens::LessonRow>, ApiError> {
    state.lessons().await
}

#[tauri::command]
async fn lesson(
    state: State<'_, Arc<AppState>>,
    id: String,
) -> Result<coach_api::screens::LessonView, ApiError> {
    state.lesson(&id).await
}

#[tauri::command]
async fn finish_lesson(
    state: State<'_, Arc<AppState>>,
    id: String,
    misses: u32,
) -> Result<DrillAnswer, ApiError> {
    state.finish_lesson(&id, misses).await
}

#[tauri::command]
async fn opening_page(
    state: State<'_, Arc<AppState>>,
    family: String,
    side: String,
) -> Result<coach_api::screens::OpeningPage, ApiError> {
    state.opening_page(&family, &side).await
}

#[tauri::command]
async fn opening_find(
    state: State<'_, Arc<AppState>>,
    text: String,
    side: String,
) -> Result<Vec<coach_api::screens::OpeningHit>, ApiError> {
    state.opening_find(&text, &side).await
}

#[tauri::command]
async fn opening_tree(
    state: State<'_, Arc<AppState>>,
    family: String,
    side: String,
) -> Result<OpeningTree, ApiError> {
    state.opening_tree(&family, &side).await
}

#[tauri::command]
async fn search_moments(
    state: State<'_, Arc<AppState>>,
    text: String,
    page: GamePage,
) -> Result<MomentList, ApiError> {
    state.search_moments(&text, page).await
}

#[tauri::command]
async fn moment_facets(
    state: State<'_, Arc<AppState>>,
    text: String,
) -> Result<MomentFacets, ApiError> {
    state.moment_facets(&text).await
}

#[tauri::command]
async fn weakness_profile(
    state: State<'_, Arc<AppState>>,
    all: bool,
) -> Result<WeaknessProfile, ApiError> {
    state.weakness_profile(all).await
}

#[tauri::command]
async fn openings_report(state: State<'_, Arc<AppState>>) -> Result<Vec<OpeningRow>, ApiError> {
    state.openings_report().await
}

#[tauri::command]
async fn progress_page(
    state: State<'_, Arc<AppState>>,
    all: bool,
) -> Result<ProgressPage, ApiError> {
    state.progress_page(all).await
}

#[tauri::command]
async fn today_page(
    state: State<'_, Arc<AppState>>,
) -> Result<coach_api::screens::TodayPage, ApiError> {
    state.today_page().await
}

#[tauri::command]
async fn mark_reviewed(state: State<'_, Arc<AppState>>, game: i64) -> Result<(), ApiError> {
    state.mark_reviewed(game).await
}

#[tauri::command]
async fn set_star(state: State<'_, Arc<AppState>>, game: i64, on: bool) -> Result<(), ApiError> {
    state.set_star(game, on).await
}

#[tauri::command]
async fn dashboard(state: State<'_, Arc<AppState>>) -> Result<Dashboard, ApiError> {
    state.dashboard().await
}

fn update_error(what: &str, e: impl std::fmt::Display) -> ApiError {
    ApiError::new("update_failed", format!("{what}: {e}"))
}

/// Asks the release page for a newer version. This is the only thing in the app that talks to
/// the network without the user having asked for games, and it runs only when the button is pressed.
#[tauri::command]
async fn check_update(app: tauri::AppHandle) -> Result<UpdateInfo, ApiError> {
    use tauri_plugin_updater::UpdaterExt;
    let updater = app
        .updater()
        .map_err(|e| update_error("Cannot check for updates", e))?;
    let found = updater
        .check()
        .await
        .map_err(|e| update_error("Cannot check for updates", e))?;
    Ok(UpdateInfo {
        current: app.package_info().version.to_string(),
        available: found.map(|u| u.version),
    })
}

/// Downloads the newer version, checks its signature against the key in the app, installs it and restarts.
#[tauri::command]
async fn install_update(app: tauri::AppHandle) -> Result<(), ApiError> {
    use tauri_plugin_updater::UpdaterExt;
    let updater = app
        .updater()
        .map_err(|e| update_error("Cannot update", e))?;
    let Some(update) = updater
        .check()
        .await
        .map_err(|e| update_error("Cannot update", e))?
    else {
        return Err(ApiError::new(
            "no_update",
            "You already have the newest version.",
        ));
    };
    update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(|e| update_error("Cannot install the update", e))?;
    app.restart()
}

/// Starts the app again in its own place with the safe drawing set (Step 10bs): the web view reads
/// these variables when it starts, and a running program may not change its own without `unsafe`.
/// When that fails the app goes on as it is.
#[cfg(target_os = "linux")]
fn safe_drawing() {
    use coach_desktop::drawing::{MESA_ENTRY, NVIDIA_DRIVER, wanted};
    use std::os::unix::process::CommandExt;
    let there = |path: &str| std::path::Path::new(path).exists();
    let set = wanted(there(NVIDIA_DRIVER), there(MESA_ENTRY), |name| {
        std::env::var_os(name).is_some()
    });
    if set.is_empty() {
        return;
    }
    match std::env::current_exe() {
        Ok(me) => {
            // `exec` only comes back when it did not work
            let e = std::process::Command::new(me)
                .args(std::env::args_os().skip(1))
                .envs(set)
                .exec();
            tracing::warn!(error = %e, "cannot start again with the safe drawing");
        }
        Err(e) => tracing::warn!(error = %e, "cannot find the program to start it again"),
    }
}

fn run_app() -> Result<(), String> {
    let dir = AppState::data_dir(std::env::var("COACH_DATA_DIR").ok()).map_err(|e| e.message)?;
    let state =
        Arc::new(tauri::async_runtime::block_on(AppState::open(dir)).map_err(|e| e.message)?);
    let worker = Arc::clone(&state);
    tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(move |app| {
            // a running game clock is saved every few seconds (Step 10ad)
            let clocks = app.state::<Arc<AppState>>().inner().clone();
            tauri::async_runtime::spawn(async move {
                loop {
                    tokio::time::sleep(CLOCK_SAVE_EVERY).await;
                    if let Err(e) = clocks.save_clocks().await {
                        tracing::warn!(error = %e, "cannot save the game clock");
                    }
                }
            });
            // the background analysis: starts with the app and reports its status as events
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(worker.queue_loop(move |status| {
                if let Err(e) = handle.emit(QUEUE_EVENT, &status) {
                    tracing::warn!(error = %e, "cannot send a queue event");
                }
            }));
            Ok(())
        })
        .manage(state)
        .on_window_event(|window, event| {
            // closing the app pauses a timed game and saves both times (Step 10ad)
            if window.label() == coach_desktop::state::MAIN_WINDOW
                && let tauri::WindowEvent::CloseRequested { .. } = event
            {
                let state = window.state::<Arc<AppState>>();
                // no game, or an untimed one: nothing to pause
                drop(tauri::async_runtime::block_on(state.play_pause()));
            }
            // a closed window takes its map search with it
            if let tauri::WindowEvent::Destroyed = event {
                window
                    .state::<Arc<AppState>>()
                    .forget_window(window.label());
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_settings,
            save_settings,
            list_games,
            list_game_cards,
            list_study_cards,
            search_games,
            search_facets,
            import_pgn_file,
            open_game_link,
            open_site_link,
            toggle_full_screen,
            start_import,
            get_app_info,
            review_game,
            can_take,
            save_pgn,
            delete_game,
            legal_moves,
            move_map,
            cancel_move_map,
            explore_steps,
            open_explore,
            play_state,
            play_suggestion,
            human_status,
            human_remake,
            play_new,
            play_move,
            play_engine_move,
            play_resign,
            play_save,
            play_discard,
            play_set_assist,
            play_set_pace,
            play_undo,
            drill_back,
            play_card,
            play_hint,
            play_threats,
            tablebase_status,
            tablebase_download,
            tablebase_cancel,
            tablebase_remove,
            square_control,
            play_pause,
            play_resume,
            drills_list,
            drill_start,
            book_lines,
            book_openings,
            start_analysis,
            queue_status,
            queue_pause,
            queue_resume,
            queue_retry,
            analyse_more,
            list_puzzles,
            get_puzzle,
            puzzle_hint,
            puzzle_solution,
            practice_hub,
            practice_next,
            get_practice_puzzle,
            practice_hint,
            practice_solution,
            answer_practice,
            more_like_this,
            answer_puzzle,
            openings_report,
            weakness_profile,
            progress_page,
            today_page,
            mark_reviewed,
            set_star,
            search_moments,
            moment_facets,
            opening_families,
            opening_page,
            opening_find,
            opening_tree,
            drill_lines,
            drill_line,
            answer_drill,
            lessons,
            lesson,
            finish_lesson,
            dashboard,
            check_update,
            install_update
        ])
        .run(tauri::generate_context!())
        .map_err(|e| e.to_string())
}

/// `--smoke-test`: a temporary database, the bundled game, 4 positions analysed by the real engine.
fn smoke_test() -> SmokeReport {
    let engine_path = coach_desktop::engine::resolve_here(std::env::var("COACH_STOCKFISH").ok());
    let dir = std::env::temp_dir().join(format!("coach-smoke-{}", std::process::id()));
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => return SmokeReport::failed(format!("cannot start the runtime: {e}")),
    };
    let report = runtime.block_on(async {
        if let Err(e) = std::fs::create_dir_all(&dir) {
            return SmokeReport::failed(format!("cannot create {}: {e}", dir.display()));
        }
        let store = match SqliteStore::open(&dir.join("coach.db")).await {
            Ok(s) => s,
            Err(e) => return SmokeReport::failed(format!("cannot open the database: {e}")),
        };
        let engine = StockfishEngine::new(StockfishConfig::new(engine_path));
        smoke::run(&store, &engine, 4, 8).await
    });
    if let Err(e) = std::fs::remove_dir_all(&dir) {
        tracing::debug!(error = %e, "temporary folder not removed");
    }
    report
}

fn main() -> ExitCode {
    coach_adapters::telemetry::init_tracing();
    if std::env::args().nth(1).as_deref() == Some("--smoke-test") {
        let report = smoke_test();
        match serde_json::to_string(&report) {
            Ok(json) => println!("{json}"),
            Err(e) => eprintln!("cannot print the report: {e}"),
        }
        return if report.ok {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        };
    }
    #[cfg(target_os = "linux")]
    safe_drawing();
    match run_app() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("coach-desktop: {e}");
            ExitCode::FAILURE
        }
    }
}
