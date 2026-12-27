//! Step 6: building puzzles from analysed games and checking answers, over the fakes.
#![cfg(feature = "testing")]
// Integration tests may unwrap: a panic is the failure report.
#![allow(clippy::unwrap_used)]

use coach_core::error::EngineError;
use coach_core::fakes::{FakeEngine, FakeStore};
use coach_core::model::*;
use coach_core::ports::{Engine, Store};
use coach_core::puzzles::{
    Options, PuzzleError, Verdict, build_puzzles, build_puzzles_for_game, build_variants_for_game,
    check_move,
};
use coach_core::winchance::{win_chance, win_chance_cp};
use std::sync::atomic::{AtomicU32, Ordering};
use time::{Date, Month, OffsetDateTime};

/// The game e4, e5, Qh5: the third ply (index 2) is the user's move and the position before
/// it is the puzzle position.
const MOVES: [&str; 3] = ["e2e4", "e7e5", "d1h5"];

fn today() -> Date {
    Date::from_calendar_date(2026, Month::November, 16).unwrap()
}

fn fens() -> Vec<Fen> {
    let mut out = vec![Fen(START_FEN.into())];
    for m in MOVES {
        let next = out.last().unwrap().after_uci(m).unwrap();
        out.push(next);
    }
    out
}

fn game(user: &str) -> StoredGame {
    let f = fens();
    StoredGame {
        user: UserId(user.into()),
        source: SourceName::Lichess,
        source_id: "g1".into(),
        pgn: "*".into(),
        played_at: OffsetDateTime::from_unix_timestamp(1_700_000_000).unwrap(),
        white: user.into(),
        black: "bob".into(),
        my_color: Some(Color::White),
        result: GameResult::Unfinished,
        time_control: TimeControl::Unknown,
        my_rating: None,
        opening_eco: None,
        details: coach_core::details::GameDetails::default(),
        plies: MOVES
            .iter()
            .enumerate()
            .map(|(i, uci)| Ply {
                san: (*uci).into(),
                uci: (*uci).into(),
                fen_before: f[i].clone(),
                clock_ms: None,
            })
            .collect(),
    }
}

fn row(ply: u32, label: Option<MoveLabel>) -> PlyEval {
    PlyEval {
        label,
        depth: 12,
        best_uci: Some("g1f3".into()),
        ..PlyEval::bare(ply, Eval::Cp(0))
    }
}

/// A saved, fully analysed game whose move at ply 2 has `label`.
async fn analysed(store: &FakeStore, user: &str, label: Option<MoveLabel>) -> GameId {
    let id = store.save_game(&game(user)).await.unwrap().id;
    let rows: Vec<PlyEval> = (0..=3)
        .map(|p| row(p, if p == 2 { label } else { None }))
        .collect();
    store.save_ply_evals(id, &rows).await.unwrap();
    id
}

fn lines(best: (i32, &str), second: Option<(i32, &str)>) -> Vec<EngineLine> {
    let mk = |(cp, mv): (i32, &str)| EngineLine {
        eval: Eval::Cp(cp),
        pv: vec![mv.into(), "e7e6".into()],
    };
    std::iter::once(best).chain(second).map(mk).collect()
}

fn options() -> Options {
    Options {
        depth: 12,
        min_gap: 15.0,
        margin: 3.0,
    }
}

fn ann() -> UserId {
    UserId("ann".into())
}

const NO_PROGRESS: fn(u32, u32) = |_, _| {};

/// An engine that knows the puzzle position (before ply 2) and nothing else: asking it about any
/// other position is an error, which proves the code did not search it.
fn puzzle_engine(second: Option<(i32, &str)>) -> FakeEngine {
    FakeEngine::default().with(fens()[2].clone(), lines((50, "g1f3"), second))
}

#[tokio::test]
async fn s6_1_a_mistake_with_a_clear_best_move_becomes_a_puzzle() {
    let store = FakeStore::default();
    let game = analysed(&store, "ann", Some(MoveLabel::Mistake)).await;
    let engine = puzzle_engine(Some((-300, "d2d4")));
    let summary = build_puzzles(&engine, &store, &ann(), &options(), today(), &NO_PROGRESS)
        .await
        .unwrap();
    assert_eq!(
        (summary.searched, summary.created, summary.unclear),
        (1, 1, 0)
    );
    let puzzles = store.puzzles(&ann()).await.unwrap();
    assert_eq!(puzzles.len(), 1);
    let p = &puzzles[0];
    assert_eq!((p.game, p.ply), (game, 2));
    assert_eq!(p.fen, fens()[2]);
    assert_eq!(p.best_uci, "g1f3");
    assert_eq!(p.line, vec!["g1f3", "e7e6"]);
    assert_eq!(p.best_eval, Eval::Cp(50));
    // a review is due today, never reviewed yet
    assert_eq!(
        store.review(&ann(), game, 2).await.unwrap(),
        Some(ReviewItem::new(game, 2, today()))
    );
    // the runner-up move is saved on the eval row
    let saved = store.ply_evals(game).await.unwrap();
    assert_eq!(saved[2].second_best_uci.as_deref(), Some("d2d4"));
    assert_eq!(
        saved[2].label,
        Some(MoveLabel::Mistake),
        "the label is kept"
    );
    assert_eq!(saved[2].depth, 12);
}

/// Step 10ba: after one game is analysed, the puzzle search looks at that game only. Before, it
/// read every game of the account again after each game (1.35 s a game with 1,200 games).
#[tokio::test]
async fn s10ba_3_the_puzzle_search_after_a_game_looks_at_that_game_only() {
    let store = FakeStore::default();
    let first = analysed(&store, "ann", Some(MoveLabel::Mistake)).await;
    // a second game: the same moves under another site id (the store keeps one copy of an id)
    let second = store
        .save_game(&StoredGame {
            source_id: "g2".into(),
            ..game("ann")
        })
        .await
        .unwrap()
        .id;
    let rows: Vec<PlyEval> = (0..=3)
        .map(|p| row(p, (p == 2).then_some(MoveLabel::Mistake)))
        .collect();
    store.save_ply_evals(second, &rows).await.unwrap();
    let engine = puzzle_engine(Some((-300, "d2d4")));
    let summary = build_puzzles_for_game(
        &engine,
        &store,
        &ann(),
        &options(),
        today(),
        first,
        &NO_PROGRESS,
    )
    .await
    .unwrap();
    assert_eq!((summary.searched, summary.created), (1, 1));
    let puzzles = store.puzzles(&ann()).await.unwrap();
    assert_eq!(
        puzzles.iter().map(|p| p.game).collect::<Vec<_>>(),
        [first],
        "a puzzle from the game that was analysed, none from the other game"
    );
    assert_eq!(
        store.ply_evals(second).await.unwrap()[2].second_best_uci,
        None,
        "the other game's position was not searched"
    );
    // the looks and the Punish it puzzles are scoped the same way
    let looks = build_variants_for_game(
        &FakeEngine::default(),
        &store,
        &ann(),
        &options(),
        today(),
        second,
        &NO_PROGRESS,
    )
    .await
    .unwrap();
    assert_eq!(
        looks.searched, 0,
        "the second game has no puzzle yet, so no look is searched"
    );
    // a game that is not one of his own (a study game) never gives a puzzle
    let study = store
        .save_game(&StoredGame {
            source_id: "g3".into(),
            details: coach_core::details::GameDetails {
                origin: coach_core::details::Origin::Study,
                ..Default::default()
            },
            ..game("ann")
        })
        .await
        .unwrap()
        .id;
    let rows: Vec<PlyEval> = (0..=3)
        .map(|p| row(p, (p == 2).then_some(MoveLabel::Mistake)))
        .collect();
    store.save_ply_evals(study, &rows).await.unwrap();
    let made = build_puzzles_for_game(
        &engine,
        &store,
        &ann(),
        &options(),
        today(),
        study,
        &NO_PROGRESS,
    )
    .await
    .unwrap();
    assert_eq!(made.created, 0, "study games give no puzzles");
}

