//! Why the better move is better (Step 10ai): at most two reasons, each a fact the board or the
//! stored engine line shows, never a new engine search. The reasons come in a fixed order: a
//! forced mate, material the best line wins, a threat it stops, a threat it makes, and the score
//! it keeps. A threat that counting cannot see (a pin, a discovered attack) gives no reason rather
//! than a wrong one. The rules are in `docs/how-the-numbers-work.md`.

pub use crate::control::FixKind;
use crate::control::square_control;
use crate::material::{balance_after, exchange, find_move, material, position};
use crate::model::{Color as Side, Eval, Fen};
use shakmaty::{Chess, Color, Position, Role, Square};

/// How many plies of a line are played out for material, as the grade rules do (Step 10x).
pub const LINE_PLIES: usize = 8;
/// The least material (pawn 1, knight and bishop 3, rook 5, queen 9) a line must win.
pub const MIN_WIN: i32 = 2;
/// The least value of a new piece under threat (a pawn is not worth a sentence).
pub const MIN_THREAT: i32 = 3;
/// The least win-chance points the played move must lose before the kept score is a reason.
pub const MIN_LOST: f64 = 10.0;
/// At most this many reasons are said.
pub const MAX_REASONS: usize = 2;

/// One reason, with the evidence a test can check again on the board.
#[derive(Debug, Clone, PartialEq)]
pub enum Reason {
    /// The best move starts a forced mate in `in_moves` (the engine's mate score).
    Mates { in_moves: u32 },
    /// The best line ends `what` points ahead of the material now, reached after `in_moves` of
    /// the mover's moves.
    WinsMaterial { what: i32, in_moves: u32 },
    /// The mover's `piece` on `square` could be won; the best move stops that.
    StopsThreat {
        piece: Role,
        square: Square,
        how: FixKind,
    },
    /// After the best move the other side's `piece` on `square` can be won.
    MakesThreat { piece: Role, square: Square },
    /// The played move lost 10 or more win points: the best move keeps `now` (the mover's view,
    /// `chance` its win chance) where the played move left `instead`.
    KeepsLead {
        now: Eval,
        instead: Eval,
        chance: f64,
    },
}

/// What [`why_better`] reads about one move.
#[derive(Debug, Clone, Copy)]
pub struct WhyInput<'a> {
    pub fen_before: &'a Fen,
    pub played: &'a str,
    /// The engine's line from the position, best move first.
    pub best_line: &'a [String],
    /// The engine's line from the position after the played move.
    pub played_rest: &'a [String],
    /// The best move's score and the played move's score, both in the mover's view.
    pub best_eval: Eval,
    pub played_eval: Eval,
    /// The mover's win chance before the move and after it (0 to 100), as the grade saw them.
    pub chance_before: f64,
    pub chance_after: f64,
}

/// The mover's material minus the other side's, as `material` counts it.
fn balance(pos: &Chess, me: Color) -> i32 {
    material(pos, me) - material(pos, !me)
}

/// What a line wins: the gain at its end (8 plies and one exchange) and the mover's moves until
/// the gain is first reached. `None` when it wins under 2.
fn line_gain(start: &Chess, line: &[&str]) -> Option<(i32, u32)> {
    let me = start.turn();
    let now = balance(start, me);
    let plies = line.len().min(LINE_PLIES);
    let (_, end) = balance_after(start, line, me, plies);
    let what = end - now;
    if what < MIN_WIN {
        return None;
    }
    // the first ply count whose balance (with the exchange still to come) reaches the gain; the
    // mover's moves in it, plus one when only the mover's own capture still to come reaches it
    let moves = (1..=plies)
        .find_map(|k| {
            let (at, with_capture) = balance_after(start, line, me, k);
            (with_capture - now >= what).then(|| {
                let on_board = balance(&at, me) - now >= what;
                k.div_ceil(2) + usize::from(!on_board && at.turn() == me)
            })
        })
        .unwrap_or_else(|| plies.div_ceil(2));
    Some((what, u32::try_from(moves).unwrap_or(u32::MAX)))
}

