-- Step 10bk: the code of an opening comes from our book, like its name. Games saved before hold the
-- site's own code, which did not always belong to the name. They are marked here and read once when
-- the database opens; a game saved from now on has the book's code already.
ALTER TABLE games ADD COLUMN eco_checked INTEGER NOT NULL DEFAULT 1;
UPDATE games SET eco_checked = 0;
