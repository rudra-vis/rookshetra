//! Conversions both SQL stores share: the text forms of enums, the two eval columns, review
//! keys and dates. Times are unix seconds and review dates are `YYYY-MM-DD` text, so SQL ordering
//! is time ordering in either database.

use coach_core::assist::{AssistLevel, Helper};
use coach_core::details::GameDetails;
use coach_core::endgames::Attempt;
use coach_core::error::StoreError;
use coach_core::grades::Grade;
use coach_core::levels::Outcome;
use coach_core::model::*;
use coach_core::movefacts::{MistakeReason, MoveFacts, MoveKinds, Phase, Piece};
use time::{Date, Month, OffsetDateTime};

pub(crate) fn backend(context: &str, e: impl std::fmt::Display) -> StoreError {
    StoreError::Backend(format!("{context}: {e}"))
}

pub(crate) fn source_text(source: SourceName) -> &'static str {
    match source {
        SourceName::Lichess => "lichess",
        SourceName::ChessCom => "chesscom",
        SourceName::File => "file",
        SourceName::Engine => "engine",
    }
}

pub(crate) fn source_from(text: &str) -> Result<SourceName, StoreError> {
    match text {
        "lichess" => Ok(SourceName::Lichess),
        "chesscom" => Ok(SourceName::ChessCom),
        "file" => Ok(SourceName::File),
        "engine" => Ok(SourceName::Engine),
        other => Err(StoreError::Backend(format!(
            "unknown source {other:?} in the database"
        ))),
    }
}

pub(crate) fn label_text(label: MoveLabel) -> &'static str {
    match label {
        MoveLabel::Inaccuracy => "inaccuracy",
        MoveLabel::Mistake => "mistake",
        MoveLabel::Blunder => "blunder",
    }
}

pub(crate) fn label_from(text: &str) -> Result<MoveLabel, StoreError> {
    match text {
        "inaccuracy" => Ok(MoveLabel::Inaccuracy),
        "mistake" => Ok(MoveLabel::Mistake),
        "blunder" => Ok(MoveLabel::Blunder),
        other => Err(StoreError::Backend(format!(
            "unknown label {other:?} in the database"
        ))),
    }
}

pub(crate) fn grade_text(grade: Grade) -> &'static str {
    match grade {
        Grade::Brilliant => "brilliant",
        Grade::Great => "great",
        Grade::Best => "best",
        Grade::Excellent => "excellent",
        Grade::Good => "good",
        Grade::Book => "book",
        Grade::Inaccuracy => "inaccuracy",
        Grade::Mistake => "mistake",
        Grade::Miss => "miss",
        Grade::Blunder => "blunder",
    }
}

pub(crate) fn grade_from(text: &str) -> Result<Grade, StoreError> {
    match text {
        "brilliant" => Ok(Grade::Brilliant),
        "great" => Ok(Grade::Great),
        "best" => Ok(Grade::Best),
        "excellent" => Ok(Grade::Excellent),
        "good" => Ok(Grade::Good),
        "book" => Ok(Grade::Book),
        "inaccuracy" => Ok(Grade::Inaccuracy),
        "mistake" => Ok(Grade::Mistake),
        "miss" => Ok(Grade::Miss),
        "blunder" => Ok(Grade::Blunder),
        other => Err(StoreError::Backend(format!(
            "unknown grade {other:?} in the database"
        ))),
    }
}

/// The two columns an eval is stored in: a centipawn score or a mate score, never both.
pub(crate) fn eval_columns(eval: Eval) -> (Option<i64>, Option<i64>) {
    match eval {
        Eval::Cp(cp) => (Some(i64::from(cp)), None),
        Eval::Mate(m) => (None, Some(i64::from(m))),
    }
}

pub(crate) fn eval_from(cp: Option<i64>, mate: Option<i64>) -> Option<Eval> {
    match (cp, mate) {
        (Some(cp), None) => i32::try_from(cp).map(Eval::Cp).ok(),
        (None, Some(m)) => i8::try_from(m).map(Eval::Mate).ok(),
        _ => None,
    }
}

