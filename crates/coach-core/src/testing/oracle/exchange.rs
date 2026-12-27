//! The exchange rule of `docs/grades.md`, as a plain recursive search written apart from
//! `material.rs`: both sides keep taking on one square with their cheapest piece and each may stop
//! when taking loses. Pawn 1, knight and bishop 3, rook 5, queen 9; a pawn that takes onto the
//! last rank becomes a queen (its 8 points count); a king that would be taken back never takes.

use super::board::{Board, Man};
use std::collections::HashMap;

fn value(role: u8) -> i32 {
    match role {
        b'p' => 1,
        b'n' | b'b' => 3,
        b'r' => 5,
        b'q' => 9,
        b'k' => 1000,
        _ => 0,
    }
}

/// The order of "cheapest": knights before bishops, then the lower square.
fn order(role: u8) -> usize {
    b"pnbrqk".iter().position(|r| *r == role).unwrap_or(6)
}

/// The piece on `from` takes on `to`: the board after it and what the capture itself wins,
/// the promotion included. `promotion` is the piece a pawn on the last rank becomes.
fn take(board: &Board, from: usize, to: usize, promotion: u8) -> Option<(Board, i32)> {
    let mover = board.at(from)?;
    let last_rank = if mover.white { 7 } else { 0 };
    let role = if mover.role == b'p' && to / 8 == last_rank {
        promotion
    } else {
        mover.role
    };
    let won = board.at(to).map_or(0, |m| value(m.role)) + value(role) - value(mover.role);
    let mut next = board.clone();
    next.set(from, None);
    next.set(
        to,
        Some(Man {
            white: mover.white,
            role,
        }),
    );
    Some((next, won))
}

/// What `white` can win on `square` from here, never less than 0 (it may leave it alone),
/// always taking with the cheapest piece.
pub fn cheapest_first(board: &Board, square: usize, white: bool) -> i32 {
    let cheapest = board
        .attackers(square, white)
        .into_iter()
        .min_by_key(|from| (board.at(*from).map_or(6, |m| order(m.role)), *from));
    cheapest
        .and_then(|from| take(board, from, square, b'q'))
        .map_or(0, |(next, won)| {
            (won - cheapest_first(&next, square, !white)).max(0)
        })
}

/// The same, but each side may take with any of its pieces: how much "cheapest first" can miss.
pub fn any_order(board: &Board, square: usize, white: bool) -> i32 {
    fn search(
        board: &Board,
        square: usize,
        white: bool,
        seen: &mut HashMap<(Board, bool), i32>,
    ) -> i32 {
        if let Some(known) = seen.get(&(board.clone(), white)) {
            return *known;
        }
        let mut best = 0;
        for from in board.attackers(square, white) {
            if let Some((next, won)) = take(board, from, square, b'q') {
                best = best.max(won - search(&next, square, !white, seen));
            }
        }
        seen.insert((board.clone(), white), best);
        best
    }
    search(board, square, white, &mut HashMap::new())
}

/// What a given capture nets: the move is made (it may lose), then the other side answers with
/// `reply`. `en_passant` is the square of a pawn taken in passing.
pub fn of_capture(
    board: &Board,
    from: usize,
    to: usize,
    promotion: Option<u8>,
    en_passant: Option<usize>,
    reply: fn(&Board, usize, bool) -> i32,
) -> Option<i32> {
    let white = board.at(from)?.white;
    let mut before = board.clone();
    let passing = en_passant.map(|s| {
        let won = before.at(s).map_or(0, |m| value(m.role));
        before.set(s, None);
        won
    });
    let (next, won) = take(&before, from, to, promotion.unwrap_or(b'q'))?;
    Some(won + passing.unwrap_or(0) - reply(&next, to, !white))
}

#[cfg(test)]
mod tests {
    use super::super::board::name;
    use super::*;

    fn sq(text: &str) -> usize {
        (0..64).find(|s| name(*s) == text).unwrap()
    }

    fn board(fen: &str) -> Board {
        Board::from_fen(fen).unwrap()
    }

    #[test]
    fn s10al_7_cheapest_first_takes_and_stops_like_the_rule() {
        // a knight defended by a pawn, attacked by a pawn: still taken, 3 for 1
        let b = board("4k3/8/8/3p4/2p1N3/8/3P4/4K3 b - - 0 1");
        assert_eq!(cheapest_first(&b, sq("e4"), false), 3);
        // a defended pawn attacked by a queen: leave it
        let b = board("4k3/8/2p5/3p4/8/8/8/3QK3 w - - 0 1");
        assert_eq!(cheapest_first(&b, sq("d5"), true), 0);
        // the king takes only when nothing takes back
        let b = board("8/8/4k3/3p4/8/8/8/3RK3 b - - 0 1");
        assert_eq!(
            of_capture(&b, sq("d1"), sq("d5"), None, None, cheapest_first),
            Some(-4)
        );
    }

    #[test]
    fn s10al_7_a_capture_that_promotes_wins_the_new_queen_too() {
        let b = board("r6k/1P6/8/8/8/8/8/7K w - - 0 1");
        assert_eq!(cheapest_first(&b, sq("a8"), true), 13);
        // taken back at once: a rook for a pawn
        let b = board("rr5k/1P6/8/8/8/8/8/7K w - - 0 1");
        assert_eq!(
            of_capture(&b, sq("b7"), sq("a8"), Some(b'q'), None, cheapest_first),
            Some(4)
        );
    }

    #[test]
    fn s10al_7_en_passant_takes_the_pawn_beside() {
        let b = board("4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 1");
        let won = of_capture(&b, sq("e5"), sq("d6"), None, Some(sq("d5")), cheapest_first);
        assert_eq!(won, Some(1));
    }

    #[test]
    fn s10al_7_another_order_can_beat_cheapest_first() {
        // The queen is cheaper than the king, but moving it opens the rook on a5. Taking the
        // rook on d5 with the king keeps that line shut.
        let b = board("8/8/2K5/rQ1r4/8/8/6k1/8 w - - 0 1");
        assert_eq!(cheapest_first(&b, sq("d5"), true), 1);
        assert_eq!(any_order(&b, sq("d5"), true), 5);
    }
}
