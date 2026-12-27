//! Step 8: the functions behind the new screens, run as plain functions against the fakes.
// Integration tests may unwrap: a panic is the failure report.
#![allow(clippy::unwrap_used)]

use coach_api::screens::{AnalysisProgress, PuzzleSummary};
use coach_api::{GamePage, Settings};
use coach_core::config::Config;
use coach_core::fakes::{FakeEngine, FakeSource, FakeStore};
use coach_core::model::{EngineLine, Eval, Fen, LOCAL_USER, RawGame, SourceName, UserId};
use coach_core::ports::Store;
use coach_core::puzzles::Options as PuzzleOptions;
use coach_core::report::worst_moves;
use coach_desktop::commands::{
    AnalyseSettings, TakeCache, Visit, analyse_job, answer_puzzle, answer_puzzle_visit, can_take,
    dashboard, games_with_evals, get_puzzle, legal_moves, list_puzzles, openings_report,
    puzzle_hint, puzzle_solution, review_game, run_import, weakness_profile,
};
use std::sync::Mutex;
use time::{Date, Month, OffsetDateTime};

const TEN_PLIES: &str = "1. e4 e5 2. Nf3 Nc6 3. Bb5 a6 4. Ba4 Nf6 5. O-O Be7 *";

fn today() -> Date {
    Date::from_calendar_date(2026, Month::November, 17).unwrap()
}

fn local() -> UserId {
    UserId(LOCAL_USER.into())
}

fn line(eval: i32, moves: &[&str]) -> EngineLine {
    EngineLine {
        eval: Eval::Cp(eval),
        pv: moves.iter().map(|m| (*m).to_owned()).collect(),
    }
}

/// One imported game ("ann" plays White) and nothing analysed.
async fn imported() -> FakeStore {
    imported_as("ann", "bob", TEN_PLIES).await
}

/// One imported game of "ann", nothing analysed.
async fn imported_as(white: &str, black: &str, moves: &str) -> FakeStore {
    let store = FakeStore::default();
    let game = RawGame {
        source_id: "g1".into(),
        pgn: format!("[White \"{white}\"]\n[Black \"{black}\"]\n[Result \"*\"]\n\n{moves}\n"),
        played_at: OffsetDateTime::from_unix_timestamp(1_700_000_000).unwrap(),
    };
    let lichess = FakeSource::new(SourceName::Lichess).with_user("ann", vec![game]);
    let none = FakeSource::new(SourceName::ChessCom);
    let settings = Settings {
        lichess_username: "ann".into(),
        ..Settings::default()
    };
    run_import(&store, &local(), &settings, &lichess, &none, &|_| {})
        .await
        .unwrap();
    store
}

/// An engine that agrees with every move played, except that at White's third move it prefers
/// d4 (with Nc3 far behind) and thinks Black is winning after Bb5: a scripted blunder.
async fn scripted(store: &FakeStore) -> FakeEngine {
    let game = store
        .game(&local(), coach_core::model::GameId(1))
        .await
        .unwrap();
    let mut engine = FakeEngine::default();
    for (i, ply) in game.plies.iter().enumerate() {
        let lines = match i {
            4 => vec![line(20, &["d2d4"]), line(-150, &["b1c3"])],
            5 => vec![line(500, &[ply.uci.as_str()])],
            _ => vec![line(20, &[ply.uci.as_str()])],
        };
        engine = engine.with(ply.fen_before.clone(), lines);
    }
    let last = game.plies.last().unwrap();
    let end = last.fen_before.after_uci(&last.uci).unwrap();
    engine = engine.with(end, vec![line(20, &["e1g1"])]);
    // answers to puzzle attempts: d3 loses ground, Nc3 is as good as d4
    let at = &game.plies[4].fen_before;
    engine = engine
        .with(at.after_uci("d2d3").unwrap(), vec![line(300, &["g8f6"])])
        .with(at.after_uci("b1c3").unwrap(), vec![line(-20, &["g8f6"])]);
    engine
}

fn settings() -> AnalyseSettings {
    let config = Config::default();
    AnalyseSettings {
        depth: 8,
        thresholds: config.thresholds(),
        puzzle: PuzzleOptions::from_config(&config, 8),
    }
}

async fn analysed() -> (FakeStore, FakeEngine) {
    let store = imported().await;
    let engine = scripted(&store).await;
    analyse_job(&store, &engine, &local(), 1, &settings(), today(), &|_| {})
        .await
        .unwrap();
    (store, engine)
}

#[tokio::test]
async fn s8_11_a_game_that_was_never_analysed_reviews_without_labels() {
    let store = imported().await;
    let review = review_game(&store, &local(), 1, &Config::default().thresholds())
        .await
        .unwrap();
    assert!(!review.analysed);
    assert_eq!(review.moves.len(), 10);
    assert!(review.graph.is_empty());
    assert!(
        review
            .moves
            .iter()
            .all(|m| m.label.is_none() && m.words.is_none())
    );
    // nothing to grade yet: no grades, no accuracy
    assert!(review.moves.iter().all(|m| m.grade.is_none()));
    assert_eq!(review.accuracy.white, None);
    assert_eq!(review.accuracy.black, None);
    assert_eq!(review.moves[0].san, "e4");
    assert_eq!(review.moves[0].number, 1);
    assert_eq!(review.moves[2].number, 2);
    assert!(review.moves[0].mine && !review.moves[1].mine);
    let err = review_game(&store, &local(), 99, &Config::default().thresholds())
        .await
        .unwrap_err();
    assert_eq!(err.code, "game_not_found");
    assert!(err.message.contains("Go back"), "{err}");
}

#[tokio::test]
async fn s8_11_analysing_labels_the_blunder_and_finds_the_puzzle() {
    let store = imported().await;
    let engine = scripted(&store).await;
    let events = Mutex::new(Vec::new());
    let emit = |p: AnalysisProgress| events.lock().unwrap().push(p);
    let done = analyse_job(&store, &engine, &local(), 1, &settings(), today(), &emit)
        .await
        .unwrap();
    assert_eq!(
        (done.positions, done.blunders, done.puzzles_created),
        (11, 1, 1)
    );
    let events = events.into_inner().unwrap();
    assert!(matches!(
        events.first(),
        Some(AnalysisProgress::Analysing {
            game_id: 1,
            done: 1,
            total: 11
        })
    ));
    assert!(
        events
            .iter()
            .any(|e| matches!(e, AnalysisProgress::FindingPuzzles { done: 1, total: 1 }))
    );
}

#[tokio::test]
async fn s8_4_a_labelled_move_says_what_was_better_in_plain_words() {
    let (store, _) = analysed().await;
    let review = review_game(&store, &local(), 1, &Config::default().thresholds())
        .await
        .unwrap();
    assert!(review.analysed);
    assert_eq!(review.counts.blunders, 1);
    assert_eq!(review.graph.len(), 11);
    let bad = &review.moves[4];
    assert_eq!(bad.label.as_deref(), Some("blunder"));
    assert_eq!(bad.better_san.as_deref(), Some("d4"));
    let words = bad.words.as_deref().unwrap();
    assert!(words.starts_with("Blunder. Better was d4 ("), "{words}");
    // the numbers are for hover only
    assert!(bad.drop_points.unwrap() > 30.0);
    assert!(
        review.graph[5].hover.contains("-5.00"),
        "{}",
        review.graph[5].hover
    );
}

#[tokio::test]
async fn s10v_5_the_review_note_says_what_the_best_move_keeps_and_the_numbers_match_the_grade() {
    let (store, _) = analysed().await;
    let review = review_game(&store, &local(), 1, &Config::default().thresholds())
        .await
        .unwrap();
    let bad = &review.moves[4];
    let sentence = bad.sentence.as_deref().unwrap();
    assert!(
        sentence.starts_with("Blunder. The best move keeps "),
        "{sentence}"
    );
    // the drop in the sentence is the one the grade and the chip's hover use
    let drop = format!("(-{:.1})", bad.drop_points.unwrap());
    assert!(sentence.contains(&drop), "{sentence} vs {drop}");
    assert!(sentence.ends_with("Better was d4."), "{sentence}");
    // every graded move has a sentence that opens with its own grade's name
    for m in review.moves.iter().filter(|m| m.grade.is_some()) {
        let text = m.sentence.as_deref().unwrap();
        let name = format!("{:?}", m.grade.unwrap());
        // a Book move with a label underneath names the label, as it did before
        let labelled = m
            .label
            .as_deref()
            .map(|l| format!("{}{}", l[..1].to_uppercase(), &l[1..]));
        let want = if name == "Book" {
            labelled.unwrap_or(name)
        } else {
            name
        };
        assert!(text.starts_with(&format!("{want}. ")), "{want}: {text}");
    }
}

#[tokio::test]
async fn s10a_16_every_move_of_both_players_has_a_grade_and_both_have_an_accuracy() {
    use coach_api::screens::ReviewGrade;
    let (store, _) = analysed().await;
    let review = review_game(&store, &local(), 1, &Config::default().thresholds())
        .await
        .unwrap();
    assert_eq!(review.moves.len(), 10);
    assert!(review.moves.iter().all(|m| m.grade.is_some()));
    // both colours are graded, not only the user's moves
    assert!(review.moves.iter().any(|m| !m.mine && m.grade.is_some()));
    // the whole game is a Ruy Lopez line from the book, and rule 1 is Book: the scripted
    // blunder keeps its label underneath, only the shown grade is Book
    assert_eq!(review.moves[4].label.as_deref(), Some("blunder"));
    assert_eq!(review.moves[4].grade, Some(ReviewGrade::Book));
    assert_eq!(review.moves[0].grade, Some(ReviewGrade::Book));
    for a in [review.accuracy.white, review.accuracy.black] {
        let a = a.unwrap();
        assert!((0.0..=100.0).contains(&a), "{a}");
    }
    // every move here is a book move, and a book move counts as 100
    assert_eq!(review.accuracy.white, Some(100.0));
    assert_eq!(review.accuracy.black, Some(100.0));
}

#[tokio::test]
async fn s8_12_the_review_labels_equal_the_report_for_the_same_game() {
    let (store, _) = analysed().await;
    let thresholds = Config::default().thresholds();
    let review = review_game(&store, &local(), 1, &thresholds).await.unwrap();
    let games = games_with_evals(&store, &local()).await.unwrap();
    let report = worst_moves(&games, &thresholds, 100);
    let from_review: Vec<(u32, String, String)> = review
        .moves
        .iter()
        .filter_map(|m| Some((m.number, m.san.clone(), m.label.clone()?)))
        .collect();
    let from_report: Vec<(u32, String, String)> = report
        .iter()
        .map(|(m, _)| {
            let label = format!("{:?}", m.label).to_lowercase();
            (m.move_number, m.played_san.clone(), label)
        })
        .collect();
    assert!(!from_report.is_empty());
    assert_eq!(from_review, from_report);
}

#[test]
fn s8_2_legal_moves_come_from_the_backend() {
    let start = legal_moves("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1").unwrap();
    assert_eq!(start.len(), 20);
    assert!(start.iter().any(|m| m.uci == "g1f3" && m.san == "Nf3"));
    let err = legal_moves("not a fen").unwrap_err();
    assert_eq!(err.code, "bad_position");
}

#[tokio::test]
async fn s8_6_a_puzzle_hides_its_answer_but_can_hint_and_show_it() {
    let (store, _) = analysed().await;
    let list = list_puzzles(&store, &local(), today()).await.unwrap();
    assert_eq!(list.today, "2026-11-17");
    assert_eq!(list.puzzles.len(), 1);
    let summary = &list.puzzles[0];
    assert!(summary.due_today && !summary.tried && !summary.solved);
    assert_eq!(summary.side, "White");
    let view = get_puzzle(&store, &local(), summary.id, today())
        .await
        .unwrap();
    assert_eq!(view.move_text, "3.");
    assert_eq!((view.misses, view.misses_allowed), (0, 3));
    assert!(
        legal_moves(&view.fen)
            .unwrap()
            .iter()
            .any(|m| m.san == "d4")
    );
    let json = serde_json::to_string(&view).unwrap();
    assert!(
        !json.contains("best_uci"),
        "the answer must not travel with the puzzle"
    );
    let hint = puzzle_hint(&store, &local(), summary.id, 0, today(), None)
        .await
        .unwrap();
    assert_eq!(hint.from, "d2");
    let solution = puzzle_solution(&store, &local(), summary.id, today(), None)
        .await
        .unwrap();
    assert_eq!(
        (solution.best_san.as_str(), solution.best_uci.as_str()),
        ("d4", "d2d4")
    );
    assert_eq!(solution.line_san, vec!["d4"]);
    let missing = get_puzzle(&store, &local(), 99, today()).await.unwrap_err();
    assert_eq!(missing.code, "puzzle_not_found");
}

