// Integration tests may unwrap: a panic is the failure report.
#![allow(clippy::unwrap_used)]

//! SqliteStore: the shared Store contract on a file and in memory, plus the parts only SQLite
//! has: migrations, the schema, persistence and what happens on damaged rows.

use coach_adapters::sqlite::SqliteStore;
use coach_core::error::StoreError;
use coach_core::human2::speeds::SpeedBot;
use coach_core::model::*;
use coach_core::ports::Store;
use coach_core::testing::store_contract;
use sqlx::Row;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use time::OffsetDateTime;

fn game(user: &str, id: &str, secs: i64) -> StoredGame {
    StoredGame {
        user: UserId(user.into()),
        source: SourceName::Lichess,
        source_id: id.into(),
        pgn: format!("[Site \"{id}\"]\n\n1. e4 e5 *"),
        played_at: OffsetDateTime::from_unix_timestamp(1_700_000_000 + secs).unwrap(),
        white: user.into(),
        black: "rival".into(),
        my_color: Some(Color::White),
        result: GameResult::WhiteWins,
        time_control: TimeControl::Unknown,
        my_rating: None,
        opening_eco: None,
        details: coach_core::details::GameDetails::default(),
        plies: vec![
            Ply {
                san: "e4".into(),
                uci: "e2e4".into(),
                fen_before: Fen(START_FEN.into()),
                clock_ms: None,
            },
            Ply {
                san: "e5".into(),
                uci: "e7e5".into(),
                fen_before: Fen(START_FEN.into()),
                clock_ms: Some(1000),
            },
        ],
    }
}

async fn count(store: &SqliteStore, table: &str) -> i64 {
    sqlx::query(&format!("SELECT count(*) FROM {table}"))
        .fetch_one(store.pool())
        .await
        .unwrap()
        .get(0)
}

#[tokio::test]
async fn s3_5_sqlite_file_passes_the_contract() {
    let dir = tempfile::tempdir().unwrap();
    let n = AtomicU32::new(0);
    // every check gets its own, empty database file
    store_contract(|| async {
        let path = dir
            .path()
            .join(format!("{}.db", n.fetch_add(1, Ordering::Relaxed)));
        SqliteStore::open(&path).await.unwrap()
    })
    .await;
}

#[tokio::test]
async fn s3_5_sqlite_memory_passes_the_contract() {
    store_contract(|| async { SqliteStore::open_in_memory().await.unwrap() }).await;
}

#[tokio::test]
async fn s3_2_migrations_apply_to_an_empty_database() {
    let store = SqliteStore::open_in_memory().await.unwrap();
    let applied: i64 = sqlx::query("SELECT count(*) FROM _sqlx_migrations WHERE success = 1")
        .fetch_one(store.pool())
        .await
        .unwrap()
        .get(0);
    assert_eq!(
        applied, 28,
        "0001_init, 0002_training, 0003_analysis_v2, 0004_move_maps, 0005_game_details, 0006_game_stats, 0007_stats_has, 0008_engine_games, 0009_assist_levels, 0010_unlimited_speed, 0011_book_line, 0012_endgame_attempts, 0013_book_moves, 0014_eval_history, 0015_move_facts, 0016_human_levels, 0017_human_play_v2, 0018_puzzle_hub, 0019_puzzle_themes, 0020_puzzle_looks, 0021_outside_puzzles, 0022_reviewed_games, 0023_play_from, 0024_ui_polish, 0025_puzzle_tries, 0026_speed_bots, 0027_opening_code and 0028_starred_games applied once each"
    );
    for table in [
        "games",
        "plies",
        "ply_evals",
        "sync_state",
        "puzzles",
        "reviews",
        "openings",
        "move_maps",
        "game_stats",
        "endgame_attempts",
        "engine_games",
        "live_game",
        "move_facts",
        "human_searches",
        "human_profiles",
        "human2_profiles",
        "puzzle_answers",
        "puzzle_looks",
        "outside_answers",
        "outside_level",
        "reviewed_games",
        "starred_games",
        "day_puzzles",
        "deleted_games",
        "puzzle_tries",
    ] {
        assert_eq!(count(&store, table).await, 0, "{table} starts empty");
    }
}

#[tokio::test]
async fn s3_2_opening_an_existing_database_again_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("coach.db");
    SqliteStore::open(&path).await.unwrap();
    let again = SqliteStore::open(&path).await.unwrap();
    let applied: i64 = sqlx::query("SELECT count(*) FROM _sqlx_migrations")
        .fetch_one(again.pool())
        .await
        .unwrap()
        .get(0);
    assert_eq!(applied, 28, "a second open does not re-run migrations");
}

/// The tables the SQLite store has. Every user-owned table also has
/// `user_id` and `created_at`. Step 6 (0002_training) adds `puzzles.best_cp`, `puzzles.best_mate`
/// and `reviews.misses`; the step doc lists them as a deviation from section 4.
const SECTION_4: &[(&str, &[&str])] = &[
    (
        "games",
        &[
            "id",
            "user_id",
            "source",
            "source_game_id",
            "white",
            "black",
            "my_color",
            "result",
            "time_control",
            "my_rating",
            "played_at",
            "pgn",
            "opening_eco",
            "created_at",
            "analysis_version",
            "white_elo",
            "black_elo",
            "termination",
            "speed",
            "opening_family",
            "origin",
            "eco_checked",
        ],
    ),
    (
        "plies",
        &["game_id", "ply", "fen_before", "san", "uci", "clock_ms"],
    ),
    (
        "ply_evals",
        &[
            "game_id",
            "ply",
            "eval_white_cp",
            "mate_white",
            "best_uci",
            "pv",
            "second_best_uci",
            "depth",
            "label",
            "second_cp",
            "second_mate",
            "grade",
            "with_history",
        ],
    ),
    (
        "sync_state",
        &[
            "user_id",
            "source",
            "username",
            "last_played_at",
            "created_at",
        ],
    ),
    (
        "puzzles",
        &[
            "id",
            "user_id",
            "game_id",
            "ply",
            "fen",
            "best_uci",
            "line",
            "best_cp",
            "best_mate",
            "created_at",
            "kind",
        ],
    ),
    (
        "reviews",
        &[
            "user_id",
            "item_type",
            "item_id",
            "due_on",
            "interval_days",
            "ease",
            "reps",
            "misses",
            "created_at",
            "last_look",
        ],
    ),
    ("openings", &["eco", "name", "epd", "moves"]),
    (
        "move_maps",
        &[
            "position",
            "depth",
            "idx",
            "uci",
            "eval_white_cp",
            "mate_white",
            "pv",
        ],
    ),
    (
        "game_stats",
        &[
            "game_id",
            "rules_version",
            "white_accuracy",
            "black_accuracy",
            "white_counts",
            "black_counts",
            "white_has",
            "black_has",
            "white_mistakes",
            "black_mistakes",
        ],
    ),
    (
        "endgame_attempts",
        &[
            "id",
            "user_id",
            "game_id",
            "ply",
            "result",
            "moves",
            "played_at",
        ],
    ),
    (
        "engine_games",
        &[
            "game_id",
            "level",
            "mode",
            "start_fen",
            "ended_by",
            "created_at",
            "helpers",
            "hints",
            "undos",
            "book_line",
            "book_moves",
            "human_engine",
            "from_game",
            "from_ply",
        ],
    ),
    ("live_game", &["user_id", "state", "updated_at"]),
    (
        "move_facts",
        &[
            "game_id",
            "ply",
            "facts_version",
            "piece",
            "kinds",
            "phase",
            "clock_share",
            "gap",
            "difficulty",
            "only_move",
            "reason",
            "turning_point",
            "themes",
        ],
    ),
    (
        "human_searches",
        &["position", "depth", "nodes", "lines", "created_at"],
    ),
    ("human_profiles", &["user_id", "profile", "updated_at"]),
    (
        "human2_profiles",
        &["user_id", "speed", "profile", "updated_at"],
    ),
    (
        "puzzle_answers",
        &["id", "user_id", "item_type", "item_id", "day", "quality"],
    ),
    (
        "puzzle_looks",
        &[
            "puzzle_id",
            "look",
            "kept",
            "fen",
            "best_uci",
            "line",
            "best_cp",
            "best_mate",
        ],
    ),
    (
        "outside_answers",
        &[
            "seq",
            "user_id",
            "puzzle_id",
            "theme",
            "band",
            "day",
            "solved",
        ],
    ),
    ("outside_level", &["user_id", "theme", "band", "since"]),
    ("reviewed_games", &["user_id", "game_id", "day"]),
    ("starred_games", &["user_id", "game_id"]),
    (
        "puzzle_tries",
        &[
            "id", "user_id", "item_id", "day", "at", "solved", "misses", "practice",
        ],
    ),
    ("day_puzzles", &["user_id", "day", "position", "puzzle_id"]),
    (
        "deleted_games",
        &["user_id", "source", "source_game_id", "deleted_at"],
    ),
];

