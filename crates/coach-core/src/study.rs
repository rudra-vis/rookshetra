//! Study games (Step 10w): any PGN file the user opens, kept apart from their own games.
//!
//! Core does no I/O and keeps no clock: the shell reads the file and passes `now`. A study game
//! is stored with `source = File` and `origin = Study`, so every about-you query (which filters
//! on `origin = own`) never sees it. One file may hold many games; a game that cannot be read is
//! reported by number and the others are still saved.

use crate::details::{Origin, read_details};
use crate::error::StoreError;
use crate::model::{SourceName, StoredGame, UserId};
use crate::pgn::{PgnSkip, parse_games, pgn_tag};
use crate::ports::Store;
use sha2::{Digest, Sha256};
use time::{Date, Month, OffsetDateTime, Time};

/// A file holds at most this many games ...
pub const MAX_GAMES: usize = 2_000;
/// ... and at most this many bytes.
pub const MAX_BYTES: usize = 5 * 1024 * 1024;

#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum ImportError {
    #[error("this file is too big ({0} bytes; the limit is 5 MB). Nothing was imported")]
    TooLarge(usize),
    #[error("this file has {0} games; the limit is 2,000. Nothing was imported")]
    TooMany(usize),
    #[error("no games found in this file")]
    NoGames,
    #[error("{0}")]
    Store(#[from] StoreError),
}

/// A game in the file that was not saved: its number (1 is the first) and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failed {
    pub game: usize,
    pub reason: String,
}

/// What an import did.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ImportReport {
    pub added: usize,
    pub already_there: usize,
    pub failed: Vec<Failed>,
}

impl ImportReport {
    /// "12 added, 3 already there, 1 could not be read (game 7: illegal move ...)".
    pub fn summary(&self) -> String {
        let mut text = format!("{} added", self.added);
        if self.already_there > 0 {
            text += &format!(", {} already there", self.already_there);
        }
        if !self.failed.is_empty() {
            let shown: Vec<String> = self
                .failed
                .iter()
                .take(3)
                .map(|f| format!("game {}: {}", f.game, f.reason))
                .collect();
            let more = self.failed.len().saturating_sub(3);
            let more = if more > 0 {
                format!("; and {more} more")
            } else {
                String::new()
            };
            let n = self.failed.len();
            text += &format!(", {n} could not be read ({}{more})", shown.join("; "));
        }
        text
    }
}

/// True for a PGN tag line such as `[White "Ann"]`. A line like `[%clk 0:02:59]`, which a wrapped
/// comment can start with, is movetext.
fn is_tag_line(line: &str) -> bool {
    let Some(inner) = line.trim().strip_prefix('[') else {
        return false;
    };
    let name: String = inner
        .chars()
        .take_while(char::is_ascii_alphanumeric)
        .collect();
    !name.is_empty() && inner[name.len()..].trim_start().starts_with('"')
}

/// A leading byte-order mark is not part of the first tag.
fn without_bom(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}

/// The text of each game in a PGN file, in order. A game starts at a tag line that comes after
/// the movetext of the one before.
pub fn split_games(text: &str) -> Vec<&str> {
    let text = without_bom(text);
    let mut games = Vec::new();
    let mut start = 0;
    let mut in_movetext = false;
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim();
        if is_tag_line(trimmed) {
            if in_movetext {
                games.push(&text[start..offset]);
                start = offset;
                in_movetext = false;
            }
        } else if !trimmed.is_empty() {
            in_movetext = true;
        }
        offset += line.len();
    }
    games.push(&text[start..]);
    games.retain(|g| !g.trim().is_empty());
    games
}

