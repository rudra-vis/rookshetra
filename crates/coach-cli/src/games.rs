//! `coach games`: the latest 20 imported games, newest first, with how each ended, its speed and
//! its opening family.

use crate::db;
use anyhow::{Context, Result};
use coach_core::cards::GameCardData;
use coach_core::details::Origin;
use coach_core::model::{Color, LOCAL_USER, Page, SourceName, StoredGame, UserId};
use coach_core::ports::Store;
use coach_core::search::{Filter, SearchContext, SearchQuery, SearchResults};
use std::io::Write as _;
use std::path::Path;
use std::process::ExitCode;

/// How many games the list shows.
pub const LATEST: u32 = 20;

/// How many matching games a search prints at most (the newest ones).
pub const SEARCH_LIMIT: u32 = 200;

fn source(name: SourceName) -> &'static str {
    match name {
        SourceName::Lichess => "lichess",
        SourceName::ChessCom => "chesscom",
        SourceName::File => "file",
        SourceName::Engine => "engine",
    }
}

/// "name (1500)" when the rating is known, else just the name.
fn player(name: &str, elo: Option<u16>) -> String {
    match elo {
        Some(elo) => format!("{name} ({elo})"),
        None => name.to_owned(),
    }
}

/// One line: when, site, my colour, result, players with ratings, speed, how it ended and the
/// opening family (the ECO code when the family is unknown).
pub fn line(game: &StoredGame) -> String {
    let when = game.played_at;
    let color = match game.my_color {
        Some(Color::White) => "W",
        Some(Color::Black) => "B",
        None => "-",
    };
    let d = &game.details;
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}  {:<8} {color} {:<7}  {} vs {}  {}  {}  {}",
        when.year(),
        u8::from(when.month()),
        when.day(),
        when.hour(),
        when.minute(),
        source(game.source),
        game.result.as_pgn(),
        player(&game.white, d.white_elo),
        player(&game.black, d.black_elo),
        d.speed.label(game.time_control),
        d.termination.label(),
        d.opening_family
            .as_deref()
            .or(game.opening_eco.as_deref())
            .unwrap_or("-"),
    )
}

pub fn render(games: &[StoredGame]) -> String {
    if games.is_empty() {
        return "no games yet. Import some with: coach import --lichess <user>\n".to_owned();
    }
    games.iter().map(|g| line(g) + "\n").collect()
}

/// The same line for a card, as a search prints it.
pub fn card_line(card: &GameCardData) -> String {
    let when = card.played_at;
    let color = match card.my_color {
        Some(Color::White) => "W",
        Some(Color::Black) => "B",
        None => "-",
    };
    let d = &card.details;
    let acc = card
        .stats
        .and_then(|s| card.my_color.map_or(s.white_accuracy, |c| s.accuracy(c)))
        .map_or("-".to_owned(), |a| format!("{a:.0}%"));
    format!(
        "{:04}-{:02}-{:02}  {:<8} {color} {:<7}  {} vs {}  {}  {}  {}  {} moves  acc {acc}",
        when.year(),
        u8::from(when.month()),
        when.day(),
        source(card.source),
        card.result.as_pgn(),
        player(&card.white, d.white_elo),
        player(&card.black, d.black_elo),
        d.speed.label(card.time_control),
        d.termination.label(),
        d.opening_family
            .as_deref()
            .or(card.opening_eco.as_deref())
            .unwrap_or("-"),
        card.ply_count.div_ceil(2),
    )
}

/// What a search prints: the words understood, the words not understood, how many games matched
/// and one line per game.
pub fn render_search(query: &SearchQuery, found: &SearchResults) -> String {
    let view = match query.view {
        Origin::Own => "my games",
        Origin::Study => "study games",
        Origin::Engine => "engine games",
    };
    let understood: Vec<String> = query.filters.iter().map(Filter::describe).collect();
    let mut out = format!("searching {view}\n");
    if !understood.is_empty() {
        out += &format!("understood: {}\n", understood.join(", "));
    }
    if !query.unknown.is_empty() {
        out += &format!("not understood: {}\n", query.unknown.join(", "));
    }
    out += &format!(
        "{} found{}\n",
        found.total,
        if found.cards.len() < found.total as usize {
            format!(" (showing the newest {})", found.cards.len())
        } else {
            String::new()
        }
    );
    for card in &found.cards {
        out += &card_line(card);
        out.push('\n');
    }
    out
}

pub fn run(db_flag: Option<&Path>, search: Option<&str>, utc_offset: i32) -> ExitCode {
    match try_run(db_flag, search, utc_offset) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("coach games: {e:#}");
            ExitCode::FAILURE
        }
    }
}

