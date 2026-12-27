# Recorded responses

Captured on 2026-11-06 from the live sites with `curl`, one request at a time. The games are real. The names
of the players, the ids of the games and the links to them are made up, the same made-up name for the same
person everywhere. Only `DrNykterstein`, a well-known public account, keeps its name.

| File | Request |
| --- | --- |
| `lichess/user_page.pgn` | `GET https://lichess.org/api/games/user/DrNykterstein?max=3&clocks=true&opening=true&sort=dateAsc` with `Accept: application/x-chess-pgn` |
| `lichess/empty_user.pgn` | the same URL for an account with no games: 200 and an empty body |
| `lichess/not_found.html` | the same URL for `nobody-by-this-name`: 404 and an HTML page (not JSON) |
| `chesscom/archives.json` | `GET https://api.chess.com/pub/player/<name>/games/archives` |
| `chesscom/month_2025_08.json`, `month_2026_08.json` | `GET .../games/2025/08` and `.../games/2026/08` (the two smallest months) |
| `chesscom/empty_month.json` | `GET .../games/2015/01`: a month with no games |
| `chesscom/not_found.json` | `GET .../nobody-by-this-name/games/archives`: 404 |

The 429 answers ("too many requests") in the tests are made by wiremock; nobody provoked a real one.
