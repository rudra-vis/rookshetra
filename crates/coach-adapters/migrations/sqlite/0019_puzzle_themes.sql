-- Step 10o: the themes of the better move's line, for a weak move (coach-core themes.rs): a bit
-- set, fork 1, pin 2, hanging piece 4, back-rank mate 8, mate in 1/2/3/4 or more 16/32/64/128.
-- Rows written before this are under an older facts_version, so the backfill at store open
-- writes them again and this default is never read.
ALTER TABLE move_facts ADD COLUMN themes INTEGER NOT NULL DEFAULT 0 CHECK (themes BETWEEN 0 AND 255);