fn try_run(db_flag: Option<&Path>, search: Option<&str>, utc_offset: i32) -> Result<()> {
    // a current-thread runtime is enough for one database call
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let text = runtime.block_on(async {
        let store = db::open(db_flag).await?;
        let user = UserId(LOCAL_USER.into());
        match search {
            None => {
                let games = store
                    .latest_games(&user, LATEST)
                    .await
                    .map_err(|e| anyhow::anyhow!("{e}"))?;
                Ok::<String, anyhow::Error>(render(&games))
            }
            Some(words) => {
                let offset = time::UtcOffset::from_whole_seconds(utc_offset.saturating_mul(60))
                    .context("--utc-offset must be a real time zone, in minutes east of UTC")?;
                let ctx = SearchContext {
                    today: time::OffsetDateTime::now_utc().to_offset(offset).date(),
                    offset,
                };
                let query = coach_core::search::parse(words, &ctx);
                let found = store
                    .search_games(
                        &user,
                        &query,
                        Page {
                            offset: 0,
                            limit: SEARCH_LIMIT,
                        },
                    )
                    .await
                    .map_err(|e| anyhow::anyhow!("{e}"))?;
                Ok(render_search(&query, &found))
            }
        }
    })?;
    let mut out = std::io::stdout().lock();
    match out.write_all(text.as_bytes()).and_then(|()| out.flush()) {
        Err(e) if e.kind() != std::io::ErrorKind::BrokenPipe => {
            Err(anyhow::Error::new(e)).context("cannot write the game list to stdout")
        }
        _ => Ok(()),
    }
}

/// `coach games --moments "<sentence>"` (Step 10ar): the words read, skipped and unknown, how many
/// of his moves they find in how many games, and the first 20 (game id, move, grade, swing).
pub fn run_moments(db_flag: Option<&Path>, text: &str) -> ExitCode {
    let result = (|| -> Result<String> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        runtime.block_on(async {
            let store = db::open(db_flag).await?;
            let user = UserId(LOCAL_USER.into());
            let query = coach_core::moments::parse(text);
            let started = std::time::Instant::now();
            let page = store
                .search_moments(
                    &user,
                    &query,
                    coach_core::model::Page {
                        offset: 0,
                        limit: 20,
                    },
                )
                .await
                .map_err(|e| anyhow::anyhow!("{e}"))?;
            let took = started.elapsed();
            Ok(render_moments(&query, &page, took))
        })
    })();
    match result {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("coach games: {e:#}");
            ExitCode::FAILURE
        }
    }
}

/// The report of a moment search.
pub fn render_moments(
    query: &coach_core::moments::MomentQuery,
    page: &coach_core::moments::MomentPage,
    took: std::time::Duration,
) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    let read = if query.filters.is_empty() {
        "nothing (every move)".to_owned()
    } else {
        query
            .filters
            .iter()
            .map(coach_core::moments::MomentFilter::word)
            .collect::<Vec<_>>()
            .join(" + ")
    };
    let _ = writeln!(out, "read: {read}");
    if !query.skipped.is_empty() {
        let _ = writeln!(out, "skipped: {}", query.skipped.join(", "));
    }
    if !query.unknown.is_empty() {
        let _ = writeln!(out, "not understood: {}", query.unknown.join(", "));
    }
    let _ = writeln!(
        out,
        "{} moves in {} games ({:.0} ms)",
        page.total,
        page.games,
        took.as_secs_f64() * 1000.0
    );
    for m in &page.moments {
        let number = m.ply / 2 + 1;
        let dots = if m.ply % 2 == 0 { "." } else { "..." };
        let _ = writeln!(
            out,
            "  game {} {number}{dots} {}  {}  swing {:.1}",
            m.game.0,
            m.san,
            m.grade.map_or("-", |g| g.name()),
            m.swing
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use coach_core::model::{GameResult, TimeControl};
    use time::OffsetDateTime;

    fn game() -> StoredGame {
        StoredGame {
            user: UserId("local".into()),
            source: SourceName::ChessCom,
            source_id: "1".into(),
            pgn: String::new(),
            played_at: OffsetDateTime::from_unix_timestamp(1_767_225_600 + 3_660).unwrap(),
            white: "ann".into(),
            black: "bob".into(),
            my_color: Some(Color::Black),
            result: GameResult::BlackWins,
            time_control: TimeControl::Clock {
                base_secs: 180,
                increment_secs: 2,
            },
            my_rating: None,
            opening_eco: Some("C20".into()),
            details: coach_core::details::GameDetails::default(),
            plies: Vec::new(),
        }
    }

    #[test]
    fn s3_13_a_game_line_has_date_site_colour_result_players_speed_ending_and_family() {
        use coach_core::details::{GameDetails, Speed, Termination};
        let detailed = StoredGame {
            details: GameDetails {
                white_elo: Some(1500),
                black_elo: Some(1612),
                termination: Termination::Resignation,
                speed: Speed::Blitz,
                opening_family: Some("Sicilian Defense".into()),
                ..GameDetails::default()
            },
            ..game()
        };
        assert_eq!(
            line(&detailed),
            "2026-01-01 01:01  chesscom B 0-1      ann (1500) vs bob (1612)  Blitz · 3 min  Resignation  Sicilian Defense"
        );
        let plain = StoredGame {
            my_color: None,
            opening_eco: None,
            ..game()
        };
        assert!(line(&plain).contains(" - 0-1 "), "{}", line(&plain));
        assert!(
            line(&plain).ends_with("ann vs bob  Unknown  Unknown  -"),
            "{}",
            line(&plain)
        );
        // no family yet: the ECO code fills the place
        assert!(line(&game()).ends_with("  C20"), "{}", line(&game()));
    }

    #[test]
    fn s3_13_no_games_says_how_to_import_some() {
        assert!(render(&[]).contains("coach import --lichess"));
        assert_eq!(render(&[game(), game()]).lines().count(), 2);
    }

    #[test]
    fn s3_13_the_list_is_the_latest_twenty() {
        assert_eq!(LATEST, 20);
    }
}
