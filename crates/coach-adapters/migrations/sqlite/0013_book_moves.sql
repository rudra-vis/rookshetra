-- Step 10ak: the moves of the book line a game practised (its id; NULL for games saved before,
-- which fall back to the first line with their name). A plain new column; nothing is rebuilt.
ALTER TABLE engine_games ADD COLUMN book_moves TEXT;
