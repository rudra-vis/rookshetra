//! Importing games over the GameSource and Store ports with the fakes (moved here from the CLI
//! in Step 7, so the desktop app shares the code).
#![cfg(feature = "testing")]
// Integration tests may unwrap: a panic is the failure report.
#![allow(clippy::unwrap_used)]

use coach_core::error::{SourceError, StoreError};
use coach_core::fakes::{FakeSource, FakeStore};
use coach_core::model::{LOCAL_USER, Page, RawGame, SourceName as Site, UserId};
use coach_core::ports::Store;
use coach_core::sync::{SyncError, SyncEvent, Synced, sync_source};
use std::sync::Mutex;
use time::OffsetDateTime;

const TEN_PLIES: &str = "1. e4 e5 2. Nf3 Nc6 3. Bb5 a6 4. Ba4 Nf6 5. O-O Be7 *";

fn long_game(id: &str, secs: i64) -> RawGame {
    RawGame {
        source_id: id.into(),
        pgn: format!("[White \"Ann\"]\n[Black \"Bob\"]\n\n{TEN_PLIES}\n"),
        played_at: OffsetDateTime::from_unix_timestamp(secs).unwrap(),
    }
}

fn local() -> UserId {
    UserId(LOCAL_USER.into())
}

async fn sync(
    store: &FakeStore,
    source: &FakeSource,
    name: &str,
    since: Option<OffsetDateTime>,
) -> Result<Synced, SyncError> {
    sync_source(store, &local(), source, name, since, &|_| {}).await
}

#[tokio::test]
async fn s3_11_sync_saves_new_games_and_moves_the_cursor() {
    let store = FakeStore::default();
    // the fake site knows the user under both spellings, as the real sites do
    let games = || {
        vec![
            long_game("a", 100),
            long_game("b", 300),
            long_game("c", 200),
        ]
    };
    let source = FakeSource::new(Site::Lichess)
        .with_user("ann", games())
        .with_user("ANN", games());
    let first = sync(&store, &source, "ann", None).await.unwrap();
    assert_eq!((first.fetched, first.new, first.skipped), (3, 3, 0));
    assert_eq!(first.raw.len(), 3);
    let cursor = store
        .sync_state(&local(), Site::Lichess)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(cursor.last_played_at.unix_timestamp(), 300);
    assert_eq!(cursor.username, "ann");
    // a second run asks only for games after the cursor
    let second = sync(&store, &source, "ANN", None).await.unwrap();
    assert_eq!(
        (second.fetched, second.new),
        (1, 0),
        "the cursor matches the name ignoring case; only the newest game, one second back, is re-fetched"
    );
}

#[tokio::test]
async fn s3_12_an_older_explicit_since_never_moves_the_cursor_back() {
    let store = FakeStore::default();
    let source = FakeSource::new(Site::Lichess)
        .with_user("ann", vec![long_game("a", 100), long_game("b", 300)]);
    sync(&store, &source, "ann", None).await.unwrap();
    let since = OffsetDateTime::from_unix_timestamp(0).unwrap();
    let again = sync(&store, &source, "ann", Some(since)).await.unwrap();
    assert_eq!(
        (again.fetched, again.new),
        (2, 0),
        "re-fetched, nothing new"
    );
    let cursor = store
        .sync_state(&local(), Site::Lichess)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(cursor.last_played_at.unix_timestamp(), 300);
}

#[tokio::test]
async fn s3_12_another_username_does_not_inherit_the_cursor() {
    let store = FakeStore::default();
    let source = FakeSource::new(Site::Lichess)
        .with_user("ann", vec![long_game("a", 500)])
        .with_user("bea", vec![long_game("z", 100)]);
    sync(&store, &source, "ann", None).await.unwrap();
    let bea = sync(&store, &source, "bea", None).await.unwrap();
    assert_eq!(
        bea.new, 1,
        "bea's older game is fetched, not hidden behind ann's cursor"
    );
    let cursor = store
        .sync_state(&local(), Site::Lichess)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        (
            cursor.username.as_str(),
            cursor.last_played_at.unix_timestamp()
        ),
        ("bea", 100)
    );
}

