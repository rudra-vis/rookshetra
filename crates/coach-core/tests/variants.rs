//! Step 10ap: the looks of a puzzle and Punish it, built over the fakes.
#![cfg(feature = "testing")]
// Integration tests may unwrap: a panic is the failure report.
#![allow(clippy::unwrap_used)]

use coach_core::fakes::{FakeEngine, FakeStore};
use coach_core::model::*;
use coach_core::ports::Store;
use coach_core::puzzles::{Options, build_variants, build_variants_for_game};
use coach_core::variants::{colour_swap, mirror};
use time::{Date, Month, OffsetDateTime};

/// The game e4 e5 Qh5 Nc6: the puzzle is the position before ply 2 (White's Qh5), the punish
/// candidate the position before ply 3 (Black's Nc6).
const MOVES: [&str; 4] = ["e2e4", "e7e5", "d1h5", "b8c6"];

fn today() -> Date {
    Date::from_calendar_date(2026, Month::December, 9).unwrap()
}

fn fens() -> Vec<Fen> {
    let mut out = vec![Fen(START_FEN.into())];
    for m in MOVES {
        let next = out.last().unwrap().after_uci(m).unwrap();
        out.push(next);
    }
    out
}

fn ann() -> UserId {
    UserId("ann".into())
}

fn options() -> Options {
    Options {
        depth: 12,
        min_gap: 15.0,
        margin: 3.0,
    }
}

