# How the numbers work

The chess numbers in this app come from the chess engine Stockfish, running on your computer, and
from fixed rules. No AI writes them. On 26 Nov 2026 the main ones were compared with references
that nobody on this project wrote. This page says what matched, what did not, and what has not
been checked yet.

## Where each number comes from

- **Score and best move:** Stockfish 19. A game review looks 16 half-moves ahead; the hint, Show
  threats and the move map look 12 ahead. Both depths can be changed in Settings; everything below
  was measured at 16 and 12.
- **Win chance:** the score turned into a percentage with the curve Lichess publishes. On a card it
  is always your own chance, after your moves and after your opponent's (in a study game it is
  White's). The score beside it is the one at the board: plus is good for White.
- **Move grades** (Best, Mistake, Blunder and the rest): our own rules on the win chance and the
  pieces. The names and the main steps follow chess.com's help page.
- **Accuracy:** Lichess's curve for each move, averaged our way.
- **Trades and Square control:** counting which pieces cover a square, and who comes out ahead if
  both sides keep taking.
- **Hint:** the engine's best move.
- **Show threats:** the move the other side would make if it were its turn, drawn only when it
  checkmates, wins pieces at once, or is worth at least 10 points of win chance and is not just a
  piece running away. A piece that runs away is still shown when it threatens something from where
  it lands: the engine looks once more, with the other side to move again, and the arrow is drawn
  if that move checkmates or wins pieces at once (a knight that escapes into a fork). Otherwise:
  "No threat right now".
- **Easy, Mid and Best**: not strength settings. They copy what your opponents did in
  your last 100 analysed games. Every legal move gets plain tags: its grade or its kind of mistake,
  the piece moved, whether it captures, checks or takes back, whether it brings a new piece in,
  whether it lands on a square the other side controls, and so on. Each tag has one weight a level,
  fitted to the moves your opponents really chose. The bot draws one move, one with heavier tags
  more often. The first move is never a slip from the worse half of the choices. No neural network. There are two of them, picked with the small button on the opponent.
  Both also count what Lichess players of one rating usually play in such a position, and they are one bot
  until the bot is 5 points of material ahead. From there **Natural** also looks at what players look at
  then: mate, stalemate, the room their king has left, a pawn about to queen. **Unpredictable** does not,
  so it more often lets a won game slip. Each was far ahead 192 times in test games: Natural won 57% and drew
  29%, Unpredictable won 46% and drew 45%. The people they copy won
  69% and drew 3%, some of them because the other side gave up; the bots never do. Both open with 1. e4 in
  48% of games (180 test games; people 56%).
  Each speed (Bullet, Blitz, Rapid, Classical) has a bot of its own once
  you have 100 analysed games of it. Until then the closest one plays, and the Play page says which.
  It thinks about as long as people do on your clock, but it still picks its moves like the games it
  was made from.
- **Why a move was weak:** the first of these that fits, read off the board and
  the two stored engine lines, the one after your move and the one after the better move: what the
  answer does to you; pieces lost within 3 moves; your own answer that is gone; checks against your
  king; pieces lost within 7 moves; room, the centre and pieces still at home; and last, a better move
  that chases the king with 3 checks or more in a row. When none fits, the card says so.
