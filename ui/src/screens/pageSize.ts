// Long lists show 20, 50 or 100 rows at a time (Step 10bj). One choice for every list, kept in the
// webview's store so it holds after a restart. What was open in a list, and how far it was scrolled,
// is kept for the open app: coming back from a game or a puzzle stands where the person left it.
import { type RefObject, useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore } from 'react';
import { useNavigationType } from 'react-router';

export const PAGE_SIZES = [20, 50, 100] as const;

const KEY = 'chess-coach.page-size';
/** The lists remembered while the app is open; the oldest go first. */
const KEPT = 50;

const listeners = new Set<() => void>();
const places = new Map<string, { rows: number; top: number }>();

function place(list: string, change: Partial<{ rows: number; top: number }>): void {
  const next = { rows: 0, top: 0, ...places.get(list), ...change };
  places.delete(list);
  places.set(list, next);
  const oldest = places.keys().next();
  if (places.size > KEPT && !oldest.done) {
    places.delete(oldest.value);
  }
}

/** The number the person chose; 20 until they choose, and when the store cannot be read. */
export function pageSize(): number {
  try {
    const kept = Number(window.localStorage.getItem(KEY));
    return PAGE_SIZES.find((n) => n === kept) ?? PAGE_SIZES[0];
  } catch {
    return PAGE_SIZES[0];
  }
}

/** Another number starts every list again with one page of it. */
export function choosePageSize(size: number): void {
  try {
    window.localStorage.setItem(KEY, String(size));
  } catch {
    // the choice just is not remembered
  }
  places.clear();
  listeners.forEach((l) => l());
}

export function usePageSize(): number {
  return useSyncExternalStore((listener) => {
    listeners.add(listener);
    return () => listeners.delete(listener);
  }, pageSize);
}

/** A list opened from the menu starts at its top with one page. */
export function forgetPlaces(): void {
  places.clear();
}

/** How many rows `list` opens with: one page, or what was open when the person left it. */
export function rowsOf(list: string): number {
  return Math.max(pageSize(), places.get(list)?.rows ?? 0);
}

export function rememberRows(list: string, rows: number): void {
  place(list, { rows });
}

/** The open rows of a list whose rows are all here already, and a page more of them. */
export function useRows(list: string): [number, () => void] {
  const size = usePageSize();
  const now = `${list} ${String(size)}`;
  const [open, setOpen] = useState({ of: now, rows: rowsOf(list) });
  const rows = open.of === now ? open.rows : rowsOf(list);
  const more = () => {
    rememberRows(list, rows + size);
    setOpen({ of: now, rows: rows + size });
  };
  return [rows, more];
}

/** Tries `scroll` now and for up to two seconds, until it says the place is reached: the rows may still be loading. */
function reach(scroll: () => boolean): () => void {
  let tries = 0;
  // the first try is before the next picture is drawn, so nothing is seen to jump
  const frame = window.requestAnimationFrame(() => scroll());
  const timer = window.setInterval(() => {
    tries += 1;
    if (scroll() || tries >= 40) {
      window.clearInterval(timer);
    }
  }, 50);
  return () => {
    window.cancelAnimationFrame(frame);
    window.clearInterval(timer);
  };
}

/** The scroll place of a list that scrolls in a box of its own. Another list in the same box starts at its top. */
export function useKeptScroll<T extends HTMLElement>(list: string): RefObject<T | null> {
  const box = useRef<T>(null);
  const before = useRef<string | null>(null);
  useEffect(() => {
    const el = box.current;
    if (el === null) {
      return undefined;
    }
    const want = places.get(list)?.top ?? 0;
    if (before.current !== null && before.current !== list) {
      el.scrollTop = want;
    }
    before.current = list;
    const stop =
      want === 0
        ? () => undefined
        : reach(() => {
            el.scrollTop = want;
            return Math.abs(el.scrollTop - want) < 2;
          });
    const onScroll = () => place(list, { top: el.scrollTop });
    el.addEventListener('scroll', onScroll, { passive: true });
    // the person moved it on their own: their place counts from here on
    el.addEventListener('wheel', stop, { passive: true });
    return () => {
      stop();
      el.removeEventListener('scroll', onScroll);
      el.removeEventListener('wheel', stop);
    };
  }, [list]);
  return box;
}

/**
 * The same for a list that scrolls with the whole page. The page starts every new screen at its top
 * and does Back and Forward itself (`useScrollMemory`), so this one is for a link back to the list.
 */
export function useKeptPage(list: string): void {
  const type = useNavigationType();
  const opened = useRef(type === 'PUSH');
  // before the next picture: leaving the list must not write down the scroll of the screen after it
  useLayoutEffect(() => {
    const onScroll = () => place(list, { top: window.scrollY });
    window.addEventListener('scroll', onScroll, { passive: true });
    return () => window.removeEventListener('scroll', onScroll);
  }, [list]);
  useEffect(() => {
    const want = places.get(list)?.top ?? 0;
    const pushed = opened.current;
    // only when the list is opened: a filter taken on it leaves the page where it is
    opened.current = false;
    if (!pushed || want === 0) {
      return undefined;
    }
    const stop = reach(() => {
      window.scrollTo(0, want);
      return Math.abs(window.scrollY - want) < 2;
    });
    window.addEventListener('wheel', stop, { passive: true });
    return () => {
      stop();
      window.removeEventListener('wheel', stop);
    };
  }, [list]);
}
