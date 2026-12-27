//! Step 6, real engine: the extra gate on the 200 Lichess puzzles. A random legal move that is
//! not the solution must be rejected unless its eval is within the margin. `make check-live`
//! runs it; it needs `make stockfish`.

// Integration tests may unwrap: a panic is the failure report.
#![allow(clippy::unwrap_used)]

use coach_adapters::stockfish::{StockfishConfig, StockfishEngine, pool_size_for_this_machine};
use coach_core::model::*;
use coach_core::ports::Engine;
use coach_core::puzzles::{Options, Verdict, check_move};
use coach_core::winchance::win_chance;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[tokio::test]
#[ignore = "live: needs the real Stockfish: run `make stockfish`, then `make check-live`"]
async fn s6_5_live_random_wrong_moves_are_rejected_unless_within_the_margin() {
    let text = std::fs::read_to_string(
        root().join("crates/coach-core/tests/fixtures/lichess_puzzles.tsv"),
    )
    .unwrap();
    let mut sf = StockfishConfig::new(root().join("vendor/stockfish"));
    sf.pool_size = pool_size_for_this_machine();
    let engine = StockfishEngine::new(sf);
    let options = Options {
        depth: 8,
        min_gap: 15.0,
        margin: 3.0,
    };
    let (mut rejected, mut accepted, mut total) = (0u32, 0u32, 0u32);
    let mut seed = 11u64;
    for (i, line) in text.lines().skip(1).enumerate() {
        let cols: Vec<&str> = line.split('\t').collect();
        let moves: Vec<&str> = cols[2].split(' ').collect();
        let fen = Fen(cols[1].into()).after_uci(moves[0]).unwrap();
        let solution = moves[1];
        // the solution's own score from our side, as the puzzle's best score
        let after_solution = fen.after_uci(solution).unwrap();
        let best_eval = engine
            .analyse(
                &after_solution,
                Limits {
                    depth: 8,
                    multipv: 1,
                    strength: Strength::Full,
                    nodes: None,
                },
            )
            .await
            .unwrap()
            .lines[0]
            .eval
            .flip();
        let puzzle = NewPuzzle {
            kind: coach_core::model::PuzzleKind::Mistake,
            game: GameId(1),
            ply: 0,
            fen: fen.clone(),
            best_uci: solution.into(),
            line: moves[1..].iter().map(|m| (*m).to_owned()).collect(),
            best_eval,
        }
        .with_id(PuzzleId(i as i64 + 1));
        let others: Vec<String> = fen
            .legal_ucis()
            .into_iter()
            .filter(|m| m != solution)
            .collect();
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        let mv = &others[(seed >> 33) as usize % others.len()];
        let verdict = check_move(&engine, &puzzle, mv, &options).await.unwrap();
        // an independent look at the same move
        let eval_after = engine
            .analyse(
                &fen.after_uci(mv).unwrap(),
                Limits {
                    depth: 8,
                    multipv: 1,
                    strength: Strength::Full,
                    nodes: None,
                },
            )
            .await
            .unwrap()
            .lines[0]
            .eval
            .flip();
        let drop = win_chance(best_eval) - win_chance(eval_after);
        // two searches of one position can differ by a point or so; only clear cases are checked
        if drop > options.margin + 1.5 {
            assert!(
                matches!(verdict, Verdict::Wrong { .. }),
                "{}: {mv} loses {drop:.1} points but got {verdict:?}",
                cols[0]
            );
        }
        if drop < options.margin - 1.5 {
            assert!(
                matches!(verdict, Verdict::Acceptable { .. }),
                "{}: {mv} loses {drop:.1} points but got {verdict:?}",
                cols[0]
            );
        }
        total += 1;
        if verdict.solved() {
            accepted += 1;
        } else {
            rejected += 1;
        }
    }
    assert_eq!(total, 200);
    // puzzles are tactics: nearly every random move spoils the position
    assert!(rejected >= 180, "rejected {rejected}, accepted {accepted}");
}
