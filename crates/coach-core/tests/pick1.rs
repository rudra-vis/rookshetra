//! Step 10as, part 4: One pick and One pick + control. Every legal move carries a few numbers and
//! its chance is `e^(weights · numbers)` over the same of every legal move. The expected control
//! numbers are what `tools/control.py` prints (`check_ctrl.py`), the Python the port must match.

// Integration tests may unwrap: a panic is the failure report.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use coach_core::grades::Grade;
use coach_core::human2::pick1::{self, Before, Example, Picker};
use coach_core::human2::{self, Move, Opt, OptKind, Piece, Turn};
use coach_core::levels::SplitMix64;
use coach_core::model::{Eval, Fen, MapLine, START_FEN};

/// One line for every legal move: the listed scores (White's view), `rest` for the others.
fn lines(fen: &Fen, listed: &[(&str, i32)], rest: i32) -> Vec<MapLine> {
    fen.legal_ucis()
        .into_iter()
        .map(|uci| {
            let cp = listed.iter().find(|f| f.0 == uci).map_or(rest, |f| f.1);
            MapLine {
                eval: Eval::Cp(cp),
                pv: vec![uci.clone()],
                uci,
            }
        })
        .collect()
}

/// The numbers of the move `uci` on a searched turn, by name.
struct Read {
    turn: Turn,
    rows: Vec<Vec<f64>>,
}

impl Read {
    fn of(fen: &str, listed: &[(&str, i32)], rest: i32, before: &Before) -> Read {
        let fen = Fen(fen.to_owned());
        let turn = human2::turn(&fen, &lines(&fen, listed, rest)).unwrap();
        let rows = pick1::tags(Picker::Control, &fen, &turn, before).unwrap();
        Read { turn, rows }
    }

    fn get(&self, uci: &str, tag: &str) -> f64 {
        let at = self.turn.moves.iter().position(|m| m.uci == uci).unwrap();
        let column = pick1::TAGS.iter().position(|t| *t == tag).unwrap();
        self.rows[at][column]
    }

    /// The names of the tags that are 1 on the move, among the first picker's.
    fn on(&self, uci: &str, tags: &[&str]) -> Vec<bool> {
        tags.iter().map(|t| self.get(uci, t) == 1.0).collect()
    }
}

fn before(prev: Option<(&str, &str)>, own: Option<&str>, own_weak: bool) -> Before {
    Before {
        prev: prev.map(|(fen, uci)| (Fen(fen.to_owned()), uci.to_owned())),
        own: own.map(str::to_owned),
        own_weak,
    }
}

const CONTROL: [&str; 9] = [
    "control_unsafe",
    "control_focus",
    "control_new_piece",
    "control_own_ctrl",
    "control_opp_ctrl",
    "control_space",
    "control_escape",
    "control_my_danger",
    "control_material",
];

/// Moves of one position, each with its nine control numbers.
type Moves = &'static [(&'static str, [i32; 9])];

#[test]
fn s10as_46_the_control_numbers_are_the_pythons() {
    let cases: [(&str, Moves); 2] = [
        (
            "rnbqkbnr/pppp1ppp/8/4p3/4P3/8/PPPP1PPP/RNBQKBNR w KQkq - 0 2",
            &[
                ("g1f3", [0, 0, 1, 2, 0, 1, 0, 0, 0]),
                ("f1c4", [0, 0, 1, 0, 0, 2, 0, 0, 0]),
                ("d1h5", [0, 0, 1, 3, 0, 5, 0, 0, 0]),
                ("d2d4", [0, 0, 1, 6, 0, 4, 0, 0, 0]),
                ("f1a6", [1, 0, 1, -1, 0, 0, 0, 0, -3]),
                ("e1e2", [0, 0, 0, -5, 0, -3, 0, 0, 0]),
                ("b1c3", [0, 0, 0, 2, 0, 0, 0, 0, 0]),
                ("h2h4", [0, 0, 1, 2, 0, 1, 0, 0, 0]),
            ],
        ),
        (
            "r1bqkbnr/pppp1ppp/2n5/1B2p3/4P3/5N2/PPPP1PPP/RNBQK2R b KQkq - 3 3",
            &[
                ("a7a6", [0, 0, 1, 1, 0, 0, 0, 0, 0]),
                ("g8f6", [0, 0, 1, 2, 0, 1, 0, 0, 0]),
                ("d8h4", [1, 0, 1, 4, 0, 5, 0, 0, -9]),
                ("f8c5", [0, 0, 1, 0, 0, 2, 0, 0, 0]),
                ("c6d4", [0, 1, 0, 4, 1, 4, 0, 1, 0]),
            ],
        ),
    ];
    for (fen, moves) in cases {
        let read = Read::of(fen, &[], 0, &Before::default());
        for (uci, want) in moves {
            let got = CONTROL.map(|t| read.get(uci, t));
            assert_eq!(got, want.map(f64::from), "{uci} in {fen}");
        }
    }
}

