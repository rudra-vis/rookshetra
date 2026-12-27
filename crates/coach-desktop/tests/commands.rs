//! Step 7: the functions behind the UI's commands, run as plain functions against the fakes.
// Integration tests may unwrap: a panic is the failure report.
#![allow(clippy::unwrap_used)]

use coach_api::{ApiError, GamePage, ImportProgress, Settings, Site};
use coach_core::error::{SourceError, StoreError};
use coach_core::fakes::{FakeSource, FakeStore};
use coach_core::model::{LOCAL_USER, RawGame, SourceName, UserId};
use coach_core::sync::SyncError;
use coach_desktop::commands::{
    api_error, contact_email, list_game_cards, list_games, run_import, search_facets, search_games,
};
use std::sync::Mutex;
use time::OffsetDateTime;

const TEN_PLIES: &str = "1. e4 e5 2. Nf3 Nc6 3. Bb5 a6 4. Ba4 Nf6 5. O-O Be7 *";

fn game(id: &str, secs: i64) -> RawGame {
    RawGame {
        source_id: id.into(),
        pgn: format!("[White \"ann\"]\n[Black \"bob\"]\n\n{TEN_PLIES}\n"),
        played_at: OffsetDateTime::from_unix_timestamp(secs).unwrap(),
    }
}

fn local() -> UserId {
    UserId(LOCAL_USER.into())
}

fn names(lichess: &str, chesscom: &str) -> Settings {
    Settings {
        lichess_username: lichess.into(),
        chesscom_username: chesscom.into(),
        contact_email: String::new(),
        ..Settings::default()
    }
}

fn page(offset: u32, limit: u32) -> GamePage {
    GamePage { offset, limit }
}

#[tokio::test]
async fn s7_4_list_games_is_newest_import_first_and_paged() {
    let store = FakeStore::default();
    let lichess = FakeSource::new(SourceName::Lichess)
        .with_user("ann", vec![game("a", 100), game("b", 200), game("c", 300)]);
    let none = FakeSource::new(SourceName::ChessCom);
    run_import(
        &store,
        &local(),
        &names("ann", ""),
        &lichess,
        &none,
        &|_| {},
    )
    .await
    .unwrap();
    let all = list_games(&store, &local(), page(0, 10)).await.unwrap();
    assert_eq!(all.total, 3);
    assert_eq!(all.games.len(), 3);
    // saved oldest first, listed most recently saved first
    assert_eq!(
        all.games.iter().map(|g| g.played_at).collect::<Vec<_>>(),
        vec![300, 200, 100]
    );
    assert!(
        all.games
            .iter()
            .all(|g| g.site == Site::Lichess && g.plies == 10)
    );
    assert_eq!(all.games[0].my_color.as_deref(), Some("white"));
    let second = list_games(&store, &local(), page(1, 1)).await.unwrap();
    assert_eq!(second.total, 3, "the total counts every game, not the page");
    assert_eq!(second.games.len(), 1);
    assert_eq!(second.games[0].played_at, 200);
    let past = list_games(&store, &local(), page(5, 10)).await.unwrap();
    assert!(past.games.is_empty());
    let none = list_games(&store, &local(), page(0, 0)).await.unwrap();
    assert!(none.games.is_empty() && none.total == 3);
}

#[tokio::test]
async fn s7_4_list_games_for_a_user_without_games_is_empty_and_private() {
    let store = FakeStore::default();
    let empty = list_games(&store, &local(), page(0, 10)).await.unwrap();
    assert_eq!((empty.games.len(), empty.total), (0, 0));
    let lichess = FakeSource::new(SourceName::Lichess).with_user("ann", vec![game("a", 100)]);
    let other = FakeSource::new(SourceName::ChessCom);
    run_import(
        &store,
        &local(),
        &names("ann", ""),
        &lichess,
        &other,
        &|_| {},
    )
    .await
    .unwrap();
    let someone = UserId("someone".into());
    assert_eq!(
        list_games(&store, &someone, page(0, 10))
            .await
            .unwrap()
            .total,
        0
    );
}

