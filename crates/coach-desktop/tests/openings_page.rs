//! Step 10ax: the Openings list with its lines, one opening's page with his best and worst game, and
//! the search over the whole book, through the app's functions on the fake store.
// Integration tests may unwrap: a panic is the failure report.
#![allow(clippy::unwrap_used)]

use coach_core::cards::GameStats;
use coach_core::config::Config;
use coach_core::details::{GameDetails, Origin};
use coach_core::fakes::FakeStore;
use coach_core::model::{
    Color, Fen, GameResult, LOCAL_USER, Ply, START_FEN, SourceName, StoredGame, TimeControl, UserId,
};
use coach_core::ports::Store;
use coach_desktop::commands::{
    drill_lines, finish_lesson, lesson, lessons, opening_families, opening_find, opening_page,
    opening_tree, today_page,
};
use time::macros::date;
use time::{Date, Duration, OffsetDateTime};

fn local() -> UserId {
    UserId(LOCAL_USER.into())
}

fn plies(moves: &[&str]) -> Vec<Ply> {
    let mut fen = Fen(START_FEN.into());
    let mut out = Vec::new();
    for uci in moves {
        out.push(Ply {
            san: fen.san_of(uci).unwrap(),
            uci: (*uci).into(),
            fen_before: fen.clone(),
            clock_ms: None,
        });
        fen = fen.after_uci(uci).unwrap();
    }
    out
}

fn game(key: &str, moves: &[&str], color: Color, result: GameResult, day: i64) -> StoredGame {
    let mut g = StoredGame {
        user: local(),
        source: SourceName::Lichess,
        source_id: key.into(),
        pgn: "*".into(),
        played_at: OffsetDateTime::from_unix_timestamp(1_700_000_000 + day * 86_400).unwrap(),
        white: if color == Color::White {
            "ann"
        } else {
            "finch"
        }
        .into(),
        black: if color == Color::Black {
            "ann"
        } else {
            "finch"
        }
        .into(),
        my_color: Some(color),
        result,
        time_control: TimeControl::Unknown,
        my_rating: None,
        opening_eco: None,
        details: GameDetails {
            origin: Origin::Own,
            ..GameDetails::default()
        },
        plies: plies(moves),
    };
    g.details.opening_family = coach_core::openings::game_family(&g);
    g
}

fn stats(white: f64) -> GameStats {
    GameStats {
        white_accuracy: Some(white),
        black_accuracy: Some(50.0),
        white_counts: [0; 10],
        black_counts: [0; 10],
        white_has: 0,
        black_has: 0,
        rules_version: coach_core::cards::RULES_VERSION,
    }
}

/// Three games of 1. e4 e5 2. d3 as White (accuracy 82, 41.5 and 60) and one of the Scandinavian
/// as Black.
async fn fixture() -> FakeStore {
    let store = FakeStore::default();
    let leonardis = ["e2e4", "e7e5", "d2d3"];
    let games = [
        (
            game("a", &leonardis, Color::White, GameResult::WhiteWins, 1),
            82.0,
        ),
        (
            game("b", &leonardis, Color::White, GameResult::BlackWins, 2),
            41.5,
        ),
        (
            game("c", &leonardis, Color::White, GameResult::Draw, 3),
            60.0,
        ),
        (
            game(
                "d",
                &["e2e4", "d7d5", "e4d5", "d8d5"],
                Color::Black,
                GameResult::BlackWins,
                4,
            ),
            70.0,
        ),
    ];
    for (g, accuracy) in &games {
        let saved = store.save_game(g).await.unwrap();
        store
            .save_game_stats(saved.id, &stats(*accuracy))
            .await
            .unwrap();
    }
    store
}

#[tokio::test]
async fn s10ax_30_the_list_carries_each_familys_line_and_marks_the_one_to_work_on() {
    let store = fixture().await;
    let found = opening_families(&store, &local(), &Config::default().thresholds())
        .await
        .unwrap();
    assert_eq!(found.white.len(), 1);
    let family = &found.white[0];
    assert_eq!(family.family, "King's Pawn Game");
    assert_eq!(
        family
            .line
            .iter()
            .map(|m| m.uci.as_str())
            .collect::<Vec<_>>(),
        ["e2e4"]
    );
    assert_eq!(
        family.line[0].says,
        "opens the way for the bishop and the queen and takes space in the centre."
    );
    // three games are too few to be the one to work on
    assert!(!family.work_on);
    assert_eq!(found.black[0].family, "Scandinavian Defense");
}

