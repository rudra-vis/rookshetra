//! `coach parse <file.pgn>`: one line per game, and why each skipped game was skipped.

use coach_core::model::{Game, SourceName};
use coach_core::pgn::{PgnSkip, parse_games};
use std::io::Write as _;
use std::path::Path;
use std::process::ExitCode;

fn elo(value: Option<u16>) -> String {
    value.map_or_else(|| "?".to_owned(), |e| e.to_string())
}

/// The one-line summary of a parsed game.
pub fn game_line(index: usize, game: &Game) -> String {
    let site = match &game.source {
        Some(s) if s.source == SourceName::Lichess => format!("lichess:{}", s.id),
        Some(s) => format!("chesscom:{}", s.id),
        None => "unknown-source".to_owned(),
    };
    format!(
        "#{index} {site}  {} ({}) vs {} ({})  {}  {} plies  {}",
        game.white,
        elo(game.white_elo),
        game.black,
        elo(game.black_elo),
        game.result.as_pgn(),
        game.plies.len(),
        game.time_control.as_pgn(),
    )
}

pub fn skip_line(index: usize, skip: &PgnSkip) -> String {
    format!("#{index} skipped: {skip}")
}

/// All output lines for a PGN text, plus how many games were parsed and skipped.
pub fn summarise(text: &str) -> (Vec<String>, usize, usize) {
    let (mut parsed, mut skipped) = (0, 0);
    let mut lines = Vec::new();
    for (i, result) in parse_games(text).iter().enumerate() {
        match result {
            Ok(game) => {
                parsed += 1;
                lines.push(game_line(i + 1, game));
            }
            Err(skip) => {
                skipped += 1;
                lines.push(skip_line(i + 1, skip));
            }
        }
    }
    (lines, parsed, skipped)
}

pub fn run(path: &Path) -> ExitCode {
    // lossy: a stray non-UTF-8 byte in a player name must not hide the whole file
    let text = match std::fs::read(path) {
        Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
        Err(e) => {
            eprintln!(
                "cannot read {}: {e}. Check the path, or pass a PGN file.",
                path.display()
            );
            return ExitCode::FAILURE;
        }
    };
    let (lines, parsed, skipped) = summarise(&text);
    let mut out = std::io::stdout().lock();
    for line in &lines {
        // a closed pipe (for example `| head`) is not an error worth reporting
        if writeln!(out, "{line}").is_err() {
            return ExitCode::SUCCESS;
        }
    }
    if lines.is_empty() {
        eprintln!("no games found in {}", path.display());
        return ExitCode::FAILURE;
    }
    let _ = writeln!(out, "{parsed} parsed, {skipped} skipped");
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    const GAME: &str = "[White \"Ann\"]\n[Black \"Bob\"]\n[WhiteElo \"1500\"]\n[Result \"1-0\"]\n[TimeControl \"180+2\"]\n[Site \"https://lichess.org/AbCd1234\"]\n\n1. e4 e5 2. Nf3 Nc6 3. Bb5 a6 4. Ba4 Nf6 5. O-O Be7 1-0\n\n";

    #[test]
    fn s1_16_summary_line_has_players_result_plies_and_clock() {
        let (lines, parsed, skipped) = summarise(GAME);
        assert_eq!((parsed, skipped), (1, 0));
        assert_eq!(
            lines,
            vec!["#1 lichess:AbCd1234  Ann (1500) vs Bob (?)  1-0  10 plies  180+2"]
        );
    }

    #[test]
    fn s1_16_skipped_games_say_why() {
        let text = format!(
            "{GAME}[Variant \"Crazyhouse\"]\n\n1. e4 e5 *\n\n[Event \"x\"]\n\n1. e4 e5 *\n\n"
        );
        let (lines, parsed, skipped) = summarise(&text);
        assert_eq!((parsed, skipped), (1, 2));
        assert_eq!(
            lines[1],
            "#2 skipped: variant \"Crazyhouse\" is not supported"
        );
        assert_eq!(lines[2], "#3 skipped: only 2 plies (need at least 10)");
    }

    #[test]
    fn other_sources_and_clocks_are_shown() {
        let text = "[Link \"https://www.chess.com/game/live/42\"]\n[TimeControl \"1/86400\"]\n\n1. e4 e5 2. Nf3 Nc6 3. Bb5 a6 4. Ba4 Nf6 5. O-O Be7 *\n\n[TimeControl \"-\"]\n\n1. d4 d5 2. c4 e6 3. Nc3 Nf6 4. Bg5 Be7 5. e3 O-O *\n\n";
        let (lines, ..) = summarise(text);
        assert!(lines[0].starts_with("#1 chesscom:42  ? (?) vs ? (?)  *  10 plies  1/86400"));
        assert!(lines[1].starts_with("#2 unknown-source") && lines[1].ends_with("10 plies  -"));
    }
}
