// Integration tests may unwrap: a panic is the failure report.
#![allow(clippy::unwrap_used)]

use assert_cmd::Command;
use predicates::prelude::*;
use std::os::unix::fs::PermissionsExt;

fn coach() -> Command {
    Command::cargo_bin("coach").unwrap()
}

#[test]
fn s0_8_version_prints_the_version() {
    coach()
        .arg("--version")
        .assert()
        .success()
        .stdout(predicate::str::contains(env!("CARGO_PKG_VERSION")));
}

fn write_config(dir: &std::path::Path, stockfish: &std::path::Path) -> std::path::PathBuf {
    let cfg = dir.join("coach.toml");
    std::fs::write(
        &cfg,
        format!(
            "data_dir = {:?}\nstockfish_path = {:?}\n",
            dir.join("data"),
            stockfish
        ),
    )
    .unwrap();
    cfg
}

#[test]
fn s0_10_doctor_in_a_temp_dir_all_ok() {
    let dir = tempfile::tempdir().unwrap();
    let sf = dir.path().join("stockfish");
    std::fs::write(&sf, "#!/bin/sh\n").unwrap();
    std::fs::set_permissions(&sf, std::fs::Permissions::from_mode(0o755)).unwrap();
    let cfg = write_config(dir.path(), &sf);
    coach()
        .args(["doctor", "--config"])
        .arg(&cfg)
        .assert()
        .success()
        .stdout(predicate::str::contains("OK   stockfish"))
        .stdout(predicate::str::contains("FAIL").not());
}

#[test]
fn s0_10_doctor_in_a_temp_dir_missing_stockfish_fails_with_fix() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = write_config(dir.path(), &dir.path().join("absent"));
    coach()
        .args(["doctor", "--config"])
        .arg(&cfg)
        .assert()
        .failure()
        .stdout(predicate::str::contains("FAIL stockfish"))
        .stdout(predicate::str::contains("make stockfish"));
}

#[test]
fn s0_11_rust_log_debug_shows_debug_lines_and_default_does_not() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = write_config(dir.path(), &dir.path().join("absent"));
    let quiet = coach()
        .args(["doctor", "--config"])
        .arg(&cfg)
        .env_remove("RUST_LOG")
        .output()
        .unwrap();
    assert!(!String::from_utf8_lossy(&quiet.stderr).contains("checking paths"));
    let loud = coach()
        .args(["doctor", "--config"])
        .arg(&cfg)
        .env("RUST_LOG", "debug")
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&loud.stderr).contains("checking paths"));
}

#[test]
fn s0_11_logs_never_contain_the_contact_email() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = dir.path().join("coach.toml");
    std::fs::write(&cfg, "contact_email = \"secret.person@example.com\"\n").unwrap();
    let out = coach()
        .args(["doctor", "--config"])
        .arg(&cfg)
        .env("RUST_LOG", "trace")
        .output()
        .unwrap();
    let all = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(!all.contains("secret.person"), "{all}");
}

#[test]
fn s0_9_doctor_survives_a_closed_stdout_pipe() {
    let dir = tempfile::tempdir().unwrap();
    let cfg = write_config(dir.path(), &dir.path().join("absent"));
    // Run through a shell so the pipe is closed by `true` before doctor writes.
    let bin = assert_cmd::cargo::cargo_bin("coach");
    let out = std::process::Command::new("sh")
        .arg("-c")
        .arg(format!("{:?} doctor --config {:?} | true", bin, cfg))
        .output()
        .unwrap();
    assert!(
        !String::from_utf8_lossy(&out.stderr).contains("panicked"),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn fixture(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../coach-core/tests/fixtures")
        .join(name)
}

#[test]
fn s1_16_parse_prints_one_line_for_a_lichess_fixture() {
    coach()
        .arg("parse")
        .arg(fixture("lichess_1.pgn"))
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "#1 lichess:rkGame01  DrNykterstein (3177) vs Dark-Rook_rk (2848)  1-0  91 plies  180+0",
        ))
        .stdout(predicate::str::contains("1 parsed, 0 skipped"));
}

#[test]
fn s1_16_parse_reports_skip_reasons() {
    coach()
        .arg("parse")
        .arg(fixture("lichess_chess960.pgn"))
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "#1 skipped: variant \"Chess960\" is not supported",
        ));
    coach()
        .arg("parse")
        .arg(fixture("chesscom_short_abandoned.pgn"))
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "#1 skipped: only 4 plies (need at least 10)",
        ));
}

#[test]
fn s1_16_parse_fails_clearly_on_a_missing_file_and_an_empty_one() {
    coach()
        .args(["parse", "/nonexistent/x.pgn"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("cannot read /nonexistent/x.pgn"));
    let dir = tempfile::tempdir().unwrap();
    let empty = dir.path().join("empty.pgn");
    std::fs::write(&empty, "").unwrap();
    coach()
        .arg("parse")
        .arg(&empty)
        .assert()
        .failure()
        .stderr(predicate::str::contains("no games found"));
}

// ---------- Step 10w: coach import --file ----------

fn study_fixture(name: &str) -> String {
    let p = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../coach-core/tests/fixtures")
        .join(name);
    std::fs::read_to_string(p).unwrap()
}

#[test]
fn s10w_8_import_file_saves_study_games_reports_them_and_leaves_my_games_alone() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("study.pgn");
    let broken = study_fixture("chesscom_1.pgn").replacen("1. e4", "1. Qd4", 1);
    std::fs::write(
        &file,
        format!(
            "{}\n\n{broken}\n\n{}",
            study_fixture("lichess_1.pgn"),
            study_fixture("lichess_2.pgn")
        ),
    )
    .unwrap();
    let db = dir.path().join("coach.db");
    let run = || {
        let mut c = coach();
        c.args(["import", "--file"]).arg(&file).arg("--db").arg(&db);
        c
    };
    run()
        .assert()
        .success()
        .stderr(predicate::str::contains("2 added"))
        .stderr(predicate::str::contains("1 could not be read (game 2:"));
    run()
        .assert()
        .success()
        .stderr(predicate::str::contains("2 already there"));
    coach()
        .args(["games", "--db"])
        .arg(&db)
        .assert()
        .success()
        .stdout(predicate::str::contains("no games yet"));
}

#[test]
fn s10w_8_import_file_says_what_is_wrong_with_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("coach.db");
    coach()
        .args(["import", "--file"])
        .arg(dir.path().join("missing.pgn"))
        .arg("--db")
        .arg(&db)
        .assert()
        .failure()
        .stderr(predicate::str::contains("cannot read"));
    let empty = dir.path().join("empty.pgn");
    std::fs::write(&empty, " \n").unwrap();
    coach()
        .args(["import", "--file"])
        .arg(&empty)
        .arg("--db")
        .arg(&db)
        .assert()
        .failure()
        .stderr(predicate::str::contains("no games found"));
    // a site and a file in one command is a mistake, not a guess
    coach()
        .args(["import", "--lichess", "x", "--file"])
        .arg(&empty)
        .assert()
        .failure();
}