#[test]
fn s10as_46_the_first_picker_has_31_numbers_and_the_second_the_same_and_9_more() {
    assert_eq!((Picker::One.width(), Picker::Control.width()), (31, 40));
    assert_eq!(pick1::TAGS.len(), 40);
    assert_eq!(&pick1::TAGS[31..], &CONTROL);
    let fen = Fen(START_FEN.to_owned());
    let turn = human2::turn(&fen, &lines(&fen, &[], 0)).unwrap();
    let one = pick1::tags(Picker::One, &fen, &turn, &Before::default()).unwrap();
    let both = pick1::tags(Picker::Control, &fen, &turn, &Before::default()).unwrap();
    assert_eq!(one.len(), turn.moves.len());
    for (a, b) in one.iter().zip(&both) {
        assert_eq!((a.len(), b.len()), (31, 40));
        assert_eq!(a[..], b[..31]);
    }
}

#[test]
fn s10as_46_taking_back_and_hitting_the_piece_that_just_moved() {
    const AFTER: &str = "rnbqkb1r/ppp1pppp/8/3n4/8/2N5/PPPP1PPP/R1BQKBNR w KQkq - 0 4";
    // Black's knight took a pawn on d5
    let taken = before(
        Some((
            "rnbqkb1r/ppp1pppp/5n2/3P4/8/2N5/PPPP1PPP/R1BQKBNR b KQkq - 0 3",
            "f6d5",
        )),
        Some("b1c3"),
        false,
    );
    let read = Read::of(AFTER, &[("c3d5", 350)], 340, &taken);
    let tags = [
        "takes_back",
        "hits_mover",
        "capture",
        "same_piece",
        "capture_ahead",
    ];
    assert_eq!(read.on("c3d5", &tags), [true, false, true, true, true]);
    assert_eq!(read.on("c3e4", &tags), [false, false, false, true, false]);
    assert_eq!(read.on("g1f3", &tags), [false; 5]);
    // not 3 pawns ahead: a capture is only a capture
    let level = Read::of(AFTER, &[("c3d5", 40)], 0, &taken);
    assert_eq!(level.get("c3d5", "capture_ahead"), 0.0);
    // the same knight came to d5 with a quiet move
    let moved = before(
        Some((
            "rnbqkb1r/pppppppp/5n2/8/8/2N5/PPPPPPPP/R1BQKBNR b KQkq - 1 2",
            "f6d5",
        )),
        None,
        false,
    );
    let read = Read::of(
        "rnbqkb1r/pppppppp/8/3n4/8/2N5/PPPPPPPP/R1BQKBNR w KQkq - 2 3",
        &[],
        0,
        &moved,
    );
    assert_eq!(read.on("c3d5", &tags), [false, true, true, false, false]);
}

#[test]
fn s10as_46_escaping_threatening_checking_castling_and_underpromoting() {
    // the knight on e4 is attacked by the d5 pawn
    let read = Read::of(
        "4k3/8/8/3p4/4N3/8/8/4K3 w - - 0 25",
        &[],
        0,
        &Before::default(),
    );
    let tags = ["escape", "threat", "check"];
    assert_eq!(read.on("e4c3", &tags), [true, true, false]);
    // from f6 it checks, and still attacks the pawn
    assert_eq!(read.on("e4f6", &tags), [true, true, true]);
    assert_eq!(read.on("e4g5", &tags), [true, false, false]);
    assert_eq!(read.on("e1d1", &tags), [false; 3]);
    let read = Read::of(
        "4k3/P7/8/8/8/8/8/4K2R w K - 0 40",
        &[],
        0,
        &Before::default(),
    );
    assert_eq!(read.get("a7a8n", "underpromote"), 1.0);
    assert_eq!(read.get("a7a8q", "underpromote"), 0.0);
    assert_eq!(read.get("e1g1", "castle"), 1.0);
    assert_eq!(read.get("e1f1", "castle"), 0.0);
    assert_eq!(read.get("e1g1", "p_K"), 1.0);
    assert_eq!(read.get("h1h8", "p_R"), 1.0);
}

fn good(uci: &str, piece: Piece, grade: Grade) -> Move {
    Move {
        uci: uci.to_owned(),
        piece,
        grade,
        option: None,
        given: None,
        hung: false,
        drops_3: false,
        drops_5: false,
    }
}

fn weak(uci: &str, piece: Piece, kind: OptKind) -> Move {
    Move {
        option: Some(Opt {
            kind,
            piece,
            stage: 2,
        }),
        grade: Grade::Mistake,
        ..good(uci, piece, Grade::Mistake)
    }
}

fn hand_turn(number: u32) -> (Fen, Turn) {
    (
        Fen("4k3/8/8/8/8/8/P7/3QK3 w - - 0 25".into()),
        Turn {
            number,
            best: 0,
            moves: vec![
                good("a2a3", Piece::Pawn, Grade::Excellent),
                good("a2a4", Piece::Pawn, Grade::Good),
                good("d1d3", Piece::Queen, Grade::Great),
                good("e1e2", Piece::King, Grade::Best),
                weak("d1d7", Piece::Queen, OptKind::HungPiece),
                weak("d1b1", Piece::Queen, OptKind::SlipWorse),
            ],
        },
    )
}

