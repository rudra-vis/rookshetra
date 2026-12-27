# Game details

Every game stores a few facts about itself, so cards, file import and search can build on them
without re-reading PGN text. All of them are read from the stored PGN by pure functions in
`coach-core/src/details.rs`; nothing is downloaded again.

## How it ended (`Termination`)

Twelve kinds: checkmate, resignation, time, abandoned, stalemate, repetition, insufficient
material, 50-move rule, timeout vs insufficient material, agreement, draw, unknown.

- **Chess.com** writes words in `[Termination "..."]`: `<name> won by resignation`, `won by
  checkmate`, `won on time`, `won - game abandoned`, `Game drawn by stalemate` (also repetition,
  agreement, insufficient material, timeout vs insufficient material, the 50-move rule). Only the
  wording is matched, never the player name (a renamed player still reads right).
- **Lichess** writes one short word: `Time forfeit` is time, `Abandoned` is abandoned, and
  `Normal` says nothing more. For `Normal` the kind comes from the result and the last position
  (via shakmaty): checkmate, stalemate, insufficient material, else resignation for a decisive
  game. A drawn game that none of these explains is `Draw`; we do not guess repetition or the
  50-move rule. A game with no result is `Unknown`.
- A **file** game tries both styles, then the position.
- Kinds not seen in the real data (282 Chess.com games): timeout vs insufficient material and the
  50-move rule on Chess.com (their wording is our guess, no real game had it),
  and every Lichess kind except `Normal` (the recorded fixtures have only `Normal`).

## Speed (`Speed`)

Our own rule for both sites: estimated time = base + 40 x increment seconds. Under 3 minutes is
Bullet, under 10 minutes Blitz, under 60 minutes Rapid, otherwise Classical. Correspondence is
Daily; no time control is Unknown. So 1800+0 is "Rapid · 30 min" and 600+0 is "Rapid · 10 min",
as Chess.com shows them. Lichess calls 30+0 Classical; we do not follow that. The minutes shown
are the base time, rounded up.

## Opening family

The opening name comes from our own book (`openings::detect`), so both sites get the same names;
the site's own `[Opening ...]` tag is the fallback when the book knows nothing. The family is
the part of the name before the first colon: "Sicilian Defense: Najdorf Variation" is "Sicilian
Defense"; a name with no colon is its own family.

## Ratings

`white_elo` and `black_elo` are stored next to `my_rating`.

## Whose game: origin (the hard rule)

`games.origin` is `own` (the default), `study` or `engine`. **Mixing is never the default.** Every store
query that feeds a number about the user filters `origin = 'own'`:

| Store method | Used for |
| --- | --- |
| `games`, `latest_games`, `game_ids` | the games list, Progress, Openings, accuracy history, rating trend, puzzle generation, the report |
| `games_to_analyse`, `analysis_counts` | the analysis queue and its counts |
| `puzzles` | the Train screen and puzzle counts |
| `due_reviews` | Due today |

`game(user, id)`, `ply_evals`, `move_map` and `review` look at one game by id and do not filter,
so a study game still opens. A Store contract test checks that a store with 5 own games plus 1
study game (with evals, a puzzle and a due review) answers every one of these exactly like a
store with the 5 own games.

## Study games

A study game is any game from a PGN file the user opens (a master game, a friend's, an old one of
theirs). It is stored with `source = 'file'` and `origin = 'study'`, so everything in the table
above ignores it. **No mixing is built, and none is the default.**

- **The id.** `source_game_id` is the first 16 hex characters of a SHA-256 of the game's White, Black
  and Date tags and its movetext (whitespace collapsed to single spaces, so line wrapping does not
  change it). The same game imported twice is recognised by `save_game` (`is_new = false`) and
  adds nothing. Code: `coach_core::study::source_id`.
- **One file, many games.** `study::split_games` starts a game at a tag line that follows movetext.
  Each game is parsed on its own, so a game that cannot be read (illegal move, too short, a
  variant) is reported by its number and the others are still saved. A file of more than 2,000
  games or 5 MB is refused whole (`ImportError::TooMany`, `TooLarge`), and an empty file says so.
  The report reads like "12 added, 3 already there, 1 could not be read (game 7: ...)".
- **Missing tags.** No Elo, clock or TimeControl is fine (speed is Unknown, ratings are empty).
  `played_at` is the game's `UTCDate` and `UTCTime` when it has them, else the `Date` tag as far as
  it is known (`1930.07.??` is 1 July 1930, `1930.??.??` is 1 January 1930), else the import time.
  The card shows the date only as precisely as the file gave it (`GameCard.date_precision`: day,
  month, year or unknown), read from the stored PGN's `[Date]` tag (`GameCardData.pgn_date`).
- **Your side.** `my_color` is empty. Both sides are graded and marked and both accuracies are
  stored; `GameSummary.study` is true so the review shows a side switch instead of "your".
- **Where it is read.** `Store::study_cards` (a page of cards and the total) and
  `Store::study_to_analyse`. Neither is used by any number about the user. `games_to_analyse`
  stays own-only; `run_queue` takes a study game only when no own game is left to claim, so study
  games are analysed after every own game. `QueueStatus.study_waiting` counts them apart and
  they are not part of `done` or `total`.
- **Tests of the rule.** The Store contract has `study_import_never_counts_in_numbers_about_the_user`:
  files are imported through `study::import_pgn` into a store that already has own games, and every
  answer about the user (games, ids, queue, counts, cards, puzzles, due reviews) equals the same
  store without the import. Four flawed stores in `contracts_bite.rs` check that the study queries
  themselves bite (other users' games, own games among study cards, a total that is the page size,
  own games in the study queue).

