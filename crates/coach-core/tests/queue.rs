//! Step 10b: the analysis queue over the fakes: order, restart, claims, failures, stop, pace.
#![cfg(feature = "testing")]
// Integration tests may unwrap: a panic is the failure report.
#![allow(clippy::unwrap_used)]

use coach_core::analysis::Options;
use coach_core::error::EngineError;
use coach_core::fakes::{FakeEngine, FakeStore};
use coach_core::model::*;
use coach_core::ports::{Engine, Store};
use coach_core::queue::{
    Claims, Control, NoControl, Pace, QueueEvent, describe_time_left, positions_left,
    positions_left_now, run_queue,
};
use coach_core::winchance::Thresholds;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use time::OffsetDateTime;

const MOVES: [&str; 4] = ["e2e4", "e7e5", "g1f3", "b8c6"];

fn fens() -> Vec<Fen> {
    let mut out = vec![Fen(START_FEN.into())];
    for m in MOVES {
        let next = out.last().unwrap().after_uci(m).unwrap();
        out.push(next);
    }
    out
}

fn game(n: i64) -> StoredGame {
    let f = fens();
    StoredGame {
        user: UserId("ann".into()),
        source: SourceName::Lichess,
        source_id: format!("g{n}"),
        pgn: "*".into(),
        played_at: OffsetDateTime::from_unix_timestamp(1_700_000_000 + n * 100).unwrap(),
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

fn line(cp: i32, pv: &[&str]) -> EngineLine {
    EngineLine {
        eval: Eval::Cp(cp),
        pv: pv.iter().map(|m| (*m).to_owned()).collect(),
    }
}

/// Every game is the same four moves, so one script serves all of them.
fn scripted() -> FakeEngine {
    let f = fens();
    FakeEngine::default()
        .with(f[0].clone(), vec![line(30, &["e2e4"]), line(20, &["d2d4"])])
        .with(
            f[1].clone(),
            vec![line(-30, &["e7e5"]), line(-40, &["c7c5"])],
        )
        .with(f[2].clone(), vec![line(30, &["g1f3"]), line(15, &["f1c4"])])
        .with(
            f[3].clone(),
            vec![line(-30, &["f8c5"]), line(-60, &["g8f6"])],
        )
        .with(f[4].clone(), vec![line(30, &["f1b5"]), line(20, &["d2d4"])])
}

fn options() -> Options {
    Options {
        depth: 12,
        thresholds: Thresholds::default(),
    }
}

fn ann() -> UserId {
    UserId("ann".into())
}

async fn store_with(games: i64) -> (FakeStore, Vec<GameId>) {
    let store = FakeStore::default();
    let mut ids = Vec::new();
    for n in 1..=games {
        ids.push(store.save_game(&game(n)).await.unwrap().id);
    }
    (store, ids)
}

fn quiet(_: &QueueEvent) {}

/// Stops after `allowed` searches have been let through.
struct StopAfter {
    allowed: u32,
    seen: AtomicU32,
}

impl Control for StopAfter {
    async fn proceed(&self) -> bool {
        self.seen.fetch_add(1, Ordering::SeqCst) < self.allowed
    }
}

/// Never stops a healthy run (it makes about 20 checks), but ends a queue that loops on a game
/// it should have given up on, so such a bug fails a test instead of hanging the run.
fn bounded() -> StopAfter {
    StopAfter {
        allowed: 500,
        seen: 0.into(),
    }
}

/// Step 10ba: a control that keeps the queue to the newest `window` own games.
struct Window(Option<u32>);

impl Control for Window {
    async fn proceed(&self) -> bool {
        true
    }
    fn newest(&self) -> Option<u32> {
        self.0
    }
}

#[tokio::test]
async fn s10ba_1_the_queue_takes_only_the_newest_n_games_of_a_big_account() {
    let (store, ids) = store_with(5).await;
    let summary = run_queue(
        &scripted(),
        &store,
        &ann(),
        &options(),
        &Window(Some(2)),
        &Claims::default(),
        &quiet,
    )
    .await
    .unwrap();
    assert_eq!(summary.finished, 2, "two games analysed, not five");
    let left: Vec<GameId> = store
        .games_to_analyse(&ann())
        .await
        .unwrap()
        .into_iter()
        .map(|q| q.id)
        .collect();
    // store_with saves the oldest game first, so the two newest are the last two ids
    assert_eq!(
        left,
        [ids[2], ids[1], ids[0]],
        "the three older games are left alone"
    );
    // the same account with no window analyses everything, as before (`coach analyze --all`)
    let (store, _) = store_with(5).await;
    let all = run_queue(
        &scripted(),
        &store,
        &ann(),
        &options(),
        &Window(None),
        &Claims::default(),
        &quiet,
    )
    .await
    .unwrap();
    assert_eq!(all.finished, 5);
}

#[tokio::test]
async fn s10b_8_the_queue_runs_newest_first_and_ends_with_every_game_at_version_2() {
    let (store, ids) = store_with(3).await;
    let started = Mutex::new(Vec::new());
    let on = |e: &QueueEvent| {
        if let QueueEvent::GameStarted { game, positions } = e {
            started.lock().unwrap().push((*game, *positions));
        }
    };
    let summary = run_queue(
        &scripted(),
        &store,
        &ann(),
        &options(),
        &bounded(),
        &Claims::default(),
        &on,
    )
    .await
    .unwrap();
    assert_eq!((summary.finished, summary.stopped), (3, false));
    assert_eq!(
        *started.lock().unwrap(),
        [(ids[2], 5), (ids[1], 5), (ids[0], 5)],
        "the newest game first; 4 plies are 5 positions"
    );
    let counts = store.analysis_counts(&ann()).await.unwrap();
    assert_eq!((counts.never, counts.v1, counts.v2), (0, 0, 3));
}

#[tokio::test]
async fn s10b_8_a_stopped_queue_picks_up_where_it_stopped_and_loses_nothing() {
    let (store, ids) = store_with(5).await;
    // a puzzle and a review that already exist must survive the whole run
    store
        .add_puzzle(
            &ann(),
            &NewPuzzle {
                kind: coach_core::model::PuzzleKind::Mistake,
                game: ids[0],
                ply: 2,
                fen: fens()[2].clone(),
                best_uci: "g1f3".into(),
                line: vec!["g1f3".into()],
                best_eval: Eval::Cp(50),
            },
        )
        .await
        .unwrap();
    let today = time::Date::from_calendar_date(2026, time::Month::November, 18).unwrap();
    store
        .add_review(&ann(), ReviewItem::new(ids[0], 2, today))
        .await
        .unwrap();
    // 15 calls go through: 2 whole games (a check and 5 searches each), then the check and 2
    // searches of the third
    let stop = StopAfter {
        allowed: 15,
        seen: 0.into(),
    };
    let claims = Claims::default();
    let first = run_queue(
        &scripted(),
        &store,
        &ann(),
        &options(),
        &stop,
        &claims,
        &quiet,
    )
    .await
    .unwrap();
    assert!(first.stopped);
    assert_eq!(first.finished, 2);
    let counts = store.analysis_counts(&ann()).await.unwrap();
    assert_eq!(
        (counts.never, counts.v2),
        (3, 2),
        "the third game is not finished"
    );
    assert_eq!(
        store.ply_evals(ids[2]).await.unwrap().len(),
        2,
        "its two finished positions are saved"
    );
    // the restart: a new run (fresh claims, like a new process) finishes the other three and
    // searches only the 3 missing positions of the half-done game
    let counting = Counting::new(scripted());
    let second = run_queue(
        &counting,
        &store,
        &ann(),
        &options(),
        &bounded(),
        &Claims::default(),
        &quiet,
    )
    .await
    .unwrap();
    assert_eq!((second.finished, second.stopped), (3, false));
    assert_eq!(
        counting.calls(),
        3 + 5 + 5,
        "the third game resumes, two more are new"
    );
    let counts = store.analysis_counts(&ann()).await.unwrap();
    assert_eq!((counts.never, counts.v1, counts.v2), (0, 0, 5));
    assert_eq!(
        store.puzzles(&ann()).await.unwrap().len(),
        1,
        "no puzzle lost"
    );
    assert!(
        store.review(&ann(), ids[0], 2).await.unwrap().is_some(),
        "no review lost"
    );
}

/// Counts searches.
struct Counting {
    inner: FakeEngine,
    calls: AtomicU32,
}

impl Counting {
    fn new(inner: FakeEngine) -> Self {
        Self {
            inner,
            calls: 0.into(),
        }
    }
    fn calls(&self) -> u32 {
        self.calls.load(Ordering::SeqCst)
    }
}

impl Engine for Counting {
    async fn analyse(&self, fen: &Fen, limits: Limits) -> Result<Analysis, EngineError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.inner.analyse(fen, limits).await
    }

    async fn analyse_after(
        &self,
        start: &Fen,
        moves: &[String],
        limits: Limits,
    ) -> Result<Analysis, EngineError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.inner.analyse_after(start, moves, limits).await
    }
}

