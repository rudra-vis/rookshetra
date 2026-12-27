use crate::error::EngineError;
use crate::model::*;
use crate::ports::Engine;

/// `scripted` is a position the engine under test can analyse and the
/// number of lines it must return for `multipv = 2` (1 or 2).
pub async fn engine_contract<E: Engine>(engine: &E, scripted: &Fen, lines_available: usize) {
    let one = engine
        .analyse(
            scripted,
            Limits {
                depth: 8,
                multipv: 1,
                strength: Strength::Full,
                nodes: None,
            },
        )
        .await
        .expect("analyse");
    assert_eq!(one.lines.len(), 1, "multipv 1 returns exactly one line");
    assert!(!one.lines[0].pv.is_empty(), "a line has at least one move");

    let two = engine
        .analyse(
            scripted,
            Limits {
                depth: 8,
                multipv: 2,
                strength: Strength::Full,
                nodes: None,
            },
        )
        .await
        .expect("analyse");
    assert_eq!(
        two.lines.len(),
        lines_available.min(2),
        "never more lines than multipv"
    );
    // A real engine searches a little differently with MultiPV 2, so its score and the tail of
    // its line may differ from MultiPV 1; the best move may not, and the lines come best first.
    assert_eq!(
        two.lines[0].pv[0], one.lines[0].pv[0],
        "best move is the same for any multipv"
    );
    assert!(
        two.lines.windows(2).all(|w| w[0].eval >= w[1].eval),
        "lines come best first"
    );

    // Step 10ac: a search at a limited strength must not leave the next full one weakened (the real
    // engine is a pool of reused processes, and a process keeps the options it was last given)
    engine
        .analyse(
            scripted,
            Limits {
                depth: 8,
                multipv: 1,
                strength: Strength::elo(1320),
                nodes: None,
            },
        )
        .await
        .expect("an Elo-limited search is answered");
    let after = engine
        .analyse(
            scripted,
            Limits {
                depth: 8,
                multipv: 1,
                strength: Strength::Full,
                nodes: None,
            },
        )
        .await
        .expect("analyse");
    assert_eq!(
        after.lines[0].pv[0], one.lines[0].pv[0],
        "a full-strength search after an Elo search is as strong as before it"
    );

    // Step 10am: a search told the moves answers for the position they lead to
    let limits = Limits {
        depth: 8,
        multipv: 1,
        strength: Strength::Full,
        nodes: None,
    };
    let told = engine
        .analyse_after(scripted, &[], limits)
        .await
        .expect("a search with no moves is answered");
    assert_eq!(
        told.lines[0].pv[0], one.lines[0].pv[0],
        "no moves is the same search as the position alone"
    );
    let illegal = engine
        .analyse_after(scripted, &["a1a1".to_owned()], limits)
        .await;
    assert!(
        matches!(illegal, Err(EngineError::BadFen(_))),
        "an illegal move in the history is a typed error, got {illegal:?}"
    );

    let err = engine
        .analyse(
            &Fen("not a fen".into()),
            Limits {
                depth: 8,
                multipv: 1,
                strength: Strength::Full,
                nodes: None,
            },
        )
        .await;
    assert_eq!(
        err.err(),
        Some(EngineError::BadFen("not a fen".into())),
        "bad FEN is a typed error"
    );
}
