# Chess correctness report

Every kind of chess number Rookshetra shows, compared with a reference that nobody on this project wrote. Made by `make oracle` on 2026-12-03 (a run on the recorded corpus). Engine: Stockfish 19, 1 thread; the hint and Show threats at depth 12, game reviews at depth 16.

References:

- Lichess puzzle database (CC0, database.lichess.org).
- Lichess's computer analysis of public games of the accounts maia1, maia5 and DrNykterstein, from its games export; its formulas from lila `ba1e02f6`, scalachess `176d2f70` and scalalib `68c51f9e`.
- The Lichess tablebase API (tablebase.lichess.ovh): exact results of endgames.
- Published move-path counts (chessprogramming.org, Perft Results).
- Plain Stockfish asked directly, and two second implementations written for these checks (a square-by-square board for trades and Square control).

"met" means the bar was reached; every miss is listed under its check with its reason. "reported" numbers have no bar.

## Results

| Check | Bar | Result | Verdict |
| --- | --- | --- | --- |
| `corpus-puzzles`: The recorded puzzles are the database's rows today | 100% | 1220 of 1220 (100.0%) | met |
| `corpus-games`: The recorded games are what Lichess exports today | none | 50 of 50 (100.0%) | reported |
| `perft`: Legal moves: every path counted to a depth, against the published numbers | 100% | 38 of 38 (100.0%) | met |
| `exchange`: Who wins a trade: every capture and every piece, against a second, separate search | 100% | 414769 of 414769 (100.0%) | met |
| `exchange-order`: Pieces where the result differs when both sides may capture in any order, not cheapest-first (a known limit) | none | 377673 of 377679 (100.0%) | reported |
| `control`: Square control: how many pieces cover each square, against a square-by-square walk | 100% | 2560000 of 2560000 (100.0%) | met |
| `control-captures`: Square control against real captures of a dummy piece (pins, kings and checks sorted out) | 100% | 1136411 of 1136411 (100.0%) | met |
| `app-scores`: Scores: what the app reads from Stockfish, against plain Stockfish asked directly | 100% | 500 of 500 (100.0%) | met |
| `hint`: Hint: the app suggests the puzzle's winning move | 97% of the puzzles | 989 of 1000 (98.9%) | met |
| `threat`: Show threats: the arrow is the puzzle's winning move | 95% of the puzzles | 985 of 1000 (98.5%) | met |
| `puzzle-checker`: Puzzle answers: the winning move is accepted, and so is every other mate on the last move | 100% | 1349 of 1349 (100.0%) | met |
| `why`: Why the better move: every reason on a card or a move-map hover (a mate, material a line wins, a threat stopped or made), checked again by the second board, the recursive exchange search and the engine's mate score | 100% | 2162 of 2162 (100.0%) | met |
| `move-facts`: Move facts: every "greedy capture", "hung a piece" and "ignored a threat", checked again with a second board and the separate trade search | 100% | 71 of 71 (100.0%) | met |
| `only-move`: Only move: where the app says there was one good move, plain Stockfish (two lines, depth 16) also puts the second 20 or more points of win chance behind | 95% of the positions | 197 of 200 (98.5%) | met |
| `lichess-judgments`: Win chance: Lichess's Inaccuracy, Mistake and Blunder rebuilt from its scores with the app's win-chance curve | every judged move equal | 515 of 515 (100.0%) | met |
| `lichess-accuracy`: Accuracy: rebuilt from Lichess's scores with its settings, against its own number | every player within 0.6 (it exports whole numbers) | 100 of 100 (100.0%) | met |
| `accuracy-app`: Accuracy as the app shows it (its engine, its settings) next to Lichess's number | none | 60 of 100 (60.0%) | reported |
| `accuracy-rules`: Accuracy with the app's settings on Lichess's own scores: the part that is the formula | none | 65 of 100 (65.0%) | reported |
| `grades-app`: Move grades as the app shows them next to Lichess's judgments (moves two or more steps apart are listed) | none | 3634 of 3692 (98.4%) | reported |
| `grades-rules`: The app's grade rules on Lichess's own scores: the part that is the rules | none | 3661 of 3692 (99.2%) | reported |
| `human-levels`: Human levels: no tier opens with 1.g4 in 1,000 seeded starts, and Easy plays more moves that are not good-or-better than Best on the positions the profile came from | every case | 4 of 4 (100.0%) | met |
| `human-levels-v2`: Human levels v2: every replay row of the checks table on Easy and Best (Mid reported; the spread rows reported, not gated), no 1.g4, Easy errs more than Best, and no two self-play games the same | every case | 59 of 59 (100.0%) | met |
| `tablebase`: Endgame verdicts marked "tablebase": equal to the Lichess tablebase | 100% | 500 of 500 (100.0%) | met |
| `estimate-6-7`: Endgames with 6 or 7 pieces, marked "engine estimate": how often it agrees with the tablebase | none | 99 of 100 (99.0%) | reported |

## `corpus-puzzles`

The recorded puzzles are the database's rows today.

No misses.

## `corpus-games`

The recorded games are what Lichess exports today.

No misses.

## `perft`

Legal moves: every path counted to a depth, against the published numbers.

- move paths counted: 805094875

No misses.

## `exchange`

Who wins a trade: every capture and every piece, against a second, separate search.

No misses.

## `exchange-order`

Pieces where the result differs when both sides may capture in any order, not cheapest-first (a known limit).

<details><summary>Misses: 6</summary>

- 6r1/ppp4k/3p2pP/3Pn3/7q/PP5R/2P3Q1/1K6 b - - 7 39 piece on h6: cheapest-first wins 0, the best order 1
- r1r3k1/p4pp1/4pn1p/3p4/1n1P1P2/2Q2N2/1PP2PPP/qNKR3R w - - 7 19 piece on c2: cheapest-first wins 1, the best order 0
- 8/8/4K1kP/6q1/5B2/8/8/8 b - - 1 56 piece on h6: cheapest-first wins 0, the best order 1
- 2r2rk1/p4pp1/4pn1p/3p4/1n1P1P2/2Q2N2/qPPN1PPP/2KR3R w - - 5 18 piece on c2: cheapest-first wins 1, the best order 0
- 6r1/ppp4k/3p2pP/3P4/2n4q/PP5R/2P3Q1/1K6 w - - 8 40 piece on h6: cheapest-first wins 0, the best order 1
- 6r1/ppp4k/2np2pP/3P4/7q/PP5R/2P3Q1/1K6 w - - 8 40 piece on h6: cheapest-first wins 0, the best order 1

</details>

## `control`

Square control: how many pieces cover each square, against a square-by-square walk.

No misses.

## `control-captures`

Square control against real captures of a dummy piece (pins, kings and checks sorted out).

- counted as covering but unable to capture because of a pinned piece: 11563
- counted as covering but unable to capture because of the king onto a defended square: 41257
- counted as covering but unable to capture because of its side is in check: 25328
- left out, a king stands on the square, or no dummy position is legal: 56235

No misses.

## `app-scores`

Scores: what the app reads from Stockfish, against plain Stockfish asked directly.

- positions with a mate for White: 81, for Black: 58

No misses.

## `hint`

Hint: the app suggests the puzzle's winning move.

<details><summary>Misses: 11</summary>

