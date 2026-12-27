//! `coach card-counts` (hidden, Step 10bl): what the cards of the analysed own games say, counted,
//! so a change to the cards can be compared before and after. It reads the database and prints
//! counts; `--turns` and `--sample` write lists that name games, for a folder that is not in git.

use crate::report::{load, sample_indices};
use anyhow::{Context, Result};
use coach_core::explain::{MoveExplanation, explain_game};
use coach_core::grades::{Grade, GradedMove, grade_game_with, mover_chance};
use coach_core::labels::first_mover;
use coach_core::model::{Color, Eval, GameId, GameResult, PlyEval, StoredGame};
use coach_core::movefacts::facts_graded;
use coach_core::winchance::GradeThresholds;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

pub struct Args {
    pub db: Option<PathBuf>,
    pub config: PathBuf,
    /// Write one line per decided game: its id and the move the game turned on.
    pub turns: Option<PathBuf>,
    /// Write this many weak cards, picked by `seed`, with the position.
    pub sample: Option<(usize, u64, PathBuf)>,
}

/// The main lines that name no piece, square or mate. Since Step 10bo no card says any of them but
/// "misses the only good move": the count stays, to show it.
const VAGUE: [&str; 11] = [
    "is a slip in an easy position",
    " the advantage.",
    "position worse",
    "gives up part of",
    "loses a little ground",
    "does not use the chance",
    "misses the only good move",
    "back into the game",
    "lets a won game slip",
    "short of time",
    "passes up a chance",
];

/// The first sentence of a line.
fn first_sentence(text: &str) -> &str {
    text.find(". ").map_or(text, |at| &text[..=at])
}

pub fn is_vague(main: &str) -> bool {
    let first = first_sentence(main);
    VAGUE.iter().any(|v| first.contains(v))
}

/// Which reason a main line gives, told by its words.
pub fn reason_kind(main: &str) -> &'static str {
    let soon = |text: &str| {
        text.split_whitespace()
            .skip_while(|w| *w != "within")
            .nth(1)
            .and_then(|w| w.parse::<u32>().ok())
            .unwrap_or(1)
            <= 3
    };
    let has = |words: &str| main.contains(words);
    if has("changed almost nothing") {
        "no real change"
    } else if has(" checks in a row") {
        "i king chased"
    } else if has(" lets ") && has(", which ") {
        "a their answer"
    } else if has(" takes away ") && has(" answer to ") {
        "c answer gone"
    } else if has(" king open: ") {
        "d king checked"
    } else if has(" does that too, and takes space ") {
        "f centre too"
    } else if has("No single reason") {
        "h none"
    } else if has(" gives ") && has(" pieces more room: ")
        || ["A few moves after ", "After "]
            .iter()
            .any(|w| main.starts_with(w))
        || has(" takes more space for ")
        || has(" attacks ") && has(" does not.")
    {
        "g counted"
    } else if has(" loses ") && (has(" within ") || has(" at once.")) || has(", which wins ") {
        if soon(main) {
            "b material soon"
        } else {
            "e material later"
        }
    } else {
        "named on the board"
    }
}

/// What a better-move line says, told by its words.
pub fn fix_kind(fix: &str) -> &'static str {
    let Some((_, said)) = fix.split_once([',', '.']) else {
        return "no better move";
    };
    if said.starts_with(" checkmate in ") || said.starts_with(" It gives checkmate") {
        "the mate"
    } else if said.contains(" can still be met with ") {
        "the answer that stays"
    } else if said.starts_with(" It stops that") {
        "it stops that"
    } else if said.starts_with(" It ") {
        "what it does"
    } else if said.is_empty() || said == " Best play goes on like this:" {
        "only the moves"
    } else {
        "where its line goes"
    }
}

/// A move called weak while the chance on its card goes up for the side that played it (Step 10br):
/// the grade's number and the chart's come from two searches.
pub fn contradicts(card: &MoveExplanation, mover: Color, me: Option<Color>) -> bool {
    let (was, is) = (card.chance_before, card.chance_after);
    let up = if mover == me.unwrap_or(Color::White) {
        is.saturating_sub(was)
    } else {
        was.saturating_sub(is)
    };
    up >= 2
}

struct Game<'a> {
    id: GameId,
    game: &'a StoredGame,
    rows: &'a [PlyEval],
    graded: Vec<GradedMove>,
}