/// The id of a game in a file: 16 hex characters of a SHA-256 of its movetext and its White,
/// Black and Date tags, so the same game imported twice is recognised. Line wrapping does not
/// change it.
pub fn source_id(game_text: &str) -> String {
    let game_text = without_bom(game_text);
    let movetext: Vec<&str> = game_text
        .lines()
        .filter(|l| !is_tag_line(l))
        .flat_map(str::split_whitespace)
        .collect();
    let mut hash = Sha256::new();
    for tag in ["White", "Black", "Date"] {
        hash.update(pgn_tag(game_text, tag).unwrap_or("").as_bytes());
        hash.update([0]);
    }
    hash.update(movetext.join(" ").as_bytes());
    hash.finalize()
        .iter()
        .take(8)
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The time a game is stored at: the Date tag when complete, else the first day of the known
/// month or year, else `now`.
pub fn played_at(date_tag: Option<&str>, now: OffsetDateTime) -> OffsetDateTime {
    let Some(tag) = date_tag else {
        return now;
    };
    let mut parts = tag.trim().split('.');
    let Some(year) = parts.next().and_then(|y| y.parse::<i32>().ok()) else {
        return now;
    };
    let month = parts
        .next()
        .and_then(|m| m.parse::<u8>().ok())
        .and_then(|m| Month::try_from(m).ok());
    // a day only counts when the month is known
    let day = month.and_then(|_| parts.next().and_then(|d| d.parse::<u8>().ok()));
    let month = month.unwrap_or(Month::January);
    Date::from_calendar_date(year, month, day.unwrap_or(1))
        .or_else(|_| Date::from_calendar_date(year, month, 1))
        .map_or(now, |d| OffsetDateTime::new_utc(d, Time::MIDNIGHT))
}

/// How exactly a file gave the date of a game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DatePrecision {
    Day,
    Month,
    Year,
    /// No usable date: the game is stored at the import time.
    Unknown,
}

impl DatePrecision {
    pub fn as_str(self) -> &'static str {
        match self {
            DatePrecision::Day => "day",
            DatePrecision::Month => "month",
            DatePrecision::Year => "year",
            DatePrecision::Unknown => "unknown",
        }
    }
}

/// The precision of a PGN Date tag value ("1930.07.14", "1930.07.??", "1930.??.??").
pub fn date_precision(date_tag: Option<&str>) -> DatePrecision {
    let Some(tag) = date_tag else {
        return DatePrecision::Unknown;
    };
    let mut parts = tag.trim().split('.');
    let known = |p: Option<&str>| p.is_some_and(|p| p.parse::<u16>().is_ok());
    if !known(parts.next()) {
        return DatePrecision::Unknown;
    }
    match (known(parts.next()), known(parts.next())) {
        (true, true) => DatePrecision::Day,
        (true, false) => DatePrecision::Month,
        _ => DatePrecision::Year,
    }
}

/// Builds the stored form of one game from a file.
pub fn read_game(
    user: &UserId,
    game_text: &str,
    now: OffsetDateTime,
) -> Result<StoredGame, PgnSkip> {
    let game_text = without_bom(game_text);
    let game = parse_games(game_text)
        .into_iter()
        .next()
        .unwrap_or_else(|| Err(PgnSkip::Unreadable("no game in the text".into())))?;
    Ok(StoredGame {
        user: user.clone(),
        source: SourceName::File,
        source_id: source_id(game_text),
        pgn: game_text.trim().to_owned(),
        played_at: game
            .played_at
            .unwrap_or_else(|| played_at(pgn_tag(game_text, "Date"), now)),
        white: game.white,
        black: game.black,
        my_color: None,
        result: game.result,
        time_control: game.time_control,
        my_rating: None,
        opening_eco: crate::details::opening_code(game_text, &game.plies),
        details: read_details(
            SourceName::File,
            game_text,
            &game.plies,
            game.result,
            game.time_control,
            (game.white_elo, game.black_elo),
            Origin::Study,
        ),
        plies: game.plies,
    })
}

