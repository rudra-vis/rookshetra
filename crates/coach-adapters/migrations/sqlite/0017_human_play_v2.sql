-- Step 10as: the second human engine. Its profile has its own table, so Step 10aj's stays as it is,
-- and a saved engine game keeps which of the two played (NULL: a Stockfish level, or a game saved
-- before this step). Nothing is rebuilt.
CREATE TABLE human2_profiles (
    user_id    TEXT    PRIMARY KEY,
    profile    TEXT    NOT NULL,
    updated_at INTEGER NOT NULL DEFAULT (CAST(strftime('%s', 'now') AS INTEGER))
);

ALTER TABLE engine_games ADD COLUMN human_engine TEXT;