#[tokio::test]
async fn s10b_8_a_failing_game_is_reported_once_and_does_not_block_the_others() {
    let (store, ids) = store_with(3).await;
    // the middle game cannot be analysed: its moves are not legal from its positions
    let mut bad = game(2);
    bad.source_id = "bad".into();
    bad.plies[3].uci = "a1a8".into();
    bad.played_at = OffsetDateTime::from_unix_timestamp(1_700_000_000 + 250).unwrap();
    let bad_id = store.save_game(&bad).await.unwrap().id;
    let events = Mutex::new(Vec::new());
    let on = |e: &QueueEvent| events.lock().unwrap().push(e.clone());
    let claims = Claims::default();
    // a queue that retries a failed game forever is stopped after 200 searches and fails below
    let control = StopAfter {
        allowed: 200,
        seen: 0.into(),
    };
    let summary = run_queue(
        &scripted(),
        &store,
        &ann(),
        &options(),
        &control,
        &claims,
        &on,
    )
    .await
    .unwrap();
    assert_eq!(summary.finished, 3);
    assert!(
        summary.failed[0].1.contains("a1a8"),
        "the report says what went wrong: {:?}",
        summary.failed[0].1
    );
    assert_eq!(
        summary.failed.len(),
        1,
        "reported once, not retried in a loop"
    );
    assert_eq!(summary.failed[0].0, bad_id);
    assert_eq!(claims.failed(), [bad_id]);
    let failed_events = events
        .lock()
        .unwrap()
        .iter()
        .filter(|e| matches!(e, QueueEvent::GameFailed { .. }))
        .count();
    assert_eq!(failed_events, 1);
    let queue = store.games_to_analyse(&ann()).await.unwrap();
    assert_eq!(queue.iter().map(|q| q.id).collect::<Vec<_>>(), [bad_id]);
    assert!(ids.iter().all(|id| !queue.iter().any(|q| q.id == *id)));
}

