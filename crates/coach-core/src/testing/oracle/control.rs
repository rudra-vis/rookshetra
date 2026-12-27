//! Square control counted two other ways than `control.rs`: by walking the second board square by
//! square, and by letting shakmaty's legal move generator capture a dummy enemy piece put on the
//! square. A queen, rook or bishop behind one that counts is found by lifting the front one.

use super::board::{Board, Man};
use shakmaty::{CastlingMode, Chess, Color, Position, Setup, Square};

fn is_slider(role: u8) -> bool {
    matches!(role, b'q' | b'r' | b'b')
}

/// Every piece of `white` that covers `square`, batteries included, with the board it covers it
/// on (the board with the queens, rooks and bishops in front of it lifted).
pub fn covering(board: &Board, square: usize, white: bool) -> Vec<(usize, Board)> {
    let mut found: Vec<(usize, Board)> = Vec::new();
    let mut now = board.clone();
    // a side has at most 16 pieces, so that many rounds reach the last one
    for _ in 0..16 {
        let new: Vec<usize> = now
            .attackers(square, white)
            .into_iter()
            .filter(|from| found.iter().all(|(f, _)| f != from))
            .collect();
        found.extend(new.iter().map(|from| (*from, now.clone())));
        let lift: Vec<usize> = new
            .into_iter()
            .filter(|from| now.at(*from).is_some_and(|m| is_slider(m.role)))
            .collect();
        if lift.is_empty() {
            break;
        }
        for from in lift {
            now.set(from, None);
        }
    }
    found
}

/// Why a covering piece could not really capture on the square in this very position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Limit {
    /// Moving it would leave its own king attacked.
    Pin,
    /// It is the king and the square is defended.
    King,
    /// Its side is in check and this capture does not answer it.
    Check,
}

impl Limit {
    pub fn words(self) -> &'static str {
        match self {
            Limit::Pin => "a pinned piece",
            Limit::King => "the king onto a defended square",
            Limit::Check => "its side is in check",
        }
    }
}

/// What the real captures say about one square and colour.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Captures {
    /// Distinct pieces that legally capture the dummy, batteries lifted.
    pub legal: usize,
    /// Covering pieces that the rules stop in this position, found by geometry.
    pub stopped: Vec<(usize, Limit)>,
}

/// The pieces of `white` that can legally capture a dummy enemy piece on `square`. `None` when
/// the square holds a king (no dummy can stand in for it) or the dummy board is not a position
/// shakmaty accepts.
pub fn captures(board: &Board, square: usize, white: bool) -> Option<Captures> {
    if board.at(square).is_some_and(|m| m.role == b'k') {
        return None;
    }
    // a dummy that gives no check, so that it does not itself restrict the captures
    let dummy = (*b"nbrq").into_iter().find_map(|role| {
        let mut with = board.clone();
        with.set(
            square,
            Some(Man {
                white: !white,
                role,
            }),
        );
        let checks = with.king(white).is_some_and(|k| with.attacks(square, k));
        (!checks).then_some(with)
    })?;
    let was_in_check = dummy.in_check(white);
    let mut stopped = Vec::new();
    let mut legal: Vec<usize> = Vec::new();
    let mut lifted = dummy;
    for _ in 0..16 {
        let found = captures_now(&lifted, square, white)?;
        legal.extend(
            found
                .iter()
                .filter(|f| !legal.contains(f))
                .collect::<Vec<_>>(),
        );
        let lift: Vec<usize> = lifted
            .attackers(square, white)
            .into_iter()
            .filter(|from| lifted.at(*from).is_some_and(|m| is_slider(m.role)))
            .collect();
        if lift.is_empty() {
            break;
        }
        for from in lift {
            lifted.set(from, None);
        }
    }
    let mut with = board.clone();
    with.set(
        square,
        Some(Man {
            white: !white,
            role: b'n',
        }),
    );
    for (from, on) in covering(&with, square, white) {
        let mut after = on.clone();
        let man = after.at(from);
        after.set(from, None);
        after.set(square, man);
        if after.in_check(white) {
            let limit = if was_in_check {
                Limit::Check
            } else if man.is_some_and(|m| m.role == b'k') {
                Limit::King
            } else {
                Limit::Pin
            };
            stopped.push((from, limit));
        }
    }
    Some(Captures {
        legal: legal.len(),
        stopped,
    })
}

/// The origin squares of the legal captures onto `square` with `white` to move.
fn captures_now(board: &Board, square: usize, white: bool) -> Option<Vec<usize>> {
    let mut setup = Setup::empty();
    for s in 0..64 {
        if let Some(man) = board.at(s) {
            let role = shakmaty::Role::from_char(char::from(man.role))?;
            let color = if man.white {
                Color::White
            } else {
                Color::Black
            };
            setup
                .board
                .set_piece_at(Square::new(u32::try_from(s).ok()?), role.of(color));
        }
    }
    setup.turn = if white { Color::White } else { Color::Black };
    // a dummy can make more material, or checks, than a real game could: both are let through.
    // Written as matches, since shakmaty's error is too large to pass through closures.
    let pos = match setup.position::<Chess>(CastlingMode::Standard) {
        Ok(pos) => pos,
        Err(first) => match first.ignore_too_much_material() {
            Ok(pos) => pos,
            Err(second) => second.ignore_impossible_check().ok()?,
        },
    };
    let mut from: Vec<usize> = pos
        .legal_moves()
        .iter()
        .filter(|m| m.is_capture() && !m.is_en_passant() && usize::from(m.to()) == square)
        .filter_map(|m| m.from().map(usize::from))
        .collect();
    from.sort_unstable();
    from.dedup();
    Some(from)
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
    fn s10al_8_a_rook_behind_a_rook_covers_too() {
        let b = board("4k3/8/8/3p4/8/8/3R4/3RK3 w - - 0 1");
        // d2, d1 behind it and no other piece
        assert_eq!(covering(&b, sq("d5"), true).len(), 2);
        let real = captures(&b, sq("d5"), true).unwrap();
        assert_eq!((real.legal, real.stopped.len()), (2, 0));
    }

    #[test]
    fn s10al_8_a_pinned_piece_covers_by_counting_and_cannot_capture() {
        // the knight on d2 is pinned against the king by the bishop on b4
        let b = board("4k3/8/8/8/1b2p3/8/3N4/4K3 w - - 0 1");
        assert_eq!(covering(&b, sq("e4"), true).len(), 1);
        let real = captures(&b, sq("e4"), true).unwrap();
        assert_eq!(real.legal, 0);
        assert_eq!(real.stopped, vec![(sq("d2"), Limit::Pin)]);
    }

    #[test]
    fn s10al_8_the_king_cannot_take_a_defended_piece_and_check_limits_captures() {
        let b = board("4k3/8/8/8/8/5p2/4p3/4K3 w - - 0 1");
        let real = captures(&b, sq("e2"), true).unwrap();
        assert_eq!(real.stopped, vec![(sq("e1"), Limit::King)]);
        // in check from the rook on e8: the knight's capture elsewhere does not answer it
        let b = board("4r1k1/8/8/3p4/8/2N5/8/4K3 w - - 0 1");
        let real = captures(&b, sq("d5"), true).unwrap();
        assert_eq!(real.stopped, vec![(sq("c3"), Limit::Check)]);
        assert_eq!(captures(&b, sq("e1"), true), None);
    }
}
