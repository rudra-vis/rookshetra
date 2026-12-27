//! What a puzzle asks for, in words (Step 10aw, "Show the goal"). The rule is Lichess's
//! (`cook.py` of its puzzle tagger): a line that ends in checkmate is "Mate in N"; otherwise the
//! score of the best line, from the solver's side, decides between winning, getting an advantage
//! and holding the balance. No new engine search: our own puzzles use the stored score, Lichess
//! puzzles their own tags.

use crate::material::{play_uci, position};
use crate::model::{Eval, Fen};
use shakmaty::Position;

/// Above this many centipawns for the solver the goal is to win (Lichess's "crushing").
pub const CRUSHING_CP: i32 = 600;
/// Above this many the goal is a clear advantage (Lichess's "advantage").
pub const ADVANTAGE_CP: i32 = 200;
/// The Lichess tags that say the same, kept with a shipped puzzle beside its themes.
pub const GOAL_TAGS: [&str; 2] = ["crushing", "advantage"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Goal {
    MateIn(u32),
    Win,
    Advantage,
    Balance,
}

impl Goal {
    /// The words shown behind "Show the goal".
    pub fn words(self) -> String {
        match self {
            Goal::MateIn(n) => format!("Mate in {n}"),
            Goal::Win => "Win decisively".to_owned(),
            Goal::Advantage => "Get a clear advantage".to_owned(),
            Goal::Balance => "Hold the balance".to_owned(),
        }
    }
}

/// The solver's moves in a line that starts with the solver, when playing it ends in checkmate.
fn mate_length_of(fen: &Fen, line: &[String]) -> Option<u32> {
    let mut pos = position(fen)?;
    for uci in line {
        pos = play_uci(&pos, uci)?;
    }
    pos.is_checkmate()
        .then(|| u32::try_from(line.len().div_ceil(2)).unwrap_or(u32::MAX))
}

/// The goal of one of his own puzzles: `line` is the stored solution from `fen`, `best` the stored
/// score from the solver's side. A forced mate whose stored line stops short of it is a win.
pub fn of_own(fen: &Fen, line: &[String], best: Eval) -> Goal {
    if let Some(n) = mate_length_of(fen, line) {
        return Goal::MateIn(n);
    }
    match best {
        Eval::Mate(n) if n > 0 => Goal::Win,
        Eval::Cp(cp) if cp > CRUSHING_CP => Goal::Win,
        Eval::Cp(cp) if cp > ADVANTAGE_CP => Goal::Advantage,
        _ => Goal::Balance,
    }
}

/// The goal of a Lichess puzzle: `line` is the solution from the position the solver sees.
pub fn of_lichess(fen: &Fen, line: &[String], tags: &[String]) -> Goal {
    if let Some(n) = mate_length_of(fen, line) {
        return Goal::MateIn(n);
    }
    let has = |tag: &str| tags.iter().any(|t| t == tag);
    if has("crushing") {
        Goal::Win
    } else if has("advantage") {
        Goal::Advantage
    } else {
        Goal::Balance
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::START_FEN;

    // Step 10bb part 2 (missed mutants in of_own): only a mate FOR the solver is a win
    #[test]
    fn s10aw_11_a_mate_score_is_a_win_only_when_it_is_for_the_solver() {
        let fen = Fen(START_FEN.to_owned());
        let none: Vec<String> = Vec::new();
        assert_eq!(of_own(&fen, &none, Eval::Mate(3)), Goal::Win);
        assert_eq!(of_own(&fen, &none, Eval::Mate(1)), Goal::Win);
        assert_eq!(of_own(&fen, &none, Eval::Mate(-3)), Goal::Balance);
        assert_eq!(of_own(&fen, &none, Eval::Mate(0)), Goal::Balance);
    }

    fn line(moves: &str) -> Vec<String> {
        moves.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn s10aw_11_the_score_picks_the_goal_at_lichess_thresholds() {
        let start = Fen(START_FEN.into());
        let quiet = line("e2e4 e7e5");
        for (cp, goal) in [
            (-150, Goal::Balance),
            (0, Goal::Balance),
            (200, Goal::Balance),
            (201, Goal::Advantage),
            (600, Goal::Advantage),
            (601, Goal::Win),
        ] {
            assert_eq!(of_own(&start, &quiet, Eval::Cp(cp)), goal, "{cp} cp");
        }
    }

    #[test]
    fn s10aw_11_a_line_that_ends_in_mate_is_mate_in_n() {
        // back rank: one move
        let back_rank = Fen("6k1/5ppp/8/8/8/8/8/R6K w - - 0 1".into());
        assert_eq!(
            of_own(&back_rank, &line("a1a8"), Eval::Mate(1)),
            Goal::MateIn(1)
        );
        // fool's mate seen two solver moves earlier: the solver (Black) moves first and third
        let start = Fen("rnbqkbnr/pppppppp/8/8/8/5P2/PPPPP1PP/RNBQKBNR b KQkq - 0 1".into());
        assert_eq!(
            of_own(&start, &line("e7e5 g2g4 d8h4"), Eval::Mate(2)),
            Goal::MateIn(2)
        );
        // a forced mate whose stored line stops before it
        assert_eq!(of_own(&start, &line("e7e5"), Eval::Mate(5)), Goal::Win);
        assert_eq!(Goal::MateIn(2).words(), "Mate in 2");
    }

    #[test]
    fn s10aw_11_a_lichess_puzzle_takes_its_tags() {
        let start = Fen(START_FEN.into());
        let quiet = line("e2e4");
        let of = |tags: &str| of_lichess(&start, &quiet, &line(tags));
        assert_eq!(of("fork crushing"), Goal::Win);
        assert_eq!(of("pin advantage"), Goal::Advantage);
        assert_eq!(of("hangingPiece"), Goal::Balance);
        let back_rank = Fen("6k1/5ppp/8/8/8/8/8/R6K w - - 0 1".into());
        assert_eq!(
            of_lichess(&back_rank, &line("a1a8"), &line("mateIn1")),
            Goal::MateIn(1)
        );
        assert_eq!(Goal::Win.words(), "Win decisively");
        assert_eq!(Goal::Advantage.words(), "Get a clear advantage");
        assert_eq!(Goal::Balance.words(), "Hold the balance");
    }
}
