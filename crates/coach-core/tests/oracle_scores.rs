//! Step 10al: what the app's engine parser reads from plain Stockfish output on 500 positions,
//! from White's side, mates included.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use coach_core::testing::oracle::engine_checks::{
    ScoreCase, app_lines, parse_scores, scores_check,
};

fn cases() -> Vec<ScoreCase> {
    parse_scores(include_str!("fixtures/oracle/scores.tsv")).unwrap()
}

#[test]
fn s10al_10_the_parser_reads_every_score_with_its_sign() {
    let cases = cases();
    let app: Vec<_> = cases.iter().map(app_lines).collect();
    let check = scores_check("app-scores", "Scores", &cases, &app);
    assert_eq!(check.total, 500);
    assert!(check.met(), "{}", check.summary());
    // both sides mate somewhere in the corpus
    let note = &check.notes[0];
    assert!(!note.contains(": 0,") && !note.ends_with(": 0"), "{note}");
}

#[test]
fn s10al_4_a_flipped_sign_fails_the_score_suite() {
    let cases = cases();
    let mut app: Vec<_> = cases.iter().map(app_lines).collect();
    // one score read from the wrong side
    let at = cases
        .iter()
        .position(|c| c.output.iter().any(|l| l.contains("score cp 1")))
        .unwrap();
    let line = &mut app[at].as_mut().unwrap()[0];
    line.eval = line.eval.flip();
    let check = scores_check("app-scores", "Scores", &cases, &app);
    assert!(!check.met(), "{}", check.result());
    assert_eq!(check.misses.len(), 1);
}
