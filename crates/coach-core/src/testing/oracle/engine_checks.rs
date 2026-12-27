//! The checks that ask an engine: the hint, Show threats, the puzzle checker and the scores. Each
//! takes any `Engine`, so the replayed suites and the live run use the same code. Where the app
//! has a function for a step (the hint's first move, the threat rule, the answer check, the UCI
//! parser) the check calls that function.

use super::fixtures::Puzzle;
use super::report::Check;
use crate::assist::{THREAT_SWING, first_move, judge_threat, threat_position};
use crate::error::EngineError;
use crate::model::{EngineLine, Eval, Fen, GameId, Limits, Look, PuzzleId, Strength};
use crate::ports::Engine;
use crate::puzzles::{Options, PuzzleError, check_move};
use crate::uci::{Collector, parse_bestmove, parse_info};
use crate::variants::{self, Variant};
use crate::winchance::grade_chance;

/// The depth of the hint and of Show threats in the app (the move map depth's default).
pub const HINT_DEPTH: u8 = 12;
/// How many puzzles the threat check compares.
pub const THREAT_PUZZLES: usize = 1000;

const ONE_LINE: Limits = Limits {
    depth: HINT_DEPTH,
    multipv: 1,
    strength: Strength::Full,
    nodes: None,
};

/// True when `uci` checkmates from `fen`.
fn mates_at_once(fen: &Fen, uci: &str) -> bool {
    fen.after_uci(uci)
        .is_some_and(|after| after.in_check() && after.legal_ucis().is_empty())
}

fn describe(puzzle: &Puzzle) -> String {
    format!(
        "puzzle {} (rating {}, {})",
        puzzle.id,
        puzzle.rating,
        puzzle.themes.join(" ")
    )
}

/// A second, deeper look at a miss, to say why in words. `None` when no deeper look was asked.
async fn look_again<E: Engine>(
    engine: &E,
    fen: &Fen,
    winning: &str,
    depth: Option<u8>,
) -> Result<String, EngineError> {
    let Some(depth) = depth else {
        return Ok(String::new());
    };
    let lines = engine
        .analyse(fen, Limits { depth, ..ONE_LINE })
        .await?
        .lines;
    let found = lines.first().and_then(|l| l.pv.first());
    Ok(if found.is_some_and(|m| m == winning) {
        format!(
            " At depth {depth} the engine finds it: the app's depth {HINT_DEPTH} is too shallow for this one."
        )
    } else {
        format!(
            " At depth {depth} the engine still prefers {}.",
            found.map_or("nothing", String::as_str)
        )
    })
}

/// The hint's move is the puzzle's winning move (any mate in one counts for a mate in one).
/// With `deeper`, each miss is searched again at that depth and the reason is written with it.
pub async fn hint_check<E: Engine>(
    engine: &E,
    puzzles: &[Puzzle],
    deeper: Option<u8>,
) -> Result<Check, EngineError> {
    let mut check = Check::new(
        "hint",
        "Hint: the app suggests the puzzle's winning move",
        "97% of the puzzles",
        Some(0.97),
    );
    for puzzle in puzzles.iter().filter(|p| p.set == "sample") {
        let (Some(fen), Some(winning)) = (puzzle.position(), puzzle.moves.get(1)) else {
            check.skip("the puzzle does not replay");
            continue;
        };
        let lines = engine.analyse(&fen, ONE_LINE).await?.lines;
        let hint = first_move(&fen, &lines).and(lines.first().and_then(|l| l.pv.first()));
        let ok = hint.is_some_and(|h| {
            h == winning || (mates_at_once(&fen, winning) && mates_at_once(&fen, h))
        });
        let why = if ok {
            String::new()
        } else {
            look_again(engine, &fen, winning, deeper).await?
        };
        check.count(ok, || {
            format!(
                "{}: winning move {winning}, the hint says {}.{why}",
                describe(puzzle),
                hint.map_or("nothing", String::as_str)
            )
        });
    }
    Ok(check)
}

