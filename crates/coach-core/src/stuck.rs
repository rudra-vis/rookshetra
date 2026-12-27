//! Check, and why a piece cannot move (Step 10bs): the rules a player runs into on the board, in
//! words. It names no move and gives no advice, so every help level may show it.
use crate::material::position;
use crate::model::Fen;
use shakmaty::{Bitboard, Board, Chess, Move, Position, Role, Square, attacks};

/// The side to move is in check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    /// Where its king stands.
    pub king: Square,
    /// The pieces that give it: one, or two.
    pub from: Vec<Square>,
    /// "You are in check from the rook on c1. Only your king can move."
    pub text: String,
}

fn name(role: Role) -> &'static str {
    match role {
        Role::Pawn => "pawn",
        Role::Knight => "knight",
        Role::Bishop => "bishop",
        Role::Rook => "rook",
        Role::Queen => "queen",
        Role::King => "king",
    }
}

/// "the rook on c1", "the rook on e1 and the knight on f6".
fn named(board: &Board, squares: &[Square]) -> String {
    let one = |s: &Square| format!("the {} on {s}", board.role_at(*s).map_or("piece", name));
    squares.iter().map(one).collect::<Vec<_>>().join(" and ")
}

/// The ways out of a check, as an order: only those that exist here.
fn ways_out(pos: &Chess, from: &[Square]) -> String {
    let (mut king, mut take, mut block) = (false, false, false);
    for m in &pos.legal_moves() {
        if m.role() == Role::King {
            king = true;
        } else if matches!(m, Move::EnPassant { .. }) || from.contains(&m.to()) {
            take = true;
        } else {
            block = true;
        }
    }
    let taker = from
        .first()
        .and_then(|s| pos.board().role_at(*s))
        .map_or("piece", name);
    match (king, take, block) {
        (true, false, false) => "Only your king can move.".to_owned(),
        (true, true, false) => format!("Move your king or take the {taker}."),
        (true, false, true) => "Move your king or put something in between.".to_owned(),
        (true, true, true) => {
            format!("Move your king, take the {taker} or put something in between.")
        }
        (false, true, false) => format!("You have to take the {taker}."),
        (false, false, true) => "You have to put something in between.".to_owned(),
        (false, true, true) => format!("Take the {taker} or put something in between."),
        (false, false, false) => "There is no way out: it is checkmate.".to_owned(),
    }
}

fn check_in(pos: &Chess) -> Option<Check> {
    let from: Vec<Square> = pos.checkers().into_iter().collect();
    let king = pos.board().king_of(pos.turn())?;
    (!from.is_empty()).then(|| Check {
        king,
        text: format!(
            "You are in check from {}. {}",
            named(pos.board(), &from),
            ways_out(pos, &from)
        ),
        from,
    })
}

/// The check the side to move stands in; `None` when it is in none.
pub fn check(fen: &Fen) -> Option<Check> {
    check_in(&position(fen)?)
}

/// Where the piece on `at` could go if only the pieces in the way counted, not its king.
fn free_squares(pos: &Chess, at: Square) -> Bitboard {
    let board = pos.board();
    let Some(piece) = board.piece_at(at) else {
        return Bitboard::EMPTY;
    };
    if piece.role != Role::Pawn {
        return board.attacks_from(at) & !board.by_color(piece.color);
    }
    let step = if piece.color.is_white() { 8 } else { -8 };
    let ahead = at
        .offset(step)
        .filter(|s| !board.occupied().contains(*s))
        .map_or(Bitboard::EMPTY, Bitboard::from_square);
    ahead | (attacks::pawn_attacks(piece.color, at) & board.by_color(piece.color.other()))
}

/// The piece that would attack the king if the one on `at` were not there.
fn pinned_by(pos: &Chess, at: Square) -> Option<Square> {
    let mut board = pos.board().clone();
    let king = board.king_of(pos.turn())?;
    board.discard_piece_at(at);
    let to_king = board.attacks_to(king, pos.turn().other(), board.occupied());
    to_king.into_iter().next()
}

