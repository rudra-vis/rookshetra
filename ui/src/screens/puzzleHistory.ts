import type { DrillView, PuzzleList, PuzzleSummary } from '../api/client';
import { type Chosen, matches, statesOf } from './puzzleFilter';
import { clockText, dayText, localDay } from './words';

/** What the list knows about one puzzle or endgame: how its last try went, and what it is searched by. */
export interface Tried {
  state: 'new' | 'solved' | 'wrong';
  /** When the last try ended; `null` for a new one and for tries from before times were kept. */
  at: number | null;
  /** The stored day of the last try. */
  day: string | null;
  dueToday: boolean;
  /** When its game was played, as text that sorts by time; empty when not known. */
  game: string;
  /** The opponent, the opening and the kind of mistake. */
  words: string;
  /** The puzzle's number; an endgame has none. */
  number: number | null;
}

/** What kind of mistake a puzzle comes from, in his words. */
export function kindOf(p: PuzzleSummary, list: PuzzleList): string {
  if (p.kind === 'punish') {
    return 'Punish it';
  }
  const group = list.reasons.find((r) => p.groups.includes(r.key));
  return group?.label ?? (p.kind === 'missed_win' ? 'Missed a win' : 'Puzzle');
}

export function puzzleTried(p: PuzzleSummary, list: PuzzleList): Tried {
  return {
    state: p.state as Tried['state'],
    at: p.last_at,
    day: p.last_day,
    // a new puzzle waits, it is not "due"
    dueToday: p.due_today && p.state !== 'new',
    game: p.played_at === null ? '' : `${String(p.played_at).padStart(12, '0')} ${String(p.game_id).padStart(12, '0')}`,
    words: `${p.opponent} ${p.family} ${kindOf(p, list)}`,
    number: p.id,
  };
}

export function drillTried(d: DrillView): Tried {
  return {
    state: d.state as Tried['state'],
    at: d.last_at,
    day: null,
    dueToday: d.due && d.state !== 'new',
    game: `${d.date} ${String(d.game_id).padStart(12, '0')}`,
    words: `${d.opponent} ${d.opening} endgame`,
    number: null,
  };
}

/** The day of the last try: the laptop's own day when there is a time. */
export function dayOf(t: Tried): string | null {
  return t.at === null ? t.day : localDay(t.at);
}

const STATE_WORDS = { new: 'New', solved: 'Solved', wrong: 'Got wrong' } as const;

/** "Solved, 22 Dec 2026, 21:14"; an old try has no time, and none is made up. */
export function stateLine(t: Tried): string {
  const day = dayOf(t);
  return [STATE_WORDS[t.state], day === null ? null : dayText(day), t.at === null ? null : clockText(t.at)].filter((part) => part !== null).join(', ');
}

function addDays(iso: string, days: number): string {
  const [y, m, d] = iso.split('-').map(Number);
  return new Date(Date.UTC(y ?? 1970, (m ?? 1) - 1, (d ?? 1) + days)).toISOString().slice(0, 10);
}

const MONTHS = ['jan', 'feb', 'mar', 'apr', 'may', 'jun', 'jul', 'aug', 'sep', 'oct', 'nov', 'dec'];
const MONTH = '(january|february|march|april|may|june|july|august|september|october|november|december|jan|feb|mar|apr|jun|jul|aug|sept|sep|oct|nov|dec)';

/** The days the words ask for: from the first to the last of them, or a day, month or year as typed. */
interface Wanted {
  from: string;
  to: string;
  /** Only the parts that were typed: "20 dec" is that day in any year. */
  parts: { year: number | null; month: number | null; day: number | null } | null;
}

/** Takes the dates out of the typed words; what is left is searched as words. */
function datesIn(text: string, today: string): { rest: string; dates: Wanted[] } {
  const dates: Wanted[] = [];
  const monthOf = (name: string) => MONTHS.indexOf(name.slice(0, 3)) + 1;
  const DAY = `(\\d{1,2})(?:st|nd|rd|th)?\\s+${MONTH}(?:\\s+(\\d{4}))?`;
  const onDay = (d: string | undefined, m: string | undefined, year: number) => new Date(Date.UTC(year, monthOf(m ?? '') - 1, Number(d))).toISOString().slice(0, 10);
  // with no year it starts on the last such day ("28 dec" typed on 3 January was a week ago) and ends on the first one after that
  const between = ([, d1, m1, y1, d2, m2, y2]: string[]): Wanted => {
    const now = Number(today.slice(0, 4));
    const from = y1 ? onDay(d1, m1, Number(y1)) : onDay(d1, m1, now) > today ? onDay(d1, m1, now - 1) : onDay(d1, m1, now);
    const start = Number(from.slice(0, 4));
    return days(from, y2 ? onDay(d2, m2, Number(y2)) : onDay(d2, m2, start) < from ? onDay(d2, m2, start + 1) : onDay(d2, m2, start));
  };
  const parts = (d: string | null, m: string | undefined, y: string | undefined): Wanted => ({ from: '', to: '', parts: { year: y ? Number(y) : null, month: monthOf(m ?? ''), day: d === null ? null : Number(d) } });
  const days = (from: string, to: string): Wanted => ({ from, to, parts: null });
  let rest = text;
  const take = (pattern: string, read: (m: string[]) => Wanted) => {
    rest = rest.replace(new RegExp(`\\b${pattern}\\b`, 'g'), (...found: string[]) => {
      dates.push(read(found));
      return ' ';
    });
  };
  take('(?:in\\s+)?(?:the\\s+)?last\\s+(\\d{1,3})\\s+days?', ([, n]) => days(addDays(today, 1 - Number(n)), today));
  take('today', () => days(today, today));
  take('yesterday', () => days(addDays(today, -1), addDays(today, -1)));
  // "10 dec to 12 dec", "between 10 dec and 12 dec"
  take(`(?:between\\s+|from\\s+)?${DAY}\\s*(?:to|and|-)\\s*${DAY}`, between);
  take(DAY, ([, d, m, y]) => parts(d ?? null, m, y));
  take(`${MONTH}\\s+(\\d{4})`, ([, m, y]) => parts(null, m, y));
  take(`${MONTH}\\s+(\\d{1,2})(?:st|nd|rd|th)?(?:\\s+(\\d{4}))?`, ([, m, d, y]) => parts(d ?? null, m, y));
  take(MONTH, ([, m]) => parts(null, m, undefined));
  return { rest, dates };
}

