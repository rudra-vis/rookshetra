// The numbers on the card of a game that need no engine (Step 10bg): moves made, time used, opening.
import type { GameReview, GameSummary, ReviewMove } from '../api/client';

export type Colour = 'white' | 'black';

export function movesMade(review: GameReview): Record<Colour, number> {
  const white = review.moves.filter((m) => m.color === 'white').length;
  return { white, black: review.moves.length - white };
}

export interface TimeUsed {
  total: number;
  longest: { ms: number; move: ReviewMove } | null;
}

/** What each side spent, and what every move with a clock took. */
export type Times = Record<Colour, TimeUsed | null> & { moves: Map<number, number> };

/**
 * What each side spent, from what its clock showed after each move: the clock before, less the
 * clock after, plus the increment. The first move is measured from the starting time (nothing when
 * the clock had not started), and is left out when the starting time is not known. `null` when the
 * game has no clocks.
 */
export function timeUsed(review: GameReview): Times | null {
  const [, base, , increment] = /^(\d+)(\+(\d+))?$/.exec(review.game.time_control) ?? [];
  const bonus = Number(increment ?? 0) * 1000;
  const moves = new Map<number, number>();
  const of = (colour: Colour): TimeUsed | null => {
    let left = base === undefined ? null : Number(base) * 1000;
    let first = true;
    let used: TimeUsed | null = null;
    for (const move of review.moves) {
      if (move.color !== colour) {
        continue;
      }
      if (move.clock_ms !== null && left !== null) {
        const ms = first && move.clock_ms >= left ? 0 : Math.max(0, left - move.clock_ms + bonus);
        moves.set(move.ply, ms);
        used ??= { total: 0, longest: null };
        used.total += ms;
        if (ms > (used.longest?.ms ?? 0)) {
          used.longest = { ms, move };
        }
      }
      left = move.clock_ms;
      first = false;
    }
    return used;
  };
  const white = of('white');
  const black = of('black');
  return white === null && black === null ? null : { white, black, moves };
}

/** "42 s", "4:12", "1:02:03". */
export function durationWords(ms: number): string {
  const secs = Math.round(ms / 1000);
  if (secs < 60) {
    return `${String(secs)} s`;
  }
  const two = (n: number) => String(n).padStart(2, '0');
  const minutes = Math.floor(secs / 60);
  return secs < 3600 ? `${String(minutes)}:${two(secs % 60)}` : `${String(Math.floor(minutes / 60))}:${two(minutes % 60)}:${two(secs % 60)}`;
}

export function openingWords(game: GameSummary): string | null {
  if (game.opening_family === null) {
    return null;
  }
  return game.opening_eco === null ? game.opening_family : `${game.opening_family} · ${game.opening_eco}`;
}
