use coach_core::model::Fen; use shakmaty::{CastlingMode, Chess, Move, Position, uci::UciMove};
pub fn position(fen: &Fen) -> Option<Chess> { fen.0.parse::<shakmaty::fen::Fen>().ok()?.into_position(CastlingMode::Standard).ok() }
pub fn find_move(pos: &Chess, uci: &str) -> Option<Move> { uci.parse::<UciMove>().ok()?.to_move(pos).ok() }
pub fn play_uci(pos: &Chess, uci: &str) -> Option<Chess> { let m = find_move(pos, uci)?; pos.clone().play(m).ok() }
