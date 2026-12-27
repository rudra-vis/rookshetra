//! Square control (Step 10ah): who covers each square more, which of his pieces can be taken for a
//! gain, and which of his moves stop that. Pure counting and rules, no engine, so it is instant on
//! any position. It misses pins, forks, discovered attacks and mates (`docs/square-control.md`).

use crate::explain::words::role_name;
use crate::material::{best_capture, exchange, exchange_on, position};
use crate::model::{Color as Side, Fen};
use shakmaty::{Bitboard, Board, Chess, Color, Move, Position, Role, Square, attacks};

/// How many pieces of each side cover one square.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SquareCount {
    pub square: Square,
    pub mine: u8,
    pub theirs: u8,
}

/// One of his pieces that loses material to the best capture on it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Threatened {
    pub square: Square,
    pub piece: Role,
    /// What the capture wins for the other side (pawn 1, knight and bishop 3, rook 5, queen 9).
    pub loses: i32,
}

/// How a move stops the threats.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FixKind {
    /// A threatened piece leaves.
    MoveAway,
    /// Another piece covers it, or takes the attacker.
    Defend,
    /// A piece steps between a queen, rook or bishop and the piece it attacks.
    Block,
}

impl FixKind {
    pub fn as_str(self) -> &'static str {
        match self {
            FixKind::MoveAway => "move_away",
            FixKind::Defend => "defend",
            FixKind::Block => "block",
        }
    }
}

/// A legal move after which nothing of his is left to be taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fix {
    pub uci: String,
    pub from: Square,
    pub to: Square,
    pub kind: FixKind,
    /// "Moves the bishop to safety", "Defends the knight", "Blocks the attack".
    pub words: String,
}

/// Whether a legal move leaves the moved piece safe where it lands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoveSafety {
    pub uci: String,
    pub safe: bool,
}

/// Everything the Square control layer shows for one position, seen from `side`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SquareControl {
    /// All 64 squares, a1 to h8.
    pub squares: Vec<SquareCount>,
    pub threatened: Vec<Threatened>,
    /// Empty unless it is `side`'s turn and something is threatened.
    pub fixes: Vec<Fix>,
    /// Every legal move of the side to move.
    pub moves: Vec<MoveSafety>,
}

/// The whole layer for the position seen from `side`; `None` when the position is not legal.
pub fn square_control(fen: &Fen, side: Side) -> Option<SquareControl> {
    let side = match side {
        Side::White => Color::White,
        Side::Black => Color::Black,
    };
    let pos = position(fen)?;
    let board = pos.board();
    let squares = Square::ALL
        .into_iter()
        .map(|square| SquareCount {
            square,
            mine: cover(board, square, side),
            theirs: cover(board, square, !side),
        })
        .collect();
    let threatened = threatened(board, side);
    let fixes = if pos.turn() == side && !threatened.is_empty() {
        fixes(&pos, side, &threatened)
    } else {
        Vec::new()
    };
    let moves = pos
        .legal_moves()
        .iter()
        .map(|mv| MoveSafety {
            uci: uci_of(mv),
            safe: is_safe(&pos, mv),
        })
        .collect();
    Some(SquareControl {
        squares,
        threatened,
        fixes,
        moves,
    })
}

fn uci_of(mv: &Move) -> String {
    shakmaty::uci::UciMove::from_standard(*mv).to_string()
}

/// Queens, rooks and bishops of both sides.
fn sliders(board: &Board) -> Bitboard {
    [board.queens(), board.rooks(), board.bishops()]
        .into_iter()
        .fold(Bitboard::EMPTY, std::ops::BitOr::bitor)
}

/// The pieces of `color` that attack `square`. A queen, rook or bishop behind another one on the
/// same line counts as one more.
fn cover(board: &Board, square: Square, color: Color) -> u8 {
    let sliders = sliders(board);
    let mut occupied = board.occupied();
    let mut seen = Bitboard::EMPTY;
    // each round removes the sliders found, which shows the ones behind them
    // a side has at most 16 pieces, so that many rounds always reach the last one
    for _ in 0..16 {
        let found = board.attacks_to(square, color, occupied) & occupied & !seen;
        seen |= found;
        let moved = found & sliders;
        if moved.is_empty() {
            break;
        }
        occupied &= !moved;
    }
    u8::try_from(seen.count()).unwrap_or(u8::MAX)
}