#[tokio::test]
async fn s6_1_a_blunder_counts_too_and_progress_is_reported() {
    let store = FakeStore::default();
    analysed(&store, "ann", Some(MoveLabel::Blunder)).await;
    let calls = std::sync::Mutex::new(Vec::new());
    let progress = |done, total| calls.lock().unwrap().push((done, total));
    let summary = build_puzzles(
        &puzzle_engine(Some((-300, "d2d4"))),
        &store,
        &ann(),
        &options(),
        today(),
        &progress,
    )
    .await
    .unwrap();
    assert_eq!(summary.created, 1);
    assert_eq!(*calls.lock().unwrap(), vec![(1, 1)]);
}

#[tokio::test]
async fn s6_2_a_second_run_searches_nothing_and_adds_nothing() {
    let store = FakeStore::default();
    analysed(&store, "ann", Some(MoveLabel::Mistake)).await;
    let engine = puzzle_engine(Some((-300, "d2d4")));
    build_puzzles(&engine, &store, &ann(), &options(), today(), &NO_PROGRESS)
        .await
        .unwrap();
    // this engine errors on any question
    let again = build_puzzles(
        &FakeEngine::default(),
        &store,
        &ann(),
        &options(),
        today(),
        &NO_PROGRESS,
    )
    .await
    .unwrap();
    assert_eq!(again, Default::default());
    assert_eq!(store.puzzles(&ann()).await.unwrap().len(), 1);
}

#[tokio::test]
async fn s6_2_a_small_gap_is_no_puzzle_and_is_not_searched_again() {
    let store = FakeStore::default();
    let game = analysed(&store, "ann", Some(MoveLabel::Mistake)).await;
    // best +50 against second +40: about one point apart
    let engine = puzzle_engine(Some((40, "d2d4")));
    let summary = build_puzzles(&engine, &store, &ann(), &options(), today(), &NO_PROGRESS)
        .await
        .unwrap();
    assert_eq!(
        (summary.searched, summary.created, summary.unclear),
        (1, 0, 1)
    );
    assert!(store.puzzles(&ann()).await.unwrap().is_empty());
    assert_eq!(store.review(&ann(), game, 2).await.unwrap(), None);
    let again = build_puzzles(
        &FakeEngine::default(),
        &store,
        &ann(),
        &options(),
        today(),
        &NO_PROGRESS,
    )
    .await
    .unwrap();
    assert_eq!(
        again.searched, 0,
        "the saved runner-up marks the position as searched"
    );
}

#[tokio::test]
async fn s6_2_the_gap_comes_from_the_options() {
    let store = FakeStore::default();
    analysed(&store, "ann", Some(MoveLabel::Mistake)).await;
    let engine = puzzle_engine(Some((40, "d2d4")));
    let loose = Options {
        min_gap: 0.5,
        ..options()
    };
    let summary = build_puzzles(&engine, &store, &ann(), &loose, today(), &NO_PROGRESS)
        .await
        .unwrap();
    assert_eq!(summary.created, 1);
}

#[tokio::test]
async fn s6_2_one_line_only_is_no_puzzle() {
    let store = FakeStore::default();
    analysed(&store, "ann", Some(MoveLabel::Mistake)).await;
    let summary = build_puzzles(
        &puzzle_engine(None),
        &store,
        &ann(),
        &options(),
        today(),
        &NO_PROGRESS,
    )
    .await
    .unwrap();
    assert_eq!(
        (summary.searched, summary.created, summary.unclear),
        (1, 0, 1)
    );
}

#[tokio::test]
async fn s6_2_a_best_move_equal_to_the_move_played_is_no_puzzle() {
    let store = FakeStore::default();
    analysed(&store, "ann", Some(MoveLabel::Mistake)).await;
    // the played move at ply 2 is d1h5
    let engine =
        FakeEngine::default().with(fens()[2].clone(), lines((50, "d1h5"), Some((-300, "d2d4"))));
    let summary = build_puzzles(&engine, &store, &ann(), &options(), today(), &NO_PROGRESS)
        .await
        .unwrap();
    assert_eq!((summary.created, summary.unclear), (0, 1));
}

#[tokio::test]
async fn s6_2_inaccuracies_and_good_moves_are_not_searched() {
    for label in [Some(MoveLabel::Inaccuracy), None] {
        let store = FakeStore::default();
        analysed(&store, "ann", label).await;
        let summary = build_puzzles(
            &FakeEngine::default(),
            &store,
            &ann(),
            &options(),
            today(),
            &NO_PROGRESS,
        )
        .await
        .unwrap();
        assert_eq!(summary, Default::default(), "{label:?}");
    }
}

#[tokio::test]
async fn s6_2_a_game_that_is_not_fully_analysed_is_left_alone() {
    let store = FakeStore::default();
    let id = store.save_game(&game("ann")).await.unwrap().id;
    store
        .save_ply_evals(id, &[row(0, None), row(2, Some(MoveLabel::Blunder))])
        .await
        .unwrap();
    let summary = build_puzzles(
        &FakeEngine::default(),
        &store,
        &ann(),
        &options(),
        today(),
        &NO_PROGRESS,
    )
    .await
    .unwrap();
    assert_eq!(summary, Default::default());
}

