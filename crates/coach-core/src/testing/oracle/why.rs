//! Step 10ai: every reason a card or a move-map hover gives for a move, checked again apart from
//! `why.rs`. Material is counted on the second board, what a capture wins comes from the
//! recursive exchange search (`exchange.rs`), what can be taken from `cheapest_first` square by
//! square, and a mate from the engine's own score and the stored line played out to checkmate.
//! Nothing here calls `material` or `control`.

use super::board::{Board, Man};
use super::exchange::{cheapest_first, of_capture};
use super::lichess::{Analysed, app_grades};
use super::report::Check;
use crate::explain::why_game;
use crate::grades::mover_view;
use crate::model::{Color, Eval, Fen};
use crate::why::{LINE_PLIES, MIN_THREAT, MIN_WIN, Reason, why_move};
use shakmaty::{CastlingMode, Chess, EnPassantMode, Position, Square};

fn value(role: u8) -> i32 {
    match role {
        b'p' => 1,
        b'n' | b'b' => 3,
        b'r' => 5,
        b'q' => 9,
        _ => 0,
    }
}

fn chess(fen: &Fen) -> Option<Chess> {
    fen.0
        .parse::<shakmaty::fen::Fen>()
        .ok()?
        .into_position(CastlingMode::Standard)
        .ok()
}

fn board_of(pos: &Chess) -> Option<Board> {
    Board::from_fen(&shakmaty::fen::Fen::from_position(pos, EnPassantMode::Legal).to_string())
}

fn play(pos: &Chess, uci: &str) -> Option<Chess> {
    let mv = uci
        .parse::<shakmaty::uci::UciMove>()
        .ok()?
        .to_move(pos)
        .ok()?;
    pos.clone().play(mv).ok()
}

/// White's pieces minus Black's on the second board, kings left out.
fn count(board: &Board) -> i32 {
    (0..64)
        .filter_map(|s| board.at(s))
        .map(|m| {
            if m.white {
                value(m.role)
            } else {
                -value(m.role)
            }
        })
        .sum()
}

/// The most the side to move wins with one capture, by the recursive search (0 when none wins;
/// in check, only a capture of the checking piece).
fn best_capture(pos: &Chess, board: &Board) -> i32 {
    let checkers = pos.checkers();
    pos.legal_moves()
        .iter()
        .filter(|mv| mv.is_capture())
        .filter_map(|mv| {
            let from = mv.from()?;
            let to = mv.to();
            let passing = mv
                .is_en_passant()
                .then(|| Square::from_coords(to.file(), from.rank()));
            let taken = passing.unwrap_or(to);
            if !checkers.is_empty() && !checkers.contains(taken) {
                return None;
            }
            of_capture(
                board,
                usize::from(from),
                usize::from(to),
                mv.promotion().map(|r| r.char() as u8),
                passing.map(usize::from),
                cheapest_first,
            )
        })
        .max()
        .unwrap_or(0)
        .max(0)
}

/// The mover's balance after `k` plies of `line` plus the capture still to come, on the second
/// board; the position reached and whether the gain is on the board without that capture.
fn balance(start: &Chess, line: &[String], k: usize, white: bool) -> Option<(Chess, i32, i32)> {
    let mut pos = start.clone();
    for uci in line.iter().take(k) {
        match play(&pos, uci) {
            Some(next) => pos = next,
            None => break,
        }
    }
    let board = board_of(&pos)?;
    let sign = if white { 1 } else { -1 };
    let on_board = sign * count(&board);
    let pending = best_capture(&pos, &board);
    let mover_to_move = pos.turn().is_white() == white;
    let with = if mover_to_move {
        on_board + pending
    } else {
        on_board - pending
    };
    Some((pos, on_board, with))
}