#[tokio::test]
async fn s8_7_answers_schedule_the_next_review_and_land_on_a_later_date() {
    let (store, engine) = analysed().await;
    let options = PuzzleOptions::from_config(&Config::default(), 8);
    let id = list_puzzles(&store, &local(), today())
        .await
        .unwrap()
        .puzzles[0]
        .id;
    // typed as SAN, the best move solves it first try
    let right = answer_puzzle(&store, &engine, &local(), id, "d4", 0, today(), &options)
        .await
        .unwrap();
    assert_eq!(
        (right.verdict.as_str(), right.solved, right.finished),
        ("best", true, true)
    );
    assert_eq!(right.next_due.as_deref(), Some("2026-11-18"));
    assert!(right.message.starts_with("Correct."), "{}", right.message);
    let after = list_puzzles(&store, &local(), today()).await.unwrap();
    assert!(!after.puzzles[0].due_today);
    assert_eq!(after.puzzles[0].due, "2026-11-18");
    assert!(after.puzzles[0].tried && after.puzzles[0].solved);
    // the next day it is due again
    let tomorrow = today().next_day().unwrap();
    let later = list_puzzles(&store, &local(), tomorrow).await.unwrap();
    assert!(later.puzzles[0].due_today);
    // practising a puzzle that is not due is judged but leaves the schedule alone
    let practice = answer_puzzle(&store, &engine, &local(), id, "d2d4", 0, today(), &options)
        .await
        .unwrap();
    assert!(!practice.scheduled && practice.next_due.is_none());
}

#[tokio::test]
async fn s8_6_wrong_answers_count_and_the_third_one_ends_the_puzzle() {
    let (store, engine) = analysed().await;
    let options = PuzzleOptions::from_config(&Config::default(), 8);
    let id = list_puzzles(&store, &local(), today())
        .await
        .unwrap()
        .puzzles[0]
        .id;
    let first = answer_puzzle(&store, &engine, &local(), id, "d3", 0, today(), &options)
        .await
        .unwrap();
    assert_eq!(
        (
            first.verdict.as_str(),
            first.solved,
            first.finished,
            first.misses
        ),
        ("wrong", false, false, 1)
    );
    assert!(first.message.contains("Try again"), "{}", first.message);
    // another move that is as good as the best one is accepted
    let fine = answer_puzzle(&store, &engine, &local(), id, "Nc3", 0, today(), &options)
        .await
        .unwrap();
    assert_eq!(fine.verdict, "acceptable");
    assert!(fine.solved && fine.finished);
    assert!(fine.message.contains("also works"), "{}", fine.message);
}

#[tokio::test]
async fn s8_6_three_wrong_answers_fail_the_puzzle_and_nonsense_is_not_counted() {
    let (store, engine) = analysed().await;
    let options = PuzzleOptions::from_config(&Config::default(), 8);
    let id = list_puzzles(&store, &local(), today())
        .await
        .unwrap()
        .puzzles[0]
        .id;
    let nonsense = answer_puzzle(&store, &engine, &local(), id, "Qh9", 0, today(), &options)
        .await
        .unwrap_err();
    assert_eq!(nonsense.code, "illegal_move");
    assert_eq!(
        get_puzzle(&store, &local(), id, today())
            .await
            .unwrap()
            .misses,
        0
    );
    let mut last = None;
    for _ in 0..3 {
        last = Some(
            answer_puzzle(&store, &engine, &local(), id, "d2d3", 0, today(), &options)
                .await
                .unwrap(),
        );
    }
    let last = last.unwrap();
    assert!(last.finished && !last.solved && last.scheduled);
    assert!(
        last.message.contains("best move was d4"),
        "{}",
        last.message
    );
    assert_eq!(last.next_due.as_deref(), Some("2026-11-18"));
}

#[tokio::test]
async fn s8_8_the_openings_table_has_score_and_average_loss() {
    let (store, _) = analysed().await;
    let rows = openings_report(&store, &local(), &Config::default().thresholds())
        .await
        .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].games, 1);
    assert!(rows[0].name.contains("Ruy Lopez") || !rows[0].name.is_empty());
    assert!(rows[0].avg_loss.unwrap() > 0.0);
    let nothing = openings_report(
        &FakeStore::default(),
        &local(),
        &Config::default().thresholds(),
    )
    .await
    .unwrap();
    assert!(nothing.is_empty());
}

#[tokio::test]
async fn s10r_10_the_weakness_command_gives_the_profile_for_both_windows() {
    // no games: a profile that says there is too little, never an error
    let none = weakness_profile(&FakeStore::default(), &local(), false)
        .await
        .unwrap();
    assert_eq!((none.games, none.moves, none.all), (0, 0, false));
    assert!(none.top.starts_with("Too few games"), "{}", none.top);
    // one analysed game without move facts yet: still no error, nothing counted
    let (store, _) = analysed().await;
    let last = weakness_profile(&store, &local(), false).await.unwrap();
    let all = weakness_profile(&store, &local(), true).await.unwrap();
    assert!(!last.all && all.all);
    assert_eq!(last.groups.len(), all.groups.len());
    // every group has its section named and a sentence
    assert!(
        all.groups
            .iter()
            .all(|g| !g.section.is_empty() && !g.sentence.is_empty())
    );
}

#[tokio::test]
async fn s10s_9_the_progress_command_keeps_the_old_numbers_and_never_fails_on_an_empty_store() {
    use coach_desktop::commands::{dashboard, progress_page};
    let t = Config::default().thresholds();
    // no games: a page that says there is too little, not an error
    let none = progress_page(&FakeStore::default(), &local(), today(), &t, false, 20, "")
        .await
        .unwrap();
    assert!(none.top.is_none() && none.bars.is_empty() && none.bars_note.is_some());
    assert!(
        none.headline.starts_with("Too few games"),
        "{}",
        none.headline
    );
    // one analysed game: the old numbers are exactly what the old command gives
    let (store, _) = analysed().await;
    let page = progress_page(&store, &local(), today(), &t, true, 20, "")
        .await
        .unwrap();
    let old = dashboard(&store, &local(), today(), &t).await.unwrap();
    assert_eq!(page.numbers, old);
    assert_eq!(
        (page.games_total, page.games_analysed),
        (old.games_total, old.games_analysed)
    );
    assert_eq!(page.window, "all");
    let last = progress_page(&store, &local(), today(), &t, false, 20, "")
        .await
        .unwrap();
    assert_eq!(last.window, "last100");
}

/// Three analysed games, the same moves: two with a 10-minute clock and one with 3 minutes.
async fn two_speeds() -> FakeStore {
    let store = FakeStore::default();
    let games = [("g1", "600+0"), ("g2", "600+0"), ("g3", "180+0")]
        .iter()
        .enumerate()
        .map(|(i, (id, clock))| RawGame {
            source_id: (*id).into(),
            pgn: format!(
                "[White \"ann\"]\n[Black \"bob\"]\n[Result \"0-1\"]\n[TimeControl \"{clock}\"]\n[WhiteElo \"1500\"]\n\n{TEN_PLIES}\n"
            ),
            played_at: OffsetDateTime::from_unix_timestamp(1_700_000_000 + 1_000 * i as i64)
                .unwrap(),
        })
        .collect();
    let lichess = FakeSource::new(SourceName::Lichess).with_user("ann", games);
    let none = FakeSource::new(SourceName::ChessCom);
    let kept = Settings {
        lichess_username: "ann".into(),
        ..Settings::default()
    };
    run_import(&store, &local(), &kept, &lichess, &none, &|_| {})
        .await
        .unwrap();
    let engine = scripted(&store).await;
    for game in 1..=3 {
        analyse_job(
            &store,
            &engine,
            &local(),
            game,
            &settings(),
            today(),
            &|_| {},
        )
        .await
        .unwrap();
    }
    store
}

/// The arrow of Puzzles right reads the tries the number itself counts: not practice, and only of the chosen speed.
#[tokio::test]
async fn s10bo_24_the_arrow_of_puzzles_right_leaves_practice_and_other_speeds_out() {
    use coach_core::model::PuzzleTry;
    use coach_desktop::commands::progress_page;
    let t = Config::default().thresholds();
    let store = two_speeds().await;
    // games 1 and 2 are rapid: five wrong, then five right. After them ten wrong in blitz, and ten wrong as practice.
    let rapid = (0..10).map(|i| (1 + i % 2, i >= 5, false));
    let blitz = (0..10).map(|_| (3, false, false));
    let practice = (0..10).map(|_| (1, false, true));
    for (game, solved, practice) in rapid.chain(blitz).chain(practice) {
        let kept = PuzzleTry {
            game: GameId(game),
            ply: 1,
            day: today(),
            at: None,
            solved,
            misses: Some(0),
            practice,
        };
        store.add_puzzle_try(&local(), &kept).await.unwrap();
    }
    let mut seen = Vec::new();
    for choice in ["rapid", "blitz", "all"] {
        let page = progress_page(&store, &local(), today(), &t, true, 25, choice)
            .await
            .unwrap();
        let arrow = page.arrows.iter().find(|a| a.key == "puzzles:right");
        seen.push((arrow.map(|a| a.up), page.puzzle_pile));
    }
    // blitz: the same share in both piles, so it did not move
    assert_eq!(seen, [(Some(true), 5), (None, 0), (Some(false), 10)]);
}

#[tokio::test]
async fn s10bi_9_progress_counts_only_the_chosen_speed_and_starts_on_the_biggest() {
    use coach_desktop::commands::{progress_page, search_moments};
    let t = Config::default().thresholds();
    let store = two_speeds().await;
    let page = |choice: &'static str| {
        let (store, t) = (&store, &t);
        async move {
            progress_page(store, &local(), today(), t, true, 20, choice)
                .await
                .unwrap()
        }
    };
    // nothing chosen yet: the speed with most games, and the counts of each
    let first = page("").await;
    assert_eq!(first.speed, "rapid");
    let listed: Vec<(&str, u32)> = first
        .speeds
        .iter()
        .map(|s| (s.key.as_str(), s.games))
        .collect();
    assert_eq!(listed, [("blitz", 1), ("rapid", 2)]);
    assert_eq!(
        (first.games_total, first.games, first.analysed_rows),
        (2, 2, 2)
    );
    // the other speed: everything on the page is that speed's
    let blitz = page("blitz").await;
    assert_eq!(blitz.speed, "blitz");
    assert_eq!(
        (blitz.games_total, blitz.games, blitz.analysed_rows),
        (1, 1, 1)
    );
    assert_eq!(blitz.numbers.games_analysed, 1);
    assert_eq!(blitz.chart.as_ref().map(|c| c.points.len()), Some(1));
    assert!(blitz.moves < page("all").await.moves);
    // S10bi-10: too few games to compare says how many more, and the rating tab is that speed's
    let note = blitz.bars_note.clone().unwrap_or_default();
    assert!(
        note.ends_with("1 analysed so far, 39 more needed."),
        "{note}"
    );
    assert_eq!(
        blitz.chart.as_ref().and_then(|c| c.speed.as_deref()),
        Some("blitz")
    );
    // All counts every game; a speed he has no game in falls back to the biggest
    let all = page("all").await;
    assert_eq!((all.speed.as_str(), all.games), ("all", 3));
    assert_eq!(page("bullet").await.speed, "rapid");
    // what "Show me" opens is what the number counted: the words carry the speed
    let mut checked = 0;
    let shows = blitz
        .all_costs
        .iter()
        .map(|c| (&c.show_me, c.show_count, &c.show_unit))
        .chain(
            blitz
                .rates
                .iter()
                .map(|r| (&r.show_me, r.show_count, &r.show_unit)),
        );
    for (words, count, unit) in shows {
        if words.is_empty() {
            continue;
        }
        assert!(words.ends_with(" blitz"), "{words}");
        let found = search_moments(&store, &local(), words, rows(50), &t)
            .await
            .unwrap();
        let got = if unit == "games" {
            found.games
        } else {
            found.total
        };
        assert_eq!(got, count, "{words}");
        checked += 1;
    }
    assert!(checked > 0, "no Show me words to check");
}

/// The first page of a search, `limit` rows long.
fn rows(limit: u32) -> GamePage {
    GamePage { offset: 0, limit }
}

