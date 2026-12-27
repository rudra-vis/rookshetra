-- Step 10am: an eval row says whether its search was told the moves before the position.
ALTER TABLE ply_evals ADD COLUMN with_history INTEGER NOT NULL DEFAULT 0;
-- 1: the games analysed without their history are still to be queued (done once, in code, which
-- sets this back to 0)
PRAGMA user_version = 1;
