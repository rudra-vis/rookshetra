-- Step 10n: where a puzzle comes from, and the log of scheduled answers behind the streak.
-- Every puzzle saved before this step is a mistake puzzle. The log starts empty: the streak
-- counts from the first answer after this step.
ALTER TABLE puzzles ADD COLUMN kind TEXT NOT NULL DEFAULT 'mistake';

CREATE TABLE puzzle_answers (
    id        INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id   TEXT    NOT NULL,
    item_type TEXT    NOT NULL,
    item_id   TEXT    NOT NULL,
    day       TEXT    NOT NULL,
    quality   INTEGER NOT NULL
);
CREATE INDEX puzzle_answers_by_user_day ON puzzle_answers (user_id, day);
