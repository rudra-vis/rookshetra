//! The move map (Step 10d): every legal move of a position graded from one multi-line search,
//! with the same rules as the grades of a game (`grades::grade_move`, docs/grades.md). Pure.
//!
//! One search at MultiPV = the number of legal moves gives each candidate its own score, so a
//! move that was not played can be graded as if it had been: `before` is the best line's win
//! chance, `after` is the candidate's own.

use crate::error::EngineError;
use crate::grades::{
    Grade, GradeInput, MateFacts, Previous, Rule, grade_game_with, grade_move_with_rule,
    mover_chance, mover_view,
};
use crate::labels::mover;
use crate::material::{LastMove, LineContext, material_facts};
use crate::model::{Analysis, Color, Fen, Limits, MapLine, Ply, PlyEval, Strength};
use crate::openings;
use crate::ports::Engine;
use crate::winchance::GradeThresholds;

/// One candidate move with the grade it would get.
#[derive(Debug, Clone, PartialEq)]
pub struct MapMove {
    pub uci: String,
    pub grade: Grade,
    /// The rule that decided the grade (a mistake's reason reads it, Step 10aj).
    pub rule: Rule,
    /// Win-chance points the move gives up (negative: it gains).
    pub drop: f64,
    /// The mover's win chance (0 to 100) on the best line and after this move.
    pub before: f64,
    pub after: f64,
    /// Material the mover is down at the end of the first 4 plies of the line (pawn 1, minor 3,
    /// rook 5, queen 9).
    pub material_lost: i32,
}

/// What to ask the engine: one line per legal move (at most 255). `None` when there is no legal
/// move (the game is over, or the FEN is not a position).
pub fn map_limits(fen: &Fen, depth: u8) -> Option<Limits> {
    let n = fen.legal_ucis().len();
    (n > 0).then(|| Limits {
        depth,
        multipv: u8::try_from(n).unwrap_or(u8::MAX),
        strength: Strength::Full,
        nodes: None,
    })
}

/// The engine's lines as map lines, in White's view. A line with no moves, or whose first move
/// is not legal here, is dropped.
pub fn lines_for_map(fen: &Fen, analysis: &Analysis) -> Vec<MapLine> {
    let legal = fen.legal_ucis();
    let white = fen.white_to_move();
    analysis
        .lines
        .iter()
        .filter_map(|line| {
            let uci = line.pv.first()?.clone();
            legal.contains(&uci).then(|| MapLine {
                uci,
                eval: line.eval.to_white_view(white),
                pv: line.pv.clone(),
            })
        })
        .collect()
}

/// One search of every legal move at `depth`. Empty when the position has no legal move.
pub async fn analyse_map<E: Engine>(
    engine: &E,
    fen: &Fen,
    depth: u8,
) -> Result<Vec<MapLine>, EngineError> {
    let Some(limits) = map_limits(fen, depth) else {
        return Ok(Vec::new());
    };
    let analysis = engine.analyse(fen, limits).await?;
    Ok(lines_for_map(fen, &analysis))
}

/// The map of the last of `positions`, which `moves` lead to from the first: once a position
/// has repeated, the engine is told the moves, so a move into a draw is scored as one.
pub async fn analyse_map_after<E: Engine>(
    engine: &E,
    positions: &[Fen],
    moves: &[String],
    depth: u8,
) -> Result<Vec<MapLine>, EngineError> {
    let Some(fen) = positions.last() else {
        return Ok(Vec::new());
    };
    let Some(limits) = map_limits(fen, depth) else {
        return Ok(Vec::new());
    };
    let analysis = crate::history::search(engine, positions, moves, limits).await?;
    Ok(lines_for_map(fen, &analysis))
}

/// What the opponent just did, for the Miss rules: the numbers (`previous`) and the move itself
/// (a recapture and the material of the whole exchange are read from it).
#[derive(Debug, Clone, PartialEq)]
pub struct OpponentMove {
    pub previous: Previous,
    pub fen_before: Fen,
    pub uci: String,
}

