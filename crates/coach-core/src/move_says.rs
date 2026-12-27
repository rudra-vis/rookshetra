//! What a move does, in a few words, read off the board (Step 10ax). The Openings screen puts one
//! line under the board: "1. e4 opens the way for the bishop and the queen and takes space in the
//! centre." Pure board rules, no engine. It describes the move that was played, it never names
//! another one: the engine decides, this only explains (the rule of the whole app).

use crate::explain::words::role_name;
use crate::material::{find_move, position};
use crate::model::Fen;
use shakmaty::{Board, Chess, Color, Move, Position, Role, Square};

/// What a pawn, knight, bishop, rook or queen is worth, to tell a gain from a trade.
fn worth(role: Role) -> u8 {
    match role {
        Role::Pawn => 1,
        Role::Knight | Role::Bishop => 3,
        Role::Rook => 5,
        Role::Queen => 9,
        Role::King => 99,
    }
}

/// True when `side` has a piece that looks at `square`.
fn covers(board: &Board, square: Square, side: Color) -> bool {
    board.attacks_to(square, side, board.occupied()).any()
}

/// One thing a move does (Step 10bo).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    /// "takes the pawn on d5".
    pub text: String,
    /// It takes space in the centre.
    pub centre: bool,
    /// It says enough to stand as what the move is good for: "moves the rook to b1" does not.
    pub tells: bool,
}

/// What `uci` does in `fen`, as a sentence ending in a full stop ("takes the pawn on d5 and takes
/// space in the centre."). `None` when the position or the move cannot be read.
pub fn does(fen: &Fen, uci: &str) -> Option<String> {
    let pos = position(fen)?;
    let parts = parts(&pos, &find_move(&pos, uci)?);
    let texts: Vec<&str> = parts.iter().map(|p| p.text.as_str()).collect();
    (!texts.is_empty()).then(|| format!("{}.", texts.join(" and ")))
}

/// What to look for, without naming the move (Step 10br): "Take the pawn back." or "Bring the
/// knight out." `before` is the position and the move that led here, to know a piece that has just
/// taken something. `None` when the move cannot be read.
pub fn ask(fen: &Fen, uci: &str, before: Option<(&Fen, &str)>) -> Option<String> {
    let pos = position(fen)?;
    let mv = find_move(&pos, uci)?;
    let just_took = before.and_then(|(fen, uci)| {
        let last = find_move(&position(fen)?, uci)?;
        last.is_capture().then(|| last.to())
    });
    if let Some(taken) = mv.capture()
        && just_took == Some(mv.to())
    {
        return Some(format!("Take the {} back.", role_name(taken)));
    }
    let texts: Vec<String> = parts(&pos, &mv).iter().map(|p| told(p, &mv)).collect();
    let text = texts.join(" and ");
    let mut letters = text.chars();
    let first = letters.next()?;
    Some(format!("{}{}.", first.to_uppercase(), letters.as_str()))
}

/// "takes the pawn on d5" said to the user: "take the pawn on d5". A move that is only told by where
/// it goes keeps that to itself: "move the rook".
fn told(part: &Part, mv: &Move) -> String {
    let (verb, rest) = part.text.split_once(' ').unwrap_or((&part.text, ""));
    match verb {
        "moves" => format!("move the {}", role_name(mv.role())),
        _ => format!("{} {rest}", verb.strip_suffix('s').unwrap_or(verb))
            .trim_end()
            .to_owned(),
    }
}

