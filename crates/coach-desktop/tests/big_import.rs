//! Step 10ba: an account with over a thousand games. The games are made from the recorded Lichess
//! page (real, legal games) with new ids and dates, served by a fake site, and analysed by the
//! scripted fake engine. Never the network, never the real database.
// Integration tests may unwrap: a panic is the failure report.
#![allow(clippy::unwrap_used)]

use coach_adapters::stockfish::StockfishConfig;
use coach_api::screens::{QueueState, QueueStatus};
use coach_api::{CardState, GamePage, Settings};
use coach_desktop::state::{AppState, Endpoints};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn adapters(file: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../coach-adapters/tests")
        .join(file)
}

/// `n` games: the three recorded games over and over, each with its own id and its own day.
pub fn account_pgn(n: usize) -> String {
    let page = std::fs::read_to_string(adapters("recorded/lichess/user_page.pgn")).unwrap();
    let templates: Vec<&str> = page
        .split("\n\n\n")
        .filter(|g| g.contains("[Event"))
        .collect();
    let mut out = String::new();
    for i in 0..n {
        let id = format!("G{i:07}");
        // a new day for each game: i days back from 2024-12-31 (never a real calendar edge case:
        // every month has 28 days here)
        let day = 1 + (i % 28);
        let month = 1 + (i / 28) % 12;
        let year = 2000 + i / (28 * 12);
        let date = format!("{year}.{month:02}.{day:02}");
        let mut game = templates[i % templates.len()].to_owned();
        let lines: Vec<String> = game
            .lines()
            .map(|l| {
                if l.starts_with("[GameId ") {
                    format!("[GameId \"{id}\"]")
                } else if l.starts_with("[Site ") {
                    format!("[Site \"https://lichess.org/game/{id}\"]")
                } else if l.starts_with("[UTCDate ") || l.starts_with("[Date ") {
                    let key = if l.starts_with("[UTCDate") {
                        "UTCDate"
                    } else {
                        "Date"
                    };
                    format!("[{key} \"{date}\"]")
                } else {
                    l.to_owned()
                }
            })
            .collect();
        game = lines.join("\n");
        out.push_str(game.trim_end());
        out.push_str("\n\n\n");
    }
    out
}

fn fake_engine() -> StockfishConfig {
    let recording = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../coach-core/tests/fixtures/uci/multipv.txt");
    let mut cfg = StockfishConfig::new("sh");
    cfg.args = vec![
        adapters("fake_uci.sh").into(),
        recording.into(),
        "ok".into(),
        "-".into(),
        "-".into(),
    ];
    cfg.pool_size = 2;
    cfg.search_timeout = Duration::from_secs(10);
    cfg.startup_timeout = Duration::from_secs(10);
    cfg
}

/// The size of the process's memory: (now, peak) in MB, from /proc/self/status.
fn memory_mb() -> (u64, u64) {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let kb = |key: &str| {
        status
            .lines()
            .find(|l| l.starts_with(key))
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(0)
            / 1024
    };
    (kb("VmRSS:"), kb("VmHWM:"))
}

/// An app whose database holds the imported fake account, none analysed yet.
pub async fn app_with_account(
    dir: &Path,
    games: usize,
    analyse_newest: u32,
) -> (Arc<AppState>, MockServer) {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/games/user/Bigaccount"))
        .respond_with(ResponseTemplate::new(200).set_body_string(account_pgn(games)))
        .mount(&server)
        .await;
    let state = AppState::open(dir.to_path_buf())
        .await
        .unwrap()
        .with_engine(fake_engine());
    state
        .save_settings(&Settings {
            lichess_username: "Bigaccount".into(),
            chesscom_username: String::new(),
            contact_email: String::new(),
            analyse_newest,
            ..Settings::default()
        })
        .unwrap();
    let endpoints = Endpoints {
        lichess: Some(server.uri()),
        chesscom: None,
        contact_email: Some("tests@example.com".into()),
    };
    let guard = state.begin_import().unwrap();
    state.import_job(guard, &endpoints, &|_| {}).await;
    (Arc::new(state), server)
}

/// Times every screen that reads many games at once, and prints the process's memory after each.
pub async fn time_screens(state: &AppState, label: &str) {
    macro_rules! timed {
        ($name:expr, $call:expr) => {{
            let t = Instant::now();
            let r = $call.await;
            let (now, peak) = memory_mb();
            eprintln!(
                "SCREEN {label} {:<16} ok={} took={:>6.0}ms memory={now}MB peak={peak}MB",
                $name,
                r.is_ok(),
                t.elapsed().as_secs_f64() * 1000.0
            );
        }};
    }
    timed!(
        "games page",
        state.list_game_cards(GamePage {
            offset: 0,
            limit: 50
        })
    );
    timed!(
        "search",
        state.search_games(
            "sicilian",
            GamePage {
                offset: 0,
                limit: 50
            },
            0,
            "newest"
        )
    );
    timed!("facets", state.search_facets("", 0));
    timed!("progress last100", state.progress_page(false));
    timed!("progress all", state.progress_page(true));
    timed!("weakness all", state.weakness_profile(true));
    timed!("openings report", state.openings_report());
    timed!("opening families", state.opening_families());
    timed!("drill lines", state.drill_lines());
    timed!("today", state.today_page());
    timed!("dashboard", state.dashboard());
    timed!("puzzles", state.list_puzzles());
}

/// BIG_WINDOW: 0 (all, as before the fix), 10, 50, 100 (the default) or 200.
fn window_from_env() -> u32 {
    std::env::var("BIG_WINDOW")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(100)
}

