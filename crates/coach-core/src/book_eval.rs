//! The engine's word on every line of the opening book (Step 10ax). One look at each book line,
//! made once by `coach book-eval` and shipped as `data/openings-eval.tsv` (the line, centipawns
//! for White, the depth searched). The Openings screen reads it to say, for a line he never played,
//! whether it is good for him, level or bad. The file never changes after it is made; the engine
//! is not asked again while the app runs.

use crate::material::position;
use crate::model::{Color, Fen};
use shakmaty::{CastlingMode, Position as _, san::San};
use std::collections::HashMap;
use std::sync::OnceLock;

/// The shipped evals: `moves<TAB>centipawns for White<TAB>depth`, one header line.
const EVALS: &str = include_str!("../data/openings-eval.tsv");

/// The depth the shipped file was made at.
pub const DEPTH: u8 = 12;
/// A line is good or bad for a side from this many centipawns (0.7 of a pawn) in its favour or against.
pub const WORD_CP: i32 = 70;
/// What a mate counts as, in centipawns: far beyond any pawn count.
pub const MATE_CP: i32 = 1500;
/// The score of the start position, White's way: what the first move of a line is measured against.
pub const START_CP: i32 = 30;
/// A rise this big for a side between two neighbouring scored points of a line is a slip by the other side.
pub const SLIP_CP: i32 = 40;

/// One line of the book as the dataset gives it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BookLine {
    pub eco: &'static str,
    /// "Italian Game: Giuoco Piano".
    pub name: &'static str,
    /// SAN with move numbers, as in the dataset: `1. e4 e5 2. Nf3`.
    pub moves: &'static str,
}

impl BookLine {
    /// The family: the name up to the first colon.
    pub fn family(&self) -> &'static str {
        crate::details::opening_family(self.name)
    }

    /// The variation: what follows the colon; `None` for the family's own line.
    pub fn variation(&self) -> Option<&'static str> {
        self.name
            .split_once(':')
            .map(|(_, v)| v.trim())
            .filter(|v| !v.is_empty())
    }
}

/// Every line of the book, in the dataset's order.
pub fn lines() -> impl Iterator<Item = BookLine> {
    crate::openings::dataset_lines().map(|(eco, name, moves)| BookLine { eco, name, moves })
}

/// One move of a book line with the position after it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub san: String,
    pub uci: String,
    pub fen: Fen,
}

/// Plays the SAN moves of a book line from the start; `None` when a move cannot be read.
pub fn replay(moves: &str) -> Option<Vec<Step>> {
    let mut pos = position(&Fen(crate::model::START_FEN.into()))?;
    let mut out = Vec::new();
    for token in moves.split_whitespace() {
        if token.ends_with('.') {
            continue;
        }
        let mv = token.parse::<San>().ok()?.to_move(&pos).ok()?;
        let uci = shakmaty::uci::UciMove::from_move(mv, CastlingMode::Standard).to_string();
        pos.play_unchecked(mv);
        let fen = Fen(
            shakmaty::fen::Fen::from_position(&pos, shakmaty::EnPassantMode::Legal).to_string(),
        );
        out.push(Step {
            san: token.to_owned(),
            uci,
            fen,
        });
    }
    Some(out)
}

/// What the engine's word is for one side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Word {
    Good,
    Level,
    Bad,
}

impl Word {
    pub fn as_str(self) -> &'static str {
        match self {
            Word::Good => "good",
            Word::Level => "level",
            Word::Bad => "bad",
        }
    }
}

/// The word for `side` from a score in centipawns for White: good from 0.7 pawns in its favour, bad
/// from 0.7 against, level between.
pub fn word(cp_white: i32, side: Color) -> Word {
    let mine = match side {
        Color::White => cp_white,
        Color::Black => -cp_white,
    };
    if mine >= WORD_CP {
        Word::Good
    } else if mine <= -WORD_CP {
        Word::Bad
    } else {
        Word::Level
    }
}

