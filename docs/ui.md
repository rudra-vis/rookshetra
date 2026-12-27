# The screens (`ui/`)

React and TypeScript in strict mode, built with Vite. The desktop app shows it in a Tauri window. No chess rules live here: which moves are legal, what a move is worth and every sentence about it come from the Rust core.

## The parts

| Path | What it is |
| --- | --- |
| `src/api/client.ts` | `ApiClient`, everything a screen can ask for |
| `src/api/tauri.ts` | the real one. The only file that talks to Tauri (`src/guard.test.ts` fails if another one does) |
| `src/api/fake.ts` | a pretend one that answers from memory, for tests and for working without the app |
| `src/api/types.gen.ts` | the data types, made from the Rust ones by `make types`. Never edited by hand |
| `src/app/` | the routes, the menu, Back and Forward, full screen |
| `src/screens/` | one file for each screen, with its test beside it |
| `src/board/` | the chess board. `chessboard.ts` is the only file that uses cm-chessboard |
| `src/look/` | the parts and the styles every screen shares |

## Working on it

- `make dev-desktop` opens the app and redraws the screens when you save a file in `ui/`.
- In a plain browser: `VITE_CLIENT=fake pnpm -C ui dev`, then `http://localhost:5173/?scenario=analysed#/games`. The scenarios are listed under `SCENARIOS` in `src/api/fake.ts`.

You need Node 24 and pnpm. For `make e2e` also `pnpm -C ui exec playwright install chromium webkit`; for `make e2e-desktop` also `xvfb-run`, `tauri-driver` and `WebKitWebDriver`.

## The tests

| Command | What it checks |
| --- | --- |
| `pnpm -C ui test` | the parts, one by one (Vitest) |
| `pnpm -C ui lint`, `pnpm -C ui typecheck` | `any` and switched-off type errors are not allowed |
| `make bundle` | the biggest script stays under 300 KB, zipped |
| `make e2e` | every screen, full, empty, loading and failing, in Chromium and WebKit: no error in the console, no sideways scroll, no serious accessibility fault (axe), no bare engine numbers in the text |
| `make e2e-desktop` | the real app: import, analyse with the real Stockfish, review, solve a puzzle, close, open again |

`make e2e` takes a picture of every screen (`target/screens-all/`) and compares none with an old one: fonts differ from one computer to the next.

## Look at the screens

Passing tests do not show that a screen looks right: they were green while pieces were drawn huge and a page was blank. After a change to a screen, run `pnpm -C ui sweep`. It takes about a minute and draws every screen into `target/sweep/`. Open the pictures and look for:

- an empty area, or a small thing alone in a big card
- a board under two thirds of the window's height
- text that is cut off or overlaps
- a screen that should fill the window and leaves a margin

A new screen or window gets its own line in `ui/scripts/sweep.ts`. What no picture shows can be broken without anyone noticing.

## The grades: colours and marks

The rules are in [grades.md](grades.md). The colours are the `--grade-…` values in `src/styles.css`, one set for the dark theme and one for the light. The marks are drawn by `src/screens/GradeMark.tsx`, and the legend on a review by `GradeLegend.tsx`. A grade's name always stands beside its colour, so nobody has to tell colours apart.

| Grade | Mark | Grade | Mark |
| --- | --- | --- | --- |
| Brilliant | `!!` | Good | a ring with a dot |
| Great | `!` | Inaccuracy | `?!` |
| Best | `★` | Mistake | `?` |
| Excellent | a check | Miss | a cross |
| Book | an open book | Blunder | `??` |
