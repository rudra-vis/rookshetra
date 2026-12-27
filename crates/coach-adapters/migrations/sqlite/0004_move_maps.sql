-- Step 10d, the move map: one search of every legal move of a position at a depth. One row per
-- candidate move, best first (idx). The key is the first four FEN fields, so move counters do
-- not split a position. Positions are public facts, so the table has no user.
CREATE TABLE move_maps (
    position TEXT NOT NULL,
    depth INTEGER NOT NULL,
    idx INTEGER NOT NULL,
    uci TEXT NOT NULL,
    eval_white_cp INTEGER,
    mate_white INTEGER,
    pv TEXT NOT NULL,
    PRIMARY KEY (position, depth, idx)
);