#[tokio::test]
async fn s10b_12_two_workers_never_analyse_the_same_game() {
    let (store, _) = store_with(4).await;
    let counting = Counting::new(scripted());
    let claims = Claims::default();
    let (user, opts) = (ann(), options());
    let (c1, c2) = (bounded(), bounded());
    let (a, b) = tokio::join!(
        run_queue(&counting, &store, &user, &opts, &c1, &claims, &quiet),
        run_queue(&counting, &store, &user, &opts, &c2, &claims, &quiet),
    );
    let (a, b) = (a.unwrap(), b.unwrap());
    assert_eq!(
        a.finished + b.finished,
        4,
        "each game was finished exactly once"
    );
    assert_eq!(counting.calls(), 4 * 5, "no position was searched twice");
}

#[tokio::test]
async fn s10b_12_a_claimed_game_is_skipped_by_the_queue_and_freed_on_drop() {
    let (store, ids) = store_with(2).await;
    let claims = Claims::default();
    // an "Analyse this game" job holds the newest game
    let held = claims.claim(ids[1]).unwrap();
    assert!(claims.claim(ids[1]).is_none(), "a game can be claimed once");
    let first = run_queue(
        &scripted(),
        &store,
        &ann(),
        &options(),
        &bounded(),
        &claims,
        &quiet,
    )
    .await
    .unwrap();
    assert_eq!(first.finished, 1, "only the free game was analysed");
    drop(held);
    let second = run_queue(
        &scripted(),
        &store,
        &ann(),
        &options(),
        &bounded(),
        &claims,
        &quiet,
    )
    .await
    .unwrap();
    assert_eq!(second.finished, 1, "the freed game is picked up next");
}

#[tokio::test]
async fn s10b_13_stopping_takes_effect_before_the_next_position_and_leaves_the_game_open() {
    let (store, ids) = store_with(1).await;
    let stop = StopAfter {
        allowed: 3, // one check before the game, then two searches
        seen: 0.into(),
    };
    let summary = run_queue(
        &scripted(),
        &store,
        &ann(),
        &options(),
        &stop,
        &Claims::default(),
        &quiet,
    )
    .await
    .unwrap();
    assert!(summary.stopped);
    assert_eq!(
        (summary.finished, summary.failed.len()),
        (0, 0),
        "a stop is not a failure"
    );
    assert_eq!(store.ply_evals(ids[0]).await.unwrap().len(), 2);
    assert_eq!(store.analysis_counts(&ann()).await.unwrap().v2, 0);
}