/// The UCI move's from and to squares (castling as the king's move, `e1g1`).
fn squares_of(uci: &str) -> Option<(Square, Square)> {
    Some((uci.get(0..2)?.parse().ok()?, uci.get(2..4)?.parse().ok()?))
}

/// Whether the mover's piece on `target` is still to be won after `uci`: where it went when the
/// move moved it, else on its square. Seen by Square control on the board after the move.
fn still_threatened(fen: &Fen, side: Side, target: Square, uci: &str) -> Option<bool> {
    let after = square_control(&fen.after_uci(uci)?, side)?;
    let (from, to) = squares_of(uci)?;
    let now = if from == target { to } else { target };
    Some(after.threatened.iter().any(|t| t.square == now))
}

/// The mover's pieces that can be won, and the moves that stop it, seen by Square control.
fn threat_stopped(fen: &Fen, best: &str, played: Option<&str>) -> Option<Reason> {
    let side = if fen.white_to_move() {
        Side::White
    } else {
        Side::Black
    };
    let control = square_control(fen, side)?;
    // Square control lists one promotion per square, so a promotion is found by its squares
    // and then checked on the board after it
    let fix = control.fixes.iter().find(|f| f.uci == best).or_else(|| {
        control
            .fixes
            .iter()
            .find(|f| f.uci.get(0..4) == best.get(0..4))
    })?;
    let after_best = square_control(&fen.after_uci(best)?, side)?;
    if !after_best.threatened.is_empty() {
        return None;
    }
    // castling moves the rook: it is the piece taken out of attack
    let start = position(fen)?;
    let rook = match find_move(&start, best)? {
        shakmaty::Move::Castle { rook, .. } => Some(rook),
        _ => None,
    };
    // the piece the fix is about: the one that moves away, else the most valuable one
    let target = match fix.kind {
        FixKind::MoveAway => control
            .threatened
            .iter()
            .find(|t| t.square == fix.from || Some(t.square) == rook),
        _ => control.threatened.iter().max_by_key(|t| t.loses),
    }?;
    // the played move saved that piece too (it may have lost another): no reason to say
    if let Some(p) = played
        && still_threatened(fen, side, target.square, p) != Some(true)
    {
        return None;
    }
    Some(Reason::StopsThreat {
        piece: target.piece,
        square: target.square,
        how: fix.kind,
    })
}

/// Whether `uci` wins their piece on `target` at once, or threatens it too (B-146). A threat only
/// from pieces that can be won themselves is none (Ng4 opens the queen onto the bishop that takes
/// it first).
fn also_gets(fen: &Fen, them: Side, target: Square, uci: &str) -> Option<bool> {
    let start = position(fen)?;
    let mv = find_move(&start, uci)?;
    if mv.is_capture() && mv.to() == target {
        return Some(exchange(&start, &mv) >= MIN_WIN);
    }
    let after_fen = fen.after_uci(uci)?;
    let theirs = square_control(&after_fen, them)?;
    if !theirs.threatened.iter().any(|t| t.square == target) {
        return Some(false);
    }
    let ours = square_control(&after_fen, them.other())?;
    let after = position(&after_fen)?;
    let board = after.board();
    let attackers = board.attacks_to(target, start.turn(), board.occupied());
    Some(
        attackers
            .into_iter()
            .any(|a| !ours.threatened.iter().any(|t| t.square == a)),
    )
}

