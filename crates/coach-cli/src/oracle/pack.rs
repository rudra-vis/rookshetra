//! `coach review-pack` (`make review-pack`): one page a stronger player marks by hand, built
//! offline from the recorded public corpus: explanation cards, hints and threats, and Square
//! control boards, each with Right, Wrong and Unclear. It is written to a file and goes nowhere.

use anyhow::{Context, Result, bail};
use coach_core::assist::{first_move, judge_threat, threat_position};
use coach_core::control::square_control;
use coach_core::explain::{self, explain_game};
use coach_core::grades::Grade;
use coach_core::model::{Color, Fen, Limits, Strength};
use coach_core::movefacts::MistakeReason;
use coach_core::ports::Engine;
use coach_core::testing::oracle::engine_checks::HINT_DEPTH;
use coach_core::testing::oracle::facts;
use coach_core::testing::oracle::fixtures::{
    LichessGame, Puzzle, Recorded, parse_answers, parse_games, parse_puzzles, positions,
};
use coach_core::testing::oracle::lichess;
use std::fmt::Write as _;
use std::path::Path;
use std::process::ExitCode;

const CARDS: usize = 30;
const HINTS: usize = 10;
const THREAT_ARROWS: usize = 7;
const NO_THREATS: usize = 3;
const BOARDS: usize = 10;
/// "Silly" and "only move" samples (Step 10an).
const SILLY: usize = 40;
const ONLY_MOVES: usize = 40;
/// Puzzles of each theme the pack shows (Step 10o).
const THEME_SAMPLES: usize = 20;

pub struct Args {
    pub fixtures: std::path::PathBuf,
    pub out: std::path::PathBuf,
}

/// What a board shows besides the pieces.
#[derive(Default)]
struct Marks {
    arrow: Option<(String, String)>,
    ringed: Vec<String>,
    /// Square, text in its corner.
    notes: Vec<(String, String)>,
}

