-- Step 10aw: a game played with "Play from here" remembers the game it came from and how many
-- half-moves stood before the position. Deleting that game keeps this one, without the link.
ALTER TABLE engine_games ADD COLUMN from_game INTEGER REFERENCES games (id) ON DELETE SET NULL;
ALTER TABLE engine_games ADD COLUMN from_ply INTEGER;
