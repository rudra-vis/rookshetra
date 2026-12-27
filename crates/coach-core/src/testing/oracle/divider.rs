//! A port of Lichess's game divider (scalachess `Divider`), written from the piece placement of
//! each FEN alone. The app's own phase rule (Step 10an: an endgame at 6 or fewer pieces besides
//! kings and pawns, an opening before ply 20 or while in book) stays; this port is used only to
//! check and report how far the two agree (Step 10r).
//!
//! Lichess's rule: the middlegame starts at the first position with 10 or fewer pieces besides
//! kings and pawns, or with fewer than 4 pieces on a back rank, or a mixedness score over 150;
//! the endgame starts at the first position with 6 or fewer such pieces; the middlegame counts
//! only if it starts before the endgame.

use crate::model::Fen;
use crate::movefacts::Phase;

/// The pieces of a position: `(file, rank)` with both counted from 0 at White's side, and the
/// FEN letter.
fn pieces(fen: &Fen) -> Vec<((i32, i32), char)> {
    let placement = fen.0.split_whitespace().next().unwrap_or("");
    let mut out = Vec::new();
    for (row, text) in placement.split('/').enumerate() {
        let rank = 7 - i32::try_from(row).unwrap_or(0);
        let mut file = 0;
        for ch in text.chars() {
            if let Some(n) = ch.to_digit(10) {
                file += i32::try_from(n).unwrap_or(0);
            } else {
                out.push(((file, rank), ch));
                file += 1;
            }
        }
    }
    out
}

/// Every piece that is neither a king nor a pawn, both sides together.
fn majors_and_minors(board: &[((i32, i32), char)]) -> usize {
    board
        .iter()
        .filter(|(_, c)| !matches!(c.to_ascii_lowercase(), 'k' | 'p'))
        .count()
}

/// A side has fewer than 4 pieces left on its first rank.
fn backrank_sparse(board: &[((i32, i32), char)]) -> bool {
    let white = board
        .iter()
        .filter(|((_, r), c)| *r == 0 && c.is_ascii_uppercase())
        .count();
    let black = board
        .iter()
        .filter(|((_, r), c)| *r == 7 && c.is_ascii_lowercase())
        .count();
    white < 4 || black < 4
}

/// The score of one 2 x 2 region with `w` White and `b` Black pieces, on row `y` (1 to 7).
fn score(y: i32, w: usize, b: usize) -> i32 {
    match (w, b) {
        (0, 0) => 0,
        (1, 0) => 1 + (8 - y),
        (2, 0) => {
            if y > 2 {
                2 + (y - 2)
            } else {
                0
            }
        }
        (3, 0) | (4, 0) => {
            if y > 1 {
                3 + (y - 1)
            } else {
                0
            }
        }
        (0, 1) => 1 + y,
        (1, 1) => 5 + (4 - y).abs(),
        (2, 1) => 4 + (y - 1),
        (3, 1) => 5 + (y - 1),
        (0, 2) => {
            if y < 6 {
                2 + (6 - y)
            } else {
                0
            }
        }
        (1, 2) => 4 + (7 - y),
        (2, 2) => 7,
        (0, 3) | (0, 4) => {
            if y < 7 {
                3 + (7 - y)
            } else {
                0
            }
        }
        (1, 3) => 5 + (7 - y),
        _ => 0,
    }
}

/// How mixed the two armies are: the sum of the scores of the 49 overlapping 2 x 2 regions.
fn mixedness(board: &[((i32, i32), char)]) -> i32 {
    let mut total = 0;
    for i in 0..49 {
        let (y0, x0) = (i / 7, i % 7);
        let (mut w, mut b) = (0, 0);
        for ((f, r), c) in board {
            if (*f == x0 || *f == x0 + 1) && (*r == y0 || *r == y0 + 1) {
                if c.is_ascii_uppercase() {
                    w += 1;
                } else {
                    b += 1;
                }
            }
        }
        total += score(y0 + 1, w, b);
    }
    total
}

/// The phase of every position of a game, by Lichess's divider; `fens` are the positions before
/// each ply, in order.
pub fn phases(fens: &[Fen]) -> Vec<Phase> {
    let boards: Vec<Vec<((i32, i32), char)>> = fens.iter().map(pieces).collect();
    let mid = boards
        .iter()
        .position(|b| majors_and_minors(b) <= 10 || backrank_sparse(b) || mixedness(b) > 150);
    let end = mid.and_then(|_| boards.iter().position(|b| majors_and_minors(b) <= 6));
    // the middlegame counts only when it starts before the endgame
    let mid = match (mid, end) {
        (Some(m), Some(e)) if m >= e => None,
        (m, _) => m,
    };
    (0..boards.len())
        .map(|i| match (mid, end) {
            (Some(m), _) if i < m => Phase::Opening,
            (None, None) => Phase::Opening,
            (_, Some(e)) if i >= e => Phase::Endgame,
            (Some(_), _) => Phase::Middlegame,
            // no middlegame before an endgame: the opening runs to the endgame
            (None, Some(_)) => Phase::Opening,
        })
        .collect()
}

/// How the app's phase of each move compares with the divider's.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Agreement {
    pub moves: u32,
    pub same: u32,
    /// Moves the app calls an endgame, and how many of them the divider does too.
    pub endgame: u32,
    pub endgame_same: u32,
}