#[tokio::test]
async fn s3_3_schema_matches_engineering_section_4() {
    let store = SqliteStore::open_in_memory().await.unwrap();
    let tables: Vec<String> = sqlx::query(
        "SELECT name FROM sqlite_master WHERE type = 'table' \
         AND name NOT LIKE '\\_sqlx%' ESCAPE '\\' AND name NOT LIKE 'sqlite\\_%' ESCAPE '\\' \
         ORDER BY name",
    )
    .fetch_all(store.pool())
    .await
    .unwrap()
    .iter()
    .map(|r| r.get(0))
    .collect();
    let mut expected: Vec<&str> = SECTION_4.iter().map(|(t, _)| *t).collect();
    expected.sort_unstable();
    assert_eq!(
        tables, expected,
        "the SQLite store has exactly these tables"
    );
    for (table, columns) in SECTION_4 {
        let mut got: Vec<String> = sqlx::query("SELECT name FROM pragma_table_info(?)")
            .bind(table)
            .fetch_all(store.pool())
            .await
            .unwrap()
            .iter()
            .map(|r| r.get(0))
            .collect();
        let mut want: Vec<String> = columns.iter().map(|c| (*c).to_owned()).collect();
        got.sort();
        want.sort();
        assert_eq!(got, want, "columns of {table}");
    }
}

#[tokio::test]
async fn s3_9_reimport_adds_zero_rows() {
    let store = SqliteStore::open_in_memory().await.unwrap();
    for round in 0..2 {
        for i in 0..3 {
            let saved = store
                .save_game(&game("local", &format!("g{i}"), i))
                .await
                .unwrap();
            assert_eq!(saved.is_new, round == 0, "round {round} game {i}");
        }
    }
    assert_eq!(count(&store, "games").await, 3);
    assert_eq!(
        count(&store, "plies").await,
        6,
        "plies are not duplicated either"
    );
}

/// Runs `save` while another connection is writing, as the analysis in the background does. The other
/// one is done after 0.4 seconds, long before a save gives up.
async fn while_another_writes<T>(store: &SqliteStore, save: impl Future<Output = T>) -> T {
    let mut other = store.pool().begin_with("BEGIN IMMEDIATE").await.unwrap();
    sqlx::query("UPDATE games SET my_rating = 1500")
        .execute(&mut *other)
        .await
        .unwrap();
    let (saved, ()) = tokio::join!(save, async {
        tokio::time::sleep(std::time::Duration::from_millis(400)).await;
        other.commit().await.unwrap();
    });
    saved
}

#[tokio::test]
async fn s10bq_a_save_waits_for_another_write_and_does_not_fail() {
    let dir = tempfile::tempdir().unwrap();
    let store = SqliteStore::open(&dir.path().join("coach.db"))
        .await
        .unwrap();
    let user = UserId("local".into());
    let first = store.save_game(&game("local", "g1", 1)).await.unwrap().id;
    let line = vec!["e7e5".to_owned()];
    let best_eval = Eval::Cp(300);
    let fen = Fen(START_FEN.into());
    let puzzle = NewPuzzle {
        kind: PuzzleKind::Mistake,
        game: first,
        ply: 1,
        fen: fen.clone(),
        best_uci: "e7e5".into(),
        line: line.clone(),
        best_eval,
    };
    let id = store.add_puzzle(&user, &puzzle).await.unwrap();
    let look = PuzzleLook {
        puzzle: id,
        look: Look::Mirror,
        kept: true,
        fen,
        best_uci: "e7e5".into(),
        line,
        best_eval,
    };
    let day = OffsetDateTime::UNIX_EPOCH.date();

    // all four read before they write; each one is reported, not only the first
    let mut failed = Vec::new();
    if let Err(e) = while_another_writes(&store, store.save_game(&game("local", "g2", 2))).await {
        failed.push(format!("save_game: {e}"));
    }
    if let Err(e) = while_another_writes(&store, store.save_puzzle_looks(&user, &[look])).await {
        failed.push(format!("save_puzzle_looks: {e}"));
    }
    if let Err(e) = while_another_writes(&store, store.keep_day_puzzles(&user, day, &[id])).await {
        failed.push(format!("keep_day_puzzles: {e}"));
    }
    if let Err(e) = while_another_writes(&store, store.delete_game(&user, first)).await {
        failed.push(format!("delete_game: {e}"));
    }
    assert!(failed.is_empty(), "{failed:#?}");
    assert_eq!(count(&store, "games").await, 1, "one saved, one deleted");
}

#[tokio::test]
async fn s3_10_data_survives_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("deep").join("er").join("coach.db");
    let user = UserId("local".into());
    {
        let store = SqliteStore::open(&path).await.unwrap();
        store.save_game(&game("local", "g1", 5)).await.unwrap();
    }
    assert!(path.exists(), "the folders and the file were created");
    let store = SqliteStore::open(&path).await.unwrap();
    let latest = store.latest_games(&user, 5).await.unwrap();
    assert_eq!(latest.len(), 1);
    assert_eq!(latest[0].plies.len(), 2);
}

#[tokio::test]
async fn s3_10_opening_something_that_is_not_a_database_is_a_clear_error() {
    let dir = tempfile::tempdir().unwrap();
    let err = SqliteStore::open(dir.path()).await.err().unwrap();
    assert!(
        matches!(&err, StoreError::Backend(m) if m.contains("cannot open")),
        "{err}"
    );
    let file = dir.path().join("plain.txt");
    std::fs::write(&file, "x").unwrap();
    let err = SqliteStore::open(&file.join("sub").join("coach.db"))
        .await
        .err()
        .unwrap();
    assert!(
        matches!(&err, StoreError::Backend(m) if m.contains("cannot create")),
        "{err}"
    );
    let garbage = dir.path().join("garbage.db");
    std::fs::write(&garbage, vec![7u8; 4096]).unwrap();
    assert!(SqliteStore::open(Path::new(&garbage)).await.is_err());
}

#[tokio::test]
async fn s3_1_foreign_keys_are_enforced() {
    let store = SqliteStore::open_in_memory().await.unwrap();
    let orphan = sqlx::query(
        "INSERT INTO plies (game_id, ply, fen_before, san, uci) VALUES (99, 0, 'x', 'e4', 'e2e4')",
    )
    .execute(store.pool())
    .await;
    assert!(orphan.is_err(), "a ply needs its game");
    let id = store.save_game(&game("local", "g1", 0)).await.unwrap().id;
    sqlx::query("DELETE FROM games WHERE id = ?")
        .bind(id.0)
        .execute(store.pool())
        .await
        .unwrap();
    assert_eq!(
        count(&store, "plies").await,
        0,
        "deleting a game deletes its plies"
    );
}

#[tokio::test]
async fn s3_1_damaged_rows_are_errors_not_panics() {
    let store = SqliteStore::open_in_memory().await.unwrap();
    let user = UserId("local".into());
    let id = store.save_game(&game("local", "g1", 0)).await.unwrap().id;
    // a time too large to be a date
    sqlx::query("UPDATE games SET played_at = 9000000000000000000")
        .execute(store.pool())
        .await
        .unwrap();
    let err = store.latest_games(&user, 5).await.unwrap_err();
    assert!(
        matches!(&err, StoreError::Backend(m) if m.contains("bad time")),
        "{err}"
    );
    sqlx::query("UPDATE games SET played_at = 1700000000, my_rating = -5")
        .execute(store.pool())
        .await
        .unwrap();
    let err = store.latest_games(&user, 5).await.unwrap_err();
    assert!(
        matches!(&err, StoreError::Backend(m) if m.contains("bad rating")),
        "{err}"
    );
    sqlx::query("UPDATE games SET my_rating = NULL")
        .execute(store.pool())
        .await
        .unwrap();
    sqlx::query("UPDATE plies SET clock_ms = -1")
        .execute(store.pool())
        .await
        .unwrap();
    let err = store.latest_games(&user, 5).await.unwrap_err();
    assert!(
        matches!(&err, StoreError::Backend(m) if m.contains("bad clock")),
        "{err}"
    );
    // evals out of range, and reviews with unreadable ids or dates
    sqlx::query("INSERT INTO ply_evals (game_id, ply, eval_white_cp) VALUES (?, 0, 5000000000)")
        .bind(id.0)
        .execute(store.pool())
        .await
        .unwrap();
    assert!(store.ply_evals(id).await.is_err());
    sqlx::query("INSERT INTO ply_evals (game_id, ply, mate_white) VALUES (?, 1, 999)")
        .bind(id.0)
        .execute(store.pool())
        .await
        .unwrap();
    assert!(store.ply_evals(id).await.is_err());
    // a damaged label, depth or best move column is an error too, never a silent default
    sqlx::query("DELETE FROM ply_evals")
        .execute(store.pool())
        .await
        .unwrap();
    for (column, value) in [("label", "'terrible'"), ("depth", "999")] {
        sqlx::query(&format!(
            "INSERT INTO ply_evals (game_id, ply, eval_white_cp, {column}) VALUES (?, 0, 5, {value})"
        ))
        .bind(id.0)
        .execute(store.pool())
        .await
        .unwrap();
        assert!(store.ply_evals(id).await.is_err(), "{column}");
        sqlx::query("DELETE FROM ply_evals")
            .execute(store.pool())
            .await
            .unwrap();
    }
    let today = time::Date::from_calendar_date(2026, time::Month::November, 6).unwrap();
    for (item_id, due) in [
        ("garbage", "2026-01-01"),
        ("1:x", "2026-01-01"),
        ("x:1", "2026-01-01"),
        ("1:1", "2026-02-30"),
    ] {
        sqlx::query("DELETE FROM reviews")
            .execute(store.pool())
            .await
            .unwrap();
        sqlx::query("INSERT INTO reviews (user_id, item_type, item_id, due_on) VALUES ('local', 'ply', ?, ?)")
            .bind(item_id)
            .bind(due)
            .execute(store.pool())
            .await
            .unwrap();
        assert!(
            store.due_reviews(&user, today).await.is_err(),
            "{item_id} {due}"
        );
    }
}

