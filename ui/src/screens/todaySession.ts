import { useSyncExternalStore } from 'react';
import type { TodayStep } from '../api/client';

/**
 * The Start session walk (Step 10t): the steps of today, where it is, and whether it is over. It
 * lives in memory only (a restart starts the day again from the page, which is built from what is
 * stored), and the screens it opens are the ordinary ones.
 */
export interface TodaySession {
  steps: TodayStep[];
  /** The step being done, from 0. */
  at: number;
  done: boolean;
  /** "8 reviews, 5 new puzzles, 1 game", said on the done screen. */
  summary: string;
}

let current: TodaySession | null = null;
const listeners = new Set<() => void>();

function set(next: TodaySession | null): void {
  current = next;
  listeners.forEach((l) => l());
}

/** Begins a session at its first step; the caller opens that step's address. */
export function startSession(steps: TodayStep[], summary: string): void {
  set({ steps, at: 0, done: false, summary });
}

/** Moves to the next step and returns its address, or ends the session and returns `null`. */
export function nextStep(): string | null {
  if (current === null || current.done) {
    return null;
  }
  const at = current.at + 1;
  const step = current.steps[at];
  if (step === undefined) {
    set({ ...current, done: true });
    return null;
  }
  set({ ...current, at });
  return step.to;
}

/** Leaves the session without finishing it, or clears the done screen. */
export function endSession(): void {
  set(null);
}

export function useTodaySession(): TodaySession | null {
  return useSyncExternalStore(
    (listener) => {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    () => current,
  );
}
