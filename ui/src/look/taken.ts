// What has been taken so far (Step 10bq), counted from the positions of a game: which pieces a side
// has fewer of than before. Counting letters only: no chess rules live in TypeScript.

export type Piece = 'p' | 'n' | 'b' | 'r' | 'q';

/** The order they are shown in, and what each counts for the lead. */
export const PIECES: readonly Piece[] = ['p', 'n', 'b', 'r', 'q'];
export const WORTH: Record<Piece, number> = { p: 1, n: 3, b: 3, r: 5, q: 9 };
const FULL: Record<Piece, number> = { p: 8, n: 2, b: 2, r: 2, q: 1 };

type Count = Record<Piece, number>;
export interface Taken {
  /** The white pieces that are off the board, and the black ones. */
  w: Count;
  b: Count;
  /** White's material less Black's on the board now. */
  lead: number;
}

const none = (): Count => ({ p: 0, n: 0, b: 0, r: 0, q: 0 });

function countOf(fen: string, side: 'w' | 'b'): Count {
  const out = none();
  for (const c of fen.split(' ')[0] ?? '') {
    const piece = c.toLowerCase() as Piece;
    if (piece in out && (c === piece) === (side === 'b')) {
      out[piece] += 1;
    }
  }
  return out;
}

/** What is gone between two counts of one side. A pawn that became a piece was not taken. */
function gone(before: Count, now: Count): Count {
  const out = none();
  let made = 0;
  for (const p of PIECES) {
    const change = before[p] - now[p];
    if (change > 0) {
      out[p] = change;
    } else {
      made -= change;
    }
  }
  out.p = Math.max(0, out.p - made);
  return out;
}

/**
 * What each side has lost along the positions `fens`, oldest first. What the first position misses
 * from a full set was taken before it (a game played on from a position, a drill, an Explore window).
 */
export function takenAlong(fens: readonly string[]): Taken {
  const sides = { w: none(), b: none() };
  const at = { w: FULL, b: FULL };
  for (const fen of fens) {
    for (const side of ['w', 'b'] as const) {
      const now = countOf(fen, side);
      const lost = gone(at[side], now);
      for (const p of PIECES) {
        sides[side][p] += lost[p];
      }
      at[side] = now;
    }
  }
  const sum = (c: Count) => PIECES.reduce((n, p) => n + c[p] * WORTH[p], 0);
  return { ...sides, lead: fens.length === 0 ? 0 : sum(at.w) - sum(at.b) };
}

const NAMES: Record<Piece, string> = { p: 'pawn', n: 'knight', b: 'bishop', r: 'rook', q: 'queen' };

/** "2 pawns, a knight and a rook", or '' for nothing. */
export function takenWords(count: Count): string {
  const parts = PIECES.filter((p) => count[p] > 0).map((p) => (count[p] === 1 ? `a ${NAMES[p]}` : `${String(count[p])} ${NAMES[p]}s`));
  const last = parts.pop();
  return last === undefined ? '' : parts.length === 0 ? last : `${parts.join(', ')} and ${last}`;
}