/// The scored points of a line, White's way: the start, every shorter beginning of the line that is
/// itself a line of the book, and the line. Empty when the line itself has no score.
pub fn scored_points(moves: &str) -> Vec<i32> {
    let mut out = vec![START_CP];
    let mut so_far = String::new();
    for token in moves.split_whitespace() {
        if !so_far.is_empty() {
            so_far.push(' ');
        }
        so_far.push_str(token);
        if token.ends_with('.') {
            continue;
        }
        if so_far != moves
            && let Some(cp) = cp_white(&so_far)
        {
            out.push(cp);
        }
    }
    match cp_white(moves) {
        Some(cp) => out.push(cp),
        None => out.clear(),
    }
    out
}

/// The score rose [`SLIP_CP`] or more for `side` in one step between two scored points of the line.
pub fn rose_for(moves: &str, side: Color) -> bool {
    let sign = match side {
        Color::White => 1,
        Color::Black => -1,
    };
    scored_points(moves)
        .windows(2)
        .any(|w| (w[1] - w[0]) * sign >= SLIP_CP)
}

/// One line of the file: the book line, the centipawns for White, the depth.
pub fn format_line(moves: &str, cp_white: i32, depth: u8) -> String {
    format!("{moves}\t{cp_white}\t{depth}")
}

/// Reads a file made by `format_line` (the header and lines that do not read are skipped).
pub fn parse(tsv: &str) -> HashMap<String, i32> {
    tsv.lines()
        .skip(1)
        .filter_map(|line| {
            let mut cols = line.split('\t');
            let moves = cols.next()?;
            let cp = cols.next()?.parse::<i32>().ok()?;
            Some((moves.to_owned(), cp))
        })
        .collect()
}

// a OnceLock reads the shipped file once and shares it afterwards
fn shipped() -> &'static HashMap<String, i32> {
    static MAP: OnceLock<HashMap<String, i32>> = OnceLock::new();
    MAP.get_or_init(|| parse(EVALS))
}

/// The shipped score of a book line in centipawns for White; `None` for a line that is not there.
pub fn cp_white(moves: &str) -> Option<i32> {
    shipped().get(moves).copied()
}

/// How many lines the shipped file holds.
pub fn shipped_len() -> usize {
    shipped().len()
}

#[cfg(test)]
mod tests {
    use super::*;

    // Step 10bb part 2 (missed mutants): the shipped score of a line is the file's, a stranger is none
    #[test]
    fn s10ax_30_a_shipped_line_gives_its_own_score_and_an_unknown_line_none() {
        let map = shipped();
        assert!(map.len() > 100);
        for (moves, cp) in map.iter().take(500) {
            assert_eq!(cp_white(moves), Some(*cp), "{moves}");
        }
        assert!(map.values().any(|cp| *cp != 0 && *cp != 1 && *cp != -1));
        assert_eq!(cp_white("a2a3 a7a6 a3a4 a6a5 h2h3"), None);
        assert_eq!(cp_white(""), None);
    }

    #[test]
    fn s10ax_30_a_score_of_seventy_centipawns_is_the_edge_of_good_and_bad() {
        assert_eq!(word(70, Color::White), Word::Good);
        assert_eq!(word(69, Color::White), Word::Level);
        assert_eq!(word(-69, Color::White), Word::Level);
        assert_eq!(word(-70, Color::White), Word::Bad);
    }

    #[test]
    fn s10bk_3_a_rise_of_forty_in_one_step_of_the_line_is_their_slip() {
        // every point is a line of the book with its own score, plus the start at +30
        for line in lines().take(400) {
            let points = scored_points(line.moves);
            assert_eq!(points.first(), Some(&START_CP), "{}", line.moves);
            assert_eq!(
                points.last().copied(),
                cp_white(line.moves),
                "{}",
                line.moves
            );
        }
        assert!(scored_points("a2a3 a7a6").is_empty());
        // 1. g3 g5: from +16 to +113 in Black's move, a slip by Black
        assert_eq!(scored_points("1. g3 g5"), [30, 16, 113]);
        assert!(rose_for("1. g3 g5", Color::White));
        assert!(!rose_for("1. g3 g5", Color::Black));
        // the edge grows move by move: never 40 at once
        assert_eq!(scored_points("1. d4 e6 2. c4 b6"), [30, 19, 42, 77]);
        assert!(!rose_for("1. d4 e6 2. c4 b6", Color::White));
    }

