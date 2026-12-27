//! The `Engine` port over a real UCI engine (Stockfish) running as a child process.
//!
//! One `Worker` is one child process. `StockfishEngine` is a pool of up to N workers: a
//! semaphore limits how many searches run at once and an idle list holds workers between
//! searches. A worker that dies, hangs or sends garbage is dropped (the child is killed on
//! drop) and the search is retried once on a fresh process.
//!
//! Nothing here blocks the async runtime: the child is a `tokio::process::Child` and every
//! read and write is awaited.

use coach_core::error::EngineError;
use coach_core::model::{Analysis, Fen, Limits, Strength};
use coach_core::ports::Engine;
use coach_core::uci::{Collector, parse_bestmove, parse_info};
use std::ffi::OsString;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::Semaphore;
use tokio::time::timeout;

/// Stockfish is a console program: without this Windows opens a black window for every engine (B-359).
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// How many engines run at once when nobody says: cores minus one, between 1 and 4.
pub fn default_pool_size(cores: usize) -> usize {
    cores.saturating_sub(1).clamp(1, 4)
}

/// `default_pool_size` for this machine.
pub fn pool_size_for_this_machine() -> usize {
    default_pool_size(std::thread::available_parallelism().map_or(1, usize::from))
}

#[derive(Debug, Clone)]
pub struct StockfishConfig {
    /// The engine binary (or, in tests, an interpreter running a scripted fake).
    pub program: PathBuf,
    /// Arguments for `program`; empty for the real engine.
    pub args: Vec<OsString>,
    /// At most this many engine processes at once (at least 1).
    pub pool_size: usize,
    /// One whole search, from `position` to `bestmove`.
    pub search_timeout: Duration,
    /// Starting the engine: from spawn to `readyok`.
    pub startup_timeout: Duration,
}

impl StockfishConfig {
    pub fn new(program: impl Into<PathBuf>) -> Self {
        Self {
            program: program.into(),
            args: Vec::new(),
            pool_size: pool_size_for_this_machine(),
            search_timeout: Duration::from_secs(120),
            startup_timeout: Duration::from_secs(20),
        }
    }
}

/// Why one worker failed. Only `Engine` is the caller's fault; the rest are retried.
#[derive(Debug)]
enum WorkerError {
    /// Pipe error, end of output, or a timeout: the process is not usable any more.
    Dead(String),
    /// The engine answered, but not with an analysis.
    Engine(EngineError),
}

struct Worker {
    // kill_on_drop makes tokio kill the child when this struct is dropped
    child: Child,
    stdin: ChildStdin,
    lines: Lines<BufReader<ChildStdout>>,
}

impl Worker {
    async fn spawn(cfg: &StockfishConfig) -> Result<Self, EngineError> {
        let mut command = Command::new(&cfg.program);
        command
            .args(&cfg.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        #[cfg(windows)]
        command.creation_flags(CREATE_NO_WINDOW);
        let mut child = command.spawn().map_err(|e| {
            EngineError::Failed(format!(
                "cannot start Stockfish at {}: {e}. Run `make stockfish` or set stockfish_path",
                cfg.program.display()
            ))
        })?;
        let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            return Err(EngineError::Failed("Stockfish pipes are missing".into()));
        };
        let mut worker = Self {
            child,
            stdin,
            lines: BufReader::new(stdout).lines(),
        };
        let handshake = async {
            worker.send("uci").await?;
            worker.wait_for("uciok").await?;
            worker.send("isready").await?;
            worker.wait_for("readyok").await
        };
        match timeout(cfg.startup_timeout, handshake).await {
            Ok(Ok(())) => {}
            Ok(Err(e)) => {
                return Err(EngineError::Failed(format!(
                    "Stockfish did not start: {e:?}"
                )));
            }
            Err(_) => {
                return Err(EngineError::Failed(
                    "Stockfish did not answer `uci` in time".into(),
                ));
            }
        }
        tracing::debug!(pid = ?worker.child.id(), "stockfish started");
        Ok(worker)
    }

    async fn send(&mut self, command: &str) -> Result<(), WorkerError> {
        let dead = |e: std::io::Error| WorkerError::Dead(format!("write failed: {e}"));
        self.stdin
            .write_all(command.as_bytes())
            .await
            .map_err(dead)?;
        self.stdin.write_all(b"\n").await.map_err(dead)?;
        self.stdin.flush().await.map_err(dead)
    }

    async fn read_line(&mut self) -> Result<String, WorkerError> {
        match self.lines.next_line().await {
            Ok(Some(line)) => Ok(line),
            Ok(None) => Err(WorkerError::Dead("engine closed its output".into())),
            Err(e) => Err(WorkerError::Dead(format!("read failed: {e}"))),
        }
    }

    async fn wait_for(&mut self, expected: &str) -> Result<(), WorkerError> {
        loop {
            if self.read_line().await?.trim() == expected {
                return Ok(());
            }
        }
    }

