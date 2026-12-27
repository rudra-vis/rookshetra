//! Property tests for the PGN parser (S1-14, S1-15).

// Integration tests may unwrap: a panic is the failure report.
#![allow(clippy::unwrap_used)]

use coach_core::model::START_FEN;
use coach_core::pgn::parse_games;
use proptest::prelude::*;
use shakmaty::fen::Fen;
use shakmaty::uci::UciMove;
use shakmaty::{Chess, EnPassantMode, Position};
use std::fs;
use std::path::PathBuf;

fn fixture(name: &str) -> String {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    fs::read_to_string(dir.join(format!("{name}.pgn"))).unwrap_or_default()
}

const NAMES: &[&str] = &[
    "lichess_1",
    "lichess_2",
    "lichess_3",
    "lichess_4",
    "lichess_5",
    "chesscom_1",
    "chesscom_2",
    "chesscom_3",
    "chesscom_4",
    "chesscom_5",
];

/// Plays random legal moves and writes them as a PGN movetext.
fn random_game_pgn(choices: &[usize]) -> String {
    let mut pos = Chess::default();
    let mut text = String::from("[Event \"prop\"]\n\n");
    for (i, pick) in choices.iter().enumerate() {
        let moves = pos.legal_moves();
        if moves.is_empty() {
            break;
        }
        let mv = moves[pick % moves.len()];
        if i % 2 == 0 {
            text.push_str(&format!("{}. ", i / 2 + 1));
        }
        text.push_str(
            &shakmaty::san::SanPlus::from_move_and_play_unchecked(&mut pos, mv).to_string(),
        );
        text.push(' ');
    }
    text.push_str("*\n\n");
    text
}

proptest! {
    /// S1-14: replaying the parsed UCI moves from the start reproduces every stored FEN.
    #[test]
    fn s1_14_replaying_uci_reproduces_every_fen(choices in prop::collection::vec(0usize..200, 10..120)) {
        let text = random_game_pgn(&choices);
        let games = parse_games(&text);
        prop_assert_eq!(games.len(), 1);
        // random games can end early (mate/stalemate) and be too short; those are typed skips
        if let Ok(game) = &games[0] {
            let mut pos = Chess::default();
            for ply in &game.plies {
                let fen = Fen::from_position(&pos, EnPassantMode::Legal).to_string();
                prop_assert_eq!(&ply.fen_before.0, &fen);
                let uci: UciMove = ply.uci.parse().unwrap();
                let mv = uci.to_move(&pos).unwrap();
                pos.play_unchecked(mv);
            }
            let end = Fen::from_position(&pos, EnPassantMode::Legal).to_string();
            prop_assert_eq!(&game.final_fen.0, &end);
            prop_assert_eq!(&game.plies[0].fen_before.0, START_FEN);
        }
    }

    /// S1-15: random text never panics.
    #[test]
    fn s1_15_random_text_never_panics(text in ".{0,400}") {
        let _ = parse_games(&text);
    }

    /// S1-15: any prefix of a real PGN never panics.
    #[test]
    fn s1_15_truncated_pgn_never_panics(which in 0usize..NAMES.len(), cut in 0.0f64..1.0) {
        let text = fixture(NAMES[which]);
        prop_assume!(!text.is_empty());
        let mut end = ((text.len() as f64) * cut) as usize;
        while !text.is_char_boundary(end) { end -= 1; }
        let _ = parse_games(&text[..end]);
    }

    /// S1-15: random bytes that look a bit like PGN never panic.
    #[test]
    fn s1_15_pgn_shaped_noise_never_panics(text in "[\\[\\]\\{\\}\\(\\)\"%a-hKQRBNOx1-8=+#\\-\\. \\n]{0,300}") {
        let _ = parse_games(&text);
    }
}
