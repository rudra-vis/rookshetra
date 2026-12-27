-- Step 10aq: practice on Lichess puzzles. Kept apart from his own puzzles on purpose: no puzzle row,
-- no review, nothing the Dashboard, the streak or the hub's sections read. An answer says which
-- Lichess puzzle, in which theme and band, on which day, and whether he solved it; the level is
-- his band in a theme and the answer after which the window of that band began.
CREATE TABLE outside_answers (
    seq       INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id   TEXT    NOT NULL,
    puzzle_id TEXT    NOT NULL,
    theme     TEXT    NOT NULL,
    band      INTEGER NOT NULL CHECK (band IN (0, 1, 2)),
    day       TEXT    NOT NULL,
    solved    INTEGER NOT NULL CHECK (solved IN (0, 1))
);
CREATE INDEX outside_answers_by_user ON outside_answers (user_id, seq);

CREATE TABLE outside_level (
    user_id TEXT    NOT NULL,
    theme   TEXT    NOT NULL,
    band    INTEGER NOT NULL CHECK (band IN (0, 1, 2)),
    since   INTEGER NOT NULL,
    PRIMARY KEY (user_id, theme)
);
