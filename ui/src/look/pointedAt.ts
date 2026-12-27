// What shows something on the board while the mouse is on it (a sentence, a move of a line) starts only when the mouse
// itself has come to it, as the coloured squares do (usePointing.ts). A card that changes under a still mouse sends
// "enter" too, WebKit even "move", always at the place where the mouse has been all along.
import type { PointerEvent } from 'react';

/** After a press the mouse has to move this far before anything is shown again. */
export const AFTER_PRESS_PX = 8;

/** Where the mouse was last seen, and where it pressed when it has not left that spot yet. */
let seen = { x: -9, y: -9 };
let pressed: { x: number; y: number } | null = null;
/** What came to lie under the mouse while it stood still. */
let under: EventTarget | null = null;

function nearPress(x: number, y: number): boolean {
  return pressed !== null && Math.hypot(x - pressed.x, y - pressed.y) < AFTER_PRESS_PX;
}

// on the window and not caught on the way down, so that what was pointed at hears of a move before its place is kept
window.addEventListener('pointermove', (e) => {
  seen = { x: e.clientX, y: e.clientY };
  if (!nearPress(seen.x, seen.y)) {
    pressed = null;
  }
});
window.addEventListener(
  'click',
  (e) => {
    pressed = { x: e.clientX, y: e.clientY };
  },
  true,
);

function atRest(e: PointerEvent): boolean {
  if (e.clientX === 0 && e.clientY === 0) {
    // no place: a program sent it, not the mouse
    return false;
  }
  return (e.clientX === seen.x && e.clientY === seen.y) || nearPress(e.clientX, e.clientY);
}

/** The mouse came to something, or it came to lie under the mouse: only the first shows it. */
export function pointerEnters(e: PointerEvent, show: () => void): void {
  under = atRest(e) ? e.currentTarget : null;
  if (under === null) {
    show();
  }
}

/** The mouse moved on it: what had come to lie under it shows itself now. */
export function pointerMoves(e: PointerEvent, show: () => void): void {
  if (under === e.currentTarget && !atRest(e)) {
    under = null;
    show();
  }
}

/** The mouse went away from it, or it from the mouse. */
export function pointerLeaves(hide: () => void): void {
  under = null;
  hide();
}