#[test]
fn s10as_46_a_grade_or_a_mistake_kind_its_piece_and_the_stage() {
    let (fen, turn) = hand_turn(25);
    let names = |number: u32, own_weak: bool, at: usize| -> Vec<&str> {
        let turn = Turn {
            number,
            ..turn.clone()
        };
        let rows = pick1::tags(Picker::One, &fen, &turn, &before(None, None, own_weak)).unwrap();
        let board = ["capture", "check", "threat", "escape"];
        pick1::TAGS
            .iter()
            .zip(&rows[at])
            .filter(|(t, v)| **v == 1.0 && !board.contains(t))
            .map(|(t, _)| *t)
            .collect()
    };
    assert_eq!(names(25, true, 0), ["g_exc"]);
    assert_eq!(names(25, true, 1), ["g_good"]);
    assert_eq!(names(25, true, 2), ["g_great", "p_Q"]);
    assert_eq!(names(25, true, 3), ["p_K"]);
    assert_eq!(
        names(25, true, 4),
        ["k_hung_piece", "p_Q", "weak_after_weak", "weak_end"]
    );
    assert_eq!(names(15, false, 5), ["k_slip_worse", "p_Q", "weak_mid"]);
    assert_eq!(names(5, false, 5), ["k_slip_worse", "p_Q"]);
}

#[test]
fn s10as_47_the_fit_balances_what_was_chosen_against_what_was_expected() {
    // a tag on one of two moves, chosen three times out of four
    let example = |chosen| Example {
        rows: vec![vec![1.0], vec![0.0]],
        chosen,
    };
    let found = [example(0), example(0), example(0), example(1)];
    let w = pick1::fit(&found.iter().collect::<Vec<_>>(), 1);
    let p = w[0].exp() / (w[0].exp() + 1.0);
    // chosen less expected equals the lean towards no effect
    assert!((3.0 - 4.0 * p - pick1::LEAN * w[0]).abs() < 1e-6, "{w:?}");
    assert!(w[0] > 0.0);
    // a width narrower than the rows reads their first numbers only
    let wide = Example {
        rows: vec![vec![1.0, 9.0], vec![0.0, -9.0]],
        chosen: 0,
    };
    assert_eq!(pick1::fit(&[&wide], 1).len(), 1);
}

#[test]
fn s10as_49_chances_add_to_one_and_move_one_gives_worse_half_slips_none() {
    let (fen, turn) = hand_turn(25);
    let rows = pick1::tags(Picker::One, &fen, &turn, &Before::default()).unwrap();
    let mut weights = vec![0.0; 31];
    weights[pick1::TAGS
        .iter()
        .position(|t| *t == "k_slip_worse")
        .unwrap()] = 2.0;
    let later = pick1::chances(&turn, &rows, &weights);
    assert!((later.iter().sum::<f64>() - 1.0).abs() < 1e-12);
    assert!(later[5] > 0.5, "{later:?}");
    let first = Turn {
        number: 1,
        ..turn.clone()
    };
    let chances = pick1::chances(&first, &rows, &weights);
    assert_eq!(chances[5], 0.0);
    assert!((chances.iter().sum::<f64>() - 1.0).abs() < 1e-12);
    for seed in 0..2000 {
        let at = pick1::draw(&chances, &mut SplitMix64::new(seed)).unwrap();
        assert_ne!(at, 5);
    }
}

#[test]
fn s10as_49_a_draw_follows_the_chances_and_the_seed() {
    let chances = [0.25, 0.0, 0.75];
    let draws = |seed| -> Vec<usize> {
        let mut rng = SplitMix64::new(seed);
        (0..4000)
            .map(|_| pick1::draw(&chances, &mut rng).unwrap())
            .collect()
    };
    let a = draws(7);
    assert_eq!(a, draws(7));
    assert!(!a.contains(&1));
    let last = a.iter().filter(|at| **at == 2).count();
    assert!((2800..3200).contains(&last), "{last}");
    assert_eq!(pick1::draw(&[], &mut SplitMix64::new(1)), None);
}

#[test]
fn s10as_48_the_score_is_read_on_games_the_weights_were_not_fitted_on() {
    // a tag on one of two moves: in games 1 and 3 the tagged move is played, in 2 and 4 the other
    let games: Vec<(i64, Vec<Example>)> = [4, 2, 3, 1]
        .into_iter()
        .map(|id| {
            let example = Example {
                rows: vec![vec![1.0], vec![0.0]],
                chosen: usize::from(id % 2 == 0),
            };
            (id, vec![example; 5])
        })
        .chain([(9, Vec::new())])
        .collect();
    // by id the halves are {1, 3} and {2, 4}: each is scored by weights that learnt the opposite,
    // so the move played is found far less often than by an even pick (1 in 2)
    let (one_in, turns) = pick1::held_out(&games, 1);
    assert_eq!(turns, 20);
    assert!(one_in > 8.0, "{one_in}");
}
