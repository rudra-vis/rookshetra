//! Step 10a (S10a-12): the grades against real recorded Stockfish output
//! (tests/fixtures/grades/README.md). No engine runs; the recordings go through the same UCI
//! parser the adapter uses, then through `grade_game_with` like a stored game.

// Integration tests may unwrap: a panic is the failure report.
#![allow(clippy::unwrap_used)]

use coach_core::grades::{Grade, GradedMove, Rule, grade_game, grade_game_with, move_accuracy};
use coach_core::material::{LineContext, material_facts};
use coach_core::model::{Analysis, Color, Eval, Fen, MoveLabel, Ply, PlyEval};
use coach_core::uci::{Collector, parse_bestmove, parse_info};
use coach_core::winchance::GradeThresholds;
use std::fs;
use std::path::PathBuf;

fn replay(name: &str, multipv: u8) -> Analysis {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/grades")
        .join(format!("{name}.txt"));
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut collector = Collector::new(multipv);
    let mut best = None;
    for line in text.lines() {
        if let Some(info) = parse_info(line) {
            collector.push(info);
        } else if let Some(b) = parse_bestmove(line) {
            best = Some(b);
        }
    }
    collector.finish(&best.unwrap()).unwrap()
}

/// A stored row for a position, the way the analysis worker saves it: White's view, the best
/// move and the engine line from there.
fn row(ply: u32, a: &Analysis, white_to_move: bool) -> PlyEval {
    let top = &a.lines[0];
    PlyEval {
        best_uci: top.pv.first().cloned(),
        pv: top.pv.clone(),
        second_best_uci: a.lines.get(1).and_then(|l| l.pv.first().cloned()),
        depth: 16,
        ..PlyEval::bare(ply, top.eval.to_white_view(white_to_move))
    }
}

/// The runner-up's score in White's view, which Step 10b will store next to the row.
fn second(a: &Analysis, white_to_move: bool) -> Option<Eval> {
    a.lines.get(1).map(|l| l.eval.to_white_view(white_to_move))
}

fn ply(fen_before: &str, uci: &str) -> Ply {
    Ply {
        san: uci.into(),
        uci: uci.into(),
        fen_before: Fen(fen_before.into()),
        clock_ms: None,
    }
}

fn t() -> GradeThresholds {
    GradeThresholds::default()
}

/// What the move leaves to be taken, by static exchange, from the recorded line.
fn en_prise(plies: &[Ply], rows: &[PlyEval]) -> i32 {
    material_facts(&LineContext {
        fen_before: &plies[0].fen_before,
        played: &plies[0].uci,
        best_line: &rows[0].pv,
        played_rest: &rows[1].pv,
        last: None,
        plies: 8,
    })
    .en_prise
}

// Lichess puzzle 00vf5, after Black's first move: White to move plays Nb5!, a knight for a pawn
// and a lasting attack (+4.4 at depth 18, the runner-up Be3 +0.5).
const SACRIFICE: &str = "r1b1kb1r/1pqpnppp/p1n1p3/8/2BNP3/P1N5/1PP2PPP/R1BQK2R w KQkq - 1 8";

// Byrne v Fischer, New York 1956, before 17...Be6: Black gives up the queen, but the engine
// line takes it back within four plies (Qxc3 Qxc5 dxc5 Bxc3), so by our rule no material is lost.
const FISCHER: &str = "r3r1k1/pp3pbp/1qp3p1/2B5/2BP2b1/Q1n2N2/P4PPP/3R1K1R b - - 4 17";

// Lichess puzzle 002GQ: White to move, Rc1?? (the blunder), then Black's only winning move
// Ne2+, or the dud Nd5.
const PUZZLE_A: &str = "5rk1/5ppp/4p3/4N3/8/1Pn5/5PPP/5RK1 w - - 0 28";
const PUZZLE_B: &str = "5rk1/5ppp/4p3/4N3/8/1Pn5/5PPP/2R3K1 b - - 1 28";

type Recorded = (Vec<Ply>, Vec<PlyEval>, Vec<Option<Eval>>);

