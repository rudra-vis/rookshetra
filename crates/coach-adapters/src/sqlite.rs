//! `SqliteStore`: the `Store` port on one SQLite file (or an in-memory database for tests).
//!
//! Queries are checked at run time (`query` and `FromRow`, never the `query!` macros), so building
//! the app needs no database.
//! Times are unix seconds and review dates are `YYYY-MM-DD` text, so SQL ordering is time ordering.

use crate::rows::{
    CardCols, DetailCols, FactCols, StatsCols, answer_from, attempt_from, backend, card_from,
    color_from, color_text, count, counts_text, date_from, date_text, details_from, eval_columns,
    eval_from, fact_from, grade_from, grade_text, label_from, label_text, review_key, source_from,
    source_text, stats_from, time_from, try_from_row,
};
use crate::search_sql::{Bind, where_of};
use coach_core::cards::{GameCardData, GameStats};
use coach_core::details::GameDetails;
use coach_core::endgames::Attempt;
use coach_core::error::StoreError;
use coach_core::human2::speeds::SpeedBot;
use coach_core::model::*;
use coach_core::movefacts::{MistakeReason, MoveFacts};
use coach_core::ports::Store;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use sqlx::{FromRow, Row, Sqlite, SqlitePool, Transaction};
use std::path::{Path, PathBuf};
use std::time::Duration;
use time::{Date, OffsetDateTime};

// sqlx runs the files in migrations/sqlite/ in order and remembers which ones it has run
static MIGRATIONS: sqlx::migrate::Migrator = sqlx::migrate!("./migrations/sqlite");

/// Reads one row of the card query (columns in the order the query selects them).
fn card_cols(r: &sqlx::sqlite::SqliteRow) -> CardCols {
    let rules: Option<i64> = r.get(21);
    CardCols {
        id: r.get(0),
        source: r.get(1),
        source_game_id: r.get(2),
        white: r.get(3),
        black: r.get(4),
        my_color: r.get(5),
        result: r.get(6),
        time_control: r.get(7),
        my_rating: r.get(8),
        played_at: r.get(9),
        opening_eco: r.get(10),
        details: DetailCols {
            white_elo: r.get(11),
            black_elo: r.get(12),
            termination: r.get(13),
            speed: r.get(14),
            opening_family: r.get(15),
            origin: r.get(16),
        },
        analysis_version: r.get(17),
        ply_count: r.get(18),
        last_fen_before: r.get(19),
        last_uci: r.get(20),
        stats: rules.map(|rules_version| StatsCols {
            rules_version,
            white_accuracy: r.get(22),
            black_accuracy: r.get(23),
            white_counts: r.get(24),
            black_counts: r.get(25),
            white_has: r.get::<Option<i64>, _>(27).unwrap_or(0),
            black_has: r.get::<Option<i64>, _>(28).unwrap_or(0),
        }),
        pgn_date: r.get(26),
        assist: r.get(29),
        start: r.get(30),
        from_game: r.get(31),
        from_ply: r.get(32),
        from_white: r.get(33),
        from_black: r.get(34),
        from_fen: r.get(35),
        starred: r.get(36),
    }
}

pub struct SqliteStore {
    pool: SqlitePool,
}

/// Where the desktop app and the CLI keep their database unless told otherwise:
/// `coach.db` in the OS data directory (on Linux `~/.local/share/chess-coach`).
pub fn default_db_path() -> Result<PathBuf, StoreError> {
    let dirs = directories::ProjectDirs::from("", "", "chess-coach").ok_or_else(|| {
        StoreError::Backend("cannot find your home directory; pass the database path".into())
    })?;
    Ok(dirs.data_dir().join("coach.db"))
}

impl SqliteStore {
    /// The games of one origin below `ANALYSIS_VERSION`, newest first. With `newest`, only among
    /// the newest N games of that origin, analysed ones included (Step 10ba).
    async fn queue_of(
        &self,
        user: &UserId,
        origin: &str,
        newest: Option<u32>,
    ) -> Result<Vec<QueuedGame>, StoreError> {
        let rows = sqlx::query(
            "SELECT g.id, g.analysis_version, \
             (SELECT COUNT(*) FROM plies p WHERE p.game_id = g.id) \
             FROM (SELECT id, analysis_version, played_at FROM games \
                   WHERE user_id = ? AND origin = ? \
                   ORDER BY played_at DESC, id DESC LIMIT ?) g \
             WHERE g.analysis_version < ? \
             ORDER BY g.played_at DESC, g.id DESC",
        )
        .bind(&user.0)
        .bind(origin)
        // SQLite: a negative LIMIT is no limit
        .bind(newest.map_or(-1, i64::from))
        .bind(i64::from(ANALYSIS_VERSION))
        .fetch_all(&self.pool)
        .await
        .map_err(|e| backend("cannot list the games to analyse", e))?;
        rows.into_iter()
            .map(|r| {
                Ok(QueuedGame {
                    id: GameId(r.get::<i64, _>(0)),
                    version: u8::try_from(r.get::<i64, _>(1))
                        .map_err(|e| backend("bad analysis version in the database", e))?,
                    plies: count(r.get::<i64, _>(2), "ply count")?,
                })
            })
            .collect()
    }

    async fn cards_of(
        &self,
        user: &UserId,
        page: Page,
        origin: &str,
    ) -> Result<Vec<GameCardData>, StoreError> {
        self.cards_where(user, page, origin, None).await
    }

    /// The card query, with an optional search filter (Step 10h) before the paging.
    async fn cards_where(
        &self,
        user: &UserId,
        page: Page,
        origin: &str,
        filter: Option<&crate::search_sql::Where>,
    ) -> Result<Vec<GameCardData>, StoreError> {
        let extra = filter.map_or("1 = 1", |w| w.sql.as_str());
        // one query for the whole page: the last ply and the stats come from joins, and the PGN
        // and the other plies are never read. `extra` is built from fixed fragments with `?`
        // for every value (search_sql.rs), so no typed text is ever part of the SQL.
        let order = filter.map_or("g.id DESC", |w| w.order.as_str());
        let sql = cards_sql(extra, order);
        let mut query = sqlx::query(&sql)
            .bind(i64::from(coach_core::cards::RULES_VERSION))
            .bind(&user.0)
            .bind(origin);
        for bind in filter.map_or(&[][..], |w| w.binds.as_slice()) {
            query = match bind {
                Bind::Text(t) => query.bind(t),
                Bind::Int(i) => query.bind(*i),
                Bind::Real(r) => query.bind(*r),
            };
        }
        let rows = query
            .bind(i64::from(page.limit))
            .bind(i64::from(page.offset))
            .fetch_all(&self.pool)
            .await
            .map_err(|e| backend("cannot list the game cards", e))?;
        rows.iter().map(|r| card_from(card_cols(r))).collect()
    }

    /// Opens (and creates, with its folder) the database file and applies the migrations.
    pub async fn open(path: &Path) -> Result<Self, StoreError> {
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir)
                .map_err(|e| backend(&format!("cannot create {}", dir.display()), e))?;
        }
        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .foreign_keys(true)
            .busy_timeout(Duration::from_secs(5));
        let pool = SqlitePoolOptions::new()
            .max_connections(4)
            .connect_with(options)
            .await
            .map_err(|e| backend(&format!("cannot open {}", path.display()), e))?;
        Self::migrated(pool, Some(path)).await
    }

    /// A private in-memory database. It uses one connection that never closes, because every
    /// SQLite connection to `:memory:` would otherwise be its own empty database.
    pub async fn open_in_memory() -> Result<Self, StoreError> {
        let options = SqliteConnectOptions::new()
            .in_memory(true)
            .foreign_keys(true);
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .min_connections(1)
            .idle_timeout(None)
            .max_lifetime(None)
            .connect_with(options)
            .await
            .map_err(|e| backend("cannot open an in-memory database", e))?;
        Self::migrated(pool, None).await
    }

    async fn migrated(pool: SqlitePool, file: Option<&Path>) -> Result<Self, StoreError> {
        Self::run_migrations(&pool).await?;
        let store = Self { pool };
        // Step 10e: games saved before game details existed are read once, from their stored PGN
        coach_core::details::backfill_details(&store).await?;
        // Step 10bk: the code of an opening comes from the book, like its name
        coach_core::details::backfill_codes(&store).await?;
        // Step 10g: analysed games get their card stats from the evals already saved
        coach_core::cards::backfill_stats(&store).await?;
        // Step 10am: games analysed without their history, where it matters, are analysed again
        store.redo_blind_repetitions(file).await?;
        // Step 10an: analysed games get their move facts from the evals already saved
        for (id, e) in coach_core::movefacts::backfill_facts(&store)
            .await?
            .unreadable
        {
            tracing::warn!(game = id.0, error = %e, "no move facts for this game");
        }
        Ok(store)
    }

    /// The one-time task of migration 0014. Analysed games with a row that could not see a
    /// repetition are set back below the current analysis version, so the queue takes them; their
    /// rows stay until new ones are saved. The database file is copied first, to
    /// `<file>.before-10am`. A second open finds nothing owed and does nothing.
    async fn redo_blind_repetitions(&self, file: Option<&Path>) -> Result<(), StoreError> {
        let err = |e| backend("cannot queue the games with a repetition", e);
        let owed: i64 = sqlx::query("PRAGMA user_version")
            .fetch_one(&self.pool)
            .await
            .map_err(err)?
            .get(0);
        if owed != 1 {
            return Ok(());
        }
        let analysed =
            sqlx::query("SELECT id, user_id FROM games WHERE analysis_version >= ? ORDER BY id")
                .bind(i64::from(ANALYSIS_VERSION))
                .fetch_all(&self.pool)
                .await
                .map_err(err)?;
        let mut blind = Vec::new();
        for row in analysed {
            let id = GameId(row.get(0));
            let user = UserId(row.get(1));
            let game = match self.game(&user, id).await {
                Ok(game) => game,
                // a damaged game must not keep the whole database from opening
                Err(e) => {
                    tracing::warn!(game = id.0, error = %e, "not checked for a repetition");
                    continue;
                }
            };
            let rows = match self.ply_evals(id).await {
                Ok(rows) => rows,
                Err(e) => {
                    tracing::warn!(game = id.0, error = %e, "not checked for a repetition");
                    continue;
                }
            };
            if coach_core::analysis::blind_to_repetition(&game, &rows) {
                blind.push((user, id));
            }
        }
        if let Some(file) = file.filter(|_| !blind.is_empty()) {
            self.back_up(file).await?;
        }
        for (user, id) in blind {
            self.set_analysis_version(&user, id, ANALYSIS_VERSION - 1)
                .await?;
        }
        sqlx::query("PRAGMA user_version = 0")
            .execute(&self.pool)
            .await
            .map_err(err)?;
        Ok(())
    }

    /// Writes a complete copy of the database next to `file`. A copy already there is kept. The
    /// copy is written under another name first, so a half-written one never looks finished.
    async fn back_up(&self, file: &Path) -> Result<(), StoreError> {
        let named = |suffix: &str| {
            let mut name = file.as_os_str().to_owned();
            name.push(suffix);
            std::path::PathBuf::from(name)
        };
        let (done, part) = (named(".before-10am"), named(".before-10am.part"));
        if done.exists() {
            return Ok(());
        }
        let cannot = |e: &dyn std::fmt::Display| backend("cannot back up the database", e);
        if part.exists() {
            std::fs::remove_file(&part).map_err(|e| cannot(&e))?;
        }
        sqlx::query("VACUUM INTO ?")
            .bind(part.display().to_string())
            .execute(&self.pool)
            .await
            .map_err(|e| cannot(&e))?;
        std::fs::rename(&part, &done).map_err(|e| cannot(&e))
    }

    /// Applies the migrations on one connection with foreign keys off (migration 0005 rebuilds
    /// `games`, and dropping it with foreign keys on would delete the plies, evals and puzzles),
    /// then turns them on again and checks that no reference is broken.
    async fn run_migrations(pool: &SqlitePool) -> Result<(), StoreError> {
        fn err(e: impl std::fmt::Display) -> StoreError {
            backend("migration failed", e)
        }
        let mut conn = pool.acquire().await.map_err(err)?;
        sqlx::query("PRAGMA foreign_keys = OFF")
            .execute(&mut *conn)
            .await
            .map_err(err)?;
        let migrated = MIGRATIONS.run(&mut *conn).await.map_err(err);
        // always switch them back on, even when a migration failed: the connection goes back to the pool
        sqlx::query("PRAGMA foreign_keys = ON")
            .execute(&mut *conn)
            .await
            .map_err(err)?;
        migrated?;
        let broken = sqlx::query("PRAGMA foreign_key_check")
            .fetch_all(&mut *conn)
            .await
            .map_err(err)?;
        if !broken.is_empty() {
            return Err(StoreError::Backend(format!(
                "migration failed: {} rows point at games that do not exist",
                broken.len()
            )));
        }
        Ok(())
    }

    /// Starts a transaction that writes. It takes the write lock at once and waits for it (up to the
    /// busy timeout). A plain `begin` that reads first and writes later is refused on the spot when
    /// something else is writing: SQLite never waits inside a transaction that has already read.
    async fn write(&self) -> Result<Transaction<'static, Sqlite>, sqlx::Error> {
        self.pool.begin_with("BEGIN IMMEDIATE").await
    }

    /// The pool, for adapter tests that look at the tables themselves.
    pub fn pool(&self) -> &SqlitePool {
        &self.pool
    }
}

