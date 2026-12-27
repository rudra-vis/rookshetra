import type { ReviewGrade } from '../api/client';

/** The ten grades, best first (the same order as the Rust `Grade`). */
export const GRADES: readonly ReviewGrade[] = [
  'brilliant',
  'great',
  'best',
  'excellent',
  'good',
  'book',
  'inaccuracy',
  'mistake',
  'miss',
  'blunder',
];

export const GRADE_NAME: Record<ReviewGrade, string> = {
  brilliant: 'Brilliant',
  great: 'Great',
  best: 'Best',
  excellent: 'Excellent',
  good: 'Good',
  book: 'Book',
  inaccuracy: 'Inaccuracy',
  mistake: 'Mistake',
  miss: 'Miss',
  blunder: 'Blunder',
};

/** What a grade means, for the legend. */
export const GRADE_MEANING: Record<ReviewGrade, string> = {
  brilliant: 'The best move, and it gives up material for a win.',
  great: 'The only move that keeps the position good.',
  best: 'The engine’s first choice.',
  excellent: 'Almost as good as the best move.',
  good: 'A fine move that gave up very little.',
  book: 'A known opening move.',
  inaccuracy: 'A small slip.',
  mistake: 'A move that gave away a lot.',
  miss: 'You had a chance after your opponent’s slip, and did not take it.',
  blunder: 'A move that threw the game away.',
};

/** Grades that count as a mistake: the ones with an arrow, and the ones Next mistake stops on. */
export const MISTAKE_GRADES: ReadonlySet<ReviewGrade> = new Set<ReviewGrade>(['inaccuracy', 'mistake', 'miss', 'blunder']);

export function isMistake(grade: ReviewGrade | null): boolean {
  return grade !== null && MISTAKE_GRADES.has(grade);
}

/**
 * The text mark of a grade, or `null` when the grade has a drawn mark (see GradeMark). The marks
 * read without colour; they are ours, not chess.com's icons.
 */
export const GRADE_TEXT_MARK: Record<ReviewGrade, string | null> = {
  brilliant: '!!',
  great: '!',
  best: '★',
  excellent: null,
  good: null,
  book: null,
  inaccuracy: '?!',
  mistake: '?',
  miss: null,
  blunder: '??',
};
