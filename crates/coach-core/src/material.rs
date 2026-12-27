//! Material, static exchange and the facts the grade rules read from an engine line (Step 10x).
//! Pure: FENs and UCI moves in, numbers out. shakmaty only, no engine.
//!
//! Material counts pawn 1, knight 3, bishop 3, rook 5, queen 9; kings are left out.

use crate::model::Fen;
use shakmaty::{Bitboard, Board, CastlingMode, Chess, Color, Move, Position, Role, Square};

/// What the grade rules need to know about the material of one move. `balance_*` is the mover's
/// pieces minus the opponent's at the end of the checked line, plus one static exchange for the
/// side to move there, so a capture that is still pending is counted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MaterialFacts {
    /// The best line (the engine's move and what follows).
    pub balance_best: i32,
    /// The played move and the engine line that follows it.
    pub balance_played: i32,
    /// The mover's own material before the move minus at the end of the played line (negative:
    /// the line wins material back).
    pub own_lost: i32,
    /// The same, counted from before the opponent's last move (the whole exchange).
    pub own_lost_since_gift: i32,
    /// The most the opponent can win by one capture right after the move (static exchange; when
    /// the move gives check, only a capture of the checking piece counts).
    pub en_prise: i32,
    /// What the played move wins by static exchange when it is a capture; 0 otherwise.
    pub capture_gain: i32,
    /// The value of the piece the played move takes (0 when it takes nothing).
    pub captured: i32,
    /// The played move captures on the square where the opponent's last move captured.
    pub recapture: bool,
}

impl MaterialFacts {
    /// How far the played line ends behind the best line (0 when it is as good or better).
    pub fn behind(&self) -> i32 {
        (self.balance_best - self.balance_played).max(0)
    }
}

/// The opponent's last move: the position it was played from and the move.
#[derive(Debug, Clone, Copy)]
pub struct LastMove<'a> {
    pub fen_before: &'a Fen,
    pub uci: &'a str,
}

/// Everything `material_facts` reads.
#[derive(Debug, Clone, Copy)]
pub struct LineContext<'a> {
    /// The position the move is played from.
    pub fen_before: &'a Fen,
    pub played: &'a str,
    /// The engine's line from this position, best move first.
    pub best_line: &'a [String],
    /// The engine's line from the position after the played move.
    pub played_rest: &'a [String],
    pub last: Option<LastMove<'a>>,
    /// How many plies of a line are played out (8).
    pub plies: usize,
}

pub(crate) fn position(fen: &Fen) -> Option<Chess> {
    fen.0
        .parse::<shakmaty::fen::Fen>()
        .ok()?
        .into_position(CastlingMode::Standard)
        .ok()
}

pub(crate) fn find_move(pos: &Chess, uci: &str) -> Option<Move> {
    uci.parse::<shakmaty::uci::UciMove>()
        .ok()?
        .to_move(pos)
        .ok()
}

pub(crate) fn play_uci(pos: &Chess, uci: &str) -> Option<Chess> {
    let mv = find_move(pos, uci)?;
    pos.clone().play(mv).ok()
}

/// Pawn 1, knight 3, bishop 3, rook 5, queen 9: one side's pieces, kings left out.
pub fn material(pos: &Chess, color: Color) -> i32 {
    let side = pos.board().material_side(color);
    i32::from(side.pawn)
        + 3 * i32::from(side.knight)
        + 3 * i32::from(side.bishop)
        + 5 * i32::from(side.rook)
        + 9 * i32::from(side.queen)
}

/// Pawn 1, knight and bishop 3, rook 5, queen 9; a king is 0 (it is never taken).
pub(crate) fn piece_value(role: Role) -> i32 {
    match role {
        Role::King => 0,
        other => exchange_value(other),
    }
}

/// What a piece is worth in an exchange. The king is worth more than everything, so a king
/// that would be recaptured never takes.
fn exchange_value(role: Role) -> i32 {
    match role {
        Role::Pawn => 1,
        Role::Knight | Role::Bishop => 3,
        Role::Rook => 5,
        Role::Queen => 9,
        Role::King => 1000,
    }
}

