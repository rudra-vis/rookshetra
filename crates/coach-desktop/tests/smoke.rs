//! Step 7: `coach-desktop --smoke-test` and the code behind it.
// Integration tests may unwrap: a panic is the failure report.
#![allow(clippy::unwrap_used)]

use assert_cmd::Command;
use coach_core::error::EngineError;
use coach_core::fakes::{FakeEngine, FakeStore};
use coach_core::model::{Analysis, EngineLine, Eval, Fen, LOCAL_USER, Limits, UserId};
use coach_core::pgn::parse_games;
use coach_core::ports::{Engine, Store};
use coach_desktop::smoke::{BUNDLED_PGN, SmokeReport, run};
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

/// The positions before each of the first `n` plies of the bundled game.
fn fens(n: usize) -> Vec<Fen> {
    let game = parse_games(BUNDLED_PGN)
        .into_iter()
        .next()
        .unwrap()
        .unwrap();
    game.plies
        .iter()
        .take(n)
        .map(|p| p.fen_before.clone())
        .collect()
}

fn scripted(n: usize) -> FakeEngine {
    fens(n)
        .into_iter()
        .fold(FakeEngine::default(), |engine, fen| {
            engine.with(
                fen,
                vec![EngineLine {
                    eval: Eval::Cp(25),
                    pv: vec!["e2e4".into(), "e7e5".into()],
                }],
            )
        })
}

#[tokio::test]
async fn s7_21_the_smoke_run_saves_the_game_and_the_first_four_evals() {
    let store = FakeStore::default();
    let report = run(&store, &scripted(4), 4, 8).await;
    assert_eq!(
        report,
        SmokeReport {
            ok: true,
            games_saved: 1,
            plies_analysed: 4,
            first_best_move: "e2e4".into(),
            error: None,
        }
    );
    let user = UserId(LOCAL_USER.into());
    let id = store.game_ids(&user).await.unwrap()[0];
    let evals = store.ply_evals(id).await.unwrap();
    assert_eq!(evals.len(), 4);
    assert_eq!(evals[0].best_uci.as_deref(), Some("e2e4"));
    assert_eq!(evals[0].depth, 8);
    // the second position has Black to move, and the stored eval is from White's view
    assert_eq!(evals[0].eval, Eval::Cp(25));
    assert_eq!(evals[1].eval, Eval::Cp(-25));
}

#[tokio::test]
async fn s7_21_a_missing_engine_answer_is_a_failed_report_with_the_reason() {
    let store = FakeStore::default();
    let report = run(&store, &FakeEngine::default(), 4, 8).await;
    assert!(!report.ok);
    assert_eq!((report.games_saved, report.plies_analysed), (0, 0));
    assert!(report.error.unwrap().starts_with("the engine failed: "));
}

struct NoLines;

