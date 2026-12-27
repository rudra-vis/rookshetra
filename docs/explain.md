# Explanation cards

One short card for every move, in plain words, made only from facts the app can check on the
board. The fact finder is `coach_core::explain` (pure, shakmaty only, no engine call); every
sentence is a template in `coach_core::plain` filled with computed numbers and stored engine lines.
No AI writes any word of it. The engine decides; the card never names a move Stockfish
did not give: the best move and the answer come from the stored lines, and everything else is read
off the position.

The review, `coach report <game> --explain`, the move-map hover, Explore and Play say the
same thing because they share `plain`.

## The card

| Line | Example | Always there? |
| --- | --- | --- |
| Verdict | `Mistake: a clear error` | yes (the grade and its meaning) |
| Situation | `You were losing, and you still are.` / `You were winning. Now it is level.` | yes (`plain::situation`) |
| Chance and score | `Your chance to win: 10% → 23%` and `score −5.9 → −3.3` | yes, one small line; an unchanged chance `stays 100%`, a mate is `score mate in 8 → +24.1` |
| Why | `Why: Bxg4 lets your king off. Qh4+ gives 3 checks in a row and drives it out to b3.` | weak moves: always with a piece, a square, a move or a count |
| Better | `Better: Qh4+. Best play goes on like this:` and its first moves as buttons | weak moves that lost 2 points or more: what the better move does, then the moves |
| A small loss | the better move and one reason, in a box of its own | a move that is not weak and lost 2 points or more |
| Can you take it? | see below | only when something looks free and is not |

**From whose side.** The chance is always the reader's own, for their moves and for the other side's: in a
game they played Black, a White move that helps White takes the chance *down*. The score is the eval bar's
(plus is good for White), so card, bar and chart never disagree. In a study game, where nobody is "you", it is
White's chance.

The rules (`plain::MAX_WORDS`, checked by `coach report --plain` and the oracle section `plain`):
no sentence over 20 words (the second thing the better move does goes first); no bracket, score or
percentage inside a sentence; no sentence only says that the position got worse; the person's moves say
"you" and "your", the other side's say "your opponent"; only when no side is known (a study game) are
"White" and "Black" used; no move is named that is not the played move, the better move or a move of a stored line.

The "?" on the review opens a window with one numbered example of the card and a second page: the grades, how moves
are written and what the pieces are worth.

### The main point of a weak move

Four stored reasons (`movefacts::reason`) name the piece or the mate themselves:

| Reason | Sentence |
| --- | --- |
| Missed mate | `Nf4 still wins, but the mate now takes 9 moves, not 3.` / `Nf4 lets the forced mate in 3 go.` |
| Greedy capture | `Qxe3+ takes the pawn on e3, but your opponent takes back with Bxe3: that costs your queen.` |
| Hung a piece | `Ng4 leaves your queen on d8 hanging: your opponent takes it with Bxd8.` |
| Ignored a threat | `Ne4 ignores the threat to your bishop on d4: your opponent takes it with Rxd4.` |

"Missed only move" says `h3 misses the only good move here.` and then the reason below, starting with
"It". The other stored reasons (missed a win, time trouble, silly, other) name nothing, so they never
stand on the card: they only count in Progress and the profile. Their sentence is the first of these
that holds on the board and in the two stored lines (`because::because`, no engine call):

| Found | Sentence |
| --- | --- |
| Their answer mates, takes, forks or threatens, and would not after the better move | `Qe2 lets them play Nc2+, which forks the king on e1 and the rook on a1.` |
| Material goes within 3 moves of the line | `h3 loses a pawn within 3 moves.` / `f6 misses Qxd3+, which wins a pawn at once.` |
| Your answer to the same reply is gone | `g4 takes away your answer to Qh4+: you no longer have g3.` |
| Your king is checked two times or more in their next 3 moves | `Nxa5 leaves your king open: 3 checks come in the next 3 moves.` |
| Material goes within 7 moves of the line | `Qd5 loses a pawn within 6 moves.` |
| Both moves do the same, one takes the centre too | `d6 opens the way for the bishop. d5 does that too, and takes space in the centre.` |
| A counted difference, now or after a few moves of the lines | `Ne2 gives your pieces more room: 23 squares, against 15 after Kc4.` |
| Both lines win the same, the better move's first | `Nxe5 wins a pawn at once, b3 only later.` |
| The better move gives 3 checks or more in a row and this one does not; "drives it out" when the king ends 2 steps or more from where it stood | `Bxg4 lets your king off. Qh4+ gives 3 checks in a row and drives it out to b3.` |
| Nothing | `No single reason stands out: the engine likes Qd7 better than Ke7.` |