function isOn(iso: string, want: Wanted): boolean {
  if (want.parts === null) {
    return iso >= want.from && iso <= want.to;
  }
  const { year, month, day } = want.parts;
  const [y, m, d] = iso.split('-').map(Number);
  return (year === null || year === y) && (month === null || month === m) && (day === null || day === d);
}

function searchKeeps(t: Tried, text: string, today: string): boolean {
  const { rest, dates } = datesIn(text.toLowerCase(), today);
  const day = dayOf(t);
  if (dates.some((want) => day === null || !isOn(day, want))) {
    return false;
  }
  const left = rest.trim();
  // "12", "#12" or "puzzle 12" is the puzzle with that number
  const number = /^(?:puzzle\s+|#)?(\d+)$/.exec(left);
  if (number) {
    return t.number === Number(number[1]);
  }
  const words = t.words.toLowerCase();
  return left.split(/\s+/).every((word) => words.includes(word));
}

/** Whether the state chips (any of them) and the search words keep this one. */
export function keeps(t: Tried, chosen: Chosen, today: string): boolean {
  const states = statesOf(chosen);
  const state = states.length === 0 || states.some((s) => (s === 'due' ? t.dueToday && t.state !== 'new' : t.state === s));
  return state && (chosen.q === null || searchKeeps(t, chosen.q, today));
}

/** The ways to order the list (Step 10bj); every one of them works on every puzzle and endgame. */
export const ORDERS = [
  { value: '', name: 'Usual order' },
  { value: 'newest-game', name: 'Newest game first' },
  { value: 'oldest-game', name: 'Oldest game first' },
  { value: 'last', name: 'Last tried first' },
] as const;

const byText = (a: string, b: string): number => (a < b ? -1 : a > b ? 1 : 0);

/** The order asked for. A row with no game date, or not tried yet, comes after those that have one. */
export function inOrder<T>(rows: T[], order: string | null, of: (row: T) => Tried): T[] {
  const sorted = (key: (t: Tried) => string, way: 1 | -1) => {
    const known = rows.filter((r) => key(of(r)) !== '').sort((a, b) => way * byText(key(of(a)), key(of(b))));
    return [...known, ...rows.filter((r) => key(of(r)) === '')];
  };
  switch (order) {
    case 'newest-game':
      return sorted((t) => t.game, -1);
    case 'oldest-game':
      return sorted((t) => t.game, 1);
    case 'last':
      // within a day a try with no time comes after those with one
      return sorted((t) => (dayOf(t) === null ? '' : `${dayOf(t) ?? ''} ${String(t.at ?? 0).padStart(12, '0')}`), -1);
    default:
      return rows;
  }
}

/** The rows a choice keeps, in its order. In the usual order the wrong ones stand before the new ones, and those before the solved. */
function chosenRows<T>(rows: T[], chosen: Chosen, today: string, of: (row: T) => Tried): T[] {
  const kept = rows.filter((r) => keeps(of(r), chosen, today));
  if (chosen.order !== null || statesOf(chosen).length < 2) {
    return inOrder(kept, chosen.order, of);
  }
  const having = (state: Tried['state']) => kept.filter((r) => of(r).state === state);
  return [...inOrder(having('wrong'), 'last', of), ...having('new'), ...having('solved')];
}

/** The puzzles the whole choice keeps, in the order it asks for. */
export function chosenPuzzles(list: PuzzleList, chosen: Chosen, today: string): PuzzleSummary[] {
  return chosenRows(
    list.puzzles.filter((p) => matches(p, chosen)),
    chosen,
    today,
    (p) => puzzleTried(p, list),
  );
}

export function chosenDrills(drills: DrillView[], chosen: Chosen, today: string): DrillView[] {
  return chosenRows(drills, chosen, today, drillTried);
}

/** The laptop's day now: the list's "today" is the day the person sees on their clock. */
export const todayHere = (): string => localDay(Date.now() / 1000);
