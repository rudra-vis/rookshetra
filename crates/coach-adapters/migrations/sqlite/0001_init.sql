-- Chess Coach SQLite schema (Engineering section 4). Times are unix seconds (UTC),
-- dates are YYYY-MM-DD text, so ordering by the column orders by time.

CREATE TABLE games (
    id             INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id        TEXT    NOT NULL,
    source         TEXT    NOT NULL CHECK (source IN ('lichess', 'chesscom')),
    source_game_id TEXT    NOT NULL,
    white          TEXT    NOT NULL,
    black          TEXT    NOT NULL,
    my_color       TEXT    CHECK (my_color IN ('white', 'black')),
    result         TEXT    NOT NULL CHECK (result IN ('1-0', '0-1', '1/2-1/2', '*')),
    time_control   TEXT    NOT NULL,
    my_rating      INTEGER,
    played_at      INTEGER NOT NULL,
    pgn            TEXT    NOT NULL,
    opening_eco    TEXT,
    created_at     INTEGER NOT NULL DEFAULT (CAST(strftime('%s', 'now') AS INTEGER)),
    UNIQUE (user_id, source, source_game_id)
);
CREATE INDEX games_latest ON games (user_id, played_at DESC, id DESC);

CREATE TABLE plies (
    game_id    INTEGER NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    ply        INTEGER NOT NULL,
    fen_before TEXT    NOT NULL,
    san        TEXT    NOT NULL,
    uci        TEXT    NOT NULL,
    clock_ms   INTEGER,
    PRIMARY KEY (game_id, ply)
);

CREATE TABLE ply_evals (
    game_id         INTEGER NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    ply             INTEGER NOT NULL,
    eval_white_cp   INTEGER,
    mate_white      INTEGER,
    best_uci        TEXT,
    pv              TEXT,
    second_best_uci TEXT,
    depth           INTEGER,
    label           TEXT,
    PRIMARY KEY (game_id, ply),
    -- exactly one of a centipawn score and a mate score
    CHECK ((eval_white_cp IS NULL) <> (mate_white IS NULL))
);

CREATE TABLE sync_state (
    user_id        TEXT    NOT NULL,
    source         TEXT    NOT NULL CHECK (source IN ('lichess', 'chesscom')),
    username       TEXT    NOT NULL,
    last_played_at INTEGER NOT NULL,
    created_at     INTEGER NOT NULL DEFAULT (CAST(strftime('%s', 'now') AS INTEGER)),
    PRIMARY KEY (user_id, source)
);

CREATE TABLE puzzles (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id    TEXT    NOT NULL,
    game_id    INTEGER NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    ply        INTEGER NOT NULL,
    fen        TEXT    NOT NULL,
    best_uci   TEXT    NOT NULL,
    line       TEXT    NOT NULL,
    created_at INTEGER NOT NULL DEFAULT (CAST(strftime('%s', 'now') AS INTEGER))
);

-- item_id is "<game id>:<ply>" while item_type is 'ply'; Step 6 adds the SM-2 scheduler on top.
CREATE TABLE reviews (
    user_id       TEXT    NOT NULL,
    item_type     TEXT    NOT NULL,
    item_id       TEXT    NOT NULL,
    due_on        TEXT    NOT NULL,
    interval_days INTEGER NOT NULL DEFAULT 0,
    ease          REAL    NOT NULL DEFAULT 2.5,
    reps          INTEGER NOT NULL DEFAULT 0,
    created_at    INTEGER NOT NULL DEFAULT (CAST(strftime('%s', 'now') AS INTEGER)),
    PRIMARY KEY (user_id, item_type, item_id)
);

CREATE TABLE openings (
    eco   TEXT NOT NULL,
    name  TEXT NOT NULL,
    epd   TEXT NOT NULL PRIMARY KEY,
    moves TEXT NOT NULL
);