#[tokio::test]
async fn s6_17_puzzles_belong_to_one_user() {
    let store = FakeStore::default();
    analysed(&store, "ann", Some(MoveLabel::Mistake)).await;
    analysed(&store, "bob", Some(MoveLabel::Mistake)).await;
    let engine = puzzle_engine(Some((-300, "d2d4")));
    build_puzzles(&engine, &store, &ann(), &options(), today(), &NO_PROGRESS)
        .await
        .unwrap();
    assert_eq!(store.puzzles(&ann()).await.unwrap().len(), 1);
    let bob = UserId("bob".into());
    assert!(store.puzzles(&bob).await.unwrap().is_empty());
    // bob's own run finds bob's game, not ann's
    let summary = build_puzzles(&engine, &store, &bob, &options(), today(), &NO_PROGRESS)
        .await
        .unwrap();
    assert_eq!(summary.created, 1);
    let bobs = store.puzzles(&bob).await.unwrap();
    assert_eq!(bobs.len(), 1);
    assert_ne!(bobs[0].game, store.puzzles(&ann()).await.unwrap()[0].game);
    assert_eq!(store.due_reviews(&bob, today()).await.unwrap().len(), 1);
}

#[tokio::test]
async fn s6_2_a_failed_puzzle_write_loses_nothing_the_next_run_retries_the_position() {
    let store = FakeStore::default();
    let game = analysed(&store, "ann", Some(MoveLabel::Mistake)).await;
    let engine = puzzle_engine(Some((-300, "d2d4")));
    store.fail_next_puzzle_writes(1);
    let err = build_puzzles(&engine, &store, &ann(), &options(), today(), &NO_PROGRESS)
        .await
        .unwrap_err();
    assert!(matches!(err, PuzzleError::Store(_)), "{err:?}");
    // the position is not marked as searched, so nothing is lost
    assert_eq!(
        store.ply_evals(game).await.unwrap()[2].second_best_uci,
        None
    );
    assert!(store.puzzles(&ann()).await.unwrap().is_empty());
    let again = build_puzzles(&engine, &store, &ann(), &options(), today(), &NO_PROGRESS)
        .await
        .unwrap();
    assert_eq!((again.searched, again.created), (1, 1));
    assert_eq!(store.puzzles(&ann()).await.unwrap().len(), 1);
    assert_eq!(store.due_reviews(&ann(), today()).await.unwrap().len(), 1);
    assert_eq!(
        store.ply_evals(game).await.unwrap()[2]
            .second_best_uci
            .as_deref(),
        Some("d2d4")
    );
}

#[tokio::test]
async fn s6_2_an_engine_failure_stops_the_run_and_is_named() {
    let store = FakeStore::default();
    analysed(&store, "ann", Some(MoveLabel::Mistake)).await;
    let err = build_puzzles(
        &FakeEngine::default(),
        &store,
        &ann(),
        &options(),
        today(),
        &NO_PROGRESS,
    )
    .await
    .unwrap_err();
    assert!(
        matches!(err, PuzzleError::Engine(EngineError::Failed(_))),
        "{err:?}"
    );
    assert!(err.to_string().starts_with("engine: "));
    assert!(store.puzzles(&ann()).await.unwrap().is_empty());
}

// ---------- check_move ----------

fn puzzle() -> Puzzle {
    NewPuzzle {
        kind: coach_core::model::PuzzleKind::Mistake,
        game: GameId(1),
        ply: 2,
        fen: fens()[2].clone(),
        best_uci: "g1f3".into(),
        line: vec!["g1f3".into(), "e7e6".into()],
        best_eval: Eval::Cp(50),
    }
    .with_id(PuzzleId(1))
}

/// The engine's answer for the position after `mv`, from the opponent's side.
fn after(mv: &str, opponent_cp: i32) -> FakeEngine {
    let fen = puzzle().fen.after_uci(mv).unwrap();
    FakeEngine::default().with(
        fen,
        vec![EngineLine {
            eval: Eval::Cp(opponent_cp),
            pv: vec!["e7e6".into()],
        }],
    )
}

#[tokio::test]
async fn s6_3_the_best_move_needs_no_engine() {
    // this engine errors on any question
    let engine = FakeEngine::default();
    for text in ["g1f3", " G1F3 ", "g1f3\n"] {
        let v = check_move(&engine, &puzzle(), text, &options())
            .await
            .unwrap();
        assert_eq!(v, Verdict::Best, "{text:?}");
    }
}

#[tokio::test]
async fn s6_3_a_move_within_the_margin_is_accepted() {
    // after d2d4 the opponent stands at -45 for them, so we stand at +45: 50 -> 45
    let v = check_move(&after("d2d4", -45), &puzzle(), "d2d4", &options())
        .await
        .unwrap();
    let want = win_chance(Eval::Cp(50)) - win_chance_cp(45.0);
    match v {
        Verdict::Acceptable { drop } => assert!((drop - want).abs() < 1e-9),
        other => panic!("{other:?}"),
    }
    assert!(v.solved());
}

#[tokio::test]
async fn s6_3_a_better_looking_move_is_accepted_with_a_negative_drop() {
    let v = check_move(&after("d2d4", -80), &puzzle(), "d2d4", &options())
        .await
        .unwrap();
    assert!(
        matches!(v, Verdict::Acceptable { drop } if drop < 0.0),
        "{v:?}"
    );
}

#[tokio::test]
async fn s6_3_the_margin_edge_is_included() {
    let engine = after("d2d4", -30);
    let drop = win_chance(Eval::Cp(50)) - win_chance_cp(30.0);
    let at_edge = Options {
        margin: drop,
        ..options()
    };
    let v = check_move(&engine, &puzzle(), "d2d4", &at_edge)
        .await
        .unwrap();
    assert!(matches!(v, Verdict::Acceptable { .. }), "{v:?}");
    let just_under = Options {
        margin: drop - 1e-6,
        ..options()
    };
    let v = check_move(&engine, &puzzle(), "d2d4", &just_under)
        .await
        .unwrap();
    assert!(matches!(v, Verdict::Wrong { .. }), "{v:?}");
    assert!(!v.solved());
}

#[tokio::test]
async fn s6_3_a_move_beyond_the_margin_is_wrong() {
    // Qh5 leaves the opponent at +300: we stand at -300
    let v = check_move(&after("d1h5", 300), &puzzle(), "d1h5", &options())
        .await
        .unwrap();
    let want = win_chance(Eval::Cp(50)) - win_chance_cp(-300.0);
    assert!(
        matches!(v, Verdict::Wrong { drop } if (drop - want).abs() < 1e-9),
        "{v:?}"
    );
}

