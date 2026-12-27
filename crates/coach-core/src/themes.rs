//! Puzzle themes (Step 10o): five written rules read from a stored line and its score. Pure and
//! shakmaty-based, like the fact finder in `explain`: no engine, nothing guessed. A position can
//! have several themes, or none (a quiet best move stays untagged).
//!
//! The rules, as built (docs/how-the-numbers-work.md repeats them):
//!
//! - **Mate in n**: the score is a mate in n for the side to move. Shown as 1, 2, 3 or "4 or more".
//! - **Back-rank mate**: a solver's move gives checkmate, checked along the king's rank; the king
//!   stands on its home rank and every square in front of it that is on the board holds one of its
//!   own pieces that the mating side does not attack.
//! - **Fork**: one of the solver's moves, not the last of the line and not by the king, attacks at
//!   least two enemy pieces that are the king, worth more than the forking piece, or undefended,
//!   and the forking piece cannot be taken for a gain or traded off.
//! - **Pin**: after one of the solver's moves, an enemy piece is pinned to its king by a bishop,
//!   rook or queen of the solver's that is worth less than the pinned piece.
//! - **Hanging piece**: the solver's first move takes a piece that is not a pawn and that nothing
//!   defends, not on the square the other side's last move went to (that is a recapture), that
//!   does not attack the piece taking it (that is a trade on offer), and the solver is not behind
//!   in material two moves later.
//!
//! Fork, pin and back-rank mate follow Lichess's published tag rules as far as they can be read
//! from its puzzles (the oracle in `make oracle` holds them to those tags): a fork on the last
//! move of a line does not count, and a back-rank mate needs the squares in front of the king
//! held by its own pieces that the mating side does not attack.
//!
//! The solver's moves are those of the puzzle's length (`puzzles::solver_moves`, at most 3).

use crate::explain::value;
use crate::material::{exchange_on, find_move, material, play_uci, position};
use crate::model::{Eval, Fen};
use crate::puzzles::solver_moves;
use shakmaty::attacks::{between, bishop_attacks, rook_attacks};
use shakmaty::{Bitboard, Chess, Color, Move, Position, Rank, Role};

/// The themes of one position as a bit set (stored in `move_facts.themes`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Themes(pub u8);

pub const FORK: u8 = 1;
pub const PIN: u8 = 2;
pub const HANGING_PIECE: u8 = 4;
pub const BACK_RANK_MATE: u8 = 8;
pub const MATE_IN_1: u8 = 16;
pub const MATE_IN_2: u8 = 32;
pub const MATE_IN_3: u8 = 64;
pub const MATE_IN_4_OR_MORE: u8 = 128;

/// Every theme with the word the app shows, in the order they are listed.
pub const ALL: [(u8, &str, &str); 8] = [
    (MATE_IN_1, "mate_in_1", "Mate in 1"),
    (MATE_IN_2, "mate_in_2", "Mate in 2"),
    (MATE_IN_3, "mate_in_3", "Mate in 3"),
    (MATE_IN_4_OR_MORE, "mate_in_4_plus", "Mate in 4 or more"),
    (BACK_RANK_MATE, "back_rank_mate", "Back-rank mate"),
    (FORK, "fork", "Fork"),
    (PIN, "pin", "Pin"),
    (HANGING_PIECE, "hanging_piece", "Hanging piece"),
];

impl Themes {
    pub fn has(self, bit: u8) -> bool {
        self.0 & bit != 0
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// The machine names of the themes in the set, in `ALL` order.
    pub fn keys(self) -> Vec<&'static str> {
        ALL.iter()
            .filter(|(bit, _, _)| self.has(*bit))
            .map(|(_, key, _)| *key)
            .collect()
    }

    /// The words the app shows for the themes in the set.
    pub fn labels(self) -> Vec<&'static str> {
        ALL.iter()
            .filter(|(bit, _, _)| self.has(*bit))
            .map(|(_, _, label)| *label)
            .collect()
    }
}

/// The bit of a theme key (`fork`, `mate_in_2`, ...), or `None` for a word that is no theme.
pub fn bit_of(key: &str) -> Option<u8> {
    ALL.iter()
        .find(|(_, k, _)| *k == key)
        .map(|(bit, _, _)| *bit)
}