/// A piece of the other side worth 3 or more that can be won after `best` and could not before,
/// and that the played move neither wins nor threatens.
fn threat_made(fen: &Fen, best: &str, played: Option<&str>) -> Option<Reason> {
    let mover = if fen.white_to_move() {
        Side::White
    } else {
        Side::Black
    };
    let them = mover.other();
    let before = square_control(fen, them)?;
    let after = square_control(&fen.after_uci(best)?, them)?;
    after
        .threatened
        .iter()
        .filter(|t| crate::material::piece_value(t.piece) >= MIN_THREAT)
        .filter(|t| !before.threatened.iter().any(|b| b.square == t.square))
        .filter(|t| played.is_none_or(|p| also_gets(fen, them, t.square, p) != Some(true)))
        .max_by_key(|t| (t.loses, crate::material::piece_value(t.piece)))
        .map(|t| Reason::MakesThreat {
            piece: t.piece,
            square: t.square,
        })
}

/// The reasons a candidate move is good on its own, from its line and score (the move-map hover
/// and the first part of [`why_better`]). `eval` is the candidate's score in the mover's view.
pub fn why_move(fen: &Fen, line: &[String], eval: Eval, played: Option<&str>) -> Vec<Reason> {
    let Some(start) = position(fen) else {
        return Vec::new();
    };
    let Some(best) = line.first() else {
        return Vec::new();
    };
    if find_move(&start, best).is_none() {
        return Vec::new();
    }
    let mut out = Vec::new();
    if let Eval::Mate(n) = eval
        && n > 0
    {
        out.push(Reason::Mates {
            in_moves: n.unsigned_abs().into(),
        });
        return out;
    }
    let moves: Vec<&str> = line.iter().map(String::as_str).collect();
    // material won on the way to being mated is no reason
    let mated = matches!(eval, Eval::Mate(n) if n <= 0);
    if !mated && let Some((what, in_moves)) = line_gain(&start, &moves) {
        out.push(Reason::WinsMaterial { what, in_moves });
    }
    out.extend(threat_stopped(fen, best, played));
    out.extend(threat_made(fen, best, played));
    out
}

/// Why the engine's move was better than a weak played move: at most two reasons, in the fixed
/// order. Empty when the best move was played, or when nothing true is worth saying.
pub fn why_better(input: &WhyInput<'_>) -> Vec<Reason> {
    let mut out = every_reason(input);
    out.truncate(MAX_REASONS);
    out
}