/// Step 10ba: the promotion picker lets him choose the piece, so a different piece than the
/// puzzle's best is judged like any other move: the best piece needs no search, and a worse one is
/// wrong when it falls beyond the margin.
#[tokio::test]
async fn s10ba_3_in_a_puzzle_the_wrong_promotion_piece_is_a_wrong_answer() {
    let fen = Fen("8/P6k/8/8/8/8/8/K7 w - - 0 1".into());
    let puzzle = NewPuzzle {
        kind: coach_core::model::PuzzleKind::Mistake,
        game: GameId(1),
        ply: 2,
        fen: fen.clone(),
        best_uci: "a7a8q".into(),
        line: vec!["a7a8q".into()],
        best_eval: Eval::Cp(900),
    }
    .with_id(PuzzleId(1));
    // the queen is the puzzle's move: no search
    let v = check_move(&FakeEngine::default(), &puzzle, "a7a8q", &options())
        .await
        .unwrap();
    assert_eq!(v, Verdict::Best);
    // a knight is a different move: it is searched, and at +0 it is far below the queen's +900
    let engine = FakeEngine::default().with(
        fen.after_uci("a7a8n").unwrap(),
        vec![EngineLine {
            eval: Eval::Cp(0),
            pv: vec!["h7g7".into()],
        }],
    );
    let v = check_move(&engine, &puzzle, "a7a8n", &options())
        .await
        .unwrap();
    assert!(matches!(v, Verdict::Wrong { .. }), "{v:?}");
    assert!(!v.solved());
}

#[tokio::test]
async fn s6_3_a_mate_for_the_opponent_flips_to_a_mate_against_us() {
    let fen = puzzle().fen.after_uci("d1h5").unwrap();
    let engine = FakeEngine::default().with(
        fen,
        vec![EngineLine {
            eval: Eval::Mate(2),
            pv: vec!["e7e6".into()],
        }],
    );
    let v = check_move(&engine, &puzzle(), "d1h5", &options())
        .await
        .unwrap();
    assert!(matches!(v, Verdict::Wrong { drop } if drop > 50.0), "{v:?}");
}

/// A position where the user (White) can mate with Qg7 (the listed best) or Qa8, or stalemate
/// with Qf7 (Black has Kh8 only).
/// The real engine answers a finished game with one line and no moves: `Mate(0)` for
/// checkmate, `Cp(0)` for stalemate.
fn mate_puzzle() -> Puzzle {
    NewPuzzle {
        kind: coach_core::model::PuzzleKind::Mistake,
        game: GameId(1),
        ply: 0,
        fen: Fen("7k/Q7/6K1/8/8/8/8/8 w - - 0 1".into()),
        best_uci: "a7g7".into(),
        line: vec!["a7g7".into()],
        best_eval: Eval::Mate(1),
    }
    .with_id(PuzzleId(2))
}

fn finished(fen: &Fen, mv: &str, eval: Eval) -> FakeEngine {
    FakeEngine::default().with(
        fen.after_uci(mv).unwrap(),
        vec![EngineLine { eval, pv: vec![] }],
    )
}

#[tokio::test]
async fn s6_3_another_mating_move_is_accepted_and_a_stalemate_is_wrong() {
    // The puzzle lists Qg7 as best; Qa8 is mate too. The engine reports the position after it as
    // checkmated (Mate(0), no moves), which must count as a win.
    let p = mate_puzzle();
    let engine = finished(&p.fen, "a7a8", Eval::Mate(0));
    let v = check_move(&engine, &p, "a7a8", &options()).await.unwrap();
    assert!(
        matches!(v, Verdict::Acceptable { drop } if drop.abs() < 1e-9),
        "{v:?}"
    );
    // Qf7 is stalemate: it gives up the win
    let engine = finished(&p.fen, "a7f7", Eval::Cp(0));
    let v = check_move(&engine, &p, "a7f7", &options()).await.unwrap();
    assert!(matches!(v, Verdict::Wrong { drop } if drop > 40.0), "{v:?}");
}

#[tokio::test]
async fn s6_3_illegal_moves_are_errors_and_cost_no_search() {
    for bad in ["e2e5", "xx", "", "e7e5", "g1g1"] {
        let err = check_move(&FakeEngine::default(), &puzzle(), bad, &options())
            .await
            .unwrap_err();
        assert_eq!(
            err,
            PuzzleError::IllegalMove(bad.trim().to_ascii_lowercase()),
            "{bad:?}"
        );
    }
}

#[tokio::test]
async fn s6_3_an_engine_without_lines_or_with_an_error_is_reported() {
    let fen = puzzle().fen.after_uci("d2d4").unwrap();
    let empty = FakeEngine::default().with(fen, vec![]);
    assert_eq!(
        check_move(&empty, &puzzle(), "d2d4", &options())
            .await
            .unwrap_err(),
        PuzzleError::NoAnswer
    );
    let err = check_move(&FakeEngine::default(), &puzzle(), "d2d4", &options())
        .await
        .unwrap_err();
    assert!(matches!(err, PuzzleError::Engine(_)), "{err:?}");
}

/// Counts how many positions it is asked about, and answers every one with the same score.
struct Counting(AtomicU32);

impl Engine for Counting {
    async fn analyse(&self, _fen: &Fen, limits: Limits) -> Result<Analysis, EngineError> {
        self.0.fetch_add(1, Ordering::SeqCst);
        assert_eq!(limits.multipv, 1, "checking an answer needs one line");
        assert_eq!(limits.depth, 12);
        Ok(Analysis {
            lines: vec![EngineLine {
                eval: Eval::Cp(0),
                pv: vec!["e7e6".into()],
            }],
        })
    }

    async fn analyse_after(
        &self,
        start: &Fen,
        moves: &[String],
        limits: Limits,
    ) -> Result<Analysis, EngineError> {
        let positions = coach_core::history::replay(start, moves)?;
        self.analyse(positions.last().unwrap_or(start), limits)
            .await
    }
}

#[tokio::test]
async fn s6_3_checking_a_move_is_one_search_at_the_option_depth() {
    let engine = Counting(AtomicU32::new(0));
    check_move(&engine, &puzzle(), "d2d4", &options())
        .await
        .unwrap();
    assert_eq!(engine.0.load(Ordering::SeqCst), 1);
}

// ---------- the 200 Lichess puzzles ----------

struct Fixture {
    id: String,
    puzzle: Puzzle,
    solution: Vec<String>,
}