/// Handed the move to the other side, Show threats draws the puzzle's winning move. The position
/// the app sees is the puzzle with the other side to move; its threat is the solver's move.
pub async fn threat_check<E: Engine>(
    engine: &E,
    puzzles: &[Puzzle],
    deeper: Option<u8>,
) -> Result<Check, EngineError> {
    let mut check = Check::new(
        "threat",
        "Show threats: the arrow is the puzzle's winning move",
        "95% of the puzzles",
        Some(0.95),
    );
    let ordered = puzzles
        .iter()
        .filter(|p| p.set == "sample")
        .chain(puzzles.iter().filter(|p| p.set == "extra"));
    for puzzle in ordered {
        if check.total >= THREAT_PUZZLES {
            break;
        }
        let (Some(fen), Some(winning)) = (puzzle.position(), puzzle.moves.get(1)) else {
            check.skip("the puzzle does not replay");
            continue;
        };
        // the app's position: the other side to move; and what it looks at from there
        let Some(now) = threat_position(&fen) else {
            check.skip("the solver is in check, so the other side cannot have the move");
            continue;
        };
        let Some(passed) = threat_position(&now) else {
            check.skip("no position with the move handed over");
            continue;
        };
        let mine = engine.analyse(&now, ONE_LINE).await?.lines;
        let theirs = engine.analyse(&passed, ONE_LINE).await?.lines;
        let verdict = judge_threat(&now, &mine, &passed, &theirs);
        let follow = match verdict.follow_up() {
            Some(follow_up) => engine.analyse(follow_up, ONE_LINE).await?.lines,
            None => Vec::new(),
        };
        let arrow = verdict.resolve(&follow);
        let drawn = theirs.first().and_then(|l| l.pv.first());
        let expected = winning
            .get(0..2)
            .zip(winning.get(2..4))
            .map(|(a, b)| (a.to_owned(), b.to_owned()));
        let ok = arrow.is_some()
            && (arrow == expected
                || drawn
                    .is_some_and(|d| mates_at_once(&passed, d) && mates_at_once(&fen, winning)));
        let why = if ok {
            String::new()
        } else if passed.after_uci(winning).is_none() {
            " The winning move takes a pawn in passing (en passant), which can only be done on the very next move; with the move handed over, that chance is gone, and Show threats never draws it.".to_owned()
        } else if drawn.is_some_and(|d| d == winning) {
            let chance = |l: &[EngineLine]| l.first().map_or(f64::NAN, |l| grade_chance(l.eval));
            let (with, without) = (chance(&theirs), 100.0 - chance(&mine));
            if with - without < THREAT_SWING {
                format!(
                    " The engine does find the move, but it is not counted as a threat: the other side has {with:.0}% with the move and still {without:.0}% if the player moves first, so having the move changes less than {THREAT_SWING:.0} points and the move takes no material at once."
                )
            } else {
                " The engine does find the move, but the app reads it as a piece escaping (a quiet move by a piece the player can take) with no follow-up: from its new square the next best move neither mates nor wins material at once.".to_owned()
            }
        } else {
            format!(
                " The engine's move at depth {HINT_DEPTH} is another one.{}",
                look_again(engine, &passed, winning, deeper).await?
            )
        };
        check.count(ok, || {
            format!(
                "{}: winning move {winning}, Show threats {}.{why}",
                describe(puzzle),
                arrow.as_ref().map_or_else(
                    || "said no threat".to_owned(),
                    |(a, b)| format!("drew {a}{b}")
                ),
            )
        });
    }
    Ok(check)
}