impl Engine for NoLines {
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

#[tokio::test]
async fn s7_21_an_engine_without_lines_is_a_failed_report() {
    let report = run(&FakeStore::default(), &NoLines, 4, 8).await;
    assert_eq!(report.error.as_deref(), Some("the engine gave no line"));
}

#[tokio::test]
async fn s7_21_running_twice_on_one_store_saves_the_game_once() {
    let store = FakeStore::default();
    let first = run(&store, &scripted(4), 4, 8).await;
    let second = run(&store, &scripted(4), 4, 8).await;
    assert_eq!((first.games_saved, second.games_saved), (1, 0));
}

#[tokio::test]
async fn s7_21_zero_plies_is_a_failed_report_not_a_panic() {
    let report = run(&FakeStore::default(), &scripted(4), 0, 8).await;
    assert!(!report.ok);
}

#[test]
fn s7_21_the_report_is_one_line_of_json_with_ok() {
    let ok = SmokeReport {
        ok: true,
        games_saved: 1,
        plies_analysed: 4,
        first_best_move: "e2e4".into(),
        error: None,
    };
    assert_eq!(
        serde_json::to_string(&ok).unwrap(),
        r#"{"ok":true,"games_saved":1,"plies_analysed":4,"first_best_move":"e2e4","error":null}"#
    );
    assert!(
        serde_json::to_string(&SmokeReport::failed("x"))
            .unwrap()
            .contains(r#""ok":false"#)
    );
}

/// A stand-in `stockfish` made of the fake UCI script: it answers every position with e2e4.
fn fake_engine_program(dir: &std::path::Path) -> PathBuf {
    let fake =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../coach-adapters/tests/fake_uci.sh");
    let answers: String = fens(4)
        .iter()
        .map(|f| {
            format!(
                "{}\tinfo depth 8 score cp 25 pv e2e4 e7e5;bestmove e2e4\n",
                f.0
            )
        })
        .collect();
    let map = dir.join("answers.tsv");
    std::fs::write(&map, answers).unwrap();
    let program = dir.join("stockfish");
    std::fs::write(
        &program,
        format!(
            "#!/bin/sh\nexec sh {fake:?} 'map:{}' ok - -\n",
            map.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    program
}

#[test]
fn s7_21_the_binary_prints_ok_json_and_exits_zero_with_a_scripted_engine() {
    let dir = tempfile::tempdir().unwrap();
    let program = fake_engine_program(dir.path());
    let out = Command::cargo_bin("coach-desktop")
        .unwrap()
        .arg("--smoke-test")
        .env("COACH_STOCKFISH", &program)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json["ok"], true);
    assert_eq!(json["plies_analysed"], 4);
    assert_eq!(json["first_best_move"], "e2e4");
}

#[test]
fn s7_21_the_binary_exits_non_zero_with_a_reason_when_the_engine_is_missing() {
    let out = Command::cargo_bin("coach-desktop")
        .unwrap()
        .arg("--smoke-test")
        .env("COACH_STOCKFISH", "/nonexistent/stockfish")
        .output()
        .unwrap();
    assert!(!out.status.success());
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json["ok"], false);
    assert!(json["error"].as_str().unwrap().contains("engine"), "{json}");
}

#[test]
#[ignore = "live: needs the real Stockfish: run `make stockfish`, then `make check-live`"]
fn s7_21_live_the_binary_runs_the_smoke_test_with_the_real_engine() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = Command::cargo_bin("coach-desktop")
        .unwrap()
        .current_dir(&root)
        .arg("--smoke-test")
        .env_remove("COACH_STOCKFISH")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json["ok"], true);
    assert_eq!(json["plies_analysed"], 4);
}

#[tokio::test]
async fn s9_7_first_run_creates_the_folder_and_says_whether_the_engine_starts() {
    use coach_adapters::stockfish::StockfishConfig;
    use coach_desktop::state::AppState;
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("fresh/data"); // does not exist yet
    let state = AppState::open(data.clone()).await.unwrap();
    assert!(
        data.join("coach.db").exists(),
        "the first run creates the folder and database"
    );

    // a working engine: no problem, and the version is the crate's
    let program = fake_engine_program(dir.path());
    let working = AppState::open(dir.path().join("a"))
        .await
        .unwrap()
        .with_engine(StockfishConfig::new(&program));
    let info = working.app_info().await;
    assert!(info.engine_found);
    assert_eq!(info.engine_problem, None, "{info:?}");
    assert_eq!(info.version, env!("CARGO_PKG_VERSION"));
    // Step 10bo: only a release says which commit it is; a test build would be compiled again after every commit
    assert!(!cfg!(debug_assertions) || info.build.is_none(), "{info:?}");

    // missing: a sentence that says what to do
    let missing = state.with_engine(StockfishConfig::new(dir.path().join("nope/stockfish")));
    let info = missing.app_info().await;
    assert!(!info.engine_found);
    let problem = info.engine_problem.unwrap();
    assert!(
        problem.contains("not found") && problem.contains("Reinstall"),
        "{problem}"
    );

    // there but not an engine: a program that exits at once
    let dud = dir.path().join("dud");
    std::fs::write(&dud, "#!/bin/sh\nexit 1\n").unwrap();
    std::fs::set_permissions(&dud, std::fs::Permissions::from_mode(0o755)).unwrap();
    let broken = AppState::open(dir.path().join("b"))
        .await
        .unwrap()
        .with_engine(StockfishConfig::new(&dud));
    let info = broken.app_info().await;
    assert!(info.engine_found);
    assert!(info.engine_problem.unwrap().contains("did not start"));
}