#[tokio::test]
async fn s10ax_30_a_page_names_his_best_and_worst_game_with_the_date_and_the_result() {
    let store = fixture().await;
    let page = opening_page(
        &store,
        &local(),
        "King's Pawn Game",
        "white",
        &Config::default().thresholds(),
    )
    .await
    .unwrap();
    assert_eq!(
        (page.games, page.wins, page.draws, page.losses),
        (3, 1, 1, 1)
    );
    assert_eq!(page.score, Some(0.5));
    let variation = &page.variations[0];
    assert_eq!(variation.name, "Leonardis Variation");
    let best = variation.best.as_ref().unwrap();
    let worst = variation.worst.as_ref().unwrap();
    assert_eq!(
        (
            best.accuracy,
            best.result.as_deref(),
            best.opponent.as_str()
        ),
        (82.0, Some("won"), "finch")
    );
    assert_eq!(
        (worst.accuracy, worst.result.as_deref()),
        (41.5, Some("lost"))
    );
    assert!(best.played_at.starts_with("2023-11-"), "{}", best.played_at);
    assert!(
        variation.word.is_some(),
        "the engine's word is shipped for every book line"
    );
    // Step 10br: every variation of the book is on the page, not the first fourteen
    assert!(page.never.len() > 14, "{}", page.never.len());
    // the side is checked
    assert_eq!(
        opening_page(
            &store,
            &local(),
            "King's Pawn Game",
            "green",
            &Config::default().thresholds()
        )
        .await
        .unwrap_err()
        .code,
        "bad_side"
    );
}

