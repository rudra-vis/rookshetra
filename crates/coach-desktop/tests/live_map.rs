//! Step 10d, live: how long one move map takes with the real Stockfish at depth 12 and 16 (one
//! engine thread, as the app runs it). Run by hand:
//!
//! ```text
//! COACH_STOCKFISH=vendor/stockfish cargo test -p coach-desktop --test live_map -- --ignored --nocapture
//! ```
// Integration tests may unwrap: a panic is the failure report.
#![allow(clippy::unwrap_used)]

use coach_api::Settings;
use coach_desktop::state::AppState;
use std::time::Instant;

const POSITIONS: &[(&str, &str)] = &[
    (
        "quiet middlegame",
        "r1bq1rk1/ppp2ppp/2np1n2/2b1p3/2B1P3/2NP1N2/PPP2PPP/R1BQ1RK1 w - - 0 7",
    ),
    (
        "open middlegame",
        "r1b1kb1r/1pqpnppp/p1n1p3/8/2BNP3/P1N5/1PP2PPP/R1BQK2R w KQkq - 1 8",
    ),
    (
        "queen endgame",
        "8/3q1kpp/1P2p3/4Q3/5P2/4B2P/2r3PK/8 b - - 0 43",
    ),
    (
        "rook ending, only move wins",
        "5rk1/5ppp/4p3/4N3/8/1Pn5/5PPP/2R3K1 b - - 1 28",
    ),
    (
        "the start position",
        "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
    ),
];

#[tokio::test(flavor = "multi_thread")]
#[ignore = "live: real Stockfish (COACH_STOCKFISH)"]
async fn s10d_16_seconds_per_position_at_depth_12_and_16() {
    for depth in [12u8, 16] {
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::open(dir.path().to_path_buf()).await.unwrap();
        state
            .save_settings(&Settings {
                lichess_username: "ann".into(),
                move_map_depth: depth.min(20),
                ..Settings::default()
            })
            .unwrap();
        let mut worst = 0.0f64;
        for (name, fen) in POSITIONS {
            let started = Instant::now();
            let view = state.move_map(fen, None).await.unwrap();
            let secs = started.elapsed().as_secs_f64();
            worst = worst.max(secs);
            let again = Instant::now();
            let cached = state.move_map(fen, None).await.unwrap();
            println!(
                "depth {depth}: {name}: {} moves in {secs:.2} s; again from the saved map in {:.3} s (cached {})",
                view.moves.len(),
                again.elapsed().as_secs_f64(),
                cached.cached
            );
            assert!(cached.cached);
        }
        println!("depth {depth}: slowest {worst:.2} s");
    }
}