    /// The measured numbers of Step 10bk: over every shipped line.
    #[test]
    fn s10bk_4_the_words_over_every_line_are_true() {
        let (mut decided, mut slipped, mut plain) = (0, 0, 0);
        for l in lines() {
            let cp = cp_white(l.moves).unwrap_or(0);
            let side = if cp >= WORD_CP {
                Color::White
            } else if cp <= -WORD_CP {
                Color::Black
            } else {
                continue;
            };
            decided += 1;
            if rose_for(l.moves, side) {
                slipped += 1;
            } else {
                plain += 1;
            }
        }
        assert_eq!((decided, slipped, plain), (890, 749, 141));
    }

    #[test]
    fn s10ax_30_black_reads_the_score_the_other_way_round() {
        assert_eq!(word(150, Color::Black), Word::Bad);
        assert_eq!(word(-150, Color::Black), Word::Good);
        assert_eq!(word(20, Color::Black), Word::Level);
        assert_eq!(Word::Level.as_str(), "level");
    }

    #[test]
    fn s10ax_30_a_file_line_reads_back_and_the_header_is_skipped() {
        let text = format!(
            "moves\tcp_white\tdepth\n{}\n{}\nbroken line\n",
            format_line("1. e4", 25, 12),
            format_line("1. d4 d5", -8, 12)
        );
        let read = parse(&text);
        assert_eq!(read.len(), 2);
        assert_eq!(read.get("1. e4"), Some(&25));
        assert_eq!(read.get("1. d4 d5"), Some(&-8));
    }

    #[test]
    fn s10ax_30_a_book_line_splits_into_family_and_variation() {
        let line = BookLine {
            eco: "C50",
            name: "Italian Game: Giuoco Piano",
            moves: "1. e4",
        };
        assert_eq!(line.family(), "Italian Game");
        assert_eq!(line.variation(), Some("Giuoco Piano"));
        let own = BookLine {
            eco: "C50",
            name: "Italian Game",
            moves: "1. e4",
        };
        assert_eq!(own.variation(), None);
    }

    #[test]
    fn s10ax_30_a_line_replays_into_moves_and_positions() {
        let steps = replay("1. e4 e5 2. Nf3").unwrap_or_default();
        let sans: Vec<&str> = steps.iter().map(|s| s.san.as_str()).collect();
        let ucis: Vec<&str> = steps.iter().map(|s| s.uci.as_str()).collect();
        assert_eq!(sans, ["e4", "e5", "Nf3"]);
        assert_eq!(ucis, ["e2e4", "e7e5", "g1f3"]);
        assert_eq!(
            steps[2].fen.0,
            "rnbqkbnr/pppp1ppp/8/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R b KQkq - 1 2"
        );
        assert_eq!(replay("1. e4 e9"), None);
    }

    #[test]
    fn s10ax_30_every_line_of_the_book_replays() {
        assert!(lines().count() > 3000);
        assert!(lines().all(|l| replay(l.moves).is_some()));
    }

    /// The shipped file has a score for every line of the book (made once by `coach book-eval`).
    #[test]
    fn s10ax_30_the_shipped_file_covers_every_book_line() {
        let missing: Vec<&str> = lines()
            .map(|l| l.moves)
            .filter(|m| cp_white(m).is_none())
            .take(3)
            .collect();
        assert!(missing.is_empty(), "no score for: {missing:?}");
        assert_eq!(shipped_len(), lines().count());
    }
}