#[tokio::test]
async fn s7_6_an_import_reports_each_step_for_each_site_in_order() {
    let store = FakeStore::default();
    let lichess =
        FakeSource::new(SourceName::Lichess).with_user("ann", vec![game("a", 100), game("b", 200)]);
    let chesscom = FakeSource::new(SourceName::ChessCom).with_user("annc", vec![game("z", 50)]);
    let events = Mutex::new(Vec::new());
    let on_progress = |p: ImportProgress| events.lock().unwrap().push(p);
    let summary = run_import(
        &store,
        &local(),
        &names("ann", "annc"),
        &lichess,
        &chesscom,
        &on_progress,
    )
    .await
    .unwrap();
    assert_eq!(summary.sites.len(), 2);
    assert_eq!(
        (
            summary.sites[0].site,
            summary.sites[0].fetched,
            summary.sites[0].new,
            summary.sites[0].skipped
        ),
        (Site::Lichess, 2, 2, 0)
    );
    assert_eq!(
        (summary.sites[1].site, summary.sites[1].new),
        (Site::ChessCom, 1)
    );
    let li = Site::Lichess;
    let cc = Site::ChessCom;
    assert_eq!(
        *events.lock().unwrap(),
        vec![
            ImportProgress::Fetching { site: li },
            ImportProgress::Fetched { site: li, total: 2 },
            ImportProgress::Saving {
                site: li,
                done: 1,
                total: 2
            },
            ImportProgress::Saving {
                site: li,
                done: 2,
                total: 2
            },
            ImportProgress::Fetching { site: cc },
            ImportProgress::Fetched { site: cc, total: 1 },
            ImportProgress::Saving {
                site: cc,
                done: 1,
                total: 1
            },
        ]
    );
}

#[tokio::test]
async fn s7_6_only_the_sites_with_a_name_are_asked() {
    let store = FakeStore::default();
    // the Chess.com fake has no user at all: asking it would fail
    let lichess = FakeSource::new(SourceName::Lichess).with_user("ann", vec![game("a", 1)]);
    let chesscom = FakeSource::new(SourceName::ChessCom);
    let summary = run_import(
        &store,
        &local(),
        &names("ann", ""),
        &lichess,
        &chesscom,
        &|_| {},
    )
    .await
    .unwrap();
    assert_eq!(summary.sites.len(), 1);
    let summary = run_import(
        &store,
        &local(),
        &names("", "x"),
        &lichess,
        &chesscom,
        &|_| {},
    )
    .await;
    assert_eq!(summary.unwrap_err().code, "user_not_found");
}

#[tokio::test]
async fn s7_2_one_site_failing_does_not_hide_what_the_other_one_saved() {
    let store = FakeStore::default();
    let lichess =
        FakeSource::new(SourceName::Lichess).with_user("ann", vec![game("a", 100), game("b", 200)]);
    // the Chess.com fake has no such player
    let chesscom = FakeSource::new(SourceName::ChessCom);
    let summary = run_import(
        &store,
        &local(),
        &names("ann", "ghost"),
        &lichess,
        &chesscom,
        &|_| {},
    )
    .await
    .unwrap();
    assert_eq!(summary.sites.len(), 1);
    assert_eq!(
        (summary.sites[0].site, summary.sites[0].new),
        (Site::Lichess, 2)
    );
    assert_eq!(summary.failures.len(), 1);
    assert_eq!(summary.failures[0].site, Site::ChessCom);
    assert_eq!(summary.failures[0].error.code, "user_not_found");
    assert!(summary.failures[0].error.message.contains("ghost"));
    assert_eq!(
        list_games(&store, &local(), page(0, 10))
            .await
            .unwrap()
            .total,
        2
    );
}

#[tokio::test]
async fn s7_2_when_every_site_fails_the_first_failure_is_the_error() {
    let store = FakeStore::default();
    let limited = FakeSource::new(SourceName::Lichess).rate_limited();
    let missing = FakeSource::new(SourceName::ChessCom);
    let err = run_import(
        &store,
        &local(),
        &names("ann", "ghost"),
        &limited,
        &missing,
        &|_| {},
    )
    .await
    .unwrap_err();
    assert_eq!(err.code, "rate_limited", "Lichess is asked first");
}

