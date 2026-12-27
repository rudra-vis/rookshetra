//! `coach compare-lichess`: do our blunders match Lichess's own computer analysis?

use anyhow::{Context, Result};
use coach_core::compare::{Comparison, compare_game, lichess_evals};
use coach_core::labels::mover;
use coach_core::model::{Color, SourceName};
use std::path::PathBuf;
use std::process::ExitCode;

/// The share of Lichess blunders we must also call a mistake or blunder.
pub const REQUIRED_PERCENT: f64 = 90.0;

pub struct Args {
    pub config: PathBuf,
    pub db: Option<PathBuf>,
}

/// What the comparison found over all games.
#[derive(Debug, Default)]
pub struct Report {
    pub lichess_games: u32,
    /// Of those, the ones that carry Lichess's own analysis.
    pub with_analysis: u32,
    /// Of those, the ones we have analysed too.
    pub compared: u32,
    pub comparison: Comparison,
    /// Mismatch lines: game id, move text, the numbers.
    pub mismatch_lines: Vec<String>,
}

impl Report {
    pub fn passes(&self) -> bool {
        self.comparison
            .agreement_percent()
            .is_none_or(|p| p >= REQUIRED_PERCENT)
    }
}

pub fn render(r: &Report) -> String {
    if r.lichess_games == 0 {
        return "no Lichess games imported. Import some with: coach import --lichess <user>\n"
            .to_owned();
    }
    if r.with_analysis == 0 {
        return format!(
            "none of your {} Lichess games carries Lichess's own analysis (no [%eval] comments). \
             Request computer analysis on lichess.org for some of them, then import them again \
             with a fresh database\n",
            r.lichess_games
        );
    }
    if r.compared == 0 {
        return format!(
            "{} games have Lichess analysis but none is analysed here yet. Run: coach analyze --all\n",
            r.with_analysis
        );
    }
    let c = &r.comparison;
    let Some(pct) = c.agreement_percent() else {
        return format!(
            "{} games compared; Lichess found no blunders among your moves\n",
            r.compared
        );
    };
    let mut out = String::new();
    for line in &r.mismatch_lines {
        out += line;
        out.push('\n');
    }
    out += &format!(
        "{} of {} games compared; Lichess blunders on your moves: {}; we call {} of them a mistake or blunder = {:.1}% (need {:.0}%): {}\n",
        r.compared,
        r.with_analysis,
        c.lichess_blunders,
        c.agreed,
        pct,
        REQUIRED_PERCENT,
        if r.passes() { "OK" } else { "BELOW" }
    );
    out
}

pub fn run(args: &Args) -> ExitCode {
    match try_run(args) {
        Ok(report) => {
            print!("{}", render(&report));
            if report.passes() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        Err(e) => {
            eprintln!("coach compare-lichess: {e:#}");
            ExitCode::FAILURE
        }
    }
}

fn try_run(args: &Args) -> Result<Report> {
    let (config, _) = crate::doctor::load_config(&args.config)
        .map_err(|e| anyhow::anyhow!("{e}"))
        .with_context(|| format!("cannot use config {}", args.config.display()))?;
    let thresholds = config.thresholds();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let games = runtime.block_on(crate::report::load(args.db.as_deref()))?;
    let mut report = Report::default();
    for (id, game, evals) in &games {
        if game.source != SourceName::Lichess {
            continue;
        }
        report.lichess_games += 1;
        let theirs = lichess_evals(&game.pgn);
        if theirs.iter().all(Option::is_none) {
            continue;
        }
        report.with_analysis += 1;
        let Some(first_ply) = game.plies.first() else {
            continue;
        };
        if evals.len() != game.plies.len() + 1 {
            continue;
        }
        report.compared += 1;
        let first = if first_ply.fen_before.white_to_move() {
            Color::White
        } else {
            Color::Black
        };
        let c = compare_game(
            &theirs,
            evals,
            &game.plies,
            first,
            game.my_color,
            &thresholds,
        );
        for m in &c.mismatches {
            let ply = &game.plies[m.ply as usize];
            let number = m.ply / 2 + 1 + u32::from(first == Color::Black && m.ply % 2 == 1);
            let dots = if mover(first, m.ply) == Color::White {
                "."
            } else {
                "..."
            };
            report.mismatch_lines.push(format!(
                "mismatch: game {} move {number}{dots} {}: Lichess drop {:.1}, our drop {:.1} ({})",
                id.0,
                ply.san,
                m.lichess_drop,
                m.our_drop,
                m.our_label.map_or("no label", |l| match l {
                    coach_core::model::MoveLabel::Inaccuracy => "inaccuracy",
                    coach_core::model::MoveLabel::Mistake => "mistake",
                    coach_core::model::MoveLabel::Blunder => "blunder",
                })
            ));
        }
        report.comparison.add(c);
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(blunders: u32, agreed: u32) -> Report {
        Report {
            lichess_games: 3,
            with_analysis: 2,
            compared: 2,
            comparison: Comparison {
                lichess_blunders: blunders,
                agreed,
                mismatches: vec![],
            },
            mismatch_lines: vec![
                "mismatch: game 1 move 5. Qh5: Lichess drop 20.0, our drop 3.0 (no label)".into(),
            ],
        }
    }

    #[test]
    fn s5_11_percentage_and_verdict_are_printed() {
        let ok = render(&report(10, 9));
        assert!(ok.contains("90.0% (need 90%): OK"), "{ok}");
        assert!(ok.starts_with("mismatch: game 1"), "mismatches come first");
        let below = report(10, 8);
        assert!(render(&below).contains("80.0%") && render(&below).contains("BELOW"));
        assert!(!below.passes());
        assert!(report(10, 9).passes());
        assert!(
            report(0, 0).passes(),
            "no blunders: nothing to disagree about"
        );
    }

    #[test]
    fn s5_11_each_missing_ingredient_gets_its_own_message() {
        assert!(render(&Report::default()).contains("coach import"));
        let none = Report {
            lichess_games: 4,
            ..Report::default()
        };
        assert!(render(&none).contains("none of your 4 Lichess games carries"));
        let not_yet = Report {
            lichess_games: 4,
            with_analysis: 2,
            ..Report::default()
        };
        assert!(render(&not_yet).contains("coach analyze --all"));
        let quiet = Report {
            lichess_games: 4,
            with_analysis: 2,
            compared: 2,
            ..Report::default()
        };
        assert!(render(&quiet).contains("found no blunders"));
    }
}
