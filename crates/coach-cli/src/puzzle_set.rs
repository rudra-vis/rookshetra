//! `coach puzzle-set`: picks the Lichess puzzles that ship with the app (Step 10aq) and, with
//! `--check`, asks Stockfish once about the first move of each. The pick is fixed by a seed, so
//! the same file gives the same set; the check records every engine answer so `cargo test` can
//! replay it offline.
//!
//! Source: the Lichess puzzle database (public domain, CC0), read through `zstd -dc`; it is never
//! downloaded here.

use crate::oracle::corpus::Reservoir;
use crate::oracle::sources::{Row, each_puzzle};
use anyhow::{Context, Result, bail};
use coach_adapters::stockfish::{StockfishConfig, StockfishEngine};
use coach_core::model::Fen;
use coach_core::outside::{self, Band, OutsidePuzzle, OutsideTheme};
use coach_core::testing::oracle::fixtures::{Recorder, write_answers};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// The seven Lichess tags of the set, in the order a puzzle that has several is given to a cell.
pub const TAGS: [&str; 7] = [
    "mateIn1",
    "mateIn2",
    "mateIn3",
    "backRankMate",
    "fork",
    "pin",
    "hangingPiece",
];
/// Puzzles asked for in each tag and band before the duplicates are taken out.
pub const PER_CELL: usize = 300;
const SEED: u64 = 0x10A9_B1ED;
/// Engines at once in the check.
const POOL: usize = 4;

pub struct Args {
    pub from: PathBuf,
    pub out: PathBuf,
    pub check: bool,
    pub answers: PathBuf,
    pub dropped: PathBuf,
    pub config: PathBuf,
}

/// What the rules keep from one database row: the row, or `None`. Popularity 90 or more, 1,000 or
/// more plays, a rating deviation of 100 or less, a rating inside the three bands.
pub fn eligible(row: &Row) -> bool {
    row.popularity >= 90
        && row.plays >= 1000
        && row.deviation <= 100
        && Band::of_rating(row.puzzle.rating).is_some()
}

/// The tags of a row that the set uses.
fn set_tags(row: &Row) -> Vec<String> {
    TAGS.iter()
        // kept for "Show the goal" (Step 10aw); they make no cell and no theme
        .chain(coach_core::goal::GOAL_TAGS.iter())
        .filter(|t| row.puzzle.themes.iter().any(|x| x == *t))
        .map(|t| (*t).to_owned())
        .collect()
}

/// A picked puzzle of the set from a database row.
fn puzzle_of(row: &Row) -> Option<OutsidePuzzle> {
    let tags = set_tags(row);
    let themes: Vec<OutsideTheme> = tags
        .iter()
        .filter_map(|t| OutsideTheme::from_lichess(t))
        .collect();
    (!themes.is_empty()).then(|| OutsidePuzzle {
        id: row.puzzle.id.clone(),
        fen: Fen(row.puzzle.fen.0.clone()),
        moves: row.puzzle.moves.clone(),
        rating: row.puzzle.rating,
        themes,
        tags,
    })
}

/// The pick: `PER_CELL` random puzzles of each tag and band among the eligible rows, a puzzle that
/// several cells chose kept once (in the order of `TAGS`), the rest sorted easiest first. Returns
/// the puzzles, how many rows were read and how many were eligible.
pub fn pick(rows: impl FnOnce(&mut dyn FnMut(Row)) -> Result<u64>) -> Result<Picked> {
    let mut cells: Vec<Reservoir<OutsidePuzzle>> = (0..TAGS.len() * 3)
        .map(|i| Reservoir::new(PER_CELL, SEED + i as u64))
        .collect();
    let mut eligible_rows = 0u64;
    let read = rows(&mut |row: Row| {
        if !eligible(&row) {
            return;
        }
        let Some(band) = Band::of_rating(row.puzzle.rating) else {
            return;
        };
        let Some(puzzle) = puzzle_of(&row) else {
            return;
        };
        eligible_rows += 1;
        for (t, tag) in TAGS.iter().enumerate() {
            if puzzle.tags.iter().any(|x| x == tag) {
                let cell = t * 3 + usize::from(band.index());
                if let Some(c) = cells.get_mut(cell) {
                    c.offer(|| puzzle.clone());
                }
            }
        }
    })?;
    let mut seen = HashSet::new();
    let mut puzzles = Vec::new();
    let mut per_cell = vec![0usize; TAGS.len() * 3];
    for (i, cell) in cells.into_iter().enumerate() {
        for p in cell.into_vec() {
            if seen.insert(p.id.clone()) {
                if let Some(n) = per_cell.get_mut(i) {
                    *n += 1;
                }
                puzzles.push(p);
            }
        }
    }
    puzzles.sort_by(|a, b| a.rating.cmp(&b.rating).then_with(|| a.id.cmp(&b.id)));
    Ok(Picked {
        puzzles,
        read,
        eligible: eligible_rows,
        per_cell,
    })
}

