# Square control

A layer on the Play, Review and Explore boards (key **C**) that shows who covers each square, which
of the player's pieces can be taken for a gain, and the moves that stop it. Pure counting and rules
in `coach-core/src/control.rs`, no engine, so it answers at once. "The player" is the side at the
bottom of the board.

## The counting rules

- **Cover.** For every square, the pieces of each side that attack it (a defended piece of your own
  counts; pawns attack diagonally; the king counts). A queen, rook or bishop behind another queen,
  rook or bishop on the same line counts as one more.
- **The board and its tints (the author's design).** While the layer is on the board turns
  plain: light squares frost (`#eef2fa`), dark squares a dark grey (`#5b6478`, the light theme's
  silver), so the checker pattern no longer fights the tints. A square covered more by you is green,
  more by them red, each in three steps by the margin (+1 / +2 / +3 or more: 30 / 50 / 70% opacity);
  a tie (1-1, 2-2) is yellow (50%); a square nobody covers stays plain. The tints are never opaque:
  the square and the piece show through. The greens, yellow and red are the grade colours
  (`--grade-best`, `--grade-inaccuracy`, `--grade-blunder`, dark-theme values, the same in both
  themes because the board is). Rings, fix dots
  and safe/unsafe marks are outlined in the palette's darkest colour so they show on frost.
  The help line: "Green: you cover it more. Yellow: equal. Red: they do. Deeper means by more."
- **Can be taken.** A piece (not the king) is ringed when the other side wins material by capturing
  on its square: the static exchange (both sides keep taking with their least valuable piece and
  each may stop; pawn 1, knight and bishop 3, rook 5, queen 9). So a knight defended by a pawn but
  attacked by a pawn is still ringed.
- **Fixes.** Only on your turn: the legal moves after which nothing of yours can be taken, one dot
  per target square, each with words: **Move away** ("Moves the knight to safety", castling that
  takes the rook away too), **Block** ("Blocks the attack": a piece steps between a queen, rook or
  bishop and your piece), **Defend** ("Defends the knight", or "Takes the attacking rook").
- **A picked piece.** With the layer on, its squares show a filled dot where it is safe and a
  dashed ring where it is not: a capture must not lose material by the exchange, a quiet move must
  not let them win something on that square.
- **Words on hover.** "a1: You 2 · Them 0.", "Your knight can be taken.", then the fix words.

## Limits

Counting misses **pins, forks, discovered attacks and mates**: a pinned defender still counts, a
queen that "defends" may be chased away with tempo. The move map (M) stays the deeper check. The
layer's help line says this.

On ten positions of the author's own games where a piece hung (a copy of the real data, 2026-11-25),
50 of 54 fixes kept the material in the engine's next six half-moves; the four others: two queen
"defences" the move map grades Blunder (the queen is hit with tempo), one pawn defence graded
Inaccuracy, and one knight retreat graded Great that gives up a pawn on purpose.

## As a helper

In a game against the engine it is a helper of the Full and Coach levels (and Custom when ticked):
`square_control(fen, side)` is refused (`helper_off`) only on the live game's own position while its
level leaves it out (`docs/play.md`, The lock). In reviews and Explore it is a layer like
the move map, also while a game without it is live.
