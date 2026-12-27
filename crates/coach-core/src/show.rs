//! What a sentence of a card means, as a position with arrows (Step 10bq): the board shows it while
//! the sentence is pointed at. "f3 threatens the knight on g4" is the position right after f3 with
//! an arrow from the pawn to the knight, even when the knight has moved since. Rules on the board
//! and the moves of the engine's lines only.

use crate::bait;
use crate::because::{Because, Counted, Lines, line_net};
use crate::explain::{Fact, best_capture_move, pass, taken_square};
use crate::material::{find_move, position};
use crate::model::Fen;
use crate::route::Step;
use shakmaty::fen::Fen as BoardFen;
use shakmaty::{CastlingMode, Chess, EnPassantMode, Move, Position, Square};

/// A position and what to point at in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub fen: Fen,
    /// The move that led to it, for the tinted squares.
    pub uci: Option<String>,
    pub arrows: Vec<(Square, Square)>,
}

fn at(pos: &Chess, last: Option<&Move>, arrows: Vec<(Square, Square)>) -> Picture {
    let fen = Fen(BoardFen::from_position(pos, EnPassantMode::Legal).to_string());
    Picture {
        // without the move counters: the same position gives the same picture, saved or new
        fen: Fen(format!("{} 0 1", fen.position_key())),
        uci: last.map(|m| m.to_uci(CastlingMode::Standard).to_string()),
        arrows,
    }
}

/// An arrow from each piece that gives check to the king.
fn checks(pos: &Chess) -> Vec<(Square, Square)> {
    match pos.board().king_of(pos.turn()) {
        Some(king) => pos.checkers().into_iter().map(|s| (s, king)).collect(),
        None => Vec::new(),
    }
}

/// The move itself, before it is played.
pub fn of_move(before: &Chess, last: Option<&Move>, mv: &Move) -> Option<Picture> {
    Some(at(before, last, vec![(mv.from()?, mv.to())]))
}

/// The picture of one fact about `mv`, played from `before`; `None` for a fact the move's own
/// squares show (a castle, a promotion).
pub fn of_fact(before: &Chess, mv: &Move, fact: &Fact) -> Option<Picture> {
    let after = before.clone().play(*mv).ok()?;
    let arrows = match fact {
        Fact::Mates | Fact::Check => checks(&after),
        // the piece is still there before the move
        Fact::Takes { .. } => return of_move(before, None, mv),
        Fact::Fork { first, second, .. } => vec![(mv.to(), first.1), (mv.to(), second.1)],
        Fact::Threatens { square, .. } => {
            let (_, capture) = best_capture_move(&pass(&after)?, 2)?;
            if taken_square(&capture) != *square {
                return None;
            }
            vec![(capture.from()?, *square)]
        }
        Fact::LeavesPiece {
            square, attacker, ..
        } => vec![(attacker.1, *square)],
        Fact::Castles { .. } | Fact::Promotes { .. } => return None,
    };
    Some(at(&after, Some(mv), arrows))
}

/// The moves a sentence is about, for the board to play one after another (Step 10br): "Nc2 loses 2
/// points of material within 7 moves" is thirteen half-moves long, and the last position alone does
/// not say how it came to that.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Film {
    /// They are moves of the better line, from before the move; else they follow the played move.
    pub better: bool,
    pub steps: Vec<Step>,
}

/// The moves behind the reason a move is weak; `None` when one position says it all.
pub fn film(lines: &Lines<'_>, why: &Because, me: Option<crate::model::Color>) -> Option<Film> {
    let better = |plies| cut(lines, true, plies, me);
    let after = |plies| cut(lines, false, plies, me);
    match why {
        // these two count the played move, which stands on the board already
        Because::Bait { plies, .. } => after(plies.saturating_sub(1)),
        Because::Loses { .. } => {
            let played: Vec<&str> = std::iter::once(lines.played)
                .chain(lines.rest.iter().map(String::as_str))
                .collect();
            let (_, plies) = line_net(lines.before, &played, played.len());
            after(plies.saturating_sub(1))
        }
        Because::Checked { .. } => after(last_check(lines)?),
        Because::Misses { .. } | Because::Sooner { .. } => {
            let best: Vec<&str> = lines.best.iter().map(String::as_str).collect();
            better(line_net(lines.before, &best, best.len()).1)
        }
        // each check and the king's answer to it
        Because::Chases { checks, .. } => better(2 * usize::try_from(*checks).ok()?),
        Because::Answer { .. }
        | Because::Gone { .. }
        | Because::CentreToo { .. }
        | Because::Counted(_)
        | Because::Nothing => None,
    }
}