#[derive(FromRow)]
struct GameRow {
    id: i64,
    user_id: String,
    source: String,
    source_game_id: String,
    white: String,
    black: String,
    my_color: Option<String>,
    result: String,
    time_control: String,
    my_rating: Option<i64>,
    played_at: i64,
    pgn: String,
    opening_eco: Option<String>,
    white_elo: Option<i64>,
    black_elo: Option<i64>,
    termination: Option<String>,
    speed: Option<String>,
    opening_family: Option<String>,
    origin: String,
}

#[derive(FromRow)]
struct PlyRow {
    fen_before: String,
    san: String,
    uci: String,
    clock_ms: Option<i64>,
}

impl SqliteStore {
    async fn plies_of(&self, game_id: i64) -> Result<Vec<Ply>, StoreError> {
        let rows: Vec<PlyRow> = sqlx::query_as(
            "SELECT fen_before, san, uci, clock_ms FROM plies WHERE game_id = ? ORDER BY ply",
        )
        .bind(game_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| backend("cannot read plies", e))?;
        rows.into_iter()
            .map(|r| {
                let clock_ms = r
                    .clock_ms
                    .map(|ms| {
                        u32::try_from(ms).map_err(|e| backend("bad clock in the database", e))
                    })
                    .transpose()?;
                Ok(Ply {
                    san: r.san,
                    uci: r.uci,
                    fen_before: Fen(r.fen_before),
                    clock_ms,
                })
            })
            .collect()
    }

    async fn stored(&self, row: GameRow) -> Result<StoredGame, StoreError> {
        let plies = self.plies_of(row.id).await?;
        Ok(StoredGame {
            user: UserId(row.user_id),
            source: source_from(&row.source)?,
            source_id: row.source_game_id,
            pgn: row.pgn,
            played_at: time_from(row.played_at)?,
            white: row.white,
            black: row.black,
            my_color: row.my_color.as_deref().map(color_from).transpose()?,
            result: GameResult::from_pgn(&row.result),
            time_control: TimeControl::from_pgn(&row.time_control),
            my_rating: row
                .my_rating
                .map(|r| u16::try_from(r).map_err(|e| backend("bad rating in the database", e)))
                .transpose()?,
            opening_eco: row.opening_eco,
            details: details_from(DetailCols {
                white_elo: row.white_elo,
                black_elo: row.black_elo,
                termination: row.termination,
                speed: row.speed,
                opening_family: row.opening_family,
                origin: row.origin,
            })?,
            plies,
        })
    }

    /// `NotFound` unless the game is this user's and one of their own.
    async fn own_game(&self, user: &UserId, id: GameId) -> Result<(), StoreError> {
        let found =
            sqlx::query("SELECT 1 FROM games WHERE id = ? AND user_id = ? AND origin = 'own'")
                .bind(id.0)
                .bind(&user.0)
                .fetch_optional(&self.pool)
                .await
                .map_err(|e| backend("cannot look up the game", e))?;
        match found {
            Some(_) => Ok(()),
            None => Err(StoreError::NotFound(format!("game {}", id.0))),
        }
    }

    async fn game_exists(&self, id: GameId, user: Option<&UserId>) -> Result<bool, StoreError> {
        let found = sqlx::query("SELECT 1 FROM games WHERE id = ? AND (? IS NULL OR user_id = ?)")
            .bind(id.0)
            .bind(user.map(|u| u.0.as_str()))
            .bind(user.map(|u| u.0.as_str()))
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| backend("cannot look up the game", e))?;
        Ok(found.is_some())
    }
}

