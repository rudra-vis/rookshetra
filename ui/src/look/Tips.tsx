// The app's own hover bubble (Step 10bm), in place of the system's. Any element with `data-tip`
// gets it: after a short rest of the mouse, at once on the way to a neighbour, on keyboard focus,
// gone with Esc or a press. It never stands over the thing itself and never outside the window.
import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';

const REST_MS = 500;
/** Back on a neighbour within this long after a bubble: shown at once. */
const AGAIN_MS = 300;
const GAP = 8;
const EDGE = 4;
const ID = 'app-tip';

interface Box {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

/** Above the thing and in its middle; below it when there is no room above; always inside the window. */
export function placeTip(target: Box, size: { width: number; height: number }, view: { width: number; height: number }): { left: number; top: number } {
  const middle = (target.left + target.right) / 2 - size.width / 2;
  const left = Math.max(EDGE, Math.min(middle, view.width - size.width - EDGE));
  const above = target.top - GAP - size.height;
  const top = above >= EDGE ? above : Math.min(target.bottom + GAP, view.height - size.height - EDGE);
  return { left: Math.round(left), top: Math.round(top) };
}

const tipped = (el: Element | null) => el?.closest<HTMLElement>('[data-tip]') ?? null;

export function Tips() {
  const [shown, setShown] = useState<{ el: HTMLElement; text: string } | null>(null);
  const [place, setPlace] = useState<{ left: number; top: number } | null>(null);
  const box = useRef<HTMLDivElement>(null);

  useEffect(() => {
    let current: HTMLElement | null = null;
    let waiting: HTMLElement | null = null;
    let timer = 0;
    let gone = -AGAIN_MS;
    let keys = false;
    const stop = () => {
      window.clearTimeout(timer);
      waiting = null;
    };
    const hide = () => {
      stop();
      if (current !== null) {
        current.removeAttribute('aria-describedby');
        current = null;
        gone = performance.now();
        setShown(null);
        setPlace(null);
      }
    };
    const show = (el: HTMLElement) => {
      stop();
      const text = el.getAttribute('data-tip') ?? '';
      if (current !== null && current !== el) {
        current.removeAttribute('aria-describedby');
      }
      if (text === '' || !el.isConnected) {
        hide();
        return;
      }
      current = el;
      el.setAttribute('aria-describedby', ID);
      setShown({ el, text });
    };
    const ask = (el: HTMLElement, after: number) => {
      if (el === current || el === waiting) {
        return;
      }
      if (current !== null || performance.now() - gone < AGAIN_MS) {
        show(el);
        return;
      }
      stop();
      waiting = el;
      timer = window.setTimeout(() => show(el), after);
    };
    const move = (e: MouseEvent) => {
      // a disabled button sends no events of its own, so the thing under the pointer is asked for
      const under = typeof document.elementFromPoint === 'function' ? document.elementFromPoint(e.clientX, e.clientY) : null;
      const el = tipped(under ?? (e.target instanceof Element ? e.target : null));
      if (el === null) {
        hide();
      } else {
        ask(el, REST_MS);
      }
    };
    const focus = (e: FocusEvent) => {
      const el = e.target instanceof Element ? tipped(e.target) : null;
      let visible = keys;
      try {
        visible = e.target instanceof Element && e.target.matches(':focus-visible');
      } catch {
        // the selector is not known here: the last key decides
      }
      if (el !== null && visible) {
        show(el);
      }
    };
    const key = (e: KeyboardEvent) => {
      keys = true;
      if (e.key === 'Escape') {
        hide();
      }
    };
    const press = () => {
      keys = false;
      hide();
    };
    window.addEventListener('mousemove', move);
    window.addEventListener('mousedown', press, true);
    window.addEventListener('keydown', key, true);
    window.addEventListener('focusin', focus);
    window.addEventListener('focusout', hide);
    window.addEventListener('scroll', hide, true);
    window.addEventListener('wheel', hide, { passive: true });
    document.documentElement.addEventListener('mouseleave', hide);
    return () => {
      hide();
      window.removeEventListener('mousemove', move);
      window.removeEventListener('mousedown', press, true);
      window.removeEventListener('keydown', key, true);
      window.removeEventListener('focusin', focus);
      window.removeEventListener('focusout', hide);
      window.removeEventListener('scroll', hide, true);
      window.removeEventListener('wheel', hide);
      document.documentElement.removeEventListener('mouseleave', hide);
    };
  }, []);

  useLayoutEffect(() => {
    const el = box.current;
    if (shown === null || el === null) {
      return;
    }
    const size = el.getBoundingClientRect();
    setPlace(placeTip(shown.el.getBoundingClientRect(), size, { width: window.innerWidth, height: window.innerHeight }));
  }, [shown]);

  if (shown === null) {
    return null;
  }
  return createPortal(
    <div ref={box} id={ID} role="tooltip" className="tip" style={place === null ? { left: 0, top: 0, visibility: 'hidden' } : place}>
      {shown.text}
    </div>,
    document.body,
  );
}