#[tokio::test]
async fn s3_1_the_database_refuses_an_eval_with_both_scores() {
    let store = SqliteStore::open_in_memory().await.unwrap();
    let id = store.save_game(&game("local", "g1", 0)).await.unwrap().id;
    for (cp, mate) in [(Some(1), Some(2)), (None::<i64>, None::<i64>)] {
        let r = sqlx::query(
            "INSERT INTO ply_evals (game_id, ply, eval_white_cp, mate_white) VALUES (?, 0, ?, ?)",
        )
        .bind(id.0)
        .bind(cp)
        .bind(mate)
        .execute(store.pool())
        .await;
        assert!(r.is_err(), "{cp:?} {mate:?}");
    }
}

/// A database written by Step 5 (only migration 0001 applied, with games, evals and a review in
/// it) opens with Step 6's code and keeps everything.
#[tokio::test]
async fn s6_12_migration_0002_applies_to_a_step_5_database() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("coach.db");
    {
        let options = sqlx::sqlite::SqliteConnectOptions::new()
            .filename(&path)
            .create_if_missing(true)
            .foreign_keys(true);
        let pool = sqlx::SqlitePool::connect_with(options).await.unwrap();
        // the Step 5 schema: migration 0001 only, run by sqlx like the app does
        let only_first = dir.path().join("only-0001");
        std::fs::create_dir(&only_first).unwrap();
        std::fs::copy(
            concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/migrations/sqlite/0001_init.sql"
            ),
            only_first.join("0001_init.sql"),
        )
        .unwrap();
        sqlx::migrate::Migrator::new(only_first.as_path())
            .await
            .unwrap()
            .run(&pool)
            .await
            .unwrap();
        for sql in [
            "INSERT INTO games (id, user_id, source, source_game_id, white, black, my_color, \
             result, time_control, played_at, pgn) VALUES (1, 'local', 'lichess', 'g1', 'a', 'b', \
             'white', '1-0', '-', 1700000000, '*')",
            "INSERT INTO ply_evals (game_id, ply, eval_white_cp, depth) VALUES (1, 0, 12, 16)",
            "INSERT INTO reviews (user_id, item_type, item_id, due_on) \
             VALUES ('local', 'ply', '1:4', '2026-11-10')",
        ] {
            sqlx::query(sql).execute(&pool).await.unwrap();
        }
        pool.close().await;
    }
    let store = SqliteStore::open(&path).await.unwrap();
    let user = UserId("local".into());
    assert_eq!(count(&store, "games").await, 1);
    assert_eq!(store.ply_evals(GameId(1)).await.unwrap().len(), 1);
    let today = time::Date::from_calendar_date(2026, time::Month::November, 16).unwrap();
    let due = store.due_reviews(&user, today).await.unwrap();
    assert_eq!(due.len(), 1);
    // the old review reads as a never-reviewed item
    assert_eq!(
        (
            due[0].interval_days,
            due[0].ease,
            due[0].reps,
            due[0].misses
        ),
        (0, 2.5, 0, 0)
    );
    // and the new tables work on the old database
    let puzzle = NewPuzzle {
        kind: coach_core::model::PuzzleKind::Mistake,
        game: GameId(1),
        ply: 4,
        fen: Fen(START_FEN.into()),
        best_uci: "e2e4".into(),
        line: vec!["e2e4".into()],
        best_eval: Eval::Cp(20),
    };
    let id = store.add_puzzle(&user, &puzzle).await.unwrap();
    assert_eq!(store.puzzle(&user, id).await.unwrap(), puzzle.with_id(id));
}

#[tokio::test]
async fn s6_11_a_puzzle_row_without_a_score_is_an_error_not_a_panic() {
    let store = SqliteStore::open_in_memory().await.unwrap();
    let user = UserId("local".into());
    let g = store.save_game(&game("local", "g1", 0)).await.unwrap().id;
    sqlx::query(
        "INSERT INTO puzzles (user_id, game_id, ply, fen, best_uci, line) \
         VALUES ('local', ?, 1, 'x', 'e2e4', 'e2e4')",
    )
    .bind(g.0)
    .execute(store.pool())
    .await
    .unwrap();
    let err = store.puzzles(&user).await.unwrap_err();
    assert!(
        matches!(&err, StoreError::Backend(m) if m.contains("bad puzzle score")),
        "{err}"
    );
    let day = time::Date::from_calendar_date(2026, time::Month::November, 16).unwrap();
    store
        .add_review(&user, ReviewItem::new(g, 1, day))
        .await
        .unwrap();
    sqlx::query("UPDATE reviews SET interval_days = -3")
        .execute(store.pool())
        .await
        .unwrap();
    let err = store.review(&user, g, 1).await.unwrap_err();
    assert!(
        matches!(&err, StoreError::Backend(m) if m.contains("bad interval")),
        "{err}"
    );
}

/// A database from before Step 10b: migrations 0001 and 0002 only, three games (two with evals).
/// Opening it with the current code adds the new columns, marks the games that have evals as
/// version 1 and queues all three.
#[tokio::test]
async fn s10b_1_migration_0003_marks_analysed_games_as_version_1() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("coach.db");
    {
        let options = sqlx::sqlite::SqliteConnectOptions::new()
            .filename(&path)
            .create_if_missing(true)
            .foreign_keys(true);
        let pool = sqlx::SqlitePool::connect_with(options).await.unwrap();
        let old = dir.path().join("old-migrations");
        std::fs::create_dir(&old).unwrap();
        for name in ["0001_init.sql", "0002_training.sql"] {
            std::fs::copy(
                format!("{}/migrations/sqlite/{name}", env!("CARGO_MANIFEST_DIR")),
                old.join(name),
            )
            .unwrap();
        }
        sqlx::migrate::Migrator::new(old.as_path())
            .await
            .unwrap()
            .run(&pool)
            .await
            .unwrap();
        for (id, secs) in [(1, 100), (2, 200), (3, 300)] {
            sqlx::query(&format!(
                "INSERT INTO games (id, user_id, source, source_game_id, white, black, my_color, \
                 result, time_control, played_at, pgn) VALUES ({id}, 'local', 'lichess', 'g{id}', \
                 'a', 'b', 'white', '1-0', '-', {secs}, '*')"
            ))
            .execute(&pool)
            .await
            .unwrap();
        }
        for sql in [
            "INSERT INTO ply_evals (game_id, ply, eval_white_cp, depth) VALUES (1, 0, 12, 16)",
            "INSERT INTO ply_evals (game_id, ply, mate_white, depth) VALUES (3, 0, 3, 16)",
        ] {
            sqlx::query(sql).execute(&pool).await.unwrap();
        }
        pool.close().await;
    }
    let store = SqliteStore::open(&path).await.unwrap();
    let user = UserId("local".into());
    let counts = store.analysis_counts(&user).await.unwrap();
    assert_eq!((counts.never, counts.v1, counts.v2), (1, 2, 0));
    let queue = store.games_to_analyse(&user).await.unwrap();
    assert_eq!(
        queue
            .iter()
            .map(|q| (q.id.0, q.version))
            .collect::<Vec<_>>(),
        [(3, 1), (2, 0), (1, 1)],
        "all three are queued, newest first, with the version they have"
    );
    // the old rows read back: no runner-up score, no grade
    let rows = store.ply_evals(GameId(1)).await.unwrap();
    assert_eq!((rows[0].second, rows[0].grade), (None, None));
}