async fn insert_plies(
    tx: &mut Transaction<'_, Sqlite>,
    game_id: i64,
    plies: &[Ply],
) -> Result<(), sqlx::Error> {
    for (index, ply) in plies.iter().enumerate() {
        sqlx::query(
            "INSERT INTO plies (game_id, ply, fen_before, san, uci, clock_ms) VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(game_id)
        .bind(index as i64)
        .bind(&ply.fen_before.0)
        .bind(&ply.san)
        .bind(&ply.uci)
        .bind(ply.clock_ms.map(i64::from))
        .execute(&mut **tx)
        .await?;
    }
    Ok(())
}

impl Store for SqliteStore {
    async fn save_game(&self, game: &StoredGame) -> Result<SavedGame, StoreError> {
        let err = |e| backend("cannot save the game", e);
        let mut tx = self.write().await.map_err(err)?;
        // a site game he deleted stays deleted (Step 10ax)
        let deleted = sqlx::query(
            "SELECT 1 FROM deleted_games WHERE user_id = ? AND source = ? AND source_game_id = ?",
        )
        .bind(&game.user.0)
        .bind(source_text(game.source))
        .bind(&game.source_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(err)?;
        if deleted.is_some() {
            return Ok(SavedGame {
                id: GameId(0),
                is_new: false,
            });
        }
        let inserted = sqlx::query(
            "INSERT INTO games (user_id, source, source_game_id, white, black, my_color, result, \
             time_control, my_rating, played_at, pgn, opening_eco, white_elo, black_elo, termination, \
             speed, opening_family, origin) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) \
             ON CONFLICT (user_id, source, source_game_id) DO NOTHING RETURNING id",
        )
        .bind(&game.user.0)
        .bind(source_text(game.source))
        .bind(&game.source_id)
        .bind(&game.white)
        .bind(&game.black)
        .bind(game.my_color.map(color_text))
        .bind(game.result.as_pgn())
        .bind(game.time_control.as_pgn())
        .bind(game.my_rating.map(i64::from))
        .bind(game.played_at.unix_timestamp())
        .bind(&game.pgn)
        .bind(&game.opening_eco)
        .bind(game.details.white_elo.map(i64::from))
        .bind(game.details.black_elo.map(i64::from))
        .bind(game.details.termination.as_str())
        .bind(game.details.speed.as_str())
        .bind(&game.details.opening_family)
        .bind(game.details.origin.as_str())
        .fetch_optional(&mut *tx)
        .await
        .map_err(err)?;
        if let Some(row) = inserted {
            let id: i64 = row.get(0);
            insert_plies(&mut tx, id, &game.plies).await.map_err(err)?;
            tx.commit().await.map_err(err)?;
            return Ok(SavedGame {
                id: GameId(id),
                is_new: true,
            });
        }
        let existing: i64 = sqlx::query_scalar(
            "SELECT id FROM games WHERE user_id = ? AND source = ? AND source_game_id = ?",
        )
        .bind(&game.user.0)
        .bind(source_text(game.source))
        .bind(&game.source_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(err)?;
        tx.commit().await.map_err(err)?;
        Ok(SavedGame {
            id: GameId(existing),
            is_new: false,
        })
    }

    async fn games(&self, user: &UserId, page: Page) -> Result<Vec<StoredGame>, StoreError> {
        let rows: Vec<GameRow> = sqlx::query_as(
            "SELECT id, user_id, source, source_game_id, white, black, my_color, result, \
             time_control, my_rating, played_at, pgn, opening_eco, white_elo, black_elo, termination, \
             speed, opening_family, origin \
             FROM games WHERE user_id = ? AND origin = 'own' ORDER BY id LIMIT ? OFFSET ?",
        )
        .bind(&user.0)
        .bind(i64::from(page.limit))
        .bind(i64::from(page.offset))
        .fetch_all(&self.pool)
        .await
        .map_err(|e| backend("cannot list games", e))?;
        let mut games = Vec::with_capacity(rows.len());
        for row in rows {
            games.push(self.stored(row).await?);
        }
        Ok(games)
    }

    async fn latest_games(&self, user: &UserId, limit: u32) -> Result<Vec<StoredGame>, StoreError> {
        let rows: Vec<GameRow> = sqlx::query_as(
            "SELECT id, user_id, source, source_game_id, white, black, my_color, result, \
             time_control, my_rating, played_at, pgn, opening_eco, white_elo, black_elo, termination, \
             speed, opening_family, origin \
             FROM games WHERE user_id = ? AND origin = 'own' \
             ORDER BY played_at DESC, id DESC LIMIT ?",
        )
        .bind(&user.0)
        .bind(i64::from(limit))
        .fetch_all(&self.pool)
        .await
        .map_err(|e| backend("cannot list the latest games", e))?;
        let mut games = Vec::with_capacity(rows.len());
        for row in rows {
            games.push(self.stored(row).await?);
        }
        Ok(games)
    }

    async fn game_cards(&self, user: &UserId, page: Page) -> Result<Vec<GameCardData>, StoreError> {
        self.cards_of(user, page, "own").await
    }

    async fn study_cards(
        &self,
        user: &UserId,
        page: Page,
    ) -> Result<coach_core::cards::StudyCards, StoreError> {
        let cards = self.cards_of(user, page, "study").await?;
        let total: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM games WHERE user_id = ? AND origin = 'study'")
                .bind(&user.0)
                .fetch_one(&self.pool)
                .await
                .map_err(|e| backend("cannot count the study games", e))?;
        Ok(coach_core::cards::StudyCards {
            total: count(total, "study game count")?,
            cards,
        })
    }

    async fn search_games(
        &self,
        user: &UserId,
        query: &coach_core::search::SearchQuery,
        page: Page,
    ) -> Result<coach_core::search::SearchResults, StoreError> {
        let filter = where_of(query);
        let origin = query.view.as_str();
        let cards = self.cards_where(user, page, origin, Some(&filter)).await?;
        let sql = format!(
            "SELECT COUNT(*) FROM games g \
             LEFT JOIN game_stats s ON s.game_id = g.id AND s.rules_version = ? \
             WHERE g.user_id = ? AND g.origin = ? AND {}",
            filter.sql
        );
        let mut count_query = sqlx::query_scalar::<_, i64>(&sql)
            .bind(i64::from(coach_core::cards::RULES_VERSION))
            .bind(&user.0)
            .bind(origin);
        for bind in &filter.binds {
            count_query = match bind {
                Bind::Text(t) => count_query.bind(t),
                Bind::Int(i) => count_query.bind(*i),
                Bind::Real(r) => count_query.bind(*r),
            };
        }
        let total = count_query
            .fetch_one(&self.pool)
            .await
            .map_err(|e| backend("cannot count the matching games", e))?;
        Ok(coach_core::search::SearchResults {
            total: count(total, "matching game count")?,
            cards,
        })
    }

    async fn save_game_stats(&self, game: GameId, stats: &GameStats) -> Result<(), StoreError> {
        if !self.game_exists(game, None).await? {
            return Err(StoreError::NotFound(format!("game {}", game.0)));
        }
        sqlx::query(
            "INSERT INTO game_stats (game_id, rules_version, white_accuracy, black_accuracy, \
             white_counts, black_counts, white_has, black_has, white_mistakes, black_mistakes) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?) \
             ON CONFLICT (game_id) DO UPDATE SET rules_version = excluded.rules_version, \
             white_accuracy = excluded.white_accuracy, black_accuracy = excluded.black_accuracy, \
             white_counts = excluded.white_counts, black_counts = excluded.black_counts, \
             white_has = excluded.white_has, black_has = excluded.black_has, \
             white_mistakes = excluded.white_mistakes, black_mistakes = excluded.black_mistakes",
        )
        .bind(game.0)
        .bind(i64::from(stats.rules_version))
        .bind(stats.white_accuracy)
        .bind(stats.black_accuracy)
        .bind(counts_text(&stats.white_counts))
        .bind(counts_text(&stats.black_counts))
        .bind(i64::from(stats.white_has))
        .bind(i64::from(stats.black_has))
        .bind(i64::from(coach_core::cards::mistake_count(
            &stats.white_counts,
        )))
        .bind(i64::from(coach_core::cards::mistake_count(
            &stats.black_counts,
        )))
        .execute(&self.pool)
        .await
        .map_err(|e| backend("cannot save the game stats", e))?;
        Ok(())
    }

    async fn game_stats(&self, game: GameId) -> Result<Option<GameStats>, StoreError> {
        let row = sqlx::query(
            "SELECT rules_version, white_accuracy, black_accuracy, white_counts, black_counts, \
             white_has, black_has FROM game_stats WHERE game_id = ?",
        )
        .bind(game.0)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| backend("cannot read the game stats", e))?;
        row.map(|r| {
            stats_from(StatsCols {
                rules_version: r.get(0),
                white_accuracy: r.get(1),
                black_accuracy: r.get(2),
                white_counts: r.get(3),
                black_counts: r.get(4),
                white_has: r.get(5),
                black_has: r.get(6),
            })
        })
        .transpose()
    }

    async fn games_needing_stats(
        &self,
        rules_version: u32,
        limit: u32,
    ) -> Result<Vec<(GameId, StoredGame)>, StoreError> {
        let rows: Vec<GameRow> = sqlx::query_as(
            "SELECT g.id, g.user_id, g.source, g.source_game_id, g.white, g.black, g.my_color, \
             g.result, g.time_control, g.my_rating, g.played_at, g.pgn, g.opening_eco, g.white_elo, \
             g.black_elo, g.termination, g.speed, g.opening_family, g.origin \
             FROM games g LEFT JOIN game_stats s ON s.game_id = g.id \
             WHERE g.analysis_version >= ? AND (s.game_id IS NULL OR s.rules_version <> ?) \
             ORDER BY g.id LIMIT ?",
        )
        .bind(i64::from(ANALYSIS_VERSION))
        .bind(i64::from(rules_version))
        .bind(i64::from(limit))
        .fetch_all(&self.pool)
        .await
        .map_err(|e| backend("cannot list the games without stats", e))?;
        let mut games = Vec::with_capacity(rows.len());
        for row in rows {
            let id = GameId(row.id);
            games.push((id, self.stored(row).await?));
        }
        Ok(games)
    }

    async fn save_move_facts(
        &self,
        game: GameId,
        version: u32,
        facts: &[MoveFacts],
    ) -> Result<(), StoreError> {
        if !self.game_exists(game, None).await? {
            return Err(StoreError::NotFound(format!("game {}", game.0)));
        }
        let err = |e| backend("cannot save the move facts", e);
        let mut tx = self.write().await.map_err(err)?;
        sqlx::query("DELETE FROM move_facts WHERE game_id = ?")
            .bind(game.0)
            .execute(&mut *tx)
            .await
            .map_err(err)?;
        for f in facts {
            sqlx::query(
                "INSERT INTO move_facts (game_id, ply, facts_version, piece, kinds, phase, \
                 clock_share, gap, difficulty, only_move, reason, turning_point, themes) \
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(game.0)
            .bind(i64::from(f.ply))
            .bind(i64::from(version))
            .bind(f.piece.name())
            .bind(i64::from(f.kinds.bits()))
            .bind(f.phase.name())
            .bind(f.clock_share)
            .bind(f.gap)
            .bind(i64::from(f.difficulty))
            .bind(f.only_move)
            .bind(f.reason.map(MistakeReason::name))
            .bind(f.turning_point)
            .bind(i64::from(f.themes))
            .execute(&mut *tx)
            .await
            .map_err(err)?;
        }
        tx.commit().await.map_err(err)
    }

    async fn move_facts(&self, game: GameId) -> Result<Vec<MoveFacts>, StoreError> {
        let rows = sqlx::query(
            "SELECT ply, piece, kinds, phase, clock_share, gap, difficulty, only_move, reason, \
             turning_point, themes FROM move_facts WHERE game_id = ? ORDER BY ply",
        )
        .bind(game.0)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| backend("cannot read the move facts", e))?;
        rows.into_iter()
            .map(|r| {
                fact_from(FactCols {
                    ply: r.get(0),
                    piece: r.get(1),
                    kinds: r.get(2),
                    phase: r.get(3),
                    clock_share: r.get(4),
                    gap: r.get(5),
                    difficulty: r.get(6),
                    only_move: r.get(7),
                    reason: r.get(8),
                    turning_point: r.get(9),
                    themes: r.get(10),
                })
            })
            .collect()
    }

    async fn games_needing_facts(
        &self,
        version: u32,
        limit: u32,
    ) -> Result<Vec<(GameId, StoredGame)>, StoreError> {
        let rows: Vec<GameRow> = sqlx::query_as(
            "SELECT g.id, g.user_id, g.source, g.source_game_id, g.white, g.black, g.my_color, \
             g.result, g.time_control, g.my_rating, g.played_at, g.pgn, g.opening_eco, g.white_elo, \
             g.black_elo, g.termination, g.speed, g.opening_family, g.origin \
             FROM games g WHERE g.analysis_version >= ? AND NOT EXISTS \
             (SELECT 1 FROM move_facts f WHERE f.game_id = g.id AND f.facts_version = ?) \
             ORDER BY g.id",
        )
        .bind(i64::from(ANALYSIS_VERSION))
        .bind(i64::from(version))
        .fetch_all(&self.pool)
        .await
        .map_err(|e| backend("cannot list the games without facts", e))?;
        // the limit is applied to the games that can be read: a damaged one is left out with a
        // warning, and must not fill the batch or keep the database from opening (B-155)
        let mut games = Vec::new();
        for row in rows {
            if games.len() >= limit as usize {
                break;
            }
            let id = GameId(row.id);
            match self.stored(row).await {
                Ok(game) => games.push((id, game)),
                Err(e) => tracing::warn!(game = id.0, error = %e, "no move facts for this game"),
            }
        }
        Ok(games)
    }

    async fn games_without_details(
        &self,
        limit: u32,
    ) -> Result<Vec<(GameId, StoredGame)>, StoreError> {
        let rows: Vec<GameRow> = sqlx::query_as(
            "SELECT id, user_id, source, source_game_id, white, black, my_color, result, \
             time_control, my_rating, played_at, pgn, opening_eco, white_elo, black_elo, \
             termination, speed, opening_family, origin \
             FROM games WHERE termination IS NULL ORDER BY id LIMIT ?",
        )
        .bind(i64::from(limit))
        .fetch_all(&self.pool)
        .await
        .map_err(|e| backend("cannot list the games without details", e))?;
        let mut games = Vec::with_capacity(rows.len());
        for row in rows {
            let id = GameId(row.id);
            games.push((id, self.stored(row).await?));
        }
        Ok(games)
    }

    async fn set_game_details(&self, game: GameId, d: &GameDetails) -> Result<(), StoreError> {
        let done = sqlx::query(
            "UPDATE games SET white_elo = ?, black_elo = ?, termination = ?, speed = ?, \
             opening_family = ? WHERE id = ?",
        )
        .bind(d.white_elo.map(i64::from))
        .bind(d.black_elo.map(i64::from))
        .bind(d.termination.as_str())
        .bind(d.speed.as_str())
        .bind(&d.opening_family)
        .bind(game.0)
        .execute(&self.pool)
        .await
        .map_err(|e| backend("cannot save the game details", e))?;
        if done.rows_affected() == 0 {
            return Err(StoreError::NotFound(format!("game {}", game.0)));
        }
        Ok(())
    }

    async fn games_with_unchecked_code(
        &self,
        limit: u32,
    ) -> Result<Vec<(GameId, StoredGame)>, StoreError> {
        let rows: Vec<GameRow> = sqlx::query_as(
            "SELECT id, user_id, source, source_game_id, white, black, my_color, result, \
             time_control, my_rating, played_at, pgn, opening_eco, white_elo, black_elo, \
             termination, speed, opening_family, origin \
             FROM games WHERE eco_checked = 0 ORDER BY id LIMIT ?",
        )
        .bind(i64::from(limit))
        .fetch_all(&self.pool)
        .await
        .map_err(|e| backend("cannot list the games without a checked code", e))?;
        let mut games = Vec::with_capacity(rows.len());
        for row in rows {
            let id = GameId(row.id);
            games.push((id, self.stored(row).await?));
        }
        Ok(games)
    }

    async fn set_opening_code(&self, game: GameId, code: Option<&str>) -> Result<(), StoreError> {
        let done = sqlx::query("UPDATE games SET opening_eco = ?, eco_checked = 1 WHERE id = ?")
            .bind(code)
            .bind(game.0)
            .execute(&self.pool)
            .await
            .map_err(|e| backend("cannot save the opening code", e))?;
        if done.rows_affected() == 0 {
            return Err(StoreError::NotFound(format!("game {}", game.0)));
        }
        Ok(())
    }

    async fn sync_state(
        &self,
        user: &UserId,
        source: SourceName,
    ) -> Result<Option<SyncState>, StoreError> {
        let row = sqlx::query(
            "SELECT username, last_played_at FROM sync_state WHERE user_id = ? AND source = ?",
        )
        .bind(&user.0)
        .bind(source_text(source))
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| backend("cannot read the sync state", e))?;
        row.map(|r| {
            Ok(SyncState {
                source,
                username: r.get(0),
                last_played_at: time_from(r.get(1))?,
            })
        })
        .transpose()
    }

    async fn set_sync_state(&self, user: &UserId, state: &SyncState) -> Result<(), StoreError> {
        sqlx::query(
            "INSERT INTO sync_state (user_id, source, username, last_played_at) VALUES (?, ?, ?, ?) \
             ON CONFLICT (user_id, source) DO UPDATE SET \
             username = excluded.username, last_played_at = excluded.last_played_at",
        )
        .bind(&user.0)
        .bind(source_text(state.source))
        .bind(&state.username)
        .bind(state.last_played_at.unix_timestamp())
        .execute(&self.pool)
        .await
        .map_err(|e| backend("cannot save the sync state", e))?;
        Ok(())
    }

    async fn game_ids(&self, user: &UserId) -> Result<Vec<GameId>, StoreError> {
        let ids: Vec<i64> = sqlx::query_scalar(
            "SELECT id FROM games WHERE user_id = ? AND origin = 'own' ORDER BY id",
        )
        .bind(&user.0)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| backend("cannot list game ids", e))?;
        Ok(ids.into_iter().map(GameId).collect())
    }

    async fn game(&self, user: &UserId, id: GameId) -> Result<StoredGame, StoreError> {
        let row: Option<GameRow> = sqlx::query_as(
            "SELECT id, user_id, source, source_game_id, white, black, my_color, result, \
             time_control, my_rating, played_at, pgn, opening_eco, white_elo, black_elo, termination, \
             speed, opening_family, origin \
             FROM games WHERE id = ? AND user_id = ?",
        )
        .bind(id.0)
        .bind(&user.0)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| backend("cannot read the game", e))?;
        match row {
            Some(row) => self.stored(row).await,
            None => Err(StoreError::NotFound(format!("game {}", id.0))),
        }
    }

    async fn save_ply_evals(&self, game: GameId, evals: &[PlyEval]) -> Result<(), StoreError> {
        if !self.game_exists(game, None).await? {
            return Err(StoreError::NotFound(format!("game {}", game.0)));
        }
        let err = |e| backend("cannot save the evals", e);
        let mut tx = self.write().await.map_err(err)?;
        for e in evals {
            let (cp, mate) = eval_columns(e.eval);
            let (second_cp, second_mate) = e.second.map_or((None, None), eval_columns);
            sqlx::query(
                "INSERT INTO ply_evals (game_id, ply, eval_white_cp, mate_white, best_uci, pv, \
                 second_best_uci, depth, label, second_cp, second_mate, grade, with_history) \
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) \
                 ON CONFLICT (game_id, ply) DO UPDATE SET eval_white_cp = excluded.eval_white_cp, \
                 mate_white = excluded.mate_white, best_uci = excluded.best_uci, pv = excluded.pv, \
                 second_best_uci = excluded.second_best_uci, depth = excluded.depth, \
                 label = excluded.label, second_cp = excluded.second_cp, \
                 second_mate = excluded.second_mate, grade = excluded.grade, \
                 with_history = excluded.with_history",
            )
            .bind(game.0)
            .bind(i64::from(e.ply))
            .bind(cp)
            .bind(mate)
            .bind(&e.best_uci)
            .bind(e.pv.join(" "))
            .bind(&e.second_best_uci)
            .bind(i64::from(e.depth))
            .bind(e.label.map(label_text))
            .bind(second_cp)
            .bind(second_mate)
            .bind(e.grade.map(grade_text))
            .bind(e.with_history)
            .execute(&mut *tx)
            .await
            .map_err(err)?;
        }
        tx.commit().await.map_err(err)
    }

    async fn ply_evals(&self, game: GameId) -> Result<Vec<PlyEval>, StoreError> {
        let rows = sqlx::query(
            "SELECT ply, eval_white_cp, mate_white, best_uci, pv, second_best_uci, depth, label, \
             second_cp, second_mate, grade, with_history \
             FROM ply_evals WHERE game_id = ? ORDER BY ply",
        )
        .bind(game.0)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| backend("cannot read the evals", e))?;
        rows.into_iter()
            .map(|r| {
                let cp: Option<i64> = r.get(1);
                let mate: Option<i64> = r.get(2);
                let eval = eval_from(cp, mate);
                let pv: Option<String> = r.get(4);
                let depth: Option<i64> = r.get(6);
                let label: Option<String> = r.get(7);
                let second = eval_from(r.get(8), r.get(9));
                let grade: Option<String> = r.get(10);
                Ok(PlyEval {
                    ply: u32::try_from(r.get::<i64, _>(0))
                        .map_err(|e| backend("bad ply in the database", e))?,
                    eval: eval.ok_or_else(|| {
                        StoreError::Backend("bad eval row in the database".into())
                    })?,
                    best_uci: r.get(3),
                    pv: pv
                        .unwrap_or_default()
                        .split_whitespace()
                        .map(str::to_owned)
                        .collect(),
                    second_best_uci: r.get(5),
                    second,
                    grade: grade.as_deref().map(grade_from).transpose()?,
                    depth: u8::try_from(depth.unwrap_or(0))
                        .map_err(|e| backend("bad depth in the database", e))?,
                    label: label.as_deref().map(label_from).transpose()?,
                    with_history: r.get(11),
                })
            })
            .collect()
    }

    async fn human_search(
        &self,
        key: &str,
        depth: u8,
        nodes: u64,
    ) -> Result<Option<Vec<MapLine>>, StoreError> {
        let text: Option<String> = sqlx::query_scalar(
            "SELECT lines FROM human_searches WHERE position = ? AND depth = ? AND nodes = ?",
        )
        .bind(key)
        .bind(i64::from(depth))
        .bind(i64::try_from(nodes).unwrap_or(i64::MAX))
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| backend("cannot read the saved search", e))?;
        text.map(|t| {
            coach_core::human::parse_lines(&t)
                .ok_or_else(|| StoreError::Backend("bad saved search in the database".into()))
        })
        .transpose()
    }

    async fn save_human_search(
        &self,
        key: &str,
        depth: u8,
        nodes: u64,
        lines: &[MapLine],
    ) -> Result<(), StoreError> {
        sqlx::query(
            "INSERT INTO human_searches (position, depth, nodes, lines) VALUES (?, ?, ?, ?) \
             ON CONFLICT (position, depth, nodes) DO UPDATE SET lines = excluded.lines",
        )
        .bind(key)
        .bind(i64::from(depth))
        .bind(i64::try_from(nodes).unwrap_or(i64::MAX))
        .bind(coach_core::human::lines_text(lines))
        .execute(&self.pool)
        .await
        .map_err(|e| backend("cannot save the search", e))?;
        Ok(())
    }

    async fn human_profile(&self, user: &UserId) -> Result<Option<String>, StoreError> {
        sqlx::query_scalar("SELECT profile FROM human_profiles WHERE user_id = ?")
            .bind(&user.0)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| backend("cannot read the profile", e))
    }

    async fn save_human_profile(&self, user: &UserId, profile: &str) -> Result<(), StoreError> {
        sqlx::query(
            "INSERT INTO human_profiles (user_id, profile, updated_at) VALUES (?, ?, ?) \
             ON CONFLICT (user_id) DO UPDATE SET profile = excluded.profile, \
             updated_at = excluded.updated_at",
        )
        .bind(&user.0)
        .bind(profile)
        .bind(time::OffsetDateTime::now_utc().unix_timestamp())
        .execute(&self.pool)
        .await
        .map_err(|e| backend("cannot save the profile", e))?;
        Ok(())
    }

    async fn human2_profile(
        &self,
        user: &UserId,
        bot: SpeedBot,
    ) -> Result<Option<String>, StoreError> {
        sqlx::query_scalar("SELECT profile FROM human2_profiles WHERE user_id = ? AND speed = ?")
            .bind(&user.0)
            .bind(bot.as_str())
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| backend("cannot read the profile", e))
    }

    async fn save_human2_profile(
        &self,
        user: &UserId,
        bot: SpeedBot,
        profile: &str,
    ) -> Result<(), StoreError> {
        sqlx::query(
            "INSERT INTO human2_profiles (user_id, speed, profile, updated_at) VALUES (?, ?, ?, ?) \
             ON CONFLICT (user_id, speed) DO UPDATE SET profile = excluded.profile, \
             updated_at = excluded.updated_at",
        )
        .bind(&user.0)
        .bind(bot.as_str())
        .bind(profile)
        .bind(time::OffsetDateTime::now_utc().unix_timestamp())
        .execute(&self.pool)
        .await
        .map_err(|e| backend("cannot save the profile", e))?;
        Ok(())
    }

    async fn move_map(&self, key: &str, depth: u8) -> Result<Option<Vec<MapLine>>, StoreError> {
        let rows = sqlx::query(
            "SELECT uci, eval_white_cp, mate_white, pv FROM move_maps \
             WHERE position = ? AND depth = ? ORDER BY idx",
        )
        .bind(key)
        .bind(i64::from(depth))
        .fetch_all(&self.pool)
        .await
        .map_err(|e| backend("cannot read the move map", e))?;
        if rows.is_empty() {
            return Ok(None);
        }
        rows.into_iter()
            .map(|r| {
                let pv: String = r.get(3);
                Ok(MapLine {
                    uci: r.get(0),
                    eval: eval_from(r.get(1), r.get(2)).ok_or_else(|| {
                        StoreError::Backend("bad eval row in the move map".into())
                    })?,
                    pv: pv.split_whitespace().map(str::to_owned).collect(),
                })
            })
            .collect::<Result<Vec<_>, StoreError>>()
            .map(Some)
    }

    async fn save_move_map(
        &self,
        key: &str,
        depth: u8,
        lines: &[MapLine],
    ) -> Result<(), StoreError> {
        let err = |e| backend("cannot save the move map", e);
        let mut tx = self.write().await.map_err(err)?;
        sqlx::query("DELETE FROM move_maps WHERE position = ? AND depth = ?")
            .bind(key)
            .bind(i64::from(depth))
            .execute(&mut *tx)
            .await
            .map_err(err)?;
        for (idx, line) in lines.iter().enumerate() {
            let (cp, mate) = eval_columns(line.eval);
            sqlx::query(
                "INSERT INTO move_maps (position, depth, idx, uci, eval_white_cp, mate_white, pv) \
                 VALUES (?, ?, ?, ?, ?, ?, ?)",
            )
            .bind(key)
            .bind(i64::from(depth))
            .bind(i64::try_from(idx).unwrap_or(i64::MAX))
            .bind(&line.uci)
            .bind(cp)
            .bind(mate)
            .bind(line.pv.join(" "))
            .execute(&mut *tx)
            .await
            .map_err(err)?;
        }
        tx.commit().await.map_err(err)
    }

    async fn games_to_analyse(&self, user: &UserId) -> Result<Vec<QueuedGame>, StoreError> {
        self.queue_of(user, "own", None).await
    }

    async fn games_to_analyse_newest(
        &self,
        user: &UserId,
        newest: Option<u32>,
    ) -> Result<Vec<QueuedGame>, StoreError> {
        self.queue_of(user, "own", newest).await
    }

    async fn study_to_analyse(&self, user: &UserId) -> Result<Vec<QueuedGame>, StoreError> {
        self.queue_of(user, "study", None).await
    }

    async fn engine_to_analyse(&self, user: &UserId) -> Result<Vec<QueuedGame>, StoreError> {
        self.queue_of(user, "engine", None).await
    }

    async fn save_engine_game(
        &self,
        user: &UserId,
        game: GameId,
        info: &coach_core::play::EngineGameInfo,
    ) -> Result<(), StoreError> {
        let ours: Option<i64> = sqlx::query_scalar(
            "SELECT id FROM games WHERE id = ? AND user_id = ? AND origin = 'engine'",
        )
        .bind(game.0)
        .bind(&user.0)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| backend("cannot look up the engine game", e))?;
        if ours.is_none() {
            return Err(StoreError::NotFound(format!("engine game {}", game.0)));
        }
        sqlx::query(
            "INSERT INTO engine_games (game_id, level, mode, start_fen, ended_by, helpers, \
             hints, undos, book_line, book_moves, human_engine, from_game, from_ply) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) \
             ON CONFLICT (game_id) DO UPDATE SET level = excluded.level, mode = excluded.mode, \
             start_fen = excluded.start_fen, ended_by = excluded.ended_by, \
             helpers = excluded.helpers, hints = excluded.hints, undos = excluded.undos, \
             book_line = excluded.book_line, book_moves = excluded.book_moves, \
             human_engine = excluded.human_engine, from_game = excluded.from_game, \
             from_ply = excluded.from_ply",
        )
        .bind(game.0)
        .bind(i64::from(info.level))
        .bind(info.mode.as_str())
        .bind(&info.start_fen)
        .bind(info.ended_by.as_str())
        .bind(crate::rows::helpers_text(&info.custom))
        .bind(i64::from(info.hints))
        .bind(i64::from(info.undos))
        .bind(&info.book_line)
        .bind(&info.book_moves)
        .bind(info.human_engine.map(|e| e.as_str()))
        .bind(info.from_game.map(|g| g.0))
        .bind(info.from_ply.map(i64::from))
        .execute(&self.pool)
        .await
        .map_err(|e| backend("cannot save the engine game", e))?;
        Ok(())
    }

    async fn engine_game(
        &self,
        user: &UserId,
        game: GameId,
    ) -> Result<Option<coach_core::play::EngineGameInfo>, StoreError> {
        let row = sqlx::query(
            "SELECT e.level, e.mode, e.start_fen, e.ended_by, e.helpers, e.hints, e.undos, e.book_line, \
             e.book_moves, e.human_engine, e.from_game, e.from_ply \
             FROM engine_games e \
             JOIN games g ON g.id = e.game_id WHERE e.game_id = ? AND g.user_id = ?",
        )
        .bind(game.0)
        .bind(&user.0)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| backend("cannot read the engine game", e))?;
        row.map(|r| {
            crate::rows::engine_info_from(crate::rows::EngineCols {
                level: r.get(0),
                mode: r.get(1),
                start_fen: r.get(2),
                ended_by: r.get(3),
                helpers: r.get(4),
                hints: r.get(5),
                undos: r.get(6),
                book_line: r.get(7),
                book_moves: r.get(8),
                human_engine: r.get(9),
                from_game: r.get(10),
                from_ply: r.get(11),
            })
        })
        .transpose()
    }

    async fn engine_games_from(
        &self,
        user: &UserId,
        game: GameId,
    ) -> Result<Vec<coach_core::play::PlayedFrom>, StoreError> {
        let rows = sqlx::query(
            "SELECT e.game_id, e.from_ply, e.level, g.my_color, g.result, g.played_at \
             FROM engine_games e JOIN games g ON g.id = e.game_id \
             JOIN games src ON src.id = e.from_game AND src.user_id = g.user_id \
             WHERE e.from_game = ? AND g.user_id = ? AND g.origin = 'engine' \
                  AND g.my_color IS NOT NULL AND e.from_ply IS NOT NULL \
             ORDER BY e.from_ply, g.played_at, g.id",
        )
        .bind(game.0)
        .bind(&user.0)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| backend("cannot list the games played from a game", e))?;
        rows.into_iter()
            .map(|r| {
                crate::rows::played_from_from(
                    r.get(0),
                    r.get(1),
                    r.get(2),
                    r.get(3),
                    r.get(4),
                    r.get(5),
                )
            })
            .collect()
    }

    async fn engine_results(
        &self,
        user: &UserId,
        limit: u32,
    ) -> Result<Vec<coach_core::play::EngineResult>, StoreError> {
        let rows = sqlx::query(
            "SELECT e.level, g.my_color, g.result, g.played_at FROM engine_games e \
             JOIN games g ON g.id = e.game_id \
             WHERE g.user_id = ? AND g.origin = 'engine' AND g.my_color IS NOT NULL \
             ORDER BY g.played_at DESC, g.id DESC LIMIT ?",
        )
        .bind(&user.0)
        .bind(i64::from(limit))
        .fetch_all(&self.pool)
        .await
        .map_err(|e| backend("cannot read the engine results", e))?;
        rows.into_iter()
            .map(|r| crate::rows::engine_result_from(r.get(0), r.get(1), r.get(2), r.get(3)))
            .collect()
    }

    async fn save_live_game(&self, user: &UserId, state: &str) -> Result<(), StoreError> {
        sqlx::query(
            "INSERT INTO live_game (user_id, state, updated_at) VALUES (?, ?, ?) \
             ON CONFLICT (user_id) DO UPDATE SET state = excluded.state, updated_at = excluded.updated_at",
        )
        .bind(&user.0)
        .bind(state)
        .bind(time::OffsetDateTime::now_utc().unix_timestamp())
        .execute(&self.pool)
        .await
        .map_err(|e| backend("cannot save the game in progress", e))?;
        Ok(())
    }

    async fn live_game(&self, user: &UserId) -> Result<Option<String>, StoreError> {
        sqlx::query_scalar("SELECT state FROM live_game WHERE user_id = ?")
            .bind(&user.0)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| backend("cannot read the game in progress", e))
    }

    async fn delete_live_game(&self, user: &UserId) -> Result<(), StoreError> {
        sqlx::query("DELETE FROM live_game WHERE user_id = ?")
            .bind(&user.0)
            .execute(&self.pool)
            .await
            .map_err(|e| backend("cannot delete the game in progress", e))?;
        Ok(())
    }

    async fn set_analysis_version(
        &self,
        user: &UserId,
        game: GameId,
        version: u8,
    ) -> Result<(), StoreError> {
        let done =
            sqlx::query("UPDATE games SET analysis_version = ? WHERE id = ? AND user_id = ?")
                .bind(i64::from(version))
                .bind(game.0)
                .bind(&user.0)
                .execute(&self.pool)
                .await
                .map_err(|e| backend("cannot save the analysis version", e))?;
        if done.rows_affected() == 0 {
            return Err(StoreError::NotFound(format!("game {}", game.0)));
        }
        Ok(())
    }

    async fn analysis_counts(&self, user: &UserId) -> Result<AnalysisCounts, StoreError> {
        let rows = sqlx::query(
            "SELECT analysis_version, COUNT(*) FROM games WHERE user_id = ? AND origin = 'own' \
             GROUP BY analysis_version",
        )
        .bind(&user.0)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| backend("cannot count the analysed games", e))?;
        let mut counts = AnalysisCounts::default();
        for r in rows {
            let n = count(r.get::<i64, _>(1), "game count")?;
            match r.get::<i64, _>(0) {
                0 => counts.never += n,
                1 => counts.v1 += n,
                _ => counts.v2 += n,
            }
        }
        Ok(counts)
    }

    async fn add_review(&self, user: &UserId, item: ReviewItem) -> Result<(), StoreError> {
        if !self.game_exists(item.game, Some(user)).await? {
            return Err(StoreError::NotFound(format!("game {}", item.game.0)));
        }
        sqlx::query(
            "INSERT INTO reviews (user_id, item_type, item_id, due_on, interval_days, ease, reps, \
             misses) VALUES (?, 'ply', ?, ?, ?, ?, ?, ?) \
             ON CONFLICT (user_id, item_type, item_id) DO UPDATE SET due_on = excluded.due_on, \
             interval_days = excluded.interval_days, ease = excluded.ease, reps = excluded.reps, \
             misses = excluded.misses",
        )
        .bind(&user.0)
        .bind(review_key(item.game, item.ply))
        .bind(date_text(item.due))
        .bind(i64::from(item.interval_days))
        .bind(item.ease)
        .bind(i64::from(item.reps))
        .bind(i64::from(item.misses))
        .execute(&self.pool)
        .await
        .map_err(|e| backend("cannot save the review", e))?;
        Ok(())
    }

    async fn due_reviews(&self, user: &UserId, today: Date) -> Result<Vec<ReviewItem>, StoreError> {
        let rows = sqlx::query(&format!(
            "{REVIEW_SELECT} WHERE user_id = ? AND item_type = 'ply' AND due_on <= ? \
             AND CAST(substr(item_id, 1, instr(item_id, ':') - 1) AS INTEGER) \
                 NOT IN (SELECT id FROM games WHERE origin <> 'own') \
             ORDER BY due_on, rowid"
        ))
        .bind(&user.0)
        .bind(date_text(today))
        .fetch_all(&self.pool)
        .await
        .map_err(|e| backend("cannot read the reviews", e))?;
        rows.iter().map(review_from_row).collect()
    }

    async fn review(
        &self,
        user: &UserId,
        game: GameId,
        ply: u32,
    ) -> Result<Option<ReviewItem>, StoreError> {
        let row = sqlx::query(&format!(
            "{REVIEW_SELECT} WHERE user_id = ? AND item_type = 'ply' AND item_id = ?"
        ))
        .bind(&user.0)
        .bind(review_key(game, ply))
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| backend("cannot read the review", e))?;
        row.as_ref().map(review_from_row).transpose()
    }

    async fn save_endgame_attempt(
        &self,
        user: &UserId,
        attempt: &Attempt,
    ) -> Result<(), StoreError> {
        self.own_game(user, attempt.game).await?;
        sqlx::query(
            "INSERT INTO endgame_attempts (user_id, game_id, ply, result, moves, played_at) \
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(&user.0)
        .bind(attempt.game.0)
        .bind(i64::from(attempt.ply))
        .bind(attempt.result.as_str())
        .bind(attempt.moves.join(" "))
        .bind(attempt.played_at.unix_timestamp())
        .execute(&self.pool)
        .await
        .map_err(|e| backend("cannot save the drill attempt", e))?;
        Ok(())
    }

    async fn endgame_attempts(&self, user: &UserId) -> Result<Vec<Attempt>, StoreError> {
        let rows = sqlx::query(
            "SELECT game_id, ply, result, moves, played_at FROM endgame_attempts \
             WHERE user_id = ? ORDER BY played_at, id",
        )
        .bind(&user.0)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| backend("cannot read the drill attempts", e))?;
        rows.iter()
            .map(|r| attempt_from(r.get(0), r.get(1), r.get(2), r.get(3), r.get(4)))
            .collect()
    }

    async fn save_endgame_review(&self, user: &UserId, item: ReviewItem) -> Result<(), StoreError> {
        self.own_game(user, item.game).await?;
        sqlx::query(
            "INSERT INTO reviews (user_id, item_type, item_id, due_on, interval_days, ease, reps, \
             misses) VALUES (?, 'endgame', ?, ?, ?, ?, ?, ?) \
             ON CONFLICT (user_id, item_type, item_id) DO UPDATE SET due_on = excluded.due_on, \
             interval_days = excluded.interval_days, ease = excluded.ease, reps = excluded.reps, \
             misses = excluded.misses",
        )
        .bind(&user.0)
        .bind(review_key(item.game, item.ply))
        .bind(date_text(item.due))
        .bind(i64::from(item.interval_days))
        .bind(item.ease)
        .bind(i64::from(item.reps))
        .bind(i64::from(item.misses))
        .execute(&self.pool)
        .await
        .map_err(|e| backend("cannot save the drill review", e))?;
        Ok(())
    }

    async fn endgame_reviews(&self, user: &UserId) -> Result<Vec<ReviewItem>, StoreError> {
        let rows = sqlx::query(&format!(
            "{REVIEW_SELECT} WHERE user_id = ? AND item_type = 'endgame' ORDER BY item_id"
        ))
        .bind(&user.0)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| backend("cannot read the drill reviews", e))?;
        rows.iter().map(review_from_row).collect()
    }

    async fn save_line_review(
        &self,
        user: &UserId,
        id: &str,
        item: ReviewItem,
    ) -> Result<(), StoreError> {
        sqlx::query(
            "INSERT INTO reviews (user_id, item_type, item_id, due_on, interval_days, ease, reps, \
             misses) VALUES (?, 'line', ?, ?, ?, ?, ?, ?) \
             ON CONFLICT (user_id, item_type, item_id) DO UPDATE SET due_on = excluded.due_on, \
             interval_days = excluded.interval_days, ease = excluded.ease, reps = excluded.reps, \
             misses = excluded.misses",
        )
        .bind(&user.0)
        .bind(id)
        .bind(date_text(item.due))
        .bind(i64::from(item.interval_days))
        .bind(item.ease)
        .bind(i64::from(item.reps))
        .bind(i64::from(item.misses))
        .execute(&self.pool)
        .await
        .map_err(|e| backend("cannot save the line review", e))?;
        Ok(())
    }

    async fn line_reviews(&self, user: &UserId) -> Result<Vec<(String, ReviewItem)>, StoreError> {
        let rows = sqlx::query(&format!(
            "{REVIEW_SELECT} WHERE user_id = ? AND item_type = 'line' ORDER BY item_id"
        ))
        .bind(&user.0)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| backend("cannot read the line reviews", e))?;
        rows.iter()
            .map(|r| {
                let item = ReviewItem {
                    game: GameId(0),
                    ply: 0,
                    due: date_from(&r.get::<String, _>(1))?,
                    interval_days: count(r.get(2), "interval")?,
                    ease: r.get(3),
                    reps: count(r.get(4), "repetition count")?,
                    misses: count(r.get(5), "miss count")?,
                };
                Ok((r.get::<String, _>(0), item))
            })
            .collect()
    }

    async fn mark_reviewed(
        &self,
        user: &UserId,
        game: GameId,
        day: Date,
    ) -> Result<(), StoreError> {
        self.own_game(user, game).await?;
        sqlx::query(
            "INSERT INTO reviewed_games (user_id, game_id, day) VALUES (?, ?, ?) \
             ON CONFLICT (user_id, game_id) DO NOTHING",
        )
        .bind(&user.0)
        .bind(game.0)
        .bind(date_text(day))
        .execute(&self.pool)
        .await
        .map_err(|e| backend("cannot note the reviewed game", e))?;
        Ok(())
    }

    async fn set_star(&self, user: &UserId, game: GameId, on: bool) -> Result<(), StoreError> {
        if !self.game_exists(game, Some(user)).await? {
            return Err(StoreError::NotFound(format!("game {}", game.0)));
        }
        let sql = if on {
            "INSERT INTO starred_games (user_id, game_id) VALUES (?, ?) ON CONFLICT DO NOTHING"
        } else {
            "DELETE FROM starred_games WHERE user_id = ? AND game_id = ?"
        };
        sqlx::query(sql)
            .bind(&user.0)
            .bind(game.0)
            .execute(&self.pool)
            .await
            .map_err(|e| backend("cannot keep the star", e))?;
        Ok(())
    }

    async fn starred_games(&self, user: &UserId) -> Result<Vec<GameId>, StoreError> {
        let rows =
            sqlx::query("SELECT game_id FROM starred_games WHERE user_id = ? ORDER BY game_id")
                .bind(&user.0)
                .fetch_all(&self.pool)
                .await
                .map_err(|e| backend("cannot read the starred games", e))?;
        Ok(rows.iter().map(|r| GameId(r.get::<i64, _>(0))).collect())
    }

    async fn delete_game(&self, user: &UserId, game: GameId) -> Result<(), StoreError> {
        let err = |e| backend("cannot delete the game", e);
        let mut tx = self.write().await.map_err(err)?;
        let row =
            sqlx::query("SELECT source, source_game_id FROM games WHERE id = ? AND user_id = ?")
                .bind(game.0)
                .bind(&user.0)
                .fetch_optional(&mut *tx)
                .await
                .map_err(err)?
                .ok_or_else(|| StoreError::NotFound(format!("game {}", game.0)))?;
        let source: String = row.get(0);
        let source_id: String = row.get(1);
        // puzzle and drill reviews are keyed "game:ply" and have no foreign key to follow
        sqlx::query(
            "DELETE FROM reviews WHERE user_id = ? AND item_type IN ('ply', 'endgame') \
             AND item_id LIKE ?",
        )
        .bind(&user.0)
        .bind(format!("{}:%", game.0))
        .execute(&mut *tx)
        .await
        .map_err(err)?;
        sqlx::query("DELETE FROM puzzle_tries WHERE user_id = ? AND item_id LIKE ?")
            .bind(&user.0)
            .bind(format!("{}:%", game.0))
            .execute(&mut *tx)
            .await
            .map_err(err)?;
        sqlx::query("DELETE FROM games WHERE id = ? AND user_id = ?")
            .bind(game.0)
            .bind(&user.0)
            .execute(&mut *tx)
            .await
            .map_err(err)?;
        if source == "lichess" || source == "chesscom" {
            sqlx::query(
                "INSERT INTO deleted_games (user_id, source, source_game_id) VALUES (?, ?, ?) \
                 ON CONFLICT (user_id, source, source_game_id) DO NOTHING",
            )
            .bind(&user.0)
            .bind(&source)
            .bind(&source_id)
            .execute(&mut *tx)
            .await
            .map_err(err)?;
        }
        tx.commit().await.map_err(err)?;
        Ok(())
    }

    async fn day_puzzles(
        &self,
        user: &UserId,
        day: Date,
    ) -> Result<Option<Vec<PuzzleId>>, StoreError> {
        let rows = sqlx::query(
            "SELECT d.puzzle_id FROM day_puzzles d JOIN puzzles p ON p.id = d.puzzle_id WHERE d.user_id = ? AND d.day = ? ORDER BY d.position",
        )
        .bind(&user.0)
        .bind(date_text(day))
        .fetch_all(&self.pool)
        .await
        .map_err(|e| backend("cannot read the puzzles of the day", e))?;
        let ids: Vec<PuzzleId> = rows.iter().map(|r| PuzzleId(r.get::<i64, _>(0))).collect();
        Ok((!ids.is_empty()).then_some(ids))
    }

    async fn keep_day_puzzles(
        &self,
        user: &UserId,
        day: Date,
        ids: &[PuzzleId],
    ) -> Result<(), StoreError> {
        for id in ids {
            let own = sqlx::query("SELECT 1 FROM puzzles WHERE id = ? AND user_id = ?")
                .bind(id.0)
                .bind(&user.0)
                .fetch_optional(&self.pool)
                .await
                .map_err(|e| backend("cannot check a puzzle of the day", e))?;
            if own.is_none() {
                return Err(StoreError::NotFound(format!("puzzle {}", id.0)));
            }
        }
        let mut tx = self
            .write()
            .await
            .map_err(|e| backend("cannot keep the puzzles of the day", e))?;
        let kept: i64 =
            sqlx::query("SELECT COUNT(*) FROM day_puzzles WHERE user_id = ? AND day = ?")
                .bind(&user.0)
                .bind(date_text(day))
                .fetch_one(&mut *tx)
                .await
                .map_err(|e| backend("cannot keep the puzzles of the day", e))?
                .get(0);
        if kept == 0 {
            for (at, id) in ids.iter().enumerate() {
                sqlx::query("INSERT INTO day_puzzles (user_id, day, position, puzzle_id) VALUES (?, ?, ?, ?)")
                    .bind(&user.0)
                    .bind(date_text(day))
                    .bind(i64::try_from(at).unwrap_or(i64::MAX))
                    .bind(id.0)
                    .execute(&mut *tx)
                    .await
                    .map_err(|e| backend("cannot keep the puzzles of the day", e))?;
            }
        }
        tx.commit()
            .await
            .map_err(|e| backend("cannot keep the puzzles of the day", e))?;
        Ok(())
    }

    async fn reviewed_games(&self, user: &UserId) -> Result<Vec<(GameId, Date)>, StoreError> {
        let rows = sqlx::query(
            "SELECT game_id, day FROM reviewed_games WHERE user_id = ? ORDER BY game_id",
        )
        .bind(&user.0)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| backend("cannot read the reviewed games", e))?;
        rows.iter()
            .map(|r| {
                Ok((
                    GameId(r.get::<i64, _>(0)),
                    date_from(&r.get::<String, _>(1))?,
                ))
            })
            .collect()
    }

    async fn log_line_answer(
        &self,
        user: &UserId,
        id: &str,
        day: Date,
        quality: u8,
    ) -> Result<(), StoreError> {
        sqlx::query("INSERT INTO puzzle_answers (user_id, item_type, item_id, day, quality) VALUES (?, 'line', ?, ?, ?)")
            .bind(&user.0)
            .bind(id)
            .bind(date_text(day))
            .bind(i64::from(quality))
            .execute(&self.pool)
            .await
            .map_err(|e| backend("cannot save the answer", e))?;
        Ok(())
    }

    async fn line_answers(&self, user: &UserId, id: &str) -> Result<Vec<Date>, StoreError> {
        let rows = sqlx::query(
            "SELECT day FROM puzzle_answers WHERE user_id = ? AND item_type = 'line' AND item_id = ? ORDER BY day, id",
        )
        .bind(&user.0)
        .bind(id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| backend("cannot read the answers", e))?;
        rows.iter()
            .map(|r| date_from(&r.get::<String, _>(0)))
            .collect()
    }

    async fn add_puzzle(&self, user: &UserId, puzzle: &NewPuzzle) -> Result<PuzzleId, StoreError> {
        if !self.game_exists(puzzle.game, Some(user)).await? {
            return Err(StoreError::NotFound(format!("game {}", puzzle.game.0)));
        }
        let (cp, mate) = eval_columns(puzzle.best_eval);
        let err = |e| backend("cannot save the puzzle", e);
        sqlx::query(
            "INSERT INTO puzzles (user_id, game_id, ply, fen, best_uci, line, best_cp, best_mate, kind) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?) ON CONFLICT (user_id, game_id, ply) DO NOTHING",
        )
        .bind(&user.0)
        .bind(puzzle.game.0)
        .bind(i64::from(puzzle.ply))
        .bind(&puzzle.fen.0)
        .bind(&puzzle.best_uci)
        .bind(puzzle.line.join(" "))
        .bind(cp)
        .bind(mate)
        .bind(puzzle.kind.as_str())
        .execute(&self.pool)
        .await
        .map_err(err)?;
        let id: i64 =
            sqlx::query("SELECT id FROM puzzles WHERE user_id = ? AND game_id = ? AND ply = ?")
                .bind(&user.0)
                .bind(puzzle.game.0)
                .bind(i64::from(puzzle.ply))
                .fetch_one(&self.pool)
                .await
                .map_err(err)?
                .get(0);
        Ok(PuzzleId(id))
    }

    async fn log_puzzle_answer(
        &self,
        user: &UserId,
        game: GameId,
        ply: u32,
        day: Date,
        quality: u8,
    ) -> Result<(), StoreError> {
        if !self.game_exists(game, Some(user)).await? {
            return Err(StoreError::NotFound(format!("game {}", game.0)));
        }
        sqlx::query("INSERT INTO puzzle_answers (user_id, item_type, item_id, day, quality) VALUES (?, 'ply', ?, ?, ?)")
            .bind(&user.0)
            .bind(review_key(game, ply))
            .bind(date_text(day))
            .bind(i64::from(quality))
            .execute(&self.pool)
            .await
            .map_err(|e| backend("cannot save the answer", e))?;
        Ok(())
    }

    async fn puzzle_answer_log(&self, user: &UserId) -> Result<Vec<(GameId, u32, u8)>, StoreError> {
        let rows = sqlx::query(
            "SELECT item_id, quality FROM puzzle_answers WHERE user_id = ? AND item_type = 'ply' ORDER BY id",
        )
        .bind(&user.0)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| backend("cannot read the answers", e))?;
        rows.iter()
            .map(|r| answer_from(&r.get::<String, _>(0), r.get::<i64, _>(1)))
            .collect()
    }

    async fn add_puzzle_try(&self, user: &UserId, kept: &PuzzleTry) -> Result<i64, StoreError> {
        if !self.game_exists(kept.game, Some(user)).await? {
            return Err(StoreError::NotFound(format!("game {}", kept.game.0)));
        }
        let row = sqlx::query(
            "INSERT INTO puzzle_tries (user_id, item_id, day, at, solved, misses, practice) \
             VALUES (?, ?, ?, ?, ?, ?, ?) RETURNING id",
        )
        .bind(&user.0)
        .bind(review_key(kept.game, kept.ply))
        .bind(date_text(kept.day))
        .bind(kept.at.map(OffsetDateTime::unix_timestamp))
        .bind(kept.solved)
        .bind(kept.misses.map(i64::from))
        .bind(kept.practice)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| backend("cannot keep the try", e))?;
        Ok(row.get(0))
    }

    async fn update_puzzle_try(
        &self,
        user: &UserId,
        row: i64,
        kept: &PuzzleTry,
    ) -> Result<(), StoreError> {
        let changed = sqlx::query(
            "UPDATE puzzle_tries SET day = ?, at = ?, solved = ?, misses = ?, \
             practice = ? WHERE id = ? AND user_id = ? AND item_id = ?",
        )
        .bind(date_text(kept.day))
        .bind(kept.at.map(OffsetDateTime::unix_timestamp))
        .bind(kept.solved)
        .bind(kept.misses.map(i64::from))
        .bind(kept.practice)
        .bind(row)
        .bind(&user.0)
        .bind(review_key(kept.game, kept.ply))
        .execute(&self.pool)
        .await
        .map_err(|e| backend("cannot keep the try", e))?;
        if changed.rows_affected() == 0 {
            return Err(StoreError::NotFound(format!("puzzle try {row}")));
        }
        Ok(())
    }

    async fn puzzle_tries(&self, user: &UserId) -> Result<Vec<(i64, PuzzleTry)>, StoreError> {
        let rows = sqlx::query(
            "SELECT id, item_id, day, at, solved, misses, practice FROM puzzle_tries \
             WHERE user_id = ? ORDER BY id",
        )
        .bind(&user.0)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| backend("cannot read the tries", e))?;
        rows.iter()
            .map(|r| {
                let kept = try_from_row(
                    &r.get::<String, _>(1),
                    &r.get::<String, _>(2),
                    r.get::<Option<i64>, _>(3),
                    r.get::<i64, _>(4) != 0,
                    r.get::<Option<i64>, _>(5),
                    r.get::<i64, _>(6) != 0,
                )?;
                Ok((r.get::<i64, _>(0), kept))
            })
            .collect()
    }

    async fn puzzle_answer_days(&self, user: &UserId) -> Result<Vec<Date>, StoreError> {
        let rows =
            sqlx::query("SELECT DISTINCT day FROM puzzle_answers WHERE user_id = ? ORDER BY day")
                .bind(&user.0)
                .fetch_all(&self.pool)
                .await
                .map_err(|e| backend("cannot read the answers", e))?;
        rows.iter()
            .map(|r| date_from(&r.get::<String, _>(0)))
            .collect()
    }

    async fn puzzle(&self, user: &UserId, id: PuzzleId) -> Result<Puzzle, StoreError> {
        let row = sqlx::query(&format!("{PUZZLE_SELECT} WHERE user_id = ? AND id = ?"))
            .bind(&user.0)
            .bind(id.0)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| backend("cannot read the puzzle", e))?;
        match row {
            Some(row) => puzzle_from_row(&row),
            None => Err(StoreError::NotFound(format!("puzzle {}", id.0))),
        }
    }

    async fn puzzles(&self, user: &UserId) -> Result<Vec<Puzzle>, StoreError> {
        let rows = sqlx::query(&format!(
            "{PUZZLE_SELECT} WHERE user_id = ? \
             AND game_id IN (SELECT id FROM games WHERE origin = 'own') ORDER BY id"
        ))
        .bind(&user.0)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| backend("cannot read the puzzles", e))?;
        rows.iter().map(puzzle_from_row).collect()
    }

    async fn save_puzzle_looks(
        &self,
        user: &UserId,
        looks: &[PuzzleLook],
    ) -> Result<(), StoreError> {
        let err = |e| backend("cannot save the puzzle looks", e);
        let mut tx = self.write().await.map_err(err)?;
        for look in looks {
            let mine = sqlx::query("SELECT 1 FROM puzzles WHERE id = ? AND user_id = ?")
                .bind(look.puzzle.0)
                .bind(&user.0)
                .fetch_optional(&mut *tx)
                .await
                .map_err(err)?;
            if mine.is_none() {
                // dropping the transaction undoes the looks saved before this one
                return Err(StoreError::NotFound(format!("puzzle {}", look.puzzle.0)));
            }
            let (cp, mate) = eval_columns(look.best_eval);
            sqlx::query(
                "INSERT INTO puzzle_looks (puzzle_id, look, kept, fen, best_uci, line, best_cp, best_mate) \
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?) \
                 ON CONFLICT (puzzle_id, look) DO UPDATE SET kept = excluded.kept, fen = excluded.fen, \
                 best_uci = excluded.best_uci, line = excluded.line, best_cp = excluded.best_cp, \
                 best_mate = excluded.best_mate",
            )
            .bind(look.puzzle.0)
            .bind(look.look.as_str())
            .bind(i64::from(look.kept))
            .bind(&look.fen.0)
            .bind(&look.best_uci)
            .bind(look.line.join(" "))
            .bind(cp)
            .bind(mate)
            .execute(&mut *tx)
            .await
            .map_err(err)?;
        }
        tx.commit().await.map_err(err)?;
        Ok(())
    }

    async fn puzzle_looks(&self, user: &UserId) -> Result<Vec<PuzzleLook>, StoreError> {
        let rows = sqlx::query(
            "SELECT l.puzzle_id, l.look, l.kept, l.fen, l.best_uci, l.line, l.best_cp, l.best_mate \
             FROM puzzle_looks l JOIN puzzles p ON p.id = l.puzzle_id \
             WHERE p.user_id = ? ORDER BY l.rowid",
        )
        .bind(&user.0)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| backend("cannot read the puzzle looks", e))?;
        rows.iter().map(look_from_row).collect()
    }

    async fn set_last_look(
        &self,
        user: &UserId,
        game: GameId,
        ply: u32,
        look: Look,
    ) -> Result<(), StoreError> {
        let done = sqlx::query(
            "UPDATE reviews SET last_look = ? \
             WHERE user_id = ? AND item_type = 'ply' AND item_id = ?",
        )
        .bind(look.as_str())
        .bind(&user.0)
        .bind(review_key(game, ply))
        .execute(&self.pool)
        .await
        .map_err(|e| backend("cannot save the last look", e))?;
        if done.rows_affected() == 0 {
            return Err(StoreError::NotFound(format!("review {}:{ply}", game.0)));
        }
        Ok(())
    }

    async fn last_look(
        &self,
        user: &UserId,
        game: GameId,
        ply: u32,
    ) -> Result<Option<Look>, StoreError> {
        let row = sqlx::query(
            "SELECT last_look FROM reviews \
             WHERE user_id = ? AND item_type = 'ply' AND item_id = ?",
        )
        .bind(&user.0)
        .bind(review_key(game, ply))
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| backend("cannot read the last look", e))?;
        Ok(row
            .and_then(|r| r.get::<Option<String>, _>(0))
            .and_then(|text| Look::parse(&text)))
    }

    async fn add_outside_answer(
        &self,
        user: &UserId,
        answer: &coach_core::outside::Answer,
    ) -> Result<i64, StoreError> {
        let row = sqlx::query(
            "INSERT INTO outside_answers (user_id, puzzle_id, theme, band, day, solved) \
             VALUES (?, ?, ?, ?, ?, ?) RETURNING seq",
        )
        .bind(&user.0)
        .bind(&answer.puzzle)
        .bind(answer.theme.key())
        .bind(i64::from(answer.band.index()))
        .bind(date_text(answer.day))
        .bind(i64::from(answer.solved))
        .fetch_one(&self.pool)
        .await
        .map_err(|e| backend("cannot save the practice answer", e))?;
        Ok(row.get::<i64, _>(0))
    }

    async fn outside_answers(
        &self,
        user: &UserId,
    ) -> Result<Vec<coach_core::outside::Answer>, StoreError> {
        let rows = sqlx::query(
            "SELECT seq, puzzle_id, theme, band, day, solved FROM outside_answers \
             WHERE user_id = ? ORDER BY seq",
        )
        .bind(&user.0)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| backend("cannot read the practice answers", e))?;
        rows.iter().map(outside_answer_from_row).collect()
    }

    async fn outside_level(
        &self,
        user: &UserId,
        theme: coach_core::outside::OutsideTheme,
    ) -> Result<Option<coach_core::outside::Level>, StoreError> {
        let row =
            sqlx::query("SELECT band, since FROM outside_level WHERE user_id = ? AND theme = ?")
                .bind(&user.0)
                .bind(theme.key())
                .fetch_optional(&self.pool)
                .await
                .map_err(|e| backend("cannot read the practice level", e))?;
        row.map(|r| {
            let band = u8::try_from(r.get::<i64, _>(0))
                .ok()
                .and_then(coach_core::outside::Band::from_index)
                .ok_or_else(|| StoreError::Backend("bad practice band in the database".into()))?;
            Ok(coach_core::outside::Level {
                band,
                since: r.get(1),
            })
        })
        .transpose()
    }

    async fn set_outside_level(
        &self,
        user: &UserId,
        theme: coach_core::outside::OutsideTheme,
        level: coach_core::outside::Level,
    ) -> Result<(), StoreError> {
        sqlx::query(
            "INSERT INTO outside_level (user_id, theme, band, since) VALUES (?, ?, ?, ?) \
             ON CONFLICT (user_id, theme) DO UPDATE SET band = excluded.band, since = excluded.since",
        )
        .bind(&user.0)
        .bind(theme.key())
        .bind(i64::from(level.band.index()))
        .bind(level.since)
        .execute(&self.pool)
        .await
        .map_err(|e| backend("cannot save the practice level", e))?;
        Ok(())
    }
}