/// One row of `move_facts`, as the database holds it.
pub(crate) struct FactCols {
    pub ply: i64,
    pub piece: String,
    pub kinds: i64,
    pub phase: String,
    pub clock_share: Option<f64>,
    pub gap: Option<f64>,
    pub difficulty: i64,
    pub only_move: bool,
    pub reason: Option<String>,
    pub turning_point: bool,
    pub themes: i64,
}

pub(crate) fn fact_from(c: FactCols) -> Result<MoveFacts, StoreError> {
    let bad = |what: &str, value: &dyn std::fmt::Display| {
        StoreError::Backend(format!("unknown {what} {value} in the move facts"))
    };
    Ok(MoveFacts {
        ply: count(c.ply, "fact ply")?,
        piece: Piece::from_name(&c.piece).ok_or_else(|| bad("piece", &c.piece))?,
        kinds: u8::try_from(c.kinds)
            .ok()
            .and_then(MoveKinds::from_bits)
            .ok_or_else(|| bad("kinds", &c.kinds))?,
        phase: Phase::from_name(&c.phase).ok_or_else(|| bad("phase", &c.phase))?,
        clock_share: c.clock_share,
        gap: c.gap,
        difficulty: u8::try_from(c.difficulty).map_err(|_| bad("difficulty", &c.difficulty))?,
        only_move: c.only_move,
        reason: c
            .reason
            .map(|r| MistakeReason::from_name(&r).ok_or_else(|| bad("reason", &r)))
            .transpose()?,
        turning_point: c.turning_point,
        themes: u8::try_from(c.themes).map_err(|_| bad("themes", &c.themes))?,
    })
}

/// `"<game id>:<ply>"`, the `item_id` of a review.
pub(crate) fn review_key(game: GameId, ply: u32) -> String {
    format!("{}:{}", game.0, ply)
}

/// One logged puzzle answer: the review key (`game:ply`) and the quality it was scheduled with.
pub(crate) fn answer_from(key: &str, quality: i64) -> Result<(GameId, u32, u8), StoreError> {
    let bad = || {
        StoreError::Backend(format!(
            "a puzzle answer has a bad key or quality: {key}, {quality}"
        ))
    };
    let (game, ply) = key.split_once(':').ok_or_else(bad)?;
    Ok((
        GameId(game.parse().map_err(|_| bad())?),
        ply.parse().map_err(|_| bad())?,
        u8::try_from(quality).map_err(|_| bad())?,
    ))
}

/// One row of `puzzle_tries`: the review key, the day, the time (or none) and how it went.
pub(crate) fn try_from_row(
    key: &str,
    day: &str,
    at: Option<i64>,
    solved: bool,
    misses: Option<i64>,
    practice: bool,
) -> Result<PuzzleTry, StoreError> {
    let (game, ply, misses) = answer_from(key, misses.unwrap_or(0))
        .map(|(game, ply, n)| (game, ply, misses.map(|_| u32::from(n))))?;
    Ok(PuzzleTry {
        game,
        ply,
        day: date_from(day)?,
        at: at.map(time_from).transpose()?,
        solved,
        misses,
        practice,
    })
}

/// One row of `endgame_attempts`.
pub(crate) fn attempt_from(
    game: i64,
    ply: i64,
    result: String,
    moves: String,
    played_at: i64,
) -> Result<Attempt, StoreError> {
    Ok(Attempt {
        game: GameId(game),
        ply: count(ply, "ply")?,
        result: Outcome::from_text(&result)
            .ok_or_else(|| StoreError::Backend(format!("bad drill result {result:?}")))?,
        moves: moves.split_whitespace().map(str::to_owned).collect(),
        played_at: time_from(played_at)?,
    })
}

pub(crate) fn count(value: i64, what: &str) -> Result<u32, StoreError> {
    u32::try_from(value).map_err(|e| backend(&format!("bad {what} in the database"), e))
}