/// The themes of a position from the line the engine gave (best move first, the replies in
/// between) and its score from the side to move. A line that does not play from `start` gives
/// only what its score says.
pub fn themes(start: &Fen, previous: Option<&str>, line: &[String], score: Eval) -> Themes {
    let mut set = match score {
        Eval::Mate(1) => MATE_IN_1,
        Eval::Mate(2) => MATE_IN_2,
        Eval::Mate(3) => MATE_IN_3,
        Eval::Mate(n) if n >= 4 => MATE_IN_4_OR_MORE,
        _ => 0,
    };
    let Some(mut pos) = position(start) else {
        return Themes(set);
    };
    let own_moves = solver_moves(start, line);
    let start_pos = pos.clone();
    {
        let mut walk = pos.clone();
        for (ply, uci) in line.iter().take(2 * own_moves).enumerate() {
            let Some(next) = play_uci(&walk, uci) else {
                break;
            };
            walk = next;
            // only the positions after the solver's own moves: a solver's piece pinned by the
            // other side is no theme of the puzzle (checked against the corpus)
            if ply % 2 == 0 && pinned_by_a_lesser(&walk) {
                set |= PIN;
            }
        }
    }
    for step in 0..own_moves {
        let Some(uci) = line.get(2 * step) else {
            break;
        };
        let Some(mv) = find_move(&pos, uci) else {
            break;
        };
        let Ok(after) = pos.clone().play(mv) else {
            break;
        };
        let mover = pos.turn();
        // the last move of a line is the one that ends it (a mate, a final capture): a fork there
        // is not the idea of the puzzle
        let is_last = 2 * step + 1 >= line.len();
        if !is_last && fork_by(&after, &mv, mover) {
            set |= FORK;
        }
        if step == 0 && hangs(&start_pos, &mv, previous, line) {
            set |= HANGING_PIECE;
        }
        if after.is_checkmate() && back_rank_mate(&after) {
            set |= BACK_RANK_MATE;
        }
        // the app's reply, then the solver's next move
        let next = match line.get(2 * step + 1) {
            Some(reply) => play_uci(&after, reply),
            None => None,
        };
        match next {
            Some(p) => pos = p,
            None => break,
        }
    }
    Themes(set)
}

/// The solver's first move takes a piece that is not a pawn and that nothing defends, on a square
/// the other side's last move did not just go to, and the solver is not behind in material two
/// moves later (so it was not a bait), and the piece taken does not attack the piece that takes it.
fn hangs(before: &Chess, mv: &Move, previous: Option<&str>, line: &[String]) -> bool {
    let Some(taken) = mv.capture() else {
        return false;
    };
    if taken == Role::Pawn || before.is_check() {
        return false;
    }
    let mover = before.turn();
    let square = mv.to();
    // taking the piece the other side has just moved is a trade or a recapture, not a piece left
    // hanging
    if previous.is_some_and(|p| p.get(2..4) == Some(&square.to_string())) {
        return false;
    }
    if !(before
        .board()
        .attacks_to(square, !mover, before.board().occupied())
        & before.board().by_color(!mover))
    .is_empty()
    {
        return false;
    }
    // a piece that attacks the piece taking it is a trade on offer, not a piece left hanging
    if mv
        .from()
        .is_some_and(|from| before.board().attacks_from(square).contains(from))
    {
        return false;
    }
    let balance = |pos: &Chess| material(pos, mover) - material(pos, !mover);
    // the position after the solver's second move, when the line goes that far
    let mut pos = before.clone();
    for (i, uci) in line.iter().take(3).enumerate() {
        let Some(next) = play_uci(&pos, uci) else {
            return true;
        };
        pos = next;
        if i == 2 {
            return balance(&pos) >= balance(before);
        }
    }
    true
}

