//! `coach analyse-fen`: ask Stockfish about one position and print what it says.

use anyhow::{Context, Result, bail};
use coach_adapters::stockfish::{StockfishConfig, StockfishEngine};
use coach_core::model::{Analysis, Eval, Fen, Limits, Strength};
use coach_core::ports::Engine;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

pub struct Args {
    pub fen: String,
    pub depth: u8,
    pub multipv: u8,
    pub config: PathBuf,
}

/// Which side moves, from the FEN's second field.
fn side_to_move(fen: &Fen) -> &'static str {
    if fen.0.split_whitespace().nth(1) == Some("b") {
        "Black"
    } else {
        "White"
    }
}

fn describe(eval: Eval) -> String {
    match eval {
        Eval::Cp(cp) => format!("Cp({cp}) = {:+.2} pawns", f64::from(cp) / 100.0),
        Eval::Mate(0) => "Mate(0) = checkmated".to_owned(),
        Eval::Mate(n) if n > 0 => format!("Mate({n}) = mate in {n}"),
        Eval::Mate(n) => format!("Mate({n}) = mated in {}", -i32::from(n)),
    }
}

/// The text the command prints. Scores are for the side to move, as the engine reports them.
pub fn render(fen: &Fen, analysis: &Analysis, depth: u8) -> String {
    let mut out = format!(
        "{} to move, depth {depth}; scores are for {}\n",
        side_to_move(fen),
        side_to_move(fen)
    );
    for (i, line) in analysis.lines.iter().enumerate() {
        let best = line.pv.first().map_or("(none)", String::as_str);
        let pv = if line.pv.is_empty() {
            "(none)".to_owned()
        } else {
            line.pv.join(" ")
        };
        if i == 0 {
            out += &format!(
                "eval: {}\nbest move: {best}\nline: {pv}\n",
                describe(line.eval)
            );
        } else {
            out += &format!("also {}: eval {}  line {pv}\n", i + 1, describe(line.eval));
        }
    }
    out
}

pub fn run(args: &Args) -> ExitCode {
    match try_run(args) {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("coach analyse-fen: {e:#}");
            ExitCode::FAILURE
        }
    }
}

fn try_run(args: &Args) -> Result<String> {
    if args.depth == 0 || args.multipv == 0 {
        bail!("--depth and --multipv must be at least 1");
    }
    let config = crate::doctor::load_config(&args.config)
        .map_err(|e| anyhow::anyhow!("{e}"))
        .with_context(|| format!("cannot use config {}", args.config.display()))?
        .0;
    let mut sf = StockfishConfig::new(Path::new(&config.stockfish_path));
    sf.pool_size = 1;
    let engine = StockfishEngine::new(sf);
    let fen = Fen(args.fen.trim().to_owned());
    // a current-thread runtime is enough for one search on one engine
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let started = Instant::now();
    let analysis = runtime
        .block_on(engine.analyse(
            &fen,
            Limits {
                depth: args.depth,
                multipv: args.multipv,
                strength: Strength::Full,
                nodes: None,
            },
        ))
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    tracing::debug!(
        elapsed_ms = started.elapsed().as_millis() as u64,
        "analysis done"
    );
    Ok(render(&fen, &analysis, args.depth))
}

#[cfg(test)]
mod tests {
    use super::*;
    use coach_core::model::{EngineLine, START_FEN};

    fn line(eval: Eval, pv: &[&str]) -> EngineLine {
        EngineLine {
            eval,
            pv: pv.iter().map(|m| (*m).to_owned()).collect(),
        }
    }

    #[test]
    fn s4_10_render_shows_eval_best_move_and_line() {
        let a = Analysis {
            lines: vec![line(Eval::Mate(2), &["a7a8", "g8f8", "a8f8"])],
        };
        let text = render(&Fen(START_FEN.into()), &a, 18);
        assert!(text.contains("White to move, depth 18"), "{text}");
        assert!(text.contains("eval: Mate(2) = mate in 2"), "{text}");
        assert!(text.contains("best move: a7a8"), "{text}");
        assert!(text.contains("line: a7a8 g8f8 a8f8"), "{text}");
    }

    #[test]
    fn s4_10_render_names_the_side_and_the_sign() {
        let a = Analysis {
            lines: vec![
                line(Eval::Cp(-30), &["c7c5"]),
                line(Eval::Mate(-3), &["a1a2"]),
            ],
        };
        let fen = Fen("rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1".into());
        let text = render(&fen, &a, 10);
        assert!(text.contains("Black to move"), "{text}");
        assert!(text.contains("eval: Cp(-30) = -0.30 pawns"), "{text}");
        assert!(
            text.contains("also 2: eval Mate(-3) = mated in 3  line a1a2"),
            "{text}"
        );
    }

    #[test]
    fn s4_10_render_handles_checkmate_with_no_move() {
        let a = Analysis {
            lines: vec![line(Eval::Mate(0), &[])],
        };
        let text = render(&Fen(START_FEN.into()), &a, 10);
        assert!(text.contains("Mate(0) = checkmated"), "{text}");
        assert!(
            text.contains("best move: (none)") && text.contains("line: (none)"),
            "{text}"
        );
    }
}