#[tokio::test]
async fn s3_11_games_that_cannot_be_stored_are_counted_and_do_not_block_the_cursor() {
    let store = FakeStore::default();
    let short = RawGame {
        pgn: "[White \"Ann\"]\n[Black \"Bob\"]\n\n1. e4 e5 *\n".into(),
        ..long_game("short", 900)
    };
    let source = FakeSource::new(Site::ChessCom).with_user("ann", vec![long_game("a", 100), short]);
    let done = sync(&store, &source, "ann", None).await.unwrap();
    assert_eq!((done.fetched, done.new, done.skipped), (2, 1, 1));
    assert_eq!(done.skipped_games.len(), 1);
    assert_eq!(done.skipped_games[0].0, "short");
    assert!(!done.skipped_games[0].1.is_empty(), "the reason is named");
    let cursor = store
        .sync_state(&local(), Site::ChessCom)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(cursor.last_played_at.unix_timestamp(), 900);
    let page = Page {
        offset: 0,
        limit: 10,
    };
    assert_eq!(store.games(&local(), page).await.unwrap().len(), 1);
}

#[tokio::test]
async fn s3_11_a_failed_fetch_changes_nothing_and_names_the_site_and_user() {
    let store = FakeStore::default();
    let source = FakeSource::new(Site::Lichess).rate_limited();
    let err = sync(&store, &source, "ann", None).await.unwrap_err();
    assert!(
        matches!(
            &err,
            SyncError::Fetch { site: Site::Lichess, user, cause: SourceError::RateLimited { .. } }
                if user == "ann"
        ),
        "{err:?}"
    );
    assert!(err.to_string().starts_with("Lichess ann: "), "{err}");
    assert_eq!(
        store.sync_state(&local(), Site::Lichess).await.unwrap(),
        None
    );
    let ghost = FakeSource::new(Site::Lichess);
    let err = sync(&store, &ghost, "ghost", None).await.unwrap_err();
    assert!(
        err.to_string().contains("Lichess") && err.to_string().contains("ghost"),
        "{err}"
    );
}

#[tokio::test]
async fn s3_11_newer_games_move_an_existing_cursor_forward() {
    let store = FakeStore::default();
    let first = FakeSource::new(Site::Lichess).with_user("ann", vec![long_game("a", 100)]);
    sync(&store, &first, "ann", None).await.unwrap();
    let both = FakeSource::new(Site::Lichess)
        .with_user("ann", vec![long_game("a", 100), long_game("b", 300)]);
    let done = sync(&store, &both, "ann", None).await.unwrap();
    assert_eq!(done.new, 1);
    let cursor = store
        .sync_state(&local(), Site::Lichess)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(cursor.last_played_at.unix_timestamp(), 300);
}

#[tokio::test]
async fn s3_12_a_since_equal_to_the_cursor_is_not_a_gap_so_the_cursor_moves() {
    let store = FakeStore::default();
    let first = FakeSource::new(Site::Lichess).with_user("ann", vec![long_game("a", 100)]);
    sync(&store, &first, "ann", None).await.unwrap();
    let more = FakeSource::new(Site::Lichess)
        .with_user("ann", vec![long_game("a", 100), long_game("c", 500)]);
    // asking from exactly the cursor leaves nothing in between, so the cursor may advance
    let at_cursor = OffsetDateTime::from_unix_timestamp(100).unwrap();
    let done = sync(&store, &more, "ann", Some(at_cursor)).await.unwrap();
    assert_eq!(done.new, 1);
    let cursor = store
        .sync_state(&local(), Site::Lichess)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(cursor.last_played_at.unix_timestamp(), 500);
}

