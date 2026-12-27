# Move grades and accuracy

Every move of both players gets one of ten grades, and each player gets an
accuracy score for the game. The names and the bands (2 / 5 / 10 / 20 points) follow
[chess.com's move classification](https://support.chess.com/en/articles/8572705-how-are-moves-classified-what-is-a-blunder-or-brilliant-move);
the rules are ours, because chess.com does not publish its formulas. Code:
`crates/coach-core/src/grades.rs` (rules), `material.rs` (material and static exchange),
numbers in `winchance::GradeThresholds`.

## The measures

- **Win chance** is the mover's chance, 0 to 100. For grades a forced mate
  for the mover is 100 and a forced mate against the mover is 0 (`winchance::grade_chance`). Puzzle labels
  keep the old scale, where a mate is only 1000 cp (97.55%) and a 97 / 3 mute hides it; they never
  read the grade numbers, so puzzles do not change when a grade number does.
- **Loss** = win chance before the move (the engine's best line) minus after the move that was
  played. The engine's own move has loss 0, and is never an Inaccuracy or worse. When the played
  move is the stored runner-up, its score comes from the same search as the best move's; two
  searches of neighbouring positions disagree by 0.3 points (median) and 1.6 (90%).
- **Decided**: the mover's win chance before the move is 90 or more, or 10 or less.
- **Mate distance** counts the mover's moves from before the move: a mate in 3 played as a mate
  in 4 is one move slower. For the side being mated, a defence that ends the game sooner is shorter.
- **Material** is pawn 1, knight and bishop 3, rook 5, queen 9. For each move two lines are played
  out, the best line and the played move followed by the engine's line, at most 8 plies each. The
  balance at the end of a line is the mover's pieces minus the opponent's, plus one static exchange
  for the side to move there (both sides keep taking on one square with their cheapest piece and
  may stop when taking loses), so a pending recapture is counted. "Behind" is the best line's
  balance minus the played line's.

## The rules, in the order they are checked (the first match wins)

| # | Grade (rule) | Rule | Numbers |
| --- | --- | --- | --- |
| 1 | Book | the ply is inside the opening-book match | none |
| 2 | Miss (mate) | a mate in 1 not played, or a mate in 2 or 3 made 3 or more moves longer or lost, while the mover still has 50 or more | 1 / 3, 3, 50 |
| 3 | Miss (gift) | the opponent's last move lost 10 or more; this move gives back at least half of it and at least 10; and the mover ends no more than 5 below where they stood before that gift | 10, 0.5, 5 |
| 4 | Miss (material) | not decided; the best line ends 3 or more ahead of the played line; the played line loses none of the mover's own material (counted from before the opponent's last move); loss 10 or more | 3, 10 |
| 5 | Blunder | loss 20 or more | 20 |
| 6 | Mistake | loss 10 to 20; or decided, 5 or more behind, with some of the mover's own material given away | 10, 5 |
| 7 | Inaccuracy | loss 5 to 10; or decided and 3 or more behind; or a forced mate in 4 or more let go, or made 6 or more moves longer | 5, 3, 6 |
| 8 | Brilliant | the engine's move; after it 2 or more material is left to be taken (static exchange; when it gives check only a capture of the checking piece counts); win chance after 50 or more; the runner-up is 5 or more worse | 2, 50, 5 |
| 9 | Great | the engine's move; the runner-up is 10 or more worse; not a recapture on the square just taken on and not a capture that wins 2 or more by static exchange (taking a hanging piece is Best) | 10, 2 |
| 10 | Best | the engine's move; or a mate as fast as the best one; or, for the side being mated, a defence as long as the best one | none |
| 11 | Excellent | loss under 2; or a mate one move slower (two for a mate in 4 or more), or a defence one move shorter (two) | 2, 1, 2 |
| 12 | Good | everything else: loss 2 to 5, or a mate or defence a little further off | none |

Every ply gets exactly one grade, and `GradedMove.rule` names the rule that decided it (for
example `miss_mate`, `miss_gift`, `miss_material`, `best_defence`), so a later screen can say why
without checking the rules a second time. No grade needs the engine again: evals, lines and
runner-ups are stored, so a change of rules is a re-grade at store open (the rules version in
`cards.rs`). A game analysed by a version that kept no runner-up has no Brilliant and no Great move.

Puzzles and the labels underneath: Inaccuracy, Mistake and Blunder by the old 10 / 20 / 30 rule,
with the 97 / 3 mute, are still saved on each graded move and are what puzzles read. A move can be
a Miss on screen and a Blunder underneath.

## One example per rule

Positions are real. The numbers are Stockfish 19 at depth 16 on one of the author's games unless another is named; the recorded fixtures behind the first four are in
`crates/coach-core/tests/fixtures/grades/README.md`.

| Rule | Position (FEN) and move | What happened |
| --- | --- | --- |
| Book | start position, 1.e4 | in the opening book |
| Miss (mate) | `N7/5pQ1/1p2p1p1/p2pP3/3P4/5kP1/PP2NP1P/R3K2R w KQ - 5 22`, 22.Nf4 | Qf6 mated in 3; Nf4 mates only in 9 moves. chess.com also calls it a Miss |
| Miss (mate in 1) | `N3Q3/R7/5k2/3Q4/1p1P4/8/1P3P1P/4R1K1 w - - 1 35`, 35.Qdc6+ | Re6# was mate in 1 |
| Miss (gift) | `5rk1/5ppp/4p3/4N3/8/1Pn5/5PPP/2R3K1 b - - 1 28`, Nd5 (Lichess puzzle 002GQ) | White had just thrown away 44 points; Nd5 gives 44.5 of them back instead of Ne2+ |
| Miss (material) | none in the analysed games yet | covered by a unit test on made-up numbers |
| Blunder | `rnbqkb1r/pppp1ppp/4pn2/6B1/4P3/3P4/PPP2PPP/RN1QKBNR b KQkq - 1 3`, 3...Ng4 | loss 49.6: the queen is lost to Bxd8 |
| Mistake (loss) | `r3k1nr/pp4pp/2npbq2/3ppp1Q/2P5/BP2P1P1/P2P1P1P/R3KBNR b KQkq - 2 10`, 10...Qg6 | loss 14.0 |
| Mistake (material) | `r7/p1ppkp1Q/bp2p1p1/8/1n1PP3/6P1/PP3P1P/RN2KBNR b KQ - 0 13`, 13...Nd3+ | Black was lost (decided) and gave away material for nothing |
| Inaccuracy | `rnbqkb1r/pppp1ppp/4pn2/8/4P3/3P4/PPP2PPP/RNBQKBNR w KQkq - 0 3`, 3.Bg5 | loss 5.4 |
| Inaccuracy (decided) | `r1bk3r/pppp1ppp/2n1p3/8/1b2P1Q1/2PP2P1/PP3P1P/RN2KBNR b KQ - 0 7`, 7...g6 | Black was lost; the best line wins material the played line does not |
| Inaccuracy (long mate) | `3kn2Q/ppp3p1/n7/8/3PKp2/2P5/P4q1P/5b2 b - - 3 23`, 23...Bg2+ | a forced mate in 4 or more made much longer |
| Brilliant | `r1b1kb1r/1pqpnppp/p1n1p3/8/2BNP3/P1N5/1PP2PPP/R1BQK2R w KQkq - 1 8`, Nb5 | the engine's move (+4.4, runner-up +0.5); after a6xb5 Nxb5 two points of material are left to take |
| Brilliant | `r3r1k1/pp3pbp/1qp3p1/2B5/2BP2b1/Q1n2N2/P4PPP/3R1K1R b - - 4 17`, 17...Be6 (Byrne v Fischer 1956) | the queen is left to be taken for a bishop; the best move by far |
| Great | `5rk1/5ppp/4p3/4N3/8/1Pn5/5PPP/2R3K1 b - - 1 28`, Ne2+ | the only winning move (+7.8); the runner-up Nd5 is +0.05 |
| Best | `rnbqkb1r/pppp1ppp/4p3/6B1/4P1n1/3P4/PPP2PPP/RN1QKBNR w KQkq - 2 4`, 4.Bxd8 | the engine's move; taking a hanging queen is Best, not Great |
| Best (mate) | `N7/5p1Q/1p2pkp1/p2p4/3PP3/6P1/PP3P1P/R3K1NR w KQ - 0 19`, 19.e5+ | a mate as fast as the best one |
| Best (defence) | `N7/5p1Q/1p2pkp1/p2pP3/3P4/6P1/PP3P1P/R3K1NR b KQ - 0 19`, 19...Kf5 | Black is being mated and holds out as long as the best defence |
| Excellent | `rnbk1b1r/pppp1ppp/4p3/8/4P1Q1/3P4/PPP2PPP/RN2KBNR b KQ - 0 5`, 5...Bb4+ | loss 0.5 |
| Excellent (mate) | `N7/5pQ1/4p1p1/pp1pP3/3P1N2/5kP1/PP3P1P/R3K2R w KQ - 0 23`, 23.Qxf7 | the mate is one move slower |
| Good | `rnbqkb1r/pppppppp/5n2/8/4P3/3P4/PPP2PPP/RNBQKBNR b KQkq - 0 2`, 2...e6 | loss 3.7 |
| Good (mate) | `N7/5p1Q/1p2p1p1/p2pPk2/3P4/6P1/PP3P1P/R3K1NR w KQ - 1 20`, 20.Qg7 | the mate is two moves slower |

## Accuracy

Per move: `accuracy = 103.1668 * e^(-0.04354 * loss) - 3.1669`, clamped to 0..100; 100 for a move
that lost nothing (loss 0 or less, and so for every engine move) and for every Book move.

The constants are Lichess's, checked on 2026-11-18 against
[`AccuracyPercent.scala`](https://github.com/lichess-org/lila/blob/master/modules/analyse/src/main/AccuracyPercent.scala)
(`103.1668100711649`, `-0.04354415386753951`, `-3.166924740191411`). Lichess also adds a flat
+1 "uncertainty bonus" because analysis is imperfect; we do not.

Per game and player: `(arithmetic mean + harmonic mean) / 2` of that player's move accuracies. A
move at 0 makes the harmonic mean 0. Lichess weights moves by how volatile the position was; we
do not, so the number is close to Lichess's but not the same. The loss is measured
on the grade scale, so a mate gained or lost counts as a full swing.

**It is not chess.com's number.** chess.com's accuracy and move grades use their own, unpublished
rules and a different engine setup, so they differ.

## Measured against Lichess (2026-11-26)

50 public games with Lichess's own computer analysis, 3,692 moves. Full numbers and every gap:
`docs/evidence/oracle-report.md`; the replayed test is `crates/coach-core/tests/oracle_lichess.rs`.

| What | Result |
| --- | --- |
| Lichess's Inaccuracy, Mistake and Blunder rebuilt from its scores with our win-chance curve | all 515 equal (its bands are 5 / 10 / 15 points; no mute) |
| Accuracy rebuilt with Lichess's settings | 100 of 100 within 0.6; 97 equal after rounding, largest difference 0.56 |
| Accuracy as the app shows it | typically 4.3 points from Lichess's, largest 20.1, on average 5.0 higher |
| The app's accuracy formula on Lichess's own scores | typically 3.3 points, on average 4.0 higher (the formula alone) |
| Grades as the app shows them | same step 3,307; one apart 327; two or more apart 58 |
| The app's grade rules on Lichess's own scores | same step 3,526; one apart 135; two or more apart 31 |

Lichess's settings, switched on only in the test: scores capped at 10 pawns before the curve, a +1
bonus on each move's accuracy, a mean weighted by how sharp the position was, a floor of 1 in the
harmonic mean, and a start score of +15. The app uses none of them (the author's pick, 2026-11-26:
changing them would re-grade every game).

Where the grades are two or more steps apart: the app's Miss rules (a slower checkmate is a Miss;
Lichess says nothing), the rule for material given away in a decided game, checkmate rules and the
Blunder band (20 against Lichess's 15), and the two engines scoring a move differently.

## Limits to know

- **Repetition.** From the second time any position of a game is on the
  board, the engine is told the moves before it, so a move into a third occurrence is scored as
  the draw it is. A game drawn with its last position there for the third time scores that position
  even, because the engine asked about it would play on. A third occurrence nobody claimed in the
  middle of a game is left to the engine. Rows searched earlier keep their scores. The 50-move
  rule is still not counted.
- Book wins over everything: a real blunder inside a book line is shown as Book (its label
  underneath is still Blunder) and counts as accuracy 100.
- Material is read from one engine line of at most 8 plies plus one static exchange. A sacrifice
  that pays back after more plies, or a trade the exchange misjudges (pins, checks and x-rays
  through a pinned piece are ignored), can be graded Brilliant or Inaccuracy by mistake.
- A grade is one search at depth 16. Near a band edge another search could give the next grade.
- chess.com's win chance depends on the player's rating; ours does not.
- The grade bands do not follow the label thresholds in Settings any more; those only change
  puzzle labels.

## Where you see them

The review screen reads the grades with the stored runner-up (`GameReview::build` calls
`grade_game_with` with each row's second-best score, the same call the analysis used when it saved
the grades). A move you made that is in the book shows as Book even when `coach report` calls it a
blunder. The sentence above the summary counts the same grades as the table, so the two always
agree. Colours, marks and the legend are in `docs/ui.md`. `coach report <game>` prints both
players' accuracy and the count of each grade.

## Grading a move that was not played (the move map)

The review's move map shows, for each legal move of a position, the grade that move would get.
One engine search at MultiPV = the number of legal moves (up to 255) scores them all at the
"Move map depth" setting (default 12). Code: `crates/coach-core/src/movemap.rs`.

For candidate k (line k of the search, best first): `before` is the best line's win chance,
`after` is line k's own, `loss = before - after`, and the same rules apply with these changes, all
because a candidate has no game around it:

- **Book.** A candidate is Book when the game is still in the book at this position
  (the position is the start position or one the book knows, and in a game `ply <=` the plies
  `openings::detect` matched), the move itself leads to a position in the book (a theory move), and
  its loss is under the puzzle Inaccuracy line (10). A theory move that loses 10 or more keeps its
  normal grade; once the game has left the book no candidate is Book.
  The square of the move actually played keeps its chip grade (a book ply is Book in a game
  whatever its loss), so chip and map never disagree on the board.
- **Miss** uses the opponent's last move from the game's saved scores (`previous_for`, which also
  gives the move itself for the recapture and material rules); without a game the Miss-by-gift
  and the exchange rules are off.
- The material and mate facts of a candidate come from its own line of the search: the best line
  is line 1, the played line is the candidate's. A position with one legal move has no second
  line, so no Great or Brilliant.
- **The sentence.** `movemap::move_sentence(grade, before, after, material_lost)` writes
  "Good. The best move keeps 56%, this one 50% (-5.9)." with `material_lost` = how far the played
  line ends behind the best line.

**Limits.** The map is searched at depth 12 and a game at depth 16, so a move near a threshold
can get another grade on the map than in the chips; the played move's square uses the chip. Maps
are saved by position (the first four FEN fields) and depth, and shared by every user. Once a
position of the game or line has repeated, the map is searched with the moves, and is neither read
from nor kept in the saved maps.

## Puzzles

A puzzle is a position from the player's own games with a stored engine line: the player's move, the app's reply, the player's next move, and so on. The line is not searched again.

**Length.** The player solves it: they play the line's moves for their side and the app plays the replies. `puzzles::solver_moves` decides how many of the player's moves the puzzle takes, 1 to 3:

1. If one of the player's first three moves in the line gives checkmate, the puzzle ends after that move (the material before it does not matter).
2. Otherwise it ends after the first of the player's moves at which the win is banked: the material balance after the app's next reply, plus one static exchange for the side to move (pawn 1, minor 3, rook 5, queen 9), already equals the balance at the end of the line (its first 8 plies).
3. Otherwise it ends after the player's third move, or their last move of the line if that comes first.

**Checking a move.** At step 0 and at every later step the line's own move is right and needs no search. Any other move that gives checkmate is right without a search. Any other legal move is searched once from the position after it and is right when it gives up at most 3 win-chance points against the puzzle's own best score (`puzzle_margin`). A right move that is not the line's move ends the puzzle as solved ("Also good. The puzzle ends here.").

**One answer.** A puzzle is one SM-2 answer: a right move that leaves more to play only moves the board on; a wrong move at any step is one miss (three misses fail it); the review is scheduled when the puzzle ends right or fails. A position becomes a puzzle only when it has one clear answer (a gap of 15 points).

## Miss puzzles and the keeps-the-win rule

**Which positions become puzzles.** A mistake or blunder with one clear better move is a *mistake* puzzle. Every Miss of the player in their own games is a *missed win* puzzle: `build_puzzles` reads the saved analysis row (best move, its line, its score) and searches nothing. A Miss that is already a puzzle gets no second row, a Miss of the opponent gives none, and a position whose best move was played gives none. Study and engine games never give one (`game_ids` lists own games only).

**Checking an answer to a missed win** (`puzzles::judge`). (1) The move the player played in the game is never right. (2) Any other move is right when `check_step` accepts it (the line's move, a move that mates, or one search within 3 points of the puzzle's best score), and (3) when the best score is a mate in N, the answer must keep a mate that is as fast: after the answer, the mate the engine finds may need at most N - step - 1 more moves of the player's. The win chance of a slower mate is the same as a faster one (a mate is 100), so only the length tells them apart. On the last mating move of a missed mate every move that does not mate is refused without a search. A mistake puzzle is judged without rules 1 and 3.

**The hub.** *Reviews due*: answered before and due today or earlier, oldest due first. *New*: never answered (no scheduled answer and no wrong answer pending), mistake puzzles. *Missed wins*: never answered, missed-win puzzles. "Next" walks the reviews, then new puzzles and missed wins in turn (new first). The streak is the number of days in a row, ending today, with at least one scheduled puzzle answer (the `puzzle_answers` log); before today's first answer it counts back from yesterday. The Dashboard's puzzle accuracy is puzzles solved of puzzles tried, the missed-win puzzles included.

## Puzzle looks and Punish it

**Looks.** A puzzle can be shown three ways: as played, with the colours swapped (the board turned over: ranks flipped, every piece's colour and the side to move swapped, castling rights and the en passant square moved with them) and mirrored (files a to h swapped; only when no one can castle). Both are exact symmetries of chess, so the best move is the same move seen that way (`variants::transform` also plays every move of the line to prove it is legal). Each look is checked once by the engine at the puzzle depth with two lines (`puzzles::look_holds`): a mistake or Punish it puzzle keeps it when its stored move is still the one clear answer by the same gap rule (15 points); a missed win keeps it when the stored move is still within 3 points of the best line, and a mate in N is still a mate in N or faster. A look that fails is stored as dropped, so it is never searched again and never shown.

**Which look is shown.** The first sight is as played. Only a scheduled answer (a puzzle that ends right or failed) moves on to the next kept look (as played, colour swap, mirror, again); a wrong answer in between changes nothing, so a retry shows the same picture. The answer counts against the same item: one puzzle, one review, whatever the picture. On a swapped or mirrored look the story does not name the move the player played (it is not in that picture) and the screen says which look it was after the puzzle ends.

**Punish it.** After the mistake of a mistake puzzle it is the opponent's turn. When the saved analysis of that position has one clear answer for the opponent (a runner-up, a gap of 15 points or more) that the opponent did not play, one search confirms it and the position becomes a `punish` puzzle on (game, ply + 1) with its own review. The player plays the opponent's side, with the board turned for it. It has its own hub section, no looks, and none comes from study or engine games.

## Practice on Lichess puzzles

**The set.** About 6,000 puzzles from the Lichess puzzle database: seven Lichess tags (fork, pin, hangingPiece, backRankMate, mateIn1, mateIn2, mateIn3) times three bands (399-799, 800-1199, 1200-1599) times at most 300, only puzzles with popularity 90 or more, 1,000 or more plays and a rating deviation of 100 or less, picked with a fixed seed so the same file always gives the same set; a puzzle is in one cell only. Five practice themes: fork, pin, hanging piece, back-rank mate, mate in 1 to 3. Every first move was checked once with Stockfish (the move is the best or within 3 points of win chance; a mate stays a mate of the same length or faster).

**Judging.** By the listed solution, with no engine at answer time: the player's move must be the solution's move; on the last move any move that mates is right. A wrong move is one miss; the third wrong answer ends the puzzle as failed.

**Bands.** A theme starts in 399-799. After 8 solved of the last 10 puzzles in a band the player moves up; after 6 failed of the last 10 (or fewer, once 6 of them are failed) they move down; at the top and the bottom they stay. The window restarts at each band move, so the first 10 of a new band decide the next move. The next puzzle is one of the band the player has not answered yet (in the set's order); when the player has answered them all, one the player failed (the one failed longest ago, so a failed puzzle never comes straight back); when all are solved, the one answered longest ago. A puzzle solved under one theme counts as solved under every theme it carries (a back-rank-mate puzzle that is also a fork is one solved puzzle in both rows); the band window of a theme counts only the answers given in that theme.

**Kept apart.** The answers go to their own table. They are never due, never in Reviews due, not in the streak, the Dashboard or any other number about the player. A puzzle shows "From the Lichess puzzle database" and its id.

**More like this.** On a puzzle from the player's own games once it ends: the first match of back-rank mate, fork, pin, hanging piece, mate in 1 to 3 from its themes; a missed-mate reason with none of these gives Mate; nothing gives no button. Mate in 4 or more has no set here.

**Source and licence.** The Lichess puzzle database is published at database.lichess.org. On 2026-12-09 that site did not answer, so the wording used is the one found in Lichess's own source code (lila: "These puzzles are in the public domain") and in the oracle's README (CC0). The About page says so and thanks Lichess.

## Opening drill lines

**What a line is.** One drill per question (the same colour and the same moves before the slip). The line is not searched: the better move comes from the book or from the stored analysis (depth 16 of the player's own games), and the follow-up from the stored line or the book. Every move of it is legal in its position (a test, and a live test on a copy of real data).

**One answer.** A run is one SM-2 answer, as for puzzles: no wrong move = quality 5, one or two wrong moves = 3, the third wrong move ends the run at quality 1. A line never answered is due; a run before it is due is practice: the quality is told, the schedule is not changed and nothing is logged. A scheduled answer is stored as a review of item type `line` (id: the player's side and the moves up to the slip, in UCI) and logged in the answers log, so it counts for the streak. A run never changes a game number (before-and-after test).

**Strict at the question.** Only the drill's better move counts there. Another good move is still a wrong move: the drill is for learning the move the player is shown, and a second good move is not in the stored data to judge.
