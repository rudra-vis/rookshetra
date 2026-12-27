# The corpus of the chess correctness check (Step 10al)

Picked and recorded on 2026-11-26 by `make oracle ORACLE_ARGS=--record` (Stockfish 19,
`make stockfish`, 1 thread). `cargo test` replays it offline; `make oracle` re-runs every check
live on the same corpus. Fixed seeds: the same sources give the same picks. Only public data;
nothing from anyone's own games; no player names.

| File | What | Source |
| --- | --- | --- |
| `puzzles.tsv` | 1,000 puzzles (`sample`: 250 in each rating band under 1000, 1000-1499, 1500-1999, 2000+; popularity 90+, 1,000+ plays), spare ones for the threat check (`extra`) and 100 with more than one mating move at the end (`mate`) | Lichess puzzle database, `database.lichess.org/lichess_db_puzzle.csv.zst`, CC0 |
| `games.tsv` | 50 standard games with Lichess's computer analysis: 25 of the account maia1, 15 of maia5 (bots that play amateurs), 10 of DrNykterstein; id, ratings, moves, scores, judgments, accuracy | Lichess games export, `lichess.org/api/games/user/<name>?analysed=true&evals=true&accuracy=true` |
| `answers_puzzles.tsv` | the engine's answer to every search of the hint, threat and checker checks (depth 12, one line, the line of play cut to 10 moves) | Stockfish 19 |
| `answers_games.tsv` | every position of the 50 games at depth 16, two lines (what a game review asks) | Stockfish 19 |
| `only_moves.tsv` | 200 positions of the games where the app says "only move" (picked by seed from the recorded answers), searched by plain Stockfish at depth 16 with two lines (Step 10an) | Stockfish 19 asked directly |
| `scores.tsv` | 500 positions searched by plain Stockfish at depth 12: its score lines of the two deepest iterations and `bestmove` | Stockfish 19 asked directly |
| `tablebase.tsv` | 100 positions of four pieces or fewer (the files in `syzygy/` cover them) with the answer | `tablebase.lichess.ovh/standard` |
| `tablebase_live.tsv` | the positions `make oracle` asks about: 500 of five pieces or fewer, 100 of six or seven | positions from the puzzle database (50-move count set to 0), answers from the same API |
| `perft.tsv` | move-path counts of the standard positions | `chessprogramming.org/Perft_Results` (position 3, depth 5, is 674,624; the page's footnote mark was dropped) |
| `syzygy/*.rtbw` | 27 small win/draw/loss tables of 3 and 4 pieces, checked against the published SHA-256 | `tablebase.lichess.ovh/tables/standard/3-4-5-wdl/` |
