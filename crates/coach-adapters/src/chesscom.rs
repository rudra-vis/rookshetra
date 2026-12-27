//! Chess.com as a `GameSource`: the archive list, then each monthly archive.

use coach_core::error::SourceError;
use coach_core::model::{RawGame, SourceName};
use coach_core::ports::GameSource;
use serde::Deserialize;
use std::time::Duration;
use time::OffsetDateTime;

use crate::http::{PoliteClient, valid_username};

const DEFAULT_BASE: &str = "https://api.chess.com";

pub struct ChessComSource {
    http: PoliteClient,
    base_url: String,
    max: Option<usize>,
}

#[derive(Deserialize)]
struct Archives {
    archives: Vec<String>,
}

#[derive(Deserialize)]
struct Month {
    games: Vec<serde_json::Value>,
}

#[derive(Deserialize)]
struct Entry {
    url: String,
    pgn: String,
    end_time: i64,
}

impl ChessComSource {
    pub fn new(contact_email: &str) -> Result<Self, SourceError> {
        Ok(Self {
            http: PoliteClient::new(contact_email)?,
            base_url: DEFAULT_BASE.to_owned(),
            max: None,
        })
    }

    pub fn with_base_url(mut self, url: &str) -> Self {
        self.base_url = url.trim_end_matches('/').to_owned();
        self
    }

    /// Stops after `max` games (the oldest after `since`).
    pub fn with_max(mut self, max: usize) -> Self {
        self.max = Some(max);
        self
    }

    pub fn with_rate_limit_wait(mut self, wait: Duration) -> Self {
        self.http = self.http.with_rate_limit_wait(wait);
        self
    }

    /// One monthly archive. A missing (404) or malformed archive is skipped with a warning;
    /// any other failure stops the import so a gap is never silent.
    async fn month(&self, path: &str) -> Result<Vec<RawGame>, SourceError> {
        let url = format!("{}{path}", self.base_url);
        let response = self.http.get(&url, None).await?;
        let status = response.status();
        if status == reqwest::StatusCode::NOT_FOUND {
            tracing::warn!(path, "skipping an archive the site does not have");
            return Ok(Vec::new());
        }
        if !status.is_success() {
            // skipping would make the import look complete when it is not
            return Err(SourceError::Failed(format!(
                "Chess.com answered HTTP {} for {path}",
                status.as_u16()
            )));
        }
        let body = response
            .bytes()
            .await
            .map_err(|e| SourceError::Failed(format!("reading {path} failed: {e}")))?;
        let Ok(month) = serde_json::from_slice::<Month>(&body) else {
            tracing::warn!(path, "skipping a malformed archive");
            return Ok(Vec::new());
        };
        let mut out = Vec::new();
        for value in month.games {
            match serde_json::from_value::<Entry>(value)
                .ok()
                .and_then(|e| Some((OffsetDateTime::from_unix_timestamp(e.end_time).ok()?, e)))
            {
                Some((played_at, e)) => {
                    let source_id = e.url.rsplit('/').next().unwrap_or_default().to_owned();
                    if source_id.is_empty() {
                        tracing::warn!(path, "skipping a game without an id");
                    } else {
                        out.push(RawGame {
                            source_id,
                            pgn: e.pgn,
                            played_at,
                        });
                    }
                }
                None => tracing::warn!(path, "skipping a game without url, pgn and end_time"),
            }
        }
        Ok(out)
    }
}

/// `/pub/player/<u>/games/YYYY/MM` from an archive URL, and its (year, month).
/// Only the path is used: requests always go to the configured base URL.
fn archive_path(url: &str) -> Option<(String, (i32, u8))> {
    let rest = url.split_once("://")?.1;
    let path = &rest[rest.find('/')?..];
    let mut parts = path.rsplit('/');
    let month: u8 = parts.next()?.parse().ok()?;
    let year: i32 = parts.next()?.parse().ok()?;
    Some((path.to_owned(), (year, month)))
}

impl GameSource for ChessComSource {
    fn name(&self) -> SourceName {
        SourceName::ChessCom
    }

    async fn fetch_since(
        &self,
        user: &str,
        since: Option<OffsetDateTime>,
    ) -> Result<Vec<RawGame>, SourceError> {
        if !valid_username(user) {
            return Err(SourceError::UserNotFound(user.to_owned()));
        }
        let url = format!("{}/pub/player/{user}/games/archives", self.base_url);
        let response = self.http.get(&url, None).await?;
        match response.status().as_u16() {
            200 => {}
            404 => return Err(SourceError::UserNotFound(user.to_owned())),
            other => {
                return Err(SourceError::Failed(format!(
                    "Chess.com answered HTTP {other}"
                )));
            }
        }
        let body = response
            .bytes()
            .await
            .map_err(|e| SourceError::Failed(format!("reading the archive list failed: {e}")))?;
        let archives: Archives = serde_json::from_slice(&body)
            .map_err(|e| SourceError::Failed(format!("the archive list is not valid JSON: {e}")))?;

        let mut months: Vec<(String, (i32, u8))> = archives
            .archives
            .iter()
            .filter_map(|u| archive_path(u))
            .collect();
        months.sort_by_key(|(_, ym)| *ym);
        let since_month = since.map(|s| (s.year(), u8::from(s.month())));

        let mut games: Vec<RawGame> = Vec::new();
        for (path, ym) in months {
            if since_month.is_some_and(|sm| ym < sm) {
                continue; // the whole month is before `since`
            }
            games.extend(
                self.month(&path)
                    .await?
                    .into_iter()
                    .filter(|g| since.is_none_or(|s| g.played_at > s)),
            );
            // months are visited oldest first, so enough games here means the oldest `max` games
            if self.max.is_some_and(|m| games.len() >= m) {
                break;
            }
        }
        games.sort_by_key(|g| g.played_at);
        if let Some(max) = self.max {
            games.truncate(max);
        }
        Ok(games)
    }
}
