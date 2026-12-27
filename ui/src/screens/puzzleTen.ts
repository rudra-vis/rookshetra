import { useEffect, useState } from 'react';
import { useApi } from '../api/context';
import type { PuzzleList } from '../api/client';
import { rememberTen, rememberedTen, resultOf } from './session';

/** One of today's ten: solved or failed in this visit, answered before this visit (`done`), or still to do. */
export type Square = 'right' | 'wrong' | 'done' | '';

/** Today's ten (Step 10ax): the reviews Today offers (up to five) then the day's five new puzzles. */
export interface Ten {
  ids: number[];
  /** How many of the first ids are old ones. */
  old: number;
}

const idOf = (to: string): number | null => {
  const n = Number(to.replace('/puzzles/', ''));
  return Number.isInteger(n) ? n : null;
};

/**
 * Today's ten, read from Today once and then remembered for the open app, so answering a puzzle does
 * not take it out of the ten. `null` while it is read; an empty ten when Today cannot say (the hub
 * then falls back on what is waiting).
 */
export function useTen(list: PuzzleList): Ten | null {
  const api = useApi();
  const [ten, setTen] = useState<Ten | null>(() => rememberedTen(list.today));
  useEffect(() => {
    if (rememberedTen(list.today) !== null) {
      return undefined;
    }
    let active = true;
    const known = new Set(list.puzzles.map((p) => p.id));
    api.todayPage().then(
      (page) => {
        const old = page.steps.filter((s) => s.kind === 'review').map((s) => idOf(s.to));
        const fresh = page.new_puzzles?.ids ?? [];
        const reviews = old.filter((id): id is number => id !== null && known.has(id)).slice(0, 5);
        const ids = [...reviews, ...fresh.filter((id) => known.has(id))].slice(0, 10);
        if (ids.length > 0) {
          rememberTen(list.today, ids, reviews.length);
        }
        if (active) {
          setTen({ ids, old: reviews.length });
        }
      },
      () => active && setTen({ ids: [], old: 0 }),
    );
    return () => {
      active = false;
    };
  }, [api, list]);
  return ten;
}

/** The state of one puzzle of the ten. */
export function squareOf(id: number, list: PuzzleList): Square {
  const result = resultOf(id);
  if (result !== undefined) {
    return result ? 'right' : 'wrong';
  }
  const p = list.puzzles.find((x) => x.id === id);
  return p !== undefined && p.tried && !p.due_today ? 'done' : '';
}