/// What a line wins, counted again: the gain at its end and the mover's moves until it is reached.
fn gain(start: &Chess, line: &[String]) -> Option<(i32, u32)> {
    let white = start.turn().is_white();
    let now = balance(start, line, 0, white)?.1;
    let plies = line.len().min(LINE_PLIES);
    let what = balance(start, line, plies, white)?.2 - now;
    let mut moves = plies.div_ceil(2);
    for k in 1..=plies {
        let (at, on_board, with) = balance(start, line, k, white)?;
        if with - now >= what {
            let extra = on_board - now < what && at.turn().is_white() == white;
            moves = k.div_ceil(2) + usize::from(extra);
            break;
        }
    }
    Some((what, u32::try_from(moves).ok()?))
}

/// Squares of `white`'s pieces (not the king) the other side wins something on.
fn takeable(board: &Board, white: bool) -> Vec<usize> {
    (0..64)
        .filter(|s| {
            board
                .at(*s)
                .is_some_and(|m| m.white == white && m.role != b'k')
        })
        .filter(|s| cheapest_first(board, *s, !white) > 0)
        .collect()
}

fn square(s: Square) -> usize {
    usize::from(s)
}

/// Whether `between` lies strictly on the line from `a` to `b` (same rank, file or diagonal).
fn on_line(a: usize, b: usize, between: usize) -> bool {
    let (fa, ra) = (a % 8, a / 8);
    let (fb, rb) = (b % 8, b / 8);
    let (fx, rx) = (between % 8, between / 8);
    let (df, dr) = (fb as i32 - fa as i32, rb as i32 - ra as i32);
    let n = df.abs().max(dr.abs());
    if n < 2 || !(df == 0 || dr == 0 || df.abs() == dr.abs()) {
        return false;
    }
    (1..n).any(|i| fa as i32 + df / n * i == fx as i32 && ra as i32 + dr / n * i == rx as i32)
}

