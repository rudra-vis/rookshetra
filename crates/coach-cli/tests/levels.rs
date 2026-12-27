//! Step 10aj: `coach levels` prints the levels a new game can have.

// Integration tests may unwrap: a panic is the failure report.
#![allow(clippy::unwrap_used)]

use assert_cmd::Command;
use predicates::prelude::*;

#[test]
fn s10aj_22_coach_levels_prints_easy_mid_best_and_stockfishs_eight() {
    let out = Command::cargo_bin("coach")
        .unwrap()
        .arg("levels")
        .assert()
        .success()
        .stdout(predicate::str::contains("Stockfish 1320"))
        .get_output()
        .stdout
        .clone();
    let text = String::from_utf8(out).unwrap();
    let names: Vec<&str> = text
        .lines()
        .skip(1)
        .map(|l| l[7..].split("  ").next().unwrap().trim())
        .collect();
    assert_eq!(&names[..3], ["Easy", "Mid", "Best"], "{text}");
    assert_eq!(names.len(), 11, "{text}");
    assert!(
        names[3..].iter().all(|n| n.starts_with("Stockfish ")),
        "{text}"
    );
}
