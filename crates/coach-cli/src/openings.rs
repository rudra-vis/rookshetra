//! `coach openings`: your openings by name, with games, record, score and average loss.

use anyhow::{Context, Result};
use coach_core::openings::{OpeningRow, report};
use std::path::PathBuf;
use std::process::ExitCode;

pub struct Args {
    pub config: PathBuf,
    pub db: Option<PathBuf>,
    /// An opening family: print its tree instead of the table (Step 10p).
    pub tree: Option<String>,
    /// "white" or "black", for the tree.
    pub side: Option<String>,
    /// List the drill lines of his habits instead of the table (Step 10q).
    pub drills: bool,
}

fn percent(score: Option<f64>) -> String {
    score.map_or_else(|| "-".to_owned(), |s| format!("{}%", (s * 100.0).round()))
}

/// The report text. `games` is how many games were looked at, `rows` the openings found.
pub fn render(rows: &[OpeningRow], games: usize) -> String {
    if games == 0 {
        return "no games yet. Import some with: coach import --lichess <user>\n".to_owned();
    }
    if rows.is_empty() {
        return format!(
            "{games} games, but none of them could be matched to a named opening for your colour\n"
        );
    }
    let mut out = format!(
        "{:>3}  {:<4}  {:<44}  {:>5}  {:>7}  {:>6}  {:>8}\n",
        "#", "eco", "opening", "games", "W-D-L", "score", "avg loss"
    );
    for (i, r) in rows.iter().enumerate() {
        out += &format!(
            "{:>3}  {:<4}  {:<44}  {:>5}  {:>7}  {:>6}  {:>8}\n",
            i + 1,
            r.eco,
            truncate(&r.name, 44),
            r.games,
            format!("{}-{}-{}", r.wins, r.draws, r.losses),
            percent(r.score()),
            r.avg_loss
                .map_or_else(|| "-".to_owned(), |l| format!("{l:.1}")),
        );
    }
    out += &format!(
        "{} over {}; score = points per finished game; avg loss = win-chance points your moves gave up in the first 10 moves ('-' = not analysed)\n",
        count(rows.len(), "opening", "openings"),
        count(games, "game", "games"),
    );
    out
}

fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn truncate(text: &str, width: usize) -> String {
    if text.chars().count() <= width {
        text.to_owned()
    } else {
        let cut: String = text.chars().take(width - 1).collect();
        format!("{cut}…")
    }
}

pub fn run(args: &Args) -> ExitCode {
    match try_run(args) {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("coach openings: {e:#}");
            ExitCode::FAILURE
        }
    }
}

fn try_run(args: &Args) -> Result<String> {
    let (config, _) = crate::doctor::load_config(&args.config)
        .map_err(|e| anyhow::anyhow!("{e}"))
        .with_context(|| format!("cannot use config {}", args.config.display()))?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let games = runtime.block_on(crate::report::load(args.db.as_deref()))?;
    if args.drills {
        return Ok(render_drills(&coach_core::opening_drills::drills(&games)));
    }
    if let Some(family) = &args.tree {
        let color = match args.side.as_deref() {
            Some("white") => coach_core::model::Color::White,
            Some("black") => coach_core::model::Color::Black,
            _ => anyhow::bail!("--side must be white or black"),
        };
        return Ok(render_tree(&coach_core::tree::build(&games, family, color)));
    }
    Ok(render(&report(&games, &config.thresholds()), games.len()))
}

