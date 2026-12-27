import { type FocusEvent, type KeyboardEvent, type ReactNode, useEffect, useRef } from 'react';
import type { BoardPicture } from '../api/client';
import { pointerEnters, pointerLeaves, pointerMoves } from './pointedAt';

/** How long each move stands on the board while a sentence plays its moves (Step 10br). */
export const FRAME_MS = 700;

/** The person asked the system for less motion: the board goes straight to the end. */
function still(): boolean {
  return typeof window.matchMedia === 'function' && window.matchMedia('(prefers-reduced-motion: reduce)').matches;
}

/**
 * A sentence that shows what it means on the board while it is pointed at, focused or pressed
 * (Step 10bq): "f3 threatens the knight on g4" puts back the position right after f3, with an arrow
 * to the knight. With a `film` it plays the moves between the position and the end of the sentence
 * one by one (Step 10br): `onFrame` hears which one, and `null` when it is over. Without either it is only its words.
 */
export function Shows({ picture, film = 0, onShow, onFrame, children }: { picture: BoardPicture | null; film?: number; onShow: (picture: BoardPicture | null) => void; onFrame?: (i: number | null) => void; children: ReactNode }) {
  const timer = useRef<ReturnType<typeof setInterval> | undefined>(undefined);
  // the card of another move takes this sentence away: its film must not go on under the new one
  useEffect(() => () => clearInterval(timer.current), []);
  const plays = film > 0 && onFrame !== undefined;
  if (picture === null && !plays) {
    return <>{children}</>;
  }
  const show = () => {
    if (!plays) {
      onShow(picture);
      return;
    }
    clearInterval(timer.current);
    if (still()) {
      onFrame(film - 1);
      return;
    }
    let at = 0;
    onFrame(at);
    timer.current = setInterval(() => {
      at += 1;
      if (at >= film - 1) {
        clearInterval(timer.current);
      }
      onFrame(Math.min(at, film - 1));
    }, FRAME_MS);
  };
  const hide = () => {
    clearInterval(timer.current);
    if (plays) {
      onFrame(null);
    } else {
      onShow(null);
    }
  };
  return (
    // a span and not a <button>: a sentence has to break across lines like the words around it
    <span
      className="shows"
      role="button"
      tabIndex={0}
      onPointerEnter={(e) => pointerEnters(e, show)}
      onPointerMove={(e) => pointerMoves(e, show)}
      onPointerLeave={() => pointerLeaves(hide)}
      onFocus={(e: FocusEvent) => {
        // from the keyboard only: coming back to the window gives a clicked sentence its focus back,
        // and that must not change the board under the player
        if (e.currentTarget.matches(':focus-visible')) {
          show();
        }
      }}
      onBlur={hide}
      onClick={show}
      onKeyDown={(e: KeyboardEvent) => {
        if (e.key === 'Enter' || e.key === ' ') {
          e.preventDefault();
          show();
        } else if (e.key === 'Escape') {
          hide();
        }
      }}
    >
      {children}
    </span>
  );
}
