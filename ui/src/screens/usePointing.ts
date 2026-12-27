// Which move is pointed at (Step 10bm). It starts only when the mouse itself moves onto a move and
// rests there a moment, so a card that changes under a still mouse never shows another move.
import { useCallback, useEffect, useRef, useState } from 'react';
import { AFTER_PRESS_PX } from '../look/pointedAt';

/** How long the mouse rests on a move before the board shows it. */
const REST_MS = 110;

/** The move button under an event, by its half-move number. */
function tileAt(target: EventTarget | null): number | null {
  const tile = target instanceof Element ? target.closest('[data-tile]') : null;
  return tile === null ? null : Number(tile.getAttribute('data-tile'));
}

/** Was the last thing the person did a key press? The focus then came by keyboard. */
function focusByKeys(el: Element, keys: boolean): boolean {
  try {
    return el.matches(':focus-visible');
  } catch {
    return keys;
  }
}

/** The pointed move's half-move number, and the way to forget it. */
export function usePointing(): [number | null, () => void] {
  const [pointed, setPointed] = useState<number | null>(null);
  const current = useRef<number | null>(null);
  const timer = useRef<{ ply: number; id: number } | null>(null);
  const stop = useCallback(() => {
    if (timer.current !== null) {
      window.clearTimeout(timer.current.id);
      timer.current = null;
    }
  }, []);
  const show = useCallback((ply: number | null) => {
    current.current = ply;
    setPointed(ply);
  }, []);
  const clear = useCallback(() => {
    stop();
    show(null);
  }, [stop, show]);
  useEffect(() => {
    let at = { x: -9, y: -9 };
    let held: { x: number; y: number } | null = null;
    let keys = false;
    const move = (e: MouseEvent) => {
      if (e.clientX === at.x && e.clientY === at.y) {
        return;
      }
      at = { x: e.clientX, y: e.clientY };
      if (held !== null) {
        if (Math.hypot(at.x - held.x, at.y - held.y) < AFTER_PRESS_PX) {
          return;
        }
        held = null;
      }
      const ply = tileAt(e.target);
      if (ply === null) {
        stop();
        // the gaps between the moves keep what is shown
        const inList = e.target instanceof Element && e.target.closest('[data-tiles]') !== null;
        if (current.current !== null && !inList) {
          show(null);
        }
      } else if (current.current !== null) {
        stop();
        show(ply);
      } else if (timer.current?.ply !== ply) {
        stop();
        timer.current = { ply, id: window.setTimeout(() => show(ply), REST_MS) };
      }
    };
    const press = (e: MouseEvent) => {
      held = { x: e.clientX, y: e.clientY };
      stop();
    };
    const leave = () => clear();
    const key = (e: KeyboardEvent) => {
      keys = e.key === 'Tab' || e.key.startsWith('Arrow') || keys;
    };
    const down = () => {
      keys = false;
    };
    const focus = (e: FocusEvent) => {
      const ply = tileAt(e.target);
      if (ply !== null && e.target instanceof Element && focusByKeys(e.target, keys)) {
        stop();
        show(ply);
      }
    };
    const blur = (e: FocusEvent) => {
      if (tileAt(e.target) !== null && tileAt(e.relatedTarget) === null) {
        clear();
      }
    };
    window.addEventListener('mousemove', move);
    window.addEventListener('click', press, true);
    window.addEventListener('mousedown', down, true);
    window.addEventListener('keydown', key, true);
    window.addEventListener('focusin', focus);
    window.addEventListener('focusout', blur);
    document.documentElement.addEventListener('mouseleave', leave);
    return () => {
      stop();
      window.removeEventListener('mousemove', move);
      window.removeEventListener('click', press, true);
      window.removeEventListener('mousedown', down, true);
      window.removeEventListener('keydown', key, true);
      window.removeEventListener('focusin', focus);
      window.removeEventListener('focusout', blur);
      document.documentElement.removeEventListener('mouseleave', leave);
    };
  }, [stop, show, clear]);
  return [pointed, clear];
}
