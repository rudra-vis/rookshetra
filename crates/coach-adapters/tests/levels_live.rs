//! Live proofs with the real Stockfish: Stockfish's own levels leave nothing behind on a pooled
//! engine (Step 10ac), and a human level plays a legal move from one real search (Step 10aj).
//! `make check-live` runs them.

// Integration tests may unwrap and expect: a panic is the failure report.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use coach_adapters::stockfish::{StockfishConfig, StockfishEngine};
use coach_core::human::{Profile, Tier};
use coach_core::levels::{SplitMix64, play_move_after};
use coach_core::model::{Fen, Limits, START_FEN, Strength};
use coach_core::ports::Engine;
use std::path::PathBuf;

/// Four four-ply openings, as UCI moves from the start.
const OPENINGS: [&str; 4] = [
    "e2e4 e7e5 g1f3 b8c6",
    "e2e4 c7c5 g1f3 d7d6",
    "d2d4 d7d5 c2c4 e7e6",
    "d2d4 g8f6 c2c4 g7g6",
];

fn real(pool: usize) -> StockfishEngine {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let path = std::env::var_os("COACH_STOCKFISH")
        .map_or_else(|| manifest.join("../../vendor/stockfish"), PathBuf::from);
    let mut cfg = StockfishConfig::new(path);
    cfg.pool_size = pool;
    StockfishEngine::new(cfg)
}

fn opening(moves: &str) -> Fen {
    let mut fen = Fen(START_FEN.to_owned());
    for m in moves.split_whitespace() {
        fen = fen.after_uci(m).expect("a legal opening move");
    }
    fen
}

/// An analysis right after an Elo search is as strong as one before it, on one pooled process
/// (the trap of Step 10ac: UCI options stay set on a reused engine).
#[tokio::test(flavor = "multi_thread")]
#[ignore = "live: needs the real Stockfish: run `make stockfish`, then `make check-live`"]
async fn s10ac_19_an_analysis_after_a_stockfish_level_search_equals_the_one_before() {
    // one process serves every search, so a leftover limit would show
    let engine = real(1);
    let full = Limits {
        depth: 12,
        multipv: 2,
        strength: Strength::Full,
        nodes: None,
    };
    let profile = Profile::default();
    let mut rng = SplitMix64::new(9);
    for moves in OPENINGS {
        let fen = opening(moves);
        let before = engine.analyse(&fen, full).await.expect("a search");
        let level_9 = play_move_after(
            &engine,
            std::slice::from_ref(&fen),
            &[],
            9,
            &profile,
            false,
            &mut rng,
        )
        .await
        .expect("a search");
        assert!(level_9.is_some());
        let after = engine.analyse(&fen, full).await.expect("a search");
        assert_eq!(
            before, after,
            "the analysis after a Stockfish level's search differs in {}",
            fen.0
        );
    }
}

/// A human level asks for every legal move under the node cap and plays one of them.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "live: needs the real Stockfish: run `make stockfish`, then `make check-live`"]
async fn s10aj_1_a_human_level_plays_a_legal_move_from_one_real_search() {
    let engine = real(2);
    let profile = Profile::default();
    for moves in OPENINGS {
        let fen = opening(moves);
        let lines = coach_core::human::search(&engine, std::slice::from_ref(&fen), &[])
            .await
            .expect("a search");
        assert_eq!(lines.len(), fen.legal_ucis().len(), "every legal move");
        for tier in Tier::ALL {
            let mut rng = SplitMix64::new(3);
            let pick =
                coach_core::human::pick_from(&fen, &lines, profile.tier(tier), true, &mut rng)
                    .expect("a move");
            assert!(fen.legal_ucis().contains(&pick.uci), "{}", pick.uci);
        }
    }
}
