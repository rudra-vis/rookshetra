//! Importing games from a site into the store, shared by the CLI and the desktop app.
//!
//! Generic over the `GameSource` and `Store` ports; no I/O of its own. Games are saved one by
//! one and the sync cursor moves last, so a failure retries the same games next time.

use crate::error::{SourceError, StoreError};
use crate::model::{RawGame, SourceName, StoredGame, SyncState, UserId};
use crate::ports::{GameSource, Store};
use time::{Duration, OffsetDateTime};

/// What one site's import did.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Synced {
    pub fetched: usize,
    pub new: usize,
    /// Games that cannot be stored: variants, very short games, unreadable PGN.
    pub skipped: usize,
    /// The site's id and the reason for each skipped game.
    pub skipped_games: Vec<(String, String)>,
    pub raw: Vec<RawGame>,
}

/// Where an import is, for a progress bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncEvent {
    /// The site answered with `total` games (none are saved yet).
    Fetched { total: usize },
    /// `done` of `total` fetched games have been looked at (saved or skipped).
    Saved { done: usize, total: usize },
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum SyncError {
    #[error("{site:?} {user}: {cause}")]
    Fetch {
        site: SourceName,
        user: String,
        cause: SourceError,
    },
    #[error("{site:?} game {id}: {cause}")]
    Save {
        site: SourceName,
        id: String,
        cause: StoreError,
    },
    #[error("{0}")]
    Store(#[from] StoreError),
}

/// Imports one site. It asks for games after `explicit_since`, else after the stored cursor for
/// this username (a cursor from another username is ignored). An explicit `explicit_since` later
/// than the cursor does not move it, because that would hide the games in between. Games are
/// saved one by one; the cursor moves only after all of them were saved.
pub async fn sync_source<S, T, P>(
    store: &T,
    user: &UserId,
    source: &S,
    username: &str,
    explicit_since: Option<OffsetDateTime>,
    on_event: &P,
) -> Result<Synced, SyncError>
where
    S: GameSource,
    T: Store,
    P: Fn(SyncEvent) + Sync,
{
    let kind = source.name();
    let state = store
        .sync_state(user, kind)
        .await?
        .filter(|s| s.username.eq_ignore_ascii_case(username));
    // Start one second before the cursor: the sites only report whole seconds and a limit can
    // cut a run between two games of the same second. Saving is idempotent, so the overlap is free.
    let since = explicit_since.or(state.as_ref().map(|s| s.last_played_at - Duration::SECOND));
    let raw = source
        .fetch_since(username, since)
        .await
        .map_err(|cause| SyncError::Fetch {
            site: kind,
            user: username.to_owned(),
            cause,
        })?;
    on_event(SyncEvent::Fetched { total: raw.len() });
    let mut done = Synced {
        fetched: raw.len(),
        ..Synced::default()
    };
    for (i, game) in raw.iter().enumerate() {
        match StoredGame::from_raw(user, kind, game, username) {
            Ok(stored) => {
                let saved = store
                    .save_game(&stored)
                    .await
                    .map_err(|cause| SyncError::Save {
                        site: kind,
                        id: game.source_id.clone(),
                        cause,
                    })?;
                done.new += usize::from(saved.is_new);
            }
            Err(reason) => {
                done.skipped += 1;
                done.skipped_games
                    .push((game.source_id.clone(), reason.to_string()));
            }
        }
        on_event(SyncEvent::Saved {
            done: i + 1,
            total: raw.len(),
        });
    }
    if let Some(newest) = raw.iter().map(|g| g.played_at).max() {
        let cursor = match state {
            // a `since` after the cursor would leave a gap, so the cursor stays where it was
            Some(s) if explicit_since.is_some_and(|e| e > s.last_played_at) => s.last_played_at,
            Some(s) => s.last_played_at.max(newest),
            None => newest,
        };
        let next = SyncState {
            source: kind,
            username: username.to_owned(),
            last_played_at: cursor,
        };
        store.set_sync_state(user, &next).await?;
    }
    done.raw = raw;
    Ok(done)
}
