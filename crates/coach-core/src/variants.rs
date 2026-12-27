//! Variants of a puzzle (Step 10ap): the same position seen with the colours swapped or mirrored,
//! so he learns the pattern and not the picture.
//!
//! Both are exact symmetries of chess, so a puzzle's best move and line carry over move by move.
//! The engine still checks each look once (see `puzzles::look_holds`) before it is shown.
//!
//! - `colour_swap` turns the board over: ranks are flipped, every piece changes colour, the side to
//!   move changes, and the castling rights and the en passant square move with the pieces.
//! - `mirror` swaps the files a to h. Castling is not symmetric (the king and the rooks have fixed
//!   files), so a position in which either side can still castle is never mirrored.

use crate::model::{Fen, Look};

/// A position and the line from it, in one look.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Variant {
    pub fen: Fen,
    /// The first move of the line is the puzzle's best move.
    pub line: Vec<String>,
}

fn flip_rank(rank: char) -> char {
    char::from_digit(9 - rank.to_digit(10).unwrap_or(0), 10).unwrap_or('0')
}

fn flip_file(file: char) -> char {
    // 'a' <-> 'h', 'b' <-> 'g', ...
    char::from(b'a' + b'h' - u8::try_from(file).unwrap_or(b'a'))
}

fn is_square(file: char, rank: char) -> bool {
    ('a'..='h').contains(&file) && ('1'..='8').contains(&rank)
}

/// A UCI move with each square mapped, the promotion letter kept.
fn map_uci(uci: &str, map: impl Fn(char, char) -> (char, char)) -> Option<String> {
    let chars: Vec<char> = uci.chars().collect();
    if chars.len() != 4 && chars.len() != 5 {
        return None;
    }
    if !is_square(chars[0], chars[1]) || !is_square(chars[2], chars[3]) {
        return None;
    }
    let (a, b) = map(chars[0], chars[1]);
    let (c, d) = map(chars[2], chars[3]);
    let mut out: String = [a, b, c, d].iter().collect();
    if let Some(promotion) = chars.get(4) {
        out.push(*promotion);
    }
    Some(out)
}

fn swap_case(c: char) -> char {
    if c.is_ascii_uppercase() {
        c.to_ascii_lowercase()
    } else {
        c.to_ascii_uppercase()
    }
}

/// The move in the same look: UCI squares mapped. `None` for text that is not a UCI move.
pub fn map_move(look: Look, uci: &str) -> Option<String> {
    match look {
        Look::AsPlayed => Some(uci.to_owned()),
        Look::ColourSwap => map_uci(uci, |f, r| (f, flip_rank(r))),
        Look::Mirror => map_uci(uci, |f, r| (flip_file(f), r)),
    }
}

/// The FEN with its board, side, castling rights and en passant square turned over; the move
/// counters stay. `None` when the text is not six-field-shaped.
fn swap_fen(fen: &Fen) -> Option<Fen> {
    let fields: Vec<&str> = fen.0.split_whitespace().collect();
    if fields.len() < 4 {
        return None;
    }
    let board: Vec<String> = fields[0]
        .split('/')
        .rev()
        .map(|rank| rank.chars().map(swap_case).collect())
        .collect();
    let side = match fields[1] {
        "w" => "b",
        "b" => "w",
        _ => return None,
    };
    let castling = if fields[2] == "-" {
        "-".to_owned()
    } else {
        let mut swapped: Vec<char> = fields[2].chars().map(swap_case).collect();
        swapped.sort_by_key(|c| "KQkq".find(*c).unwrap_or(4));
        swapped.into_iter().collect()
    };
    let ep = match fields[3].chars().collect::<Vec<_>>().as_slice() {
        ['-'] => "-".to_owned(),
        [file, rank] if is_square(*file, *rank) => format!("{file}{}", flip_rank(*rank)),
        _ => return None,
    };
    let mut out = vec![board.join("/"), side.to_owned(), castling, ep];
    out.extend(fields[4..].iter().map(|f| (*f).to_owned()));
    Some(Fen(out.join(" ")))
}

