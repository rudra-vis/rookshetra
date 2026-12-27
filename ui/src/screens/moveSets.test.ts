import { describe, expect, it } from 'vitest';
import { sampleGames } from '../api/fake';
import { sampleReview } from '../api/fixtures';
import type { GameReview, ReviewGrade, ReviewMove } from '../api/client';
import { chancesOf, changeOf, inSet, isCalm, lossOf, kindWords, moveTimes, statsOf, suffixed, turnWords } from './moveSets';

function review(change: (m: ReviewMove, i: number) => Partial<ReviewMove> = () => ({})): GameReview {
  const [game] = sampleGames(1);
  if (!game) {
    throw new Error('no game');
  }
  const base = sampleReview({ ...game, my_color: 'white', study: false }, true);
  return { ...base, moves: base.moves.map((m, i) => ({ ...m, ...change(m, i) })) };
}

/** Graph points with White's chance at each position. */
const graph = (chances: number[]) => chances.map((white_chance, ply) => ({ ply, white_chance, hover: '', score: '+0.0' }));

describe('the kinds of moves (Step 10bm)', () => {
  it('S10bm-6: says how many and of what, in words', () => {
    expect([kindWords('weak', 1), kindWords('weak', 2), kindWords('all', 1), kindWords('all', 3)]).toEqual(['mistake', 'mistakes', 'move', 'moves']);
    expect([kindWords('blunder', 1), kindWords('blunder', 2), kindWords('miss', 2), kindWords('inaccuracy', 2)]).toEqual(['blunder', 'blunders', 'misses', 'inaccuracies']);
    expect([kindWords('best', 1), kindWords('best', 4), kindWords('book', 2), kindWords('excellent', 2)]).toEqual(['best move', 'best moves', 'book moves', 'excellent moves']);
  });

  it('S10bm-6: the weak kinds are the four marked grades; a side or both', () => {
    const r = review((_m, i) => ({ grade: (['best', 'mistake', 'blunder', 'good'] as ReviewGrade[])[i % 4] ?? null }));
    const of = (side: 'white' | 'black' | 'both', kind: 'weak' | 'all' | 'blunder') => r.moves.filter((m) => inSet(m, side, kind)).map((m) => m.ply);
    expect(of('white', 'weak')).toEqual([2, 6]);
    expect(of('both', 'blunder')).toEqual([2, 6]);
    expect(of('black', 'all')).toEqual([1, 3, 5, 7, 9]);
  });

  it('S10bm-2: a move carries the mark of its grade', () => {
    const r = review((_m, i) => ({ grade: (['brilliant', 'great', 'best', 'inaccuracy', 'mistake', 'miss', 'blunder'] as ReviewGrade[])[i] ?? 'good' }));
    expect(r.moves.slice(0, 7).map((m) => suffixed(m).slice(m.san.length))).toEqual(['!!', '!', '', '?!', '?', '✕', '??']);
  });
});

