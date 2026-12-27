//! `coach book-eval`: look once at every line of the opening book with Stockfish and write the
//! scores to `crates/coach-core/data/openings-eval.tsv` (Step 10ax). It is run one time, under a
//! memory cap, and the file it makes is committed and never changed: the Openings screen reads it
//! to say whether a line is good, level or bad for you. A run that stops can be started again:
//! the positions already scored are kept in `<out>.part`.

use anyhow::{Context, Result, bail};
use coach_adapters::stockfish::{StockfishConfig, StockfishEngine};
use coach_core::book_eval::{MATE_CP, format_line, lines, replay};
use coach_core::model::{Eval, Fen, Limits, Strength};
use coach_core::ports::Engine;
use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tokio::task::JoinSet;

pub struct Args {
    pub out: PathBuf,
    pub depth: u8,
    pub jobs: usize,
    pub config: PathBuf,
}

/// The score of a position for White in centipawns, a mate counted as `MATE_CP`.
fn white_cp(eval: Eval, fen: &Fen) -> i32 {
    match eval.to_white_view(fen.white_to_move()) {
        Eval::Cp(cp) => cp,
        Eval::Mate(n) if n > 0 => MATE_CP,
        Eval::Mate(_) => -MATE_CP,
    }
}

/// The file of scores already made, `epd<TAB>centipawns`; an empty map when there is none.
fn read_part(path: &Path) -> HashMap<String, i32> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return HashMap::new();
    };
    text.lines()
        .filter_map(|l| {
            let (epd, cp) = l.split_once('\t')?;
            Some((epd.to_owned(), cp.parse::<i32>().ok()?))
        })
        .collect()
}

