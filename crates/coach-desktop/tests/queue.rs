//! Step 10b: the background analysis worker on a real SQLite file, with games imported from
//! recorded site responses and a scripted fake engine (no Stockfish needed).
// Integration tests may unwrap: a panic is the failure report.
#![allow(clippy::unwrap_used)]

use coach_adapters::stockfish::StockfishConfig;
use coach_api::screens::{AnalysisProgress, MoveHistory, QueueState, QueueStatus};
use coach_api::{GamePage, Settings};
use coach_desktop::state::{AppState, Endpoints};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const CHESSCOM_USER: &str = "7thrank_rk";

fn adapters(file: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../coach-adapters/tests")
        .join(file)
}

async fn server() -> MockServer {
    let server = MockServer::start().await;
    let ok = |name: &str| {
        ResponseTemplate::new(200)
            .set_body_bytes(std::fs::read(adapters("recorded").join(name)).unwrap())
    };
    for (p, body) in [
        (
            "/api/games/user/DrNykterstein".to_string(),
            "lichess/user_page.pgn",
        ),
        (
            format!("/pub/player/{CHESSCOM_USER}/games/archives"),
            "chesscom/archives.json",
        ),
        (
            format!("/pub/player/{CHESSCOM_USER}/games/2025/08"),
            "chesscom/month_2025_08.json",
        ),
        (
            format!("/pub/player/{CHESSCOM_USER}/games/2026/08"),
            "chesscom/month_2026_08.json",
        ),
    ] {
        Mock::given(method("GET"))
            .and(path(p))
            .respond_with(ok(body))
            .mount(&server)
            .await;
    }
    server
}

/// A fake engine that answers every position with the recorded two-line answer, after `delay`.
fn fake_engine(log: Option<&Path>, delay: &str) -> StockfishConfig {
    fake_engine_mode(log, delay, "ok")
}

/// The same fake engine with a mode of fake_uci.sh: ok, die, hang, die_once:<file>.
fn fake_engine_mode(log: Option<&Path>, delay: &str, mode: &str) -> StockfishConfig {
    let recording = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../coach-core/tests/fixtures/uci/multipv.txt");
    let mut cfg = StockfishConfig::new("sh");
    cfg.args = vec![
        adapters("fake_uci.sh").into(),
        recording.into(),
        mode.into(),
        log.map_or_else(|| "-".into(), |p| p.as_os_str().to_owned()),
        delay.into(),
    ];
    cfg.pool_size = 2;
    cfg.search_timeout = Duration::from_secs(10);
    cfg.startup_timeout = Duration::from_secs(10);
    cfg
}

/// An app whose database holds the imported games, none analysed yet.
async fn app_with_games(dir: &Path, engine: StockfishConfig) -> Arc<AppState> {
    let server = server().await;
    let state = AppState::open(dir.to_path_buf())
        .await
        .unwrap()
        .with_engine(engine);
    state
        .save_settings(&Settings {
            lichess_username: "DrNykterstein".into(),
            chesscom_username: CHESSCOM_USER.into(),
            contact_email: String::new(),
            ..Settings::default()
        })
        .unwrap();
    let endpoints = Endpoints {
        lichess: Some(server.uri()),
        chesscom: Some(server.uri()),
        contact_email: Some("tests@example.com".into()),
    };
    let guard = state.begin_import().unwrap();
    state.import_job(guard, &endpoints, &|_| {}).await;
    Arc::new(state)
}

type Seen = Arc<Mutex<Vec<QueueStatus>>>;

fn start_worker(state: &Arc<AppState>) -> (tokio::task::JoinHandle<()>, Seen) {
    let seen: Seen = Arc::default();
    let sink = Arc::clone(&seen);
    let task = tokio::spawn(Arc::clone(state).queue_loop(move |s| sink.lock().unwrap().push(s)));
    (task, seen)
}

/// Polls the status until `done` says yes, or fails after `secs`.
async fn wait_for(state: &AppState, secs: u64, done: impl Fn(&QueueStatus) -> bool) -> QueueStatus {
    let start = Instant::now();
    loop {
        let status = state.queue_status().await.unwrap();
        if done(&status) {
            return status;
        }
        assert!(
            start.elapsed() < Duration::from_secs(secs),
            "timed out waiting; last status: {status:?}"
        );
        tokio::time::sleep(Duration::from_millis(40)).await;
    }
}

fn goes(log: &Path) -> usize {
    std::fs::read_to_string(format!("{}.in", log.display()))
        .unwrap_or_default()
        .lines()
        .filter(|l| l.starts_with("go"))
        .count()
}

#[tokio::test(flavor = "multi_thread")]
async fn s10b_8_the_worker_analyses_every_imported_game_and_reports_a_status() {
    let dir = tempfile::tempdir().unwrap();
    let state = app_with_games(dir.path(), fake_engine(None, "-")).await;
    let before = state.queue_status().await.unwrap();
    assert!(
        before.total > 1,
        "the recorded responses hold several games"
    );
    assert_eq!((before.done, before.state), (0, QueueState::Running));
    let (task, seen) = start_worker(&state);
    let end = wait_for(&state, 60, |s| s.done == s.total).await;
    assert_eq!(end.total, before.total);
    // give the worker a moment to publish its last status
    let end = wait_for(&state, 5, |s| s.state == QueueState::Idle).await;
    assert_eq!((end.current_game, end.seconds_left), (None, None));
    let seen = seen.lock().unwrap();
    let dones: Vec<u32> = seen.iter().map(|s| s.done).collect();
    assert!(
        dones.windows(2).all(|w| w[0] <= w[1]),
        "the count only goes up: {dones:?}"
    );
    assert!(
        seen.iter().any(|s| s.state == QueueState::Running
            && s.current_game.is_some()
            && s.game_total > 1),
        "a status names the game being analysed and its positions"
    );
    assert!(
        seen.iter()
            .any(|s| s.time_left.as_deref().is_some_and(|t| t.ends_with("left"))),
        "after the first game there is a time estimate"
    );
    task.abort();
}

/// Step 10bb part 2 (missed mutants): the state's Download PGN gives back the file it wrote
#[tokio::test]
async fn s10aw_8_the_state_saves_a_games_pgn_and_names_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let state = app_with_games(dir.path(), fake_engine(None, "-")).await;
    let downloads = dir.path().join("downloads");
    let path = state.save_pgn(1, &downloads).await.unwrap();
    assert!(
        path.ends_with(".pgn") && path.contains("downloads"),
        "{path}"
    );
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("[Event"), "{text}");
}