#[tokio::test]
async fn s10b_2_the_runner_up_score_and_grade_are_stored_in_their_columns() {
    let store = SqliteStore::open_in_memory().await.unwrap();
    let id = store.save_game(&game("ann", "g1", 0)).await.unwrap().id;
    let row = |ply, second| PlyEval {
        second: Some(second),
        grade: Some(coach_core::grades::Grade::Great),
        ..PlyEval::bare(ply, Eval::Cp(5))
    };
    store
        .save_ply_evals(id, &[row(0, Eval::Cp(-12)), row(1, Eval::Mate(-2))])
        .await
        .unwrap();
    let raw = sqlx::query("SELECT second_cp, second_mate, grade FROM ply_evals ORDER BY ply")
        .fetch_all(store.pool())
        .await
        .unwrap();
    let cols: Vec<(Option<i64>, Option<i64>, Option<String>)> =
        raw.iter().map(|r| (r.get(0), r.get(1), r.get(2))).collect();
    assert_eq!(
        cols,
        [
            (Some(-12), None, Some("great".to_owned())),
            (None, Some(-2), Some("great".to_owned()))
        ]
    );
}

// ---------- Step 10e: migration 0005 and the details backfill ----------

const START: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
const AFTER_E4: &str = "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1";

/// Opens a database at the schema of Step 10d (migrations 0001 to 0004 only), the way a user's
/// file looks before this step.
async fn old_database(path: &Path) -> sqlx::SqlitePool {
    old_database_with(path, 4).await
}

/// A database with only the first `n` migrations applied.
async fn old_database_with(path: &Path, n: usize) -> sqlx::SqlitePool {
    use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
    let all = sqlx::migrate!("./migrations/sqlite");
    let old = sqlx::migrate::Migrator {
        migrations: std::borrow::Cow::Owned(all.migrations.iter().take(n).cloned().collect()),
        ..sqlx::migrate::Migrator::DEFAULT
    };
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(
            SqliteConnectOptions::new()
                .filename(path)
                .create_if_missing(true)
                .foreign_keys(true),
        )
        .await
        .unwrap();
    old.run(&pool).await.unwrap();
    pool
}

const CHESSCOM_PGN: &str = "[White \"me\"]\n[Black \"rival\"]\n[Result \"0-1\"]\n[WhiteElo \"1500\"]\n[BlackElo \"1612\"]\n[TimeControl \"600\"]\n[Termination \"rival won by resignation\"]\n\n1. e4 e5 0-1\n";

async fn fill_old_database(pool: &sqlx::SqlitePool) {
    for id in 1..=3 {
        sqlx::query(
            "INSERT INTO games (id, user_id, source, source_game_id, white, black, my_color, result, \
             time_control, my_rating, played_at, pgn, opening_eco) \
             VALUES (?, 'local', 'chesscom', ?, 'me', 'rival', 'white', '0-1', '600', 1500, ?, ?, 'C20')",
        )
        .bind(id)
        .bind(format!("g{id}"))
        .bind(1_700_000_000 + id)
        .bind(CHESSCOM_PGN)
        .execute(pool)
        .await
        .unwrap();
        for (ply, (fen, san, uci)) in [(START, "e4", "e2e4"), (AFTER_E4, "e5", "e7e5")]
            .into_iter()
            .enumerate()
        {
            sqlx::query(
                "INSERT INTO plies (game_id, ply, fen_before, san, uci) VALUES (?, ?, ?, ?, ?)",
            )
            .bind(id)
            .bind(ply as i64)
            .bind(fen)
            .bind(san)
            .bind(uci)
            .execute(pool)
            .await
            .unwrap();
        }
    }
    sqlx::query(
        "INSERT INTO ply_evals (game_id, ply, eval_white_cp) VALUES (1, 0, 20), (2, 0, 15)",
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO puzzles (user_id, game_id, ply, fen, best_uci, line, best_cp) \
         VALUES ('local', 1, 1, 'x', 'e2e4', 'e2e4', 10)",
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query("INSERT INTO reviews (user_id, item_type, item_id, due_on) VALUES ('local', 'ply', '1:1', '2026-11-01')")
        .execute(pool)
        .await
        .unwrap();
    // game 3 is deleted again, so AUTOINCREMENT remembers 3 as the highest id ever used
    sqlx::query("DELETE FROM games WHERE id = 3")
        .execute(pool)
        .await
        .unwrap();
}

async fn row_counts(pool: &sqlx::SqlitePool) -> Vec<(String, i64)> {
    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE '\\_sqlx%' ESCAPE '\\' \
         AND name NOT LIKE 'sqlite_%' ORDER BY name",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    let mut out = Vec::new();
    for t in tables {
        let n: i64 = sqlx::query_scalar(&format!("SELECT COUNT(*) FROM {t}"))
            .fetch_one(pool)
            .await
            .unwrap();
        out.push((t, n));
    }
    out
}

#[tokio::test]
async fn s10e_7_migration_0005_keeps_every_row_and_fills_the_details() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("old.db");
    let pool = old_database(&path).await;
    fill_old_database(&pool).await;
    let before = row_counts(&pool).await;
    assert!(before.contains(&("games".into(), 2)) && before.contains(&("plies".into(), 4)));
    pool.close().await;

    let store = SqliteStore::open(&path).await.unwrap();
    let mut after = row_counts(store.pool()).await;
    // 0006 (Step 10g) and 0008 (Step 10k) add empty tables; every table that was there keeps every row
    after.retain(|(table, n)| {
        !([
            "game_stats",
            "engine_games",
            "live_game",
            "endgame_attempts",
            "move_facts",
            "human_searches",
            "human_profiles",
            "human2_profiles",
            "puzzle_answers",
            "puzzle_looks",
            "outside_answers",
            "outside_level",
            "reviewed_games",
            "starred_games",
            "day_puzzles",
            "deleted_games",
            "puzzle_tries",
        ]
        .contains(&table.as_str())
            && *n == 0)
    });
    assert_eq!(before, after, "every table keeps every row");
    let broken = sqlx::query("PRAGMA foreign_key_check")
        .fetch_all(store.pool())
        .await
        .unwrap();
    assert!(broken.is_empty(), "no broken reference after the rebuild");
    let fk_on: i64 = sqlx::query_scalar("PRAGMA foreign_keys")
        .fetch_one(store.pool())
        .await
        .unwrap();
    assert_eq!(fk_on, 1, "foreign keys are back on");

    let user = UserId("local".into());
    let g = store.game(&user, GameId(1)).await.unwrap();
    assert_eq!(
        (g.details.white_elo, g.details.black_elo),
        (Some(1500), Some(1612))
    );
    assert_eq!(
        g.details.termination,
        coach_core::details::Termination::Resignation
    );
    assert_eq!(g.details.speed, coach_core::details::Speed::Rapid);
    assert_eq!(g.details.origin, coach_core::details::Origin::Own);
    assert_eq!(g.plies.len(), 2, "plies still belong to their game");
    assert_eq!(store.ply_evals(GameId(1)).await.unwrap().len(), 1);
    assert_eq!(store.puzzles(&user).await.unwrap().len(), 1);
    // the AUTOINCREMENT high-water mark survived: id 3 was used once and is not handed out again
    let next = store
        .save_game(&game("local", "fresh", 9))
        .await
        .unwrap()
        .id;
    assert_eq!(next, GameId(4));
    // a study game and a `file` source can now be stored, and a deleted game still cascades
    sqlx::query("DELETE FROM games WHERE id = 1")
        .execute(store.pool())
        .await
        .unwrap();
    assert!(
        store.ply_evals(GameId(1)).await.unwrap().is_empty(),
        "ON DELETE CASCADE still works"
    );
}

#[tokio::test]
async fn s10e_5_backfill_fills_old_rows_and_a_second_run_changes_nothing() {
    let store = SqliteStore::open_in_memory().await.unwrap();
    for i in 0..3 {
        store
            .save_game(&game("local", &format!("g{i}"), i))
            .await
            .unwrap();
    }
    // rows saved before Step 10e have no ending yet
    sqlx::query("UPDATE games SET termination = NULL, speed = NULL, white_elo = NULL")
        .execute(store.pool())
        .await
        .unwrap();
    assert_eq!(
        coach_core::details::backfill_details(&store).await.unwrap(),
        3
    );
    let snapshot = store
        .games(
            &UserId("local".into()),
            Page {
                offset: 0,
                limit: 10,
            },
        )
        .await
        .unwrap();
    assert!(
        snapshot
            .iter()
            .all(|g| g.details.speed == coach_core::details::Speed::Unknown)
    );
    assert_eq!(
        coach_core::details::backfill_details(&store).await.unwrap(),
        0,
        "a second run finds nothing to do"
    );
    let again = store
        .games(
            &UserId("local".into()),
            Page {
                offset: 0,
                limit: 10,
            },
        )
        .await
        .unwrap();
    assert_eq!(snapshot, again, "and changes nothing");
    let null_left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM games WHERE termination IS NULL")
        .fetch_one(store.pool())
        .await
        .unwrap();
    assert_eq!(null_left, 0);
}

