//! Lichess as a `GameSource`: `GET /api/games/user/{user}` as PGN, oldest first.

use coach_core::error::SourceError;
use coach_core::model::{RawGame, SourceName};
use coach_core::pgn::{pgn_tag, utc_datetime};
use coach_core::ports::GameSource;
use std::time::Duration;
use time::OffsetDateTime;

use crate::http::{PoliteClient, valid_username};

const DEFAULT_BASE: &str = "https://lichess.org";

pub struct LichessSource {
    http: PoliteClient,
    base_url: String,
    max: Option<u32>,
}

impl LichessSource {
    pub fn new(contact_email: &str) -> Result<Self, SourceError> {
        Ok(Self {
            http: PoliteClient::new(contact_email)?,
            base_url: DEFAULT_BASE.to_owned(),
            max: None,
        })
    }

    /// Points the source at another server (tests use a local mock).
    pub fn with_base_url(mut self, url: &str) -> Self {
        self.base_url = url.trim_end_matches('/').to_owned();
        self
    }

    /// Asks the site for at most `max` games per fetch (the oldest after `since`).
    pub fn with_max(mut self, max: u32) -> Self {
        self.max = Some(max);
        self
    }

    pub fn with_rate_limit_wait(mut self, wait: Duration) -> Self {
        self.http = self.http.with_rate_limit_wait(wait);
        self
    }
}

/// Splits one PGN export into single games. Every game starts at an `[Event ` line.
fn split_games(text: &str) -> Vec<&str> {
    let mut starts: Vec<usize> = Vec::new();
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        if line.starts_with("[Event ") {
            starts.push(offset);
        }
        offset += line.len();
    }
    starts.push(text.len());
    // windows(2) pairs each start with the next one, so each pair is one game
    starts
        .windows(2)
        .map(|w| text[w[0]..w[1]].trim_end())
        .filter(|g| !g.is_empty())
        .collect()
}

/// `RawGame` from one game's PGN, or why the game cannot be used.
fn raw_game(pgn: &str) -> Option<RawGame> {
    let site = pgn_tag(pgn, "Site")?;
    let source_id = site
        .rsplit('/')
        .next()
        .filter(|s| !s.is_empty())?
        .to_owned();
    let played_at = utc_datetime(pgn_tag(pgn, "UTCDate")?, pgn_tag(pgn, "UTCTime")?)?;
    Some(RawGame {
        source_id,
        pgn: format!("{pgn}\n"),
        played_at,
    })
}

impl GameSource for LichessSource {
    fn name(&self) -> SourceName {
        SourceName::Lichess
    }

    async fn fetch_since(
        &self,
        user: &str,
        since: Option<OffsetDateTime>,
    ) -> Result<Vec<RawGame>, SourceError> {
        if !valid_username(user) {
            return Err(SourceError::UserNotFound(user.to_owned()));
        }
        let mut url = format!(
            "{}/api/games/user/{user}?clocks=true&evals=true&opening=true&sort=dateAsc",
            self.base_url
        );
        if let Some(since) = since {
            url.push_str(&format!("&since={}", since.unix_timestamp() * 1000));
        }
        if let Some(max) = self.max {
            url.push_str(&format!("&max={max}"));
        }
        let response = self.http.get(&url, Some("application/x-chess-pgn")).await?;
        match response.status().as_u16() {
            200 => {}
            // Lichess answers an unknown user with a 404 page, not JSON, when PGN is asked for
            404 => return Err(SourceError::UserNotFound(user.to_owned())),
            other => {
                return Err(SourceError::Failed(format!(
                    "Lichess answered HTTP {other}"
                )));
            }
        }
        let bytes = response.bytes().await.map_err(|e| {
            SourceError::Failed(format!("reading the Lichess response failed: {e}"))
        })?;
        let text = String::from_utf8_lossy(&bytes);
        let mut games: Vec<RawGame> = split_games(&text)
            .into_iter()
            .filter_map(|g| {
                let game = raw_game(g);
                if game.is_none() {
                    tracing::warn!(
                        "skipping a Lichess game without Site, UTCDate and UTCTime tags"
                    );
                }
                game
            })
            .filter(|g| since.is_none_or(|s| g.played_at > s))
            .collect();
        games.sort_by_key(|g| g.played_at);
        if let Some(max) = self.max {
            games.truncate(max as usize);
        }
        Ok(games)
    }
}
