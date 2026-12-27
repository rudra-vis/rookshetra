//! Step 7: the app state with a real SQLite file in a temp folder and recorded site responses
//! served by wiremock: an import with progress events, a restart, single-flight, and the errors.
// Integration tests may unwrap: a panic is the failure report.
#![allow(clippy::unwrap_used)]

use coach_api::{GamePage, ImportProgress, Settings, Site};
use coach_desktop::state::{AppState, DB_FILE, Endpoints};
use std::path::PathBuf;
use std::sync::Mutex;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn recorded(name: &str) -> Vec<u8> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../coach-adapters/tests/recorded")
        .join(name);
    std::fs::read(p).unwrap()
}

const CHESSCOM_USER: &str = "7thrank_rk";

async fn server() -> MockServer {
    let server = MockServer::start().await;
    let ok = |name: &str| ResponseTemplate::new(200).set_body_bytes(recorded(name));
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

fn endpoints(server: &MockServer) -> Endpoints {
    Endpoints {
        lichess: Some(server.uri()),
        chesscom: Some(server.uri()),
        contact_email: Some("tests@example.com".into()),
    }
}

fn names(lichess: &str, chesscom: &str) -> Settings {
    Settings {
        lichess_username: lichess.into(),
        chesscom_username: chesscom.into(),
        contact_email: String::new(),
        ..Settings::default()
    }
}

fn page() -> GamePage {
    GamePage {
        offset: 0,
        limit: 100,
    }
}

async fn run(state: &AppState, endpoints: &Endpoints) -> Vec<ImportProgress> {
    let events = Mutex::new(Vec::new());
    let emit = |p: ImportProgress| events.lock().unwrap().push(p);
    let guard = state.begin_import().unwrap();
    state.import_job(guard, endpoints, &emit).await;
    events.into_inner().unwrap()
}

#[tokio::test]
async fn s7_2_an_import_saves_games_reports_progress_and_the_list_survives_a_restart() {
    let server = server().await;
    let dir = tempfile::tempdir().unwrap();
    let state = AppState::open(dir.path().to_path_buf()).await.unwrap();
    assert_eq!(state.list_games(page()).await.unwrap().total, 0);
    state
        .save_settings(&names("DrNykterstein", CHESSCOM_USER))
        .unwrap();
    let events = run(&state, &endpoints(&server)).await;

    let Some(ImportProgress::Finished { summary }) = events.last() else {
        panic!("the import must end with Finished: {events:?}");
    };
    assert_eq!(summary.sites.len(), 2);
    let new: u32 = summary.sites.iter().map(|s| s.new).sum();
    assert!(new > 0, "the recorded responses contain games");
    // the order of the events: Fetching, Fetched, Saving..., per site, then Finished
    let kinds: Vec<&str> = events
        .iter()
        .map(|e| match e {
            ImportProgress::Fetching { .. } => "fetching",
            ImportProgress::Fetched { .. } => "fetched",
            ImportProgress::Saving { .. } => "saving",
            ImportProgress::Finished { .. } => "finished",
            ImportProgress::Failed { .. } => "failed",
        })
        .collect();
    assert_eq!(&kinds[..2], ["fetching", "fetched"]);
    assert_eq!(*kinds.last().unwrap(), "finished");
    assert!(!kinds.contains(&"failed"));
    assert_eq!(kinds.iter().filter(|k| **k == "fetching").count(), 2);

    let listed = state.list_games(page()).await.unwrap();
    assert_eq!(listed.total, new);
    assert_eq!(listed.games.len(), new as usize);
    assert!(listed.games.iter().any(|g| g.site == Site::Lichess));
    assert!(listed.games.iter().any(|g| g.site == Site::ChessCom));

    // restart: a new state on the same folder still has the games and the names
    drop(state);
    let again = AppState::open(dir.path().to_path_buf()).await.unwrap();
    assert_eq!(again.list_games(page()).await.unwrap().total, new);
    assert_eq!(
        again.get_settings().unwrap().lichess_username,
        "DrNykterstein"
    );
    assert!(dir.path().join(DB_FILE).exists());

    // importing again fetches only the new games: nothing new
    let second = run(&again, &endpoints(&server)).await;
    let Some(ImportProgress::Finished { summary }) = second.last() else {
        panic!("{second:?}");
    };
    assert_eq!(summary.sites.iter().map(|s| s.new).sum::<u32>(), 0);
    assert_eq!(again.list_games(page()).await.unwrap().total, new);
}

#[tokio::test]
async fn s7_6_only_one_import_runs_at_a_time_and_the_slot_comes_back() {
    let dir = tempfile::tempdir().unwrap();
    let state = AppState::open(dir.path().to_path_buf()).await.unwrap();
    let first = state.begin_import().unwrap();
    let err = state.begin_import().unwrap_err();
    assert_eq!(err.code, "import_running");
    drop(first);
    let again = state.begin_import();
    assert!(
        again.is_ok(),
        "the slot is free after the first import ends"
    );
}

#[tokio::test]
async fn s7_6_the_slot_is_released_only_after_the_last_event_has_gone_out() {
    let server = server().await;
    let dir = tempfile::tempdir().unwrap();
    let state = AppState::open(dir.path().to_path_buf()).await.unwrap();
    state.save_settings(&names("DrNykterstein", "")).unwrap();
    let during_last_event = Mutex::new(None);
    let emit = |p: ImportProgress| {
        if matches!(p, ImportProgress::Finished { .. }) {
            *during_last_event.lock().unwrap() = Some(state.begin_import().map(|_| ()));
        }
    };
    let guard = state.begin_import().unwrap();
    state.import_job(guard, &endpoints(&server), &emit).await;
    let seen = during_last_event
        .into_inner()
        .unwrap()
        .expect("the last event was sent");
    assert_eq!(
        seen.unwrap_err().code,
        "import_running",
        "still held while the last event goes out"
    );
    assert!(state.begin_import().is_ok(), "free once the job is over");
}

#[tokio::test]
async fn s7_6_a_finished_import_releases_the_slot_even_when_it_fails() {
    let dir = tempfile::tempdir().unwrap();
    let state = AppState::open(dir.path().to_path_buf()).await.unwrap();
    // no names saved: the job fails at once, and the next one may start
    let events = run(&state, &Endpoints::default()).await;
    assert!(
        matches!(events.last(), Some(ImportProgress::Failed { .. })),
        "{events:?}"
    );
    assert!(state.begin_import().is_ok());
}

#[tokio::test]
async fn s7_2_failures_end_with_a_failed_event_that_names_the_cause() {
    let server = server().await;
    let dir = tempfile::tempdir().unwrap();
    let state = AppState::open(dir.path().to_path_buf()).await.unwrap();

    let events = run(&state, &endpoints(&server)).await;
    let Some(ImportProgress::Failed { error }) = events.last() else {
        panic!("{events:?}");
    };
    assert_eq!(error.code, "no_username");

    state.save_settings(&names("DrNykterstein", "")).unwrap();
    let no_email = Endpoints {
        contact_email: None,
        ..endpoints(&server)
    };
    let events = run(&state, &no_email).await;
    let Some(ImportProgress::Failed { error }) = events.last() else {
        panic!("{events:?}");
    };
    assert_eq!(error.code, "no_contact_email");
    assert_eq!(events.len(), 1, "it stops before asking any site");

    // an unknown player: the mock server has no such route and answers 404
    state.save_settings(&names("nobodyhere", "")).unwrap();
    let events = run(&state, &endpoints(&server)).await;
    let Some(ImportProgress::Failed { error }) = events.last() else {
        panic!("{events:?}");
    };
    assert_eq!(error.code, "user_not_found", "{error}");
    assert!(error.message.contains("nobodyhere"), "{error}");
}

#[tokio::test]
async fn s7_2_the_email_in_the_settings_is_enough_without_the_environment() {
    let server = server().await;
    let dir = tempfile::tempdir().unwrap();
    let state = AppState::open(dir.path().to_path_buf()).await.unwrap();
    state
        .save_settings(&Settings {
            contact_email: "me@example.com".into(),
            ..names("DrNykterstein", "")
        })
        .unwrap();
    let only_urls = Endpoints {
        contact_email: None,
        ..endpoints(&server)
    };
    let events = run(&state, &only_urls).await;
    assert!(
        matches!(events.last(), Some(ImportProgress::Finished { .. })),
        "{events:?}"
    );
}

#[tokio::test]
async fn s7_5_the_data_folder_comes_from_the_environment_or_the_cli_default() {
    let dir = AppState::data_dir(Some("/tmp/somewhere".into())).unwrap();
    assert_eq!(dir, PathBuf::from("/tmp/somewhere"));
    for blank in [None, Some(String::new()), Some("  ".into())] {
        let default = AppState::data_dir(blank).unwrap();
        assert!(
            default.ends_with("chess-coach"),
            "{default:?}: the folder of the CLI's coach.db"
        );
    }
}

#[tokio::test]
async fn s7_5_a_database_that_cannot_be_created_is_a_clear_error() {
    let dir = tempfile::tempdir().unwrap();
    let blocker = dir.path().join("file");
    std::fs::write(&blocker, "x").unwrap();
    let err = AppState::open(blocker.join("inside")).await.err().unwrap();
    assert_eq!(err.code, "store_failed");
    assert!(err.message.contains("Cannot open the database"), "{err}");
}

#[test]
fn s7_5_endpoints_are_read_from_the_same_variables_as_the_cli() {
    // only checks that reading the environment does not panic and keeps unset values as None
    let e = Endpoints::from_env();
    assert_eq!(e.lichess, std::env::var("COACH_LICHESS_URL").ok());
    assert_eq!(e.chesscom, std::env::var("COACH_CHESSCOM_URL").ok());
    assert_eq!(e.contact_email, std::env::var("COACH_CONTACT_EMAIL").ok());
}

#[tokio::test]
async fn s8_11_the_clock_the_engine_and_the_single_analysis_slot() {
    use coach_desktop::state::{engine_program, parse_today};
    assert_eq!(parse_today(None).unwrap(), None);
    assert_eq!(parse_today(Some("  ".into())).unwrap(), None);
    let day = parse_today(Some("2026-11-17".into())).unwrap().unwrap();
    assert_eq!(day.to_string(), "2026-11-17");
    for bad in [
        "2026-13-01",
        "soon",
        "2026-11",
        "2026-02-30",
        "x-1-1",
        "2026-1-x",
    ] {
        assert_eq!(
            parse_today(Some(bad.into())).unwrap_err().code,
            "bad_today",
            "{bad}"
        );
    }
    assert_eq!(
        engine_program(Some("/opt/sf".into())).to_str(),
        Some("/opt/sf")
    );
    assert!(!engine_program(None).as_os_str().is_empty());

    let dir = tempfile::tempdir().unwrap();
    let state = AppState::open(dir.path().to_path_buf())
        .await
        .unwrap()
        .with_today(day);
    let first = state.begin_analysis().unwrap();
    assert_eq!(state.begin_analysis().unwrap_err().code, "analysis_running");
    drop(first);
    assert!(state.begin_analysis().is_ok(), "the slot is free again");
    let info = state.app_info().await;
    assert_eq!(info.data_dir, dir.path().display().to_string());
    assert_eq!(state.list_puzzles().await.unwrap().today, "2026-11-17");
    assert!(state.openings_report().await.unwrap().is_empty());
    assert_eq!(state.dashboard().await.unwrap().games_total, 0);
    assert_eq!(
        state.review_game(5).await.unwrap_err().code,
        "game_not_found"
    );
    assert_eq!(
        state.get_puzzle(5).await.unwrap_err().code,
        "puzzle_not_found"
    );
    assert_eq!(
        state.puzzle_hint(5, 0, None).await.unwrap_err().code,
        "puzzle_not_found"
    );
    assert_eq!(
        state.puzzle_solution(5, None).await.unwrap_err().code,
        "puzzle_not_found"
    );
    assert_eq!(
        state
            .answer_puzzle(5, "e4", 0, None, None)
            .await
            .unwrap_err()
            .code,
        "puzzle_not_found"
    );
    assert_eq!(
        AppState::legal_moves("bad").unwrap_err().code,
        "bad_position"
    );
}

/// Step 10bb: the Progress page uses the window saved in the settings, and a bad one is refused.
#[tokio::test]
async fn s10bb_2_the_progress_page_uses_the_saved_window() {
    let dir = tempfile::tempdir().unwrap();
    let state = AppState::open(dir.path().to_path_buf()).await.unwrap();
    assert_eq!(state.progress_page(false).await.unwrap().pile, 25);
    let mut settings = state.get_settings().unwrap();
    for pile in [10, 50, 200] {
        settings.progress_window = pile;
        state.save_settings(&settings).unwrap();
        assert_eq!(state.progress_page(false).await.unwrap().pile, pile);
    }
    settings.progress_window = 33;
    assert_eq!(
        state.save_settings(&settings).unwrap_err().code,
        "invalid_progress_window"
    );
    assert_eq!(state.progress_page(false).await.unwrap().pile, 200);
}