#[tokio::test]
async fn s10ax_30_the_search_finds_what_he_never_played_and_ranks_what_he_played_first() {
    let store = fixture().await;
    let thresholds = Config::default().thresholds();
    let hits = opening_find(&store, &local(), "pawn game", "white", &thresholds)
        .await
        .unwrap();
    assert_eq!(hits[0].family, "King's Pawn Game");
    assert_eq!((hits[0].games, hits[0].variation.as_deref()), (3, None));
    assert!(
        hits.iter()
            .any(|h| h.family == "Queen's Pawn Game" && h.games == 0)
    );
    let inside = opening_find(&store, &local(), "leonardis", "white", &thresholds)
        .await
        .unwrap();
    assert_eq!(inside.len(), 1);
    assert_eq!((inside[0].games, inside[0].score), (3, Some(0.5)));
    assert!(
        opening_find(&store, &local(), "", "white", &thresholds)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn s10ax_30_every_move_of_the_tree_says_what_it_does() {
    let store = fixture().await;
    let tree = opening_tree(&store, &local(), "King's Pawn Game", "white")
        .await
        .unwrap();
    let first = &tree.children[0];
    assert_eq!(first.san, "e4");
    assert_eq!(
        first.says,
        "opens the way for the bishop and the queen and takes space in the centre."
    );
    // the second move is read from the position after the first
    assert_eq!(first.children[0].san, "e5");
    assert!(
        first.children[0].says.contains("takes space in the centre"),
        "{}",
        first.children[0].says
    );
}

const DAY: Date = date!(2026 - 12 - 25);

#[tokio::test]
async fn s10br_5_the_list_has_every_opening_of_the_book_whatever_was_played() {
    let thresholds = Config::default().thresholds();
    for store in [FakeStore::default(), fixture().await] {
        let found = opening_families(&store, &local(), &thresholds)
            .await
            .unwrap();
        assert_eq!(found.all.len(), 149);
        let scotch = found
            .all
            .iter()
            .find(|o| o.family == "Scotch Game")
            .unwrap();
        assert_eq!(
            (scotch.moves.as_str(), scotch.chooser.as_str()),
            ("1. e4 e5 2. Nf3 Nc6 3. d4", "white")
        );
        assert_eq!(found.counted, coach_core::openings_played::total());
    }
}

#[tokio::test]
async fn s10br_6_the_page_of_an_opening_says_who_chooses_it_and_what_it_is_about() {
    let store = fixture().await;
    let page = opening_page(
        &store,
        &local(),
        "Scotch Game",
        "white",
        &Config::default().thresholds(),
    )
    .await
    .unwrap();
    assert_eq!((page.games, page.chooser.as_deref()), (0, Some("white")));
    let idea = page.idea.unwrap();
    assert_eq!(idea.text, "White looks to open up the centre.");
    assert!(coach_api::is_site_link(&idea.url), "{}", idea.url);
    // no game of the fixture has a rating
    assert!(!page.at_level);
}

#[tokio::test]
async fn s10br_14_a_lesson_comes_back_on_a_later_day_and_a_run_before_that_is_practice() {
    let store = fixture().await;
    let id = "white:Scotch Game";
    let first = lesson(&store, &local(), id, DAY).await.unwrap();
    assert_eq!(
        (
            first.family.as_str(),
            first.side.as_str(),
            first.variation.as_deref()
        ),
        ("Scotch Game", "white", None)
    );
    let sans: Vec<&str> = first.line.iter().map(|m| m.san.as_str()).collect();
    assert_eq!(sans, ["e4", "e5", "Nf3", "Nc6", "d4"]);
    assert_eq!(
        first.line[2].ask.as_deref(),
        Some("Attack the pawn on e5 and bring the knight out.")
    );
    assert_eq!((first.done, first.due, first.due_on), (0, true, None));
    assert!(lessons(&store, &local(), DAY).await.unwrap().is_empty());

    let answer = finish_lesson(&store, &local(), id, 0, DAY).await.unwrap();
    assert_eq!((answer.quality, answer.practice), (5, false));
    assert!(
        answer.next_due.as_str() > "2026-12-25",
        "{}",
        answer.next_due
    );
    let rows = lessons(&store, &local(), DAY).await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!((rows[0].id.as_str(), rows[0].due), (id, false));
    assert_eq!(rows[0].due_on, answer.next_due);

    // the same day again: practice, and the day it comes back does not move
    let again = finish_lesson(&store, &local(), id, 2, DAY).await.unwrap();
    assert_eq!((again.practice, &again.next_due), (true, &answer.next_due));
    let then = lesson(&store, &local(), id, DAY).await.unwrap();
    assert_eq!((then.done, then.due), (1, false));
    assert_eq!(then.last_done.as_deref(), Some("2026-12-25"));
    assert_eq!(then.due_on.as_ref(), Some(&answer.next_due));

    // the drills of the user's own slips do not see it
    let drills = drill_lines(&store, &local(), DAY).await.unwrap();
    assert!(drills.due.is_empty() && drills.later.is_empty());
}

#[tokio::test]
async fn s10br_14_a_learned_opening_is_a_step_of_the_day_it_comes_back() {
    let store = fixture().await;
    let thresholds = Config::default().thresholds();
    let id = "black:Scotch Game: Lolli Variation";
    // seven wrong moves count as three: the lesson goes on to its end, unlike a drill
    let answer = finish_lesson(&store, &local(), id, 7, DAY).await.unwrap();
    assert_eq!(
        (answer.quality, answer.next_due.as_str()),
        (1, "2026-12-26")
    );
    let today = today_page(&store, &local(), DAY, &thresholds)
        .await
        .unwrap();
    assert_eq!(today.reviews.lessons, 0);
    assert!(today.steps.iter().all(|s| s.kind != "lesson"));

    let next = DAY + Duration::days(1);
    let today = today_page(&store, &local(), next, &thresholds)
        .await
        .unwrap();
    assert_eq!((today.reviews.lessons, today.reviews.lines), (1, 0));
    let step = today.steps.iter().find(|s| s.kind == "lesson").unwrap();
    assert_eq!(
        (step.to.as_str(), step.label.as_str()),
        ("/learn/black:Scotch Game: Lolli Variation", "Scotch Game")
    );
    assert!(
        today.done_line.starts_with("1 review"),
        "{}",
        today.done_line
    );
}

#[tokio::test]
async fn s10br_14_a_name_the_book_lacks_is_a_plain_error() {
    let store = FakeStore::default();
    for id in [
        "",
        "white",
        "white:No Such Opening",
        "white:Scotch Game: No Such Line",
        "white:e2e4 e7e5",
    ] {
        let err = lesson(&store, &local(), id, DAY).await.unwrap_err();
        assert_eq!(err.code, "no_such_lesson", "{id}");
        let err = finish_lesson(&store, &local(), id, 0, DAY)
            .await
            .unwrap_err();
        assert_eq!(err.code, "no_such_lesson", "{id}");
    }
    assert!(lessons(&store, &local(), DAY).await.unwrap().is_empty());
}