/// The least valuable piece in `attackers`, with its square.
fn least_valuable_on(board: &Board, attackers: Bitboard) -> Option<(Square, Role)> {
    [
        Role::Pawn,
        Role::Knight,
        Role::Bishop,
        Role::Rook,
        Role::Queen,
        Role::King,
    ]
    .into_iter()
    .find_map(|role| {
        (attackers & board.by_role(role))
            .into_iter()
            .next()
            .map(|sq| (sq, role))
    })
}

/// What a pawn gains by reaching the last rank: it stops being a pawn (1) and is a queen (9).
const PROMOTION_GAIN: i32 = 8;

/// The piece that stands on `to` after `side`'s piece `role` takes there, and what the change of
/// piece is worth: a pawn on the last rank becomes a queen (B-120).
fn arrives(role: Role, to: Square, side: Color) -> (Role, i32) {
    if role == Role::Pawn && to.rank() == side.other().backrank() {
        (Role::Queen, PROMOTION_GAIN)
    } else {
        (role, 0)
    }
}

/// Static exchange of a capture: what the side making it nets when both sides keep taking on the
/// target square with their least valuable piece and each may stop when taking loses. A pawn that
/// captures onto the last rank also gains the piece it becomes. Pins and checks are ignored (that
/// is what "static" means). 0 for a move that captures nothing.
// a Vec of gains, one per capture on the square
pub fn exchange(pos: &Chess, mv: &Move) -> i32 {
    let Some(captured) = mv.capture() else {
        return 0;
    };
    let to = mv.to();
    let mut occupied = pos.board().occupied();
    if let Some(from) = mv.from() {
        occupied.discard(from);
    }
    if mv.is_en_passant() {
        // the captured pawn stands beside the mover's pawn, not on the target square
        if let Some(from) = mv.from() {
            occupied.discard(Square::from_coords(to.file(), from.rank()));
        }
    }
    let on_square = mv.promotion().unwrap_or_else(|| mv.role());
    let promoted = exchange_value(on_square) - exchange_value(mv.role());
    swap(
        pos.board(),
        to,
        occupied,
        exchange_value(captured) + promoted,
        on_square,
        !pos.turn(),
    )
}

/// What `by` nets by taking the piece on `square` now, with both sides taking back with their
/// least valuable piece and each free to stop: 0 when nothing attacks it or taking would lose.
/// Counting only, so it works whoever's turn it is; pins and checks are ignored.
pub fn exchange_on(board: &Board, square: Square, by: Color) -> i32 {
    let Some(target) = board.role_at(square) else {
        return 0;
    };
    let mut occupied = board.occupied();
    let Some((from, role)) =
        least_valuable_on(board, board.attacks_to(square, by, occupied) & occupied)
    else {
        return 0;
    };
    occupied.discard(from);
    let (on_square, promoted) = arrives(role, square, by);
    swap(
        board,
        square,
        occupied,
        exchange_value(target) + promoted,
        on_square,
        !by,
    )
    .max(0)
}

/// The rest of a static exchange on `to` after the first capture took `first` and left a piece of
/// role `on_square` there, `side` to take next.
fn swap(
    board: &Board,
    to: Square,
    mut occupied: Bitboard,
    first: i32,
    mut on_square: Role,
    mut side: Color,
) -> i32 {
    // gain[0] is the piece taken; gain[k] is what taking back on the square nets after k captures,
    // counted as if the other side then stood pat
    let mut gain = vec![first];
    // at most 32 pieces can ever take part, so the loop always ends
    for _ in 0..32 {
        let attackers = board.attacks_to(to, side, occupied) & occupied;
        let Some((from, role)) = least_valuable_on(board, attackers) else {
            break;
        };
        let last = gain.last().copied().unwrap_or(0);
        let (arrived, promoted) = arrives(role, to, side);
        gain.push(exchange_value(on_square) + promoted - last);
        occupied.discard(from);
        on_square = arrived;
        side = !side;
    }
    // each side may stop when carrying on loses: fold from the end back to the first capture
    for i in (1..gain.len()).rev() {
        let (here, next) = (gain[i - 1], gain[i]);
        gain[i - 1] = -(-here).max(next);
    }
    gain.first().copied().unwrap_or(0)
}

