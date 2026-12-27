//! Win chance and move labels.

use crate::model::{Eval, MoveLabel};

/// Centipawns a forced mate counts as.
pub const MATE_CP: f64 = 1000.0;

/// Lichess's formula: the mover's chance to win, 0 to 100, for a score from the mover's view.
pub fn win_chance_cp(cp: f64) -> f64 {
    50.0 + 50.0 * (2.0 / (1.0 + (-0.003_682_08 * cp).exp()) - 1.0)
}

/// Win chance for an engine score. A winning mate counts as +1000 cp, a losing one as -1000 cp.
pub fn win_chance(eval: Eval) -> f64 {
    match eval {
        Eval::Cp(cp) => win_chance_cp(f64::from(cp)),
        Eval::Mate(n) if n > 0 => win_chance_cp(MATE_CP),
        Eval::Mate(_) => win_chance_cp(-MATE_CP),
    }
}

/// How many win-chance points a move must give up for each label.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Thresholds {
    pub inaccuracy: f64,
    pub mistake: f64,
    pub blunder: f64,
}

impl Default for Thresholds {
    /// 10, 20 and 30 points.
    fn default() -> Self {
        Self {
            inaccuracy: 10.0,
            mistake: 20.0,
            blunder: 30.0,
        }
    }
}

/// Win chance as the grades see it: a forced mate for the side to move is 100, a forced mate
/// against it is 0 (Step 10x). Puzzle labels keep `win_chance`, where a mate is only 1000 cp
/// (97.55) and the 97/3 mute hides it.
pub fn grade_chance(eval: Eval) -> f64 {
    match eval {
        Eval::Cp(cp) => win_chance_cp(f64::from(cp)),
        Eval::Mate(n) if n > 0 => 100.0,
        Eval::Mate(_) => 0.0,
    }
}

/// Every number behind the ten move grades (Steps 10a and 10x), in win-chance points unless
/// noted. Changing a default needs the author's ok (docs/grades.md has the rules and the source of
/// the bands). The puzzle labels keep `labels` (10 / 20 / 30 and the 97/3 mute) and never read
/// the rest, so puzzles do not change when a grade number does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GradeThresholds {
    /// The puzzle labels Inaccuracy, Mistake and Blunder, kept under each graded move.
    pub labels: Thresholds,
    /// Inaccuracy: a move that gives up at least this much (chess.com's band, 5).
    pub inaccuracy: f64,
    /// Mistake: at least this much (10).
    pub mistake: f64,
    /// Blunder: at least this much (20).
    pub blunder: f64,
    /// Excellent: a loss under this (2); a loss from there to `inaccuracy` is Good.
    pub excellent: f64,
    /// A position is decided when the mover's chance before the move is at least this, or at
    /// most 100 minus this (90).
    pub decided: f64,
    /// Decided positions: material behind the best line that makes an Inaccuracy (3) ...
    pub decided_inaccuracy_material: i32,
    /// ... and a Mistake (5).
    pub decided_mistake_material: i32,
    /// Miss by mate: a mate in this many moves or fewer (3) that is made `miss_mate_slower` moves
    /// longer, or lost, while the mover still has `miss_mate_after` or more.
    pub short_mate: u32,
    pub miss_mate_slower: u32,
    pub miss_mate_after: f64,
    /// A longer mate that is let go, or made this many moves longer, is an Inaccuracy (6).
    pub long_mate_slower: u32,
    /// A mate this many moves slower is still Excellent (1; 2 for a mate in more than
    /// `short_mate`); anything slower but not graded above is Good.
    pub mate_excellent_short: u32,
    pub mate_excellent_long: u32,
    /// Miss by gift: the opponent's last move gave up at least `gift_min`; this move gives back
    /// at least `gift_share` of it and at least `gift_min`; and the mover ends no more than
    /// `gift_slack` below where he stood before the gift.
    pub gift_min: f64,
    pub gift_share: f64,
    pub gift_slack: f64,
    /// Miss by material: the best line ends this much ahead of the played line (3), the loss is
    /// at least `miss_loss` (10).
    pub miss_material: i32,
    pub miss_loss: f64,
    /// Brilliant: material left to be taken after the move (2), win chance after (50), and how
    /// much worse the runner-up is (5).
    pub brilliant_material: i32,
    pub brilliant_after_min: f64,
    pub brilliant_gap: f64,
    /// Great: how much worse the runner-up is (10); a capture that wins this much by itself is
    /// Best, not Great (2).
    pub great_gap: f64,
    pub great_capture: i32,
    /// How many plies of an engine line are played out to count material (8).
    pub line_plies: usize,
}