#[tokio::test]
async fn s7_2_a_failing_first_site_still_lets_the_second_one_run() {
    let store = FakeStore::default();
    let limited = FakeSource::new(SourceName::Lichess).rate_limited();
    let chesscom = FakeSource::new(SourceName::ChessCom).with_user("annc", vec![game("z", 50)]);
    let summary = run_import(
        &store,
        &local(),
        &names("ann", "annc"),
        &limited,
        &chesscom,
        &|_| {},
    )
    .await
    .unwrap();
    assert_eq!(summary.sites.len(), 1);
    assert_eq!(summary.sites[0].site, Site::ChessCom);
    assert_eq!(summary.failures[0].site, Site::Lichess);
    assert_eq!(summary.failures[0].error.code, "rate_limited");
}

#[tokio::test]
async fn s7_2_without_any_name_there_is_nothing_to_import_and_a_clear_error() {
    let store = FakeStore::default();
    let a = FakeSource::new(SourceName::Lichess);
    let b = FakeSource::new(SourceName::ChessCom);
    let err = run_import(&store, &local(), &names("", ""), &a, &b, &|_| {})
        .await
        .unwrap_err();
    assert_eq!(err.code, "no_username");
    assert!(err.message.contains("Lichess or Chess.com"), "{err}");
}

#[tokio::test]
async fn s7_2_a_failing_site_stops_the_import_with_its_reason() {
    let store = FakeStore::default();
    let limited = FakeSource::new(SourceName::Lichess).rate_limited();
    let other = FakeSource::new(SourceName::ChessCom);
    let events = Mutex::new(Vec::new());
    let on_progress = |p: ImportProgress| events.lock().unwrap().push(p);
    let err = run_import(
        &store,
        &local(),
        &names("ann", ""),
        &limited,
        &other,
        &on_progress,
    )
    .await
    .unwrap_err();
    assert_eq!(err.code, "rate_limited");
    assert_eq!(
        *events.lock().unwrap(),
        vec![ImportProgress::Fetching {
            site: Site::Lichess
        }],
        "nothing was fetched, so nothing else is reported"
    );
}

#[test]
fn s7_2_every_failure_has_a_stable_code_and_a_sentence() {
    let fetch = |site, cause| SyncError::Fetch {
        site,
        user: "ghost".into(),
        cause,
    };
    let e = api_error(&fetch(
        SourceName::Lichess,
        SourceError::UserNotFound("ghost".into()),
    ));
    assert_eq!(e.code, "user_not_found");
    assert_eq!(
        e.message,
        "Lichess has no player called ghost. Check the spelling."
    );
    let e = api_error(&fetch(
        SourceName::ChessCom,
        SourceError::RateLimited {
            retry_after_secs: 60,
        },
    ));
    assert_eq!(e.code, "rate_limited");
    assert_eq!(
        e.message,
        "Chess.com asked us to slow down. Try again in 60 seconds."
    );
    let e = api_error(&fetch(
        SourceName::Lichess,
        SourceError::Failed("timeout".into()),
    ));
    assert_eq!(e.code, "source_failed");
    assert_eq!(e.message, "Lichess did not answer: timeout");
    let save = SyncError::Save {
        site: SourceName::Lichess,
        id: "g1".into(),
        cause: StoreError::Backend("disk full".into()),
    };
    assert_eq!(api_error(&save).code, "store_failed");
    assert!(api_error(&save).message.contains("disk full"));
    let store: SyncError = StoreError::Backend("locked".into()).into();
    assert_eq!(api_error(&store).code, "store_failed");
}

#[test]
fn s7_5_the_saved_email_wins_then_the_environment_then_a_clear_error() {
    let mut s = Settings::default();
    assert_eq!(
        contact_email(&s, Some("env@example.com".into())).unwrap(),
        "env@example.com"
    );
    s.contact_email = "me@example.com".into();
    assert_eq!(
        contact_email(&s, Some("env@example.com".into())).unwrap(),
        "me@example.com"
    );
    let none: ApiError = contact_email(&Settings::default(), None).unwrap_err();
    assert_eq!(none.code, "no_contact_email");
    assert!(none.message.contains("email address"), "{none}");
    let blank = contact_email(&Settings::default(), Some("  ".into())).unwrap_err();
    assert_eq!(blank.code, "no_contact_email");
}

