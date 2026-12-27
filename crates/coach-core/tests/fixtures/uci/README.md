# Recorded Stockfish output

Real output of `vendor/stockfish` (Stockfish 19, 1 thread, from `make stockfish`), recorded once
on 2026-11-16 with `go depth N` (or `go movetime` for the two files that needed a search over
3 s, because Stockfish prints bound scores only after 3 s). Only the `info depth`, `info string
Using` and `bestmove` lines are kept. The tests replay them; no engine runs.

| File | Position / what it shows |
| --- | --- |
| `normal.txt` | start position, White to move, depth 10 |
| `black_to_move.txt` | after 1. e4, Black to move: score is from Black's side |
| `mate_in_3.txt` | White mates in 3 (`score mate 3`) |
| `being_mated.txt` | Black to move and mated in 1 (`score mate -1`) |
| `multipv.txt` | MultiPV 2: two lines per depth |
| `checkmate.txt` | fool's mate, White is mated: `info depth 0 score mate 0`, `bestmove (none)` |
| `bounds.txt` | 4.5 s search that ends on an `upperbound` line |
| `lowerbound.txt` | 4.5 s search with a `lowerbound` line |
| `multipv_37.txt` | Step 10d: MultiPV 37 at depth 12, `r1bq1rk1/ppp2ppp/2np1n2/2b1p3/2B1P3/2NP1N2/PPP2PPP/R1BQ1RK1 w - - 0 7` (37 legal moves); only depths 11 and 12 kept, recorded 2026-11-18 |
| `multipv_20_start.txt` | Step 10v: MultiPV 20 at depth 12 on the start position (20 legal moves); depths 11 and 12 kept, recorded 2026-11-23 |
| `capped_all_moves.txt` | Step 10aj: `go depth 12 nodes 20000` with MultiPV 31 (31 legal moves) on `r1bqkbnr/pppp1ppp/2n5/4p3/2B1P3/5N2/PPPP1PPP/RNBQK2R b KQkq - 3 3`; depth 5 stops after one move; every `info ... score` line and `bestmove` kept, recorded 2026-12-01 |
