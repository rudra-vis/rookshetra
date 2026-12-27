//! Step 4: StockfishEngine. Most tests run a scripted fake UCI program (tests/fake_uci.sh)
//! that replays real recorded output, so no Stockfish is needed. The ignored tests run the
//! real engine from `make stockfish` (vendor/stockfish); `make check-live` runs them.

// Integration tests may unwrap: a panic is the failure report.
#![allow(clippy::unwrap_used)]

use coach_adapters::stockfish::{StockfishConfig, StockfishEngine};
use coach_core::error::EngineError;
use coach_core::model::{Analysis, Eval, Fen, Limits, START_FEN, Strength};
use coach_core::ports::Engine;
use coach_core::testing::engine_contract;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

fn manifest() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn recording(name: &str) -> PathBuf {
    manifest().join(format!("../coach-core/tests/fixtures/uci/{name}.txt"))
}

fn fake(name: &str, mode: &str, log: Option<&Path>, delay: &str, pool: usize) -> StockfishEngine {
    let mut cfg = StockfishConfig::new("sh");
    cfg.args = vec![
        manifest().join("tests/fake_uci.sh").into(),
        recording(name).into(),
        mode.into(),
        log.map_or_else(|| "-".into(), |p| p.as_os_str().to_owned()),
        delay.into(),
    ];
    cfg.pool_size = pool;
    cfg.search_timeout = Duration::from_secs(5);
    cfg.startup_timeout = Duration::from_secs(5);
    StockfishEngine::new(cfg)
}

fn limits(multipv: u8) -> Limits {
    Limits {
        depth: 10,
        multipv,
        strength: Strength::Full,
        nodes: None,
    }
}

fn start() -> Fen {
    Fen(START_FEN.into())
}

fn pids(log: &Path) -> Vec<u32> {
    std::fs::read_to_string(log)
        .unwrap_or_default()
        .lines()
        .map(|l| l.trim().parse().unwrap())
        .collect()
}