/// Grades every candidate in `lines` (best first, White's view). `opponent` is what the
/// opponent just did (for the Miss rules); `None` when unknown. `in_book` says the game is still
/// in the opening book at this position: then a candidate that is a theory move and drops less
/// than the puzzle Inaccuracy line is Book. Outside the book no candidate is.
pub fn grade_map(
    fen: &Fen,
    lines: &[MapLine],
    opponent: Option<&OpponentMove>,
    in_book: bool,
    t: &GradeThresholds,
) -> Vec<MapMove> {
    let color = if fen.white_to_move() {
        Color::White
    } else {
        Color::Black
    };
    // best first for the mover, whatever order the engine's slots came in (the sort is stable)
    let mut sorted = lines.to_vec();
    sorted.sort_by(|a, b| mover_chance(color, b.eval).total_cmp(&mover_chance(color, a.eval)));
    let lines = &sorted[..];
    let Some(best) = lines.first() else {
        return Vec::new();
    };
    let before = mover_chance(color, best.eval);
    let second_best = lines.get(1).map(|l| mover_chance(color, l.eval));
    let last = opponent.map(|o| LastMove {
        fen_before: &o.fen_before,
        uci: &o.uci,
    });
    lines
        .iter()
        .enumerate()
        .map(|(i, line)| {
            let after = mover_chance(color, line.eval);
            let rest = line.pv.get(1..).unwrap_or(&[]);
            let played_best = i == 0;
            let theory = in_book
                && before - after < t.labels.inaccuracy
                && openings::leads_to_book(fen, &line.uci);
            let facts = material_facts(&LineContext {
                fen_before: fen,
                played: &line.uci,
                best_line: &best.pv,
                played_rest: rest,
                last,
                plies: t.line_plies,
            });
            let input = GradeInput {
                book: theory,
                before,
                after: if played_best { before } else { after },
                played_best,
                second_best,
                mate: MateFacts::from_evals(
                    mover_view(color, best.eval),
                    mover_view(color, line.eval),
                ),
                material: facts,
                previous: opponent.map(|o| o.previous),
            };
            let (grade, rule) = grade_move_with_rule(&input, t);
            MapMove {
                uci: line.uci.clone(),
                grade,
                rule,
                drop: if played_best { 0.0 } else { before - after },
                before,
                after,
                material_lost: facts.behind(),
            }
        })
        .collect()
}

/// What the opponent's move just before `ply` did, read from the game's stored rows with the
/// grade rules (the same call that grades the game). `None` for the first ply or when rows are
/// missing.
pub fn previous_for(
    rows: &[PlyEval],
    plies: &[Ply],
    first: Color,
    ply: u32,
    t: &GradeThresholds,
) -> Option<OpponentMove> {
    let before = ply.checked_sub(1)?;
    if rows.len() != plies.len() + 1 || mover(first, before) == mover(first, ply) {
        return None;
    }
    let seconds: Vec<_> = rows.iter().map(|r| r.second).collect();
    let graded = grade_game_with(rows, plies, first, &seconds, t);
    let opponent = graded.iter().find(|g| g.ply == before)?;
    let move_before = plies.get(before as usize)?;
    let row = rows.get(before as usize)?;
    Some(OpponentMove {
        previous: Previous {
            drop: opponent.drop.max(0.0),
            before_gift: 100.0 - mover_chance(opponent.color, row.eval),
        },
        fen_before: move_before.fen_before.clone(),
        uci: move_before.uci.clone(),
    })
}

/// The sentence for a graded move, "Good. The best move keeps 56%, this one 50% (-5.9)." `before`
/// is the mover's win chance after the best move, `after` after this one (0 to 100). The best
/// moves say "Best. It keeps 56%." A move that costs material adds "It loses about a knight."
/// Both the move map's hover and the review's note use it.
pub fn move_sentence(grade: Grade, before: f64, after: f64, material_lost: i32) -> String {
    let name = grade.name();
    let head = format!("{}{}.", name[..1].to_uppercase(), &name[1..]);
    format!(
        "{head} {}",
        sentence_body(grade, before, after, material_lost)
    )
}

