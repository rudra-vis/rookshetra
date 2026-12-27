-- Step 6: puzzles keep their best score (the side to move's view, like an engine line) and are
-- unique per position; reviews count the wrong answers since the last scheduled review.
ALTER TABLE puzzles ADD COLUMN best_cp INTEGER;
ALTER TABLE puzzles ADD COLUMN best_mate INTEGER;
CREATE UNIQUE INDEX puzzles_position ON puzzles (user_id, game_id, ply);

ALTER TABLE reviews ADD COLUMN misses INTEGER NOT NULL DEFAULT 0;