#[tokio::test]
async fn s3_12_a_since_after_the_cursor_leaves_the_cursor_alone() {
    let store = FakeStore::default();
    let source = FakeSource::new(Site::Lichess).with_user(
        "ann",
        vec![
            long_game("a", 100),
            long_game("b", 500),
            long_game("c", 900),
        ],
    );
    // import only the first game, then ask for games after 400: that skips b
    let first = OffsetDateTime::from_unix_timestamp(0).unwrap();
    let only_a = FakeSource::new(Site::Lichess).with_user("ann", vec![long_game("a", 100)]);
    sync(&store, &only_a, "ann", Some(first)).await.unwrap();
    let later = OffsetDateTime::from_unix_timestamp(400).unwrap();
    let done = sync(&store, &source, "ann", Some(later)).await.unwrap();
    assert_eq!(done.new, 2);
    let cursor = store
        .sync_state(&local(), Site::Lichess)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        cursor.last_played_at.unix_timestamp(),
        100,
        "b (500) is still before the cursor's gap"
    );
}

#[tokio::test]
async fn s7_6_progress_events_say_how_many_were_fetched_and_how_many_are_done() {
    let store = FakeStore::default();
    let short = RawGame {
        pgn: "[White \"Ann\"]\n[Black \"Bob\"]\n\n1. e4 e5 *\n".into(),
        ..long_game("short", 50)
    };
    let source = FakeSource::new(Site::Lichess)
        .with_user("ann", vec![short, long_game("a", 100), long_game("b", 200)]);
    let events = Mutex::new(Vec::new());
    let on_event = |e: SyncEvent| events.lock().unwrap().push(e);
    sync_source(&store, &local(), &source, "ann", None, &on_event)
        .await
        .unwrap();
    assert_eq!(
        *events.lock().unwrap(),
        vec![
            SyncEvent::Fetched { total: 3 },
            SyncEvent::Saved { done: 1, total: 3 },
            SyncEvent::Saved { done: 2, total: 3 },
            SyncEvent::Saved { done: 3, total: 3 },
        ],
        "a skipped game still counts as looked at"
    );
}

#[tokio::test]
async fn s7_6_no_games_means_one_event_and_no_cursor() {
    let store = FakeStore::default();
    let source = FakeSource::new(Site::Lichess).with_user("ann", vec![]);
    let events = Mutex::new(Vec::new());
    let on_event = |e: SyncEvent| events.lock().unwrap().push(e);
    let done = sync_source(&store, &local(), &source, "ann", None, &on_event)
        .await
        .unwrap();
    assert_eq!((done.fetched, done.new), (0, 0));
    assert_eq!(
        *events.lock().unwrap(),
        vec![SyncEvent::Fetched { total: 0 }]
    );
    assert_eq!(
        store.sync_state(&local(), Site::Lichess).await.unwrap(),
        None
    );
}

#[tokio::test]
async fn s7_12_a_failed_save_names_the_game_and_leaves_the_cursor_where_it_was() {
    let store = FakeStore::default();
    let source = FakeSource::new(Site::Lichess)
        .with_user("ann", vec![long_game("a", 100), long_game("b", 200)]);
    // the first game is saved, the second one fails
    sync(&store, &source, "ann", None).await.unwrap();
    let source = FakeSource::new(Site::Lichess)
        .with_user("ann", vec![long_game("c", 300), long_game("d", 400)]);
    store.fail_next_game_writes(1);
    let err = sync(&store, &source, "ann", None).await.unwrap_err();
    assert!(
        matches!(&err, SyncError::Save { site: Site::Lichess, id, .. } if id == "c"),
        "{err:?}"
    );
    assert!(err.to_string().starts_with("Lichess game c: "), "{err}");
    let cursor = store
        .sync_state(&local(), Site::Lichess)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        cursor.last_played_at.unix_timestamp(),
        200,
        "the cursor moves only after every game was saved"
    );
    // the next run retries the same games
    let again = sync(&store, &source, "ann", None).await.unwrap();
    assert_eq!(again.new, 2);
}

#[test]
fn s7_12_store_errors_convert_and_keep_their_message() {
    let err: SyncError = StoreError::Backend("disk full".into()).into();
    assert_eq!(err.to_string(), "store backend failed: disk full");
}
