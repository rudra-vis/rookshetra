//! PGN text to `Game`: tags, moves, clocks and the position before every move.
//!
//! `pgn-reader` splits the text into tokens and does not check legality;
//! `shakmaty` replays each move, so every stored FEN is a legal position.

use std::ops::ControlFlow;

use pgn_reader::{RawComment, RawTag, Reader, SanPlus, Visitor};
use shakmaty::fen::Fen as ShakFen;
use shakmaty::uci::UciMove;
use shakmaty::{CastlingMode, Chess, EnPassantMode, Position};
use time::{Date, Month, OffsetDateTime, PrimitiveDateTime, Time};

use crate::model::{
    Color, Fen, Game, GameResult, Ply, RawGame, SourceName, SourceRef, StoredGame, TimeControl,
    UserId,
};

/// Games with fewer plies than this are not worth analysing.
pub const MIN_PLIES: usize = 10;

/// Why a game was not turned into a `Game`. Never a panic.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PgnSkip {
    #[error("variant {0:?} is not supported")]
    Variant(String),
    #[error("only {0} plies (need at least {MIN_PLIES})")]
    TooShort(usize),
    #[error("illegal or unreadable move {san:?} at ply {ply}")]
    IllegalMove { ply: usize, san: String },
    #[error("starting position is not a valid FEN: {0:?}")]
    BadFen(String),
    #[error("could not read the PGN: {0}")]
    Unreadable(String),
}

#[derive(Default)]
struct Tags {
    white: Option<String>,
    black: Option<String>,
    white_elo: Option<u16>,
    black_elo: Option<u16>,
    result: Option<String>,
    time_control: Option<String>,
    variant: Option<String>,
    start_fen: Option<String>,
    site: Option<String>,
    game_id: Option<String>,
    link: Option<String>,
    utc_date: Option<String>,
    utc_time: Option<String>,
}

struct Movetext {
    tags: Tags,
    pos: Chess,
    plies: Vec<Ply>,
    result: Option<GameResult>,
}

struct GameVisitor;

type Out = Result<Game, PgnSkip>;

fn fen_string(pos: &Chess) -> String {
    ShakFen::from_position(pos, EnPassantMode::Legal).to_string()
}

fn is_standard(variant: &str) -> bool {
    matches!(
        variant.trim().to_ascii_lowercase().as_str(),
        "" | "standard" | "chess" | "from position"
    )
}

impl Visitor for GameVisitor {
    type Tags = Tags;
    type Movetext = Movetext;
    type Output = Out;

    fn begin_tags(&mut self) -> ControlFlow<Out, Tags> {
        ControlFlow::Continue(Tags::default())
    }

    fn tag(&mut self, tags: &mut Tags, name: &[u8], value: RawTag<'_>) -> ControlFlow<Out> {
        let value = value.decode_utf8_lossy().into_owned();
        match name {
            b"White" => tags.white = Some(value),
            b"Black" => tags.black = Some(value),
            b"WhiteElo" => tags.white_elo = value.parse().ok(),
            b"BlackElo" => tags.black_elo = value.parse().ok(),
            b"Result" => tags.result = Some(value),
            b"TimeControl" => tags.time_control = Some(value),
            b"Variant" => tags.variant = Some(value),
            b"FEN" => tags.start_fen = Some(value),
            b"Site" => tags.site = Some(value),
            b"GameId" => tags.game_id = Some(value),
            b"Link" => tags.link = Some(value),
            b"UTCDate" => tags.utc_date = Some(value),
            b"UTCTime" => tags.utc_time = Some(value),
            _ => {}
        }
        ControlFlow::Continue(())
    }

    fn begin_movetext(&mut self, tags: Tags) -> ControlFlow<Out, Movetext> {
        if let Some(variant) = tags.variant.as_deref().filter(|v| !is_standard(v)) {
            return ControlFlow::Break(Err(PgnSkip::Variant(variant.to_owned())));
        }
        let pos = match tags.start_fen.as_deref() {
            None => Chess::default(),
            Some(text) => match start_position(text) {
                Some(pos) => pos,
                None => return ControlFlow::Break(Err(PgnSkip::BadFen(text.to_owned()))),
            },
        };
        ControlFlow::Continue(Movetext {
            tags,
            pos,
            plies: Vec::new(),
            result: None,
        })
    }

