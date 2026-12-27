-- Step 10bh: a bot for each time control. A user has one profile per speed: 'bullet', 'blitz',
-- 'rapid', 'classical', and 'mixed' for the one made from games of every speed, which is what each
-- row here was until now. SQLite cannot change a primary key, so the table is written again; every
-- row goes over as it is.
CREATE TABLE human2_profiles_new (
    user_id    TEXT    NOT NULL,
    speed      TEXT    NOT NULL,
    profile    TEXT    NOT NULL,
    updated_at INTEGER NOT NULL DEFAULT (CAST(strftime('%s', 'now') AS INTEGER)),
    PRIMARY KEY (user_id, speed)
);
INSERT INTO human2_profiles_new (user_id, speed, profile, updated_at)
SELECT user_id, 'mixed', profile, updated_at FROM human2_profiles;
DROP TABLE human2_profiles;
ALTER TABLE human2_profiles_new RENAME TO human2_profiles;
