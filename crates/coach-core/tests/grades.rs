//! Steps 10a and 10x: properties of the move grades, on the real fixture games with made-up evals
//! and on made-up inputs.

// Integration tests may unwrap: a panic is the failure report.
#![allow(clippy::unwrap_used)]

use coach_core::grades::{
    Grade, GradeInput, MateFacts, Previous, accuracies, grade_counts, grade_game,
    grade_move_with_rule, move_accuracy,
};
use coach_core::labels::{judge_rows, mover};
use coach_core::material::MaterialFacts;
use coach_core::model::{Color, Eval, PlyEval};
use coach_core::pgn::parse_games;
use coach_core::winchance::GradeThresholds;
use proptest::prelude::*;
use std::fs;
use std::path::PathBuf;

/// How many random cases every property below runs.
const CASES: u32 = 300;

const NAMES: &[&str] = &[
    "lichess_1",
    "lichess_2",
    "lichess_3",
    "lichess_4",
    "lichess_5",
    "chesscom_1",
    "chesscom_2",
    "chesscom_3",
    "chesscom_4",
    "chesscom_5",
];

fn game(name: &str) -> coach_core::model::Game {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let text = fs::read_to_string(dir.join(format!("{name}.pgn"))).unwrap();
    parse_games(&text).remove(0).unwrap()
}

/// A tiny deterministic random source, so a failing case can be replayed from its seed.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 33
    }
}

/// Engine rows for a fixture game with random scores, a mate now and then. About one move in
/// three is marked as the engine's own choice, so the "engine's move is never worse than Best"
/// rule gets exercised too. The rows carry no lines, so no material is counted.
fn made_up_rows(name: &str, seed: u64) -> (coach_core::model::Game, Vec<PlyEval>) {
    let g = game(name);
    let mut rng = Lcg(seed);
    let mut cp = 0i32;
    let mut rows = Vec::new();
    for i in 0..=g.plies.len() {
        // a random walk with the odd big jump
        let step = i32::try_from(rng.next() % 200).unwrap() - 100;
        let jump = if rng.next().is_multiple_of(7) { 600 } else { 0 };
        cp = (cp
            + step
            + if rng.next().is_multiple_of(2) {
                jump
            } else {
                -jump
            })
        .clamp(-1500, 1500);
        let eval = if rng.next().is_multiple_of(11) {
            Eval::Mate(i8::try_from(rng.next() % 9).unwrap() - 4)
        } else {
            Eval::Cp(cp)
        };
        let mut row = PlyEval::bare(u32::try_from(i).unwrap(), eval);
        if let Some(ply) = g.plies.get(i)
            && rng.next().is_multiple_of(3)
        {
            row.best_uci = Some(ply.uci.clone());
        }
        rows.push(row);
    }
    (g, rows)
}