/// One reason checked again; `Err` says why it is not true. `played` is the move it was compared
/// with (none for a hover), `played_rest` the line after it.
pub fn verify(
    fen: &Fen,
    line: &[String],
    best_eval: Eval,
    played: Option<(&str, &[String])>,
    reason: &Reason,
) -> Result<(), String> {
    let start = chess(fen).ok_or("not a legal position")?;
    let white = start.turn().is_white();
    let best = line.first().ok_or("no best move")?;
    let before = Board::from_fen(&fen.0).ok_or("no board")?;
    let after_pos = play(&start, best).ok_or("best move not legal")?;
    let after = board_of(&after_pos).ok_or("no board after")?;
    match reason {
        Reason::Mates { in_moves } => {
            if best_eval != Eval::Mate(i8::try_from(*in_moves).map_err(|_| "mate too long")?) {
                return Err(format!(
                    "engine score {best_eval:?}, reason mate in {in_moves}"
                ));
            }
            let plies = usize::try_from(*in_moves * 2 - 1).map_err(|_| "mate too long")?;
            if line.len() >= plies {
                let mut pos = start.clone();
                for uci in line.iter().take(plies) {
                    pos = play(&pos, uci).ok_or("the mating line is not legal")?;
                }
                if !pos.is_checkmate() {
                    return Err(format!("the line's {plies} plies do not end in checkmate"));
                }
            }
            Ok(())
        }
        Reason::WinsMaterial { what, in_moves } => {
            let (w, m) = gain(&start, line).ok_or("the line cannot be counted")?;
            if (w, m) != (*what, *in_moves) || w < MIN_WIN {
                return Err(format!(
                    "second count wins {w} in {m}, reason {what} in {in_moves}"
                ));
            }
            if let Some((p, rest)) = played {
                let played_line: Vec<String> = std::iter::once(p.to_owned())
                    .chain(rest.iter().cloned())
                    .collect();
                let now = balance(&start, line, 0, white).ok_or("no balance")?.1;
                let plies = played_line.len().min(LINE_PLIES);
                let end = balance(&start, &played_line, plies, white)
                    .ok_or("no played balance")?
                    .2;
                if now + what - end < MIN_WIN {
                    return Err(format!("the played line ends at {end}, as good"));
                }
            }
            Ok(())
        }
        Reason::StopsThreat {
            piece,
            square: at,
            how,
        } => {
            let s = square(*at);
            let man = before.at(s).ok_or("no piece there")?;
            if man.white != white || man.role != piece.char() as u8 {
                return Err(format!("the piece on {at} is {man:?}"));
            }
            if cheapest_first(&before, s, !white) <= 0 {
                return Err(format!("the piece on {at} could not be won"));
            }
            let left = takeable(&after, white);
            if !left.is_empty() {
                return Err(format!(
                    "after the best move {} can still be won",
                    left.len()
                ));
            }
            if let Some((p, _)) = played {
                let after_played = play(&start, p).ok_or("played move not legal")?;
                let b = board_of(&after_played).ok_or("no board")?;
                // the piece where the played move left it: moved, or on its square
                let from: usize = p
                    .get(0..2)
                    .and_then(|t| t.parse::<Square>().ok())
                    .map(square)
                    .ok_or("no from")?;
                let to: usize = p
                    .get(2..4)
                    .and_then(|t| t.parse::<Square>().ok())
                    .map(square)
                    .ok_or("no to")?;
                let now = if from == s { to } else { s };
                if cheapest_first(&b, now, !white) <= 0 {
                    return Err("the played move saved that piece too".to_owned());
                }
            }
            let mv = best
                .parse::<shakmaty::uci::UciMove>()
                .ok()
                .and_then(|u| u.to_move(&start).ok())
                .ok_or("no move")?;
            let from = mv.from().map(square).ok_or("no from")?;
            let to = square(mv.to());
            let blocks = before.attackers(s, !white).into_iter().any(|a| {
                before
                    .at(a)
                    .is_some_and(|m| matches!(m.role, b'q' | b'r' | b'b'))
                    && on_line(a, s, to)
            });
            let ok = match how {
                crate::control::FixKind::MoveAway => match mv {
                    shakmaty::Move::Castle { rook, .. } => square(rook) == s,
                    _ => from == s,
                },
                crate::control::FixKind::Block => from != s && blocks,
                crate::control::FixKind::Defend => from != s,
            };
            if ok {
                Ok(())
            } else {
                Err(format!("{how:?} does not fit {best}"))
            }
        }
        Reason::MakesThreat { piece, square: at } => {
            let s = square(*at);
            let man: Man = after.at(s).ok_or("no piece there")?;
            if man.white == white || man.role != piece.char() as u8 || value(man.role) < MIN_THREAT
            {
                return Err(format!("the piece on {at} is {man:?}"));
            }
            if cheapest_first(&after, s, white) <= 0 {
                return Err(format!("the piece on {at} cannot be won after the move"));
            }
            if before.at(s) == Some(man) && cheapest_first(&before, s, white) > 0 {
                return Err(format!("the piece on {at} could be won before the move"));
            }
            if let Some((p, _)) = played {
                let after_played = play(&start, p).ok_or("played move not legal")?;
                let b = board_of(&after_played).ok_or("no board")?;
                let from: usize = p
                    .get(0..2)
                    .and_then(|t| t.parse::<Square>().ok())
                    .map(square)
                    .ok_or("no from")?;
                let to: usize = p
                    .get(2..4)
                    .and_then(|t| t.parse::<Square>().ok())
                    .map(square)
                    .ok_or("no to")?;
                let wins_it = to == s
                    && of_capture(
                        &before,
                        from,
                        to,
                        p.as_bytes().get(4).copied(),
                        None,
                        cheapest_first,
                    )
                    .is_some_and(|gain| gain >= MIN_WIN);
                // a threat only from pieces that can be won themselves is none
                let threatens_it = b.at(s) == Some(man)
                    && cheapest_first(&b, s, white) > 0
                    && b.attackers(s, white).into_iter().any(|a| {
                        b.at(a).is_some_and(|m| m.role == b'k')
                            || cheapest_first(&b, a, !white) <= 0
                    });
                if wins_it || threatens_it {
                    return Err(format!("the played move wins or threatens {at} too"));
                }
            }
            Ok(())
        }
        Reason::KeepsLead { .. } => Err("a score, not a board fact".to_owned()),
    }
}