    /// True while the process has not exited (checked without waiting).
    fn is_running(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    async fn search(
        &mut self,
        fen: &Fen,
        moves: &[String],
        limits: Limits,
    ) -> Result<Analysis, WorkerError> {
        let multipv = limits.multipv.max(1);
        self.send(&format!("setoption name MultiPV value {multipv}"))
            .await?;
        // Sent on every search: the pool reuses its processes, so a process left limited by one
        // caller would otherwise weaken the next caller's analysis without anyone noticing (Step 10ac).
        match limits.strength {
            Strength::Full => {
                self.send("setoption name UCI_LimitStrength value false")
                    .await?;
            }
            Strength::Elo(rating) => {
                let rating = rating.clamp(Strength::MIN_ELO, Strength::MAX_ELO);
                self.send("setoption name UCI_LimitStrength value true")
                    .await?;
                self.send(&format!("setoption name UCI_Elo value {rating}"))
                    .await?;
            }
        }
        self.send("ucinewgame").await?;
        self.send("isready").await?;
        self.wait_for("readyok").await?;
        let mut position = format!("position fen {}", fen.0);
        if !moves.is_empty() {
            position.push_str(" moves ");
            position.push_str(&moves.join(" "));
        }
        self.send(&position).await?;
        let mut go = format!("go depth {}", limits.depth.max(1));
        if let Some(nodes) = limits.nodes {
            go.push_str(&format!(" nodes {nodes}"));
        }
        self.send(&go).await?;
        let mut collector = match limits.nodes {
            // stopped by the cap, the last depth may have reached only some of the moves
            Some(_) => Collector::every_move(multipv),
            None => Collector::new(multipv),
        };
        loop {
            let line = self.read_line().await?;
            if let Some(best) = parse_bestmove(&line) {
                return collector.finish(&best).map_err(WorkerError::Engine);
            }
            if let Some(info) = parse_info(&line) {
                collector.push(info);
            }
        }
    }
}

/// The real engine behind the `Engine` port. Cheap to share: all methods take `&self`.
pub struct StockfishEngine {
    cfg: StockfishConfig,
    permits: Semaphore,
    // std Mutex on purpose: it is never held across an `.await`
    idle: Mutex<Vec<Worker>>,
}

impl StockfishEngine {
    pub fn new(mut cfg: StockfishConfig) -> Self {
        cfg.pool_size = cfg.pool_size.max(1);
        Self {
            permits: Semaphore::new(cfg.pool_size),
            idle: Mutex::new(Vec::new()),
            cfg,
        }
    }

    /// Process ids of the idle workers (tests use it to kill one).
    pub fn idle_pids(&self) -> Vec<u32> {
        let idle = self.idle.lock().unwrap_or_else(PoisonError::into_inner);
        idle.iter().filter_map(|w| w.child.id()).collect()
    }

    /// An idle worker whose process is still alive, if any. Dead ones are dropped here.
    fn take_idle(&self) -> Option<Worker> {
        let mut idle = self.idle.lock().unwrap_or_else(PoisonError::into_inner);
        while let Some(mut worker) = idle.pop() {
            if worker.is_running() {
                return Some(worker);
            }
            tracing::warn!(pid = ?worker.child.id(), "idle stockfish had exited; dropping it");
        }
        None
    }

    fn give_back(&self, worker: Worker) {
        self.idle
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(worker);
    }
}

/// A FEN goes into the engine's stdin, so refuse anything that is not one legal position on one
/// line. This also stops a crafted FEN from smuggling a second UCI command.
fn check_fen(fen: &Fen) -> Result<(), EngineError> {
    if fen.0.chars().any(char::is_control) || !fen.looks_valid() || !fen.is_legal_position() {
        return Err(EngineError::BadFen(fen.0.clone()));
    }
    Ok(())
}

impl Engine for StockfishEngine {
    async fn analyse(&self, fen: &Fen, limits: Limits) -> Result<Analysis, EngineError> {
        check_fen(fen)?;
        self.run(fen, &[], limits).await
    }

    async fn analyse_after(
        &self,
        start: &Fen,
        moves: &[String],
        limits: Limits,
    ) -> Result<Analysis, EngineError> {
        check_fen(start)?;
        // replayed before anything is sent: only legal moves reach the engine's input
        coach_core::history::replay(start, moves)?;
        self.run(start, moves, limits).await
    }
}

impl StockfishEngine {
    /// One search on a pooled process: `fen`, then `moves` played from it.
    async fn run(
        &self,
        fen: &Fen,
        moves: &[String],
        limits: Limits,
    ) -> Result<Analysis, EngineError> {
        let _permit = self
            .permits
            .acquire()
            .await
            .map_err(|_| EngineError::Failed("engine pool is closed".into()))?;
        let mut last_error = String::new();
        // first try on a pooled worker, the one retry always on a fresh process
        for attempt in 0..2 {
            let reused = if attempt == 0 { self.take_idle() } else { None };
            let mut worker = match reused {
                Some(w) => w,
                None => Worker::spawn(&self.cfg).await?,
            };
            match timeout(self.cfg.search_timeout, worker.search(fen, moves, limits)).await {
                Ok(Ok(analysis)) => {
                    self.give_back(worker);
                    return Ok(analysis);
                }
                Ok(Err(WorkerError::Engine(e))) => {
                    self.give_back(worker);
                    return Err(e);
                }
                Ok(Err(WorkerError::Dead(why))) => last_error = why,
                // a slow search is not a crash: retrying would only repeat the wait
                Err(_) => {
                    return Err(EngineError::Failed(format!(
                        "no bestmove after {:?}",
                        self.cfg.search_timeout
                    )));
                }
            }
            tracing::warn!(attempt, error = %last_error, "stockfish search failed; worker dropped");
            drop(worker);
        }
        Err(EngineError::Failed(format!(
            "Stockfish failed twice: {last_error}"
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn s4_5_default_pool_size_is_cores_minus_one_clamped_to_1_4() {
        assert_eq!(default_pool_size(0), 1);
        assert_eq!(default_pool_size(1), 1);
        assert_eq!(default_pool_size(2), 1);
        assert_eq!(default_pool_size(3), 2);
        assert_eq!(default_pool_size(5), 4);
        assert_eq!(default_pool_size(16), 4);
    }
}