#[tokio::test]
async fn s10b_8_an_empty_queue_returns_at_once() {
    let store = FakeStore::default();
    let counting = Counting::new(scripted());
    let summary = run_queue(
        &counting,
        &store,
        &ann(),
        &options(),
        &bounded(),
        &Claims::default(),
        &quiet,
    )
    .await
    .unwrap();
    assert_eq!(summary, Default::default());
    assert_eq!(counting.calls(), 0);
}

#[test]
fn s10b_15_the_time_left_is_pace_times_the_positions_still_queued() {
    let mut pace = Pace::default();
    assert_eq!(
        pace.seconds_left(100),
        None,
        "no guess before the first game"
    );
    pace.add(50, 100.0); // 2 s per position
    pace.add(50, 300.0); // 6 s per position: 4 s on average
    assert_eq!(pace.seconds_per_position(), Some(4.0));
    assert_eq!(pace.seconds_left(900), Some(3600));
    pace.add(0, 5.0);
    pace.add(10, f64::NAN);
    pace.add(10, -1.0);
    assert_eq!(
        pace.seconds_per_position(),
        Some(4.0),
        "nonsense timings are ignored"
    );
}

#[test]
fn s10b_15_positions_left_counts_each_games_plies_plus_one() {
    let queue = [
        QueuedGame {
            id: GameId(1),
            version: 0,
            plies: 40,
        },
        QueuedGame {
            id: GameId(2),
            version: 1,
            plies: 0,
        },
    ];
    assert_eq!(positions_left(&queue), 41 + 1);
    assert_eq!(positions_left(&[]), 0);
}

#[test]
fn s10b_15_time_left_reads_like_a_person_would_say_it() {
    assert_eq!(describe_time_left(0), "less than a minute left");
    assert_eq!(describe_time_left(59), "less than a minute left");
    assert_eq!(describe_time_left(60), "about 1 min left");
    assert_eq!(describe_time_left(61), "about 2 min left");
    assert_eq!(describe_time_left(25 * 60), "about 25 min left");
    assert_eq!(describe_time_left(3599), "about 60 min left");
    assert_eq!(describe_time_left(3600), "about 1 h left");
    assert_eq!(describe_time_left(2 * 3600), "about 2 h left");
    assert_eq!(describe_time_left(5400), "about 1.5 h left");
    assert_eq!(
        describe_time_left(4500),
        "about 1.3 h left",
        "1.25 rounds up"
    );
}

/// Records the games it is told about.
struct Hook(Mutex<Vec<GameId>>);

impl Control for Hook {
    async fn proceed(&self) -> bool {
        true
    }
    async fn game_done(&self, game: GameId) {
        self.0.lock().unwrap().push(game);
    }
}

#[tokio::test]
async fn s10b_8_the_shell_is_told_when_each_game_is_done() {
    let (store, ids) = store_with(2).await;
    let hook = Hook(Mutex::new(Vec::new()));
    run_queue(
        &scripted(),
        &store,
        &ann(),
        &options(),
        &hook,
        &Claims::default(),
        &quiet,
    )
    .await
    .unwrap();
    assert_eq!(*hook.0.lock().unwrap(), [ids[1], ids[0]]);
}

#[tokio::test]
async fn s10b_8_failed_games_get_another_try_only_after_clear_failed() {
    let (store, _) = store_with(1).await;
    let mut bad = game(2);
    bad.source_id = "bad".into();
    bad.plies[3].uci = "a1a8".into();
    let bad_id = store.save_game(&bad).await.unwrap().id;
    let claims = Claims::default();
    let (user, opts) = (ann(), options());
    let first = run_queue(
        &scripted(),
        &store,
        &user,
        &opts,
        &bounded(),
        &claims,
        &quiet,
    )
    .await
    .unwrap();
    assert_eq!(first.failed.len(), 1);
    let again = run_queue(
        &scripted(),
        &store,
        &user,
        &opts,
        &bounded(),
        &claims,
        &quiet,
    )
    .await
    .unwrap();
    assert!(
        again.failed.is_empty(),
        "not retried while it is remembered as failed"
    );
    claims.clear_failed();
    assert!(claims.failed().is_empty());
    let third = run_queue(
        &scripted(),
        &store,
        &user,
        &opts,
        &bounded(),
        &claims,
        &quiet,
    )
    .await
    .unwrap();
    assert_eq!(
        third.failed.iter().map(|f| f.0).collect::<Vec<_>>(),
        [bad_id]
    );
}

