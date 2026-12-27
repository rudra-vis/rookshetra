//! The background analysis worker (Step 10b). One task walks the games below analysis version 2,
//! newest first, with the same `run_queue` that `coach analyze --all` uses. It searches one
//! position at a time, and the engine pool has at least 2 engines, so one is always free for the
//! screen in front of the user. The queue is the database (`games_to_analyse`), so a restart
//! continues where it stopped. Pause is held in memory: a restarted app runs the queue again.
//!
//! No Tauri types here; `main.rs` spawns `queue_loop` and forwards the status as an event.

use crate::commands;
use crate::state::{AppState, local};
use coach_api::ApiError;
use coach_api::screens::{QueueState, QueueStatus};
use coach_core::analysis::Options;
use coach_core::model::GameId;
use coach_core::ports::Store;
use coach_core::queue::{
    Claims, Control, Pace, QueueEvent, describe_time_left, positions_left_now, run_queue,
};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tokio::sync::{Notify, mpsc, watch};

/// What the worker is doing right now, kept in memory.
#[derive(Debug, Default)]
struct Live {
    running: bool,
    no_engine: bool,
    current: Option<GameId>,
    game_done: u32,
    game_total: u32,
    /// The game in progress, timed without the pauses.
    clock: Option<GameClock>,
    pace: Pace,
}

/// Times one game without its pauses, so a long pause does not make the engine look slow. The
/// instants are passed in, which keeps it testable without waiting.
#[derive(Debug, Clone, Copy)]
struct GameClock {
    started: Instant,
    paused: Duration,
    paused_since: Option<Instant>,
}

impl GameClock {
    fn start(now: Instant) -> Self {
        Self {
            started: now,
            paused: Duration::ZERO,
            paused_since: None,
        }
    }

    fn pause(&mut self, now: Instant) {
        self.paused_since.get_or_insert(now);
    }

    fn resume(&mut self, now: Instant) {
        if let Some(since) = self.paused_since.take() {
            self.paused += now.saturating_duration_since(since);
        }
    }

    /// Seconds spent working: everything since the start except the pauses (one still going counts
    /// up to `now`).
    fn active_secs(&self, now: Instant) -> f64 {
        let ongoing = self
            .paused_since
            .map_or(Duration::ZERO, |since| now.saturating_duration_since(since));
        now.saturating_duration_since(self.started)
            .saturating_sub(self.paused + ongoing)
            .as_secs_f64()
    }
}

/// Everything the worker shares with the commands: the pause switch, the wake-up for new games,
/// the claims (no game is analysed twice at once) and the live numbers.
#[derive(Debug)]
pub struct QueueHandle {
    paused: watch::Sender<bool>,
    /// How many replies of the engine to his live game are being thought (Step 10k): the queue
    /// holds back while this is above 0, and it is never shown as "paused by you".
    pub(crate) thinking: watch::Sender<u32>,
    wake: Notify,
    pub(crate) claims: Claims,
    live: Mutex<Live>,
}

impl Default for QueueHandle {
    fn default() -> Self {
        Self {
            paused: watch::channel(false).0,
            thinking: watch::channel(0).0,
            wake: Notify::new(),
            claims: Claims::default(),
            live: Mutex::new(Live::default()),
        }
    }
}

/// Pause and the per-game puzzle search, as the queue asks for them.
struct Background<'a> {
    state: &'a AppState,
    /// The depth this run was started with; a change in Settings ends the run so the next one
    /// uses the new depth.
    depth: u8,
}

impl Control for Background<'_> {
    async fn proceed(&self) -> bool {
        if self.state.depth().ok().is_some_and(|now| now != self.depth) {
            return false;
        }
        let mut paused = self.state.queue.paused.subscribe();
        // waits while paused; an error means the switch is gone, which stops the queue
        if paused.wait_for(|p| !*p).await.is_err() {
            return false;
        }
        // and while the engine is answering his game (Step 10k)
        let mut thinking = self.state.queue.thinking.subscribe();
        thinking.wait_for(|n| *n == 0).await.is_ok()
    }

    async fn game_done(&self, game: GameId) {
        // puzzles come from labels; v2 rows carry both lines, so this costs no engine time. Only
        // this game is looked at (Step 10ba): reading every game again after each one took 1.35 s
        // a game with 1,200 games and grew with the account.
        if let Err(e) = self.state.find_puzzles_for(game).await {
            tracing::warn!(error = %e.message, "cannot look for puzzles after a game");
        }
    }

    fn newest(&self) -> Option<u32> {
        // a settings file that cannot be read means "no window": the safe side is the old rule
        self.state.analyse_window().ok().flatten()
    }
}

impl AppState {
    /// Retry: the games that failed in this run get another run, and a missing engine is looked
    /// for again. The worker does both when it wakes up.
    pub fn queue_retry(&self) {
        self.queue.claims.clear_failed();
        self.queue.wake.notify_one();
    }

