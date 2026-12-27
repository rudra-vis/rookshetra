//! The details backfill (Step 10e) counts exactly the games it filled in and leaves nothing behind.
#![cfg(feature = "testing")]
#![allow(clippy::unwrap_used)]

use coach_core::details::backfill_details;
use coach_core::fakes::FakeStore;
use coach_core::model::{GameId, UserId};
use coach_core::ports::Store;
use coach_core::study::import_pgn;
use time::{Date, Month, OffsetDateTime, Time};

const A: &str = include_str!("fixtures/lichess_1.pgn");
const B: &str = include_str!("fixtures/chesscom_1.pgn");
const C: &str = include_str!("fixtures/lichess_2.pgn");

#[tokio::test]
async fn s10i_mutants_backfill_counts_the_games_it_filled_and_a_second_run_changes_nothing() {
    let store = FakeStore::default();
    let now = OffsetDateTime::new_utc(
        Date::from_calendar_date(2026, Month::November, 23).unwrap(),
        Time::MIDNIGHT,
    );
    let text = [A, B, C].join("\n\n");
    let report = import_pgn(&store, &UserId("local".into()), &text, now)
        .await
        .unwrap();
    assert_eq!(report.added, 3);
    // games saved with their details: nothing to do
    assert_eq!(backfill_details(&store).await.unwrap(), 0);
    for id in 1..=3 {
        store.forget_details(GameId(id));
    }
    assert_eq!(store.games_without_details(10).await.unwrap().len(), 3);
    assert_eq!(backfill_details(&store).await.unwrap(), 3);
    assert!(store.games_without_details(10).await.unwrap().is_empty());
    assert_eq!(backfill_details(&store).await.unwrap(), 0);
}

#[tokio::test]
async fn s10bk_11_the_code_comes_from_the_book_and_the_sites_tag_only_when_the_book_is_silent() {
    let store = FakeStore::default();
    let now = OffsetDateTime::new_utc(
        Date::from_calendar_date(2026, Month::November, 23).unwrap(),
        Time::MIDNIGHT,
    );
    // the site's code does not belong to what was played: the book says which line this is
    let played = "[White \"rival7\"]\n[Black \"rival8\"]\n[ECO \"B02\"]\n[Result \"1-0\"]\n\n1. e4 d5 2. exd5 Qxd5 3. Nc3 Qa5 4. d4 Nf6 5. Nf3 Bf5 1-0\n";
    let odd = "[White \"rival7\"]\n[Black \"rival8\"]\n[ECO \"A00\"]\n[Result \"*\"]\n\n*\n";
    let report = import_pgn(&store, &UserId("local".into()), played, now)
        .await
        .unwrap();
    assert_eq!(report.added, 1, "{report:?}");
    let one = store.games_with_unchecked_code(10).await.unwrap();
    assert!(one.is_empty(), "a new game has the book's code already");
    store.forget_code(GameId(1), "B02");
    assert_eq!(
        coach_core::details::backfill_codes(&store).await.unwrap(),
        1
    );
    let game = store
        .game(&UserId("local".into()), GameId(1))
        .await
        .unwrap();
    assert_eq!(game.opening_eco.as_deref(), Some("B01"));
    assert_eq!(
        coach_core::details::backfill_codes(&store).await.unwrap(),
        0
    );
    // no move, so the book knows nothing: the site's own tag stays
    assert_eq!(
        coach_core::details::opening_code(odd, &[]),
        Some("A00".to_owned())
    );
}