#[tokio::test]
async fn b062_a_queue_without_control_runs_every_game_and_is_never_stopped() {
    let (store, _) = store_with(2).await;
    let summary = run_queue(
        &scripted(),
        &store,
        &ann(),
        &options(),
        &NoControl,
        &Claims::default(),
        &quiet,
    )
    .await
    .unwrap();
    assert_eq!(summary.finished, 2);
    assert!(!summary.stopped);
}

// ---- Step 10f: the time-left counts a finished game once ----

fn queued(id: i64, plies: u32) -> QueuedGame {
    QueuedGame {
        id: GameId(id),
        version: 0,
        plies,
    }
}

#[test]
fn s10f_6_a_finished_game_is_not_subtracted_from_the_games_still_queued() {
    // game 1 just finished (40 positions done) and is no longer in the queue; game 2 is next
    let queue = [queued(2, 30), queued(3, 20)];
    assert_eq!(positions_left_now(&queue, None, 40), 31 + 21);
    // the finished game's count is stale even if another game is named current but not queued
    assert_eq!(positions_left_now(&queue, Some(GameId(1)), 40), 31 + 21);
}

#[test]
fn s10f_6_the_game_in_progress_counts_only_its_positions_still_to_do() {
    let queue = [queued(2, 30), queued(3, 20)];
    assert_eq!(
        positions_left_now(&queue, Some(GameId(2)), 12),
        31 - 12 + 21
    );
    assert_eq!(positions_left_now(&queue, Some(GameId(2)), 0), 31 + 21);
    // never below zero
    assert_eq!(positions_left_now(&[queued(2, 3)], Some(GameId(2)), 99), 0);
}

#[tokio::test]
async fn s10w_7_study_games_are_analysed_after_every_own_game() {
    let (store, own) = store_with(2).await;
    // the study game is the newest of all, yet it waits behind both own games
    let mut study = game(9);
    study.source = SourceName::File;
    study.source_id = "file1".into();
    study.my_color = None;
    study.details.origin = coach_core::details::Origin::Study;
    let study = store.save_game(&study).await.unwrap().id;
    let started = Mutex::new(Vec::new());
    let on = |e: &QueueEvent| {
        if let QueueEvent::GameStarted { game, .. } = e {
            started.lock().unwrap().push(*game);
        }
    };
    let summary = run_queue(
        &scripted(),
        &store,
        &ann(),
        &options(),
        &bounded(),
        &Claims::default(),
        &on,
    )
    .await
    .unwrap();
    assert_eq!(summary.finished, 3);
    let order = started.lock().unwrap().clone();
    assert_eq!(
        order,
        [own[1], own[0], study],
        "own newest first, then study"
    );
    assert!(store.study_to_analyse(&ann()).await.unwrap().is_empty());
    assert!(store.games_to_analyse(&ann()).await.unwrap().is_empty());
}

#[tokio::test]
async fn s10k_games_against_the_engine_are_analysed_after_own_and_study_games() {
    let (store, own) = store_with(1).await;
    // the newest of all, in both other kinds and as an engine game
    let mut study = game(8);
    study.source = SourceName::File;
    study.source_id = "file1".into();
    study.my_color = None;
    study.details.origin = coach_core::details::Origin::Study;
    let study = store.save_game(&study).await.unwrap().id;
    let mut engine = game(9);
    engine.source = SourceName::Engine;
    engine.source_id = "engine-1".into();
    engine.details.origin = coach_core::details::Origin::Engine;
    let engine = store.save_game(&engine).await.unwrap().id;
    let started = Mutex::new(Vec::new());
    let on = |e: &QueueEvent| {
        if let QueueEvent::GameStarted { game, .. } = e {
            started.lock().unwrap().push(*game);
        }
    };
    let summary = run_queue(
        &scripted(),
        &store,
        &ann(),
        &options(),
        &bounded(),
        &Claims::default(),
        &on,
    )
    .await
    .unwrap();
    assert_eq!(summary.finished, 3);
    assert_eq!(
        started.lock().unwrap().clone(),
        [own[0], study, engine],
        "own, then study, then the engine games"
    );
    assert!(store.engine_to_analyse(&ann()).await.unwrap().is_empty());
}
