# puzzles.csv

20 mate-in-1/2/3 puzzles (6, 8 and 6) picked with a fixed seed from the first 20 000 rows of the
Lichess puzzle database (https://database.lichess.org/#puzzles, CC0). Columns: `puzzle_id`; `fen`,
the position after the opponent's first move (made with Stockfish's `d` command, so it is the
position the player sees); `first_move`, the puzzle's first solution move; `mate_in`, from the
puzzle's `mateInN` theme. Used by `s4_9_twenty_lichess_mate_puzzles_first_move_matches`.