/// The answer check accepts the puzzle's winning move, and every other mating move where the
/// last move mates.
pub async fn checker_check<E: Engine>(
    engine: &E,
    puzzles: &[Puzzle],
    options: &Options,
) -> Result<Check, PuzzleError> {
    let mut check = Check::new(
        "puzzle-checker",
        "Puzzle answers: the winning move is accepted, and so is every other mate on the last move",
        "100%",
        Some(1.0),
    );
    let mut alternatives = 0;
    for puzzle in puzzles {
        let (Some(fen), Some(winning)) = (puzzle.position(), puzzle.moves.get(1)) else {
            check.skip("the puzzle does not replay");
            continue;
        };
        let stored = |fen: &Fen, best: &str, eval: Eval| crate::model::Puzzle {
            kind: crate::model::PuzzleKind::Mistake,
            id: PuzzleId(0),
            game: GameId(0),
            ply: 0,
            fen: fen.clone(),
            best_uci: best.to_owned(),
            line: vec![best.to_owned()],
            best_eval: eval,
        };
        let first = check_move(
            engine,
            &stored(&fen, winning, Eval::Cp(0)),
            winning,
            options,
        )
        .await?;
        check.count(first.solved(), || {
            format!("{}: refused the winning move {winning}", describe(puzzle))
        });
        let Some((last, mate)) = puzzle.last_move() else {
            continue;
        };
        if !mates_at_once(&last, &mate) {
            continue;
        }
        let at_mate = stored(&last, &mate, Eval::Mate(1));
        for other in last.legal_ucis() {
            if other == mate || !mates_at_once(&last, &other) {
                continue;
            }
            alternatives += 1;
            let verdict = check_move(engine, &at_mate, &other, options).await?;
            check.count(verdict.solved(), || {
                format!(
                    "{}: refused {other}, which also mates (the listed move is {mate})",
                    describe(puzzle)
                )
            });
        }
    }
    check
        .notes
        .push(format!("other mating moves tried: {alternatives}"));
    Ok(check)
}

/// Step 10n: the keeps-the-win rule on the puzzles with several mating moves at the end. At the
/// position before the last move, every move that mates is accepted and every other legal move is
/// refused: a mate in 1 cannot be kept by a move that does not mate. No search is asked.
pub async fn keeps_win_check<E: Engine>(
    engine: &E,
    puzzles: &[Puzzle],
    options: &Options,
) -> Result<Check, PuzzleError> {
    let mut check = Check::new(
        "puzzle-keeps-the-win",
        "Missed mates: every mating move is accepted and every move that does not mate is refused",
        "100%",
        Some(1.0),
    );
    let mut mating = 0;
    let mut quiet = 0;
    for puzzle in puzzles.iter().filter(|p| p.set == "mate") {
        let Some((last, mate)) = puzzle.last_move() else {
            check.skip("the puzzle does not replay");
            continue;
        };
        let stored = crate::model::Puzzle {
            kind: crate::model::PuzzleKind::MissedWin,
            id: PuzzleId(0),
            game: GameId(0),
            ply: 0,
            fen: last.clone(),
            best_uci: mate.clone(),
            line: vec![mate.clone()],
            best_eval: Eval::Mate(1),
        };
        for other in last.legal_ucis() {
            let mates = mates_at_once(&last, &other);
            if mates {
                mating += 1;
            } else {
                quiet += 1;
            }
            let verdict = crate::puzzles::judge(engine, &stored, 0, &other, None, options).await?;
            check.count(verdict.solved() == mates, || {
                format!(
                    "{}: {other} {} (the listed move is {mate})",
                    describe(puzzle),
                    if mates {
                        "mates and was refused"
                    } else {
                        "does not mate and was accepted"
                    }
                )
            });
        }
    }
    check.notes.push(format!(
        "mating moves tried: {mating}, other moves tried: {quiet}"
    ));
    Ok(check)
}

/// One position searched by plain Stockfish: its raw output lines, `bestmove` last.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScoreCase {
    pub fen: Fen,
    pub multipv: u8,
    pub output: Vec<String>,
}

pub fn write_scores(cases: &[ScoreCase]) -> String {
    let mut out = String::from("multipv\tfen\toutput\n");
    for case in cases {
        out.push_str(&format!("{}\t{}", case.multipv, case.fen.0));
        for line in &case.output {
            out.push('\t');
            out.push_str(line);
        }
        out.push('\n');
    }
    out
}

pub fn parse_scores(text: &str) -> Result<Vec<ScoreCase>, String> {
    text.lines()
        .skip(1)
        .filter(|l| !l.is_empty())
        .map(|line| {
            let mut f = line.split('\t');
            let multipv = f
                .next()
                .and_then(|m| m.parse().ok())
                .ok_or_else(|| format!("score line without multipv: {line}"))?;
            let fen = f
                .next()
                .ok_or_else(|| format!("score line without fen: {line}"))?;
            Ok(ScoreCase {
                fen: Fen(fen.to_owned()),
                multipv,
                output: f.map(str::to_owned).collect(),
            })
        })
        .collect()
}

