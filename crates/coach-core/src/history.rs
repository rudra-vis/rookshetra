//! When a search must see the moves before a position (Step 10am, B-124). An engine given one
//! position cannot know that it has been on the board before, so it cannot see a draw by
//! repetition coming.

use std::collections::HashMap;

use crate::error::EngineError;
use crate::model::{Analysis, Fen, Limits};
use crate::ports::Engine;

/// Every position from `start` on: `start`, then the one after each of `moves`. A start that is
/// no legal position, or a move that is not legal where it is played, is `BadFen`.
pub fn replay(start: &Fen, moves: &[String]) -> Result<Vec<Fen>, EngineError> {
    if !start.is_legal_position() {
        return Err(EngineError::BadFen(start.0.clone()));
    }
    let mut positions = vec![start.clone()];
    let mut at = start.clone();
    for m in moves {
        at = at
            .after_uci(m)
            .ok_or_else(|| EngineError::BadFen(format!("{} moves {m}", at.0)))?;
        positions.push(at.clone());
    }
    Ok(positions)
}

/// The index of the first position that has been on the board before. From there on a search
/// without the earlier moves can be wrong; before it, history changes nothing, because a third
/// occurrence needs two behind it.
pub fn first_repeat(positions: &[Fen]) -> Option<usize> {
    let mut seen: HashMap<String, usize> = HashMap::new();
    positions
        .iter()
        // `position` gives the index of the first item the closure accepts
        .position(|p| seen.insert(p.position_key(), 0).is_some())
}

/// True when the last position has now been on the board three times.
pub fn third_occurrence(positions: &[Fen]) -> bool {
    positions.last().is_some_and(|last| {
        let key = last.position_key();
        positions.iter().filter(|p| p.position_key() == key).count() >= 3
    })
}

/// Searches the last of `positions`, which `moves` lead to from the first one. The moves go to
/// the engine only once a position has repeated; until then it is the plain search of one
/// position, exactly as before.
pub async fn search<E: Engine>(
    engine: &E,
    positions: &[Fen],
    moves: &[String],
    limits: Limits,
) -> Result<Analysis, EngineError> {
    let (Some(start), Some(last)) = (positions.first(), positions.last()) else {
        return Err(EngineError::Failed("no position to search".into()));
    };
    if first_repeat(positions).is_some() {
        engine.analyse_after(start, moves, limits).await
    } else {
        engine.analyse(last, limits).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::START_FEN;

    fn shuffle(n: usize) -> (Vec<String>, Vec<Fen>) {
        let moves: Vec<String> = ["g1f3", "g8f6", "f3g1", "f6g8"]
            .iter()
            .cycle()
            .take(n)
            .map(|m| (*m).to_owned())
            .collect();
        let positions = replay(&Fen(START_FEN.into()), &moves).unwrap_or_default();
        (moves, positions)
    }

    #[test]
    fn s10am_4_the_first_repeat_is_the_second_time_a_position_is_seen() {
        assert_eq!(first_repeat(&shuffle(3).1), None);
        assert_eq!(first_repeat(&shuffle(4).1), Some(4));
        // the earliest one, not the latest
        assert_eq!(first_repeat(&shuffle(8).1), Some(4));
        assert_eq!(first_repeat(&[]), None);
    }

    #[test]
    fn s10am_3_the_third_occurrence_is_counted_on_the_last_position_only() {
        assert!(!third_occurrence(&shuffle(4).1));
        assert!(!third_occurrence(&shuffle(7).1));
        assert!(third_occurrence(&shuffle(8).1));
        assert!(!third_occurrence(&shuffle(9).1[..6]));
        assert!(!third_occurrence(&[]));
    }

    #[test]
    fn s10am_2_replay_refuses_a_bad_start_and_an_illegal_move() {
        let start = Fen(START_FEN.into());
        assert_eq!(shuffle(2).1.len(), 3);
        assert!(matches!(
            replay(&Fen("x".into()), &[]),
            Err(EngineError::BadFen(_))
        ));
        let bad = ["e2e4".to_owned(), "e2e4".to_owned()];
        assert!(matches!(replay(&start, &bad), Err(EngineError::BadFen(_))));
    }
}