fn process_exists(pid: u32) -> bool {
    std::process::Command::new("kill")
        .args(["-0", &pid.to_string()])
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

/// `kill -9`, then give the process a moment to exit. It stays a zombie until the engine
/// reaps it, so `kill -0` cannot tell us when it is gone.
async fn kill_and_let_it_exit(pid: u32) {
    let status = std::process::Command::new("kill")
        .args(["-9", &pid.to_string()])
        .status()
        .unwrap();
    assert!(status.success());
    tokio::time::sleep(Duration::from_millis(300)).await;
}

async fn wait_until_gone(pid: u32) -> bool {
    for _ in 0..50 {
        if !process_exists(pid) {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    false
}

#[tokio::test]
async fn s4_4_replayed_output_becomes_an_analysis() {
    let engine = fake("normal", "ok", None, "-", 1);
    let a = engine.analyse(&start(), limits(1)).await.unwrap();
    assert_eq!(a.lines.len(), 1);
    assert_eq!(a.lines[0].eval, Eval::Cp(31));
    assert_eq!(a.lines[0].pv[0], "e2e4");
}

#[tokio::test]
async fn s4_4_the_adapter_sends_the_right_uci_commands() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("starts");
    let engine = fake("normal", "ok", Some(&log), "-", 1);
    let fen = Fen("4k3/8/8/8/8/8/4R3/4K3 b - - 0 1".into());
    engine
        .analyse(
            &fen,
            Limits {
                depth: 12,
                multipv: 3,
                strength: Strength::Full,
                nodes: None,
            },
        )
        .await
        .unwrap();
    let got = std::fs::read_to_string(dir.path().join("starts.in")).unwrap();
    let got: Vec<&str> = got.lines().collect();
    assert_eq!(
        got,
        [
            "uci",
            "isready",
            "setoption name MultiPV value 3",
            "setoption name UCI_LimitStrength value false",
            "ucinewgame",
            "isready",
            "position fen 4k3/8/8/8/8/8/4R3/4K3 b - - 0 1",
            "go depth 12"
        ]
    );
}

/// The pool reuses its processes, so the strength is sent on every search (Step 10ac): an Elo
/// search must not leave the next, full-strength search limited.
#[tokio::test]
async fn s10ac_the_strength_is_sent_on_every_search_so_an_elo_search_does_not_stick() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("strength");
    // one process in the pool: all three searches use it
    let engine = fake("normal", "ok", Some(&log), "-", 1);
    let with = |strength| Limits {
        strength,
        ..limits(1)
    };
    for strength in [Strength::Full, Strength::elo(1500), Strength::Full] {
        engine.analyse(&start(), with(strength)).await.unwrap();
    }
    let sent = std::fs::read_to_string(dir.path().join("strength.in")).unwrap();
    let options: Vec<&str> = sent.lines().filter(|l| l.contains("UCI_")).collect();
    assert_eq!(
        options,
        [
            "setoption name UCI_LimitStrength value false",
            "setoption name UCI_LimitStrength value true",
            "setoption name UCI_Elo value 1500",
            "setoption name UCI_LimitStrength value false",
        ],
        "{sent}"
    );
    assert_eq!(
        sent.matches("uci\n").count(),
        1,
        "one process served all three: {sent}"
    );
}

#[tokio::test]
async fn s10ac_an_elo_outside_stockfishs_range_is_kept_inside_it() {
    assert_eq!(Strength::elo(100), Strength::Elo(1320));
    assert_eq!(Strength::elo(5000), Strength::Elo(3190));
    assert_eq!(Strength::elo(2000), Strength::Elo(2000));
    // even a hand-built value never reaches the engine outside the range
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("clamp");
    let engine = fake("normal", "ok", Some(&log), "-", 1);
    let limits = Limits {
        strength: Strength::Elo(10),
        ..limits(1)
    };
    engine.analyse(&start(), limits).await.unwrap();
    let sent = std::fs::read_to_string(dir.path().join("clamp.in")).unwrap();
    assert!(sent.contains("setoption name UCI_Elo value 1320"), "{sent}");
}

/// Step 10aj: a capped search of every legal move is asked with its node cap, and answers with
/// the last depth every move reached.
#[tokio::test]
async fn s10aj_1_a_capped_search_sends_the_cap_and_drops_the_half_finished_depth() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("starts");
    let engine = fake("capped_all_moves", "ok", Some(&log), "-", 1);
    let fen = Fen("r1bqkbnr/pppp1ppp/2n5/4p3/2B1P3/5N2/PPPP1PPP/RNBQK2R b KQkq - 3 3".into());
    let capped = Limits {
        depth: 12,
        multipv: 31,
        strength: Strength::Full,
        nodes: Some(20_000),
    };
    let a = engine.analyse(&fen, capped).await.unwrap();
    assert_eq!(a.lines.len(), 31);
    assert_eq!(
        (a.lines[0].pv[0].as_str(), a.lines[0].eval),
        ("f8c5", Eval::Cp(-29))
    );
    let sent = std::fs::read_to_string(format!("{}.in", log.display())).unwrap();
    assert!(
        sent.lines().any(|l| l == "go depth 12 nodes 20000"),
        "{sent}"
    );
    // without a cap the command and the reading are as before: the deepest line of each slot
    let uncapped = Limits {
        nodes: None,
        ..capped
    };
    let a = engine.analyse(&fen, uncapped).await.unwrap();
    assert_eq!(a.lines[0].eval, Eval::Cp(-30));
}