- puzzle mLDhJ (rating 1789, advantage long master opening trappedPiece): winning move c2e4, the hint says g1f3. At depth 20 the engine finds it: the app's depth 12 is too shallow for this one.
- puzzle xVYlL (rating 1739, advantage attraction endgame long): winning move e4e5, the hint says d2b2. At depth 20 the engine finds it: the app's depth 12 is too shallow for this one.
- puzzle BI118 (rating 1763, advantage long middlegame sacrifice): winning move d1d3, the hint says h4e7. At depth 20 the engine finds it: the app's depth 12 is too shallow for this one.
- puzzle EeBiK (rating 2374, crushing endgame master masterVsMaster quietMove veryLong): winning move g4h5, the hint says g4h3. At depth 20 the engine finds it: the app's depth 12 is too shallow for this one.
- puzzle MKXPn (rating 2589, advantage middlegame veryLong): winning move e2d3, the hint says d2c4. At depth 20 the engine finds it: the app's depth 12 is too shallow for this one.
- puzzle BZ1J0 (rating 2064, attraction mate mateIn4 middlegame sacrifice veryLong): winning move f3h3, the hint says c6e7. At depth 20 the engine finds it: the app's depth 12 is too shallow for this one.
- puzzle YQUgB (rating 2157, advantage fork long middlegame): winning move g7c3, the hint says b2c1. At depth 20 the engine finds it: the app's depth 12 is too shallow for this one.
- puzzle V5b3Y (rating 2154, advantage long middlegame): winning move g7h6, the hint says e7f5. At depth 20 the engine finds it: the app's depth 12 is too shallow for this one.
- puzzle hEo3m (rating 2238, crushing long master middlegame pin sacrifice): winning move b3b6, the hint says b7d5. At depth 20 the engine finds it: the app's depth 12 is too shallow for this one.
- puzzle ffggz (rating 2821, advancedPawn crushing endgame promotion rookEndgame veryLong): winning move d2d6, the hint says d2d4. At depth 20 the engine finds it: the app's depth 12 is too shallow for this one.
- puzzle 6Xa5u (rating 3032, crushing endgame pawnEndgame veryLong): winning move b5b6, the hint says h4g5. At depth 20 the engine finds it: the app's depth 12 is too shallow for this one.

</details>

## `threat`

Show threats: the arrow is the puzzle's winning move.

- left out, the solver is in check, so the other side cannot have the move: 44

<details><summary>Misses: 15</summary>

- puzzle luxiz (rating 1277, advancedPawn crushing endgame long master pawnEndgame): winning move e4e3, Show threats said no threat. The engine does find the move, but the app reads it as a piece escaping (a quiet move by a piece the player can take) with no follow-up: from its new square the next best move neither mates nor wins material at once.
- puzzle zDUTq (rating 1360, bishopEndgame crushing endgame short): winning move g3g4, Show threats said no threat. The engine does find the move, but it is not counted as a threat: the other side has 59% with the move and still 51% if the player moves first, so having the move changes less than 10 points and the move takes no material at once.
- puzzle mLDhJ (rating 1789, advantage long master opening trappedPiece): winning move c2e4, Show threats said no threat. The engine's move at depth 12 is another one. At depth 20 the engine finds it: the app's depth 12 is too shallow for this one.
- puzzle xVYlL (rating 1739, advantage attraction endgame long): winning move e4e5, Show threats said no threat. The engine's move at depth 12 is another one. At depth 20 the engine finds it: the app's depth 12 is too shallow for this one.
- puzzle BI118 (rating 1763, advantage long middlegame sacrifice): winning move d1d3, Show threats drew h4e7. The engine's move at depth 12 is another one. At depth 20 the engine finds it: the app's depth 12 is too shallow for this one.
- puzzle EeBiK (rating 2374, crushing endgame master masterVsMaster quietMove veryLong): winning move g4h5, Show threats said no threat. The engine's move at depth 12 is another one. At depth 20 the engine finds it: the app's depth 12 is too shallow for this one.
- puzzle MKXPn (rating 2589, advantage middlegame veryLong): winning move e2d3, Show threats drew d2c4. The engine's move at depth 12 is another one. At depth 20 the engine finds it: the app's depth 12 is too shallow for this one.
- puzzle BZ1J0 (rating 2064, attraction mate mateIn4 middlegame sacrifice veryLong): winning move f3h3, Show threats drew c6e7. The engine's move at depth 12 is another one. At depth 20 the engine finds it: the app's depth 12 is too shallow for this one.
- puzzle YQUgB (rating 2157, advantage fork long middlegame): winning move g7c3, Show threats drew b2c1. The engine's move at depth 12 is another one. At depth 20 the engine finds it: the app's depth 12 is too shallow for this one.
- puzzle V5b3Y (rating 2154, advantage long middlegame): winning move g7h6, Show threats drew e7f5. The engine's move at depth 12 is another one. At depth 20 the engine finds it: the app's depth 12 is too shallow for this one.
- puzzle hEo3m (rating 2238, crushing long master middlegame pin sacrifice): winning move b3b6, Show threats drew b7d5. The engine's move at depth 12 is another one. At depth 20 the engine finds it: the app's depth 12 is too shallow for this one.
- puzzle ffggz (rating 2821, advancedPawn crushing endgame promotion rookEndgame veryLong): winning move d2d6, Show threats drew d2d4. The engine's move at depth 12 is another one. At depth 20 the engine finds it: the app's depth 12 is too shallow for this one.
- puzzle 6Xa5u (rating 3032, crushing endgame pawnEndgame veryLong): winning move b5b6, Show threats said no threat. The engine's move at depth 12 is another one. At depth 20 the engine finds it: the app's depth 12 is too shallow for this one.
- puzzle Xn3C3 (rating 2260, crushing defensiveMove endgame pawnEndgame veryLong): winning move d4c5, Show threats said no threat. The engine does find the move, but it is not counted as a threat: the other side has 59% with the move and still 50% if the player moves first, so having the move changes less than 10 points and the move takes no material at once.
- puzzle PRWOY (rating 2025, advantage enPassant endgame short): winning move e4f3, Show threats said no threat. The winning move takes a pawn in passing (en passant), which can only be done on the very next move; with the move handed over, that chance is gone, and Show threats never draws it.

</details>

## `puzzle-checker`

Puzzle answers: the winning move is accepted, and so is every other mate on the last move.

- other mating moves tried: 129

No misses.

## `why`

Why the better move: every reason on a card or a move-map hover (a mate, material a line wins, a threat stopped or made), checked again by the second board, the recursive exchange search and the engine's mate score.

- weak moves (Inaccuracy or worse, both sides) with at least one reason on the card: 346 of 568
- reasons said, keeps the score: 231
- reasons said, makes a threat: 651
- reasons said, mates: 221
- reasons said, stops a threat: 574
- reasons said, wins material: 716
- left out, the kept score (a number from the engine, not a board fact): 231

No misses.

## `move-facts`

Move facts: every "greedy capture", "hung a piece" and "ignored a threat", checked again with a second board and the separate trade search.

- greedy capture: 12; hung a piece: 22; ignored a threat: 37

No misses.

## `only-move`

Only move: where the app says there was one good move, plain Stockfish (two lines, depth 16) also puts the second 20 or more points of win chance behind.

<details><summary>Misses: 3</summary>

- 5rk1/p4p1p/6p1/R7/3p1q2/8/P1P3QK/8 w - - 10 42: plain Stockfish's gap is 1.7
- 8/1R4pp/4ppk1/1B2pb2/Pb6/1P6/1K5r/8 w - - 8 36: plain Stockfish's gap is 0.9
- 8/5K2/7R/8/8/8/pr4kp/8 w - - 20 55: plain Stockfish's gap is 0.6

</details>

## `lichess-judgments`