fn label(r: &Reason) -> &'static str {
    match r {
        Reason::Mates { .. } => "mates",
        Reason::WinsMaterial { .. } => "wins material",
        Reason::StopsThreat { .. } => "stops a threat",
        Reason::MakesThreat { .. } => "makes a threat",
        Reason::KeepsLead { .. } => "keeps the score",
    }
}

/// Every reason the cards give for the better move, and every reason the hover gives for the
/// engine's own move, on analysed games, checked again. The kept score is a number from the
/// engine, not a board fact, so it is left out (and counted). Notes give how many weak moves have
/// a reason.
pub fn why_check(analysed: &[Analysed]) -> Check {
    let mut check = Check::new(
        "why",
        "Why the better move: every reason on a card or a move-map hover (a mate, material a line wins, a threat stopped or made), checked again by the second board, the recursive exchange search and the engine's mate score",
        "100%",
        Some(1.0),
    );
    let (mut weak, mut with) = (0usize, 0usize);
    let mut kinds: std::collections::BTreeMap<&'static str, usize> = Default::default();
    for game in analysed {
        let graded = app_grades(game);
        let cards = why_game(&game.rows, &game.plies, &graded);
        for (i, ply) in game.plies.iter().enumerate() {
            let (Some(row), Some(next), Some(g)) =
                (game.rows.get(i), game.rows.get(i + 1), graded.get(i))
            else {
                continue;
            };
            let color = if ply.fen_before.white_to_move() {
                Color::White
            } else {
                Color::Black
            };
            let best_eval = mover_view(color, row.eval);
            if matches!(
                g.grade,
                crate::grades::Grade::Inaccuracy
                    | crate::grades::Grade::Mistake
                    | crate::grades::Grade::Miss
                    | crate::grades::Grade::Blunder
            ) {
                weak += 1;
            }
            let card = cards.get(i).cloned().unwrap_or_default();
            if !card.is_empty() {
                with += 1;
            }
            let hover = why_move(&ply.fen_before, &row.pv, best_eval, None);
            let both = card
                .iter()
                .map(|r| (r, Some((ply.uci.as_str(), next.pv.as_slice()))))
                .chain(hover.iter().map(|r| (r, None)));
            for (reason, played) in both {
                *kinds.entry(label(reason)).or_insert(0) += 1;
                if matches!(reason, Reason::KeepsLead { .. }) {
                    check.skip("the kept score (a number from the engine, not a board fact)");
                    continue;
                }
                let result = verify(&ply.fen_before, &row.pv, best_eval, played, reason);
                check.count(result.is_ok(), || {
                    format!(
                        "{} {} {reason:?}: {}",
                        ply.fen_before.0,
                        ply.uci,
                        result.err().unwrap_or_default()
                    )
                });
            }
        }
    }
    check.notes.push(format!(
        "weak moves (Inaccuracy or worse, both sides) with at least one reason on the card: {with} of {weak}"
    ));
    for (kind, n) in kinds {
        check.notes.push(format!("reasons said, {kind}: {n}"));
    }
    check
}