#[tokio::test]
async fn s4_4_multipv_and_mate_recordings() {
    let a = fake("multipv", "ok", None, "-", 1)
        .analyse(&start(), limits(2))
        .await
        .unwrap();
    assert_eq!(a.lines.len(), 2);
    let a = fake("mate_in_3", "ok", None, "-", 1)
        .analyse(&start(), limits(1))
        .await
        .unwrap();
    assert_eq!(a.lines[0].eval, Eval::Mate(3));
    let a = fake("checkmate", "ok", None, "-", 1)
        .analyse(&start(), limits(1))
        .await
        .unwrap();
    assert_eq!(a.lines[0].eval, Eval::Mate(0));
    assert!(a.lines[0].pv.is_empty());
}

#[tokio::test]
async fn s4_4_the_same_worker_serves_many_requests() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("starts");
    let engine = fake("normal", "ok", Some(&log), "-", 1);
    for _ in 0..5 {
        engine.analyse(&start(), limits(1)).await.unwrap();
    }
    assert_eq!(pids(&log).len(), 1, "one process was started and reused");
    assert_eq!(engine.idle_pids().len(), 1);
}

#[tokio::test]
async fn s4_4_a_missing_program_says_how_to_fix_it() {
    let engine = StockfishEngine::new(StockfishConfig::new("/nonexistent/stockfish"));
    let err = engine.analyse(&start(), limits(1)).await.unwrap_err();
    let EngineError::Failed(msg) = err else {
        panic!("{err:?}")
    };
    assert!(
        msg.contains("/nonexistent/stockfish") && msg.contains("make stockfish"),
        "{msg}"
    );
}

#[tokio::test]
async fn s4_4_an_engine_that_never_answers_hits_the_timeout() {
    let mut cfg = StockfishConfig::new("sh");
    cfg.args = vec![
        manifest().join("tests/fake_uci.sh").into(),
        recording("normal").into(),
        "hang".into(),
        "-".into(),
        "-".into(),
    ];
    cfg.search_timeout = Duration::from_millis(300);
    let engine = StockfishEngine::new(cfg);
    let err = engine.analyse(&start(), limits(1)).await.unwrap_err();
    let EngineError::Failed(msg) = err else {
        panic!("{err:?}")
    };
    assert!(
        msg.contains("no bestmove") && !msg.contains("twice"),
        "{msg}"
    );
}

#[tokio::test]
async fn s4_4_an_engine_that_never_says_uciok_hits_the_startup_timeout() {
    let mut cfg = StockfishConfig::new("sleep");
    cfg.args = vec!["30".into()];
    cfg.startup_timeout = Duration::from_millis(200);
    let err = StockfishEngine::new(cfg)
        .analyse(&start(), limits(1))
        .await
        .unwrap_err();
    let EngineError::Failed(msg) = err else {
        panic!("{err:?}")
    };
    assert!(msg.contains("did not answer"), "{msg}");
}

#[tokio::test]
async fn s4_4_an_engine_that_exits_during_startup_is_a_typed_error() {
    let cfg = StockfishConfig::new("true");
    let err = StockfishEngine::new(cfg)
        .analyse(&start(), limits(1))
        .await
        .unwrap_err();
    let EngineError::Failed(msg) = err else {
        panic!("{err:?}")
    };
    assert!(msg.contains("did not start"), "{msg}");
}

#[tokio::test]
async fn s4_4_an_answer_without_a_score_is_an_engine_error_and_the_worker_stays() {
    // the "checkmate" recording minus its info line: just `bestmove (none)`
    let dir = tempfile::tempdir().unwrap();
    let rec = dir.path().join("only_bestmove.txt");
    std::fs::write(&rec, "bestmove e2e4\n").unwrap();
    let mut cfg = StockfishConfig::new("sh");
    cfg.args = vec![
        manifest().join("tests/fake_uci.sh").into(),
        rec.into(),
        "ok".into(),
        "-".into(),
        "-".into(),
    ];
    let engine = StockfishEngine::new(cfg);
    let err = engine.analyse(&start(), limits(1)).await.unwrap_err();
    assert!(matches!(err, EngineError::Failed(m) if m.contains("without any score")));
    assert_eq!(
        engine.idle_pids().len(),
        1,
        "a bad answer is not a dead process"
    );
}