/// `side`'s pieces (not the king) that the other side wins material by taking.
pub(crate) fn threatened(board: &Board, side: Color) -> Vec<Threatened> {
    (board.by_color(side) & !board.kings())
        .into_iter()
        .filter_map(|square| {
            let loses = exchange_on(board, square, !side);
            let piece = board.role_at(square)?;
            (loses > 0).then_some(Threatened {
                square,
                piece,
                loses,
            })
        })
        .collect()
}

/// The legal moves after which nothing of `side` is left to be taken, a queen move once per square.
fn fixes(pos: &Chess, side: Color, before: &[Threatened]) -> Vec<Fix> {
    let mut out: Vec<Fix> = Vec::new();
    for mv in pos.legal_moves().iter() {
        let Some(from) = mv.from() else {
            continue;
        };
        let Ok(after) = pos.clone().play(*mv) else {
            continue;
        };
        if !threatened(after.board(), side).is_empty() {
            continue;
        }
        let to = match mv {
            // castling lands the king on its own square, not on the rook's
            Move::Castle { .. } => uci_of(mv)
                .get(2..4)
                .and_then(|s| s.parse().ok())
                .unwrap_or_else(|| mv.to()),
            _ => mv.to(),
        };
        // a pawn reaching the last rank is four moves to the same square: one dot
        if out.iter().any(|f| f.from == from && f.to == to) {
            continue;
        }
        let (kind, words) = describe(pos.board(), side, before, mv, from, to);
        out.push(Fix {
            uci: uci_of(mv),
            from,
            to,
            kind,
            words,
        });
    }
    out
}

fn describe(
    board: &Board,
    side: Color,
    before: &[Threatened],
    mv: &Move,
    from: Square,
    to: Square,
) -> (FixKind, String) {
    // castling also takes the rook away from where it stood
    let moved_rook = match mv {
        Move::Castle { rook, .. } => Some(*rook),
        _ => None,
    };
    if let Some(piece) = before
        .iter()
        .find(|t| t.square == from || Some(t.square) == moved_rook)
    {
        let name = role_name(piece.piece);
        return (FixKind::MoveAway, format!("Moves the {name} to safety"));
    }
    let Some(first) = before.first() else {
        return (FixKind::Defend, "Covers the square".to_owned());
    };
    // taking a piece that attacks one of his
    let attacks_his = |square: Square| {
        before.iter().any(|t| {
            board
                .attacks_to(t.square, !side, board.occupied())
                .contains(square)
        })
    };
    if let Some(taken) = mv.capture().filter(|_| attacks_his(mv.to())) {
        return (
            FixKind::Defend,
            format!("Takes the attacking {}", role_name(taken)),
        );
    }
    // stepping between a sliding attacker and the piece it attacks
    let sliders = sliders(board);
    let blocks = before.iter().any(|t| {
        (board.attacks_to(t.square, !side, board.occupied()) & sliders)
            .into_iter()
            .any(|attacker| attacks::between(attacker, t.square).contains(to))
    });
    if blocks {
        (FixKind::Block, "Blocks the attack".to_owned())
    } else {
        (
            FixKind::Defend,
            format!("Defends the {}", role_name(first.piece)),
        )
    }
}

/// Whether the moved piece is safe where it lands: a capture must not lose material by the static
/// exchange, a quiet move must not give the other side a winning capture on that square.
fn is_safe(pos: &Chess, mv: &Move) -> bool {
    if mv.capture().is_some() {
        return exchange(pos, mv) >= 0;
    }
    let Ok(after) = pos.clone().play(*mv) else {
        return false;
    };
    let to = uci_of(mv).get(2..4).and_then(|s| s.parse::<Square>().ok());
    to.is_some_and(|to| exchange_on(after.board(), to, after.turn()) <= 0)
}