/// "1.e4 d5 2.exd5": SAN moves from the start, numbered.
fn numbered_line(sans: &[&str]) -> String {
    sans.iter()
        .enumerate()
        .map(|(i, san)| {
            if i.is_multiple_of(2) {
                format!("{}.{san}", i / 2 + 1)
            } else {
                (*san).to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// "3...Qa5" or "4.Qb3": one move with its number, at half-move `ply`.
fn numbered_move(ply: usize, san: &str) -> String {
    if ply.is_multiple_of(2) {
        format!("{}.{san}", ply / 2 + 1)
    } else {
        format!("{}...{san}", ply / 2 + 1)
    }
}

/// One line per drill: where he slips, how often, the better move and where it came from, and
/// the moves that follow it (the CLI shows the answer; the app never does before the run).
pub fn render_drills(drills: &[coach_core::opening_drills::Drill]) -> String {
    use coach_core::opening_drills::Source;
    if drills.is_empty() {
        return "no drill lines: a slip needs to show in 2 of your own analysed games at the same position\n".to_owned();
    }
    let mut out = String::new();
    for d in drills {
        let side = if d.color == coach_core::model::Color::White {
            "White"
        } else {
            "Black"
        };
        let sans: Vec<&str> = d.path.iter().map(|s| s.san.as_str()).collect();
        let before = if sans.is_empty() {
            "start".to_owned()
        } else {
            numbered_line(&sans)
        };
        let follow: Vec<&str> = d.follow.iter().map(|s| s.san.as_str()).collect();
        out += &format!(
            "{} as {side}: after {before} you play {} ({} of {} games); better {} ({}); then {}\n",
            d.family,
            numbered_move(sans.len(), &d.slip.san),
            d.slip_games,
            d.of_games,
            d.answer.san,
            match d.source {
                Source::Book => "book",
                Source::Engine => "engine",
            },
            if follow.is_empty() {
                "-".to_owned()
            } else {
                follow.join(" ")
            },
        );
    }
    out += &format!("{} drill lines\n", drills.len());
    out
}

/// The tree as indented lines: the move, how many of the games before it chose it, W-D-L, the
/// score, and `book` when the book names the position after it.
pub fn render_tree(tree: &coach_core::tree::Tree) -> String {
    let side = match tree.color {
        coach_core::model::Color::White => "White",
        coach_core::model::Color::Black => "Black",
    };
    if tree.games.is_empty() {
        return format!("no games of yours in {} as {side}\n", tree.family);
    }
    let mut out = format!(
        "{} as {side}: {} games (W-D-L {}-{}-{})\n",
        tree.family,
        tree.games.len(),
        tree.wins,
        tree.draws,
        tree.losses
    );
    fn level(out: &mut String, nodes: &[coach_core::tree::Node], parent: usize) {
        for n in nodes {
            let number = if n.mover == coach_core::model::Color::White {
                format!("{}.", n.ply / 2 + 1)
            } else {
                format!("{}...", n.ply / 2 + 1)
            };
            let indent = "  ".repeat(n.ply as usize);
            *out += &format!(
                "{indent}{number}{} {} of {parent}  {}-{}-{}  {}{}\n",
                n.san,
                n.games.len(),
                n.wins,
                n.draws,
                n.losses,
                percent(n.score()),
                if n.book { "  book" } else { "" },
            );
            level(out, &n.children, n.games.len());
        }
    }
    level(&mut out, &tree.children, tree.games.len());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(name: &str, games: u32, w: u32, d: u32, l: u32, loss: Option<f64>) -> OpeningRow {
        OpeningRow {
            eco: "C50".into(),
            name: name.into(),
            games,
            wins: w,
            draws: d,
            losses: l,
            avg_loss: loss,
        }
    }

    #[test]
    fn s6_15_one_line_per_opening_with_games_record_score_and_loss() {
        let text = render(
            &[
                row("Italian Game", 4, 2, 1, 1, Some(3.26)),
                row("Scotch Game", 1, 0, 0, 0, None),
            ],
            9,
        );
        let lines: Vec<&str> = text.lines().collect();
        assert!(
            lines[0].contains("opening")
                && lines[0].contains("W-D-L")
                && lines[0].contains("score")
        );
        assert!(
            lines[1].contains("Italian Game") && lines[1].contains("2-1-1"),
            "{text}"
        );
        assert!(
            lines[1].contains("63%") && lines[1].contains("3.3"),
            "(2 + 0.5) / 4 = 62.5%: {text}"
        );
        assert!(
            lines[2].contains("Scotch Game") && lines[2].contains("0-0-0"),
            "{text}"
        );
        assert!(
            lines[2].trim_end().ends_with('-'),
            "no loss without analysis: {text}"
        );
        assert!(lines[3].starts_with("2 openings over 9 games"), "{text}");
        let one = render(&[row("Italian Game", 1, 1, 0, 0, None)], 1);
        assert!(one.contains("1 opening over 1 game;"), "{one}");
    }

    #[test]
    fn s10q_11_a_drill_prints_its_slip_the_better_move_and_where_it_came_from() {
        use coach_core::model::{Color, Fen, START_FEN};
        use coach_core::opening_drills::{Drill, Source, Step};
        let step = |uci: &str, san: &str| Step {
            uci: uci.into(),
            san: san.into(),
        };
        let d = Drill {
            id: "black:e2e4 d7d5 e4d5 d8d5 b1c3 d5a5".into(),
            family: "Scandinavian Defense".into(),
            color: Color::Black,
            path: vec![
                step("e2e4", "e4"),
                step("d7d5", "d5"),
                step("e4d5", "exd5"),
                step("d8d5", "Qxd5"),
                step("b1c3", "Nc3"),
            ],
            fen: Fen(START_FEN.into()),
            slip: step("d5a5", "Qa5"),
            slip_games: 3,
            of_games: 5,
            answer: step("d5d6", "Qd6"),
            source: Source::Book,
            follow: vec![step("d2d4", "d4"), step("g8f6", "Nf6")],
        };
        let text = render_drills(&[d]);
        assert!(
            text.contains("Scandinavian Defense as Black: after 1.e4 d5 2.exd5 Qxd5 3.Nc3 you play 3...Qa5 (3 of 5 games); better Qd6 (book); then d4 Nf6"),
            "{text}"
        );
        assert!(text.ends_with("1 drill lines\n"), "{text}");
        assert!(render_drills(&[]).contains("no drill lines"));
    }

    #[test]
    fn s6_15_the_empty_cases_say_what_to_do() {
        assert!(render(&[], 0).contains("coach import"));
        assert!(render(&[], 5).contains("5 games, but none"));
    }

    #[test]
    fn s6_15_long_names_are_cut_to_fit_the_column() {
        let long = "A".repeat(60);
        let text = render(&[row(&long, 1, 1, 0, 0, None)], 1);
        assert!(text.contains(&format!("{}…", "A".repeat(43))), "{text}");
        assert_eq!(truncate("short", 44), "short");
    }
}