/// Lichess puzzle rows: the FEN is before the opponent's first move; the rest of `Moves`
/// alternates solution and reply, starting with the solver's move.
fn fixtures() -> Vec<Fixture> {
    let text = include_str!("fixtures/lichess_puzzles.tsv");
    text.lines()
        .skip(1)
        .enumerate()
        .map(|(i, line)| {
            let cols: Vec<&str> = line.split('\t').collect();
            let moves: Vec<String> = cols[2].split(' ').map(str::to_owned).collect();
            let start = Fen(cols[1].into());
            let fen = start
                .after_uci(&moves[0])
                .unwrap_or_else(|| panic!("{}: first move {} is not legal", cols[0], moves[0]));
            let solution = moves[1..].to_vec();
            Fixture {
                id: cols[0].into(),
                puzzle: NewPuzzle {
                    kind: coach_core::model::PuzzleKind::Mistake,
                    game: GameId(1),
                    ply: 0,
                    fen,
                    best_uci: solution[0].clone(),
                    line: solution.clone(),
                    best_eval: Eval::Cp(100),
                }
                .with_id(PuzzleId(i as i64 + 1)),
                solution,
            }
        })
        .collect()
}

#[test]
fn s6_4_the_fixture_has_200_puzzles_with_legal_solution_lines() {
    let all = fixtures();
    assert_eq!(all.len(), 200);
    for f in &all {
        let mut fen = f.puzzle.fen.clone();
        for mv in &f.solution {
            fen = fen
                .after_uci(mv)
                .unwrap_or_else(|| panic!("{}: {mv} is not legal in {}", f.id, fen.0));
        }
        assert!(f.solution.len() % 2 == 1, "{}: the solver moves last", f.id);
    }
    let mut ids: Vec<&str> = all.iter().map(|f| f.id.as_str()).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), 200, "puzzle ids are unique");
}

#[tokio::test]
async fn s6_4_the_listed_solution_is_always_accepted() {
    // this engine errors on any question: the solution must not need one
    let engine = FakeEngine::default();
    for f in fixtures() {
        let v = check_move(&engine, &f.puzzle, &f.solution[0], &options())
            .await
            .unwrap();
        assert_eq!(v, Verdict::Best, "{}", f.id);
    }
}

/// A small seeded generator, so the "random" move is the same on every run.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 33
    }
}

#[tokio::test]
async fn s6_5_a_random_wrong_move_is_rejected_unless_it_is_within_the_margin() {
    // Each puzzle's best score is +100. The scripted engine says the random move leaves us
    // `delta` centipawns lower; the verdict must follow the win-chance margin of 3 points.
    const DELTAS: [i32; 6] = [0, 10, 30, 80, 150, 400];
    let mut rng = Lcg(7);
    let (mut accepted, mut rejected) = (0, 0);
    for (i, f) in fixtures().into_iter().enumerate() {
        let others: Vec<String> = f
            .puzzle
            .fen
            .legal_ucis()
            .into_iter()
            .filter(|m| *m != f.solution[0])
            .collect();
        let mv = &others[rng.next() as usize % others.len()];
        let delta = DELTAS[i % DELTAS.len()];
        let engine = FakeEngine::default().with(
            f.puzzle.fen.after_uci(mv).unwrap(),
            vec![EngineLine {
                eval: Eval::Cp(-(100 - delta)),
                pv: vec![],
            }],
        );
        let verdict = check_move(&engine, &f.puzzle, mv, &options())
            .await
            .unwrap();
        let drop = win_chance_cp(100.0) - win_chance_cp(f64::from(100 - delta));
        if drop <= 3.0 {
            assert!(
                matches!(verdict, Verdict::Acceptable { .. }),
                "{} {mv} {verdict:?}",
                f.id
            );
            accepted += 1;
        } else {
            assert!(
                matches!(verdict, Verdict::Wrong { .. }),
                "{} {mv} {verdict:?}",
                f.id
            );
            rejected += 1;
        }
    }
    // 200 puzzles over 6 deltas: deltas 0 and 10 get 34 puzzles each, the other four get 33.
    // The first three deltas (0, 10, 30) lose under 3 points, the last three lose over 7.
    assert_eq!((accepted, rejected), (34 + 34 + 33, 33 * 3));
}

/// Analysis v2 rows already hold both lines: the puzzle comes from them, with no search at all.
#[tokio::test]
async fn s10b_10_a_v2_row_makes_its_puzzle_without_the_engine() {
    let store = FakeStore::default();
    let id = store.save_game(&game("ann")).await.unwrap().id;
    // White to move at ply 2: best g1f3 at +50, runner-up d2d4 at -300 (White's view)
    let mut v2 = row(2, Some(MoveLabel::Mistake));
    v2.eval = Eval::Cp(50);
    v2.pv = vec!["g1f3".into(), "e7e6".into()];
    v2.second_best_uci = Some("d2d4".into());
    v2.second = Some(Eval::Cp(-300));
    let rows = vec![row(0, None), row(1, None), v2, row(3, None)];
    store.save_ply_evals(id, &rows).await.unwrap();
    let no_engine = FakeEngine::default();
    let summary = build_puzzles(
        &no_engine,
        &store,
        &ann(),
        &options(),
        today(),
        &NO_PROGRESS,
    )
    .await
    .unwrap();
    assert_eq!(
        (summary.searched, summary.created, summary.unclear),
        (0, 1, 0)
    );
    let p = &store.puzzles(&ann()).await.unwrap()[0];
    assert_eq!((p.best_uci.as_str(), p.best_eval), ("g1f3", Eval::Cp(50)));
    assert_eq!(p.line, vec!["g1f3", "e7e6"]);
    assert!(store.review(&ann(), id, 2).await.unwrap().is_some());
}

/// A v2 row whose two lines are close makes no puzzle, and an existing puzzle is never removed.
#[tokio::test]
async fn s10b_10_a_v2_row_with_a_close_second_move_is_unclear_and_a_puzzle_is_never_removed() {
    let store = FakeStore::default();
    let id = store.save_game(&game("ann")).await.unwrap().id;
    let mut v2 = row(2, Some(MoveLabel::Blunder));
    v2.eval = Eval::Cp(50);
    v2.pv = vec!["g1f3".into()];
    v2.second_best_uci = Some("d2d4".into());
    v2.second = Some(Eval::Cp(45));
    store
        .save_ply_evals(id, &[row(0, None), row(1, None), v2, row(3, None)])
        .await
        .unwrap();
    let engine = FakeEngine::default();
    let first = build_puzzles(&engine, &store, &ann(), &options(), today(), &NO_PROGRESS)
        .await
        .unwrap();
    assert_eq!(
        (first.created, first.unclear),
        (0, 1),
        "5 points apart is no clear best move"
    );
    // an existing puzzle for the position stays when the label later changes
    store
        .add_puzzle(
            &ann(),
            &NewPuzzle {
                kind: coach_core::model::PuzzleKind::Mistake,
                game: id,
                ply: 2,
                fen: fens()[2].clone(),
                best_uci: "g1f3".into(),
                line: vec!["g1f3".into()],
                best_eval: Eval::Cp(50),
            },
        )
        .await
        .unwrap();
    let mut relabelled = store.ply_evals(id).await.unwrap()[2].clone();
    relabelled.label = None;
    store.save_ply_evals(id, &[relabelled]).await.unwrap();
    build_puzzles(&engine, &store, &ann(), &options(), today(), &NO_PROGRESS)
        .await
        .unwrap();
    assert_eq!(
        store.puzzles(&ann()).await.unwrap().len(),
        1,
        "nothing is deleted"
    );
}