- **What the better move does:** on the card of an Inaccuracy, Mistake, Miss or
  Blunder the first of these that its Why has not said yet, on the move map up to two, each read off
  the board or the stored engine line (no new engine search):
  - **forces mate in N**: the engine's score for its move is a forced mate in N (said on the move
    map; the card already says "a forced mate in N");
  - **wins material**: the stored best line, played out 8 half-moves plus one trade still to
    come, ends 2 or more points ahead of now (pawn 1, knight and bishop 3, rook 5, queen 9) and
    2 or more ahead of the played line; "within N moves" counts your moves until it is reached;
  - **moves / saves / blocks the attack on a piece**: one of your pieces could be won (Square
    control's counting), the better move leaves nothing to be won, and the played move did not;
  - **threatens a piece**: after the better move a piece of theirs worth 3 or more can be won that
    could not before, that your move neither won nor threatened (a threat only from a piece that
    can be taken first does not count), and that the line does not already name in a fork;
  - when none of these holds: what the better move does and yours does not (it gives check, brings
    a piece out, guards a piece, makes room for one).
  Counting misses pins and discovered attacks, so such a threat gives no reason rather than a
  wrong one. The same goes for the words before "it": "winning the bishop" is not said when your
  move took that bishop and came out ahead too.
- **A small loss:** a move that is not weak but lost 2 points of win chance or more says
  which move was a little better and why, by the same rules. Under 2 points no better move is named:
  the engine's own best moves shift the number that much too.
- **Openings:**
  - **1 in 52:** so common is the opening. 227,737 rated games on Lichess between players whose two
    ratings average under 1000, divided by the games that had it. They are from the start of
    November 2026; bullet games are left out. Fewer than 10 games: "very rare".
  - **47 of 100:** so many of those players make this move there, whatever order of moves led to the
    position. Where fewer than 30 of their games went on, the games of all players are counted, and
    the page says so. A move that fewer than 3 of 100 make is not listed.
  - **Fair, Good for you, Their mistake, Avoid:** the engine's score at the end of the line, from your
    side. Good is 0.7 of a pawn ahead or more, Avoid 0.7 behind or more. "Their mistake" is an edge
    that came from a slip of the other side.
  - The line on the idea of an opening is no number and not the engine's: it is our short version of
    the opening's page on Wikibooks.
- **Move facts:** for every move of an analysed game the app writes down a few facts,
  from the saved engine answers and the board (no new engine search). "The game in numbers"
  in a review's three-dot menu shows two of them: why your weak moves went wrong, and the turning point.
- **Piece and kind:** the piece that moved (castling is the king's move), and capture, check,
  castle or promotion; a move with none of these is quiet.
- **Phase:** endgame once both sides together have 6 or fewer knights, bishops, rooks and queens;
  else opening while the move is a Book move or one of the first 20 half-moves; else middlegame.
- **Clock share:** the mover's time left before the move (after their move before it; the starting
  time for their first) divided by the starting time. Only for a game with clocks and a time
  control of a starting time plus increment; with an increment it can be over 100%. **Time
  trouble** is under 10%.
- **Gap and only move:** the mover's win chance with the engine's best move minus with its second
  choice (a forced mate counts as 100 or 0). There is no gap without a second choice or with one
  legal move. A gap of 20 or more is an **only move**.
- **Difficulty** from 0 to 4, one point each: the best move takes nothing and gives no check; a gap
  of 10 or more; a piece of the mover's can be taken for a gain right now (Square control's
  counting); 30 or more legal moves. It is 0 when the best move checkmates, or is a capture that
  wins 2 or more by trading. 0 and 1 are easy, 2 is medium, 3 and 4 are hard.
