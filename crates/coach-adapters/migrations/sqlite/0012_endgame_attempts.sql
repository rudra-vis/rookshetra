-- Step 10l: attempts at endgame drills. They are not games and count in nothing about him; their
-- SM-2 state lives in `reviews` with item_type 'endgame'. A new table; nothing is rebuilt.
CREATE TABLE endgame_attempts (
    id        INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id   TEXT    NOT NULL,
    game_id   INTEGER NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    ply       INTEGER NOT NULL,
    result    TEXT    NOT NULL CHECK (result IN ('win', 'draw', 'loss')),
    moves     TEXT    NOT NULL,
    played_at INTEGER NOT NULL
);

CREATE INDEX endgame_attempts_by_user ON endgame_attempts (user_id, played_at);
