# Playing the engine

The player plays a whole game against the engine from the normal start or from any position in a review,
as White, Black or at random, at Easy, Mid, Best or one of Stockfish's eight levels (`docs/levels.md`). The game is kept after
every move, so closing the app and opening it again shows it where it was. At the end it is saved
or thrown away. A saved game is an **engine game**: its own kind (`docs/games.md`), reviewed like
any other game, and never in the numbers about the player. How much help there is, is the assist level;
the clock and the book replies have their own sections below.

## The loop

`coach-core/src/play.rs` is pure. `LiveGame` holds the start position, the moves (UCI), the player's colour,
the level, the mode and whether the game was resigned; it replays them to know the position.

- `apply(uci)` refuses an illegal move and any move after the end (`PlayError`).
- `end()` finds mate, stalemate, a dead position (shakmaty), the same position three times (board,
  side to move, castling rights and en passant: `Fen::position_key`), 100 half-moves without a
  capture or pawn move (the FEN's clock) and resignation. No draw offers; Undo is a helper (below).
- `result()`, `pgn(date)` and `to_stored(...)`: the PGN names "You" and "Coach Mid" (or "Coach Stockfish 1320"; "Coach Level 3 (old)" for a game at a level that is gone), writes
  `SetUp`/`FEN` when the game did not start from the normal position, `TimeControl "-"`, the result
  and the ending. The stored plies are built from the moves, not read back from the PGN (the PGN
  reader skips games under a few moves, and a game that ends in resignation after two moves is a game).

The reply: Easy, Mid and Best search every legal move and roll on the player's profile, with `human2::play` or `levels::play_move_after` (the older bot) according to the bot the game started with; Stockfish's levels take its best move at their Elo limit (`play_move_after`). The reply uses the shared pool; while it
thinks the analysis queue holds back (`QueueHandle.thinking`, a flag of its own: the queue is never
"paused by you").

Repetition: once a position of the live game has been on the board twice, the engine's
move, the hint, the coaching card, the eval bar and a drill's searches are told every move
(`coach-core/src/history.rs`), so they see a draw coming; a third occurrence ends the game, as
before. Show threats hands the turn over, so it searches the position alone.

## The desktop (`coach-desktop/src/play.rs`)

One live game in `AppState`, loaded from the store on first use and saved after every change
(`Store::save_live_game`). Commands: `play_state`, `play_suggestion`, `play_new`, `play_move` (the player's
move, then the engine's reply in the same answer), `play_engine_move` (ask again after a failure),
`play_resign`, `play_save`, `play_discard`.

- One game at a time: `play_new` while one exists is refused with `game_in_progress`.
- If the engine cannot answer (its program is missing or died) the player's move is kept and the state's
  `problem` says so; the screen offers Try again.
- Discard deletes only the live game, never a saved one. Save is allowed only after the end.
- `play_save` makes the game an engine game (origin and source `engine`, the extras in
  `engine_games`, with the assist level), clears the live game and wakes the queue.
- Random picks with the seeded generator (`levels::SplitMix64`, seeded from the clock).

## The screen (`/play`, `Play.tsx`)

A New game panel (the normal start, or the position Play from here was pressed on;
White, Black or Random; a level picker with one line under each level, the suggested level marked, and the Remake button; beside it the **Bot** window: two cards, Natural (One pick + habits, the default) or Unpredictable (the same without its finishing part), each with the rating it suits, saved at once, and under them a row for each speed's bot: a green or red square, how far it is, who plays instead, and Make it or Make again; the sentence under the clock says which bot plays it), the board (drag a piece),
the engine's last move as an arrow, the move list, Resign. At the end a result line with Save and
Discard; after Save a link to review the game. Three wins in a row at one level say which level is
next. In the review, "Play from here" (key P) starts at the position on the board, on the player's side.
Games has a third view, Engine games (`?view=engine`).

## Play from here, and games played from a game

**What is held decides what Play from here does.** There is one live game. A held endgame drill is
cleared without asking. A held game always asks first ("You have a game in progress: Level 5, move
14"): **Go back to it** or **Discard it and play from here**. A finished game that was never saved
asks **Save it** or **Discard it**, and then the New game panel shows the clicked position. On a
position where the game is already over, nothing starts and Review says why (`play::over_note`).
A clock keeps running behind the box, so both buttons read the game again first: one that has run
out is offered to be saved. Play from here stays on Review only.

**The link.** A game started from the clicked position is stored with `from_game` and `from_ply`
(`engine_games`, SQLite 0023). Picking the normal start or a book line drops it.
Deleting the source game keeps the games played from it (`ON DELETE SET NULL`). The source's review
then has a **Played from this game** tab (move, side, level, result, date, in move order) and a ▸
on the move each one started after; the child's review says "Played from move N of <game, date>",
and its card in Games says "from <game>, move N". "Move N" is the number of the move on the card at
the click, so a game started from the position after 2...Qxd5 says move 2.

**Download PGN** (Review, Game menu) writes the plain game, without side lines, to
`<Downloads>/<white>-vs-<black>-<date>-<id>.pgn` and never overwrites (`-2`, `-3`). The screen says
where it went. A game from a position carries `SetUp` and `FEN`.

## Stepping back is not Undo

The player can look at any earlier position of the live game (click a move, or Left, Right, Home, End).
That view is read only: nothing is removed and the game stays where it is. A move the engine makes
meanwhile does not move the view; the list marks it. End, or the last move, returns.
Undo, which takes a move back, is a helper (below). A game without help has no stepping back. `PlayMove.fen_after` carries the position after each move for the view.

## Assist levels

The level is chosen in the New game panel (Full the first time, then the one used last, kept in
settings) and is fixed at the player's first move: before it the level can be changed on the Play screen, after it
nothing adds a helper (`level_fixed`). During the game the player can hide the eval bar or the card.
The board's own marks (frame, dots, last move) are not helpers.

| Level | Eval bar | Card | Show threats | Hint | Move map and Explore | Undo | Square control |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Full | yes | yes | yes | yes | yes | yes | yes |
| Coach | - | yes | yes | - | - | yes | yes |
| Light | - | yes | - | - | - | - | - |
| None | - | - | - | - | - | - | - |
| Custom | if ticked | if ticked | if ticked | if ticked | if ticked | if ticked | if ticked |

In None the dots start off (the Show legal moves switch on the Play screen turns them on for that
game) and there is no looking back: the moves cannot be clicked or stepped through until the end.

**What each level shows.** The Play screen shows only the helpers the level has; nothing
is greyed out. A None game's help box holds Show legal moves alone, Undo is not shown, and the
engine's last move is its tint only, with no arrow. Custom shows what was ticked. Switches (Show
threats, Move map, Square control) are filled and say "on" or "off"; Hint and Explore sit in their own
row. A line under the board names each mark drawn right now ("Lavender dot: the book move · Blue
dot: where the clicked piece can go"), and is empty when nothing is drawn. Play's move map draws no
dots until a piece is clicked ("Click a piece to see its moves graded"); the review's map is
unchanged.

- **The eval bar and the card** (`play_card`): the score of the position (one search at the move map
  depth) and the grade and words of the player's last move, from the move map of the position before it.
- **Show threats** (`play_threats`): the engine looks at the position
  twice at the move map depth, as it is and with the other side to move (no en passant,
  `assist::threat_position`). The other side's best move is drawn only when it is a threat
  (`assist::judge_threat`): it mates; or it wins material at once by the exchange rule; or having the
  move is worth 10 or more win points to that side, unless the move only carries a piece the player can take
  right now out of danger (a quiet move that gives no check: a queen running away is not a threat).
  Such an escape is drawn after all when it has a **follow-up**: one more search at the
  same depth, of the position after it with the other side to move again; if that best move mates
  or wins material by the exchange rule (a knight that flees into a fork), the arrow is drawn
  (`assist::Threat::Escape`, `judge_follow_up`). The third search runs only for an escape.
  Otherwise the screen says "No threat right now." Not offered while the player is in check. Known limit: a
  win the other side keeps whether or not it moves first, and that takes nothing at once, is not
  called a threat (`docs/how-the-numbers-work.md`).
- **Hint** (`play_hint`): the first click on a position names the piece, the second the square too.
  It counts once a position.
- **Undo** (`play_undo`, Ctrl+Z): the player's last move and the reply; while the engine still thinks, the
  search is stopped and only the player's move goes. A finished game is not reopened (`game_over`).
- **Square control** (key C): who covers each square, what can be taken and the moves
  that stop it (`docs/square-control.md`).
- Hints and undos are counted, shown in the game header and saved with the game
  (`engine_games.hints`, `undos`; `helpers` holds a Custom game's ticks).

### The lock

Two guards, both in the backend method (not only the Tauri command), both asking the live game
(`LiveGame::allows`), and both lifted when the game ends (mate, draw, resignation, time).

- **The live game's own helpers** (`AppState::allow_helper`): while the game is live and not over, a
  helper its level leaves out is refused with `helper_off`.
- **The helpers that look at a position** (`AppState::allow_helper_at`): refused only
  when the position asked about **is the live game's current position** (the first four FEN fields:
  pieces, side to move, castling, en passant; never the move counters) and the level leaves the
  helper out. Reviews of other games, puzzles, and Explore windows opened from them keep working,
  even with a None game paused or left alone; an Explore line or a review that reaches the live
  position is refused there, so the lock cannot be dodged. The words: "This is the position of
  your game in progress in Play (level None)."

| Command | Guard | Needs |
| --- | --- | --- |
| `move_map` | the position asked | map |
| `open_explore` | the position it opens on | map |
| `square_control` | the position asked | Square control |
| `play_threats` | the live game | threats |
| `play_hint` | the live game | hint |
| `play_undo` | the live game | undo |
| `play_card` | the live game | card or eval bar |

`play_state` and `play_move` leave `eval` and `card` empty when the level lacks them. Because the
engine reply no longer holds the game's lock, Undo and Resign stop a reply in progress
(`reply_turn`); a reply that comes late is dropped.

The Games filter reads each engine game's level: the words `full assist`, `coach assist`,
`light assist`, `no assist`, `custom assist`, and the Assist group of the panel in Engine games.

## The clock

Time controls: 10 min, 30 min and Unlimited in the New game panel; More lists 1+0, 1+1, 2+1, 3+0,
3+2, 5+0, 5+3, 10+0, 10+5, 15+10, 30+0, 30+20, 60+0, 90+30 and a custom one (1 to 180 minutes, 0 to
60 seconds a move). The first game offers 30 min; after that the last one used (settings
`last_clock`).

- The backend owns the clock (`coach-core/src/clock.rs`, pure; `LiveGame::play`, `tick`, `pause`,
  `resume`). The desktop gives it milliseconds from a monotonic `Instant`; the screen only counts
  down from the last state and asks `play_state` when a display reaches zero.
- The clock runs from Start. The mover's time comes off before the move; the increment follows it.
  The engine is charged its thinking; its reply is shown no sooner than 0.5 s, and the player's time starts
  when it is shown.
- **Flag.** The side out of time loses (`End::Time`, "Time"), but it is a draw when the other side
  cannot mate by any series of legal moves (shakmaty's `has_insufficient_material`): a lone king,
  and a king with one minor piece when nothing of the loser's could block it in. The cases it
  misses: positions that are drawn for another reason (a blocked fortress, a wrong bishop with a
  rook pawn) count as a win for the side with time, since a legal mating sequence exists or the rule
  does not search for one.
- **Pause** stops both clocks and a reply being worked out; in a None game the board and the moves
  are hidden while paused. Closing the main window pauses, and a running clock is saved every
  5 s (`save_clocks`), so closing it any other way or a crash loses at most those seconds; a game
  read back after a restart is paused until Resume. Pauses are not in the clocks.
- **Undo** keeps the times that ran and takes back the increments of the undone moves, so saved
  clocks never rise without an increment.
- A saved game's PGN has `TimeControl "600+5"` (or `"-"`) and `[%clk h:mm:ss]` after every move;
  the review card shows the time left, and `coach report <game>` prints a clocks table.

Reply times. Easy, Mid and Best search every legal move to depth 12 under a 2,000,000
node cap (median 0.9 s, about 4 s at worst), and then wait for their think (`docs/levels.md`): the
move shows at the later of the two, the bot's clock pays until it shows, and a think is at most a
tenth of what is left on that clock. While the bot thinks, the player's move is on the board and in the
list (the screen asks for the game after 0.4 s), Undo, Pause and Resign work, and a Pause drops the
reply, which is asked for again at Resume. A game in which the bot opens is shown first; the screen
then asks for its move (`play_engine_move`), so Start game never waits for a think. Stockfish's
levels answer at once as before.

## Book practice

"Practise an opening" in the New game panel: search the book's lines by name (`openings.tsv`, over
3,800 lines) or take one of the player's five most played families with each colour. The game starts from
move 1. `coach-core/src/book.rs` (pure) decides the engine's reply:

1. while the game follows the chosen line, the line's next move;
2. else a book move (a legal move that reaches a position the book names, or the line's next),
   weighted by how often opponents played it from that position in the player's own games
   (counted once per run of the app);
3. when none of them was ever met, weighted by how many book lines pass through the position after
   it (a stand-in for main lines).

With no book move left, the level takes over. **Book help** is a helper (Full, Coach, or ticked in
Custom): one lavender dot on the chosen line's next move while the game follows the line (off the line no dot), "Book moves: ..." naming every book move, the line and the deepest name
reached, and "You left the book here: book moves were ..." when the player does. Light and None show
nothing while playing. The saved game keeps the line's name (`engine_games.book_line`, SQLite 0011)
and its moves (`engine_games.book_moves`, SQLite 0013), and its review
says "Practised ... Left the book at move N; book moves were ..." for every level.

**A line is picked by its id.** Names repeat: 308 names of `openings.tsv` are shared by
996 lines ("Caro-Kann Defense" names seven, from B10 1. e4 c6 to B15 ... 3. Nc3 dxe4). A line's id
is its moves in UCI joined by spaces ("e2e4 c7c6 d2d4"), unique in the book. `book_lines` returns
`{id, eco, name, moves}` (moves in SAN, shown under each name), `PlayStart.book_line` takes the id,
and the player's own openings offer the first line of their name. An older saved game has a name
only and reads as the first line of that name (`book::line_saved`).

A limit of the dataset: only positions the book names count as book, so a line whose second move
has no name of its own (1. c3 e5, for one) runs out early and the level takes over.

## Endgame drills

Below the New game panel: the endgames of the player's analysed games, spoiled first, with the due count.
Playing one is a live game against full-strength Stockfish that is never saved as a game. Rules and
dates: `docs/endgames.md`.

## Opening drills

A drill is one habit of the player, from their own games only (never study or engine games).
The player's first Inaccuracy-or-worse move of a game is the *slip*. When the same slip is made
at the same place (the same family, colour and moves before it) in 2 or more games, it is a *slip mark*
and gives one drill: "After 1.e4 d5 2.exd5 Qxd5 3.Nc3 you often play 3...Qa5."

The run is its own screen (`/drill/<id>`) on the ordinary board, judged from the line alone, with no
engine and no saved game. The app plays the other side's replies; the player plays the own side from memory
with no help. Before the question a wrong move shows the usual move and counts as a wrong move; at the
question only the drill's better move counts (the usual slip is named as the slip), then two more own
moves in the better line. A wrong move shows the right one (an arrow) and the player plays it; "Show me
the move" counts as a wrong move; the third wrong move ends the run. Answers: `docs/grades.md`.

The better move is the first book move at that position that is not the slip (in the order of "Book
practice"), and where the stored engine move of those games is one of the book moves, that one; with no other book
move, the stored engine move (the most played `best_uci` in those games, ties to the deeper search).
The follow-up (up to 4 plies after it) is the stored line when the better move is the stored one, else
the book's main moves; shorter when the data runs out.

Where it shows: **Lines due** on the Puzzles hub and the Openings list (a line due today with a
Drill this line button; "No line is due" when the lines come back later; no section without lines);
on the opening tree a node that is a slip mark has a "Slip 3 of 5" tag and a Drill this line button,
and the book node after which most of the player's games go out of the book has a "Leaves the book" tag.
`coach openings --drills --db <copy>` lists the drills.

## Training screens

Puzzles, Practice, the opening drill, the variants and the endgame drill use the game screen's
`--board-size`: the board is as large as a game's, the heading is above it, the task and the buttons
beside it (below on a phone). The opponent's last move is tinted on each of these boards, in every
look. **Show the goal** (own puzzles and practice) is hidden until pressed and is never a hint:
"Mate in N" for a mating line; else from Lichess's tags or the stored engine score from the solver's
side, more than +6.00 "Win decisively", more than +2.00 "Get a clear advantage", else "Hold the
balance" (`coach-core/src/goal.rs`).

## Not built

Drills of other people's lines, a repertoire builder, popularity data from outside, raising the level during a game,
limits such as three undos a game, draw offers, several live games.