/// One thing to judge.
struct Item {
    heading: String,
    fen: Fen,
    /// What the app says, line by line.
    says: Vec<String>,
    marks: Marks,
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The middle of a square on a 400 wide board with White at the bottom.
fn centre(square: &str) -> Option<(u32, u32)> {
    let mut chars = square.chars();
    let file = u32::from(chars.next()?).checked_sub(u32::from('a'))?;
    let rank = chars.next()?.to_digit(10)?.checked_sub(1)?;
    (file < 8 && rank < 8).then(|| (file * 50 + 25, (7 - rank) * 50 + 25))
}

fn board_svg(fen: &Fen, marks: &Marks) -> String {
    let mut svg = String::from(
        "<svg viewBox=\"0 0 400 400\" role=\"img\" aria-label=\"Chess position, White at the bottom\">",
    );
    for row in 0..8 {
        for file in 0..8 {
            let kind = if (row + file) % 2 == 0 {
                "light"
            } else {
                "dark"
            };
            let _ = write!(
                svg,
                "<rect class=\"{kind}\" x=\"{}\" y=\"{}\" width=\"50\" height=\"50\"/>",
                file * 50,
                row * 50
            );
        }
    }
    for (row, rank) in fen
        .0
        .split(' ')
        .next()
        .unwrap_or_default()
        .split('/')
        .enumerate()
    {
        let mut file = 0;
        for c in rank.chars() {
            if let Some(empty) = c.to_digit(10) {
                file += empty as usize;
                continue;
            }
            // the solid glyphs for both sides, told apart by their colour
            let glyph = match c.to_ascii_lowercase() {
                'k' => '\u{265A}',
                'q' => '\u{265B}',
                'r' => '\u{265C}',
                'b' => '\u{265D}',
                'n' => '\u{265E}',
                _ => '\u{265F}',
            };
            let side = if c.is_ascii_uppercase() {
                "white"
            } else {
                "black"
            };
            let _ = write!(
                svg,
                "<text class=\"{side}\" x=\"{}\" y=\"{}\">{glyph}\u{FE0E}</text>",
                file * 50 + 25,
                row * 50 + 27
            );
            file += 1;
        }
    }
    for (i, file) in "abcdefgh".chars().enumerate() {
        let _ = write!(
            svg,
            "<text class=\"coord\" x=\"{}\" y=\"396\">{file}</text><text class=\"coord\" x=\"4\" y=\"{}\">{}</text>",
            i * 50 + 44,
            i * 50 + 12,
            8 - i
        );
    }
    for square in &marks.ringed {
        if let Some((x, y)) = centre(square) {
            let _ = write!(
                svg,
                "<circle class=\"ring\" cx=\"{x}\" cy=\"{y}\" r=\"23\"/>"
            );
        }
    }
    for (square, text) in &marks.notes {
        if let Some((x, y)) = centre(square) {
            let _ = write!(
                svg,
                "<text class=\"count\" x=\"{}\" y=\"{}\">{}</text>",
                x + 14,
                y - 15,
                escape(text)
            );
        }
    }
    if let Some((from, to)) = &marks.arrow
        && let (Some((x1, y1)), Some((x2, y2))) = (centre(from), centre(to))
    {
        let _ = write!(
            svg,
            "<line class=\"arrow\" x1=\"{x1}\" y1=\"{y1}\" x2=\"{x2}\" y2=\"{y2}\" marker-end=\"url(#head)\"/><circle class=\"start\" cx=\"{x1}\" cy=\"{y1}\" r=\"8\"/>"
        );
    }
    svg.push_str("</svg>");
    svg
}

const STYLE: &str = "
:root{--bg:#0b1020;--surface:#141c38;--primary:#2b3f8f;--on-primary:#eef2fa;--accent:#5cc8f5;--link:#5cc8f5;--lavender:#a99bef;--silver:#aeb6c8;--text:#eef2fa}
@media (prefers-color-scheme:light){:root{--bg:#f5f7fb;--surface:#ffffff;--primary:#2b3f8f;--on-primary:#eef2fa;--accent:#1c8fc4;--link:#2b3f8f;--lavender:#6b5bd2;--silver:#5b6478;--text:#0e1428}}
*{box-sizing:border-box}
body{margin:0;padding:16px;background:var(--bg);color:var(--text);font:16px/1.5 system-ui,sans-serif}
main{max-width:60rem;margin:0 auto}
article{display:grid;gap:1rem;grid-template-columns:minmax(0,20rem) minmax(0,1fr);background:var(--surface);border-radius:.6rem;padding:1rem;margin:0 0 1rem;break-inside:avoid}
@media (max-width:40rem){article{grid-template-columns:minmax(0,1fr)}}
svg{width:100%;height:auto;display:block}
.light{fill:color-mix(in srgb,var(--silver) 55%,var(--surface))}
.dark{fill:color-mix(in srgb,var(--primary) 75%,var(--surface))}
svg text{text-anchor:middle;dominant-baseline:middle;font-size:40px}
svg text.white{fill:#ffffff;stroke:#0e1428;stroke-width:4px;paint-order:stroke}
svg text.black{fill:#0e1428;stroke:#aeb6c8;stroke-width:2px;paint-order:stroke}
svg text.coord{font-size:11px;fill:var(--text)}
svg text.count{font-size:13px;font-weight:700;fill:var(--text);paint-order:stroke;stroke:var(--bg);stroke-width:3px}
.arrow{stroke:var(--accent);stroke-width:8;opacity:.85}
.start{fill:var(--accent)}
.head{fill:var(--accent)}
.ring{fill:none;stroke:var(--lavender);stroke-width:4;stroke-dasharray:7 4}
h1,h2,h3{line-height:1.2}
h3{margin:0 0 .5rem;font-size:1rem;color:var(--silver)}
fieldset{border:1px solid var(--silver);border-radius:.4rem;display:flex;flex-wrap:wrap;gap:1rem}
textarea{width:100%;min-height:3rem;background:var(--bg);color:var(--text);border:1px solid var(--silver);border-radius:.4rem}
";

fn page(sections: &[(&str, &str, Vec<Item>)]) -> String {
    let mut out = format!(
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>Rookshetra review pack</title><style>{STYLE}</style></head><body><main>\n<svg width=\"0\" height=\"0\" style=\"position:absolute\"><defs><marker id=\"head\" markerWidth=\"4\" markerHeight=\"4\" refX=\"2.5\" refY=\"2\" orient=\"auto\"><path class=\"head\" d=\"M0,0 L4,2 L0,4 z\"/></marker></defs></svg>\n<h1>Rookshetra review pack</h1>\n<p>For a strong chess player. Each box shows a position from a public game or puzzle and what the app says about it. Mark each one <strong>Right</strong>, <strong>Wrong</strong> or <strong>Unclear</strong> and, when it is not right, say why in a few words. White is always at the bottom. The marks are not saved: print the page (or save it as PDF) when you are done.</p>\n"
    );
    let mut number = 0;
    for (title, intro, items) in sections {
        let _ = write!(
            out,
            "<h2>{} ({})</h2>\n<p>{}</p>\n",
            escape(title),
            items.len(),
            escape(intro)
        );
        for item in items {
            number += 1;
            let says: String = item
                .says
                .iter()
                .map(|line| format!("<p>{}</p>", escape(line)))
                .collect();
            let to_move = if item.fen.white_to_move() {
                "White"
            } else {
                "Black"
            };
            let _ = writeln!(
                out,
                "<article><div>{}</div><div><h3>{number}. {} · {to_move} to move</h3>{says}<fieldset><legend>Item {number}</legend><label><input type=\"radio\" name=\"i{number}\"> Right</label><label><input type=\"radio\" name=\"i{number}\"> Wrong</label><label><input type=\"radio\" name=\"i{number}\"> Unclear</label></fieldset><p><label>Why<br><textarea></textarea></label></p></div></article>",
                board_svg(&item.fen, &item.marks),
                escape(&item.heading),
            );
        }
    }
    out.push_str("</main></body></html>\n");
    out
}

/// `wanted` items, one from each game in turn, each time from further into its list.
fn in_turn(mut per_game: Vec<Vec<Item>>, wanted: usize) -> Vec<Item> {
    let mut out = Vec::new();
    for round in 0..wanted {
        for (g, list) in per_game.iter_mut().enumerate() {
            if out.len() >= wanted {
                return out;
            }
            if !list.is_empty() {
                let at = (g * 3 + round * 5) % list.len();
                out.push(list.remove(at));
            }
        }
    }
    out
}

/// The arrow of a move in UCI.
fn arrow_of(uci: &str) -> Marks {
    Marks {
        arrow: uci
            .get(0..2)
            .zip(uci.get(2..4))
            .map(|(a, b)| (a.to_owned(), b.to_owned())),
        ..Marks::default()
    }
}

/// Step 10an: moves the app calls silly, and positions where it says there was one good move.
async fn move_facts(engine: &Recorded, games: &[LichessGame]) -> Result<(Vec<Item>, Vec<Item>)> {
    let (mut silly, mut only) = (Vec::new(), Vec::new());
    for game in games {
        let analysed = lichess::analyse(engine, game, 16).await?;
        let graded = lichess::app_grades(&analysed);
        let (mut mine_silly, mut mine_only) = (Vec::new(), Vec::new());
        for f in facts::app_facts(&analysed) {
            let i = f.ply as usize;
            let (Some(ply), Some(row), Some(grade)) =
                (analysed.plies.get(i), analysed.rows.get(i), graded.get(i))
            else {
                continue;
            };
            let Some(best) = row.best_uci.as_deref() else {
                continue;
            };
            let best_san = ply
                .fen_before
                .san_of(best)
                .unwrap_or_else(|| best.to_owned());
            let heading = format!("Game {}, move {}: {}", game.id, i / 2 + 1, ply.san);
            if f.reason == Some(MistakeReason::Silly) {
                mine_silly.push(Item {
                    heading: heading.clone(),
                    fen: ply.fen_before.clone(),
                    says: vec![
                        format!(
                            "{} was played (the arrow). The app grades it {} and calls it silly.",
                            ply.san,
                            grade.grade.name()
                        ),
                        format!(
                            "Its words for that: an easy position (difficulty {} of 4). The engine's choice was {best_san}.",
                            f.difficulty
                        ),
                    ],
                    marks: arrow_of(&ply.uci),
                });
            }
            if let Some(gap) = f.gap.filter(|_| f.only_move) {
                mine_only.push(Item {
                    heading,
                    fen: ply.fen_before.clone(),
                    says: vec![format!(
                        "The app says there is only one good move here: {best_san} (the arrow). The next best gives up {gap:.0} points of win chance."
                    )],
                    marks: arrow_of(best),
                });
            }
        }
        silly.push(mine_silly);
        only.push(mine_only);
    }
    Ok((in_turn(silly, SILLY), in_turn(only, ONLY_MOVES)))
}

/// Twenty corpus puzzles for one theme, spread over the corpus, with the first move as an arrow
/// and the theme as the app names it (Step 10o). `bits` is every theme bit the section covers.
fn theme_items(puzzles: &[Puzzle], bits: u8, word: &str) -> Vec<Item> {
    use coach_core::testing::oracle::themes::ours;
    let found: Vec<(&Puzzle, coach_core::themes::Themes)> = puzzles
        .iter()
        .filter_map(|p| ours(p).map(|t| (p, t)))
        .filter(|(_, t)| t.0 & bits != 0)
        .collect();
    let step = (found.len() / THEME_SAMPLES).max(1);
    found
        .into_iter()
        .step_by(step)
        .take(THEME_SAMPLES)
        .filter_map(|(p, t)| {
            let start = p.position()?;
            let first = p.moves.get(1)?.clone();
            let best_san = start.san_of(&first)?;
            Some(Item {
                heading: format!("Puzzle {}, rated {}", p.id, p.rating),
                fen: start,
                says: vec![format!(
                    "The app tags this position: {}. The first move of the solution is {best_san} (the arrow). Is {word} really the idea of the solution?",
                    t.labels().join(", ")
                )],
                marks: arrow_of(&first),
            })
        })
        .collect()
}

/// Cards of the moves worth explaining, a few from each game in turn.
async fn cards(engine: &Recorded, games: &[LichessGame]) -> Result<Vec<Item>> {
    let mut per_game: Vec<Vec<Item>> = Vec::new();
    for game in games {
        let analysed = lichess::analyse(engine, game, 16).await?;
        let graded = lichess::app_grades(&analysed);
        // a game whose facts cannot be built would put the generic sentence on every card: stop
        let facts = lichess::app_facts(game, &analysed, &graded).ok_or_else(|| {
            anyhow::anyhow!("game {}: the move facts could not be built", game.id)
        })?;
        let made = explain_game(&analysed.rows, &analysed.plies, &graded, &facts, None);
        let mut mine = Vec::new();
        for ((card, grade), ply) in made.iter().zip(&graded).zip(&analysed.plies) {
            let worth = matches!(
                grade.grade,
                Grade::Brilliant
                    | Grade::Great
                    | Grade::Miss
                    | Grade::Blunder
                    | Grade::Mistake
                    | Grade::Inaccuracy
            );
            let Some(card) = card.as_ref().filter(|_| worth) else {
                continue;
            };
            let uci = &ply.uci;
            mine.push(Item {
                heading: format!("Game {}, move {}: {}", game.id, grade.ply / 2 + 1, ply.san),
                fen: ply.fen_before.clone(),
                says: explain::lines(card),
                marks: Marks {
                    arrow: uci
                        .get(0..2)
                        .zip(uci.get(2..4))
                        .map(|(a, b)| (a.to_owned(), b.to_owned())),
                    ..Marks::default()
                },
            });
        }
        per_game.push(mine);
    }
    // one card from each game in turn, each from further into its list, so the kinds mix
    Ok(in_turn(per_game, CARDS))
}

async fn hints_and_threats(engine: &Recorded, puzzles: &[Puzzle]) -> Result<Vec<Item>> {
    let limits = Limits {
        depth: HINT_DEPTH,
        multipv: 1,
        strength: Strength::Full,
        nodes: None,
    };
    let sample: Vec<&Puzzle> = puzzles.iter().filter(|p| p.set == "sample").collect();
    let mut out = Vec::new();
    // spread over the rating bands
    for puzzle in sample.iter().step_by(sample.len() / HINTS + 1) {
        let Some(fen) = puzzle.position() else {
            continue;
        };
        let lines = engine.analyse(&fen, limits).await?.lines;
        let Some((from, to)) = first_move(&fen, &lines) else {
            continue;
        };
        out.push(Item {
            heading: format!("Hint, puzzle {}", puzzle.id),
            says: vec![format!("The hint says: move from {from} to {to}.")],
            marks: Marks {
                arrow: Some((from, to)),
                ..Marks::default()
            },
            fen,
        });
    }
    let (mut arrows, mut quiet) = (0, 0);
    for puzzle in sample.iter().skip(3).step_by(7) {
        if arrows >= THREAT_ARROWS && quiet >= NO_THREATS {
            break;
        }
        let Some(now) = puzzle.position().and_then(|f| threat_position(&f)) else {
            continue;
        };
        let Some(passed) = threat_position(&now) else {
            continue;
        };
        let mine = engine.analyse(&now, limits).await?.lines;
        let theirs = engine.analyse(&passed, limits).await?.lines;
        let verdict = judge_threat(&now, &mine, &passed, &theirs);
        let follow = match verdict.follow_up() {
            Some(follow_up) => engine.analyse(follow_up, limits).await?.lines,
            None => Vec::new(),
        };
        let found = verdict.resolve(&follow);
        let wanted = match &found {
            Some(_) if arrows < THREAT_ARROWS => {
                arrows += 1;
                true
            }
            None if quiet < NO_THREATS => {
                quiet += 1;
                true
            }
            _ => false,
        };
        if wanted {
            let says = match &found {
                Some((from, to)) => {
                    format!("Show threats draws {from} to {to}: the other side threatens this.")
                }
                None => "Show threats says: No threat right now.".to_owned(),
            };
            out.push(Item {
                heading: format!("Threat, puzzle {}", puzzle.id),
                says: vec![says],
                marks: Marks {
                    arrow: found,
                    ..Marks::default()
                },
                fen: now,
            });
        }
    }
    Ok(out)
}

fn boards(games: &[LichessGame]) -> Vec<Item> {
    let found: Vec<Item> = positions(games, 0, 0)
        .into_iter()
        .step_by(23)
        .filter_map(|fen| {
            let side = if fen.white_to_move() {
                Color::White
            } else {
                Color::Black
            };
            let layer = square_control(&fen, side)?;
            if layer.threatened.is_empty() {
                return None;
            }
            let mine = if side == Color::White { "White" } else { "Black" };
            let mut says = vec![format!(
                "Square control for {mine} (the side to move). Ringed pieces can be taken for a gain. On each square a piece stands on or is ringed: your cover / their cover."
            )];
            let ringed: Vec<String> = layer
                .threatened
                .iter()
                .map(|t| t.square.to_string())
                .collect();
            says.extend(layer.threatened.iter().map(|t| {
                format!(
                    "The {} on {} can be taken.",
                    explain::words::role_name(t.piece),
                    t.square
                )
            }));
            says.extend(
                layer
                    .fixes
                    .iter()
                    .take(6)
                    .map(|f| format!("{} to {}: {}.", f.from, f.to, f.words)),
            );
            let board = fen.0.split(' ').next().unwrap_or_default().to_owned();
            let occupied = occupied(&board);
            let notes = layer
                .squares
                .iter()
                .map(|c| (c.square.to_string(), format!("{}/{}", c.mine, c.theirs)))
                .filter(|(square, _)| occupied.contains(square))
                .collect();
            Some(Item {
                heading: "Square control".to_owned(),
                says,
                marks: Marks {
                    ringed,
                    notes,
                    arrow: None,
                },
                fen,
            })
        })
        .collect();
    let step = (found.len() / BOARDS).max(1);
    found.into_iter().step_by(step).take(BOARDS).collect()
}

/// The names of the squares with a piece.
fn occupied(board: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (row, rank) in board.split('/').enumerate() {
        let mut file = 0u8;
        for c in rank.chars() {
            match c.to_digit(10) {
                Some(empty) => file += u8::try_from(empty).unwrap_or(8),
                None => {
                    out.push(format!("{}{}", char::from(b'a' + file), 8 - row));
                    file += 1;
                }
            }
        }
    }
    out
}

async fn build(args: &Args) -> Result<usize> {
    let read = |name: &str| {
        let path: std::path::PathBuf = args.fixtures.join(name);
        std::fs::read_to_string(&path).with_context(|| format!("cannot read {}", path.display()))
    };
    let games = parse_games(&read("games.tsv")?).map_err(anyhow::Error::msg)?;
    let puzzles = parse_puzzles(&read("puzzles.tsv")?).map_err(anyhow::Error::msg)?;
    let mut answers = parse_answers(&read("answers_games.tsv")?).map_err(anyhow::Error::msg)?;
    answers.extend(parse_answers(&read("answers_puzzles.tsv")?).map_err(anyhow::Error::msg)?);
    let engine = Recorded::new(answers);
    let (silly, only) = move_facts(&engine, &games).await?;
    let mut sections = vec![
        (
            "Explanation cards",
            "The move shown by the arrow was played. Is the grade fair, and is every sentence true?",
            cards(&engine, &games).await?,
        ),
        (
            "Hints and threats",
            "Is the hint a good move here? Is the threat real, or, where it says there is none, is that right?",
            hints_and_threats(&engine, &puzzles).await?,
        ),
        (
            "Square control",
            "Are the numbers right, can the ringed pieces really be taken, and do the listed moves stop it?",
            boards(&games),
        ),
        (
            "Silly moves",
            "The move shown by the arrow was played. Mark Right if a player should clearly have seen better in this position, Wrong if the move is understandable or the position hard.",
            silly,
        ),
        (
            "Only moves",
            "The arrow shows the engine's move. Mark Right if it really is the one good move here, Wrong if another move is about as good.",
            only,
        ),
    ];
    // Step 10o: twenty puzzles of each theme
    use coach_core::themes::{
        BACK_RANK_MATE, FORK, HANGING_PIECE, MATE_IN_1, MATE_IN_2, MATE_IN_3, MATE_IN_4_OR_MORE,
        PIN,
    };
    for (title, bits, word) in [
        ("Theme: fork", FORK, "a fork"),
        ("Theme: pin", PIN, "a pin"),
        (
            "Theme: hanging piece",
            HANGING_PIECE,
            "a piece to take for free",
        ),
        ("Theme: back-rank mate", BACK_RANK_MATE, "a back-rank mate"),
        (
            "Theme: mate in 1, 2, 3 or more",
            MATE_IN_1 | MATE_IN_2 | MATE_IN_3 | MATE_IN_4_OR_MORE,
            "a forced mate",
        ),
    ] {
        sections.push((
            title,
            "Is this theme really what the solution is about? Mark Right when a player would name it, Wrong when it is not there, Unclear when it is one of several ideas.",
            theme_items(&puzzles, bits, word),
        ));
    }
    let total = sections.iter().map(|s| s.2.len()).sum();
    if sections.iter().any(|s| s.2.is_empty()) {
        bail!("a section of the pack is empty");
    }
    for (title, _, items) in &sections {
        println!("{title}: {}", items.len());
    }
    write_page(&args.out, &page(&sections))?;
    Ok(total)
}

fn write_page(out: &Path, text: &str) -> Result<()> {
    if let Some(dir) = out.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(out, text).with_context(|| format!("cannot write {}", out.display()))
}

pub fn run(args: &Args) -> ExitCode {
    let result = tokio::runtime::Builder::new_current_thread()
        .build()
        .map_err(anyhow::Error::from)
        .and_then(|r| r.block_on(build(args)));
    match result {
        Ok(total) => {
            println!("{total} items: {}", args.out.display());
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("coach review-pack: {e:#}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn s10an_31_the_pack_has_40_silly_and_40_only_move_samples() {
        let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../coach-core/tests/fixtures/oracle");
        let read = |name: &str| std::fs::read_to_string(fixtures.join(name)).expect(name);
        let games = parse_games(&read("games.tsv")).expect("games");
        let engine = Recorded::new(parse_answers(&read("answers_games.tsv")).expect("answers"));
        let (silly, only) = tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("runtime")
            .block_on(move_facts(&engine, &games))
            .expect("samples");
        assert_eq!((silly.len(), only.len()), (40, 40));
        // each position once, from many games, with the move as an arrow
        for items in [&silly, &only] {
            let positions: std::collections::HashSet<_> = items.iter().map(|i| &i.fen.0).collect();
            assert_eq!(positions.len(), 40);
            let games: std::collections::HashSet<_> = items
                .iter()
                .filter_map(|i| i.heading.split(',').next())
                .collect();
            assert!(games.len() > 20, "{}", games.len());
            assert!(items.iter().all(|i| i.marks.arrow.is_some()));
        }
        assert!(silly[0].says[0].contains("calls it silly"));
        assert!(only[0].says[0].contains("only one good move"));
    }

    #[test]
    fn s10o_12_the_pack_has_twenty_puzzles_of_each_theme() {
        use coach_core::themes::{BACK_RANK_MATE, FORK, HANGING_PIECE, MATE_IN_1, PIN};
        let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../coach-core/tests/fixtures/oracle");
        let puzzles =
            parse_puzzles(&std::fs::read_to_string(fixtures.join("puzzles.tsv")).expect("file"))
                .expect("puzzles");
        for (bits, word) in [
            (FORK, "fork"),
            (PIN, "pin"),
            (HANGING_PIECE, "hanging"),
            (BACK_RANK_MATE, "back-rank"),
            (MATE_IN_1, "mate"),
        ] {
            let items = theme_items(&puzzles, bits, word);
            // a theme the corpus has fewer than 20 of shows them all (hanging piece: 19 tags)
            assert!(
                !items.is_empty() && items.len() <= 20,
                "{word}: {}",
                items.len()
            );
            assert!(
                items
                    .iter()
                    .all(|i| i.marks.arrow.is_some() && i.says[0].contains("The app tags"))
            );
            let positions: std::collections::HashSet<_> = items.iter().map(|i| &i.fen.0).collect();
            assert_eq!(positions.len(), items.len(), "{word}: a position twice");
        }
        assert_eq!(theme_items(&puzzles, FORK, "fork").len(), 20);
        assert_eq!(theme_items(&puzzles, PIN, "pin").len(), 20);
    }

    #[test]
    fn s10al_23_the_page_has_a_board_the_words_and_three_marks_for_each_item() {
        let item = Item {
            heading: "A <card>".to_owned(),
            fen: Fen(coach_core::model::START_FEN.to_owned()),
            says: vec!["Best & brightest.".to_owned()],
            marks: Marks {
                arrow: Some(("e2".to_owned(), "e4".to_owned())),
                ringed: vec!["d2".to_owned()],
                notes: vec![("d2".to_owned(), "4/0".to_owned())],
            },
        };
        let text = page(&[("Cards", "Judge them.", vec![item])]);
        for part in [
            "Right",
            "Wrong",
            "Unclear",
            "A &lt;card&gt;",
            "Best &amp; brightest.",
            "class=\"arrow\"",
            "class=\"ring\"",
            ">4/0<",
        ] {
            assert!(text.contains(part), "{part}");
        }
        assert_eq!(text.matches("type=\"radio\"").count(), 3);
        // 32 pieces and 16 coordinates
        assert_eq!(text.matches("<text class=\"white\"").count(), 16);
        assert_eq!(text.matches("<text class=\"black\"").count(), 16);
        // the outline is painted under the piece: on top, it made black pieces look white
        for side in ["white", "black"] {
            let rule = STYLE
                .lines()
                .find(|l| l.starts_with(&format!("svg text.{side}{{")))
                .unwrap();
            assert!(rule.contains("paint-order:stroke"), "{rule}");
        }
        assert_eq!(centre("a1"), Some((25, 375)));
        assert_eq!(centre("z9"), None);
        assert_eq!(occupied("8/8/8/8/8/8/1P6/K7"), vec!["b2", "a1"]);
    }
}
