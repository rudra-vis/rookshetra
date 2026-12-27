-- Step 10ax: two small tables for the new look.
-- deleted_games: a game he deleted is remembered by where it came from, so Fetch never brings it back
-- (a fetch asks for games from one second before the newest one, so a deleted newest game would
-- return). Read when games are saved; nothing else reads it.
CREATE TABLE deleted_games (
    user_id        TEXT    NOT NULL,
    source         TEXT    NOT NULL,
    source_game_id TEXT    NOT NULL,
    deleted_at     INTEGER NOT NULL DEFAULT (CAST(strftime('%s', 'now') AS INTEGER)),
    PRIMARY KEY (user_id, source, source_game_id)
);

-- day_puzzles: the five new puzzles of a day, in order, kept for that day (Today). A puzzle that is
-- deleted (its game was deleted) leaves the set.
CREATE TABLE day_puzzles (
    user_id   TEXT    NOT NULL,
    day       TEXT    NOT NULL,
    position  INTEGER NOT NULL,
    puzzle_id INTEGER NOT NULL REFERENCES puzzles (id) ON DELETE CASCADE,
    PRIMARY KEY (user_id, day, position)
);
