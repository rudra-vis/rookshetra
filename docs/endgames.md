# Endgame drills

The endgames of the player's own games come back on the **Play** tab: the same position again, against
full-strength Stockfish. Code: `crates/coach-core/src/endgames.rs` (pure) and
`crates/coach-desktop/src/drills.rs`.

## Where an endgame starts

At the first position where the knights, bishops, rooks and queens of both sides add up to **6 or
fewer** (pawns and kings never count). This is our own rule. A game whose first such position is
already over (mate, stalemate, bare kings) gives no drill.

## What the position deserved

Two sources, and every verdict says which:

- **Tablebase.** Five pieces or fewer (kings and pawns count), no castling right left, and the
  files downloaded (Settings, Endgame tablebases): the exact result of the Syzygy tables. Win:
  the player should have won; loss: lost; draw, and a win the 50-move rule turns into a draw: level. The
  tables count the 50 moves from zero, so when moves have already been counted since the last
  capture or pawn move only a draw is taken from them.
- **Engine estimate.** Everything else: the player's win chance at that position, from the saved evaluation
  (`ply_evals`, the grades' win-chance curve; a forced mate is 100 or 0):

| The player's chance | Verdict |
| --- | --- |
| 70 or more | the player should have won |
| 30 or less | the position was lost |
| between | it was level |

An estimate can call a drawn endgame won. An endgame starts when six or fewer officers are left,
usually with many pawns, so most rows of the list are estimates: in the author's games
none of 74 started with seven or fewer pieces.

A game is **spoiled** when the player's result is worse than the verdict. Only analysed games are listed, so
the list says how many more endgames wait for analysis. Building the list runs no engine.

## Order

Spoiled first, the biggest gap first (a win lost, then a win drawn or a level game lost), newest
first inside a gap; then the rest, newest first. Each row reads
"vs loosepawn_rk, move 41: you lost, the position was winning (engine estimate)".

## Playing one

- A drill is the one live game, of a drill kind: pause, resign, Undo and the helpers work as in
  any game, by the assist level chosen for it. The Play page starts a drill with **Full** help and
  **Unlimited** time, until the player chooses otherwise; the choice
  does not change what ordinary games start with. A drill shows the dots of a piece at every level.
- The opponent is Stockfish at full strength, depth **16**.
- It ends at the end of the game, a resignation, a flag, or **100 half-moves** after the start;
  then the tables decide it when they settle the position, else one search with the same bands, and
  the result line says which.
- **Converted** means a result at least as good as the verdict. So a drill from a lost position is
  converted by any result.
- A drill is never saved as a game and counts in none of the player's numbers. Its attempts are in
  `endgame_attempts` (SQLite 0012).

## What the card says

Code: `crates/coach-core/src/endgame_plan.rs` (pure), `drill_state` in
`crates/coach-desktop/src/drills.rs`, `ui/src/screens/DrillCard.tsx`.

| When | The card |
| --- | --- |
| Before the first move | The task ("You are winning. Finish it."), the game it comes from and what went wrong there, what to do, the pieces and the chance, what counts |
| While playing | How it stands ("Still winning", "Now it is level"), the pieces and the chance, what to do now, the last move with its grade |
| After a move that let the result go | That move and what it cost, and **Try that move again** |
| At the end | The result, when it comes back, and the move that let it go with the better one |

With help **None** the card keeps the task, the game, the pieces and what counts; the plan, the
standing and the slip need the card helper, and Try that move again needs Undo as well.

**What to do** is at most three steps, read from the board; pointing at a step shows it there. When
the position is won, the rules are asked in this order:

1. The engine sees a mate in five moves or fewer, or that something can be won by taking it: this is
   said, never which move it is. A near mate is the whole plan.
2. A pawn of theirs close to becoming a queen.
3. Their king has pawns at most beside it: the way to mate with what is there.
4. Stalemate, when only their king can move and has few squares.
5. An attack on their king, when that is what wins.
6. Swaps, only when the lead is in pieces and the swap leaves enough to win; never the last bishops
   on opposite colours. An arrow is drawn only when the piece can take the other one now.
7. A free pawn of one's own and its steps; a side of the board with more pawns; the king to the
   middle once the queens are gone.

Level or behind, the steps are about their pawns, one's own free pawn, fewer pawns on the board and
problems for the other side.

A step never names a move to play. Only the slip names a better move, when the drill is over, and
that move is the engine's.

**How it stands** is the engine's score of the position (the same bands as above), or the tablebase
when its files settle it. **The slip** is the last own move after which the result the drill asks for
was gone and the chance had fallen by 10 points or more (two tablebase results need no margin); a
slow drift over the line is no slip. Going back to it does not change what counts: a drill won after a second try is converted.

"How this works" keeps the pieces of both sides, how the drill ends and where the verdict comes from
(`task_card` in `endgames.rs`).

## When it comes back

SM-2, the same `review::schedule` as the puzzles, kept in `reviews` with `item_type = 'endgame'`
and `item_id = '<game id>:<ply>'`. Converted counts as quality 4, failed as 1: a failed drill comes
back **the next day**, a converted one after 1, then 6 days, then longer. A spoiled endgame the player has
not tried is due today. The puzzle screens (Due today) never show drills.

## Not built

Endgame themes, tables for six or seven pieces, and positions the player did not play.