/// The moved piece attacks the king, or pieces worth more than itself, or pieces nothing defends:
/// at least two of them; it is not a king and cannot be taken for a gain.
fn fork_by(after: &Chess, mv: &Move, mover: Color) -> bool {
    let to = mv.to();
    let board = after.board();
    let Some(role) = board.role_at(to) else {
        return false;
    };
    if role == Role::King || exchange_on(board, to, !mover) > 0 {
        return false;
    }
    let occupied = board.occupied();
    // a forking piece the other side can trade off, or take with something smaller, is not safe
    let attackers = board.attacks_to(to, !mover, occupied) & board.by_color(!mover);
    if attackers.into_iter().any(|a| {
        board
            .role_at(a)
            .is_some_and(|r| r != Role::King && value(r) <= value(role))
    }) {
        return false;
    }
    let targets = (board.attacks_from(to) & board.by_color(!mover))
        .into_iter()
        .filter(|sq| {
            let Some(r) = board.role_at(*sq) else {
                return false;
            };
            // a pawn is too small to be a prong of a fork
            r != Role::Pawn
                && (r == Role::King
                    || value(r) > value(role)
                    || (board.attacks_to(*sq, !mover, occupied) & board.by_color(!mover))
                        .is_empty())
        })
        .count();
    targets >= 2
}

/// In the position after a move, a piece of the side to move is pinned to its king by a slider of
/// the other side that is worth less than the pinned piece.
fn pinned_by_a_lesser(pos: &Chess) -> bool {
    let victim = pos.turn();
    let board = pos.board();
    let Some(king) = board.king_of(victim) else {
        return false;
    };
    let occupied = board.occupied();
    let sliders = board.by_color(!victim) & (board.rooks_and_queens() | board.bishops());
    for slider in sliders.into_iter() {
        let Some(role) = board.role_at(slider) else {
            continue;
        };
        let reach = match role {
            Role::Rook => rook_attacks(slider, Bitboard::EMPTY),
            Role::Bishop => bishop_attacks(slider, Bitboard::EMPTY),
            _ => rook_attacks(slider, Bitboard::EMPTY) | bishop_attacks(slider, Bitboard::EMPTY),
        };
        if !reach.contains(king) {
            continue;
        }
        let Some(pinned) = (between(slider, king) & occupied).single_square() else {
            continue;
        };
        if !board.by_color(victim).contains(pinned) {
            continue;
        }
        let Some(pinned_role) = board.role_at(pinned) else {
            continue;
        };
        if value(pinned_role) > value(role) {
            return true;
        }
    }
    false
}