fn first_color(g: &coach_core::model::Game) -> Color {
    if g.plies[0].fen_before.white_to_move() {
        Color::White
    } else {
        Color::Black
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(CASES))]

    /// S10x-1, S10x-2, S10x-3: on every fixture game, every ply of both sides gets exactly one
    /// grade, the puzzle labels underneath are the ones `judge_rows` gives, the engine's own move
    /// is never worse than Best, and the rule behind each grade agrees with it.
    #[test]
    fn s10x_1_every_ply_gets_one_grade_and_the_engines_move_is_never_marked(
        which in 0..NAMES.len(),
        seed in any::<u64>(),
    ) {
        let (g, rows) = made_up_rows(NAMES[which], seed);
        let first = first_color(&g);
        let t = GradeThresholds::default();
        let graded = grade_game(&rows, &g.plies, first, &t);
        prop_assert_eq!(graded.len(), g.plies.len());
        for (i, gm) in graded.iter().enumerate() {
            prop_assert_eq!(gm.ply as usize, i);
            prop_assert_eq!(gm.color, mover(first, gm.ply));
            prop_assert_eq!(gm.rule.grade(), gm.grade);
            prop_assert!((0.0..=100.0).contains(&gm.accuracy));
            let top = rows[i].best_uci.as_deref() == Some(g.plies[i].uci.as_str());
            if top {
                prop_assert!(
                    matches!(gm.grade, Grade::Best | Grade::Book),
                    "ply {}: the engine's own move graded {:?}", i, gm.grade
                );
                prop_assert!(gm.drop == 0.0);
            }
        }
        for color in [Color::White, Color::Black] {
            // the puzzle labels are untouched by the grade rules
            for j in judge_rows(&rows, &g.plies, first, Some(color), &t.labels) {
                let gm = graded.iter().find(|m| m.ply == j.ply).unwrap();
                prop_assert_eq!(gm.label, j.label);
            }
            // the counts add up to the moves that side played
            let played = graded.iter().filter(|m| m.color == color).count();
            let counted: u32 = grade_counts(&graded, color).iter().sum();
            prop_assert_eq!(counted as usize, played);
        }
        // no second-best evals are stored: no Great or Brilliant
        prop_assert!(graded.iter().all(|m| m.grade != Grade::Great && m.grade != Grade::Brilliant));
        let acc = accuracies(&graded);
        for a in [acc.white, acc.black].into_iter().flatten() {
            prop_assert!((0.0..=100.0).contains(&a));
        }
    }

    /// S10x-11: with no mate, no material and no opponent slip, a bigger loss never grades better.
    #[test]
    fn s10x_11_a_bigger_loss_never_grades_better(
        before in 0.0f64..=100.0,
        drop_a in -5.0f64..60.0,
        drop_b in -5.0f64..60.0,
    ) {
        let t = GradeThresholds::default();
        let after_of = |drop: f64| (before - drop).clamp(0.0, 100.0);
        let (small, big) = if drop_a <= drop_b { (after_of(drop_a), after_of(drop_b)) } else { (after_of(drop_b), after_of(drop_a)) };
        let grade = |after: f64| grade_move_with_rule(&GradeInput {
            book: false,
            before,
            after,
            played_best: false,
            second_best: None,
            mate: MateFacts::default(),
            material: MaterialFacts::default(),
            previous: None,
        }, &t).0;
        let (g_small, g_big) = (grade(small), grade(big));
        prop_assert!(g_big >= g_small, "loss {} gave {:?}, loss {} gave {:?}",
            before - small, g_small, before - big, g_big);
    }

    /// S10x-1, S10x-13: whatever the facts, an input gets one of the ten grades, the rule agrees
    /// with it, the engine's own move is never marked down, and a Miss always has a reason.
    #[test]
    fn s10x_13_any_input_gets_one_grade_with_a_matching_rule(
        before in 0.0f64..=100.0,
        after in 0.0f64..=100.0,
        played_best in any::<bool>(),
        book in any::<bool>(),
        second in proptest::option::of(0.0f64..=100.0),
        best_wins in proptest::option::of(1u32..8),
        played_wins in proptest::option::of(1u32..14),
        best_mated in proptest::option::of(1u32..8),
        played_mated in proptest::option::of(1u32..8),
        balance_best in -6i32..12,
        balance_played in -6i32..12,
        own_lost in -3i32..9,
        en_prise in 0i32..9,
        capture_gain in -3i32..9,
        recapture in any::<bool>(),
        prev in proptest::option::of((0.0f64..=100.0, 0.0f64..=100.0)),
    ) {
        let t = GradeThresholds::default();
        let input = GradeInput {
            book,
            before,
            after,
            played_best,
            second_best: second,
            mate: MateFacts {
                best_wins_in: best_wins,
                played_wins_in: played_wins,
                best_mated_in: best_mated,
                played_mated_in: played_mated,
            },
            material: MaterialFacts {
                balance_best,
                balance_played,
                own_lost,
                own_lost_since_gift: own_lost,
                en_prise,
                capture_gain,
                captured: capture_gain.max(0),
                recapture,
            },
            previous: prev.map(|(drop, before_gift)| Previous { drop, before_gift }),
        };
        let (grade, rule) = grade_move_with_rule(&input, &t);
        prop_assert!(Grade::ALL.contains(&grade));
        prop_assert_eq!(rule.grade(), grade);
        if played_best && !book {
            prop_assert!(matches!(grade, Grade::Best | Grade::Great | Grade::Brilliant));
        }
        if grade == Grade::Miss {
            prop_assert!(!played_best && !book);
        }
    }

    /// S10a-13: accuracy stays within 0..100, is 100 at no loss and never rises with the drop.
    #[test]
    fn s10a_13_accuracy_is_bounded_and_falls_with_the_drop(a in -50.0f64..150.0, b in -50.0f64..150.0) {
        let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
        prop_assert!((0.0..=100.0).contains(&move_accuracy(lo)));
        prop_assert!((0.0..=100.0).contains(&move_accuracy(hi)));
        prop_assert!(move_accuracy(lo) >= move_accuracy(hi));
        prop_assert_eq!(move_accuracy(-lo.abs()), 100.0);
    }
}

/// The same check without randomness, so a plain `cargo test` always covers every game once.
#[test]
fn s10a_5_every_fixture_game_is_graded_end_to_end() {
    let t = GradeThresholds::default();
    for name in NAMES {
        let (g, rows) = made_up_rows(name, 7);
        let graded = grade_game(&rows, &g.plies, first_color(&g), &t);
        assert_eq!(graded.len(), g.plies.len(), "{name}");
        let acc = accuracies(&graded);
        assert!(acc.white.is_some() && acc.black.is_some(), "{name}");
        assert!(
            graded.iter().any(|m| m.grade == Grade::Book),
            "{name}: every fixture game starts in the book"
        );
    }
}
