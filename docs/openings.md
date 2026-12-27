# Openings: every opening, how common it is, and learning one

The Openings screen shows all 149 openings of the book, not only the ones the user has played. Each has a
page with every variation, and a lesson. Nothing here is searched or downloaded while the app runs: four
files ship inside it, each made once by a tool in this repo or by hand, and each with its source.

| File in `crates/coach-core/data/` | What it holds | Where it comes from |
| --- | --- | --- |
| `openings.tsv` | every named line of the book | lichess-org/chess-openings, CC0 |
| `openings-eval.tsv` | the engine's score at the end of each line | our Stockfish, `coach book-eval` |
| `openings-played.tsv` | how many games each opening had, what players answer, the best move at the end of each line and against each answer | Lichess's rated games of November 2026, CC0, and our Stockfish: `coach openings-played` |
| `openings-ideas.tsv` | one line on the idea of an opening, and its page | our short version of the Wikibooks book "Chess Opening Theory", CC BY-SA 4.0 |

## The list

- **You choose these / They choose these.** The side that plays the last move of an opening's own line
  chooses it: White chooses the Scotch (3. d4), Black the Scandinavian (1... d5). "As White" and "As
  Black" swap the two groups. 67 belong to White, 82 to Black.
- **The most common first.** "1 in 52" is 227,737 games by players under 1000 divided by the games that had this
  opening. An opening with fewer than 10 of those games is "very rare": a number from so few would
  only look exact.
- **"New to you"** is an opening with no game of the user's own.
- **Played** shows the openings of your own games as boards, the one that needs work first. The screen opens with it.

## The page of an opening

- **When, How, Idea, Worth.** The line and who chooses it; the move and what it does (`move_says`, read off
  the board); the idea, with a link to its Wikibooks page; the engine's word on the end of the line.
- **The words.** Fair: about level. Good for you: ahead by 0.7 of a pawn or more. Their mistake: ahead
  because the other side slips on the way (a rise of 0.4 or more on their move). Avoid: behind by 0.7 or more.
- **What players answer.** The answers of players under 1000 with "N of 100", at most five, none under 3 of
  100, and the engine's reply to each. Fewer than 30 games by players under 1000 at a position, and the
  answers of every player are counted instead (the heading says so); fewer than 30 of those, and nothing is said.
- **All variations**, those the user has played first with their score.

## "Learn it"

`learn.rs` builds the lesson and `ui/src/screens/learnRun.ts` runs it: the opening's line, then up to three
**rounds**. A round is one answer that players really give (the most common, and the next two when 10 of
100 players or more choose them), the engine's reply, what they usually play after that and the reply again.

1. **Watch** the line and the most common answer, move by move.
2. **Play it.** The card says what to look for ("Take the pawn back."), never the move. A wrong move goes back
   with one reason, `explain::why_not`: what the answer takes or threatens, the piece that hangs, what it loses, or
   else "Your chance to win goes from 51% to 41%." The reason never praises the move and never names the better
   one. The engine's map of the position gives it (`MapMoveView.why_not`), a second or two after the move. A move
   the engine finds as good is not wrong: "4. Bc4 is a good move too. This lesson plays another one."
3. **From memory**, with no help. Wrong moves are counted, and asking for the move counts as one.

A run from memory is one review, saved like a drill (`coach-core/src/review.rs`): no wrong move,
one or two, or more decide on which day it comes back. A run before its day is practice and changes nothing. What is
due stands on Today, in the puzzle hub, in the list ("back today") and on the opening's page.

## Making the counts again

```bash
head -c 1476395008 lichess_db_standard_rated_2026-11.pgn.zst | zstdcat |
  coach openings-played --out crates/coach-core/data/openings-played.tsv --depth 16 --jobs 4
```

- **Only the start of the month was counted**: the first 1,476,395,008 of the file's 30,885,485,643 bytes, about
  1 game in 20. That gave 2,883,498 games, 227,737 of them by players under 1000. `zstdcat` says at the end that the file
  is cut: that is as it should be.
- Bullet, casual and unfinished games and games without both ratings are left out. "Under 1000" is the average
  of the two ratings.
- A position is found by where the pieces stand, so another move order counts too, once for each game.
- The engine's answers are kept in `openings-played.tsv.part`: a run that stops goes on from there.
- Counts only: no names, ratings or game ids are kept.
