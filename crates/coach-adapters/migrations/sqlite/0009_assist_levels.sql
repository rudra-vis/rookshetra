-- Step 10af: assist levels. The help mode of Step 10k ('assisted', 'no_assist') becomes a level
-- (full, coach, light, none, custom), with what a Custom game ticked (`helpers`, a JSON list) and
-- how many hints and undos the game had. SQLite cannot change a CHECK, so `engine_games` is
-- rebuilt; nothing references it, so no foreign key setting has to change.

CREATE TABLE engine_games_new (
    game_id    INTEGER PRIMARY KEY REFERENCES games (id) ON DELETE CASCADE,
    level      INTEGER NOT NULL,
    mode       TEXT    NOT NULL CHECK (mode IN ('full', 'coach', 'light', 'none', 'custom')),
    start_fen  TEXT    NOT NULL,
    ended_by   TEXT    NOT NULL,
    created_at INTEGER NOT NULL DEFAULT (CAST(strftime('%s', 'now') AS INTEGER)),
    helpers    TEXT    NOT NULL DEFAULT '[]',
    hints      INTEGER NOT NULL DEFAULT 0,
    undos      INTEGER NOT NULL DEFAULT 0
);

INSERT INTO engine_games_new (game_id, level, mode, start_fen, ended_by, created_at)
SELECT game_id, level,
       CASE mode WHEN 'assisted' THEN 'full' WHEN 'no_assist' THEN 'none' ELSE mode END,
       start_fen, ended_by, created_at
FROM engine_games;

DROP TABLE engine_games;
ALTER TABLE engine_games_new RENAME TO engine_games;
