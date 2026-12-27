// Step 10bi: there is one way to write a date, and it lives in words.ts.
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import { datedLine, dayText, gameDay, momentText } from './words';

const SCREENS = import.meta.dirname;

/** Ways of turning a moment into words. */
const FORMATTING = /toLocaleDateString|toLocaleTimeString|DateTimeFormat|toDateString|\.getMonth\(|\bMONTHS\b/g;

/**
 * The only places that may: the helpers, Today's own heading, the month names under the chart, and the
 * search of the puzzle list, which reads the month names typed into it (it writes no date).
 */
const ALLOWED: Record<string, number> = { 'words.ts': Infinity, 'Today.tsx': 2, 'ProgressChart.tsx': 2, 'puzzleHistory.ts': 2 };

const offenders = (name: string, text: string): number => Math.max(0, (text.match(FORMATTING) ?? []).length - (ALLOWED[name] ?? 0));

describe('one way to write a date', () => {
  it('writes a day, a game day and a moment the same way', () => {
    expect(dayText('2026-11-14')).toBe('14 Nov 2026');
    expect(gameDay(1_700_000_000)).toBe('14 Nov 2023');
    const local = new Date(2026, 10, 14, 21, 14).getTime() / 1000;
    expect(momentText(local)).toBe('14 Nov 2026, 21:14');
  });

  it('rewrites the day inside a line that came with one', () => {
    expect(datedLine('vs Rival One · 2026-11-12 · lost')).toBe('vs Rival One · 12 Nov 2026 · lost');
    expect(datedLine('no day here, move 12')).toBe('no day here, move 12');
  });

  it('is not done anywhere else in the screens', () => {
    const found = readdirSync(SCREENS)
      .filter((name) => /\.tsx?$/.test(name) && !/\.test\.tsx?$/.test(name))
      .filter((name) => offenders(name, readFileSync(join(SCREENS, name), 'utf8')) > 0);
    expect(found).toEqual([]);
  });

  it('would see a screen that formatted its own', () => {
    expect(offenders('New.tsx', 'new Date(0).toLocaleDateString()')).toBe(1);
    expect(offenders('Today.tsx', 'new Intl.DateTimeFormat() new Intl.DateTimeFormat() new Intl.DateTimeFormat()')).toBeGreaterThan(0);
  });
});
