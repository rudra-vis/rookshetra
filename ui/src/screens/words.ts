// Small helpers that turn data into plain words.

/** `1 game`, `2 games`. */
export function plural(n: number, one: string, many: string): string {
  return `${n} ${n === 1 ? one : many}`;
}

/** The line under "What lost your games", for `n` lost games that had such a move. */
export function lostText(n: number): string {
  if (n === 0) {
    return '';
  }
  return n === 1 ? 'The move that turned your one lost game.' : `The move that turned each of ${n.toLocaleString('en-US')} lost games.`;
}

function dayNumber(iso: string): number {
  const [y, m, d] = iso.split('-').map(Number);
  return Math.round(Date.UTC(y ?? 1970, (m ?? 1) - 1, d ?? 1) / 86_400_000);
}

/** Days from `today` to `due` (both `2026-11-17`); negative when overdue. */
export function daysUntil(today: string, due: string): number {
  return dayNumber(due) - dayNumber(today);
}

/** "today", "tomorrow", "in 3 days" or "2 days ago". */
export function whenText(today: string, due: string): string {
  const days = daysUntil(today, due);
  if (days === 0) {
    return 'today';
  }
  if (days === 1) {
    return 'tomorrow';
  }
  if (days > 1) {
    return `in ${days} days`;
  }
  return days === -1 ? 'yesterday' : `${-days} days ago`;
}

// One way to write a date: `14 Nov 2026`, with a time `14 Nov 2026, 21:14` (Step 10bi).

/** `17 Nov 2026` for `2026-11-17`. */
export function dayText(iso: string): string {
  const [y, m, d] = iso.split('-').map(Number);
  return new Date(Date.UTC(y ?? 1970, (m ?? 1) - 1, d ?? 1)).toLocaleDateString('en-GB', {
    day: 'numeric',
    month: 'short',
    year: 'numeric',
    timeZone: 'UTC',
  });
}

const two = (n: number): string => String(n).padStart(2, '0');

/** The laptop's own day of a moment in unix seconds, as `2026-12-22`. */
export function localDay(atSeconds: number): string {
  const d = new Date(atSeconds * 1000);
  return `${String(d.getFullYear())}-${two(d.getMonth() + 1)}-${two(d.getDate())}`;
}

/** `21:14`, the laptop's own time of a moment in unix seconds. */
export function clockText(atSeconds: number): string {
  const d = new Date(atSeconds * 1000);
  return `${two(d.getHours())}:${two(d.getMinutes())}`;
}

/** The day a game was played, in UTC so the list reads the same everywhere. */
export function gameDay(atSeconds: number): string {
  return dayText(new Date(atSeconds * 1000).toISOString().slice(0, 10));
}

/** `14 Nov 2026, 21:14`, the laptop's own day and time of a moment in unix seconds. */
export function momentText(atSeconds: number): string {
  return `${dayText(localDay(atSeconds))}, ${clockText(atSeconds)}`;
}

/** A line made elsewhere, with every `2026-11-12` in it written the one way. */
export function datedLine(line: string): string {
  return line.replace(/\b\d{4}-\d{2}-\d{2}\b/g, (day) => dayText(day));
}