fn analysed<'a>(
    games: &'a [(GameId, StoredGame, Vec<PlyEval>)],
    thresholds: &GradeThresholds,
) -> Vec<Game<'a>> {
    games
        .iter()
        .filter(|(_, g, rows)| !g.plies.is_empty() && rows.len() == g.plies.len() + 1)
        .map(|(id, game, rows)| {
            let seconds: Vec<Option<Eval>> = rows.iter().map(|r| r.second).collect();
            let graded = grade_game_with(
                rows,
                &game.plies,
                first_mover(&game.plies),
                &seconds,
                thresholds,
            );
            Game {
                id: *id,
                game,
                rows,
                graded,
            }
        })
        .collect()
}

/// The move a decided game turned on, over all of them; `turns` gets one line per game.
fn turning(games: &[Game<'_>], turns: &mut String) -> String {
    let (mut decided, mut answered, mut fine, mut small, mut biggest) = (0, 0, 0, 0, 0);
    let mut lost = 0.0;
    for g in games {
        let loser = match g.game.result {
            GameResult::WhiteWins => Color::Black,
            GameResult::BlackWins => Color::White,
            GameResult::Draw | GameResult::Unfinished => continue,
        };
        decided += 1;
        let first = first_mover(&g.game.plies);
        let Some(facts) = facts_graded(g.rows, g.game, &g.graded) else {
            continue;
        };
        let loss = |i: usize| {
            mover_chance(loser, g.rows[i].eval) - mover_chance(loser, g.rows[i + 1].eval)
        };
        let theirs = (0..g.game.plies.len())
            .filter(|i| (u32::try_from(*i).unwrap_or(0).is_multiple_of(2)) == (first == loser));
        let max = theirs.fold(None::<usize>, |best, i| match best {
            Some(b) if loss(b) >= loss(i) => Some(b),
            _ => Some(i),
        });
        let Some(at) = facts.iter().position(|f| f.turning_point) else {
            turns.push_str(&format!("{} -\n", g.id.0));
            continue;
        };
        turns.push_str(&format!("{} {at}\n", g.id.0));
        answered += 1;
        let grade = g.graded[at].grade;
        if matches!(
            grade,
            Grade::Brilliant
                | Grade::Great
                | Grade::Best
                | Grade::Excellent
                | Grade::Good
                | Grade::Book
        ) {
            fine += 1;
        }
        if loss(at) < 10.0 {
            small += 1;
        }
        if max == Some(at) {
            biggest += 1;
        }
        lost += loss(at);
    }
    format!(
        "turning point: {decided} decided games, {answered} with an answer\n  a fine move: {fine}\n  a loss under 10 points: {small}\n  the biggest mistake of the game: {biggest}\n  points lost on average: {:.0}\n",
        lost / f64::from(answered.max(1))
    )
}

struct Weak {
    game: i64,
    ply: usize,
    fen: String,
    san: String,
    before: String,
    lines: Vec<String>,
}

pub fn count(
    games: &[(GameId, StoredGame, Vec<PlyEval>)],
    thresholds: &GradeThresholds,
    turns: &mut String,
) -> (String, Vec<String>) {
    let games = analysed(games, thresholds);
    let mut out = turning(&games, turns);
    let (mut weak, mut vague, mut against, mut tiny) = (0, 0, 0, 0);
    let (mut unchanged, mut same, mut further) = (0, 0, 0);
    // how many half-moves the board plays for a sentence, and how many cards name a mate
    let mut films: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut kinds: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut fixes: BTreeMap<&'static str, usize> = BTreeMap::new();
    // moves that are not weak: a small loss with its better move, and one with no single reason
    let (mut little, mut bare, mut silent, mut mates) = (0, 0, 0, 0);
    let mut picks: Vec<Weak> = Vec::new();
    for g in &games {
        let first = first_mover(&g.game.plies);
        let facts = facts_graded(g.rows, g.game, &g.graded).unwrap_or_default();
        let cards = explain_game(g.rows, &g.game.plies, &g.graded, &facts, g.game.my_color);
        for (i, card) in cards.iter().enumerate() {
            let (Some(card), Some(graded)) = (card, g.graded.get(i)) else {
                continue;
            };
            let mover = if i.is_multiple_of(2) == (first == Color::White) {
                Color::White
            } else {
                Color::Black
            };
            further += usize::from(
                card.note
                    .as_deref()
                    .is_some_and(|n| n.contains("saw further")),
            );
            if !matches!(
                graded.grade,
                Grade::Inaccuracy | Grade::Mistake | Grade::Miss | Grade::Blunder
            ) {
                match &card.little {
                    Some(l) => {
                        little += 1;
                        bare += usize::from(l.why.starts_with("No single reason"));
                    }
                    None if graded.drop < 2.0 || card.calm => {}
                    None => {
                        let mate = |r: &PlyEval| matches!(r.eval, Eval::Mate(_));
                        let around = g.rows[i..].iter().take(2).any(mate)
                            || matches!(g.rows[i].second, Some(Eval::Mate(_)));
                        if around {
                            mates += 1;
                        } else {
                            silent += 1;
                        }
                    }
                }
                continue;
            }
            weak += 1;
            if graded.drop < 2.0 {
                tiny += 1;
            }
            against += usize::from(contradicts(card, mover, g.game.my_color));
            same += usize::from(
                graded.drop >= 2.0 && card.chance_before.abs_diff(card.chance_after) < 2,
            );
            *films
                .entry(match card.film.as_ref().map(|f| f.steps.len()) {
                    None if card.main_show.is_some() => "one picture",
                    None => "only words",
                    Some(..=6) => "2 to 6 moves",
                    Some(_) => "more than 6 moves",
                })
                .or_default() += 1;
            let main = card.main.as_deref().unwrap_or_default();
            if !card.why {
                unchanged += 1;
            }
            if is_vague(main) {
                vague += 1;
            }
            *kinds.entry(reason_kind(main)).or_default() += 1;
            *fixes
                .entry(fix_kind(card.fix.as_deref().unwrap_or_default()))
                .or_default() += 1;
            picks.push(Weak {
                game: g.id.0,
                ply: i,
                fen: g.game.plies[i].fen_before.0.clone(),
                san: g.game.plies[i].san.clone(),
                before: g.game.plies[i].uci.clone(),
                lines: {
                    let mut lines = coach_core::explain::lines(card);
                    lines.push(format!(
                        "engine line: {}",
                        coach_core::explain::san_line(
                            &g.game.plies[i].fen_before,
                            &g.rows[i].pv,
                            8
                        )
                        .join(" ")
                    ));
                    if let Some(after) = g.game.plies[i].fen_before.after_uci(&g.game.plies[i].uci)
                    {
                        lines.push(format!(
                            "their line: {}",
                            coach_core::explain::san_line(&after, &g.rows[i + 1].pv, 8).join(" ")
                        ));
                    }
                    lines.push(format!("uci best: {}", g.rows[i].pv.join(" ")));
                    lines.push(format!("uci theirs: {}", g.rows[i + 1].pv.join(" ")));
                    lines
                },
            });
        }
    }
    out += &format!(
        "weak moves (both sides): {weak}\n  under 2 points: {tiny}\n  main line that names nothing: {vague}\n"
    );
    for (kind, n) in &kinds {
        out += &format!("  main line, {kind}: {n}\n");
    }
    for (kind, n) in &fixes {
        out += &format!("  better move, {kind}: {n}\n");
    }
    for (kind, n) in &films {
        out += &format!("  on the board, {kind}: {n}\n");
    }
    out += &format!("weak cards that say \"It changed almost nothing\": {unchanged}\n");
    out += &format!(
        "weak cards that lost 2 points or more and print the same chance: {same}\ncards of good moves where the computer saw further: {further}\n"
    );
    out += &format!(
        "small losses on other moves: {little} name a better move ({bare} of them with no single reason), {silent} name none, {mates} are told by their mate\n"
    );
    out += &format!("weak cards whose chance goes up for the side that moved: {against}\n");
    // the time to build all the cards of the longest game
    if let Some(g) = games.iter().max_by_key(|g| g.game.plies.len()) {
        let facts = facts_graded(g.rows, g.game, &g.graded).unwrap_or_default();
        let start = Instant::now();
        for _ in 0..20 {
            let cards = explain_game(g.rows, &g.game.plies, &g.graded, &facts, g.game.my_color);
            std::hint::black_box(cards);
        }
        out += &format!(
            "longest game: {} half-moves, its cards take {:.1} ms\n",
            g.game.plies.len(),
            start.elapsed().as_secs_f64() * 1000.0 / 20.0
        );
    }
    let text = picks
        .iter()
        .map(|p| {
            format!(
                "game {} ply {} · {} · {} ({})\n  {}\n",
                p.game,
                p.ply,
                p.fen,
                p.san,
                p.before,
                p.lines.join("\n  ")
            )
        })
        .collect();
    (out, text)
}

fn try_run(args: &Args) -> Result<String> {
    let (config, _) = crate::doctor::load_config(&args.config)
        .map_err(|e| anyhow::anyhow!("{e}"))
        .with_context(|| format!("cannot use config {}", args.config.display()))?;
    let thresholds = GradeThresholds {
        labels: config.thresholds(),
        ..GradeThresholds::default()
    };
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let games = rt.block_on(load(args.db.as_deref()))?;
    let mut turns = String::new();
    let (out, picks) = count(&games, &thresholds, &mut turns);
    if let Some(path) = &args.turns {
        std::fs::write(path, turns).with_context(|| format!("cannot write {}", path.display()))?;
    }
    if let Some((n, seed, path)) = &args.sample {
        let text: Vec<&str> = sample_indices(picks.len(), *n, *seed)
            .into_iter()
            .filter_map(|i| picks.get(i).map(String::as_str))
            .collect();
        std::fs::write(path, text.join("\n"))
            .with_context(|| format!("cannot write {}", path.display()))?;
    }
    Ok(out)
}

pub fn run(args: &Args) -> ExitCode {
    match try_run(args) {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("coach card-counts: {e:#}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn s10bl_14_a_vague_line_is_told_from_one_that_names_something() {
        assert!(is_vague(
            "d6 loses a little ground. It loses a pawn within 2 moves."
        ));
        assert!(!is_vague("Nd4 leaves your knight on d4 hanging."));
        assert!(!is_vague("d6 loses a pawn within 2 moves."));
    }

    // Step 10bo: the counts are made from the words, so each sentence is told by its own
    #[test]
    fn s10bo_2_each_reason_is_counted_as_what_it_is() {
        for (main, kind) in [
            (
                "g4 lets them play Qh4+, which gives check.",
                "a their answer",
            ),
            ("d6 loses a pawn within 3 moves.", "b material soon"),
            ("d6 loses a pawn at once.", "b material soon"),
            ("d6 loses a pawn within 5 moves.", "e material later"),
            (
                "d6 misses Bxc5, which wins a piece within 4 moves.",
                "e material later",
            ),
            (
                "g4 takes away your answer to Qh4+: you no longer have g3.",
                "c answer gone",
            ),
            (
                "g4 leaves your king open: 2 checks come in the next 3 moves.",
                "d king checked",
            ),
            (
                "d6 opens the way for the bishop. d5 does that too, and takes space in the centre.",
                "f centre too",
            ),
            ("d5 takes more space for your pawns than d6.", "g counted"),
            (
                "After g4 a pawn can chase your knight by stepping to e4. After Nd2 it can't.",
                "g counted",
            ),
            ("Nd2 attacks the bishop on c5, g4 does not.", "g counted"),
            (
                "No single reason stands out: the engine likes Nd2 better than g4.",
                "h none",
            ),
            ("It changed almost nothing.", "no real change"),
            (
                "Bxg4 lets your king off. Qh4+ gives 3 checks in a row and drives it out to b3.",
                "i king chased",
            ),
            (
                "Ng4 leaves your queen on d8 hanging: your opponent takes it with Bxd8.",
                "named on the board",
            ),
        ] {
            assert_eq!(reason_kind(main), kind, "{main}");
        }
        for (fix, kind) in [
            (
                "Nd2. It stops that. Best play goes on like this:",
                "it stops that",
            ),
            (
                "Nd2. Qh4+ can still be met with g3. Best play goes on like this:",
                "the answer that stays",
            ),
            ("Nf3. It brings the knight out.", "what it does"),
            ("Nf3. Best play goes on like this:", "only the moves"),
            ("Nf3.", "only the moves"),
            ("Nf3. Best play trades the queens:", "where its line goes"),
            ("Qh7#. It gives checkmate.", "the mate"),
            (
                "Ne5, checkmate in 8 moves whatever they play. It starts like this:",
                "the mate",
            ),
            ("", "no better move"),
        ] {
            assert_eq!(fix_kind(fix), kind, "{fix}");
        }
    }

    #[test]
    fn s10br_2_a_weak_move_whose_chance_goes_up_for_its_side_is_a_contradiction() {
        let card = |before, after| MoveExplanation {
            chance_before: before,
            chance_after: after,
            ..MoveExplanation::default()
        };
        let me = Some(Color::White);
        assert!(contradicts(&card(40, 42), Color::White, me));
        assert!(!contradicts(&card(40, 41), Color::White, me));
        assert!(!contradicts(&card(42, 40), Color::White, me));
        // their move: the chance is still mine
        assert!(contradicts(&card(42, 40), Color::Black, me));
        assert!(!contradicts(&card(40, 42), Color::Black, me));
        // nobody's game counts for White
        assert!(contradicts(&card(42, 40), Color::Black, None));
    }
}
