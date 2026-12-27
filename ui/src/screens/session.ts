import { useSyncExternalStore } from 'react';

/**
 * What was finished since the app was opened (Step 10n): puzzle id -> solved. It lives in memory
 * only, so it starts again with every launch, and it is shared by the hub and the puzzle screen.
 */
const results = new Map<number, boolean>();
let snapshot = { done: 0, solved: 0 };
const listeners = new Set<() => void>();
/** Today's ten, remembered for the open app (see `rememberTen`). */
let ten: { day: string; ids: number[]; old: number } | null = null;

function publish(): void {
  snapshot = { done: results.size, solved: [...results.values()].filter(Boolean).length };
  listeners.forEach((l) => l());
}

/** A puzzle ended: right, or failed. The same puzzle counts once, by its last result. */
export function recordFinished(id: number, solved: boolean): void {
  results.set(id, solved);
  publish();
}

/** The puzzles that Start on the list walks through, in order, as they were when it was pressed (Steps 10bf, 10bj). */
let walk: number[] = [];

export function rememberWalk(ids: number[]): void {
  walk = ids;
}

export function walkIds(): number[] {
  return walk;
}

/** The help and the clock an endgame drill starts with; one choice for the Play page and the list. */
export interface DrillChoice {
  assist: string;
  custom: string[];
  clock: string;
}

/** A drill is there to learn from: all the help, until the player chooses less (Step 10bs). */
const ALL_HELP: DrillChoice = { assist: 'full', custom: [], clock: 'unlimited' };
let drillChoice = ALL_HELP;

export function chooseDrill(patch: Partial<DrillChoice>): void {
  drillChoice = { ...drillChoice, ...patch };
  listeners.forEach((l) => l());
}

export function useDrillChoice(): DrillChoice {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    () => drillChoice,
  );
}

/** Forget everything (a test starts from nothing). */
export function resetSession(): void {
  results.clear();
  ten = null;
  walk = [];
  drillChoice = ALL_HELP;
  publish();
}

export function hasFinished(id: number): boolean {
  return results.has(id);
}

/** How a puzzle ended in this visit: `true` solved, `false` failed, `undefined` not finished. */
export function resultOf(id: number): boolean | undefined {
  return results.get(id);
}

/**
 * Today's ten (Step 10ax): the day, and the puzzle ids in the order they were first shown. Answering a puzzle takes it out of what Today offers, so without this the
 * ten would shrink with every answer.
 */
/** The ten of `day` with how many of its first puzzles are old ones (reviews); `null` when not remembered. */
export function rememberedTen(day: string): { ids: number[]; old: number } | null {
  return ten?.day === day ? { ids: ten.ids, old: ten.old } : null;
}

export function rememberTen(day: string, ids: number[], old: number): void {
  ten = { day, ids, old };
}

export function useSession(): { done: number; solved: number } {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    () => snapshot,
  );
}