    /// Pauses the queue: the search in progress ends, then the engine stays idle.
    pub fn queue_pause(&self) {
        if let Some(clock) = self.live().clock.as_mut() {
            clock.pause(Instant::now());
        }
        self.queue.paused.send_replace(true);
    }

    /// Lets the queue go on.
    pub fn queue_resume(&self) {
        if let Some(clock) = self.live().clock.as_mut() {
            clock.resume(Instant::now());
        }
        self.queue.paused.send_replace(false);
        self.queue.wake.notify_one();
    }

    /// Tells the worker there may be new games (after an import).
    pub fn wake_queue(&self) {
        self.queue.wake.notify_one();
    }

    fn live(&self) -> std::sync::MutexGuard<'_, Live> {
        self.queue
            .live
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Looks for puzzles in one analysed game; no engine search for Analysis v2 rows.
    async fn find_puzzles_for(&self, game: GameId) -> Result<(), ApiError> {
        commands::find_puzzles_for_game(
            &self.store,
            &self.engine,
            &local(),
            &self.puzzle_options()?,
            self.today(),
            game,
        )
        .await
    }

    /// How many of the newest own games the queue takes (Step 10ba): the setting plus what
    /// "Analyse more" added; `None` when the setting is "all".
    pub fn analyse_window(&self) -> Result<Option<u32>, ApiError> {
        let s = self.get_settings()?;
        Ok((s.analyse_newest != 0).then(|| s.analyse_newest.saturating_add(s.analyse_extra)))
    }

    /// "Analyse more" on Games: the window grows by the setting's number and the queue wakes. With
    /// the setting at "all" there is nothing to add and the status comes back as it is.
    pub async fn analyse_more(&self) -> Result<QueueStatus, ApiError> {
        let mut s = self.get_settings()?;
        if s.analyse_newest != 0 {
            s.analyse_extra = s.analyse_extra.saturating_add(s.analyse_newest);
            self.save_settings(&s)?;
            self.queue.wake.notify_one();
        }
        self.queue_status().await
    }

    /// The status line: games analysed out of all, what the queue is doing and the time left.
    pub async fn queue_status(&self) -> Result<QueueStatus, ApiError> {
        let store_failed =
            |e: coach_core::error::StoreError| ApiError::new("store_failed", e.to_string());
        let counts = self
            .store
            .analysis_counts(&local())
            .await
            .map_err(store_failed)?;
        // a game that failed in this run waits for the next run: it is not "being analysed"
        let failed = self.queue.claims.failed();
        let window = self.analyse_window()?;
        let all = self
            .store
            .games_to_analyse_newest(&local(), window)
            .await
            .map_err(store_failed)?;
        // only games still waiting count as failed (one that was analysed since is not)
        let failed_waiting = all.iter().filter(|q| failed.contains(&q.id)).count();
        let all_len = all.len();
        let queue: Vec<_> = all
            .into_iter()
            .filter(|q| !failed.contains(&q.id))
            .collect();
        // study games wait behind every own game; they are counted apart (Step 10w)
        let study_waiting = self
            .store
            .study_to_analyse(&local())
            .await
            .map_err(store_failed)?
            .iter()
            .filter(|q| !failed.contains(&q.id))
            .count();
        // games he played against the engine wait behind the study games (Step 10k)
        let engine_waiting = self
            .store
            .engine_to_analyse(&local())
            .await
            .map_err(store_failed)?
            .iter()
            .filter(|q| !failed.contains(&q.id))
            .count();
        let nothing_waiting = queue.is_empty() && study_waiting == 0 && engine_waiting == 0;
        // Step 10ba: with a window, `done` and `total` are about the newest games only, and the
        // rest are "older" (not analysed, not queued)
        let (done, total, older, more) = match window {
            None => (counts.v2, counts.total(), 0, 0),
            Some(w) => {
                let total = counts.total().min(w);
                let unanalysed_all = counts.total().saturating_sub(counts.v2);
                let unanalysed_in_window = u32::try_from(all_len).unwrap_or(u32::MAX);
                let older = unanalysed_all.saturating_sub(unanalysed_in_window);
                let step = self.get_settings()?.analyse_newest;
                (
                    total.saturating_sub(unanalysed_in_window),
                    total,
                    older,
                    older.min(step),
                )
            }
        };
        let live = self.live();
        // positions of the game in progress that are already done do not count as left
        let left = positions_left_now(&queue, live.current, live.game_done);
        let seconds_left = live
            .pace
            .seconds_left(left)
            .and_then(|s| u32::try_from(s).ok());
        let paused = *self.queue.paused.borrow();
        let state = if live.no_engine {
            QueueState::NoEngine
        } else if nothing_waiting {
            QueueState::Idle
        } else if paused {
            QueueState::Paused
        } else {
            QueueState::Running
        };
        let working = live.running && !paused && !nothing_waiting;
        Ok(QueueStatus {
            state,
            done,
            total,
            current_game: live.current.filter(|_| working).map(|g| g.0),
            game_done: if working { live.game_done } else { 0 },
            game_total: if working { live.game_total } else { 0 },
            seconds_left: seconds_left.filter(|_| state == QueueState::Running),
            time_left: seconds_left
                .filter(|_| state == QueueState::Running)
                .map(|s| describe_time_left(u64::from(s))),
            // `try_from` turns a usize into a u32 and says no instead of wrapping around
            failed: u32::try_from(failed_waiting).unwrap_or(u32::MAX),
            study_waiting: u32::try_from(study_waiting).unwrap_or(u32::MAX),
            older,
            more,
        })
    }