Win chance: Lichess's Inaccuracy, Mistake and Blunder rebuilt from its scores with the app's win-chance curve.

- left out, Lichess offered no better line, so it judges nothing: 3177

No misses.

## `lichess-accuracy`

Accuracy: rebuilt from Lichess's scores with its settings, against its own number.

- equal after rounding: 97 of 100; largest difference 0.56

No misses.

## `accuracy-app`

Accuracy as the app shows it (its engine, its settings) next to Lichess's number.

- typical (median) difference 4.3 points, largest 20.1; on average the app is 5.0 points above Lichess
- "passed" here only counts players within 5 points

<details><summary>Misses: 40</summary>

- game ZoRJRgFF White: app 40.7, Lichess 33
- game 1jpjWbjJ Black: app 88.5, Lichess 80
- game EW25NaOy White: app 74.4, Lichess 57
- game EW25NaOy Black: app 65.1, Lichess 45
- game SvByYBUB White: app 85.1, Lichess 78
- game m0fKub5e White: app 86.3, Lichess 77
- game m0fKub5e Black: app 92.0, Lichess 86
- game FZC9TXBf Black: app 81.2, Lichess 75
- game aA3luFre Black: app 73.6, Lichess 65
- game 8pyMMC0E White: app 74.9, Lichess 67
- game foCCTiwv Black: app 64.2, Lichess 59
- game yc6i8PZe White: app 68.3, Lichess 63
- game yc6i8PZe Black: app 79.1, Lichess 74
- game HFWt25xD Black: app 94.2, Lichess 88
- game bY64rv2l White: app 93.1, Lichess 88
- game FhmRWuot White: app 89.4, Lichess 76
- game QDc0ciE9 White: app 89.8, Lichess 77
- game mnPLJXnU White: app 94.0, Lichess 87
- game mnPLJXnU Black: app 82.7, Lichess 74
- game glizeUzb White: app 82.9, Lichess 67
- game 9cSPqis3 White: app 61.0, Lichess 50
- game 9cSPqis3 Black: app 77.5, Lichess 68
- game cWFHLB9l White: app 82.3, Lichess 77
- game tN7oZyG5 White: app 73.1, Lichess 67
- game AR08W1TF White: app 44.2, Lichess 39
- game CF2iWh6Q White: app 82.5, Lichess 77
- game CF2iWh6Q Black: app 71.2, Lichess 62
- game RkThROio White: app 92.1, Lichess 84
- game RkThROio Black: app 89.7, Lichess 80
- game TYNMuZ1S Black: app 78.6, Lichess 66
- game fPOfyFzz Black: app 89.7, Lichess 70
- game zk7ZbQK8 White: app 44.2, Lichess 51
- game vpAFfMu2 Black: app 93.0, Lichess 85
- game nccrgjDe Black: app 77.3, Lichess 64
- game NCp7rApo Black: app 87.7, Lichess 78
- game 6p6wZYne Black: app 79.8, Lichess 61
- game ISM7VlxD White: app 84.4, Lichess 75
- game jVopdEdo Black: app 86.4, Lichess 79
- game iVshKPMF White: app 82.6, Lichess 68
- game J3C5rR4Z White: app 80.5, Lichess 62

</details>

## `accuracy-rules`

Accuracy with the app's settings on Lichess's own scores: the part that is the formula.

- typical (median) difference 3.3 points, largest 19.4; on average the app is 4.0 points above Lichess
- "passed" here only counts players within 5 points

<details><summary>Misses: 35</summary>

- game PE37alxF White: app 72.3, Lichess 62
- game PE37alxF Black: app 86.5, Lichess 80
- game ZoRJRgFF White: app 40.6, Lichess 33
- game 1jpjWbjJ Black: app 89.3, Lichess 80
- game EW25NaOy White: app 75.5, Lichess 57
- game EW25NaOy Black: app 64.4, Lichess 45
- game SvByYBUB White: app 84.2, Lichess 78
- game m0fKub5e White: app 87.1, Lichess 77
- game m0fKub5e Black: app 92.2, Lichess 86
- game 8pyMMC0E White: app 72.9, Lichess 67
- game foCCTiwv Black: app 64.0, Lichess 59
- game bY64rv2l White: app 93.6, Lichess 88
- game mnPLJXnU White: app 92.5, Lichess 87
- game mnPLJXnU Black: app 81.8, Lichess 74
- game 9cSPqis3 White: app 57.3, Lichess 50
- game 9cSPqis3 Black: app 78.3, Lichess 68
- game cWFHLB9l White: app 82.4, Lichess 77
- game AR08W1TF Black: app 67.2, Lichess 61
- game CF2iWh6Q White: app 83.0, Lichess 77
- game CF2iWh6Q Black: app 71.9, Lichess 62
- game RkThROio White: app 90.7, Lichess 84
- game RkThROio Black: app 88.0, Lichess 80
- game TYNMuZ1S Black: app 77.5, Lichess 66
- game fPOfyFzz Black: app 88.2, Lichess 70
- game zk7ZbQK8 White: app 44.0, Lichess 51
- game zk7ZbQK8 Black: app 45.0, Lichess 53
- game vpAFfMu2 Black: app 91.2, Lichess 85
- game nccrgjDe Black: app 77.8, Lichess 64
- game NCp7rApo Black: app 87.0, Lichess 78
- game 6p6wZYne Black: app 76.9, Lichess 61
- game ISM7VlxD White: app 83.6, Lichess 75
- game jVopdEdo Black: app 85.0, Lichess 79
- game iVshKPMF White: app 82.7, Lichess 68
- game J3C5rR4Z White: app 81.4, Lichess 62
- game zR8HRccT Black: app 44.2, Lichess 60

</details>

## `grades-app`

Move grades as the app shows them next to Lichess's judgments (moves two or more steps apart are listed).

- same step: 3307; one step apart: 327; two or more: 58 (of 3692 moves)
- two or more steps apart because the two engines score the move differently: 12
- two or more steps apart because the app's Miss rules: 16
- two or more steps apart because the app's pieces rule in a decided game: 20
- two or more steps apart because Lichess judges nothing where it offers no better line: 1
- two or more steps apart because the same loss, different rules (bands or checkmate rules): 9

<details><summary>Misses: 58</summary>

