-- Step 10b, Analysis v2: two engine lines per position and a grade per move.
-- The runner-up's score is stored like the best score: a centipawn column or a mate column, from
-- White's view. A row from before v2 has neither (NULL both), which is how it is told apart.
ALTER TABLE ply_evals ADD COLUMN second_cp INTEGER;
ALTER TABLE ply_evals ADD COLUMN second_mate INTEGER;
ALTER TABLE ply_evals ADD COLUMN grade TEXT;

-- 0 = never analysed, 1 = analysed before Step 10b, 2 = Analysis v2.
ALTER TABLE games ADD COLUMN analysis_version INTEGER NOT NULL DEFAULT 0;
-- a game that already has evals was analysed before this step
UPDATE games SET analysis_version = 1
 WHERE EXISTS (SELECT 1 FROM ply_evals WHERE ply_evals.game_id = games.id);
