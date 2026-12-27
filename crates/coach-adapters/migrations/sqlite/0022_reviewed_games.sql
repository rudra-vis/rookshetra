-- Step 10t: which games he has opened the review of, and on which day (the first one). Today picks
-- the one game to look at from the games not in this table. Kept apart from reviews and the answers
-- log, so no schedule and no streak ever reads it.
CREATE TABLE reviewed_games (
    user_id TEXT    NOT NULL,
    game_id INTEGER NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    day     TEXT    NOT NULL,
    PRIMARY KEY (user_id, game_id)
);
