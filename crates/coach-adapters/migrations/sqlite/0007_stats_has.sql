-- Step 10ab: what a game's moves were, kept as numbers so the filter panel and the sort can ask
-- the database. `*_has` is a mask of search::HasKind::bit (blunder 1, miss 2, brilliant 4, missed
-- mate 8); `*_mistakes` is the card's count (Inaccuracy, Mistake, Miss and Blunder together).
-- Rows written before this are under an older rules_version, so the backfill at store open
-- writes them again and these defaults are never read.
ALTER TABLE game_stats ADD COLUMN white_has INTEGER NOT NULL DEFAULT 0;
ALTER TABLE game_stats ADD COLUMN black_has INTEGER NOT NULL DEFAULT 0;
ALTER TABLE game_stats ADD COLUMN white_mistakes INTEGER NOT NULL DEFAULT 0;
ALTER TABLE game_stats ADD COLUMN black_mistakes INTEGER NOT NULL DEFAULT 0;
