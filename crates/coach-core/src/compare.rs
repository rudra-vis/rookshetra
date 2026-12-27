//! Compare our move labels with Lichess's own computer analysis. Lichess writes its engine score
//! after every move as a PGN comment (`{ [%eval 0.17] }`, or `[%eval #3]` for mate) when a game
//! was exported with `evals=true` and has been analysed. Pure text and numbers, no engine.

use crate::labels::{judge_rows, mover};
use crate::model::{Color, Eval, MoveLabel, Ply, PlyEval};
use crate::winchance::{Thresholds, win_chance};
use pgn_reader::{RawComment, Reader, SanPlus, Visitor};
use std::ops::ControlFlow;

/// Lichess calls a move a blunder when it loses 0.3 of its winning chances on a scale from -1
/// to 1. On our 0 to 100 scale that is 15 points.
pub const LICHESS_BLUNDER_POINTS: f64 = 15.0;

struct EvalVisitor;

impl Visitor for EvalVisitor {
    type Tags = ();
    type Movetext = Vec<Option<Eval>>;
    type Output = Vec<Option<Eval>>;

    fn begin_tags(&mut self) -> ControlFlow<Self::Output, Self::Tags> {
        ControlFlow::Continue(())
    }

    fn begin_movetext(&mut self, _: Self::Tags) -> ControlFlow<Self::Output, Self::Movetext> {
        ControlFlow::Continue(Vec::new())
    }

    fn san(&mut self, evals: &mut Self::Movetext, _: SanPlus) -> ControlFlow<Self::Output> {
        evals.push(None);
        ControlFlow::Continue(())
    }

    fn comment(
        &mut self,
        evals: &mut Self::Movetext,
        c: RawComment<'_>,
    ) -> ControlFlow<Self::Output> {
        if let (Some(eval), Some(last)) = (parse_eval(c.as_bytes()), evals.last_mut()) {
            *last = Some(eval);
        }
        ControlFlow::Continue(())
    }

    fn end_game(&mut self, evals: Self::Movetext) -> Self::Output {
        evals
    }
}

/// `[%eval 0.17]` is pawns from White's view, `[%eval #3]` White mates in 3, `[%eval #-2]`
/// Black mates in 2.
fn parse_eval(comment: &[u8]) -> Option<Eval> {
    let text = std::str::from_utf8(comment).ok()?;
    let rest = &text[text.find("[%eval")? + "[%eval".len()..];
    let value = rest[..rest.find(']')?].trim();
    if let Some(mate) = value.strip_prefix('#') {
        let n: i8 = mate.parse().ok()?;
        return Some(Eval::Mate(n));
    }
    let pawns: f64 = value.parse().ok()?;
    if !pawns.is_finite() || pawns.abs() > 10_000.0 {
        return None;
    }
    Some(Eval::Cp((pawns * 100.0).round() as i32))
}

/// Lichess's score after each ply of the first game in `pgn` (`None` for a ply without one).
/// Empty when the text holds no game.
pub fn lichess_evals(pgn: &str) -> Vec<Option<Eval>> {
    Reader::new(pgn.as_bytes())
        .read_game(&mut EvalVisitor)
        .ok()
        .flatten()
        .unwrap_or_default()
}

/// A Lichess blunder of the user that we did not call a mistake or a blunder.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mismatch {
    pub ply: u32,
    /// Win-chance points Lichess says the move lost, and what we say.
    pub lichess_drop: f64,
    pub our_drop: f64,
    pub our_label: Option<MoveLabel>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Comparison {
    /// The user's moves Lichess calls blunders.
    pub lichess_blunders: u32,
    /// Of those, the ones we call a mistake or a blunder.
    pub agreed: u32,
    pub mismatches: Vec<Mismatch>,
}

impl Comparison {
    pub fn add(&mut self, other: Comparison) {
        self.lichess_blunders += other.lichess_blunders;
        self.agreed += other.agreed;
        self.mismatches.extend(other.mismatches);
    }

    /// Share of Lichess blunders we agree with, 0 to 100; `None` when there were none.
    pub fn agreement_percent(&self) -> Option<f64> {
        (self.lichess_blunders > 0)
            .then(|| f64::from(self.agreed) * 100.0 / f64::from(self.lichess_blunders))
    }
}