fn outside_answer_from_row(
    r: &sqlx::sqlite::SqliteRow,
) -> Result<coach_core::outside::Answer, StoreError> {
    let bad = || StoreError::Backend("bad practice answer in the database".into());
    Ok(coach_core::outside::Answer {
        seq: r.get(0),
        puzzle: r.get(1),
        theme: coach_core::outside::OutsideTheme::from_key(&r.get::<String, _>(2))
            .ok_or_else(bad)?,
        band: u8::try_from(r.get::<i64, _>(3))
            .ok()
            .and_then(coach_core::outside::Band::from_index)
            .ok_or_else(bad)?,
        day: date_from(&r.get::<String, _>(4))?,
        solved: r.get::<i64, _>(5) != 0,
    })
}

fn look_from_row(r: &sqlx::sqlite::SqliteRow) -> Result<PuzzleLook, StoreError> {
    let look = Look::parse(&r.get::<String, _>(1))
        .filter(|l| *l != Look::AsPlayed)
        .ok_or_else(|| StoreError::Backend("bad puzzle look in the database".into()))?;
    Ok(PuzzleLook {
        puzzle: PuzzleId(r.get(0)),
        look,
        kept: r.get::<i64, _>(2) != 0,
        fen: Fen(r.get(3)),
        best_uci: r.get(4),
        line: r
            .get::<String, _>(5)
            .split_whitespace()
            .map(str::to_owned)
            .collect(),
        best_eval: eval_from(r.get(6), r.get(7))
            .ok_or_else(|| StoreError::Backend("bad puzzle look score in the database".into()))?,
    })
}