// ---- Step 10m: a puzzle can take more than one move ----

use coach_core::puzzles::check_step;

/// 1. Qf7 Kb8 2. Qb7#, as a puzzle: the solver plays the queen twice.
fn two_move_puzzle() -> Puzzle {
    Puzzle {
        kind: coach_core::model::PuzzleKind::Mistake,
        id: PuzzleId(1),
        game: GameId(1),
        ply: 40,
        fen: Fen("k7/8/2K5/8/8/8/8/5Q2 w - - 0 1".into()),
        best_uci: "f1f7".into(),
        line: vec!["f1f7".into(), "a8b8".into(), "f7b7".into()],
        best_eval: Eval::Mate(2),
    }
}

/// An engine that errors on any question: proves no search happened.
fn silent() -> FakeEngine {
    FakeEngine::default()
}

#[tokio::test]
async fn s10m_2_the_lines_own_move_at_any_step_needs_no_search() {
    let p = two_move_puzzle();
    let first = check_step(&silent(), &p, 0, "f1f7", &options())
        .await
        .unwrap();
    let second = check_step(&silent(), &p, 1, "f7b7", &options())
        .await
        .unwrap();
    assert_eq!((first, second), (Verdict::Best, Verdict::Best));
}

#[tokio::test]
async fn s10m_2_another_move_that_mates_is_accepted_without_a_search() {
    // a mate in one with two mating moves: the line's Qb7# and also Qa7# (the king on a6 guards it)
    let p = Puzzle {
        kind: coach_core::model::PuzzleKind::Mistake,
        fen: Fen("k7/8/KQ6/8/8/8/8/8 w - - 0 1".into()),
        best_uci: "b6b7".into(),
        line: vec!["b6b7".into()],
        best_eval: Eval::Mate(1),
        ..two_move_puzzle()
    };
    let other = check_step(&silent(), &p, 0, "b6a7", &options())
        .await
        .unwrap();
    assert_eq!(other, Verdict::Acceptable { drop: 0.0 });
    assert!(other.solved());
}

#[tokio::test]
async fn s10m_2_an_off_line_move_is_searched_once_and_judged_by_the_margin() {
    let p = two_move_puzzle();
    // at step 1 the position is after 1. Qf7 Kb8; 2. Qe7+ is not the line's move
    let at_step = Fen("k7/8/2K5/8/8/8/8/5Q2 w - - 0 1".into())
        .after_uci("f1f7")
        .unwrap()
        .after_uci("a8b8")
        .unwrap();
    let after = at_step.after_uci("f7e7").unwrap();
    let strong = FakeEngine::default().with(
        after.clone(),
        vec![EngineLine {
            eval: Eval::Cp(-900),
            pv: vec!["b8a8".into()],
        }],
    );
    let ok = check_step(&strong, &p, 1, "f7e7", &options())
        .await
        .unwrap();
    assert!(matches!(ok, Verdict::Acceptable { .. }), "{ok:?}");
    let weak = FakeEngine::default().with(
        after,
        vec![EngineLine {
            eval: Eval::Cp(0),
            pv: vec!["b8a8".into()],
        }],
    );
    let bad = check_step(&weak, &p, 1, "f7e7", &options()).await.unwrap();
    assert!(matches!(bad, Verdict::Wrong { .. }), "{bad:?}");
    assert!(!bad.solved());
}

#[tokio::test]
async fn s10m_3_a_step_that_is_not_in_the_line_or_a_move_that_is_not_legal_is_an_error() {
    let p = two_move_puzzle();
    assert_eq!(
        check_step(&silent(), &p, 2, "f1f7", &options()).await,
        Err(PuzzleError::NoAnswer)
    );
    assert_eq!(
        check_step(&silent(), &p, 1, "a1a2", &options()).await,
        Err(PuzzleError::IllegalMove("a1a2".into()))
    );
}

// ---------- Step 10n: Miss puzzles and the keeps-the-win check ----------

use coach_core::puzzles::judge;

fn missed_mate() -> Puzzle {
    Puzzle {
        kind: coach_core::model::PuzzleKind::MissedWin,
        ..two_move_puzzle()
    }
}

/// The engine's answer after `uci` from the start of `missed_mate`: `mated_in` is the score for
/// the side to move, Black, so Mate(-1) is a mate in 2 for White counting the answer itself.
fn after_first(uci: &str, mated_in: i8) -> FakeEngine {
    let after = missed_mate().fen.after_uci(uci).unwrap();
    FakeEngine::default().with(
        after,
        vec![EngineLine {
            eval: Eval::Mate(-mated_in),
            pv: vec!["a8b8".into()],
        }],
    )
}

#[tokio::test]
async fn s10n_3_a_slower_mate_is_wrong_and_the_other_mate_in_two_is_right() {
    let p = missed_mate();
    // Qf3 leads to a mate in 3 for White: the same win chance, but not as fast as the best move
    let slower = judge(&after_first("f1f3", 3), &p, 0, "f1f3", None, &options())
        .await
        .unwrap();
    assert!(matches!(slower, Verdict::Wrong { .. }), "{slower:?}");
    // Qa6+ also mates in 2: Black is mated in 1 after it
    let other = judge(&after_first("f1a6", 1), &p, 0, "f1a6", None, &options())
        .await
        .unwrap();
    assert!(other.solved(), "{other:?}");
    // the line's own move needs no search
    let best = judge(&silent(), &p, 0, "f1f7", None, &options())
        .await
        .unwrap();
    assert_eq!(best, Verdict::Best);
}

#[tokio::test]
async fn s10n_3_the_same_slower_mate_still_passes_in_a_mistake_puzzle() {
    // the mate-length rule belongs to the Miss puzzles; a mistake puzzle judges as before
    let p = Puzzle {
        kind: coach_core::model::PuzzleKind::Mistake,
        ..missed_mate()
    };
    let v = judge(&after_first("f1f3", 3), &p, 0, "f1f3", None, &options())
        .await
        .unwrap();
    assert!(v.solved(), "{v:?}");
}