- **Why it went wrong**, for an Inaccuracy, Mistake, Miss or Blunder: the first of these that
  applies. **Missed a mate:** the grade came from a mate rule. **Greedy capture:** the move takes something and, with both sides taking back on that square, ends with less material than it began (a queen takes a pawn that a pawn defends). **Hung a piece:** after the move
  the other side's best capture wins 2 or more and takes a knight, bishop, rook or queen that
  moved there without taking anything, or that could not be won before the move. A move that takes
  something and is taken back at a loss is not counted here. **Ignored a threat:** a piece could
  already be taken for a gain, one still can after the move, and the engine's reply wins 2 or more
  by trading. **Missed the only good move.** **Missed a win:** the other two Miss rules (the
  other side's slip handed back, or material not taken). **Time trouble.** **Silly:** the position
  was easy. **Other.**
- **Themes:** what the engine's better line at a weak move was about, read from the saved line and
  score with no new search. A position can have several, or none (a quiet best move stays
  untagged). A puzzle's themes are the themes of its move. The rules are written so they hold on
  Lichess's own puzzles (see What was checked); the solver's moves are those of the line, at most
  three of them:
  - **Mate in n:** the score is a mate in n for the side to move (1, 2, 3, or "4 or more").
  - **Back-rank mate:** one of the solver's moves gives checkmate, checking along the king's rank;
    the king stands on its home rank, and every square in front of it that is on the board holds one
    of its own pieces that the mating side does not attack.
  - **Fork:** one of the solver's moves, not the last move of the line and not by the king, makes a
    piece attack at least two enemy pieces that are the king, worth more than the forking piece
    (pawns do not count), or undefended; the forking piece cannot be taken for a gain (static
    exchange) and cannot be traded off or taken by a piece of the same or smaller value.
  - **Pin:** after one of the solver's moves, an enemy piece is pinned to its king by a bishop, rook
    or queen of the solver's that is worth less than the pinned piece. A pin to a queen or rook is
    not counted, and neither is a pin of the solver's own piece.
  - **Hanging piece:** the solver's first move takes a piece that is not a pawn and that nothing
    defends, not on the square the other side's last move went to (that is a recapture), that does
    not attack the piece taking it (a trade on offer), when the solver is not in check, and the
    solver is not behind in material two moves later.
- **Turning point:** in a won or lost game, the loser's last move up to the last position where
  they stood at 50% or better, after which they never got back there. None for a draw, when the
  loser never stood at 50%, or when they still did at the end (a loss on time, say).
- Study games and games against the engine get facts too, but never count in "your" numbers. A
  study game's review shows no reasons, because neither side is yours.
- **Endgame verdicts:** with five pieces or fewer and the endgame files downloaded, the exact
  answer from the tables ("tablebase"). Otherwise the engine's judgement ("engine estimate").

- **Progress bars and the noise guard** (the Progress page). Needs 40 analysed games of your own
  (fewer: the page says how many more).
  - *Piles:* the newest 20 against the 20 before them, by date. *Bar rate* = weak moves of the group
    per 100 of the moves it is out of: all your moves for the reasons, themes and "all weak moves", the
    group's own moves for phase, clock bucket, piece and castling.
  - *Noise guard:* the newest 40 games are split into two piles of 20 at random 2,000 times (seeded:
    the same games always give the same answer) and each split's difference in rate is
    kept. The range is the 2.5th to the 97.5th percentile of those differences. The real change is
    **worse** above the range, **better** below it, **about the same** inside it, and **not enough
    moves** when one pile has no moves of that kind.
  - *Show me* counts come from the same words the Moments search reads (all games), so the number
    beside the button is what the search finds. *Train this* = your own puzzles in that group when 5 or
    more fall in it; else a Lichess theme where one exists (fork, pin, hanging piece, back-rank mate,
    mate in 1 to 3, missed mate); else no button. Silly moves have no puzzles, so the top card says so
    and "To train now" names the next reason that has them.
  - *Every percentage on the page has its count beside it* ("5.8% (20 of 347)").
- **Weakness profile.** Read from the stored move facts of your own analysed games only (never study
  or engine games), by the newest 100 games (the default) or all of them.
  - *Cost of a weak move* = win chance before it minus win chance after it, from your side, never
    below 0 (a stored "before" is the best move's own score). *Rate of a reason* = the cost of your
    moves with that reason, per 100 of all your moves in the window.
  - *Guards:* a group needs 30 moves and 5 games, else the line says "too few to say" and has no
    rate. 29 moves or 4 games say too few; 30 and 5 give a rate.
  - *Reasons:* the nine reasons above ("Other" is listed with its rate but never named the biggest
    weakness). *What you missed:* the stored themes on your weak moves (fork, mate in 1, 2, 3, 4 or
    more, hanging piece, pin, back-rank mate).
  - *Phase and clock:* the share of your moves that were weak, per 100. The clock share is Lichess's
    rule, the mover's clock over `base + 40 x increment`, at most 1; the buckets are under 3%, 3 to
    10%, 10 to 25%, 25 to 50% and 50% or more (the lower edge belongs to the bucket above it). The
    app's own phase rule stays; the report also says how far it agrees with a port of Lichess's
    divider (middlegame from 10 or fewer pieces besides kings and pawns, fewer than 4 on a back
    rank, or a mixedness score over 150; endgame from 6 or fewer).
  - *Piece, castling:* weak moves per 100 by piece moved; castling moves that were weak; the score of
    the games where you castled each way; "never castled" counts games of 15 or more of your moves.
  - *Winning and saving:* a game "reached a won position" when your win chance was 90% or more at one
    of your turns (and lost at 10% or less); the results are what the game ended as.
  - *What lost you games:* the reason of the turning point over your lost games.
  - *Weekly trend:* the mean of your accuracy per ISO week of the stored (UTC) date; a week needs 5
    games, else it is grey.

## What was checked

- **Themes against Lichess:** our themes on 1,220 Lichess puzzles against Lichess's own tags. Mate in 1, 2 and 3 agree both ways on
  every puzzle (100%); of our back-rank, fork, pin and hanging-piece tags 100%, 98.8%, 100% and 100%
  carry Lichess's tag (bars 95%, 90%, 90%, 90%). How many of Lichess's tags we also find is reported
  without a bar (back-rank 23 of 23, fork 171 of 183, pin 24 of 84, hanging piece 19 of 45): the
  rules are strict on purpose, so a tag is rarely wrong and often missing. The rules were fitted on
  this same set (there is no second one), so these numbers are in-sample.

Table: What was checked

| What | Compared with | Result |
| --- | --- | --- |
| Which moves are legal | published move counts | all 38 counts equal |
| Who wins a trade | a second, separate search, on 20,000 positions | all 414,769 equal |
| Square control counts | two other ways of counting, on the same positions | all equal |
| Scores the app reads | Stockfish asked directly, 500 positions | all 500 equal |
| Hint | the winning move of 1,000 Lichess puzzles | 989 of 1,000 |
| Show threats | the same puzzles, with the move handed over | 985 of 1,000 |
| Puzzle answers | every right answer must be accepted | all 1,349 accepted |
| Win chance | Lichess's own Inaccuracy, Mistake and Blunder calls in 50 games | all 515 rebuilt |
| Accuracy formula, with Lichess's settings | Lichess's accuracy for 100 players | all 100 within 0.6 |
| Endgame "tablebase" verdicts | the Lichess tablebase, 500 positions | all 500 equal |
| Endgame "engine estimate" (6 or 7 pieces) | the Lichess tablebase, 100 positions | 99 of 100 |
| Why the better move (card and move-map reasons) | a second board, the separate trade search and the engine's mate score, 50 games | all 2,162 true |
| Move facts "hung a piece" and "ignored a threat" | a second board and the separate trade search, 50 games | all 65 true |
| Move facts "greedy capture" | the same second board and trade search, 50 games | all true |
| Move facts "only move" | Stockfish asked directly, 200 positions | 197 of 200 |
| How common each opening is | a second count of the same games by a separate program | all 149 equal |
| What players under 1000 answer | the same second count, with another chess library, in 1,019 positions up to 9 half-moves deep | 1,013 equal to the game, 6 differ by one game |
| Human levels: no 1.g4, and Easy errs more than Best | the saved searches of 824 opponent positions, 1,000 seeded starts a tier | 4 of 4 |

## Where it falls short

- **Hint:** in 11 puzzles of 1,000 the engine needed to look further ahead than 12 to find the
  move.
- **Show threats can draw a defence as a threat.** When you are about to checkmate or win
  something, the other side's best way to stop it can appear as its arrow, although that move
  wins nothing. How often this happens has not been measured.
- **Show threats** missed 15 puzzle moves of 1,000 (32 before the escape rule looked one move
  further). In 11 the engine needed to look further ahead than 12; 2 win slowly, without
  taking anything, and change the win chance by less than 10 points; 1 is a pawn capture "in
  passing", which cannot be shown; and 1 is a piece under attack whose move threatens nothing at
  once from its new square. So "No threat right now" does not promise that nothing is coming. On
  the extra arrows the follow-up rule draws in real games there is no outside reference.
- **A draw by repetition** is seen once a position has come back: from then on the engine is told
  the moves before it. The 50-move rule is not counted in scores and grades, and puzzles check
  an answer without the earlier moves.
- **Accuracy is not Lichess's number.** Ours is typically 4.3 points away from Lichess's, and on
  average 5 points higher: we average differently and count opening-book moves as perfect.
- **Grades are not Lichess's calls.** On 3,692 moves, 3,307 matched, 327 were one step apart and
  58 were two or more apart: our Miss rules, our rule for pieces given away in a decided game,
  and the two engines scoring a move differently.
- **chess.com's numbers were not compared:** its rules are not published.
- **Counting is not calculating.** Trades and Square control ignore pins and checks: a pinned
  piece still counts as a defender, and so does a king that may not really take. In the 20,000
  test positions, pins alone made this true 11,563 times. In 6 cases of 377,679, letting both
  sides take in any order changes the result.
- **Estimates can be wrong.** An endgame with more than five pieces is only ever an estimate. On
  100 test positions of six or seven pieces it was wrong once.

## Not checked yet

- The other sentences on the explanation cards and the move map (the "why the better move"
  reasons are checked, above).
- The other move facts (phase, clock share, difficulty, turning point and the other reasons):
  only the app's own tests.
- How Easy, Mid and Best feel against a real person: the oracle checks only that no tier opens
  with 1.g4 and that Easy plays more weak moves than Best on the positions the profile came from.
  Whether they play like your opponents is for you to judge.
- The totals on the Progress and Openings screens, the choice of your own puzzles, the clock and
  the opening names.
- Whether a stronger player agrees with the cards, hints and counts.

The full report, with every miss, is the file `docs/evidence/oracle-report.md` in the source code:
[github.com/rudra-vis/rookshetra](https://github.com/rudra-vis/rookshetra).
