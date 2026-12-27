//! Step 10o: our puzzle themes against Lichess's own tags on the 1,220 corpus puzzles. No engine:
//! the themes come from the solution line, and the mate length is read off the line (it ends in a
//! checkmate by the solver after that many of his moves). Lichess's tags are the outside reference.

use super::fixtures::Puzzle;
use super::report::Check;
use crate::model::{Eval, Fen};
use crate::themes::{
    BACK_RANK_MATE, FORK, HANGING_PIECE, MATE_IN_1, MATE_IN_2, MATE_IN_3, PIN, Themes, themes,
};

/// Our themes of a corpus puzzle: the position the solver sees, his line from there.
pub fn ours(puzzle: &Puzzle) -> Option<Themes> {
    let start = puzzle.position()?;
    let line: Vec<String> = puzzle.moves.get(1..)?.to_vec();
    Some(themes(
        &start,
        puzzle.moves.first().map(String::as_str),
        &line,
        line_score(&start, &line),
    ))
}

/// A mate in n when the line ends in checkmate by the solver (n of his moves), else nothing known.
fn line_score(start: &Fen, line: &[String]) -> Eval {
    let mut fen = start.clone();
    for uci in line {
        match fen.after_uci(uci) {
            Some(next) => fen = next,
            None => return Eval::Cp(0),
        }
    }
    let solver = line.len().div_ceil(2);
    if line.len() % 2 == 1
        && crate::material::gives_mate(&fen_before_last(start, line), &line[line.len() - 1])
    {
        return Eval::Mate(i8::try_from(solver).unwrap_or(i8::MAX));
    }
    Eval::Cp(0)
}

fn fen_before_last(start: &Fen, line: &[String]) -> Fen {
    let mut fen = start.clone();
    for uci in &line[..line.len().saturating_sub(1)] {
        if let Some(next) = fen.after_uci(uci) {
            fen = next;
        }
    }
    fen
}

fn tagged(puzzle: &Puzzle, tag: &str) -> bool {
    puzzle.themes.iter().any(|t| t == tag)
}

/// The checks of the themes: mate in 1, 2 and 3 both ways (100%), then how many of our back-rank
/// (95%), fork, pin and hanging-piece (90%) tags Lichess also gives. How many of Lichess's tags we
/// also find is reported in each check's notes, with no bar.
pub fn themes_checks(puzzles: &[Puzzle]) -> Vec<Check> {
    let rows: Vec<(&Puzzle, Themes)> = puzzles
        .iter()
        .filter_map(|p| ours(p).map(|t| (p, t)))
        .collect();
    let mut checks = Vec::new();
    for (bit, tag, name) in [
        (MATE_IN_1, "mateIn1", "mate-in-1"),
        (MATE_IN_2, "mateIn2", "mate-in-2"),
        (MATE_IN_3, "mateIn3", "mate-in-3"),
    ] {
        let id: &'static str = match name {
            "mate-in-1" => "themes-mate-in-1",
            "mate-in-2" => "themes-mate-in-2",
            _ => "themes-mate-in-3",
        };
        let mut check = Check::new(
            id,
            &format!("Themes: {name} agrees with Lichess's tag in both directions"),
            "100%",
            Some(1.0),
        );
        for (p, t) in &rows {
            let (we, they) = (t.has(bit), tagged(p, tag));
            if we || they {
                check.count(we == they, || {
                    format!(
                        "puzzle {}: we say {we}, Lichess says {they} ({})",
                        p.id,
                        p.themes.join(" ")
                    )
                });
            }
        }
        checks.push(check);
    }
    for (bit, tag, id, title, bar) in [
        (
            BACK_RANK_MATE,
            "backRankMate",
            "themes-back-rank",
            "back-rank mate",
            0.95,
        ),
        (FORK, "fork", "themes-fork", "fork", 0.90),
        (PIN, "pin", "themes-pin", "pin", 0.90),
        (
            HANGING_PIECE,
            "hangingPiece",
            "themes-hanging-piece",
            "hanging piece",
            0.90,
        ),
    ] {
        let mut check = Check::new(
            id,
            &format!("Themes: of our {title} tags, Lichess also tags them"),
            &format!("{:.0}%", bar * 100.0),
            Some(bar),
        );
        let mut found = 0;
        let mut theirs = 0;
        for (p, t) in &rows {
            let they = tagged(p, tag);
            if they {
                theirs += 1;
                if t.has(bit) {
                    found += 1;
                }
            }
            if t.has(bit) {
                check.count(they, || {
                    format!(
                        "puzzle {}: we tag {title}, Lichess says {}",
                        p.id,
                        p.themes.join(" ")
                    )
                });
            }
        }
        check.notes.push(format!(
            "of Lichess's {theirs} {title} puzzles we also tag {found} (reported, no bar)"
        ));
        checks.push(check);
    }
    checks
}
