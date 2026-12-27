// Step 10bj: two things no screen does on its own any more.
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';

const SRC = join(import.meta.dirname, '..');

/** Every file of the app itself: no tests, and not the fake client's side of the wire. */
const FILES = readdirSync(SRC, { recursive: true, encoding: 'utf8' }).filter((name) => /\.tsx?$/.test(name) && !/\.test\.tsx?$/.test(name) && !name.startsWith('api/') && !name.startsWith('test-'));

const found = (what: RegExp, except: string[] = []) => FILES.filter((name) => !except.includes(name) && what.test(readFileSync(join(SRC, name), 'utf8')));

/** A system drop-down takes every key while it is open: `Choose` is the app's own (S10bj-8). */
const SELECT = /<select\b/;
/** The clock as a file writes it ("1800+0"): `describeSpeed` writes it for people (S10bj-9). */
const RAW_CLOCK = /\.time_control\b/;

describe('one drop-down and one way to write a clock', () => {
  it('sees the files of the app', () => {
    expect(FILES.length).toBeGreaterThan(80);
    expect(FILES).toContain('screens/PuzzleList.tsx');
  });

  it('S10bj-8: no screen has a system drop-down', () => {
    expect(found(SELECT)).toEqual([]);
    expect(SELECT.test('<select aria-label="Order">')).toBe(true);
  });

  it('S10bj-9: only the time a move took is worked out from the raw clock', () => {
    expect(found(RAW_CLOCK, ['screens/cardFacts.ts'])).toEqual([]);
    expect(RAW_CLOCK.test('{g.time_control} · {g.result}')).toBe(true);
  });
});