pub fn run(args: &Args) -> ExitCode {
    match try_run(args) {
        Ok(text) => {
            println!("{text}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("coach book-eval: {e:#}");
            ExitCode::FAILURE
        }
    }
}

fn try_run(args: &Args) -> Result<String> {
    if args.depth == 0 || args.jobs == 0 {
        bail!("--depth and --jobs must be at least 1");
    }
    let config = crate::doctor::load_config(&args.config)
        .map_err(|e| anyhow::anyhow!("{e}"))
        .with_context(|| format!("cannot use config {}", args.config.display()))?
        .0;
    // every book line, the position it ends in, and which positions are one and the same
    let mut ends: Vec<(&'static str, Fen, String)> = Vec::new();
    for line in lines() {
        let steps = replay(line.moves).with_context(|| format!("cannot read {}", line.moves))?;
        let fen = steps
            .last()
            .map(|s| s.fen.clone())
            .unwrap_or_else(|| Fen(coach_core::model::START_FEN.into()));
        let epd = fen
            .epd()
            .with_context(|| format!("no position for {}", line.moves))?;
        ends.push((line.moves, fen, epd));
    }
    let part = args.out.with_extension("tsv.part");
    let done = read_part(&part);
    let (todo, seen) = todo_of(&ends, &done);
    println!(
        "{} book lines, {} different positions, {} already scored, {} to look at (depth {}, {} engines)",
        ends.len(),
        seen + done.len(),
        done.len(),
        todo.len(),
        args.depth,
        args.jobs
    );

    let mut sf = StockfishConfig::new(&config.stockfish_path);
    sf.pool_size = args.jobs;
    let engine = Arc::new(StockfishEngine::new(sf));
    // one runtime for the whole run; each engine of the pool takes the next position in turn
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(args.jobs)
        .enable_all()
        .build()?;
    let scores: Arc<Mutex<HashMap<String, i32>>> = Arc::new(Mutex::new(done));
    let file = Arc::new(Mutex::new(
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&part)
            .with_context(|| format!("cannot write {}", part.display()))?,
    ));
    let todo = Arc::new(todo);
    let next = Arc::new(AtomicUsize::new(0));
    let started = Instant::now();
    let depth = args.depth;
    runtime.block_on(async {
        let mut set = JoinSet::new();
        for _ in 0..args.jobs {
            let (engine, todo, next, scores, file) = (
                Arc::clone(&engine),
                Arc::clone(&todo),
                Arc::clone(&next),
                Arc::clone(&scores),
                Arc::clone(&file),
            );
            set.spawn(async move {
                loop {
                    let i = next.fetch_add(1, Ordering::SeqCst);
                    let Some((epd, fen)) = todo.get(i) else {
                        return anyhow::Ok(());
                    };
                    let analysis = engine
                        .analyse(
                            fen,
                            Limits {
                                depth,
                                multipv: 1,
                                strength: Strength::Full,
                                nodes: None,
                            },
                        )
                        .await
                        .map_err(|e| anyhow::anyhow!("{e} at {}", fen.0))?;
                    let eval = analysis
                        .lines
                        .first()
                        .map(|l| l.eval)
                        .with_context(|| format!("no line for {}", fen.0))?;
                    let cp = white_cp(eval, fen);
                    {
                        let mut f = file.lock().unwrap_or_else(|e| e.into_inner());
                        writeln!(f, "{epd}\t{cp}")?;
                    }
                    scores
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .insert(epd.clone(), cp);
                    if let Some(line) = progress_line(i, todo.len(), started.elapsed().as_secs()) {
                        println!("{line}");
                    }
                }
            });
        }
        while let Some(done) = set.join_next().await {
            done.map_err(|e| anyhow::anyhow!("{e}"))??;
        }
        anyhow::Ok(())
    })?;

    // one line per book line, in the dataset's order
    let scores = scores.lock().unwrap_or_else(|e| e.into_inner());
    let mut text = String::from("moves\tcp_white\tdepth\n");
    for (moves, _, epd) in &ends {
        let cp = scores
            .get(epd)
            .with_context(|| format!("no score for {moves}"))?;
        text.push_str(&format_line(moves, *cp, args.depth));
        text.push('\n');
    }
    std::fs::write(&args.out, &text)
        .with_context(|| format!("cannot write {}", args.out.display()))?;
    let _ = std::fs::remove_file(&part);
    let word = |f: fn(i32) -> bool| scores_of(&ends, &scores).filter(|cp| f(*cp)).count();
    Ok(format!(
        "wrote {} lines to {} in {} s (depth {}; at least 0.7 pawns for White: {}, for Black: {}, level: {})",
        ends.len(),
        args.out.display(),
        started.elapsed().as_secs(),
        args.depth,
        word(|cp| cp >= 70),
        word(|cp| cp <= -70),
        word(|cp| cp.abs() < 70),
    ))
}

/// The positions still to look at (each once, in book order) and how many different positions the
/// book has that were not scored before.
fn todo_of(
    ends: &[(&'static str, Fen, String)],
    done: &HashMap<String, i32>,
) -> (Vec<(String, Fen)>, usize) {
    let mut seen = std::collections::HashSet::new();
    let todo: Vec<(String, Fen)> = ends
        .iter()
        .filter(|(_, _, epd)| !done.contains_key(epd) && seen.insert(epd.clone()))
        .map(|(_, fen, epd)| (epd.clone(), fen.clone()))
        .collect();
    (todo, seen.len())
}

/// The line printed after every hundredth position; `None` between them.
fn progress_line(index: usize, total: usize, seconds: u64) -> Option<String> {
    (index % 100 == 99).then(|| format!("{} of {total} positions, {seconds} s", index + 1))
}

fn scores_of<'a>(
    ends: &'a [(&'static str, Fen, String)],
    scores: &'a HashMap<String, i32>,
) -> impl Iterator<Item = i32> + 'a {
    ends.iter()
        .filter_map(|(_, _, epd)| scores.get(epd).copied())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn s10ax_30_a_mate_counts_as_far_beyond_any_pawn_count_and_black_is_flipped() {
        let white_to_move = Fen(coach_core::model::START_FEN.into());
        let black_to_move =
            Fen("rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1".into());
        assert_eq!(white_cp(Eval::Cp(30), &white_to_move), 30);
        assert_eq!(white_cp(Eval::Cp(30), &black_to_move), -30);
        assert_eq!(white_cp(Eval::Mate(3), &white_to_move), MATE_CP);
        assert_eq!(white_cp(Eval::Mate(3), &black_to_move), -MATE_CP);
    }

    // Step 10bb part 2 (missed mutants): a mate of 0 is the side to move being mated; the guards of the run
    #[test]
    fn s10ax_30_a_mate_in_zero_is_a_loss_for_the_side_to_move_and_a_run_checks_its_numbers() {
        let white_to_move = Fen(coach_core::model::START_FEN.into());
        assert_eq!(white_cp(Eval::Mate(0), &white_to_move), -MATE_CP);
        let args = |depth: u8, jobs: usize| Args {
            out: std::env::temp_dir().join("book-eval-never-written.tsv"),
            depth,
            jobs,
            config: std::env::temp_dir().join("book-eval-no-such-config.toml"),
        };
        for bad in [args(0, 1), args(12, 0), args(0, 0)] {
            let e = try_run(&bad).unwrap_err().to_string();
            assert!(e.contains("at least 1"), "{e}");
            assert_eq!(
                format!("{:?}", run(&bad)),
                format!("{:?}", ExitCode::FAILURE)
            );
        }
    }

    #[test]
    fn s10ax_30_the_scores_of_the_lines_come_from_their_end_positions() {
        let ends = vec![
            (
                "e2e4",
                Fen(coach_core::model::START_FEN.into()),
                "a".to_owned(),
            ),
            (
                "d2d4",
                Fen(coach_core::model::START_FEN.into()),
                "b".to_owned(),
            ),
            (
                "c2c4",
                Fen(coach_core::model::START_FEN.into()),
                "c".to_owned(),
            ),
        ];
        let scores: HashMap<String, i32> = [("a".to_owned(), 25), ("c".to_owned(), -70)].into();
        assert_eq!(scores_of(&ends, &scores).collect::<Vec<_>>(), [25, -70]);
    }

    #[test]
    fn s10ax_30_only_positions_not_scored_before_are_looked_at_once_each() {
        let f = || Fen(coach_core::model::START_FEN.into());
        let ends = vec![
            ("a", f(), "p1".to_owned()),
            ("b", f(), "p2".to_owned()),
            ("c", f(), "p1".to_owned()),
            ("d", f(), "p3".to_owned()),
        ];
        let done: HashMap<String, i32> = [("p3".to_owned(), 10)].into();
        let (todo, seen) = todo_of(&ends, &done);
        assert_eq!(
            todo.iter().map(|(e, _)| e.as_str()).collect::<Vec<_>>(),
            ["p1", "p2"]
        );
        assert_eq!(seen, 2, "p3 was scored before and is not counted here");
        let (all, seen) = todo_of(&ends, &HashMap::new());
        assert_eq!((all.len(), seen), (3, 3));
    }

    #[test]
    fn s10ax_30_a_line_is_printed_after_every_hundredth_position() {
        assert_eq!(
            progress_line(99, 500, 7).as_deref(),
            Some("100 of 500 positions, 7 s")
        );
        assert_eq!(
            progress_line(199, 500, 9).as_deref(),
            Some("200 of 500 positions, 9 s")
        );
        for i in [0, 1, 98, 100, 150, 198] {
            assert_eq!(progress_line(i, 500, 1), None, "{i}");
        }
    }

    #[test]
    fn s10ax_30_the_part_file_gives_back_what_was_scored() {
        let dir = std::env::temp_dir().join(format!("book-eval-part-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap_or_default();
        let path = dir.join("x.tsv.part");
        std::fs::write(&path, "a b c d\t12\nbroken\nx y\t-40\n").unwrap_or_default();
        let read = read_part(&path);
        assert_eq!(read.len(), 2);
        assert_eq!(read.get("x y"), Some(&-40));
        assert!(read_part(&dir.join("none")).is_empty());
    }
}