/// Every true reason in the fixed order, before the cap of two: the card first leaves out what its
/// line already says, so a dropped repeat does not cost it a reason.
pub(crate) fn every_reason(input: &WhyInput<'_>) -> Vec<Reason> {
    let Some(best) = input.best_line.first() else {
        return Vec::new();
    };
    if best == input.played {
        return Vec::new();
    }
    let mut out = why_move(
        input.fen_before,
        input.best_line,
        input.best_eval,
        Some(input.played),
    );
    // material the played line wins as well is no reason
    if let Some(start) = position(input.fen_before) {
        let played_line: Vec<&str> = std::iter::once(input.played)
            .chain(input.played_rest.iter().map(String::as_str))
            .collect();
        let me = start.turn();
        let (_, played_end) =
            balance_after(&start, &played_line, me, played_line.len().min(LINE_PLIES));
        let now = balance(&start, me);
        out.retain(|r| match r {
            Reason::WinsMaterial { what, .. } => now + what - played_end >= MIN_WIN,
            _ => true,
        });
    }
    let mates = out.iter().any(|r| matches!(r, Reason::Mates { .. }));
    if !mates && input.chance_before - input.chance_after >= MIN_LOST {
        out.push(Reason::KeepsLead {
            now: input.best_eval,
            instead: input.played_eval,
            chance: input.chance_before,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(s: &str) -> Vec<String> {
        s.split_whitespace().map(str::to_owned).collect()
    }

    /// The reasons for one weak move, with the scores and chances given in the mover's view.
    #[allow(clippy::too_many_arguments)]
    fn why(
        fen: &str,
        played: &str,
        best: &str,
        rest: &str,
        best_eval: Eval,
        played_eval: Eval,
        chances: (f64, f64),
    ) -> Vec<Reason> {
        let fen = Fen(fen.to_owned());
        assert!(fen.is_legal_position(), "{}", fen.0);
        let best_line = strings(best);
        let played_rest = strings(rest);
        assert!(fen.after_uci(played).is_some(), "{played} is not legal");
        assert!(
            best_line.first().is_none_or(|b| fen.after_uci(b).is_some()),
            "{best} is not legal"
        );
        why_better(&WhyInput {
            fen_before: &fen,
            played,
            best_line: &best_line,
            played_rest: &played_rest,
            best_eval,
            played_eval,
            chance_before: chances.0,
            chance_after: chances.1,
        })
    }

    /// The reasons as the card says them (Step 10av), for a person who played Black.
    fn said(reasons: &[Reason], mover: Color) -> String {
        let voice = crate::plain::Voice::new(mover, Some(Color::Black));
        reasons
            .iter()
            .map(|r| crate::plain::reason_part(r, &voice))
            .collect::<Vec<_>>()
            .join(" and ")
    }

    // Game 282, ply 51 (his game, a copy of the real data): Black's queen on e2 is attacked by
    // the knight on d4; 26...Qxe3+ lost it to Bxe3, Qd3 was best.
    const G282: &str = "4k1n1/2p2pp1/2P5/3p3p/3NpP2/2P1P1PP/rP2q1B1/1rB2RK1 b - - 2 26";
    const G282_BEST: &str = "e2d3 g1h1 d3a6 f1e1 a6a4 g2f1 e8d8 f1e2 a4a8 h1g2";
    const G282_REST: &str = "c1e3 b1b2 f1f2 b2f2 e3f2 g8e7 g2f1 g7g6 g3g4 h5g4 h3g4 a2a5";

    #[test]
    fn s10ai_8_game_282_says_why_qd3_was_better() {
        let r = why(
            G282,
            "e2e3",
            G282_BEST,
            G282_REST,
            Eval::Cp(877),
            Eval::Cp(-60),
            (96.0, 44.0),
        );
        assert_eq!(
            r,
            [
                Reason::StopsThreat {
                    piece: Role::Queen,
                    square: Square::E2,
                    how: FixKind::MoveAway
                },
                Reason::KeepsLead {
                    now: Eval::Cp(877),
                    instead: Eval::Cp(-60),
                    chance: 96.0
                }
            ]
        );
        assert_eq!(
            said(&r, Color::Black),
            "moves your queen on e2 out of attack and keeps you winning"
        );
    }

    #[test]
    fn s10ai_1_a_forced_mate_is_said_from_the_eval_and_nothing_else_follows() {
        // back-rank mate: Ra8# (the played h3 lets it go)
        let r = why(
            "6k1/5ppp/8/8/8/8/5PPP/R5K1 w - - 0 1",
            "h2h3",
            "a1a8",
            "g8f8",
            Eval::Mate(1),
            Eval::Cp(500),
            (100.0, 99.0),
        );
        assert_eq!(r, [Reason::Mates { in_moves: 1 }]);
        assert_eq!(said(&r, Color::White), "forces mate in 1");
        // a mate in 3 is said with its number, and no kept lead is added next to it
        let r = why(
            "6k1/5ppp/8/8/8/8/5PPP/R5K1 w - - 0 1",
            "h2h3",
            "a1a8",
            "g8f8",
            Eval::Mate(3),
            Eval::Cp(-500),
            (100.0, 2.0),
        );
        assert_eq!(r, [Reason::Mates { in_moves: 3 }]);
    }

    #[test]
    fn s10ai_2_a_line_that_wins_a_piece_says_how_much_and_when() {
        // White to move: Bb5 pins the knight on c6 to the king on e8; the line takes it on
        // move 2 (Bxc6+ bxc6 is a trade, so take a free one): the knight on d5 is hanging to Qxd5
        // after a quiet first move
        let fen = "4k3/8/8/3n4/8/8/3Q4/4K3 w - - 0 1";
        // best: Qxd5 at once (a piece); played Ke2 lets the knight go
        let r = why(
            fen,
            "e1e2",
            "d2d5 e8f8",
            "d5f4 e2e3",
            Eval::Cp(900),
            Eval::Cp(600),
            (99.0, 97.0),
        );
        assert_eq!(
            r,
            [Reason::WinsMaterial {
                what: 3,
                in_moves: 1
            }]
        );
        assert_eq!(said(&r, Color::White), "wins a piece at once");
        // the same gain one move later: a waiting move first
        let r = why(
            fen,
            "d2d3",
            "e1f1 d5b4 d2b4",
            "d5f4 d3e4",
            Eval::Cp(900),
            Eval::Cp(600),
            (99.0, 97.0),
        );
        assert_eq!(
            r,
            [Reason::WinsMaterial {
                what: 3,
                in_moves: 2
            }]
        );
        assert_eq!(said(&r, Color::White), "wins a piece within 2 moves");
    }

    #[test]
    fn s10ai_2_material_the_played_line_wins_too_is_no_reason() {
        let fen = "4k3/8/8/3n4/8/8/3Q4/4K3 w - - 0 1";
        // the played Qa5 also wins the knight a move later
        let r = why(
            fen,
            "d2a5",
            "d2d5 e8f8",
            "d5f4 a5f5 e8e7 f5f4",
            Eval::Cp(900),
            Eval::Cp(880),
            (99.0, 99.0),
        );
        assert_eq!(r, []);
    }

    #[test]
    fn s10ai_3_a_best_move_that_saves_the_piece_says_how() {
        // Black's rook on d5 is attacked by the pawn on e4 (Block cannot apply to a pawn; the
        // defence is Rd8 moving away). The played Ke7 leaves it.
        let r = why(
            "4k3/8/8/3r4/4P3/8/8/4K3 b - - 0 1",
            "e8e7",
            "d5d8",
            "e4d5",
            Eval::Cp(-300),
            Eval::Cp(-800),
            (10.0, 1.0),
        );
        assert_eq!(
            r[0],
            Reason::StopsThreat {
                piece: Role::Rook,
                square: Square::D5,
                how: FixKind::MoveAway
            }
        );
        // a block: the bishop on b5 attacks the rook on e8; Nd7, covered by the king, steps between
        let r = why(
            "1n2r3/8/3k4/1B6/8/8/8/7K b - - 0 1",
            "d6e5",
            "b8d7",
            "b5e8",
            Eval::Cp(-100),
            Eval::Cp(-600),
            (30.0, 3.0),
        );
        assert_eq!(
            r[0],
            Reason::StopsThreat {
                piece: Role::Rook,
                square: Square::E8,
                how: FixKind::Block
            },
            "{r:?}"
        );
        assert!(said(&r, Color::Black).starts_with("blocks the attack on your rook on e8 and"));
    }

    #[test]
    fn s10ai_3_an_underpromotion_that_saves_everything_is_a_save_too() {
        // from the 10al corpus: g8=N (played) saves the pawn as well as g8=Q, but Square control
        // lists one promotion per square; the oracle found it
        let r = why(
            "NN5N/6P1/5k2/8/8/8/8/2K5 w - - 1 57",
            "g7g8n",
            "g7g8q f6e7",
            "f6e7 g8f6",
            Eval::Cp(2000),
            Eval::Cp(1500),
            (100.0, 100.0),
        );
        assert!(
            !r.iter().any(|x| matches!(x, Reason::StopsThreat { .. })),
            "{r:?}"
        );
    }

    #[test]
    fn s10ai_mutants_an_underpromotion_is_found_by_its_squares_among_the_fixes() {
        // the pawn g7 hangs to the king f6; g8=N saves it, and Square control lists the promotion
        // of that square only once, whatever the piece
        let r = why(
            "NN5N/6P1/5k2/8/8/8/8/2K5 w - - 1 57",
            "c1d1",
            "g7g8n f6e7",
            "f6g7",
            Eval::Cp(2000),
            Eval::Cp(300),
            (100.0, 80.0),
        );
        assert!(
            r.contains(&Reason::StopsThreat {
                piece: Role::Pawn,
                square: Square::G7,
                how: FixKind::MoveAway
            }),
            "{r:?}"
        );
    }

    #[test]
    fn s10ai_3_review_castling_saves_the_rook_and_a_played_save_with_another_loss_is_no_reason() {
        // the rook on h1 is attacked by the bishop on c6; O-O takes it to f1, and the card names
        // the rook (castling is the king's move, so the fix starts on e1)
        let fen = "4k3/8/2b5/8/8/8/8/4K2R w K - 0 1";
        let r = why(
            fen,
            "e1d2",
            "e1g1 c6d5",
            "c6h1",
            Eval::Cp(200),
            Eval::Cp(-200),
            (80.0, 20.0),
        );
        assert_eq!(
            r[0],
            Reason::StopsThreat {
                piece: Role::Rook,
                square: Square::H1,
                how: FixKind::MoveAway
            },
            "{r:?}"
        );
        // the queen on e2 is attacked by the knight on d4; the played Qh5 saves it but leaves the
        // pinned knight on c3 to the bishop on b4: the best Qe3 saves both, yet the queen was
        // saved too, so "moves the queen out of attack" is no reason
        let fen = "6k1/8/8/8/1b1n4/2N5/4Q3/4K3 w - - 0 1";
        let r = why(
            fen,
            "e2h5",
            "e2e3",
            "b4c3",
            Eval::Cp(100),
            Eval::Cp(-200),
            (60.0, 30.0),
        );
        assert!(
            !r.iter().any(|x| matches!(x, Reason::StopsThreat { .. })),
            "{r:?}"
        );
    }

    #[test]
    fn s10ai_2_review_material_won_on_the_way_to_being_mated_is_no_reason() {
        let fen = Fen("4k3/8/8/3n4/8/8/3Q4/4K3 w - - 0 1".into());
        let line = strings("d2d5 e8f8");
        assert_eq!(
            why_move(&fen, &line, Eval::Cp(900), None),
            [Reason::WinsMaterial {
                what: 3,
                in_moves: 1
            }]
        );
        assert_eq!(why_move(&fen, &line, Eval::Mate(-3), None), []);
        assert_eq!(why_move(&fen, &line, Eval::Mate(0), None), []);
    }

    #[test]
    fn s10ai_3_no_stop_the_threat_when_the_played_move_also_saves_the_piece() {
        // both Rd8 (best) and Rd7 (played) move the rook away
        let r = why(
            "4k3/8/8/3r4/4P3/8/8/4K3 b - - 0 1",
            "d5d7",
            "d5d8",
            "e1e2",
            Eval::Cp(-300),
            Eval::Cp(-310),
            (10.0, 10.0),
        );
        assert_eq!(r, []);
    }

    #[test]
    fn s10ai_4_a_best_move_that_attacks_a_rook_says_so_and_a_pawn_is_not_enough() {
        // White's Nc7 attacks the rook on a8 (and the king): a fork; only the rook counts here
        let r = why(
            "r3k3/8/8/1N6/8/8/8/4K3 w - - 0 1",
            "e1e2",
            "b5c7 e8d7 c7a8",
            "a8a2 e2e3",
            Eval::Cp(500),
            Eval::Cp(0),
            (90.0, 50.0),
        );
        assert!(
            r.contains(&Reason::MakesThreat {
                piece: Role::Rook,
                square: Square::A8
            }),
            "{r:?}"
        );
        // a new attack on a pawn only is no threat worth saying
        let r = why(
            "4k3/p7/8/8/8/8/8/R3K3 w - - 0 1",
            "e1e2",
            "a1a6",
            "e8e7",
            Eval::Cp(100),
            Eval::Cp(90),
            (60.0, 59.0),
        );
        assert!(
            !r.iter().any(|x| matches!(x, Reason::MakesThreat { .. })),
            "{r:?}"
        );
    }

    #[test]
    fn b146_a_threat_the_played_move_makes_too_is_no_reason() {
        // Rh5 and the played Qd2 both attack the knight on a5
        let r = why(
            "4k3/8/8/n7/8/8/8/3QK2R w - - 0 1",
            "d1d2",
            "h1h5 e8e7",
            "e8e7",
            Eval::Cp(600),
            Eval::Cp(590),
            (95.0, 95.0),
        );
        assert_eq!(r, []);
        // the played Qxa5 wins the knight outright: "threatens" it is nothing it does not do
        let r = why(
            "4k3/8/8/n7/8/8/3Q4/4K2R w - - 0 1",
            "d2a5",
            "h1h5 e8e7",
            "e8e7 e1e2",
            Eval::Cp(600),
            Eval::Cp(590),
            (95.0, 95.0),
        );
        assert!(
            !r.iter().any(|x| matches!(x, Reason::MakesThreat { .. })),
            "{r:?}"
        );
        // a played move that leaves the knight alone keeps the reason
        let r = why(
            "4k3/8/8/n7/8/8/8/3QK2R w - - 0 1",
            "e1f2",
            "h1h5 e8e7",
            "e8e7",
            Eval::Cp(600),
            Eval::Cp(590),
            (95.0, 95.0),
        );
        assert_eq!(
            r,
            [
                Reason::WinsMaterial {
                    what: 3,
                    in_moves: 2
                },
                Reason::MakesThreat {
                    piece: Role::Knight,
                    square: Square::A5
                }
            ]
        );
    }

    #[test]
    fn b146_a_queen_that_attacks_from_a_square_where_a_pawn_takes_it_threatens_nothing() {
        // the played Qd5 sees the knight on a5, but cxd5 takes the queen first
        let r = why(
            "4k3/8/2p5/n7/8/8/8/3QK2R w - - 0 1",
            "d1d5",
            "h1h5 e8e7",
            "c6d5",
            Eval::Cp(600),
            Eval::Cp(-600),
            (95.0, 5.0),
        );
        assert!(
            r.contains(&Reason::MakesThreat {
                piece: Role::Knight,
                square: Square::A5
            }),
            "{r:?}"
        );
    }

    #[test]
    fn s10ai_5_the_kept_score_is_said_only_when_10_or_more_points_were_lost() {
        let fen = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
        let at = |before: f64, after: f64| {
            why(
                fen,
                "g2g4",
                "e2e4 e7e5",
                "d7d5 e2e3",
                Eval::Cp(30),
                Eval::Cp(-120),
                (before, after),
            )
        };
        assert_eq!(at(55.0, 45.01), []);
        let r = at(55.0, 45.0);
        assert_eq!(
            r,
            [Reason::KeepsLead {
                now: Eval::Cp(30),
                instead: Eval::Cp(-120),
                chance: 55.0
            }]
        );
        assert_eq!(said(&r, Color::White), "keeps your opponent's lead");
    }

    #[test]
    fn s10ai_6_at_most_two_reasons_in_the_fixed_order() {
        // the knight on d5 hangs to the queen (wins a piece), the queen on d2 is attacked by
        // the bishop on b4 (Qxd5 moves it away), and 30 points were lost: three reasons, two said
        let fen = "4k3/8/8/3n4/1b6/8/3Q4/6K1 w - - 0 1";
        let r = why(
            fen,
            "g1h1",
            "d2d5 e8f8",
            "b4d2 h1h2",
            Eval::Cp(600),
            Eval::Cp(-600),
            (97.0, 3.0),
        );
        assert_eq!(r.len(), 2, "{r:?}");
        assert!(
            matches!(r[0], Reason::WinsMaterial { what: 3, .. }),
            "{r:?}"
        );
        assert!(
            matches!(
                r[1],
                Reason::StopsThreat {
                    piece: Role::Queen,
                    ..
                }
            ),
            "{r:?}"
        );
    }

    #[test]
    fn s10ai_7_no_reason_when_nothing_is_true() {
        // a quiet best move in the start position, and the played move lost under 10
        let r = why(
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
            "a2a3",
            "e2e4 e7e5",
            "e7e5 e2e4",
            Eval::Cp(30),
            Eval::Cp(0),
            (52.0, 50.0),
        );
        assert_eq!(r, []);
        // the best move played, an empty line, a bad position, an illegal best move
        let fen = Fen("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1".into());
        let line = strings("e2e4");
        let input = |played, best_line| WhyInput {
            fen_before: &fen,
            played,
            best_line,
            played_rest: &[],
            best_eval: Eval::Cp(30),
            played_eval: Eval::Cp(-300),
            chance_before: 52.0,
            chance_after: 20.0,
        };
        assert_eq!(why_better(&input("e2e4", &line)), []);
        assert_eq!(why_better(&input("a2a3", &[])), []);
        let bad = Fen("not a fen".into());
        assert_eq!(why_move(&bad, &line, Eval::Cp(0), None), []);
        assert_eq!(why_move(&fen, &strings("e2e5"), Eval::Cp(0), None), []);
    }

    #[test]
    fn s10ai_mutants_a_line_wins_material_from_exactly_two_points() {
        // the pawn takes the knight and the bishop takes the pawn: a gain of 3 - 1 = 2
        let start = position(&Fen("4k3/3p4/4N3/8/6B1/8/8/4K3 b - - 0 1".into())).unwrap();
        assert_eq!(line_gain(&start, &["d7e6"]), Some((2, 1)));
        // a pawn for nothing wins under 2: no gain to say
        let start = position(&Fen("4k3/8/4p3/8/8/8/3P4/4K3 b - - 0 1".into())).unwrap();
        assert_eq!(line_gain(&start, &["e6e5"]), None);
        let start = position(&Fen("4k3/8/3p4/4P3/8/8/8/4K3 b - - 0 1".into())).unwrap();
        assert_eq!(line_gain(&start, &["d6e5"]), None);
    }

    #[test]
    fn s10ai_mutants_the_best_moves_own_fix_is_the_one_that_is_named() {
        // the knight d5 hangs to the bishop b3; c6 covers it, and it could also just leave
        let r = why(
            "6k1/2p5/8/3n4/8/1B6/8/6K1 b - - 0 1",
            "g8f8",
            "c7c6",
            "b3d5",
            Eval::Cp(-100),
            Eval::Cp(-400),
            (30.0, 5.0),
        );
        assert_eq!(
            r[0],
            Reason::StopsThreat {
                piece: Role::Knight,
                square: Square::D5,
                how: FixKind::Defend
            },
            "{r:?}"
        );
    }

    #[test]
    fn s10ai_mutants_a_move_also_gets_a_piece_by_taking_it_for_a_win_or_by_a_threat_on_it() {
        let gets = |fen: &str, them: Side, target: Square, uci: &str| {
            also_gets(&Fen(fen.to_owned()), them, target, uci)
        };
        // the rook takes the queen on d5, nothing covers it: it wins the piece at once
        assert_eq!(
            gets(
                "4k3/8/8/3q4/8/8/3R4/4K3 w - - 0 1",
                Side::Black,
                Square::D5,
                "d2d5"
            ),
            Some(true)
        );
        // the rook takes a pawn covered by another pawn: it wins less than 2, so it does not
        assert_eq!(
            gets(
                "4k3/8/2p5/3p4/8/8/3R4/4K3 w - - 0 1",
                Side::Black,
                Square::D5,
                "d2d5"
            ),
            Some(false)
        );
        // the rook wins a knight, but the queen on h8 is neither taken nor threatened by it
        assert_eq!(
            gets(
                "4k2q/8/8/3n4/8/8/3R4/4K3 w - - 0 1",
                Side::Black,
                Square::H8,
                "d2d5"
            ),
            Some(false)
        );
    }
}