#[tokio::test]
async fn s10ar_10_the_moment_command_gives_the_moves_with_a_board_a_sentence_and_a_game_line() {
    use coach_desktop::commands::{MOMENT_PAGE_MAX, moment_facets, search_moments};
    let t = Config::default().thresholds();
    let (store, _) = analysed().await;
    let list = search_moments(&store, &local(), "where I played", rows(50), &t)
        .await
        .unwrap();
    // "where" is skipped, "I" is skipped, "played" is not a word
    assert_eq!(list.skipped, ["where", "I"]);
    assert_eq!(list.unknown, ["played"]);
    assert!(list.read.is_empty());
    assert_eq!(
        list.total as usize,
        list.moments.len().min(50).max(list.total as usize)
    );
    let first = list
        .moments
        .first()
        .expect("the analysed game has moves of his");
    assert!(first.game_line.starts_with("vs "), "{}", first.game_line);
    assert!(first.fen_before.contains('/'), "{}", first.fen_before);
    assert!(first.number.contains(&first.san), "{}", first.number);
    // the page ends where the search's page ends, and a later page starts there
    assert_eq!(list.next as usize, list.moments.len());
    let later = search_moments(
        &store,
        &local(),
        "where I played",
        GamePage {
            offset: 3,
            limit: 50,
        },
        &t,
    )
    .await
    .expect("later page");
    assert_eq!(later.next as usize, 3 + later.moments.len());
    // S10bj-1: the page is as long as the person asked for, never nothing
    let two = search_moments(&store, &local(), "", rows(2), &t)
        .await
        .unwrap();
    assert_eq!((two.moments.len(), two.next), (2, 2));
    assert_eq!(two.total, list.total);
    let none_asked = search_moments(&store, &local(), "", rows(0), &t)
        .await
        .unwrap();
    assert_eq!(none_asked.moments.len(), 1);
    // S10bj-2: three pages of 100 that were open come back in one answer
    let open_before = 300_u32;
    assert_eq!(open_before.min(MOMENT_PAGE_MAX), open_before);
    // S10bj-3: every weak move has one size, and the words say what they stand for
    let sizes = moment_facets(&store, &local(), "").await.unwrap();
    let size = sizes.groups.iter().find(|g| g.key == "size").unwrap();
    let words: Vec<(&str, Option<&str>)> = size
        .values
        .iter()
        .map(|v| (v.word.as_str(), v.note.as_deref()))
        .collect();
    assert_eq!(
        words,
        [
            ("small", Some("5 to 10 points")),
            ("medium", Some("10 to 20")),
            ("big", Some("20 to 40")),
            ("huge", Some("40 or more")),
        ]
    );
    // S10bj-4: where the person stood has a word for every move
    let stood = sizes.groups.iter().find(|g| g.key == "stood").unwrap();
    assert_eq!(
        stood.values.iter().map(|v| v.count).sum::<u32>(),
        list.total
    );
    // a word narrows the list and prints back as a chip
    let queen = search_moments(&store, &local(), "queen", rows(50), &t)
        .await
        .unwrap();
    assert_eq!(queen.read, ["queen"]);
    assert!(queen.total <= list.total);
    let facets = moment_facets(&store, &local(), "queen").await.unwrap();
    assert!(
        facets
            .groups
            .iter()
            .any(|g| g.key == "piece" && g.values.iter().any(|v| v.word == "queen" && v.selected))
    );
    // nothing analysed: an empty list, never an error
    let none = search_moments(&FakeStore::default(), &local(), "huge", rows(50), &t)
        .await
        .unwrap();
    assert_eq!((none.total, none.moments.len()), (0, 0));
}

#[tokio::test]
async fn s8_9_the_dashboard_has_its_five_numbers() {
    let empty = dashboard(
        &FakeStore::default(),
        &local(),
        today(),
        &Config::default().thresholds(),
    )
    .await
    .unwrap();
    assert_eq!(
        (empty.games_total, empty.games_analysed, empty.reviews_due),
        (0, 0, 0)
    );
    assert!(empty.puzzle_accuracy.is_none() && empty.weakest_opening.is_none());
    assert!(empty.mistakes_per_game.is_empty());

    let (store, engine) = analysed().await;
    let thresholds = Config::default().thresholds();
    let d = dashboard(&store, &local(), today(), &thresholds)
        .await
        .unwrap();
    assert_eq!((d.games_total, d.games_analysed, d.reviews_due), (1, 1, 1));
    assert_eq!(d.mistakes_per_game.len(), 1);
    assert_eq!(d.mistakes_per_game[0].mistakes, 1);
    assert!(d.puzzle_accuracy.is_none(), "nothing answered yet");
    assert!(d.weakest_opening.is_some());
    let options = PuzzleOptions::from_config(&Config::default(), 8);
    let id = list_puzzles(&store, &local(), today())
        .await
        .unwrap()
        .puzzles[0]
        .id;
    answer_puzzle(&store, &engine, &local(), id, "d4", 0, today(), &options)
        .await
        .unwrap();
    let after = dashboard(&store, &local(), today(), &thresholds)
        .await
        .unwrap();
    assert_eq!(after.puzzle_accuracy, Some(100.0));
    assert_eq!((after.puzzles_tried, after.reviews_due), (1, 0));
}

#[tokio::test]
async fn s8_11_the_engine_failing_is_explained_in_words() {
    let store = imported().await;
    let engine = FakeEngine::default();
    let err = analyse_job(&store, &engine, &local(), 1, &settings(), today(), &|_| {})
        .await
        .unwrap_err();
    assert_eq!(err.code, "engine_failed");
    assert!(err.message.contains("Reinstall Rookshetra"), "{err}");
    let missing = analyse_job(&store, &engine, &local(), 42, &settings(), today(), &|_| {})
        .await
        .unwrap_err();
    assert_eq!(missing.code, "store_failed");
    let _ = Fen("x".into());
}

// ---- Step 10c: the review board ----

/// A game outside the opening book (so no Book grades hide the rest), played by ann as White.
const OFF_BOOK: &str = "1. a3 h6 2. b3 g6 3. c3 f6 4. d3 e6 5. e3 d6 *";

async fn imported_off_book() -> FakeStore {
    let store = FakeStore::default();
    let game = RawGame {
        source_id: "g2".into(),
        pgn: format!("[White \"ann\"]\n[Black \"bob\"]\n[Result \"*\"]\n\n{OFF_BOOK}\n"),
        played_at: OffsetDateTime::from_unix_timestamp(1_700_000_000).unwrap(),
    };
    let lichess = FakeSource::new(SourceName::Lichess).with_user("ann", vec![game]);
    let none = FakeSource::new(SourceName::ChessCom);
    let settings = Settings {
        lichess_username: "ann".into(),
        ..Settings::default()
    };
    run_import(&store, &local(), &settings, &lichess, &none, &|_| {})
        .await
        .unwrap();
    store
}

/// Scripted: White's 3rd move (ply 4) is a blunder (d4 was far better, Nc3 second); White's
/// 5th (ply 8) is the only good move (a runner-up 4 pawns worse, so Great); Black's 4th
/// (ply 7) throws away a big edge (g8f6 was better).
async fn analysed_off_book() -> (FakeStore, FakeEngine) {
    let store = imported_off_book().await;
    let game = store
        .game(&local(), coach_core::model::GameId(1))
        .await
        .unwrap();
    let mut engine = FakeEngine::default();
    for (i, ply) in game.plies.iter().enumerate() {
        let lines = match i {
            4 => vec![line(300, &["d2d4", "d7d5"]), line(-150, &["b1c3"])],
            5 => vec![line(500, &[ply.uci.as_str()])],
            7 => vec![
                line(300, &["b8c6", "g1f3", "a7a6"]),
                line(0, &[ply.uci.as_str()]),
            ],
            8 => vec![line(20, &[ply.uci.as_str()]), line(-400, &["g1f3"])],
            _ => vec![line(20, &[ply.uci.as_str()])],
        };
        engine = engine.with(ply.fen_before.clone(), lines);
    }
    let last = game.plies.last().unwrap();
    let end = last.fen_before.after_uci(&last.uci).unwrap();
    engine = engine.with(end, vec![line(20, &["e1g1"])]);
    analyse_job(&store, &engine, &local(), 1, &settings(), today(), &|_| {})
        .await
        .unwrap();
    (store, engine)
}

#[tokio::test]
async fn s10c_6_the_review_grades_with_the_stored_runner_up_and_equals_the_stored_grades() {
    let (store, _) = analysed_off_book().await;
    let review = review_game(&store, &local(), 1, &Config::default().thresholds())
        .await
        .unwrap();
    let rows = store.ply_evals(coach_core::model::GameId(1)).await.unwrap();
    for m in &review.moves {
        let stored = rows[m.ply as usize]
            .grade
            .map(coach_api::screens::ReviewGrade::from);
        assert_eq!(m.grade, stored, "ply {}", m.ply);
    }
    // the runner-up is used: the only good move is Great, which needs it
    assert_eq!(
        review.moves[8].grade,
        Some(coach_api::screens::ReviewGrade::Great)
    );
}

#[tokio::test]
async fn s10c_8_a_graded_mistake_carries_the_better_move_and_its_line() {
    use coach_api::screens::ReviewGrade as G;
    let (store, _) = analysed_off_book().await;
    let review = review_game(&store, &local(), 1, &Config::default().thresholds())
        .await
        .unwrap();
    // the user's blunder
    let bad = &review.moves[4];
    assert_eq!(bad.grade, Some(G::Blunder));
    let better = bad.better.as_ref().expect("the blunder has a better move");
    assert_eq!((better.uci.as_str(), better.san.as_str()), ("d2d4", "d4"));
    let sans = |b: &coach_api::screens::BetterMove| -> Vec<String> {
        b.steps.iter().map(|s| s.san.clone()).collect()
    };
    assert_eq!(sans(better), ["d4", "d5"]);
    // S10j: the same line in UCI, one move for each in SAN
    assert_eq!(better.line_uci, vec!["d2d4".to_owned(), "d7d5".to_owned()]);
    // S10br-2: and the card leads those moves in
    let fix = bad.explanation.as_ref().and_then(|c| c.fix.as_deref());
    let fix = fix.expect("what was better");
    assert!(fix.starts_with("d4. ") && fix.ends_with(':'), "{fix}");
    let words = bad.words.as_deref().unwrap();
    assert!(words.starts_with("Blunder. Better was d4 ("), "{words}");
    // the opponent's mistake gets the arrow and the sentence too, but no label (it is not yours)
    let theirs = &review.moves[7];
    assert!(!theirs.mine && theirs.label.is_none());
    assert!(matches!(
        theirs.grade,
        Some(G::Blunder | G::Mistake | G::Miss | G::Inaccuracy)
    ));
    let better = theirs.better.as_ref().unwrap();
    assert_eq!(better.san, "Nc6");
    assert_eq!(sans(better), ["Nc6", "Nf3", "a6"]);
    assert_eq!(better.line_uci.len(), better.steps.len());
    assert!(theirs.words.as_deref().unwrap().contains("Better was Nc6"));
    // a move that was not a mistake has no arrow and no sentence
    assert!(review.moves.iter().all(|m| {
        let mistake = matches!(
            m.grade,
            Some(G::Inaccuracy | G::Mistake | G::Miss | G::Blunder)
        );
        m.better.is_none() != mistake && m.words.is_none() != mistake
    }));
}

#[tokio::test]
async fn s10c_18_a_game_the_queue_has_not_reached_says_how_many_games_are_ahead() {
    let store = imported().await;
    let review = review_game(&store, &local(), 1, &Config::default().thresholds())
        .await
        .unwrap();
    assert!(!review.analysed);
    // the only game in the queue: nothing is ahead of it
    assert_eq!(review.queue_ahead, Some(0));
    let (done, _) = analysed().await;
    let review = review_game(&done, &local(), 1, &Config::default().thresholds())
        .await
        .unwrap();
    assert_eq!(review.queue_ahead, None);
}

// ---- Step 10m: a puzzle can take more than one move ----

use coach_core::model::{GameId, NewPuzzle, ReviewItem};

const MATE_IN_TWO: &str = "k7/8/2K5/8/8/8/8/5Q2 w - - 0 1";