#[tokio::test(flavor = "multi_thread")]
async fn s10b_13_pause_stops_the_engine_and_resume_goes_on() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("engine.log");
    let state = app_with_games(dir.path(), fake_engine(Some(&log), "0.02")).await;
    let (task, _seen) = start_worker(&state);
    wait_for(&state, 30, |s| s.game_done > 3).await;
    state.queue_pause();
    // the search in progress may still end; after that the engine is not asked again
    tokio::time::sleep(Duration::from_millis(400)).await;
    let asked = goes(&log);
    let paused = state.queue_status().await.unwrap();
    assert_eq!(paused.state, QueueState::Paused);
    assert_eq!((paused.current_game, paused.time_left), (None, None));
    tokio::time::sleep(Duration::from_millis(700)).await;
    assert_eq!(goes(&log), asked, "no search while paused");
    state.queue_resume();
    wait_for(&state, 30, |_| goes(&log) > asked + 3).await;
    assert_eq!(
        state.queue_status().await.unwrap().state,
        QueueState::Running
    );
    task.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn s10b_9_a_review_is_answered_while_the_queue_is_busy() {
    let dir = tempfile::tempdir().unwrap();
    let state = app_with_games(dir.path(), fake_engine(None, "0.05")).await;
    let (task, _seen) = start_worker(&state);
    wait_for(&state, 30, |s| {
        s.state == QueueState::Running && s.game_done > 0
    })
    .await;
    let first = state
        .list_games(GamePage {
            offset: 0,
            limit: 1,
        })
        .await
        .unwrap()
        .games[0]
        .id;
    let asked = Instant::now();
    let review = state.review_game(first).await;
    assert!(review.is_ok(), "{review:?}");
    assert!(
        asked.elapsed() < Duration::from_secs(1),
        "the review waited {:?} for the queue",
        asked.elapsed()
    );
    assert!(state.queue_status().await.unwrap().done < state.queue_status().await.unwrap().total);
    task.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn s10b_12_analyse_this_game_runs_at_once_even_while_the_queue_is_paused() {
    let dir = tempfile::tempdir().unwrap();
    let state = app_with_games(dir.path(), fake_engine(None, "-")).await;
    state.queue_pause();
    let (task, _seen) = start_worker(&state);
    let listed = state
        .list_games(GamePage {
            offset: 0,
            limit: 100,
        })
        .await
        .unwrap();
    let oldest = listed.games.last().unwrap().id;
    let events = Mutex::new(Vec::new());
    let guard = state.begin_analysis().unwrap();
    state
        .analysis_job(guard, oldest, &|p: AnalysisProgress| {
            events.lock().unwrap().push(p)
        })
        .await;
    assert!(matches!(
        events.lock().unwrap().last(),
        Some(AnalysisProgress::Finished { .. })
    ));
    let status = state.queue_status().await.unwrap();
    assert_eq!(status.done, 1, "only that game is analysed");
    assert_eq!(
        status.state,
        QueueState::Paused,
        "the queue is still paused"
    );
    task.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn s10b_13_a_restart_picks_up_where_the_first_run_stopped() {
    let dir = tempfile::tempdir().unwrap();
    let state = app_with_games(dir.path(), fake_engine(None, "0.01")).await;
    let total = state.queue_status().await.unwrap().total;
    let (task, _seen) = start_worker(&state);
    let mid = wait_for(&state, 60, |s| s.done >= 2).await;
    // "quit": the worker dies and the app state is dropped without any goodbye
    task.abort();
    let _ = task.await;
    drop(state);
    let state = Arc::new(
        AppState::open(dir.path().to_path_buf())
            .await
            .unwrap()
            .with_engine(fake_engine(None, "-")),
    );
    let reopened = state.queue_status().await.unwrap();
    assert!(
        reopened.done >= mid.done && reopened.done < total,
        "the finished games stay finished: {reopened:?}"
    );
    let (task, _seen) = start_worker(&state);
    let end = wait_for(&state, 60, |s| s.done == s.total).await;
    assert_eq!(end.total, total);
    task.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn s10b_14_a_missing_engine_is_a_state_not_a_crash() {
    let dir = tempfile::tempdir().unwrap();
    let state = app_with_games(
        dir.path(),
        StockfishConfig::new("/nonexistent/stockfish-for-the-test"),
    )
    .await;
    let (task, seen) = start_worker(&state);
    wait_for(&state, 20, |_| {
        seen.lock()
            .unwrap()
            .iter()
            .any(|s| s.state == QueueState::NoEngine)
    })
    .await;
    assert_eq!(state.queue_status().await.unwrap().done, 0);
    task.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn s10b_13_a_new_depth_in_settings_applies_to_the_running_queue() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("engine.log");
    let state = app_with_games(dir.path(), fake_engine(Some(&log), "0.02")).await;
    let mut settings = state.get_settings().unwrap();
    settings.engine_depth = 9;
    state.save_settings(&settings).unwrap();
    let (task, _seen) = start_worker(&state);
    wait_for(&state, 30, |s| s.game_done > 3).await;
    settings.engine_depth = 7;
    state.save_settings(&settings).unwrap();
    // the running queue ends its run and starts again at the new depth
    let start = Instant::now();
    loop {
        let sent = std::fs::read_to_string(format!("{}.in", log.display())).unwrap_or_default();
        if sent
            .lines()
            .any(|l| l.starts_with("go") && l.contains("depth 7"))
        {
            assert!(
                sent.lines()
                    .any(|l| l.starts_with("go") && l.contains("depth 9"))
            );
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "the new depth never reached the engine"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    task.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn s10b_12_an_import_wakes_the_idle_worker() {
    let dir = tempfile::tempdir().unwrap();
    let server = server().await;
    let state = Arc::new(
        AppState::open(dir.path().to_path_buf())
            .await
            .unwrap()
            .with_engine(fake_engine(None, "-")),
    );
    state
        .save_settings(&Settings {
            lichess_username: "DrNykterstein".into(),
            chesscom_username: CHESSCOM_USER.into(),
            contact_email: String::new(),
            ..Settings::default()
        })
        .unwrap();
    // the worker starts with no games and has nothing to do
    let (task, _seen) = start_worker(&state);
    wait_for(&state, 10, |s| s.state == QueueState::Idle).await;
    let endpoints = Endpoints {
        lichess: Some(server.uri()),
        chesscom: Some(server.uri()),
        contact_email: Some("tests@example.com".into()),
    };
    let guard = state.begin_import().unwrap();
    state.import_job(guard, &endpoints, &|_| {}).await;
    // no other call: the import itself tells the worker there are new games
    let end = wait_for(&state, 60, |s| s.total > 0 && s.done == s.total).await;
    assert!(end.total > 1);
    task.abort();
}

// ---- Step 10d: the move map runs beside the queue, is saved, and can be cancelled ----

const MAP_FEN: &str = "r1bq1rk1/ppp2ppp/2np1n2/2b1p3/2B1P3/2NP1N2/PPP2PPP/R1BQ1RK1 w - - 0 7";

/// A fake engine that answers every search with the real MultiPV 37 recording.
fn map_engine(log: Option<&Path>, delay: &str) -> StockfishConfig {
    let mut cfg = fake_engine(log, delay);
    cfg.args[1] = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../coach-core/tests/fixtures/uci/multipv_37.txt")
        .into();
    cfg
}

async fn bare_app(dir: &Path, engine: StockfishConfig) -> Arc<AppState> {
    Arc::new(
        AppState::open(dir.to_path_buf())
            .await
            .unwrap()
            .with_engine(engine),
    )
}

fn alive(pid: u32) -> bool {
    // a killed child stays a zombie (state Z) until it is reaped; that is not alive
    std::fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|s| {
        s.rsplit(") ")
            .next()
            .is_some_and(|rest| !rest.starts_with('Z'))
    })
}

#[tokio::test(flavor = "multi_thread")]
async fn s10d_4_the_search_asks_for_every_legal_move_at_the_map_depth() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("engine.log");
    let state = bare_app(dir.path(), map_engine(Some(&log), "-")).await;
    let view = state.move_map(MAP_FEN, None).await.unwrap();
    assert_eq!((view.depth, view.cached, view.moves.len()), (12, false, 37));
    let sent = std::fs::read_to_string(format!("{}.in", log.display())).unwrap();
    assert!(sent.contains("setoption name MultiPV value 37"), "{sent}");
    assert!(sent.contains("go depth 12"), "{sent}");
    // the setting changes the depth
    state
        .save_settings(&Settings {
            move_map_depth: 8,
            ..state.get_settings().unwrap()
        })
        .unwrap();
    let again = state.move_map(MAP_FEN, None).await.unwrap();
    assert_eq!((again.depth, again.cached), (8, false));
    assert!(
        std::fs::read_to_string(format!("{}.in", log.display()))
            .unwrap()
            .contains("go depth 8")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn s10d_6_a_position_seen_before_is_answered_from_the_saved_map_without_the_engine() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("engine.log");
    let state = bare_app(dir.path(), map_engine(Some(&log), "-")).await;
    let first = state.move_map(MAP_FEN, None).await.unwrap();
    assert!(!first.cached);
    // the move counters do not make it another position
    let same = state
        .move_map(&MAP_FEN.replace("- 0 7", "- 4 9"), None)
        .await
        .unwrap();
    assert!(same.cached, "the key leaves out the clocks");
    assert_eq!(same.moves, first.moves, "the same grades come back");
    assert_eq!(goes(&log), 1, "one search only");
    drop(state);
    // after a restart the map is still there
    let again = bare_app(dir.path(), map_engine(Some(&log), "-")).await;
    assert!(again.move_map(MAP_FEN, None).await.unwrap().cached);
    assert_eq!(goes(&log), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn s10d_12_a_search_in_progress_can_be_cancelled_and_its_engine_stops() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("engine.log");
    let state = bare_app(dir.path(), map_engine(Some(&log), "6")).await;
    let asked = Arc::clone(&state);
    let call = tokio::spawn(async move { asked.move_map(MAP_FEN, None).await });
    tokio::time::sleep(Duration::from_millis(600)).await;
    let pids: Vec<u32> = std::fs::read_to_string(&log)
        .unwrap()
        .lines()
        .map(|l| l.trim().parse().unwrap())
        .collect();
    assert_eq!(pids.len(), 1);
    assert!(alive(pids[0]), "the engine is searching");
    let stopped = Instant::now();
    state.cancel_move_map();
    let err = call.await.unwrap().unwrap_err();
    assert_eq!(err.code, "cancelled");
    assert!(
        stopped.elapsed() < Duration::from_secs(2),
        "it did not wait for the search"
    );
    for _ in 0..50 {
        if !alive(pids[0]) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(
        !alive(pids[0]),
        "the engine process was stopped, not left running"
    );
    // nothing half-finished was saved
    assert!(
        std::fs::read_to_string(format!("{}.in", log.display()))
            .unwrap()
            .matches("go depth")
            .count()
            == 1
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn s10d_5_a_newer_request_stops_the_older_one() {
    let dir = tempfile::tempdir().unwrap();
    let state = bare_app(dir.path(), map_engine(None, "6")).await;
    let first = Arc::clone(&state);
    let old = tokio::spawn(async move { first.move_map(MAP_FEN, None).await });
    tokio::time::sleep(Duration::from_millis(400)).await;
    let second = Arc::clone(&state);
    let newer = tokio::spawn(async move { second.move_map(MAP_FEN, None).await });
    let started = Instant::now();
    assert_eq!(old.await.unwrap().unwrap_err().code, "cancelled");
    assert!(started.elapsed() < Duration::from_secs(2));
    state.cancel_move_map();
    assert_eq!(newer.await.unwrap().unwrap_err().code, "cancelled");
}

// ---- Step 10j: every window has its own map request, so two windows never cancel each other ----

#[tokio::test(flavor = "multi_thread")]
async fn s10j_1_a_map_asked_in_another_window_does_not_cancel_the_first() {
    let dir = tempfile::tempdir().unwrap();
    let state = bare_app(dir.path(), map_engine(None, "3")).await;
    let a = Arc::clone(&state);
    let first = tokio::spawn(async move { a.move_map_in("explore-1", MAP_FEN, None, None).await });
    tokio::time::sleep(Duration::from_millis(400)).await;
    let b = Arc::clone(&state);
    let second = tokio::spawn(async move { b.move_map_in("explore-2", MAP_FEN, None, None).await });
    tokio::time::sleep(Duration::from_millis(400)).await;
    // stopping window 2 leaves window 1 searching
    state.cancel_move_map_in("explore-2");
    assert_eq!(second.await.unwrap().unwrap_err().code, "cancelled");
    assert!(!first.is_finished(), "window 1 is still searching");
    // and both finish when left alone: window 1 answers with a real map
    let view = first.await.unwrap().expect("window 1 was not cancelled");
    assert_eq!(view.moves.len(), 37);
}

#[tokio::test(flavor = "multi_thread")]
async fn s10j_2_a_newer_request_or_a_cancel_in_the_same_window_stops_the_older_one() {
    let dir = tempfile::tempdir().unwrap();
    let state = bare_app(dir.path(), map_engine(None, "6")).await;
    let a = Arc::clone(&state);
    let old = tokio::spawn(async move { a.move_map_in("explore-1", MAP_FEN, None, None).await });
    tokio::time::sleep(Duration::from_millis(400)).await;
    let b = Arc::clone(&state);
    let other = tokio::spawn(async move { b.move_map_in("explore-2", MAP_FEN, None, None).await });
    tokio::time::sleep(Duration::from_millis(400)).await;
    let c = Arc::clone(&state);
    let newer = tokio::spawn(async move { c.move_map_in("explore-1", MAP_FEN, None, None).await });
    assert_eq!(old.await.unwrap().unwrap_err().code, "cancelled");
    state.cancel_move_map_in("explore-1");
    assert_eq!(newer.await.unwrap().unwrap_err().code, "cancelled");
    assert!(!other.is_finished(), "the other window kept its search");
    state.cancel_move_map_in("explore-2");
    assert_eq!(other.await.unwrap().unwrap_err().code, "cancelled");
}

/// Everything about the user's games the screens read, as text (plies and evals ride in the reviews).
async fn about_you(state: &AppState) -> String {
    let games = state
        .list_games(GamePage {
            offset: 0,
            limit: 500,
        })
        .await
        .unwrap();
    let mut reviews = Vec::new();
    for g in &games.games {
        reviews.push(state.review_game(g.id).await.unwrap());
    }
    serde_json::to_string(&(
        games,
        reviews,
        state.list_puzzles().await.unwrap(),
        state.dashboard().await.unwrap(),
        state.openings_report().await.unwrap(),
    ))
    .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn s10j_3_exploring_changes_nothing_about_your_games() {
    let dir = tempfile::tempdir().unwrap();
    let state = app_with_games(dir.path(), map_engine(None, "-")).await;
    let before = about_you(&state).await;
    assert!(before.len() > 1000, "the snapshot holds the games");
    // two windows ask for maps (the second answer comes from the saved one) and play out lines
    let first = state
        .move_map_in("explore-1", MAP_FEN, None, None)
        .await
        .unwrap();
    assert!(!first.cached);
    assert!(
        state
            .move_map_in("explore-2", MAP_FEN, None, None)
            .await
            .unwrap()
            .cached
    );
    let line = ["c3a4".to_owned()];
    assert_eq!(AppState::explore_steps(MAP_FEN, &line).unwrap().len(), 1);
    state.forget_window("explore-1");
    assert_eq!(
        about_you(&state).await,
        before,
        "games, plies, evals, puzzles, reviews, openings and progress are the same"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn s10d_5_the_map_never_waits_for_the_queue() {
    let dir = tempfile::tempdir().unwrap();
    // every search takes 0.4 s, so the queue keeps one engine busy all the time
    let state = app_with_games(dir.path(), map_engine(None, "0.4")).await;
    let (task, _seen) = start_worker(&state);
    wait_for(&state, 30, |s| {
        s.state == QueueState::Running && s.game_done > 0
    })
    .await;
    let started = Instant::now();
    let view = state.move_map(MAP_FEN, None).await.unwrap();
    assert_eq!(view.moves.len(), 37);
    assert!(
        started.elapsed() < Duration::from_millis(1500),
        "one search of 0.4 s beside the queue took {:?}",
        started.elapsed()
    );
    assert_eq!(
        state.queue_status().await.unwrap().state,
        QueueState::Running,
        "the queue was still working"
    );
    task.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn s10d_6_a_map_with_a_move_missing_is_shown_but_not_saved() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("engine.log");
    // the engine answers a 37-move position with only the first two lines
    let recording = dir.path().join("short.txt");
    let full = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../coach-core/tests/fixtures/uci/multipv_37.txt"),
    )
    .unwrap();
    let short: Vec<&str> = full
        .lines()
        .filter(|l| {
            !l.contains(" multipv ") || l.contains(" multipv 1 ") || l.contains(" multipv 2 ")
        })
        .collect();
    std::fs::write(&recording, short.join("\n") + "\n").unwrap();
    let mut cfg = map_engine(Some(&log), "-");
    cfg.args[1] = recording.into();
    let state = bare_app(dir.path(), cfg).await;
    let first = state.move_map(MAP_FEN, None).await.unwrap();
    assert_eq!(
        first.moves.len(),
        2,
        "the two lines the engine gave are shown"
    );
    let again = state.move_map(MAP_FEN, None).await.unwrap();
    assert!(
        !again.cached,
        "a short map is never served from the saved maps"
    );
    assert_eq!(goes(&log), 2, "so the engine is asked again");
}

// ---- Step 10f: a failed game and a missing engine are shown, and Retry tries again ----

/// An engine that knows only the start position: the start-up check passes, and every game fails
/// at its second position, where no answer comes before the (short) search timeout.
fn engine_that_fails_games(dir: &Path, log: &Path) -> StockfishConfig {
    let recording = std::fs::read_to_string(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../coach-core/tests/fixtures/uci/multipv.txt"),
    )
    .unwrap();
    let lines = recording.lines().collect::<Vec<_>>().join(";");
    let map = dir.join("only-start.map");
    std::fs::write(
        &map,
        format!("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1\t{lines}\n"),
    )
    .unwrap();
    let mut cfg = fake_engine(Some(log), "-");
    cfg.args[1] = format!("map:{}", map.display()).into();
    cfg.search_timeout = Duration::from_millis(300);
    cfg
}

#[tokio::test(flavor = "multi_thread")]
async fn s10f_7_a_game_that_fails_is_counted_so_the_line_can_say_so() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("engine.log");
    let state = app_with_games(dir.path(), engine_that_fails_games(dir.path(), &log)).await;
    let (task, _seen) = start_worker(&state);
    let status = wait_for(&state, 20, |s| s.failed == s.total && s.total > 0).await;
    assert_eq!(status.state, QueueState::Idle, "nothing is left to run");
    assert_eq!(status.done, 0);
    task.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn s10f_7_retry_gives_failed_games_another_run() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("engine.log");
    let state = app_with_games(dir.path(), engine_that_fails_games(dir.path(), &log)).await;
    let (task, _seen) = start_worker(&state);
    wait_for(&state, 20, |s| s.failed == s.total && s.total > 0).await;
    let tries = goes(&log);
    state.queue_retry();
    // the games are tried again (and fail again): the engine gets more searches
    let start = Instant::now();
    while goes(&log) <= tries {
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "Retry tried nothing"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    task.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn s10f_8_retry_finds_an_engine_that_appeared_after_the_start() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("late-engine.sh");
    let mut cfg = fake_engine(None, "0.01");
    // the engine is a script that does not exist yet: sh cannot start it
    cfg.args[0] = script.clone().into();
    let state = app_with_games(dir.path(), cfg).await;
    let (task, _seen) = start_worker(&state);
    wait_for(&state, 10, |s| s.state == QueueState::NoEngine).await;
    // the engine is installed: a Retry must notice without restarting the app
    std::fs::copy(adapters("fake_uci.sh"), &script).unwrap();
    state.queue_retry();
    let status = wait_for(&state, 5, |s| s.done > 0).await;
    assert_ne!(status.state, QueueState::NoEngine);
    task.abort();
}

const STUDY_A: &str = include_str!("../../coach-core/tests/fixtures/lichess_1.pgn");
const STUDY_B: &str = include_str!("../../coach-core/tests/fixtures/chesscom_1.pgn");

#[tokio::test(flavor = "multi_thread")]
async fn s10w_7_study_games_wait_behind_own_games_and_are_counted_apart() {
    let dir = tempfile::tempdir().unwrap();
    let state = app_with_games(dir.path(), fake_engine(None, "-")).await;
    let own = state.queue_status().await.unwrap();
    let added = state
        .import_pgn_file(&format!("{STUDY_A}\n\n{STUDY_B}"))
        .await
        .unwrap();
    assert_eq!(added.added, 2);
    let before = state.queue_status().await.unwrap();
    assert_eq!(
        (before.study_waiting, before.total, before.done),
        (2, own.total, 0),
        "study games are not part of the numbers about your games"
    );
    let (task, _seen) = start_worker(&state);
    let end = wait_for(&state, 90, |s| s.done == s.total && s.study_waiting == 0).await;
    assert_eq!(end.total, own.total);
    let end = wait_for(&state, 5, |s| s.state == QueueState::Idle).await;
    assert_eq!(end.study_waiting, 0);
    let cards = state
        .list_study_cards(GamePage {
            offset: 0,
            limit: 10,
        })
        .await
        .unwrap();
    assert_eq!(cards.total, 2);
    assert!(
        cards
            .cards
            .iter()
            .all(|c| c.state == coach_api::CardState::Analysed && c.study),
        "both study games were analysed"
    );
    assert!(
        cards
            .cards
            .iter()
            .all(|c| c.white_accuracy.is_some() && c.black_accuracy.is_some())
    );
    task.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn s10w_7_a_queue_with_only_study_games_is_running_not_idle() {
    let dir = tempfile::tempdir().unwrap();
    let state = AppState::open(dir.path().to_path_buf())
        .await
        .unwrap()
        .with_engine(fake_engine(None, "-"));
    let none = state.queue_status().await.unwrap();
    assert_eq!((none.state, none.study_waiting), (QueueState::Idle, 0));
    state.import_pgn_file(STUDY_A).await.unwrap();
    let status = state.queue_status().await.unwrap();
    assert_eq!((status.study_waiting, status.total), (1, 0));
    assert_eq!(status.state, QueueState::Running);
}

// ---- Step 10k: playing the engine ----

use coach_api::screens::PlayStart;

fn start(color: &str, level: u8) -> PlayStart {
    PlayStart {
        fen: None,
        color: color.into(),
        level,
        assist: None,
        from_game: None,
        from_ply: None,
        custom: Vec::new(),
        clock: Some("unlimited".into()),
        book_line: None,
        pace: None,
    }
}

/// The position the recorded engine answer (f1b5) is legal in: 1. e4 e5 2. Nf3 Nc6, White to move.
const RUY: &str = "r1bqkbnr/pppp1ppp/2n5/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R w KQkq - 2 3";

fn from_ruy(color: &str, level: u8) -> PlayStart {
    PlayStart {
        fen: Some(RUY.into()),
        ..start(color, level)
    }
}

/// Everything about the user's games the screens read, as text (plies and evals ride in the reviews).
async fn numbers(state: &AppState) -> String {
    let games = state
        .list_games(GamePage {
            offset: 0,
            limit: 500,
        })
        .await
        .unwrap();
    let mut reviews = Vec::new();
    for g in &games.games {
        reviews.push(state.review_game(g.id).await.unwrap());
    }
    serde_json::to_string(&(
        games,
        reviews,
        state.list_puzzles().await.unwrap(),
        state.dashboard().await.unwrap(),
        state.openings_report().await.unwrap(),
    ))
    .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn s10k_1_a_game_is_saved_after_every_move_and_is_there_after_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let state = bare_app(dir.path(), fake_engine(None, "-")).await;
    assert!(state.play_state().await.unwrap().is_none(), "no game yet");
    // as Black: the engine (Level 9, the recorded answer f1b5) moves first
    let game = state.play_new(&from_ruy("black", 9)).await.unwrap();
    assert_eq!(game.last_engine_move.as_deref(), Some("f1b5"));
    assert_eq!(
        (
            game.my_color.as_str(),
            game.my_turn,
            game.level_label.as_str()
        ),
        ("black", true, "Stockfish 1320")
    );
    assert_eq!(game.moves.len(), 1);
    assert!(game.moves[0].engine && game.moves[0].number == "3." && game.moves[0].san == "Bb5");
    assert!(
        game.legal.iter().any(|m| m.uci == "a7a6"),
        "his legal moves come with the state"
    );
    // his move; the recorded engine answer f1b5 is not legal now, so the game says so and keeps his move
    let after = state.play_move("a7a6").await.unwrap();
    assert_eq!(after.moves.len(), 2);
    assert!(!after.moves[1].engine && after.moves[1].number == "3...");
    assert!(after.problem.is_some() && !after.my_turn, "{after:?}");
    // it is the engine's turn: his own move is refused until the engine has answered
    assert_eq!(
        state.play_move("b8c6").await.unwrap_err().code,
        "not_your_turn"
    );
    drop(state);
    // the app is closed and opened again: the game is where it was
    let again = bare_app(dir.path(), fake_engine(None, "-")).await;
    let back = again
        .play_state()
        .await
        .unwrap()
        .expect("the game is still there");
    assert_eq!(back.moves, after.moves);
    assert_eq!(back.fen, after.fen);
    assert_eq!(back.problem, None, "a problem is not kept, the game is");
}

#[tokio::test(flavor = "multi_thread")]
async fn s10k_2_what_cannot_be_done_is_refused_in_words() {
    let dir = tempfile::tempdir().unwrap();
    let state = bare_app(dir.path(), fake_engine(None, "-")).await;
    assert_eq!(state.play_move("e2e4").await.unwrap_err().code, "no_game");
    assert_eq!(state.play_resign().await.unwrap_err().code, "no_game");
    assert_eq!(state.play_save().await.unwrap_err().code, "no_game");
    assert_eq!(
        state.play_new(&start("white", 0)).await.unwrap_err().code,
        "bad_level"
    );
    assert_eq!(
        state.play_new(&start("white", 20)).await.unwrap_err().code,
        "bad_level"
    );
    assert_eq!(
        state.play_new(&start("green", 9)).await.unwrap_err().code,
        "bad_color"
    );
    let bad = PlayStart {
        fen: Some("nonsense".into()),
        ..start("white", 9)
    };
    assert_eq!(state.play_new(&bad).await.unwrap_err().code, "bad_position");
    // a position that is already the end of a game is no game
    let mated = PlayStart {
        fen: Some("rnb1kbnr/pppp1ppp/8/4p3/6Pq/5P2/PPPPP2P/RNBQKBNR w KQkq - 1 3".into()),
        ..start("white", 9)
    };
    assert_eq!(state.play_new(&mated).await.unwrap_err().code, "game_over");
    assert!(
        state.play_state().await.unwrap().is_none(),
        "none of that started a game"
    );
    // one game at a time
    state.play_new(&start("white", 9)).await.unwrap();
    assert_eq!(
        state.play_new(&start("white", 9)).await.unwrap_err().code,
        "game_in_progress"
    );
    assert_eq!(
        state.play_move("e2e5").await.unwrap_err().code,
        "illegal_move"
    );
    assert_eq!(
        state.play_state().await.unwrap().unwrap().moves.len(),
        0,
        "a refused move changed nothing"
    );
    assert_eq!(state.play_save().await.unwrap_err().code, "game_not_over");
}

#[tokio::test(flavor = "multi_thread")]
async fn s10k_3_a_finished_game_is_saved_as_an_engine_game_and_changes_none_of_his_numbers() {
    let dir = tempfile::tempdir().unwrap();
    let state = app_with_games(dir.path(), fake_engine(None, "-")).await;
    let before = numbers(&state).await;
    let games_before = state
        .list_games(GamePage {
            offset: 0,
            limit: 500,
        })
        .await
        .unwrap()
        .total;
    state.play_new(&from_ruy("black", 9)).await.unwrap();
    let ended = state.play_resign().await.unwrap();
    assert_eq!(
        ended
            .ended
            .as_ref()
            .map(|e| (e.by.as_str(), e.result.as_str(), e.you.as_str())),
        Some(("Resignation", "1-0", "lost"))
    );
    assert!(!ended.my_turn && ended.legal.is_empty());
    assert_eq!(state.play_move("a7a6").await.unwrap_err().code, "game_over");
    let id = state.play_save().await.unwrap();
    assert!(
        state.play_state().await.unwrap().is_none(),
        "the live game is gone"
    );
    // his numbers are byte for byte the same, and the game is not in "My games"
    assert_eq!(numbers(&state).await, before);
    assert_eq!(
        state
            .list_games(GamePage {
                offset: 0,
                limit: 500
            })
            .await
            .unwrap()
            .total,
        games_before
    );
    // it is a game of its own kind and reviews like one
    let review = state.review_game(id).await.unwrap();
    assert_eq!(
        (review.game.white.as_str(), review.game.black.as_str()),
        ("Coach Stockfish 1320", "You")
    );
    assert!(review.game.engine && !review.game.study);
    assert_eq!(review.game.my_color.as_deref(), Some("black"));
    assert_eq!(review.moves.len(), 1);
    // and the next game can start
    assert!(state.play_new(&start("white", 9)).await.is_ok());
}

#[tokio::test(flavor = "multi_thread")]
async fn s10k_4_discarding_throws_the_game_away_and_saves_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let state = app_with_games(dir.path(), fake_engine(None, "-")).await;
    let before = numbers(&state).await;
    state.play_new(&from_ruy("black", 9)).await.unwrap();
    state.play_resign().await.unwrap();
    state.play_discard().await.unwrap();
    assert!(state.play_state().await.unwrap().is_none());
    assert_eq!(state.play_save().await.unwrap_err().code, "no_game");
    assert_eq!(numbers(&state).await, before);
    // discarding when there is nothing is fine
    state.play_discard().await.unwrap();
    // and the discard is remembered across a restart
    drop(state);
    let again = bare_app(dir.path(), fake_engine(None, "-")).await;
    assert!(again.play_state().await.unwrap().is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn s10k_5_a_game_can_start_from_a_position_and_the_engine_moves_first_when_it_is_its_turn() {
    let dir = tempfile::tempdir().unwrap();
    let state = bare_app(dir.path(), fake_engine(None, "-")).await;
    // the position after 1. e4: Black to move, he plays White, so the engine (Black) moves first;
    // the recorded answer e2e4 is not legal there, so the game starts and says what went wrong
    let after_e4 = "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1";
    let game = state
        .play_new(&PlayStart {
            fen: Some(after_e4.into()),
            ..start("white", 9)
        })
        .await
        .unwrap();
    assert_eq!(game.start_fen, after_e4);
    assert!(game.problem.is_some() && !game.my_turn);
    // Black to move and he plays Black: his turn at once, nothing is asked of the engine
    state.play_discard().await.unwrap();
    let game = state
        .play_new(&PlayStart {
            fen: Some(after_e4.into()),
            ..start("black", 9)
        })
        .await
        .unwrap();
    assert!(game.my_turn && game.problem.is_none() && game.moves.is_empty());
    let played = state.play_move("e7e5").await.unwrap();
    assert_eq!(
        played.moves[0].number, "1...",
        "a game that starts with Black's move is numbered 1..."
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn s10bs_17_the_window_is_told_of_a_check_and_why_a_piece_cannot_move_at_every_level() {
    let dir = tempfile::tempdir().unwrap();
    let state = bare_app(dir.path(), fake_engine(None, "-")).await;
    // the author's screen of 2026-12-26, in an ordinary game without any help
    let his = "2n5/6kp/2N2p2/2B3p1/2K1P3/5P2/PP4PP/2r3NR w - - 2 30";
    let game = state
        .play_new(&PlayStart {
            fen: Some(his.into()),
            assist: Some("none".into()),
            ..start("white", 9)
        })
        .await
        .unwrap();
    assert_eq!(game.mode, "none");
    let check = game.check.clone().expect("a check");
    assert_eq!(
        (check.square.as_str(), check.text.as_str()),
        (
            "c4",
            "You are in check from the rook on c1. Only your king can move."
        )
    );
    // every piece of his but the king is told why; the king has its six moves
    assert_eq!(game.legal.len(), 6);
    assert!(game.legal.iter().all(|m| m.uci.starts_with("c4")));
    assert_eq!(game.stuck.len(), 10);
    let bishop = game.stuck.iter().find(|s| s.square == "c5").unwrap();
    assert!(
        bishop
            .why
            .starts_with("Your bishop on c5 cannot stop the check from the rook on c1.")
    );
    // out of check there is none, and nothing is said of his pieces while it is not his turn
    let moved = state.play_move("c4d4").await.unwrap();
    assert!(moved.check.is_none() && !moved.my_turn && moved.stuck.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn s10ax_the_engines_pace_is_off_without_a_clock_on_with_one_and_can_change_any_time() {
    let dir = tempfile::tempdir().unwrap();
    let state = bare_app(dir.path(), fake_engine(None, "-")).await;
    // Mid, no clock: off by itself
    let game = state.play_new(&start("white", 18)).await.unwrap();
    assert_eq!(game.pace, Some(false));
    // switched on in the middle of the game, and kept
    let on = state.play_set_pace(true).await.unwrap();
    assert_eq!(on.pace, Some(true));
    assert_eq!(
        state.play_state().await.unwrap().map(|g| g.pace),
        Some(Some(true))
    );
    state.play_discard().await.unwrap();
    // Mid with a clock: on by itself
    let timed = PlayStart {
        clock: Some("600+0".into()),
        ..start("white", 18)
    };
    assert_eq!(state.play_new(&timed).await.unwrap().pace, Some(true));
    // his own say beats the default
    state.play_discard().await.unwrap();
    let said = PlayStart {
        pace: Some(false),
        ..timed
    };
    assert_eq!(state.play_new(&said).await.unwrap().pace, Some(false));
    state.play_discard().await.unwrap();
    // Stockfish has no pace: nothing to switch
    let stockfish = state.play_new(&start("white", 9)).await.unwrap();
    assert_eq!(stockfish.pace, None);
    assert_eq!(code(state.play_set_pace(true).await), "pace_not_here");
    state.play_discard().await.unwrap();
    assert_eq!(code(state.play_set_pace(true).await), "no_game");
}

#[tokio::test(flavor = "multi_thread")]
async fn s10ax_the_score_against_each_opponent_follows_every_saved_game() {
    let dir = tempfile::tempdir().unwrap();
    let state = bare_app(dir.path(), fake_engine(None, "-")).await;
    let before = state.play_suggestion().await.unwrap();
    // four opponents, none played: "Not played yet" under each
    assert_eq!(
        before
            .records
            .iter()
            .map(|r| r.opponent.as_str())
            .collect::<Vec<_>>(),
        vec!["easy", "mid", "best", "stockfish"]
    );
    assert!(
        before
            .records
            .iter()
            .all(|r| r.won + r.drawn + r.lost == 0 && r.last.is_none())
    );
    // one game against Mid, resigned and saved: a loss for him
    state.play_new(&start("white", 18)).await.unwrap();
    state.play_resign().await.unwrap();
    state.play_save().await.unwrap();
    let after = state.play_suggestion().await.unwrap();
    let mid = &after.records[1];
    assert_eq!((mid.won, mid.drawn, mid.lost), (0, 0, 1));
    let last = mid.last.as_ref().expect("the last game");
    assert_eq!(
        (last.outcome.as_str(), last.label.as_str()),
        ("lost", "Mid")
    );
    assert!(last.played_at > 0);
    // nothing leaked into the others
    assert!(
        after
            .records
            .iter()
            .filter(|r| r.opponent != "mid")
            .all(|r| r.last.is_none())
    );
    // a game against Stockfish counts under Stockfish and names its rating
    state.play_new(&start("white", 9)).await.unwrap();
    state.play_resign().await.unwrap();
    state.play_save().await.unwrap();
    let both = state.play_suggestion().await.unwrap();
    let stockfish = &both.records[3];
    assert_eq!(
        (
            stockfish.lost,
            stockfish.last.as_ref().map(|l| l.label.as_str())
        ),
        (1, Some("Stockfish 1320"))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn s10k_6_the_level_suggestion_and_the_names_of_the_levels() {
    let dir = tempfile::tempdir().unwrap();
    let state = bare_app(dir.path(), fake_engine(None, "-")).await;
    let hint = state.play_suggestion().await.unwrap();
    assert_eq!(
        (
            hint.level,
            hint.label.as_str(),
            hint.rating,
            hint.next_after_wins
        ),
        (18, "Mid", None, None),
        "no games against the engine yet: Mid (Step 10aj)"
    );
    let names: Vec<(u8, &str)> = hint
        .levels
        .iter()
        .map(|l| (l.level, l.label.as_str()))
        .collect();
    assert_eq!(names.len(), 11);
    assert_eq!(
        (names[0], names[2], names[3], names[10]),
        (
            (17, "Easy"),
            (19, "Best"),
            (9, "Stockfish 1320"),
            (16, "Stockfish 3190")
        )
    );
    // no profile of his own yet: the lines say so
    assert!(
        hint.levels[0].about.starts_with("Plays like the weaker"),
        "{:?}",
        hint.levels[0]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn s10k_7_the_analysis_queue_holds_back_while_the_engine_thinks_and_goes_on_after() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("engine.log");
    let state = app_with_games(dir.path(), fake_engine(Some(&log), "0.3")).await;
    let (task, _seen) = start_worker(&state);
    wait_for(&state, 30, |s| {
        s.state == QueueState::Running && s.game_done > 0
    })
    .await;
    let guard = state.think();
    // a search that was already running may finish; then nothing new starts
    tokio::time::sleep(Duration::from_millis(900)).await;
    let held = goes(&log);
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert_eq!(
        goes(&log),
        held,
        "no new search starts while the engine is thinking for his game"
    );
    // it is not "paused by you"
    let status = state.queue_status().await.unwrap();
    assert_ne!(status.state, QueueState::Paused, "{status:?}");
    drop(guard);
    let started = Instant::now();
    while goes(&log) == held && started.elapsed() < Duration::from_secs(10) {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(
        goes(&log) > held,
        "the queue went on when the engine was free"
    );
    task.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn s10k_8_engine_games_are_their_own_view_in_the_search_and_never_in_my_games() {
    let dir = tempfile::tempdir().unwrap();
    let state = app_with_games(dir.path(), fake_engine(None, "-")).await;
    let page = || GamePage {
        offset: 0,
        limit: 50,
    };
    let mine = state
        .search_games("", page(), 0, "newest")
        .await
        .unwrap()
        .total;
    assert!(mine > 0);
    for _ in 0..2 {
        state.play_new(&from_ruy("black", 9)).await.unwrap();
        state.play_resign().await.unwrap();
        state.play_save().await.unwrap();
    }
    assert_eq!(
        state
            .search_games("", page(), 0, "newest")
            .await
            .unwrap()
            .total,
        mine,
        "My games did not change"
    );
    for words in ["engine games", "vs engine", "engine"] {
        let found = state
            .search_games(words, page(), 0, "newest")
            .await
            .unwrap();
        assert_eq!((found.total, found.view.as_str()), (2, "engine"), "{words}");
        assert!(found.cards.iter().all(|c| c.engine && !c.study));
        assert!(
            found.not_understood.is_empty(),
            "{words}: {:?}",
            found.not_understood
        );
    }
    // a word that filters works inside the view: both were lost by resignation
    assert_eq!(
        state
            .search_games("engine games lost", page(), 0, "newest")
            .await
            .unwrap()
            .total,
        2
    );
    assert_eq!(
        state
            .search_games("engine games won", page(), 0, "newest")
            .await
            .unwrap()
            .total,
        0
    );
    // the study view is still its own, and does not show them
    assert_eq!(
        state
            .search_games("study games", page(), 0, "newest")
            .await
            .unwrap()
            .total,
        0
    );
}

/// Step 10k, on a copy of the real data: the migration runs, two engine games are played and saved,
/// and Progress, Openings, puzzles and My games are the same before and after. `make check-live`
/// runs it with `COACH_REAL_COPY=target/real-db-10k` (a copy; never the real folder).
#[tokio::test(flavor = "multi_thread")]
#[ignore = "live: needs a copy of the real data folder in COACH_REAL_COPY"]
async fn s10k_9_saving_engine_games_on_a_copy_of_the_real_data_changes_none_of_his_numbers() {
    let dir =
        PathBuf::from(std::env::var("COACH_REAL_COPY").expect("set COACH_REAL_COPY to a copy"));
    assert!(
        dir.join("coach.db").exists(),
        "{} has no coach.db",
        dir.display()
    );
    assert!(
        dir.to_string_lossy().contains("target"),
        "this test only runs on a copy under target/"
    );
    let state = bare_app(&dir, fake_engine(None, "-")).await;
    let page = || GamePage {
        offset: 0,
        limit: 500,
    };
    let before = numbers(&state).await;
    let games = state.list_games(page()).await.unwrap().total;
    let openings = state.openings_report().await.unwrap().len();
    let puzzles = state.list_puzzles().await.unwrap().puzzles.len();
    eprintln!("before: {games} games, {openings} openings rows, {puzzles} puzzles");
    for _ in 0..2 {
        state.play_new(&from_ruy("black", 9)).await.unwrap();
        state.play_resign().await.unwrap();
        state.play_save().await.unwrap();
    }
    assert_eq!(
        numbers(&state).await,
        before,
        "Progress, Openings, puzzles and My games are byte for byte the same"
    );
    let engine = state
        .search_games(
            "engine games",
            coach_api::GamePage {
                offset: 0,
                limit: 10,
            },
            0,
            "newest",
        )
        .await
        .unwrap()
        .total;
    eprintln!(
        "after: {games} games, {openings} openings rows, {puzzles} puzzles, {engine} engine games"
    );
    assert_eq!(engine, 2);
    assert_eq!(state.list_games(page()).await.unwrap().total, games);
}

/// Step 10k, with the real Stockfish: a game played against Level 1 and saved is analysed by the
/// queue like any other game. `make check-live` runs it (needs `make stockfish`).
#[tokio::test(flavor = "multi_thread")]
#[ignore = "live: needs the real Stockfish: run `make stockfish`, then `make check-live`"]
async fn s10k_10_a_saved_engine_game_is_analysed_by_the_real_queue() {
    let dir = tempfile::tempdir().unwrap();
    let mut real = StockfishConfig::new(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../vendor/stockfish"),
    );
    real.pool_size = 2;
    let state = bare_app(dir.path(), real).await;
    state.play_new(&start("white", 9)).await.unwrap();
    for _ in 0..4 {
        let legal = state.play_state().await.unwrap().unwrap().legal;
        let pick = legal.first().unwrap().uci.clone();
        state.play_move(&pick).await.unwrap();
    }
    state.play_resign().await.unwrap();
    let id = state.play_save().await.unwrap();
    assert!(!state.review_game(id).await.unwrap().analysed);
    let (task, _seen) = start_worker(&state);
    let started = Instant::now();
    while !state.review_game(id).await.unwrap().analysed
        && started.elapsed() < Duration::from_secs(120)
    {
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    let review = state.review_game(id).await.unwrap();
    assert!(review.analysed, "the queue analysed the saved engine game");
    assert_eq!(review.moves.len(), 8);
    assert!(review.moves.iter().all(|m| m.grade.is_some()));
    task.abort();
}

// ---- Step 10ag: board feel ----

#[tokio::test(flavor = "multi_thread")]
async fn s10ag_7_every_move_of_the_live_game_carries_the_position_after_it() {
    let dir = tempfile::tempdir().unwrap();
    let state = bare_app(dir.path(), fake_engine(None, "-")).await;
    // as Black from the Ruy Lopez position: the engine moves first, then he does
    state.play_new(&from_ruy("black", 9)).await.unwrap();
    let game = state.play_move("a7a6").await.unwrap();
    assert_eq!(game.moves.len(), 2);
    assert_eq!(
        game.moves[0].fen_after,
        "r1bqkbnr/pppp1ppp/2n5/1B2p3/4P3/5N2/PPPP1PPP/RNBQK2R b KQkq - 3 3"
    );
    // the last move's position is the position of the game, and the start is the position before the first
    assert_eq!(game.moves[1].fen_after, game.fen);
    assert_eq!(game.start_fen, RUY);
}

// ---- Step 10af: assist levels and the one guard ----

fn assisted(color: &str, assist: &str, custom: &[&str]) -> PlayStart {
    PlayStart {
        assist: Some(assist.into()),
        custom: custom.iter().map(|h| (*h).to_owned()).collect(),
        ..from_ruy(color, 9)
    }
}

/// The code of a refusal, or "ok".
fn code<T>(result: Result<T, coach_api::ApiError>) -> String {
    result.map_or_else(|e| e.code, |_| "ok".to_owned())
}

/// Every helper command, in the table's order; the position helpers asked about `fen`.
async fn helper_codes(state: &AppState, fen: &str) -> [(&'static str, String); 7] {
    [
        ("move_map", code(state.move_map(fen, None).await)),
        ("open_explore", code(state.explore_label(&[], fen).await)),
        ("play_hint", code(state.play_hint().await)),
        ("play_threats", code(state.play_threats().await)),
        ("play_undo", code(state.play_undo().await)),
        ("play_card", code(state.play_card().await)),
        (
            "square_control",
            code(state.square_control(fen, "white").await),
        ),
    ]
}

#[tokio::test(flavor = "multi_thread")]
async fn s10af_13_each_level_refuses_what_it_leaves_out_until_the_game_ends() {
    // (level, ticks, allowed): move_map and Explore share the map helper
    let table: [(&str, &[&str], [bool; 7]); 6] = [
        ("full", &[], [true, true, true, true, true, true, true]),
        ("coach", &[], [false, false, false, true, true, true, true]),
        (
            "light",
            &[],
            [false, false, false, false, false, true, false],
        ),
        (
            "none",
            &[],
            [false, false, false, false, false, false, false],
        ),
        (
            "custom",
            &["hint", "map"],
            [true, true, true, false, false, false, false],
        ),
        (
            "custom",
            &["control"],
            [false, false, false, false, false, false, true],
        ),
    ];
    for (level, ticks, allowed) in table {
        let dir = tempfile::tempdir().unwrap();
        let state = bare_app(dir.path(), fake_engine(None, "-")).await;
        state
            .play_new(&assisted("white", level, ticks))
            .await
            .unwrap();
        // on his turn the hint answers exactly where the level has it
        let hint = code(state.play_hint().await);
        assert_eq!(
            hint,
            if allowed[2] { "ok" } else { "helper_off" },
            "{level}"
        );
        // his move, so there is something to take back and a card to work out
        let fen = state.play_move("f1b5").await.unwrap().fen;
        // the engine's turn now: the hint is refused for that, never for the level, where allowed;
        // the position helpers are asked about the live position (Step 10ak)
        let live = helper_codes(&state, &fen).await;
        let row: Vec<String> = live.iter().map(|(n, c)| format!("{n}={c}")).collect();
        println!("{level} (live): {}", row.join(", "));
        for ((name, got), may) in live.iter().zip(allowed) {
            assert_eq!(got != "helper_off", may, "{level} {name}: {got}");
        }
        let map = &live[0].1;
        assert_eq!(
            map == "ok",
            allowed[0],
            "{level}: the map answers where it is on"
        );
        assert_eq!(
            live[4].1 == "ok",
            allowed[4],
            "{level}: Undo works where it is on"
        );
        assert_eq!(
            live[5].1 == "ok",
            allowed[5],
            "{level}: the card works where it is on"
        );
        assert_eq!(live[6].1 == "ok", allowed[6], "{level}: Square control");
        // the lock lifts when the game ends, for every command
        state.play_resign().await.unwrap();
        let over = helper_codes(&state, &fen).await;
        let row: Vec<String> = over.iter().map(|(n, c)| format!("{n}={c}")).collect();
        println!("{level} (over): {}", row.join(", "));
        for (name, got) in &over {
            assert_ne!(got, "helper_off", "{level} {name} after the end");
        }
        assert_eq!(over[0].1, "ok", "{level}: the map after the end");
        assert_eq!(over[4].1, "game_over", "a finished game is not reopened");
        // with no live game nothing is locked
        state.play_discard().await.unwrap();
        assert_eq!(code(state.move_map(RUY, None).await), "ok");
        assert_eq!(code(state.explore_label(&[], RUY).await), "ok");
    }
}

// ---- Step 10ak: the lock follows the position ----

const START: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

/// A None game from the Ruy Lopez position on a clock, one move played, then paused.
async fn none_game_paused(state: &AppState) -> String {
    state
        .play_new(&PlayStart {
            clock: Some("600+0".into()),
            ..assisted("white", "none", &[])
        })
        .await
        .unwrap();
    state.play_move("f1b5").await.unwrap();
    state.play_pause().await.unwrap().fen
}

#[tokio::test(flavor = "multi_thread")]
async fn s10ak_23_with_a_none_game_live_and_paused_other_positions_keep_their_helpers() {
    let dir = tempfile::tempdir().unwrap();
    let state = bare_app(dir.path(), fake_engine(None, "-")).await;
    let live = none_game_paused(&state).await;
    assert_ne!(live, START);
    // a review of another game: the map, Square control and Explore all answer
    assert_eq!(code(state.move_map(START, None).await), "ok");
    assert_eq!(code(state.square_control(START, "white").await), "ok");
    assert_eq!(code(state.explore_label(&[], START).await), "ok");
    // the helpers of the live game itself are still refused
    assert_eq!(code(state.play_hint().await), "helper_off");
    assert_eq!(code(state.play_card().await), "helper_off");
}

#[tokio::test(flavor = "multi_thread")]
async fn s10ak_24_the_live_position_is_refused_whatever_its_move_counters() {
    let dir = tempfile::tempdir().unwrap();
    let state = bare_app(dir.path(), fake_engine(None, "-")).await;
    let live = none_game_paused(&state).await;
    assert_eq!(code(state.move_map(&live, None).await), "helper_off");
    assert_eq!(
        code(state.square_control(&live, "white").await),
        "helper_off"
    );
    assert_eq!(code(state.explore_label(&[], &live).await), "helper_off");
    // the same position reached with other counters (an Explore line, another review) too
    let mut fields: Vec<&str> = live.split(' ').collect();
    fields[4] = "17";
    fields[5] = "40";
    let counted = fields.join(" ");
    assert_eq!(code(state.move_map(&counted, None).await), "helper_off");
    assert_eq!(
        code(state.square_control(&counted, "black").await),
        "helper_off"
    );
    assert_eq!(code(state.explore_label(&[], &counted).await), "helper_off");
}

#[tokio::test(flavor = "multi_thread")]
async fn s10ak_25_after_the_game_ends_everything_answers() {
    let dir = tempfile::tempdir().unwrap();
    let state = bare_app(dir.path(), fake_engine(None, "-")).await;
    let live = none_game_paused(&state).await;
    state.play_resume().await.unwrap();
    state.play_resign().await.unwrap();
    for (name, got) in helper_codes(&state, &live).await {
        assert_ne!(got, "helper_off", "{name} after the end");
    }
    assert_eq!(code(state.move_map(&live, None).await), "ok");
}

#[tokio::test(flavor = "multi_thread")]
async fn s10ak_26_the_refusal_names_the_game_in_progress() {
    let dir = tempfile::tempdir().unwrap();
    let state = bare_app(dir.path(), fake_engine(None, "-")).await;
    let live = none_game_paused(&state).await;
    for refused in [
        state.move_map(&live, None).await.map(|_| ()),
        state.square_control(&live, "white").await.map(|_| ()),
        state.explore_label(&[], &live).await.map(|_| ()),
    ] {
        let e = refused.unwrap_err();
        assert_eq!(e.code, "helper_off");
        assert_eq!(
            e.message,
            "This is the position of your game in progress in Play (level None)."
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn s10af_14_the_eval_and_the_card_come_only_with_a_level_that_has_them() {
    for (level, eval, card) in [
        ("full", true, true),
        ("light", false, true),
        ("none", false, false),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let state = bare_app(dir.path(), fake_engine(None, "-")).await;
        state
            .play_new(&assisted("white", level, &[]))
            .await
            .unwrap();
        let moved = state.play_move("f1b5").await.unwrap();
        assert_eq!((moved.eval, moved.card), (None, None), "not worked out yet");
        let worked = state.play_card().await;
        if !card && !eval {
            assert_eq!(code(worked), "helper_off");
        } else {
            let got = worked.unwrap();
            assert_eq!(got.eval.is_some(), eval, "{level}");
            let found = got.card.expect("his last move has a card");
            assert_eq!((found.san.as_str(), found.number.as_str()), ("Bb5", "3."));
            assert!(!found.words.is_empty());
        }
        let after = state.play_state().await.unwrap().unwrap();
        assert_eq!(
            (after.eval.is_some(), after.card.is_some()),
            (eval, card),
            "{level}"
        );
        assert_eq!(after.mode, level);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn s10af_15_the_level_is_fixed_at_his_first_move_and_the_last_choice_is_remembered() {
    let dir = tempfile::tempdir().unwrap();
    let state = bare_app(dir.path(), fake_engine(None, "-")).await;
    assert_eq!(
        state.play_suggestion().await.unwrap().assist,
        "full",
        "the first time"
    );
    let game = state
        .play_new(&assisted("white", "custom", &["undo", "card"]))
        .await
        .unwrap();
    assert!(game.level_open && !game.can_undo);
    assert_eq!(game.helpers, vec!["card", "undo"]);
    let changed = state.play_set_assist("light", &[]).await.unwrap();
    assert_eq!(
        (changed.mode.as_str(), changed.helpers.clone()),
        ("light", vec!["card".to_owned()])
    );
    state.play_set_assist("coach", &[]).await.unwrap();
    let moved = state.play_move("f1b5").await.unwrap();
    assert!(!moved.level_open && moved.can_undo);
    for level in ["full", "none"] {
        assert_eq!(code(state.play_set_assist(level, &[]).await), "level_fixed");
    }
    assert_eq!(
        code(state.play_set_assist("wizard", &[]).await),
        "bad_assist"
    );
    state.play_resign().await.unwrap();
    state.play_discard().await.unwrap();
    let next = state.play_suggestion().await.unwrap();
    assert_eq!(
        (next.assist.as_str(), next.custom),
        ("custom", vec!["card".to_owned(), "undo".to_owned()])
    );
    // a start that names no level takes the last one
    let again = state.play_new(&from_ruy("white", 9)).await.unwrap();
    assert_eq!(again.mode, "custom");
    let bad = assisted("white", "custom", &["clock"]);
    state.play_resign().await.unwrap();
    state.play_discard().await.unwrap();
    assert_eq!(code(state.play_new(&bad).await), "bad_helper");
}

#[tokio::test(flavor = "multi_thread")]
async fn s10af_16_undo_goes_back_before_his_move_and_stops_a_reply_being_worked_out() {
    let dir = tempfile::tempdir().unwrap();
    // the engine takes two seconds to answer
    let state = bare_app(dir.path(), fake_engine(None, "2")).await;
    let game = state
        .play_new(&assisted("white", "full", &[]))
        .await
        .unwrap();
    assert_eq!(code(state.play_undo().await), "nothing_to_undo");
    let thinking = {
        let state = state.clone();
        tokio::spawn(async move { state.play_move("f1b5").await })
    };
    // wait until his move is in the game: the engine is thinking and the game is not locked
    loop {
        if state.play_state().await.unwrap().unwrap().moves.len() == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let asked = std::time::Instant::now();
    let undone = state.play_undo().await.unwrap();
    assert!(
        asked.elapsed() < Duration::from_millis(1500),
        "Undo does not wait for the engine"
    );
    assert_eq!(
        (undone.moves.len(), undone.fen.as_str(), undone.undos),
        (0, RUY, 1)
    );
    assert!(undone.my_turn);
    let answered = tokio::time::timeout(Duration::from_secs(5), thinking)
        .await
        .expect("the stopped move returns")
        .unwrap()
        .unwrap();
    assert_eq!(
        answered.moves.len(),
        0,
        "only his move was taken back, no reply was added"
    );
    assert_eq!(answered.problem, None);
    assert_eq!(answered.fen, game.fen);
    // Resign also stops a reply
    let thinking = {
        let state = state.clone();
        tokio::spawn(async move { state.play_move("f1b5").await })
    };
    loop {
        if state.play_state().await.unwrap().unwrap().moves.len() == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    state.play_resign().await.unwrap();
    let ended = thinking.await.unwrap().unwrap();
    assert_eq!((ended.moves.len(), ended.ended.is_some()), (1, true));
}

#[tokio::test(flavor = "multi_thread")]
async fn s10af_17_a_hint_names_a_legal_move_in_two_clicks_and_is_saved_with_the_game() {
    let dir = tempfile::tempdir().unwrap();
    let state = bare_app(dir.path(), fake_engine(None, "-")).await;
    state
        .play_new(&assisted("white", "full", &[]))
        .await
        .unwrap();
    let first = state.play_hint().await.unwrap();
    assert_eq!(
        (first.from.as_str(), first.to, first.hints),
        ("f1", None, 1)
    );
    let second = state.play_hint().await.unwrap();
    assert_eq!(
        (second.from.as_str(), second.to.as_deref(), second.hints),
        ("f1", Some("b5"), 1)
    );
    let legal = state.play_state().await.unwrap().unwrap().legal;
    assert!(legal.iter().any(|m| m.uci == "f1b5"));
    state.play_move("f1b5").await.unwrap();
    assert_eq!(code(state.play_hint().await), "not_your_turn");
    state.play_undo().await.unwrap();
    state.play_resign().await.unwrap();
    let id = state.play_save().await.unwrap();
    let kept = state
        .engine_game_info(id)
        .await
        .unwrap()
        .expect("the extras");
    assert_eq!((kept.hints, kept.undos, kept.mode.as_str()), (1, 1, "full"));
}

/// A fake engine that answers each position with its own lines: `(fen, engine info lines)`.
fn answering_engine(dir: &Path, answers: &[(&str, &str)]) -> StockfishConfig {
    let map = dir.join("answers.tsv");
    let text: String = answers
        .iter()
        .map(|(fen, line)| {
            format!(
                "{fen}\t{line};bestmove {}\n",
                line.rsplit(' ').next().unwrap()
            )
        })
        .collect();
    std::fs::write(&map, text).unwrap();
    let mut cfg = fake_engine(None, "-");
    cfg.args[1] = format!("map:{}", map.display()).into();
    cfg
}

#[tokio::test(flavor = "multi_thread")]
async fn s10al_15_a_quiet_position_shows_no_threat_and_a_winning_capture_is_drawn() {
    let dir = tempfile::tempdir().unwrap();
    // him: Black, to move. Handed the move, White's best is a developing move in the first game
    // and takes an undefended knight in the second.
    let quiet = RUY.replace(" w ", " b ");
    let hanging = "r1bqkbnr/pppp1ppp/8/8/3nP3/5N2/PPPP1PPP/RNBQKB1R b KQkq - 2 3";
    let engine = answering_engine(
        dir.path(),
        &[
            (&quiet, "info depth 12 score cp -30 pv a7a6"),
            (RUY, "info depth 12 score cp 40 pv f1b5"),
            (hanging, "info depth 12 score cp -20 pv d4f3"),
            (
                &hanging.replace(" b ", " w "),
                "info depth 12 score cp 350 pv f3d4",
            ),
        ],
    );
    let state = bare_app(dir.path(), engine).await;
    let from = |fen: &str| PlayStart {
        fen: Some(fen.to_owned()),
        ..assisted("black", "coach", &[])
    };
    state.play_new(&from(&quiet)).await.unwrap();
    assert_eq!(
        state.play_threats().await.unwrap(),
        None,
        "No threat right now"
    );
    state.play_resign().await.unwrap();
    state.play_discard().await.unwrap();
    state.play_new(&from(hanging)).await.unwrap();
    let threat = state
        .play_threats()
        .await
        .unwrap()
        .expect("the knight can be taken");
    assert_eq!((threat.from.as_str(), threat.to.as_str()), ("f3", "d4"));
    state.play_resign().await.unwrap();
    state.play_discard().await.unwrap();
    // in check there are no threats to show
    let checked = PlayStart {
        fen: Some("rnbqkbnr/ppp2ppp/8/1B1pp3/4P3/8/PPPP1PPP/RNBQK1NR b KQkq - 1 3".into()),
        ..assisted("black", "full", &[])
    };
    let game = state.play_new(&checked).await.unwrap();
    assert!(game.in_check);
    assert_eq!(code(state.play_threats().await), "in_check");
}

#[tokio::test(flavor = "multi_thread")]
async fn s10ah_8_the_layer_answers_with_no_engine_and_refuses_a_bad_side_or_position() {
    let dir = tempfile::tempdir().unwrap();
    // an engine that cannot start: the layer never asks it
    let state = bare_app(dir.path(), fake_engine_mode(None, "-", "die")).await;
    let layer = state.square_control(RUY, "black").await.unwrap();
    assert_eq!(layer.squares.len(), 64);
    assert!(layer.moves.iter().any(|m| m.uci == "f1b5"));
    assert_eq!(code(state.square_control(RUY, "both").await), "bad_color");
    assert_eq!(
        code(state.square_control("nonsense", "white").await),
        "bad_position"
    );
}

/// His pieces minus the opponent's (pawn 1, knight and bishop 3, rook 5, queen 9).
fn balance(fen: &str, white: bool) -> i32 {
    let board = fen.split(' ').next().unwrap_or_default();
    let total: i32 = board
        .chars()
        .map(|c| {
            let value = match c.to_ascii_lowercase() {
                'p' => 1,
                'n' | 'b' => 3,
                'r' => 5,
                'q' => 9,
                _ => 0,
            };
            if c.is_ascii_uppercase() {
                value
            } else {
                -value
            }
        })
        .sum();
    if white { total } else { -total }
}

/// Step 10ah, on a copy of the real data with the real Stockfish: ten positions from his own games
/// where a piece of his hangs on his turn. The layer rings it, answers in under 50 ms, and every
/// fix is checked against the engine's line after it (six moves) and the move map's grade.
/// `COACH_REAL_COPY=target/real-db-10ah cargo test -p coach-desktop s10ah_19 -- --ignored --nocapture`
#[tokio::test(flavor = "multi_thread")]
#[ignore = "live: needs the real Stockfish and a copy of the real data folder in COACH_REAL_COPY"]
async fn s10ah_19_on_ten_real_positions_the_layer_rings_the_piece_and_its_fixes_are_checked() {
    use coach_core::model::{Fen, Limits, Strength};
    use coach_core::ports::Engine;
    let dir =
        PathBuf::from(std::env::var("COACH_REAL_COPY").expect("set COACH_REAL_COPY to a copy"));
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(dir);
    assert!(
        dir.join("coach.db").exists(),
        "{} has no coach.db",
        dir.display()
    );
    assert!(
        dir.to_string_lossy().contains("target"),
        "this test only runs on a copy under target/"
    );
    let mut real = StockfishConfig::new(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../vendor/stockfish"),
    );
    real.pool_size = 4;
    let engine = coach_adapters::stockfish::StockfishEngine::new(real.clone());
    let state = bare_app(&dir, real).await;
    let games = state
        .list_games(GamePage {
            offset: 0,
            limit: 100,
        })
        .await
        .unwrap()
        .games;
    let (mut positions, mut fixes, mut kept, mut slowest) = (0, 0, 0, Duration::ZERO);
    let mut failures: Vec<String> = Vec::new();
    for game in games {
        if positions == 10 {
            break;
        }
        let review = state.review_game(game.id).await.unwrap();
        let Some(side) = review.game.my_color.clone() else {
            continue;
        };
        let white = side == "white";
        // from move 10, so the ten positions are middlegames, one a game
        for mv in review.moves.iter().filter(|m| m.mine && m.number >= 10) {
            let started = Instant::now();
            let layer = state.square_control(&mv.fen_before, &side).await.unwrap();
            slowest = slowest.max(started.elapsed());
            if layer.threatened.is_empty() || layer.fixes.is_empty() {
                continue;
            }
            positions += 1;
            let map = state.move_map(&mv.fen_before, None).await.unwrap();
            let hanging: Vec<String> = layer
                .threatened
                .iter()
                .map(|t| format!("{} {}", t.piece, t.square))
                .collect();
            println!(
                "| {positions} | game {} move {}{} | {} | {} fixes |",
                game.id,
                mv.number,
                if white { "" } else { "..." },
                hanging.join(", "),
                layer.fixes.len()
            );
            let before = balance(&mv.fen_before, white);
            for fix in &layer.fixes {
                fixes += 1;
                let mut at = Fen(mv.fen_before.clone())
                    .after_uci(&fix.uci)
                    .expect("a fix is a legal move");
                let line = engine
                    .analyse(
                        &at,
                        Limits {
                            depth: 12,
                            multipv: 1,
                            strength: Strength::Full,
                            nodes: None,
                        },
                    )
                    .await
                    .ok()
                    .and_then(|a| a.lines.into_iter().next())
                    .map(|l| l.pv)
                    .unwrap_or_default();
                // six half-moves, then on to the end of a pair so an exchange is not cut in half
                for uci in line.iter().take(6) {
                    match at.after_uci(uci) {
                        Some(next) => at = next,
                        None => break,
                    }
                }
                let after = balance(&at.0, white);
                let scored = map.moves.iter().find(|m| m.uci == fix.uci);
                let grade = scored.map(|m| format!("{:?}", m.grade)).unwrap_or_default();
                if after >= before {
                    kept += 1;
                } else {
                    failures.push(format!(
                        "position {positions} {} ({}): material {before} -> {after}, map {grade}, line {}",
                        fix.uci,
                        fix.words,
                        line.iter().take(6).cloned().collect::<Vec<_>>().join(" ")
                    ));
                }
            }
            break;
        }
    }
    println!(
        "positions {positions}, fixes {fixes}, material kept in the engine line {kept}, slowest layer {} ms",
        slowest.as_millis()
    );
    for f in &failures {
        println!("lost: {f}");
    }
    assert_eq!(positions, 10, "ten positions were found");
    assert!(
        slowest < Duration::from_millis(50),
        "the layer answers in under 50 ms"
    );
}

// ---- Step 10ad: the clock ----

fn timed(color: &str, clock: &str) -> PlayStart {
    PlayStart {
        clock: Some(clock.into()),
        ..from_ruy(color, 9)
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn s10ad_12_the_default_is_30_minutes_and_the_last_control_is_remembered() {
    let dir = tempfile::tempdir().unwrap();
    let state = bare_app(dir.path(), fake_engine(None, "-")).await;
    assert_eq!(state.play_suggestion().await.unwrap().clock, "1800+0");
    let first = state
        .play_new(&PlayStart {
            clock: None,
            ..from_ruy("white", 9)
        })
        .await
        .unwrap();
    let clock = first.clock.expect("timed");
    assert_eq!(
        (
            clock.control.as_str(),
            clock.running.as_deref(),
            clock.paused
        ),
        ("1800+0", Some("white"), false)
    );
    assert!(clock.white_ms <= 1_800_000 && clock.white_ms > 1_790_000);
    state.play_resign().await.unwrap();
    state.play_discard().await.unwrap();
    state.play_new(&timed("white", "180+2")).await.unwrap();
    state.play_resign().await.unwrap();
    state.play_discard().await.unwrap();
    assert_eq!(state.play_suggestion().await.unwrap().clock, "180+2");
    for bad in ["59+0", "10801+0", "600+61", "600", "x+1", ""] {
        assert_eq!(
            code(state.play_new(&timed("white", bad)).await),
            "bad_clock",
            "{bad}"
        );
    }
    for good in ["60+0", "10800+60", "unlimited"] {
        state.play_new(&timed("white", good)).await.unwrap();
        state.play_resign().await.unwrap();
        state.play_discard().await.unwrap();
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn s10ad_13_a_reply_is_shown_no_sooner_than_half_a_second_and_charged_to_the_engine() {
    let dir = tempfile::tempdir().unwrap();
    let state = bare_app(dir.path(), fake_engine(None, "-")).await;
    // as Black from the Ruy position: the engine (recorded f1b5) moves first
    let started = Instant::now();
    let game = state.play_new(&timed("black", "600+5")).await.unwrap();
    assert!(
        started.elapsed() >= Duration::from_millis(500),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(game.moves.len(), 1);
    let clock = game.clock.expect("timed");
    // White (the engine) got its 5 seconds back and lost only its thinking; Black's runs now
    assert!(clock.white_ms > 604_000, "{}", clock.white_ms);
    assert_eq!(clock.black_ms, 600_000);
    assert_eq!(clock.running.as_deref(), Some("black"));
}

#[tokio::test(flavor = "multi_thread")]
async fn s10ad_14_running_out_of_time_loses_and_the_saved_game_has_both_clocks() {
    let dir = tempfile::tempdir().unwrap();
    let state = bare_app(dir.path(), fake_engine(None, "-")).await;
    state.play_new(&timed("white", "60+0")).await.unwrap();
    state.skip_game_time(5_000);
    // his move; the recorded engine answer is not legal here, so the engine keeps the turn
    state.play_move("f1b5").await.unwrap();
    state.play_resign().await.unwrap();
    let id = state.play_save().await.unwrap();
    let saved = state.review_game(id).await.unwrap();
    assert_eq!(saved.game.time_control, "60+0");
    let left = saved.moves[0].clock_ms.expect("a clock on his move");
    assert!((54_000..=55_000).contains(&left), "{left}");
    // a flag: nobody moves, the time passes, the next look ends the game
    state.play_new(&timed("white", "60+0")).await.unwrap();
    state.skip_game_time(61_000);
    assert_eq!(code(state.play_move("f1b5").await), "game_over");
    let over = state.play_state().await.unwrap().unwrap();
    let end = over.ended.expect("over by time");
    assert_eq!(
        (end.by.as_str(), end.result.as_str(), end.you.as_str()),
        ("Time", "0-1", "lost")
    );
    assert_eq!(over.clock.as_ref().map(|c| c.white_ms), Some(0));
    assert_eq!(over.clock.and_then(|c| c.running), None);
    state.play_save().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn s10ad_15_pause_stops_the_clocks_and_a_restart_leaves_the_game_paused_with_its_times() {
    let dir = tempfile::tempdir().unwrap();
    let state = bare_app(dir.path(), fake_engine(None, "-")).await;
    state.play_new(&timed("white", "600+0")).await.unwrap();
    state.skip_game_time(10_000);
    let paused = state.play_pause().await.unwrap();
    let held = paused.clock.expect("timed");
    assert!(held.paused && held.running.is_none() && held.white_ms <= 590_000);
    state.skip_game_time(3_600_000);
    assert_eq!(code(state.play_move("f1b5").await), "paused");
    assert_eq!(
        state
            .play_state()
            .await
            .unwrap()
            .unwrap()
            .clock
            .map(|c| c.white_ms),
        Some(held.white_ms),
        "an hour of pause costs nothing"
    );
    let on = state.play_resume().await.unwrap();
    assert!(!on.clock.expect("timed").paused);
    state.skip_game_time(2_000);
    // closing saves the times; the next run starts paused from them
    let before = state.play_state().await.unwrap().unwrap().clock.unwrap();
    drop(state);
    let again = bare_app(dir.path(), fake_engine(None, "-")).await;
    let back = again.play_state().await.unwrap().unwrap().clock.unwrap();
    assert!(back.paused);
    assert_eq!(back.white_ms, before.white_ms);
    assert!(back.white_ms <= 588_000);
    again.play_resume().await.unwrap();
    again.play_resign().await.unwrap();
    assert_eq!(code(again.play_pause().await), "game_over");
    again.play_discard().await.unwrap();
    again.play_new(&timed("white", "unlimited")).await.unwrap();
    assert_eq!(code(again.play_pause().await), "untimed");
}

/// Step 10ad, with the real Stockfish: how long each level takes to answer, on three positions
/// (Step 10aj: Easy, Mid and Best search every legal move, Stockfish's levels once).
/// `cargo test -p coach-desktop s10ad_24 -- --ignored --nocapture`
#[tokio::test(flavor = "multi_thread")]
#[ignore = "live: needs the real Stockfish: run `make stockfish`"]
async fn s10ad_24_no_level_takes_a_tenth_of_a_one_minute_clock_to_answer() {
    use coach_core::levels::{self, SplitMix64};
    use coach_core::model::Fen;
    let mut real = StockfishConfig::new(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../vendor/stockfish"),
    );
    real.pool_size = 2;
    let engine = coach_adapters::stockfish::StockfishEngine::new(real);
    let profile = coach_core::human::default_profile().unwrap();
    // the start, an open middlegame and a rook endgame
    let positions = [
        coach_core::model::START_FEN,
        "r1bq1rk1/pp2bppp/2n2n2/3p4/3P4/2NB1N2/PP3PPP/R1BQ1RK1 w - - 0 10",
        "8/5pk1/6p1/8/3R4/6P1/r4PK1/8 w - - 0 40",
    ];
    println!("| Level | mean ms | slowest ms |");
    let mut worst = 0;
    for level in levels::OFFERED {
        let mut times = Vec::new();
        for (i, fen) in positions.iter().enumerate() {
            let mut rng = SplitMix64::new(i as u64 + 1);
            let started = Instant::now();
            let fen = Fen((*fen).to_owned());
            levels::play_move_after(
                &engine,
                std::slice::from_ref(&fen),
                &[],
                level,
                profile,
                true,
                &mut rng,
            )
            .await
            .unwrap()
            .unwrap();
            times.push(started.elapsed().as_millis());
        }
        let slowest = times.iter().copied().max().unwrap_or(0);
        worst = worst.max(slowest);
        println!(
            "| {} | {} | {slowest} |",
            levels::label(level),
            times.iter().sum::<u128>() / times.len() as u128
        );
    }
    println!("slowest reply of all: {worst} ms (limit 6000 ms, a tenth of a 1+0 clock)");
    assert!(worst < 6_000, "{worst} ms");
}

#[tokio::test(flavor = "multi_thread")]
async fn s10ad_25_looking_at_a_timed_game_while_the_engine_thinks_keeps_its_reply() {
    let dir = tempfile::tempdir().unwrap();
    // the engine takes a second to answer
    let state = bare_app(dir.path(), fake_engine(None, "1")).await;
    // as Black, to move: after a7a6 the recorded answer Bb5 is legal for the engine
    let start = PlayStart {
        fen: Some(RUY.replace(" w ", " b ")),
        ..timed("black", "600+0")
    };
    state.play_new(&start).await.unwrap();
    let thinking = {
        let state = state.clone();
        tokio::spawn(async move { state.play_move("a7a6").await })
    };
    // the screen is opened again and again while the engine thinks
    while !thinking.is_finished() {
        state.play_state().await.unwrap();
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let answered = thinking.await.unwrap().unwrap();
    assert_eq!(answered.moves.len(), 2, "{answered:?}");
    assert!(answered.my_turn && answered.problem.is_none());
    let now = state.play_state().await.unwrap().unwrap();
    assert_eq!(now.moves.len(), 2);
    assert_eq!(now.clock.and_then(|c| c.running).as_deref(), Some("black"));
}

#[tokio::test(flavor = "multi_thread")]
async fn s10ad_26_the_clocks_are_saved_every_few_seconds_so_any_close_keeps_them() {
    let dir = tempfile::tempdir().unwrap();
    let state = bare_app(dir.path(), fake_engine(None, "-")).await;
    state.play_new(&timed("white", "600+0")).await.unwrap();
    state.skip_game_time(40_000);
    // the app's beat; nothing else looks at the game, and it is closed without a word
    state.save_clocks().await.unwrap();
    drop(state);
    let again = bare_app(dir.path(), fake_engine(None, "-")).await;
    let back = again.play_state().await.unwrap().unwrap().clock.unwrap();
    assert!(back.paused);
    assert!(
        back.white_ms <= 560_000 && back.white_ms > 550_000,
        "{}",
        back.white_ms
    );
    // with no running clock the beat does nothing
    again.save_clocks().await.unwrap();
}

// ---- Step 10ae: book practice ----

/// The Scandinavian Defense line's id (its moves): Step 10ak picks lines by id, not by name.
const SCANDINAVIAN: &str = "e2e4 d7d5";

fn practise(color: &str, assist: &str, line: &str) -> PlayStart {
    PlayStart {
        book_line: Some(line.into()),
        assist: Some(assist.into()),
        ..start(color, 9)
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn s10ax_the_book_card_has_the_whole_line_and_where_the_game_is_in_it() {
    let dir = tempfile::tempdir().unwrap();
    let state = bare_app(dir.path(), fake_engine(None, "-")).await;
    // as Black in the Scandinavian: 1. e4 is played at once, and the game is one move into the line
    let game = state
        .play_new(&practise("black", "full", SCANDINAVIAN))
        .await
        .unwrap();
    let book = game.book.expect("book help in Full");
    assert_eq!(book.line.first().map(String::as_str), Some("e4"));
    assert_eq!(book.line.get(1).map(String::as_str), Some("d5"));
    assert_eq!(book.at, Some(1));
    // a move the book does not have: off the line, no place in it
    let outside = game
        .legal
        .iter()
        .find(|l| !book.moves.iter().any(|m| m.san == l.san))
        .expect("some legal move is not in the book");
    let off = state.play_move(&outside.uci).await.unwrap();
    let left = off.book.expect("book help");
    assert_eq!(left.at, None);
    assert_eq!(
        left.line.first().map(String::as_str),
        Some("e4"),
        "the line stays listed"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn s10ae_7_a_practice_game_follows_the_line_tells_where_he_left_and_is_saved_with_it() {
    let dir = tempfile::tempdir().unwrap();
    let state = bare_app(dir.path(), fake_engine(None, "-")).await;
    // as Black in the Scandinavian: the engine plays 1. e4 from the book, at once from move 1
    let game = state
        .play_new(&practise("black", "full", SCANDINAVIAN))
        .await
        .unwrap();
    assert_eq!(game.moves[0].uci, "e2e4");
    let book = game.book.expect("book help in Full");
    assert_eq!(book.chosen, "Scandinavian Defense");
    assert!(
        book.moves.iter().any(|m| m.san == "d5" && m.to == "d5"),
        "{:?}",
        book.moves
    );
    assert_eq!(book.left, None);
    assert_eq!(book.ended_at, None, "still in the book");
    // 1... d5, the engine's book answer, then a move the book does not have
    let mid = state.play_move("d7d5").await.unwrap();
    assert_eq!(
        mid.moves.len(),
        3,
        "the engine answered from the book: {mid:?}"
    );
    assert!(
        mid.book.and_then(|b| b.reached).is_some(),
        "the opening is named as it goes"
    );
    // back to 1. e4, where the book surely has moves, and pick one it does not have
    let back = state.play_undo().await.unwrap();
    let help = back.book.expect("book help");
    let outside = back
        .legal
        .iter()
        .find(|l| !help.moves.iter().any(|m| m.san == l.san))
        .expect("some legal move is not in the book");
    let off = state.play_move(&outside.uci).await.unwrap();
    let ended = off
        .book
        .as_ref()
        .and_then(|b| b.ended_at)
        .expect("the book ended");
    assert!(
        usize::try_from(ended).unwrap() <= off.moves.len(),
        "it ended at a half-move that was played"
    );
    let left = off.book.and_then(|b| b.left).expect("left the book");
    assert!(
        left.starts_with("You left the book here: book moves were "),
        "{left}"
    );
    state.play_resign().await.unwrap();
    let id = state.play_save().await.unwrap();
    assert_eq!(
        state
            .engine_game_info(id)
            .await
            .unwrap()
            .unwrap()
            .book_line
            .as_deref(),
        Some("Scandinavian Defense")
    );
    let note = state
        .review_game(id)
        .await
        .unwrap()
        .book_note
        .expect("a note");
    assert!(
        note.starts_with(
            "Practised Scandinavian Defense. Left the book at move 1; book moves were "
        ),
        "{note}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn s10ae_8_without_the_book_help_nothing_shows_while_playing_but_the_review_still_says() {
    let dir = tempfile::tempdir().unwrap();
    let state = bare_app(dir.path(), fake_engine(None, "-")).await;
    for level in ["light", "none"] {
        let game = state
            .play_new(&practise("white", level, SCANDINAVIAN))
            .await
            .unwrap();
        assert_eq!(game.book, None, "{level}");
        let moved = state.play_move("e2e4").await.unwrap();
        assert_eq!(moved.book, None);
        assert_eq!(
            moved.moves.get(1).map(|m| m.uci.as_str()),
            Some("d7d5"),
            "the line"
        );
        state.play_resign().await.unwrap();
        let id = state.play_save().await.unwrap();
        assert_eq!(
            state.review_game(id).await.unwrap().book_note.as_deref(),
            Some("Practised Scandinavian Defense. You never left the book.")
        );
    }
    assert_eq!(
        code(
            state
                .play_new(&practise("white", "full", "No such line"))
                .await
        ),
        "bad_line"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn s10ae_9_the_lines_are_searched_and_his_openings_are_offered_by_colour() {
    let dir = tempfile::tempdir().unwrap();
    let state = app_with_games(dir.path(), fake_engine(None, "-")).await;
    let found = state.book_lines("sicilian najdorf");
    assert!(!found.is_empty() && found.len() <= 30);
    assert!(
        found
            .iter()
            .all(|l| l.name.contains("Sicilian") && l.name.contains("Najdorf"))
    );
    let mine = state.book_openings().await.unwrap();
    assert!(!mine.is_empty());
    for color in ["white", "black"] {
        let side: Vec<u32> = mine
            .iter()
            .filter(|o| o.color == color)
            .map(|o| o.games)
            .collect();
        assert!(
            side.len() <= 5 && side.windows(2).all(|w| w[0] >= w[1]),
            "{color}: {side:?}"
        );
    }
    assert!(
        state
            .book_lines(&mine[0].name)
            .iter()
            .any(|l| l.name == mine[0].name && l.id == mine[0].line)
    );
}

// ---- Step 10ak: book lines by id ----

#[tokio::test(flavor = "multi_thread")]
async fn s10ak_4_book_lines_carry_their_id_eco_name_and_moves() {
    let dir = tempfile::tempdir().unwrap();
    let state = bare_app(dir.path(), fake_engine(None, "-")).await;
    let found = state.book_lines("caro-kann defense");
    let caro: Vec<_> = found
        .iter()
        .filter(|l| l.name == "Caro-Kann Defense")
        .collect();
    assert_eq!(caro.len(), 7, "{found:?}");
    let ids: std::collections::HashSet<&str> = found.iter().map(|l| l.id.as_str()).collect();
    assert_eq!(ids.len(), found.len(), "every row has its own id");
    let b12 = caro
        .iter()
        .find(|l| l.id == "e2e4 c7c6 d2d4")
        .expect("the B12 line");
    assert_eq!(b12.eco, "B12");
    assert_eq!(b12.moves, vec!["e4", "c6", "d4"]);
    for l in &found {
        assert_eq!(l.moves.len(), l.id.split(' ').count(), "{l:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn s10ak_9_the_b12_caro_kann_is_the_line_practised_and_saved() {
    let dir = tempfile::tempdir().unwrap();
    let state = bare_app(dir.path(), fake_engine(None, "-")).await;
    let b12 = "e2e4 c7c6 d2d4";
    let game = state
        .play_new(&practise("black", "full", b12))
        .await
        .unwrap();
    assert_eq!(game.moves[0].uci, "e2e4");
    let book = game.book.expect("book help in Full");
    // one dot: the line's next move
    assert_eq!(
        book.next.as_ref().map(|m| (m.san.as_str(), m.to.as_str())),
        Some(("c6", "c6"))
    );
    let after = state.play_move("c7c6").await.unwrap();
    assert_eq!(
        after.moves.get(2).map(|m| m.uci.as_str()),
        Some("d2d4"),
        "the B12 line, not the B10 one (2. Nc3)"
    );
    // the line is played out: no next move, so no dot
    assert_eq!(after.book.and_then(|b| b.next), None);
    state.play_resign().await.unwrap();
    let id = state.play_save().await.unwrap();
    let info = state.engine_game_info(id).await.unwrap().unwrap();
    assert_eq!(info.book_line.as_deref(), Some("Caro-Kann Defense"));
    assert_eq!(info.book_moves.as_deref(), Some(b12));
    let note = state.review_game(id).await.unwrap().book_note.unwrap();
    assert!(note.starts_with("Practised Caro-Kann Defense."), "{note}");
}

#[tokio::test(flavor = "multi_thread")]
async fn s10ak_14_off_the_line_there_is_no_book_dot_but_the_book_moves_stay() {
    let dir = tempfile::tempdir().unwrap();
    let state = bare_app(dir.path(), fake_engine(None, "-")).await;
    // B-143: the book reply is a random pick; this seed answers 1. d4 with 1... d5
    state.fix_pick_seed(1);
    // as White in the Scandinavian: 1. e4 is the line's move, 1. d4 leaves it
    let game = state
        .play_new(&practise("white", "full", SCANDINAVIAN))
        .await
        .unwrap();
    let book = game.book.expect("book help");
    assert_eq!(book.next.map(|m| m.san), Some("e4".to_owned()));
    assert!(book.moves.len() > 1, "every first move is a book move");
    let off = state.play_move("d2d4").await.unwrap();
    let help = off.book.expect("book help");
    assert_eq!(help.next, None, "off the line: no book dot");
    // 1. d4 is still a book move, so the game has not left the book: the sentence stays
    assert_eq!(help.left, None);
    assert_eq!(off.moves.get(1).map(|m| m.uci.as_str()), Some("d7d5"));
    assert!(!help.moves.is_empty(), "{help:?}");
}

/// B-143: the case that made `s10ak_14` fail 3 times in 40. When the engine's book reply ends the
/// book (1. d4 b5, the Polish Defense, has no book move after it), there are no book moves to
/// show, and the game has still not left the book.
#[tokio::test(flavor = "multi_thread")]
async fn s10ak_14_a_book_reply_that_ends_the_book_leaves_no_book_moves_and_no_sentence() {
    let dir = tempfile::tempdir().unwrap();
    let state = bare_app(dir.path(), fake_engine(None, "-")).await;
    // this seed answers 1. d4 with 1... b5
    state.fix_pick_seed(61);
    state
        .play_new(&practise("white", "full", SCANDINAVIAN))
        .await
        .unwrap();
    let off = state.play_move("d2d4").await.unwrap();
    assert_eq!(off.moves.get(1).map(|m| m.uci.as_str()), Some("b7b5"));
    let help = off.book.expect("book help");
    assert_eq!(help.reached.as_deref(), Some("Polish Defense"));
    assert!(help.moves.is_empty(), "{help:?}");
    assert_eq!((help.next, help.left), (None, None));
}

/// Step 10ae, on a copy of the real data: for his five most played openings, the engine's first
/// three replies with how often he met them.
/// `COACH_REAL_COPY=target/real-db-10ah cargo test -p coach-desktop s10ae_10 -- --ignored --nocapture`
#[tokio::test(flavor = "multi_thread")]
#[ignore = "live: needs a copy of the real data folder in COACH_REAL_COPY"]
async fn s10ae_10_the_replies_in_his_five_most_played_openings_are_the_ones_he_meets() {
    use coach_core::book;
    use coach_core::model::{Fen, START_FEN};
    let dir =
        PathBuf::from(std::env::var("COACH_REAL_COPY").expect("set COACH_REAL_COPY to a copy"));
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(dir);
    assert!(
        dir.join("coach.db").exists() && dir.to_string_lossy().contains("target"),
        "a copy under target/ only"
    );
    let state = bare_app(&dir, fake_engine(None, "-")).await;
    let games = state.stored_games(5_000).await.unwrap();
    let seen = book::seen_replies(&games);
    let mut mine = book::own_openings(&games);
    mine.sort_by_key(|o| std::cmp::Reverse(o.2));
    println!(
        "| Opening (your colour, games) | The engine's replies: move, share of 200 picks, times you met it |"
    );
    for (color, name, count) in mine.into_iter().take(5) {
        let line = book::line_named(&name).expect("a line").moves.clone();
        let mut at = Fen(START_FEN.to_owned());
        let mut history: Vec<String> = Vec::new();
        let mut told = Vec::new();
        // walk the line; at each of the engine's turns say what it would answer
        for step in 0..12 {
            let white = at.white_to_move();
            let engines = (white && color == coach_core::model::Color::Black)
                || (!white && color == coach_core::model::Color::White);
            let next = if engines {
                let mut picks = std::collections::BTreeMap::new();
                for seed in 0..200u64 {
                    if let Some(m) = book::reply(&at, &history, &line, &seen, seed) {
                        *picks.entry(m).or_insert(0u32) += 1;
                    }
                }
                let mut top: Vec<(String, u32)> = picks.into_iter().collect();
                top.sort_by_key(|t| std::cmp::Reverse(t.1));
                if step >= line.len() && told.len() < 3 {
                    let shown: Vec<String> = top
                        .iter()
                        .take(3)
                        .map(|(m, n)| {
                            let met = seen
                                .get(&at.position_key())
                                .and_then(|c| c.get(m))
                                .copied()
                                .unwrap_or(0);
                            format!(
                                "{} {}% (met {met})",
                                at.san_of(m).unwrap_or_default(),
                                n / 2
                            )
                        })
                        .collect();
                    told.push(format!(
                        "{}. {}",
                        at.0.split(' ').nth(5).unwrap_or("?"),
                        shown.join(", ")
                    ));
                }
                top.first().map(|(m, _)| m.clone())
            } else {
                // his side: the line, then what he played most is unknown here: the first book move
                line.get(history.len())
                    .cloned()
                    .filter(|_| line.starts_with(&history))
                    .or_else(|| book::book_moves(&at, &history, &line).into_iter().next())
            };
            let Some(next) = next else { break };
            at = at.after_uci(&next).expect("legal");
            history.push(next);
        }
        println!("| {name} ({color:?}, {count}) | {} |", told.join("; "));
    }
}

// ---- Step 10l: endgame drills ----

/// White to move on move 41 with a rook up: Ra8 is mate.
const ROOK_UP: &str = "6k1/5ppp/8/8/8/8/5PPP/R5K1 w - - 0 41";

/// An own game of his (White) that reaches an endgame at ply 0, ended by `result`, with White's
/// evaluation there when it is analysed.
async fn endgame_game(
    store: &coach_adapters::sqlite::SqliteStore,
    id: &str,
    result: coach_core::model::GameResult,
    cp: Option<i32>,
) -> i64 {
    endgame_from(store, id, (ROOK_UP, "g1f1"), result, cp).await
}

/// The same from any position: the game starts there and plays `one move`.
async fn endgame_from(
    store: &coach_adapters::sqlite::SqliteStore,
    id: &str,
    (start, first): (&str, &str),
    result: coach_core::model::GameResult,
    cp: Option<i32>,
) -> i64 {
    use coach_core::assist::AssistLevel;
    use coach_core::model::{Color, Eval, PlyEval, SourceName};
    use coach_core::play::LiveGame;
    use coach_core::ports::Store;
    let user = coach_core::model::UserId("local".into());
    let mut live = LiveGame::new(start, Color::White, 1, AssistLevel::NoHelp).unwrap();
    live.apply(first).unwrap();
    live.resign().unwrap();
    let mut game = live
        .to_stored(
            &user,
            id,
            time::OffsetDateTime::from_unix_timestamp(1_763_000_000).unwrap(),
            "2026.11.13",
        )
        .unwrap();
    game.source = SourceName::Lichess;
    game.details.origin = coach_core::details::Origin::Own;
    game.black = "loosepawn_rk".into();
    game.result = result;
    let saved = store.save_game(&game).await.unwrap().id;
    if let Some(cp) = cp {
        store
            .save_ply_evals(saved, &[PlyEval::bare(0, Eval::Cp(cp))])
            .await
            .unwrap();
    }
    saved.0
}

fn nov(day: u8) -> time::Date {
    time::Date::from_calendar_date(2026, time::Month::November, day).unwrap()
}

/// A data folder with a thrown-away win, a held draw and one unanalysed endgame.
async fn drill_folder(dir: &Path) -> (i64, i64) {
    use coach_core::model::GameResult;
    let store = coach_adapters::sqlite::SqliteStore::open(&dir.join("coach.db"))
        .await
        .unwrap();
    let spoiled = endgame_game(&store, "lost", GameResult::BlackWins, Some(900)).await;
    let held = endgame_game(&store, "held", GameResult::Draw, Some(0)).await;
    endgame_game(&store, "later", GameResult::Draw, None).await;
    (spoiled, held)
}

async fn drill_app(dir: &Path, today: time::Date) -> Arc<AppState> {
    Arc::new(
        AppState::open(dir.to_path_buf())
            .await
            .unwrap()
            .with_engine(fake_engine(None, "-"))
            .with_today(today),
    )
}

fn drill(game_id: i64) -> coach_api::screens::DrillStart {
    coach_api::screens::DrillStart {
        game_id,
        ply: 0,
        assist: None,
        custom: Vec::new(),
        clock: None,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn s10l_7_spoiled_drills_come_first_and_a_resigned_one_comes_back_tomorrow() {
    let dir = tempfile::tempdir().unwrap();
    let (spoiled, held) = drill_folder(dir.path()).await;
    let state = drill_app(dir.path(), nov(25)).await;
    let list = state.drills_list().await.unwrap();
    assert_eq!((list.due, list.waiting), (1, 1));
    assert_eq!(
        list.drills.iter().map(|d| d.game_id).collect::<Vec<_>>(),
        vec![spoiled, held]
    );
    assert_eq!(
        list.drills[0].text,
        "vs loosepawn_rk, move 41: you lost, the position was winning (engine estimate)"
    );
    assert!(list.drills[0].spoiled && list.drills[0].due && !list.drills[1].due);
    let before = numbers(&state).await;
    let settings = state.get_settings().unwrap();
    let wrong = coach_api::screens::DrillStart {
        ply: 3,
        ..drill(spoiled)
    };
    assert_eq!(code(state.drill_start(&wrong).await), "no_drill");

    let game = state.drill_start(&drill(spoiled)).await.unwrap();
    assert_eq!(game.mode, "none");
    assert!(game.clock.is_none() && game.my_turn);
    let live = game.drill.expect("a drill");
    assert_eq!(
        live.goal,
        "The position was winning (engine estimate): win it."
    );
    assert_eq!(live.outcome, None);
    assert_eq!(code(state.play_hint().await), "helper_off");
    assert_eq!(
        code(state.drill_start(&drill(held)).await),
        "game_in_progress"
    );
    let over = state.play_resign().await.unwrap();
    let outcome = over.drill.and_then(|d| d.outcome).expect("stored");
    assert!(!outcome.converted);
    assert_eq!(outcome.text, "Not converted. It comes back on 26 Nov 2026.");
    // looking again stores nothing twice, and a drill is never saved as a game
    state.play_state().await.unwrap();
    assert_eq!(code(state.play_save().await), "drill_not_saved");
    state.play_discard().await.unwrap();
    let list = state.drills_list().await.unwrap();
    let first = &list.drills[0];
    assert_eq!((first.tries, first.converted, first.due), (1, 0, false));
    assert_eq!(first.due_on.as_deref(), Some("2026-11-26"));
    assert_eq!(list.due, 0);
    // the level and clock of ordinary games are as before, and no number about him moved
    assert_eq!(state.get_settings().unwrap(), settings);
    assert_eq!(numbers(&state).await, before);
    drop(state);
    let tomorrow = drill_app(dir.path(), nov(26)).await;
    assert!(tomorrow.drills_list().await.unwrap().drills[0].due);
}

#[tokio::test(flavor = "multi_thread")]
async fn s10l_8_a_converted_drill_moves_to_a_later_date_each_time() {
    let dir = tempfile::tempdir().unwrap();
    let (spoiled, _) = drill_folder(dir.path()).await;
    for (today, due, back) in [
        (25, "2026-11-26", "26 Nov 2026"),
        (26, "2026-12-02", "2 Dec 2026"),
    ] {
        let state = drill_app(dir.path(), nov(today)).await;
        state.drill_start(&drill(spoiled)).await.unwrap();
        let mated = state.play_move("a1a8").await.unwrap();
        let outcome = mated.drill.and_then(|d| d.outcome).expect("stored");
        assert!(outcome.converted);
        assert_eq!(
            outcome.text,
            format!("You converted it. It comes back on {back}.")
        );
        state.play_discard().await.unwrap();
        let list = state.drills_list().await.unwrap();
        assert_eq!(list.drills[0].due_on.as_deref(), Some(due));
        assert_eq!(list.drills[0].tries, list.drills[0].converted);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn s10l_9_a_drill_at_a_hundred_half_moves_is_decided_by_the_evaluation_once() {
    use coach_core::assist::AssistLevel;
    use coach_core::levels::Outcome;
    use coach_core::model::{Color, GameId};
    use coach_core::play::{DrillGoal, LiveGame};
    use coach_core::ports::Store;
    let dir = tempfile::tempdir().unwrap();
    let (spoiled, _) = drill_folder(dir.path()).await;
    let start = "4k3/8/8/8/8/8/PPPPPPPP/4K3 w - - 0 1";
    let mut game = LiveGame::new(start, Color::White, 16, AssistLevel::NoHelp).unwrap();
    game.drill = Some(DrillGoal {
        game: GameId(spoiled),
        ply: 0,
        target: Outcome::Win,
        source: Default::default(),
        decided_by: Default::default(),
        decided: None,
        recorded: false,
        back_on: None,
        practice: false,
    });
    let mut at = 0;
    while game.moves.len() < 100 {
        let legal = game.fen().legal_ucis();
        let next = legal
            .iter()
            .cycle()
            .skip(at % legal.len())
            .take(legal.len())
            .find(|m| {
                let mut probe = game.clone();
                probe.apply(m).is_ok() && probe.end().is_none()
            })
            .cloned()
            .unwrap();
        game.apply(&next).unwrap();
        at += 7;
    }
    let store = coach_adapters::sqlite::SqliteStore::open(&dir.path().join("coach.db"))
        .await
        .unwrap();
    let user = coach_core::model::UserId("local".into());
    store
        .save_live_game(&user, &serde_json::to_string(&game).unwrap())
        .await
        .unwrap();
    let state = drill_app(dir.path(), nov(25)).await;
    let shown = state.play_state().await.unwrap().unwrap();
    assert_eq!(
        shown.ended.as_ref().map(|o| o.by.as_str()),
        Some("Move limit")
    );
    assert!(shown.drill.and_then(|d| d.outcome).is_some());
    state.play_state().await.unwrap();
    assert_eq!(store.endgame_attempts(&user).await.unwrap().len(), 1);
}

/// Step 10l, on a copy of the real data: the drill list, and the time of full-strength replies.
/// `COACH_REAL_COPY=target/real-db-10l cargo test -p coach-desktop s10l_10 -- --ignored --nocapture`
#[tokio::test(flavor = "multi_thread")]
#[ignore = "live: needs a copy of the real data folder in COACH_REAL_COPY and Stockfish"]
async fn s10l_10_the_real_drill_list_and_reply_times() {
    let dir =
        PathBuf::from(std::env::var("COACH_REAL_COPY").expect("set COACH_REAL_COPY to a copy"));
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(dir);
    assert!(
        dir.join("coach.db").exists() && dir.to_string_lossy().contains("target"),
        "a copy under target/ only"
    );
    let state = Arc::new(AppState::open(dir).await.unwrap());
    let before = numbers(&state).await;
    let list = state.drills_list().await.unwrap();
    println!(
        "{} drills, {} due, {} waiting for analysis",
        list.drills.len(),
        list.due,
        list.waiting
    );
    println!("| Game | Move line | Date | Due |");
    for d in &list.drills {
        println!("| {} | {} | {} | {} |", d.game_id, d.text, d.date, d.due);
    }
    let mut slowest = Duration::ZERO;
    let mut replies = 0;
    for d in list.drills.iter().take(6) {
        let start = coach_api::screens::DrillStart {
            ply: d.ply,
            ..drill(d.game_id)
        };
        let mut game = state.drill_start(&start).await.unwrap();
        for _ in 0..12 {
            if game.ended.is_some() || !game.my_turn {
                break;
            }
            let mine = game.legal.first().unwrap().uci.clone();
            let asked = Instant::now();
            game = state.play_move(&mine).await.unwrap();
            assert_eq!(game.problem, None);
            if game.ended.is_none() {
                replies += 1;
                slowest = slowest.max(asked.elapsed());
            }
        }
        if game.ended.is_none() {
            state.play_resign().await.unwrap();
        }
        state.play_discard().await.unwrap();
    }
    println!(
        "{replies} replies at depth 16, the slowest {} ms (with the 500 ms floor)",
        slowest.as_millis()
    );
    let after = numbers(&state).await;
    if after != before {
        let at = before
            .chars()
            .zip(after.chars())
            .position(|(a, b)| a != b)
            .unwrap_or_else(|| before.len().min(after.len()));
        let cut = |s: &str| {
            s.chars()
                .skip(at.saturating_sub(200))
                .take(400)
                .collect::<String>()
        };
        panic!(
            "his numbers moved at {at}:\nbefore {}\nafter  {}",
            cut(&before),
            cut(&after)
        );
    }
}

/// The small published table files of coach-core's fixtures, copied into the data folder.
fn add_tables(dir: &Path, names: &[&str]) {
    let from =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../coach-core/tests/fixtures/oracle/syzygy");
    let to = dir.join("tablebases");
    std::fs::create_dir_all(&to).unwrap();
    for name in names {
        let file = format!("{name}.rtbw");
        std::fs::copy(from.join(&file), to.join(&file)).unwrap();
    }
}

/// A rook against a bishop: a draw, though the engine's score favours the rook.
const ROOK_BISHOP: &str = "4k3/4b3/8/8/8/8/8/R3K3 w - - 0 41";

#[tokio::test(flavor = "multi_thread")]
async fn s10al_20_the_list_marks_each_verdict_and_a_small_drawn_ending_is_not_winning() {
    use coach_core::model::GameResult;
    let dir = tempfile::tempdir().unwrap();
    let id = {
        let store = coach_adapters::sqlite::SqliteStore::open(&dir.path().join("coach.db"))
            .await
            .unwrap();
        let from = (ROOK_BISHOP, "e1d1");
        endgame_from(&store, "kr-kb", from, GameResult::Draw, Some(600)).await
    };
    let state = drill_app(dir.path(), nov(25)).await;
    let list = state.drills_list().await.unwrap();
    assert_eq!(
        list.drills[0].text,
        "vs loosepawn_rk, move 41: you drew, the position was winning (engine estimate)"
    );
    assert!(list.drills[0].spoiled);
    drop(state);
    add_tables(dir.path(), &["KRvKB", "KRvK", "KBvK"]);
    let state = drill_app(dir.path(), nov(25)).await;
    let list = state.drills_list().await.unwrap();
    assert_eq!(
        list.drills[0].text,
        "vs loosepawn_rk, move 41: you drew, the position was level (tablebase)"
    );
    assert!(!list.drills[0].spoiled);
    let game = state.drill_start(&drill(id)).await.unwrap();
    assert_eq!(
        game.drill.map(|d| d.goal).as_deref(),
        Some("The position was level (tablebase): hold at least a draw.")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn s10al_20_at_the_move_limit_the_tables_decide_when_they_settle_it() {
    use coach_core::endgames::VerdictSource;
    use coach_core::levels::Outcome;
    use coach_core::model::{Color, Fen};
    let dir = tempfile::tempdir().unwrap();
    add_tables(dir.path(), &["KRvKB", "KQvK"]);
    let state = bare_app(dir.path(), fake_engine(None, "-")).await;
    let verdict = |fen: &'static str| {
        let state = state.clone();
        async move {
            state
                .drill_cap_verdict(&[Fen(fen.to_owned())], &[], Color::White)
                .await
                .unwrap()
        }
    };
    // a draw stays a draw however many moves have been counted
    assert_eq!(
        verdict("4k3/4b3/8/8/8/8/8/R3K3 w - - 40 80").await,
        (Outcome::Draw, VerdictSource::Tablebase)
    );
    assert_eq!(
        verdict("4k3/8/8/8/8/8/8/3QK3 w - - 0 80").await,
        (Outcome::Win, VerdictSource::Tablebase)
    );
    // a win with moves already counted is not certain: the engine's score decides
    assert_eq!(
        verdict("4k3/8/8/8/8/8/8/3QK3 w - - 40 80").await.1,
        VerdictSource::Estimate
    );
}

/// An app that downloads its tables from a local server, the list cut to two files.
async fn table_app(dir: &Path, server: &MockServer, delay: u64) -> Arc<AppState> {
    let files: Vec<_> = coach_adapters::syzygy::table_files()
        .into_iter()
        .filter(|f| f.name == "KQvK.rtbw" || f.name == "KRvK.rtbw")
        .collect();
    let from =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../coach-core/tests/fixtures/oracle/syzygy");
    for file in &files {
        let body = std::fs::read(from.join(&file.name)).unwrap();
        Mock::given(method("GET"))
            .and(path(format!("/{}", file.name)))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_bytes(body)
                    .set_delay(Duration::from_millis(delay)),
            )
            .mount(server)
            .await;
    }
    Arc::new(
        AppState::open(dir.to_path_buf())
            .await
            .unwrap()
            .with_tables_from(&server.uri(), files),
    )
}

async fn settled(state: &AppState) -> coach_api::screens::TablebaseStatus {
    for _ in 0..500 {
        let status = state.tablebase_status();
        if !status.downloading {
            return status;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("the download did not end");
}

#[tokio::test(flavor = "multi_thread")]
async fn s10al_19_the_app_downloads_uses_and_removes_the_tables() {
    let dir = tempfile::tempdir().unwrap();
    let server = MockServer::start().await;
    let state = table_app(dir.path(), &server, 0).await;
    let empty = state.tablebase_status();
    assert_eq!(
        (empty.files, empty.total_files, empty.downloading),
        (0, 2, false)
    );
    assert_eq!(empty.error, None);
    state.clone().tablebase_download().unwrap();
    let done = settled(&state).await;
    assert_eq!(
        (done.files, done.bytes, done.error),
        (2, done.total_bytes, None)
    );
    let queen = coach_core::model::Fen("4k3/8/8/8/8/8/8/3QK3 w - - 0 1".to_owned());
    assert_eq!(
        state
            .drill_cap_verdict(
                std::slice::from_ref(&queen),
                &[],
                coach_core::model::Color::White,
            )
            .await
            .unwrap()
            .1,
        coach_core::endgames::VerdictSource::Tablebase,
        "the new files are used without a restart"
    );
    let removed = state.tablebase_remove().unwrap();
    assert_eq!((removed.files, removed.bytes), (0, 0));
}

#[tokio::test(flavor = "multi_thread")]
async fn s10al_19_a_running_download_can_be_cancelled_and_blocks_a_second_one() {
    let dir = tempfile::tempdir().unwrap();
    let server = MockServer::start().await;
    let state = table_app(dir.path(), &server, 400).await;
    assert!(state.clone().tablebase_download().unwrap().downloading);
    assert_eq!(code(state.clone().tablebase_download()), "download_running");
    assert_eq!(code(state.tablebase_remove()), "download_running");
    state.tablebase_cancel();
    let after = settled(&state).await;
    assert_eq!(
        (after.files, after.error),
        (0, None),
        "cancelling is not a failure"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn s10al_19_a_failed_download_says_why_and_can_be_tried_again() {
    let dir = tempfile::tempdir().unwrap();
    let broken = MockServer::start().await;
    let files = coach_adapters::syzygy::table_files();
    let state = Arc::new(
        AppState::open(dir.path().to_path_buf())
            .await
            .unwrap()
            .with_tables_from(&broken.uri(), files),
    );
    state.clone().tablebase_download().unwrap();
    let failed = settled(&state).await;
    let why = failed.error.expect("a reason");
    assert!(why.contains("404"), "{why}");
    assert!(state.clone().tablebase_download().unwrap().error.is_none());
}

// ---- Step 10am: draws by repetition in Play and the move maps ----

/// White a queen up: Qd2, Qd1 and the Black king to h8 and back repeat the start position.
const QUEEN_UP: &str = "6k1/8/8/8/8/8/5PPP/3Q2K1 w - - 0 1";
const MINE: [&str; 2] = ["d1d2", "d2d1"];
const THEIRS: [&str; 2] = ["g8h8", "h8g8"];

fn history_of(moves: &[&str]) -> MoveHistory {
    MoveHistory {
        start: QUEEN_UP.into(),
        moves: moves.iter().map(|m| (*m).to_owned()).collect(),
    }
}

fn fen_after(moves: &[&str]) -> String {
    let moves: Vec<String> = moves.iter().map(|m| (*m).to_owned()).collect();
    coach_core::history::replay(&coach_core::model::Fen(QUEEN_UP.into()), &moves)
        .unwrap()
        .pop()
        .unwrap()
        .0
}

fn sent(log: &Path) -> Vec<String> {
    std::fs::read_to_string(format!("{}.in", log.display()))
        .unwrap_or_default()
        .lines()
        .filter(|l| l.starts_with("position fen "))
        .map(str::to_owned)
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn s10am_9_a_map_after_a_repetition_is_searched_with_the_moves_and_not_saved() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("engine.log");
    let state = bare_app(dir.path(), fake_engine(Some(&log), "-")).await;
    let cycle = ["d1d2", "g8h8", "d2d1", "h8g8", "d1d2"];
    let fen = fen_after(&cycle);
    let history = history_of(&cycle);
    for _ in 0..2 {
        let view = state
            .move_map_in("main", &fen, None, Some(&history))
            .await
            .unwrap();
        assert!(!view.cached, "a history-dependent map is never saved");
    }
    let told = format!("position fen {QUEEN_UP} moves {}", cycle.join(" "));
    assert_eq!(sent(&log), [told.clone(), told]);
    // nothing was saved: the same position without history is searched afresh
    let alone = state.move_map(&fen, None).await.unwrap();
    assert!(!alone.cached);
    assert_eq!(sent(&log).last().unwrap(), &format!("position fen {fen}"));
}

#[tokio::test(flavor = "multi_thread")]
async fn s10am_9_without_a_repetition_or_with_a_history_that_ends_elsewhere_nothing_changes() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("engine.log");
    // the recorded MultiPV 37 answer names a move for every legal move of MAP_FEN, so it is saved
    let state = bare_app(dir.path(), map_engine(Some(&log), "-")).await;
    let wrong = history_of(&["d1d2", "g8h8", "d2d1", "h8g8", "d1d2"]);
    let first = state
        .move_map_in("main", MAP_FEN, None, Some(&wrong))
        .await
        .unwrap();
    assert!(!first.cached);
    assert_eq!(sent(&log), [format!("position fen {MAP_FEN}")]);
    let none = MoveHistory {
        start: MAP_FEN.into(),
        moves: Vec::new(),
    };
    let again = state
        .move_map_in("main", MAP_FEN, None, Some(&none))
        .await
        .unwrap();
    assert!(again.cached, "no repetition: the saved map answers");
}

/// Engine answers for a game from `QUEEN_UP`: the king's moves, keyed by what it is sent.
fn shuffle_engine(dir: &Path, log: &Path) -> StockfishConfig {
    let line = |key: String, uci: &str| {
        format!("{key}\tinfo depth 12 multipv 1 score cp 0 pv {uci};bestmove {uci}\n")
    };
    let all = [
        "d1d2", "g8h8", "d2d1", "h8g8", "d1d2", "g8h8", "d2d1", "h8g8",
    ];
    let mut map = String::new();
    for n in 0..all.len() {
        let key = if n < 4 {
            fen_after(&all[..n])
        } else {
            format!("{QUEEN_UP} moves {}", all[..n].join(" "))
        };
        map.push_str(&line(key, all[n]));
    }
    let path = dir.join("shuffle.map");
    std::fs::write(&path, map).unwrap();
    let mut cfg = fake_engine(Some(log), "-");
    cfg.args[1] = format!("map:{}", path.display()).into();
    cfg
}

#[tokio::test(flavor = "multi_thread")]
async fn s10am_8_play_sends_the_moves_and_s10am_10_the_third_repetition_ends_the_game() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("engine.log");
    let state = bare_app(dir.path(), shuffle_engine(dir.path(), &log)).await;
    let game = PlayStart {
        fen: Some(QUEEN_UP.into()),
        ..start("white", 16)
    };
    state.play_new(&game).await.unwrap();
    for n in 0..3 {
        let now = state.play_move(MINE[n % 2]).await.unwrap();
        assert_eq!(now.moves.last().unwrap().uci, THEIRS[n % 2], "{now:?}");
        assert!(now.ended.is_none());
    }
    let upto = |n: usize| {
        let all = [
            "d1d2", "g8h8", "d2d1", "h8g8", "d1d2", "g8h8", "d2d1", "h8g8",
        ];
        format!("position fen {QUEEN_UP} moves {}", all[..n].join(" "))
    };
    // the engine's replies: alone until a position came back, then told every move
    let asked = sent(&log);
    assert!(!asked[0].contains(" moves ") && !asked[1].contains(" moves "));
    assert_eq!(asked[2..], [upto(5)]);
    // his hint and the coaching card are told too
    state.play_hint().await.unwrap();
    assert_eq!(sent(&log).last().unwrap(), &upto(6));
    let before = sent(&log).len();
    state.play_card().await.unwrap();
    // the card searches the position before his last move, then the eval bar the position now
    assert_eq!(sent(&log)[before..], [upto(4), upto(6)]);
    // Show threats hands the turn over: the position alone
    state.play_threats().await.ok();
    assert!(!sent(&log).last().unwrap().contains(" moves "));
    // and the fourth time round the start position is there three times: a draw
    let end = state.play_move("d2d1").await.unwrap();
    assert_eq!(end.moves.last().unwrap().uci, "h8g8");
    let over = format!("{:?}", end.ended.expect("the game is over")).to_lowercase();
    assert!(
        over.contains("repetition") || over.contains("three"),
        "{over}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn s10am_8_a_drill_search_is_told_the_moves_after_a_repetition() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("engine.log");
    let state = bare_app(dir.path(), fake_engine(Some(&log), "-")).await;
    let moves: Vec<String> = ["d1d2", "g8h8", "d2d1", "h8g8"]
        .iter()
        .map(|m| (*m).to_owned())
        .collect();
    let positions =
        coach_core::history::replay(&coach_core::model::Fen(QUEEN_UP.into()), &moves).unwrap();
    state
        .drill_cap_verdict(&positions, &moves, coach_core::model::Color::White)
        .await
        .unwrap();
    assert!(
        sent(&log)
            .last()
            .unwrap()
            .ends_with(&format!("moves {}", moves.join(" ")))
    );
}

// ---- Step 10aj: the human levels ----

use coach_core::human::{Profile, Think, Tier};

/// Easy, Mid and Best by their stored numbers.
const EASY: u8 = 17;
const MID: u8 = 18;

/// A profile of his own whose Easy tier thinks for `share` parts of 100,000 of the base time,
/// always, in a game of `base` seconds.
fn thinking(share: u32, base: u32) -> Profile {
    let mut profile = Profile {
        clock: Some((base, 0)),
        ..Profile::default()
    };
    profile.tiers[Tier::Easy.index()].think = vec![Think {
        share,
        common: true,
        clock: None,
        count: 1,
    }];
    profile
}

#[tokio::test(flavor = "multi_thread")]
async fn s10aj_16_a_human_level_shows_its_move_after_its_think_and_its_clock_pays_for_it() {
    let dir = tempfile::tempdir().unwrap();
    let state = bare_app(dir.path(), fake_engine(None, "-")).await;
    choose(&state, "10aj");
    // 2% of a 60 s game is 1.2 s, under a tenth of what is left (6 s)
    state.save_profile(&thinking(2_000, 60)).await.unwrap();
    let began = Instant::now();
    let game = state
        .play_new(&PlayStart {
            clock: Some("60+0".into()),
            ..from_ruy("black", EASY)
        })
        .await
        .unwrap();
    // Start game does not wait for the think: the engine's move is asked for next
    assert!(
        began.elapsed() < Duration::from_millis(900),
        "{:?}",
        began.elapsed()
    );
    assert!(game.moves.is_empty() && !game.my_turn, "{game:?}");
    assert_eq!(game.level_label, "Easy");
    let asked = Instant::now();
    let moved = state.play_engine_move().await.unwrap();
    assert!(
        asked.elapsed() >= Duration::from_millis(1_200),
        "{:?}",
        asked.elapsed()
    );
    assert_eq!(moved.moves.len(), 1, "{moved:?}");
    assert!(moved.my_turn && moved.problem.is_none());
    // the engine's clock paid for the whole think, and his clock has only just started
    let clock = moved.clock.unwrap();
    assert!(
        (57_000..=58_900).contains(&clock.white_ms),
        "{}",
        clock.white_ms
    );
    assert!(clock.black_ms >= 59_500, "{}", clock.black_ms);
}

#[tokio::test(flavor = "multi_thread")]
async fn s10aj_15_without_a_clock_the_think_is_a_share_of_the_profiles_common_time_control() {
    let dir = tempfile::tempdir().unwrap();
    let state = bare_app(dir.path(), fake_engine(None, "-")).await;
    choose(&state, "10aj");
    state.save_profile(&thinking(2_000, 60)).await.unwrap();
    // with the engine's pace on (Step 10ax: off by itself without a clock)
    let paced = PlayStart {
        pace: Some(true),
        ..from_ruy("black", EASY)
    };
    state.play_new(&paced).await.unwrap();
    let asked = Instant::now();
    let moved = state.play_engine_move().await.unwrap();
    // unlimited game: 2% of the profile's 60 s is 1.2 s
    assert!(
        asked.elapsed() >= Duration::from_millis(1_200),
        "{:?}",
        asked.elapsed()
    );
    assert_eq!(moved.moves.len(), 1);
    assert!(moved.clock.is_none());
    // without a clock and with no say about it the engine answers at once
    state.play_discard().await.unwrap();
    state.play_new(&from_ruy("black", EASY)).await.unwrap();
    let asked = Instant::now();
    let quick = state.play_engine_move().await.unwrap();
    assert_eq!(quick.moves.len(), 1);
    assert!(
        asked.elapsed() < Duration::from_millis(1_200),
        "{:?}",
        asked.elapsed()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn s10aj_13_a_book_line_is_followed_by_a_human_level_and_it_still_thinks() {
    let dir = tempfile::tempdir().unwrap();
    let state = bare_app(dir.path(), fake_engine(None, "-")).await;
    choose(&state, "10aj");
    state.save_profile(&Profile::default()).await.unwrap();
    let game = state
        .play_new(&PlayStart {
            level: EASY,
            ..practise("black", "full", SCANDINAVIAN)
        })
        .await
        .unwrap();
    assert!(game.moves.is_empty(), "the opening move is asked for next");
    let moved = state.play_engine_move().await.unwrap();
    assert_eq!(moved.last_engine_move.as_deref(), Some("e2e4"), "{moved:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn s10aj_19_without_50_analysed_games_the_shipped_profile_is_used_and_the_status_says_why() {
    let dir = tempfile::tempdir().unwrap();
    let state = app_with_games(dir.path(), fake_engine(None, "-")).await;
    choose(&state, "10aj");
    let status = state.human_status().await.unwrap();
    assert!(
        !status.own && !status.can_remake && !status.outdated,
        "{status:?}"
    );
    // the games are imported, not analysed: none count
    assert_eq!(status.games, 0);
    assert!(
        status.note.contains("ships with the app") && status.note.contains("you have 0"),
        "{}",
        status.note
    );
    assert_eq!(status.remake.state, "idle");
    // a Remake says in words that it cannot be made, and the next one may start
    let guard = state.begin_remake(SpeedBot::Mixed).unwrap();
    assert_eq!(
        state.begin_remake(SpeedBot::Mixed).unwrap_err().code,
        "remake_running"
    );
    state.remake_job(guard).await;
    let after = state.human_status().await.unwrap();
    assert_eq!(after.remake.state, "failed");
    assert!(
        after
            .remake
            .message
            .as_deref()
            .unwrap_or("")
            .contains("needs 50 analysed games"),
        "{after:?}"
    );
    assert!(
        state.begin_remake(SpeedBot::Mixed).is_ok(),
        "the slot is free again"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn s10aj_20_a_profile_of_other_rules_offers_a_remake_and_a_own_profile_is_named() {
    let dir = tempfile::tempdir().unwrap();
    let state = bare_app(dir.path(), fake_engine(None, "-")).await;
    choose(&state, "10aj");
    let mut profile = Profile {
        built: "2026-12-02".into(),
        ..Profile::default()
    };
    state.save_profile(&profile).await.unwrap();
    let status = state.human_status().await.unwrap();
    assert!(status.own && !status.outdated, "{status:?}");
    assert!(
        status.note.contains("your last 50 analysed games") && status.note.contains("2026-12-02")
    );
    assert!(
        !state.play_suggestion().await.unwrap().levels[0]
            .about
            .contains("ships")
    );
    profile.rules_version += 1;
    state.save_profile(&profile).await.unwrap();
    let status = state.human_status().await.unwrap();
    assert!(
        status.outdated && status.note.contains("press Remake"),
        "{status:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn s10aj_23_a_game_at_a_level_that_is_gone_says_so_and_can_be_resigned_and_saved() {
    let dir = tempfile::tempdir().unwrap();
    let state = bare_app(dir.path(), fake_engine(None, "-")).await;
    // a game left in progress by the version before: Level 3, the engine to move
    let game = coach_core::play::LiveGame::from_start(
        coach_core::model::Color::Black,
        3,
        coach_core::assist::AssistLevel::Full,
    );
    state.keep_live_game(&game).await.unwrap();
    let shown = state.play_state().await.unwrap().unwrap();
    assert_eq!(shown.level_label, "Level 3 (old)");
    let asked = state.play_engine_move().await.unwrap();
    assert!(asked.moves.is_empty(), "{asked:?}");
    assert!(
        asked
            .problem
            .as_deref()
            .unwrap_or("")
            .contains("Level 3 (old) is not played any more"),
        "{asked:?}"
    );
    // it can still be resigned, saved and reviewed, and its name reads "(old)"
    state.play_resign().await.unwrap();
    let id = state.play_save().await.unwrap();
    let review = state.review_game(id).await.unwrap();
    assert_eq!(
        (review.game.white.as_str(), review.game.black.as_str()),
        ("Coach Level 3 (old)", "You")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn s10aj_34_a_damaged_profile_does_not_close_the_play_screen_or_stop_a_game() {
    let dir = tempfile::tempdir().unwrap();
    let state = bare_app(dir.path(), fake_engine(None, "-")).await;
    choose(&state, "10aj");
    state.keep_profile_text("not a profile").await.unwrap();
    // the screen with the Remake button loads, says what is wrong and plays from the shipped one
    let status = state.human_status().await.unwrap();
    assert!(!status.own && status.outdated, "{status:?}");
    assert!(
        status.note.contains("cannot be read") && status.note.contains("Press Remake"),
        "{}",
        status.note
    );
    let suggestion = state.play_suggestion().await.unwrap();
    assert!(
        suggestion.levels[0].about.contains("ships"),
        "{:?}",
        suggestion.levels[0]
    );
    // a Stockfish level never needed the profile, and still plays
    state.play_new(&from_ruy("black", 9)).await.unwrap();
    let moved = state.play_engine_move().await.unwrap();
    assert_eq!(moved.moves.len(), 1, "{moved:?}");
    assert!(moved.problem.is_none(), "{moved:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn s10aj_35_a_remake_that_stops_without_an_answer_is_not_left_running() {
    let dir = tempfile::tempdir().unwrap();
    let state = bare_app(dir.path(), fake_engine(None, "-")).await;
    let guard = state.begin_remake(SpeedBot::Mixed).unwrap();
    assert_eq!(state.human_status().await.unwrap().remake.state, "running");
    // the task that held it is gone (a panic or a cancel) before it said how it went
    drop(guard);
    let status = state.human_status().await.unwrap();
    assert_eq!(status.remake.state, "failed", "{status:?}");
    assert!(
        status
            .remake
            .message
            .as_deref()
            .unwrap_or("")
            .contains("Press the button"),
        "{status:?}"
    );
    assert!(
        state.begin_remake(SpeedBot::Mixed).is_ok(),
        "the next Remake may start"
    );
}

// ---- Step 10as: the second engine of the human levels ----

use coach_core::human2::Profile2;
use coach_core::human2::speeds::SpeedBot;
use coach_core::levels::HumanEngine;

/// Starts the next games with `engine`. The screens offer One pick + control only (Step 10as part
/// 5); the code of the others is kept, and these tests still play them.
fn choose(state: &AppState, engine: &str) {
    state.play_as(HumanEngine::from_text(engine).unwrap());
}

/// A profile of the new engine whose Easy level thinks for `share` parts of 100,000 of the base
/// time, always, in a game of `base` seconds.
fn second_thinking(share: u32, base: u32) -> Profile2 {
    let mut profile = Profile2 {
        built: "2026-12-03".into(),
        games: 100,
        clock: Some((base, 0)),
        ..Profile2::default()
    };
    profile.levels[Tier::Easy.index()].habits.think = vec![Think {
        share,
        common: true,
        clock: None,
        count: 1,
    }];
    profile
}

/// What the Bot window says, a line for each bot.
fn texts(status: &coach_api::screens::HumanStatus) -> Vec<String> {
    status.bots.iter().map(|b| b.text.clone()).collect()
}

/// The engine's move in a new Easy game without a clock, how long it took, and which engine the
/// saved game names.
async fn one_game(state: &AppState, level: u8) -> (Duration, Option<HumanEngine>) {
    // these games ask for the engine's pace (Step 10ax: without a clock it is off by itself)
    let start = PlayStart {
        pace: Some(true),
        ..from_ruy("black", level)
    };
    state.play_new(&start).await.unwrap();
    let asked = Instant::now();
    let moved = state.play_engine_move().await.unwrap();
    let took = asked.elapsed();
    assert_eq!(moved.moves.len(), 1, "{moved:?}");
    assert!(moved.problem.is_none(), "{moved:?}");
    state.play_resign().await.unwrap();
    let id = state.play_save().await.unwrap();
    let kept = state.engine_game_info(id).await.unwrap().unwrap();
    (took, kept.human_engine)
}

#[tokio::test(flavor = "multi_thread")]
async fn s10as_16_the_switch_picks_the_engine_and_s10as_17_each_saved_game_names_it() {
    let dir = tempfile::tempdir().unwrap();
    let state = bare_app(dir.path(), fake_engine(None, "-")).await;
    choose(&state, "new");
    // only the new engine's profile thinks: 3% of 60 s is 1.8 s; 10aj's shows at the floor
    state
        .save_second_profile(&second_thinking(3_000, 60))
        .await
        .unwrap();
    state.save_profile(&Profile::default()).await.unwrap();
    let long = Duration::from_millis(1_800);
    let (took, kept) = one_game(&state, EASY).await;
    assert!(took >= long, "{took:?}");
    assert_eq!(kept, Some(HumanEngine::New));
    choose(&state, "10aj");
    let (took, kept) = one_game(&state, EASY).await;
    assert!(took < long, "{took:?}");
    assert_eq!(kept, Some(HumanEngine::Aj));
    // a Stockfish level is neither
    assert_eq!(one_game(&state, 9).await.1, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn s10as_16_a_game_in_progress_keeps_the_engine_it_started_with() {
    let dir = tempfile::tempdir().unwrap();
    let state = bare_app(dir.path(), fake_engine(None, "-")).await;
    state
        .save_second_profile(&second_thinking(3_000, 60))
        .await
        .unwrap();
    state.save_profile(&Profile::default()).await.unwrap();
    choose(&state, "new");
    let start = PlayStart {
        pace: Some(true),
        ..from_ruy("black", EASY)
    };
    state.play_new(&start).await.unwrap();
    choose(&state, "10aj");
    let asked = Instant::now();
    state.play_engine_move().await.unwrap();
    assert!(
        asked.elapsed() >= Duration::from_millis(1_800),
        "{:?}",
        asked.elapsed()
    );
    state.play_resign().await.unwrap();
    let id = state.play_save().await.unwrap();
    let kept = state.engine_game_info(id).await.unwrap().unwrap();
    assert_eq!(kept.human_engine, Some(HumanEngine::New));
}

#[tokio::test(flavor = "multi_thread")]
async fn s10as_18_a_game_left_by_the_version_before_goes_on_with_10aj() {
    let dir = tempfile::tempdir().unwrap();
    let state = bare_app(dir.path(), fake_engine(None, "-")).await;
    let game = coach_core::play::LiveGame::from_start(
        coach_core::model::Color::Black,
        EASY,
        coach_core::assist::AssistLevel::Full,
    );
    state.keep_live_game(&game).await.unwrap();
    state.play_engine_move().await.unwrap();
    state.play_resign().await.unwrap();
    let id = state.play_save().await.unwrap();
    let kept = state.engine_game_info(id).await.unwrap().unwrap();
    assert_eq!(kept.human_engine, Some(HumanEngine::Aj));
}

#[tokio::test(flavor = "multi_thread")]
async fn s10as_13_under_a_hundred_analysed_games_the_shipped_profile_is_used_and_the_picker_says_why()
 {
    let dir = tempfile::tempdir().unwrap();
    let state = app_with_games(dir.path(), fake_engine(None, "-")).await;
    let status = state.human_status().await.unwrap();
    assert!(
        !status.own && !status.can_remake && !status.outdated,
        "{status:?}"
    );
    assert_eq!(
        status
            .bots
            .iter()
            .map(|b| (
                b.name.as_str(),
                b.ready,
                b.text.as_str(),
                b.instead.as_deref()
            ))
            .collect::<Vec<_>>(),
        ["Bullet", "Blitz", "Rapid", "Classical"].map(|name| (
            name,
            false,
            "0 of 100 games",
            Some("The app's bot plays instead")
        ))
    );
    assert!(status.bots.iter().all(|b| b.button.is_none()));
    let about = state.play_suggestion().await.unwrap().levels[0]
        .about
        .clone();
    assert!(
        about.contains("the 100 games the app ships with"),
        "{about}"
    );
    let guard = state.begin_remake(SpeedBot::Mixed).unwrap();
    state.remake_job(guard).await;
    let after = state.human_status().await.unwrap();
    assert_eq!(after.needed, 100);
    let message = after.remake.message.unwrap_or_default();
    assert!(message.contains("needs 100 analysed games"), "{message}");
}

#[tokio::test(flavor = "multi_thread")]
async fn s10as_14_a_10aj_profile_is_not_one_of_the_new_engine_and_ones_own_new_one_is_named() {
    let dir = tempfile::tempdir().unwrap();
    let state = bare_app(dir.path(), fake_engine(None, "-")).await;
    // the profile below was made before Natural, the default since Step 10bp (s10ay_15 has that case)
    choose(&state, "one-pick-control");
    state
        .save_profile(&Profile {
            built: "2026-12-02".into(),
            ..Profile::default()
        })
        .await
        .unwrap();
    // the 10aj profile does not serve the new engine
    let status = state.human_status().await.unwrap();
    assert!(!status.own && texts(&status).len() == 4, "{status:?}");
    state.save_second_profile(&second_leaning()).await.unwrap();
    let status = state.human_status().await.unwrap();
    assert!(status.own && !status.outdated, "{status:?}");
    assert_eq!(texts(&status)[4], "From your last 100 games, 3 Dec 2026");
    let about = state.play_suggestion().await.unwrap().levels[0]
        .about
        .clone();
    assert!(about.contains("your last 100 games"), "{about}");
    // a damaged file is said, and the shipped profile plays
    state
        .keep_bot_text(SpeedBot::Mixed, "not a profile")
        .await
        .unwrap();
    let status = state.human_status().await.unwrap();
    assert!(
        !status.own && status.outdated && texts(&status)[4].contains("cannot be read"),
        "{status:?}"
    );
    choose(&state, "10aj");
    let status = state.human_status().await.unwrap();
    assert!(
        status.own && status.note.contains("your last 50 analysed games"),
        "{status:?}"
    );
}

#[tokio::test]
async fn s10as_33_a_profile_of_the_earlier_format_is_offered_a_remake() {
    let dir = tempfile::tempdir().unwrap();
    let state = bare_app(dir.path(), fake_engine(None, "-")).await;
    let old = coach_core::human2::default_profile()
        .unwrap()
        .write()
        .replacen("profile2\t5\n", "profile2\t2\n", 1);
    assert!(old.contains("profile2\t2\n"));
    state.keep_bot_text(SpeedBot::Mixed, &old).await.unwrap();
    let status = state.human_status().await.unwrap();
    assert!(!status.own && status.outdated, "{status:?}");
    let all = &status.bots[4];
    assert_eq!((all.name.as_str(), all.ready), ("All speeds", false));
    assert_eq!(all.text, "Its file cannot be read");
    assert_eq!(all.instead.as_deref(), Some("The app's bot plays instead"));
}

// ---- Step 10as, part 5: a bot the screens no longer offer is played as Unpredictable ----

#[tokio::test(flavor = "multi_thread")]
async fn s10as_62_a_new_game_is_played_with_unpredictable_whatever_older_bot_was_stored() {
    for stored in ["new", "one-pick", "one-pick-control", "10aj"] {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("settings.json"),
            format!(r#"{{"lichess_username":"","chesscom_username":"","contact_email":"","human_engine":"{stored}"}}"#),
        )
        .unwrap();
        let state = bare_app(dir.path(), fake_engine(None, "-")).await;
        let started = state.play_new(&from_ruy("black", MID)).await.unwrap();
        assert_eq!(
            started.played_with.as_deref(),
            Some("Mid · Unpredictable"),
            "{stored}"
        );
        // and it is the bot that carries the name today, not the one that did before
        let note = state.human_status().await.unwrap().note;
        assert_eq!(
            note,
            "Unpredictable learned from Lichess players rated 600-700."
        );
        state.play_engine_move().await.unwrap();
        state.play_resign().await.unwrap();
        let id = state.play_save().await.unwrap();
        let kept = state.engine_game_info(id).await.unwrap().unwrap();
        assert_eq!(kept.human_engine, Some(HumanEngine::OnePickHabitsPlain));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn s10bp_7_someone_who_never_chose_plays_natural() {
    let dir = tempfile::tempdir().unwrap();
    let state = bare_app(dir.path(), fake_engine(None, "-")).await;
    let started = state.play_new(&from_ruy("black", MID)).await.unwrap();
    assert_eq!(started.played_with.as_deref(), Some("Mid · Natural"));
    let moved = state.play_engine_move().await.unwrap();
    assert!(
        moved.problem.is_none() && moved.moves.len() == 1,
        "{moved:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn s10as_64_a_game_saved_with_one_pick_still_says_so_after_settings_moved_on() {
    let dir = tempfile::tempdir().unwrap();
    let state = bare_app(dir.path(), fake_engine(None, "-")).await;
    let mut game = coach_core::play::LiveGame::from_start(
        coach_core::model::Color::Black,
        MID,
        coach_core::assist::AssistLevel::Full,
    );
    game.human_engine = Some(HumanEngine::OnePick);
    state.keep_live_game(&game).await.unwrap();
    state.play_engine_move().await.unwrap();
    state.play_resign().await.unwrap();
    let id = state.play_save().await.unwrap();
    assert_eq!(
        state.get_settings().unwrap().human_engine,
        "one-pick-habits"
    );
    let review = state.review_game(id).await.unwrap();
    assert_eq!(review.played_with.as_deref(), Some("Mid · One pick"));
    let page = GamePage {
        offset: 0,
        limit: 20,
    };
    let found = state
        .search_games("engine games", page, 0, "newest")
        .await
        .unwrap();
    let card = found.cards.iter().find(|c| c.id == id).unwrap();
    assert_eq!(
        card.played_with.as_deref(),
        Some("Mid · One pick"),
        "{found:?}"
    );
}

// ---- Step 10as, part 4: the two pickers ----

use coach_core::human2::pick1;

/// A second-engine profile whose levels, with One pick, always move a bishop where they can, and
/// with One pick + control never one. (A profile file keeps weights for all three levels or none.)
fn second_leaning() -> Profile2 {
    let mut profile = second_thinking(3_000, 60);
    let bishop = |weight: f64, width: usize| {
        pick1::TAGS[..width]
            .iter()
            .map(|t| if *t == "p_B" { weight } else { 0.0 })
            .collect::<Vec<f64>>()
    };
    for level in &mut profile.levels {
        level.weights = Some(pick1::Weights {
            one: bishop(50.0, pick1::Picker::One.width()),
            control: bishop(-50.0, pick1::Picker::Control.width()),
            habits: Vec::new(),
        });
    }
    profile
}

#[tokio::test(flavor = "multi_thread")]
async fn s10as_51_each_picker_plays_its_own_weights_and_the_saved_game_says_which() {
    let dir = tempfile::tempdir().unwrap();
    let state = bare_app(dir.path(), fake_engine(None, "-")).await;
    state.save_second_profile(&second_leaning()).await.unwrap();
    // the recorded engine answer ends on two moves, the bishop's f1b5 and the pawn's d2d4
    for (engine, kept, move_made, said) in [
        ("one-pick", HumanEngine::OnePick, "f1b5", "Easy · One pick"),
        (
            "one-pick-control",
            HumanEngine::OnePickControl,
            "d2d4",
            "Easy · Unpredictable",
        ),
    ] {
        choose(&state, engine);
        let paced = PlayStart {
            pace: Some(true),
            ..from_ruy("black", EASY)
        };
        let started = state.play_new(&paced).await.unwrap();
        assert_eq!(started.played_with.as_deref(), Some(said));
        let asked = Instant::now();
        let moved = state.play_engine_move().await.unwrap();
        // the pickers think as the second profile says: 3% of 60 s
        assert!(asked.elapsed() >= Duration::from_millis(1_800));
        assert!(moved.problem.is_none(), "{moved:?}");
        assert_eq!(moved.moves[0].uci, move_made, "{engine}");
        state.play_resign().await.unwrap();
        let id = state.play_save().await.unwrap();
        let info = state.engine_game_info(id).await.unwrap().unwrap();
        assert_eq!(info.human_engine, Some(kept));
        let review = state.review_game(id).await.unwrap();
        assert_eq!(review.played_with.as_deref(), Some(said));
        let page = GamePage {
            offset: 0,
            limit: 20,
        };
        let found = state
            .search_games("engine games", page, 0, "newest")
            .await
            .unwrap();
        let card = found.cards.iter().find(|c| c.id == id).unwrap();
        assert_eq!(card.played_with.as_deref(), Some(said), "{found:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn s10as_51_a_game_keeps_the_picker_it_started_with_and_stockfish_names_none() {
    let dir = tempfile::tempdir().unwrap();
    let state = bare_app(dir.path(), fake_engine(None, "-")).await;
    state.save_second_profile(&second_leaning()).await.unwrap();
    choose(&state, "one-pick");
    state.play_new(&from_ruy("black", EASY)).await.unwrap();
    choose(&state, "one-pick-control");
    let moved = state.play_engine_move().await.unwrap();
    assert_eq!(moved.moves[0].uci, "f1b5");
    assert_eq!(moved.played_with.as_deref(), Some("Easy · One pick"));
    state.play_resign().await.unwrap();
    let id = state.play_save().await.unwrap();
    let kept = state.engine_game_info(id).await.unwrap().unwrap();
    assert_eq!(kept.human_engine, Some(HumanEngine::OnePick));
    let stockfish = state.play_new(&from_ruy("black", 9)).await.unwrap();
    assert_eq!(stockfish.played_with, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn s10as_51_a_saved_profile_without_weights_says_the_pickers_use_the_shipped_ones() {
    let dir = tempfile::tempdir().unwrap();
    let state = bare_app(dir.path(), fake_engine(None, "-")).await;
    state
        .save_second_profile(&second_thinking(3_000, 60))
        .await
        .unwrap();
    let line = "The app changed since";
    // the engine that rolls needs no weights, so it has nothing to say about them
    choose(&state, "new");
    assert!(!texts(&state.human_status().await.unwrap())[4].contains(line));
    for engine in ["one-pick", "one-pick-control"] {
        choose(&state, engine);
        let status = state.human_status().await.unwrap();
        assert!(status.own && status.outdated, "{status:?}");
        assert!(texts(&status)[4].contains(line), "{status:?}");
        // the picker still plays, on the shipped weights
        state.play_new(&from_ruy("black", EASY)).await.unwrap();
        let moved = state.play_engine_move().await.unwrap();
        assert!(
            moved.problem.is_none() && moved.moves.len() == 1,
            "{moved:?}"
        );
        state.play_discard().await.unwrap();
    }
    // a remade profile has them: nothing to say
    state.save_second_profile(&second_leaning()).await.unwrap();
    assert!(!state.human_status().await.unwrap().note.contains(line));
}

// ---- Step 10aw: Play from here ----

#[tokio::test(flavor = "multi_thread")]
async fn s10aw_1_play_from_here_clears_a_drill_left_on_the_board() {
    let dir = tempfile::tempdir().unwrap();
    let (spoiled, _) = drill_folder(dir.path()).await;
    let state = drill_app(dir.path(), nov(25)).await;
    state.drill_start(&drill(spoiled)).await.unwrap();
    let played = state.play_new(&from_ruy("white", 9)).await.unwrap();
    assert!(played.drill.is_none(), "the drill is gone");
    assert_eq!(played.start_fen, RUY);
    // a game is never cleared without asking
    let again = state.play_new(&from_ruy("white", 9)).await;
    assert_eq!(again.unwrap_err().code, "game_in_progress");
}

#[tokio::test(flavor = "multi_thread")]
async fn s10aw_5_a_game_from_here_keeps_its_source_and_a_normal_start_does_not() {
    use coach_core::model::GameId;
    use coach_core::ports::Store;
    let dir = tempfile::tempdir().unwrap();
    let (source, _) = drill_folder(dir.path()).await;
    let state = drill_app(dir.path(), nov(25)).await;
    let user = coach_core::model::UserId("local".into());
    let store = coach_adapters::sqlite::SqliteStore::open(&dir.path().join("coach.db"))
        .await
        .unwrap();
    let linked = |fen: Option<&str>, game: i64, line: Option<&str>| PlayStart {
        fen: fen.map(str::to_owned),
        from_game: Some(game),
        from_ply: Some(1),
        book_line: line.map(str::to_owned),
        ..start("white", 9)
    };
    for (asked, kept) in [
        (linked(Some(RUY), source, None), Some((GameId(source), 1))),
        // the normal start and a book line drop the link; so does a game that is not there
        (linked(None, source, None), None),
        (linked(Some(RUY), source, Some("e2e4 c7c6")), None),
        (linked(Some(RUY), 9_999, None), None),
    ] {
        state.play_new(&asked).await.unwrap();
        state.play_resign().await.unwrap();
        let saved = state.play_save().await.unwrap();
        let info = store
            .engine_game(&user, GameId(saved))
            .await
            .unwrap()
            .expect("an engine game");
        assert_eq!(info.from_game.zip(info.from_ply), kept, "{asked:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn s10aw_7_a_review_lists_the_games_played_from_it_and_they_link_back() {
    let dir = tempfile::tempdir().unwrap();
    let (source, _) = drill_folder(dir.path()).await;
    let state = drill_app(dir.path(), nov(25)).await;
    let mut played = Vec::new();
    for ply in [1, 0, 1] {
        state
            .play_new(&PlayStart {
                fen: Some(RUY.into()),
                from_game: Some(source),
                from_ply: Some(ply),
                ..start("white", 9)
            })
            .await
            .unwrap();
        state.play_resign().await.unwrap();
        played.push(state.play_save().await.unwrap());
    }
    let review = state.review_game(source).await.unwrap();
    assert_eq!(review.from, None);
    let list: Vec<(i64, u32)> = review
        .played_from
        .iter()
        .map(|g| (g.game_id, g.ply))
        .collect();
    assert_eq!(
        list,
        [(played[1], 0), (played[0], 1), (played[2], 1)],
        "in move order"
    );
    let row = &review.played_from[1];
    assert_eq!(
        (row.side.as_str(), row.outcome.as_str()),
        ("white", "you lost")
    );
    assert_eq!(row.level_label, coach_core::levels::label(9));
    assert!(row.move_number > 0);
    assert_eq!(review.played_from[0].move_number, 0);
    // the child says where it came from
    let child = state.review_game(played[0]).await.unwrap();
    let from = child.from.expect("a from line");
    assert_eq!((from.game_id, from.ply), (source, 1));
    assert!(from.game.contains(" vs "), "{}", from.game);
    assert!(child.played_from.is_empty());
    // and its row in Games
    let found = state
        .search_games(
            "engine games",
            coach_api::GamePage {
                offset: 0,
                limit: 10,
            },
            0,
            "newest",
        )
        .await
        .unwrap();
    let card = found
        .cards
        .iter()
        .find(|c| c.id == played[0])
        .expect("its card");
    let want = format!("from {}, move {}", from.game, from.move_number);
    assert_eq!(card.from.as_deref(), Some(want.as_str()));
}

#[tokio::test(flavor = "multi_thread")]
async fn s10aw_10_a_practice_puzzle_marks_the_opponents_first_move_and_says_its_goal() {
    let dir = tempfile::tempdir().unwrap();
    let state = drill_app(dir.path(), nov(25)).await;
    let set = coach_core::outside::embedded();
    let puzzle = &set.puzzles[0];
    let view = state.get_practice_puzzle(&puzzle.id, "mate").await.unwrap();
    assert_eq!(view.last_move.as_deref(), Some(puzzle.moves[0].as_str()));
    assert_eq!(view.goal, "Mate in 1");
}

#[tokio::test(flavor = "multi_thread")]
async fn s10aw_13_a_drill_has_a_task_card_from_its_rules() {
    let dir = tempfile::tempdir().unwrap();
    let (spoiled, _) = drill_folder(dir.path()).await;
    let state = drill_app(dir.path(), nov(25)).await;
    let played = state.drill_start(&drill(spoiled)).await.unwrap();
    let drill = played.drill.expect("a drill");
    let card = drill.card;
    assert!(card.side.starts_with("You are White"), "{}", card.side);
    assert!(card.white.starts_with("White: king"), "{}", card.white);
    assert!(card.black.starts_with("Black: king"), "{}", card.black);
    assert_eq!(card.moves, "Move 1 of 50");
    assert!(card.ends.contains("50 moves"), "{}", card.ends);
    assert!(
        card.converted.starts_with("Converted means"),
        "{}",
        card.converted
    );
    let then = card.then.expect("what he played there");
    assert!(then.ends_with("lost."), "{then}");
}

// ---------------------------------------------------------------- Step 10ay: One pick + habits

#[tokio::test(flavor = "multi_thread")]
async fn s10ay_14_a_game_with_one_pick_habits_is_played_saved_and_named_everywhere() {
    let dir = tempfile::tempdir().unwrap();
    let state = bare_app(dir.path(), fake_engine(None, "-")).await;
    // a profile made before the habits: the bot plays with the weights and the band that ship
    state.save_second_profile(&second_leaning()).await.unwrap();
    choose(&state, "one-pick-habits");
    let said = "Easy · Natural";
    let started = state.play_new(&from_ruy("black", EASY)).await.unwrap();
    assert_eq!(started.played_with.as_deref(), Some(said));
    let moved = state.play_engine_move().await.unwrap();
    assert!(
        moved.problem.is_none() && moved.moves.len() == 1,
        "{moved:?}"
    );
    state.play_resign().await.unwrap();
    let id = state.play_save().await.unwrap();
    let info = state.engine_game_info(id).await.unwrap().unwrap();
    assert_eq!(info.human_engine, Some(HumanEngine::OnePickHabits));
    let review = state.review_game(id).await.unwrap();
    assert_eq!(review.played_with.as_deref(), Some(said));
    let page = GamePage {
        offset: 0,
        limit: 20,
    };
    let found = state
        .search_games("engine games", page, 0, "newest")
        .await
        .unwrap();
    let card = found.cards.iter().find(|c| c.id == id).unwrap();
    assert_eq!(card.played_with.as_deref(), Some(said), "{found:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn s10ay_14_a_game_keeps_its_bot_when_the_other_is_chosen_and_stockfish_names_none() {
    let dir = tempfile::tempdir().unwrap();
    let state = bare_app(dir.path(), fake_engine(None, "-")).await;
    state.save_second_profile(&second_leaning()).await.unwrap();
    choose(&state, "one-pick-habits");
    state.play_new(&from_ruy("black", EASY)).await.unwrap();
    choose(&state, "one-pick-control");
    let moved = state.play_engine_move().await.unwrap();
    assert_eq!(moved.played_with.as_deref(), Some("Easy · Natural"));
    state.play_resign().await.unwrap();
    let id = state.play_save().await.unwrap();
    let kept = state.engine_game_info(id).await.unwrap().unwrap();
    assert_eq!(kept.human_engine, Some(HumanEngine::OnePickHabits));
    let stockfish = state.play_new(&from_ruy("black", 9)).await.unwrap();
    assert_eq!(stockfish.played_with, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn s10ay_15_the_note_names_the_band_and_a_profile_from_before_says_the_shipped_ones_play() {
    let dir = tempfile::tempdir().unwrap();
    let state = bare_app(dir.path(), fake_engine(None, "-")).await;
    choose(&state, "one-pick-habits");
    // no profile of his own: the shipped one, with its band
    let shipped = state.human_status().await.unwrap();
    let band = "Natural learned from Lichess players rated 600-700.";
    assert_eq!(shipped.note, band);
    // a profile of his own with its own band and weights
    let own = coach_core::human2::default_profile().unwrap().clone();
    state.save_second_profile(&own).await.unwrap();
    let status = state.human_status().await.unwrap();
    assert!(status.own);
    assert_eq!(status.note, band);
    assert!(!status.outdated, "{status:?}");
    // a profile made before this bot: the shipped weights and band play, and the note says so
    state.save_second_profile(&second_leaning()).await.unwrap();
    let old = state.human_status().await.unwrap();
    assert!(old.own);
    assert_eq!(old.note, band);
    assert!(
        old.outdated && texts(&old)[4].contains("The app changed since"),
        "{old:?}"
    );
    assert!(
        !old.note.contains("the closest to your opponents"),
        "{}",
        old.note
    );
    // the other bot learned from the same players, and says the same of a profile from before
    choose(&state, "one-pick-habits-plain");
    let other = state.human_status().await.unwrap();
    assert_eq!(
        other.note,
        "Unpredictable learned from Lichess players rated 600-700."
    );
    assert!(other.outdated, "{other:?}");
    // the bot it took the name from learned from no one but the opponents: nothing to say here
    choose(&state, "one-pick-control");
    assert_eq!(state.human_status().await.unwrap().note, "");
}

#[tokio::test(flavor = "multi_thread")]
async fn s10bf_15_a_drill_played_again_before_it_is_due_keeps_its_date() {
    let dir = tempfile::tempdir().unwrap();
    let (spoiled, _) = drill_folder(dir.path()).await;
    let state = drill_app(dir.path(), nov(25)).await;
    state.drill_start(&drill(spoiled)).await.unwrap();
    state.play_move("a1a8").await.unwrap();
    state.play_discard().await.unwrap();
    let list = state.drills_list().await.unwrap();
    let first = &list.drills[0];
    assert_eq!(first.due_on.as_deref(), Some("2026-11-26"));
    assert_eq!((first.state.as_str(), first.tries), ("solved", 1));
    assert!(first.last_at.is_some() && first.fen.contains('/'));
    assert_eq!(
        (first.opponent.as_str(), first.move_number),
        ("loosepawn_rk", 41)
    );

    // play it again, and give it up
    state.drill_start(&drill(spoiled)).await.unwrap();
    let over = state.play_resign().await.unwrap();
    let outcome = over.drill.and_then(|d| d.outcome).expect("stored");
    assert_eq!(
        outcome.text,
        "Not converted. Practice. It still comes back on 26 Nov 2026."
    );
    state.play_discard().await.unwrap();
    let list = state.drills_list().await.unwrap();
    let first = &list.drills[0];
    assert_eq!(first.due_on.as_deref(), Some("2026-11-26"));
    assert_eq!((first.state.as_str(), first.tries), ("wrong", 2));
}

// ---- Step 10bh: a bot for each time control ----

/// Starts an Easy game on `clock` and says which bot the screen names.
async fn started_on(state: &AppState, clock: &str) -> Option<String> {
    let start = PlayStart {
        clock: Some(clock.into()),
        ..from_ruy("black", EASY)
    };
    state.play_new(&start).await.unwrap().bot
}

#[tokio::test(flavor = "multi_thread")]
async fn s10bh_10_the_clock_picks_the_bot_and_the_game_names_it() {
    let dir = tempfile::tempdir().unwrap();
    let state = bare_app(dir.path(), fake_engine(None, "-")).await;
    let named = |bot: &str| Some(bot.to_owned());
    // nothing made: the one that ships
    assert_eq!(started_on(&state, "300+0").await, named("the app's bot"));
    state.play_discard().await.unwrap();
    state.save_second_profile(&second_leaning()).await.unwrap();
    assert_eq!(started_on(&state, "300+0").await, named("all-speeds bot"));
    state.play_discard().await.unwrap();
    state
        .save_bot(SpeedBot::Rapid, &second_leaning())
        .await
        .unwrap();
    for clock in ["300+0", "60+0", "600+0", "3600+0"] {
        assert_eq!(
            started_on(&state, clock).await,
            named("Rapid bot"),
            "{clock}"
        );
        state.play_discard().await.unwrap();
    }
    state
        .save_bot(SpeedBot::Blitz, &second_leaning())
        .await
        .unwrap();
    assert_eq!(started_on(&state, "300+0").await, named("Blitz bot"));
    state.play_discard().await.unwrap();
    assert_eq!(started_on(&state, "600+0").await, named("Rapid bot"));
    state.play_discard().await.unwrap();
    // Stockfish and the engine of Step 10aj have no bot of a speed
    let stockfish = state.play_new(&from_ruy("black", 9)).await.unwrap();
    assert_eq!(stockfish.bot, None);
    state.play_discard().await.unwrap();
    choose(&state, "10aj");
    assert_eq!(started_on(&state, "300+0").await, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn s10bh_4_a_game_keeps_its_bot_when_another_is_made_during_it() {
    let dir = tempfile::tempdir().unwrap();
    let state = bare_app(dir.path(), fake_engine(None, "-")).await;
    choose(&state, "one-pick");
    // the Rapid bot moves bishops; the Blitz bot made during the game never does
    state
        .save_bot(SpeedBot::Rapid, &second_leaning())
        .await
        .unwrap();
    assert_eq!(
        started_on(&state, "300+0").await.as_deref(),
        Some("Rapid bot")
    );
    let mut pawns = second_leaning();
    for level in profile_levels(&mut pawns) {
        for w in &mut level.one {
            *w = -*w;
        }
    }
    state.save_bot(SpeedBot::Blitz, &pawns).await.unwrap();
    let moved = state.play_engine_move().await.unwrap();
    assert_eq!(moved.moves[0].uci, "f1b5");
    assert_eq!(moved.bot.as_deref(), Some("Rapid bot"));
    // the app closed and opened: still the same
    let again = AppState::open(dir.path().to_path_buf()).await.unwrap();
    let kept = again.play_state().await.unwrap().unwrap();
    assert_eq!(kept.bot.as_deref(), Some("Rapid bot"));
    // the next game on that clock has the new one
    state.play_discard().await.unwrap();
    assert_eq!(
        started_on(&state, "300+0").await.as_deref(),
        Some("Blitz bot")
    );
    let moved = state.play_engine_move().await.unwrap();
    assert_eq!(moved.moves[0].uci, "d2d4");
}

fn profile_levels(profile: &mut Profile2) -> Vec<&mut pick1::Weights> {
    profile
        .levels
        .iter_mut()
        .filter_map(|l| l.weights.as_mut())
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn s10bh_8_the_bot_window_has_a_line_for_each_speed_and_a_speed_with_too_few_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let state = bare_app(dir.path(), fake_engine(None, "-")).await;
    state
        .save_second_profile(coach_core::human2::default_profile().unwrap())
        .await
        .unwrap();
    let status = state.human_status().await.unwrap();
    let speeds: Vec<&str> = status.bots.iter().map(|b| b.speed.as_str()).collect();
    assert_eq!(speeds, ["bullet", "blitz", "rapid", "classical", "mixed"]);
    let blitz = &status.bots[1];
    assert_eq!((blitz.name.as_str(), blitz.ready), ("Blitz", false));
    assert_eq!(blitz.text, "0 of 100 games");
    assert_eq!(
        blitz.instead.as_deref(),
        Some("All-speeds bot plays instead")
    );
    assert!(status.bots[4].ready && status.bots[4].instead.is_none());
    let clocks: Vec<&str> = status.plays.iter().map(|p| p.speed.as_str()).collect();
    assert_eq!(clocks, ["bullet", "blitz", "rapid", "classical", "none"]);
    assert_eq!(
        status.plays[1].text,
        "Plays your all-speeds bot: only 0 of 100 blitz games so far."
    );
    // once a bot of a speed is made the one for all of them never plays, so its line goes
    state
        .save_bot(
            SpeedBot::Rapid,
            coach_core::human2::default_profile().unwrap(),
        )
        .await
        .unwrap();
    let status = state.human_status().await.unwrap();
    assert_eq!(status.bots.len(), 4, "{status:?}");
    assert_eq!(status.bots[2].text, "From your last 100 games, 15 Dec 2026");
    assert!(status.bots[2].ready && !status.bots[0].ready);
    assert_eq!(
        status.plays[0].text,
        "Plays your Rapid bot: only 0 of 100 bullet games so far."
    );
    // one at a time, and never from too few games
    let guard = state.begin_remake(SpeedBot::Blitz).unwrap();
    assert_eq!(
        state.begin_remake(SpeedBot::Rapid).unwrap_err().code,
        "remake_running"
    );
    let running = state.human_status().await.unwrap().remake;
    assert_eq!(
        (running.state.as_str(), running.speed.as_deref()),
        ("running", Some("blitz"))
    );
    state.remake_job(guard).await;
    let after = state.human_status().await.unwrap().remake;
    assert_eq!(after.state, "failed");
    assert_eq!(
        after.message.as_deref(),
        Some(
            "A bot needs 100 analysed blitz games of yours and you have 0. Analyse more of your games first."
        )
    );
}

// ---- Step 10bs: an endgame drill says what to do and which move let it go ----

/// A drill in progress, four half-moves in: the win stood, and his second move let it go.
async fn slipped_drill(dir: &Path, assist: coach_core::assist::AssistLevel) -> Arc<AppState> {
    use coach_core::endgame_plan::DrillMark;
    use coach_core::levels::Outcome;
    use coach_core::model::{Color, Eval, GameId};
    use coach_core::play::{DrillGoal, LiveGame};
    let (spoiled, _) = drill_folder(dir).await;
    let mut game = LiveGame::new(ROOK_UP, Color::White, 16, assist).unwrap();
    game.drill = Some(DrillGoal {
        game: GameId(spoiled),
        ply: 0,
        target: Outcome::Win,
        source: Default::default(),
        decided_by: Default::default(),
        decided: None,
        recorded: false,
        back_on: None,
        practice: false,
    });
    for m in ["g1f1", "g8f8", "a1a3", "f8e7"] {
        game.apply(m).unwrap();
    }
    let mark = |ply, cp, best: &str| DrillMark {
        ply,
        eval: Eval::Cp(cp),
        best: Some(best.to_owned()),
        table: None,
    };
    game.note_drill(vec![
        mark(0, 900, "a1a8"),
        mark(1, 900, "g8f8"),
        mark(2, 900, "a1a7"),
        mark(3, 20, "f8e7"),
        mark(4, 20, "a3a7"),
    ]);
    let text = serde_json::to_string(&game).unwrap();
    {
        use coach_core::ports::Store;
        let store = coach_adapters::sqlite::SqliteStore::open(&dir.join("coach.db"))
            .await
            .unwrap();
        let user = coach_core::model::UserId("local".into());
        store.save_live_game(&user, &text).await.unwrap();
    }
    drill_app(dir, nov(25)).await
}

#[tokio::test(flavor = "multi_thread")]
async fn s10bs_14_a_drill_says_which_move_let_it_go_and_goes_back_to_it() {
    use coach_core::assist::AssistLevel;
    let dir = tempfile::tempdir().unwrap();
    let state = slipped_drill(dir.path(), AssistLevel::Full).await;
    let game = state.play_state().await.unwrap().expect("in progress");
    let drill = game.drill.expect("a drill");
    let standing = drill.standing.expect("how it stands");
    assert_eq!(standing.words, "Now it is level");
    assert!(!standing.holds && standing.chance.is_some_and(|c| (45..60).contains(&c)));
    let slip = drill.slip.expect("the slip");
    assert!(
        slip.said
            .text
            .starts_with("42. Ra3 let the win go: your chance fell from 9")
    );
    // the better move would be the answer: it is not named while he can still find it
    assert!(!slip.said.text.contains("Better was") && slip.again);
    assert!(drill.plan.len() <= 3 && !drill.plan.is_empty());

    let back = state.drill_back().await.unwrap();
    assert_eq!(back.moves.len(), 2);
    assert!(back.my_turn);
    let drill = back.drill.expect("a drill");
    assert_eq!(
        drill.standing.map(|s| s.words).as_deref(),
        Some("Still winning")
    );
    assert_eq!(drill.slip, None);
    assert_eq!(code(state.drill_back().await), "no_slip");
    // it is kept: the same after the app was closed
    drop(state);
    let again = drill_app(dir.path(), nov(25)).await;
    let kept = again.play_state().await.unwrap().expect("in progress");
    assert_eq!(kept.moves.len(), 2);
    assert_eq!(
        kept.drill
            .and_then(|d| d.standing)
            .map(|s| s.words)
            .as_deref(),
        Some("Still winning")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn s10bs_15_the_end_names_the_move_and_the_better_one() {
    use coach_core::assist::AssistLevel;
    let dir = tempfile::tempdir().unwrap();
    // with no help at all the drill still tells it at the end, and nothing before
    let state = slipped_drill(dir.path(), AssistLevel::NoHelp).await;
    let game = state.play_state().await.unwrap().expect("in progress");
    let drill = game.drill.expect("a drill");
    assert!(drill.plan.is_empty() && drill.standing.is_none() && drill.slip.is_none());
    assert_eq!(drill.headline, "You are winning. Finish it.");
    assert_eq!(drill.balance, "You have a rook more.");
    assert_eq!(code(state.drill_back().await), "helper_off");
    let over = state.play_resign().await.unwrap();
    let slip = over.drill.and_then(|d| d.slip).expect("the slip");
    assert!(
        slip.said.text.ends_with("Better was Ra7."),
        "{}",
        slip.said.text
    );
    assert!(!slip.again);
}

#[tokio::test(flavor = "multi_thread")]
async fn s10bs_13_a_drill_starts_with_its_game_what_went_wrong_and_what_to_do() {
    let dir = tempfile::tempdir().unwrap();
    let (spoiled, _) = drill_folder(dir.path()).await;
    let state = drill_app(dir.path(), nov(25)).await;
    let start = coach_api::screens::DrillStart {
        assist: Some("full".into()),
        ..drill(spoiled)
    };
    let game = state.drill_start(&start).await.unwrap();
    let live = game.drill.expect("a drill");
    assert_eq!(live.headline, "You are winning. Finish it.");
    assert_eq!(live.from.as_deref(), Some("vs loosepawn_rk, 13 Nov 2025"));
    assert_eq!(live.balance, "You have a rook more.");
    assert_eq!(live.standing.map(|s| s.holds), Some(true));
    assert!(!live.plan.is_empty() && live.slip.is_none());
}