#[tokio::test]
async fn s10n_3_his_own_move_from_the_game_is_never_right() {
    let p = missed_mate();
    // even when the engine thinks the move keeps a mate in 2
    let v = judge(
        &after_first("f1a6", 1),
        &p,
        0,
        "f1a6",
        Some("f1a6"),
        &options(),
    )
    .await
    .unwrap();
    assert!(matches!(v, Verdict::Wrong { .. }), "{v:?}");
}

#[tokio::test]
async fn s10n_3_the_mate_length_counts_from_the_step() {
    // at step 1 the best mate is in 1 (Qb7#): a move that needs two more is too slow
    let p = missed_mate();
    let at_step = p.fen.after_uci("f1f7").unwrap().after_uci("a8b8").unwrap();
    let after = at_step.after_uci("f7e7").unwrap();
    let engine = FakeEngine::default().with(
        after,
        vec![EngineLine {
            eval: Eval::Mate(-2),
            pv: vec!["b8a8".into()],
        }],
    );
    let v = judge(&engine, &p, 1, "f7e7", None, &options())
        .await
        .unwrap();
    assert!(matches!(v, Verdict::Wrong { .. }), "{v:?}");
}

#[tokio::test]
async fn s10n_3_a_miss_without_a_mate_keeps_the_win_within_the_margin() {
    let p = Puzzle {
        best_eval: Eval::Cp(300),
        ..missed_mate()
    };
    let after = p.fen.after_uci("f1f3").unwrap();
    let near = FakeEngine::default().with(
        after.clone(),
        vec![EngineLine {
            eval: Eval::Cp(-298),
            pv: vec!["a8b8".into()],
        }],
    );
    let far = FakeEngine::default().with(
        after,
        vec![EngineLine {
            eval: Eval::Cp(-40),
            pv: vec!["a8b8".into()],
        }],
    );
    assert!(
        judge(&near, &p, 0, "f1f3", None, &options())
            .await
            .unwrap()
            .solved()
    );
    assert!(
        !judge(&far, &p, 0, "f1f3", None, &options())
            .await
            .unwrap()
            .solved()
    );
}

/// The game of the helper at the top, with its third ply a Miss by the user.
async fn analysed_with_miss(store: &FakeStore, my_color: Color, miss_ply: u32) -> GameId {
    let mut g = game("ann");
    g.my_color = Some(my_color);
    let id = store.save_game(&g).await.unwrap().id;
    let rows: Vec<PlyEval> = (0..=3)
        .map(|p| PlyEval {
            grade: (p == miss_ply).then_some(coach_core::grades::Grade::Miss),
            pv: vec!["g1f3".into(), "e7e6".into()],
            ..row(p, None)
        })
        .collect();
    store.save_ply_evals(id, &rows).await.unwrap();
    id
}

#[tokio::test]
async fn s10n_1_a_miss_on_his_side_becomes_a_puzzle_with_no_search() {
    let store = FakeStore::default();
    let game = analysed_with_miss(&store, Color::White, 2).await;
    // an engine that knows nothing: any search is an error
    let summary = build_puzzles(
        &FakeEngine::default(),
        &store,
        &ann(),
        &options(),
        today(),
        &NO_PROGRESS,
    )
    .await
    .unwrap();
    assert_eq!(
        (summary.searched, summary.created, summary.missed_wins),
        (0, 0, 1)
    );
    let puzzles = store.puzzles(&ann()).await.unwrap();
    assert_eq!(puzzles.len(), 1);
    let p = &puzzles[0];
    assert_eq!(p.kind, PuzzleKind::MissedWin);
    assert_eq!((p.game, p.ply), (game, 2));
    assert_eq!(p.best_uci, "g1f3");
    assert_eq!(p.line, vec!["g1f3", "e7e6"]);
    let review = store.review(&ann(), game, 2).await.unwrap().unwrap();
    assert_eq!(review.due, today());
    // a second run adds nothing
    let again = build_puzzles(
        &FakeEngine::default(),
        &store,
        &ann(),
        &options(),
        today(),
        &NO_PROGRESS,
    )
    .await
    .unwrap();
    assert_eq!(again.missed_wins, 0);
    assert_eq!(store.puzzles(&ann()).await.unwrap().len(), 1);
}

#[tokio::test]
async fn s10n_1_a_miss_of_the_opponent_gives_no_puzzle() {
    let store = FakeStore::default();
    // ply 1 is Black's move and he plays White
    analysed_with_miss(&store, Color::White, 1).await;
    let summary = build_puzzles(
        &FakeEngine::default(),
        &store,
        &ann(),
        &options(),
        today(),
        &NO_PROGRESS,
    )
    .await
    .unwrap();
    assert_eq!(summary.missed_wins, 0);
    assert!(store.puzzles(&ann()).await.unwrap().is_empty());
}

#[tokio::test]
async fn s10n_1_a_miss_that_is_already_a_puzzle_gets_no_second_row() {
    let store = FakeStore::default();
    let game = analysed_with_miss(&store, Color::White, 2).await;
    store
        .add_puzzle(
            &ann(),
            &NewPuzzle {
                kind: PuzzleKind::Mistake,
                game,
                ply: 2,
                fen: fens()[2].clone(),
                best_uci: "g1f3".into(),
                line: vec!["g1f3".into(), "e7e6".into()],
                best_eval: Eval::Cp(50),
            },
        )
        .await
        .unwrap();
    let summary = build_puzzles(
        &FakeEngine::default(),
        &store,
        &ann(),
        &options(),
        today(),
        &NO_PROGRESS,
    )
    .await
    .unwrap();
    assert_eq!(summary.missed_wins, 0);
    let all = store.puzzles(&ann()).await.unwrap();
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].kind, PuzzleKind::Mistake);
}

#[tokio::test]
async fn s10n_1_a_miss_where_the_best_move_is_the_move_played_is_no_puzzle() {
    let store = FakeStore::default();
    let mut g = game("ann");
    g.my_color = Some(Color::White);
    let id = store.save_game(&g).await.unwrap().id;
    let rows: Vec<PlyEval> = (0..=3)
        .map(|p| PlyEval {
            grade: (p == 2).then_some(coach_core::grades::Grade::Miss),
            best_uci: Some("d1h5".into()),
            pv: vec!["d1h5".into()],
            ..row(p, None)
        })
        .collect();
    store.save_ply_evals(id, &rows).await.unwrap();
    let summary = build_puzzles(
        &FakeEngine::default(),
        &store,
        &ann(),
        &options(),
        today(),
        &NO_PROGRESS,
    )
    .await
    .unwrap();
    assert_eq!(summary.missed_wins, 0);
}

