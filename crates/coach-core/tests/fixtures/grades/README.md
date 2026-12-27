# Recorded Stockfish output for the move grades (Step 10a)

Real output of `vendor/stockfish` (Stockfish 19, 1 thread, from `make stockfish`), recorded once
on 2026-11-18 with `setoption name MultiPV value N` and `go depth D`. Only the `info depth ...
pv` lines, `info string Using` and `bestmove` are kept, as in `../uci/`. The tests in
`tests/grades_recorded.rs` replay them through the UCI parser; no engine runs.

| Files | Position | Depth, MultiPV | What it shows |
| --- | --- | --- | --- |
| `sacrifice_before`, `sacrifice_after` | `r1b1kb1r/1pqpnppp/p1n1p3/8/2BNP3/P1N5/1PP2PPP/R1BQK2R w KQkq - 1 8`, then after `d4b5` | 18, 2 and 1 | Brilliant: Nb5 is the engine's best (+4.44, runner-up +0.45) and its line gives up a knight for a pawn (material down 2 after 4 plies). From Lichess puzzle `00vf5` (CC0 puzzle database, already in `../lichess_puzzles.tsv`). |
| `puzzle_a`, `puzzle_b`, `puzzle_c_best`, `puzzle_d_dud` | Lichess puzzle `002GQ`: `5rk1/5ppp/4p3/4N3/8/1Pn5/5PPP/5RK1 w - - 0 28`; after `f1c1`; after `c3e2`; after `c3d5` | 16; `puzzle_b` is MultiPV 2, the rest 1 | Great: after White's blunder Rc1?, Black's only winning move is Ne2+ (+7.83, runner-up Nd5 +0.05). Miss: Black plays the runner-up Nd5 instead and gives the win back. The blunder itself is a Blunder (drop 44). |
| `fischer_before`, `fischer_after` | Byrne v Fischer 1956 before 17...Be6: `r3r1k1/pp3pbp/1qp3p1/2B5/2BP2b1/Q1n2N2/P4PPP/3R1K1R b - - 4 17`, then after `g4e6` | 20, 2 and 1 | An edge of the Brilliant rule: the queen sacrifice is the best move by far, but the engine line (Qxc3 Qxc5 dxc5 Bxc3) wins the queen back inside 4 plies, so it grades Great, not Brilliant. |

Checked by hand when picked: the sacrifice line really is a sacrifice (move, `a6b5`, `c3b5`,
`c7b8`: White is a knight down for a pawn); the puzzle drops (44 points for the blunder, 44.5 for
the dud) are above the Miss share; Fischer's line nets to 0 material at 4 plies.

## Game 200 (Step 10x)

`game200_pos42` to `game200_pos73`: Stockfish 19, depth 16, MultiPV 2, 1 thread, recorded on
2026-11-23 for the positions of ply 42, 43, 50, 51, 52, 68, 69, 72 and 73 of game 200 (7thrank_rk
vs rooky_rk, played 2026-10-05; the FEN of each position is in `tests/grades_recorded.rs`). The
positions are before and after the moves chess.com graded next to the app (Known gaps, G1).

| Move | Recorded | What it shows |
| --- | --- | --- |
| 22. Nf4 (ply 42) | pos42 (best Qf6, mate 3), pos43 (Black mated in 8 more) | Miss: a mate in 3 made much longer |
| 26. O-O (ply 50) | pos50 (mate 3), pos51 (Black mated in 3 more) | Excellent: the mate is one move slower |
| 26... g5 (ply 51) | pos51 (mated in 3, best b3), pos52 (mate in 3) | Best: Black's defence is as long as the best |
| 35. Qdc6+ (ply 68) | pos68 (mate in 1), pos69 (Black mated in 2 more) | Miss: a mate in 1 not played |
| 37. Qf8+ (ply 72) | pos72 (mate in 1), pos73 (Black mated in 2 more) | Miss: a mate in 1 not played |

`game200_pos73` has one legal move, so it has one line.