pub(crate) fn color_text(color: Color) -> &'static str {
    match color {
        Color::White => "white",
        Color::Black => "black",
    }
}

pub(crate) fn color_from(text: &str) -> Result<Color, StoreError> {
    match text {
        "white" => Ok(Color::White),
        "black" => Ok(Color::Black),
        other => Err(StoreError::Backend(format!(
            "unknown colour {other:?} in the database"
        ))),
    }
}

pub(crate) fn time_from(secs: i64) -> Result<OffsetDateTime, StoreError> {
    OffsetDateTime::from_unix_timestamp(secs)
        .map_err(|e| backend(&format!("bad time {secs} in the database"), e))
}

/// `2026-11-06`: sorts like the date does.
pub(crate) fn date_text(date: Date) -> String {
    format!(
        "{:04}-{:02}-{:02}",
        date.year(),
        u8::from(date.month()),
        date.day()
    )
}

pub(crate) fn date_from(text: &str) -> Result<Date, StoreError> {
    let bad = || StoreError::Backend(format!("bad date {text:?} in the database"));
    let mut parts = text.split('-');
    let year: i32 = parts.next().and_then(|p| p.parse().ok()).ok_or_else(bad)?;
    let month: u8 = parts.next().and_then(|p| p.parse().ok()).ok_or_else(bad)?;
    let day: u8 = parts.next().and_then(|p| p.parse().ok()).ok_or_else(bad)?;
    let month = Month::try_from(month).map_err(|_| bad())?;
    let date = Date::from_calendar_date(year, month, day).map_err(|_| bad())?;
    // only the zero-padded form sorts like the date does, so anything else is damage
    if date_text(date) == text {
        Ok(date)
    } else {
        Err(bad())
    }
}

/// The detail columns of a `games` row as the database holds them. `termination` is `None` until
/// the backfill has read the game; such a row loads with the default (unknown) details.
pub(crate) struct DetailCols {
    pub white_elo: Option<i64>,
    pub black_elo: Option<i64>,
    pub termination: Option<String>,
    pub speed: Option<String>,
    pub opening_family: Option<String>,
    pub origin: String,
}

fn elo_from(value: Option<i64>) -> Result<Option<u16>, StoreError> {
    value
        .map(|r| u16::try_from(r).map_err(|e| backend("bad rating in the database", e)))
        .transpose()
}

pub(crate) fn details_from(cols: DetailCols) -> Result<GameDetails, StoreError> {
    use coach_core::details::{Origin, Speed, Termination};
    Ok(GameDetails {
        white_elo: elo_from(cols.white_elo)?,
        black_elo: elo_from(cols.black_elo)?,
        termination: cols
            .termination
            .as_deref()
            .map_or(Termination::Unknown, Termination::from_text),
        speed: cols
            .speed
            .as_deref()
            .map_or(Speed::Unknown, Speed::from_text),
        opening_family: cols.opening_family,
        origin: Origin::from_text(&cols.origin).ok_or_else(|| {
            StoreError::Backend(format!("unknown origin {:?} in the database", cols.origin))
        })?,
    })
}

/// The card-stats columns as the database holds them (Step 10g): counts are ten numbers in
/// `Grade::ALL` order, written as comma text.
pub(crate) struct StatsCols {
    pub rules_version: i64,
    pub white_accuracy: Option<f64>,
    pub black_accuracy: Option<f64>,
    pub white_counts: String,
    pub black_counts: String,
    /// The "has a" masks (Step 10ab).
    pub white_has: i64,
    pub black_has: i64,
}