/// `move_sentence` without the grade's name (the screen may show a different name for the move
/// that was played, so the name is put in front there).
pub fn sentence_body(grade: Grade, before: f64, after: f64, material_lost: i32) -> String {
    let drop = before - after;
    if matches!(grade, Grade::Brilliant | Grade::Great | Grade::Best) || drop < 0.05 {
        return format!("It keeps {:.0}%.", after);
    }
    let mut out = format!(
        "The best move keeps {:.0}%, this one {:.0}% (-{drop:.1}).",
        before, after
    );
    if let Some(lost) = loses_about(drop, material_lost) {
        out.push(' ');
        out.push_str(&lost);
    }
    out
}

/// "It loses about a piece.", when the move costs material that matters.
pub fn loses_about(drop: f64, material_lost: i32) -> Option<String> {
    let what = match material_lost {
        _ if drop < 10.0 => return None,
        i32::MIN..=1 => return None,
        2 => "two pawns",
        3..=4 => "a piece",
        5..=8 => "a rook",
        _ => "a queen",
    };
    Some(format!("It loses about {what}."))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grades::mover_chance;
    use crate::model::{Eval, START_FEN};
    use crate::uci::{Collector, parse_bestmove, parse_info};

    fn recorded() -> (Fen, Vec<MapLine>) {
        let fen =
            Fen("r1bq1rk1/ppp2ppp/2np1n2/2b1p3/2B1P3/2NP1N2/PPP2PPP/R1BQ1RK1 w - - 0 7".into());
        let text = include_str!("../tests/fixtures/uci/multipv_37.txt");
        let mut c = Collector::new(37);
        let mut best = None;
        for line in text.lines() {
            if let Some(i) = parse_info(line) {
                c.push(i);
            } else if let Some(b) = parse_bestmove(line) {
                best = Some(b);
            }
        }
        let analysis = c.finish(&best.unwrap()).unwrap();
        (fen.clone(), lines_for_map(&fen, &analysis))
    }

    fn grade_of(moves: &[MapMove], uci: &str) -> Grade {
        moves.iter().find(|m| m.uci == uci).unwrap().grade
    }

    #[test]
    fn s10d_9_every_legal_move_of_a_real_search_is_graded() {
        let (fen, lines) = recorded();
        let moves = grade_map(&fen, &lines, None, false, &GradeThresholds::default());
        assert_eq!(moves.len(), 37);
        let mut got: Vec<_> = moves.iter().map(|m| m.uci.clone()).collect();
        got.sort();
        assert_eq!(
            got,
            fen.legal_ucis(),
            "one grade per legal move, none twice"
        );
    }

    #[test]
    fn s10d_10_the_best_move_is_best_or_better_and_a_hung_piece_is_a_blunder() {
        let (fen, lines) = recorded();
        let moves = grade_map(&fen, &lines, None, false, &GradeThresholds::default());
        let best = moves.first().unwrap();
        assert_eq!(best.uci, "c3a4");
        assert!(best.grade <= Grade::Best, "{:?}", best.grade);
        // Nxe5 (-5.6) and Bxa6 (-6.0) give a piece away; Bxf7+ and Bxe6 as well
        for hung in ["f3e5", "c4a6", "c4f7", "c4e6"] {
            assert_eq!(grade_of(&moves, hung), Grade::Blunder, "{hung}");
        }
        // a move 15 centipawns worse is still within a couple of points
        assert_eq!(grade_of(&moves, "a2a4"), Grade::Excellent);
    }

    #[test]
    fn s10d_11_a_played_move_gets_the_grade_a_game_gives_it_with_the_same_numbers() {
        use crate::grades::grade_game_with;
        use crate::model::{Ply, PlyEval};
        let (fen, lines) = recorded();
        let t = GradeThresholds::default();
        let map = grade_map(&fen, &lines, None, false, &t);
        // a one-move "game": the engine's row before the move, then the position after it
        for line in &lines {
            let mut before_row = PlyEval::bare(0, lines[0].eval);
            before_row.best_uci = Some(lines[0].uci.clone());
            before_row.pv = lines[0].pv.clone();
            before_row.second = Some(lines[1].eval);
            let mut after_row = PlyEval::bare(1, line.eval);
            after_row.pv = line.pv.get(1..).unwrap_or(&[]).to_vec();
            let ply = Ply {
                fen_before: fen.clone(),
                uci: line.uci.clone(),
                san: fen.san_of(&line.uci).unwrap(),
                clock_ms: None,
            };
            let game = grade_game_with(
                &[before_row, after_row],
                &[ply],
                Color::White,
                &[Some(lines[1].eval)],
                &t,
            );
            let want = game[0].grade;
            let got = grade_of(&map, &line.uci);
            // the opening book is the one rule a candidate does not get
            if want != Grade::Book {
                assert_eq!(got, want, "{}", line.uci);
            }
        }
    }

    #[test]
    fn s10d_9_one_legal_move_has_no_runner_up_so_no_great_or_brilliant() {
        // White Ka1 can only go to a2
        let fen = Fen("1r6/8/8/8/8/2k5/8/K7 w - - 0 1".into());
        assert_eq!(fen.legal_ucis().len(), 1, "{:?}", fen.legal_ucis());
        let only = MapLine {
            uci: fen.legal_ucis()[0].clone(),
            eval: Eval::Cp(-900),
            pv: vec![fen.legal_ucis()[0].clone()],
        };
        let moves = grade_map(&fen, &[only], None, false, &GradeThresholds::default());
        assert_eq!(moves.len(), 1);
        assert_eq!(moves[0].grade, Grade::Best);
    }

    #[test]
    fn s10d_4_the_search_asks_for_one_line_per_legal_move() {
        assert_eq!(
            map_limits(&Fen(START_FEN.into()), 12),
            Some(Limits {
                depth: 12,
                multipv: 20,
                strength: Strength::Full,
                nodes: None,
            })
        );
        // checkmate and a broken FEN have no moves: nothing to search
        assert_eq!(
            map_limits(&Fen("7k/5Q2/6K1/8/8/8/8/8 b - - 0 1".into()), 12),
            None
        );
        assert_eq!(map_limits(&Fen("nonsense".into()), 12), None);
    }

    #[test]
    fn s10d_9_a_bad_engine_line_is_dropped_and_black_scores_are_flipped() {
        let fen = Fen("rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1".into());
        let analysis = Analysis {
            lines: vec![
                crate::model::EngineLine {
                    eval: Eval::Cp(30),
                    pv: vec!["e7e5".into(), "g1f3".into()],
                },
                crate::model::EngineLine {
                    eval: Eval::Cp(10),
                    pv: vec!["e2e4".into()], // not legal for Black
                },
                crate::model::EngineLine {
                    eval: Eval::Cp(5),
                    pv: vec![],
                },
            ],
        };
        let lines = lines_for_map(&fen, &analysis);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].eval, Eval::Cp(-30), "Black's +30 is -30 for White");
    }

    #[test]
    fn s10d_9_previous_for_reads_the_opponents_last_move_from_the_rows() {
        use crate::model::Ply;
        let t = GradeThresholds::default();
        // White blunders (+200 to -200), then it is Black's move at ply 1
        let rows = vec![
            PlyEval::bare(0, Eval::Cp(200)),
            PlyEval::bare(1, Eval::Cp(-200)),
            PlyEval::bare(2, Eval::Cp(-200)),
        ];
        let ply = || Ply {
            fen_before: Fen(START_FEN.into()),
            uci: "e2e4".into(),
            san: "e4".into(),
            clock_ms: None,
        };
        let prev = previous_for(&rows, &[ply(), ply()], Color::White, 1, &t).unwrap();
        assert!(prev.previous.drop > 30.0, "{:?}", prev.previous);
        // Black stood at 100 - 68.0 = 32 before White's blunder (+200 for White)
        assert!(
            (prev.previous.before_gift - (100.0 - crate::winchance::win_chance_cp(200.0))).abs()
                < 1e-9
        );
        assert_eq!(prev.uci, "e2e4");
        assert!(previous_for(&rows, &[ply(), ply()], Color::White, 0, &t).is_none());
        assert!(previous_for(&rows[..2], &[ply(), ply()], Color::White, 1, &t).is_none());
    }

    #[test]
    fn s10d_9_the_miss_rule_uses_the_opponents_last_move() {
        let (fen, lines) = recorded();
        let t = GradeThresholds::default();
        // Nf3-g5 costs about 12 points here: a Mistake on its own
        let alone = grade_map(&fen, &lines, None, false, &t);
        assert_eq!(grade_of(&alone, "f3g5"), Grade::Mistake);
        // after an opponent slip of 20 points (he stood at 42 before it) it gives back more
        // than half of them (12.7) and ends within 5 of where he stood (39.0 against 42): a Miss
        let prev = OpponentMove {
            previous: Previous {
                drop: 20.0,
                before_gift: 42.0,
            },
            fen_before: Fen(START_FEN.into()),
            uci: "e2e4".into(),
        };
        let with = grade_map(&fen, &lines, Some(&prev), false, &t);
        assert_eq!(grade_of(&with, "f3g5"), Grade::Miss);
        // the best move is still the best move
        assert_eq!(grade_of(&with, "c3a4"), grade_of(&alone, "c3a4"));
    }

    #[test]
    fn s10d_9_lines_out_of_order_are_sorted_before_grading() {
        let (fen, mut lines) = recorded();
        let t = GradeThresholds::default();
        let want = grade_map(&fen, &lines, None, false, &t);
        lines.reverse();
        let got = grade_map(&fen, &lines, None, false, &t);
        let by = |m: &[MapMove]| {
            let mut v: Vec<_> = m.iter().map(|x| (x.uci.clone(), x.grade)).collect();
            v.sort();
            v
        };
        assert_eq!(
            by(&got),
            by(&want),
            "the order of the lines does not change a grade"
        );
        assert!(
            got.iter().all(|m| m.drop >= 0.0),
            "nothing appears to gain on the best line"
        );
    }

    #[test]
    fn b062_a_moves_drop_is_the_best_chance_minus_its_own() {
        let fen = Fen(START_FEN.into());
        let lines = [
            MapLine {
                uci: "e2e4".into(),
                eval: Eval::Cp(100),
                pv: vec!["e2e4".into()],
            },
            MapLine {
                uci: "d2d4".into(),
                eval: Eval::Cp(-50),
                pv: vec!["d2d4".into()],
            },
        ];
        let moves = grade_map(&fen, &lines, None, false, &GradeThresholds::default());
        let want =
            mover_chance(Color::White, Eval::Cp(100)) - mover_chance(Color::White, Eval::Cp(-50));
        assert!(want > 0.0);
        assert!((moves[0].drop - 0.0).abs() < 1e-9);
        assert!(
            (moves[1].drop - want).abs() < 1e-9,
            "{} vs {want}",
            moves[1].drop
        );
    }

    fn start_map() -> (Fen, Vec<MapLine>) {
        let fen = Fen(START_FEN.into());
        let text = include_str!("../tests/fixtures/uci/multipv_20_start.txt");
        let mut c = Collector::new(20);
        let mut best = None;
        for line in text.lines() {
            if let Some(i) = parse_info(line) {
                c.push(i);
            } else if let Some(b) = parse_bestmove(line) {
                best = Some(b);
            }
        }
        let analysis = c.finish(&best.unwrap()).unwrap();
        (fen.clone(), lines_for_map(&fen, &analysis))
    }

    #[test]
    fn s10v_1_the_four_main_first_moves_are_book_on_the_start_position() {
        let (fen, lines) = start_map();
        assert_eq!(lines.len(), 20);
        let in_book = crate::openings::in_book_position(&fen);
        assert!(in_book, "the start position is in the book");
        let moves = grade_map(&fen, &lines, None, in_book, &GradeThresholds::default());
        for book in ["e2e4", "d2d4", "c2c4", "g1f3"] {
            assert_eq!(grade_of(&moves, book), Grade::Book, "{book}");
        }
        // a move that is no theory stays graded on its merits
        // the dataset names all 20 first moves (Grob, Clemenz ...), but 1.g4 gives up 10 or more
        assert_ne!(
            grade_of(&moves, "g2g4"),
            Grade::Book,
            "a theory move that drops 10 or more"
        );
    }

    #[test]
    fn s10v_2_a_theory_move_that_drops_ten_or_more_keeps_its_normal_grade() {
        let fen = Fen(START_FEN.into());
        let line = |uci: &str, cp: i32| MapLine {
            uci: uci.into(),
            eval: Eval::Cp(cp),
            pv: vec![uci.into()],
        };
        // d4 is theory, but here it would drop the mover from a clear edge to a lost game
        let lines = [line("e2e4", 300), line("d2d4", -300), line("c2c4", 290)];
        let moves = grade_map(&fen, &lines, None, true, &GradeThresholds::default());
        assert_eq!(grade_of(&moves, "e2e4"), Grade::Book);
        assert_eq!(
            grade_of(&moves, "c2c4"),
            Grade::Book,
            "a drop under 10 stays Book"
        );
        assert_eq!(grade_of(&moves, "d2d4"), Grade::Blunder);
    }

    #[test]
    fn s10v_3_outside_the_book_no_candidate_is_book() {
        let (fen, lines) = start_map();
        let moves = grade_map(&fen, &lines, None, false, &GradeThresholds::default());
        assert!(moves.iter().all(|m| m.grade != Grade::Book));
        // the position of the recorded middlegame search is not in the book either
        let (mid, mid_lines) = recorded();
        assert!(!crate::openings::in_book_position(&mid));
        let moves = grade_map(&mid, &mid_lines, None, false, &GradeThresholds::default());
        assert!(moves.iter().all(|m| m.grade != Grade::Book));
    }

    #[test]
    fn s10v_4_a_played_book_move_gets_the_same_grade_on_the_map_and_in_the_game() {
        use crate::grades::grade_game_with;
        use crate::model::{Ply, PlyEval};
        let (fen, lines) = start_map();
        let t = GradeThresholds::default();
        let map = grade_map(&fen, &lines, None, true, &t);
        for uci in ["e2e4", "d2d4", "c2c4", "g1f3", "a2a3"] {
            let line = lines.iter().find(|l| l.uci == uci).unwrap();
            let mut before_row = PlyEval::bare(0, lines[0].eval);
            before_row.best_uci = Some(lines[0].uci.clone());
            before_row.pv = lines[0].pv.clone();
            before_row.second = Some(lines[1].eval);
            let mut after_row = PlyEval::bare(1, line.eval);
            after_row.pv = line.pv.get(1..).unwrap_or(&[]).to_vec();
            let ply = Ply {
                fen_before: fen.clone(),
                uci: uci.into(),
                san: fen.san_of(uci).unwrap(),
                clock_ms: None,
            };
            let game = grade_game_with(
                &[before_row, after_row],
                &[ply],
                Color::White,
                &[Some(lines[1].eval)],
                &t,
            );
            assert_eq!(grade_of(&map, uci), game[0].grade, "{uci}");
        }
    }

    #[test]
    fn s10v_5_the_sentence_says_what_the_best_move_keeps_and_what_this_one_keeps() {
        let s = |g, before, after, lost| move_sentence(g, before, after, lost);
        assert_eq!(
            s(Grade::Good, 55.8, 49.9, 0),
            "Good. The best move keeps 56%, this one 50% (-5.9)."
        );
        assert_eq!(s(Grade::Best, 56.2, 56.2, 0), "Best. It keeps 56%.");
        assert_eq!(
            s(Grade::Brilliant, 60.0, 60.0, 3),
            "Brilliant. It keeps 60%."
        );
        assert_eq!(
            s(Grade::Inaccuracy, 60.0, 49.0, 0),
            "Inaccuracy. The best move keeps 60%, this one 49% (-11.0)."
        );
        assert_eq!(
            s(Grade::Mistake, 60.0, 38.0, 0),
            "Mistake. The best move keeps 60%, this one 38% (-22.0)."
        );
        // a piece lost adds a second sentence
        assert_eq!(
            s(Grade::Blunder, 60.0, 10.0, 3),
            "Blunder. The best move keeps 60%, this one 10% (-50.0). It loses about a piece."
        );
        assert_eq!(
            s(Grade::Blunder, 60.0, 40.0, 5),
            "Blunder. The best move keeps 60%, this one 40% (-20.0). It loses about a rook."
        );
        assert_eq!(
            s(Grade::Mistake, 60.0, 45.0, 2),
            "Mistake. The best move keeps 60%, this one 45% (-15.0). It loses about two pawns."
        );
        assert_eq!(
            s(Grade::Blunder, 50.0, 10.0, 9),
            "Blunder. The best move keeps 50%, this one 10% (-40.0). It loses about a queen."
        );
        // a sacrifice that costs nothing is not "losing" anything
        assert_eq!(
            s(Grade::Good, 60.0, 59.0, 3),
            "Good. The best move keeps 60%, this one 59% (-1.0)."
        );
        // a mate score: the numbers come from mover_chance, where a mate is 100 or 0 (Step 10x)
        let before = mover_chance(Color::White, Eval::Mate(3));
        let after = mover_chance(Color::White, Eval::Mate(-2));
        assert_eq!(
            s(Grade::Blunder, before, after, 0),
            "Blunder. The best move keeps 100%, this one 0% (-100.0)."
        );
    }

    #[test]
    fn s10i_mutants_a_theory_move_that_drops_exactly_the_inaccuracy_line_is_not_book() {
        let fen = Fen(START_FEN.into());
        let line = |uci: &str, cp: i32| MapLine {
            uci: uci.into(),
            eval: Eval::Cp(cp),
            pv: vec![uci.into()],
        };
        let lines = [line("e2e4", 300), line("c2c4", 250)];
        let drop =
            mover_chance(Color::White, Eval::Cp(300)) - mover_chance(Color::White, Eval::Cp(250));
        let mut t = GradeThresholds::default();
        t.labels.inaccuracy = drop;
        let at_the_line = grade_map(&fen, &lines, None, true, &t);
        assert_ne!(
            grade_of(&at_the_line, "c2c4"),
            Grade::Book,
            "the line itself is not under the line"
        );
        t.labels.inaccuracy = drop + 0.001;
        let under = grade_map(&fen, &lines, None, true, &t);
        assert_eq!(grade_of(&under, "c2c4"), Grade::Book);
    }

    #[test]
    fn s10i_mutants_a_tiny_drop_is_told_as_keeping_and_a_drop_of_five_hundredths_is_not() {
        assert_eq!(sentence_body(Grade::Good, 50.0, 49.98, 0), "It keeps 50%.");
        assert!(sentence_body(Grade::Good, 0.05, 0.0, 0).starts_with("The best move keeps"));
        assert_eq!(sentence_body(Grade::Best, 50.0, 40.0, 0), "It keeps 40%.");
    }
}
