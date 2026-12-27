import type { PuzzleSummary } from '../api/client';

/** What the hub has chosen to keep (Step 10o, 10s, 10ax); it is in the address, so Next and Back keep it. */
export interface Chosen {
  theme: string | null;
  family: string | null;
  phase: string | null;
  /** A weakness group of the Progress page (Step 10s), such as `reason:ignored_threat`. */
  group: string | null;
  /** `punish` keeps only the Punish it puzzles. */
  kind: string | null;
  /** Only the puzzles not solved yet. */
  fresh: boolean;
  /** The grid of all puzzles is open (also true whenever a filter is chosen). */
  all: boolean;
  /** `endgames` shows the endgame drills in the list; puzzles otherwise (Step 10bf). */
  view: string | null;
  /** `new`, `solved`, `wrong` or `due`, or more than one of them: `wrong,new` (Step 10bj). */
  state: string | null;
  /** The words of the search box. */
  q: string | null;
  /** `newest-game`, `oldest-game` or `last` (the last tried first); the usual order otherwise. */
  order: string | null;
}

export const NOTHING: Chosen = { theme: null, family: null, phase: null, group: null, kind: null, fresh: false, all: false, view: null, state: null, q: null, order: null };

export function filterOf(params: URLSearchParams): Chosen {
  return {
    theme: params.get('theme'),
    family: params.get('family'),
    phase: params.get('phase'),
    group: params.get('group'),
    kind: params.get('kind'),
    fresh: params.get('fresh') === '1',
    all: params.get('all') === '1',
    view: params.get('view'),
    state: params.get('state'),
    q: params.get('q'),
    order: params.get('order'),
  };
}

/** The address part for `chosen`: `?group=reason%3Asilly&fresh=1`, or nothing. */
export function queryOf(chosen: Chosen): string {
  const parts: string[] = [];
  for (const [key, value] of Object.entries(chosen)) {
    if (typeof value === 'string') {
      parts.push(`${key}=${encodeURIComponent(value)}`);
    } else if (value === true) {
      parts.push(`${key}=1`);
    }
  }
  return parts.length === 0 ? '' : `?${parts.join('&')}`;
}

/** The address part of a puzzle opened by Start on the list: the choice, and that the walk goes on. */
export function walkQuery(chosen: Chosen): string {
  const query = queryOf(chosen);
  return query === '' ? '?walk=1' : `${query}&walk=1`;
}

/** Whether any filter is chosen (the open grid alone is not one). */
export function filtering(chosen: Chosen): boolean {
  return chosen.theme !== null || chosen.family !== null || chosen.phase !== null || chosen.group !== null || chosen.kind !== null || chosen.fresh || chosen.view !== null || chosen.state !== null || chosen.q !== null || chosen.order !== null;
}

/** The states chosen, each one of `new`, `solved`, `wrong` and `due`. */
export function statesOf(chosen: Chosen): string[] {
  return (chosen.state ?? '').split(',').filter((s) => s !== '');
}

/** The choice with one state more, or one less when it was chosen. */
export function withState(chosen: Chosen, state: string): string | null {
  const now = statesOf(chosen);
  const next = now.includes(state) ? now.filter((s) => s !== state) : [...now, state];
  return next.length === 0 ? null : next.join(',');
}

export function matches(p: PuzzleSummary, chosen: Chosen): boolean {
  return (
    (chosen.theme === null || p.themes.includes(chosen.theme)) &&
    (chosen.family === null || p.family === chosen.family) &&
    (chosen.phase === null || p.phase === chosen.phase) &&
    (chosen.group === null || p.groups.includes(chosen.group)) &&
    (chosen.kind === null || p.kind === chosen.kind) &&
    (!chosen.fresh || !p.ever_solved)
  );
}