impl Agreement {
    /// Adds one game: the positions before every ply and the app's phase of each of the person's
    /// moves (`(ply, phase)`).
    pub fn add(&mut self, fens: &[Fen], mine: &[(u32, Phase)]) {
        let theirs = phases(fens);
        for (ply, app) in mine {
            let Some(lichess) = usize::try_from(*ply).ok().and_then(|i| theirs.get(i)) else {
                continue;
            };
            self.moves += 1;
            self.same += u32::from(app == lichess);
            if *app == Phase::Endgame {
                self.endgame += 1;
                self.endgame_same += u32::from(*lichess == Phase::Endgame);
            }
        }
    }

    pub fn percent(&self) -> f64 {
        if self.moves == 0 {
            0.0
        } else {
            f64::from(self.same) * 100.0 / f64::from(self.moves)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::START_FEN;

    fn fen(placement: &str) -> Fen {
        Fen(format!("{placement} w - - 0 1"))
    }

    #[test]
    fn the_start_position_is_an_opening_with_no_division() {
        let board = pieces(&Fen(START_FEN.into()));
        assert_eq!(board.len(), 32);
        assert_eq!(majors_and_minors(&board), 14);
        assert!(!backrank_sparse(&board));
        // all 32 pieces stand on their own side: nothing mixed yet
        assert!(mixedness(&board) <= 150, "{}", mixedness(&board));
        assert_eq!(phases(&[Fen(START_FEN.into())]), [Phase::Opening]);
    }

    #[test]
    fn ten_pieces_start_the_middlegame_and_six_the_endgame() {
        // 10 majors and minors (5 a side, no kings): a middlegame; kings and pawns do not count
        let ten = fen("rnbqr3/pppppppp/8/8/8/8/PPPPPPPP/RNBQR3");
        let board = pieces(&ten);
        assert_eq!(majors_and_minors(&board), 10);
        let six = fen("r3k3/pppppppp/8/8/8/8/PPPPPPPP/R3K1BR");
        assert_eq!(majors_and_minors(&pieces(&six)), 4);
        // a game: opening, then 10 pieces (middlegame), then 4 (endgame)
        let game = [Fen(START_FEN.into()), ten.clone(), six];
        assert_eq!(
            phases(&game),
            [Phase::Opening, Phase::Middlegame, Phase::Endgame]
        );
    }

    #[test]
    fn the_back_rank_rule_needs_fewer_than_four_pieces_on_a_side() {
        // White has 4 on its first rank, Black 4 on its own: not sparse
        let four = pieces(&fen("rnbq4/pppppppp/8/8/8/8/PPPPPPPP/RNBQ4"));
        assert!(!backrank_sparse(&four));
        // Black has only 3 left
        let three = pieces(&fen("rnb5/pppppppp/8/8/8/8/PPPPPPPP/RNBQ4"));
        assert!(backrank_sparse(&three));
    }

    #[test]
    fn mixedness_scores_a_lone_piece_by_its_row() {
        // one White piece alone on rank 1 (y = 1 in its regions): each of its 1 or 2 regions
        // scores 1 + (8 - 1) = 8 when alone
        let board = vec![((0, 0), 'R')];
        assert_eq!(mixedness(&board), 8);
        // one Black piece on the 8th rank (y0 = 6, y = 7): 1 + 7 = 8
        assert_eq!(mixedness(&[((0, 7), 'r')]), 1 + 7);
        // a White and a Black piece sharing a region on row y = 4: 5 + |4 - 4|
        let both = vec![((3, 3), 'N'), ((4, 3), 'n')];
        assert!(mixedness(&both) >= 5);
        assert_eq!(score(4, 1, 1), 5);
        assert_eq!(score(1, 1, 1), 8);
        assert_eq!(score(7, 0, 4), 0);
        assert_eq!(score(2, 2, 2), 7);
    }

    #[test]
    fn a_middlegame_that_would_start_after_the_endgame_does_not_count() {
        // the first position is already an endgame (6 or fewer): no middlegame at all
        let endgame = fen("4k3/pppppppp/8/8/8/8/PPPPPPPP/R3K1R1");
        let p = phases(&[endgame.clone(), endgame]);
        assert_eq!(p, [Phase::Endgame, Phase::Endgame]);
    }

    #[test]
    fn agreement_counts_the_moves_and_the_endgames_both_call_an_endgame() {
        let endgame = fen("4k3/pppppppp/8/8/8/8/PPPPPPPP/R3K1R1");
        let fens = vec![Fen(START_FEN.into()), endgame.clone(), endgame];
        let mut a = Agreement::default();
        // the app: opening, endgame, middlegame (ply 2 disagrees)
        a.add(
            &fens,
            &[
                (0, Phase::Opening),
                (1, Phase::Endgame),
                (2, Phase::Middlegame),
            ],
        );
        assert_eq!((a.moves, a.same, a.endgame, a.endgame_same), (3, 2, 1, 1));
        assert!((a.percent() - 66.666).abs() < 0.01);
        // a ply outside the game is not counted
        a.add(&fens, &[(9, Phase::Opening)]);
        assert_eq!(a.moves, 3);
        assert_eq!(Agreement::default().percent(), 0.0);
    }
}
