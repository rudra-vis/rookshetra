# How the numbers work

The scores come from Stockfish, an engine stronger than any person. It runs on your computer. The
rest comes from fixed rules. No AI writes the numbers.

## Where they come from

- **Score and best move:** Stockfish looks 16 half-moves ahead, and 12 for hints, threats and the move map. You can change both in Settings. Plus is good for White, minus for Black.
- **Chance to win:** the score as a percentage, with the formula Lichess publishes.
- **Grades** (Best, Mistake, Blunder and the others): how much of your chance to win the move gave away, and whether it lost pieces.
- **Accuracy:** one number for all your moves in a game. 100 means you gave nothing away.
- **Threats:** what the other side would play if it could move right now. You see it only when it is dangerous.
- **Openings:** counted from 227,737 Lichess games of players rated under 1000.
- **Easy, Mid and Best:** made from the moves your opponents chose in your last 100 analysed games.
- **Progress:** your newest 20 games against the 20 before them. It says better or worse only when the change is bigger than luck would explain.

## Can you trust them?

We tested the main parts with questions whose answers are known from outside this app.

**Right every time in the test**

- **Are the scores really Stockfish’s?** Yes. We gave 500 positions to Stockfish outside the app too. Same score each time.
- **Is the chance to win worked out right?** Yes. With the formula we worked out Lichess’s own marks for 515 weak moves again, and got the same marks.
- **Are the reasons for a better move true?** Yes. The cards of 50 games gave 2,162 of them. Separate programs checked every one.
- **Does it accept every right puzzle answer?** Yes. We gave it 1,349 answers that are known to be right. It took them all.

**Right 98 or 99 times out of 100**

- **Does Hint show the right move?** 99 times out of 100. In the others the engine would have to look further ahead.
- **Does Threats see what is coming?** 98 times out of 100. So “No threat right now” is no promise.
- **Are the estimated endings right?** 99 times out of 100, with six or seven pieces on the board. With five or fewer they are exact, once you download the endgame tables in Settings.

## Close to other sites, but not the same

- **Grades:** 9 out of 10 moves get the same mark as on Lichess. The rules differ a little.
- **Accuracy:** about 5 points higher than on Lichess, on average.
- **Chess.com:** not compared, because its rules are not public.

## Not tested

- Whether training here makes you better, and how fast.
- How a game against a bot feels, and what rating a bot has.
- Whether a strong player would agree with every card.

Every rule and every test in detail: [the long version on GitHub](https://github.com/rudra-vis/rookshetra/blob/main/docs/how-the-numbers-work.md).
