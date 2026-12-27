//! Step 5, real engine: analyse the real games in coach-core's fixtures end to end.
//! `make check-live` runs it; it needs `make stockfish`.

// Integration tests may unwrap: a panic is the failure report.
#![allow(clippy::unwrap_used)]

use assert_cmd::Command;
use coach_adapters::sqlite::SqliteStore;
use coach_core::model::*;
use coach_core::pgn::parse_games;
use coach_core::ports::Store;
use predicates::prelude::*;
use std::path::PathBuf;
use time::OffsetDateTime;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
#[ignore = "live: needs the real Stockfish: run `make stockfish`, then `make check-live`"]
fn s5_13_real_games_are_analysed_reported_and_compared() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("coach.db");
    let fixtures = root().join("crates/coach-core/tests/fixtures");
    let mut saved = 0;
    let rt = tokio::runtime::Runtime::new().unwrap();
    rt.block_on(async {
        let store = SqliteStore::open(&db).await.unwrap();
        for name in [
            "lichess_1",
            "lichess_2",
            "lichess_3",
            "lichess_4",
            "chesscom_1",
            "chesscom_2",
            "chesscom_3",
            "chesscom_4",
            "chesscom_5",
        ] {
            let text = std::fs::read_to_string(fixtures.join(format!("{name}.pgn"))).unwrap();
            let source = if name.starts_with("lichess") {
                SourceName::Lichess
            } else {
                SourceName::ChessCom
            };
            let first = parse_games(&text).into_iter().next().unwrap().unwrap();
            // the user is whoever played White, so every game has a colour to label
            let raw = RawGame {
                source_id: name.into(),
                pgn: text,
                played_at: OffsetDateTime::from_unix_timestamp(1_700_000_000 + saved).unwrap(),
            };
            let game = StoredGame::from_raw(&UserId(LOCAL_USER.into()), source, &raw, &first.white)
                .unwrap();
            store.save_game(&game).await.unwrap();
            saved += 1;
        }
    });
    assert_eq!(saved, 9);

    let coach = |args: &[&str]| {
        let mut c = Command::cargo_bin("coach").unwrap();
        c.current_dir(root()).args(args).arg("--db").arg(&db);
        c
    };
    coach(&["analyze", "--all", "--depth", "10"])
        .assert()
        .success()
        .stdout(predicate::str::contains("analysed 9 games"));
    let out = coach(&["report"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let text = String::from_utf8(out).unwrap();
    println!("{text}");
    assert!(
        text.contains("played") && text.contains("best") && text.contains("worst"),
        "{text}"
    );
    coach(&["compare-lichess"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Lichess"));
    // the rerun is free
    coach(&["analyze", "--all", "--depth", "10"])
        .assert()
        .success()
        .stdout(predicate::str::contains("0 positions searched"));
    if let Some(keep) = std::env::var_os("COACH_KEEP_DB") {
        std::fs::copy(&db, keep).unwrap();
    }
}