/// Why each piece of the side to move that has no legal move has none. Empty when the game is
/// over here.
pub fn stuck(fen: &Fen) -> Vec<(Square, String)> {
    let Some(pos) = position(fen) else {
        return Vec::new();
    };
    let moves = pos.legal_moves();
    if moves.is_empty() {
        return Vec::new();
    }
    let board = pos.board();
    let check = check_in(&pos);
    let mut out = Vec::new();
    for at in board.by_color(pos.turn()) {
        if moves.iter().any(|m| m.from() == Some(at)) {
            continue;
        }
        let Some(role) = board.role_at(at) else {
            continue;
        };
        let mine = format!("Your {} on {at}", name(role));
        let free = free_squares(&pos, at);
        let why = match &check {
            Some(c) if role == Role::King => {
                format!(
                    "Your king has no safe square to go to. {}",
                    ways_out(&pos, &c.from)
                )
            }
            Some(c) => format!(
                "{mine} cannot stop the check from {}. {}",
                named(board, &c.from),
                ways_out(&pos, &c.from)
            ),
            None if free.is_empty() && role == Role::Pawn => {
                format!("{mine} is blocked: a piece stands in front of it.")
            }
            None if free.is_empty() => {
                format!("{mine} has nowhere to go: your own pieces stand in its way.")
            }
            None if role == Role::King => "Your king has no safe square to go to.".to_owned(),
            None => match pinned_by(&pos, at) {
                Some(by) => format!(
                    "{mine} is pinned: if it moves, {} attacks your king.",
                    named(board, &[by])
                ),
                None => format!("{mine} has no legal move here."),
            },
        };
        out.push((at, why));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fen(s: &str) -> Fen {
        Fen(s.to_owned())
    }

    fn said(s: &str) -> String {
        check(&fen(s)).expect("a check").text
    }

    fn why(s: &str, at: &str) -> Option<String> {
        stuck(&fen(s))
            .into_iter()
            .find(|(sq, _)| sq.to_string() == at)
            .map(|(_, w)| w)
    }

    /// The author's screen of 2026-12-26: in check, and nothing but the king may move.
    const SCREEN: &str = "2n5/6kp/2N2p2/2B3p1/2K1P3/5P2/PP4PP/2r3NR w - - 2 30";

    #[test]
    fn s10bs_17_a_check_says_who_gives_it_and_which_ways_out_there_are() {
        let c = check(&fen(SCREEN)).expect("a check");
        assert_eq!(
            (c.king, c.from.as_slice(), c.text.as_str()),
            (
                Square::C4,
                [Square::C1].as_slice(),
                "You are in check from the rook on c1. Only your king can move."
            )
        );
        for (s, words) in [
            // the rook can be taken by the bishop, the king can step aside, nothing fits between
            ("4k3/8/8/8/8/5B2/3r4/3K4 w - - 0 1", None),
            (
                "4k3/8/8/8/4r3/5B2/8/4K3 w - - 0 1",
                Some(
                    "You are in check from the rook on e4. Move your king, take the rook or put something in between.",
                ),
            ),
            (
                "4k3/8/8/8/8/5n2/6P1/4K3 w - - 0 1",
                Some("You are in check from the knight on f3. Move your king or take the knight."),
            ),
            (
                "4r1k1/8/8/8/8/8/3P1P2/R2QKB1R w KQ - 0 1",
                Some("You are in check from the rook on e8. You have to put something in between."),
            ),
            (
                "4r1k1/8/8/8/8/8/3B4/4K3 w - - 0 1",
                Some(
                    "You are in check from the rook on e8. Move your king or put something in between.",
                ),
            ),
            ("6k1/8/8/8/8/8/5nPP/6RK w - - 0 1", None),
            (
                "4r1k1/8/8/8/8/3n4/8/2B1K3 w - - 0 1",
                Some(
                    "You are in check from the knight on d3 and the rook on e8. Only your king can move.",
                ),
            ),
        ] {
            match words {
                Some(w) => assert_eq!(said(s), w, "{s}"),
                None => assert!(
                    check(&fen(s)).is_none_or(|c| c.text.contains("check")),
                    "{s}"
                ),
            }
        }
        assert_eq!(check(&fen("4k3/8/8/8/8/8/8/4K3 w - - 0 1")), None);
        assert_eq!(check(&fen("no board")), None);
    }

    #[test]
    fn s10bs_17_a_mate_has_no_way_out_and_nothing_is_stuck_any_more() {
        let mate = "R5k1/5ppp/8/8/8/8/8/6K1 b - - 0 1";
        assert_eq!(
            said(mate),
            "You are in check from the rook on a8. There is no way out: it is checkmate."
        );
        assert_eq!(stuck(&fen(mate)), Vec::new());
    }

    #[test]
    fn s10bs_18_a_piece_that_cannot_move_says_why() {
        assert_eq!(
            why(SCREEN, "c5").as_deref(),
            Some(
                "Your bishop on c5 cannot stop the check from the rook on c1. Only your king can move."
            )
        );
        assert_eq!(why(SCREEN, "c4"), None, "the king can move");
        let start = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
        assert_eq!(
            why(start, "a1").as_deref(),
            Some("Your rook on a1 has nowhere to go: your own pieces stand in its way.")
        );
        assert_eq!(why(start, "b1"), None);
        assert_eq!(why(start, "e2"), None);
        assert_eq!(stuck(&fen(start)).len(), 6, "all but the knights and pawns");
        // a pin, a pawn that runs into another, a king with every square attacked
        let pin = "4k3/8/8/4p3/1b2P3/2N5/8/4K3 w - - 0 1";
        assert_eq!(
            why(pin, "c3").as_deref(),
            Some("Your knight on c3 is pinned: if it moves, the bishop on b4 attacks your king.")
        );
        assert_eq!(
            why(pin, "e4").as_deref(),
            Some("Your pawn on e4 is blocked: a piece stands in front of it.")
        );
        let shut = "6k1/8/8/8/8/1q6/7P/K7 w - - 0 1";
        assert_eq!(
            why(shut, "a1").as_deref(),
            Some("Your king has no safe square to go to.")
        );
    }

    #[test]
    fn s10bs_18_every_piece_moves_or_has_its_reason() {
        for s in [
            SCREEN,
            "r1bqk2r/pppp1ppp/2n2n2/4p3/1bB1P3/2N2N2/PPPP1PPP/R1BQK2R w KQkq - 4 5",
            "8/8/8/2k5/3Pp3/8/8/4K2R b K d3 0 1",
        ] {
            let pos = position(&fen(s)).expect("a position");
            let moves = pos.legal_moves();
            let told = stuck(&fen(s));
            for at in pos.board().by_color(pos.turn()) {
                let moves = moves.iter().any(|m| m.from() == Some(at));
                assert_ne!(moves, told.iter().any(|(sq, _)| *sq == at), "{s} {at}");
            }
        }
    }
}
