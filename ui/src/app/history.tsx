import { useEffect, useRef, useSyncExternalStore } from 'react';
import { useLocation, useNavigate, useNavigationType } from 'react-router';

/**
 * Where the person is in the history (Step 10aa): can they go back, can they go forward. The router
 * does not say, so the keys of the entries seen so far are kept in order in a small store: a push
 * drops whatever was ahead, a replace changes the entry in place, and a back or forward finds the
 * entry. The store is outside React so a render never reads or writes it.
 */
const stack: { keys: string[]; at: number } = { keys: [], at: -1 };
let snapshot = { canBack: false, canForward: false };
const listeners = new Set<() => void>();

function publish(): void {
  const next = { canBack: stack.at > 0, canForward: stack.at >= 0 && stack.at < stack.keys.length - 1 };
  if (next.canBack !== snapshot.canBack || next.canForward !== snapshot.canForward) {
    snapshot = next;
    listeners.forEach((l) => l());
  }
}

/** Starts the stack again (the app starting, and tests between cases). */
export function resetHistory(): void {
  stack.keys = [];
  stack.at = -1;
  publish();
}

/** The router numbers its entries (`history.state.idx`): after a reload the entries behind this one are still there. */
function entriesBehind(): number {
  const state: unknown = window.history.state;
  const idx = typeof state === 'object' && state !== null && 'idx' in state ? (state as { idx: unknown }).idx : 0;
  return typeof idx === 'number' && Number.isInteger(idx) && idx > 0 ? idx : 0;
}

function seen(key: string, type: 'PUSH' | 'POP' | 'REPLACE'): void {
  if (stack.at < 0) {
    // keys of entries not seen in this run are unknown; they only have to count
    const behind = entriesBehind();
    stack.keys = [...Array.from({ length: behind }, (_, i) => `earlier-${String(i)}`), key];
    stack.at = behind;
  } else if (stack.keys[stack.at] !== key) {
    if (type === 'PUSH') {
      stack.keys = [...stack.keys.slice(0, stack.at + 1), key];
      stack.at = stack.keys.length - 1;
    } else if (type === 'REPLACE') {
      stack.keys[stack.at] = key;
    } else {
      const found = stack.keys.indexOf(key);
      if (found >= 0) {
        stack.at = found;
      } else {
        stack.keys = [key];
        stack.at = 0;
      }
    }
  }
  publish();
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export function useHistoryStack(): { canBack: boolean; canForward: boolean } {
  const location = useLocation();
  const type = useNavigationType();
  useEffect(() => {
    seen(location.key, type);
  }, [location.key, type]);
  return useSyncExternalStore(subscribe, () => snapshot);
}

/** Back and Forward at the top of the menu on the left; Alt+Left, Alt+Right and the mouse's side buttons do the same. */
export function HistoryButtons() {
  const navigate = useNavigate();
  const { canBack, canForward } = useHistoryStack();
  // the handlers are set up once and read the current answer through a ref
  const can = useRef({ canBack, canForward });
  useEffect(() => {
    can.current = { canBack, canForward };
  });
  useEffect(() => {
    const go = (delta: -1 | 1) => {
      if (delta < 0 ? can.current.canBack : can.current.canForward) {
        void navigate(delta);
      }
    };
    function onKey(e: KeyboardEvent) {
      if (e.altKey && !e.ctrlKey && !e.metaKey && !e.shiftKey && (e.key === 'ArrowLeft' || e.key === 'ArrowRight')) {
        e.preventDefault();
        go(e.key === 'ArrowLeft' ? -1 : 1);
      }
    }
    function onMouse(e: MouseEvent) {
      // buttons 3 and 4 are the side buttons: the webview may also act on them, so the app takes them over
      if (e.button === 3 || e.button === 4) {
        e.preventDefault();
        if (e.type === 'mouseup') {
          go(e.button === 3 ? -1 : 1);
        }
      }
    }
    window.addEventListener('keydown', onKey);
    window.addEventListener('mousedown', onMouse);
    window.addEventListener('mouseup', onMouse);
    return () => {
      window.removeEventListener('keydown', onKey);
      window.removeEventListener('mousedown', onMouse);
      window.removeEventListener('mouseup', onMouse);
    };
  }, [navigate]);
  return (
    <div className="back" role="group" aria-label="History">
      <button type="button" aria-label="Go back" data-tip="Back (Alt+Left)" disabled={!canBack} onClick={() => void navigate(-1)}>
        ←
      </button>
      <button type="button" aria-label="Go forward" data-tip="Forward (Alt+Right)" disabled={!canForward} onClick={() => void navigate(1)}>
        →
      </button>
    </div>
  );
}

/** Where each history entry was scrolled to, by the router's key for it (the last 200). */
const scrolled = new Map<string, number>();

function remember(key: string, y: number): void {
  scrolled.delete(key);
  scrolled.set(key, y);
  if (scrolled.size > 200) {
    const oldest = scrolled.keys().next();
    if (!oldest.done) {
      scrolled.delete(oldest.value);
    }
  }
}

/**
 * A screen comes back as it was left (Step 10aa): going to a new screen starts at the top, going
 * back or forward returns to the scroll position that entry had. The content may still be loading,
 * so the scroll is tried again for up to two seconds until the page is long enough.
 */
export function useScrollMemory(): void {
  const location = useLocation();
  const type = useNavigationType();
  useEffect(() => {
    const key = location.key;
    const onScroll = () => remember(key, window.scrollY);
    window.addEventListener('scroll', onScroll, { passive: true });
    return () => window.removeEventListener('scroll', onScroll);
  }, [location.key]);
  useEffect(() => {
    if (type === 'PUSH') {
      window.scrollTo(0, 0);
      return undefined;
    }
    const want = scrolled.get(location.key) ?? 0;
    if (type !== 'POP' || want === 0) {
      return undefined;
    }
    let tries = 0;
    const timer = window.setInterval(() => {
      window.scrollTo(0, want);
      tries += 1;
      if (Math.abs(window.scrollY - want) < 2 || tries >= 40) {
        window.clearInterval(timer);
      }
    }, 50);
    return () => window.clearInterval(timer);
  }, [location.key, type]);
}