/// On many positions, every legal move taken as the engine's move (a line of that move alone,
/// score 0): every reason `why_move` finds is true by the second count. Used by the property test.
pub fn every_move_check(positions: &[Fen]) -> Check {
    let mut check = Check::new(
        "why-moves",
        "Why the better move: the reasons of every legal move of the corpus positions, checked again",
        "100%",
        Some(1.0),
    );
    for fen in positions {
        let Some(pos) = chess(fen) else {
            check.skip("not a legal position");
            continue;
        };
        for mv in pos.legal_moves().iter() {
            let uci = shakmaty::uci::UciMove::from_standard(*mv).to_string();
            let line = vec![uci.clone()];
            for reason in why_move(fen, &line, Eval::Cp(0), None) {
                let result = verify(fen, &line, Eval::Cp(0), None, &reason);
                check.count(result.is_ok(), || {
                    format!(
                        "{} {uci} {reason:?}: {}",
                        fen.0,
                        result.err().unwrap_or_default()
                    )
                });
            }
        }
    }
    check
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::control::FixKind;
    use shakmaty::Role;

    fn strings(s: &str) -> Vec<String> {
        s.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn s10ai_13_a_false_reason_is_caught_by_each_check() {
        let fen = Fen("4k3/8/8/3n4/8/8/3Q4/4K3 w - - 0 1".into());
        let line = strings("d2d5 e8f8");
        let ok = Reason::WinsMaterial {
            what: 3,
            in_moves: 1,
        };
        assert_eq!(verify(&fen, &line, Eval::Cp(900), None, &ok), Ok(()));
        for wrong in [
            Reason::WinsMaterial {
                what: 5,
                in_moves: 1,
            },
            Reason::WinsMaterial {
                what: 3,
                in_moves: 2,
            },
            Reason::Mates { in_moves: 1 },
            Reason::MakesThreat {
                piece: Role::King,
                square: Square::E8,
            },
            Reason::StopsThreat {
                piece: Role::Queen,
                square: Square::D2,
                how: FixKind::MoveAway,
            },
        ] {
            assert!(
                verify(&fen, &line, Eval::Cp(900), None, &wrong).is_err(),
                "{wrong:?}"
            );
        }
        // a mate score that the line does not play out to checkmate
        let back = Fen("6k1/5ppp/8/8/8/8/5PPP/R5K1 w - - 0 1".into());
        let mates = Reason::Mates { in_moves: 1 };
        assert_eq!(
            verify(&back, &strings("a1a8"), Eval::Mate(1), None, &mates),
            Ok(())
        );
        assert!(verify(&back, &strings("a1a7"), Eval::Mate(1), None, &mates).is_err());
        assert!(verify(&back, &strings("a1a8"), Eval::Mate(2), None, &mates).is_err());
    }

    #[test]
    fn b146_a_threat_the_played_move_makes_too_is_caught() {
        let fen = Fen("4k3/8/8/n7/8/8/8/3QK2R w - - 0 1".into());
        let line = strings("h1h5 e8e7");
        let threat = Reason::MakesThreat {
            piece: Role::Knight,
            square: Square::A5,
        };
        let none: [String; 0] = [];
        let check = |played: &str| {
            verify(
                &fen,
                &line,
                Eval::Cp(600),
                Some((played, none.as_slice())),
                &threat,
            )
        };
        assert_eq!(check("e1f2"), Ok(()));
        assert!(check("d1d2").is_err());
        let hanging = Fen("4k3/8/2p5/n7/8/8/8/3QK2R w - - 0 1".into());
        assert_eq!(
            verify(
                &hanging,
                &line,
                Eval::Cp(600),
                Some(("d1d5", none.as_slice())),
                &threat
            ),
            Ok(())
        );
        let taken = Fen("4k3/8/8/n7/8/8/3Q4/4K2R w - - 0 1".into());
        assert!(
            verify(
                &taken,
                &line,
                Eval::Cp(600),
                Some(("d2a5", none.as_slice())),
                &threat
            )
            .is_err()
        );
    }

    #[test]
    fn s10ai_13_a_block_is_on_the_line_and_a_move_away_leaves_the_square() {
        assert!(on_line(0, 63, 27));
        assert!(!on_line(0, 63, 26));
        assert!(on_line(4, 60, 28));
        assert!(!on_line(4, 5, 4));
        let fen = Fen("1n2r3/8/3k4/1B6/8/8/8/7K b - - 0 1".into());
        let block = Reason::StopsThreat {
            piece: Role::Rook,
            square: Square::E8,
            how: FixKind::Block,
        };
        assert_eq!(
            verify(&fen, &strings("b8d7"), Eval::Cp(0), None, &block),
            Ok(())
        );
        let away = Reason::StopsThreat {
            piece: Role::Rook,
            square: Square::E8,
            how: FixKind::MoveAway,
        };
        assert!(verify(&fen, &strings("b8d7"), Eval::Cp(0), None, &away).is_err());
        assert_eq!(
            verify(&fen, &strings("e8e1"), Eval::Cp(0), None, &away),
            Ok(())
        );
    }
    fn at(name: &str) -> usize {
        square(name.parse::<Square>().expect("a square"))
    }

    #[test]
    fn s10ai_mutants_a_square_is_between_two_others_only_on_their_own_line() {
        // along a file, a rank and a diagonal
        assert!(on_line(at("a1"), at("a8"), at("a4")));
        assert!(on_line(at("a1"), at("h1"), at("d1")));
        assert!(on_line(at("a1"), at("h8"), at("d4")));
        assert!(on_line(at("h8"), at("a1"), at("d4")));
        // off the line, or at its ends, or next door
        assert!(!on_line(at("a1"), at("a8"), at("b4")));
        assert!(!on_line(at("a1"), at("a8"), at("a1")));
        assert!(!on_line(at("a1"), at("a2"), at("a1")));
        // the two squares are not on one line at all: no square is between them
        assert!(!on_line(at("a1"), at("d2"), at("c1")));
        assert!(!on_line(at("a1"), at("b3"), at("a2")));
    }

    #[test]
    fn s10ai_mutants_takeable_lists_the_pieces_of_one_side_that_the_other_wins_something_on() {
        let loose = Board::from_fen("4k3/8/8/3q4/8/8/3R4/4K3 w - - 0 1").unwrap();
        assert_eq!(takeable(&loose, false), vec![at("d5")]);
        // the rook is covered by the king
        assert!(takeable(&loose, true).is_empty());
        // nothing attacked
        let quiet = Board::from_fen("4k3/8/8/8/8/8/8/R3K3 w - - 0 1").unwrap();
        assert!(takeable(&quiet, true).is_empty());
        // a king in check is not a piece to be won
        let checked = Board::from_fen("4k3/8/8/8/8/8/8/R3K2r w - - 0 1").unwrap();
        assert!(takeable(&checked, true).is_empty());
    }

    #[test]
    fn s10ai_mutants_a_threat_stopped_names_the_piece_and_how_the_best_move_does_it() {
        let rook = |square| Reason::StopsThreat {
            piece: Role::Rook,
            square,
            how: FixKind::MoveAway,
        };
        // the rook d5 hangs to the pawn e4; Rd8 moves it away
        let fen = Fen("4k3/8/8/3r4/4P3/8/8/4K3 b - - 0 1".into());
        let line = strings("d5d8 e4e5");
        assert_eq!(
            verify(&fen, &line, Eval::Cp(-300), None, &rook(Square::D5)),
            Ok(())
        );
        // the piece named is not the one there: the wrong kind, or the other side's
        let knight = Reason::StopsThreat {
            piece: Role::Knight,
            square: Square::D5,
            how: FixKind::MoveAway,
        };
        assert!(verify(&fen, &line, Eval::Cp(-300), None, &knight).is_err());
        let theirs = Fen("4k3/8/8/3R4/8/8/4p3/4K3 b - - 0 1".into());
        assert!(
            verify(
                &theirs,
                &strings("e8d8"),
                Eval::Cp(-300),
                None,
                &rook(Square::D5)
            )
            .is_err()
        );
        // castling saves the rook h1 from the bishop c6
        let castle = Fen("4k3/8/2b5/8/8/8/8/4K2R w K - 0 1".into());
        let saves = Reason::StopsThreat {
            piece: Role::Rook,
            square: Square::H1,
            how: FixKind::MoveAway,
        };
        assert_eq!(
            verify(&castle, &strings("e1g1"), Eval::Cp(0), None, &saves),
            Ok(())
        );
    }

    #[test]
    fn s10ai_mutants_a_block_is_a_move_between_the_attacker_and_the_piece() {
        // the bishop b5 attacks the rook e8: Nd7 steps between
        let fen = Fen("1n2r3/8/3k4/1B6/8/8/8/7K b - - 0 1".into());
        let block = |piece, square| Reason::StopsThreat {
            piece,
            square,
            how: FixKind::Block,
        };
        assert_eq!(
            verify(
                &fen,
                &strings("b8d7"),
                Eval::Cp(-100),
                None,
                &block(Role::Rook, Square::E8)
            ),
            Ok(())
        );
        // the knight d5 hangs to the bishop b3; c6 covers it but is not between them
        let fen = Fen("6k1/2p5/8/3n4/8/1B6/8/6K1 b - - 0 1".into());
        let covers = strings("c7c6");
        let said = |how| Reason::StopsThreat {
            piece: Role::Knight,
            square: Square::D5,
            how,
        };
        assert_eq!(
            verify(&fen, &covers, Eval::Cp(-100), None, &said(FixKind::Defend)),
            Ok(())
        );
        assert!(verify(&fen, &covers, Eval::Cp(-100), None, &said(FixKind::Block)).is_err());
    }

    #[test]
    fn s10ai_mutants_a_threat_made_is_a_piece_of_3_or_more_newly_attacked_and_winnable() {
        let threat = |piece, square| Reason::MakesThreat { piece, square };
        // Qd5 attacks the knight e5, which nothing attacked before
        let fen = Fen("6k1/8/8/4n3/8/8/8/K2Q4 w - - 0 1".into());
        let line = strings("d1d5");
        assert_eq!(
            verify(
                &fen,
                &line,
                Eval::Cp(300),
                None,
                &threat(Role::Knight, Square::E5)
            ),
            Ok(())
        );
        // the wrong kind of piece named
        assert!(
            verify(
                &fen,
                &line,
                Eval::Cp(300),
                None,
                &threat(Role::Bishop, Square::E5)
            )
            .is_err()
        );
        // a pawn is too small to be a threat
        let pawn = Fen("6k1/8/8/4p3/8/8/8/K2Q4 w - - 0 1".into());
        assert!(
            verify(
                &pawn,
                &line,
                Eval::Cp(300),
                None,
                &threat(Role::Pawn, Square::E5)
            )
            .is_err()
        );
        // the queen a1 attacked the knight e5 already: not a new threat
        let before = Fen("6k1/8/8/4n3/8/8/8/Q6K w - - 0 1".into());
        assert!(
            verify(
                &before,
                &strings("a1a5"),
                Eval::Cp(300),
                None,
                &threat(Role::Knight, Square::E5)
            )
            .is_err()
        );
        // one that the best move attacks and the played move already did is no reason either
        assert!(
            verify(
                &fen,
                &line,
                Eval::Cp(300),
                Some(("d1d5", &[])),
                &threat(Role::Knight, Square::E5)
            )
            .is_err()
        );
    }

    #[test]
    fn s10ai_mutants_each_kind_of_reason_has_its_own_name() {
        let names = [
            (Reason::Mates { in_moves: 1 }, "mates"),
            (
                Reason::WinsMaterial {
                    what: 3,
                    in_moves: 1,
                },
                "wins material",
            ),
            (
                Reason::StopsThreat {
                    piece: Role::Rook,
                    square: Square::D5,
                    how: FixKind::Block,
                },
                "stops a threat",
            ),
            (
                Reason::MakesThreat {
                    piece: Role::Rook,
                    square: Square::D5,
                },
                "makes a threat",
            ),
        ];
        for (reason, name) in names {
            assert_eq!(label(&reason), name);
        }
    }
}
