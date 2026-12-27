//! The analysis queue (Step 10b): every game below analysis version 2, newest first, one after
//! the other. The desktop's background worker and `coach analyze --all` both run `run_queue`.
//!
//! Core does no I/O and keeps no clock. The shell says when to pause or stop (`Control`), times
//! the games it sees in `QueueEvent`s, and turns them into a status line with `Pace`. A queue is
//! never stored: it is `Store::games_to_analyse`, so it survives a restart by being derived from
//! the database each time.

use crate::analysis::{self, AnalysisError, Options, Summary, analyse_game};
use crate::error::{EngineError, StoreError};
use crate::model::{Analysis, Fen, GameId, Limits, UserId};
use crate::ports::{Engine, Store};
use std::collections::HashSet;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

/// What the shell tells the queue about pausing and stopping.
pub trait Control: Send + Sync {
    /// Called before every search. Resolves `true` to go on (at once, or after a pause ends) and
    /// `false` when the queue must stop now.
    fn proceed(&self) -> impl Future<Output = bool> + Send;

    /// Called after a game is finished and saved (the desktop looks for puzzles here). Nothing
    /// by default.
    fn game_done(&self, _game: GameId) -> impl Future<Output = ()> + Send {
        async {}
    }

    /// Step 10ba: the queue takes only the newest N own games (by play time, analysed ones
    /// counted), so a 1,000-game import does not queue 1,000 games. `None`, the default, is every
    /// game. Asked before every game, so a change in Settings counts at once.
    fn newest(&self) -> Option<u32> {
        None
    }
}

/// A queue that is never paused and never stopped (`coach analyze --all`).
#[derive(Debug, Clone, Copy, Default)]
pub struct NoControl;

impl Control for NoControl {
    async fn proceed(&self) -> bool {
        true
    }
}

/// What is happening, for a progress bar or a status line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueueEvent {
    /// A worker took this game; it has `positions` positions to search or reuse.
    GameStarted {
        game: GameId,
        positions: u32,
    },
    /// `done` of `total` positions of the game are finished.
    Position {
        game: GameId,
        done: u32,
        total: u32,
    },
    GameFinished {
        game: GameId,
        summary: Summary,
    },
    GameFailed {
        game: GameId,
        message: String,
    },
}

/// The games being analysed right now and the ones that failed in this run. Share one between
/// every worker (and any "analyse this game" job), so no game is analysed twice at once and a
/// failing game is not retried in a loop.
#[derive(Debug, Default)]
pub struct Claims {
    state: Mutex<ClaimState>,
}

#[derive(Debug, Default)]
struct ClaimState {
    running: HashSet<GameId>,
    failed: HashSet<GameId>,
}

/// Holds a game's claim; dropping it frees the game.
#[derive(Debug)]
pub struct Claim<'a> {
    claims: &'a Claims,
    game: GameId,
}

impl Drop for Claim<'_> {
    fn drop(&mut self) {
        self.claims.lock().running.remove(&self.game);
    }
}

impl Claims {
    /// Takes the game, or `None` when it is being analysed already.
    pub fn claim(&self, game: GameId) -> Option<Claim<'_>> {
        let mut s = self.lock();
        // `then`, not `then_some`: a Claim built and dropped here would lock the mutex it is under
        s.running.insert(game).then(|| Claim { claims: self, game })
    }

    /// Takes the next game of the queue that nobody has and that did not fail in this run.
    fn claim_next(&self, queue: &[crate::model::QueuedGame]) -> Option<(Claim<'_>, u32)> {
        let mut s = self.lock();
        let next = queue
            .iter()
            .find(|q| !s.running.contains(&q.id) && !s.failed.contains(&q.id))?;
        s.running.insert(next.id);
        Some((
            Claim {
                claims: self,
                game: next.id,
            },
            next.plies,
        ))
    }

    fn fail(&self, game: GameId) {
        self.lock().failed.insert(game);
    }

    /// A panic in another task must not make every later claim fail: take the data anyway.
    fn lock(&self) -> std::sync::MutexGuard<'_, ClaimState> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// A game that was deleted is no longer one that failed.
    pub fn forget(&self, game: GameId) {
        self.lock().failed.remove(&game);
    }

    /// Forgets the failures, so the next run tries those games again.
    pub fn clear_failed(&self) {
        self.lock().failed.clear();
    }

    /// Games that failed in this run, to try again only after the shell decides to.
    pub fn failed(&self) -> Vec<GameId> {
        let mut out: Vec<GameId> = self.lock().failed.iter().copied().collect();
        out.sort_by_key(|g| g.0);
        out
    }
}

/// What a run of `run_queue` did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QueueSummary {
    pub finished: u32,
    pub failed: Vec<(GameId, String)>,
    /// True when `Control::proceed` said stop before the queue was empty.
    pub stopped: bool,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum QueueError {
    #[error("store: {0}")]
    Store(#[from] StoreError),
}

/// The engine, but every search first asks `Control`, so a pause or a stop takes effect before
/// the next position and not only between games.
struct Gated<'a, E, C> {
    engine: &'a E,
    control: &'a C,
    stopped: AtomicBool,
}

impl<E: Engine, C: Control> Engine for Gated<'_, E, C> {
    async fn analyse(&self, fen: &Fen, limits: Limits) -> Result<Analysis, EngineError> {
        if !self.control.proceed().await {
            self.stopped.store(true, Ordering::SeqCst);
            return Err(EngineError::Failed("the analysis queue was stopped".into()));
        }
        self.engine.analyse(fen, limits).await
    }

    async fn analyse_after(
        &self,
        start: &Fen,
        moves: &[String],
        limits: Limits,
    ) -> Result<Analysis, EngineError> {
        if !self.control.proceed().await {
            self.stopped.store(true, Ordering::SeqCst);
            return Err(EngineError::Failed("the analysis queue was stopped".into()));
        }
        self.engine.analyse_after(start, moves, limits).await
    }
}

