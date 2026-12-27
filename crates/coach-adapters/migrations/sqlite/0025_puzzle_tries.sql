-- Step 10bf: every try at a puzzle is kept, with its time. puzzle_answers stays as it is: the
-- schedule, the streak and the first-try share go on reading it, so a redo changes none of them.
CREATE TABLE puzzle_tries (
    id       INTEGER PRIMARY KEY AUTOINCREMENT,
    user_id  TEXT    NOT NULL,
    item_id  TEXT    NOT NULL, -- "game:ply", as in puzzle_answers
    day      TEXT    NOT NULL,
    at       INTEGER,          -- unix seconds; empty for tries from before this table
    solved   INTEGER NOT NULL,
    misses   INTEGER,          -- empty when an old row did not say
    practice INTEGER NOT NULL
);
CREATE INDEX puzzle_tries_by_user ON puzzle_tries (user_id, item_id);

-- Reviews answered before the answers log existed (Step 10n): the due day minus the gap is exactly
-- the day of that answer.
INSERT INTO puzzle_tries (user_id, item_id, day, at, solved, misses, practice)
SELECT r.user_id, r.item_id, date(r.due_on, '-' || r.interval_days || ' days'), NULL, r.reps > 0,
       CASE WHEN r.reps > 0 THEN NULL ELSE 3 END, 0
FROM reviews r
WHERE r.item_type = 'ply' AND r.interval_days > 0
  AND NOT EXISTS (SELECT 1 FROM puzzle_answers a
                  WHERE a.user_id = r.user_id AND a.item_type = 'ply' AND a.item_id = r.item_id)
ORDER BY r.due_on, r.item_id;

-- The old answers: quality 3 and up was solved (review::answer), 5 with no wrong move, below 3
-- after three. No time was kept, and none is made up.
INSERT INTO puzzle_tries (user_id, item_id, day, at, solved, misses, practice)
SELECT a.user_id, a.item_id, a.day, NULL, a.quality >= 3,
       CASE WHEN a.quality >= 5 THEN 0 WHEN a.quality < 3 THEN 3 END, 0
FROM puzzle_answers a
WHERE a.item_type = 'ply'
  AND EXISTS (SELECT 1 FROM puzzles p
              WHERE p.user_id = a.user_id AND p.game_id || ':' || p.ply = a.item_id)
ORDER BY a.id;
