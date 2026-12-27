// The lines of moves a review card can put on the board (Step 10br): what follows the move that was played, the
// better line, and what happens when a piece that looks free is taken. The card shows the first six moves of each
// as buttons; Explore gets the whole line.
import type { LineStep, ReviewMove, Trap } from '../api/client';

export type LineName = 'after' | 'better' | 'trap';

/** One move of one of those lines. */
export interface LineAt {
  of: LineName;
  i: number;
}

export interface CardLine {
  /** Its moves with their positions, as far as the card has them. */
  steps: LineStep[];
  /** How many moves Explore shows for it. */
  total: number;
  /** The number of its first move and the side that plays it. */
  number: number;
  color: string;
}

export type CardLines = Partial<Record<LineName, CardLine>>;

/** This many moves of a line are buttons; a longer line is for Explore. */
export const SHOWN = 6;

/**
 * The capture the card tells about: the question about a piece that looks free, or the line of a capture that was
 * played. That second one is left out when the reason has the same moves under it.
 */
export function trapOf(move: ReviewMove, asked: Trap | null): Trap | null {
  const film = move.explanation?.film ?? null;
  return move.taken !== null && film !== null && !film.better ? null : (move.taken ?? asked);
}

export function linesOf(move: ReviewMove, trap: Trap | null): CardLines {
  const film = move.explanation?.film ?? null;
  const lines: CardLines = {};
  if (film !== null && !film.better) {
    const reply = move.color === 'white' ? { number: move.number, color: 'black' } : { number: move.number + 1, color: 'white' };
    lines.after = { steps: film.steps, total: film.steps.length, ...reply };
  }
  // a better line of one move is the arrow on the board already
  if (move.better !== null && move.better.steps.length > 1) {
    const known = film !== null && film.better && film.steps.length > move.better.steps.length ? film.steps : move.better.steps;
    lines.better = { steps: known, total: Math.max(move.better.line_uci.length, known.length), number: move.number, color: move.color };
  }
  if (trap !== null) {
    lines.trap = { steps: trap.steps, total: trap.line_uci.length, number: trap.number, color: trap.color };
  }
  return lines;
}

/** The line "Open in Explore" opens while no move is pointed at. */
export function firstLine(lines: CardLines): LineName | null {
  return lines.better !== undefined ? 'better' : lines.after !== undefined ? 'after' : lines.trap !== undefined ? 'trap' : null;
}

/** The number standing before each move of a line, '' where none does: "5..." "6." "" "7.". */
export function lineNumbers(number: number, color: string, length: number): string[] {
  return Array.from({ length }, (_, i) => (i === 0 || (i + (color === 'black' ? 1 : 0)) % 2 === 0 ? moveNumber(number, color, i) : ''));
}

/** "5." or "5..." for move `i` of a line that starts at `number` with `color`. */
export function moveNumber(number: number, color: string, i: number): string {
  const half = i + (color === 'black' ? 1 : 0);
  return `${String(number + Math.floor(half / 2))}${half % 2 === 0 ? '.' : '...'}`;
}

/** A line with its move numbers: "5... b5 6. Bb3 d6". */
export function numberedLine(number: number, color: string, line: string[]): string {
  return lineNumbers(number, color, line.length)
    .map((n, i) => (n === '' ? (line[i] ?? '') : `${n} ${line[i] ?? ''}`))
    .join(' ');
}

/** What Explore opens for a line of `move`: the position it starts from, its moves, and the game's move there. */
export function exploreLine(move: ReviewMove, of: LineName | null, trap: Trap | null): { fen: string; line: string[]; played: string | null; led: string | null } {
  if (of === 'trap' && trap !== null) {
    return { fen: trap.fen, line: trap.line_uci, played: trap.after === null ? move.uci : null, led: trap.after };
  }
  const film = move.explanation?.film ?? null;
  if (of === 'after' && film !== null) {
    // the move that was played stands first, so Explore starts where it was played
    return { fen: move.fen_before, line: [move.uci, ...film.steps.map((s) => s.uci)], played: move.uci, led: null };
  }
  return { fen: move.fen_before, line: move.better?.line_uci ?? [], played: move.uci, led: null };
}
