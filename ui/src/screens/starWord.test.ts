import { describe, expect, it } from 'vitest';
import { asksForStars, toggleStars } from './starWord';

describe('the star in the search words (S10br-10)', () => {
  it('is on when the words ask for starred games only', () => {
    const table: Array<[string, boolean]> = [
      ['', false],
      ['starred', true],
      ['Starred lost', true],
      ['lost black starred', true],
      ['not starred', false],
      ['starred not starred', false],
      ['vs starred', false],
      ['vs starred starred', true],
      ['lost', false],
    ];
    for (const [text, on] of table) {
      expect(asksForStars(text), text).toBe(on);
    }
  });

  it('puts the word in or takes it out, and leaves every other word alone', () => {
    const table: Array<[string, string]> = [
      ['', 'starred'],
      ['lost black', 'lost black starred'],
      ['lost starred black', 'lost black'],
      ['starred', ''],
      ['not starred lost', 'lost starred'],
      ['not analysed', 'not analysed starred'],
      ['vs starred', 'vs starred starred'],
      ['vs starred starred', 'vs starred'],
    ];
    for (const [text, next] of table) {
      expect(toggleStars(text), text).toBe(next);
    }
  });
});