fn games_from_env() -> usize {
    std::env::var("BIG_IMPORT_GAMES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1200)
}

/// The measurement of the crash: `cargo test -p coach-desktop --test big_import -- --ignored
/// --nocapture`. It prints one line a second: seconds, games analysed, memory now and peak, and how
/// long one status request took. It stops when everything is analysed or after `BIG_SECS` (300).
#[tokio::test(flavor = "multi_thread")]
#[ignore = "a measurement, not a check: run by hand under the memory cap"]
async fn s10ba_1_measure_a_big_account() {
    let n = games_from_env();
    let secs: u64 = std::env::var("BIG_SECS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(300);
    let dir = tempfile::tempdir().unwrap();
    let t = Instant::now();
    let (state, _server) = app_with_account(dir.path(), n, window_from_env()).await;
    let (now, peak) = memory_mb();
    let first = state.queue_status().await.unwrap();
    eprintln!(
        "IMPORT games={n} took={:.1}s memory={now}MB peak={peak}MB queued={} total={}",
        t.elapsed().as_secs_f64(),
        first.total - first.done,
        first.total
    );
    time_screens(&state, "before-analysis").await;
    let seen: Arc<std::sync::Mutex<Option<QueueStatus>>> = Arc::default();
    let sink = Arc::clone(&seen);
    let task =
        tokio::spawn(Arc::clone(&state).queue_loop(move |s| *sink.lock().unwrap() = Some(s)));
    let start = Instant::now();
    loop {
        tokio::time::sleep(Duration::from_secs(1)).await;
        let q = Instant::now();
        let status = state.queue_status().await.unwrap();
        let (now, peak) = memory_mb();
        eprintln!(
            "t={:>4.0}s done={:>5}/{} memory={now}MB peak={peak}MB status_took={:.0}ms",
            start.elapsed().as_secs_f64(),
            status.done,
            status.total,
            q.elapsed().as_secs_f64() * 1000.0
        );
        if status.done == status.total || start.elapsed() > Duration::from_secs(secs) {
            break;
        }
    }
    task.abort();
    time_screens(&state, "after-analysis").await;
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
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// How many cards of the account are in each state (Analysed, Waiting, Older).
async fn card_states(state: &AppState) -> (usize, usize, usize) {
    let cards = state
        .list_game_cards(GamePage {
            offset: 0,
            limit: 500,
        })
        .await
        .unwrap()
        .cards;
    let count = |s: CardState| cards.iter().filter(|c| c.state == s).count();
    (
        count(CardState::Analysed),
        count(CardState::Waiting),
        count(CardState::Older),
    )
}

/// Step 10ba, the regression for the big import: an account of 25 games with "Analyse on its own"
/// at 10 queues exactly the newest 10, says so on the other 15, and "Analyse more" adds 10 more.
#[tokio::test(flavor = "multi_thread")]
async fn s10ba_1_a_big_account_queues_only_the_newest_n_and_analyse_more_adds_the_next_n() {
    let dir = tempfile::tempdir().unwrap();
    let (state, _server) = app_with_account(dir.path(), 25, 10).await;
    let before = state.queue_status().await.unwrap();
    assert_eq!(
        (
            before.state,
            before.done,
            before.total,
            before.older,
            before.more
        ),
        (QueueState::Running, 0, 10, 15, 10),
        "10 queued of 25; 15 older games are not queued; Analyse more would add 10"
    );
    assert_eq!(card_states(&state).await, (0, 10, 15));
    // Step 10bb part 2 (a missed mutant): "games ahead" is the place in the queue, one number a game
    let cards = state
        .list_game_cards(GamePage {
            offset: 0,
            limit: 500,
        })
        .await
        .unwrap()
        .cards;
    let mut ahead = Vec::new();
    for c in cards.iter().filter(|c| c.state == CardState::Waiting) {
        ahead.push(state.review_game(c.id).await.unwrap().queue_ahead.unwrap());
    }
    ahead.sort_unstable();
    assert_eq!(
        ahead,
        (0..10).collect::<Vec<u32>>(),
        "each queued game has its own place"
    );
    let task = tokio::spawn(Arc::clone(&state).queue_loop(|_| {}));
    let end = wait_for(&state, 120, |s| s.state == QueueState::Idle).await;
    assert_eq!((end.done, end.total, end.older), (10, 10, 15));
    // Step 10bb part 2 (a missed mutant): the worker really stopped at the window: an older game
    // was never analysed (the card says Older whatever the store holds, so ask the review)
    let first_cards = state
        .list_game_cards(GamePage {
            offset: 0,
            limit: 500,
        })
        .await
        .unwrap()
        .cards;
    let older_one = first_cards
        .iter()
        .find(|c| c.state == CardState::Older)
        .unwrap();
    assert!(
        !state.review_game(older_one.id).await.unwrap().analysed,
        "the queue took a game outside its window"
    );
    assert_eq!(
        card_states(&state).await,
        (10, 0, 15),
        "exactly 10 analysed"
    );
    // the next 10
    let more = state.analyse_more().await.unwrap();
    assert_eq!(
        (more.total, more.older),
        (20, 5),
        "the window is 20 games now"
    );
    let end = wait_for(&state, 120, |s| s.state == QueueState::Idle && s.done == 20).await;
    assert_eq!((end.done, end.total, end.older, end.more), (20, 20, 5, 5));
    assert_eq!(card_states(&state).await, (20, 0, 5));
    // an older game still opens, says it is not analysed and is not "waiting"
    let cards = state
        .list_game_cards(GamePage {
            offset: 0,
            limit: 500,
        })
        .await
        .unwrap()
        .cards;
    let older = cards.iter().find(|c| c.state == CardState::Older).unwrap();
    let review = state.review_game(older.id).await.unwrap();
    assert!(!review.analysed && review.queue_ahead.is_none());
    task.abort();
}
