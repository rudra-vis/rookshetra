/** Which of the month names under the progress chart are drawn: none on top of another. */

export interface MonthName {
  /** The game the month starts with. */
  i: number;
  text: string;
}

export interface MonthLabel extends MonthName {
  /** Starts at its game instead of being centred on it: there is no room to its left. */
  start: boolean;
}

/** About how wide a letter of the chart label is, in pixels. */
const LETTER = 6.5;

/**
 * `x` gives a game's place in pixels and `left` where the chart starts. A label is never closer than
 * 34 px (52 px for one with a year) to the one before, nor on top of it.
 */
export function spacedLabels(names: MonthName[], x: (i: number) => number, left: number): MonthLabel[] {
  const shown: MonthLabel[] = [];
  let lastX = -100;
  let lastRight = -100;
  for (const { i, text } of names) {
    const wide = text.length * LETTER;
    const start = x(i) < left + 16;
    const from = start ? Math.max(left, x(i)) : x(i) - wide / 2;
    if (x(i) - lastX >= (text.length > 3 ? 52 : 34) && from >= lastRight + 6) {
      shown.push({ i, text, start });
      lastX = x(i);
      lastRight = from + wide;
    }
  }
  return shown;
}
