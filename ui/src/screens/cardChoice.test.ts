import { beforeEach, describe, expect, it } from 'vitest';
import type { GameSummary } from '../api/client';
import { sampleGames } from '../api/fake';
import { readChoice, saveChoice, sideColour, usualChoice } from './cardChoice';

beforeEach(() => window.localStorage.clear());

const mine = (sampleGames(12)[1] as GameSummary); // he had Black

describe('the card choice', () => {
  it('usual: your own moves (a study game: both), everything on but the number of moves (S10bo-14)', () => {
    expect(usualChoice('own').side).toBe('me');
    expect(usualChoice('study').side).toBe('both');
    expect(usualChoice('own').shows).toEqual({ number: false, grades: true, time: true, opening: true, turning: true });
    expect(readChoice('own')).toEqual(usualChoice('own'));
  });

  it('is kept, one for own games and one for study games', () => {
    saveChoice('own', { side: 'opp', shows: { ...usualChoice('own').shows, time: false } });
    expect(readChoice('own').side).toBe('opp');
    expect(readChoice('own').shows.time).toBe(false);
    expect(readChoice('study')).toEqual(usualChoice('study'));
  });

  it('text that cannot be read gives the usual, and unknown values are not taken', () => {
    window.localStorage.setItem('chess-coach.card.own', '{nonsense');
    expect(readChoice('own')).toEqual(usualChoice('own'));
    window.localStorage.setItem('chess-coach.card.own', JSON.stringify({ side: 'white', shows: { time: false, squares: false, number: 'no' } }));
    const read = readChoice('own');
    expect(read.side).toBe('me');
    expect(read.shows.time).toBe(false);
    expect(read.shows.number, 'the usual one').toBe(false);
    // Step 10bm: the squares switch is gone; a stored one is read past without an error
    expect(read.shows).not.toHaveProperty('squares');
  });

  it('one who switched the number of moves on keeps it (S10bo-14)', () => {
    saveChoice('own', { side: 'me', shows: { ...usualChoice('own').shows, number: true } });
    expect(readChoice('own').shows.number).toBe(true);
  });

  it('turns You and Them into a colour', () => {
    expect(sideColour(mine, 'me')).toBe('black');
    expect(sideColour(mine, 'opp')).toBe('white');
    expect(sideColour(mine, 'both')).toBe('both');
    expect(sideColour({ ...mine, study: true, my_color: null }, 'white')).toBe('white');
    // no colour known: there is no "me", so both
    expect(sideColour({ ...mine, my_color: null }, 'me')).toBe('both');
  });
});