pub struct Picked {
    pub puzzles: Vec<OutsidePuzzle>,
    pub read: u64,
    pub eligible: u64,
    /// Puzzles kept in each cell, tag-major (`TAGS` order, then the three bands).
    pub per_cell: Vec<usize>,
}

/// A table of the cells for the step doc.
pub fn cell_table(per_cell: &[usize]) -> String {
    let mut out = String::from("tag             399-799  800-1199  1200-1599\n");
    for (t, tag) in TAGS.iter().enumerate() {
        let n = |b: usize| per_cell.get(t * 3 + b).copied().unwrap_or(0);
        out += &format!("{tag:<15} {:>7}  {:>8}  {:>9}\n", n(0), n(1), n(2));
    }
    out
}

pub fn run(args: &Args) -> ExitCode {
    match go(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("coach puzzle-set: {e:#}");
            ExitCode::FAILURE
        }
    }
}

fn go(args: &Args) -> Result<()> {
    if !args.from.exists() {
        bail!(
            "{} is not there; the puzzle file is the one `make oracle` keeps in target/oracle",
            args.from.display()
        );
    }
    let picked = pick(|with| each_puzzle(&args.from, with))?;
    println!(
        "{} rows read, {} eligible, {} puzzles picked",
        picked.read,
        picked.eligible,
        picked.puzzles.len()
    );
    print!("{}", cell_table(&picked.per_cell));
    let mut puzzles = picked.puzzles;
    if args.check {
        puzzles = check(args, puzzles)?;
    }
    let text = outside::write_set(&puzzles);
    write(&args.out, text.as_bytes())?;
    println!(
        "{} puzzles written to {} ({} bytes)",
        puzzles.len(),
        args.out.display(),
        text.len()
    );
    Ok(())
}

fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, bytes).with_context(|| format!("cannot write {}", path.display()))
}

/// Asks Stockfish about every puzzle's first move, four at a time; returns the puzzles that pass,
/// writes the answers it got and the ids it dropped.
fn check(args: &Args, puzzles: Vec<OutsidePuzzle>) -> Result<Vec<OutsidePuzzle>> {
    let (config, _) = crate::doctor::load_config(&args.config)
        .map_err(|e| anyhow::anyhow!("{e}"))
        .with_context(|| format!("cannot use config {}", args.config.display()))?;
    let mut sf = StockfishConfig::new(&config.stockfish_path);
    sf.pool_size = POOL;
    let engine = Recorder::new(StockfishEngine::new(sf));
    let depth = config.analysis_depth;
    println!(
        "checking {} first moves at depth {depth} (MultiPV 2), {POOL} at a time",
        puzzles.len()
    );
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(POOL)
        .enable_all()
        .build()?;
    let mut verdicts: Vec<bool> = Vec::with_capacity(puzzles.len());
    runtime.block_on(async {
        for chunk in puzzles.chunks(POOL) {
            let results = futures_join(&engine, chunk, depth).await?;
            verdicts.extend(results);
            if verdicts.len() % 200 < POOL {
                println!("checked {} of {}", verdicts.len(), puzzles.len());
            }
        }
        Ok::<(), anyhow::Error>(())
    })?;
    let mut kept = Vec::new();
    let mut dropped = String::new();
    for (p, ok) in puzzles.into_iter().zip(verdicts) {
        if ok {
            kept.push(p);
        } else {
            dropped += &format!("{} {} {}\n", p.id, p.rating, p.tags.join(" "));
        }
    }
    write(&args.answers, write_answers(&engine.answers()).as_bytes())?;
    write(&args.dropped, dropped.as_bytes())?;
    println!(
        "{} passed, {} dropped (ids in {}); answers in {}",
        kept.len(),
        dropped.lines().count(),
        args.dropped.display(),
        args.answers.display()
    );
    Ok(kept)
}