- game qOOvnJoc move 6... Ba5: app mistake (the move gave up 10 to 20 win points; lost 10 points), Lichess nothing (lost 2 points): the two engines score the move differently; asked again at depth 22, the app's engine says the move gave up 9 points
- game qOOvnJoc move 45. Qg2+: app miss (the app's Miss rule: a quick checkmate was let go; lost 0 points), Lichess nothing (lost 0 points): the app's Miss rules
- game qOOvnJoc move 48. Qf2+: app miss (the app's Miss rule: a quick checkmate was let go; lost 1 points), Lichess nothing (lost 0 points): the app's Miss rules
- game m0fKub5e move 27... Qg5+: app miss (the app's Miss rule: a quick checkmate was let go; lost 0 points), Lichess nothing (lost 0 points): the app's Miss rules
- game m0fKub5e move 29... Qe7+: app miss (the app's Miss rule: a quick checkmate was let go; lost 0 points), Lichess nothing (lost 0 points): the app's Miss rules
- game m0fKub5e move 31. Ke3: app mistake (the game was already decided and pieces were given away; lost 0 points), Lichess nothing (lost 0 points): the app's pieces rule in a decided game
- game m0fKub5e move 36... Qd4+: app miss (the app's Miss rule: a quick checkmate was let go; lost 0 points), Lichess nothing (lost 0 points): the app's Miss rules
- game m0fKub5e move 39... Qd3+: app miss (the app's Miss rule: a quick checkmate was let go; lost 0 points), Lichess nothing (lost 0 points): the app's Miss rules
- game FZC9TXBf move 26... Nb2: app mistake (the game was already decided and pieces were given away; lost 4 points), Lichess nothing (lost 3 points): the app's pieces rule in a decided game
- game aA3luFre move 25. Rd8+: app mistake (the game was already decided and pieces were given away; lost 2 points), Lichess nothing (lost 1 points): the app's pieces rule in a decided game
- game HFWt25xD move 12... Nc6: app mistake (the game was already decided and pieces were given away; lost 1 points), Lichess nothing (lost 2 points): the app's pieces rule in a decided game
- game HFWt25xD move 57. g8=N+: app mistake (the move gave up 10 to 20 win points; lost 18 points), Lichess nothing (lost 13 points): Lichess judges nothing where it offers no better line
- game HFWt25xD move 57... Kg7: app best (the app counts it as a sound move; lost 0 points), Lichess Blunder (lost 13 points): the two engines score the move differently; asked again at depth 22, the app's engine says the move gave up 0 points
- game HFWt25xD move 58. Nd7: app good (the app counts it as a sound move; lost 2 points), Lichess Blunder (lost 22 points): the two engines score the move differently; asked again at depth 22, the app's engine says the move gave up 4 points
- game HFWt25xD move 58... Kxh8: app excellent (the app counts it as a sound move; lost 2 points), Lichess Blunder (lost 22 points): the two engines score the move differently; asked again at depth 22, the app's engine says the move gave up 0 points
- game HFWt25xD move 63... Ke6: app blunder (the move gave up 20 or more win points; lost 23 points), Lichess nothing (lost 0 points): the two engines score the move differently; asked again at depth 22, the app's engine says the move gave up 15 points
- game HFWt25xD move 64. Ke4: app miss (the app's Miss rule: the opponent's mistake was handed back; lost 23 points), Lichess nothing (lost 0 points): the two engines score the move differently; asked again at depth 22, the app's engine says the move gave up 12 points
- game HFWt25xD move 66. Ke5: app mistake (the move gave up 10 to 20 win points; lost 12 points), Lichess nothing (lost 0 points): the two engines score the move differently; asked again at depth 22, the app's engine says the move gave up 0 points
- game HFWt25xD move 67. Kd4: app blunder (the move gave up 20 or more win points; lost 23 points), Lichess nothing (lost 0 points): the two engines score the move differently; asked again at depth 22, the app's engine says the move gave up 0 points
- game HFWt25xD move 69... Kc6: app best (the app counts it as a sound move; lost 0 points), Lichess Blunder (lost 25 points): the two engines score the move differently; asked again at depth 22, the app's engine says the move gave up 0 points
- game bY64rv2l move 27. c3: app mistake (the game was already decided and pieces were given away; lost 3 points), Lichess nothing (lost 4 points): the app's pieces rule in a decided game
- game WPPV3BSG move 41. h3: app miss (the app's Miss rule: a quick checkmate was let go; lost 0 points), Lichess nothing (lost 0 points): the app's Miss rules
- game FhmRWuot move 7... Nc6: app good (the app counts it as a sound move; lost 4 points), Lichess Mistake (lost 10 points): the two engines score the move differently; asked again at depth 22, the app's engine says the move gave up 5 points
- game FhmRWuot move 33... Rh4+: app mistake (the game was already decided and pieces were given away; lost 1 points), Lichess nothing (lost 0 points): the app's pieces rule in a decided game
- game FhmRWuot move 40. Kh1: app good (the app counts it as a sound move; lost 4 points), Lichess Mistake (lost 0 points): the same loss, different rules (bands or checkmate rules)
- game QDc0ciE9 move 41... h3: app mistake (the game was already decided and pieces were given away; lost 5 points), Lichess nothing (lost 0 points): the app's pieces rule in a decided game
- game QDc0ciE9 move 49... Kh1: app mistake (the game was already decided and pieces were given away; lost 1 points), Lichess nothing (lost 0 points): the app's pieces rule in a decided game
- game 9cSPqis3 move 12. gxf3: app mistake (the game was already decided and pieces were given away; lost 1 points), Lichess nothing (lost 0 points): the app's pieces rule in a decided game
- game 9cSPqis3 move 21. Ng5: app mistake (the game was already decided and pieces were given away; lost 1 points), Lichess nothing (lost 0 points): the app's pieces rule in a decided game
- game 9cSPqis3 move 23. f3: app mistake (the game was already decided and pieces were given away; lost 1 points), Lichess nothing (lost 0 points): the app's pieces rule in a decided game
- game 9cSPqis3 move 24. Kg3: app mistake (the game was already decided and pieces were given away; lost 0 points), Lichess nothing (lost 0 points): the app's pieces rule in a decided game
- game 9cSPqis3 move 32... Nf2+: app miss (the app's Miss rule: a quick checkmate was let go; lost 0 points), Lichess nothing (lost 0 points): the app's Miss rules
- game 9cSPqis3 move 35... Nd3+: app miss (the app's Miss rule: a quick checkmate was let go; lost 0 points), Lichess nothing (lost 0 points): the app's Miss rules
- game cWFHLB9l move 23. exd5: app mistake (the game was already decided and pieces were given away; lost 6 points), Lichess nothing (lost 4 points): the app's pieces rule in a decided game
- game tN7oZyG5 move 55. Kf2: app best (the app counts it as a sound move; lost 0 points), Lichess Mistake (lost 0 points): the same loss, different rules (bands or checkmate rules)
- game CF2iWh6Q move 17... Nb4: app good (the app counts it as a sound move; lost 3 points), Lichess Mistake (lost 1 points): the same loss, different rules (bands or checkmate rules)
- game zk7ZbQK8 move 41. g5: app miss (the app's Miss rule: a quick checkmate was let go; lost 0 points), Lichess nothing (lost 0 points): the app's Miss rules
- game zk7ZbQK8 move 44. Bb4: app miss (the app's Miss rule: a quick checkmate was let go; lost 3 points), Lichess nothing (lost 0 points): the app's Miss rules
- game zk7ZbQK8 move 48. Bf6: app inaccuracy (the move gave up 5 to 10 win points; lost 8 points), Lichess Blunder (lost 5 points): the same loss, different rules (bands or checkmate rules)
- game zk7ZbQK8 move 57. Bf6: app excellent (the app counts it as a sound move; lost 1 points), Lichess Mistake (lost 2 points): the same loss, different rules (bands or checkmate rules)
- game zk7ZbQK8 move 60... Qe4+: app excellent (the app counts it as a sound move; lost 1 points), Lichess Mistake (lost 1 points): the same loss, different rules (bands or checkmate rules)
- game zk7ZbQK8 move 61. Kc4: app best (the app counts it as a sound move; lost 0 points), Lichess Mistake (lost 1 points): the same loss, different rules (bands or checkmate rules)
- game zk7ZbQK8 move 71... Qf5+: app miss (the app's Miss rule: a quick checkmate was let go; lost 0 points), Lichess nothing (lost 0 points): the app's Miss rules
- game AKRLKWCz move 6... Nf6: app mistake (the move gave up 10 to 20 win points; lost 12 points), Lichess nothing (lost 3 points): the two engines score the move differently; asked again at depth 22, the app's engine says the move gave up 13 points
- game AKRLKWCz move 27... cxb3: app inaccuracy (the move gave up 5 to 10 win points; lost 8 points), Lichess Blunder (lost 5 points): the same loss, different rules (bands or checkmate rules)
- game AKRLKWCz move 30. Rhg7+: app miss (the app's Miss rule: a quick checkmate was let go; lost 0 points), Lichess nothing (lost 0 points): the app's Miss rules
- game vpAFfMu2 move 25. Kd2: app mistake (the game was already decided and pieces were given away; lost 1 points), Lichess nothing (lost 1 points): the app's pieces rule in a decided game
- game vpAFfMu2 move 31... Kg8: app mistake (the game was already decided and pieces were given away; lost 2 points), Lichess nothing (lost 2 points): the app's pieces rule in a decided game
- game vpAFfMu2 move 32. Rf8+: app mistake (the game was already decided and pieces were given away; lost 0 points), Lichess nothing (lost 0 points): the app's pieces rule in a decided game
- game vpAFfMu2 move 33... Kxf8: app good (the app counts it as a sound move; lost 3 points), Lichess Mistake (lost 4 points): the same loss, different rules (bands or checkmate rules)
- game XctMPOir move 77. Kg3: app miss (the app's Miss rule: a quick checkmate was let go; lost 0 points), Lichess nothing (lost 0 points): the app's Miss rules
- game 4daIU89p move 60... Kf7: app mistake (the game was already decided and pieces were given away; lost 3 points), Lichess nothing (lost 3 points): the app's pieces rule in a decided game
- game AechvtNa move 37. f4: app miss (the app's Miss rule: a quick checkmate was let go; lost 0 points), Lichess nothing (lost 0 points): the app's Miss rules
- game 6p6wZYne move 11... Nf6: app mistake (the game was already decided and pieces were given away; lost 5 points), Lichess nothing (lost 5 points): the app's pieces rule in a decided game
- game ISM7VlxD move 21. Rab1: app mistake (the game was already decided and pieces were given away; lost 3 points), Lichess nothing (lost 1 points): the app's pieces rule in a decided game
- game HqjDTU4A move 44... Rb3+: app mistake (the game was already decided and pieces were given away; lost 4 points), Lichess nothing (lost 4 points): the app's pieces rule in a decided game
- game zR8HRccT move 64. Qc3: app miss (the app's Miss rule: a quick checkmate was let go; lost 0 points), Lichess nothing (lost 0 points): the app's Miss rules
- game kAdOQKeh move 60. Kf4: app good (the app counts it as a sound move; lost 5 points), Lichess Mistake (lost 12 points): the two engines score the move differently; asked again at depth 22, the app's engine says the move gave up 6 points

</details>

## `grades-rules`

The app's grade rules on Lichess's own scores: the part that is the rules.

- same step: 3526; one step apart: 135; two or more: 31 (of 3692 moves)
- two or more steps apart because the app's Miss rules: 18
- two or more steps apart because Lichess judges nothing where it offers no better line: 2
- two or more steps apart because the same loss, different rules (bands or checkmate rules): 11

<details><summary>Misses: 31</summary>

- game qOOvnJoc move 45. Qg2+: app miss (the app's Miss rule: a quick checkmate was let go; lost 0 points), Lichess nothing (lost 0 points): the app's Miss rules
- game qOOvnJoc move 48. Qf2+: app miss (the app's Miss rule: a quick checkmate was let go; lost 0 points), Lichess nothing (lost 0 points): the app's Miss rules
- game m0fKub5e move 27... Qg5+: app miss (the app's Miss rule: a quick checkmate was let go; lost 0 points), Lichess nothing (lost 0 points): the app's Miss rules
- game m0fKub5e move 29... Qe7+: app miss (the app's Miss rule: a quick checkmate was let go; lost 0 points), Lichess nothing (lost 0 points): the app's Miss rules
- game m0fKub5e move 36... Qd4+: app miss (the app's Miss rule: a quick checkmate was let go; lost 0 points), Lichess nothing (lost 0 points): the app's Miss rules
- game m0fKub5e move 39... Qd3+: app miss (the app's Miss rule: a quick checkmate was let go; lost 0 points), Lichess nothing (lost 0 points): the app's Miss rules
- game HFWt25xD move 32. Rxb7: app miss (the app's Miss rule: a quick checkmate was let go; lost 0 points), Lichess nothing (lost 0 points): the app's Miss rules
- game HFWt25xD move 57. g8=N+: app mistake (the move gave up 10 to 20 win points; lost 15 points), Lichess nothing (lost 13 points): Lichess judges nothing where it offers no better line
- game HFWt25xD move 69. Ne4+: app blunder (the move gave up 20 or more win points; lost 27 points), Lichess nothing (lost 25 points): Lichess judges nothing where it offers no better line
- game FhmRWuot move 40. Kh1: app good (the app counts it as a sound move; lost 3 points), Lichess Mistake (lost 0 points): the same loss, different rules (bands or checkmate rules)
- game FhmRWuot move 42. Kh1: app miss (the app's Miss rule: the opponent's mistake was handed back; lost 50 points), Lichess nothing (lost 48 points): the app's Miss rules
- game QDc0ciE9 move 55. Rg6+: app miss (the app's Miss rule: the opponent's mistake was handed back; lost 50 points), Lichess nothing (lost 48 points): the app's Miss rules
- game mnPLJXnU move 14... Bd7: app good (the app counts it as a sound move; lost 5 points), Lichess Mistake (lost 2 points): the same loss, different rules (bands or checkmate rules)
- game glizeUzb move 36. Kc1: app miss (the app's Miss rule: the opponent's mistake was handed back; lost 49 points), Lichess nothing (lost 48 points): the app's Miss rules
- game 9cSPqis3 move 32... Nf2+: app miss (the app's Miss rule: a quick checkmate was let go; lost 0 points), Lichess nothing (lost 0 points): the app's Miss rules
- game 9cSPqis3 move 35... Nd3+: app miss (the app's Miss rule: a quick checkmate was let go; lost 0 points), Lichess nothing (lost 0 points): the app's Miss rules
- game tN7oZyG5 move 55. Kf2: app good (the app counts it as a sound move; lost 3 points), Lichess Mistake (lost 0 points): the same loss, different rules (bands or checkmate rules)
- game CF2iWh6Q move 17... Nb4: app good (the app counts it as a sound move; lost 3 points), Lichess Mistake (lost 1 points): the same loss, different rules (bands or checkmate rules)
- game zk7ZbQK8 move 41. g5: app miss (the app's Miss rule: a quick checkmate was let go; lost 0 points), Lichess nothing (lost 0 points): the app's Miss rules
- game zk7ZbQK8 move 44. Bb4: app miss (the app's Miss rule: a quick checkmate was let go; lost 0 points), Lichess nothing (lost 0 points): the app's Miss rules
- game zk7ZbQK8 move 48. Bf6: app inaccuracy (the move gave up 5 to 10 win points; lost 8 points), Lichess Blunder (lost 5 points): the same loss, different rules (bands or checkmate rules)
- game zk7ZbQK8 move 49... Kg6: app inaccuracy (the move gave up 5 to 10 win points; lost 9 points), Lichess Blunder (lost 7 points): the same loss, different rules (bands or checkmate rules)
- game zk7ZbQK8 move 50. a4: app inaccuracy (the move gave up 5 to 10 win points; lost 9 points), Lichess Blunder (lost 7 points): the same loss, different rules (bands or checkmate rules)
- game zk7ZbQK8 move 57. Bf6: app good (the app counts it as a sound move; lost 4 points), Lichess Mistake (lost 2 points): the same loss, different rules (bands or checkmate rules)
- game zk7ZbQK8 move 61. Kc4: app good (the app counts it as a sound move; lost 4 points), Lichess Mistake (lost 1 points): the same loss, different rules (bands or checkmate rules)
- game AKRLKWCz move 27... cxb3: app inaccuracy (the move gave up 5 to 10 win points; lost 8 points), Lichess Blunder (lost 5 points): the same loss, different rules (bands or checkmate rules)
- game AKRLKWCz move 30. Rhg7+: app miss (the app's Miss rule: a quick checkmate was let go; lost 0 points), Lichess nothing (lost 0 points): the app's Miss rules
- game XctMPOir move 77. Kg3: app miss (the app's Miss rule: a quick checkmate was let go; lost 0 points), Lichess nothing (lost 0 points): the app's Miss rules
- game AechvtNa move 37. f4: app miss (the app's Miss rule: a quick checkmate was let go; lost 0 points), Lichess nothing (lost 0 points): the app's Miss rules
- game 6p6wZYne move 15... Rg8: app good (the app counts it as a sound move; lost 5 points), Lichess Mistake (lost 2 points): the same loss, different rules (bands or checkmate rules)
- game zR8HRccT move 64. Qc3: app miss (the app's Miss rule: a quick checkmate was let go; lost 0 points), Lichess nothing (lost 0 points): the app's Miss rules

</details>

## `human-levels`

Human levels: no tier opens with 1.g4 in 1,000 seeded starts, and Easy plays more moves that are not good-or-better than Best on the positions the profile came from.

- first moves as White, 1000 starts each: Easy: d4 84, a4 76, a3 75, e4 75, c3 72, g3 69, Nc3 68, b3 67, d3 65, e3 62, h3 62, c4 58, Nf3 54, b4 25, f3 21, h4 20, f4 18, Nh3 18, Na3 11; Mid: d4 87, e4 78, a4 75, a3 71, Nc3 71, c3 71, b3 69, h3 69, d3 67, c4 66, g3 64, e3 63, Nf3 56, b4 18, f3 17, Nh3 17, f4 15, h4 15, Na3 11; Best: d4 87, e4 79, a4 76, c3 73, a3 72, Nc3 71, h3 70, b3 69, d3 68, c4 66, g3 65, e3 63, Nf3 56, b4 18, f3 16, Nh3 15, f4 14, h4 14, Na3 8
- moves that are not good-or-better, one seeded move at each of 824 positions: Easy 35.0%, Mid 30.8%, Best 30.2% (the real opponents: 40.9%, 34.8%, 31.6%)

No misses.

## `human-levels-v2`

Human levels v2: every replay row of the checks table on Easy and Best (Mid reported; the spread rows reported, not gated), no 1.g4, Easy errs more than Best, and no two self-play games the same.

- `Own profile (human levels: new), built 2026-12-03`
- `first moves as White, 1000 seeded starts each: Easy: e4 95, Nf3 93, d4 90, b3 81, a3 79, g3 79; Mid: d4 102, e4 87, a3 85, b3 81, e3 78, Nf3 78; Best: d4 96, e4 86, a3 81, e3 81, b3 79, a4 76`
- `1.g4 played: 0 times (it must be 0)`
- `Easy against its opponents (ranks 1-60), replayed on their 1091 positions with 20 seeds`
- `  row                                                    opponents     bot  bar          result`
- `  pawns given away                                            2.38    3.03  0.5-1.5x     pass`
- `  knights given away                                          2.66    2.78  0.5-1.5x     pass`
- `  bishops given away                                          1.92    2.34  0.5-1.5x     pass`
- `  rooks given away                                            0.92    0.98  0.5-1.5x     pass`
- `  queens given away                                           1.28    1.46  0.5-1.5x     pass`
- `  pawn moves                                                 29.24   30.18  within 4     pass`
- `  knight moves                                               22.46   20.51  within 4     pass`
- `  bishop moves                                               16.68   16.42  within 4     pass`
- `  rook moves                                                  8.34    7.67  within 4     pass`
- `  queen moves                                                12.01   12.92  within 4     pass`
- `  king moves                                                 11.27   12.29  within 4     pass`
- `  hung pieces                                                 3.30    2.88  at most 1.3x pass`
- `  pieces put where a pawn takes them, quiet move              0.46    0.45  0.5-1.5x     pass`
- `  pieces put where a pawn takes them, after a capture         0.37    0.33  0.5-1.5x     pass`
- `  same piece on the next move                                35.91   33.49  within 3     pass`
- `  weak move after a weak move                                53.17   56.83  within 4     pass`
- `  weak move after a good move                                35.69   36.97  within 4     pass`
- `  weak moves with 0-1 pieces in danger                       27.64   28.43  within 10    pass`
- `  weak moves with 2 pieces in danger                         50.40   54.71  within 10    pass`
- `  weak moves with 3 pieces in danger                         47.13   49.04  within 10    pass`
- `  weak moves with 4+ pieces in danger                        55.77   57.79  within 10    pass`
- `  best move among good moves                                 42.31   38.92  within 5     pass`
- `  weak move 1 move after a mistake                           52.56   56.77  within 5     pass`
- `  weak move 2 moves after a mistake                          38.58   39.09  within 5     pass`
- `  weak move 3 moves after a mistake                          29.09   29.56  within 5     pass`
- `  weak move 4-5 moves after a mistake                        37.50   36.30  within 5     pass`
- `  weak move 6-9 moves after a mistake                        32.20   32.85  within 5     pass`
- `  held out, built on one half and read on the other (not gated): 26 of 27 rows pass; not: weak move 4-5 moves after a mistake (37.6 / 32.1)`
- `  held out, pawn takes it per 100 moves: quiet move: opponents 0.43, bot 0.34; after a capture: opponents 0.39, bot 0.40`
- `  spread between games, reported, not gated: 40 games, each paired with a real game of the level by its seed and read over as many moves; 40 of them reached that length`
- `  row                                            opponents     bot  ratio  95% range     result`
- `  spread of weak moves between games                 17.14   16.70   0.97  0.72-1.35     inside`
- `  spread of pawn moves between games                 15.94   15.84   0.99  0.67-1.46     inside`
- `  spread of knight moves between games               14.49   15.71   1.08  0.70-1.41     inside`
- `  spread of bishop moves between games               11.38   13.43   1.18  0.75-1.32     inside`
- `  spread of rook moves between games                  7.98    8.63   1.08  0.62-1.54     inside`
- `  spread of queen moves between games                14.17    9.68   0.68  0.61-1.62     inside`
- `  spread of king moves between games                  8.63    6.28   0.73  0.66-1.47     inside`
- `  its own whole games: 10 against itself, 10 different`
- `  weak moves in them 35.0% (opponents 42.8%)`
- `  pieces given away per game per side: opponents pawn 0.43, knight 0.48, bishop 0.35, rook 0.17, queen 0.23`
- `                                       bot       pawn 4.55, knight 1.95, bishop 1.45, rook 2.55, queen 0.80`
- `    seed  1: 300 plies *       weak W 79/149 B 26/147  c3 c5 Na3 Nc6 d3 g6 Be3 h6 Bxc5 Nf6 b3 g5`
- `    seed  2:  42 plies 0-1     weak W 8/21 B 9/20  d3 e5 e4 b6 c3 Nc6 b4 b5 Nd2 h6 a4 Bd6`
- `    seed  3: 239 plies 1-0     weak W 58/117 B 45/115  d4 d6 c4 e5 h4 g5 Na3 Qd7 b3 Bg7 Qc2 Kd8`
- `    seed  4: 187 plies 1/2-1/2 weak W 32/93 B 33/90  Nc3 Nc6 Nd5 a6 Nb4 Nxb4 Nh3 a5 b3 d6 g4 Bf5`
- `    seed  5: 300 plies *       weak W 39/148 B 49/149  Nc3 Nc6 g3 h6 Rb1 d5 Nf3 Bd7 b4 Be6 e4 g6`
- `    seed  6: 300 plies *       weak W 31/148 B 34/149  e4 c5 b3 b6 Qh5 Ba6 Be2 Bb7 d3 g6 Qh4 Bg7`
- `    seed  7: 195 plies 1/2-1/2 weak W 41/97 B 36/97  Nc3 Nc6 e3 e6 Nf3 a5 h4 Rb8 Bc4 f5 Nb1 Bc5`
- `    seed  8: 267 plies 1/2-1/2 weak W 50/133 B 40/132  h3 Nc6 g3 Nf6 Nc3 d5 Nb5 Bf5 d4 a6 Na3 a5`
- `    seed  9: 297 plies 1/2-1/2 weak W 52/148 B 57/147  d3 e5 Nf3 c6 Bg5 Nf6 h3 c5 Bc1 g6 Bg5 Ke7`
- `    seed 10: 207 plies 1/2-1/2 weak W 55/103 B 33/103  a3 f5 c3 a6 Qc2 b5 d4 c5 Nf3 cxd4 e4 dxe3`
- `  against Stockfish 1320, 30 games: won 0; pieces and pawns given away 47; per game pawn 0.73, knight 0.20, bishop 0.30, rook 0.17, queen 0.17; games with the queen given away: 5; resignations: 0 (the bot never resigns)`
- `Mid against its opponents (ranks 21-80), replayed on their 1048 positions with 20 seeds (reported only)`
- `  row                                                    opponents     bot  bar          result`
- `  pawns given away                                            2.29    2.80  0.5-1.5x     pass`
- `  knights given away                                          2.39    2.37  0.5-1.5x     pass`
- `  bishops given away                                          1.72    2.27  0.5-1.5x     pass`
- `  rooks given away                                            0.76    0.82  0.5-1.5x     pass`
- `  queens given away                                           1.24    1.13  0.5-1.5x     pass`
- `  pawn moves                                                 29.39   29.36  within 4     pass`
- `  knight moves                                               23.95   22.32  within 4     pass`
- `  bishop moves                                               17.94   16.99  within 4     pass`
- `  rook moves                                                  6.39    6.58  within 4     pass`
- `  queen moves                                                10.40   10.99  within 4     pass`
- `  king moves                                                 11.93   13.75  within 4     pass`
- `  hung pieces                                                 3.15    2.52  at most 1.3x pass`
- `  pieces put where a pawn takes them, quiet move              0.38    0.28  0.5-1.5x     pass`
- `  pieces put where a pawn takes them, after a capture         0.67    0.53  0.5-1.5x     pass`
- `  same piece on the next move                                34.32   34.02  within 3     pass`
- `  weak move after a weak move                                46.24   46.13  within 4     pass`
- `  weak move after a good move                                29.84   31.41  within 4     pass`
- `  weak moves with 0-1 pieces in danger                       23.16   23.45  within 10    pass`
- `  weak moves with 2 pieces in danger                         45.29   45.04  within 10    pass`
- `  weak moves with 3 pieces in danger                         40.40   41.52  within 10    pass`
- `  weak moves with 4+ pieces in danger                        42.31   44.42  within 10    pass`
- `  best move among good moves                                 39.58   37.07  within 5     pass`
- `  weak move 1 move after a mistake                           45.63   46.08  within 5     pass`
- `  weak move 2 moves after a mistake                          35.68   37.20  within 5     pass`
- `  weak move 3 moves after a mistake                          23.58   27.02  within 5     pass`
- `  weak move 4-5 moves after a mistake                        28.35   26.79  within 5     pass`
- `  weak move 6-9 moves after a mistake                        25.84   23.57  within 5     pass`
- `  held out, built on one half and read on the other (not gated): 26 of 27 rows pass; not: weak move after a weak move (45.9 / 50.2)`
- `  held out, pawn takes it per 100 moves: quiet move: opponents 0.39, bot 0.37; after a capture: opponents 0.67, bot 0.49`
- `  spread between games, reported, not gated: 40 games, each paired with a real game of the level by its seed and read over as many moves; 40 of them reached that length`
- `  row                                            opponents     bot  ratio  95% range     result`
- `  spread of weak moves between games                 17.36   12.91   0.74  0.68-1.43     inside`
- `  spread of pawn moves between games                 16.02   17.45   1.09  0.65-1.51     inside`
- `  spread of knight moves between games               15.06   15.94   1.06  0.64-1.50     inside`
- `  spread of bishop moves between games               11.15   13.82   1.24  0.74-1.32     inside`
- `  spread of rook moves between games                  6.61    4.79   0.73  0.65-1.47     inside`
- `  spread of queen moves between games                14.36   12.10   0.84  0.55-1.70     inside`
- `  spread of king moves between games                 10.03    5.78   0.58  0.63-1.49     OUT`
- `  its own whole games: 10 against itself, 10 different`
- `  weak moves in them 28.8% (opponents 36.4%)`
- `  pieces given away per game per side: opponents pawn 0.40, knight 0.42, bishop 0.30, rook 0.13, queen 0.22`
- `                                       bot       pawn 2.80, knight 1.20, bishop 0.95, rook 2.20, queen 1.10`
- `    seed  1: 300 plies *       weak W 72/149 B 44/149  c3 c5 Na3 Nc6 d3 e5 h3 a5 f3 d5 h4 b6`
- `    seed  2: 121 plies 1-0     weak W 34/61 B 17/59  d3 e5 e4 Bb4+ c3 Be7 b4 Bf6 Qd2 Nh6 Na3 g6`
- `    seed  3: 261 plies 1/2-1/2 weak W 32/128 B 30/127  d4 d6 c4 e5 h4 Qf6 Bd2 Kd7 h5 c6 Rh4 Qxh4`
- `    seed  4: 300 plies *       weak W 44/149 B 45/147  Nc3 e5 e3 Bd6 Qf3 c6 e4 Be7 g3 a5 Be2 h6`
- `    seed  5: 267 plies 1/2-1/2 weak W 34/133 B 40/132  Nc3 Nc6 a3 g6 d4 d6 b3 a5 f4 h5 Nb5 Bh6`
- `    seed  6: 281 plies 1/2-1/2 weak W 30/138 B 27/139  e4 c5 b3 b6 Bb5 Nc6 b4 Nxb4 Nf3 a6 Be2 Bb7`
- `    seed  7: 168 plies 1/2-1/2 weak W 23/82 B 30/84  Nc3 Nc6 g3 d5 b4 e5 b5 Na5 f3 d4 Na4 Qe7`
- `    seed  8: 256 plies 1/2-1/2 weak W 28/127 B 29/128  h3 Nc6 g3 Nf6 Nc3 d5 Nb5 Bf5 d4 a6 Na3 Bg6`
- `    seed  9: 206 plies 1/2-1/2 weak W 26/101 B 32/102  d3 e5 e4 Nc6 a3 b6 a4 g6 c3 Ke7 Bd2 d5`
- `    seed 10: 291 plies 1/2-1/2 weak W 42/143 B 39/145  a3 f5 c3 a6 Qc2 b5 d4 c5 h4 Qc7 Nf3 cxd4`
- `  against Stockfish 1320, 30 games: won 0; pieces and pawns given away 45; per game pawn 0.70, knight 0.30, bishop 0.23, rook 0.10, queen 0.17; games with the queen given away: 5; resignations: 0 (the bot never resigns)`
- `Best against its opponents (ranks 41-100), replayed on their 1048 positions with 20 seeds`
- `  row                                                    opponents     bot  bar          result`
- `  pawns given away                                            2.10    2.57  0.5-1.5x     pass`
- `  knights given away                                          1.62    1.76  0.5-1.5x     pass`
- `  bishops given away                                          1.53    1.90  0.5-1.5x     pass`
- `  rooks given away                                            0.57    0.70  0.5-1.5x     pass`
- `  queens given away                                           1.15    0.98  0.5-1.5x     pass`
- `  pawn moves                                                 29.48   30.70  within 4     pass`
- `  knight moves                                               21.37   18.93  within 4     pass`
- `  bishop moves                                               16.03   15.82  within 4     pass`
- `  rook moves                                                  7.06    7.08  within 4     pass`
- `  queen moves                                                10.78   10.49  within 4     pass`
- `  king moves                                                 15.27   16.99  within 4     pass`
- `  hung pieces                                                 2.29    1.74  at most 1.3x pass`
- `  pieces put where a pawn takes them, quiet move              0.19    0.15  0.5-1.5x     pass`
- `  pieces put where a pawn takes them, after a capture         0.67    0.47  0.5-1.5x     pass`
- `  same piece on the next move                                35.93   36.62  within 3     pass`
- `  weak move after a weak move                                38.68   40.11  within 4     pass`
- `  weak move after a good move                                26.40   25.31  within 4     pass`
- `  weak moves with 0-1 pieces in danger                       21.67   21.30  within 10    pass`
- `  weak moves with 2 pieces in danger                         39.81   37.95  within 10    pass`
- `  weak moves with 3 pieces in danger                         38.36   35.27  within 10    pass`
- `  weak moves with 4+ pieces in danger                        31.58   30.63  within 10    pass`
- `  best move among good moves                                 39.83   37.25  within 5     pass`
- `  weak move 1 move after a mistake                           38.39   40.05  within 5     pass`
- `  weak move 2 moves after a mistake                          31.89   30.56  within 5     pass`
- `  weak move 3 moves after a mistake                          22.52   22.92  within 5     pass`
- `  weak move 4-5 moves after a mistake                        25.36   21.41  within 5     pass`
- `  weak move 6-9 moves after a mistake                        22.86   18.83  within 5     pass`
- `  held out, built on one half and read on the other (not gated): 24 of 27 rows pass; not: weak move after a weak move (38.7 / 44.8), weak move 1 move after a mistake (38.4 / 44.8), weak move 3 moves after a mistake (22.4 / 29.7)`
- `  held out, pawn takes it per 100 moves: quiet move: opponents 0.19, bot 0.19; after a capture: opponents 0.67, bot 0.34`
- `  spread between games, reported, not gated: 40 games, each paired with a real game of the level by its seed and read over as many moves; 40 of them reached that length`
- `  row                                            opponents     bot  ratio  95% range     result`
- `  spread of weak moves between games                 13.97   15.28   1.09  0.68-1.40     inside`
- `  spread of pawn moves between games                 19.84   20.30   1.02  0.64-1.45     inside`
- `  spread of knight moves between games               14.24   11.03   0.77  0.65-1.48     inside`
- `  spread of bishop moves between games               10.54   13.40   1.27  0.77-1.27     inside`
- `  spread of rook moves between games                  6.92    8.02   1.16  0.70-1.41     inside`
- `  spread of queen moves between games                17.25   13.55   0.79  0.45-2.13     inside`
- `  spread of king moves between games                 13.25    7.23   0.55  0.60-1.53     OUT`
- `  its own whole games: 10 against itself, 10 different`
- `  weak moves in them 23.9% (opponents 31.5%)`
- `  pieces given away per game per side: opponents pawn 0.37, knight 0.28, bishop 0.27, rook 0.10, queen 0.20`
- `                                       bot       pawn 1.50, knight 0.95, bishop 1.40, rook 0.85, queen 1.00`
- `    seed  1: 278 plies 1/2-1/2 weak W 31/132 B 53/139  c3 c5 Na3 Nh6 Nf3 d5 c4 g6 d4 Kd7 b4 cxd4`
- `    seed  2: 300 plies *       weak W 43/149 B 33/149  d3 e5 e4 Nh6 Be3 d5 a4 f5 f3 Ke7 Bg5+ Kd7`
- `    seed  3: 300 plies *       weak W 31/147 B 39/147  d4 d6 c4 e5 h4 Bf5 Bd2 exd4 b3 h6 g3 Bh3`
- `    seed  4: 300 plies *       weak W 32/149 B 28/148  Nc3 e5 e3 Qe7 b4 a5 f3 axb4 Ke2 h6 Nd5 b3`
- `    seed  5: 283 plies 1/2-1/2 weak W 26/141 B 19/140  Nc3 Nc6 a3 a6 h4 e5 Nf3 d5 Na2 Nf6 b3 b6`
- `    seed  6: 172 plies 1/2-1/2 weak W 24/85 B 28/85  e4 c5 b3 b6 e5 Bb7 Ba6 Nxa6 Qf3 Bxf3 Bb2 Bh5`
- `    seed  7: 283 plies 1/2-1/2 weak W 33/141 B 29/141  Nc3 Nf6 Na4 e5 Nc3 Nc6 e4 Nd4 Nb5 d6 Nxd4 exd4`
- `    seed  8:  48 plies 0-1     weak W 8/23 B 6/24  h3 Nc6 g3 Nf6 Nc3 Ne4 Nxe4 f5 g4 fxe4 Bg2 Ne5`
- `    seed  9: 300 plies *       weak W 29/149 B 35/149  d3 e5 e4 d5 Nf3 Bb4+ c3 Bd6 d4 Nc6 exd5 e4`
- `    seed 10:  75 plies 1-0     weak W 13/37 B 12/37  a3 f5 c3 a6 Qc2 b5 d4 c5 h4 Qc7 Nf3 cxd4`
- `  against Stockfish 1320, 30 games: won 0; pieces and pawns given away 39; per game pawn 0.50, knight 0.33, bishop 0.17, rook 0.03, queen 0.27; games with the queen given away: 8; resignations: 0 (the bot never resigns)`
- `weak moves, replayed: Easy 45.2% (opponents 42.8%), Mid 36.8% (opponents 36.4%), Best 30.1% (opponents 31.5%)`
- `Easy: 27 of 27 rows pass; spread: 7 of 7 inside (reported, not gated)`
- `Mid: 27 of 27 rows pass (reported only); spread: 6 of 7 inside (reported, not gated)`
- `Best: 27 of 27 rows pass; spread: 6 of 7 inside (reported, not gated)`
- `GATE: passed`

No misses.

## `tablebase`

Endgame verdicts marked "tablebase": equal to the Lichess tablebase.

No misses.

## `estimate-6-7`

Endgames with 6 or 7 pieces, marked "engine estimate": how often it agrees with the tablebase.

<details><summary>Misses: 1</summary>

- 4Q2r/7P/8/8/8/1k3K2/p7/7R b - - 0 56: the estimate says Draw (Cp(62)), the tablebase win

</details>
