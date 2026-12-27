-- Step 10ap: the engine-checked looks of a puzzle (colour swapped, mirrored) and the look a review
-- was last scheduled with. A look the engine did not confirm stays as a row with kept = 0, so it is
-- not searched again. A review with no last look was never scheduled: its puzzle is shown as played.
ALTER TABLE reviews ADD COLUMN last_look TEXT;

CREATE TABLE puzzle_looks (
    puzzle_id INTEGER NOT NULL REFERENCES puzzles (id) ON DELETE CASCADE,
    look      TEXT    NOT NULL CHECK (look IN ('colour_swap', 'mirror')),
    kept      INTEGER NOT NULL CHECK (kept IN (0, 1)),
    fen       TEXT    NOT NULL,
    best_uci  TEXT    NOT NULL,
    line      TEXT    NOT NULL,
    best_cp   INTEGER,
    best_mate INTEGER,
    PRIMARY KEY (puzzle_id, look)
);
