-- Step 10ae: the book line a game against the engine practised (NULL when none). A plain new
-- column; nothing is rebuilt.
ALTER TABLE engine_games ADD COLUMN book_line TEXT;