/// Analyses the games below version 2, newest first (only the newest N when `control` says so),
/// until none is left (or `control` stops it).
/// Games another worker has claimed are skipped; a game that fails is reported and left for the
/// next run. Safe to call from several tasks at once with the same `claims`.
pub async fn run_queue<E, S, C, F>(
    engine: &E,
    store: &S,
    user: &UserId,
    options: &Options,
    control: &C,
    claims: &Claims,
    on_event: &F,
) -> Result<QueueSummary, QueueError>
where
    E: Engine,
    S: Store,
    C: Control,
    F: Fn(&QueueEvent) + Sync,
{
    let gated = Gated {
        engine,
        control,
        stopped: AtomicBool::new(false),
    };
    let mut summary = QueueSummary::default();
    loop {
        if !control.proceed().await {
            summary.stopped = true;
            return Ok(summary);
        }
        let queue = store
            .games_to_analyse_newest(user, control.newest())
            .await?;
        // own games first; study games (Step 10w) wait until no own game is left to claim, and the
        // games he played against the engine (Step 10k) wait behind those
        let mut next = claims.claim_next(&queue);
        if next.is_none() {
            next = claims.claim_next(&store.study_to_analyse(user).await?);
        }
        if next.is_none() {
            next = claims.claim_next(&store.engine_to_analyse(user).await?);
        }
        let Some((claim, plies)) = next else {
            return Ok(summary);
        };
        let game = claim.game;
        on_event(&QueueEvent::GameStarted {
            game,
            positions: plies.saturating_add(1),
        });
        let progress = |p: analysis::Progress| {
            on_event(&QueueEvent::Position {
                game,
                done: p.done,
                total: p.total,
            });
        };
        match analyse_game(&gated, store, user, game, options, &progress).await {
            Ok(done) => {
                summary.finished += 1;
                on_event(&QueueEvent::GameFinished {
                    game,
                    summary: done,
                });
                control.game_done(game).await;
            }
            Err(_) if gated.stopped.load(Ordering::SeqCst) => {
                summary.stopped = true;
                return Ok(summary);
            }
            Err(e) => {
                claims.fail(game);
                let message = describe(&e);
                on_event(&QueueEvent::GameFailed {
                    game,
                    message: message.clone(),
                });
                summary.failed.push((game, message));
            }
        }
    }
}

fn describe(e: &AnalysisError) -> String {
    e.to_string()
}

/// How fast the engine works, for "about 2 h left". Add every finished game; the estimate is the
/// average seconds per position times the positions still queued. No guess before the first game.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Pace {
    positions: u64,
    seconds: f64,
}

impl Pace {
    /// A finished game: `positions` searched in `seconds`.
    pub fn add(&mut self, positions: u32, seconds: f64) {
        if positions > 0 && seconds.is_finite() && seconds >= 0.0 {
            self.positions += u64::from(positions);
            self.seconds += seconds;
        }
    }

    /// Seconds per position so far, `None` before any game finished.
    pub fn seconds_per_position(&self) -> Option<f64> {
        (self.positions > 0).then(|| self.seconds / self.positions as f64)
    }

    /// Whole seconds left for `positions_left` positions; `None` without a pace.
    pub fn seconds_left(&self, positions_left: u64) -> Option<u64> {
        let per = self.seconds_per_position()?;
        Some((per * positions_left as f64).round() as u64)
    }
}

/// The positions still to analyse: each queued game has its plies plus one.
pub fn positions_left(queue: &[crate::model::QueuedGame]) -> u64 {
    queue.iter().map(|q| u64::from(q.plies) + 1).sum()
}

/// The positions still to search now: the queue, minus the positions of the game in progress that
/// are already done. `current` is that game and `game_done` its finished positions.
pub fn positions_left_now(
    queue: &[crate::model::QueuedGame],
    current: Option<GameId>,
    game_done: u32,
) -> u64 {
    // a game that is not in the queue any more has finished: its count is not left over to take off
    // `Option::is_some_and` runs a closure only when there is a value
    let in_queue = current.is_some_and(|c| queue.iter().any(|q| q.id == c));
    let done = if in_queue { u64::from(game_done) } else { 0 };
    positions_left(queue).saturating_sub(done)
}

/// "about 2 h left", "about 25 min left", "less than a minute left".
pub fn describe_time_left(seconds: u64) -> String {
    const MIN: u64 = 60;
    const HOUR: u64 = 3600;
    if seconds < MIN {
        "less than a minute left".to_owned()
    } else if seconds < HOUR {
        format!("about {} min left", seconds.div_ceil(MIN))
    } else {
        let tenths = (seconds * 10 + HOUR / 2) / HOUR;
        if tenths.is_multiple_of(10) {
            format!("about {} h left", tenths / 10)
        } else {
            format!("about {}.{} h left", tenths / 10, tenths % 10)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Step 10ax: a game he deletes leaves the list of failed games, so the status line stops
    /// counting it.
    #[test]
    fn s10ax_a_deleted_game_leaves_the_failed_list() {
        let claims = Claims::default();
        claims.fail(GameId(3));
        claims.fail(GameId(4));
        claims.forget(GameId(3));
        assert_eq!(claims.failed(), vec![GameId(4)]);
        // a game that is being analysed cannot be claimed again until its claim is dropped
        let held = claims.claim(GameId(4));
        assert!(held.is_some() && claims.claim(GameId(4)).is_none());
    }
}