    fn apply(&self, event: &QueueEvent) {
        let mut live = self.live();
        match event {
            QueueEvent::GameStarted { game, positions } => {
                live.current = Some(*game);
                live.game_done = 0;
                live.game_total = *positions;
                live.clock = Some(GameClock::start(Instant::now()));
            }
            QueueEvent::Position { done, .. } => live.game_done = *done,
            QueueEvent::GameFinished { summary, .. } => {
                if let Some(clock) = live.clock.take() {
                    live.pace
                        .add(summary.searched, clock.active_secs(Instant::now()));
                }
                live.current = None;
                live.game_done = 0;
            }
            QueueEvent::GameFailed { game, message } => {
                tracing::warn!(game = game.0, error = %message, "background analysis failed");
                live.current = None;
                live.game_done = 0;
                live.clock = None;
            }
        }
    }

    /// The worker: runs the queue, sleeps until something wakes it (an import, a resume), runs it
    /// again. Never returns. `emit` gets the status after every event.
    pub async fn queue_loop<P>(self: std::sync::Arc<Self>, emit: P)
    where
        P: Fn(QueueStatus) + Send + Sync,
    {
        let publish = || async {
            match self.queue_status().await {
                Ok(status) => emit(status),
                Err(e) => tracing::warn!(error = %e.message, "cannot read the queue status"),
            }
        };
        loop {
            if self.engine_start_error().await.is_some() {
                self.live().no_engine = true;
                publish().await;
                self.queue.wake.notified().await;
                continue;
            }
            self.live().no_engine = false;
            let options = match self.depth() {
                Ok(depth) => Options {
                    depth,
                    thresholds: Self::thresholds(),
                },
                Err(e) => {
                    tracing::warn!(error = %e.message, "cannot read the engine depth");
                    self.queue.wake.notified().await;
                    continue;
                }
            };
            // games that failed last time get one more try per run
            self.queue.claims.clear_failed();
            self.live().running = true;
            publish().await;
            let (tx, mut rx) = mpsc::unbounded_channel();
            let run = async {
                let on = move |e: &QueueEvent| {
                    // the receiver lives as long as this loop, so a failed send is not an error
                    let _ = tx.send(e.clone());
                };
                let control = Background {
                    state: &self,
                    depth: options.depth,
                };
                run_queue(
                    &self.engine,
                    &self.store,
                    &local(),
                    &options,
                    &control,
                    &self.queue.claims,
                    &on,
                )
                .await
            };
            let forward = async {
                let mut last = Instant::now();
                while let Some(event) = rx.recv().await {
                    self.apply(&event);
                    // one event per position is too many for the database and the window: a
                    // status line needs a new status about twice a second, and always on a game's
                    // start and end
                    let quiet = matches!(event, QueueEvent::Position { .. });
                    if quiet && last.elapsed() < Duration::from_millis(500) {
                        continue;
                    }
                    last = Instant::now();
                    publish().await;
                }
            };
            let (result, ()) = tokio::join!(run, forward);
            if let Err(e) = &result {
                tracing::warn!(error = %e, "the analysis queue stopped");
            }
            self.live().running = false;
            self.live().current = None;
            publish().await;
            if matches!(&result, Ok(summary) if summary.stopped) {
                // the depth in Settings changed: start again at once with the new one
                continue;
            }
            self.queue.wake.notified().await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn s10u_2_a_pause_does_not_count_as_working_time() {
        let t0 = Instant::now();
        let at = |s: u64| t0 + Duration::from_secs(s);
        let mut clock = GameClock::start(t0);
        // 10 s of work, a pause of 1 h, 5 s more
        clock.pause(at(10));
        clock.resume(at(3610));
        assert!((clock.active_secs(at(3615)) - 15.0).abs() < 1e-9);
        // two pauses add up; pausing twice in a row counts from the first
        clock.pause(at(3620));
        clock.pause(at(3700));
        clock.resume(at(3720));
        assert!((clock.active_secs(at(3730)) - 30.0).abs() < 1e-9);
    }

    #[test]
    fn s10u_2_a_pause_still_going_counts_up_to_now_and_never_goes_negative() {
        let t0 = Instant::now();
        let at = |s: u64| t0 + Duration::from_secs(s);
        let mut clock = GameClock::start(t0);
        clock.pause(at(4));
        assert!((clock.active_secs(at(100)) - 4.0).abs() < 1e-9);
        // resume without a pause, and a clock read before its own start
        let mut idle = GameClock::start(at(50));
        idle.resume(at(60));
        assert_eq!(idle.active_secs(at(10)), 0.0);
    }
}
