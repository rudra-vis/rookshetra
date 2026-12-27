//! Step 4: `coach analyse-fen`. Most tests point `stockfish_path` at a tiny script that runs the
//! scripted fake UCI program with a recording, so no real Stockfish is needed.

// Integration tests may unwrap: a panic is the failure report.
#![allow(clippy::unwrap_used)]

use assert_cmd::Command;
use predicates::prelude::*;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

fn coach() -> Command {
    Command::cargo_bin("coach").unwrap()
}

fn manifest() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// A config whose stockfish_path replays one of the recordings in coach-core's fixtures.
fn fake_config(dir: &Path, recording: &str) -> PathBuf {
    let fake = manifest().join("../coach-adapters/tests/fake_uci.sh");
    let rec = manifest().join(format!("../coach-core/tests/fixtures/uci/{recording}.txt"));
    let sf = dir.join("stockfish");
    std::fs::write(&sf, format!("#!/bin/sh\nexec sh {fake:?} {rec:?} ok - -\n")).unwrap();
    std::fs::set_permissions(&sf, std::fs::Permissions::from_mode(0o755)).unwrap();
    let cfg = dir.join("coach.toml");
    std::fs::write(&cfg, format!("stockfish_path = {sf:?}\n")).unwrap();
    cfg
}

const START: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

#[test]
fn s4_10_prints_eval_best_move_and_line() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = fake_config(dir.path(), "mate_in_3");
    coach()
        .args(["analyse-fen", START, "--depth", "14", "--config"])
        .arg(&cfg)
        .assert()
        .success()
        .stdout(predicate::str::contains("eval: Mate(3) = mate in 3"))
        .stdout(predicate::str::contains("best move: e7f7"))
        .stdout(predicate::str::contains("line: e7f7 d8d4 f7g7 g8h8 g7h7"));
}

#[test]
fn s4_10_multipv_prints_the_runner_up() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = fake_config(dir.path(), "multipv");
    coach()
        .args(["analyse-fen", START, "--multipv", "2", "--config"])
        .arg(&cfg)
        .assert()
        .success()
        .stdout(predicate::str::contains("best move: f1b5"))
        .stdout(predicate::str::contains("also 2: eval Cp(31)"));
}

#[test]
fn s4_11_stockfish_path_comes_from_the_config_file() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = dir.path().join("coach.toml");
    std::fs::write(&cfg, "stockfish_path = \"/nonexistent/sf\"\n").unwrap();
    coach()
        .args(["analyse-fen", START, "--config"])
        .arg(&cfg)
        .assert()
        .failure()
        .stderr(predicate::str::contains("/nonexistent/sf"))
        .stderr(predicate::str::contains("make stockfish"));
}

#[test]
fn s4_11_the_default_path_is_vendor_stockfish() {
    // no config file in an empty directory: the default `vendor/stockfish` is relative to it
    let dir = tempfile::tempdir().unwrap();
    coach()
        .current_dir(dir.path())
        .args(["analyse-fen", START])
        .assert()
        .failure()
        .stderr(predicate::str::contains("vendor/stockfish"));
}

#[test]
fn s4_12_a_bad_fen_is_a_clear_error() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = fake_config(dir.path(), "normal");
    coach()
        .args(["analyse-fen", "not a fen", "--config"])
        .arg(&cfg)
        .assert()
        .failure()
        .stderr(predicate::str::contains("not a valid FEN"));
}

#[test]
fn s4_10_zero_depth_or_multipv_is_refused() {
    for flag in ["--depth", "--multipv"] {
        coach()
            .args(["analyse-fen", START, flag, "0"])
            .assert()
            .failure()
            .stderr(predicate::str::contains("at least 1"));
    }
}

#[test]
fn s4_10_a_broken_config_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = dir.path().join("coach.toml");
    std::fs::write(&cfg, "nope = 1\n").unwrap();
    coach()
        .args(["analyse-fen", START, "--config"])
        .arg(&cfg)
        .assert()
        .failure()
        .stderr(predicate::str::contains("cannot use config"));
}

#[test]
#[ignore = "live: needs the real Stockfish: run `make stockfish`, then `make check-live`"]
fn s4_10_real_engine_depth_18_in_under_two_seconds() {
    // run from the repository root so the default `vendor/stockfish` resolves
    let root = manifest().join("../..");
    let started = std::time::Instant::now();
    coach()
        .current_dir(&root)
        .args([
            "analyse-fen",
            "6k1/Qpq2ppp/2p5/3n4/2rN4/4P1P1/P4PBP/3b2K1 w - - 0 22",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("eval: Mate(2)"))
        .stdout(predicate::str::contains("best move: a7a8"));
    let took = started.elapsed();
    assert!(took.as_secs_f64() < 2.0, "took {took:?}");
}
