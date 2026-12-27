import { useEffect, useState, type ReactNode } from 'react';
import { Icon } from './icons';

/** One thing the tour shows: a picture, a heading (with its key), a few words, and what to ring on the real screen. */
export interface TourStep {
  h: string;
  p: string;
  /** The key that does it, shown next to the heading. */
  k?: string;
  /** What the step looks like: a piece of a board, an icon row. */
  pic: ReactNode;
  /** A CSS selector of the real thing to put a ring around while this step is open. */
  at?: string;
}

/**
 * "How this works" (docs/design/step-10ax): a small tour, one thing at a time, with a picture and a
 * ring around the real thing. The arrow keys go back and forward, Esc closes it.
 */
export function Tour({ steps, onClose }: { steps: TourStep[]; onClose: () => void }) {
  const [at, setAt] = useState(0);
  const step = steps[Math.min(at, steps.length - 1)];
  const last = at >= steps.length - 1;
  const selector = step?.at;

  useEffect(() => {
    if (!selector) {
      return undefined;
    }
    // the first one that is on show (a layout may hold the same thing twice); else the first
    const all = Array.from(document.querySelectorAll<HTMLElement>(selector));
    const found = all.find((x) => x.offsetParent !== null) ?? all[0];
    found?.classList.add('spot');
    return () => found?.classList.remove('spot');
  }, [selector]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.stopPropagation();
        onClose();
      } else if (e.key === 'ArrowRight' || e.key === 'ArrowLeft') {
        const next = at + (e.key === 'ArrowRight' ? 1 : -1);
        if (next >= 0 && next < steps.length) {
          setAt(next);
        }
        e.preventDefault();
        e.stopPropagation();
      }
    };
    document.addEventListener('keydown', onKey, true);
    return () => document.removeEventListener('keydown', onKey, true);
  }, [at, steps.length, onClose]);

  if (!step) {
    return null;
  }
  return (
    <aside className="how" aria-label="How this works">
      <header>
        <span>How this works</span>
        <button type="button" className="ic" aria-label="Close" onClick={onClose}>
          <Icon name="close" />
        </button>
      </header>
      <div className="show">{step.pic}</div>
      <div className="body">
        <h2>
          {step.h}
          {step.k !== undefined && <> <kbd>{step.k}</kbd></>}
        </h2>
        <p>{step.p}</p>
        <div className="steps">
          <div className="dots" role="group" aria-label="Steps">
            {steps.map((s, i) => (
              <button key={s.h} type="button" aria-label={`${String(i + 1)} of ${String(steps.length)}: ${s.h}`} data-tip={s.h} aria-current={i === at ? 'step' : undefined} onClick={() => setAt(i)} />
            ))}
          </div>
          {at > 0 && (
            <button type="button" className="btn quiet" onClick={() => setAt(at - 1)}>
              Back
            </button>
          )}
          <button type="button" className="btn main" onClick={() => (last ? onClose() : setAt(at + 1))}>
            {last ? 'Done' : 'Next'}
          </button>
        </div>
      </div>
    </aside>
  );
}
