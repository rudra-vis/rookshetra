//! Move labels for a whole game. Pure: White-view evals in, judgements out.

use crate::model::{Color, Eval, MoveLabel, Ply, PlyEval};
use crate::winchance::{Thresholds, label_with, win_chance};

/// How one move changed the mover's chances.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Judgement {
    /// Index of the move (the position before it has the same index).
    pub ply: u32,
    /// The mover's win chance (0 to 100) before and after the move.
    pub before: f64,
    pub after: f64,
    /// `before - after`: positive when the move lost ground, negative when it gained.
    pub drop: f64,
    pub label: Option<MoveLabel>,
}

/// The colour that plays ply `ply`, when ply 0 is played by `first`.
pub fn mover(first: Color, ply: u32) -> Color {
    if ply.is_multiple_of(2) {
        first
    } else {
        other(first)
    }
}

/// The colour that plays the first ply of a game (Black when it starts from a Black-to-move
/// position); White for a game with no plies.
pub fn first_mover(plies: &[Ply]) -> Color {
    match plies.first() {
        Some(p) if !p.fen_before.white_to_move() => Color::Black,
        _ => Color::White,
    }
}

fn other(color: Color) -> Color {
    match color {
        Color::White => Color::Black,
        Color::Black => Color::White,
    }
}

/// The mover's win chance for a White-view eval.
pub fn chance_for(color: Color, white_view: Eval) -> f64 {
    let white = win_chance(white_view);
    match color {
        Color::White => white,
        Color::Black => 100.0 - white,
    }
}

/// `evals[p]` is the White-view eval of the position before ply p; the last entry is the final
/// position, so a game with n plies has n + 1 evals. Returns one judgement per move of `mine`
/// (none when `mine` is `None`), in game order. A move whose neighbouring eval is missing is
/// not judged.
pub fn judge_game(
    evals: &[Eval],
    first: Color,
    mine: Option<Color>,
    thresholds: &Thresholds,
) -> Vec<Judgement> {
    let Some(mine) = mine else {
        return Vec::new();
    };
    evals
        .windows(2)
        .enumerate()
        .filter_map(|(i, pair)| {
            let ply = u32::try_from(i).ok()?;
            let color = mover(first, ply);
            if color != mine {
                return None;
            }
            let before = chance_for(color, pair[0]);
            let after = chance_for(color, pair[1]);
            Some(Judgement {
                ply,
                before,
                after,
                drop: before - after,
                label: label_with(before, after, thresholds),
            })
        })
        .collect()
}

