import { describe, expect, it } from 'vitest';
import { spacedLabels } from './months';

const names = (...texts: string[]) => texts.map((text, i) => ({ i, text }));

describe('S10bi-11 month names under the progress chart', () => {
  // the first label starts at its game (it cannot hang left of the chart), so it reaches further right
  it('leaves out a month that would print on the first label (B-283)', () => {
    const at = [40, 76, 200];
    const shown = spacedLabels(names('Mar 26', 'May', 'Oct'), (i) => at[i] ?? 0, 40);
    expect(shown.map((m) => m.text)).toEqual(['Mar 26', 'Oct']);
  });

  it('keeps months that have room', () => {
    const at = [40, 100, 134];
    const shown = spacedLabels(names('Mar 26', 'May', 'Jun'), (i) => at[i] ?? 0, 40);
    expect(shown.map((m) => m.text)).toEqual(['Mar 26', 'May', 'Jun']);
    expect(shown.map((m) => m.start)).toEqual([true, false, false]);
  });
});