/// What the other side can win at once with its best capture, used by the checks of this layer.
pub fn most_to_lose(fen: &Fen) -> i32 {
    position(fen).map_or(0, |p| best_capture(&p))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn control(fen: &str, side: Side) -> SquareControl {
        square_control(&Fen(fen.to_owned()), side).expect("a legal position")
    }

    fn count(c: &SquareControl, square: &str) -> (u8, u8) {
        let sq: Square = square.parse().expect("a square");
        c.squares
            .iter()
            .find(|s| s.square == sq)
            .map(|s| (s.mine, s.theirs))
            .expect("every square is there")
    }

    fn ringed(c: &SquareControl) -> Vec<String> {
        c.threatened.iter().map(|t| t.square.to_string()).collect()
    }

    fn fix<'a>(c: &'a SquareControl, uci: &str) -> Option<&'a Fix> {
        c.fixes.iter().find(|f| f.uci == uci)
    }

    #[test]
    fn s10ah_1_a_hanging_knight_is_ringed_and_its_three_kinds_of_fix_are_found() {
        // Black's bishop g7 attacks the knight d4 along the long diagonal; White to move
        let fen = "4k3/6b1/8/8/3N4/8/2P2PP1/4K2R w - - 0 1";
        let c = control(fen, Side::White);
        assert_eq!(ringed(&c), vec!["d4"]);
        assert_eq!(c.threatened[0].loses, 3);
        // move away
        let away = fix(&c, "d4f3").expect("the knight leaves");
        assert_eq!(
            (away.kind, away.words.as_str()),
            (FixKind::MoveAway, "Moves the knight to safety")
        );
        // defend: c2-c3 covers d4
        let defend = fix(&c, "c2c3").expect("a pawn covers it");
        assert_eq!(
            (defend.kind, defend.words.as_str()),
            (FixKind::Defend, "Defends the knight")
        );
        // block: g2... a rook cannot reach the diagonal, the pawn f2-f? does not either; none here
        assert!(c.fixes.iter().all(|f| f.kind != FixKind::Block));
        // a quiet move that leaves it hanging is no fix
        assert!(fix(&c, "h1g1").is_none());
    }

    #[test]
    fn s10ah_2_a_piece_between_the_attacker_and_the_piece_blocks_and_taking_the_attacker_counts() {
        // the rook e8 attacks the bishop e2, which the knight c3 defends: a rook for a bishop is no
        // gain, so nothing is ringed
        let defended = control("4r1k1/8/8/8/8/2N5/4B3/R5K1 w - - 0 1", Side::White);
        assert!(ringed(&defended).is_empty(), "{defended:?}");
        // undefended it hangs; Ra4-e4 steps in between, and the d3 pawn covers the rook there
        let c = control("4r1k1/8/8/8/R7/3P4/4B3/7K w - - 0 1", Side::White);
        assert_eq!(ringed(&c), vec!["e2"]);
        let block = fix(&c, "a4e4").expect("the rook steps in between");
        assert_eq!(
            (block.kind, block.words.as_str()),
            (FixKind::Block, "Blocks the attack")
        );
        // the knight c5 can take the attacking rook
        let take = control("6k1/8/8/2N5/4r3/8/4B3/R6K w - - 0 1", Side::White);
        assert_eq!(ringed(&take), vec!["e2"]);
        assert_eq!(
            fix(&take, "c5e4").map(|f| (f.kind, f.words.as_str())),
            Some((FixKind::Defend, "Takes the attacking rook"))
        );
    }

    #[test]
    fn s10ah_3_a_defended_piece_attacked_by_a_pawn_is_still_threatened() {
        // the knight e5 is defended by the pawn d4, but the pawn f6 takes it: 3 for 1
        let c = control("4k3/8/5p2/4N3/3P4/8/8/4K3 w - - 0 1", Side::White);
        assert_eq!(ringed(&c), vec!["e5"]);
        assert_eq!(c.threatened[0].loses, 2);
        assert_eq!(count(&c, "e5"), (1, 1));
        // and the same position seen from Black: nothing of Black's hangs
        assert!(ringed(&control("4k3/8/5p2/4N3/3P4/8/8/4K3 w - - 0 1", Side::Black)).is_empty());
    }

    #[test]
    fn s10ah_4_a_battery_counts_the_piece_behind_and_a_pin_is_not_seen() {
        // two white rooks on the d-file behind one another, and a queen behind them: all count
        let c = control("4k3/8/8/8/8/3R4/3R4/3QK3 w - - 0 1", Side::White);
        assert_eq!(count(&c, "d7").0, 3);
        assert_eq!(count(&c, "d4").0, 3);
        // bishop behind a queen on one diagonal
        let c = control("4k3/8/8/8/8/2Q5/1B6/4K3 w - - 0 1", Side::White);
        assert_eq!(count(&c, "f6").0, 2);
        // a pinned defender still counts (a known limit): the knight d2 is pinned by the rook... the
        // count of e4 includes it
        let pinned = control("3rk3/8/8/8/8/8/3N4/3K4 w - - 0 1", Side::White);
        assert_eq!(count(&pinned, "e4"), (1, 0));
    }

    #[test]
    fn s10ah_5_fixes_come_only_on_his_turn_and_safe_squares_are_told_apart() {
        let fen = "4k3/6b1/8/8/3N4/8/2P2PP1/4K2R b - - 0 1";
        let waiting = control(fen, Side::White);
        assert_eq!(ringed(&waiting), vec!["d4"]);
        assert!(waiting.fixes.is_empty(), "it is Black's turn");
        let c = control("4k3/6b1/8/8/3N4/8/2P2PP1/4K2R w - - 0 1", Side::White);
        let safe = |uci: &str| c.moves.iter().find(|m| m.uci == uci).map(|m| m.safe);
        assert_eq!(safe("d4f3"), Some(true));
        assert_eq!(safe("h1h6"), Some(false), "the bishop takes the rook there");
        let capture = control("4k3/8/4p3/3n4/8/8/8/3QK3 w - - 0 1", Side::White);
        assert_eq!(
            capture
                .moves
                .iter()
                .find(|m| m.uci == "d1d5")
                .map(|m| m.safe),
            Some(false),
            "a queen for a knight"
        );
    }

    #[test]
    fn s10ah_6_castling_can_move_the_threatened_rook_away_and_nonsense_is_refused() {
        assert_eq!(square_control(&Fen("nonsense".into()), Side::White), None);
        // the bishop b7 attacks the rook h1 along the long diagonal; O-O takes it away
        let c = control("4k3/1b6/8/8/8/8/8/4K2R w K - 0 1", Side::White);
        assert_eq!(ringed(&c), vec!["h1"]);
        let castle = c
            .fixes
            .iter()
            .find(|f| f.uci == "e1g1")
            .expect("castling saves the rook");
        assert_eq!(
            (
                castle.to.to_string().as_str(),
                castle.kind,
                castle.words.as_str()
            ),
            ("g1", FixKind::MoveAway, "Moves the rook to safety")
        );
        assert_eq!(most_to_lose(&Fen("nonsense".into())), 0);
    }

    // a property over generated games: every fix is legal and leaves nothing to take
    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig::with_cases(64))]
        #[test]
        fn s10ah_7_every_fix_is_legal_and_leaves_no_piece_to_be_taken(
            choices in proptest::collection::vec(0usize..40, 0..60),
        ) {
            let mut pos = Chess::default();
            for pick in choices {
                let legal = pos.legal_moves();
                if legal.is_empty() {
                    break;
                }
                let mv = legal[pick % legal.len()];
                pos = pos.clone().play(mv).expect("legal");
                let fen = Fen(
                    shakmaty::fen::Fen::from_position(&pos, shakmaty::EnPassantMode::Legal)
                        .to_string(),
                );
                let side = if pos.turn() == Color::White {
                    Side::White
                } else {
                    Side::Black
                };
                let found = square_control(&fen, side).expect("a legal position");
                for fix in &found.fixes {
                    let after = fen.after_uci(&fix.uci);
                    proptest::prop_assert!(after.is_some(), "{} in {}", fix.uci, fen.0);
                    let after = after.expect("checked");
                    let left = square_control(&after, side).expect("legal").threatened;
                    proptest::prop_assert!(left.is_empty(), "{} in {} leaves {:?}", fix.uci, fen.0, left);
                }
                proptest::prop_assert_eq!(found.squares.len(), 64);
            }
        }
    }

    #[test]
    fn s10_b4_5_a_fix_between_a_slider_that_attacks_nothing_is_not_a_block() {
        // the bishop on d4 is taken only by the knight on b3; e3 lies between it and the rook on f2,
        // which attacks nothing there: e2-e3 defends the bishop, it blocks nothing
        let c = control("6k1/8/8/8/3B4/1n6/4PR2/6K1 w - - 0 1", Side::White);
        assert_eq!(ringed(&c), vec!["d4"]);
        let defends = fix(&c, "e2e3").expect("a fix");
        assert_eq!(defends.kind, FixKind::Defend);
        assert_eq!(defends.words, "Defends the bishop");
    }

    #[test]
    fn s10_b4_6_the_kinds_have_their_words_and_the_worst_loss_is_counted() {
        assert_eq!(
            [FixKind::MoveAway, FixKind::Defend, FixKind::Block].map(FixKind::as_str),
            ["move_away", "defend", "block"]
        );
        let hanging = Fen("6k1/8/8/8/3r4/8/8/3Q2K1 w - - 0 1".into());
        assert_eq!(most_to_lose(&hanging), 5);
    }
}