describe('the time and the chance of a move (Step 10bm)', () => {
  it('S10bm-4: what each move took, from the clocks with the increment; none without clocks', () => {
    const r = review((_m, i) => ({ clock_ms: 600_000 - (Math.floor(i / 2) + 1) * (i % 2 === 0 ? 7_000 : 3_000) }));
    const timed = moveTimes({ ...r, game: { ...r.game, time_control: '600+0' } });
    expect([timed.get(0), timed.get(1), timed.get(2)]).toEqual([7_000, 3_000, 7_000]);
    expect(moveTimes({ ...r, moves: r.moves.map((m) => ({ ...m, clock_ms: null })) }).size).toBe(0);
  });

  it('S10bm-4, S10br-2: the chance before and after is yours, whoever moved; White’s in a game without a "you"', () => {
    const r = { ...review(), graph: graph([50, 60, 20]) };
    const [first, second] = r.moves;
    expect(first && chancesOf(r, first)).toEqual({ before: 50, after: 60 });
    expect(second && chancesOf(r, second)).toEqual({ before: 60, after: 20 });
    expect(second && chancesOf({ ...r, game: { ...r.game, my_color: 'black' } }, second)).toEqual({ before: 40, after: 80 });
    expect(second && chancesOf({ ...r, game: { ...r.game, my_color: null } }, second)).toEqual({ before: 60, after: 20 });
    expect(first && chancesOf({ ...r, graph: [] }, first)).toBeNull();
  });

  it('S10bo-8: the change is the one the card prints; a move without a card has the graph’s', () => {
    const r = { ...review(), graph: graph([50, 60, 20]) };
    const [first] = r.moves;
    if (!first?.explanation) {
      throw new Error('no card');
    }
    const card = { ...first.explanation, chance_before: 40, chance_after: 14, calm: false };
    expect(changeOf(r, { ...first, explanation: card })).toEqual({ before: 40, after: 14 });
    expect(changeOf(r, { ...first, explanation: null })).toEqual({ before: 50, after: 60 });
    // the card says whether it was a change at all; without one it is under 2 points of the graph
    expect(isCalm(r, { ...first, explanation: { ...card, calm: true } })).toBe(true);
    expect(isCalm(r, { ...first, explanation: null })).toBe(false);
    expect(isCalm({ ...r, graph: graph([50, 51.9]) }, { ...first, explanation: null })).toBe(true);
    expect(isCalm({ ...r, graph: [] }, { ...first, explanation: null })).toBe(false);
  });

  it('S10br-2: what is good for you is a loss for the other side, whoever is told', () => {
    const r = { ...review(), graph: graph([50, 30, 60]) };
    const [mine, theirs] = r.moves.map((m) => ({ ...m, explanation: null }));
    if (!mine || !theirs) {
      throw new Error('no moves');
    }
    // you are White: your move cost you 20 points, theirs gave you 30
    expect([lossOf(r, mine), lossOf(r, theirs)]).toEqual([20, 30]);
    // you are Black: the same two moves, counted for you
    const black = { ...r, game: { ...r.game, my_color: 'black' } };
    expect(chancesOf(black, mine)).toEqual({ before: 50, after: 70 });
    expect([lossOf(black, mine), lossOf(black, theirs)]).toEqual([20, 30]);
    // without the graph nothing was lost, and never "minus nothing"
    expect(Object.is(lossOf({ ...r, graph: [] }, theirs), 0)).toBe(true);
  });
});

describe('the numbers of a side (Step 10bm)', () => {
  it('S10bm-8: the best move is the highest grade, the widest lead among equals; the worst the biggest drop', () => {
    const grades: ReviewGrade[] = ['best', 'good', 'great', 'good', 'great', 'good', 'mistake', 'good', 'blunder', 'good'];
    const gaps = [50, null, 5, null, 12, null, null, null, null, null];
    // without cards the drops are the graph's
    const r = review((_m, i) => ({ grade: grades[i] ?? null, gap: gaps[i] ?? null, explanation: null }));
    const s = statsOf({ ...r, graph: graph([50, 50, 50, 50, 50, 50, 60, 45, 30, 5, 5]) }, 'white');
    expect([s.best?.ply, s.worst?.move.ply, s.worst?.drop]).toEqual([4, 8, 25]);
  });

  it('S10bm-8: no best move without a graded best, no worst without a weak one', () => {
    const r = review(() => ({ grade: 'good', gap: null }));
    const s = statsOf(r, 'white');
    expect([s.best, s.worst, s.total, s.longest]).toEqual([null, null, null, null]);
  });
});

describe('the turning point in the box (Step 10bm)', () => {
  it('S10bm-4: only a game that was level before it was "turned"', () => {
    expect([turnWords(true, false), turnWords(false, false)]).toEqual(['turned the game', 'the turning point']);
  });

  it('S10bn: a move that changed nothing did not turn the game (B-308)', () => {
    // the fallback of the turning point: the loser lost nothing since the game was level
    expect(turnWords(true, true)).toBe('the turning point');
  });
});
