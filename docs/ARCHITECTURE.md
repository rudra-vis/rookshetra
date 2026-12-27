# How the code is put together

Rookshetra is a desktop app. A core written in Rust holds every chess rule and every decision, Tauri opens the window, and React draws the screens. Stockfish runs beside it as a separate program.

Prefer pictures? The [engineering drawings](for-new-people/engineering/index.html) show the same thing on 26 sheets, from the whole app at a glance to the tables of the database. They are one HTML page: open it in a browser.

## The folders

| Folder | What is in it |
| --- | --- |
| `crates/coach-core` | Every rule and every decision: grades, reasons, puzzles, openings, endgames, the bots. |
| `crates/coach-adapters` | The outside world: SQLite, Stockfish, Lichess, Chess.com, endgame tables. |
| `crates/coach-api` | The shapes of the data a screen receives. The TypeScript types are made from them. |
| `crates/coach-desktop` | The app itself: one plain function for each thing a screen can ask for, the settings, and the analysis that runs in the background. |
| `crates/coach-cli` | `coach`, the same core without a window, for tests, reports and making the data files. |
| `ui` | The screens: [ui.md](ui.md). |
| `xtask` | Checks of the repository itself. |

## Who may use what

| Crate | May use |
| --- | --- |
| `coach-core` | only `shakmaty`, `pgn-reader`, `serde`, `sha2`, `thiserror` and `time`. No network, no files, no other programs, no clock: the time of day is passed in. |
| `coach-api` | only `coach-core`, `serde` and `ts-rs` |
| `coach-adapters` | `coach-core`, and what talks to the outside: `sqlx`, `reqwest`, `tokio`, `shakmaty-syzygy`. Never Tauri. |
| `coach-cli` | the core and the adapters. Never Tauri. |
| `coach-desktop` | the core, the adapters, the API types and Tauri |

`cargo xtask layer-check` fails the build when a crate breaks this table, and when the core's source reaches for a file, a socket or a clock.

## The five ports

The core asks for the outside world through five traits (`coach-core/src/ports.rs`).

| Port | What it is for | Behind it |
| --- | --- | --- |
| `Store` | a player's games, analyses, puzzles and reviews | SQLite |
| `Engine` | search a position | Stockfish |
| `GameSource` | fetch games | Lichess, Chess.com |
| `Tablebase` | exact results with few pieces left | Syzygy files, once downloaded in Settings |
| `LlmClient` | ask a language model | nothing yet: no part of the app uses one |

Each port has a fake for tests, and one set of contract tests that everything behind it must pass (`coach-core/src/testing/`). `tests/contracts_bite.rs` runs those tests against versions that are wrong on purpose, to show that they notice.

## From a game to a card

1. A `GameSource` fetches the game, `pgn.rs` replays every move, the `Store` keeps it.
2. `queue.rs` hands the games to the engine, newest first. Stockfish gives the two best lines of every position.
3. `labels.rs` and `grades.rs` turn the scores into a grade for each move ([grades.md](grades.md)). `movefacts.rs` notes what kind of move it was and why it was weak.
4. `plain.rs` and `because.rs` write the sentences, from fixed rules ([explain.md](explain.md)).
5. `coach-api` gives the result its shape, a command in `coach-desktop` hands it over, `ui/src/screens/Review.tsx` draws it.

## Rules the code keeps

- **The engine decides, the words explain.** No sentence names a move that Stockfish did not give, and no AI writes any of them.
- **Scores are stored from White's side.**
- **No crash on purpose.** `unwrap()` and `expect()` are allowed in tests only, `unsafe` nowhere. Libraries return typed errors (`thiserror`), the command line uses `anyhow`.
- **Tests need no network.** They use fakes and recorded answers. The ones that need the network or a real engine are marked `#[ignore = "live: ..."]` and run with `make check-live`.
- **A migration never changes once it has shipped.** `sqlx` keeps a checksum of each file, so a change would lock people out of their own data. Add a new one.
- **The old name stays where data depends on it.** The app was called Chess Coach first. The data folder (`chess-coach`), the identifier (`dev.chesscoach.desktop`) and the header of saved bot profiles keep that name, so an update still finds a player's games.
- **Every number has an outside reference.** `make oracle` compares the app's chess numbers with sources nobody here wrote: [the report](evidence/oracle-report.md).

## The checks

| Command | What it runs |
| --- | --- |
| `make check` | format, lint, all Rust and interface tests, licences, secrets, the layer rules |
| `make coverage` | at least 90% of the core's lines and 80% of all lines are tested |
| `make mutants` | on a branch: breaks the lines of the core that you changed, one at a time, and expects a test to fail |
| `make e2e` | every screen in Chromium and WebKit, with made-up data |
| `make e2e-desktop` | the real app in a real window, from import to review |
| `make oracle` | the chess numbers against outside references (network, about half an hour) |

## Where to start

| To change | Open |
| --- | --- |
| when a move is a mistake or a miss | `coach-core/src/grades.rs` |
| the words on a card | `coach-core/src/plain.rs`, and `because.rs` for the reason |
| which move a bot likes | `coach-core/src/human2/pick1.rs` ([levels.md](levels.md)) |
| how often a puzzle comes back | `coach-core/src/review.rs` |
| what an endgame drill says | `coach-core/src/endgame_plan.rs` ([endgames.md](endgames.md)) |
| a word the search should know | `coach-core/src/search.rs` ([search.md](search.md)) |
| where games come from | a new `GameSource` in `coach-adapters/src` |
| what a screen receives | `coach-api/src/screens.rs`, then `make types` |