/// The chunk's puzzles searched at once, four at a time (the engine pool has four engines).
async fn futures_join(
    engine: &Recorder<StockfishEngine>,
    chunk: &[OutsidePuzzle],
    depth: u8,
) -> Result<Vec<bool>> {
    async fn one(
        engine: &Recorder<StockfishEngine>,
        puzzle: &OutsidePuzzle,
        depth: u8,
    ) -> Result<bool> {
        outside::check_puzzle(engine, puzzle, depth)
            .await
            .map_err(|e| anyhow::anyhow!("{e} in puzzle {}", puzzle.id))
    }
    // a slice pattern takes the four puzzles of a full chunk apart
    if let [a, b, c, d] = chunk {
        let (a, b, c, d) = tokio::join!(
            one(engine, a, depth),
            one(engine, b, depth),
            one(engine, c, depth),
            one(engine, d, depth)
        );
        return Ok(vec![a?, b?, c?, d?]);
    }
    let mut out = Vec::new();
    for p in chunk {
        out.push(one(engine, p, depth).await?);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use coach_core::testing::oracle::fixtures::Puzzle;

    fn row(
        id: &str,
        rating: u32,
        tags: &[&str],
        popularity: i32,
        plays: u32,
        deviation: i32,
    ) -> Row {
        Row {
            puzzle: Puzzle {
                set: String::new(),
                id: id.to_owned(),
                rating,
                fen: Fen(
                    "r1bqkbnr/pppp1ppp/2n5/4p2Q/2B1P3/8/PPPP1PPP/RNB1K1NR b KQkq - 3 3".to_owned(),
                ),
                moves: ["g8f6", "h5f7"].map(str::to_owned).to_vec(),
                themes: tags.iter().map(|t| (*t).to_owned()).collect(),
            },
            deviation,
            popularity,
            plays,
        }
    }

    #[test]
    fn s10aw_11_the_pick_keeps_the_goal_tags_beside_the_themes() {
        let picked = puzzle_of(&row(
            "a1",
            900,
            &["crushing", "short", "fork"],
            95,
            2_000,
            80,
        ))
        .expect("picked");
        assert_eq!(picked.tags, ["fork", "crushing"]);
        assert_eq!(picked.themes, [OutsideTheme::Fork]);
    }

    fn feed(rows: Vec<Row>) -> impl FnOnce(&mut dyn FnMut(Row)) -> Result<u64> {
        move |with| {
            let n = rows.len() as u64;
            for r in rows {
                with(r);
            }
            Ok(n)
        }
    }

    #[test]
    fn s10aq_1_the_rules_keep_popular_played_sure_puzzles_inside_the_bands() {
        assert!(eligible(&row("a", 399, &["fork"], 90, 1000, 100)));
        assert!(eligible(&row("a", 1599, &["fork"], 90, 1000, 100)));
        assert!(!eligible(&row("a", 398, &["fork"], 90, 1000, 100)));
        assert!(!eligible(&row("a", 1600, &["fork"], 90, 1000, 100)));
        assert!(!eligible(&row("a", 800, &["fork"], 89, 1000, 100)));
        assert!(!eligible(&row("a", 800, &["fork"], 90, 999, 100)));
        assert!(!eligible(&row("a", 800, &["fork"], 90, 1000, 101)));
    }

    #[test]
    fn s10aq_1_a_pick_is_at_most_300_a_cell_one_cell_per_puzzle_and_sorted_easiest_first() {
        let mut rows = Vec::new();
        for i in 0..400 {
            rows.push(row(
                &format!("f{i:03}"),
                500 + (i % 200),
                &["fork"],
                95,
                5000,
                80,
            ));
        }
        // a puzzle with two tags is offered to both cells but kept once
        rows.push(row("both", 450, &["fork", "pin"], 99, 9000, 50));
        // not eligible: never picked
        rows.push(row("low", 450, &["fork"], 10, 9000, 50));
        // a tag the set does not use
        rows.push(row("skew", 450, &["skewer"], 99, 9000, 50));
        let picked = pick(feed(rows)).unwrap();
        assert_eq!(picked.read, 403);
        assert_eq!(picked.eligible, 401);
        let ids: Vec<&str> = picked.puzzles.iter().map(|p| p.id.as_str()).collect();
        assert!(!ids.contains(&"low") && !ids.contains(&"skew"));
        let forks = picked
            .puzzles
            .iter()
            .filter(|p| p.tags.contains(&"fork".to_owned()))
            .count();
        assert_eq!(forks, PER_CELL, "300 in the fork cell of the easy band");
        assert!(ids.iter().filter(|i| **i == "both").count() <= 1);
        let ratings: Vec<u32> = picked.puzzles.iter().map(|p| p.rating).collect();
        assert!(ratings.windows(2).all(|w| w[0] <= w[1]));
        // the pin cell has only the puzzle that carries both tags
        let pin_cell = TAGS.iter().position(|t| *t == "pin").unwrap() * 3;
        assert!(picked.per_cell[pin_cell] <= 1);
    }

    #[test]
    fn s10aq_1_the_same_rows_give_the_same_pick() {
        let make = || {
            (0..1200)
                .map(|i| row(&format!("p{i:04}"), 400 + i, &["mateIn2"], 95, 5000, 80))
                .collect::<Vec<_>>()
        };
        let a = pick(feed(make())).unwrap();
        let b = pick(feed(make())).unwrap();
        let ids = |p: &Picked| p.puzzles.iter().map(|x| x.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(&a), ids(&b));
        assert_eq!(a.puzzles.len(), 900, "three bands of 300");
    }

    #[test]
    fn s10aq_2_the_written_set_reads_back_to_the_same_puzzles() {
        let rows: Vec<Row> = (0..50)
            .map(|i| {
                row(
                    &format!("r{i:02}"),
                    500 + i,
                    &["pin", "mateIn1"],
                    95,
                    5000,
                    80,
                )
            })
            .collect();
        let picked = pick(feed(rows)).unwrap();
        let text = outside::write_set(&picked.puzzles);
        let back = outside::parse_set(&text);
        assert_eq!(back.skipped, 0);
        assert_eq!(back.puzzles, picked.puzzles);
    }
}
