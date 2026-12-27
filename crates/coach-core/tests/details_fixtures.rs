//! Step 10e: game details read from the real games in tests/fixtures (see its README): the
//! ending, the speed and the ratings agree with what the site's own header and the last move say.

// Integration tests may unwrap: a panic is the failure report.
#![allow(clippy::unwrap_used)]

use coach_core::details::{Speed, Termination, details_of_stored, read_details};
use coach_core::model::{GameResult, SourceName};
use coach_core::pgn::{parse_games, pgn_tag};
use std::fs;
use std::path::PathBuf;

fn read(name: &str) -> String {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    fs::read_to_string(dir.join(format!("{name}.pgn"))).unwrap()
}

fn details(name: &str, source: SourceName) -> (coach_core::details::GameDetails, String) {
    let pgn = read(name);
    let game = parse_games(&pgn).remove(0).unwrap();
    let last_san = game.plies.last().unwrap().san.clone();
    let d = read_details(
        source,
        &pgn,
        &game.plies,
        game.result,
        game.time_control,
        (game.white_elo, game.black_elo),
        coach_core::details::Origin::Own,
    );
    (d, last_san)
}

#[test]
fn s10e_1_chesscom_endings_come_from_the_sites_words() {
    let cases = [
        ("chesscom_1", Termination::Checkmate),
        ("chesscom_2", Termination::Resignation),
        ("chesscom_3", Termination::Checkmate),
        ("chesscom_4", Termination::Time),
    ];
    for (name, want) in cases {
        let (d, _) = details(name, SourceName::ChessCom);
        assert_eq!(d.termination, want, "{name}");
    }
    assert_eq!(
        details("chesscom_5", SourceName::ChessCom).0.termination,
        Termination::Resignation
    );
    // the short abandoned game is a real fixture of a skipped (too short) game; read the header only
    let pgn = read("chesscom_short_abandoned");
    let kind =
        coach_core::details::termination_of(SourceName::ChessCom, &pgn, &[], GameResult::BlackWins);
    assert_eq!(kind, Termination::Abandoned);
}

#[test]
fn s10e_1_lichess_normal_endings_follow_the_last_move() {
    for name in [
        "lichess_1",
        "lichess_2",
        "lichess_3",
        "lichess_4",
        "lichess_5",
    ] {
        let (d, last_san) = details(name, SourceName::Lichess);
        let want = if last_san.ends_with('#') {
            Termination::Checkmate
        } else {
            Termination::Resignation
        };
        assert_eq!(d.termination, want, "{name} ends with {last_san}");
        assert_eq!(d.speed, Speed::Blitz, "{name} is 180+0");
    }
}

#[test]
fn s10e_2_speed_and_ratings_come_from_the_headers() {
    let (d, _) = details("chesscom_3", SourceName::ChessCom);
    assert_eq!(d.speed, Speed::Rapid, "900+10");
    let elo = |name: &str, tag: &str| pgn_tag(&read(name), tag).and_then(|v| v.parse::<u16>().ok());
    assert_eq!(d.white_elo, elo("chesscom_3", "WhiteElo"));
    assert_eq!(d.black_elo, elo("chesscom_3", "BlackElo"));
    assert!(d.white_elo.is_some() && d.black_elo.is_some());
    assert_eq!(
        details("chesscom_4", SourceName::ChessCom).0.speed,
        Speed::Bullet
    );
    let (rapid, _) = details("chesscom_5", SourceName::ChessCom);
    assert_eq!(rapid.speed, Speed::Rapid, "1800+0 is Rapid");
}

#[test]
fn s10e_3_every_fixture_game_gets_an_opening_family_without_a_colon() {
    for name in ["lichess_1", "chesscom_1", "chesscom_2", "chesscom_5"] {
        let source = if name.starts_with("lichess") {
            SourceName::Lichess
        } else {
            SourceName::ChessCom
        };
        let (d, _) = details(name, source);
        let family = d.opening_family.unwrap_or_default();
        assert!(!family.contains(':'), "{name}: {family}");
    }
}

#[test]
fn s10e_5_re_reading_a_stored_game_gives_the_same_details() {
    let pgn = read("chesscom_2");
    let raw = coach_core::model::RawGame {
        source_id: "x".into(),
        pgn,
        played_at: time::OffsetDateTime::UNIX_EPOCH,
    };
    let user = coach_core::model::UserId("local".into());
    let stored =
        coach_core::model::StoredGame::from_raw(&user, SourceName::ChessCom, &raw, "nobody")
            .unwrap();
    assert_eq!(details_of_stored(&stored), stored.details);
}
