//! Step 1 fixtures: real games fetched from Lichess and Chess.com (see tests/fixtures/README.md).

// Integration tests may unwrap: a panic is the failure report.
#![allow(clippy::unwrap_used)]

use coach_core::model::{Color, GameResult, START_FEN, SourceName, TimeControl};
use coach_core::pgn::{PgnSkip, parse_games};
use std::fs;
use std::path::PathBuf;

fn fixture_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn read(name: &str) -> String {
    fs::read_to_string(fixture_dir().join(format!("{name}.pgn")))
        .unwrap_or_else(|e| panic!("{name}: {e}"))
}

const PARSEABLE: &[&str] = &[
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

fn parse_one(name: &str) -> Result<coach_core::model::Game, PgnSkip> {
    let mut games = parse_games(&read(name));
    assert_eq!(games.len(), 1, "{name} holds exactly one game");
    games.remove(0)
}

#[test]
fn s1_7_all_parseable_fixtures_parse() {
    for name in PARSEABLE {
        let game = parse_one(name).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(game.plies.len() >= 10, "{name}");
        assert_ne!(game.result, GameResult::Unfinished, "{name}");
    }
}

#[test]
fn s1_4_every_ply_has_san_uci_and_fen_before() {
    for name in PARSEABLE {
        let game = parse_one(name).unwrap();
        for (i, ply) in game.plies.iter().enumerate() {
            assert!(!ply.san.is_empty(), "{name} ply {i}");
            assert!(
                (4..=5).contains(&ply.uci.len()),
                "{name} ply {i}: {}",
                ply.uci
            );
            assert!(
                ply.fen_before.looks_valid(),
                "{name} ply {i}: {}",
                ply.fen_before.0
            );
        }
        // the side to move alternates, starting with White
        for (i, ply) in game.plies.iter().enumerate() {
            let expected = if i % 2 == 0 { "w" } else { "b" };
            assert_eq!(
                ply.fen_before.0.split(' ').nth(1),
                Some(expected),
                "{name} ply {i}"
            );
            assert_eq!(
                game.mover_of(i),
                Some(if i % 2 == 0 {
                    Color::White
                } else {
                    Color::Black
                })
            );
        }
    }
}

#[test]
fn s1_8_first_ply_starts_from_the_start_position() {
    for name in PARSEABLE {
        let game = parse_one(name).unwrap();
        assert_eq!(game.plies[0].fen_before.0, START_FEN, "{name}");
    }
}

/// Fields of a FEN to compare: Lichess `lastFen` never has a real fullmove number.
fn comparable(fen: &str, fields: usize) -> String {
    fen.split_whitespace()
        .take(fields)
        .collect::<Vec<_>>()
        .join(" ")
}

#[test]
fn s1_9_final_fen_equals_the_sites_own_position() {
    let table = fs::read_to_string(fixture_dir().join("expected_final_fen.tsv")).unwrap();
    let mut checked = 0;
    for line in table.lines() {
        let (name, site_fen) = line.split_once('\t').unwrap();
        let Ok(game) = parse_one(name) else { continue }; // skipped fixtures have no final FEN
        let fields = if name.starts_with("lichess") { 5 } else { 6 };
        assert_eq!(
            comparable(&game.final_fen.0, fields),
            comparable(site_fen, fields),
            "{name}"
        );
        checked += 1;
    }
    assert_eq!(checked, PARSEABLE.len());
}

#[test]
fn s1_10_hand_checked_final_position_of_lichess_1() {
    // Read by hand from the moves "45. Bxb3 Bf5 46. Qxd6 1-0": White has Kb4 Bb3 Qd6 and pawns c4 d5;
    // Black has Kh6 Bf5 and pawns b6 g6 h7. White just moved, so Black is to move after ply 91.
    let game = parse_one("lichess_1").unwrap();
    assert_eq!(
        game.final_fen.0,
        "8/7p/1p1Q2pk/3P1b2/1KP5/1B6/8/8 b - - 0 46"
    );
    assert_eq!(game.plies.last().map(|p| p.san.as_str()), Some("Qxd6"));
    assert_eq!(game.plies.len(), 91);
}

#[test]
fn s1_5_clock_times_are_parsed_from_both_sites() {
    let li = parse_one("lichess_1").unwrap();
    assert_eq!(li.plies[0].clock_ms, Some(180_000)); // { [%clk 0:03:00] }
    assert_eq!(li.plies[2].clock_ms, Some(178_000)); // 2. c4 { [%clk 0:02:58] }
    let cc = parse_one("chesscom_1").unwrap();
    assert!(cc.plies.iter().all(|p| p.clock_ms.is_some()));
    assert!(
        cc.plies.iter().any(|p| p.clock_ms.unwrap_or(0) % 1000 != 0),
        "tenths of a second are kept"
    );
}

#[test]
fn game_metadata_is_read_from_tags() {
    let li = parse_one("lichess_1").unwrap();
    assert_eq!(li.white, "DrNykterstein");
    assert_eq!(li.white_elo, Some(3177));
    assert_eq!(li.result, GameResult::WhiteWins);
    assert_eq!(
        li.time_control,
        TimeControl::Clock {
            base_secs: 180,
            increment_secs: 0
        }
    );
    let source = li.source.unwrap();
    assert_eq!(
        (source.source, source.id.as_str()),
        (SourceName::Lichess, "rkGame01")
    );
    assert!(li.played_at.is_some());

    let cc = parse_one("chesscom_1").unwrap();
    assert_eq!(cc.source.unwrap().source, SourceName::ChessCom);
    assert_eq!(
        cc.time_control,
        TimeControl::Clock {
            base_secs: 600,
            increment_secs: 0
        }
    );
}

#[test]
fn s1_11_variant_game_is_skipped_with_its_name() {
    match parse_one("lichess_chess960") {
        Err(PgnSkip::Variant(name)) => assert_eq!(name, "Chess960"),
        other => panic!("expected a variant skip, got {other:?}"),
    }
}

#[test]
fn s1_11_short_abandoned_game_is_skipped_as_too_short() {
    assert_eq!(
        parse_one("chesscom_short_abandoned"),
        Err(PgnSkip::TooShort(4))
    );
}

#[test]
fn s1_11_illegal_move_is_a_typed_skip_and_the_next_game_still_parses() {
    let bad = "[Event \"x\"]\n\n1. e4 e5 2. Ke4 Nc6 3. Nf3 Nf6 4. d4 d5 5. c4 c5 *\n\n";
    let text = format!("{bad}{}", read("chesscom_2"));
    let games = parse_games(&text);
    assert_eq!(games.len(), 2);
    assert!(matches!(&games[0], Err(PgnSkip::IllegalMove { ply: 3, san }) if san == "Ke4"));
    assert!(games[1].is_ok());
}

#[test]
fn s1_11_bad_start_fen_is_a_typed_skip() {
    let text = "[FEN \"not a fen\"]\n[SetUp \"1\"]\n\n1. e4 e5 *\n\n";
    assert!(matches!(&parse_games(text)[0], Err(PgnSkip::BadFen(f)) if f == "not a fen"));
}

#[test]
fn from_position_games_start_at_their_fen() {
    let fen = "4k3/8/8/8/8/8/4P3/4K3 w - - 0 1";
    let text = format!(
        "[Variant \"From Position\"]\n[FEN \"{fen}\"]\n\n1. e4 Kd7 2. e5 Ke7 3. Kd2 Kd7 4. Kd3 Ke7 5. Kd4 Kd7 6. e6+ Ke7 *\n\n"
    );
    let game = parse_games(&text).remove(0).unwrap();
    assert_eq!(game.plies[0].fen_before.0, fen);
    assert_eq!(game.result, GameResult::Unfinished);
}

#[test]
fn empty_and_garbage_input_gives_no_games_and_no_panic() {
    assert!(parse_games("").is_empty());
    let _ = parse_games("this is not a pgn at all \u{0}\u{ffff}");
}