// ---------- Step 10g: the Games screen's cards ----------

#[tokio::test]
async fn s10g_3_cards_come_newest_first_paged_with_the_total_and_say_which_game_failed() {
    use coach_api::CardState;
    use coach_core::ports::Store;
    let store = FakeStore::default();
    let lichess = FakeSource::new(SourceName::Lichess)
        .with_user("ann", vec![game("a", 100), game("b", 200), game("c", 300)]);
    let none = FakeSource::new(SourceName::ChessCom);
    run_import(
        &store,
        &local(),
        &names("ann", ""),
        &lichess,
        &none,
        &|_| {},
    )
    .await
    .unwrap();
    let ids = store.game_ids(&local()).await.unwrap();
    let all = list_game_cards(&store, &local(), page(0, 10), &[ids[0]])
        .await
        .unwrap();
    assert_eq!(all.total, 3);
    assert_eq!(
        all.cards.iter().map(|c| c.played_at).collect::<Vec<_>>(),
        vec![300, 200, 100],
        "most recently imported first, like the old list"
    );
    assert!(
        all.cards
            .iter()
            .all(|c| c.plies == 10 && c.final_fen.is_some())
    );
    assert!(all.cards.iter().all(|c| {
        c.site_url
            .as_deref()
            .is_some_and(|u| u.starts_with("https://lichess.org/"))
    }));
    let states: Vec<CardState> = all.cards.iter().map(|c| c.state).collect();
    assert_eq!(
        states,
        vec![CardState::Waiting, CardState::Waiting, CardState::Failed],
        "only the game that failed in this run says Failed"
    );
    let second = list_game_cards(&store, &local(), page(1, 1), &[])
        .await
        .unwrap();
    assert_eq!(
        (second.total, second.cards.len(), second.cards[0].played_at),
        (3, 1, 200)
    );
    let past = list_game_cards(&store, &local(), page(5, 10), &[])
        .await
        .unwrap();
    assert!(past.cards.is_empty() && past.total == 3);
}

// ---------- Step 10w: study games ----------

const FILE_A: &str = include_str!("../../coach-core/tests/fixtures/lichess_1.pgn");
const FILE_B: &str = include_str!("../../coach-core/tests/fixtures/chesscom_1.pgn");

#[tokio::test]
async fn s10w_9_a_file_becomes_study_cards_and_the_own_list_does_not_change() {
    use coach_desktop::commands::{import_pgn_file, list_study_cards};
    let store = FakeStore::default();
    let lichess = FakeSource::new(SourceName::Lichess).with_user("ann", vec![game("a", 100)]);
    let none = FakeSource::new(SourceName::ChessCom);
    run_import(
        &store,
        &local(),
        &names("ann", ""),
        &lichess,
        &none,
        &|_| {},
    )
    .await
    .unwrap();
    let before = list_game_cards(&store, &local(), page(0, 10), &[])
        .await
        .unwrap();
    let now = time::OffsetDateTime::from_unix_timestamp(1_700_000_000).unwrap();
    let text = format!("{FILE_A}\n\n{FILE_B}");
    let first = import_pgn_file(&store, &local(), &text, now).await.unwrap();
    assert_eq!(
        (first.added, first.already_there, first.failed.len()),
        (2, 0, 0)
    );
    let again = import_pgn_file(&store, &local(), &text, now).await.unwrap();
    assert_eq!((again.added, again.already_there), (0, 2));
    assert!(again.summary.contains("2 already there"));
    let study = list_study_cards(&store, &local(), page(0, 10), &[])
        .await
        .unwrap();
    assert_eq!(study.total, 2);
    assert!(study.cards.iter().all(|c| c.study && c.my_color.is_none()));
    let after = list_game_cards(&store, &local(), page(0, 10), &[])
        .await
        .unwrap();
    assert_eq!(before, after, "My games did not change");
    assert!(after.cards.iter().all(|c| !c.study));
}