    fn san(&mut self, mt: &mut Movetext, san_plus: SanPlus) -> ControlFlow<Out> {
        let ply = mt.plies.len() + 1;
        // a closure that captures `ply`, so each failure path builds the same skip in one call
        let illegal = |san_plus: &SanPlus| {
            ControlFlow::Break(Err(PgnSkip::IllegalMove {
                ply,
                san: san_plus.to_string(),
            }))
        };
        let Ok(mv) = san_plus.san.to_move(&mt.pos) else {
            return illegal(&san_plus);
        };
        let fen_before = Fen(fen_string(&mt.pos));
        let uci = UciMove::from_move(mv, CastlingMode::Standard).to_string();
        mt.pos.play_unchecked(mv);
        mt.plies.push(Ply {
            san: san_plus.to_string(),
            uci,
            fen_before,
            clock_ms: None,
        });
        ControlFlow::Continue(())
    }

    fn comment(&mut self, mt: &mut Movetext, comment: RawComment<'_>) -> ControlFlow<Out> {
        if let (Some(ms), Some(last)) = (parse_clock(comment.as_bytes()), mt.plies.last_mut()) {
            last.clock_ms = Some(ms);
        }
        ControlFlow::Continue(())
    }

    fn outcome(&mut self, mt: &mut Movetext, outcome: pgn_reader::Outcome) -> ControlFlow<Out> {
        mt.result = Some(GameResult::from_pgn(&outcome.to_string()));
        ControlFlow::Continue(())
    }

    fn end_game(&mut self, mt: Movetext) -> Out {
        if mt.plies.len() < MIN_PLIES {
            return Err(PgnSkip::TooShort(mt.plies.len()));
        }
        let tags = &mt.tags;
        let result = mt
            .result
            .or_else(|| tags.result.as_deref().map(GameResult::from_pgn))
            .unwrap_or(GameResult::Unfinished);
        Ok(Game {
            source: source_ref(tags),
            white: tags.white.clone().unwrap_or_else(|| "?".into()),
            black: tags.black.clone().unwrap_or_else(|| "?".into()),
            white_elo: tags.white_elo,
            black_elo: tags.black_elo,
            result,
            time_control: tags
                .time_control
                .as_deref()
                .map_or(TimeControl::Unknown, TimeControl::from_pgn),
            played_at: played_at(tags),
            plies: mt.plies,
            final_fen: Fen(fen_string(&mt.pos)),
        })
    }
}

fn start_position(text: &str) -> Option<Chess> {
    let fen: ShakFen = text.parse().ok()?;
    fen.into_position(CastlingMode::Standard).ok()
}

/// Reads `[%clk H:MM:SS]` or `[%clk H:MM:SS.t]` out of a comment, in milliseconds.
fn parse_clock(comment: &[u8]) -> Option<u32> {
    // `text`, `rest` and `value` all borrow from `comment`, so nothing is copied and none can outlive it
    let text = std::str::from_utf8(comment).ok()?;
    let rest = &text[text.find("[%clk")? + "[%clk".len()..];
    let value = rest[..rest.find(']')?].trim();
    let mut parts = value.split(':');
    let hours: u32 = parts.next()?.parse().ok()?;
    let minutes: u32 = parts.next()?.parse().ok()?;
    let seconds = parts.next()?;
    if parts.next().is_some() || minutes > 59 || !seconds.starts_with(|c: char| c.is_ascii_digit())
    {
        return None;
    }
    let (whole, frac) = seconds.split_once('.').unwrap_or((seconds, ""));
    let whole: u32 = whole.parse().ok()?;
    if whole > 59 {
        return None;
    }
    // digits after the dot are tenths, hundredths or thousandths of a second
    let frac_ms = match frac.len() {
        0 => 0,
        1..=3 => frac.parse::<u32>().ok()? * 10u32.pow(3 - frac.len() as u32),
        _ => return None,
    };
    hours
        .checked_mul(3_600_000)?
        .checked_add(minutes * 60_000)?
        .checked_add(whole.checked_mul(1000)?)?
        .checked_add(frac_ms)
}