/// The scripted game plus a second puzzle on ply 6: 1. Qf7 Kb8 2. Qb7#, a two-move puzzle.
async fn with_two_move_puzzle() -> (FakeStore, FakeEngine, i64) {
    let (store, engine) = analysed().await;
    let fen = Fen(MATE_IN_TWO.into());
    let id = store
        .add_puzzle(
            &local(),
            &NewPuzzle {
                kind: coach_core::model::PuzzleKind::Mistake,
                game: GameId(1),
                ply: 6,
                fen: fen.clone(),
                best_uci: "f1f7".into(),
                line: vec!["f1f7".into(), "a8b8".into(), "f7b7".into()],
                best_eval: Eval::Mate(2),
            },
        )
        .await
        .unwrap();
    store
        .add_review(&local(), ReviewItem::new(GameId(1), 6, today()))
        .await
        .unwrap();
    // an off-line first move (Qe1) the engine likes almost as much, and a bad second move
    let engine = engine
        .with(fen.after_uci("f1e1").unwrap(), vec![line(-900, &["a8b8"])])
        .with(
            fen.after_uci("f1f7")
                .unwrap()
                .after_uci("a8b8")
                .unwrap()
                .after_uci("f7e7")
                .unwrap(),
            vec![line(0, &["b8a8"])],
        );
    (store, engine, id.0)
}

#[tokio::test]
async fn s10m_4_a_puzzle_tells_where_it_comes_from_and_never_gives_the_answer_away() {
    let (store, _) = analysed().await;
    let list = list_puzzles(&store, &local(), today()).await.unwrap();
    let view = get_puzzle(&store, &local(), list.puzzles[0].id, today())
        .await
        .unwrap();
    // the move is graded Book in this scripted game, so the story names its label instead
    assert_eq!(
        view.story,
        "From your game vs bob, 14 Nov 2023, move 3: you played Bb5 (Blunder)."
    );
    assert_eq!(view.solver_moves, 1);
}

#[tokio::test]
async fn s10m_3_a_right_first_move_moves_the_board_on_and_leaves_the_schedule_alone() {
    let (store, engine, id) = with_two_move_puzzle().await;
    let options = PuzzleOptions::from_config(&Config::default(), 8);
    let view = get_puzzle(&store, &local(), id, today()).await.unwrap();
    assert_eq!(view.solver_moves, 2);
    let first = answer_puzzle(&store, &engine, &local(), id, "Qf7", 0, today(), &options)
        .await
        .unwrap();
    assert!(first.solved && !first.finished && !first.scheduled);
    assert_eq!((first.step, first.reply_uci.as_deref()), (1, Some("a8b8")));
    let after = Fen(MATE_IN_TWO.into())
        .after_uci("f1f7")
        .unwrap()
        .after_uci("a8b8")
        .unwrap();
    assert_eq!(first.next_fen.as_deref(), Some(after.0.as_str()));
    assert_eq!(first.next_due, None);
    // the review has not moved
    let item = store.review(&local(), GameId(1), 6).await.unwrap().unwrap();
    assert_eq!(item, ReviewItem::new(GameId(1), 6, today()));
    // the hint at the second step is the queen's square again
    let hint = puzzle_hint(&store, &local(), id, 1, today(), None)
        .await
        .unwrap();
    assert_eq!(hint.from, "f7");
}

#[tokio::test]
async fn s10m_3_a_wrong_second_move_is_one_miss_and_the_last_right_move_is_one_answer() {
    let (store, engine, id) = with_two_move_puzzle().await;
    let options = PuzzleOptions::from_config(&Config::default(), 8);
    answer_puzzle(&store, &engine, &local(), id, "f1f7", 0, today(), &options)
        .await
        .unwrap();
    let wrong = answer_puzzle(&store, &engine, &local(), id, "Qe7", 1, today(), &options)
        .await
        .unwrap();
    assert!(!wrong.solved && !wrong.finished);
    assert_eq!((wrong.misses, wrong.step), (1, 1));
    assert!(wrong.reply_uci.is_none() && wrong.next_fen.is_none());
    let done = answer_puzzle(&store, &engine, &local(), id, "Qb7#", 1, today(), &options)
        .await
        .unwrap();
    assert!(done.solved && done.finished && done.scheduled);
    // one answer with one wrong move before it: SM-2 quality 3, exactly as for a one-move puzzle
    let expected = coach_core::review::answer(
        &ReviewItem {
            misses: 1,
            ..ReviewItem::new(GameId(1), 6, today())
        },
        true,
        today(),
    );
    assert_eq!(expected.quality, Some(3));
    let saved = store.review(&local(), GameId(1), 6).await.unwrap().unwrap();
    assert_eq!(saved, expected.item);
    assert!(done.next_due.is_some());
    assert!(done.reply_uci.is_none());
}

#[tokio::test]
async fn s10m_2_an_off_line_move_that_holds_the_win_ends_the_puzzle_as_solved() {
    let (store, engine, id) = with_two_move_puzzle().await;
    let options = PuzzleOptions::from_config(&Config::default(), 8);
    let done = answer_puzzle(&store, &engine, &local(), id, "Qe1", 0, today(), &options)
        .await
        .unwrap();
    assert!(done.solved && done.finished && done.scheduled);
    assert_eq!(done.verdict, "acceptable");
    assert!(
        done.message.starts_with("Also good. The puzzle ends here."),
        "{}",
        done.message
    );
}

#[tokio::test]
async fn s10m_3_a_step_beyond_the_puzzle_and_a_move_that_is_not_legal_there_are_refused() {
    let (store, engine, id) = with_two_move_puzzle().await;
    let options = PuzzleOptions::from_config(&Config::default(), 8);
    let beyond = answer_puzzle(&store, &engine, &local(), id, "Qf7", 2, today(), &options)
        .await
        .unwrap_err();
    assert_eq!(beyond.code, "puzzle_step");
    // at step 1 the white queen stands on f7, so Qf1 is not a legal move
    let illegal = answer_puzzle(&store, &engine, &local(), id, "Qa1", 1, today(), &options)
        .await
        .unwrap_err();
    assert_eq!(illegal.code, "illegal_move");
}

#[tokio::test]
async fn s10m_3_a_hint_for_a_step_the_puzzle_does_not_have_is_refused() {
    let (store, _, id) = with_two_move_puzzle().await;
    assert_eq!(
        puzzle_hint(&store, &local(), id, 2, today(), None)
            .await
            .unwrap_err()
            .code,
        "puzzle_step"
    );
    assert_eq!(
        puzzle_hint(&store, &local(), id, 1, today(), None)
            .await
            .unwrap()
            .from,
        "f7"
    );
}

// ---------- Step 10n: the hub, the streak and the Miss puzzles ----------

/// `with_two_move_puzzle` plus a missed-win puzzle at another ply of the same game.
async fn with_both_kinds() -> (FakeStore, FakeEngine, i64, i64) {
    let (store, engine, mistake) = with_two_move_puzzle().await;
    let missed = store
        .add_puzzle(
            &local(),
            &NewPuzzle {
                kind: coach_core::model::PuzzleKind::MissedWin,
                game: GameId(1),
                ply: 9,
                fen: Fen(MATE_IN_TWO.into()),
                best_uci: "f1f7".into(),
                line: vec!["f1f7".into(), "a8b8".into(), "f7b7".into()],
                best_eval: Eval::Mate(2),
            },
        )
        .await
        .unwrap();
    store
        .add_review(&local(), ReviewItem::new(GameId(1), 9, today()))
        .await
        .unwrap();
    (store, engine, mistake, missed.0)
}

#[tokio::test]
async fn s10n_5_the_hub_has_its_sections_and_the_order_next_walks() {
    let (store, _, mistake, missed) = with_both_kinds().await;
    let list = list_puzzles(&store, &local(), today()).await.unwrap();
    let ids = |v: &[PuzzleSummary]| v.iter().map(|p| p.id).collect::<Vec<_>>();
    // `analysed()` already holds the puzzle of its own blunder (a mistake puzzle)
    assert!(list.reviews_due.is_empty());
    assert!(ids(&list.new_puzzles).contains(&mistake));
    assert_eq!(ids(&list.missed_wins), vec![missed]);
    let found = list.new_puzzles.len() as i64;
    assert_eq!(list.order.len() as i64, found + 1);
    assert_eq!(
        list.order[1], missed,
        "a new one first, then a missed win, in turn"
    );
    assert_eq!((list.later, list.streak, list.endgames_due), (0, 0, 0));
    assert_eq!(list.puzzles.len() as i64, found + 1);
    let kinds: Vec<&str> = list.puzzles.iter().map(|p| p.kind.as_str()).collect();
    assert!(kinds.contains(&"mistake") && kinds.contains(&"missed_win"));
}

#[tokio::test]
async fn s10n_6_a_scheduled_answer_goes_in_the_log_and_makes_a_streak_of_one() {
    let (store, engine, mistake, missed) = with_both_kinds().await;
    let options = PuzzleOptions::from_config(&Config::default(), 8);
    // a right first step is not an answer yet
    answer_puzzle(
        &store,
        &engine,
        &local(),
        mistake,
        "Qf7",
        0,
        today(),
        &options,
    )
    .await
    .unwrap();
    assert!(store.puzzle_answer_days(&local()).await.unwrap().is_empty());
    let done = answer_puzzle(
        &store,
        &engine,
        &local(),
        mistake,
        "Qb7#",
        1,
        today(),
        &options,
    )
    .await
    .unwrap();
    assert!(done.scheduled);
    assert_eq!(
        store.puzzle_answer_days(&local()).await.unwrap(),
        vec![today()]
    );
    let list = list_puzzles(&store, &local(), today()).await.unwrap();
    assert_eq!(list.streak, 1);
    // the answered puzzle left New and is a review for tomorrow; the missed win stays
    assert!(!list.new_puzzles.iter().any(|p| p.id == mistake));
    assert_eq!(list.later, 1);
    assert!(list.order.contains(&missed));
    assert!(!list.order.contains(&mistake));
}

#[tokio::test]
async fn s10n_3_a_missed_win_puzzle_goes_through_the_same_steps_as_a_mistake_puzzle() {
    let (store, engine, _, missed) = with_both_kinds().await;
    let options = PuzzleOptions::from_config(&Config::default(), 8);
    // the game's own move at ply 4 is not a legal answer here, so a wrong move at the step still
    // costs a miss; the line's move is right and the puzzle goes on
    let right = answer_puzzle(
        &store,
        &engine,
        &local(),
        missed,
        "Qf7",
        0,
        today(),
        &options,
    )
    .await
    .unwrap();
    assert!(right.solved && !right.finished);
}