/// On a copy of the real database (target/real-db, when it exists): the migration keeps every row.
#[tokio::test]
async fn s10e_7_a_copy_of_the_real_database_migrates_without_losing_a_row() {
    let real = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/real-db/coach.db");
    if !real.exists() {
        eprintln!("skipped: {} does not exist on this machine", real.display());
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let copy = dir.path().join("coach.db");
    std::fs::copy(&real, &copy).unwrap();
    // read the row counts before this store touches the file
    let before = {
        use sqlx::sqlite::SqliteConnectOptions;
        let pool = sqlx::SqlitePool::connect_with(SqliteConnectOptions::new().filename(&copy))
            .await
            .unwrap();
        let counts = row_counts(&pool).await;
        pool.close().await;
        counts
    };
    let store = SqliteStore::open(&copy).await.unwrap();
    let after = row_counts(store.pool()).await;
    for (table, n) in &before {
        let now = after.iter().find(|(t, _)| t == table).map(|(_, n)| *n);
        assert_eq!(now, Some(*n), "table {table} keeps its rows");
    }
    let broken = sqlx::query("PRAGMA foreign_key_check")
        .fetch_all(store.pool())
        .await
        .unwrap();
    assert!(broken.is_empty());
    let unread: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM games WHERE termination IS NULL")
        .fetch_one(store.pool())
        .await
        .unwrap();
    assert_eq!(unread, 0, "every game has its details after opening");
}

// ---------- Step 10g: card stats ----------

/// Saves a game with a full set of evals and marks it analysed, without any stats row: the shape
/// of a game analysed before Step 10g.
async fn analysed_without_stats(store: &SqliteStore, id: &str, secs: i64) -> GameId {
    let user = UserId("local".into());
    let gid = store.save_game(&game("local", id, secs)).await.unwrap().id;
    let rows: Vec<PlyEval> = [30, 25, -300]
        .iter()
        .enumerate()
        .map(|(i, cp)| PlyEval {
            second: Some(Eval::Cp(cp - 20)),
            depth: 12,
            ..PlyEval::bare(u32::try_from(i).unwrap(), Eval::Cp(*cp))
        })
        .collect();
    store.save_ply_evals(gid, &rows).await.unwrap();
    store
        .set_analysis_version(&user, gid, ANALYSIS_VERSION)
        .await
        .unwrap();
    gid
}

/// S10g-5: opening a database whose analysed games have no stats fills them in, once.
#[tokio::test]
async fn s10g_5_opening_the_database_writes_the_missing_stats() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("coach.db");
    let first = {
        let store = SqliteStore::open(&path).await.unwrap();
        let a = analysed_without_stats(&store, "a", 0).await;
        // a game that was never analysed gets none
        let waiting = store.save_game(&game("local", "w", 1)).await.unwrap().id;
        assert_eq!(store.game_stats(a).await.unwrap(), None);
        (a, waiting)
    };
    let store = SqliteStore::open(&path).await.unwrap();
    let stats = store
        .game_stats(first.0)
        .await
        .unwrap()
        .expect("filled at open");
    assert_eq!(stats.rules_version, coach_core::cards::RULES_VERSION);
    assert!(stats.white_accuracy.is_some() && stats.black_accuracy.is_some());
    assert_eq!(store.game_stats(first.1).await.unwrap(), None);
    // cards: newest first, the waiting one has no stats, the analysed one has
    let cards = store
        .game_cards(
            &UserId("local".into()),
            Page {
                offset: 0,
                limit: 10,
            },
        )
        .await
        .unwrap();
    assert_eq!(
        cards.iter().map(|c| c.id).collect::<Vec<_>>(),
        vec![first.1, first.0]
    );
    assert_eq!(cards[1].stats, Some(stats));
    assert!(cards[0].stats.is_none() && !cards[0].analysed());
    // deleting a game takes its stats with it
    sqlx::query("DELETE FROM games WHERE id = ?")
        .bind(first.0.0)
        .execute(store.pool())
        .await
        .unwrap();
    assert_eq!(count(&store, "game_stats").await, 0, "ON DELETE CASCADE");
}

/// S10g-4: stats written under another rules version are hidden from cards until the next
/// open writes them again under the current one.
#[tokio::test]
async fn s10g_4_a_rules_version_change_rewrites_the_stats_at_open() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("coach.db");
    let id = {
        let store = SqliteStore::open(&path).await.unwrap();
        let id = analysed_without_stats(&store, "a", 0).await;
        coach_core::cards::backfill_stats(&store).await.unwrap();
        // pretend the rules were different when these were written
        sqlx::query(
            "UPDATE game_stats SET rules_version = rules_version + 1, white_accuracy = 1.0",
        )
        .execute(store.pool())
        .await
        .unwrap();
        let cards = store
            .game_cards(
                &UserId("local".into()),
                Page {
                    offset: 0,
                    limit: 10,
                },
            )
            .await
            .unwrap();
        assert_eq!(cards[0].stats, None, "stale stats are not shown");
        id
    };
    let store = SqliteStore::open(&path).await.unwrap();
    let stats = store.game_stats(id).await.unwrap().unwrap();
    assert_eq!(stats.rules_version, coach_core::cards::RULES_VERSION);
    assert_ne!(stats.white_accuracy, Some(1.0), "rewritten from the evals");
}

// ---------- Step 10k: migration 0008 rebuilds `games` again, with 'engine' allowed ----------

#[tokio::test]
async fn s10k_migration_0008_keeps_every_row_and_allows_engine_games() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("v7.db");
    // the schema of version 7: every migration before 0008
    let pool = old_database_with(&path, 7).await;
    fill_old_database(&pool).await;
    sqlx::query("UPDATE games SET origin = 'study', source = 'file' WHERE id = 2")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO game_stats (game_id, rules_version, white_counts, black_counts) VALUES (1, 3, '0,0,0,0,0,0,0,0,0,0', '0,0,0,0,0,0,0,0,0,0')")
        .execute(&pool)
        .await
        .unwrap();
    let before = row_counts(&pool).await;
    assert!(before.contains(&("games".into(), 2)) && before.contains(&("game_stats".into(), 1)));
    pool.close().await;

    let store = SqliteStore::open(&path).await.unwrap();
    let mut after = row_counts(store.pool()).await;
    after.retain(|(table, n)| {
        !([
            "engine_games",
            "live_game",
            "endgame_attempts",
            "move_facts",
            "human_searches",
            "human_profiles",
            "human2_profiles",
            "puzzle_answers",
            "puzzle_looks",
            "outside_answers",
            "outside_level",
            "reviewed_games",
            "starred_games",
            "day_puzzles",
            "deleted_games",
            "puzzle_tries",
        ]
        .contains(&table.as_str())
            && *n == 0)
    });
    assert_eq!(before, after, "every table keeps every row");
    let broken = sqlx::query("PRAGMA foreign_key_check")
        .fetch_all(store.pool())
        .await
        .unwrap();
    assert!(broken.is_empty(), "no broken reference after the rebuild");
    let fk_on: i64 = sqlx::query_scalar("PRAGMA foreign_keys")
        .fetch_one(store.pool())
        .await
        .unwrap();
    assert_eq!(fk_on, 1, "foreign keys are back on");
    let user = UserId("local".into());
    let kept = store.game(&user, GameId(2)).await.unwrap();
    assert_eq!(
        kept.details.origin,
        coach_core::details::Origin::Study,
        "the origin is kept"
    );
    assert_eq!(kept.source, SourceName::File);
    assert_eq!(store.game(&user, GameId(1)).await.unwrap().plies.len(), 2);
    assert_eq!(
        store
            .game_stats(GameId(1))
            .await
            .unwrap()
            .map(|s| s.rules_version),
        Some(3)
    );
    // the id mark survived: id 3 was used once and is not handed out again
    let mut engine_game = game("local", "e1", 9);
    engine_game.source = SourceName::Engine;
    engine_game.details.origin = coach_core::details::Origin::Engine;
    assert_eq!(store.save_game(&engine_game).await.unwrap().id, GameId(4));
    // an engine game keeps its extras, and a deleted game still cascades them
    let info = coach_core::play::EngineGameInfo {
        level: 3,
        mode: coach_core::assist::AssistLevel::Full,
        custom: Vec::new(),
        hints: 0,
        undos: 0,
        book_line: None,
        book_moves: None,
        start_fen: START.into(),
        from_game: None,
        from_ply: None,
        ended_by: coach_core::play::End::Resignation,
        human_engine: None,
    };
    store
        .save_engine_game(&user, GameId(4), &info)
        .await
        .unwrap();
    assert_eq!(
        store.engine_game(&user, GameId(4)).await.unwrap(),
        Some(info)
    );
    sqlx::query("DELETE FROM games WHERE id = 4")
        .execute(store.pool())
        .await
        .unwrap();
    assert_eq!(
        count(&store, "engine_games").await,
        0,
        "ON DELETE CASCADE still works"
    );
    // an origin the code does not know is refused by the table, and read as an error, never as own
    let bad = sqlx::query("UPDATE games SET origin = 'robot' WHERE id = 1")
        .execute(store.pool())
        .await;
    assert!(bad.is_err(), "the CHECK lists own, study and engine only");
}

