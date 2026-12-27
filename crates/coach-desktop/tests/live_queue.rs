//! Step 10b, live: the background queue on a copy of the real database with the real Stockfish.
//! Run by hand (it takes minutes):
//!
//! ```text
//! COACH_TIMED_DIR=target/real-db-10b COACH_STOCKFISH=vendor/stockfish \
//!   cargo test -p coach-desktop --test live_queue -- --ignored --nocapture
//! ```
//!
//! It runs the same worker the app runs, until every game of the copy is at analysis version 2,
//! and prints the seconds per game and the projection for all games. Never point it at the real
//! data folder: it writes to the database.
// Integration tests may unwrap: a panic is the failure report.
#![allow(clippy::unwrap_used)]

use coach_api::screens::QueueState;
use coach_desktop::state::AppState;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[tokio::test(flavor = "multi_thread")]
#[ignore = "live: real Stockfish and a copy of the real database (COACH_TIMED_DIR)"]
async fn s10b_17_timed_run_on_a_copy_of_the_real_database() {
    let dir =
        PathBuf::from(std::env::var("COACH_TIMED_DIR").expect("set COACH_TIMED_DIR to the copy"));
    let state = Arc::new(AppState::open(dir.clone()).await.unwrap());
    let before = state.queue_status().await.unwrap();
    let depth = state.get_settings().unwrap().engine_depth;
    println!(
        "depth {depth}; {} of {} games at version 2 before",
        before.done, before.total
    );
    let started = Instant::now();
    let worker = tokio::spawn(Arc::clone(&state).queue_loop(|_| {}));
    let mut last = before.done;
    loop {
        let s = state.queue_status().await.unwrap();
        if s.done != last {
            last = s.done;
            println!(
                "{:>5.0}s  {} of {}  {}",
                started.elapsed().as_secs_f64(),
                s.done,
                s.total,
                s.time_left.clone().unwrap_or_default()
            );
        }
        if s.done == s.total && s.state == QueueState::Idle {
            break;
        }
        assert!(
            started.elapsed() < Duration::from_secs(3 * 3600),
            "the run took over 3 hours"
        );
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    worker.abort();
    let secs = started.elapsed().as_secs_f64();
    let games = f64::from(before.total - before.done);
    println!(
        "{games} games in {secs:.0} s: {:.1} s per game",
        secs / games
    );
}