/// One move from a recorded before/after pair; the mover is `white` when White is to move.
fn one_move(fen: &str, uci: &str, name: &str, white: bool) -> Recorded {
    let before = replay(&format!("{name}_before"), 2);
    let after = replay(&format!("{name}_after"), 1);
    (
        vec![ply(fen, uci)],
        vec![row(0, &before, white), row(1, &after, !white)],
        vec![second(&before, white)],
    )
}

fn sacrifice_game() -> Recorded {
    one_move(SACRIFICE, "d4b5", "sacrifice", true)
}

fn fischer_game() -> Recorded {
    one_move(FISCHER, "g4e6", "fischer", false)
}

fn puzzle_game(reply: &str, after: &str) -> Recorded {
    let a = replay("puzzle_a", 1);
    let b = replay("puzzle_b", 2);
    let c = replay(after, 1);
    (
        vec![ply(PUZZLE_A, "f1c1"), ply(PUZZLE_B, reply)],
        vec![row(0, &a, true), row(1, &b, false), row(2, &c, true)],
        vec![None, second(&b, false)],
    )
}

fn only(graded: &[GradedMove], ply: u32) -> &GradedMove {
    graded.iter().find(|g| g.ply == ply).unwrap()
}

#[test]
fn s10a_12_a_knight_sacrifice_is_brilliant() {
    let (plies, rows, seconds) = sacrifice_game();
    // after Nb5 the pawn on a6 can take the knight and the knight takes back: 2 is left to take
    assert!(en_prise(&plies, &rows) >= 2, "line {:?}", rows[1].pv);
    let graded = grade_game_with(&rows, &plies, Color::White, &seconds, &t());
    assert_eq!(graded.len(), 1);
    assert_eq!(graded[0].color, Color::White);
    assert_eq!(graded[0].grade, Grade::Brilliant);
    assert_eq!(graded[0].rule, Rule::Brilliant);
    assert_eq!(graded[0].label, None);
    // a drop of 2 or less is at least this accurate
    assert!(
        graded[0].accuracy >= move_accuracy(2.0),
        "{}",
        graded[0].accuracy
    );
}

#[test]
fn s10a_10_the_same_game_without_a_runner_up_is_only_best() {
    let (plies, rows, _) = sacrifice_game();
    let graded = grade_game(&rows, &plies, Color::White, &t());
    assert_eq!(graded[0].grade, Grade::Best);
}

#[test]
fn s10x_8_fischers_queen_sacrifice_is_brilliant_now() {
    // Byrne v Fischer 1956, 17...Be6: the best move by far, and it leaves the queen to be taken
    // for a bishop at once. The old rule, which looked 4 plies down the line and saw the queen
    // come back, called it Great; the new one asks what stands en prise right after the move
    let (plies, rows, seconds) = fischer_game();
    assert!(en_prise(&plies, &rows) >= 2);
    let graded = grade_game_with(&rows, &plies, Color::Black, &seconds, &t());
    assert_eq!(graded[0].color, Color::Black);
    assert_eq!(graded[0].grade, Grade::Brilliant);
    // with no runner-up on file nobody can tell: Best
    let plain = grade_game(&rows, &plies, Color::Black, &t());
    assert_eq!(plain[0].grade, Grade::Best);
}

#[test]
fn s10a_12_the_only_move_is_great_and_the_blunder_before_it_is_a_blunder() {
    let (plies, rows, seconds) = puzzle_game("c3e2", "puzzle_c_best");
    let graded = grade_game_with(&rows, &plies, Color::White, &seconds, &t());
    assert_eq!(only(&graded, 0).grade, Grade::Blunder);
    assert_eq!(only(&graded, 0).label, Some(MoveLabel::Blunder));
    assert_eq!(only(&graded, 1).grade, Grade::Great);
    assert_eq!(only(&graded, 1).rule, Rule::Great);
    assert_eq!(only(&graded, 1).color, Color::Black);
    // with no runner-up on file, the same reply is just Best
    let plain = grade_game(&rows, &plies, Color::White, &t());
    assert_eq!(only(&plain, 1).grade, Grade::Best);
}

