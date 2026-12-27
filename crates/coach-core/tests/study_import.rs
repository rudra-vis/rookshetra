//! Study-game import through a store (Step 10w): the same file twice, a bad game, a file too big.
#![cfg(feature = "testing")]
#![allow(clippy::unwrap_used)]

use coach_core::fakes::FakeStore;
use coach_core::model::UserId;
use coach_core::study::*;
use time::{Date, Month, OffsetDateTime, Time};

const A: &str = include_str!("fixtures/lichess_1.pgn");
const B: &str = include_str!("fixtures/chesscom_1.pgn");
const C: &str = include_str!("fixtures/lichess_2.pgn");

fn now() -> OffsetDateTime {
    OffsetDateTime::new_utc(
        Date::from_calendar_date(2026, Month::November, 23).unwrap(),
        Time::MIDNIGHT,
    )
}
fn user() -> UserId {
    UserId("local".into())
}
fn file(parts: &[&str]) -> String {
    parts.join("\n\n")
}

#[tokio::test]
async fn s10w_2_importing_twice_adds_nothing_and_3_a_bad_game_is_reported() {
    let store = FakeStore::default();
    let broken = B.replacen("1. e4", "1. Qd4", 1);
    let text = file(&[A, &broken, C]);
    let first = import_pgn(&store, &user(), &text, now()).await.unwrap();
    assert_eq!((first.added, first.already_there), (2, 0));
    assert_eq!(first.failed.len(), 1);
    assert_eq!(first.failed[0].game, 2);
    assert!(first.summary().contains("2 added"));
    assert!(first.summary().contains("game 2"));
    let again = import_pgn(&store, &user(), &text, now()).await.unwrap();
    assert_eq!((again.added, again.already_there), (0, 2));
    assert!(again.summary().contains("2 already there"));
}

#[tokio::test]
async fn s10w_5_a_file_that_is_too_big_or_too_long_saves_nothing() {
    let store = FakeStore::default();
    let many = vec![C; MAX_GAMES + 1].join("\n\n");
    assert_eq!(
        import_pgn(&store, &user(), &many, now()).await,
        Err(ImportError::TooMany(MAX_GAMES + 1))
    );
    let big = format!("{A}\n{{{}}}", "x".repeat(MAX_BYTES));
    assert!(matches!(
        import_pgn(&store, &user(), &big, now()).await,
        Err(ImportError::TooLarge(_))
    ));
    assert_eq!(
        import_pgn(&store, &user(), " \n\n", now()).await,
        Err(ImportError::NoGames)
    );
    let after = import_pgn(&store, &user(), A, now()).await.unwrap();
    assert_eq!(
        after.added, 1,
        "the store was untouched by the refused files"
    );
}

#[tokio::test]
async fn s10i_mutants_a_file_of_exactly_the_limit_is_accepted() {
    // exactly MAX_BYTES bytes (padded with spaces) and exactly MAX_GAMES games are still fine
    let store = FakeStore::default();
    let padded = format!("{A}{}", " ".repeat(MAX_BYTES - A.len()));
    assert_eq!(padded.len(), MAX_BYTES);
    let report = import_pgn(&store, &user(), &padded, now()).await.unwrap();
    assert_eq!(report.added, 1);
    let many = vec![C; MAX_GAMES].join("\n\n");
    let report = import_pgn(&store, &user(), &many, now()).await.unwrap();
    assert_eq!(report.added + report.already_there, MAX_GAMES);
}