#[tokio::test]
async fn s4_12_bad_fens_are_refused_before_any_process_starts() {
    // the program does not exist: reaching spawn would give `Failed`, not `BadFen`
    let engine = StockfishEngine::new(StockfishConfig::new("/nonexistent/stockfish"));
    for bad in [
        "not a fen",
        "",
        // no kings
        "8/8/8/8/8/8/8/8 w - - 0 1",
        // two white kings
        "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBKR w KQkq - 0 1",
        // Black is in check while White is to move
        "4k3/8/8/8/8/8/4R3/4K3 w - - 0 1",
        // a second UCI command smuggled in after a newline
        "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1\nquit",
    ] {
        let err = engine
            .analyse(&Fen(bad.into()), limits(1))
            .await
            .unwrap_err();
        assert_eq!(err, EngineError::BadFen(bad.into()), "{bad:?}");
    }
}

#[tokio::test]
async fn s4_6_a_worker_that_dies_is_replaced_once() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("starts");
    let mode = format!("die_once:{}", dir.path().join("marker").display());
    let engine = fake("normal", &mode, Some(&log), "-", 1);
    let a = engine.analyse(&start(), limits(1)).await.unwrap();
    assert_eq!(a.lines[0].eval, Eval::Cp(31));
    assert_eq!(
        pids(&log).len(),
        2,
        "first process died on `go`, second answered"
    );
}

#[tokio::test]
async fn s4_6_two_deaths_in_a_row_are_a_typed_error() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("starts");
    let engine = fake("normal", "die", Some(&log), "-", 1);
    let err = engine.analyse(&start(), limits(1)).await.unwrap_err();
    let EngineError::Failed(msg) = err else {
        panic!("{err:?}")
    };
    assert!(msg.contains("failed twice"), "{msg}");
    assert_eq!(pids(&log).len(), 2, "exactly one restart, not a loop");
    assert!(engine.idle_pids().is_empty(), "dead workers are not kept");
}

#[tokio::test]
async fn s4_6_dropping_the_engine_kills_its_children() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("starts");
    let engine = fake("normal", "ok", Some(&log), "-", 2);
    engine.analyse(&start(), limits(1)).await.unwrap();
    let pid = pids(&log)[0];
    assert!(
        process_exists(pid),
        "child is running while the engine lives"
    );
    drop(engine);
    assert!(
        wait_until_gone(pid).await,
        "child {pid} still running after drop"
    );
}

#[tokio::test]
async fn s4_6_an_idle_worker_that_was_killed_is_not_reused() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("starts");
    let engine = fake("normal", "ok", Some(&log), "-", 1);
    engine.analyse(&start(), limits(1)).await.unwrap();
    let pid = engine.idle_pids()[0];
    kill_and_let_it_exit(pid).await;
    let a = engine.analyse(&start(), limits(1)).await.unwrap();
    assert_eq!(a.lines[0].eval, Eval::Cp(31));
    assert_ne!(engine.idle_pids()[0], pid, "a new process took over");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn s4_5_thirty_concurrent_requests_share_a_pool_of_three() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("starts");
    let engine = Arc::new(fake("normal", "ok", Some(&log), "0.05", 3));
    let tasks: Vec<_> = (0..30)
        .map(|_| {
            let e = Arc::clone(&engine);
            tokio::spawn(async move { e.analyse(&Fen(START_FEN.into()), limits(1)).await })
        })
        .collect();
    for t in tasks {
        let a: Analysis = t.await.unwrap().unwrap();
        assert_eq!(a.lines[0].eval, Eval::Cp(31));
    }
    let started = pids(&log).len();
    assert!(
        started <= 3,
        "never more than 3 processes, started {started}"
    );
    assert!(engine.idle_pids().len() <= 3);
}

