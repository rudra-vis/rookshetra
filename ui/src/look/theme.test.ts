import { afterEach, describe, expect, it } from 'vitest';
import { applyPart, applyTheme, partOf } from './theme';

afterEach(() => {
  delete document.documentElement.dataset.theme;
  delete document.documentElement.dataset.part;
});

describe('the theme and the part (S10ax-1, S10ax-2)', () => {
  it('dark and light are set, system takes the choice away', () => {
    applyTheme('dark');
    expect(document.documentElement.dataset.theme).toBe('dark');
    applyTheme('light');
    expect(document.documentElement.dataset.theme).toBe('light');
    applyTheme('system');
    expect(document.documentElement.dataset.theme).toBeUndefined();
    applyTheme('nonsense');
    expect(document.documentElement.dataset.theme).toBeUndefined();
  });

  it('every address belongs to a place', () => {
    expect(partOf('/')).toBe('today');
    expect(partOf('/games')).toBe('games');
    expect(partOf('/games/12')).toBe('games');
    expect(partOf('/play')).toBe('play');
    expect(partOf('/puzzles/3')).toBe('puzzles');
    expect(partOf('/practice/fork/2')).toBe('puzzles');
    expect(partOf('/openings/Sicilian')).toBe('openings');
    expect(partOf('/drill/7')).toBe('openings');
    expect(partOf('/learn/white:Scotch Game')).toBe('openings');
    expect(partOf('/dashboard')).toBe('progress');
    expect(partOf('/about/numbers')).toBe('settings');
    expect(partOf('/nowhere')).toBe('today');
    applyPart('play');
    expect(document.documentElement.dataset.part).toBe('play');
  });
});