## The backfill

Games saved by an older version have no details. `SqliteStore::open` runs
`details::backfill_details` after the migrations: it reads games whose `termination` is NULL,
fills them from the stored PGN and saves each batch of 200 before reading the next. It is
idempotent (a second run finds nothing) and resumable (a run that stops continues where it
stopped). The origin is never changed by it.

## The SQLite table rebuild

SQLite cannot change a CHECK, so migration 0005 rebuilds `games` (new table, copy, drop,
rename). `plies`, `ply_evals` and `puzzles` reference `games (id)` with `ON DELETE CASCADE`, so
foreign keys must be off while it runs. sqlx 0.8.6 runs every SQLite migration in a transaction
(it ignores `-- no-transaction`) and the pragma does nothing inside one, so `SqliteStore` sets
`PRAGMA foreign_keys = OFF` on the connection before sqlx starts, turns it on again afterwards,
and runs `PRAGMA foreign_key_check`: a database with a broken reference does not open.

## Card stats (`game_stats`)

What a game card shows about the numbers is stored, not worked out for every page. One row per
game in `game_stats` (SQLite migration 0006): each side's accuracy (`REAL`, NULL for
a side with no graded move), ten grade counts per side as comma text in `Grade::ALL` order
(`rows::counts_text`), and the `rules_version` that made them.

- **One source of truth.** `cards::GameStats::of_graded` turns the graded moves into the row. The
  analysis calls it in `label_game` (the same `grade_game_with` call the review uses), the
  backfill calls `cards::stats_of`, and a test (`s10g_1_a_card_and_its_review_show_the_same_accuracy_and_mistakes`)
  checks a card against `GameReview::build`. With the default thresholds a card and its review
  cannot differ. The numbers are stored, so a change of the label thresholds in the settings
  shows on a card only after the game is analysed again; the review always uses the current ones.
- **Rules version.** `cards::RULES_VERSION` is bumped whenever grading or accuracy changes
  meaning. Rows under another version are stale: `game_cards` does not show them and
  `games_needing_stats(rules_version, limit)` lists them again. `SqliteStore::open`
  runs `cards::backfill_stats` after the migrations (fully analysed games only;
  idempotent and resumable like the details backfill; a game it cannot grade, for example one
  without a full set of evals, is skipped and does not hold up the games behind it). The backfill
  grades with the default thresholds; a game analysed in the app is graded with the thresholds of
  that run.
- **The page query.** `Store::game_cards(user, page)` is one query: the user's own games, newest
  id first (the order of the old list), the last ply (position before it and the move) from a
  join, the stats from a join, and the ply count. No PGN and no other plies are read, so a page of
  50 cards took 3.7 ms cold and 2.7 ms warm on a copy of the real database with 282 games.
- **Mistake count** on a card = Inaccuracy + Mistake + Miss + Blunder grades of the user's side
  (`cards::mistake_count`). It is the grade count, so a labelled move that shows as Book is not in
  it (the review's summary panel counts the same way).
- **Failed** is not stored: the card says Failed for a game that failed in this run (the desktop
  queue knows; the store does not).
- **Link to the site.** `GameCardData::site_url`: `https://lichess.org/<id>` or
  `https://www.chess.com/game/<live|daily>/<id>`, built only when the stored id is letters and
  digits. `coach_api::is_game_link` is the check the desktop makes again before opening it.

## Games against the engine

A game the player plays against the engine in the app is stored with `source = 'engine'` and
`origin = 'engine'` (SQLite migration 0008 rebuilds `games` the way 0005 did, to widen the two
CHECKs). It is kept apart exactly like a study game: every
question about *the player* (Progress, Openings, accuracy and rating history, puzzles, Due today, the
queue's counts, My games) filters `origin = 'own'`, and a test saves engine games into a store
and shows that every such answer is unchanged (`kept_apart_games_never_count_in_numbers_about_the_user`
runs for `Study` and for `Engine`). Puzzles are never made from engine games.

Two new tables hold what only engine games have, so `games` gets no more columns:
`engine_games` (`game_id`, `level`, `mode`: the assist level,
`start_fen`, `ended_by`, `helpers`, `hints`, `undos`, cascade on delete) and
`live_game` (the one game in progress per user, the state as JSON). `Origin::from_text` used to turn
unknown text into `Own`, which would have counted an `engine` row read by older code as the player's own
game; it now returns `None` for text it does not know and the stores turn that into an error.

Engine games are analysed after every own and study game (`Store::engine_to_analyse`), and find
their own view in Games (`view=engine`, the words "engine games", "vs engine", "engine").

## Unlimited

A game whose PGN says `TimeControl "-"` had no clock: its speed is **Unlimited** (the card, the
filter panel and the word `unlimited`). A game with no `TimeControl` tag stays Unknown. SQLite
migration 0010 moved stored `"-"` games from Unknown to Unlimited; only the label changes.

## Where an engine game came from, and its PGN

`engine_games.from_game` and `from_ply` (both empty for a game from the normal start or a book line;
SQLite 0023) name the game and the position it was started from. `from_game` is set
to NULL when the source is deleted. `Store::engine_games_from` lists a game's children in move
order (`from_ply`, then id). The PGN written by Download PGN is the stored `games.pgn` of that game,
unchanged.