#[tokio::test]
async fn s4_5_a_pool_size_of_zero_still_works() {
    let engine = fake("normal", "ok", None, "-", 0);
    assert!(engine.analyse(&start(), limits(1)).await.is_ok());
}

// ---- real Stockfish (make check-live) -------------------------------------------------------

fn real(pool: usize) -> StockfishEngine {
    let path = std::env::var_os("COACH_STOCKFISH")
        .map_or_else(|| manifest().join("../../vendor/stockfish"), PathBuf::from);
    let mut cfg = StockfishConfig::new(path);
    cfg.pool_size = pool;
    StockfishEngine::new(cfg)
}

#[tokio::test]
#[ignore = "live: needs the real Stockfish: run `make stockfish`, then `make check-live`"]
async fn s4_7_real_engine_passes_the_engine_contract() {
    engine_contract(&real(1), &start(), 2).await;
}

#[tokio::test]
#[ignore = "live: needs the real Stockfish: run `make stockfish`, then `make check-live`"]
async fn s4_8_real_start_position() {
    let a = real(1)
        .analyse(
            &start(),
            Limits {
                depth: 12,
                multipv: 2,
                strength: Strength::Full,
                nodes: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(a.lines.len(), 2);
    let Eval::Cp(cp) = a.lines[0].eval else {
        panic!("{:?}", a.lines[0])
    };
    assert!(
        (0..100).contains(&cp),
        "White is slightly better at move 1, got {cp}"
    );
    assert!(a.lines[0].eval >= a.lines[1].eval, "best line first");
}

#[tokio::test]
#[ignore = "live: needs the real Stockfish: run `make stockfish`, then `make check-live`"]
async fn s4_8_real_mate_in_2() {
    // Lichess puzzle 02mT9 after the opponent's move: 1. Qa8+ forces mate in 2
    let fen = Fen("6k1/Qpq2ppp/2p5/3n4/2rN4/4P1P1/P4PBP/3b2K1 w - - 0 22".into());
    let a = real(1)
        .analyse(
            &fen,
            Limits {
                depth: 18,
                multipv: 1,
                strength: Strength::Full,
                nodes: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(a.lines[0].eval, Eval::Mate(2));
    assert_eq!(a.lines[0].pv[0], "a7a8");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "live: needs the real Stockfish: run `make stockfish`, then `make check-live`"]
async fn s4_8_real_pool_of_three_under_thirty_concurrent_requests() {
    let engine = Arc::new(real(3));
    let tasks: Vec<_> = (0..30)
        .map(|_| {
            let e = Arc::clone(&engine);
            tokio::spawn(async move {
                e.analyse(
                    &Fen(START_FEN.into()),
                    Limits {
                        depth: 8,
                        multipv: 1,
                        strength: Strength::Full,
                        nodes: None,
                    },
                )
                .await
            })
        })
        .collect();
    for t in tasks {
        let a = t.await.unwrap().unwrap();
        assert_eq!(a.lines.len(), 1);
    }
    assert!(engine.idle_pids().len() <= 3, "{:?}", engine.idle_pids());
}

#[tokio::test]
#[ignore = "live: needs the real Stockfish: run `make stockfish`, then `make check-live`"]
async fn s4_8_real_child_killed_then_restarted() {
    let engine = real(1);
    let limits = Limits {
        depth: 8,
        multipv: 1,
        strength: Strength::Full,
        nodes: None,
    };
    engine.analyse(&start(), limits).await.unwrap();
    let pid = engine.idle_pids()[0];
    kill_and_let_it_exit(pid).await;
    let a = engine.analyse(&start(), limits).await.unwrap();
    assert_eq!(a.lines.len(), 1);
    assert_ne!(engine.idle_pids()[0], pid);
}

#[tokio::test]
#[ignore = "live: needs the real Stockfish: run `make stockfish`, then `make check-live`"]
async fn s4_9_twenty_lichess_mate_puzzles_first_move_matches() {
    // tests/recorded/engine/puzzles.csv: 20 mate-in-1..3 puzzles from the Lichess puzzle
    // database (CC0). `fen` is the position after the opponent's move; `first_move` is the
    // puzzle's first solution move.
    let csv =
        std::fs::read_to_string(manifest().join("tests/recorded/engine/puzzles.csv")).unwrap();
    let engine = real(2);
    let mut checked = 0;
    let mut wrong = Vec::new();
    for row in csv.lines().skip(1) {
        let cols: Vec<&str> = row.split(',').collect();
        let (id, fen, first, mate_in) = (cols[0], cols[1], cols[2], cols[3]);
        let a = engine
            .analyse(
                &Fen(fen.into()),
                Limits {
                    depth: 20,
                    multipv: 1,
                    strength: Strength::Full,
                    nodes: None,
                },
            )
            .await
            .unwrap();
        let want = Eval::Mate(mate_in.parse().unwrap());
        if a.lines[0].pv[0] != first || a.lines[0].eval != want {
            wrong.push(format!(
                "{id}: got {:?} {}, want {want:?} {first}",
                a.lines[0].eval, a.lines[0].pv[0]
            ));
        }
        checked += 1;
    }
    assert_eq!(checked, 20);
    assert!(
        wrong.is_empty(),
        "{} of 20 differ:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

#[tokio::test]
async fn s10d_8_the_engine_reads_37_multipv_lines_of_real_recorded_output() {
    let fen = Fen("r1bq1rk1/ppp2ppp/2np1n2/2b1p3/2B1P3/2NP1N2/PPP2PPP/R1BQ1RK1 w - - 0 7".into());
    let log = tempfile::tempdir().unwrap().keep().join("in");
    let engine = fake("multipv_37", "ok", Some(&log), "-", 1);
    let limits = coach_core::movemap::map_limits(&fen, 12).unwrap();
    assert_eq!(limits.multipv, 37, "one line per legal move");
    let a = engine.analyse(&fen, limits).await.unwrap();
    assert_eq!(a.lines.len(), 37);
    assert_eq!(a.lines[0].pv[0], "c3a4");
    assert_eq!(a.lines[36].pv[0], "c4e6");
    let lines = coach_core::movemap::lines_for_map(&fen, &a);
    assert_eq!(
        lines.len(),
        37,
        "every line is a legal move of the position"
    );
    let sent = std::fs::read_to_string(format!("{}.in", log.display())).unwrap();
    assert!(sent.contains("setoption name MultiPV value 37"), "{sent}");
    assert!(sent.contains("go depth 12"), "{sent}");
}

#[tokio::test]
#[ignore = "live: needs the real Stockfish"]
async fn s10am_1_a_third_repetition_is_seen_only_when_the_moves_are_sent() {
    let engine = real(1);
    // White is a queen up and shuffles it: after seven moves Black can bring the start position
    // back a third time with h8g8
    let start = Fen("6k1/8/8/8/8/8/5PPP/3Q2K1 w - - 0 1".into());
    let moves: Vec<String> = "d1d2 g8h8 d2d1 h8g8 d1d2 g8h8 d2d1"
        .split(' ')
        .map(str::to_owned)
        .collect();
    let positions = coach_core::history::replay(&start, &moves).unwrap();
    let alone = engine
        .analyse(positions.last().unwrap(), limits(1))
        .await
        .unwrap();
    let Eval::Cp(blind) = alone.lines[0].eval else {
        panic!("a score in centipawns, got {:?}", alone.lines[0].eval);
    };
    assert!(blind < -500, "without history Black is lost, got {blind}");
    let told = engine
        .analyse_after(&start, &moves, limits(1))
        .await
        .unwrap();
    assert_eq!(told.lines[0].eval, Eval::Cp(0), "with history it is a draw");
    assert_eq!(told.lines[0].pv[0], "h8g8");
}