/// Imports a whole file. Nothing is saved when the file is too big or has too many games.
pub async fn import_pgn<T: Store>(
    store: &T,
    user: &UserId,
    text: &str,
    now: OffsetDateTime,
) -> Result<ImportReport, ImportError> {
    let text = without_bom(text);
    if text.len() > MAX_BYTES {
        return Err(ImportError::TooLarge(text.len()));
    }
    let games = split_games(text);
    if games.is_empty() {
        return Err(ImportError::NoGames);
    }
    if games.len() > MAX_GAMES {
        return Err(ImportError::TooMany(games.len()));
    }
    let mut report = ImportReport::default();
    for (i, game_text) in games.iter().enumerate() {
        match read_game(user, game_text, now) {
            Ok(game) => {
                if store.save_game(&game).await?.is_new {
                    report.added += 1;
                } else {
                    report.already_there += 1;
                }
            }
            Err(skip) => report.failed.push(Failed {
                game: i + 1,
                reason: skip.to_string(),
            }),
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::details::Origin;
    use crate::model::{Color, SourceName};
    use time::{Date, Month, Time};

    fn datetime(y: i32, m: u8, d: u8) -> OffsetDateTime {
        let date = Date::from_calendar_date(y, Month::try_from(m).unwrap(), d).unwrap();
        OffsetDateTime::new_utc(date, Time::MIDNIGHT)
    }

    const A: &str = include_str!("../tests/fixtures/lichess_1.pgn");
    const B: &str = include_str!("../tests/fixtures/chesscom_1.pgn");
    const C: &str = include_str!("../tests/fixtures/lichess_2.pgn");
    fn now() -> OffsetDateTime {
        datetime(2026, 11, 23)
    }

    fn user() -> UserId {
        UserId("local".into())
    }
    fn file(parts: &[&str]) -> String {
        parts.join("\n\n")
    }
    /// A real game with its tags removed, as a bare movetext file.
    fn without_tags(pgn: &str) -> String {
        pgn.lines()
            .filter(|l| !l.starts_with('['))
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn s10w_splits_a_file_into_its_games() {
        let text = file(&[A, B, C]);
        let games = split_games(&text);
        assert_eq!(games.len(), 3);
        assert!(
            games[0].contains("DrNykterstein")
                && games[1].contains("[Event")
                && games[2].contains("[Site")
        );
        assert_eq!(split_games("").len(), 0);
        assert_eq!(split_games("  \n\n").len(), 0);
        assert_eq!(split_games(A).len(), 1);
    }

    #[test]
    fn s10w_4_a_game_without_tags_is_still_a_game() {
        let bare = without_tags(A);
        assert_eq!(split_games(&bare).len(), 1);
        let game = read_game(&user(), &bare, now()).unwrap();
        assert_eq!(game.played_at, now(), "no date: the import time");
        assert_eq!(game.my_color, None);
        assert_eq!(game.source, SourceName::File);
        assert_eq!(game.details.origin, Origin::Study);
        assert_eq!(game.details.white_elo, None);
        assert!(!game.plies.is_empty());
    }

    #[test]
    fn s10w_4_played_at_follows_the_date_rule() {
        assert_eq!(played_at(Some("1930.07.14"), now()), datetime(1930, 7, 14));
        assert_eq!(played_at(Some("1930.07.??"), now()), datetime(1930, 7, 1));
        assert_eq!(played_at(Some("1930.??.??"), now()), datetime(1930, 1, 1));
        assert_eq!(played_at(Some("????.??.??"), now()), now());
        assert_eq!(played_at(Some("garbage"), now()), now());
        assert_eq!(played_at(None, now()), now());
    }

    #[test]
    fn s10w_3_a_comment_line_that_starts_with_a_bracket_does_not_split_a_game() {
        // a comment wrapped so that one line starts with "[%clk ...]" is movetext, not a new game
        let wrapped = A.replacen(" 2. c4", "\n[%clk 0:02:59] 2. c4", 1);
        assert_ne!(wrapped, A, "the fixture has a move 2");
        let text = file(&[&wrapped, B]);
        assert_eq!(split_games(&text).len(), 2);
        assert_eq!(
            source_id(&wrapped),
            source_id(A.replacen(" 2. c4", " [%clk 0:02:59] 2. c4", 1).as_str())
        );
    }

    #[test]
    fn s10w_3_a_byte_order_mark_does_not_change_the_game() {
        let with_bom = format!("\u{feff}{A}");
        assert_eq!(split_games(&with_bom).len(), 1);
        let game = read_game(&user(), &with_bom, now()).unwrap();
        let plain = read_game(&user(), A, now()).unwrap();
        assert_eq!(game.source_id, plain.source_id);
        assert_eq!(game.white, plain.white);
    }

    #[test]
    fn s10w_4_the_date_precision_says_how_much_the_file_knew() {
        assert_eq!(date_precision(Some("1930.07.14")), DatePrecision::Day);
        assert_eq!(date_precision(Some("1930.07.??")), DatePrecision::Month);
        assert_eq!(date_precision(Some("1930.??.??")), DatePrecision::Year);
        assert_eq!(date_precision(Some("1930.??.14")), DatePrecision::Year);
        assert_eq!(date_precision(Some("????.??.??")), DatePrecision::Unknown);
        assert_eq!(date_precision(Some("")), DatePrecision::Unknown);
        assert_eq!(date_precision(None), DatePrecision::Unknown);
    }

    #[test]
    fn s10w_2_the_id_is_16_hex_and_ignores_line_wrapping() {
        let id = source_id(A);
        assert_eq!(id.len(), 16);
        assert!(id.chars().all(|c| c.is_ascii_hexdigit()));
        assert_eq!(id, source_id(A));
        assert_ne!(id, source_id(B));
        let rewrapped = A.replace(" 2. ", "\n2. ");
        assert_eq!(id, source_id(&rewrapped));
    }

    #[test]
    fn s10w_study_game_is_graded_for_both_sides_so_no_my_color() {
        let game = read_game(&user(), A, now()).unwrap();
        assert_eq!(game.my_color, None::<Color>);
        assert_eq!(game.source_id, source_id(A));
        assert_eq!(game.played_at.date(), datetime(2026, 10, 14).date());
    }

    #[test]
    fn s10i_mutants_the_summary_says_only_what_happened() {
        let report = |added, already_there, failed: usize| ImportReport {
            added,
            already_there,
            failed: (1..=failed)
                .map(|game| Failed {
                    game,
                    reason: "bad".into(),
                })
                .collect(),
        };
        assert_eq!(report(2, 0, 0).summary(), "2 added");
        assert_eq!(report(2, 1, 0).summary(), "2 added, 1 already there");
        assert_eq!(
            report(0, 0, 1).summary(),
            "0 added, 1 could not be read (game 1: bad)"
        );
        // three failures are all shown and nothing is "more"
        assert_eq!(
            report(1, 0, 3).summary(),
            "1 added, 3 could not be read (game 1: bad; game 2: bad; game 3: bad)"
        );
        // a fourth is counted, not shown
        assert_eq!(
            report(1, 0, 4).summary(),
            "1 added, 4 could not be read (game 1: bad; game 2: bad; game 3: bad; and 1 more)"
        );
    }

    #[test]
    fn s10i_mutants_a_tag_line_needs_a_name_and_a_quoted_value() {
        assert!(is_tag_line("[White \"Ann\"]"));
        assert!(!is_tag_line("[\"quoted\"]"));
        assert!(!is_tag_line("[White Ann]"));
        assert!(!is_tag_line("[%clk 0:02:59]"));
        assert!(!is_tag_line("1. e4 e5"));
    }

    #[test]
    fn s10i_mutants_blank_lines_between_tags_do_not_split_a_game() {
        let one = "[White \"a\"]\n\n[Black \"b\"]\n\n1. e4 e5 *\n";
        assert_eq!(split_games(one).len(), 1);
        let two = format!("{one}\n[White \"c\"]\n[Black \"d\"]\n\n1. d4 d5 *\n");
        assert_eq!(split_games(&two).len(), 2);
    }

    #[test]
    fn s10i_mutants_the_id_ignores_other_tags_and_follows_the_moves() {
        let game = |event: &str, moves: &str| {
            format!(
                "[Event \"{event}\"]\n[White \"a\"]\n[Black \"b\"]\n[Date \"2026.01.01\"]\n\n{moves} *\n"
            )
        };
        assert_eq!(
            source_id(&game("x", "1. e4 e5")),
            source_id(&game("y", "1. e4 e5"))
        );
        assert_ne!(
            source_id(&game("x", "1. e4 e5")),
            source_id(&game("x", "1. d4 d5"))
        );
    }

    #[test]
    fn s10i_mutants_every_precision_has_its_text() {
        assert_eq!(DatePrecision::Day.as_str(), "day");
        assert_eq!(DatePrecision::Month.as_str(), "month");
        assert_eq!(DatePrecision::Year.as_str(), "year");
        assert_eq!(DatePrecision::Unknown.as_str(), "unknown");
    }
}
