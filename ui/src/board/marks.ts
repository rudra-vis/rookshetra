import type { LegalMove } from '../api/client';
import type { ReachDot, Side } from './chessboard';

/** Where a square sits on the board picture, as the percentage of the board's width and height. */
export function squareBox(square: string, side: Side): { left: number; top: number } | null {
  const file = 'abcdefgh'.indexOf(square.charAt(0));
  const rank = Number(square.charAt(1)) - 1;
  if (file < 0 || !Number.isInteger(rank) || rank < 0 || rank > 7 || square.length !== 2) {
    return null;
  }
  const col = side === 'white' ? file : 7 - file;
  const row = side === 'white' ? 7 - rank : rank;
  return { left: (col / 8) * 100, top: (row / 8) * 100 };
}

/** The two squares of a UCI move (`e7e8q` gives `e7` and `e8`). */
export function squaresOf(uci: string): { from: string; to: string } {
  return { from: uci.slice(0, 2), to: uci.slice(2, 4) };
}

/**
 * The square under a point, for a board drawn in `rect` (its bounding box): the inverse of
 * `squareBox`. `null` outside the board.
 */
export function squareAt(
  x: number,
  y: number,
  rect: { left: number; top: number; width: number; height: number },
  side: Side,
): string | null {
  if (rect.width <= 0 || rect.height <= 0) {
    return null;
  }
  const col = Math.floor(((x - rect.left) / rect.width) * 8);
  const row = Math.floor(((y - rect.top) / rect.height) * 8);
  if (col < 0 || col > 7 || row < 0 || row > 7) {
    return null;
  }
  const file = side === 'white' ? col : 7 - col;
  const rank = side === 'white' ? 8 - row : row + 1;
  return `${'abcdefgh'.charAt(file)}${rank}`;
}

/**
 * A dot on every square the side to move can reach, a ring where a move captures (SAN has an x);
 * with `from`, only that piece's squares. The legal moves come from the backend.
 */
export function reachDots(legal: LegalMove[], from: string | null): ReachDot[] {
  const dots = new Map<string, boolean>();
  for (const m of legal) {
    if (from !== null && m.uci.slice(0, 2) !== from) {
      continue;
    }
    const to = m.uci.slice(2, 4);
    dots.set(to, (dots.get(to) ?? false) || m.san.includes('x'));
  }
  return [...dots].map(([square, capture]) => ({ square, capture }));
}
