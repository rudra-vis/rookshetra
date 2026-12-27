-- Step 10br: the games with a star, to find again under Starred on Games. Any game of the user's may
-- have one; it goes with the game.
CREATE TABLE starred_games (
    user_id TEXT    NOT NULL,
    game_id INTEGER NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    PRIMARY KEY (user_id, game_id)
);