/// Compares one game. `lichess` is Lichess's score after each ply; `ours` are our saved evals
/// (one per position, so one more than there are plies). A game whose lengths do not fit, or
/// where the user's colour is unknown, compares nothing. The first move has no Lichess score
/// before it, so it is never compared.
pub fn compare_game(
    lichess: &[Option<Eval>],
    ours: &[PlyEval],
    plies: &[Ply],
    first: Color,
    mine: Option<Color>,
    thresholds: &Thresholds,
) -> Comparison {
    let mut out = Comparison::default();
    let Some(mine) = mine else { return out };
    if ours.len() != lichess.len() + 1 {
        return out;
    }
    let our_judgements = judge_rows(ours, plies, first, Some(mine), thresholds);
    for ply in 1..lichess.len() {
        let ply = u32::try_from(ply).unwrap_or(u32::MAX);
        if mover(first, ply) != mine {
            continue;
        }
        let (Some(Some(before)), Some(Some(after))) =
            (lichess.get(ply as usize - 1), lichess.get(ply as usize))
        else {
            continue;
        };
        let lichess_drop = chance_drop(mine, *before, *after);
        if !is_lichess_blunder(lichess_drop) {
            continue;
        }
        out.lichess_blunders += 1;
        let ours = our_judgements.iter().find(|j| j.ply == ply);
        let agreed =
            ours.is_some_and(|j| matches!(j.label, Some(MoveLabel::Mistake | MoveLabel::Blunder)));
        if agreed {
            out.agreed += 1;
        } else {
            out.mismatches.push(Mismatch {
                ply,
                lichess_drop,
                our_drop: ours.map_or(0.0, |j| j.drop),
                our_label: ours.and_then(|j| j.label),
            });
        }
    }
    out
}

/// True when a move that lost `drop` win-chance points is a blunder by Lichess's rule.
pub fn is_lichess_blunder(drop: f64) -> bool {
    drop >= LICHESS_BLUNDER_POINTS
}