/// What the app's parser reads from a case's output.
pub fn app_lines(case: &ScoreCase) -> Option<Vec<EngineLine>> {
    let mut collector = Collector::new(case.multipv);
    for line in &case.output {
        if let Some(best) = parse_bestmove(line) {
            return collector.finish(&best).ok().map(|a| a.lines);
        }
        if let Some(info) = parse_info(line) {
            collector.push(info);
        }
    }
    None
}

/// A score in words, from White's side: the one form both readings are compared in.
fn white_words(white_to_move: bool, kind: &str, value: i64) -> Option<String> {
    let sign = if white_to_move { 1 } else { -1 };
    match kind {
        "cp" => Some(format!("cp {}", sign * value)),
        // a mate of 0 means the side to move is checkmated
        "mate" if value == 0 => Some(format!(
            "{} has mated",
            if white_to_move { "Black" } else { "White" }
        )),
        "mate" => Some(format!(
            "{} mates in {}",
            if (value > 0) == white_to_move {
                "White"
            } else {
                "Black"
            },
            value.abs()
        )),
        _ => None,
    }
}

/// Reads the last exact score of each line number straight from the text, without the app's
/// parser.
pub fn plain_scores(case: &ScoreCase) -> Vec<String> {
    let white = case.fen.0.split(' ').nth(1) == Some("w");
    (1..=case.multipv.max(1))
        .filter_map(|slot| {
            case.output
                .iter()
                .filter_map(|line| {
                    let words: Vec<&str> = line.split(' ').collect();
                    let after = |key: &str, skip: usize| {
                        words
                            .iter()
                            .position(|w| *w == key)
                            .and_then(|i| words.get(i + skip))
                            .copied()
                    };
                    let number = after("multipv", 1).unwrap_or("1").parse::<u8>().ok()?;
                    let exact = !words.contains(&"lowerbound") && !words.contains(&"upperbound");
                    let value = after("score", 2)?.parse::<i64>().ok()?;
                    (number == slot && exact && words.first() == Some(&"info"))
                        .then(|| white_words(white, after("score", 1)?, value))
                        .flatten()
                })
                .next_back()
        })
        .collect()
}

/// The app's stored score (White's view) in the same words.
pub fn app_words(fen: &Fen, eval: Eval) -> String {
    let white_to_move = fen.white_to_move();
    match eval.to_white_view(white_to_move) {
        Eval::Cp(cp) => format!("cp {cp}"),
        // a stored mate of 0 or, for a mated Black, 1 on a finished board
        Eval::Mate(n) if matches!(eval, Eval::Mate(0)) => {
            format!("{} has mated", if n > 0 { "White" } else { "Black" })
        }
        Eval::Mate(n) => format!(
            "{} mates in {}",
            if n > 0 { "White" } else { "Black" },
            n.unsigned_abs()
        ),
    }
}

/// The app's scores, as it stores them from White's view, equal what plain Stockfish printed.
/// `app` holds the app's lines for each case, in the same order.
pub fn scores_check(
    id: &'static str,
    title: &str,
    cases: &[ScoreCase],
    app: &[Option<Vec<EngineLine>>],
) -> Check {
    let mut check = Check::new(id, title, "100%", Some(1.0));
    let (mut mates_for_white, mut mates_for_black) = (0, 0);
    for (i, case) in cases.iter().enumerate() {
        let plain = plain_scores(case);
        mates_for_white += usize::from(plain.iter().any(|s| s.starts_with("White m")));
        mates_for_black += usize::from(plain.iter().any(|s| s.starts_with("Black m")));
        let ours: Vec<String> = app
            .get(i)
            .and_then(Option::as_ref)
            .map(|lines| lines.iter().map(|l| app_words(&case.fen, l.eval)).collect())
            .unwrap_or_default();
        check.count(!plain.is_empty() && ours == plain, || {
            format!("{}: app {ours:?}, plain Stockfish {plain:?}", case.fen.0)
        });
    }
    check.notes.push(format!(
        "positions with a mate for White: {mates_for_white}, for Black: {mates_for_black}"
    ));
    check
}

