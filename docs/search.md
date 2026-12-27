# Search words

Type plain words; each one becomes a filter on your games. Words the search does not understand
are shown back to you, never dropped, so a typo never silently widens a search.

```
coach games --db <copy> --search "lost black sicilian last month"
```

## The rule

- Words of the **same kind** are OR: `blitz rapid` = either speed.
- Words of **different kinds** are AND: `lost blitz` = lost and blitz.
- No words = all your games. Case does not matter.
- The view is **my games** unless you write `study` (or `study games`); `my games` says it
  outright. A search in my games never returns a study game, and the other way round.

## Every word, with an example

| Kind | Words | Example | Notes |
| --- | --- | --- | --- |
| result | `won` `lost` `drawn` (or `draw`) | `lost` | Your side's result. Games with no known side are never won or lost. |
| result (study) | `white won` `black won` `draw` | `study white won` | Only in a study search: no side is yours there. In my games `white won` is two words: you were White, and you won. |
| colour | `white` `black` | `lost black` | The side you played. |
| opening family | a family name, or its first words | `sicilian`, `caro-kann`, `queen's gambit` | Read against the families of the opening book. Any letter case; a curly apostrophe is fine. |
| speed | `bullet` `blitz` `rapid` `classical` `daily` `unlimited` | `rapid sicilian` | `unlimited`: no clock. |
| opponent | `vs <name>` | `vs magnus` | One word; part of the name is enough. In a study game it matches either player. `vs` alone, or `vs lost`, is not understood. |
| length | `under N moves` `over N moves` | `over 40 moves` | Full moves (40 moves = 80 plies). |
| accuracy | `accuracy below N` `accuracy above N` | `accuracy below 70` | Your accuracy (study games: either side's). Games not analysed yet have none and never match. N is 0 to 100; a `%` is fine. |
| how it ended | `resigned` `on time` `checkmate` `stalemate` `abandoned` | `on time` | |
| date | `today` `this week` `this year` `last month` `since YYYY-MM-DD` `in <month>` | `since 2026-10-01` | The week starts on Monday. `last month` is the previous calendar month. `in october` is the most recent October that has started. `since` runs to the end of today. All in your time zone. |

### For the opening tree

| Kind | Words | Example | Notes |
| --- | --- | --- | --- |
| starts with | `starts with <moves>` | `starts with e4 e5 Nf3`, `starts with 1.e4 e5 2.Nf3` | The game's first moves, in order, up to 20 plies. Move numbers are optional, check marks are ignored, `0-0` is castling. Chip: "Starts with 1.e4 e5 2.Nf3". Used by the links of the opening tree. |
| exact opening | `opening <family name>` | `opening queen's gambit` | The whole family name and nothing longer: `opening queen's gambit` leaves out Queen's Gambit Declined, while plain `queen's gambit` is a prefix and finds both. Chip: "opening: queen's gambit only". The name must be a family of the opening book. |

### For the filter panel

| Kind | Words | Example | Notes |
| --- | --- | --- | --- |
| your rating | `rating above N` `rating below N` `rating between A and B` | `rating between 100 and 300` | The side you played; above and below leave N out, between includes both ends. A game with no side or no rating never matches. |
| rival rating | `rival above N` `rival below N` `rival between A and B` | `rival below 300` | The other side's rating. |
| analysed | `analysed` (or `analyzed`), `not analysed` | `not analysed` | Same as the Analysed tag on a card. |
| has a | `has blunder` `has miss` `has missed mate` `has brilliant` `has missed fork` `has missed pin` `has missed free piece` `has missed back-rank mate` | `has miss` | Your side has such a move (study: either side). "Missed mate" is a Miss made by the missed-mate rule. The four "missed" themes are a Mistake, Miss or Blunder whose better line held a fork, a pin, a piece to take for free (hanging piece) or a back-rank mate (rules in how-the-numbers-work.md). Read from the game's saved numbers, so only analysed games match. |
| accuracy range | `accuracy between A and B` | `accuracy between 20 and 60` | Both ends included. |
| length range | `between A and B moves` | `between 20 and 40 moves` | Full moves, both ends included. |
| date | `last 7 days` `last 30 days` `between YYYY-MM-DD and YYYY-MM-DD` | `last 7 days` | Today counts as a day; the last day of `between` is included. |

Ranges are single words of their kind, because two words of one kind are OR (`accuracy above 20
accuracy below 60` is "above 20 or below 60"). Use `between` for a range.

### Assist levels

| Kind | Words | Example | Notes |
| --- | --- | --- | --- |
| assist | `full assist` `coach assist` `light assist` `no assist` `custom assist` | `engine games no assist` | The level a game against the engine was played at. Only engine games match; the panel shows the Assist group in Engine games. |

### Stars

| Kind | Words | Example | Notes |
| --- | --- | --- | --- |
| starred | `starred`, `not starred` | `starred lost` | A game gets its star under its card on Games, or in the three-dot menu of its review. Own games, study games and games against the engine can have one. |

The **Starred** button next to the search writes the same word (`starWord.ts`); the number on it is how
many games a press would show with the other words on. Taking a star off changes the count at once,
but the card stays in the list until the list is read again, so a wrong press can be taken back.

## The filter panel

Games has a panel on the left (a drawer behind a Filters button under 1100 px). It is a second way
into the same words: ticking a box changes the text of the search bar, and typing ticks the boxes.
There is one filter model; the panel never filters by itself.

- **Counts.** For each value, the number of games that pass the filters of the OTHER groups and
  this value (standard facet counting: a group never filters itself). A value with 0 games is shown
  grey, never hidden. Opening families: the top 10 by count and "More". `search::facets` makes the
  numbers in Rust from every game of the view (one read of the cards, no PGN); `Store::search_facets`
  is a provided method, so no store has its own counting. The store contract checks, for every value
  of every group, that its count equals the total `search_games` gives when you tick it.
- **Words.** Every value has canonical words (`Filter::word`) that parse back to the same filter; a
  test checks it for every value the panel offers. The panel rebuilds the search text from the
  applied filters' words plus the words that were not understood.
- **Groups.** Result, You played, Speed, Opening, How it ended, Date (Last 7 days, Last 30 days,
  This year, and a from-to picker), Accuracy, Your rating, Rival rating, Moves, Analysed, Starred, Has a.
  Sliders send one search after a 300 ms pause; rating sliders snap to 10 points.
- **Sort.** Newest (default), Oldest, Accuracy lowest or highest first, Most mistakes, Biggest rating
  gap (the difference between the two ratings), Longest and Shortest first (moves of both sides).
  Ties are newest first and a game with no value comes last. A sort is part of the search call
  (`SearchQuery.sort`; words never set it); the address key is `sort=` (`newest`, `oldest`, `accuracy-low`,
  `accuracy-high`, `mistakes`, `rating-gap`, `longest`, `shortest`).
- **Numbers kept for it.** `game_stats` gets `white_has` and `black_has` (a mask of `HasKind::bit`:
  blunder 1, miss 2, brilliant 4, missed mate 8, missed fork 16, missed pin 32,
  missed free piece 64, missed back-rank mate 128) and `white_mistakes` and `black_mistakes` (the card's
  count), SQLite migration 0007. `RULES_VERSION` is 5, so every analysed game's
  stats are written again at store open.

## Not understood

`coach games --search "blah lost"` prints `not understood: blah` and still filters by `lost`.
Dates must be real (`since 2026-13-45` is not understood), and a number needs its words
(`under 25` alone is two unknown words).

## Time zone

Date words use "today" in your time zone. The CLI takes `--utc-offset <minutes east of UTC>`
(India is `330`; the default is UTC). The desktop command takes the offset the browser reports.

## How it works (for the next filter kind)

- `crates/coach-core/src/search.rs`: `parse(text, &SearchContext) -> SearchQuery`. A query is
  `view` + `filters: Vec<Filter>` + `unknown: Vec<String>`. `parse` takes today and the time
  zone as arguments, so tests use a fixed date.
- `crates/coach-adapters/src/search_sql.rs`: the SQL of each filter. Every value is a bound `?`; no typed text is ever pasted into SQL.
- `Store::search_games(user, &query, page)` returns one page of cards and the total.
- `SearchQuery::matches` is the same rule in plain Rust. The in-memory store uses it, and the
  contract test checks that every real store agrees with it word by word.

### Add a filter kind

1. Add a `Filter` variant, its `FilterKind`, `describe` and `matches` arms (`search.rs`).
2. Write a `parse_<kind>` function and add it to `PARSERS` (a phrase goes before the single
   words inside it).
3. Add the SQL fragment in `search_sql.rs` (`fragment`): a `?` for every value, one `Bind` each.
4. Add the words to the table in the contract test `search_finds_the_games_each_word_names`
   (`crates/coach-core/src/testing/store.rs`) and a row to the table above.
5. Run `make check`, and the plan check `s10h_9_...` if the kind reads a new column (add an
   index in a new migration when the plan shows a full scan).

## Speed

On 10,000 generated games with 40 plies each, a search takes well under 200 ms. No index was added: the plan uses `games_origin (user_id, origin)`, or
`games_latest (user_id, played_at)` for a date word, and the games are never read as a whole table.

## Moments

The Games screen has a switch, **Games | Moments**, over the same search bar. In Moments the
answer is your own moves, not your games: `where I lost huge due to wrong castle` reads as
`lost + huge + castle` and finds 6 moves in 6 games. It has its own parser, `coach-core/src/moments.rs`
(the Games parser above is untouched, so "blunder" in Games still means "has a blunder" and in Moments
means "this move was a blunder"). The moves are the weakness profile's rows (the player's own analysed
games only, never study or engine games), so every word means what its profile group counts.

Same kind OR, different kinds AND, as above. Words that carry no meaning are **skipped and
shown** ("skipped: where, I, due, to, wrong"), never dropped silently: `where I my me due to wrong the a an in with when`.
A word no rule knows is shown back ("not understood: flibber"). Results: the biggest win-chance swing first, then the
newest game; 20, 50 or 100 a page, the same choice as Games and Puzzles. The address keeps the view and the words: `#/games?view=moments&q=...`.

| Kind | Words |
| --- | --- |
| Kind of move | `castle`, `capture`, `check`, `promotion` |
| Piece | `pawn`, `knight`, `bishop`, `rook`, `queen`, `king` |
| Grade | the ten grade names (`brilliant` ... `blunder`) |
| Size | win-chance points given up: `small` (5 to 10), `medium` (10 to 20), `big` (20 to 40), `huge` (40 or more), `swing above N` (more than N) |
| Where you stood | before the move, with the borders of the card's words: `winning` (3 pawns up or more), `better` (1 to 3), `even` (within 1 pawn), `worse`, `losing` |
| Why it went wrong | `silly`, `only move`, `hung piece`, `ignored threat`, `greedy capture`, `time trouble`, `missed mate`, `missed win`, `other mistake`, `not weak` (with `turning point`) |
| What you missed | `missed fork`, `missed pin`, `missed free piece`, `missed back-rank mate`, `missed mate in 1` to `missed mate in 4` (a weak move only) |
| Phase | `opening`, `middlegame`, `endgame` (`opening <name>` is an opening family) |
| Clock | `clock under 3`, `clock 3 to 10`, `clock 10 to 25`, `clock 25 to 50`, `clock 50 or more` (percent of the time left) |
| Turning point | `turning point` (in the panel it stands under Kind of move) |
| The game | `never castled`, `was winning`, `was lost`, `castled kingside`, `castled queenside` |
| Result, speed, colour | `won`, `lost`, `drawn`; `bullet`, `blitz`, `rapid`, `classical`, `daily`; `as white`, `as black` |

Every weakness-profile group has words (`profile::words_of(key)`); `coach weaknesses --all --check-words`
runs all 47 and compares each with its group's count (all agree on the author's data).
`coach games --moments "<sentence>"` prints the words read, skipped and unknown and the moves.

The store reads nothing new: `Store::search_moments` and `moment_facets` are default methods on the
trait, built from the same rows as `profile_rows` (without the accuracy), so the fake and SQLite
answer the same; the contract test `search_finds_the_moments_each_word_names` holds both to it.
Not done: the game words `never castled`, `was winning` and `was lost` in the **Games**
view (they need SQL over the moves of a game); they work in Moments only.