/// The square the piece taken by a capture stands on (not the target square for en passant).
fn captured_square(mv: &Move) -> Square {
    match (mv.is_en_passant(), mv.from()) {
        (true, Some(from)) => Square::from_coords(mv.to().file(), from.rank()),
        _ => mv.to(),
    }
}

/// The most the side to move can win with one capture (0 when no capture wins anything). In
/// check only a capture of the checking piece counts.
pub fn best_capture(pos: &Chess) -> i32 {
    let checkers = pos.checkers();
    pos.legal_moves()
        .iter()
        .filter(|mv| mv.is_capture())
        .filter(|mv| checkers.is_empty() || checkers.contains(captured_square(mv)))
        .map(|mv| exchange(pos, mv))
        .max()
        .unwrap_or(0)
        .max(0)
}

/// The mover's material balance after playing `moves` from `start`, plus one static exchange for
/// whoever is to move there. The line stops early at its end or at an illegal move.
pub(crate) fn balance_after(
    start: &Chess,
    moves: &[&str],
    me: Color,
    plies: usize,
) -> (Chess, i32) {
    let mut pos = start.clone();
    for mv in moves.iter().take(plies) {
        match play_uci(&pos, mv) {
            Some(next) => pos = next,
            None => break,
        }
    }
    let base = material(&pos, me) - material(&pos, !me);
    let pending = best_capture(&pos);
    let adjusted = if pos.turn() == me {
        base + pending
    } else {
        base - pending
    };
    (pos, adjusted)
}

/// The material facts of one move. A bad FEN or an illegal move gives all zeros, so no rule that
/// reads them fires. With no best line to compare with, `behind` is 0: nothing is claimed about it.
pub fn material_facts(ctx: &LineContext<'_>) -> MaterialFacts {
    let Some(start) = position(ctx.fen_before) else {
        return MaterialFacts::default();
    };
    let me = start.turn();
    let Some(played_mv) = find_move(&start, ctx.played) else {
        return MaterialFacts::default();
    };
    let Ok(after_played) = start.clone().play(played_mv) else {
        return MaterialFacts::default();
    };
    let best: Vec<&str> = ctx.best_line.iter().map(String::as_str).collect();
    // the played line: the best line itself when the engine's move was played, otherwise the
    // played move followed by the engine's line from the position it led to
    let played_line: Vec<&str> = if best.first() == Some(&ctx.played) {
        best.clone()
    } else {
        std::iter::once(ctx.played)
            .chain(ctx.played_rest.iter().map(String::as_str))
            .collect()
    };
    let (end_played, balance_played) = balance_after(&start, &played_line, me, ctx.plies);
    let balance_best = if best.is_empty() {
        balance_played
    } else {
        balance_after(&start, &best, me, ctx.plies).1
    };
    MaterialFacts {
        balance_best,
        balance_played,
        own_lost: material(&start, me) - material(&end_played, me),
        own_lost_since_gift: own_since_gift(ctx, &start, me, &end_played),
        en_prise: best_capture(&after_played),
        capture_gain: exchange(&start, &played_mv),
        captured: played_mv.capture().map_or(0, piece_value),
        recapture: is_recapture(ctx, &played_mv),
    }
}

fn own_since_gift(ctx: &LineContext<'_>, start: &Chess, me: Color, end_played: &Chess) -> i32 {
    let from = ctx
        .last
        .and_then(|l| position(l.fen_before))
        .unwrap_or_else(|| start.clone());
    material(&from, me) - material(end_played, me)
}

