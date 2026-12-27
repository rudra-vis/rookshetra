-- Step 10an: what is known about every move of an analysed game (coach-core movefacts.rs). It is
-- built from the saved evals and built again when facts_version changes. A new table; nothing is
-- rebuilt.
CREATE TABLE move_facts (
    game_id       INTEGER NOT NULL REFERENCES games (id) ON DELETE CASCADE,
    ply           INTEGER NOT NULL,
    facts_version INTEGER NOT NULL,
    piece         TEXT    NOT NULL,
    kinds         INTEGER NOT NULL CHECK (kinds BETWEEN 0 AND 15),
    phase         TEXT    NOT NULL CHECK (phase IN ('opening', 'middlegame', 'endgame')),
    clock_share   REAL,
    gap           REAL,
    difficulty    INTEGER NOT NULL CHECK (difficulty BETWEEN 0 AND 4),
    only_move     INTEGER NOT NULL CHECK (only_move IN (0, 1)),
    reason        TEXT,
    turning_point INTEGER NOT NULL CHECK (turning_point IN (0, 1)),
    PRIMARY KEY (game_id, ply)
);
