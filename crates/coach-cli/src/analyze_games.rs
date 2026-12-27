//! `coach analyze`: evaluate and label imported games with Stockfish.

use crate::db;
use anyhow::{Context, Result, bail};
use coach_adapters::stockfish::{StockfishConfig, StockfishEngine, pool_size_for_this_machine};
use coach_core::analysis::{AnalysisError, Options, Summary, analyse_game};
use coach_core::model::{GameId, LOCAL_USER, UserId};
use coach_core::ports::Store;
use coach_core::queue::{Claims, NoControl, QueueEvent, positions_left, run_queue};
use indicatif::{ProgressBar, ProgressStyle};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::{Arc, Mutex};
use tokio::task::JoinSet;

pub struct Args {
    pub all: bool,
    pub game: Option<i64>,
    pub depth: Option<u8>,
    pub config: PathBuf,
    pub db: Option<PathBuf>,
}

/// What a whole run did, added up over games.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Totals {
    pub games: u32,
    pub searched: u32,
    pub reused: u32,
    pub inaccuracies: u32,
    pub mistakes: u32,
    pub blunders: u32,
    pub failed: Vec<(i64, String)>,
    /// True when games exist and every one is already at analysis version 2.
    pub all_done: bool,
}

impl Totals {
    pub fn add(&mut self, s: &Summary) {
        self.games += 1;
        self.searched += s.searched;
        self.reused += s.reused;
        self.inaccuracies += s.inaccuracies;
        self.mistakes += s.mistakes;
        self.blunders += s.blunders;
    }
}

fn plural(n: u32, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// The summary text. Failed games are named with their reason.
pub fn render(t: &Totals) -> String {
    if t.games == 0 {
        return if t.all_done && t.failed.is_empty() {
            "every game is already analysed (Analysis v2): nothing to do\n".to_owned()
        } else if t.failed.is_empty() {
            "no games to analyse. Import some with: coach import --lichess <user>\n".to_owned()
        } else {
            t.failed
                .iter()
                .map(|(id, why)| format!("game {id} failed: {why}\n"))
                .collect()
        };
    }
    let mut out = format!(
        "analysed {}: {} searched, {} already done; your moves: {}, {}, {}\n",
        plural(t.games, "game", "games"),
        plural(t.searched, "position", "positions"),
        t.reused,
        plural(t.inaccuracies, "inaccuracy", "inaccuracies"),
        plural(t.mistakes, "mistake", "mistakes"),
        plural(t.blunders, "blunder", "blunders"),
    );
    for (id, why) in &t.failed {
        out += &format!("game {id} failed: {why}\n");
    }
    out
}

pub fn run(args: &Args) -> ExitCode {
    match try_run(args) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("coach analyze: {e:#}");
            ExitCode::FAILURE
        }
    }
}

fn try_run(args: &Args) -> Result<ExitCode> {
    if args.all == args.game.is_some() {
        bail!("choose one: --all or --game <id>");
    }
    let (config, _) = crate::doctor::load_config(&args.config)
        .map_err(|e| anyhow::anyhow!("{e}"))
        .with_context(|| format!("cannot use config {}", args.config.display()))?;
    let depth = args.depth.unwrap_or(config.analysis_depth);
    if depth == 0 {
        bail!("--depth must be at least 1");
    }
    let options = Options {
        depth,
        thresholds: config.thresholds(),
    };
    // one runtime for the whole run; games are analysed in parallel up to the engine pool size
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let totals = runtime.block_on(async {
        let store = Arc::new(db::open(args.db.as_deref()).await?);
        let user = UserId(LOCAL_USER.into());
        let mut sf = StockfishConfig::new(&config.stockfish_path);
        sf.pool_size = pool_size_for_this_machine();
        let pool = sf.pool_size;
        let engine = Arc::new(StockfishEngine::new(sf));
        if let Some(id) = args.game {
            // one named game, whatever its version: the same code as the queue runs per game
            let bar = ProgressBar::hidden();
            let result = analyse_game(&*engine, &*store, &user, GameId(id), &options, &|_| {
                bar.inc(1)
            })
            .await;
            let mut totals = Totals::default();
            match result {
                Ok(summary) => totals.add(&summary),
                Err(e) => totals.failed.push((id, describe(&e))),
            }
            return anyhow::Ok(totals);
        }
        let queue = store
            .games_to_analyse(&user)
            .await
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        let bar = ProgressBar::new(positions_left(&queue));
        bar.set_style(
            ProgressStyle::with_template("{bar:40} {pos}/{len} positions  {elapsed} (eta {eta})")
                .unwrap_or_else(|_| ProgressStyle::default_bar()),
        );
        // the same queue as the desktop app's background worker, one loop per engine of the pool
        let claims = Arc::new(Claims::default());
        let totals = Arc::new(Mutex::new(Totals::default()));
        let mut set = JoinSet::new();
        for _ in 0..pool {
            let (engine, store, claims, totals, bar, user) = (
                Arc::clone(&engine),
                Arc::clone(&store),
                Arc::clone(&claims),
                Arc::clone(&totals),
                bar.clone(),
                user.clone(),
            );
            set.spawn(async move {
                let on = |event: &QueueEvent| match event {
                    QueueEvent::Position { .. } => bar.inc(1),
                    QueueEvent::GameFinished { summary, .. } => {
                        if let Ok(mut t) = totals.lock() {
                            t.add(summary);
                        }
                    }
                    QueueEvent::GameStarted { .. } | QueueEvent::GameFailed { .. } => {}
                };
                run_queue(&*engine, &*store, &user, &options, &NoControl, &claims, &on).await
            });
        }
        let mut failed = Vec::new();
        while let Some(joined) = set.join_next().await {
            let summary = joined
                .context("an analysis task crashed")?
                .map_err(|e| anyhow::anyhow!("{e}"))?;
            failed.extend(summary.failed);
        }
        bar.finish_and_clear();
        let mut totals = Arc::try_unwrap(totals)
            .map_err(|_| anyhow::anyhow!("an analysis task is still running"))?
            .into_inner()
            .map_err(|_| anyhow::anyhow!("an analysis task crashed"))?;
        totals.failed = failed.into_iter().map(|(id, why)| (id.0, why)).collect();
        totals.failed.sort();
        let counts = store
            .analysis_counts(&user)
            .await
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        totals.all_done = queue.is_empty() && counts.total() > 0;
        anyhow::Ok(totals)
    })?;
    print!("{}", render(&totals));
    Ok(if totals.failed.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

fn describe(e: &AnalysisError) -> String {
    e.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn s5_9_summary_text_counts_and_names_failures() {
        let mut t = Totals::default();
        t.add(&Summary {
            positions: 5,
            searched: 3,
            reused: 2,
            inaccuracies: 1,
            mistakes: 0,
            blunders: 2,
        });
        t.failed.push((9, "engine: engine failed: x".into()));
        let text = render(&t);
        assert!(
            text.contains("analysed 1 game: 3 positions searched, 2 already done"),
            "{text}"
        );
        assert!(
            text.contains("1 inaccuracy, 0 mistakes, 2 blunders"),
            "{text}"
        );
        assert!(
            text.contains("game 9 failed: engine: engine failed: x"),
            "{text}"
        );
    }

    #[test]
    fn s10b_16_when_every_game_is_done_the_summary_says_so() {
        let t = Totals {
            all_done: true,
            ..Totals::default()
        };
        assert!(render(&t).contains("already analysed"), "{}", render(&t));
    }

    #[test]
    fn s5_9_nothing_to_analyse_says_how_to_import() {
        assert!(render(&Totals::default()).contains("coach import"));
    }
}