After the better move and what it does come its moves: `Best play goes on like this:`, or for a mate
`checkmate in 8 moves whatever they play. It starts like this:` with the first six moves as buttons and one
more that opens the whole mate in Explore, which counts the moves left.

Under 2 points there is no better move to name, and the card is quiet. A forced mate that only got longer says
`Still a forced mate, only slower.`

Some choices of words: the replying side is "your opponent" (not "White") when
the person's side is known; "equal" is said as "level"; the pawn score for a mate-length line
rounds to +10.0.

## Why the better move

`coach_core::why` looks for what the engine's line gives. The card says the first reason that its main
point has not said already; `coach report --why` and the move map read up to two
(`why_better`, pure, no engine search), in this fixed order. Each reason carries its evidence
(squares, points), and `testing::oracle::why` checks every one again with code written apart.

| Reason | Rule | Words after "it" |
| --- | --- | --- |
| Mates | the engine's score for its move is a forced mate (not repeated when the line says "a forced mate in N") | `forces mate in 3` |
| WinsMaterial | the stored best line (8 plies plus one static exchange, as in `docs/grades.md`) ends 2 or more ahead of now and of the played line | `wins a piece within 2 moves` |
| StopsThreat | a piece of the mover is in Square control's `threatened`, the best move is one of its `fixes`, and nothing is left to be taken after it but something is after the played move | `moves the queen on e2 out of attack`, `blocks the attack on the rook on e8`, `saves the knight on f3` |
| MakesThreat | after the best move a piece of the other side worth 3 or more is in `threatened` and was not before; the played move neither wins it nor threatens it (a threat only from pieces that can be taken first is none); a piece the line already names in a fork is not said again | `threatens the bishop on g5` |
| KeepsLead | the played move lost 10 or more win points | not on the card: how you stand after the better move ends its sentence (above). The move map and `coach report --why` still count it |

A reason names only what the played move does not also do: when the played move gives mate, wins
the piece on the same square or forks the same two, the line does not say "winning ...", "forking
..." or "giving checkmate" for the better move (Qxd4 against cxd4, both taking the bishop).

When the move itself wins something (`cxb4 was better: it wins the bishop on b4`) the material reason is
not repeated. When no reason of this table is left, the card says what the better move does that the
played one does not (`it gives check`, `it guards the pawn on a6`), or `it stops that` when the main
point was their answer. The move-map hover says a candidate's first fact and then its first reason in
the same words: `Qd3 forks the rook on f1 and the knight on d4 and moves the queen on e2 out of attack.`

On the author's own games (measured 2026-12-01) 2,560 of 3,765 weak moves get one of these reasons (`coach report --why --db <copy>`).

## Two special cards

- **A missed or slower mate** (rules `MissMate`, `InaccuracyMate`): the score says what there was
  (`score mate in 3 → +9.1`), the main point what the move kept (see the table above), and Better names the
  first move of the mate and in how many moves it comes.
- **The longest defence** (rule `BestDefence`): the main point is `Kg1 holds out longest: your
  opponent still needs all 3 moves.`

## The facts, most important first

For a weak move (Inaccuracy, Mistake, Miss, Blunder) "leaves a piece to be taken" goes straight after
a mate: it is why the move was bad. At most two facts are shown. A fact that the static exchange
denies is never made.

| Fact | Rule (all computed by shakmaty on the position) | Sentence |
| --- | --- | --- |
| Gives mate | the move gives checkmate | `gives checkmate` |
| Takes a piece | a capture that nets more than 0 or takes a piece worth 3 or more; `for a pawn` when the capturing piece is taken back (the exchange nets less than the piece taken) | `takes the bishop on b4 for a pawn` |
| Fork | the moved piece attacks two pieces worth 3 or more, or the king and one, and the other side cannot take it for free | `forks the king on e8 and the rook on a8` |
| Check | the move gives check (and is not mate) | `gives check` |
| Threatens | after a pass, the mover could win a piece by exchange of 2 or more, which was **not** already possible before the move, and the other side cannot take or trade off the attacker first | `threatens the rook on a8` |
| Leaves a piece | a piece of the mover worth 3 or more that the other side can win by exchange of 2 or more; skipped when it was already hanging before a good move, and when it is the capturing piece taken back (that is "for a ...") | `leaves your queen on d8 to be taken` |
| Was blocking | the moved piece stood on the line between a sliding attacker and that piece | `(the knight was blocking the bishop on g5)` |
| Castles | | `castles kingside` |
| Promotes | | `promotes to a queen` |
| Attacks | only the longest-defence card, when nothing else is to be said | `attacks the knight on f4` |

