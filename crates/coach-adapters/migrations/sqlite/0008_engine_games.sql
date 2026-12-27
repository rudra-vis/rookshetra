-- Step 10k: games played against the engine. `games` is rebuilt exactly the way 0005 did (SQLite
-- cannot change a CHECK): the source list now allows 'engine' and so does origin. Foreign keys are
-- switched off in Rust before sqlx starts and `foreign_key_check` runs after, because dropping
-- `games` with them on would delete the plies, evals and puzzles (B-071: sqlx ignores
-- `-- no-transaction`).
--
-- Two new tables hold what only engine games have: `engine_games` (the level, the help mode, the
-- start position, how it ended) and `live_game` (the one game in progress, as JSON, so closing the
-- app mid-game and opening it again shows the game where it was).

CREATE TABLE games_new (
    id               INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id          TEXT    NOT NULL,
    source           TEXT    NOT NULL CHECK (source IN ('lichess', 'chesscom', 'file', 'engine')),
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
    origin           TEXT    NOT NULL DEFAULT 'own' CHECK (origin IN ('own', 'study', 'engine')),
    UNIQUE (user_id, source, source_game_id)
);

INSERT INTO games_new (id, user_id, source, source_game_id, white, black, my_color, result,
                       time_control, my_rating, played_at, pgn, opening_eco, created_at,
                       analysis_version, white_elo, black_elo, termination, speed,
                       opening_family, origin)
SELECT id, user_id, source, source_game_id, white, black, my_color, result,
       time_control, my_rating, played_at, pgn, opening_eco, created_at,
       analysis_version, white_elo, black_elo, termination, speed,
       opening_family, origin
FROM games;

-- keep the AUTOINCREMENT high-water mark, so an id that was used once is never handed out again
UPDATE sqlite_sequence
   SET seq = MAX(seq, COALESCE((SELECT seq FROM sqlite_sequence WHERE name = 'games'), 0))
 WHERE name = 'games_new';

DROP TABLE games;
ALTER TABLE games_new RENAME TO games;

CREATE INDEX games_latest ON games (user_id, played_at DESC, id DESC);
CREATE INDEX games_origin ON games (user_id, origin);

CREATE TABLE engine_games (
    game_id    INTEGER PRIMARY KEY REFERENCES games (id) ON DELETE CASCADE,
    level      INTEGER NOT NULL,
    mode       TEXT    NOT NULL CHECK (mode IN ('assisted', 'no_assist')),
    start_fen  TEXT    NOT NULL,
    ended_by   TEXT    NOT NULL,
    created_at INTEGER NOT NULL DEFAULT (CAST(strftime('%s', 'now') AS INTEGER))
);

CREATE TABLE live_game (
    user_id    TEXT    PRIMARY KEY,
    state      TEXT    NOT NULL,
    updated_at INTEGER NOT NULL
);