/// The FEN with the files swapped. `None` when either side can still castle, or when the text is
/// not FEN-shaped.
fn mirror_fen(fen: &Fen) -> Option<Fen> {
    let fields: Vec<&str> = fen.0.split_whitespace().collect();
    if fields.len() < 4 || fields[2] != "-" {
        return None;
    }
    let board: Vec<String> = fields[0]
        .split('/')
        .map(|rank| rank.chars().rev().collect())
        .collect();
    let ep = match fields[3].chars().collect::<Vec<_>>().as_slice() {
        ['-'] => "-".to_owned(),
        [file, rank] if is_square(*file, *rank) => format!("{}{rank}", flip_file(*file)),
        _ => return None,
    };
    let mut out = vec![board.join("/"), fields[1].to_owned(), "-".to_owned(), ep];
    out.extend(fields[4..].iter().map(|f| (*f).to_owned()));
    Some(Fen(out.join(" ")))
}

/// `fen` and `line` in `look`. `None` when the look does not exist for this position (a mirror
/// with castling rights left), or when the result is not a legal position or a move of the line
/// does not play: a look is never made from something the rules library does not accept.
pub fn transform(look: Look, fen: &Fen, line: &[String]) -> Option<Variant> {
    let turned = match look {
        Look::AsPlayed => fen.clone(),
        Look::ColourSwap => swap_fen(fen)?,
        Look::Mirror => mirror_fen(fen)?,
    };
    if !turned.is_legal_position() {
        return None;
    }
    let moved: Vec<String> = line
        .iter()
        .map(|m| map_move(look, m))
        .collect::<Option<_>>()?;
    let mut here = turned.clone();
    for uci in &moved {
        here = here.after_uci(uci)?;
    }
    Some(Variant {
        fen: turned,
        line: moved,
    })
}

/// The colour-swapped look of a puzzle position and line.
pub fn colour_swap(fen: &Fen, line: &[String]) -> Option<Variant> {
    transform(Look::ColourSwap, fen, line)
}

/// The mirrored look of a puzzle position and line; none when either side can castle.
pub fn mirror(fen: &Fen, line: &[String]) -> Option<Variant> {
    transform(Look::Mirror, fen, line)
}

/// Whether a mirror can exist for `fen`: no castling rights left on either side (his rule).
pub fn can_mirror(fen: &Fen) -> bool {
    fen.0.split_whitespace().nth(2) == Some("-")
}

