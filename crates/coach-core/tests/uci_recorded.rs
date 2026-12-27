//! Step 4: the UCI parser against real recorded Stockfish output (tests/fixtures/uci/README.md).

// Integration tests may unwrap: a panic is the failure report.
#![allow(clippy::unwrap_used)]

use coach_core::model::{Analysis, Eval};
use coach_core::uci::{BestMove, Bound, Collector, parse_bestmove, parse_info};
use std::fs;
use std::path::PathBuf;

fn recording(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/uci")
        .join(format!("{name}.txt"));
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Feeds every line of a recording through the parser the way the adapter does.
fn replay(name: &str, multipv: u8) -> (Analysis, BestMove) {
    let text = recording(name);
    let mut collector = Collector::new(multipv);
    let mut best = None;
    for line in text.lines() {
        if let Some(info) = parse_info(line) {
            collector.push(info);
        } else if let Some(b) = parse_bestmove(line) {
            best = Some(b);
        }
    }
    let best = best.unwrap_or_else(|| panic!("{name}: recording ends with bestmove"));
    (collector.finish(&best).unwrap(), best)
}

#[test]
fn s4_2_normal_position() {
    let (a, best) = replay("normal", 1);
    assert_eq!(best, BestMove(Some("e2e4".into())));
    assert_eq!(a.lines.len(), 1);
    assert_eq!(a.lines[0].eval, Eval::Cp(31));
    assert_eq!(a.lines[0].pv[0], "e2e4");
}

#[test]
fn s4_2_mate_in_3() {
    let (a, best) = replay("mate_in_3", 1);
    assert_eq!(best, BestMove(Some("e7f7".into())));
    assert_eq!(a.lines[0].eval, Eval::Mate(3));
    assert_eq!(a.lines[0].pv.len(), 5);
}

#[test]
fn s4_2_being_mated() {
    let (a, best) = replay("being_mated", 1);
    assert_eq!(best, BestMove(Some("c7b8".into())));
    assert_eq!(a.lines[0].eval, Eval::Mate(-1));
    assert!(
        a.lines[0].eval < Eval::Cp(-10_000),
        "mated sorts below any centipawn score"
    );
}

#[test]
fn s4_2_lowerbound_recording_never_reports_a_bound_as_the_score() {
    let text = recording("lowerbound");
    let bounds: Vec<_> = text
        .lines()
        .filter_map(parse_info)
        .filter(|i| i.bound == Bound::Lower)
        .collect();
    assert!(
        !bounds.is_empty(),
        "the recording really contains a lowerbound line"
    );
    let (a, _) = replay("lowerbound", 1);
    assert!(
        text.lines()
            .filter_map(parse_info)
            .any(|i| i.bound == Bound::Exact && i.eval == a.lines[0].eval),
        "the reported score is an exact line"
    );
}

#[test]
fn s4_2_upperbound_at_the_end_does_not_replace_the_last_exact_score() {
    let (a, _) = replay("bounds", 1);
    assert_eq!(
        a.lines[0].eval,
        Eval::Cp(-235),
        "exact depth-23 line wins over the depth-24 upperbound"
    );
}

#[test]
fn s4_2_multipv_gives_two_lines_best_first() {
    let (a, best) = replay("multipv", 2);
    assert_eq!(a.lines.len(), 2);
    assert_eq!(a.lines[0].eval, Eval::Cp(35));
    assert_eq!(a.lines[1].eval, Eval::Cp(31));
    assert_eq!(best, BestMove(Some("f1b5".into())));
    assert_eq!(a.lines[0].pv[0], "f1b5");
    assert_eq!(a.lines[1].pv[0], "d2d4");
}

#[test]
fn s4_2_bestmove_none_in_checkmate() {
    let (a, best) = replay("checkmate", 1);
    assert_eq!(best, BestMove(None));
    assert_eq!(a.lines.len(), 1);
    assert_eq!(a.lines[0].eval, Eval::Mate(0));
    assert!(a.lines[0].pv.is_empty());
}

#[test]
fn s4_3_scores_are_from_the_side_to_move() {
    // After 1. e4 it is Black's turn and Stockfish says -30 cp: White is better, so a
    // positive number would be wrong. The parser must not flip or hide this sign.
    let (a, _) = replay("black_to_move", 1);
    assert_eq!(a.lines[0].eval, Eval::Cp(-30));
}

#[test]
fn s10d_8_multipv_37_gives_one_line_per_legal_move_best_first() {
    let (a, best) = replay("multipv_37", 37);
    assert_eq!(
        a.lines.len(),
        37,
        "every one of the 37 legal moves has a line"
    );
    assert_eq!(best, BestMove(Some("c3a4".into())));
    let firsts: std::collections::HashSet<_> = a.lines.iter().map(|l| l.pv[0].clone()).collect();
    assert_eq!(firsts.len(), 37, "no move appears twice");
    let fen = coach_core::model::Fen(
        "r1bq1rk1/ppp2ppp/2np1n2/2b1p3/2B1P3/2NP1N2/PPP2PPP/R1BQ1RK1 w - - 0 7".into(),
    );
    let legal = fen.legal_ucis();
    assert!(
        a.lines.iter().all(|l| legal.contains(&l.pv[0])),
        "every line is a legal move"
    );
    assert!(
        a.lines.windows(2).all(|w| w[0].eval >= w[1].eval),
        "lines are best first"
    );
    assert_eq!(a.lines[0].eval, Eval::Cp(19));
    assert_eq!(a.lines[36].eval, Eval::Cp(-758), "the worst line is Bxe6");
    assert_eq!(a.lines[36].pv[0], "c4e6");
}