fn game() -> StoredGame {
    let f = fens();
    StoredGame {
        user: ann(),
        source: SourceName::Lichess,
        source_id: "g1".into(),
        pgn: "*".into(),
        played_at: OffsetDateTime::from_unix_timestamp(1_700_000_000).unwrap(),
        white: "ann".into(),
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

fn two(first: (i32, &str), second: (i32, &str)) -> Vec<EngineLine> {
    [first, second]
        .iter()
        .map(|(cp, mv)| EngineLine {
            eval: Eval::Cp(*cp),
            pv: vec![(*mv).into(), "a7a6".into()],
        })
        .collect()
}

/// A saved game with the mistake puzzle at ply 2 (best move g1f3) and rows for ply 3 (Black to
/// move, scores in White's view): Black's best is g8f6 and the second best d7d6.
async fn with_puzzle(store: &FakeStore, kind: PuzzleKind) -> (GameId, PuzzleId) {
    let g = store.save_game(&game()).await.unwrap().id;
    let mut rows: Vec<PlyEval> = (0..=4).map(|p| PlyEval::bare(p, Eval::Cp(0))).collect();
    rows[3] = PlyEval {
        best_uci: Some("g8f6".into()),
        pv: vec!["g8f6".into(), "h5e5".into()],
        second_best_uci: Some("d7d6".into()),
        second: Some(Eval::Cp(400)),
        depth: 12,
        ..PlyEval::bare(3, Eval::Cp(-300))
    };
    store.save_ply_evals(g, &rows).await.unwrap();
    let id = store
        .add_puzzle(
            &ann(),
            &NewPuzzle {
                kind,
                game: g,
                ply: 2,
                fen: fens()[2].clone(),
                best_uci: "g1f3".into(),
                line: vec!["g1f3".into(), "b8c6".into()],
                best_eval: Eval::Cp(50),
            },
        )
        .await
        .unwrap();
    store
        .add_review(&ann(), ReviewItem::new(g, 2, today()))
        .await
        .unwrap();
    (g, id)
}

fn swapped() -> coach_core::variants::Variant {
    colour_swap(&fens()[2], &["g1f3".into(), "b8c6".into()]).unwrap()
}

const NO_PROGRESS: fn(u32, u32) = |_, _| {};

#[tokio::test]
async fn s10ap_5_a_look_the_engine_confirms_is_kept_and_one_it_doubts_is_dropped_once() {
    let store = FakeStore::default();
    let (_, id) = with_puzzle(&store, PuzzleKind::Mistake).await;
    let look = swapped();
    // the engine still sees one clear answer in the turned picture
    let engine = FakeEngine::default()
        .with(look.fen.clone(), two((50, "g8f6"), (-300, "d7d5")))
        .with(fens()[3].clone(), two((300, "g8f6"), (-400, "d7d6")));
    let summary = build_variants(&engine, &store, &ann(), &options(), today(), &NO_PROGRESS)
        .await
        .unwrap();
    assert_eq!((summary.looks_kept, summary.looks_dropped), (1, 0));
    let saved = store.puzzle_looks(&ann()).await.unwrap();
    assert_eq!(saved.len(), 1, "no mirror: both sides can still castle");
    assert_eq!(saved[0].puzzle, id);
    assert_eq!(saved[0].look, Look::ColourSwap);
    assert!(saved[0].kept);
    assert_eq!(saved[0].best_uci, "g8f6");
    assert_eq!(saved[0].fen, look.fen);

    // the same run again asks the engine nothing: an engine that knows nothing would fail
    let again = build_variants(
        &FakeEngine::default(),
        &store,
        &ann(),
        &options(),
        today(),
        &NO_PROGRESS,
    )
    .await
    .unwrap();
    assert_eq!((again.looks_kept, again.looks_dropped), (0, 0));
}

/// Step 10bb part 2 (missed mutants): the looks of one game only, for the game that was analysed
#[tokio::test]
async fn s10ba_3_the_looks_after_a_game_are_built_for_that_game_only() {
    let store = FakeStore::default();
    let (game, _) = with_puzzle(&store, PuzzleKind::Mistake).await;
    let look = swapped();
    let engine = FakeEngine::default()
        .with(look.fen.clone(), two((50, "g8f6"), (-300, "d7d5")))
        .with(fens()[3].clone(), two((300, "g8f6"), (-400, "d7d6")));
    // another game's id: its puzzles (none) are looked at, this game's puzzle is not
    let other = GameId(game.0 + 100);
    let none = build_variants_for_game(
        &engine,
        &store,
        &ann(),
        &options(),
        today(),
        other,
        &NO_PROGRESS,
    )
    .await
    .unwrap();
    assert_eq!(
        (none.searched, none.looks_kept, none.looks_dropped),
        (0, 0, 0)
    );
    assert!(store.puzzle_looks(&ann()).await.unwrap().is_empty());
    // the game itself: its puzzle gets its look
    let made = build_variants_for_game(
        &engine,
        &store,
        &ann(),
        &options(),
        today(),
        game,
        &NO_PROGRESS,
    )
    .await
    .unwrap();
    assert_eq!((made.looks_kept, made.looks_dropped), (1, 0));
    assert_eq!(store.puzzle_looks(&ann()).await.unwrap().len(), 1);
}

#[tokio::test]
async fn s10ap_5_a_look_with_two_nearly_equal_answers_is_dropped_and_remembered() {
    let store = FakeStore::default();
    with_puzzle(&store, PuzzleKind::Mistake).await;
    let engine = FakeEngine::default()
        .with(swapped().fen, two((50, "g8f6"), (40, "d7d5")))
        .with(fens()[3].clone(), two((300, "g8f6"), (-400, "d7d6")));
    let summary = build_variants(&engine, &store, &ann(), &options(), today(), &NO_PROGRESS)
        .await
        .unwrap();
    assert_eq!((summary.looks_kept, summary.looks_dropped), (0, 1));
    let saved = store.puzzle_looks(&ann()).await.unwrap();
    assert_eq!(saved.len(), 1);
    assert!(!saved[0].kept, "a dropped look is kept as dropped");
}

#[tokio::test]
async fn s10ap_5_a_puzzle_without_castling_rights_also_gets_a_mirror() {
    let store = FakeStore::default();
    let g = store.save_game(&game()).await.unwrap().id;
    let fen = Fen("4k3/ppppp1p1/8/8/8/8/PPPPP1P1/4K2R w - - 0 1".into());
    let line = vec!["h1h8".to_owned()];
    let id = store
        .add_puzzle(
            &ann(),
            &NewPuzzle {
                kind: PuzzleKind::MissedWin,
                game: g,
                ply: 2,
                fen: fen.clone(),
                best_uci: "h1h8".into(),
                line: line.clone(),
                best_eval: Eval::Cp(900),
            },
        )
        .await
        .unwrap();
    let swap = colour_swap(&fen, &line).unwrap();
    let flip = mirror(&fen, &line).unwrap();
    let engine = FakeEngine::default()
        .with(swap.fen, two((900, "h8h1"), (-50, "e8d8")))
        .with(flip.fen, two((900, "a1a8"), (895, "e1d1")));
    let summary = build_variants(&engine, &store, &ann(), &options(), today(), &NO_PROGRESS)
        .await
        .unwrap();
    assert_eq!((summary.looks_kept, summary.looks_dropped), (2, 0));
    let saved = store.puzzle_looks(&ann()).await.unwrap();
    assert_eq!(saved.len(), 2);
    assert!(saved.iter().all(|l| l.puzzle == id && l.kept));
    assert!(
        saved
            .iter()
            .any(|l| l.look == Look::Mirror && l.best_uci == "a1a8")
    );
}

#[tokio::test]
async fn s10ap_10_a_mistake_puzzle_gets_a_punish_it_puzzle_from_the_opponents_side() {
    let store = FakeStore::default();
    let (g, _) = with_puzzle(&store, PuzzleKind::Mistake).await;
    let engine = FakeEngine::default()
        .with(swapped().fen, two((50, "g8f6"), (-300, "d7d5")))
        .with(fens()[3].clone(), two((300, "g8f6"), (-400, "d7d6")));
    let summary = build_variants(&engine, &store, &ann(), &options(), today(), &NO_PROGRESS)
        .await
        .unwrap();
    assert_eq!(summary.punish_made, 1);
    let all = store.puzzles(&ann()).await.unwrap();
    assert_eq!(all.len(), 2);
    let punish = all.iter().find(|p| p.kind == PuzzleKind::Punish).unwrap();
    assert_eq!((punish.game, punish.ply), (g, 3), "the opponent's ply");
    assert_eq!(punish.fen, fens()[3]);
    assert_eq!(punish.best_uci, "g8f6");
    assert_eq!(punish.best_eval, Eval::Cp(300), "from Black's side");
    let item = store.review(&ann(), g, 3).await.unwrap().unwrap();
    assert_eq!(item.due, today(), "its own review, due today");
    // it never gets looks of its own
    assert!(
        store
            .puzzle_looks(&ann())
            .await
            .unwrap()
            .iter()
            .all(|l| l.puzzle != punish.id)
    );
    // a second run makes nothing new
    let again = build_variants(&engine, &store, &ann(), &options(), today(), &NO_PROGRESS)
        .await
        .unwrap();
    assert_eq!(again.punish_made, 0);
    assert_eq!(store.puzzles(&ann()).await.unwrap().len(), 2);
}

#[tokio::test]
async fn s10ap_10_the_engine_check_can_refuse_a_punish_it_candidate() {
    let store = FakeStore::default();
    with_puzzle(&store, PuzzleKind::Mistake).await;
    // at the puzzle depth the second answer is nearly as good: no clear answer
    let engine = FakeEngine::default()
        .with(swapped().fen, two((50, "g8f6"), (-300, "d7d5")))
        .with(fens()[3].clone(), two((300, "g8f6"), (290, "d7d6")));
    let summary = build_variants(&engine, &store, &ann(), &options(), today(), &NO_PROGRESS)
        .await
        .unwrap();
    assert_eq!((summary.punish_made, summary.punish_refused), (0, 1));
    assert_eq!(store.puzzles(&ann()).await.unwrap().len(), 1);
}

#[tokio::test]
async fn s10ap_10_only_mistake_puzzles_give_punish_it_puzzles() {
    let store = FakeStore::default();
    with_puzzle(&store, PuzzleKind::MissedWin).await;
    let engine = FakeEngine::default().with(swapped().fen, two((50, "g8f6"), (45, "d7d5")));
    let summary = build_variants(&engine, &store, &ann(), &options(), today(), &NO_PROGRESS)
        .await
        .unwrap();
    assert_eq!(summary.punish_made, 0);
    assert!(
        store
            .puzzles(&ann())
            .await
            .unwrap()
            .iter()
            .all(|p| p.kind != PuzzleKind::Punish)
    );
}

// ---------- Batch 6 checkpoint: mutants in build_variants and shown_in ----------

#[tokio::test]
async fn s10ap_mut_the_run_counts_its_searches_and_reports_each_step_of_the_plan() {
    let store = FakeStore::default();
    with_puzzle(&store, PuzzleKind::Mistake).await;
    let engine = FakeEngine::default()
        .with(swapped().fen, two((50, "g8f6"), (-300, "d7d5")))
        .with(fens()[3].clone(), two((300, "g8f6"), (-400, "d7d6")));
    let seen = std::sync::Mutex::new(Vec::new());
    let progress = |done: u32, total: u32| seen.lock().unwrap().push((done, total));
    let summary = build_variants(&engine, &store, &ann(), &options(), today(), &progress)
        .await
        .unwrap();
    assert_eq!(
        (
            summary.searched,
            summary.looks_kept,
            summary.punish_made,
            summary.punish_refused
        ),
        (2, 1, 1, 0)
    );
    assert_eq!(*seen.lock().unwrap(), vec![(1, 2), (2, 2)]);
    // the saved look holds the whole line of the turned puzzle, not only its first move
    let saved = store.puzzle_looks(&ann()).await.unwrap();
    assert_eq!(saved[0].line, swapped().line);
    assert_eq!(saved[0].line.len(), 2);
}

#[tokio::test]
async fn s10ap_mut_a_punish_candidate_needs_the_engine_to_agree_with_the_saved_move() {
    let store = FakeStore::default();
    with_puzzle(&store, PuzzleKind::Mistake).await;
    // a clear answer, but not the move the rows saved (g8f6) and not the move he played: refused
    let engine = FakeEngine::default()
        .with(swapped().fen, two((50, "g8f6"), (-300, "d7d5")))
        .with(fens()[3].clone(), two((300, "d7d5"), (-400, "d7d6")));
    let summary = build_variants(&engine, &store, &ann(), &options(), today(), &NO_PROGRESS)
        .await
        .unwrap();
    assert_eq!((summary.punish_made, summary.punish_refused), (0, 1));
}

#[tokio::test]
async fn s10ap_mut_a_look_is_shown_only_when_it_is_his_puzzles_kept_look() {
    use coach_core::model::{Puzzle, PuzzleLook};
    use coach_core::puzzles::shown_in;
    let puzzle = |id: i64, kind| Puzzle {
        kind,
        id: PuzzleId(id),
        game: GameId(1),
        ply: 2,
        fen: fens()[2].clone(),
        best_uci: "g1f3".into(),
        line: vec!["g1f3".into(), "b8c6".into()],
        best_eval: Eval::Cp(50),
    };
    let look = |id: i64, which, kept| PuzzleLook {
        puzzle: PuzzleId(id),
        look: which,
        kept,
        fen: Fen("k7/8/8/8/8/8/8/K7 w - - 0 1".into()),
        best_uci: "a1a2".into(),
        line: vec!["a1a2".into()],
        best_eval: Eval::Cp(50),
    };
    let mistake = puzzle(1, PuzzleKind::Mistake);
    // the kept look of this puzzle: its position, move and line
    let shown = shown_in(
        &mistake,
        Look::ColourSwap,
        &[look(1, Look::ColourSwap, true)],
    );
    assert_eq!(shown.look, Look::ColourSwap);
    assert_eq!(shown.puzzle.best_uci, "a1a2");
    assert_eq!(shown.puzzle.line, vec!["a1a2".to_owned()]);
    // a dropped look, another puzzle's look, another look and a Punish it puzzle: as played
    for (p, looks) in [
        (mistake.clone(), vec![look(1, Look::ColourSwap, false)]),
        (mistake.clone(), vec![look(2, Look::ColourSwap, true)]),
        (mistake.clone(), vec![look(1, Look::Mirror, true)]),
        (
            puzzle(1, PuzzleKind::Punish),
            vec![look(1, Look::ColourSwap, true)],
        ),
    ] {
        let shown = shown_in(&p, Look::ColourSwap, &looks);
        assert_eq!((shown.look, shown.puzzle.clone()), (Look::AsPlayed, p));
    }
    // asking for the picture as played gives the puzzle even when a look is kept
    let plain = shown_in(&mistake, Look::AsPlayed, &[look(1, Look::AsPlayed, true)]);
    assert_eq!(plain.puzzle, mistake);
}