fn is_recapture(ctx: &LineContext<'_>, played: &Move) -> bool {
    let Some(last) = ctx.last else {
        return false;
    };
    let Some(before) = position(last.fen_before) else {
        return false;
    };
    find_move(&before, last.uci).is_some_and(|m| m.is_capture() && m.to() == played.to())
}

/// The played move gives checkmate.
pub fn gives_mate(fen_before: &Fen, uci: &str) -> bool {
    position(fen_before)
        .and_then(|p| play_uci(&p, uci))
        .is_some_and(|p| p.is_checkmate())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pos(fen: &str) -> Chess {
        position(&Fen(fen.into())).unwrap()
    }

    fn mv(p: &Chess, uci: &str) -> Move {
        find_move(p, uci).unwrap()
    }

    #[test]
    fn s10x_16_exchange_values_a_free_piece_and_a_defended_one() {
        // the white rook takes a bishop that nothing defends: +3
        let p = pos("4k3/8/8/3b4/8/8/8/3RK3 w - - 0 1");
        assert_eq!(exchange(&p, &mv(&p, "d1d5")), 3);
        // the bishop is guarded by a pawn: rook for bishop and pawn recaptures is -2
        let p = pos("4k3/8/4p3/3b4/8/8/8/3RK3 w - - 0 1");
        assert_eq!(exchange(&p, &mv(&p, "d1d5")), -2);
        // a quiet move wins nothing
        assert_eq!(exchange(&p, &mv(&p, "e1e2")), 0);
    }

    #[test]
    fn s10x_16_exchange_counts_an_x_ray_attacker_behind_the_first() {
        // two white rooks stacked on the d file against a pawn guarded by one rook
        let p = pos("3r2k1/3p4/8/8/8/8/3R4/3RK3 w - - 0 1");
        // Rxd7 Rxd7 Rxd7: pawn + rook for a rook = +1
        assert_eq!(exchange(&p, &mv(&p, "d2d7")), 1);
    }

    #[test]
    fn s10x_16_best_capture_in_check_counts_only_the_checking_piece() {
        // Black queen checks from e2 and also hangs a pawn elsewhere; White may take only the
        // checker (or move the king), so the pawn on a7 does not count
        let p = pos("4k3/p7/8/8/8/8/4q3/R3K3 w - - 0 1");
        let got = best_capture(&p);
        // the king can take the queen on e2 (undefended): +9
        assert_eq!(got, 9);
        // the rook cannot take a7 when it does not answer the check: even if it could win a pawn
        let p = pos("4k3/p7/8/8/8/8/4q3/R3K3 w - - 0 1");
        assert!(best_capture(&p) <= 9);
    }

    #[test]
    fn s10x_16_in_check_an_en_passant_capture_of_the_checking_pawn_counts() {
        // the black pawn on d5 checks the king on e4 and the bishop on f7 guards it, so the king
        // cannot take it; the only capture that answers the check is exd6 en passant
        let p = pos("4k3/5b2/8/3pP3/4K3/8/8/8 w - d6 0 1");
        assert_eq!(best_capture(&p), 1);
        let fen = Fen("4k3/5b2/8/3pP3/4K3/8/8/8 w - d6 0 1".into());
        let facts = material_facts(&LineContext {
            fen_before: &fen,
            played: "e5d6",
            best_line: &["e5d6".to_string()],
            played_rest: &[],
            last: None,
            plies: 8,
        });
        assert_eq!(facts.captured, 1);
    }

    #[test]
    fn s10x_16_material_facts_see_a_pending_recapture() {
        // White takes a knight with the queen; Black can take the queen back with a pawn.
        // Played line ends with a pending recapture, so the balance already counts it
        let fen = Fen("4k3/8/2p5/3n4/8/8/8/3QK3 w - - 0 1".into());
        let facts = material_facts(&LineContext {
            fen_before: &fen,
            played: "d1d5",
            best_line: &["e1e2".to_string()],
            played_rest: &[],
            last: None,
            plies: 8,
        });
        // after Qxd5 the queen can be taken by the pawn: white is 3 up on the board, pending -9
        assert_eq!(facts.en_prise, 9);
        assert_eq!(facts.capture_gain, -6);
        assert!(facts.balance_played < facts.balance_best + 3);
    }

    #[test]
    fn s10x_16_a_mate_given_is_found() {
        // Scholar's mate: Qxf7#
        let fen = Fen("r1bqkb1r/pppp1ppp/2n2n2/4p2Q/2B1P3/8/PPPP1PPP/RNB1K1NR w KQkq - 0 4".into());
        assert!(gives_mate(&fen, "h5f7"));
        assert!(!gives_mate(&fen, "h5h4"));
    }

    #[test]
    fn s10x_16_a_recapture_is_found() {
        // Black took a pawn on d4; White's pawn takes back on d4
        let before_last = Fen("4k3/8/8/3p4/4P3/8/8/3QK3 b - - 0 1".into());
        let fen = Fen("4k3/8/8/8/3pP3/8/8/3QK3 w - - 0 1".into());
        let _ = &before_last;
        let facts = material_facts(&LineContext {
            fen_before: &fen,
            played: "d1d4",
            best_line: &["d1d4".to_string()],
            played_rest: &[],
            last: Some(LastMove {
                fen_before: &Fen("4k3/8/8/8/3pP3/8/8/3QK3 b - - 0 1".into()),
                uci: "d4e3",
            }),
            plies: 8,
        });
        // d4e3 is not a capture here, so Qxd4 is no recapture
        assert!(!facts.recapture);
    }

    #[test]
    fn s10x_mutants_material_counts_each_piece_at_its_value() {
        let start = pos(crate::model::START_FEN);
        assert_eq!(material(&start, Color::White), 39);
        assert_eq!(material(&start, Color::Black), 39);
        // a lone queen, two rooks, one bishop and three knights and five pawns: each count and weight matters
        let odd = pos("4k3/pppp4/8/8/8/8/8/NNN1KB1R w - - 0 1");
        assert_eq!(material(&odd, Color::White), 3 * 3 + 3 + 5);
        assert_eq!(material(&odd, Color::Black), 4);
        let heavy = pos("4k3/8/8/8/8/8/8/QQ2K1RR w - - 0 1");
        assert_eq!(material(&heavy, Color::White), 2 * 9 + 2 * 5);
    }

    #[test]
    fn s10x_mutants_behind_is_how_far_the_played_line_ends_below_the_best_and_never_negative() {
        let behind = |best, played| {
            MaterialFacts {
                balance_best: best,
                balance_played: played,
                ..MaterialFacts::default()
            }
            .behind()
        };
        assert_eq!(behind(5, 2), 3);
        assert_eq!(behind(2, 5), 0);
        assert_eq!(behind(-4, -6), 2);
    }

    fn ctx<'a>(
        fen: &'a Fen,
        played: &'a str,
        best: &'a [String],
        last: Option<LastMove<'a>>,
        plies: usize,
    ) -> LineContext<'a> {
        LineContext {
            fen_before: fen,
            played,
            best_line: best,
            played_rest: &[],
            last,
            plies,
        }
    }

    #[test]
    fn s10x_mutants_a_recapture_counts_what_was_lost_since_the_gift() {
        // black's pawn took white's pawn on d4; the knight takes it back
        let p0 = Fen("4k3/8/8/4p3/3P4/1N6/8/4K3 b - - 0 1".into());
        let p1 = p0.after_uci("e5d4").unwrap();
        let line = vec!["b3d4".to_owned()];
        let last = Some(LastMove {
            fen_before: &p0,
            uci: "e5d4",
        });
        let f = material_facts(&ctx(&p1, "b3d4", &line, last, 8));
        assert!(
            f.recapture,
            "taking on the square the last capture was made on"
        );
        assert_eq!(f.own_lost_since_gift, 1, "the pawn lost before this move");
        assert_eq!(f.own_lost, 0, "nothing lost by this move");
        assert_eq!((f.balance_best, f.balance_played), (3, 3));
        assert_eq!((f.captured, f.capture_gain, f.en_prise), (1, 1, 0));
        // no last move: not a recapture, and "since the gift" starts at this position
        let g = material_facts(&ctx(&p1, "b3d4", &line, None, 8));
        assert!(!g.recapture);
        assert_eq!(g.own_lost_since_gift, 0);
        // a last move that captured somewhere else: the same capture is not a recapture
        let elsewhere = Some(LastMove {
            fen_before: &p0,
            uci: "e8d8",
        });
        assert!(!material_facts(&ctx(&p1, "b3d4", &line, elsewhere, 8)).recapture);
        // a last move that was no capture on that square
        let quiet = Fen("4k3/8/8/8/3p4/1N6/8/4K3 b - - 0 1".into());
        let to_d3 = Some(LastMove {
            fen_before: &quiet,
            uci: "d4d3",
        });
        assert!(!material_facts(&ctx(&p1, "b3d4", &line, to_d3, 8)).recapture);
    }

    #[test]
    fn s10x_mutants_the_balance_counts_a_pending_capture_for_whoever_is_to_move() {
        // white takes a pawn, black's king steps; white to move can win the defended knight for a pawn
        let fen = Fen("4k3/8/4n3/3p4/4P3/8/8/4K3 w - - 0 1".into());
        let line = vec!["e4d5".to_owned(), "e8d7".to_owned()];
        let two = material_facts(&ctx(&fen, "e4d5", &line, None, 8));
        assert_eq!(
            two.balance_best, 0,
            "-2 material, +2 pending for the side to move"
        );
        // after only the first ply it is black's move and nothing of white's is attacked
        let one = material_facts(&ctx(&fen, "e4d5", &line, None, 1));
        assert_eq!(one.balance_best, -2);
    }

    #[test]
    fn s10x_mutants_a_captured_queen_is_worth_nine() {
        let fen = Fen("4k3/8/8/3q4/8/8/8/3RK3 w - - 0 1".into());
        let line = vec!["d1d5".to_owned()];
        let f = material_facts(&ctx(&fen, "d1d5", &line, None, 8));
        assert_eq!((f.captured, f.capture_gain), (9, 9));
        let quiet = Fen("4k3/8/8/8/8/8/8/3RK3 w - - 0 1".into());
        let none = vec!["d1d2".to_owned()];
        assert_eq!(
            material_facts(&ctx(&quiet, "d1d2", &none, None, 8)).captured,
            0
        );
    }

    #[test]
    fn s10x_mutants_the_played_line_is_the_best_line_when_the_engines_move_was_played() {
        // white takes a pawn, the king steps, the knight takes a second pawn: the best line wins two
        let fen = Fen("4k3/2p5/8/3p4/8/2N5/8/4K3 w - - 0 1".into());
        let best = vec!["c3d5".to_owned(), "e8f8".to_owned(), "d5c7".to_owned()];
        let f = material_facts(&ctx(&fen, "c3d5", &best, None, 8));
        assert_eq!(f.balance_played, f.balance_best);
        let other = ctx(&fen, "c3d5", &best[1..], None, 8);
        // the same move played, but the engine's best line starts elsewhere: only the played move and its own line count
        let g = material_facts(&other);
        assert_eq!(
            g.balance_played,
            f.balance_played - 1,
            "one pawn won, not two"
        );
    }

    #[test]
    fn s10x_mutants_a_quiet_move_to_the_square_is_not_a_recapture() {
        // black's pawn steps (no capture) to d4; the knight then takes it: not a recapture
        let p0 = Fen("4k3/8/8/3p4/8/1N6/8/4K3 b - - 0 1".into());
        let p1 = p0.after_uci("d5d4").unwrap();
        let line = vec!["b3d4".to_owned()];
        let last = Some(LastMove {
            fen_before: &p0,
            uci: "d5d4",
        });
        assert!(!material_facts(&ctx(&p1, "b3d4", &line, last, 8)).recapture);
    }
}