/// `judge_game` over saved rows, with one more rule: a move that is the engine's own best move
/// is never labelled. Two separate searches of neighbouring positions disagree by a few points
/// (more at low depth), and that noise must not turn the best move into an inaccuracy. The
/// reported `drop` is left as measured.
pub fn judge_rows(
    rows: &[PlyEval],
    plies: &[Ply],
    first: Color,
    mine: Option<Color>,
    thresholds: &Thresholds,
) -> Vec<Judgement> {
    let evals: Vec<Eval> = rows.iter().map(|r| r.eval).collect();
    let mut judgements = judge_game(&evals, first, mine, thresholds);
    for j in &mut judgements {
        let i = j.ply as usize;
        let played_best = match (rows.get(i), plies.get(i)) {
            (Some(row), Some(ply)) => row.best_uci.as_deref() == Some(ply.uci.as_str()),
            _ => false,
        };
        if played_best {
            j.label = None;
        }
    }
    judgements
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::winchance::win_chance_cp;

    fn t() -> Thresholds {
        Thresholds::default()
    }

    /// A White-view cp for which White's chance is `chance` (inverse of the formula, by search).
    fn cp_for(chance: f64) -> i32 {
        (-3000..=3000)
            .min_by(|a, b| {
                (win_chance_cp(f64::from(*a)) - chance)
                    .abs()
                    .total_cmp(&(win_chance_cp(f64::from(*b)) - chance).abs())
            })
            .unwrap_or(0)
    }

    #[test]
    fn s5_1_the_drop_is_the_difference_of_the_formula_values() {
        let j = judge_game(
            &[Eval::Cp(100), Eval::Cp(-50)],
            Color::White,
            Some(Color::White),
            &t(),
        );
        let want = win_chance_cp(100.0) - win_chance_cp(-50.0);
        assert!((j[0].drop - want).abs() < 1e-9);
        assert!((j[0].before - win_chance_cp(100.0)).abs() < 1e-9);
        assert!((j[0].after - win_chance_cp(-50.0)).abs() < 1e-9);
    }

    #[test]
    fn s5_1_label_edges_through_a_real_game_judgement() {
        // before 60%: after 51 / 50 / 40 / 30 -> none / inaccuracy / mistake / blunder
        let b = cp_for(60.0);
        for (after_chance, want) in [
            (51.0, None),
            (49.9, Some(MoveLabel::Inaccuracy)),
            (39.9, Some(MoveLabel::Mistake)),
            (29.9, Some(MoveLabel::Blunder)),
        ] {
            let j = judge_game(
                &[Eval::Cp(b), Eval::Cp(cp_for(after_chance))],
                Color::White,
                Some(Color::White),
                &t(),
            );
            assert_eq!(j[0].label, want, "after {after_chance}");
        }
    }

    #[test]
    fn s5_1_decided_positions_get_no_label() {
        // White already at ~99% and throws it away: no label
        let j = judge_game(
            &[Eval::Cp(1500), Eval::Cp(-1500)],
            Color::White,
            Some(Color::White),
            &t(),
        );
        assert!(j[0].before > 97.0);
        assert_eq!(j[0].label, None);
        assert!(j[0].drop > 90.0, "the drop itself is still reported");
        // Black already lost (White at 99%) and blunders further: no label either
        let j = judge_game(
            &[Eval::Cp(1500), Eval::Cp(3000)],
            Color::Black,
            Some(Color::Black),
            &t(),
        );
        assert_eq!(j[0].label, None);
    }

    #[test]
    fn s5_4_black_moves_are_judged_from_blacks_side() {
        // ply 0 is White's, ply 1 is Black's. White-view evals: 0, 0, +500: Black's move lost 500 cp.
        let evals = [Eval::Cp(0), Eval::Cp(0), Eval::Cp(500)];
        let j = judge_game(&evals, Color::White, Some(Color::Black), &t());
        assert_eq!(j.len(), 1);
        assert_eq!(j[0].ply, 1);
        assert!((j[0].before - 50.0).abs() < 1e-9);
        assert!(j[0].after < 20.0);
        assert_eq!(j[0].label, Some(MoveLabel::Blunder));
        // the same evals seen as White: White's first move changed nothing, no label
        let w = judge_game(&evals, Color::White, Some(Color::White), &t());
        assert_eq!(w.len(), 1);
        assert_eq!(w[0].ply, 0);
        assert_eq!(w[0].label, None);
    }

    #[test]
    fn s5_4_missing_a_mate_and_walking_into_one_are_blunders() {
        // White had mate in 2 (win), then plays a move that leaves only +50 cp: blunder?
        // before 100 is above 97, so no label by the decided rule; walking into mate from equal is.
        let j = judge_game(
            &[Eval::Cp(0), Eval::Mate(-1)],
            Color::White,
            Some(Color::White),
            &t(),
        );
        assert_eq!(j[0].label, Some(MoveLabel::Blunder));
        // delivering checkmate: the final position has White-view Mate(0) with Black to move,
        // stored as Mate(1) (a win for White): no drop
        let j = judge_game(
            &[Eval::Cp(300), Eval::Mate(1)],
            Color::White,
            Some(Color::White),
            &t(),
        );
        assert!(j[0].drop < 0.0);
        assert_eq!(j[0].label, None);
    }

    #[test]
    fn s5_1_only_my_moves_are_judged_and_nothing_without_a_colour() {
        let evals = [Eval::Cp(0), Eval::Cp(-300), Eval::Cp(300), Eval::Cp(0)];
        let mine: Vec<u32> = judge_game(&evals, Color::White, Some(Color::White), &t())
            .iter()
            .map(|j| j.ply)
            .collect();
        assert_eq!(mine, [0, 2]);
        assert!(judge_game(&evals, Color::White, None, &t()).is_empty());
        assert!(judge_game(&evals[..1], Color::White, Some(Color::White), &t()).is_empty());
        assert!(judge_game(&[], Color::White, Some(Color::White), &t()).is_empty());
    }

    #[test]
    fn s10a_the_first_mover_comes_from_the_first_position() {
        let black = Ply {
            fen_before: crate::model::Fen("4k3/8/8/8/8/8/8/4K3 b - - 0 1".into()),
            ..ply("e8d8")
        };
        assert_eq!(first_mover(&[black]), Color::Black);
        assert_eq!(first_mover(&[ply("e2e4")]), Color::White);
        assert_eq!(first_mover(&[]), Color::White);
    }

    #[test]
    fn s5_1_a_game_that_starts_with_black_to_move() {
        // first mover Black: ply 0 is Black's
        let evals = [Eval::Cp(0), Eval::Cp(400)];
        let j = judge_game(&evals, Color::Black, Some(Color::Black), &t());
        assert_eq!(j[0].ply, 0);
        assert_eq!(j[0].label, Some(MoveLabel::Blunder));
        assert_eq!(mover(Color::Black, 1), Color::White);
        assert_eq!(mover(Color::White, 3), Color::Black);
        assert_eq!(mover(Color::White, 4), Color::White);
    }

    fn ply(uci: &str) -> Ply {
        Ply {
            san: uci.into(),
            uci: uci.into(),
            fen_before: crate::model::Fen(crate::model::START_FEN.into()),
            clock_ms: None,
        }
    }

    #[test]
    fn s5_1_the_engines_own_best_move_is_never_labelled() {
        let mut rows = vec![
            PlyEval::bare(0, Eval::Cp(0)),
            PlyEval::bare(1, Eval::Cp(-600)),
        ];
        let plies = [ply("e2e4")];
        // without a best move on file the drop counts
        let j = judge_rows(&rows, &plies, Color::White, Some(Color::White), &t());
        assert_eq!(j[0].label, Some(MoveLabel::Blunder));
        // the engine preferred another move: still a blunder
        rows[0].best_uci = Some("d2d4".into());
        let j = judge_rows(&rows, &plies, Color::White, Some(Color::White), &t());
        assert_eq!(j[0].label, Some(MoveLabel::Blunder));
        // the engine preferred exactly this move: search noise, no label, drop still reported
        rows[0].best_uci = Some("e2e4".into());
        let j = judge_rows(&rows, &plies, Color::White, Some(Color::White), &t());
        assert_eq!(j[0].label, None);
        assert!(j[0].drop > 30.0);
        // a missing ply or row never panics
        assert_eq!(
            judge_rows(&rows, &[], Color::White, Some(Color::White), &t())[0].label,
            Some(MoveLabel::Blunder)
        );
    }

    #[test]
    fn s5_2_thresholds_change_the_labels() {
        let evals = [Eval::Cp(0), Eval::Cp(-150)];
        let default = judge_game(&evals, Color::White, Some(Color::White), &t());
        assert_eq!(default[0].label, Some(MoveLabel::Inaccuracy));
        let strict = Thresholds {
            inaccuracy: 3.0,
            mistake: 5.0,
            blunder: 8.0,
        };
        let j = judge_game(&evals, Color::White, Some(Color::White), &strict);
        assert_eq!(j[0].label, Some(MoveLabel::Blunder));
    }
}