/// Perft depth of the looks check: the same count in the position and in each of its looks.
pub const LOOKS_PERFT_DEPTH: u32 = 3;
/// How many corpus puzzles the legality property is run on.
pub const LOOKS_LEGAL_PUZZLES: usize = 500;

/// The looks a corpus puzzle has besides as played: the colour swap always, the mirror when no one
/// can castle. Each is the position the solver sees with the solver's line (Step 10ap).
fn corpus_looks(puzzle: &Puzzle) -> Vec<(Look, Variant)> {
    let (Some(fen), Some(line)) = (puzzle.position(), puzzle.moves.get(1..)) else {
        return Vec::new();
    };
    [Look::ColourSwap, Look::Mirror]
        .into_iter()
        .filter_map(|look| variants::transform(look, &fen, line).map(|v| (look, v)))
        .collect()
}

fn perft_of(fen: &Fen, depth: u32) -> Option<u64> {
    Some(shakmaty::perft(&fen.position()?, depth))
}

/// Step 10ap: every look is the same position seen another way, so it has the same number of
/// moves: perft to `LOOKS_PERFT_DEPTH` of each corpus puzzle position and each of its looks, bar
/// 100%. And the line of each look is legal move by move on the first `LOOKS_LEGAL_PUZZLES`
/// puzzles. No engine is asked.
pub fn looks_offline_checks(puzzles: &[Puzzle]) -> Vec<Check> {
    let mut perft = Check::new(
        "looks-perft",
        "Puzzle looks: the same number of moves to depth 3 as the puzzle position",
        "100%",
        Some(1.0),
    );
    let mut legal = Check::new(
        "looks-legal",
        "Puzzle looks: every move of the line is legal where it is played",
        "100%",
        Some(1.0),
    );
    let mut mirrored = 0;
    for (n, puzzle) in puzzles.iter().enumerate() {
        let Some(fen) = puzzle.position() else {
            perft.skip("the puzzle does not replay");
            continue;
        };
        let Some(base) = perft_of(&fen, LOOKS_PERFT_DEPTH) else {
            perft.skip("the position is not legal");
            continue;
        };
        let looks = corpus_looks(puzzle);
        if !looks.iter().any(|(look, _)| *look == Look::Mirror) {
            perft.skip("no mirror: someone can castle");
        }
        for (look, variant) in looks {
            mirrored += usize::from(look == Look::Mirror);
            let found = perft_of(&variant.fen, LOOKS_PERFT_DEPTH);
            perft.count(found == Some(base), || {
                format!(
                    "{}: {} has {found:?} moves to depth {LOOKS_PERFT_DEPTH}, the puzzle {base}",
                    describe(puzzle),
                    look.as_str()
                )
            });
            if n < LOOKS_LEGAL_PUZZLES {
                let mut here = variant.fen.clone();
                let mut ok = !variant.line.is_empty();
                for uci in &variant.line {
                    match here.after_uci(uci) {
                        Some(next) => here = next,
                        None => {
                            ok = false;
                            break;
                        }
                    }
                }
                legal.count(ok, || {
                    format!(
                        "{}: the {} line is not legal",
                        describe(puzzle),
                        look.as_str()
                    )
                });
            }
        }
    }
    perft.notes.push(format!("mirrored looks: {mirrored}"));
    vec![perft, legal]
}