/// The whole mate that the better move starts; `None` when the saved line stops before its end.
pub fn mate_film(lines: &Lines<'_>, me: Option<crate::model::Color>) -> Option<Film> {
    ends_in_mate(lines.before, lines.best)
        .then(|| cut(lines, true, lines.best.len(), me))
        .flatten()
}

/// Whether the saved line from `fen` goes on to checkmate (Step 10br).
pub fn line_mates(fen: &Fen, line: &[String]) -> bool {
    position(fen).is_some_and(|start| ends_in_mate(&start, line))
}

/// Whether the last move of the line gives checkmate.
pub fn ends_in_mate(start: &Chess, line: &[String]) -> bool {
    let mut pos = start.clone();
    for uci in line {
        let Some(next) = find_move(&pos, uci).and_then(|mv| pos.clone().play(mv).ok()) else {
            return false;
        };
        pos = next;
    }
    pos.is_checkmate()
}

/// The first `plies` half-moves of one of the two lines; one alone is a picture, not a film.
fn cut(
    lines: &Lines<'_>,
    better: bool,
    plies: usize,
    me: Option<crate::model::Color>,
) -> Option<Film> {
    let (start, line) = if better {
        (lines.before.clone(), lines.best)
    } else {
        let mv = find_move(lines.before, lines.played)?;
        (lines.before.clone().play(mv).ok()?, lines.rest)
    };
    let fen = Fen(BoardFen::from_position(&start, EnPassantMode::Legal).to_string());
    let steps = bait::steps(&fen, &line[..plies.min(line.len())], me);
    (steps.len() >= 2).then_some(Film { better, steps })
}

/// Half-moves of the line after the played move until their last check within their next three moves.
fn last_check(lines: &Lines<'_>) -> Option<usize> {
    let mv = find_move(lines.before, lines.played)?;
    let mut pos = lines.before.clone().play(mv).ok()?;
    let mut last = None;
    for (i, uci) in lines.rest.iter().take(5).enumerate() {
        pos = pos.clone().play(find_move(&pos, uci)?).ok()?;
        if i % 2 == 0 && pos.is_check() {
            last = Some(i + 1);
        }
    }
    last
}

/// The position after `plies` half-moves of `line`, its last move tinted.
fn along(start: &Chess, line: &[&str], plies: usize) -> Option<Picture> {
    let mut pos = start.clone();
    let mut last = None;
    for uci in line.iter().take(plies) {
        let mv = find_move(&pos, uci)?;
        pos = pos.play(mv).ok()?;
        last = Some(mv);
    }
    last.map(|m| at(&pos, Some(&m), Vec::new()))
}

