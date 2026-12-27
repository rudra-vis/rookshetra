-- Step 10e: game details. SQLite cannot change a CHECK, and the source list must now allow
-- 'file', so `games` is rebuilt the way the SQLite docs describe ("Making Other Kinds Of Table
-- Schema Changes"): new table, copy, drop, rename.
--
-- plies, ply_evals and puzzles reference games (id) ON DELETE CASCADE, so dropping `games` with
-- foreign keys ON would delete them. `PRAGMA foreign_keys = OFF` does nothing inside a
-- transaction, and sqlx 0.8.6 runs every SQLite migration in one (it ignores `-- no-transaction`),
-- so the pragma is set in Rust (`SqliteStore::migrated`) on the same connection before sqlx
-- starts. That function also runs `PRAGMA foreign_key_check` afterwards and refuses to open the
-- database if it finds a broken reference.
--
-- New columns: white_elo, black_elo, termination, speed, opening_family (all NULL until the
-- backfill reads them from the stored PGN) and origin ('own' or 'study', default 'own').

CREATE TABLE games_new (
    id               INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id          TEXT    NOT NULL,
    source           TEXT    NOT NULL CHECK (source IN ('lichess', 'chesscom', 'file')),
    source_game_id   TEXT    NOT NULL,
    white            TEXT    NOT NULL,
    black            TEXT    NOT NULL,
    my_color         TEXT    CHECK (my_color IN ('white', 'black')),
    result           TEXT    NOT NULL CHECK (result IN ('1-0', '0-1', '1/2-1/2', '*')),
    time_control     TEXT    NOT NULL,
    my_rating        INTEGER,
    played_at        INTEGER NOT NULL,
    pgn              TEXT    NOT NULL,
    opening_eco      TEXT,
    created_at       INTEGER NOT NULL DEFAULT (CAST(strftime('%s', 'now') AS INTEGER)),
    analysis_version INTEGER NOT NULL DEFAULT 0,
    white_elo        INTEGER,
    black_elo        INTEGER,
    termination      TEXT,
    speed            TEXT,
    opening_family   TEXT,
    origin           TEXT    NOT NULL DEFAULT 'own' CHECK (origin IN ('own', 'study')),
    UNIQUE (user_id, source, source_game_id)
);

INSERT INTO games_new (id, user_id, source, source_game_id, white, black, my_color, result,
                       time_control, my_rating, played_at, pgn, opening_eco, created_at,
                       analysis_version)
SELECT id, user_id, source, source_game_id, white, black, my_color, result,
       time_control, my_rating, played_at, pgn, opening_eco, created_at, analysis_version
FROM games;

-- keep the AUTOINCREMENT high-water mark, so an id that was used once is never handed out again
UPDATE sqlite_sequence
   SET seq = MAX(seq, COALESCE((SELECT seq FROM sqlite_sequence WHERE name = 'games'), 0))
 WHERE name = 'games_new';

DROP TABLE games;
ALTER TABLE games_new RENAME TO games;

CREATE INDEX games_latest ON games (user_id, played_at DESC, id DESC);
CREATE INDEX games_origin ON games (user_id, origin);

