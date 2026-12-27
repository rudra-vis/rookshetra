/**
 * The last position a person looked at in each game (Step 10aa), kept in local storage as a
 * convenience: the app works without it (a blocked store just means every review starts at the
 * beginning). The newest 200 games are kept.
 */
const KEY = 'chess-coach.review-moves';
export const KEEP = 200;

type Entries = [number, number][];

function read(): Entries {
  try {
    const raw = window.localStorage.getItem(KEY);
    const parsed: unknown = raw === null ? [] : JSON.parse(raw);
    if (!Array.isArray(parsed)) {
      return [];
    }
    return parsed.filter((e): e is [number, number] => Array.isArray(e) && typeof e[0] === 'number' && typeof e[1] === 'number');
  } catch {
    return [];
  }
}

/** The position (plies played) last viewed in game `id`, or `null` when none is remembered. */
export function recallMove(id: number): number | null {
  const found = read().find(([game]) => game === id);
  return found ? found[1] : null;
}

/** Remembers `position` for game `id`; the oldest games past 200 are forgotten. */
export function rememberMove(id: number, position: number): void {
  const entries = read().filter(([game]) => game !== id);
  entries.push([id, position]);
  try {
    window.localStorage.setItem(KEY, JSON.stringify(entries.slice(-KEEP)));
  } catch {
    // the position just is not remembered
  }
}