impl Default for GradeThresholds {
    /// The Step 10x numbers, approved by the author on 2026-11-23.
    fn default() -> Self {
        Self {
            labels: Thresholds::default(),
            inaccuracy: 5.0,
            mistake: 10.0,
            blunder: 20.0,
            excellent: 2.0,
            decided: 90.0,
            decided_inaccuracy_material: 3,
            decided_mistake_material: 5,
            short_mate: 3,
            miss_mate_slower: 3,
            miss_mate_after: 50.0,
            long_mate_slower: 6,
            mate_excellent_short: 1,
            mate_excellent_long: 2,
            gift_min: 10.0,
            gift_share: 0.5,
            gift_slack: 5.0,
            miss_material: 3,
            miss_loss: 10.0,
            brilliant_material: 2,
            brilliant_after_min: 50.0,
            brilliant_gap: 5.0,
            great_gap: 10.0,
            great_capture: 2,
            line_plies: 8,
        }
    }
}

/// Label for a move that gave up win-chance points (mover's view), or none, with the default
/// thresholds. No label when the mover was already clearly winning or losing before the move.
pub fn label(before: f64, after: f64) -> Option<MoveLabel> {
    label_with(before, after, &Thresholds::default())
}

/// `label` with thresholds from the config.
pub fn label_with(before: f64, after: f64, t: &Thresholds) -> Option<MoveLabel> {
    if !(3.0..=97.0).contains(&before) {
        return None;
    }
    let drop = before - after;
    if drop >= t.blunder {
        Some(MoveLabel::Blunder)
    } else if drop >= t.mistake {
        Some(MoveLabel::Mistake)
    } else if drop >= t.inaccuracy {
        Some(MoveLabel::Inaccuracy)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 0.001
    }

    #[test]
    fn s1_13_win_chance_at_known_centipawn_values() {
        assert!(near(win_chance_cp(0.0), 50.0));
        // expected values computed independently with Python's math.exp
        assert!(near(win_chance_cp(100.0), 59.1026));
        assert!(near(win_chance_cp(-100.0), 40.8974));
        assert!(near(win_chance_cp(300.0), 75.1126));
        assert!(near(win_chance_cp(-300.0), 24.8874));
    }

    #[test]
    fn win_chance_is_symmetric_and_mate_is_one_thousand_cp() {
        assert!(near(
            win_chance(Eval::Cp(250)) + win_chance(Eval::Cp(-250)),
            100.0
        ));
        assert!(near(win_chance(Eval::Mate(3)), win_chance_cp(1000.0)));
        assert!(near(win_chance(Eval::Mate(-1)), win_chance_cp(-1000.0)));
        assert!(near(win_chance(Eval::Mate(0)), win_chance_cp(-1000.0)));
    }

    #[test]
    fn s10x_3_grades_see_a_mate_as_100_and_0_and_labels_do_not() {
        assert!(near(grade_chance(Eval::Mate(9)), 100.0));
        assert!(near(grade_chance(Eval::Mate(1)), 100.0));
        assert!(near(grade_chance(Eval::Mate(-3)), 0.0));
        assert!(near(grade_chance(Eval::Mate(0)), 0.0));
        assert!(near(grade_chance(Eval::Cp(120)), win_chance_cp(120.0)));
        // the puzzle scale is unchanged: a mate is 1000 cp, 97.55
        assert!(win_chance(Eval::Mate(1)) < 97.6 && win_chance(Eval::Mate(1)) > 97.5);
    }

    #[test]
    fn labels_follow_the_thresholds() {
        assert_eq!(label(60.0, 51.0), None);
        assert_eq!(label(60.0, 50.0), Some(MoveLabel::Inaccuracy));
        assert_eq!(label(60.0, 40.0), Some(MoveLabel::Mistake));
        assert_eq!(label(60.0, 30.0), Some(MoveLabel::Blunder));
    }

    #[test]
    fn s5_2_label_with_uses_the_given_thresholds() {
        let t = Thresholds {
            inaccuracy: 5.0,
            mistake: 8.0,
            blunder: 12.0,
        };
        assert_eq!(label_with(60.0, 56.0, &t), None);
        assert_eq!(label_with(60.0, 55.0, &t), Some(MoveLabel::Inaccuracy));
        assert_eq!(label_with(60.0, 52.0, &t), Some(MoveLabel::Mistake));
        assert_eq!(label_with(60.0, 48.0, &t), Some(MoveLabel::Blunder));
        assert_eq!(
            label_with(60.0, 48.0, &Thresholds::default()),
            Some(MoveLabel::Inaccuracy)
        );
    }

    #[test]
    fn no_label_when_the_game_was_already_decided() {
        assert_eq!(label(97.5, 20.0), None);
        assert_eq!(label(2.5, 0.0), None);
        assert_eq!(label(97.0, 60.0), Some(MoveLabel::Blunder));
        assert_eq!(label(3.0, 0.0), None); // inside the band, but only 3 points to lose
    }
}