/// The picture of the reason a move is weak; `None` for one that no single position shows.
pub fn of_because(lines: &Lines<'_>, why: &Because) -> Option<Picture> {
    let mv = find_move(lines.before, lines.played)?;
    let after = lines.before.clone().play(mv).ok()?;
    let played: Vec<&str> = std::iter::once(lines.played)
        .chain(lines.rest.iter().map(String::as_str))
        .collect();
    let best: Vec<&str> = lines.best.iter().map(String::as_str).collect();
    match why {
        Because::Answer { fact, .. } => {
            let reply = find_move(&after, lines.rest.first()?)?;
            match fact {
                Fact::Takes { .. } => of_move(&after, Some(&mv), &reply),
                _ => of_fact(&after, &reply, fact),
            }
        }
        Because::Bait { plies, .. } => along(lines.before, &played, *plies),
        Because::Loses { .. } => {
            let (_, plies) = line_net(lines.before, &played, played.len());
            along(lines.before, &played, plies)
        }
        Because::Misses { .. } | Because::Sooner { .. } => {
            let (_, plies) = line_net(lines.before, &best, best.len());
            along(lines.before, &best, plies)
        }
        Because::Gone { .. } => {
            of_move(&after, Some(&mv), &find_move(&after, lines.rest.first()?)?)
        }
        Because::Checked { .. } => {
            let mut pos = after;
            for uci in lines.rest {
                let mv = find_move(&pos, uci)?;
                pos = pos.play(mv).ok()?;
                if pos.is_check() {
                    let arrows = checks(&pos);
                    return Some(at(&pos, Some(&mv), arrows));
                }
            }
            None
        }
        Because::Counted(Counted::PawnChases { square, step, .. }) => {
            Some(at(&after, Some(&mv), vec![(*step, *square)]))
        }
        Because::Chases { checks, .. } => {
            along(lines.before, &best, 2 * usize::try_from(*checks).ok()?)
        }
        Because::CentreToo { .. } | Because::Counted(_) | Because::Nothing => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::because::because;
    use crate::explain::map_said;
    use crate::model::Eval;

    fn list(s: &str) -> Vec<String> {
        s.split_whitespace().map(str::to_owned).collect()
    }

    /// The picture's board, the move tinted on it, and its arrows as "f3g4".
    fn drawn(p: &Picture) -> (&str, Option<&str>, Vec<String>) {
        (
            p.fen.0.split(' ').next().unwrap_or_default(),
            p.uci.as_deref(),
            p.arrows.iter().map(|(a, b)| format!("{a}{b}")).collect(),
        )
    }

    /// The first sentence of a move of the map, with its picture.
    fn first(fen: &str, pv: &str) -> (String, Picture) {
        let said = map_said(&Fen(fen.into()), &list(pv), Eval::Cp(30), None);
        let one = said.first().expect("a sentence");
        (one.text.clone(), one.show.clone().expect("a picture"))
    }

    fn why(fen: &str, played: &str, rest: &str, best: &str) -> (Because, Option<Picture>) {
        let before = position(&Fen(fen.into())).unwrap();
        let (rest, best) = (list(rest), list(best));
        let lines = Lines {
            before: &before,
            played,
            rest: &rest,
            best: &best,
        };
        let why = because(&lines);
        let show = of_because(&lines, &why);
        (why, show)
    }

    #[test]
    fn s10bq_5_f3_threatens_the_knight_on_g4_points_from_the_pawn_to_the_knight() {
        // the card stays while the knight has gone to f6: the picture has it back on g4
        let (text, show) = first(
            "rnbqkb1r/pppppppp/8/8/3P2n1/2N5/PPP1PPPP/R1BQKBNR w KQkq - 3 3",
            "f2f3 g4f6",
        );
        assert_eq!(text, "f3 threatens the knight on g4.");
        assert_eq!(
            drawn(&show),
            (
                "rnbqkb1r/pppppppp/8/8/3P2n1/2N2P2/PPP1P1PP/R1BQKBNR",
                Some("f2f3"),
                vec!["f3g4".to_owned()]
            )
        );
    }

    #[test]
    fn s10bq_5_a_fork_points_at_both_and_a_check_at_the_king() {
        let (text, show) = first("6k1/8/8/8/3n4/8/8/R3Q1K1 b - - 0 1", "d4c2 e1e6");
        assert!(text.starts_with("Nc2 forks"), "{text}");
        assert_eq!(drawn(&show).1, Some("d4c2"));
        let mut arrows = drawn(&show).2;
        arrows.sort();
        assert_eq!(arrows, ["c2a1", "c2e1"]);
        let (text, show) = first("4k3/8/8/8/8/8/8/R3K3 w - - 0 1", "a1a8 e8e7");
        assert_eq!(text, "Ra8+ gives check.");
        assert_eq!(
            drawn(&show),
            (
                "R3k3/8/8/8/8/8/8/4K3",
                Some("a1a8"),
                vec!["a8e8".to_owned()]
            )
        );
    }

    #[test]
    fn s10bq_5_a_capture_is_shown_before_it_happens_with_the_piece_still_there() {
        let (text, show) = first("4k3/8/8/3n4/8/8/8/3RK3 w - - 0 1", "d1d5 e8e7");
        assert_eq!(text, "Rxd5 takes the knight on d5.");
        assert_eq!(
            drawn(&show),
            ("4k3/8/8/3n4/8/8/8/3RK3", None, vec!["d1d5".to_owned()])
        );
    }

    #[test]
    fn s10bq_5_a_move_that_only_castles_has_nothing_to_point_at() {
        let fen = Fen("4k3/8/8/8/8/8/8/4K2R w K - 0 1".into());
        let said = map_said(&fen, &list("e1g1 e8e7"), Eval::Cp(30), None);
        assert_eq!(said[0].text, "O-O castles kingside.");
        assert_eq!(said[0].show, None);
    }

    #[test]
    fn s10bq_5_the_answer_that_makes_a_move_weak_is_drawn_from_the_answer() {
        let (_, show) = why("6k1/8/8/8/3n4/8/8/R2Q2K1 w - - 0 1", "d1e1", "d4c2", "d1c1");
        let show = show.expect("a picture");
        let mut got = drawn(&show);
        got.2.sort();
        assert_eq!(
            got,
            (
                "6k1/8/8/8/8/8/2n5/R3Q1K1",
                Some("d4c2"),
                vec!["c2a1".to_owned(), "c2e1".to_owned()]
            )
        );
    }

    #[test]
    fn s10bq_5_lost_and_missed_pieces_are_shown_where_they_are_gone() {
        // Bb6 and Bxf2: the pawn is off the board after three half-moves
        let (found, show) = why(
            "4k3/b7/8/8/8/8/5P1P/4K3 w - - 0 1",
            "e1d1",
            "a7b6 d1c2 b6f2 c2d3",
            "h2h3 a7b6 e1e2",
        );
        assert!(matches!(found, Because::Loses { .. }), "{found:?}");
        assert_eq!(
            drawn(&show.expect("a picture")),
            ("4k3/8/8/8/8/8/2K2b1P/8", Some("b6f2"), vec![])
        );
        let (found, show) = why(
            "4k3/8/8/3n4/8/8/8/3RK3 w - - 0 1",
            "e1e2",
            "e8e7 e2e3",
            "d1d5 e8e7 e1e2",
        );
        assert!(matches!(found, Because::Misses { .. }), "{found:?}");
        assert_eq!(
            drawn(&show.expect("a picture")),
            ("4k3/8/8/3R4/8/8/8/4K3", Some("d1d5"), vec![])
        );
    }

    #[test]
    fn s10bq_5_a_king_in_the_open_is_shown_in_the_first_check() {
        let (found, show) = why(
            "4k3/8/8/8/8/8/q7/4K2R w - - 0 1",
            "h1h2",
            "a2e6 e1f1 e6a6 f1g1",
            "e1d1",
        );
        assert!(matches!(found, Because::Checked { .. }), "{found:?}");
        assert_eq!(
            drawn(&show.expect("a picture")),
            (
                "4k3/8/4q3/8/8/8/7R/4K3",
                Some("a2e6"),
                vec!["e6e1".to_owned()]
            )
        );
    }

    #[test]
    fn s10bq_5_a_capture_that_costs_more_is_shown_when_it_has_cost_it() {
        let (found, show) = why(
            "rnbqkbnr/pppp2pp/5p2/4N3/4P3/8/PPPP1PPP/RNBQKB1R b KQkq - 0 3",
            "f6e5",
            "d1h5 g7g6 h5e5 d8e7 e5h8 d7d5 h8g8",
            "d8e7 e5f3 d7d5 d2d3 d5e4 d3e4 e7e4 f1e2",
        );
        assert!(matches!(found, Because::Bait { .. }), "{found:?}");
        assert_eq!(
            drawn(&show.expect("a picture")),
            (
                "rnb1kbnQ/ppppq2p/6p1/8/4P3/8/PPPP1PPP/RNB1KB1R",
                Some("e5h8"),
                vec![]
            )
        );
    }

    /// The moves behind the reason: whose line, and the moves as they are written.
    fn filmed(fen: &str, played: &str, rest: &str, best: &str) -> Option<(bool, String)> {
        let before = position(&Fen(fen.into())).unwrap();
        let (rest, best) = (list(rest), list(best));
        let lines = Lines {
            before: &before,
            played,
            rest: &rest,
            best: &best,
        };
        let film = film(&lines, &because(&lines), None)?;
        let moves: Vec<&str> = film.steps.iter().map(|s| s.san.as_str()).collect();
        Some((film.better, moves.join(" ")))
    }

    // Step 10br: every move between the position on the board and the end of the sentence
    #[test]
    fn s10br_8_a_sentence_about_more_than_one_move_is_a_film() {
        // the pawn is gone after Bb6 and Bxf2: the played move itself is on the board already
        assert_eq!(
            filmed(
                "4k3/b7/8/8/8/8/5P1P/4K3 w - - 0 1",
                "e1d1",
                "a7b6 d1c2 b6f2 c2d3",
                "h2h3 a7b6 e1e2",
            ),
            Some((false, "Bb6 Kc2 Bxf2".into()))
        );
        // fxe5 takes a knight and costs a pawn and a rook, up to the rook
        assert_eq!(
            filmed(
                "rnbqkbnr/pppp2pp/5p2/4N3/4P3/8/PPPP1PPP/RNBQKB1R b KQkq - 0 3",
                "f6e5",
                "d1h5 g7g6 h5e5 d8e7 e5h8 d7d5 h8g8",
                "d8e7 e5f3 d7d5 d2d3 d5e4 d3e4 e7e4 f1e2",
            ),
            Some((false, "Qh5+ g6 Qxe5+ Qe7 Qxh8".into()))
        );
        // the checks, up to the last one
        assert_eq!(
            filmed(
                "4k3/8/8/8/8/8/q7/4K2R w - - 0 1",
                "h1h2",
                "a2e6 e1f1 e6a6 f1g1 e8d8 g1f1",
                "e1d1",
            ),
            Some((false, "Qe6+ Kf1 Qa6+".into()))
        );
        // what was missed is played from before the move, on the better line
        assert_eq!(
            filmed(
                "r3k3/8/8/8/8/8/8/4K2R w - - 0 1",
                "e1e2",
                "e8e7 e2e3",
                "h1h8 e8d7 h8a8 d7c6",
            ),
            Some((true, "Rh8+ Kd7 Rxa8".into()))
        );
    }

    #[test]
    fn s10br_8_one_move_alone_is_a_picture_and_no_film() {
        // Rxd5 at once
        assert_eq!(
            filmed(
                "4k3/8/8/3n4/8/8/8/3RK3 w - - 0 1",
                "e1e2",
                "e8e7 e2e3",
                "d1d5 e8e7 e1e2",
            ),
            None
        );
        // their answer is the one picture of its sentence
        assert_eq!(
            filmed(
                "6k1/8/8/8/3n4/8/8/R2Q2K1 w - - 0 1",
                "d1e1",
                "d4c2 e1e7",
                "d1c1"
            ),
            None
        );
    }

    #[test]
    fn s10br_7_a_line_ends_in_mate_only_when_its_last_move_gives_it() {
        let start = position(&Fen("6k1/5ppp/8/8/8/8/8/R3K3 w - - 0 1".into())).unwrap();
        assert!(ends_in_mate(&start, &list("a1a8")));
        assert!(!ends_in_mate(&start, &list("a1a7")));
        assert!(!ends_in_mate(&start, &[]));
        // a move that cannot be played
        assert!(!ends_in_mate(&start, &list("a1a8 h2h4")));
        let mate = |best: &str| {
            let best = list(best);
            let lines = Lines {
                before: &start,
                played: "e1e2",
                rest: &[],
                best: &best,
            };
            mate_film(&lines, None).map(|f| (f.better, f.steps.len()))
        };
        assert_eq!(mate("a1b1 h7h5 b1b8 g8h7"), None);
        assert_eq!(mate("a1b1 g8f8 b1b8"), None);
        assert_eq!(mate("a1b1 g8h8 b1b8"), Some((true, 3)));
        // a mate in one is the better move itself
        assert_eq!(mate("a1a8"), None);
    }
}