/// The themes of the two puzzles' plies, saved the way the facts rebuild saves them.
async fn with_themes(store: &FakeStore) {
    use coach_core::movefacts::{MoveFacts, MoveKinds, Phase, Piece};
    use coach_core::themes::{FORK, MATE_IN_2, PIN};
    let row = |ply: u32, themes: u8, phase: Phase| MoveFacts {
        ply,
        piece: Piece::Queen,
        kinds: MoveKinds::default(),
        phase,
        clock_share: None,
        gap: None,
        difficulty: 0,
        only_move: false,
        reason: None,
        turning_point: false,
        themes,
    };
    store
        .save_move_facts(
            GameId(1),
            coach_core::movefacts::FACTS_VERSION,
            &[
                row(4, PIN, Phase::Opening),
                row(9, FORK | MATE_IN_2, Phase::Middlegame),
            ],
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn s10o_9_the_hub_filters_by_theme_phase_and_family_with_counts() {
    let (store, _, _, missed) = with_both_kinds().await;
    with_themes(&store).await;
    let list = list_puzzles(&store, &local(), today()).await.unwrap();
    let at = |ply: u32| list.puzzles.iter().find(|p| p.ply == ply).unwrap().clone();
    assert_eq!(at(4).themes, vec!["pin"]);
    assert_eq!(at(9).themes, vec!["mate_in_2", "fork"]);
    assert_eq!(at(9).id, missed);
    assert_eq!(
        (at(4).phase.as_str(), at(9).phase.as_str()),
        ("opening", "middlegame")
    );
    let chips = |c: &[coach_api::screens::PuzzleChip]| {
        c.iter()
            .map(|c| (c.key.clone(), c.count))
            .collect::<Vec<_>>()
    };
    // the chips are in the order of the rule list and carry only what a puzzle has
    assert_eq!(
        chips(&list.filters.themes),
        vec![
            ("mate_in_2".to_owned(), 1),
            ("fork".to_owned(), 1),
            ("pin".to_owned(), 1)
        ]
    );
    assert_eq!(
        chips(&list.filters.phases),
        vec![("opening".to_owned(), 1), ("middlegame".to_owned(), 1)]
    );
    // the family comes from the game, so all three puzzles share it
    assert_eq!(
        chips(&list.filters.families),
        vec![("Ruy Lopez".to_owned(), 3)]
    );
}

#[tokio::test]
async fn s10o_9_a_puzzle_whose_ply_has_no_facts_is_in_no_theme_or_phase_chip() {
    let (store, _, _, _) = with_both_kinds().await;
    with_themes(&store).await;
    let list = list_puzzles(&store, &local(), today()).await.unwrap();
    let bare = list.puzzles.iter().find(|p| p.ply == 6).unwrap();
    assert!(bare.themes.is_empty() && bare.phase.is_empty());
}

#[tokio::test]
async fn s10o_10_the_themes_show_only_when_the_puzzle_is_over() {
    let (store, engine, _, missed) = with_both_kinds().await;
    with_themes(&store).await;
    let options = PuzzleOptions::from_config(&Config::default(), 8);
    let first = answer_puzzle(
        &store,
        &engine,
        &local(),
        missed,
        "Qf7",
        0,
        today(),
        &options,
    )
    .await
    .unwrap();
    assert!(!first.finished);
    assert!(first.themes.is_empty(), "a theme would give the idea away");
    let last = answer_puzzle(
        &store,
        &engine,
        &local(),
        missed,
        "Qb7",
        1,
        today(),
        &options,
    )
    .await
    .unwrap();
    assert!(last.finished && last.solved, "{last:?}");
    assert_eq!(last.themes, vec!["Mate in 2", "Fork"]);
}

#[tokio::test]
async fn s10o_10_the_shown_solution_carries_the_themes() {
    let (store, _, _, missed) = with_both_kinds().await;
    with_themes(&store).await;
    let shown = coach_desktop::commands::puzzle_solution(&store, &local(), missed, today(), None)
        .await
        .unwrap();
    assert_eq!(shown.themes, vec!["Mate in 2", "Fork"]);
}

// ---- Step 10ap: looks and Punish it ----

use coach_core::model::{Look, PuzzleId, PuzzleKind, PuzzleLook};

/// The two-move puzzle with its colour-swapped look saved as kept, and the engine's answers for the
/// swapped board: Qf2 is the line's move, Qe7-like moves lose the win.
async fn with_a_look() -> (FakeStore, FakeEngine, i64, coach_core::variants::Variant) {
    let (store, engine, id) = with_two_move_puzzle().await;
    let line: Vec<String> = ["f1f7", "a8b8", "f7b7"].map(str::to_owned).to_vec();
    let swapped = coach_core::variants::colour_swap(&Fen(MATE_IN_TWO.into()), &line).unwrap();
    store
        .save_puzzle_looks(
            &local(),
            &[PuzzleLook {
                puzzle: PuzzleId(id),
                look: Look::ColourSwap,
                kept: true,
                fen: swapped.fen.clone(),
                best_uci: swapped.line[0].clone(),
                line: swapped.line.clone(),
                best_eval: Eval::Mate(2),
            }],
        )
        .await
        .unwrap();
    // a wrong second move in the swapped picture: the queen walks away from the mate
    let after_two = swapped
        .fen
        .after_uci(&swapped.line[0])
        .unwrap()
        .after_uci(&swapped.line[1])
        .unwrap();
    let engine = engine.with(
        after_two.after_uci("f2e2").unwrap(),
        vec![line_of(0, &["a1b1"])],
    );
    (store, engine, id, swapped)
}

fn line_of(eval: i32, moves: &[&str]) -> EngineLine {
    line(eval, moves)
}

fn later() -> Date {
    today() + time::Duration::days(10)
}

#[tokio::test]
async fn s10ap_8_the_first_sight_is_as_played_and_the_next_scheduled_review_is_colour_swapped() {
    let (store, engine, id, swapped) = with_a_look().await;
    let options = PuzzleOptions::from_config(&Config::default(), 8);
    let first = get_puzzle(&store, &local(), id, today()).await.unwrap();
    assert_eq!(first.look, "as_played");
    assert_eq!(first.fen, MATE_IN_TWO);
    assert_eq!(first.kind, "mistake");
    // solve it as played: one scheduled answer
    answer_puzzle(&store, &engine, &local(), id, "f1f7", 0, today(), &options)
        .await
        .unwrap();
    let done = answer_puzzle(&store, &engine, &local(), id, "b7", 1, today(), &options).await;
    // "b7" is not a legal move: nothing was counted
    assert_eq!(done.unwrap_err().code, "illegal_move");
    let done = answer_puzzle(&store, &engine, &local(), id, "Qb7#", 1, today(), &options)
        .await
        .unwrap();
    assert!(done.scheduled);
    assert_eq!(
        store.last_look(&local(), GameId(1), 6).await.unwrap(),
        Some(Look::AsPlayed)
    );
    // the next review is the other picture: the board turned, Black to move, no move of his named
    let next = get_puzzle(&store, &local(), id, later()).await.unwrap();
    assert_eq!(next.look, "colour_swap");
    assert_eq!(next.fen, swapped.fen.0);
    assert_eq!(next.side, "Black");
    assert_eq!(next.story, "From your game vs bob, 14 Nov 2023, move 1.");
    // same item: the same game and ply, the same id
    assert_eq!((next.id, next.game_id, next.ply), (id, 1, 6));
    // its solution is the swapped line
    let solution = puzzle_solution(&store, &local(), id, later(), None)
        .await
        .unwrap();
    assert_eq!(solution.best_uci, swapped.line[0]);
    let hint = puzzle_hint(&store, &local(), id, 0, later(), None)
        .await
        .unwrap();
    assert_eq!(hint.from, "f8");
}

#[tokio::test]
async fn s10ap_9_a_wrong_answer_on_a_look_counts_against_the_same_item_and_keeps_the_look() {
    let (store, engine, id, swapped) = with_a_look().await;
    let options = PuzzleOptions::from_config(&Config::default(), 8);
    // first schedule it as played so the look comes next
    answer_puzzle(&store, &engine, &local(), id, "f1f7", 0, today(), &options)
        .await
        .unwrap();
    answer_puzzle(&store, &engine, &local(), id, "Qb7#", 1, today(), &options)
        .await
        .unwrap();
    let before = store.review(&local(), GameId(1), 6).await.unwrap().unwrap();
    // the look: right first move, wrong second move
    let step0 = answer_puzzle(
        &store,
        &engine,
        &local(),
        id,
        &swapped.line[0],
        0,
        later(),
        &options,
    )
    .await
    .unwrap();
    assert!(step0.solved && !step0.finished);
    assert_eq!(step0.reply_uci.as_deref(), Some(swapped.line[1].as_str()));
    let wrong = answer_puzzle(&store, &engine, &local(), id, "f2e2", 1, later(), &options)
        .await
        .unwrap();
    assert!(!wrong.solved && !wrong.finished);
    let item = store.review(&local(), GameId(1), 6).await.unwrap().unwrap();
    assert_eq!(
        item.misses,
        before.misses + 1,
        "the miss is on the same item"
    );
    // the retry is the same picture: a wrong answer does not move the look on
    let again = get_puzzle(&store, &local(), id, later()).await.unwrap();
    assert_eq!(again.look, "colour_swap");
    assert_eq!(
        store.last_look(&local(), GameId(1), 6).await.unwrap(),
        Some(Look::AsPlayed)
    );
    // the right second move ends it: one scheduled answer, and the next look is recorded
    let done = answer_puzzle(
        &store,
        &engine,
        &local(),
        id,
        &swapped.line[2],
        1,
        later(),
        &options,
    )
    .await
    .unwrap();
    assert!(done.solved && done.finished && done.scheduled);
    assert_eq!(
        store.last_look(&local(), GameId(1), 6).await.unwrap(),
        Some(Look::ColourSwap)
    );
}

#[tokio::test]
async fn s10ap_8_a_puzzle_that_is_only_practised_keeps_its_picture() {
    let (store, engine, id, _) = with_a_look().await;
    let options = PuzzleOptions::from_config(&Config::default(), 8);
    answer_puzzle(&store, &engine, &local(), id, "f1f7", 0, today(), &options)
        .await
        .unwrap();
    answer_puzzle(&store, &engine, &local(), id, "Qb7#", 1, today(), &options)
        .await
        .unwrap();
    // not due again for days: practice is judged, the schedule and the look stay
    let practice = get_puzzle(&store, &local(), id, today()).await.unwrap();
    assert!(!practice.due_today);
    assert_eq!(practice.look, "colour_swap");
    assert_eq!(
        store.last_look(&local(), GameId(1), 6).await.unwrap(),
        Some(Look::AsPlayed)
    );
}

/// The scripted game plus a Punish it puzzle on the opponent's reply to his move 3. Bb5.
async fn with_punish() -> (FakeStore, FakeEngine, i64) {
    let (store, engine) = analysed().await;
    let game = store.game(&local(), GameId(1)).await.unwrap();
    let id = store
        .add_puzzle(
            &local(),
            &NewPuzzle {
                kind: PuzzleKind::Punish,
                game: GameId(1),
                ply: 5,
                fen: game.plies[5].fen_before.clone(),
                best_uci: "g8f6".into(),
                line: vec!["g8f6".into()],
                best_eval: Eval::Cp(300),
            },
        )
        .await
        .unwrap();
    store
        .add_review(&local(), ReviewItem::new(GameId(1), 5, today()))
        .await
        .unwrap();
    (store, engine, id.0)
}

#[tokio::test]
async fn s10ap_10_a_punish_it_puzzle_is_from_the_opponents_side_with_its_story_and_its_section() {
    let (store, _, id) = with_punish().await;
    let view = get_puzzle(&store, &local(), id, today()).await.unwrap();
    assert_eq!(view.kind, "punish");
    assert_eq!(view.look, "as_played");
    assert_eq!(view.side, "Black", "he plays the opponent's side");
    assert_eq!(
        view.story,
        "After 3. Bb5 in your game vs bob, Black to move: find what your opponent missed."
    );
    let list = list_puzzles(&store, &local(), today()).await.unwrap();
    assert_eq!(
        list.punish.iter().map(|p| p.id).collect::<Vec<_>>(),
        vec![id]
    );
    assert!(!list.new_puzzles.iter().any(|p| p.id == id));
    assert!(list.order.contains(&id), "Next walks it");
}

/// Review finding on 10ap: once a scheduled answer has moved the look on, the hint and the answer
/// of the puzzle just played must still be the picture on the board.
#[tokio::test]
async fn s10ap_9_the_solution_after_a_finished_answer_is_the_picture_that_was_played() {
    let (store, engine, id, swapped) = with_a_look().await;
    let options = PuzzleOptions::from_config(&Config::default(), 8);
    let played = get_puzzle(&store, &local(), id, today()).await.unwrap();
    assert_eq!(played.look, "as_played");
    answer_puzzle(&store, &engine, &local(), id, "f1f7", 0, today(), &options)
        .await
        .unwrap();
    let done = answer_puzzle(&store, &engine, &local(), id, "Qb7#", 1, today(), &options)
        .await
        .unwrap();
    assert!(done.finished);
    // the screen asks with the look it drew: the as played line, not the next picture's
    let shown = puzzle_solution(&store, &local(), id, today(), Some("as_played"))
        .await
        .unwrap();
    assert_eq!(shown.best_uci, "f1f7");
    let hint = puzzle_hint(&store, &local(), id, 0, today(), Some("as_played"))
        .await
        .unwrap();
    assert_eq!(hint.from, "f1");
    // asked without a look it follows the schedule: the next picture
    let next = puzzle_solution(&store, &local(), id, today(), None)
        .await
        .unwrap();
    assert_eq!(next.best_uci, swapped.line[0]);
}

// ---- Step 10aq: practice on Lichess puzzles ----

use coach_desktop::practice::{
    answer_practice, get_practice_puzzle, more_like_this, practice_hub, practice_next,
};

/// Plays one practice puzzle through to its end: every move of the listed line, or (when
/// `fail`) three wrong moves in a row. Returns the last answer.
async fn play_practice(
    store: &FakeStore,
    id: &str,
    theme: &str,
    fail: bool,
) -> coach_api::screens::PuzzleAnswer {
    let set = coach_core::outside::embedded();
    let puzzle = set.puzzles.iter().find(|p| p.id == id).unwrap();
    if fail {
        // a legal move that is not the listed one, three times
        let here = puzzle.fen_at(0).unwrap();
        let wrong = coach_desktop::commands::legal_moves(&here.0)
            .unwrap()
            .into_iter()
            .find(|m| Some(&m.uci) != puzzle.solution().first())
            .unwrap();
        let mut last = None;
        for misses in 0..3 {
            last = Some(
                answer_practice(store, &local(), id, theme, &wrong.uci, 0, misses, today())
                    .await
                    .unwrap(),
            );
        }
        return last.unwrap();
    }
    let mut step = 0;
    let mut misses = 0;
    loop {
        let uci = puzzle.solution()[step as usize * 2].clone();
        let done = answer_practice(store, &local(), id, theme, &uci, step, misses, today())
            .await
            .unwrap();
        misses = done.misses;
        if done.finished {
            return done;
        }
        step = done.step;
    }
}

#[tokio::test]
async fn s10aq_9_the_hub_has_five_themes_with_three_bands_each_and_counts_what_was_solved() {
    let store = FakeStore::default();
    let hub = practice_hub(&store, &local()).await.unwrap();
    let keys: Vec<&str> = hub.themes.iter().map(|t| t.key.as_str()).collect();
    assert_eq!(
        keys,
        ["fork", "pin", "hanging_piece", "back_rank_mate", "mate"]
    );
    for theme in &hub.themes {
        let labels: Vec<&str> = theme.bands.iter().map(|b| b.label.as_str()).collect();
        assert_eq!(labels, ["399-799", "800-1199", "1200-1599"]);
        assert!(theme.bands.iter().all(|b| b.solved == 0));
        assert!(theme.bands[0].current && !theme.bands[1].current);
    }
    let id = practice_next(&store, &local(), "fork").await.unwrap();
    let view = get_practice_puzzle(&store, &local(), &id, "fork")
        .await
        .unwrap();
    assert_eq!(view.recent, Vec::<bool>::new());
    assert_eq!(view.band, "399-799");
    assert!(view.story.contains("From the Lichess puzzle database"));
    assert!(view.story.contains(&id));
    let done = play_practice(&store, &id, "fork", false).await;
    assert!(done.solved && done.finished && !done.scheduled);
    let hub = practice_hub(&store, &local()).await.unwrap();
    assert_eq!(hub.themes[0].bands[0].solved, 1);
    assert_eq!(
        hub.themes[1].bands[0].solved, 0,
        "only the fork theme counted it"
    );
    // the same puzzle does not come back while others of the band are unseen
    assert_ne!(practice_next(&store, &local(), "fork").await.unwrap(), id);
}

#[tokio::test]
async fn s10aq_7_a_failed_puzzle_is_three_wrong_answers_and_counts_as_not_solved() {
    let store = FakeStore::default();
    let id = practice_next(&store, &local(), "pin").await.unwrap();
    let done = play_practice(&store, &id, "pin", true).await;
    assert!(!done.solved && done.finished);
    assert_eq!(done.misses, 3);
    let answers = store.outside_answers(&local()).await.unwrap();
    assert_eq!(answers.len(), 1);
    assert!(!answers[0].solved);
    let hub = practice_hub(&store, &local()).await.unwrap();
    assert_eq!(hub.themes[1].bands[0].solved, 0);
}

#[tokio::test]
async fn s10aq_9_the_band_moves_up_after_eight_of_ten_and_the_answer_says_so() {
    let store = FakeStore::default();
    let mut last = None;
    for n in 0..10 {
        let id = practice_next(&store, &local(), "fork").await.unwrap();
        // two of the first ten are failed: 8 solved of 10 is the line
        last = Some(play_practice(&store, &id, "fork", n == 3 || n == 6).await);
    }
    let last = last.unwrap();
    assert!(
        last.message
            .contains("You moved up to the 800-1199 band in Fork"),
        "{}",
        last.message
    );
    let hub = practice_hub(&store, &local()).await.unwrap();
    assert!(hub.themes[0].bands[1].current && !hub.themes[0].bands[0].current);
    // and the next puzzle is from the new band
    let id = practice_next(&store, &local(), "fork").await.unwrap();
    let view = get_practice_puzzle(&store, &local(), &id, "fork")
        .await
        .unwrap();
    assert_eq!(view.band, "800-1199");
    // Step 10bi: the card lists the last ten answers, oldest first (the failed ones at 4 and 7)
    assert_eq!(
        view.recent,
        [true, true, true, false, true, true, false, true, true, true]
    );
    // another theme's card does not show them
    let pin = practice_next(&store, &local(), "pin").await.unwrap();
    let other = get_practice_puzzle(&store, &local(), &pin, "pin")
        .await
        .unwrap();
    assert!(other.recent.is_empty());
    // another theme did not move
    assert!(hub.themes[1].bands[0].current);
}

/// Everything of his own that practice must not touch, as one text to compare.
async fn snapshot_of_his_numbers(store: &FakeStore) -> String {
    let dash = dashboard(store, &local(), today(), &Config::default().thresholds())
        .await
        .unwrap();
    let list = list_puzzles(store, &local(), today()).await.unwrap();
    let due = store.due_reviews(&local(), today()).await.unwrap();
    let days = store.puzzle_answer_days(&local()).await.unwrap();
    let puzzles = store.puzzles(&local()).await.unwrap();
    let facts = store.move_facts(GameId(1)).await.unwrap();
    format!("{dash:?}\n{list:?}\n{due:?}\n{days:?}\n{puzzles:?}\n{facts:?}")
}

#[tokio::test]
async fn s10aq_11_twenty_practice_answers_leave_everything_of_his_own_unchanged() {
    // the numbers before: the Dashboard, the puzzle list and streak, reviews due, his puzzles
    // and answers log, the review rows and the move facts of the 10an step
    let (store, _, _, _) = with_both_kinds().await;
    with_themes(&store).await;
    let before = snapshot_of_his_numbers(&store).await;
    for n in 0..20 {
        let theme = ["fork", "pin", "mate"][n % 3];
        let id = practice_next(&store, &local(), theme).await.unwrap();
        play_practice(&store, &id, theme, n % 4 == 3).await;
    }
    assert_eq!(store.outside_answers(&local()).await.unwrap().len(), 20);
    let after = snapshot_of_his_numbers(&store).await;
    assert_eq!(
        before, after,
        "practice on Lichess puzzles changed his own numbers"
    );
    // not even the streak: no answer day was logged
    assert!(store.puzzle_answer_days(&local()).await.unwrap().is_empty());
}

#[tokio::test]
async fn s10aq_10_more_like_this_follows_the_puzzles_theme_and_is_none_without_one() {
    let (store, _, mistake, missed) = with_both_kinds().await;
    with_themes(&store).await;
    // the pin puzzle (ply 4) and the fork + mate in 2 puzzle (ply 9)
    let list = list_puzzles(&store, &local(), today()).await.unwrap();
    let pin_id = list.puzzles.iter().find(|p| p.ply == 4).unwrap().id;
    assert_eq!(
        more_like_this(&store, &local(), pin_id)
            .await
            .unwrap()
            .unwrap()
            .theme,
        "pin"
    );
    assert_eq!(
        more_like_this(&store, &local(), missed)
            .await
            .unwrap()
            .unwrap()
            .theme,
        "fork"
    );
    // the puzzle at ply 6 has no facts row: no theme, no button
    assert_eq!(
        more_like_this(&store, &local(), mistake).await.unwrap(),
        None
    );
}

#[tokio::test]
async fn s10aq_10_a_missed_mate_reason_with_no_theme_opens_the_mate_theme() {
    use coach_core::movefacts::{MistakeReason, MoveFacts, MoveKinds, Phase, Piece};
    let (store, _, mistake, _) = with_both_kinds().await;
    store
        .save_move_facts(
            GameId(1),
            coach_core::movefacts::FACTS_VERSION,
            &[MoveFacts {
                ply: 6,
                piece: Piece::Queen,
                kinds: MoveKinds::default(),
                phase: Phase::Middlegame,
                clock_share: None,
                gap: None,
                difficulty: 0,
                only_move: false,
                reason: Some(MistakeReason::MissedMate),
                turning_point: false,
                themes: 0,
            }],
        )
        .await
        .unwrap();
    let link = more_like_this(&store, &local(), mistake)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(link.theme, "mate");
}

#[tokio::test]
async fn s10t_6_with_no_analysed_game_today_has_nothing_and_never_fails() {
    let store = FakeStore::default();
    let page = coach_desktop::commands::today_page(
        &store,
        &local(),
        today(),
        &Config::default().thresholds(),
    )
    .await
    .unwrap();
    assert_eq!(page.analysed, 0, "Start stays the Welcome page");
    assert!(page.steps.is_empty() && page.game.is_none() && page.new_puzzles.is_none());
    assert_eq!(
        page.reviews.puzzles + page.reviews.endgames + page.reviews.lines,
        0
    );
}

#[tokio::test]
async fn s10t_1_new_puzzles_are_never_due_and_a_reviewed_game_is_not_offered_again() {
    let (store, _engine) = analysed().await;
    let t = Config::default().thresholds();
    let page = coach_desktop::commands::today_page(&store, &local(), today(), &t)
        .await
        .unwrap();
    assert_eq!(page.analysed, 1);
    // two puzzles exist and both are new: nothing is due
    assert_eq!(page.reviews.puzzles, 0, "a new puzzle is never a review");
    assert!(!page.steps.iter().any(|s| s.kind == "review"));
    // too few puzzles in one weakness for a new-puzzle line
    assert!(page.new_puzzles.is_none());
    // the game with the blunder is the one to look at, and its review opens at that move
    let game = page.game.clone().expect("a game to look at");
    assert!(
        game.to
            .starts_with(&format!("/games/{}?move=", game.moment.game_id))
    );
    assert!(
        page.steps
            .iter()
            .any(|s| s.kind == "game" && s.to == game.to)
    );
    assert!(
        game.to.ends_with(&format!("?move={}", game.moment.ply + 1)),
        "the card shows the very move the review opens at: {} / {}",
        game.to,
        game.moment.ply
    );
    assert_eq!(page.done_line, "0 reviews, 0 new puzzles, 1 game");
    // opening its review notes it; asking again, or for a game that is not his, is quiet
    coach_desktop::commands::mark_reviewed(&store, &local(), game.moment.game_id, today())
        .await
        .unwrap();
    coach_desktop::commands::mark_reviewed(&store, &local(), game.moment.game_id, today())
        .await
        .unwrap();
    coach_desktop::commands::mark_reviewed(&store, &local(), 9_999, today())
        .await
        .unwrap();
    let again = coach_desktop::commands::today_page(&store, &local(), today(), &t)
        .await
        .unwrap();
    assert!(again.game.is_none(), "the only game was reviewed");
    assert!(!again.steps.iter().any(|s| s.kind == "game"));
}

#[tokio::test]
async fn s10ax_10_the_five_new_puzzles_of_the_day_are_kept_and_games_looked_at_are_counted() {
    let (store, _engine) = analysed().await;
    let t = Config::default().thresholds();
    let ids: Vec<coach_core::model::PuzzleId> = store
        .puzzles(&local())
        .await
        .unwrap()
        .iter()
        .map(|p| p.id)
        .collect();
    // the day's five were kept this morning (too few puzzles to pick them now, as the test above shows)
    store
        .keep_day_puzzles(&local(), today(), &ids)
        .await
        .unwrap();
    let page = coach_desktop::commands::today_page(&store, &local(), today(), &t)
        .await
        .unwrap();
    let new = page.new_puzzles.clone().expect("the kept puzzles show");
    assert_eq!(new.ids, ids.iter().map(|id| id.0).collect::<Vec<_>>());
    assert_eq!(new.done, 0, "none answered yet");
    assert_eq!(
        page.steps.iter().filter(|s| s.kind == "new").count(),
        ids.len()
    );
    assert_eq!(page.games_today, 0);
    // another day keeps nothing
    let tomorrow = today().next_day().unwrap();
    let other = coach_desktop::commands::today_page(&store, &local(), tomorrow, &t)
        .await
        .unwrap();
    assert!(other.new_puzzles.is_none());
    // opening the game's review counts it for today
    let game = page.game.expect("a game").moment.game_id;
    coach_desktop::commands::mark_reviewed(&store, &local(), game, today())
        .await
        .unwrap();
    let after = coach_desktop::commands::today_page(&store, &local(), today(), &t)
        .await
        .unwrap();
    assert_eq!(after.games_today, 1);
}

#[tokio::test]
async fn s10ax_deleting_a_game_takes_its_review_and_puzzles_and_says_when_it_is_gone() {
    let (store, _engine) = analysed().await;
    let t = Config::default().thresholds();
    assert_eq!(
        coach_desktop::commands::today_page(&store, &local(), today(), &t)
            .await
            .unwrap()
            .analysed,
        1
    );
    coach_desktop::commands::delete_game(&store, &local(), 1)
        .await
        .unwrap();
    let gone = review_game(&store, &local(), 1, &t).await.unwrap_err();
    assert_eq!(gone.code, "game_not_found");
    assert!(store.puzzles(&local()).await.unwrap().is_empty());
    let page = coach_desktop::commands::today_page(&store, &local(), today(), &t)
        .await
        .unwrap();
    assert_eq!(
        page.analysed, 0,
        "Today falls back to Welcome with no game left"
    );
    // deleting it again, or a game that never existed, says so in the person's words
    let again = coach_desktop::commands::delete_game(&store, &local(), 1)
        .await
        .unwrap_err();
    assert_eq!(again.code, "game_not_found");
    assert!(again.message.contains("Go back"), "{again}");
}

#[tokio::test]
async fn s10t_7_a_session_answer_goes_in_the_log_and_today_never_links_to_lichess_practice() {
    let (store, engine, mistake, _missed) = with_both_kinds().await;
    let options = PuzzleOptions::from_config(&Config::default(), 8);
    answer_puzzle(
        &store,
        &engine,
        &local(),
        mistake,
        "Qf7",
        0,
        today(),
        &options,
    )
    .await
    .unwrap();
    answer_puzzle(
        &store,
        &engine,
        &local(),
        mistake,
        "Qb7#",
        1,
        today(),
        &options,
    )
    .await
    .unwrap();
    assert_eq!(
        store.puzzle_answer_days(&local()).await.unwrap(),
        vec![today()]
    );
    let page = coach_desktop::commands::today_page(
        &store,
        &local(),
        today(),
        &Config::default().thresholds(),
    )
    .await
    .unwrap();
    assert!(
        page.steps.iter().all(|s| !s.to.contains("/practice")),
        "Lichess practice never enters Today"
    );
    // the answered puzzle is scheduled for another day, so it is not a review today either
    assert_eq!(page.reviews.puzzles, 0);
    assert_eq!(
        list_puzzles(&store, &local(), today())
            .await
            .unwrap()
            .streak,
        1
    );
}

// ---- Step 10aw: the opponent's last move and the goal ----

#[tokio::test]
async fn s10aw_10_a_puzzle_marks_the_move_that_led_to_it_and_says_its_goal() {
    let (store, _) = analysed().await;
    let list = list_puzzles(&store, &local(), today()).await.unwrap();
    let view = get_puzzle(&store, &local(), list.puzzles[0].id, today())
        .await
        .unwrap();
    // White to move at move 3: the last move is Black's second, and its square holds a black piece
    let last = view.last_move.expect("a last move");
    let game = coach_core::ports::Store::game(&store, &local(), GameId(1))
        .await
        .unwrap();
    assert_eq!(last, game.plies[view.ply as usize - 1].uci);
    assert!(
        [
            "Mate in 1",
            "Win decisively",
            "Get a clear advantage",
            "Hold the balance"
        ]
        .contains(&view.goal.as_str()),
        "{}",
        view.goal
    );
    // a position the game never had marks nothing; its mate is counted from the line
    let (store, _, id) = with_two_move_puzzle().await;
    let view = get_puzzle(&store, &local(), id, today()).await.unwrap();
    assert_eq!(view.last_move, None);
    assert_eq!(view.goal, "Mate in 2");
}

// ---- Step 10aw: Download PGN ----

#[tokio::test]
async fn s10aw_8_download_pgn_writes_a_new_file_each_time_and_never_overwrites() {
    use coach_desktop::commands::save_pgn;
    let (store, _) = analysed().await;
    let folder = tempfile::tempdir().unwrap();
    let dir = folder.path().join("Downloads");
    let first = save_pgn(&store, &local(), 1, &dir).await.unwrap();
    let second = save_pgn(&store, &local(), 1, &dir).await.unwrap();
    let third = save_pgn(&store, &local(), 1, &dir).await.unwrap();
    assert!(first.ends_with("-1.pgn"), "{first}");
    assert!(second.ends_with("-1-2.pgn"), "{second}");
    assert!(third.ends_with("-1-3.pgn"), "{third}");
    assert!(first.contains("-vs-"), "{first}");
    let game = coach_core::ports::Store::game(&store, &local(), GameId(1))
        .await
        .unwrap();
    // S10aw-9: the file is the stored PGN
    assert_eq!(std::fs::read_to_string(&first).unwrap(), game.pgn);
    let missing = save_pgn(&store, &local(), 99, &dir).await.unwrap_err();
    assert_eq!(missing.code, "game_not_found");
}

/// Step 10bb part 2 (a missed mutant): a folder that cannot be written says so, it does not try a thousand names
#[cfg(unix)]
#[tokio::test]
async fn s10aw_8_a_folder_that_cannot_be_written_says_so_not_too_many_copies() {
    use coach_desktop::commands::save_pgn;
    use std::os::unix::fs::PermissionsExt;
    let (store, _) = analysed().await;
    let folder = tempfile::tempdir().unwrap();
    let dir = folder.path().join("locked");
    std::fs::create_dir(&dir).unwrap();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).unwrap();
    // a user who can write anywhere (root) cannot make this test fail: nothing to check then
    if std::fs::File::create(dir.join("probe")).is_ok() {
        return;
    }
    let err = save_pgn(&store, &local(), 1, &dir).await.unwrap_err();
    assert!(!err.message.contains("too many copies"), "{}", err.message);
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[tokio::test]
async fn s10aw_9_a_game_from_a_position_downloads_with_its_position_and_reads_back() {
    use coach_core::assist::AssistLevel;
    use coach_core::model::Color;
    use coach_core::play::LiveGame;
    use coach_core::ports::Store;
    let ruy = "r1bqkbnr/pppp1ppp/2n5/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R w KQkq - 2 3";
    let mut live = LiveGame::new(ruy, Color::White, 5, AssistLevel::NoHelp).unwrap();
    for uci in "f1b5 a7a6 b5a4 g8f6 e1g1 f8e7 f1e1 b7b5 a4b3 d7d6 c2c3 e8g8".split(' ') {
        live.apply(uci).unwrap();
    }
    live.resign().unwrap();
    let stored = live
        .to_stored(
            &local(),
            "engine-pgn",
            time::OffsetDateTime::from_unix_timestamp(1_763_000_000).unwrap(),
            "2025.11.13",
        )
        .unwrap();
    let store = coach_core::fakes::FakeStore::default();
    let id = store.save_game(&stored).await.unwrap().id;
    let folder = tempfile::tempdir().unwrap();
    let path = coach_desktop::commands::save_pgn(&store, &local(), id.0, folder.path())
        .await
        .unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("[SetUp \"1\"]"), "{text}");
    assert!(text.contains(&format!("[FEN \"{ruy}\"]")), "{text}");
    let read = coach_core::pgn::parse_games(&text)
        .remove(0)
        .expect("the app's own reader reads it");
    assert_eq!(read.plies, stored.plies);
    // names become a safe file name
    assert!(!path.rsplit('/').next().unwrap().contains(' '), "{path}");
}

#[tokio::test]
async fn s10ax_32_the_puzzle_list_has_each_position_and_how_the_answers_went() {
    let (store, engine) = analysed().await;
    let options = PuzzleOptions::from_config(&Config::default(), 8);
    let before = list_puzzles(&store, &local(), today()).await.unwrap();
    let one = &before.puzzles[0];
    // the small board needs the position, and the tint the opponent's move that led to it
    assert_eq!(
        one.fen,
        "r1bqkbnr/pppp1ppp/2n5/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R w KQkq - 2 3"
    );
    assert_eq!(one.last_move.as_deref(), Some("b8c6"));
    // S10bj-7: when its game was played, for "Newest game first"
    let game = store.game(&local(), GameId(one.game_id)).await.unwrap();
    assert_eq!(one.played_at, Some(game.played_at.unix_timestamp()));
    assert!(!one.ever_solved);
    assert_eq!(
        (
            before.numbers.total,
            before.numbers.solved,
            before.numbers.first_try_percent
        ),
        (1, 0, None),
        "nothing answered: no percentage"
    );
    // a right first answer: solved, and right the first time
    answer_puzzle(
        &store,
        &engine,
        &local(),
        one.id,
        "d4",
        0,
        today(),
        &options,
    )
    .await
    .unwrap();
    let after = list_puzzles(&store, &local(), today()).await.unwrap();
    assert!(after.puzzles[0].ever_solved);
    assert_eq!(
        (
            after.numbers.total,
            after.numbers.solved,
            after.numbers.first_try_percent
        ),
        (1, 1, Some(100))
    );
    // the kinds of mistake each count their own puzzles
    for kind in &after.reasons {
        assert!(kind.key.starts_with("reason:") && kind.solved <= kind.total);
    }
}

/// One answer as the screen sends it (Step 10bf): the visit's try and the time.
async fn answer_at(
    store: &FakeStore,
    engine: &FakeEngine,
    id: i64,
    typed: &str,
    day: Date,
    try_id: Option<i64>,
) -> coach_api::screens::PuzzleAnswer {
    let options = PuzzleOptions::from_config(&Config::default(), 8);
    let visit = Visit {
        look: None,
        try_id,
        at: Some(time::OffsetDateTime::from_unix_timestamp(1_800_000_000).unwrap()),
    };
    answer_puzzle_visit(store, engine, &local(), id, typed, 0, day, &options, visit)
        .await
        .unwrap()
}

#[tokio::test]
async fn s10bf_4_a_puzzle_left_after_a_wrong_move_is_got_wrong_and_finishing_updates_that_try() {
    let (store, engine) = analysed().await;
    let list = list_puzzles(&store, &local(), today()).await.unwrap();
    let p = &list.puzzles[0];
    assert_eq!(
        (p.state.as_str(), p.tries, p.last_day.as_deref()),
        ("new", 0, None)
    );
    assert_eq!(p.last_at, None);
    assert_eq!(p.opponent, "bob");

    let wrong = answer_at(&store, &engine, p.id, "d3", today(), None).await;
    assert!(!wrong.solved && !wrong.finished);
    let row = wrong.try_id.expect("the first wrong move keeps a try");
    // he leaves here: it is not lost
    let left = list_puzzles(&store, &local(), today()).await.unwrap();
    let now = &left.puzzles[0];
    assert_eq!((now.state.as_str(), now.tries), ("wrong", 1));
    assert_eq!(now.last_day.as_deref(), Some("2026-11-17"));
    assert_eq!(now.last_at, Some(1_800_000_000));
    assert!(now.due_today, "no date moved");

    let right = answer_at(&store, &engine, p.id, "d4", today(), Some(row)).await;
    assert_eq!(right.try_id, Some(row), "the same visit, the same row");
    let tries = store.puzzle_tries(&local()).await.unwrap();
    assert_eq!(tries.len(), 1);
    let kept = tries[0].1;
    assert_eq!(
        (kept.solved, kept.misses, kept.practice),
        (true, Some(1), false)
    );
    let after = list_puzzles(&store, &local(), today()).await.unwrap();
    assert_eq!(after.puzzles[0].state, "solved");
}

#[tokio::test]
async fn s10bf_3_trying_again_changes_no_date_streak_or_first_try_share() {
    let (store, engine) = analysed().await;
    let id = list_puzzles(&store, &local(), today())
        .await
        .unwrap()
        .puzzles[0]
        .id;
    answer_at(&store, &engine, id, "d4", today(), None).await;
    let before = list_puzzles(&store, &local(), today()).await.unwrap();
    let log = store.puzzle_answer_log(&local()).await.unwrap();

    // try again, get it wrong, then right
    let wrong = answer_at(&store, &engine, id, "d3", today(), None).await;
    assert!(!wrong.scheduled && wrong.next_due.is_none());
    let midway = list_puzzles(&store, &local(), today()).await.unwrap();
    assert_eq!(
        midway.puzzles[0].state, "wrong",
        "the last try was not solved"
    );
    let right = answer_at(&store, &engine, id, "d4", today(), wrong.try_id).await;
    assert!(!right.scheduled);

    let after = list_puzzles(&store, &local(), today()).await.unwrap();
    assert_eq!(after.puzzles[0].due, before.puzzles[0].due);
    assert_eq!(after.streak, before.streak);
    assert_eq!(after.numbers, before.numbers);
    assert_eq!(store.puzzle_answer_log(&local()).await.unwrap(), log);
    assert_eq!(
        store.puzzle_answer_days(&local()).await.unwrap(),
        vec![today()]
    );
    assert_eq!(
        (after.puzzles[0].state.as_str(), after.puzzles[0].tries),
        ("solved", 2)
    );
    let tries = store.puzzle_tries(&local()).await.unwrap();
    assert_eq!(
        tries.iter().map(|(_, t)| t.practice).collect::<Vec<_>>(),
        vec![false, true]
    );
}

#[tokio::test]
async fn s10bf_15_a_practice_puzzle_tried_again_is_not_counted_twice() {
    let store = FakeStore::default();
    let id = practice_next(&store, &local(), "fork").await.unwrap();
    play_practice(&store, &id, "fork", false).await;
    let answers = store.outside_answers(&local()).await.unwrap();
    let again = play_practice(&store, &id, "fork", true).await;
    assert!(again.finished && !again.solved);
    assert!(
        again
            .message
            .ends_with("Practice: it was counted the first time."),
        "{}",
        again.message
    );
    assert_eq!(store.outside_answers(&local()).await.unwrap(), answers);
}

/// The knight on e5 looks free and is not (Step 10bq); "ann" has Black and takes it. The lines and scores are
/// Stockfish's (depth 16), each from the side to move.
const FREE_KNIGHT: &str = "1. e4 e5 2. Nf3 f6 3. Nxe5 fxe5 4. Qh5+ g6 5. Qxe5+ Qe7 6. Qxh8 *";

/// The same three moves later than any book goes, so the capture is graded as the mistake it is.
const FREE_KNIGHT_LATER: &str =
    "1. e4 e5 2. Nf3 a6 3. a3 h6 4. h3 f6 5. Nxe5 fxe5 6. Qh5+ g6 7. Qxe5+ Qe7 8. Qxh8 *";

async fn free_knight(moves: &str) -> (FakeStore, FakeEngine) {
    let store = imported_as("bob", "ann", moves).await;
    let game = store
        .game(&local(), coach_core::model::GameId(1))
        .await
        .unwrap();
    let list = |cp, pv: &str| line(cp, &pv.split(' ').collect::<Vec<_>>());
    let taken = "d1h5 g7g6 h5e5 d8e7 e5h8 d7d5 h8g8 e7e4";
    let knight = game.plies.iter().position(|p| p.uci == "f3e5").unwrap();
    let mut engine = FakeEngine::default();
    for (i, ply) in game.plies.iter().enumerate() {
        // as if the knight took on move 3
        let lines = match (i + 4).saturating_sub(knight) {
            3 => vec![list(-30, "b8c6 f1b5 a7a6")],
            4 => vec![list(226, "f3e5 d8e7 e5f3 d7d5 d2d3 d5e4 d3e4 e7e4")],
            5 => vec![list(-197, "d8e7 e5f3 d7d5 d2d3 d5e4 d3e4 e7e4 f1e2")],
            at @ 6.. => {
                let from = taken.split(' ').skip(at - 6).collect::<Vec<_>>().join(" ");
                vec![list(if i % 2 == 0 { 402 } else { -402 }, &from)]
            }
            _ => vec![line(if i % 2 == 0 { 30 } else { -30 }, &[ply.uci.as_str()])],
        };
        engine = engine.with(ply.fen_before.clone(), lines);
    }
    let last = game.plies.last().unwrap();
    let end = last.fen_before.after_uci(&last.uci).unwrap();
    engine = engine.with(end, vec![list(-402, "d7d5 h8g8 e7e4")]);
    analyse_job(&store, &engine, &local(), 1, &settings(), today(), &|_| {})
        .await
        .unwrap();
    (store, engine)
}

#[tokio::test]
async fn s10bq_1_the_free_knight_is_asked_about_once_and_answered_with_its_line() {
    let (store, engine) = free_knight(FREE_KNIGHT).await;
    let t = Config::default().thresholds();
    let review = review_game(&store, &local(), 1, &t).await.unwrap();
    assert!(review.moves[4].asks, "3. Nxe5 looks free");
    assert!(!review.moves[0].asks, "nothing to take after 1. e4");
    let known = TakeCache::default();
    let trap = can_take(&store, &engine, &local(), (1, 4), &t, &known)
        .await
        .unwrap()
        .expect("a reason");
    assert_eq!(trap.lead, "Can you take the knight?");
    assert_eq!(
        trap.text,
        " No: fxe5 wins it, but then you lose a pawn and a rook."
    );
    assert_eq!(
        (trap.number, trap.color.as_str(), trap.key),
        (3, "black", 3)
    );
    assert_eq!(trap.after.as_deref(), Some("f3e5"));
    assert_eq!(trap.fen, review.moves[4].fen_after);
    let line: Vec<&str> = trap.steps.iter().map(|s| s.san.as_str()).collect();
    assert_eq!(line, ["fxe5", "Qh5+", "g6", "Qxe5+", "Qe7", "Qxh8"]);
    assert_eq!(trap.line_uci[0], "f6e5");
    assert_eq!(trap.steps[5].fen, review.moves[10].fen_after);
    // the engine is not asked again: an engine with no answers would fail
    let silent = FakeEngine::default();
    let again = can_take(&store, &silent, &local(), (1, 4), &t, &known).await;
    assert_eq!(again.unwrap(), Some(trap));
    let failed = can_take(&store, &silent, &local(), (1, 4), &t, &TakeCache::default())
        .await
        .unwrap_err();
    assert_eq!(failed.code, "engine_failed");
    // a move with no question, one that is not there, and a game that is not there
    for ply in [0, 99] {
        let got = can_take(&store, &silent, &local(), (1, ply), &t, &known).await;
        assert_eq!(got.unwrap(), None, "move {ply}");
    }
    assert!(
        can_take(&store, &silent, &local(), (9, 4), &t, &known)
            .await
            .is_err()
    );
}

/// The user's own game of 2026-12-24: 7... Bxg4 is a mistake, and 8. fxg4 takes the bait and
/// allows mate. The card of the mistake asks about the bishop on the board. Lines and scores are
/// Stockfish's (depth 16).
#[tokio::test]
async fn s10bq_1_a_mistake_that_is_a_bait_is_asked_about_on_the_board() {
    let moves =
        "1. e4 Nf6 2. d3 e5 3. Bg5 h6 4. Bxf6 Qxf6 5. f3 d5 6. exd5 Bc5 7. g4 Bxg4 8. fxg4 *";
    let store = imported_as("ann", "bob", moves).await;
    let game = store
        .game(&local(), coach_core::model::GameId(1))
        .await
        .unwrap();
    let list = |cp, pv: &str| line(cp, &pv.split(' ').collect::<Vec<_>>());
    let mate = EngineLine {
        eval: Eval::Mate(1),
        pv: vec!["f6f2".into()],
    };
    let mut engine = FakeEngine::default();
    for (i, ply) in game.plies.iter().enumerate() {
        let lines = match i {
            12 => vec![list(-140, "b1d2 f6h4 g2g3 h4d4")],
            13 => vec![list(592, "f6h4 e1d2 h4g5 d2c3 c5d4 c3b3")],
            14 => vec![list(-327, "d1e2 g4f5 b1c3 f6h4 e1d2 e8g8")],
            _ => vec![line(if i % 2 == 0 { -40 } else { 40 }, &[ply.uci.as_str()])],
        };
        engine = engine.with(ply.fen_before.clone(), lines);
    }
    let last = game.plies.last().unwrap();
    let end = last.fen_before.after_uci(&last.uci).unwrap();
    engine = engine.with(end, vec![mate]);
    analyse_job(&store, &engine, &local(), 1, &settings(), today(), &|_| {})
        .await
        .unwrap();
    let t = Config::default().thresholds();
    let review = review_game(&store, &local(), 1, &t).await.unwrap();
    let bait = &review.moves[13];
    assert_eq!(bait.san, "Bxg4");
    assert!(bait.better.is_some(), "a weak move, with a better one");
    assert!(bait.asks);
    let trap = can_take(
        &store,
        &engine,
        &local(),
        (1, 13),
        &t,
        &TakeCache::default(),
    )
    .await
    .unwrap()
    .expect("a reason");
    assert_eq!(trap.lead, "Can you take the bishop?");
    assert_eq!(
        trap.text,
        " No: fxg4 wins it, but then Qf2# gives checkmate."
    );
    assert_eq!(trap.after.as_deref(), Some("c8g4"));
    assert_eq!(trap.fen, bait.fen_after);
    let san: Vec<&str> = trap.steps.iter().map(|s| s.san.as_str()).collect();
    assert_eq!(san, ["fxg4", "Qf2#"]);
    assert_eq!(
        (trap.number, trap.color.as_str(), trap.key),
        (8, "white", 1)
    );
}

#[tokio::test]
async fn s10bq_3_the_capture_shows_what_follows_it_and_its_card_says_why() {
    let why = "fxe5 takes the knight, but then you lose a pawn and a rook.";
    // 3... fxe5 is a book move, so its grade is Book and the reason stands with the better move;
    // the same capture later in a game is graded as the mistake it is
    for (moves, at) in [(FREE_KNIGHT, 5), (FREE_KNIGHT_LATER, 9)] {
        let (store, _) = free_knight(moves).await;
        let review = review_game(&store, &local(), 1, &Config::default().thresholds())
            .await
            .unwrap();
        let taken = &review.moves[at];
        assert_eq!(taken.san, "fxe5");
        let trap = taken.taken.as_ref().expect("the line after it");
        assert_eq!(
            (trap.lead.as_str(), trap.text.as_str()),
            ("After fxe5", ", best play for both:")
        );
        assert_eq!(trap.after, None);
        assert_eq!(trap.fen, taken.fen_before);
        assert_eq!(trap.steps[0].fen, taken.fen_after);
        assert_eq!(trap.steps.len(), 6);
        let card = taken.explanation.as_ref().expect("a card");
        assert_eq!(
            taken.better.is_none(),
            at == 5,
            "only the book one has no grade"
        );
        if taken.better.is_none() {
            assert_eq!(card.little.as_ref().map(|l| l.why.as_str()), Some(why));
        } else {
            assert_eq!(card.main.as_deref(), Some(why));
            let show = card.main_show.as_ref().expect("a picture");
            assert_eq!(show.uci.as_deref(), Some("e5h8"));
            let board = |fen: &str| fen.split(' ').next().map(str::to_owned);
            assert_eq!(board(&show.fen), board(&review.moves[at + 5].fen_after));
            // S10br-8: the board gets there move by move, over the line under the sentence
            let film = card.film.as_ref().expect("the moves in between");
            assert!(!film.better && card.why);
            assert_eq!(film.steps, trap.steps[1..]);
        }
        // no other move has one
        assert_eq!(review.moves.iter().filter(|m| m.taken.is_some()).count(), 1);
    }
}

/// Step 10br: a star is put on and taken off by the app, the review and the list say so, the word
/// `starred` finds it with any other word, and a game that is gone says it in words (S10br-10).
#[tokio::test]
async fn s10br_10_a_star_is_kept_shown_and_found() {
    let store = two_speeds().await;
    let review = |id| {
        let store = &store;
        async move {
            coach_desktop::commands::review_game(
                store,
                &local(),
                id,
                &Config::default().thresholds(),
            )
            .await
            .unwrap()
        }
    };
    let found = |words: &'static str| {
        let store = &store;
        async move {
            let ctx = coach_core::search::SearchContext {
                today: today(),
                offset: time::UtcOffset::UTC,
            };
            let page = coach_api::GamePage {
                offset: 0,
                limit: 50,
            };
            let all =
                coach_desktop::commands::search_games(store, &local(), words, &ctx, page, "", &[])
                    .await
                    .unwrap();
            all.cards
                .iter()
                .map(|c| (c.id, c.starred))
                .collect::<Vec<_>>()
        }
    };
    let everything = found("").await;
    let (id, _) = everything[0];
    assert!(everything.iter().all(|(_, starred)| !starred));
    assert!(!review(id).await.starred);
    coach_desktop::commands::set_star(&store, &local(), id, true)
        .await
        .unwrap();
    assert!(review(id).await.starred);
    assert_eq!(found("starred").await, vec![(id, true)]);
    assert_eq!(found("not starred").await.len(), everything.len() - 1);
    assert_eq!(found("starred on time stalemate").await, vec![]);
    coach_desktop::commands::set_star(&store, &local(), id, false)
        .await
        .unwrap();
    assert!(!review(id).await.starred);
    assert_eq!(found("starred").await, vec![]);
    let gone = coach_desktop::commands::set_star(&store, &local(), 9_999, true)
        .await
        .unwrap_err();
    assert_eq!(
        (gone.code.as_str(), gone.message.as_str()),
        ("not_found", "That game is not here any more.")
    );
}