// ---------- Step 10af: migration 0009 turns the two modes into assist levels ----------

#[tokio::test]
async fn s10af_12_migration_0009_turns_old_modes_into_levels_and_keeps_every_row() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("v8.db");
    let pool = old_database_with(&path, 8).await;
    fill_old_database(&pool).await;
    for (id, mode) in [(1, "assisted"), (2, "no_assist")] {
        sqlx::query("UPDATE games SET origin = 'engine', source = 'engine' WHERE id = ?")
            .bind(id)
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO engine_games (game_id, level, mode, start_fen, ended_by, created_at) VALUES (?, 3, ?, ?, 'resignation', 77)")
            .bind(id)
            .bind(mode)
            .bind(START)
            .execute(&pool)
            .await
            .unwrap();
    }
    sqlx::query("INSERT INTO live_game (user_id, state, updated_at) VALUES ('local', '{}', 1)")
        .execute(&pool)
        .await
        .unwrap();
    let before = row_counts(&pool).await;
    pool.close().await;

    let store = SqliteStore::open(&path).await.unwrap();
    let mut after = row_counts(store.pool()).await;
    // 0012 (Step 10l) and 0015 (Step 10an) add empty tables
    after.retain(|(table, n)| {
        !([
            "endgame_attempts",
            "move_facts",
            "human_searches",
            "human_profiles",
            "human2_profiles",
            "puzzle_answers",
            "puzzle_looks",
            "outside_answers",
            "outside_level",
            "reviewed_games",
            "starred_games",
            "day_puzzles",
            "deleted_games",
            "puzzle_tries",
        ]
        .contains(&table.as_str())
            && *n == 0)
    });
    assert_eq!(after, before, "every table keeps every row");
    let user = UserId("local".into());
    for (id, mode) in [
        (1, coach_core::assist::AssistLevel::Full),
        (2, coach_core::assist::AssistLevel::NoHelp),
    ] {
        let info = store.engine_game(&user, GameId(id)).await.unwrap().unwrap();
        assert_eq!(
            (
                info.mode,
                info.custom.len(),
                info.hints,
                info.undos,
                info.level
            ),
            (mode, 0, 0, 0, 3)
        );
    }
    let kept: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM engine_games WHERE created_at = 77")
        .fetch_one(store.pool())
        .await
        .unwrap();
    assert_eq!(kept, 2);
    assert_eq!(store.live_game(&user).await.unwrap().as_deref(), Some("{}"));
    // the old words are no longer allowed by the table
    let old = sqlx::query("UPDATE engine_games SET mode = 'assisted'")
        .execute(store.pool())
        .await;
    assert!(old.is_err(), "the CHECK lists the five levels");
    let broken = sqlx::query("PRAGMA foreign_key_check")
        .fetch_all(store.pool())
        .await
        .unwrap();
    assert!(broken.is_empty());
}

// ---------- Step 10ad: migration 0010 turns TimeControl "-" games into Unlimited ----------

#[tokio::test]
async fn s10ad_10_migration_0010_marks_dash_games_unlimited_and_leaves_the_rest() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("v9.db");
    let pool = old_database_with(&path, 9).await;
    fill_old_database(&pool).await;
    sqlx::query(
        "UPDATE games SET termination = 'resignation', speed = 'unknown', pgn = '[TimeControl \"-\"]\n\n1. e4 *' WHERE id = 1",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "UPDATE games SET termination = 'resignation', speed = 'unknown', pgn = '[Event \"x\"]\n\n1. e4 *' WHERE id = 2",
    )
    .execute(&pool)
    .await
    .unwrap();
    pool.close().await;
    let store = SqliteStore::open(&path).await.unwrap();
    let user = UserId("local".into());
    let speed = |id: i64| {
        let store = &store;
        let user = &user;
        async move { store.game(user, GameId(id)).await.unwrap().details.speed }
    };
    assert_eq!(speed(1).await, coach_core::details::Speed::Unlimited);
    assert_eq!(speed(2).await, coach_core::details::Speed::Unknown);
}

// ---------- Step 10am: analysed games searched without their history are queued again ----------

/// Both knights out and back: the start position is on the board again after four plies.
fn repeating_game(id: &str, secs: i64, plies: usize) -> StoredGame {
    let moves: Vec<String> = ["g1f3", "g8f6", "f3g1", "f6g8"]
        .iter()
        .cycle()
        .take(plies)
        .map(|m| (*m).to_owned())
        .collect();
    let positions = coach_core::history::replay(&Fen(START_FEN.into()), &moves).unwrap();
    StoredGame {
        plies: moves
            .iter()
            .zip(positions)
            .map(|(uci, fen_before)| Ply {
                san: uci.clone(),
                uci: uci.clone(),
                fen_before,
                clock_ms: None,
            })
            .collect(),
        ..game("ann", id, secs)
    }
}

/// A game analysed the old way: every row searched from its position alone.
async fn analysed_blind(store: &SqliteStore, g: &StoredGame) -> GameId {
    let id = store.save_game(g).await.unwrap().id;
    let rows: Vec<PlyEval> = (0..=u32::try_from(g.plies.len()).unwrap())
        .map(|ply| PlyEval::bare(ply, Eval::Cp(40)))
        .collect();
    store.save_ply_evals(id, &rows).await.unwrap();
    store.set_analysis_version(&g.user, id, 2).await.unwrap();
    id
}

async fn version_of(store: &SqliteStore, id: GameId) -> i64 {
    sqlx::query("SELECT analysis_version FROM games WHERE id = ?")
        .bind(id.0)
        .fetch_one(store.pool())
        .await
        .unwrap()
        .get(0)
}

/// Takes the file back to "migration 0014 has just run": its one-time task is still to do.
async fn owe_the_redo(store: &SqliteStore) {
    sqlx::query("PRAGMA user_version = 1")
        .execute(store.pool())
        .await
        .unwrap();
}

async fn owed(store: &SqliteStore) -> i64 {
    sqlx::query("PRAGMA user_version")
        .fetch_one(store.pool())
        .await
        .unwrap()
        .get(0)
}

/// What the engine said, without the grades (opening a database grades analysed games).
async fn evals_of(store: &SqliteStore, id: GameId) -> Vec<(u32, Eval, bool)> {
    let rows = store.ply_evals(id).await.unwrap();
    rows.iter()
        .map(|r| (r.ply, r.eval, r.with_history))
        .collect()
}

#[tokio::test]
async fn s10am_5_only_affected_analysed_games_are_queued_and_only_once() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("coach.db");
    let backup = dir.path().join("coach.db.before-10am");
    let store = SqliteStore::open(&path).await.unwrap();
    let repeats = analysed_blind(&store, &repeating_game("again", 0, 4)).await;
    let plain = analysed_blind(&store, &repeating_game("plain", 1, 3)).await;
    let waiting = store
        .save_game(&repeating_game("new", 2, 4))
        .await
        .unwrap()
        .id;
    owe_the_redo(&store).await;
    let before = evals_of(&store, repeats).await;
    drop(store);

    let store = SqliteStore::open(&path).await.unwrap();
    assert_eq!(version_of(&store, repeats).await, 1, "queued again");
    assert_eq!(version_of(&store, plain).await, 2, "nothing repeats");
    assert_eq!(version_of(&store, waiting).await, 0, "never analysed");
    assert_eq!(
        evals_of(&store, repeats).await,
        before,
        "the old rows stay until new ones are saved"
    );
    // the backup holds the database as it was before anything was queued
    let kept = SqliteStore::open(&backup).await.unwrap();
    assert_eq!(count(&kept, "games").await, 3);
    drop(kept);

    // done once: a game set back by hand is not queued by the next open
    store
        .set_analysis_version(&UserId("ann".into()), repeats, 2)
        .await
        .unwrap();
    drop(store);
    let store = SqliteStore::open(&path).await.unwrap();
    assert_eq!(version_of(&store, repeats).await, 2);
    assert_eq!(owed(&store).await, 0);
}

