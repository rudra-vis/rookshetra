//! Step 5: analysing a game over the Engine and Store ports, with the fakes.
#![cfg(feature = "testing")]
// Integration tests may unwrap: a panic is the failure report.
#![allow(clippy::unwrap_used)]

use coach_core::analysis::{AnalysisError, Options, Progress, analyse_game, blind_to_repetition};
use coach_core::error::EngineError;
use coach_core::fakes::{FakeEngine, FakeStore};
use coach_core::grades::Grade;
use coach_core::model::*;
use coach_core::ports::{Engine, Store};
use coach_core::winchance::Thresholds;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use time::OffsetDateTime;

const MOVES: [&str; 4] = ["e2e4", "e7e5", "g1f3", "b8c6"];

/// Positions before each of the 4 plies of 1. e4 e5 2. Nf3 Nc6, then the final one.
fn fens() -> Vec<Fen> {
    let mut out = vec![Fen(START_FEN.into())];
    for m in MOVES {
        let next = out.last().unwrap().after_uci(m).unwrap();
        out.push(next);
    }
    out
}

fn game(my_color: Option<Color>) -> StoredGame {
    let f = fens();
    StoredGame {
        user: UserId("ann".into()),
        source: SourceName::Lichess,
        source_id: "g1".into(),
        pgn: "*".into(),
        played_at: OffsetDateTime::from_unix_timestamp(1_700_000_000).unwrap(),
        white: "ann".into(),
        black: "bob".into(),
        my_color,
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

fn line(eval: Eval, pv: &[&str]) -> EngineLine {
    EngineLine {
        eval,
        pv: pv.iter().map(|m| (*m).to_owned()).collect(),
    }
}

/// Scores are from the side to move, like a real engine. White moves at positions 0, 2 and 4,
/// Black at 1 and 3; Black's Nc6 turns -30 into -450 for Black, so it is a blunder.
fn scripted() -> FakeEngine {
    let f = fens();
    // two lines per position (Analysis v2): the runner-up is a few centipawns behind
    FakeEngine::default()
        .with(
            f[0].clone(),
            vec![
                line(Eval::Cp(30), &["e2e4", "e7e5"]),
                line(Eval::Cp(20), &["d2d4"]),
            ],
        )
        .with(
            f[1].clone(),
            vec![
                line(Eval::Cp(-30), &["e7e5", "g1f3"]),
                line(Eval::Cp(-40), &["c7c5"]),
            ],
        )
        .with(
            f[2].clone(),
            vec![
                line(Eval::Cp(30), &["g1f3", "b8c6"]),
                line(Eval::Cp(15), &["f1c4"]),
            ],
        )
        .with(
            f[3].clone(),
            vec![
                line(Eval::Cp(-30), &["f8c5", "f1b5"]),
                line(Eval::Cp(-60), &["g8f6"]),
            ],
        )
        .with(
            f[4].clone(),
            vec![
                line(Eval::Cp(450), &["f1b5", "a7a6"]),
                line(Eval::Cp(300), &["d2d4"]),
            ],
        )
}

fn options() -> Options {
    Options {
        depth: 12,
        thresholds: Thresholds::default(),
    }
}

/// Counts searches; can be told to fail from the n-th call on.
struct Counting {
    inner: FakeEngine,
    calls: AtomicU32,
    fail_from: Mutex<Option<u32>>,
    /// The number of moves sent with each search that was told its history.
    told: Mutex<Vec<usize>>,
}

impl Counting {
    fn new(inner: FakeEngine) -> Self {
        Self {
            inner,
            calls: 0.into(),
            fail_from: Mutex::new(None),
            told: Mutex::default(),
        }
    }
    fn failing_from(self, n: u32) -> Self {
        *self.fail_from.lock().unwrap() = Some(n);
        self
    }
    fn heal(&self) {
        *self.fail_from.lock().unwrap() = None;
    }
    fn calls(&self) -> u32 {
        self.calls.load(Ordering::SeqCst)
    }
}

impl Engine for Counting {
    async fn analyse(&self, fen: &Fen, limits: Limits) -> Result<Analysis, EngineError> {
        let n = self.calls.fetch_add(1, Ordering::SeqCst) + 1;
        if self.fail_from.lock().unwrap().is_some_and(|from| n >= from) {
            return Err(EngineError::Failed("engine crashed".into()));
        }
        self.inner.analyse(fen, limits).await
    }

    async fn analyse_after(
        &self,
        start: &Fen,
        moves: &[String],
        limits: Limits,
    ) -> Result<Analysis, EngineError> {
        let n = self.calls.fetch_add(1, Ordering::SeqCst) + 1;
        if self.fail_from.lock().unwrap().is_some_and(|from| n >= from) {
            return Err(EngineError::Failed("engine crashed".into()));
        }
        self.told.lock().unwrap().push(moves.len());
        self.inner.analyse_after(start, moves, limits).await
    }
}

async fn saved(my_color: Option<Color>) -> (FakeStore, GameId, UserId) {
    let store = FakeStore::default();
    let id = store.save_game(&game(my_color)).await.unwrap().id;
    (store, id, UserId("ann".into()))
}

fn quiet(_: Progress) {}

#[tokio::test]
async fn s5_3_every_position_gets_an_eval_and_only_my_moves_get_labels() {
    let (store, id, user) = saved(Some(Color::Black)).await;
    let engine = Counting::new(scripted());
    let s = analyse_game(&engine, &store, &user, id, &options(), &quiet)
        .await
        .unwrap();
    assert_eq!((s.positions, s.searched, s.reused), (5, 5, 0));
    let rows = store.ply_evals(id).await.unwrap();
    assert_eq!(rows.len(), 5, "4 plies, 5 positions");
    assert_eq!(
        rows.iter().map(|r| r.ply).collect::<Vec<_>>(),
        [0, 1, 2, 3, 4]
    );
    // I am Black: only plies 1 and 3 can carry a label; ply 3 (Nc6) went from -30 to -450 for Black
    assert_eq!(rows[0].label, None);
    assert_eq!(rows[1].label, None);
    assert_eq!(rows[2].label, None);
    assert_eq!(rows[3].label, Some(MoveLabel::Blunder));
    assert_eq!(rows[4].label, None, "the final position starts no move");
    assert_eq!((s.inaccuracies, s.mistakes, s.blunders), (0, 0, 1));
}

#[tokio::test]
async fn s5_3_labels_follow_the_users_colour() {
    // as White the same evals mean White's moves lost nothing: no labels at all
    let (store, id, user) = saved(Some(Color::White)).await;
    let s = analyse_game(
        &Counting::new(scripted()),
        &store,
        &user,
        id,
        &options(),
        &quiet,
    )
    .await
    .unwrap();
    assert_eq!((s.inaccuracies, s.mistakes, s.blunders), (0, 0, 0));
    assert!(
        store
            .ply_evals(id)
            .await
            .unwrap()
            .iter()
            .all(|r| r.label.is_none())
    );
    // and with no known colour nothing is labelled either, but every eval is stored
    let (store, id, user) = saved(None).await;
    analyse_game(
        &Counting::new(scripted()),
        &store,
        &user,
        id,
        &options(),
        &quiet,
    )
    .await
    .unwrap();
    let rows = store.ply_evals(id).await.unwrap();
    assert_eq!(rows.len(), 5);
    assert!(rows.iter().all(|r| r.label.is_none()));
}

#[tokio::test]
async fn s5_4_scores_are_stored_from_whites_view() {
    let (store, id, user) = saved(Some(Color::Black)).await;
    analyse_game(
        &Counting::new(scripted()),
        &store,
        &user,
        id,
        &options(),
        &quiet,
    )
    .await
    .unwrap();
    let evals: Vec<Eval> = store
        .ply_evals(id)
        .await
        .unwrap()
        .iter()
        .map(|r| r.eval)
        .collect();
    // engine said (side to move): +30, -30, +30, -30, +450 at White, Black, White, Black, White
    assert_eq!(
        evals,
        [
            Eval::Cp(30),
            Eval::Cp(30),
            Eval::Cp(30),
            Eval::Cp(30),
            Eval::Cp(450)
        ]
    );
}

#[tokio::test]
async fn s5_5_the_row_keeps_best_move_line_and_depth() {
    let (store, id, user) = saved(Some(Color::Black)).await;
    analyse_game(
        &Counting::new(scripted()),
        &store,
        &user,
        id,
        &options(),
        &quiet,
    )
    .await
    .unwrap();
    let rows = store.ply_evals(id).await.unwrap();
    assert_eq!(rows[0].best_uci.as_deref(), Some("e2e4"));
    assert_eq!(rows[0].pv, ["e2e4", "e7e5"]);
    assert_eq!(rows[0].depth, 12);
    assert_eq!(rows[0].second_best_uci.as_deref(), Some("d2d4"));
}

#[tokio::test]
async fn s5_5_progress_is_reported_per_position() {
    let (store, id, user) = saved(Some(Color::Black)).await;
    let seen = Mutex::new(Vec::new());
    let on = |p: Progress| seen.lock().unwrap().push((p.done, p.total));
    analyse_game(
        &Counting::new(scripted()),
        &store,
        &user,
        id,
        &options(),
        &on,
    )
    .await
    .unwrap();
    assert_eq!(
        *seen.lock().unwrap(),
        [(1, 5), (2, 5), (3, 5), (4, 5), (5, 5)]
    );
}

#[tokio::test]
async fn s5_6_a_crash_loses_nothing_and_the_rerun_searches_only_what_is_missing() {
    let (store, id, user) = saved(Some(Color::Black)).await;
    let engine = Counting::new(scripted()).failing_from(3);
    let err = analyse_game(&engine, &store, &user, id, &options(), &quiet)
        .await
        .unwrap_err();
    assert_eq!(
        err,
        AnalysisError::Engine(EngineError::Failed("engine crashed".into()))
    );
    assert_eq!(
        store.ply_evals(id).await.unwrap().len(),
        2,
        "two positions survived the crash"
    );
    assert_eq!(engine.calls(), 3);

    engine.heal();
    let s = analyse_game(&engine, &store, &user, id, &options(), &quiet)
        .await
        .unwrap();
    assert_eq!(
        (s.searched, s.reused),
        (3, 2),
        "only positions 2, 3 and 4 were searched"
    );
    assert_eq!(
        engine.calls(),
        6,
        "3 before the crash + 3 after, never twice for one position"
    );
    // the resumed result equals a clean run
    let (clean_store, clean_id, _) = saved(Some(Color::Black)).await;
    analyse_game(
        &Counting::new(scripted()),
        &clean_store,
        &user,
        clean_id,
        &options(),
        &quiet,
    )
    .await
    .unwrap();
    assert_eq!(
        store.ply_evals(id).await.unwrap(),
        clean_store.ply_evals(clean_id).await.unwrap()
    );
}

#[tokio::test]
async fn s5_6_a_finished_game_costs_no_engine_work() {
    let (store, id, user) = saved(Some(Color::Black)).await;
    let engine = Counting::new(scripted());
    analyse_game(&engine, &store, &user, id, &options(), &quiet)
        .await
        .unwrap();
    let before = store.ply_evals(id).await.unwrap();
    let s = analyse_game(&engine, &store, &user, id, &options(), &quiet)
        .await
        .unwrap();
    assert_eq!((s.searched, s.reused), (0, 5));
    assert_eq!(engine.calls(), 5, "no new searches");
    assert_eq!(store.ply_evals(id).await.unwrap(), before);
    assert_eq!(s.blunders, 1, "the summary still counts the labels");
}

#[tokio::test]
async fn s5_2_changed_thresholds_relabel_without_the_engine() {
    let (store, id, user) = saved(Some(Color::Black)).await;
    let engine = Counting::new(scripted());
    analyse_game(&engine, &store, &user, id, &options(), &quiet)
        .await
        .unwrap();
    let lenient = Options {
        depth: 12,
        thresholds: Thresholds {
            inaccuracy: 90.0,
            mistake: 95.0,
            blunder: 99.0,
        },
    };
    let s = analyse_game(&engine, &store, &user, id, &lenient, &quiet)
        .await
        .unwrap();
    assert_eq!(engine.calls(), 5);
    assert_eq!((s.inaccuracies, s.mistakes, s.blunders), (0, 0, 0));
    assert!(
        store
            .ply_evals(id)
            .await
            .unwrap()
            .iter()
            .all(|r| r.label.is_none()),
        "stale label cleared"
    );
}

#[tokio::test]
async fn s5_5_a_game_over_position_has_no_best_move() {
    // checkmated side to move: engine says Mate(0) with no line
    let f = fens();
    let engine = scripted().with(f[4].clone(), vec![line(Eval::Mate(0), &[])]);
    let (store, id, user) = saved(Some(Color::Black)).await;
    analyse_game(
        &Counting::new(engine),
        &store,
        &user,
        id,
        &options(),
        &quiet,
    )
    .await
    .unwrap();
    let last = store.ply_evals(id).await.unwrap().pop().unwrap();
    assert_eq!(
        last.eval,
        Eval::Mate(0),
        "White to move and mated stays Mate(0)"
    );
    assert_eq!(last.best_uci, None);
    assert!(last.pv.is_empty());
}

#[tokio::test]
async fn s5_5_errors_name_their_cause() {
    let (store, id, user) = saved(Some(Color::Black)).await;
    // an unknown game
    let err = analyse_game(
        &Counting::new(scripted()),
        &store,
        &user,
        GameId(77),
        &options(),
        &quiet,
    )
    .await
    .unwrap_err();
    assert!(matches!(err, AnalysisError::Store(_)));
    // another user's game
    let err = analyse_game(
        &Counting::new(scripted()),
        &store,
        &UserId("bob".into()),
        id,
        &options(),
        &quiet,
    )
    .await
    .unwrap_err();
    assert!(matches!(err, AnalysisError::Store(_)));
    // an engine that answers with no line at all
    struct Empty;
    impl Engine for Empty {
        async fn analyse(&self, _: &Fen, _: Limits) -> Result<Analysis, EngineError> {
            Ok(Analysis { lines: vec![] })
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
    let err = analyse_game(&Empty, &store, &user, id, &options(), &quiet)
        .await
        .unwrap_err();
    assert!(matches!(err, AnalysisError::Engine(EngineError::Failed(m)) if m.contains("no line")));
    // a game whose last move is not legal
    let mut bad = game(Some(Color::Black));
    bad.source_id = "bad".into();
    bad.plies[3].uci = "a1a8".into();
    let bad_id = store.save_game(&bad).await.unwrap().id;
    let err = analyse_game(
        &Counting::new(scripted()),
        &store,
        &user,
        bad_id,
        &options(),
        &quiet,
    )
    .await
    .unwrap_err();
    assert!(matches!(err, AnalysisError::BadGame(m) if m.contains("a1a8")));
}

#[tokio::test]
async fn s5_5_a_game_without_moves_is_a_no_op() {
    let store = FakeStore::default();
    let mut g = game(Some(Color::White));
    g.plies.clear();
    let id = store.save_game(&g).await.unwrap().id;
    let engine = Counting::new(scripted());
    let s = analyse_game(
        &engine,
        &store,
        &UserId("ann".into()),
        id,
        &options(),
        &quiet,
    )
    .await
    .unwrap();
    assert_eq!(s.positions, 0);
    assert_eq!(engine.calls(), 0);
}

#[tokio::test]
async fn s5_5_evals_that_do_not_match_the_game_are_refused() {
    let (store, id, user) = saved(Some(Color::Black)).await;
    // a stray eval for ply 9 from some other run
    store
        .save_ply_evals(id, &[PlyEval::bare(9, Eval::Cp(0))])
        .await
        .unwrap();
    let err = analyse_game(
        &Counting::new(scripted()),
        &store,
        &user,
        id,
        &options(),
        &quiet,
    )
    .await
    .unwrap_err();
    assert!(
        matches!(err, AnalysisError::BadGame(m) if m.contains("6 saved evals for 5 positions"))
    );
}

#[tokio::test]
async fn s5_3_a_move_equal_to_the_engines_best_is_not_labelled_even_if_the_next_search_disagrees() {
    // the engine's best at position 3 is the move that was played (b8c6), yet the next
    // position scores 480 cp worse for Black: two searches disagreeing, not a blunder
    let f = fens();
    let engine = scripted().with(f[3].clone(), vec![line(Eval::Cp(-30), &["b8c6", "f1b5"])]);
    let (store, id, user) = saved(Some(Color::Black)).await;
    let s = analyse_game(
        &Counting::new(engine),
        &store,
        &user,
        id,
        &options(),
        &quiet,
    )
    .await
    .unwrap();
    assert_eq!((s.inaccuracies, s.mistakes, s.blunders), (0, 0, 0));
    assert!(
        store
            .ply_evals(id)
            .await
            .unwrap()
            .iter()
            .all(|r| r.label.is_none())
    );
}

#[tokio::test]
async fn s5_3_the_summary_counts_each_kind_of_label() {
    // Black's first move loses about 13 points (an inaccuracy), the second about 22 (a mistake);
    // the engine's best move differs from both, and from the played moves, at each position
    let f = fens();
    let engine = FakeEngine::default()
        .with(f[0].clone(), vec![line(Eval::Cp(30), &["e2e4"])])
        .with(f[1].clone(), vec![line(Eval::Cp(-30), &["c7c5"])])
        .with(f[2].clone(), vec![line(Eval::Cp(180), &["g1f3"])])
        .with(f[3].clone(), vec![line(Eval::Cp(-180), &["f8c5"])])
        .with(f[4].clone(), vec![line(Eval::Cp(550), &["f1b5"])]);
    let (store, id, user) = saved(Some(Color::Black)).await;
    let s = analyse_game(
        &Counting::new(engine),
        &store,
        &user,
        id,
        &options(),
        &quiet,
    )
    .await
    .unwrap();
    assert_eq!((s.inaccuracies, s.mistakes, s.blunders), (1, 1, 0));
    let labels: Vec<Option<MoveLabel>> = store
        .ply_evals(id)
        .await
        .unwrap()
        .iter()
        .map(|r| r.label)
        .collect();
    assert_eq!(
        labels,
        [
            None,
            Some(MoveLabel::Inaccuracy),
            None,
            Some(MoveLabel::Mistake),
            None
        ]
    );
}

#[tokio::test]
async fn s5_6_a_deeper_request_searches_again_and_a_shallower_one_reuses() {
    let (store, id, user) = saved(Some(Color::Black)).await;
    let engine = Counting::new(scripted());
    analyse_game(&engine, &store, &user, id, &options(), &quiet)
        .await
        .unwrap(); // depth 12
    let shallow = Options {
        depth: 8,
        ..options()
    };
    let s = analyse_game(&engine, &store, &user, id, &shallow, &quiet)
        .await
        .unwrap();
    assert_eq!(
        (s.searched, s.reused),
        (0, 5),
        "deeper rows serve a shallower request"
    );
    let deep = Options {
        depth: 20,
        ..options()
    };
    let s = analyse_game(&engine, &store, &user, id, &deep, &quiet)
        .await
        .unwrap();
    assert_eq!(
        (s.searched, s.reused),
        (5, 0),
        "a deeper request searches every position again"
    );
    assert!(
        store
            .ply_evals(id)
            .await
            .unwrap()
            .iter()
            .all(|r| r.depth == 20)
    );
}

/// Records the `multipv` of every search.
struct Spy {
    inner: FakeEngine,
    asked: Mutex<Vec<u8>>,
}

impl Engine for Spy {
    async fn analyse(&self, fen: &Fen, limits: Limits) -> Result<Analysis, EngineError> {
        self.asked.lock().unwrap().push(limits.multipv);
        self.inner.analyse(fen, limits).await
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
async fn s10b_5_every_position_is_searched_with_two_lines() {
    let (store, id, user) = saved(Some(Color::White)).await;
    let spy = Spy {
        inner: scripted(),
        asked: Mutex::new(Vec::new()),
    };
    analyse_game(&spy, &store, &user, id, &options(), &quiet)
        .await
        .unwrap();
    assert_eq!(*spy.asked.lock().unwrap(), [2, 2, 2, 2, 2]);
}

#[tokio::test]
async fn s10b_5_the_runner_up_is_stored_from_whites_view() {
    let (store, id, user) = saved(Some(Color::White)).await;
    analyse_game(
        &Counting::new(scripted()),
        &store,
        &user,
        id,
        &options(),
        &quiet,
    )
    .await
    .unwrap();
    let rows = store.ply_evals(id).await.unwrap();
    // White to move at ply 0: the score stays; Black to move at ply 1: -40 for Black is +40
    assert_eq!(rows[0].second, Some(Eval::Cp(20)));
    assert_eq!(rows[1].second, Some(Eval::Cp(40)));
    assert_eq!(rows[1].second_best_uci.as_deref(), Some("c7c5"));
    assert_eq!(rows[4].second, Some(Eval::Cp(300)));
}

/// Fool's mate, a game that is not in the opening book: 1. f3 e5 2. g4 Qh4#. Scores are from
/// the side to move; White's g4 walks into mate.
fn fools_mate() -> (StoredGame, FakeEngine) {
    scripted_game(
        ["f2f3", "e7e5", "g2g4", "d8h4"],
        ["f2f3", "e7e5", "g2g4", "d8h4"],
        [
            Eval::Cp(0),
            Eval::Cp(0),
            Eval::Cp(0),
            Eval::Mate(1),
            Eval::Mate(0),
        ],
    )
}

/// The game a4 a5 b4 axb4, outside the book from ply 2 on. White's b4 hangs a pawn and the
/// script scores it as a blunder; `first` (see `scripted_game`) holds the best-line scores.
fn blunder_game() -> (StoredGame, FakeEngine) {
    scripted_game(
        ["a2a4", "a7a5", "b2b4", "a5b4"],
        // the engine's choice at ply 2 is Nf3, not b4
        ["a2a4", "a7a5", "g1f3", "a5b4"],
        [
            Eval::Cp(0),
            Eval::Cp(0),
            Eval::Cp(0),
            Eval::Cp(900),
            Eval::Cp(-900),
        ],
    )
}

fn scripted_game(moves: [&str; 4], best: [&str; 4], first: [Eval; 5]) -> (StoredGame, FakeEngine) {
    let mut positions = vec![Fen(START_FEN.into())];
    for m in moves {
        let next = positions.last().unwrap().after_uci(m).unwrap();
        positions.push(next);
    }
    let mut g = game(Some(Color::White));
    g.plies = moves
        .iter()
        .enumerate()
        .map(|(i, uci)| Ply {
            san: (*uci).into(),
            uci: (*uci).into(),
            fen_before: positions[i].clone(),
            clock_ms: None,
        })
        .collect();
    let mut engine = FakeEngine::default();
    for (i, fen) in positions.iter().enumerate() {
        let lines = if i == 4 && matches!(first[4], Eval::Mate(0)) {
            vec![line(first[i], &[])]
        } else {
            vec![
                line(first[i], &[best.get(i).copied().unwrap_or("h2h3")]),
                line(Eval::Cp(-50), &["a2a3"]),
            ]
        };
        engine = engine.with(fen.clone(), lines);
    }
    (g, engine)
}

#[tokio::test]
async fn s10b_6_both_players_moves_are_graded_and_the_game_ends_at_version_2() {
    let (g, engine) = blunder_game();
    let store = FakeStore::default();
    let id = store.save_game(&g).await.unwrap().id;
    let user = UserId("ann".into());
    assert_eq!(store.analysis_counts(&user).await.unwrap().never, 1);
    analyse_game(
        &Counting::new(engine),
        &store,
        &user,
        id,
        &options(),
        &quiet,
    )
    .await
    .unwrap();
    let rows = store.ply_evals(id).await.unwrap();
    assert!(
        rows[..4].iter().all(|r| r.grade.is_some()),
        "every move has a grade"
    );
    assert_eq!(
        rows[4].grade, None,
        "the final position has no move to grade"
    );
    let grades: Vec<_> = rows.iter().map(|r| r.grade).collect();
    assert_eq!(
        rows[2].grade,
        Some(Grade::Blunder),
        "b4 hangs a pawn: {grades:?}"
    );
    // Black's reply is graded but not labelled: labels are the user's moves only
    assert_eq!(rows[3].label, None);
    assert_eq!(
        rows[2].label,
        Some(MoveLabel::Blunder),
        "the user's own blunder is labelled"
    );
    let counts = store.analysis_counts(&user).await.unwrap();
    assert_eq!((counts.never, counts.v1, counts.v2), (0, 0, 1));
    assert!(store.games_to_analyse(&user).await.unwrap().is_empty());
}

#[tokio::test]
async fn s10b_7_a_game_stays_below_version_2_when_the_engine_fails() {
    let (store, id, user) = saved(Some(Color::White)).await;
    let engine = Counting::new(scripted()).failing_from(3);
    analyse_game(&engine, &store, &user, id, &options(), &quiet)
        .await
        .unwrap_err();
    assert_eq!(store.analysis_counts(&user).await.unwrap().v2, 0);
    assert_eq!(store.games_to_analyse(&user).await.unwrap().len(), 1);
    // the rerun searches only what is missing, then finishes
    engine.heal();
    analyse_game(&engine, &store, &user, id, &options(), &quiet)
        .await
        .unwrap();
    assert_eq!(
        engine.calls(),
        3 + 3,
        "2 saved, 3 searched; the failed call counts too"
    );
    assert_eq!(store.analysis_counts(&user).await.unwrap().v2, 1);
}

#[tokio::test]
async fn s10b_7_rows_from_before_v2_are_searched_again() {
    let (store, id, user) = saved(Some(Color::White)).await;
    // a v1 run: one line per position, no runner-up score
    let v1: Vec<PlyEval> = fens()
        .iter()
        .enumerate()
        .map(|(i, _)| PlyEval {
            depth: 12,
            best_uci: Some("e2e4".into()),
            ..PlyEval::bare(i as u32, Eval::Cp(0))
        })
        .collect();
    store.save_ply_evals(id, &v1).await.unwrap();
    store.set_analysis_version(&user, id, 1).await.unwrap();
    let engine = Counting::new(scripted());
    analyse_game(&engine, &store, &user, id, &options(), &quiet)
        .await
        .unwrap();
    assert_eq!(engine.calls(), 5, "no v1 row counts as done");
    assert_eq!(store.analysis_counts(&user).await.unwrap().v2, 1);
}

#[tokio::test]
async fn s10b_7_a_position_with_no_second_move_is_not_searched_again() {
    // the last position is checkmate: no moves, one engine line
    let (g, engine) = fools_mate();
    let store = FakeStore::default();
    let id = store.save_game(&g).await.unwrap().id;
    let user = UserId("ann".into());
    let counting = Counting::new(engine);
    analyse_game(&counting, &store, &user, id, &options(), &quiet)
        .await
        .unwrap();
    assert_eq!(counting.calls(), 5);
    // a second run (say the version was reset) searches nothing: the mate position needs no runner-up
    store.set_analysis_version(&user, id, 0).await.unwrap();
    analyse_game(&counting, &store, &user, id, &options(), &quiet)
        .await
        .unwrap();
    assert_eq!(counting.calls(), 5, "all five rows were reused");
}

#[tokio::test]
async fn b062_the_labels_use_the_thresholds_the_run_was_given_and_the_grades_use_their_own() {
    let (g, engine) = blunder_game();
    let store = FakeStore::default();
    let id = store.save_game(&g).await.unwrap().id;
    let user = UserId("ann".into());
    let never = Options {
        depth: 12,
        thresholds: Thresholds {
            inaccuracy: 100.0,
            mistake: 100.0,
            blunder: 100.0,
        },
    };
    analyse_game(&Counting::new(engine), &store, &user, id, &never, &quiet)
        .await
        .unwrap();
    let rows = store.ply_evals(id).await.unwrap();
    // the puzzle label follows the run's thresholds (Step 10x split the two)
    assert_eq!(rows[2].label, None);
    // the grade bands are chess.com's 2 / 5 / 10 / 20 whatever the label thresholds are
    assert_eq!(
        rows[2].grade,
        Some(Grade::Blunder),
        "a blunder line stays a Blunder grade when the label thresholds are 100 points"
    );
}

#[tokio::test]
async fn b062_analyse_map_returns_the_engines_legal_lines_and_nothing_for_a_dead_position() {
    use coach_core::movemap::analyse_map;
    let start = Fen(START_FEN.into());
    let engine =
        FakeEngine::default().with(start.clone(), vec![line(Eval::Cp(25), &["e2e4", "e7e5"])]);
    let lines = analyse_map(&engine, &start, 12).await.unwrap();
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].uci, "e2e4");
    assert_eq!(lines[0].eval, Eval::Cp(25));
    let mated = Fen("7k/5Q2/6K1/8/8/8/8/8 b - - 0 1".into());
    assert!(analyse_map(&engine, &mated, 12).await.unwrap().is_empty());
}

// ---------- Step 10g: card stats ----------

/// S10g-1 (core half): the stats saved when the analysis ends are the stats of the same grading
/// call the review uses, for both sides.
#[tokio::test]
async fn s10g_1_finished_analysis_saves_the_stats_of_the_graded_game() {
    use coach_core::cards::{RULES_VERSION, mistake_count, stats_of};
    use coach_core::winchance::GradeThresholds;
    let (store, id, user) = saved(Some(Color::Black)).await;
    assert_eq!(
        store.game_stats(id).await.unwrap(),
        None,
        "no stats before the analysis"
    );
    analyse_game(
        &Counting::new(scripted()),
        &store,
        &user,
        id,
        &options(),
        &quiet,
    )
    .await
    .unwrap();
    let saved_stats = store.game_stats(id).await.unwrap().expect("stats saved");
    let rows = store.ply_evals(id).await.unwrap();
    let again = stats_of(
        &rows,
        &game(Some(Color::Black)),
        &GradeThresholds::default(),
    );
    assert_eq!(
        Some(saved_stats),
        again,
        "one function behind the card and the review"
    );
    assert_eq!(saved_stats.rules_version, RULES_VERSION);
    // the four opening moves are all Book: two each, accuracy 100, no mistakes
    assert_eq!(
        (
            saved_stats.white_counts[Grade::Book as usize],
            saved_stats.black_counts[Grade::Book as usize]
        ),
        (2, 2)
    );
    assert_eq!(
        (saved_stats.white_accuracy, saved_stats.black_accuracy),
        (Some(100.0), Some(100.0))
    );
    assert_eq!(mistake_count(&saved_stats.black_counts), 0);
}

/// S10g-5: games analysed before the stats existed get them at store open (the backfill), from
/// the evals already saved, and a second run changes nothing.
#[tokio::test]
async fn s10g_5_backfill_writes_stats_for_analysed_games_once() {
    use coach_core::cards::backfill_stats;
    let (store, id, user) = saved(Some(Color::White)).await;
    analyse_game(
        &Counting::new(scripted()),
        &store,
        &user,
        id,
        &options(),
        &quiet,
    )
    .await
    .unwrap();
    let kept = store.game_stats(id).await.unwrap().unwrap();
    // an old game: analysed, never given stats
    let old = store
        .save_game(&StoredGame {
            source_id: "old".into(),
            ..game(Some(Color::White))
        })
        .await
        .unwrap()
        .id;
    let rows = store.ply_evals(id).await.unwrap();
    store.save_ply_evals(old, &rows).await.unwrap();
    store
        .set_analysis_version(&user, old, ANALYSIS_VERSION)
        .await
        .unwrap();
    // a game still waiting is left alone
    store
        .save_game(&StoredGame {
            source_id: "waiting".into(),
            ..game(Some(Color::White))
        })
        .await
        .unwrap();
    assert_eq!(store.game_stats(old).await.unwrap(), None);
    assert_eq!(
        backfill_stats(&store).await.unwrap(),
        1,
        "only the old analysed game"
    );
    assert_eq!(
        store.game_stats(old).await.unwrap(),
        Some(kept),
        "same evals, same stats"
    );
    assert_eq!(
        backfill_stats(&store).await.unwrap(),
        0,
        "a second run changes nothing"
    );
}

/// S10x-15: a game graded under older rules is graded again at store open, from the evals already
/// saved and with no engine run: the saved grades and the stats change together, and a second
/// run changes nothing.
#[tokio::test]
async fn s10x_15_old_rules_are_regraded_at_store_open_without_the_engine() {
    use coach_core::cards::{GameStats, RULES_VERSION, backfill_stats};
    let (g, engine) = blunder_game();
    let store = FakeStore::default();
    let id = store.save_game(&g).await.unwrap().id;
    let user = UserId("ann".into());
    let counting = Counting::new(engine);
    analyse_game(&counting, &store, &user, id, &options(), &quiet)
        .await
        .unwrap();
    let calls = counting.calls();
    let right = store.ply_evals(id).await.unwrap();
    assert_eq!(
        right[2].grade,
        Some(Grade::Blunder),
        "White's b4 hangs a pawn"
    );
    // the rows and the stats as an older build left them
    let old: Vec<PlyEval> = right
        .iter()
        .map(|r| PlyEval {
            grade: Some(Grade::Good),
            ..r.clone()
        })
        .collect();
    store.save_ply_evals(id, &old).await.unwrap();
    let fresh = store.game_stats(id).await.unwrap().unwrap();
    store
        .save_game_stats(
            id,
            &GameStats {
                rules_version: RULES_VERSION - 1,
                white_counts: [0; 10],
                ..fresh
            },
        )
        .await
        .unwrap();
    assert_eq!(backfill_stats(&store).await.unwrap(), 1);
    assert_eq!(
        store.ply_evals(id).await.unwrap(),
        right,
        "the grades are back"
    );
    assert_eq!(store.game_stats(id).await.unwrap(), Some(fresh));
    assert_eq!(counting.calls(), calls, "no engine run");
    assert_eq!(backfill_stats(&store).await.unwrap(), 0, "once is enough");
}

/// S10g-5, review finding: games that cannot be graded (analysed, but without a full set of
/// evals) are listed again by the store every time. They must not hide the games behind them.
#[tokio::test]
async fn s10g_5_games_that_cannot_be_graded_do_not_block_the_games_behind_them() {
    use coach_core::cards::backfill_stats_in;
    // the three broken games are saved first, so they come first in the store's order
    let store = FakeStore::default();
    let user = UserId("ann".into());
    let mut broken = Vec::new();
    for i in 0..3 {
        let id = store
            .save_game(&StoredGame {
                source_id: format!("broken{i}"),
                ..game(Some(Color::White))
            })
            .await
            .unwrap()
            .id;
        store
            .set_analysis_version(&user, id, ANALYSIS_VERSION)
            .await
            .unwrap();
        broken.push(id);
    }
    let good = store.save_game(&game(Some(Color::White))).await.unwrap().id;
    analyse_game(
        &Counting::new(scripted()),
        &store,
        &user,
        good,
        &options(),
        &quiet,
    )
    .await
    .unwrap();
    // forget the good game's stats so the backfill has work: only it can be graded
    let rows = store.ply_evals(good).await.unwrap();
    let again = store
        .save_game(&StoredGame {
            source_id: "late".into(),
            ..game(Some(Color::White))
        })
        .await
        .unwrap()
        .id;
    store.save_ply_evals(again, &rows).await.unwrap();
    store
        .set_analysis_version(&user, again, ANALYSIS_VERSION)
        .await
        .unwrap();
    // a batch of 2 is smaller than the number of broken games in front
    assert_eq!(
        backfill_stats_in(&store, 2).await.unwrap(),
        1,
        "only `late` was missing and gradable"
    );
    assert!(store.game_stats(again).await.unwrap().is_some());
    for id in broken {
        assert_eq!(
            store.game_stats(id).await.unwrap(),
            None,
            "no rows for games that cannot be graded"
        );
    }
    assert_eq!(
        backfill_stats_in(&store, 2).await.unwrap(),
        0,
        "a second run writes nothing and ends"
    );
}

// ---------- Step 10am: draws by repetition ----------

const SHUFFLE: [&str; 8] = [
    "g1f3", "g8f6", "f3g1", "f6g8", "g1f3", "g8f6", "f3g1", "f6g8",
];

fn shuffle_positions() -> Vec<Fen> {
    let moves: Vec<String> = SHUFFLE.iter().map(|m| (*m).to_owned()).collect();
    coach_core::history::replay(&Fen(START_FEN.into()), &moves).unwrap()
}

/// Both knights out and back twice: the start position is there three times at the end.
fn shuffle_game(result: GameResult) -> StoredGame {
    let f = shuffle_positions();
    let mut g = game(Some(Color::White));
    g.result = result;
    g.plies = SHUFFLE
        .iter()
        .enumerate()
        .map(|(i, uci)| Ply {
            san: (*uci).into(),
            uci: (*uci).into(),
            fen_before: f[i].clone(),
            clock_ms: None,
        })
        .collect();
    g
}

/// Without the moves the engine thinks White is winning everywhere. Told the moves before
/// Black's last move, it sees that Black can take the draw.
fn shuffle_engine() -> Counting {
    let f = shuffle_positions();
    let mut engine = FakeEngine::default();
    for (i, fen) in f.iter().enumerate() {
        let (best, other, cp) = if i % 2 == 0 {
            ("e2e4", "d2d4", 900)
        } else {
            ("e7e5", "d7d5", -900)
        };
        engine = engine.with(
            fen.clone(),
            vec![
                line(Eval::Cp(cp), &[best]),
                line(Eval::Cp(cp - 10), &[other]),
            ],
        );
    }
    engine = engine.with_after(
        f[0].clone(),
        &SHUFFLE[..7],
        vec![
            line(Eval::Cp(0), &["f6g8"]),
            line(Eval::Cp(-900), &["e7e5"]),
        ],
    );
    Counting::new(engine)
}

async fn shuffled(result: GameResult) -> (FakeStore, GameId, UserId) {
    let store = FakeStore::default();
    let id = store.save_game(&shuffle_game(result)).await.unwrap().id;
    (store, id, UserId("ann".into()))
}

#[tokio::test]
async fn s10am_3_a_draw_by_repetition_ends_even_and_the_move_that_allowed_it_is_not_best() {
    let (store, id, user) = shuffled(GameResult::Draw).await;
    let engine = shuffle_engine();
    let s = analyse_game(&engine, &store, &user, id, &options(), &quiet)
        .await
        .unwrap();
    let rows = store.ply_evals(id).await.unwrap();
    assert_eq!(rows[8].eval, Eval::Cp(0), "the third occurrence is a draw");
    assert_eq!((rows[8].best_uci.as_ref(), rows[8].second), (None, None));
    assert_eq!(
        rows[7].eval,
        Eval::Cp(0),
        "Black, told the moves, has the draw"
    );
    // the engine is not asked about the drawn position; its row still counts as done now
    assert_eq!((s.positions, s.searched, engine.calls()), (9, 9, 8));
    assert_eq!(*engine.told.lock().unwrap(), [4, 5, 6, 7]);
    assert_eq!(
        rows.iter().map(|r| r.with_history).collect::<Vec<_>>(),
        [false, false, false, false, true, true, true, true, true]
    );
    // White's second Ng1 let the draw come; Black's Ng8 took it, the only move that does
    assert_eq!(rows[6].grade, Some(Grade::Blunder));
    assert_eq!(rows[7].grade, Some(Grade::Great));
    // safe to run again: nothing is searched, the drawn row included
    let again = analyse_game(&engine, &store, &user, id, &options(), &quiet)
        .await
        .unwrap();
    assert_eq!((again.searched, again.reused, engine.calls()), (0, 9, 8));
}

#[tokio::test]
async fn s10am_3_a_third_occurrence_in_a_game_that_was_not_drawn_is_left_to_the_engine() {
    let (store, id, user) = shuffled(GameResult::WhiteWins).await;
    let engine = shuffle_engine();
    analyse_game(&engine, &store, &user, id, &options(), &quiet)
        .await
        .unwrap();
    let rows = store.ply_evals(id).await.unwrap();
    assert_eq!(rows[8].eval, Eval::Cp(900));
    assert_eq!(*engine.told.lock().unwrap(), [4, 5, 6, 7, 8]);
}

#[tokio::test]
async fn s10am_4_a_game_with_no_repeated_position_is_searched_as_before() {
    let (store, id, user) = saved(Some(Color::White)).await;
    let engine = Counting::new(scripted());
    analyse_game(&engine, &store, &user, id, &options(), &quiet)
        .await
        .unwrap();
    assert!(engine.told.lock().unwrap().is_empty());
    assert!(
        store
            .ply_evals(id)
            .await
            .unwrap()
            .iter()
            .all(|r| !r.with_history)
    );
}

#[tokio::test]
async fn s10am_6_rows_searched_without_the_moves_are_searched_again_and_the_others_kept() {
    let (store, id, user) = shuffled(GameResult::Draw).await;
    let engine = shuffle_engine();
    analyse_game(&engine, &store, &user, id, &options(), &quiet)
        .await
        .unwrap();
    let game = shuffle_game(GameResult::Draw);
    let seen = store.ply_evals(id).await.unwrap();
    assert!(!blind_to_repetition(&game, &seen));
    // as a version before this step saved them: every row from the position alone
    let blind: Vec<PlyEval> = seen
        .iter()
        .map(|r| PlyEval {
            eval: Eval::Cp(900),
            with_history: false,
            ..r.clone()
        })
        .collect();
    store.save_ply_evals(id, &blind).await.unwrap();
    assert!(blind_to_repetition(&game, &blind));
    // before the second occurrence nothing is wrong with a blind row
    assert!(!blind_to_repetition(&game, &blind[..4]));
    assert!(blind_to_repetition(&game, &blind[..5]));
    let again = analyse_game(&engine, &store, &user, id, &options(), &quiet)
        .await
        .unwrap();
    assert_eq!((again.reused, again.searched), (4, 5));
    let rows = store.ply_evals(id).await.unwrap();
    assert_eq!(rows[3].eval, Eval::Cp(900), "kept as it was");
    assert_eq!(rows[8].eval, Eval::Cp(0));
}

#[tokio::test]
async fn s10am_6_a_row_searched_again_is_not_made_shallower() {
    let (store, id, user) = shuffled(GameResult::Draw).await;
    let engine = shuffle_engine();
    analyse_game(&engine, &store, &user, id, &options(), &quiet)
        .await
        .unwrap();
    // as saved by an earlier version at a greater depth than today's setting
    let deep: Vec<PlyEval> = store
        .ply_evals(id)
        .await
        .unwrap()
        .iter()
        .map(|r| PlyEval {
            depth: 20,
            with_history: false,
            ..r.clone()
        })
        .collect();
    store.save_ply_evals(id, &deep).await.unwrap();
    analyse_game(&engine, &store, &user, id, &options(), &quiet)
        .await
        .unwrap();
    let rows = store.ply_evals(id).await.unwrap();
    assert!(rows.iter().all(|r| r.depth == 20), "{rows:?}");
}

// ---------- Step 10an: move facts ----------

/// S10an-20: the analysis saves one fact row per move, the same rows `facts_of` makes from the
/// saved evals.
#[tokio::test]
async fn s10an_20_analysis_writes_the_move_facts() {
    use coach_core::movefacts::{MistakeReason, facts_of};
    use coach_core::winchance::GradeThresholds;
    let (g, engine) = blunder_game();
    let store = FakeStore::default();
    let id = store.save_game(&g).await.unwrap().id;
    let user = UserId("ann".into());
    analyse_game(&engine, &store, &user, id, &options(), &quiet)
        .await
        .unwrap();
    let saved = store.move_facts(id).await.unwrap();
    assert_eq!(saved.len(), g.plies.len());
    let rows = store.ply_evals(id).await.unwrap();
    assert_eq!(
        Some(saved.clone()),
        facts_of(&rows, &g, &GradeThresholds::default())
    );
    // 2. b4 hangs a pawn (no "hung piece": that needs a knight or more), nothing of White's
    // hung before and the runner-up is close: an easy position, so a silly move
    assert_eq!(saved[2].reason, Some(MistakeReason::Silly));
    assert!(!saved[2].only_move);
    assert_eq!(saved[0].reason, None);
}

/// S10an-20: when the grades are made again under newer rules, the facts are too.
#[tokio::test]
async fn s10an_20_a_regrade_writes_the_facts_again() {
    use coach_core::cards::{GameStats, RULES_VERSION, backfill_stats};
    use coach_core::movefacts::FACTS_VERSION;
    let (g, engine) = blunder_game();
    let store = FakeStore::default();
    let id = store.save_game(&g).await.unwrap().id;
    let user = UserId("ann".into());
    analyse_game(&engine, &store, &user, id, &options(), &quiet)
        .await
        .unwrap();
    let right = store.move_facts(id).await.unwrap();
    // facts as older rules might have left them, under the same facts version
    let mut old = right.clone();
    old[2].reason = None;
    store
        .save_move_facts(id, FACTS_VERSION, &old)
        .await
        .unwrap();
    let stats = store.game_stats(id).await.unwrap().unwrap();
    store
        .save_game_stats(
            id,
            &GameStats {
                rules_version: RULES_VERSION - 1,
                ..stats
            },
        )
        .await
        .unwrap();
    assert_eq!(backfill_stats(&store).await.unwrap(), 1);
    assert_eq!(store.move_facts(id).await.unwrap(), right);
}

/// S10an-21: games analysed before the facts existed, or under another facts version, get them
/// from the saved evals; a second run writes nothing; a game that cannot be read blocks none.
#[tokio::test]
async fn s10an_21_the_backfill_builds_missing_and_old_facts_once() {
    use coach_core::movefacts::{FACTS_VERSION, backfill_facts, backfill_facts_in};
    let (g, engine) = blunder_game();
    let store = FakeStore::default();
    let user = UserId("ann".into());
    // analysed, but without a full set of evals: listed every time, never written
    let mut broken = Vec::new();
    for i in 0..3 {
        let id = store
            .save_game(&StoredGame {
                source_id: format!("broken{i}"),
                ..g.clone()
            })
            .await
            .unwrap()
            .id;
        store
            .set_analysis_version(&user, id, ANALYSIS_VERSION)
            .await
            .unwrap();
        broken.push(id);
    }
    let old = store
        .save_game(&StoredGame {
            source_id: "old".into(),
            ..g.clone()
        })
        .await
        .unwrap()
        .id;
    analyse_game(&engine, &store, &user, old, &options(), &quiet)
        .await
        .unwrap();
    let right = store.move_facts(old).await.unwrap();
    let missing = store
        .save_game(&StoredGame {
            source_id: "missing".into(),
            ..g.clone()
        })
        .await
        .unwrap()
        .id;
    let rows = store.ply_evals(old).await.unwrap();
    store.save_ply_evals(missing, &rows).await.unwrap();
    store
        .set_analysis_version(&user, missing, ANALYSIS_VERSION)
        .await
        .unwrap();
    // a game still waiting is left alone
    let waiting = store.save_game(&g).await.unwrap().id;
    store
        .save_move_facts(old, FACTS_VERSION + 1, &right[..1])
        .await
        .unwrap();
    assert_eq!(
        backfill_facts_in(&store, 2).await.unwrap().written,
        2,
        "the old and the missing one, behind three broken games"
    );
    assert_eq!(store.move_facts(old).await.unwrap(), right);
    assert_eq!(store.move_facts(missing).await.unwrap(), right);
    for id in broken.into_iter().chain([waiting]) {
        assert!(store.move_facts(id).await.unwrap().is_empty());
    }
    assert_eq!(
        backfill_facts(&store).await.unwrap().written,
        0,
        "once is enough"
    );
}

/// S10r-1: a facts rebuild (the version moved from 3 to 4) also refills the game's stats, from the
/// same saved evals, so what Progress reads about a game is never older than its facts.
#[tokio::test]
async fn s10r_1_the_facts_rebuild_also_refills_the_game_stats() {
    use coach_core::movefacts::backfill_facts;
    let (g, engine) = blunder_game();
    let store = FakeStore::default();
    let user = UserId("ann".into());
    let done = store
        .save_game(&StoredGame {
            source_id: "done".into(),
            ..g.clone()
        })
        .await
        .unwrap()
        .id;
    analyse_game(&engine, &store, &user, done, &options(), &quiet)
        .await
        .unwrap();
    let want = store
        .game_stats(done)
        .await
        .unwrap()
        .expect("stats of an analysed game");
    // a game whose evals are saved but whose stats and facts are not
    let later = store
        .save_game(&StoredGame {
            source_id: "later".into(),
            ..g.clone()
        })
        .await
        .unwrap()
        .id;
    let rows = store.ply_evals(done).await.unwrap();
    store.save_ply_evals(later, &rows).await.unwrap();
    store
        .set_analysis_version(&user, later, ANALYSIS_VERSION)
        .await
        .unwrap();
    assert_eq!(store.game_stats(later).await.unwrap(), None);
    assert_eq!(backfill_facts(&store).await.unwrap().written, 1);
    assert_eq!(store.game_stats(later).await.unwrap(), Some(want));
}

/// The default batch size of the facts backfill writes the facts of a game that has none.
#[tokio::test]
async fn s10an_21_the_backfill_with_the_default_batch_writes_the_missing_facts() {
    use coach_core::movefacts::backfill_facts;
    let (g, engine) = blunder_game();
    let store = FakeStore::default();
    let user = UserId("ann".into());
    let done = store.save_game(&g).await.unwrap().id;
    analyse_game(&engine, &store, &user, done, &options(), &quiet)
        .await
        .unwrap();
    let right = store.move_facts(done).await.unwrap();
    assert!(!right.is_empty());
    let missing = store
        .save_game(&StoredGame {
            source_id: "missing".into(),
            ..g.clone()
        })
        .await
        .unwrap()
        .id;
    let rows = store.ply_evals(done).await.unwrap();
    store.save_ply_evals(missing, &rows).await.unwrap();
    store
        .set_analysis_version(&user, missing, ANALYSIS_VERSION)
        .await
        .unwrap();
    assert!(store.move_facts(missing).await.unwrap().is_empty());
    let found = backfill_facts(&store).await.unwrap();
    assert_eq!(found.written, 1);
    assert!(found.unreadable.is_empty());
    assert_eq!(store.move_facts(missing).await.unwrap(), right);
}
