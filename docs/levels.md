# Engine levels

A new game can be played at **Easy**, **Mid** or **Best**, or at one of Stockfish's own strength limits (**Stockfish 1320** to **Stockfish 3190**). The names are labels: Easy, Mid and Best have no rating, and the number in a Stockfish name is the engine's own calibration (its pool, not Chess.com's).

The three human levels play like the opponents in the player's own games. There are two engines for them. The Play menu offers two bots of the second engine, both **One pick + habits**: with its finishing part (`one-pick-habits`, marked until the other is chosen) and without it (`one-pick-habits-plain`). The screens call them **Natural** and **Unpredictable**; the code, the reports and this page keep the old names. Until 2026-12-25 Natural had no finishing part and Unpredictable was **One pick + control**. The rest is kept for the test tools and for saved games:

- **New** ("Human play v2" below): `coach-core/src/human2.rs` and `human2/`.
- **10aj** (named after the step in which it was built), kept for saved games: `coach-core/src/human.rs`. The sections up to "Human play v2" describe it.

Both are pure; `levels.rs` names the levels and the screens only show them. A game keeps the engine it started with (one left in progress by the version before is 10aj's), and each saved game records which engine played (`engine_games.human_engine`; empty for Stockfish levels).

## The stored numbers

| Level | Plays |
| --- | --- |
| 1 to 8 | gone. Only old games have them; they read "Level 3 (old)" and nothing in them is rewritten |
| 9 to 16 | Stockfish 1320, 1500, 1700, 1900, 2100, 2400, 2700, 3190 (`UCI_Elo`, depth 12, its best move) |
| 17, 18, 19 | Easy, Mid, Best |

A game still in progress at an old level says "Level 3 (old) is not played any more": resign it, save it or discard it. The picker lists Easy, Mid, Best, then the eight Stockfish levels, each with one line: "Plays like your weaker opponents from your last 100 games." (10aj: 50; Mid: middle, Best: stronger), and "The engine held to about rating 1700." Before a player has a profile of their own for the chosen engine the lines say "the 100 games the app ships with" (10aj: 50).

## The profile

It is made from the player's **last 50 analysed own games** (newest by date; a game needs an eval for every position and the opponent's accuracy). The 50 are ranked by the opponent's accuracy, worst first. **Easy** is ranks 1 to 30, **Mid** 11 to 40, **Best** 21 to 50. The tiers stay as they are until the player presses **Remake**.

One search grades every legal move of a position: depth 12, every legal move as a line (MultiPV), stopped after 2,000,000 nodes, reading the last depth that has a line for every move (`uci.rs`, `Collector::every_move`). The same search is used to make a profile and to play a move, so the two agree. A move is **good-or-better** when the grade rules give it Good, Excellent, Best, Great or Brilliant (no book and no earlier move are told to the rules).

Per tier the profile counts, over the opponent's moves that were not book moves and had more than one legal move:

- **Moves and good-or-better moves.**
- **8 groups.** The number of good-or-better moves in the position (1, 2, 3 or 4, 5 or more) times whether the best move is a capture or quiet. A group with fewer than 20 moves uses the tier's overall share.
- **Mistake kinds** of the moves that were not good-or-better, from the move facts rule (`movefacts::reason`, the reply being the next move of the move's own line): Missed a mate, Hung a piece, Ignored a threat, Missed the only good move, Missed a win, Greedy capture, and **Slip**, which is Silly, Other and Time trouble together (Silly is a label of the position, not a kind; Time trouble was 10 of 3,834 moves). A **Greedy capture** is a capture that loses material by the exchange on its square (it comes after Missed a mate and before Hung a piece in the rule; move facts version 2).
- **Book moves** for each move number: how many of their moves were graded Book.
- **Thinks**: the clock before the move minus the clock after it, plus the increment, as a share of the game's base time (in 100,000ths), and whether the game had the most common time control.

The file is `crates/coach-core/data/human-profile.tsv` (counts and shares only; no names, game ids or positions). It also holds the rules and move facts versions it was made with, the search limits and the most common time control.

## The roll (`human::pick`)

1. One legal move: it is played.
2. **Openings.** With a book line picked in Play the bot follows it (`book::reply`, `docs/play.md`). Without one, while the position has book moves: with the chance that the tier's opponents played a book move at this move number, a random book move (evenly among them) is played, but only if the search says it is good-or-better (a blunder by the player is punished, not answered with book). Otherwise the normal roll.
3. **Roll.** With the group's good-or-better share: a random good-or-better move.
4. Otherwise a mistake. The kind is picked by the tier's table among the kinds that have a move in this position (shares rescaled), and a random move of that kind is played. A **Slip** is played only from the better half of all legal moves as the search ranks them (the first half, rounded up), so there are no obvious errors: 70% of real Other moves and 58% of real Silly moves sit there.
5. No kind possible: a random move graded Inaccuracy. No Inaccuracy either, or no good move when one was rolled: a random good-or-better move.

## Thinking time

Each human move waits like the opponents did. A think is a random real think of the tier, **brought to this game's clock** (below), at most a tenth of what is left on the bot's clock; the app's 500 ms reply floor stays. The move shows at the later of the think and the end of the search (median 0.9 s, about 4 s at worst), and the bot's clock pays until it shows. A game with no clock uses the thinks of the profile's most common time control, in seconds. Book moves wait too. To keep Start game quick, a game in which the bot opens is shown first and the screen asks for its move.

**From one clock to another (`human::think_of`).** A third of the clock does not mean a third of the think: people do not do that. The opponents' thinks in the author's 283 games (2026-12-22):

| Clock | Thinks | Middle think | In proportion from 1800+0 | The rule from 1800+0 |
| --- | --- | --- | --- | --- |
| 1800+0 | 3,102 | 7.7 s | 7.7 s | 7.7 s |
| 900+10 | 206 | 9.7 s | 3.9 s | 7.2 s |
| 600+0 | 1,811 | 6.3 s | 2.6 s | 6.2 s |
| 300+0 | 64 | 4.6 s | 1.3 s | 4.5 s |
| 60+0 | 68 | 2.1 s | 0.3 s | 2.2 s |

The rule, in this order:

1. If the level has at least 200 thinks at exactly this base time, they are used. Otherwise those of the closest base time that has 200; otherwise all of them. (The middle of 200 thinks drawn from the 3,102 lies within -18% and +22% of the real middle 95% of the time; of 100, -25% and +31%.)
2. A think made on another clock is multiplied. A clock's length is its base time plus 40 increments, so the increment counts. Above 10 minutes, three times the clock is 1.25 times the think (power 0.2); below, half the clock is 0.73 times the think (power 0.45).
3. Never more than a tenth of what is left.

The two powers were read off the table: 0.2 from 1800+0 and 600+0, which have thousands of thinks; 0.45 from 300+0 and 60+0, which have 64 and 68, so below 10 minutes the rule is the best guess there is and not a measured fact. 900+10 is slower than the rule says; 12 games are too few to bend it for. The rule holds for the 10aj engine too. An older profile knows only which thinks came from its most common clock; those are used and the others left out. `coach profile speeds --db <copy>` prints the table for every level.

## Remake

The button beside the picker rebuilds the profile from the last 50 analysed games and searches only positions it has not saved before (`human_searches`, a cache of searches by position, depth and node cap; a position with a repetition in its history is keyed with the moves). It shows a progress bar, searches with one engine fewer than the pool, and saves each answer as it comes, so a stopped run goes on from where it was. A player with fewer than 50 analysed games gets the shipped profile and the picker says how many games they have. A profile made with other grade rules or move facts versions is used until the player presses Remake, and the picker says so.

## Measured on the author's games (2026-12-02, the newest 50 of 283)

| Tier | Games | Moves | Good-or-better | Hung a piece | Slip | Think median |
| --- | --- | --- | --- | --- | --- | --- |
| Easy | 30 | 462 | 59.1% | 10.1% | 72.5% | 8.7 s of 1800 s |
| Mid | 30 | 509 | 65.2% | 10.7% | 76.8% | 9.7 s |
| Best | 30 | 491 | 68.4% | 5.8% | 82.6% | 11.0 s |

The profile build searched 0 of 824 positions in 0.5 s, because the 4,733 saved searches of the earlier run were loaded first (`coach profile build --searches`); from scratch a full build took 732 s for 4,733 positions. `coach profile show --db <copy>` prints every count, `coach profile check` the checks below, `coach profile play --tier easy` one game.

**Checks** (`coach oracle`, section "Human levels", replayed offline in `make check`): in 1,000 seeded starts per tier as White, 1.g4 was played 0 times (no opponent in these games played it); one seeded move at each saved opponent position was not good-or-better for Easy 35.0%, Mid 30.8%, Best 30.2% (the real opponents: 40.9%, 34.8%, 31.6%), so Easy errs more than Best. Both checks fail on a broken profile (tiers swapped; a search that likes 1.g4).

## What it does not do

No fitted model, no stretch levels, no ladder, no habits, no public data (Maia, Lichess), no separate rapid and blitz profiles (the second engine has them). The jump from Best to Stockfish 1320 stays as it is. A random book move is chosen evenly, so the first moves are spread over the book (e4 is 7 to 8 of 100, where the real opponents played it in about 6 of 10); weighting them would need a count per position, which the profile does not keep.

## Human play v2

10aj gives pieces away more than its opponents, the queen most, and every move forgets the one before. The new engine counts each kind of mistake only over the turns it was possible, and a game carries its own habits. The search, the grades, the mistake kinds, the book moves, the thinking times, the search cache, Remake and the Stockfish levels are 10aj's.

### Levels

The last **100 analysed own games**, ranked by the opponent's accuracy, worst first: **Easy** ranks 1 to 60, **Mid** 21 to 80, **Best** 41 to 100. Fixed until Remake. With fewer than 100 analysed games the shipped default is used and the picker says how many there are. A 10aj profile is not one of the new engine's: press Remake once to make yours.

### A bot for each speed

Bullet, Blitz, Rapid and Classical each have a profile of their own, made from the newest 100 analysed own games of that speed; the minimum stays 100. "All speeds" is made from the newest 100 of any speed: the one profile there was before, kept word for word by the upgrade. The speed is the app's own (`Speed::of`: base plus 40 increments; under 3 minutes Bullet, under 10 Blitz, under 60 Rapid).

Who plays (`human2::speeds::who_plays`): the bot of the game's speed, else the closest one that is made, else All speeds, else the one that ships with the app.

| Game | Then, in this order |
| --- | --- |
| Bullet | Blitz, Rapid, Classical |
| Blitz | Rapid, Bullet, Classical |
| Rapid | Classical, Blitz, Bullet |
| Classical | Rapid, Blitz, Bullet |
| No clock | as the speed with the most own games |

A game keeps the bot it started with, also when one is made during it. A Rapid bot in a blitz game picks its moves like rapid opponents; only its thinking time is brought to the clock. The app says so before Start and never calls it a Blitz bot. The 10aj engine keeps its one profile.

### Mistake options

An option is a **kind × piece × stage**. The kinds are 10aj's, with Slip split into the better and the worse half of the ranking, and two kinds of their own: **Pawn takes it**.

- A weak move (not good or better) of a knight, bishop, rook or queen that lands on a square an enemy pawn attacks, on the board after the move, is **Pawn takes it, after a capture** when it takes something, else **Pawn takes it, quiet move**. It takes that kind instead of its 10aj kind, so it is in no other option. A pawn move, a king move and a good move never are one. It is counted like every kind and is not banned: the bot does it about as often as the opponents did when they could.
- Why: with an even pick inside an option, a bot gave pieces away mostly to pawns (in calm positions nearly every move that gives a piece away puts it where a pawn takes it); people see pawn-guarded squares and rarely walk onto them.

The piece is the one put at risk for Hung a piece, Greedy capture and Ignored a threat, else the piece moved (for the two Pawn takes it kinds, the piece moved). The stages are moves 1-10, 11-20 and 21 and later.

An option's chance is `made ÷ possible`, where `possible` counts only the turns that had at least one move of the option. It is shrunk toward its parent, `(made + 20 × parent) ÷ (possible + 20)`: the level's option leans on the same option over all three levels together (scaled by the level's mistakes against what those chances expect on its turns), that one on the kind with the piece, and that one on the kind.

### The roll (`human2::pick`)

1. One legal move: it is played. Book moves as in 10aj.
2. One roll over the options possible on this turn, their total capped at **95%**. A hit plays a random move of that option. **On move 1 no slip from the worse half is rolled** (it is where 1.g4 lives).
3. Otherwise a good-or-better move, weighted by **piece weight** (how often the level moved that piece among its good moves ÷ how often an even pick would, per stage) × **grade weight** (the same per grade) × the piece's tendency.

Every option's chance is multiplied by these, all of them counted per level:

- **Tendency** (per game, per piece): `h` starts at 0; after every move of the bot `h ← 0.6 × h`, plus 0.3 for the piece just moved. Good moves weigh `e^h`; so do that piece's Slip options.
- **Danger**: the number of different own pieces that could be lost this turn (to Hung a piece, Greedy capture, Ignored a threat or either Pawn takes it), grouped 0-1, 2, 3, 4 or more. A factor for each group.
- **Reversed Dota PRNG**: with N the moves since the bot's last mistake in this game, `1 − d(N−1)` for N ≤ K, `1 − d(2K−1−N)` for K < N < 2K, else 1; never below 0.05. No mistake yet: 1. Right after a mistake the next is as likely as ever, then the bot gets careful, then forgets.
- **Steadiness**: `e^(−κ(run − share))`, where `run` is the share of mistakes among the moves older than the last four (starting as six moves at the level's `share`).
- **Scale**: one number that holds the bot's share of weak moves at the opponents'.

The game's memory is rebuilt from its moves and a mark kept for each move of the bot (whether it was a rolled mistake); a move taken back takes its mark with it.

### The pickers

Easy, Mid and Best play **One pick + habits**, with its finishing part or without it: the Play menu (the **Bot** window) offers both, the choice is saved at once and remembered, and Settings has no switch. A stored `new`, `one-pick`, `one-pick-control` or `10aj` is read as `one-pick-habits-plain`, so who had chosen Unpredictable keeps Unpredictable. Someone who never chose gets `one-pick-habits`. **New** (the roll above), **One pick**, **One pick + control** and **10aj** stay in the code: saved games keep and show the one they were played with, `coach profile picks` plays them, and a game left in progress goes on with its own. A game keeps the one it started with; its header, its card under Engine games and its review name it ("Mid · Unpredictable"). A game that kept none shows nothing.

All the pickers use one function for every level (`human2::pick1`): a legal move's chance is `e^(weights · tags)` over the same summed over all legal moves, and the bot draws one move. Only the weights differ between levels. The only legal move and book moves are played as in New, on move 1 no slip from the worse half gets a chance, and a drawn move that is a mistake is marked as one.

- **One pick, 31 tags:** the move's grade (when good) or its mistake kind; the piece moved; takes back; takes the piece that just moved; captures; checks; leaves danger; same piece as the own last move; makes a new threat; captures when 3 pawns or more ahead; promotes to less than a queen; castles; a mistake after a mistake, in moves 11-20, from move 21.
- **One pick + control adds 9:** lands on a square the other side controls; keeps using a piece in the fight; brings a new piece in; squares the mover controls; squares the other side controls; space; saves a piece in danger; leaves another piece in danger; material with the obvious recapture.
- **The weights** are counted from each level's 60 games, from the opponents' moves the profile counts (not book, two or more legal moves): a conditional logit fitted by Newton steps with a lean of 0.1 towards "no effect". Remake fits them.
- **One pick + habits adds 3:** two drops tags (the move's own engine line leaves it 3 points of material or more down after two and after four halfmoves, and 5 or more) and the **habit score**: how usual the move is for players of one rating band, counted from 583,891 Lichess games (CC0, six bands, `crates/coach-core/data/habits/`), the best move of a turn 0 and the rest below it. The player's games decide how much it counts, like any tag. The band is the one whose habit score alone finds the player's opponents' moves best (chosen once per profile, kept in it; no rating is converted). The book move is drawn by `e^habit` among the position's book moves instead of evenly; the level's book chance and good-or-better check stay. With a profile made before this bot (format 3 or 4) it plays with the shipped weights and the shipped band together until Remake. No resigning. The bot's moves are drawn by habits of the band, not by Maia or any net.
- **Finishing, for One pick + habits:** when the side to move is 5 or more points of material ahead (pawn 1, knight and bishop 3, rook 5, queen 9), the habit score also adds 44 facts a player sees on the board (does the move mate or give stalemate, does it threaten mate, the squares and the area their king has left, does it let a pawn queen, does the piece only go back and forth), one set of weights for each amount the other side has left (no pieces, up to 5 points, more). The weights are fitted per band on Lichess games like the habit score's own (`human2::habits::finish`, `crates/coach-core/data/habits/finish.tsv`); no rule picks a move. On every other turn the score is unchanged, bit for bit. `one-pick-habits-plain` (Unpredictable) is the same bot without this part. Both play with one set of level weights, fitted without it, so Remake makes the weights it made before. What it changes is measured in [How the engine works](how-the-engine-works.html).
- **Port check:** the tags and the fit are a port of Python kept outside the repository. `coach profile pick-check --db <copy>` writes every tag of every legal move, the weights and a held-out score, and a script kept with that Python compares them (first 40 tags). Measured on the author's games: 48,951 moves, no tag differs; held out by halves, the move played is found 1 in 10.65 (One pick) and 1 in 9.86 (with control), 1 in 8.35 with habits (first choice 36.0%, against 33.3%); a second script holds the habits to the numbers of the study.

### Calibration

The tables are plain counts. κ, K, d, the danger factors and the scale come from replaying the level's own saved positions with fixed seeds (`human2::calibrate`), in `coach profile build` and in Remake: the danger factors in three rounds (the opponents' mistake rate in each group ÷ the bot's), then each κ of 0, 1, 2, 3, 4, 6 with each K of 2 to 4 and d of 0 to 0.24, keeping the pick closest to the opponents' game-to-game spread of the weak share and to their chance of a mistake 1, 2, 3, 4-5 and 6-9 moves after one. Each is one ratio or one pick from a short list.

### The profile file

`crates/coach-core/data/human2-profile.tsv` is the shipped default, format `profile2 5` (a new bot is written as format 6, in which every think has the base time and increment of its game; 3, 4 and 5 are still read): counts, shares, the five numbers of each level, the rating `band` of the habits and the weights of the three pickers (31, 40 and 43 a level). A saved profile of format 4 (before One pick + habits) or 3 (before the pickers) is still read: New plays from it as before, the pickers use the shipped weights until Remake (One pick + habits the shipped weights and band together), and the Play menu says so. A saved profile of format 2 (before the Pawn takes it kinds) is not read: Play offers a Remake and uses the shipped default until then. No names, game ids or positions. Table: `human2_profiles` (SQLite 0017), one row for each user and speed (SQLite 0026).

### Checks (`coach profile check`, and `coach oracle --db <copy>`, "Human levels v2")

Each level replays its own opponents' positions with 20 seeds. Every row compares the opponents with the bot; Easy and Best must pass, Mid is reported.

- Each piece from pawn to queen given away 0.5-1.5× as often; each piece's share of the moves within 4 points; hung pieces at most 1.3×.
- Pieces put where a pawn takes them, per 100 moves, **quiet move** and **after a capture**, each 0.5-1.5× the opponents'.
- Same piece on the next move within 3 points; a weak move after a weak move and after a good one within 4; weak moves by pieces in danger within 10; the best move among good moves within 5; a weak move 1, 2, 3, 4-5 and 6-9 moves after a mistake within 5.
- 1.g4 never in 3,000 seeded starts; Easy errs more than Best; no two of the 10 whole self-play games of a level the same.

**Spread between games is reported, not gated** (the author's decision, 2026-12-03). A fixed bar cannot judge it: the opponents' own real games, drawn 10 at a time, pass all seven spread rows only 0-1% of the time. Instead 40 self-play games a level are each paired with a real game of the level by their seed, stopped once the side of the opponent's colour has made as many rolled moves as that opponent did, and read on that side alone. Each row (weak moves and each piece's share, standard deviation between games) prints the opponents', the bot's, the ratio, and the range the ratio of two sets drawn (with replacement, 40 and 60 games, 2,000 times) from the real games falls in 95% of the time: **inside** or **OUT**. A perfect copy keeps all 14 gated rows inside only about half the time, so one OUT row says little by itself.

### Commands

`coach profile build|show|check|play --engine new|10aj` (new by default; `--speed rapid` for the bot of one speed, else All speeds), `coach profile speeds --db <copy>` (who plays each clock, how long it thinks, and how often each level of each picker errs), `coach profile pick-check --db <copy>` (the pickers' port check), `coach profile play --selfplay --tier easy --seed 1` for one whole game of a level against itself, and `coach oracle --db <copy>`, section "Human levels v2".

### Twin games (`coach profile twin --db <copy>`)

A report, not a gate, and no part of the app. The same engine is built twice from the last 100 analysed games: from the opponents' moves (the levels) and from the player's own (`human::Whose`). Each level's two bots play each other, one game for each real game it is paired with (the player's colour in it, a seed of its own), to mate, stalemate, a draw rule or 300 plies. Every move of those games and of both sides of the real ones is judged by the same search, and the report sets them side by side with the range two sets drawn from the real games give 95% of the time. Nothing is saved to the profile tables. `--search-only` searches the player's own positions and stops. The rows and how each is measured are in the report itself and in `coach-core/src/human2/twin/`.

### What it does not do

No resigning: the bot plays every game out. Nothing is tuned for Mid. No neural network and no public data. The Stockfish side of the check games against Stockfish 1320 is not seeded, so those games are not the same twice.

### The pickers tested (`coach profile picks`)

A report, never a gate. `judge --set <folder>` judges a set of outside games (`games.tsv`: id, sides studied, ratings, SAN) into the twin report's files. A set's White bot counts White's moves of every game that studies White, its Black bot Black's: one level each. `his` builds a bot of the player's own moves and one of the opponents' from the player's newest 100 analysed games of one time control (`--clock 1800+0`) and plays twin games per level; `set` plays a set's White bot against its Black bot, paired with the set's real games; `match --first <bot> --second <bot>` (`opp:<level>`, `his:<level>`, `set:<folder>`) splits the colours half and half; `matches` plays the seven credibility matches; `report` writes `docs/evidence/step-10as-two-picks.md` from the saved result files and searches. Every game command takes `--picker new|one-pick|one-pick-control`, needs `--db` (a copy) and is not played again when its result file is there. Both bots use the picker; games run to mate, stalemate, a draw rule or 300 plies, with a seed each.