fn source_ref(tags: &Tags) -> Option<SourceRef> {
    if let Some(id) = &tags.game_id {
        return Some(SourceRef {
            source: SourceName::Lichess,
            id: id.clone(),
        });
    }
    // the id is the last path segment, without any ?query or #fragment
    let last = |url: &str| {
        let path = url.split(['?', '#']).next()?;
        path.rsplit('/')
            .next()
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    if let Some(link) = tags.link.as_deref().filter(|l| l.contains("chess.com")) {
        return last(link).map(|id| SourceRef {
            source: SourceName::ChessCom,
            id,
        });
    }
    let site = tags.site.as_deref()?;
    if site.contains("lichess.org") {
        return last(site).map(|id| SourceRef {
            source: SourceName::Lichess,
            id,
        });
    }
    None
}

fn played_at(tags: &Tags) -> Option<OffsetDateTime> {
    utc_datetime(tags.utc_date.as_deref()?, tags.utc_time.as_deref()?)
}

/// Builds a UTC time from PGN-style `YYYY.MM.DD` and `HH:MM:SS`.
pub fn utc_datetime(date: &str, time: &str) -> Option<OffsetDateTime> {
    // `split('.')` is a lazy iterator; `?` on `next()` stops at the first missing part
    let mut d = date.split('.');
    let year = d.next()?.parse().ok()?;
    let month = Month::try_from(d.next()?.parse::<u8>().ok()?).ok()?;
    let day = d.next()?.parse().ok()?;
    let mut t = time.split(':');
    let time = Time::from_hms(
        t.next()?.parse().ok()?,
        t.next()?.parse().ok()?,
        t.next()?.parse().ok()?,
    )
    .ok()?;
    let date = Date::from_calendar_date(year, month, day).ok()?;
    Some(PrimitiveDateTime::new(date, time).assume_utc())
}

/// The value of tag `name` in the header of one PGN game, for example `pgn_tag(text, "Site")`.
/// Only the tag lines before the first move are looked at.
pub fn pgn_tag<'a>(pgn: &'a str, name: &str) -> Option<&'a str> {
    for line in pgn.lines() {
        let line = line.trim();
        let Some(inner) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) else {
            if line.is_empty() {
                continue;
            }
            break; // movetext started
        };
        let Some((key, rest)) = inner.split_once(' ') else {
            continue; // a tag line without a value: ignore it, keep looking
        };
        if key == name {
            return rest.trim().strip_prefix('"')?.strip_suffix('"');
        }
    }
    None
}

impl StoredGame {
    /// Builds the stored form of a downloaded game. `username` is the user's name on the site;
    /// it decides `my_color` and `my_rating` (case-insensitive, White wins a tie).
    pub fn from_raw(
        user: &UserId,
        source: SourceName,
        raw: &RawGame,
        username: &str,
    ) -> Result<StoredGame, PgnSkip> {
        let game = parse_games(&raw.pgn)
            .into_iter()
            .next()
            .unwrap_or_else(|| Err(PgnSkip::Unreadable("no game in the PGN".into())))?;
        let my_color = if game.white.eq_ignore_ascii_case(username) {
            Some(Color::White)
        } else if game.black.eq_ignore_ascii_case(username) {
            Some(Color::Black)
        } else {
            None
        };
        let my_rating = match my_color {
            Some(Color::White) => game.white_elo,
            Some(Color::Black) => game.black_elo,
            None => None,
        };
        Ok(StoredGame {
            user: user.clone(),
            source,
            source_id: raw.source_id.clone(),
            pgn: raw.pgn.clone(),
            played_at: raw.played_at,
            white: game.white,
            black: game.black,
            my_color,
            result: game.result,
            time_control: game.time_control,
            my_rating,
            opening_eco: crate::details::opening_code(&raw.pgn, &game.plies),
            details: crate::details::read_details(
                source,
                &raw.pgn,
                &game.plies,
                game.result,
                game.time_control,
                (game.white_elo, game.black_elo),
                crate::details::Origin::Own,
            ),
            plies: game.plies,
        })
    }
}

