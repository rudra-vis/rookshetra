# Fixtures

Real games fetched on 2026-11-06 from the public APIs, unedited:

- `lichess_1..5.pgn`, `lichess_chess960.pgn`: public games of the account `DrNykterstein`, from
  `GET https://lichess.org/api/games/user/<name>?clocks=true&lastFen=true&pgnInJson=true&opening=false`
  with `Accept: application/x-ndjson`. The author's own Lichess account has no games yet.
- `chesscom_1..5.pgn`, `chesscom_short_abandoned.pgn`: the author's Chess.com games from
  `GET https://api.chess.com/pub/player/<name>/games/YYYY/MM`. They contain opponents' public usernames.
- `raw/<name>.json`: the site's full JSON object for that game (Lichess: one ndjson line,
  Chess.com: one entry of `games[]`). The PGN is its `pgn` field, unchanged.
- `expected_final_fen.tsv`: the site's own final position (Lichess `lastFen`, Chess.com `fen`).
  Lichess `lastFen` always writes fullmove number 1, so tests compare its first five fields.