#[tokio::test]
async fn s10n_13_a_miss_in_a_study_game_gives_no_puzzle() {
    let store = FakeStore::default();
    let mut g = game("ann");
    g.my_color = Some(Color::White);
    g.details.origin = coach_core::details::Origin::Study;
    let id = store.save_game(&g).await.unwrap().id;
    let rows: Vec<PlyEval> = (0..=3)
        .map(|p| PlyEval {
            grade: (p == 2).then_some(coach_core::grades::Grade::Miss),
            pv: vec!["g1f3".into(), "e7e6".into()],
            ..row(p, None)
        })
        .collect();
    store.save_ply_evals(id, &rows).await.unwrap();
    let summary = build_puzzles(
        &FakeEngine::default(),
        &store,
        &ann(),
        &options(),
        today(),
        &NO_PROGRESS,
    )
    .await
    .unwrap();
    assert_eq!(summary.missed_wins, 0);
}

// ---------- Batch 6 checkpoint: the helpers that read the store ----------

use coach_core::puzzles::{log_answer, played_move, story, story_in_look};

fn stored_puzzle(game: GameId, kind: PuzzleKind, ply: u32) -> Puzzle {
    Puzzle {
        kind,
        id: PuzzleId(1),
        game,
        ply,
        fen: fens()[ply as usize].clone(),
        best_uci: "g1f3".into(),
        line: vec!["g1f3".into(), "e7e6".into()],
        best_eval: Eval::Cp(50),
    }
}

#[tokio::test]
async fn s10m_mut_the_move_played_and_the_story_come_from_the_game() {
    let store = FakeStore::default();
    let game = analysed(&store, "ann", Some(MoveLabel::Mistake)).await;
    let p = stored_puzzle(game, PuzzleKind::Mistake, 2);
    assert_eq!(
        played_move(&store, &ann(), &p).await.as_deref(),
        Some("d1h5")
    );
    let beyond = Puzzle {
        ply: 9,
        ..p.clone()
    };
    assert_eq!(played_move(&store, &ann(), &beyond).await, None);
    let text = story(&store, &ann(), &p).await.unwrap();
    assert_eq!(
        text,
        "From your game vs bob, 14 Nov 2023, move 2: you played d1h5 (Mistake)."
    );
    // seen from the other side of the board, the opponent is the other player
    let mut black = game_as_black("ann");
    black.source_id = "g2".into();
    let id = store.save_game(&black).await.unwrap().id;
    let rows: Vec<PlyEval> = (0..=3).map(|n| row(n, None)).collect();
    store.save_ply_evals(id, &rows).await.unwrap();
    let q = stored_puzzle(id, PuzzleKind::Mistake, 2);
    let text = story(&store, &ann(), &q).await.unwrap();
    assert!(!text.starts_with("From your game vs bob,"), "{text}");
    assert!(text.starts_with("From your game vs ann,"), "{text}");
}

fn game_as_black(user: &str) -> StoredGame {
    StoredGame {
        my_color: Some(Color::Black),
        white: user.into(),
        black: "bob".into(),
        ..game(user)
    }
}

#[tokio::test]
async fn s10m_mut_the_story_grade_falls_back_to_the_label_for_a_book_move() {
    let store = FakeStore::default();
    let id = store.save_game(&game("ann")).await.unwrap().id;
    let mut rows: Vec<PlyEval> = (0..=3).map(|n| row(n, None)).collect();
    rows[2] = PlyEval {
        grade: Some(coach_core::grades::Grade::Book),
        label: Some(MoveLabel::Blunder),
        ..row(2, None)
    };
    store.save_ply_evals(id, &rows).await.unwrap();
    let p = stored_puzzle(id, PuzzleKind::Mistake, 2);
    let text = story(&store, &ann(), &p).await.unwrap();
    assert!(text.ends_with("(Blunder)."), "{text}");
    // a grade that is not Book is used as it is
    rows[2].grade = Some(coach_core::grades::Grade::Miss);
    store.save_ply_evals(id, &rows).await.unwrap();
    let text = story(&store, &ann(), &p).await.unwrap();
    assert!(text.ends_with("(Miss)."), "{text}");
}

#[tokio::test]
async fn s10ap_mut_a_story_in_a_look_does_not_name_his_move_and_a_punish_story_names_it() {
    let store = FakeStore::default();
    let game = analysed(&store, "ann", Some(MoveLabel::Mistake)).await;
    let p = stored_puzzle(game, PuzzleKind::Mistake, 2);
    for look in [Look::ColourSwap, Look::Mirror] {
        let text = story_in_look(&store, &ann(), &p, look).await.unwrap();
        assert_eq!(
            text, "From your game vs bob, 14 Nov 2023, move 2.",
            "{look:?}"
        );
    }
    // the Punish it puzzle sits at the opponent's ply: his move before it is named
    let punish = stored_puzzle(game, PuzzleKind::Punish, 3);
    let text = story_in_look(&store, &ann(), &punish, Look::AsPlayed)
        .await
        .unwrap();
    assert_eq!(
        text,
        "After 2. d1h5 in your game vs bob, Black to move: find what your opponent missed."
    );
    // with no move before it there is nothing to name
    let first = stored_puzzle(game, PuzzleKind::Punish, 0);
    let text = story_in_look(&store, &ann(), &first, Look::AsPlayed)
        .await
        .unwrap();
    assert_eq!(
        text,
        "From one of your games: find what your opponent missed."
    );
}

#[tokio::test]
async fn s10m_mut_a_scheduled_answer_is_logged() {
    let store = FakeStore::default();
    let game = analysed(&store, "ann", Some(MoveLabel::Mistake)).await;
    let item = ReviewItem::new(game, 2, today());
    log_answer(&store, &ann(), &item, today(), 5).await.unwrap();
    assert_eq!(
        store.puzzle_answer_days(&ann()).await.unwrap(),
        vec![today()]
    );
}

#[tokio::test]
async fn s10n_mut_the_last_mating_move_needs_no_search_when_a_missed_mate_is_one_move_left() {
    // Qb7# is the last move of the line; any other move is one move too slow, whatever it scores
    let p = missed_mate();
    let at_step = p.fen.after_uci("f1f7").unwrap().after_uci("a8b8").unwrap();
    assert!(at_step.after_uci("f7e7").is_some());
    let v = judge(&silent(), &p, 1, "f7e7", None, &options()).await;
    assert!(
        matches!(v, Ok(Verdict::Wrong { drop }) if (drop - 100.0).abs() < 1e-9),
        "{v:?}"
    );
    // two moves left: the same move is a search, not a verdict
    let v0 = judge(&silent(), &p, 0, "f1f3", None, &options()).await;
    assert!(v0.is_err(), "{v0:?}");
}
