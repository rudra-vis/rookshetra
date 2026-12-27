// Integration tests may unwrap: a panic is the failure report.
#![allow(clippy::unwrap_used)]

//! `coach import` end to end: the real binary against recorded responses served by wiremock.

use assert_cmd::Command;
use predicates::prelude::*;
use std::path::PathBuf;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn recorded(name: &str) -> Vec<u8> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../coach-adapters/tests/recorded")
        .join(name);
    std::fs::read(p).unwrap()
}

const USER: &str = "7thrank_rk";

async fn server() -> MockServer {
    let server = MockServer::start().await;
    let ok = |name: &str| ResponseTemplate::new(200).set_body_bytes(recorded(name));
    for (p, body) in [
        (
            "/api/games/user/DrNykterstein".to_string(),
            "lichess/user_page.pgn",
        ),
        (
            format!("/pub/player/{USER}/games/archives"),
            "chesscom/archives.json",
        ),
        (
            format!("/pub/player/{USER}/games/2025/08"),
            "chesscom/month_2025_08.json",
        ),
        (
            format!("/pub/player/{USER}/games/2026/08"),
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

/// Runs `coach import ...` on a blocking thread (the mock server needs the async runtime).
async fn coach_import(
    server: &MockServer,
    db: &std::path::Path,
    args: Vec<String>,
    email: Option<&str>,
) -> std::process::Output {
    let url = server.uri();
    let db = db.to_path_buf();
    let email = email.map(str::to_owned);
    tokio::task::spawn_blocking(move || {
        let dir = tempfile::tempdir().unwrap(); // no coach.toml in here
        let mut cmd = Command::cargo_bin("coach").unwrap();
        cmd.current_dir(dir.path())
            .arg("import")
            .arg("--db")
            .arg(&db)
            .args(&args)
            .env("COACH_LICHESS_URL", &url)
            .env("COACH_CHESSCOM_URL", &url)
            .env_remove("COACH_CONTACT_EMAIL");
        if let Some(email) = email {
            cmd.env("COACH_CONTACT_EMAIL", email);
        }
        cmd.output().unwrap()
    })
    .await
    .unwrap()
}

/// Runs `coach games --db <db>`.
async fn coach_games(db: &std::path::Path) -> std::process::Output {
    let db = db.to_path_buf();
    tokio::task::spawn_blocking(move || {
        Command::cargo_bin("coach")
            .unwrap()
            .arg("games")
            .arg("--db")
            .arg(db)
            .output()
            .unwrap()
    })
    .await
    .unwrap()
}

fn args(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| (*s).to_owned()).collect()
}

/// A database path in a fresh temp dir; keep the dir alive while the path is used.
fn new_db() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("coach.db");
    (dir, db)
}

fn stderr(out: &std::process::Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

#[tokio::test(flavor = "multi_thread")]
async fn s2_14_import_prints_pgn_on_stdout_and_counts_per_site_on_stderr() {
    let server = server().await;
    let (_dir, db) = new_db();
    let out = coach_import(
        &server,
        &db,
        args(&["--lichess", "DrNykterstein", "--chesscom", USER, "--pgn"]),
        Some("me@example.com"),
    )
    .await;
    assert!(out.status.success(), "{}", stderr(&out));
    let stdout = String::from_utf8(out.stdout.clone()).unwrap();
    assert_eq!(stdout.matches("[Event ").count(), 6);
    assert!(
        stderr(&out).contains("lichess: 3 new games"),
        "{}",
        stderr(&out)
    );
    assert!(
        stderr(&out).contains("chesscom: 3 new games"),
        "{}",
        stderr(&out)
    );

    // the output is a PGN file that `coach parse` reads: six summaries or skips
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("g.pgn");
    std::fs::write(&file, &stdout).unwrap();
    Command::cargo_bin("coach")
        .unwrap()
        .arg("parse")
        .arg(&file)
        .assert()
        .success()
        .stdout(predicate::str::contains("#6 "));
}

#[tokio::test(flavor = "multi_thread")]
async fn s2_15_a_second_run_with_since_now_fetches_nothing_new() {
    let server = server().await;
    let (_dir, db) = new_db();
    let out = coach_import(
        &server,
        &db,
        args(&[
            "--lichess",
            "DrNykterstein",
            "--chesscom",
            USER,
            "--since",
            "now",
            "--pgn",
        ]),
        Some("me@example.com"),
    )
    .await;
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(out.stdout.is_empty());
    assert!(
        stderr(&out).contains("lichess: 0 new games (0 fetched")
            && stderr(&out).contains("chesscom: 0 new games (0 fetched"),
        "{}",
        stderr(&out)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn s2_16_max_limits_the_games_per_site() {
    let server = server().await;
    let (_dir, db) = new_db();
    let out = coach_import(
        &server,
        &db,
        args(&[
            "--chesscom",
            USER,
            "--max",
            "2",
            "--since",
            "2000-01-01",
            "--pgn",
        ]),
        Some("me@example.com"),
    )
    .await;
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(
        String::from_utf8(out.stdout)
            .unwrap()
            .matches("[Event ")
            .count(),
        2
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn s2_18_without_a_contact_email_nothing_is_requested() {
    let server = server().await;
    let (_dir, db) = new_db();
    let out = coach_import(&server, &db, args(&["--lichess", "DrNykterstein"]), None).await;
    assert!(!out.status.success());
    assert!(
        stderr(&out).contains("no contact email") && stderr(&out).contains("COACH_CONTACT_EMAIL"),
        "{}",
        stderr(&out)
    );
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn an_unknown_user_fails_and_names_the_site_and_user() {
    let server = server().await;
    let (_dir, db) = new_db();
    let out = coach_import(
        &server,
        &db,
        args(&["--lichess", "ghost-user"]),
        Some("me@example.com"),
    )
    .await;
    assert!(!out.status.success());
    assert!(
        stderr(&out).contains("Lichess") && stderr(&out).contains("ghost-user"),
        "{}",
        stderr(&out)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn no_user_given_is_a_usage_error_with_a_hint() {
    let server = server().await;
    let (_dir, db) = new_db();
    let out = coach_import(&server, &db, args(&[]), Some("me@example.com")).await;
    assert!(!out.status.success());
    assert!(stderr(&out).contains("--lichess"));
}

#[tokio::test(flavor = "multi_thread")]
async fn s3_11_import_saves_and_prints_new_count() {
    let server = server().await;
    let (_dir, db) = new_db();
    let out = coach_import(
        &server,
        &db,
        args(&["--lichess", "DrNykterstein"]),
        Some("me@example.com"),
    )
    .await;
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(out.stdout.is_empty(), "no PGN unless --pgn is given");
    assert!(
        stderr(&out).contains("lichess: 3 new games (3 fetched, 0 skipped)"),
        "{}",
        stderr(&out)
    );
    assert!(db.exists(), "the database file was created");
}

#[tokio::test(flavor = "multi_thread")]
async fn s3_12_import_uses_the_stored_cursor() {
    let server = server().await;
    let (_dir, db) = new_db();
    let email = Some("me@example.com");
    coach_import(&server, &db, args(&["--lichess", "DrNykterstein"]), email).await;
    server.reset().await; // forget the first run's requests, keep nothing mounted
    // the second run must ask for games after the newest one saved (`since` in milliseconds)
    Mock::given(method("GET"))
        .and(path("/api/games/user/DrNykterstein"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(Vec::new()))
        .mount(&server)
        .await;
    let out = coach_import(&server, &db, args(&["--lichess", "DrNykterstein"]), email).await;
    assert!(out.status.success(), "{}", stderr(&out));
    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
    let since: i64 = requests[0]
        .url
        .query_pairs()
        .find(|(k, _)| k == "since")
        .map(|(_, v)| v.parse().unwrap())
        .expect("a since parameter from the stored cursor");
    assert!(since > 1_000_000_000_000, "milliseconds, got {since}");
    // a different username does not inherit the cursor
    server.reset().await;
    Mock::given(method("GET"))
        .and(path("/api/games/user/OtherPlayer"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(Vec::new()))
        .mount(&server)
        .await;
    coach_import(&server, &db, args(&["--lichess", "OtherPlayer"]), email).await;
    let requests = server.received_requests().await.unwrap();
    assert!(
        requests[0].url.query_pairs().all(|(k, _)| k != "since"),
        "{:?}",
        requests[0].url
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn s3_13_games_lists_latest_20_newest_first() {
    let server = server().await;
    let (_dir, db) = new_db();
    let email = Some("me@example.com");
    // an empty database says how to get games
    let empty = coach_games(&db).await;
    assert!(empty.status.success());
    assert!(String::from_utf8_lossy(&empty.stdout).contains("coach import"));
    let out = coach_import(
        &server,
        &db,
        args(&["--lichess", "DrNykterstein", "--chesscom", USER]),
        email,
    )
    .await;
    assert!(out.status.success(), "{}", stderr(&out));
    let listed = coach_games(&db).await;
    assert!(listed.status.success());
    let text = String::from_utf8(listed.stdout).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 6, "{text}");
    let dates: Vec<&str> = lines.iter().map(|l| &l[..16]).collect();
    let mut sorted = dates.clone();
    sorted.sort_unstable_by(|a, b| b.cmp(a));
    assert_eq!(dates, sorted, "newest first:\n{text}");
    assert!(
        text.contains("lichess") && text.contains("chesscom"),
        "{text}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn s3_14_import_twice_then_games() {
    let server = server().await;
    let (_dir, db) = new_db();
    let email = Some("me@example.com");
    let first = coach_import(&server, &db, args(&["--lichess", "DrNykterstein"]), email).await;
    assert!(stderr(&first).contains("3 new games"), "{}", stderr(&first));
    // asking for everything again (as --since 2000-01-01) fetches the games but saves none
    let second = coach_import(
        &server,
        &db,
        args(&["--lichess", "DrNykterstein", "--since", "2000-01-01"]),
        email,
    )
    .await;
    assert!(second.status.success(), "{}", stderr(&second));
    assert!(
        stderr(&second).contains("lichess: 0 new games (3 fetched"),
        "{}",
        stderr(&second)
    );
    // and without --since the cursor makes the next run start at the newest game: nothing new
    let third = coach_import(&server, &db, args(&["--lichess", "DrNykterstein"]), email).await;
    assert!(
        stderr(&third).contains("lichess: 0 new games (1 fetched"),
        "{}",
        stderr(&third)
    );
    let listed = coach_games(&db).await;
    assert_eq!(String::from_utf8(listed.stdout).unwrap().lines().count(), 3);
}

#[tokio::test(flavor = "multi_thread")]
async fn s3_10_a_bad_database_path_is_a_clear_error() {
    let server = server().await;
    let dir = tempfile::tempdir().unwrap();
    // the "database" is a directory
    let out = coach_import(
        &server,
        dir.path(),
        args(&["--lichess", "DrNykterstein"]),
        Some("me@example.com"),
    )
    .await;
    assert!(!out.status.success());
    assert!(stderr(&out).contains("database"), "{}", stderr(&out));
    assert!(
        server.received_requests().await.unwrap().is_empty(),
        "nothing fetched without a database"
    );
    let games = coach_games(dir.path()).await;
    assert!(!games.status.success());
    assert!(String::from_utf8_lossy(&games.stderr).contains("coach games:"));
}