const REVIEW_SELECT: &str =
    "SELECT item_id, due_on, interval_days, ease, reps, misses FROM reviews";

fn review_from_row(r: &sqlx::sqlite::SqliteRow) -> Result<ReviewItem, StoreError> {
    let item_id: String = r.get(0);
    let bad = || StoreError::Backend(format!("bad review id {item_id:?} in the database"));
    let (game, ply) = item_id.split_once(':').ok_or_else(bad)?;
    Ok(ReviewItem {
        game: GameId(game.parse().map_err(|_| bad())?),
        ply: ply.parse().map_err(|_| bad())?,
        due: date_from(&r.get::<String, _>(1))?,
        interval_days: count(r.get(2), "interval")?,
        ease: r.get(3),
        reps: count(r.get(4), "repetition count")?,
        misses: count(r.get(5), "miss count")?,
    })
}

const PUZZLE_SELECT: &str =
    "SELECT id, game_id, ply, fen, best_uci, line, best_cp, best_mate, kind FROM puzzles";

fn puzzle_from_row(r: &sqlx::sqlite::SqliteRow) -> Result<Puzzle, StoreError> {
    Ok(Puzzle {
        id: PuzzleId(r.get(0)),
        kind: PuzzleKind::parse(&r.get::<String, _>(8))
            .ok_or_else(|| StoreError::Backend("bad puzzle kind in the database".into()))?,
        game: GameId(r.get(1)),
        ply: count(r.get(2), "ply")?,
        fen: Fen(r.get(3)),
        best_uci: r.get(4),
        line: r
            .get::<String, _>(5)
            .split_whitespace()
            .map(str::to_owned)
            .collect(),
        best_eval: eval_from(r.get(6), r.get(7))
            .ok_or_else(|| StoreError::Backend("bad puzzle score in the database".into()))?,
    })
}