#[tokio::test]
async fn s10w_5_a_file_that_is_too_big_or_empty_is_an_error_the_screen_can_show() {
    use coach_desktop::commands::import_pgn_file;
    let store = FakeStore::default();
    let now = time::OffsetDateTime::UNIX_EPOCH;
    let big = "x".repeat(coach_core::study::MAX_BYTES + 1);
    let err = import_pgn_file(&store, &local(), &big, now)
        .await
        .unwrap_err();
    assert_eq!(err.code, "file_too_large");
    let err = import_pgn_file(&store, &local(), "  \n", now)
        .await
        .unwrap_err();
    assert_eq!(err.code, "no_games_in_file");
    let many = vec![
        include_str!("../../coach-core/tests/fixtures/chesscom_short_abandoned.pgn");
        coach_core::study::MAX_GAMES + 1
    ]
    .join("\n\n");
    let err = import_pgn_file(&store, &local(), &many, now)
        .await
        .unwrap_err();
    assert_eq!(err.code, "too_many_games");
}

/// S10ab-12: the filter panel's command: the groups, the counts of a search, the canonical words
/// of what was typed, and a sort key that reorders the search.
#[tokio::test]
async fn s10ab_12_the_panel_command_returns_groups_counts_and_the_applied_words() {
    let store = FakeStore::default();
    let lichess = FakeSource::new(SourceName::Lichess)
        .with_user("ann", vec![game("a", 100), game("b", 200), game("c", 300)]);
    let none = FakeSource::new(SourceName::ChessCom);
    run_import(
        &store,
        &local(),
        &names("ann", ""),
        &lichess,
        &none,
        &|_| {},
    )
    .await
    .unwrap();
    let ctx = coach_core::search::SearchContext {
        today: time::Date::from_calendar_date(2026, time::Month::November, 23).unwrap(),
        offset: time::UtcOffset::UTC,
    };
    let all = search_facets(&store, &local(), "", &ctx).await.unwrap();
    assert_eq!((all.total, all.all), (3, 3));
    let kinds: Vec<&str> = all.groups.iter().map(|g| g.kind.as_str()).collect();
    assert_eq!(
        kinds,
        [
            "result", "colour", "speed", "opening", "ending", "date", "accuracy", "rating",
            "rival", "moves", "analysed", "starred", "has"
        ]
    );
    assert!(all.applied.is_empty());
    // typed words come back as their canonical words, and words not understood are kept apart
    let typed = search_facets(&store, &local(), "LOST vs ann blah analysed", &ctx)
        .await
        .unwrap();
    let words: Vec<(&str, &str)> = typed
        .applied
        .iter()
        .map(|a| (a.kind.as_str(), a.word.as_str()))
        .collect();
    assert_eq!(
        words,
        [
            ("result", "lost"),
            ("opponent", "vs ann"),
            ("analysed", "analysed")
        ]
    );
    assert_eq!(typed.not_understood, ["blah"]);
    assert_eq!(typed.view, "own");
    // the analysed group counts: none of the three games is analysed
    let analysed = typed.groups.iter().find(|g| g.kind == "analysed").unwrap();
    assert_eq!(
        analysed
            .values
            .iter()
            .map(|v| (v.label.as_str(), v.selected))
            .collect::<Vec<_>>(),
        [("Analysed", true), ("Not analysed", false)]
    );
    // a sort key reorders a search; an unknown key is newest first
    let newest = search_games(&store, &local(), "", &ctx, page(0, 10), "", &[])
        .await
        .unwrap();
    let oldest = search_games(&store, &local(), "", &ctx, page(0, 10), "oldest", &[])
        .await
        .unwrap();
    let ids = |r: &coach_api::GameSearchResult| r.cards.iter().map(|c| c.id).collect::<Vec<_>>();
    let mut reversed = ids(&newest);
    reversed.reverse();
    assert_eq!(ids(&oldest), reversed);
    let junk = search_games(&store, &local(), "", &ctx, page(0, 10), "sideways", &[])
        .await
        .unwrap();
    assert_eq!(ids(&junk), ids(&newest));
}