pub(crate) fn counts_text(counts: &[u32; 10]) -> String {
    counts
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

pub(crate) fn counts_from(text: &str) -> Result<[u32; 10], StoreError> {
    let bad = || StoreError::Backend(format!("bad grade counts {text:?} in the database"));
    // `collect` into a `Result<Vec<_>, _>` stops at the first bad number and returns its error
    let parts: Vec<u32> = text
        .split(',')
        .map(|p| p.parse().map_err(|_| bad()))
        .collect::<Result<_, _>>()?;
    parts.try_into().map_err(|_| bad())
}

pub(crate) fn stats_from(cols: StatsCols) -> Result<coach_core::cards::GameStats, StoreError> {
    Ok(coach_core::cards::GameStats {
        white_accuracy: cols.white_accuracy,
        black_accuracy: cols.black_accuracy,
        white_counts: counts_from(&cols.white_counts)?,
        black_counts: counts_from(&cols.black_counts)?,
        white_has: u8::try_from(cols.white_has)
            .map_err(|e| backend("bad has mask in the database", e))?,
        black_has: u8::try_from(cols.black_has)
            .map_err(|e| backend("bad has mask in the database", e))?,
        rules_version: u32::try_from(cols.rules_version)
            .map_err(|e| backend("bad rules version in the database", e))?,
    })
}

/// One card row as the database returns it (both stores select the same columns).
pub(crate) struct CardCols {
    pub id: i64,
    pub source: String,
    pub source_game_id: String,
    pub white: String,
    pub black: String,
    pub my_color: Option<String>,
    pub result: String,
    pub time_control: String,
    pub my_rating: Option<i64>,
    pub played_at: i64,
    pub opening_eco: Option<String>,
    pub details: DetailCols,
    pub analysis_version: i64,
    pub ply_count: i64,
    pub last_fen_before: Option<String>,
    pub last_uci: Option<String>,
    /// `None` when the game has no stats under the current rules.
    pub stats: Option<StatsCols>,
    pub pgn_date: Option<String>,
    /// The assist level of an engine game.
    pub assist: Option<String>,
    /// The game's first moves in SAN, joined by spaces (Step 10p).
    pub start: Option<String>,
    /// The game it was played from (Step 10aw): its id, the half-moves before the position, its
    /// players and the position before the move that led there.
    pub from_game: Option<i64>,
    pub from_ply: Option<i64>,
    pub from_white: Option<String>,
    pub from_black: Option<String>,
    pub from_fen: Option<String>,
    /// The game has a star (Step 10br).
    pub starred: bool,
}

/// The "from" line of a card, when the game it came from is still there.
fn card_from_line(
    game: Option<i64>,
    ply: Option<i64>,
    white: Option<String>,
    black: Option<String>,
    fen: Option<String>,
) -> Result<Option<coach_core::cards::CardFrom>, StoreError> {
    let (Some(game), Some(ply), Some(white), Some(black)) = (game, ply, white, black) else {
        return Ok(None);
    };
    Ok(Some(coach_core::cards::CardFrom {
        game: GameId(game),
        ply: count(ply, "ply")?,
        move_number: fen.map_or(0, |f| coach_core::play::move_number(&Fen(f))),
        white,
        black,
    }))
}

pub(crate) fn card_from(c: CardCols) -> Result<coach_core::cards::GameCardData, StoreError> {
    Ok(coach_core::cards::GameCardData {
        id: GameId(c.id),
        source: source_from(&c.source)?,
        source_id: c.source_game_id,
        played_at: time_from(c.played_at)?,
        white: c.white,
        black: c.black,
        my_color: c.my_color.as_deref().map(color_from).transpose()?,
        result: GameResult::from_pgn(&c.result),
        time_control: TimeControl::from_pgn(&c.time_control),
        my_rating: elo_from(c.my_rating)?,
        opening_eco: c.opening_eco,
        details: details_from(c.details)?,
        ply_count: count(c.ply_count, "ply count")?,
        last_ply: c.last_fen_before.zip(c.last_uci).map(|(f, u)| (Fen(f), u)),
        start: c
            .start
            .map(|t| t.split_whitespace().map(str::to_owned).collect())
            .unwrap_or_default(),
        analysis_version: u8::try_from(c.analysis_version)
            .map_err(|e| backend("bad analysis version in the database", e))?,
        stats: c.stats.map(stats_from).transpose()?,
        pgn_date: c.pgn_date,
        assist: c.assist.as_deref().map(assist_from).transpose()?,
        starred: c.starred,
        from: card_from_line(
            c.from_game,
            c.from_ply,
            c.from_white,
            c.from_black,
            c.from_fen,
        )?,
    })
}

/// An assist level; text the code does not know is an error, not a guess.
fn assist_from(text: &str) -> Result<AssistLevel, StoreError> {
    AssistLevel::from_text(text).ok_or_else(|| {
        StoreError::Backend(format!("unknown assist level {text:?} in the database"))
    })
}

/// The helpers of a Custom game as the JSON list in `engine_games.helpers` (`["card","undo"]`).
pub(crate) fn helpers_text(helpers: &[Helper]) -> String {
    let quoted: Vec<String> = helpers
        .iter()
        .map(|h| format!("\"{}\"", h.as_str()))
        .collect();
    format!("[{}]", quoted.join(","))
}

fn helpers_from(text: &str) -> Result<Vec<Helper>, StoreError> {
    let bad = || StoreError::Backend(format!("bad helper list {text:?} in the database"));
    let inner = text
        .strip_prefix('[')
        .and_then(|t| t.strip_suffix(']'))
        .ok_or_else(bad)?;
    if inner.is_empty() {
        return Ok(Vec::new());
    }
    inner
        .split(',')
        .map(|item| {
            item.strip_prefix('"')
                .and_then(|i| i.strip_suffix('"'))
                .and_then(Helper::from_text)
                .ok_or_else(bad)
        })
        .collect()
}

/// An `engine_games` row as the database returns it.
pub(crate) struct EngineCols {
    pub level: i64,
    pub mode: String,
    pub start_fen: String,
    pub ended_by: String,
    pub helpers: String,
    pub hints: i64,
    pub undos: i64,
    pub book_line: Option<String>,
    pub book_moves: Option<String>,
    pub human_engine: Option<String>,
    pub from_game: Option<i64>,
    pub from_ply: Option<i64>,
}

/// One row of the games played from a game, as the database returns it.
pub(crate) fn played_from_from(
    id: i64,
    ply: i64,
    level: i64,
    my_color: String,
    result: String,
    played_at: i64,
) -> Result<coach_core::play::PlayedFrom, StoreError> {
    Ok(coach_core::play::PlayedFrom {
        id: GameId(id),
        ply: count(ply, "ply")?,
        level: u8::try_from(level).map_err(|e| backend("bad engine level in the database", e))?,
        my_color: color_from(&my_color)?,
        result: GameResult::from_pgn(&result),
        played_at: time_from(played_at)?,
    })
}

/// An `engine_games` row as the core type.
pub(crate) fn engine_info_from(
    c: EngineCols,
) -> Result<coach_core::play::EngineGameInfo, StoreError> {
    Ok(coach_core::play::EngineGameInfo {
        level: u8::try_from(c.level).map_err(|e| backend("bad engine level in the database", e))?,
        mode: assist_from(&c.mode)?,
        custom: helpers_from(&c.helpers)?,
        hints: u32::try_from(c.hints).map_err(|e| backend("bad hint count in the database", e))?,
        undos: u32::try_from(c.undos).map_err(|e| backend("bad undo count in the database", e))?,
        start_fen: c.start_fen,
        // the ply means nothing once its game is gone
        from_game: c.from_game.map(GameId),
        from_ply: c
            .from_ply
            .filter(|_| c.from_game.is_some())
            .map(|p| count(p, "ply"))
            .transpose()?,
        book_line: c.book_line,
        book_moves: c.book_moves,
        human_engine: c
            .human_engine
            .map(|e| {
                coach_core::levels::HumanEngine::from_text(&e).ok_or_else(|| {
                    StoreError::Backend(format!("unknown human engine {e:?} in the database"))
                })
            })
            .transpose()?,
        ended_by: coach_core::play::End::from_text(&c.ended_by).ok_or_else(|| {
            StoreError::Backend(format!("unknown ending {:?} in the database", c.ended_by))
        })?,
    })
}

/// One finished engine game for the level suggestion.
pub(crate) fn engine_result_from(
    level: i64,
    my_color: String,
    result: String,
    played_at: i64,
) -> Result<coach_core::play::EngineResult, StoreError> {
    Ok(coach_core::play::EngineResult {
        played_at,
        level: u8::try_from(level).map_err(|e| backend("bad engine level in the database", e))?,
        my_color: match my_color.as_str() {
            "white" => Color::White,
            "black" => Color::Black,
            other => {
                return Err(StoreError::Backend(format!(
                    "unknown colour {other:?} in the database"
                )));
            }
        },
        result: GameResult::from_pgn(&result),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn s3_10_dates_round_trip_and_sort_as_text() {
        let d = Date::from_calendar_date(2026, Month::November, 6).unwrap();
        assert_eq!(date_text(d), "2026-11-06");
        assert_eq!(date_from("2026-11-06").unwrap(), d);
        assert!(date_text(d) < date_text(d.next_day().unwrap()));
        for bad in [
            "",
            "2026",
            "2026-13-01",
            "2026-02-30",
            "x-y-z",
            "2026-1-1",
            "2026-11-6",
        ] {
            assert!(date_from(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn s10g_2_grade_counts_round_trip_through_their_text() {
        let counts = [0, 1, 2, 3, 4, 5, 6, 7, 8, 4_000_000_000];
        assert_eq!(counts_from(&counts_text(&counts)).unwrap(), counts);
        for bad in [
            "",
            "1,2",
            "1,2,3,4,5,6,7,8,9,x",
            "1,2,3,4,5,6,7,8,9,10,11",
            "-1,2,3,4,5,6,7,8,9,10",
        ] {
            assert!(counts_from(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn s10b_2_every_grade_round_trips_through_its_text() {
        for g in [
            Grade::Brilliant,
            Grade::Great,
            Grade::Best,
            Grade::Excellent,
            Grade::Good,
            Grade::Book,
            Grade::Inaccuracy,
            Grade::Mistake,
            Grade::Miss,
            Grade::Blunder,
        ] {
            assert_eq!(grade_from(grade_text(g)).unwrap(), g);
        }
        assert!(grade_from("superb").is_err());
    }

    #[test]
    fn s3_1_text_forms_of_sources_and_colours_round_trip() {
        for s in [SourceName::Lichess, SourceName::ChessCom] {
            assert_eq!(source_from(source_text(s)).unwrap(), s);
        }
        for c in [Color::White, Color::Black] {
            assert_eq!(color_from(color_text(c)).unwrap(), c);
        }
        assert!(source_from("other").is_err());
        assert!(color_from("grey").is_err());
    }

    #[test]
    fn s5_7_text_forms_of_labels_round_trip() {
        for l in [
            MoveLabel::Inaccuracy,
            MoveLabel::Mistake,
            MoveLabel::Blunder,
        ] {
            assert_eq!(label_from(label_text(l)).unwrap(), l);
        }
        assert!(label_from("terrible").is_err());
    }

    #[test]
    fn s10af_11_the_helper_list_is_json_text_and_unknown_text_is_an_error() {
        use super::{helpers_from, helpers_text};
        use coach_core::assist::Helper;
        assert_eq!(helpers_text(&[]), "[]");
        assert_eq!(
            helpers_text(&[Helper::Card, Helper::Undo]),
            "[\"card\",\"undo\"]"
        );
        for list in [Vec::new(), Helper::ALL.to_vec()] {
            assert_eq!(helpers_from(&helpers_text(&list)).unwrap(), list);
        }
        for bad in ["", "card", "[card]", "[\"clock\"]", "[\"card\",]"] {
            assert!(helpers_from(bad).is_err(), "{bad:?}");
        }
    }
}