/// The card query with `extra` (a search's fixed `?` fragments, or "1 = 1") before the paging.
fn cards_sql(extra: &str, order: &str) -> String {
    let start = coach_core::cards::START_PLIES;
    format!(
        "SELECT g.id, g.source, g.source_game_id, g.white, g.black, g.my_color, g.result, \
             g.time_control, g.my_rating, g.played_at, g.opening_eco, g.white_elo, g.black_elo, \
             g.termination, g.speed, g.opening_family, g.origin, g.analysis_version, \
             (SELECT COUNT(*) FROM plies c WHERE c.game_id = g.id), lp.fen_before, lp.uci, \
             s.rules_version, s.white_accuracy, s.black_accuracy, s.white_counts, s.black_counts, \
             CASE WHEN instr(g.pgn, '[Date \"') > 0 THEN substr(g.pgn, instr(g.pgn, '[Date \"') + 7, \
                  instr(substr(g.pgn, instr(g.pgn, '[Date \"') + 7), '\"') - 1) END, \
             s.white_has, s.black_has, \
             (SELECT eg.mode FROM engine_games eg WHERE eg.game_id = g.id), \
             (SELECT group_concat(san, ' ' ORDER BY ply) FROM plies WHERE game_id = g.id \
                  AND ply < {start}), \
             src.of_id, src.of_ply, src.of_white, src.of_black, src.of_fen, \
             EXISTS (SELECT 1 FROM starred_games st WHERE st.game_id = g.id) \
             FROM games g \
             LEFT JOIN plies lp ON lp.game_id = g.id \
                  AND lp.ply = (SELECT MAX(ply) FROM plies m WHERE m.game_id = g.id) \
             LEFT JOIN game_stats s ON s.game_id = g.id AND s.rules_version = ? \
             LEFT JOIN (SELECT ef.game_id AS of_game, sg.user_id AS of_user, sg.id AS of_id, \
                        ef.from_ply AS of_ply, sg.white AS of_white, sg.black AS of_black, \
                        sp.fen_before AS of_fen \
                  FROM engine_games ef JOIN games sg ON sg.id = ef.from_game \
                  LEFT JOIN plies sp ON sp.game_id = sg.id AND sp.ply = ef.from_ply - 1) src \
                  ON src.of_game = g.id AND src.of_user = g.user_id \
             WHERE g.user_id = ? AND g.origin = ? AND {extra} \
             ORDER BY {order} LIMIT ? OFFSET ?"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn s3_10_default_path_is_in_the_os_data_dir() {
        let path = default_db_path().unwrap();
        assert_eq!(path.file_name().unwrap(), "coach.db");
        assert!(path.to_string_lossy().contains("chess-coach"));
    }

    /// Fills a store with `n` generated games of 40 plies each (one transaction, raw inserts).
    async fn generated(n: i64) -> SqliteStore {
        let store = SqliteStore::open_in_memory().await.unwrap();
        let mut tx = store.pool.begin().await.unwrap();
        let speeds = ["bullet", "blitz", "rapid", "classical"];
        let families = [
            "Sicilian Defense",
            "Italian Game",
            "Caro-Kann Defense",
            "French Defense",
        ];
        let ends = ["checkmate", "resignation", "time", "abandoned"];
        for i in 0..n {
            let white = i % 2 == 0;
            let id = sqlx::query(
                "INSERT INTO games (user_id, source, source_game_id, white, black, my_color, \
                 result, time_control, my_rating, played_at, pgn, opening_eco, analysis_version, \
                 termination, speed, opening_family, origin) \
                 VALUES ('local', 'lichess', ?, ?, ?, ?, ?, '180+2', 1500, ?, '[Site \"x\"]', \
                 'B20', 2, ?, ?, ?, 'own')",
            )
            .bind(format!("g{i}"))
            .bind(if white { "me" } else { "rival" })
            .bind(if white { "rival" } else { "me" })
            .bind(if white { "white" } else { "black" })
            .bind(["1-0", "0-1", "1/2-1/2"][usize::try_from(i % 3).unwrap()])
            .bind(1_700_000_000 + i * 3_600)
            .bind(ends[usize::try_from(i % 4).unwrap()])
            .bind(speeds[usize::try_from(i % 4).unwrap()])
            .bind(families[usize::try_from((i / 4) % 4).unwrap()])
            .execute(&mut *tx)
            .await
            .unwrap()
            .last_insert_rowid();
            for ply in 0..40_i64 {
                sqlx::query(
                    "INSERT INTO plies (game_id, ply, fen_before, san, uci) VALUES (?, ?, 'f', 'e4', 'e2e4')",
                )
                .bind(id)
                .bind(ply)
                .execute(&mut *tx)
                .await
                .unwrap();
            }
            sqlx::query(
                "INSERT INTO game_stats (game_id, rules_version, white_accuracy, black_accuracy, \
                 white_counts, black_counts) VALUES (?, ?, ?, ?, '0,0,0,0,0,0,0,0,0,0', '0,0,0,0,0,0,0,0,0,0')",
            )
            .bind(id)
            .bind(i64::from(coach_core::cards::RULES_VERSION))
            .bind(40.0 + (i % 60) as f64)
            .bind(40.0 + ((i * 7) % 60) as f64)
            .execute(&mut *tx)
            .await
            .unwrap();
        }
        tx.commit().await.unwrap();
        store
    }

    fn ctx() -> coach_core::search::SearchContext {
        coach_core::search::SearchContext {
            today: Date::from_calendar_date(2024, time::Month::January, 10).unwrap(),
            offset: time::UtcOffset::UTC,
        }
    }

    /// S10h-9: the plan of the search query for every kind, printed. The games are found by the
    /// (user, origin) index, never by reading the whole table.
    #[tokio::test]
    async fn s10h_9_the_search_query_uses_an_index_for_games() {
        let store = generated(50).await;
        for words in [
            "",
            "lost black rapid sicilian",
            "accuracy below 70 last month",
            "vs rival under 30 moves",
            // Step 10ab: the new words, and a sort
            "rating above 1000 rival below 3000 analysed has miss",
            "between 20 and 60 moves accuracy between 20 and 80 has blunder",
        ] {
            let query = coach_core::search::parse(words, &ctx());
            let w = where_of(&query);
            let sql = format!("EXPLAIN QUERY PLAN {}", cards_sql(&w.sql, &w.order));
            let mut q = sqlx::query(&sql).bind(1_i64).bind("local").bind("own");
            for b in &w.binds {
                q = match b {
                    Bind::Text(t) => q.bind(t.clone()),
                    Bind::Int(i) => q.bind(*i),
                    Bind::Real(r) => q.bind(*r),
                };
            }
            let rows = q
                .bind(50_i64)
                .bind(0_i64)
                .fetch_all(&store.pool)
                .await
                .unwrap();
            let plan: Vec<String> = rows.iter().map(|r| r.get::<String, _>(3)).collect();
            println!("plan for {words:?}:\n  {}", plan.join("\n  "));
            assert!(
                plan.iter().any(|l| l.contains("SEARCH g USING INDEX")
                    || l.contains("SEARCH g USING COVERING INDEX")),
                "games are not read through an index for {words:?}: {plan:?}"
            );
        }
    }

    /// S10h-10: how long a search takes on 10,000 generated games (the number is printed and
    /// written in the step doc; the limit here is looser than the 200 ms goal so a slow CI
    /// machine does not fail the build).
    #[tokio::test]
    async fn s10h_10_a_search_over_10000_games_is_fast() {
        let store = generated(10_000).await;
        let user = UserId("local".into());
        for words in [
            "",
            "lost black rapid sicilian",
            "accuracy below 70",
            "vs rival over 20 moves",
            "this year",
        ] {
            let query = coach_core::search::parse(words, &ctx());
            let started = std::time::Instant::now();
            let found = store
                .search_games(
                    &user,
                    &query,
                    Page {
                        offset: 0,
                        limit: 50,
                    },
                )
                .await
                .unwrap();
            let took = started.elapsed();
            println!("search {words:?}: {} found, {took:?}", found.total);
            assert!(
                took < std::time::Duration::from_millis(1500),
                "{words:?} took {took:?}"
            );
        }
    }

    /// S10ab-10: the filter panel's counts and a sorted search on 10,000 generated games. The
    /// counts read every game of the view once (cards, no PGN) and count in Rust.
    #[tokio::test]
    async fn s10ab_10_the_panel_counts_and_a_sorted_search_are_fast_on_10000_games() {
        use coach_core::ports::Store;
        let store = generated(10_000).await;
        let user = UserId("local".into());
        let c = ctx();
        let query = coach_core::search::parse("lost blitz", &c);
        let started = std::time::Instant::now();
        let f = store.search_facets(&user, &query, &c).await.unwrap();
        let counts_ms = started.elapsed().as_millis();
        let mut sorted = coach_core::search::parse("", &c);
        sorted.sort = coach_core::search::Sort::MostMistakes;
        let started = std::time::Instant::now();
        let page = store
            .search_games(
                &user,
                &sorted,
                coach_core::model::Page {
                    offset: 0,
                    limit: 50,
                },
            )
            .await
            .unwrap();
        let sort_ms = started.elapsed().as_millis();
        println!(
            "10,000 games: facets {counts_ms} ms, sorted page {sort_ms} ms (total {}, page {})",
            f.total,
            page.cards.len()
        );
        assert_eq!(page.cards.len(), 50);
        assert!(counts_ms < 3000, "counts took {counts_ms} ms");
        assert!(sort_ms < 1500, "a sorted page took {sort_ms} ms");
    }
}
