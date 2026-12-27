//! Step 10ac and 10aj: what a level asks the engine and plays, with a recording engine.

// Integration tests may unwrap and expect: a panic is the failure report.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use coach_core::error::EngineError;
use coach_core::human::{Profile, SEARCH_DEPTH, SEARCH_NODES};
use coach_core::levels::{BEST, EASY, SplitMix64, play_move_after};
use coach_core::model::{Analysis, Eval, Fen, Limits, START_FEN, Strength};
use coach_core::ports::Engine;

/// An engine that answers every search with the same lines and remembers what it was asked.
struct Recording {
    lines: Vec<coach_core::model::EngineLine>,
    asked: std::sync::Mutex<Vec<Limits>>,
}

impl Engine for Recording {
    async fn analyse(&self, _: &Fen, limits: Limits) -> Result<Analysis, EngineError> {
        self.asked.lock().unwrap().push(limits);
        Ok(Analysis {
            lines: self.lines.clone(),
        })
    }

    async fn analyse_after(
        &self,
        start: &Fen,
        moves: &[String],
        limits: Limits,
    ) -> Result<Analysis, EngineError> {
        let positions = coach_core::history::replay(start, moves)?;
        self.analyse(positions.last().unwrap_or(start), limits)
            .await
    }
}

fn engine_line(uci: &str, cp: i32) -> coach_core::model::EngineLine {
    coach_core::model::EngineLine {
        eval: Eval::Cp(cp),
        pv: vec![uci.to_owned(), "e7e5".to_owned()],
    }
}

async fn play(engine: &Recording, fen: &Fen, level: u8, rng: &mut SplitMix64) -> Option<String> {
    let profile = Profile::default();
    play_move_after(
        engine,
        std::slice::from_ref(fen),
        &[],
        level,
        &profile,
        false,
        rng,
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn s10aj_1_a_human_level_asks_for_every_legal_move_with_the_node_cap_and_plays_a_legal_one() {
    let start = Fen(START_FEN.to_owned());
    let lines: Vec<_> = start
        .legal_ucis()
        .iter()
        .map(|u| engine_line(u, if u == "e2e4" { 200 } else { -300 }))
        .collect();
    let engine = Recording {
        lines,
        asked: std::sync::Mutex::default(),
    };
    let mut rng = SplitMix64::new(1);
    for level in [EASY, BEST] {
        let played = play(&engine, &start, level, &mut rng).await.unwrap();
        assert!(start.legal_ucis().contains(&played), "{played}");
    }
    let asked = engine.asked.lock().unwrap();
    assert_eq!(asked.len(), 2);
    assert!(
        asked.iter().all(|l| *l
            == Limits {
                depth: SEARCH_DEPTH,
                multipv: 20,
                strength: Strength::Full,
                nodes: Some(SEARCH_NODES),
            }),
        "{asked:?}"
    );
}

#[tokio::test]
async fn s10aj_22_stockfishs_levels_get_their_elo_and_old_levels_play_nothing() {
    let start = Fen(START_FEN.to_owned());
    let engine = Recording {
        lines: vec![engine_line("d2d4", 30)],
        asked: std::sync::Mutex::default(),
    };
    let mut rng = SplitMix64::new(1);
    assert_eq!(
        play(&engine, &start, 10, &mut rng).await.as_deref(),
        Some("d2d4")
    );
    let first = engine.asked.lock().unwrap()[0];
    assert_eq!(
        first,
        Limits {
            depth: 12,
            multipv: 1,
            strength: Strength::Elo(1500),
            nodes: None,
        }
    );
    // an old level, a number that is no level, and a position with no move: nothing is asked
    assert_eq!(play(&engine, &start, 3, &mut rng).await, None);
    assert_eq!(play(&engine, &start, 20, &mut rng).await, None);
    let mated = Fen("rnb1kbnr/pppp1ppp/8/4p3/6Pq/5P2/PPPPP2P/RNBQKBNR w KQkq - 1 3".to_owned());
    assert_eq!(play(&engine, &mated, EASY, &mut rng).await, None);
    assert_eq!(play(&engine, &mated, 12, &mut rng).await, None);
    assert_eq!(engine.asked.lock().unwrap().len(), 1);
}