/// Step 10ap: where the engine finds the puzzle's winning move, it finds the swapped and the
/// mirrored winning move in each look, bar 100%. A look is the same position seen another way, so
/// its best move is the same move seen that way; a miss is a look the engine check would drop,
/// and is listed. Only the sample puzzles whose own winning move the engine finds are used (the
/// hint check reports the others), and a look whose winning move mates accepts any mate.
pub async fn looks_check<E: Engine>(
    engine: &E,
    puzzles: &[Puzzle],
    deeper: Option<u8>,
) -> Result<Check, EngineError> {
    let mut check = Check::new(
        "looks-answers",
        "Puzzle looks: the engine finds the swapped and the mirrored winning move",
        "100%",
        Some(1.0),
    );
    for puzzle in puzzles.iter().filter(|p| p.set == "sample") {
        let (Some(fen), Some(winning)) = (puzzle.position(), puzzle.moves.get(1)) else {
            continue;
        };
        let lines = engine.analyse(&fen, ONE_LINE).await?.lines;
        let found = first_move(&fen, &lines).and(lines.first().and_then(|l| l.pv.first()));
        let finds = found.is_some_and(|h| {
            h == winning || (mates_at_once(&fen, winning) && mates_at_once(&fen, h))
        });
        if !finds {
            check.skip("the engine does not find the puzzle's own winning move");
            continue;
        }
        for (look, variant) in corpus_looks(puzzle) {
            let Some(expected) = variant.line.first() else {
                continue;
            };
            let agrees = |lines: &[EngineLine]| {
                lines.first().and_then(|l| l.pv.first()).is_some_and(|t| {
                    t == expected
                        || (mates_at_once(&variant.fen, expected) && mates_at_once(&variant.fen, t))
                })
            };
            let lines = engine.analyse(&variant.fen, ONE_LINE).await?.lines;
            let mut ok = agrees(&lines);
            let mut top = lines.first().and_then(|l| l.pv.first()).cloned();
            if !ok && let Some(depth) = deeper {
                // a search of depth 12 can swap two near-equal moves, or miss a long mate: the
                // same second look as the hint's, deeper
                let again = engine
                    .analyse(&variant.fen, Limits { depth, ..ONE_LINE })
                    .await?
                    .lines;
                if agrees(&again) {
                    ok = true;
                    check.notes.push(format!(
                        "{}: the {} look needed a search of depth {depth}",
                        describe(puzzle),
                        look.as_str()
                    ));
                } else {
                    top = again.first().and_then(|l| l.pv.first()).cloned();
                }
            }
            check.count(ok, || {
                format!(
                    "{}: the {} look expects {expected}, the engine says {}",
                    describe(puzzle),
                    look.as_str(),
                    top.as_deref().unwrap_or("nothing")
                )
            });
        }
    }
    Ok(check)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn case(fen: &str, output: &[&str]) -> ScoreCase {
        ScoreCase {
            fen: Fen(fen.to_owned()),
            multipv: 1,
            output: output.iter().map(|l| (*l).to_owned()).collect(),
        }
    }

    #[test]
    fn s10ap_mut_perft_counts_the_moves_of_the_start_position() {
        assert_eq!(
            perft_of(&Fen(crate::model::START_FEN.to_owned()), 3),
            Some(8902)
        );
        assert_eq!(perft_of(&Fen("not a fen".to_owned()), 3), None);
    }

    #[test]
    fn s10al_10_scores_are_compared_from_whites_side_with_mates() {
        let black = case(
            "4k3/8/8/8/8/8/8/4K2R b - - 0 1",
            &[
                "info depth 1 multipv 1 score cp -400 pv e8d7",
                "info depth 2 multipv 1 score cp -520 pv e8d7",
                "info depth 3 multipv 1 score cp 9 lowerbound pv e8d7",
                "bestmove e8d7",
            ],
        );
        assert_eq!(plain_scores(&black), vec!["cp 520"]);
        let mated = case(
            "7k/6Q1/6K1/8/8/8/8/8 b - - 0 1",
            &["info depth 0 score mate 0", "bestmove (none)"],
        );
        assert_eq!(plain_scores(&mated), vec!["White has mated"]);
        let mating = case(
            "6k1/8/6K1/8/8/8/8/R7 w - - 0 1",
            &["info depth 4 score mate 1 pv a1a8", "bestmove a1a8"],
        );
        assert_eq!(plain_scores(&mating), vec!["White mates in 1"]);
        let cases = [black, mated, mating];
        let app: Vec<_> = cases.iter().map(app_lines).collect();
        let check = scores_check("scores", "Scores", &cases, &app);
        assert!(check.met(), "{}", check.summary());
        // a wrong sign is caught
        let wrong = vec![
            Some(vec![EngineLine {
                eval: Eval::Cp(520),
                pv: Vec::new(),
            }]),
            app[1].clone(),
            app[2].clone(),
        ];
        let check = scores_check("scores", "Scores", &cases, &wrong);
        assert!(!check.met());
        assert_eq!(check.misses.len(), 1);
        assert_eq!(parse_scores(&write_scores(&cases)), Ok(cases.to_vec()));
    }
}
