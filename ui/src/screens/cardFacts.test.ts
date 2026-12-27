import { describe, expect, it } from 'vitest';
import { sampleGames } from '../api/fake';
import { sampleReview } from '../api/fixtures';
import type { GameReview, GameSummary } from '../api/client';
import { durationWords, movesMade, openingWords, timeUsed } from './cardFacts';

const game = () => sampleReview((sampleGames(12)[1] as GameSummary), true);

/** The sample game with a clock: what each side had left after each of its moves. */
function clocked(control: string, left: (number | null)[]): GameReview {
  const review = game();
  return { ...review, game: { ...review.game, time_control: control }, moves: review.moves.map((m, i) => ({ ...m, clock_ms: left[i] ?? null })) };
}

describe('movesMade', () => {
  it('counts each side from the moves themselves', () => {
    expect(movesMade(game())).toEqual({ white: 5, black: 5 });
    expect(movesMade({ ...game(), moves: game().moves.slice(0, 5) })).toEqual({ white: 3, black: 2 });
    expect(movesMade({ ...game(), moves: [] })).toEqual({ white: 0, black: 0 });
  });
});

describe('timeUsed', () => {
  it('adds what each move took, the increment counted, and keeps the longest with its move', () => {
    // white: 600 -> 601 (first move, clock not running) -> 546 (60 s with 5 back) -> 541; black: 600 -> 595 -> 590
    const used = timeUsed(clocked('600+5', [605_000, 600_000, 550_000, 595_000, 545_000, 590_000]));
    expect(used?.white?.total).toBe(70_000);
    expect(used?.white?.longest?.ms).toBe(60_000);
    expect(used?.white?.longest?.move.ply).toBe(2);
    // black's first move left 600 s: nothing; then 10 s each
    expect(used?.black?.total).toBe(20_000);
    expect(used?.black?.longest?.move.ply).toBe(3);
  });

  it('never goes below nothing', () => {
    const used = timeUsed(clocked('600+0', [600_000, 600_000, 620_000, 590_000]));
    expect(used?.white?.total).toBe(0);
    expect(used?.black?.total).toBe(10_000);
  });

  it('without a starting time it starts at the second move', () => {
    const used = timeUsed(clocked('', [500_000, 500_000, 480_000, 470_000]));
    expect(used?.white?.total).toBe(20_000);
    expect(used?.black?.total).toBe(30_000);
  });

  it('is nothing in a game without clocks', () => {
    expect(timeUsed(game())).toBeNull();
  });
});

describe('words', () => {
  it('says a length of time', () => {
    expect(durationWords(8_400)).toBe('8 s');
    expect(durationWords(63_000)).toBe('1:03');
    expect(durationWords(3_723_000)).toBe('1:02:03');
  });

  it('names the opening and its code, or nothing', () => {
    const g = game().game;
    expect(openingWords({ ...g, opening_family: 'Italian Game', opening_eco: 'C50' })).toBe('Italian Game · C50');
    expect(openingWords({ ...g, opening_family: 'Italian Game', opening_eco: null })).toBe('Italian Game');
    expect(openingWords({ ...g, opening_family: null, opening_eco: 'C50' })).toBeNull();
  });
});