#[tokio::test]
async fn s10am_6_no_affected_game_means_no_backup_and_an_old_backup_is_never_replaced() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("coach.db");
    let backup = dir.path().join("coach.db.before-10am");
    let store = SqliteStore::open(&path).await.unwrap();
    analysed_blind(&store, &repeating_game("plain", 0, 3)).await;
    owe_the_redo(&store).await;
    drop(store);
    let store = SqliteStore::open(&path).await.unwrap();
    assert!(!backup.exists(), "nothing to queue, nothing to back up");
    assert_eq!(owed(&store).await, 0);

    let repeats = analysed_blind(&store, &repeating_game("again", 1, 4)).await;
    owe_the_redo(&store).await;
    drop(store);
    std::fs::write(&backup, "an earlier copy").unwrap();
    let store = SqliteStore::open(&path).await.unwrap();
    assert_eq!(version_of(&store, repeats).await, 1);
    assert_eq!(std::fs::read_to_string(&backup).unwrap(), "an earlier copy");
}

#[tokio::test]
async fn s10am_6_when_the_backup_cannot_be_written_nothing_is_queued() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("coach.db");
    let store = SqliteStore::open(&path).await.unwrap();
    let repeats = analysed_blind(&store, &repeating_game("again", 0, 4)).await;
    owe_the_redo(&store).await;
    drop(store);
    // a directory where the backup would go
    std::fs::create_dir(dir.path().join("coach.db.before-10am.part")).unwrap();
    assert!(SqliteStore::open(&path).await.is_err());
    let raw = sqlx::SqlitePool::connect(&format!("sqlite://{}", path.display()))
        .await
        .unwrap();
    let version: i64 = sqlx::query("SELECT analysis_version FROM games WHERE id = ?")
        .bind(repeats.0)
        .fetch_one(&raw)
        .await
        .unwrap()
        .get(0);
    assert_eq!(version, 2);
}

#[tokio::test]
async fn s10am_5_a_game_with_a_damaged_eval_row_does_not_keep_the_database_closed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("coach.db");
    let store = SqliteStore::open(&path).await.unwrap();
    let damaged = analysed_blind(&store, &repeating_game("damaged", 0, 4)).await;
    let repeats = analysed_blind(&store, &repeating_game("again", 1, 4)).await;
    // analysed games with current stats are not read at open; the redo pass reads them all
    owe_the_redo(&store).await;
    drop(store);
    let store = SqliteStore::open(&path).await.unwrap();
    owe_the_redo(&store).await;
    for id in [damaged, repeats] {
        store
            .set_analysis_version(&UserId("ann".into()), id, 2)
            .await
            .unwrap();
    }
    sqlx::query("UPDATE ply_evals SET label = 'nonsense' WHERE game_id = ? AND ply = 1")
        .bind(damaged.0)
        .execute(store.pool())
        .await
        .unwrap();
    drop(store);
    let store = SqliteStore::open(&path).await.expect("the database opens");
    assert_eq!(
        version_of(&store, repeats).await,
        1,
        "the others are queued"
    );
    assert_eq!(owed(&store).await, 0);
}

/// As `analysed_without_stats`, with Black's move on its own position: facts replay the moves.
async fn analysed_real_moves(store: &SqliteStore, id: &str, secs: i64) -> GameId {
    let gid = analysed_without_stats(store, id, secs).await;
    let after = Fen(START_FEN.into()).after_uci("e2e4").unwrap();
    sqlx::query("UPDATE plies SET fen_before = ? WHERE game_id = ? AND ply = 1")
        .bind(after.0)
        .bind(gid.0)
        .execute(store.pool())
        .await
        .unwrap();
    gid
}

/// S10an-21: opening a database whose analysed games have no facts, or facts of another
/// version, builds them from the saved evals; the next open leaves them alone.
#[tokio::test]
async fn s10an_21_store_open_builds_the_move_facts() {
    use coach_core::movefacts::FACTS_VERSION;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("coach.db");
    let id = {
        let store = SqliteStore::open(&path).await.unwrap();
        let id = analysed_real_moves(&store, "a", 0).await;
        assert!(store.move_facts(id).await.unwrap().is_empty());
        id
    };
    let first = {
        let store = SqliteStore::open(&path).await.unwrap();
        let facts = store.move_facts(id).await.unwrap();
        let plies = store
            .game(&UserId("local".into()), id)
            .await
            .unwrap()
            .plies
            .len();
        assert!(plies > 0 && facts.len() == plies, "one row per move");
        // pretend an older build wrote them
        sqlx::query("UPDATE move_facts SET facts_version = ?, difficulty = 4")
            .bind(i64::from(FACTS_VERSION) + 1)
            .execute(store.pool())
            .await
            .unwrap();
        facts
    };
    let store = SqliteStore::open(&path).await.unwrap();
    assert_eq!(store.move_facts(id).await.unwrap(), first, "built again");
    // a second open writes nothing: a mark left in a current row stays
    sqlx::query("UPDATE move_facts SET difficulty = 4")
        .execute(store.pool())
        .await
        .unwrap();
    drop(store);
    let store = SqliteStore::open(&path).await.unwrap();
    assert!(
        store
            .move_facts(id)
            .await
            .unwrap()
            .iter()
            .all(|f| f.difficulty == 4)
    );
    // deleting a game takes its facts with it
    sqlx::query("DELETE FROM games WHERE id = ?")
        .bind(id.0)
        .execute(store.pool())
        .await
        .unwrap();
    assert_eq!(count(&store, "move_facts").await, 0, "ON DELETE CASCADE");
}

/// B-155: an analysed game that cannot be read (a damaged eval row, a damaged game row) is left
/// without facts; the database opens and the games behind it get theirs.
#[tokio::test]
async fn b155_a_damaged_game_neither_closes_the_database_nor_blocks_the_facts() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("coach.db");
    let (bad_row, bad_game, good) = {
        let store = SqliteStore::open(&path).await.unwrap();
        let bad_row = analysed_real_moves(&store, "row", 0).await;
        let bad_game = analysed_real_moves(&store, "game", 1).await;
        let good = analysed_real_moves(&store, "good", 2).await;
        // current card stats, as a database from before Step 10an has them
        coach_core::cards::backfill_stats(&store).await.unwrap();
        sqlx::query("DELETE FROM move_facts")
            .execute(store.pool())
            .await
            .unwrap();
        sqlx::query("UPDATE ply_evals SET label = 'nonsense' WHERE game_id = ?")
            .bind(bad_row.0)
            .execute(store.pool())
            .await
            .unwrap();
        sqlx::query("UPDATE games SET played_at = 9223372036854775807 WHERE id = ?")
            .bind(bad_game.0)
            .execute(store.pool())
            .await
            .unwrap();
        (bad_row, bad_game, good)
    };
    let store = SqliteStore::open(&path).await.expect("the database opens");
    assert!(!store.move_facts(good).await.unwrap().is_empty());
    for id in [bad_row, bad_game] {
        assert!(store.move_facts(id).await.unwrap().is_empty(), "{id:?}");
    }
}

// ---------- Step 10aw: an engine game remembers where it was played from ----------

#[tokio::test]
async fn s10aw_6_migration_0023_keeps_engine_games_and_a_deleted_source_only_drops_the_link() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("v22.db");
    let pool = old_database_with(&path, 22).await;
    fill_old_database(&pool).await;
    sqlx::query(
        "UPDATE games SET termination = 'resignation', speed = 'unknown', source = 'engine', \
         origin = 'engine' WHERE id = 2",
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO engine_games (game_id, level, mode, start_fen, ended_by) \
         VALUES (2, 4, 'full', ?, 'resignation')",
    )
    .bind(START)
    .execute(&pool)
    .await
    .unwrap();
    let mut before = row_counts(&pool).await;
    // 0024 (Step 10ax) adds two empty tables
    before.push(("day_puzzles".to_owned(), 0));
    before.push(("deleted_games".to_owned(), 0));
    before.push(("puzzle_tries".to_owned(), 0));
    // 0028 (Step 10br) adds one more
    before.push(("starred_games".to_owned(), 0));
    before.sort();
    pool.close().await;

    let store = SqliteStore::open(&path).await.unwrap();
    assert_eq!(row_counts(store.pool()).await, before, "every row is kept");
    let user = UserId("local".into());
    let mut info = store.engine_game(&user, GameId(2)).await.unwrap().unwrap();
    assert_eq!((info.level, info.from_game, info.from_ply), (4, None, None));
    info.from_game = Some(GameId(1));
    info.from_ply = Some(1);
    store
        .save_engine_game(&user, GameId(2), &info)
        .await
        .unwrap();
    assert_eq!(
        store
            .engine_games_from(&user, GameId(1))
            .await
            .unwrap()
            .len(),
        1
    );
    sqlx::query("DELETE FROM games WHERE id = 1")
        .execute(store.pool())
        .await
        .unwrap();
    let left = store.engine_game(&user, GameId(2)).await.unwrap().unwrap();
    assert_eq!((left.level, left.from_game, left.from_ply), (4, None, None));
}

