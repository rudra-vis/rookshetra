-- Step 10ad: a game whose PGN says TimeControl "-" had no clock: its speed is Unlimited, not
-- Unknown. A game with no TimeControl tag stays Unknown. Only the label changes.
UPDATE games SET speed = 'unlimited'
 WHERE speed = 'unknown' AND instr(pgn, '[TimeControl "-"]') > 0;