/// The look to show next. `available` lists the looks that exist, `AsPlayed` first, then the
/// colour swap, then the mirror when there is one. A puzzle that was never scheduled (`last` is
/// `None`) is shown as played; after that each scheduled answer moves on to the next look in turn,
/// and a look that is no longer available starts the round again from the first.
pub fn next_look(last: Option<Look>, available: &[Look]) -> Look {
    let Some(last) = last else {
        return Look::AsPlayed;
    };
    match available.iter().position(|l| *l == last) {
        // a found look means the list is not empty
        Some(at) => available[(at + 1) % available.len()],
        _ => available.first().copied().unwrap_or(Look::AsPlayed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fen(text: &str) -> Fen {
        Fen(text.to_owned())
    }

    fn moves(list: &[&str]) -> Vec<String> {
        list.iter().map(|m| (*m).to_owned()).collect()
    }

    /// Nobody can castle: a mirror exists.
    const NO_CASTLING: &str =
        "r1bq1rk1/ppp2ppp/2np1n2/2b1p3/2B1P3/2NP1N2/PPP2PPP/R1BQ1RK1 w - - 4 7";
    /// Both sides can castle: no mirror.
    const WITH_CASTLING: &str = "r1bqkbnr/pppp1ppp/2n5/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R w KQkq - 2 3";

    #[test]
    fn s10ap_1_mirror_swaps_the_files_of_the_position_and_the_line() {
        let line = moves(&["c4f7", "f8f7", "f3g5"]);
        let m = mirror(&fen(NO_CASTLING), &line).expect("a mirror exists");
        assert_eq!(
            m.fen.0,
            "1kr1qb1r/ppp2ppp/2n1pn2/3p1b2/3P1B2/2N1PN2/PPP2PPP/1KR1QB1R w - - 4 7"
        );
        assert_eq!(m.line, moves(&["f4c7", "c8c7", "c3b5"]));
    }

    #[test]
    fn s10ap_1_mirror_is_refused_while_anyone_can_castle() {
        assert!(!can_mirror(&fen(WITH_CASTLING)));
        assert!(mirror(&fen(WITH_CASTLING), &moves(&["f1c4"])).is_none());
        assert!(can_mirror(&fen(NO_CASTLING)));
    }

    #[test]
    fn s10ap_1_mirror_twice_is_the_identity() {
        let line = moves(&["c4f7", "f8f7", "f3g5"]);
        let once = mirror(&fen(NO_CASTLING), &line).expect("a mirror exists");
        let twice = mirror(&once.fen, &once.line).expect("and a second one");
        assert_eq!(twice.fen.0, NO_CASTLING);
        assert_eq!(twice.line, line);
    }

    #[test]
    fn s10ap_1_mirror_moves_the_en_passant_file_with_the_pawns() {
        let start = fen("4k3/8/8/8/3pP3/8/8/4K3 b - e3 0 1");
        let m = mirror(&start, &moves(&["d4e3"])).expect("a mirror exists");
        assert_eq!(m.fen.0, "3k4/8/8/8/3Pp3/8/8/3K4 b - d3 0 1");
        assert_eq!(m.line, moves(&["e4d3"]));
    }

    #[test]
    fn s10ap_2_colour_swap_turns_the_board_and_the_line() {
        let swapped = colour_swap(&fen(WITH_CASTLING), &moves(&["f1c4", "f8c5"]))
            .expect("a colour swap exists");
        assert_eq!(
            swapped.fen.0,
            "rnbqkb1r/pppp1ppp/5n2/4p3/4P3/2N5/PPPP1PPP/R1BQKBNR b KQkq - 2 3"
        );
        assert_eq!(swapped.line, moves(&["f8c5", "f1c4"]));
    }

    #[test]
    fn s10ap_2_colour_swap_twice_is_the_identity() {
        let line = moves(&["f1c4", "f8c5"]);
        let once = colour_swap(&fen(WITH_CASTLING), &line).expect("a colour swap exists");
        let twice = colour_swap(&once.fen, &once.line).expect("and a second one");
        assert_eq!(twice.fen.0, WITH_CASTLING);
        assert_eq!(twice.line, line);
    }

    #[test]
    fn s10ap_2_castling_rights_and_the_castling_move_move_with_the_colours() {
        let start = fen("r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1");
        let swapped = colour_swap(&start, &moves(&["e1g1", "e8c8"])).expect("a colour swap exists");
        assert_eq!(swapped.fen.0, "r3k2r/8/8/8/8/8/8/R3K2R b KQkq - 0 1");
        assert_eq!(swapped.line, moves(&["e8g8", "e1c1"]));
        // rights that only one side has follow the pieces
        let one = fen("r3k2r/8/8/8/8/8/8/R3K2R w Kq - 0 1");
        let one = colour_swap(&one, &moves(&["e1g1"])).expect("a colour swap exists");
        assert_eq!(one.fen.0, "r3k2r/8/8/8/8/8/8/R3K2R b Qk - 0 1");
    }

    #[test]
    fn s10ap_2_the_en_passant_square_and_a_promotion_letter_move_with_the_colours() {
        let start = fen("rnbqkbnr/ppp1pppp/8/8/3pP3/8/PPPP1PPP/RNBQKBNR b KQkq e3 0 3");
        let swapped = colour_swap(&start, &moves(&["d4e3"])).expect("a colour swap exists");
        assert!(swapped.fen.0.contains(" w KQkq e6 "), "{}", swapped.fen.0);
        assert_eq!(swapped.line, moves(&["d5e6"]));
        assert_eq!(
            map_move(Look::ColourSwap, "e7e8q").as_deref(),
            Some("e2e1q")
        );
        assert_eq!(map_move(Look::Mirror, "a7b8n").as_deref(), Some("h7g8n"));
    }

    #[test]
    fn s10ap_2_a_line_that_does_not_play_gives_no_look() {
        assert!(colour_swap(&fen(WITH_CASTLING), &moves(&["a1a8"])).is_none());
        assert!(colour_swap(&fen("not a fen"), &moves(&["e2e4"])).is_none());
        assert!(map_move(Look::Mirror, "e2").is_none());
    }

    #[test]
    fn s10ap_8_the_first_sight_is_as_played_then_the_looks_follow_in_turn() {
        use Look::{AsPlayed, ColourSwap, Mirror};
        let both = [AsPlayed, ColourSwap, Mirror];
        assert_eq!(next_look(None, &both), AsPlayed);
        assert_eq!(next_look(Some(AsPlayed), &both), ColourSwap);
        assert_eq!(next_look(Some(ColourSwap), &both), Mirror);
        assert_eq!(next_look(Some(Mirror), &both), AsPlayed);
        // no mirror: as played and the colour swap take turns
        let two = [AsPlayed, ColourSwap];
        assert_eq!(next_look(Some(ColourSwap), &two), AsPlayed);
        assert_eq!(next_look(Some(AsPlayed), &two), ColourSwap);
    }

    #[test]
    fn s10ap_8_never_the_same_look_twice_in_a_row_when_there_is_another() {
        use Look::{AsPlayed, ColourSwap, Mirror};
        for available in [
            &[AsPlayed, ColourSwap][..],
            &[AsPlayed, ColourSwap, Mirror][..],
        ] {
            let mut last = None;
            for _ in 0..12 {
                let next = next_look(last, available);
                assert_ne!(Some(next), last, "{available:?}");
                last = Some(next);
            }
        }
    }

    #[test]
    fn s10ap_8_a_look_that_is_gone_starts_the_round_again() {
        use Look::{AsPlayed, ColourSwap, Mirror};
        assert_eq!(next_look(Some(Mirror), &[AsPlayed, ColourSwap]), AsPlayed);
        assert_eq!(next_look(Some(ColourSwap), &[]), AsPlayed);
    }

    /// Mutants (Batch 6 checkpoint): squares that are not on the board, FENs with too few fields
    /// and an en passant square that is not a square are refused, never turned over.
    #[test]
    fn s10ap_mut_off_board_squares_short_fens_and_bad_en_passant_are_refused() {
        for uci in ["e9e4", "i2e4", "e2e9", "e2i4", "e0e4"] {
            assert_eq!(map_move(Look::ColourSwap, uci), None, "{uci}");
            assert_eq!(map_move(Look::Mirror, uci), None, "{uci}");
        }
        let board = "4k3/8/8/8/8/8/8/4K3";
        assert!(swap_fen(&fen(&format!("{board} w - -"))).is_some());
        assert!(swap_fen(&fen(&format!("{board} w -"))).is_none());
        assert!(mirror_fen(&fen(&format!("{board} w - -"))).is_some());
        assert!(mirror_fen(&fen(&format!("{board} w -"))).is_none());
        for ep in ["i3", "e9", "zz"] {
            assert!(
                swap_fen(&fen(&format!("{board} w - {ep} 0 1"))).is_none(),
                "{ep}"
            );
            assert!(
                mirror_fen(&fen(&format!("{board} w - {ep} 0 1"))).is_none(),
                "{ep}"
            );
        }
    }
}
