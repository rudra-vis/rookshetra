-- Step 10aj: the human levels. `human_searches` keeps every search a profile was counted from, so
-- a remake searches only positions it has not seen (a position's search is an engine fact, the
-- same for every user). `human_profiles` keeps each user's own profile as its file text. Two new
-- tables; nothing is rebuilt.
CREATE TABLE human_searches (
    position   TEXT    NOT NULL,
    depth      INTEGER NOT NULL,
    nodes      INTEGER NOT NULL,
    lines      TEXT    NOT NULL,
    created_at INTEGER NOT NULL DEFAULT (CAST(strftime('%s', 'now') AS INTEGER)),
    PRIMARY KEY (position, depth, nodes)
);

CREATE TABLE human_profiles (
    user_id    TEXT    PRIMARY KEY,
    profile    TEXT    NOT NULL,
    updated_at INTEGER NOT NULL DEFAULT (CAST(strftime('%s', 'now') AS INTEGER))
);