Not built (kept simple on purpose): skewers and discovered attacks, anything about plans or pawn
structure, text written by an AI model.

Pins and the other puzzle themes are not facts of a card. They are read from a stored line
by `coach-core/src/themes.rs` (rules in how-the-numbers-work.md) and name the idea of a puzzle or of a
missed move: fork, pin, hanging piece, back-rank mate, mate in n. The card's own Fork fact is
unchanged; the theme rule for a fork is stricter (it must hold for a move of the line that is not its
last, and the forking piece must be safe from a trade).

## What is dropped

Hanging pawns (a piece must be worth 3 or more), threats under 2, a capture the exchange loses, a
threat that existed before the move, a mutual attack where the other side moves first, and a fork by
a piece that can be taken for nothing.

## The move map

The hover adds one line from the candidate's own line: `Nxe5 takes the knight on e5. Black answers
Qxe5, taking the knight.` (`explain::map_said`, the first fact, the first why-reason that
does not repeat it, and the answer). For a weak move it says why it is weak in the place of the
answer: `fxe5 takes the knight, but then Black loses a pawn and a rook.` The card of a
game in progress leaves out a sentence that names the better move (`Said::better`).

## Can you take it?

A piece or a pawn that looks free and is not. Rules in `coach-core/src/bait.rs`; the engine decides,
and the words only say what its line shows.

- **Where it is asked** (`questions`): on the board, after the move on the card. For a weak move also where
  the better move leads: first on the board when the opponent made it, first after the better move when
  it was the user's own. The first one with an answer is shown.
- **When it is asked** (`offers`): the side to move can win at least a point by the static exchange, more
  than the engine's own capture wins there. Not in check, never a promotion, two offers at most, one for
  each square, and none for a piece the engine's line takes a move or two later: that one can be taken.
- **What the engine is asked** (`coach-desktop` `can_take`): one search of the position after the
  capture, two deeper than the game was analysed with. The answers stay in memory while the app is open.
- **When it is said** (`trap`): the capture costs at least 5 points of win chance (10 for a pawn), and
  the line has a reason: a mate, or more material lost than was won. With no clear reason it is silent.
- **What it shows:** the line up to where it is lost, each move with what it does. The move named before
  one is pressed is the one that is the reason (a fork, not the check before it).
- **A capture that was played** and was not free shows the same line under its card (`taken`), a book
  move too when its card names a better one.

"Gives your knight away" and "the exchange costs your bishop" are said only of a piece the engine's line
takes: one that is left alone was a bait, or something better was there.

"Wins a pawn" is said only of a pawn that is still won where the engine's line ends: one that is
taken back three moves later was not won.

## A sentence on the board

`coach-core/src/show.rs` makes a position with arrows of a sentence: `f3 threatens the knight on g4.` is
the position right after f3 with an arrow from the pawn to the knight, even when the knight has moved
since. A capture is shown before it happens, a loss where the piece is gone. A sentence that no single
position shows (the centre, a count, castling) has none and is only its words.

A sentence about more than one move (`Nc2 loses 2 points of material within 7 moves.`) is a **film**
(`show::film`): every move between the position on the board and the one the sentence is about. Pointing at the
sentence plays them, 0.7 seconds each; a click keeps them; the first six are buttons, and a longer line opens
in Explore. With reduced motion set on the computer only the end is shown.

## Where it runs

- coach-core: `plain` (every template), `explain::{facts, explain, explain_game, why_game, better_reasons, map_said, san_line}`, `bait` (what looks free), `show` (what a sentence looks like), `why::{why_better, why_move}`, `testing::oracle::plain` (the rule scan).
- coach-api: `ReviewMove.explanation` (`MoveExplanation { verdict, situation, chance, score, main, film, fix, little }`), the whole mate of a long one for Explore, `MapMoveView.fact` and `.said`, `ReviewMove.asks` and `.taken` (`Trap`).
- UI: the card in the review's right column (`ReviewCard.tsx`; `Shows.tsx` plays the films; `CardHelp.tsx` is the "?" window), the hover text (`hoverText`).
- CLI: `coach report <game> --explain --db <file>` prints the card of every move; `coach report --why` counts the weak moves with a reason; `coach report --plain` scans every card against the sentence rules; `coach report --sample 100 --seed 7` writes the 100-card file to mark.