/// Parses every game in `text`. One entry per game, in order: a `Game` or the reason it was skipped.
pub fn parse_games(text: &str) -> Vec<Result<Game, PgnSkip>> {
    let mut reader = Reader::new(text.as_bytes());
    let mut visitor = GameVisitor;
    let mut out = Vec::new();
    loop {
        match reader.read_game(&mut visitor) {
            Ok(Some(game)) => out.push(game),
            Ok(None) => break,
            Err(e) => {
                out.push(Err(PgnSkip::Unreadable(e.to_string())));
                break;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{GameResult, SourceName};
    use time::OffsetDateTime;

    /// Ten plies, so it passes the length check.
    const TEN_PLIES: &str = "1. e4 e5 2. Nf3 Nc6 3. Bb5 a6 4. Ba4 Nf6 5. O-O Be7";

    fn one(tags: &str, moves: &str) -> Result<Game, PgnSkip> {
        parse_games(&format!("{tags}\n{moves}\n\n")).remove(0)
    }

    #[test]
    fn s2_pgn_tag_reads_header_values_only() {
        let pgn = "[Site \"https://lichess.org/AbCd1234\"]\n[White \"Ann\"]\n\n1. e4 e5 {[Black \"x\"]} *\n";
        assert_eq!(pgn_tag(pgn, "Site"), Some("https://lichess.org/AbCd1234"));
        assert_eq!(pgn_tag(pgn, "White"), Some("Ann"));
        assert_eq!(pgn_tag(pgn, "Black"), None);
        assert_eq!(pgn_tag("", "Site"), None);
        assert_eq!(pgn_tag("[Site broken]\n", "Site"), None);
        assert_eq!(
            pgn_tag("[Event]\n[Site \"x\"]\n", "Site"),
            Some("x"),
            "a bad line before it is skipped"
        );
        assert_eq!(pgn_tag("\n\n[Event \"x\"]\n", "Event"), Some("x"));
    }

    #[test]
    fn s2_utc_datetime_builds_or_refuses() {
        let t = utc_datetime("2026.01.02", "03:04:05").unwrap();
        assert_eq!(t.unix_timestamp(), 1_767_323_045);
        assert_eq!(utc_datetime("2026.13.02", "03:04:05"), None);
        assert_eq!(utc_datetime("2026.01.02", "25:04:05"), None);
        assert_eq!(utc_datetime("2026.01", "03:04:05"), None);
        assert_eq!(utc_datetime("2026.01.02", "03:04"), None);
    }

    #[test]
    fn s1_7_every_tag_we_read_lands_in_its_field() {
        let tags = "[White \"Ann\"]\n[Black \"Bob\"]\n[WhiteElo \"1500\"]\n[BlackElo \"1600\"]\n[Result \"0-1\"]\n[TimeControl \"300+3\"]\n[UTCDate \"2026.01.02\"]\n[UTCTime \"03:04:05\"]\n";
        let game = one(tags, TEN_PLIES).unwrap();
        assert_eq!((game.white.as_str(), game.black.as_str()), ("Ann", "Bob"));
        assert_eq!((game.white_elo, game.black_elo), (Some(1500), Some(1600)));
        // no result token in the movetext, so the Result tag decides
        assert_eq!(game.result, GameResult::BlackWins);
        assert_eq!(
            game.played_at.map(|t| t.unix_timestamp()),
            Some(1_767_323_045)
        );
    }

    #[test]
    fn s1_7_movetext_result_token_wins_over_the_tag() {
        let game = one("[Result \"0-1\"]\n", &format!("{TEN_PLIES} 1/2-1/2")).unwrap();
        assert_eq!(game.result, GameResult::Draw);
        let game = one("", TEN_PLIES).unwrap();
        assert_eq!(game.result, GameResult::Unfinished);
        assert_eq!((game.white.as_str(), game.black.as_str()), ("?", "?"));
    }

    #[test]
    fn s1_7_source_comes_from_game_id_link_or_site() {
        let by_id = one("[GameId \"abc12345\"]\n[Site \"somewhere\"]\n", TEN_PLIES).unwrap();
        let id = by_id.source.unwrap();
        assert_eq!(
            (id.source, id.id.as_str()),
            (SourceName::Lichess, "abc12345")
        );

        let by_link = one(
            "[Link \"https://www.chess.com/game/live/777\"]\n",
            TEN_PLIES,
        )
        .unwrap();
        let link = by_link.source.unwrap();
        assert_eq!(
            (link.source, link.id.as_str()),
            (SourceName::ChessCom, "777")
        );

        let by_site = one("[Site \"https://lichess.org/AbCdEfGh\"]\n", TEN_PLIES).unwrap();
        let site = by_site.source.unwrap();
        assert_eq!(
            (site.source, site.id.as_str()),
            (SourceName::Lichess, "AbCdEfGh")
        );

        let q = one(
            "[Link \"https://www.chess.com/game/live/123?tab=analysis#x\"]\n",
            TEN_PLIES,
        )
        .unwrap();
        assert_eq!(q.source.unwrap().id, "123");
        assert_eq!(one("[Site \"my club\"]\n", TEN_PLIES).unwrap().source, None);
        assert_eq!(
            one("[Link \"https://example.com/x\"]\n", TEN_PLIES)
                .unwrap()
                .source,
            None
        );
        assert_eq!(
            one("[Link \"https://www.chess.com/\"]\n", TEN_PLIES)
                .unwrap()
                .source,
            None
        );
    }

    #[test]
    fn s1_11_the_length_limit_is_ten_plies_exactly() {
        let nine = "1. e4 e5 2. Nf3 Nc6 3. Bb5 a6 4. Ba4 Nf6 5. O-O";
        assert_eq!(one("", nine), Err(PgnSkip::TooShort(9)));
        assert_eq!(one("", TEN_PLIES).unwrap().plies.len(), 10);
    }

    #[test]
    fn s1_5_clock_formats() {
        let clk = |s: &str| parse_clock(format!("{{ [%clk {s}] }}").as_bytes());
        assert_eq!(clk("0:03:00"), Some(180_000));
        assert_eq!(clk("0:09:43.2"), Some(583_200));
        assert_eq!(clk("0:00:00.05"), Some(50));
        assert_eq!(clk("0:00:00.125"), Some(125));
        assert_eq!(clk("1:00:00"), Some(3_600_000));
        assert_eq!(clk("2:30:15.5"), Some(2 * 3_600_000 + 30 * 60_000 + 15_500));
        assert_eq!(clk("0:59:59.9"), Some(3_599_900));
    }

    #[test]
    fn s1_5_bad_clocks_are_ignored_not_guessed() {
        let clk = |s: &str| parse_clock(format!("[%clk {s}]").as_bytes());
        assert_eq!(clk("0:60:00"), None);
        assert_eq!(clk("0:75:00"), None);
        assert_eq!(clk("0:01:02:03"), None);
        assert_eq!(clk("0:01"), None);
        assert_eq!(clk("0:01:02.12345"), None);
        assert_eq!(clk("x:01:02"), None);
        assert_eq!(parse_clock(b"just a comment"), None);
        assert_eq!(parse_clock(b"[%clk 0:01:02"), None);
        assert_eq!(parse_clock(&[0xff, 0xfe]), None);
        assert_eq!(clk("0:00:75"), None);
        assert_eq!(clk("0:01:99.9"), None);
        assert_eq!(clk("0:00:+5"), None);
        assert_eq!(clk("4294967295:00:00"), None); // overflows u32 milliseconds
    }

    #[test]
    fn clock_on_the_wrong_ply_is_not_invented() {
        // a comment before any move has no ply to attach to
        let game = one("", &format!("{{ [%clk 0:03:00] }} {TEN_PLIES}")).unwrap();
        assert!(game.plies.iter().all(|p| p.clock_ms.is_none()));
    }

    fn raw(tags: &str) -> RawGame {
        RawGame {
            source_id: "abc".into(),
            pgn: format!("{tags}\n{TEN_PLIES} 0-1\n"),
            played_at: OffsetDateTime::from_unix_timestamp(1_700_000_000).unwrap(),
        }
    }

    const TAGS: &str = "[White \"Ann\"]\n[Black \"Bob\"]\n[WhiteElo \"1500\"]\n[BlackElo \"1600\"]\n[Result \"0-1\"]\n[TimeControl \"180+2\"]\n[ECO \"C60\"]\n";

    #[test]
    fn s3_16_from_raw_fills_every_column() {
        let user = UserId("local".into());
        let g = StoredGame::from_raw(&user, SourceName::Lichess, &raw(TAGS), "ann").unwrap();
        assert_eq!(g.user, user);
        assert_eq!(
            (g.source, g.source_id.as_str()),
            (SourceName::Lichess, "abc")
        );
        assert_eq!((g.white.as_str(), g.black.as_str()), ("Ann", "Bob"));
        assert_eq!(g.my_color, Some(Color::White), "name match ignores case");
        assert_eq!(g.my_rating, Some(1500));
        assert_eq!(g.result, GameResult::BlackWins);
        assert_eq!(
            g.time_control,
            TimeControl::Clock {
                base_secs: 180,
                increment_secs: 2
            }
        );
        // Step 10bk: the book's code for these moves (the closed Ruy Lopez), not the site's C60
        assert_eq!(g.opening_eco.as_deref(), Some("C84"));
        assert_eq!(g.plies.len(), 10);
        assert_eq!(g.played_at.unix_timestamp(), 1_700_000_000);
        assert!(g.pgn.contains("[White \"Ann\"]"));
    }

    #[test]
    fn s3_16_from_raw_finds_black_and_unknown_players() {
        let user = UserId("u".into());
        let b = StoredGame::from_raw(&user, SourceName::ChessCom, &raw(TAGS), "BOB").unwrap();
        assert_eq!((b.my_color, b.my_rating), (Some(Color::Black), Some(1600)));
        let x = StoredGame::from_raw(&user, SourceName::ChessCom, &raw(TAGS), "carol").unwrap();
        assert_eq!((x.my_color, x.my_rating), (None, None));
        let no_eco = raw("[White \"Ann\"]\n[Black \"Bob\"]\n");
        let n = StoredGame::from_raw(&user, SourceName::Lichess, &no_eco, "ann").unwrap();
        // no ECO tag, and the book still knows the line
        assert_eq!(n.opening_eco.as_deref(), Some("C84"));
        // a player who is both sides (playing yourself) is White
        let same = raw("[White \"Ann\"]\n[Black \"ann\"]\n");
        let w = StoredGame::from_raw(&user, SourceName::Lichess, &same, "ANN").unwrap();
        assert_eq!(w.my_color, Some(Color::White));
    }

    #[test]
    fn s3_16_from_raw_reports_games_it_cannot_store() {
        let user = UserId("u".into());
        let short = RawGame {
            pgn: "[White \"a\"]\n[Black \"b\"]\n\n1. e4 e5 *\n".into(),
            ..raw("")
        };
        assert!(matches!(
            StoredGame::from_raw(&user, SourceName::Lichess, &short, "a"),
            Err(PgnSkip::TooShort(2))
        ));
        let empty = RawGame {
            pgn: String::new(),
            ..raw("")
        };
        assert!(matches!(
            StoredGame::from_raw(&user, SourceName::Lichess, &empty, "a"),
            Err(PgnSkip::Unreadable(_))
        ));
    }

    #[test]
    fn s3_16_time_control_text_round_trips() {
        for tc in [
            TimeControl::Clock {
                base_secs: 600,
                increment_secs: 0,
            },
            TimeControl::Clock {
                base_secs: 180,
                increment_secs: 2,
            },
            TimeControl::Correspondence {
                secs_per_move: 86_400,
            },
            TimeControl::Unknown,
        ] {
            assert_eq!(TimeControl::from_pgn(&tc.as_pgn()), tc);
        }
        assert_eq!(TimeControl::Unknown.as_pgn(), "-");
        assert_eq!(
            TimeControl::Correspondence { secs_per_move: 5 }.as_pgn(),
            "1/5"
        );
    }
}