/// Step 10bf: the tries of a database from before the table come from what it did keep, with no
/// time made up.
#[tokio::test]
async fn s10bf_2_old_answers_become_tries_with_a_day_and_no_time() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("v24.db");
    let pool = old_database_with(&path, 24).await;
    sqlx::query(
        "INSERT INTO games (id, user_id, source, source_game_id, white, black, my_color, result, \
         time_control, played_at, pgn) VALUES (1, 'local', 'chesscom', 'g1', 'me', 'rival', 'white', \
         '0-1', '600', 1700000001, '1. e4 e5 *')",
    )
    .execute(&pool)
    .await
    .unwrap();
    for (id, ply) in [(1, 2), (2, 4), (3, 6), (4, 8), (5, 10), (6, 12)] {
        sqlx::query(
            "INSERT INTO puzzles (id, user_id, game_id, ply, fen, best_uci, line) \
             VALUES (?, 'local', 1, ?, ?, 'e2e4', 'e2e4')",
        )
        .bind(id)
        .bind(ply)
        .bind(START)
        .execute(&pool)
        .await
        .unwrap();
    }
    // ply 2 first try, ply 4 after wrong moves, ply 6 failed; 99 is a puzzle that is gone
    for (item, day, quality) in [
        ("1:2", "2026-12-01", 5),
        ("1:4", "2026-12-02", 3),
        ("1:6", "2026-12-03", 1),
        ("1:99", "2026-12-04", 5),
    ] {
        sqlx::query(
            "INSERT INTO puzzle_answers (user_id, item_type, item_id, day, quality) \
             VALUES ('local', 'ply', ?, ?, ?)",
        )
        .bind(item)
        .bind(day)
        .bind(quality)
        .execute(&pool)
        .await
        .unwrap();
    }
    sqlx::query(
        "INSERT INTO puzzle_answers (user_id, item_type, item_id, day, quality) \
         VALUES ('local', 'line', 'abc', '2026-12-05', 5)",
    )
    .execute(&pool)
    .await
    .unwrap();
    // answered before the log existed: ply 8 solved, ply 10 failed. ply 12 was never answered.
    for (item, due, gap, reps) in [
        ("1:2", "2026-12-02", 1, 1),
        ("1:8", "2026-11-20", 6, 2),
        ("1:10", "2026-11-11", 1, 0),
        ("1:12", "2026-12-09", 0, 0),
    ] {
        sqlx::query(
            "INSERT INTO reviews (user_id, item_type, item_id, due_on, interval_days, reps) \
             VALUES ('local', 'ply', ?, ?, ?, ?)",
        )
        .bind(item)
        .bind(due)
        .bind(gap)
        .bind(reps)
        .execute(&pool)
        .await
        .unwrap();
    }
    pool.close().await;

    let store = SqliteStore::open(&path).await.unwrap();
    let got: Vec<(u32, String, bool, bool, Option<u32>, bool)> = store
        .puzzle_tries(&UserId("local".into()))
        .await
        .unwrap()
        .into_iter()
        .map(|(_, t)| {
            (
                t.ply,
                t.day.to_string(),
                t.at.is_some(),
                t.solved,
                t.misses,
                t.practice,
            )
        })
        .collect();
    let want = |ply, day: &str, solved, misses| (ply, day.to_owned(), false, solved, misses, false);
    assert_eq!(
        got,
        vec![
            want(10, "2026-11-10", false, Some(3)),
            want(8, "2026-11-14", true, None),
            want(2, "2026-12-01", true, Some(0)),
            want(4, "2026-12-02", true, None),
            want(6, "2026-12-03", false, Some(3)),
        ]
    );
    // the log itself is as it was
    assert_eq!(count(&store, "puzzle_answers").await, 5);
}

/// Step 10bh: the profile that was there becomes the mixed one, word for word, for every user, and
/// each speed can be saved beside it.
#[tokio::test]
async fn s10bh_2_the_upgrade_keeps_the_old_profile_as_the_mixed_one() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("v25.db");
    let pool = old_database_with(&path, 25).await;
    for (user, text) in [("local", "profile2\t5\nbuilt\tthen"), ("ann", "hers")] {
        sqlx::query("INSERT INTO human2_profiles (user_id, profile, updated_at) VALUES (?, ?, 77)")
            .bind(user)
            .bind(text)
            .execute(&pool)
            .await
            .unwrap();
    }
    pool.close().await;

    let store = SqliteStore::open(&path).await.unwrap();
    let kept: Vec<(String, String, String, i64)> = sqlx::query_as(
        "SELECT user_id, speed, profile, updated_at FROM human2_profiles ORDER BY user_id",
    )
    .fetch_all(store.pool())
    .await
    .unwrap();
    let row = |user: &str, text: &str| (user.into(), "mixed".into(), text.into(), 77);
    assert_eq!(
        kept,
        [row("ann", "hers"), row("local", "profile2\t5\nbuilt\tthen")]
    );
    let user = UserId("local".into());
    store
        .save_human2_profile(&user, SpeedBot::Rapid, "rapid")
        .await
        .unwrap();
    for (bot, text) in [
        (SpeedBot::Mixed, Some("profile2\t5\nbuilt\tthen")),
        (SpeedBot::Rapid, Some("rapid")),
        (SpeedBot::Blitz, None),
    ] {
        let found = store.human2_profile(&user, bot).await.unwrap();
        assert_eq!(found.as_deref(), text, "{bot:?}");
    }
}

#[tokio::test]
async fn s10bk_11_games_saved_before_get_the_books_code_once() {
    let store = SqliteStore::open_in_memory().await.unwrap();
    for i in 0..2 {
        store
            .save_game(&game("local", &format!("g{i}"), i))
            .await
            .unwrap();
    }
    // rows saved before Step 10bk hold the site's code and no mark
    sqlx::query("UPDATE games SET opening_eco = 'Z99', eco_checked = 0")
        .execute(store.pool())
        .await
        .unwrap();
    assert_eq!(
        coach_core::details::backfill_codes(&store).await.unwrap(),
        2
    );
    let games = store
        .games(
            &UserId("local".into()),
            Page {
                offset: 0,
                limit: 10,
            },
        )
        .await
        .unwrap();
    let want = game("local", "g0", 0);
    for g in &games {
        assert_eq!(
            g.opening_eco,
            coach_core::details::opening_code(&want.pgn, &want.plies)
        );
    }
    assert_eq!(
        coach_core::details::backfill_codes(&store).await.unwrap(),
        0
    );
}

#[tokio::test]
async fn s10bk_11_opening_the_database_gives_old_games_the_books_code() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("coach.db");
    {
        let store = SqliteStore::open(&path).await.unwrap();
        store.save_game(&game("local", "g0", 0)).await.unwrap();
        sqlx::query("UPDATE games SET opening_eco = 'Z99', eco_checked = 0")
            .execute(store.pool())
            .await
            .unwrap();
        store.pool().close().await;
    }
    let store = SqliteStore::open(&path).await.unwrap();
    let page = Page {
        offset: 0,
        limit: 10,
    };
    let games = store.games(&UserId("local".into()), page).await.unwrap();
    let want = game("local", "g0", 0);
    assert_eq!(
        games[0].opening_eco,
        coach_core::details::opening_code(&want.pgn, &want.plies)
    );
}

// ---------- Step 10br: a star on a game ----------

#[tokio::test]
async fn s10br_10_migration_0028_keeps_every_row_and_a_star_goes_with_its_game() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("v27.db");
    let pool = old_database_with(&path, 27).await;
    fill_old_database(&pool).await;
    let mut before = row_counts(&pool).await;
    before.push(("starred_games".to_owned(), 0));
    before.sort();
    pool.close().await;

    let store = SqliteStore::open(&path).await.unwrap();
    assert_eq!(row_counts(store.pool()).await, before, "every row is kept");
    let user = UserId("local".into());
    assert!(store.starred_games(&user).await.unwrap().is_empty());
    store.set_star(&user, GameId(1), true).await.unwrap();
    store.pool().close().await;
    // the star is there after the next start, and it goes with the game
    let store = SqliteStore::open(&path).await.unwrap();
    assert_eq!(store.starred_games(&user).await.unwrap(), vec![GameId(1)]);
    store.delete_game(&user, GameId(1)).await.unwrap();
    assert_eq!(count(&store, "starred_games").await, 0);
}