/// Win-chance points the mover lost between two White-view evals.
fn chance_drop(color: Color, before: Eval, after: Eval) -> f64 {
    let (b, a) = (win_chance(before), win_chance(after));
    match color {
        Color::White => b - a,
        Color::Black => a - b,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn s5_11_reads_evals_and_mates_from_comments() {
        let pgn = "[Event \"x\"]\n\n1. e4 { [%eval 0.17] [%clk 0:03:00] } 1... e5 { [%eval -0.3] } 2. Qh5 { [%eval #3] } 2... Nc6 { no eval here } 3. Qxf7# { [%eval #-1] } 1-0\n";
        assert_eq!(
            lichess_evals(pgn),
            [
                Some(Eval::Cp(17)),
                Some(Eval::Cp(-30)),
                Some(Eval::Mate(3)),
                None,
                Some(Eval::Mate(-1))
            ]
        );
    }

    #[test]
    fn s5_11_a_game_without_evals_or_text_gives_nothing_useful() {
        assert_eq!(lichess_evals("1. e4 e5 *"), [None, None]);
        assert!(lichess_evals("").is_empty());
        assert!(
            lichess_evals("not pgn at all {")
                .iter()
                .all(Option::is_none)
        );
    }

    #[test]
    fn s5_11_bad_eval_values_are_ignored() {
        for bad in [
            "{ [%eval abc] }",
            "{ [%eval #x] }",
            "{ [%eval 99999] }",
            "{ [%eval 1.0 }",
        ] {
            assert_eq!(lichess_evals(&format!("1. e4 {bad} *")), [None], "{bad}");
        }
        assert_eq!(
            lichess_evals("1. e4 { [%eval 0.005] } *"),
            [Some(Eval::Cp(1))]
        );
    }

    fn rows(cps: &[i32]) -> Vec<PlyEval> {
        cps.iter()
            .enumerate()
            .map(|(i, cp)| PlyEval::bare(i as u32, Eval::Cp(*cp)))
            .collect()
    }

    fn lich(cps: &[i32]) -> Vec<Option<Eval>> {
        cps.iter().map(|cp| Some(Eval::Cp(*cp))).collect()
    }

    #[test]
    fn s5_11_a_blunder_we_also_flag_agrees() {
        // White's second move (ply 2) drops from +50 to -450. Both agree.
        let l = lich(&[20, 50, -450]);
        let ours = rows(&[15, 20, 50, -450]);
        let c = compare_game(
            &l,
            &ours,
            &[],
            Color::White,
            Some(Color::White),
            &Thresholds::default(),
        );
        assert_eq!((c.lichess_blunders, c.agreed), (1, 1));
        assert!(c.mismatches.is_empty());
        assert_eq!(c.agreement_percent(), Some(100.0));
    }

    #[test]
    fn s5_11_a_blunder_we_missed_is_listed_with_both_drops() {
        // Lichess says ply 2 drops 50 -> -150 (about 22 points: over its 15-point blunder line);
        // our own evals see only 50 -> 0, so we do not agree.
        let l = lich(&[20, 50, -150]);
        let ours = rows(&[15, 20, 50, 0]);
        let c = compare_game(
            &l,
            &ours,
            &[],
            Color::White,
            Some(Color::White),
            &Thresholds::default(),
        );
        assert_eq!((c.lichess_blunders, c.agreed), (1, 0));
        let m = c.mismatches[0];
        assert_eq!(m.ply, 2);
        assert!(m.lichess_drop > 15.0);
        assert!(m.our_drop > 0.0 && m.our_drop < 20.0);
        assert_eq!(m.our_label, None);
        assert_eq!(c.agreement_percent(), Some(0.0));
    }

    #[test]
    fn s5_11_only_the_users_moves_and_never_the_first_one() {
        // White-view scores after each ply: -900, +50, +450. Ply 0 (White) is never compared even
        // though it is a big swing from nothing; ply 1 (Black) went from -900 to +50 = Black lost
        // ground; ply 2 (White) gained.
        let l = lich(&[-900, 50, 450]);
        let ours = rows(&[0, -900, 50, 450]);
        let t = Thresholds::default();
        let as_white = compare_game(&l, &ours, &[], Color::White, Some(Color::White), &t);
        assert_eq!(
            as_white.lichess_blunders, 0,
            "White's moves: ply 0 skipped, ply 2 gained"
        );
        let as_black = compare_game(&l, &ours, &[], Color::White, Some(Color::Black), &t);
        assert_eq!(as_black.lichess_blunders, 1, "Black's ply 1 lost ground");
        assert_eq!(as_black.agreed, 1);
    }

    #[test]
    fn s5_11_games_that_do_not_fit_or_have_no_colour_compare_nothing() {
        let l = lich(&[20, 50, -450]);
        let t = Thresholds::default();
        assert_eq!(
            compare_game(
                &l,
                &rows(&[0, 1]),
                &[],
                Color::White,
                Some(Color::White),
                &t
            ),
            Comparison::default()
        );
        assert_eq!(
            compare_game(&l, &rows(&[0, 1, 2, 3]), &[], Color::White, None, &t),
            Comparison::default()
        );
        // a missing Lichess score on either side of the move skips it
        let gap = vec![Some(Eval::Cp(20)), None, Some(Eval::Cp(-450))];
        let c = compare_game(
            &gap,
            &rows(&[15, 20, 50, -450]),
            &[],
            Color::White,
            Some(Color::White),
            &t,
        );
        assert_eq!(c.lichess_blunders, 0);
    }

    #[test]
    fn s5_11_comparisons_add_up() {
        let mut a = Comparison {
            lichess_blunders: 2,
            agreed: 1,
            mismatches: vec![],
        };
        a.add(Comparison {
            lichess_blunders: 3,
            agreed: 3,
            mismatches: vec![],
        });
        assert_eq!((a.lichess_blunders, a.agreed), (5, 4));
        assert_eq!(a.agreement_percent(), Some(80.0));
        assert_eq!(Comparison::default().agreement_percent(), None);
    }

    #[test]
    fn s5_11_the_lichess_blunder_line_and_black_drops() {
        assert!(is_lichess_blunder(15.0), "15 points is a blunder");
        assert!(!is_lichess_blunder(14.999));
        // Black's drop is the White-side gain
        let d = chance_drop(Color::Black, Eval::Cp(0), Eval::Cp(300));
        assert!((d - (win_chance(Eval::Cp(300)) - 50.0)).abs() < 1e-9, "{d}");
        let d = chance_drop(Color::White, Eval::Cp(0), Eval::Cp(300));
        assert!((d + (win_chance(Eval::Cp(300)) - 50.0)).abs() < 1e-9, "{d}");
        // and the number reaches the mismatch list for a Black blunder
        let l = lich(&[0, 0, 300]);
        let ours = rows(&[0, 0, 0, 0]);
        let c = compare_game(
            &l,
            &ours,
            &[],
            Color::White,
            Some(Color::Black),
            &Thresholds::default(),
        );
        assert_eq!(
            c.mismatches.len(),
            0,
            "ply 1 (Black) 0 -> 0 is nothing, ply 2 is White's"
        );
        let l = lich(&[0, 300]);
        let c = compare_game(
            &l,
            &rows(&[0, 0, 0]),
            &[],
            Color::White,
            Some(Color::Black),
            &Thresholds::default(),
        );
        assert_eq!(c.mismatches.len(), 1);
        assert!((c.mismatches[0].lichess_drop - (win_chance(Eval::Cp(300)) - 50.0)).abs() < 1e-9);
    }

    #[test]
    fn s5_11_the_largest_accepted_eval_is_ten_thousand_pawns() {
        assert_eq!(
            lichess_evals("1. e4 { [%eval 10000] } *"),
            [Some(Eval::Cp(1_000_000))]
        );
        assert_eq!(lichess_evals("1. e4 { [%eval 10000.5] } *"), [None]);
    }
}