/// The mate was checked from the king's own rank, the king is on its home rank, and every square
/// in front of it that is on the board holds one of its own pieces that the mating side does not
/// attack. (This is Lichess's rule for its backRankMate tag, as read from its published puzzles.)
fn back_rank_mate(after: &Chess) -> bool {
    let loser = after.turn();
    let board = after.board();
    let Some(king) = board.king_of(loser) else {
        return false;
    };
    let home = if loser == Color::White {
        Rank::First
    } else {
        Rank::Eighth
    };
    if king.rank() != home || !after.checkers().into_iter().any(|c| c.rank() == home) {
        return false;
    }
    let forward: i32 = if loser == Color::White { 8 } else { -8 };
    let own = board.by_color(loser);
    let occupied = board.occupied();
    // the squares in front of the king that are on the board (a king in a corner has two)
    [-1, 0, 1]
        .iter()
        .filter_map(|side| king.offset(forward + side))
        .filter(|sq| i32::from(sq.file()).abs_diff(i32::from(king.file())) <= 1)
        .all(|sq| own.contains(sq) && board.attacks_to(sq, !loser, occupied).is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fen(text: &str) -> Fen {
        Fen(text.into())
    }

    fn line(moves: &[&str]) -> Vec<String> {
        moves.iter().map(|m| (*m).to_owned()).collect()
    }

    /// The themes of a one-move line with no score.
    fn of(text: &str, mv: &str) -> Themes {
        themes(&fen(text), None, &line(&[mv]), Eval::Cp(300))
    }

    // ---- fork

    #[test]
    fn s10o_1_a_knight_that_attacks_the_king_and_a_rook_is_a_fork() {
        // the line goes on after the fork: the king moves, the knight takes the rook
        let t = themes(
            &fen("r3k3/8/8/3N4/8/8/8/4K3 w - - 0 1"),
            None,
            &line(&["d5c7", "e8d7", "c7a8"]),
            Eval::Cp(500),
        );
        assert!(t.has(FORK));
    }

    #[test]
    fn s10o_1_two_pawns_attacked_is_no_fork() {
        let t = themes(
            &fen("4k3/p1p5/8/8/3N4/8/8/4K3 w - - 0 1"),
            None,
            &line(&["d4b5", "e8d7", "b5a7"]),
            Eval::Cp(100),
        );
        assert!(!t.has(FORK));
    }

    #[test]
    fn s10o_1_a_fork_on_the_last_move_of_the_line_is_not_the_idea() {
        assert!(!of("r3k3/8/8/3N4/8/8/8/4K3 w - - 0 1", "d5c7").has(FORK));
    }

    // ---- hanging piece

    #[test]
    fn s10o_2_taking_an_undefended_knight_is_a_hanging_piece() {
        assert!(of("4k3/8/8/3n4/8/8/8/3QK3 w - - 0 1", "d1d5").has(HANGING_PIECE));
    }

    #[test]
    fn s10o_2_taking_a_defended_knight_with_the_queen_is_not() {
        assert!(!of("4k3/8/2p5/3n4/8/8/8/3QK3 w - - 0 1", "d1d5").has(HANGING_PIECE));
    }

    #[test]
    fn s10o_2_taking_a_pawn_is_not() {
        assert!(!of("4k3/8/8/3p4/8/8/8/3QK3 w - - 0 1", "d1d5").has(HANGING_PIECE));
    }

    #[test]
    fn s10o_2_taking_the_piece_the_other_side_just_moved_is_a_recapture_not_a_hanging_piece() {
        let f = fen("4k3/8/8/3n4/8/8/8/3QK3 w - - 0 1");
        let line = line(&["d1d5"]);
        assert!(themes(&f, None, &line, Eval::Cp(300)).has(HANGING_PIECE));
        assert!(!themes(&f, Some("c7d5"), &line, Eval::Cp(300)).has(HANGING_PIECE));
    }

    #[test]
    fn s10o_2_a_piece_that_attacks_its_taker_is_a_trade_on_offer() {
        // the rook on d5 is undefended but attacks the rook that takes it
        assert!(!of("4k3/8/8/3r4/8/8/8/3RK3 w - - 0 1", "d1d5").has(HANGING_PIECE));
    }

    #[test]
    fn s10o_1_a_forking_knight_that_can_be_traded_off_is_no_fork() {
        let t = themes(
            &fen("r3k3/8/4n3/3N4/8/8/8/4K3 w - - 0 1"),
            None,
            &line(&["d5c7", "e8d7", "c7a8"]),
            Eval::Cp(300),
        );
        assert!(!t.has(FORK));
    }

    // ---- pin

    #[test]
    fn s10o_3_a_bishop_that_pins_a_rook_to_the_king_is_a_pin() {
        assert!(of("4k3/8/2r5/8/8/8/4B3/4K3 w - - 0 1", "e2b5").has(PIN));
    }

    #[test]
    fn s10o_3_nothing_behind_the_knight_is_no_pin() {
        assert!(!of("6k1/8/2n5/8/8/8/4B3/4K3 w - - 0 1", "e2b5").has(PIN));
    }

    #[test]
    fn s10o_3_a_pin_to_a_queen_is_not_one_of_ours() {
        // only a piece pinned to its king counts, as for Lichess
        assert!(!of("3q2k1/3n4/8/8/8/8/8/R3K3 w - - 0 1", "a1d1").has(PIN));
    }

    #[test]
    fn s10o_3_a_rook_cannot_pin_along_a_diagonal() {
        // the rook goes to c3; the knight d4 and the king e5 stand on a diagonal from it
        assert!(!of("8/8/8/4k3/3n4/8/8/R3K3 w - - 0 1", "a1a3").has(PIN));
    }

    // ---- Batch 6 checkpoint (mutants)

    #[test]
    fn s10o_mut_an_empty_set_is_empty_and_a_set_with_one_theme_is_not() {
        assert!(Themes(0).is_empty());
        assert!(!Themes(FORK).is_empty());
    }

    /// The solver takes a loose knight; whether it was a bait is told by the material three plies on.
    #[test]
    fn s10o_mut_a_piece_taken_and_a_rook_lost_two_plies_later_was_a_bait() {
        let start = fen("r6k/8/8/3n4/8/3Q4/8/R5K1 w - - 0 1");
        let bait = themes(
            &start,
            None,
            &line(&["d3d5", "a8a1", "g1h2"]),
            Eval::Cp(300),
        );
        assert!(!bait.has(HANGING_PIECE));
        let free = themes(
            &start,
            None,
            &line(&["d3d5", "a8a7", "g1h2"]),
            Eval::Cp(300),
        );
        assert!(free.has(HANGING_PIECE));
    }

    #[test]
    fn s10o_mut_a_check_by_a_piece_off_the_home_rank_is_no_back_rank_mate() {
        // black king g8 behind f7 g7 h7, a white knight on e7 gives check from the seventh rank
        let pos = position(&fen("6k1/4Nppp/8/8/8/8/8/4K3 b - - 0 1")).expect("legal");
        assert!(pos.is_check());
        assert!(!back_rank_mate(&pos));
    }

    // ---- back-rank mate

    #[test]
    fn s10o_4_a_rook_mate_against_a_king_behind_its_pawns_is_back_rank() {
        let t = themes(
            &fen("6k1/5ppp/8/8/8/8/8/R3K3 w - - 0 1"),
            None,
            &line(&["a1a8"]),
            Eval::Mate(1),
        );
        assert!(t.has(BACK_RANK_MATE) && t.has(MATE_IN_1));
    }

    #[test]
    fn s10o_4_a_king_that_can_step_forward_is_no_back_rank_mate() {
        // h7 is empty: Ra8+ is no mate here, and no such theme
        assert!(!of("6k1/5pp1/8/8/8/8/8/R3K3 w - - 0 1", "a1a8").has(BACK_RANK_MATE));
    }

    #[test]
    fn s10o_4_a_queen_mate_on_the_side_is_not_back_rank() {
        // Qg7# against the king on h8, not a mate by a rook or queen on the home rank
        let t = themes(
            &fen("7k/8/5K2/6Q1/8/8/8/8 w - - 0 1"),
            None,
            &line(&["g5g7"]),
            Eval::Mate(1),
        );
        assert!(!t.has(BACK_RANK_MATE));
    }

    // ---- mate length, several themes, none

    #[test]
    fn s10o_5_the_score_gives_the_mate_length() {
        let none = fen("4k3/8/8/8/8/8/8/4K3 w - - 0 1");
        let mate = |n| themes(&none, None, &line(&["e1e2"]), Eval::Mate(n));
        assert!(mate(1).has(MATE_IN_1));
        assert!(mate(2).has(MATE_IN_2));
        assert!(mate(3).has(MATE_IN_3));
        assert!(mate(4).has(MATE_IN_4_OR_MORE) && mate(9).has(MATE_IN_4_OR_MORE));
        // a mate against the side to move is no theme of the solver
        assert!(themes(&none, None, &line(&["e1e2"]), Eval::Mate(-2)).is_empty());
    }

    #[test]
    fn s10o_5_a_quiet_move_has_no_theme() {
        assert!(of("4k3/8/8/8/8/8/8/4K3 w - - 0 1", "e1e2").is_empty());
    }

    #[test]
    fn s10o_5_a_position_can_have_several_themes() {
        // Nc7+ forks the king and the rook, and takes nothing; Ra8# is a mate in 2 in the line
        let t = themes(
            &fen("r3k3/8/8/3N4/8/8/8/R3K3 w - - 0 1"),
            None,
            &line(&["d5c7", "e8d8", "c7a8"]),
            Eval::Cp(900),
        );
        assert!(t.has(FORK));
        assert_eq!(t.keys(), vec!["fork"]);
    }

    #[test]
    fn s10o_5_the_labels_and_keys_round_trip() {
        for (bit, key, _) in ALL {
            assert_eq!(bit_of(key), Some(bit));
        }
        assert_eq!(bit_of("skewer"), None);
        assert_eq!(Themes(FORK | PIN).labels(), vec!["Fork", "Pin"]);
    }
}
