//! The contract every `Tablebase` passes. The expected results are the answers of the Lichess
//! tablebase API (`tablebase.lichess.ovh/standard`), asked on 2026-11-26.

use crate::error::TablebaseError;
use crate::model::{Fen, TbResult};
use crate::ports::Tablebase;

/// Positions of four pieces or fewer and their results for the side to move.
pub const TABLEBASE_CASES: &[(&str, TbResult)] = &[
    ("4k3/8/8/8/8/8/8/3QK3 w - - 0 1", TbResult::Win),
    ("4k3/8/8/8/8/8/8/3QK3 b - - 0 1", TbResult::Loss),
    ("4k3/4b3/8/8/8/8/8/R3K3 w - - 0 1", TbResult::Draw),
    ("4k3/4n3/8/8/8/8/8/R3K3 w - - 0 1", TbResult::Draw),
    ("4k3/8/4P3/4K3/8/8/8/8 b - - 0 1", TbResult::Draw),
    ("4k3/8/4P3/4K3/8/8/8/8 w - - 0 1", TbResult::Draw),
    ("4k3/8/4K3/4P3/8/8/8/8 w - - 0 1", TbResult::Win),
    ("4k3/8/8/8/8/8/8/4K3 w - - 0 1", TbResult::Draw),
];

/// `tables` holds the files (or answers) for every position of `TABLEBASE_CASES`.
pub async fn tablebase_contract<T: Tablebase>(tables: &T) {
    for (fen, expected) in TABLEBASE_CASES {
        let found = tables.probe(&Fen((*fen).to_owned())).await;
        assert_eq!(found, Ok(Some(*expected)), "{fen}");
    }
    // too many pieces and castling rights are simply not covered
    for fen in [
        crate::model::START_FEN,
        "4k3/pppp4/8/8/8/8/PPPP4/4K3 w - - 0 1",
        "4k3/8/8/8/8/8/8/R3K3 w Q - 0 1",
    ] {
        let found = tables.probe(&Fen(fen.to_owned())).await;
        assert_eq!(found, Ok(None), "{fen}");
    }
    let illegal = Fen("8/8/8/8/8/8/8/8 w - - 0 1".to_owned());
    assert_eq!(
        tables.probe(&illegal).await,
        Err(TablebaseError::BadFen(illegal.0.clone()))
    );
}
