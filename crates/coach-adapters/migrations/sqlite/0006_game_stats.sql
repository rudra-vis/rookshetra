-- Step 10g: what a game card shows, saved once when a game's analysis finishes. One row per
-- game: each side's accuracy and ten grade counts (comma text, in Grade order), under the
-- rules_version that made them. A row under another version is stale: cards hide it and the
-- backfill at store open writes it again.
CREATE TABLE game_stats (
    game_id        INTEGER PRIMARY KEY REFERENCES games (id) ON DELETE CASCADE,
    rules_version  INTEGER NOT NULL,
    white_accuracy REAL,
    black_accuracy REAL,
    white_counts   TEXT    NOT NULL,
    black_counts   TEXT    NOT NULL
);