/// The same, thing by thing: at most two, the most important first; empty when the move cannot be
/// played.
pub fn parts(pos: &Chess, mv: &Move) -> Vec<Part> {
    let part = |text: String| Part {
        text,
        centre: false,
        tells: true,
    };
    let (Some(from), Ok(after)) = (mv.from(), pos.clone().play(*mv)) else {
        return Vec::new();
    };
    let to = mv.to();
    let (before, now) = (pos.board(), after.board());
    let Some(piece) = before.piece_at(from) else {
        return Vec::new();
    };
    let (me, role) = (piece.color, piece.role);
    let file_of = |s: Square| s.file().char();
    let rank_char = |s: Square| s.rank().char();

    if mv.is_castle() {
        return vec![part(
            "brings the king to safety and the rook into play".to_owned(),
        )];
    }

    let mut out: Vec<Part> = Vec::new();
    if let Some(taken) = before.piece_at(to) {
        out.push(part(format!("takes the {} on {to}", role_name(taken.role))));
    } else if role == Role::Pawn && from.file() != to.file() {
        out.push(part("takes a pawn in passing".to_owned()));
    }

    // what the piece looks at from where it stands now: the other side's pieces
    let aims = now.attacks_from(to);
    let hits: Vec<(Square, Role)> = aims
        .into_iter()
        .filter_map(|s| {
            now.piece_at(s)
                .filter(|p| p.color != me)
                .map(|p| (s, p.role))
        })
        .collect();
    // the position says it: this also finds a check given by another piece the move uncovered
    if after.is_check() {
        out.push(part("gives check".to_owned()));
    }
    // a piece it attacks that nobody defends, or that is worth more than this one
    let real: Vec<String> = hits
        .iter()
        .filter(|(s, r)| *r != Role::King && (!covers(now, *s, !me) || worth(*r) > worth(role)))
        .take(2)
        .map(|(s, r)| format!("the {} on {s}", role_name(*r)))
        .collect();
    if !real.is_empty() {
        out.push(part(format!("attacks {}", real.join(" and "))));
    }
    // one of its own pieces that the other side attacks and nothing guarded before
    let kept = aims.into_iter().find(|s| {
        now.piece_at(*s)
            .is_some_and(|p| p.color == me && p.role != Role::King)
            && covers(now, *s, !me)
            && !covers(before, *s, me)
    });
    if let Some(s) = kept
        && let Some(p) = now.piece_at(s)
    {
        out.push(part(format!("guards the {} on {s}", role_name(p.role))));
    }
    let start_rank = if me == Color::White { '2' } else { '7' };
    if role == Role::Pawn && matches!(file_of(from), 'd' | 'e') && rank_char(from) == start_rank {
        out.push(part(
            if file_of(from) == 'e' {
                "opens the way for the bishop and the queen"
            } else {
                "opens the way for the bishop"
            }
            .to_owned(),
        ));
    }
    if role == Role::Pawn
        && matches!(
            (file_of(to), rank_char(to)),
            ('c' | 'd' | 'e' | 'f', '4' | '5')
        )
    {
        out.push(Part {
            centre: true,
            ..part("takes space in the centre".to_owned())
        });
    }
    let back_rank = if me == Color::White { '1' } else { '8' };
    if matches!(role, Role::Knight | Role::Bishop) && rank_char(from) == back_rank {
        out.push(part(format!("brings the {} out", role_name(role))));
    }
    if role == Role::Pawn && out.is_empty() {
        let squares: Vec<String> = aims.into_iter().take(2).map(|s| s.to_string()).collect();
        let other = if me == Color::White { "Black" } else { "White" };
        out.push(Part {
            tells: false,
            ..part(format!(
                "takes {} away from {other}\u{2019}s pieces",
                squares.join(" and ")
            ))
        });
    }
    if out.is_empty() {
        out.push(Part {
            tells: false,
            ..part(format!("moves the {} to {to}", role_name(role)))
        });
    }
    out.truncate(2);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

    fn says(fen: &str, uci: &str) -> String {
        does(&Fen(fen.to_owned()), uci).unwrap_or_default()
    }

    // Step 10bb part 2 (missed mutants): a piece it attacks is told when nobody guards it or when it is
    // worth more than the attacker, and not when a lesser piece is guarded
    #[test]
    fn s10ax_30_an_attack_is_told_for_an_unguarded_piece_or_a_dearer_one_only() {
        // Nd5 attacks the rook on b6, guarded by the pawn on a7 but worth more than a knight
        let rook = says("4k3/p7/1r6/8/8/2N5/8/4K3 w - - 0 1", "c3d5");
        assert!(rook.contains("attacks the rook on b6"), "{rook}");
        // Nd5 attacks the pawn on e7, which nothing guards
        let pawn = says("7k/4p3/8/8/8/2N5/8/4K3 w - - 0 1", "c3d5");
        assert!(pawn.contains("attacks the pawn on e7"), "{pawn}");
        // Qd4 looks at the pawn on d5, guarded by the pawn on c6 and worth less than the queen
        let guarded = says("7k/8/2p5/3p4/8/8/8/3QK3 w - - 0 1", "d1d4");
        assert!(!guarded.contains("attacks"), "{guarded}");
    }

    #[test]
    fn s10ax_30_a_piece_is_said_to_guard_only_one_the_other_side_attacks() {
        // the knight on d5 is attacked by the pawn on e6; Bc4 guards it
        let attacked = says("4k3/8/4p3/3N4/8/8/8/4KB2 w - - 0 1", "f1c4");
        assert!(attacked.contains("guards the knight on d5"), "{attacked}");
        // nobody attacks it: no word about guarding
        let calm = says("4k3/8/8/3N4/8/8/8/4KB2 w - - 0 1", "f1c4");
        assert!(!calm.contains("guards"), "{calm}");
    }

    #[test]
    fn s10br_14_what_to_look_for_is_said_to_the_user_and_never_names_the_move() {
        let ask = |fen: &str, uci: &str| ask(&Fen(fen.to_owned()), uci, None).unwrap();
        assert_eq!(
            ask(START, "e2e4"),
            "Open the way for the bishop and the queen and take space in the centre."
        );
        assert_eq!(ask(START, "g1f3"), "Bring the knight out.");
        assert_eq!(
            ask("4k3/8/8/3p4/4P3/8/8/4K3 w - - 0 1", "e4d5"),
            "Take the pawn on d5 and take space in the centre."
        );
        assert_eq!(
            ask("4k3/8/8/8/8/8/8/R3K3 w Q - 0 1", "e1c1"),
            "Bring the king to safety and the rook into play."
        );
        // a move told only by its square keeps the square to itself
        assert_eq!(
            ask("4k3/8/8/8/8/8/8/R3K3 w - - 0 1", "a1b1"),
            "Move the rook."
        );
        // a pawn that becomes a queen with a check
        assert_eq!(
            ask("7k/3P4/8/8/8/8/8/4K3 w - - 0 1", "d7d8q"),
            "Give check."
        );
        assert_eq!(super::ask(&Fen(START.to_owned()), "e2e5", None), None);
    }

    #[test]
    fn s10br_14_a_piece_that_has_just_taken_is_taken_back() {
        // the Scotch: 3... exd4, and now 4. Nxd4
        let before = Fen("r1bqkbnr/pppp1ppp/2n5/4p3/3PP3/5N2/PPP2PPP/RNBQKB1R b KQkq - 0 3".into());
        let after = before.after_uci("e5d4").unwrap();
        let say = |last: &str, uci: &str| {
            let here = before.after_uci(last).unwrap();
            ask(&here, uci, Some((&before, last))).unwrap()
        };
        assert_eq!(say("e5d4", "f3d4"), "Take the pawn back.");
        assert_eq!(say("c6d4", "f3d4"), "Take the knight back.");
        // a pawn that only stepped there is not taken "back"
        let push = say("d7d5", "e4d5");
        assert!(push.starts_with("Take the pawn on d5"), "{push}");
        // nor is a piece taken somewhere else
        let other = ask(&after, "f1c4", Some((&before, "e5d4"))).unwrap();
        assert_eq!(other, "Bring the bishop out.");
    }

    /// Every move of the book can be asked for, and none of the texts gives the square away for a
    /// move that has nothing else to say.
    #[test]
    fn s10br_14_every_move_of_the_book_has_something_to_look_for() {
        let mut seen = std::collections::HashSet::new();
        let mut asked = 0;
        for line in crate::book_eval::lines() {
            let mut at = Fen(START.to_owned());
            for step in crate::book_eval::replay(line.moves).unwrap() {
                if seen.insert((at.0.clone(), step.uci.clone())) {
                    let text = ask(&at, &step.uci, None).unwrap();
                    let verb = text.split([' ', '.']).next().unwrap();
                    assert!(
                        ["Take", "Give", "Attack", "Guard", "Open", "Bring", "Move"]
                            .contains(&verb),
                        "{text} for {} in {}",
                        step.san,
                        line.moves
                    );
                    let named = text.contains(" to ") && !text.contains("to safety");
                    assert!(!named, "{text}: {}", step.san);
                    asked += 1;
                }
                at = step.fen;
            }
        }
        assert!(asked > 3000, "{asked}");
    }

    #[test]
    fn s10ax_30_what_a_piece_is_worth_orders_pawn_minor_rook_queen() {
        let all = [
            Role::Pawn,
            Role::Knight,
            Role::Bishop,
            Role::Rook,
            Role::Queen,
            Role::King,
        ]
        .map(worth);
        assert_eq!(all, [1, 3, 3, 5, 9, 99]);
    }

    #[test]
    fn s10ax_30_castling_brings_the_king_to_safety() {
        assert_eq!(
            says("r3k2r/pppppppp/8/8/8/8/PPPPPPPP/R3K2R w KQkq - 0 1", "e1g1"),
            "brings the king to safety and the rook into play."
        );
        assert_eq!(
            says("r3k2r/pppppppp/8/8/8/8/PPPPPPPP/R3K2R b KQkq - 0 1", "e8c8"),
            "brings the king to safety and the rook into play."
        );
    }

    #[test]
    fn s10ax_30_a_capture_says_what_it_takes() {
        assert_eq!(
            says(
                "rnbqkbnr/ppp1pppp/8/3p4/4P3/8/PPPP1PPP/RNBQKBNR w KQkq d6 0 2",
                "e4d5"
            ),
            "takes the pawn on d5 and takes space in the centre."
        );
    }

    #[test]
    fn s10ax_30_en_passant_takes_a_pawn_in_passing() {
        assert_eq!(
            says(
                "rnbqkbnr/ppp1p1pp/8/3pPp2/8/8/PPPP1PPP/RNBQKBNR w KQkq f6 0 3",
                "e5f6"
            ),
            "takes a pawn in passing."
        );
    }

    #[test]
    fn s10ax_30_a_move_that_gives_check_says_so() {
        assert_eq!(
            says("4k3/8/8/8/8/8/8/R3K3 w - - 0 1", "a1a8"),
            "gives check."
        );
    }

    /// Review 10ax: a check that another piece gives, once the moved piece is out of the way, is a check.
    #[test]
    fn s10ax_30_a_discovered_check_says_so() {
        assert_eq!(
            says("4k3/8/8/8/4N3/8/4R3/4K3 w - - 0 1", "e4c5"),
            "gives check."
        );
    }

    #[test]
    fn s10ax_30_a_move_that_attacks_a_loose_piece_names_it() {
        assert_eq!(
            says("4k3/2r5/8/8/8/2N5/8/4K3 w - - 0 1", "c3b5"),
            "attacks the rook on c7."
        );
    }

    #[test]
    fn s10ax_30_a_defended_piece_of_the_same_worth_is_not_called_attacked() {
        // the queen guards the knight on c7, and a knight is worth no more than a knight
        let text = says("3qk3/2n5/8/8/8/2N5/8/4K3 w - - 0 1", "c3b5");
        assert!(!text.contains("attacks"), "{text}");
    }

    #[test]
    fn s10ax_30_a_move_that_guards_a_piece_under_attack_says_so() {
        assert_eq!(
            says("4k3/8/8/3n4/8/4P3/8/R3K3 w - - 0 1", "a1a3"),
            "guards the pawn on e3."
        );
    }

    #[test]
    fn s10ax_30_the_d_and_e_pawns_open_the_way_for_the_bishop() {
        assert_eq!(
            says(START, "d2d4"),
            "opens the way for the bishop and takes space in the centre."
        );
        assert_eq!(
            says(START, "e2e4"),
            "opens the way for the bishop and the queen and takes space in the centre."
        );
    }

    #[test]
    fn s10ax_30_a_pawn_in_the_centre_takes_space() {
        assert_eq!(
            says("4k3/8/8/8/8/2P5/8/4K3 w - - 0 1", "c3c4"),
            "takes space in the centre."
        );
    }

    #[test]
    fn s10ax_30_a_knight_or_bishop_leaving_the_back_rank_comes_out() {
        assert_eq!(says(START, "g1f3"), "brings the knight out.");
        assert_eq!(
            says(
                "rnbqkbnr/pppppppp/8/8/8/4P3/PPPP1PPP/RNBQKBNR w KQkq - 0 1",
                "f1e2"
            ),
            "brings the bishop out."
        );
    }

    #[test]
    fn s10ax_30_a_quiet_pawn_move_says_which_squares_it_takes_away() {
        assert_eq!(
            says("4k3/8/8/8/8/8/1P6/4K3 w - - 0 1", "b2b3"),
            "takes a4 and c4 away from Black\u{2019}s pieces."
        );
        assert_eq!(
            says("4k3/1p6/8/8/8/8/8/4K3 b - - 0 1", "b7b6"),
            "takes a5 and c5 away from White\u{2019}s pieces."
        );
    }

    #[test]
    fn s10ax_30_anything_else_says_where_the_piece_goes() {
        assert_eq!(
            says("4k3/8/8/8/8/8/8/R3K3 w - - 0 1", "a1a4"),
            "moves the rook to a4."
        );
    }

    #[test]
    fn s10ax_30_a_position_or_move_that_cannot_be_read_says_nothing() {
        assert_eq!(does(&Fen("nonsense".to_owned()), "e2e4"), None);
        assert_eq!(does(&Fen(START.to_owned()), "e2e5"), None);
    }
}
