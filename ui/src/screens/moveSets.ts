// Which moves the two tabs of the review card are about, and the numbers of each (Step 10bm).
import type { GameReview, ReviewGrade, ReviewMove } from '../api/client';
import type { Side } from './cardChoice';
import { type Colour, timeUsed } from './cardFacts';
import { GRADE_NAME, isMistake } from './grades';

/** The moves a list goes through: the marked mistakes, all of them, or one grade. */
export type Kind = 'weak' | 'all' | ReviewGrade;

/** Is this move one of the side's? */
function ofSide(m: ReviewMove, side: Side): boolean {
  return side === 'both' || m.color === side;
}

/** Is this move one of the side's and of that kind? */
export function inSet(m: ReviewMove, side: Side, kind: Kind): boolean {
  if (!ofSide(m, side)) {
    return false;
  }
  if (kind === 'all') {
    return true;
  }
  return kind === 'weak' ? m.grade !== null && isMistake(m.grade) : m.grade === kind;
}

/** "mistake", "moves", "blunders", "best moves": what a number of that kind is called. */
export function kindWords(kind: Kind, n: number): string {
  if (kind === 'weak' || kind === 'all') {
    return `${kind === 'weak' ? 'mistake' : 'move'}${n === 1 ? '' : 's'}`;
  }
  const name = GRADE_NAME[kind].toLowerCase();
  if (kind === 'inaccuracy' || kind === 'mistake' || kind === 'blunder' || kind === 'miss') {
    return n === 1 ? name : kind === 'inaccuracy' ? 'inaccuracies' : kind === 'miss' ? 'misses' : `${name}s`;
  }
  return `${name} move${n === 1 ? '' : 's'}`;
}

/** The mark written after a move, as chess writes it. */
export const MARKS: Partial<Record<ReviewGrade, string>> = { brilliant: '!!', great: '!', inaccuracy: '?!', mistake: '?', miss: '✕', blunder: '??' };

export function suffixed(m: ReviewMove): string {
  return `${m.san}${m.grade === null ? '' : (MARKS[m.grade] ?? '')}`;
}

/** What each move took, by its half-move number; a move without a clock is not in it. */
export function moveTimes(review: GameReview): Map<number, number> {
  return new Map(timeUsed(review)?.moves ?? []);
}

/** The side whose chance to win is told: yours, or White's in a game without a "you". The chart and the cards have the same. */
function readerOf(review: GameReview): Colour {
  return !review.game.study && review.game.my_color === 'black' ? 'black' : 'white';
}

/** That chance before and after a move; `null` without the graph. */
export function chancesOf(review: GameReview, move: ReviewMove): { before: number; after: number } | null {
  const before = review.graph[move.ply]?.white_chance;
  const after = review.graph[move.ply + 1]?.white_chance;
  if (before === undefined || after === undefined) {
    return null;
  }
  return readerOf(review) === 'white' ? { before, after } : { before: 100 - before, after: 100 - after };
}

/** Under this many points of win chance a move without a card is "no real change", as a card says it. */
const SMALL_CHANGE = 2;

/** The chance before and after as the move's card prints it; a move without a card has the graph's (Step 10bo). */
export function changeOf(review: GameReview, move: ReviewMove): { before: number; after: number } | null {
  const card = move.explanation;
  return card === null ? chancesOf(review, move) : { before: card.chance_before, after: card.chance_after };
}

/** The points the move lost for the side that played it: what is good for the other side is a loss for this one (Step 10br). */
export function lossOf(review: GameReview, move: ReviewMove): number {
  const c = changeOf(review, move);
  const drop = c === null ? 0 : Math.round(c.before) - Math.round(c.after);
  return move.color === readerOf(review) || drop === 0 ? drop : -drop;
}

/** Did the move change nothing? The card has said it (the engine's own move, or under 2 points); without a card the graph does. */
export function isCalm(review: GameReview, move: ReviewMove): boolean {
  if (move.explanation !== null) {
    return move.explanation.calm;
  }
  const c = chancesOf(review, move);
  return c !== null && Math.abs(c.after - c.before) < SMALL_CHANGE;
}

/** "turned the game" only when the loser stood level just before and the move changed something; else it is only "the turning point". */
export function turnWords(wasLevel: boolean, small: boolean): string {
  return wasLevel && !small ? 'turned the game' : 'the turning point';
}

export interface SideStats {
  /** Time used, when the game has clocks. */
  total: number | null;
  longest: { move: ReviewMove; ms: number } | null;
  best: ReviewMove | null;
  worst: { move: ReviewMove; drop: number } | null;
}

/** The higher, the better a move is called; only these can be "the best move". */
const RANK: Partial<Record<ReviewGrade, number>> = { brilliant: 4, great: 3, best: 2, excellent: 1 };

/** The longest think, the best and the worst move of one side. */
export function statsOf(review: GameReview, colour: Colour): SideStats {
  const moves = review.moves.filter((m) => m.color === colour);
  const time = timeUsed(review)?.[colour] ?? null;
  let best: ReviewMove | null = null;
  let worst: SideStats['worst'] = null;
  for (const m of moves) {
    const rank = m.grade === null ? undefined : RANK[m.grade];
    if (rank !== undefined) {
      const top = best === null || best.grade === null ? 0 : (RANK[best.grade] ?? 0);
      if (rank > top || (rank === top && (m.gap ?? 0) > (best?.gap ?? 0))) {
        best = m;
      }
    }
    if (m.grade !== null && isMistake(m.grade)) {
      const drop = lossOf(review, m);
      if (worst === null || drop > worst.drop) {
        worst = { move: m, drop };
      }
    }
  }
  return { total: time?.total ?? null, longest: time?.longest ?? null, best, worst };
}