#[test]
fn s10a_12_an_unpunished_blunder_is_a_miss() {
    let (plies, rows, seconds) = puzzle_game("c3d5", "puzzle_d_dud");
    let graded = grade_game_with(&rows, &plies, Color::White, &seconds, &t());
    assert_eq!(only(&graded, 0).grade, Grade::Blunder);
    let reply = only(&graded, 1);
    assert_eq!(reply.grade, Grade::Miss);
    assert_eq!(reply.rule, Rule::MissGift);
    // the label underneath is kept, and it is what puzzles read
    assert!(reply.label.is_some());
    assert!(reply.drop >= only(&graded, 0).drop / 2.0);
}

// ---- Step 10x: game 200 (7thrank_rk vs rooky_rk), the game chess.com graded next to the app.
// Recorded with vendor/stockfish at depth 16, MultiPV 2, one thread (fixtures/grades/README.md).

/// One move of game 200 from two recorded positions: the one it is played from and the one it
/// leads to. `white` says who moves; `after_lines` is how many lines the second recording has.
fn game200(
    fen: &str,
    uci: &str,
    before: u32,
    after: u32,
    white: bool,
    after_lines: u8,
) -> Recorded {
    let b = replay(&format!("game200_pos{before}"), 2);
    let a = replay(&format!("game200_pos{after}"), after_lines);
    (
        vec![ply(fen, uci)],
        vec![row(0, &b, white), row(1, &a, !white)],
        vec![second(&b, white)],
    )
}

fn grade_game200(game: &Recorded, first: Color) -> GradedMove {
    let (plies, rows, seconds) = game;
    grade_game_with(rows, plies, first, seconds, &t())[0]
}

const G200_P42: &str = "N7/5pQ1/1p2p1p1/p2pP3/3P4/5kP1/PP2NP1P/R3K2R w KQ - 5 22";
const G200_P50: &str = "N7/8/6p1/p2QPk2/1p1P1N2/6P1/PP3P1P/R3K2R w KQ - 1 26";
const G200_P51: &str = "N7/8/6p1/p2QPk2/1p1P1N2/6P1/PP3P1P/R4RK1 b - - 2 26";
const G200_P68: &str = "N3Q3/R7/5k2/3Q4/1p1P4/8/1P3P1P/4R1K1 w - - 1 35";
const G200_P72: &str = "N3Q3/8/2Q5/R7/1p1P1k2/8/1P3P1P/4R1K1 w - - 5 37";

#[test]
fn s10x_14_22_nf4_turns_a_mate_in_3_into_a_much_longer_one_and_is_a_miss() {
    // chess.com calls it a Miss too. The engine had Qf6 (mate in 3); after Nf4 Black is mated
    // only in 8 more moves
    let g = game200(G200_P42, "e2f4", 42, 43, true, 2);
    let m = grade_game200(&g, Color::White);
    assert_eq!((m.grade, m.rule), (Grade::Miss, Rule::MissMate));
}

#[test]
fn s10x_14_35_qdc6_and_37_qf8_each_miss_a_mate_in_one() {
    let g = game200(G200_P68, "d5c6", 68, 69, true, 2);
    let m = grade_game200(&g, Color::White);
    assert_eq!(
        (m.grade, m.rule),
        (Grade::Miss, Rule::MissMate),
        "35. Qdc6+"
    );
    let g = game200(G200_P72, "e8f8", 72, 73, true, 1);
    let m = grade_game200(&g, Color::White);
    assert_eq!((m.grade, m.rule), (Grade::Miss, Rule::MissMate), "37. Qf8+");
}

#[test]
fn s10x_14_castling_one_move_slower_than_the_mate_is_excellent_not_best() {
    // the mate in 3 stays a mate, in 4: one slower
    let g = game200(G200_P50, "e1g1", 50, 51, true, 2);
    let m = grade_game200(&g, Color::White);
    assert_eq!((m.grade, m.rule), (Grade::Excellent, Rule::ExcellentMate));
}

#[test]
fn s10x_14_the_side_being_mated_who_holds_out_as_long_as_the_best_defence_is_best() {
    // 26...g5 is not the engine's first choice (b3), but White still mates in 3 either way
    let g = game200(G200_P51, "g6g5", 51, 52, false, 2);
    let m = grade_game200(&g, Color::Black);
    assert_eq!((m.grade, m.rule), (Grade::Best, Rule::BestDefence));
}
