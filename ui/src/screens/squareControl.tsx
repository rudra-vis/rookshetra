import { useEffect, useMemo, useState } from 'react';
import { type ApiClient, type ApiError, type SquareControl, toFailure } from '../api/client';
import type { ControlLayer, ControlTint, ReachDot } from '../board/chessboard';

export type ControlState = { status: 'off' } | { status: 'loading' } | { status: 'ready'; view: SquareControl } | { status: 'error'; error: ApiError };

export interface ControlView {
  state: ControlState;
  /** What the board draws, or `null`. */
  layer: ControlLayer | null;
  /** By move (UCI), whether the moved piece is safe there; `undefined` while the layer is off. */
  safety: Record<string, boolean> | undefined;
}

/**
 * The tint of one square (Step 10ak): green when you cover it more, red when they do, deeper by the
 * margin (1, 2, 3 or more); yellow when both cover it equally; nothing when nobody covers it.
 */
export function tintOf(square: string, mine: number, theirs: number): ControlTint | null {
  if (mine === 0 && theirs === 0) {
    return null;
  }
  if (mine === theirs) {
    return { square, who: 'tie', step: 1 };
  }
  const by = Math.abs(mine - theirs);
  const step = by >= 3 ? 3 : by === 2 ? 2 : 1;
  return { square, who: mine > theirs ? 'mine' : 'theirs', step };
}

/** The layer's tints, rings and fix squares. */
export function layerOf(view: SquareControl): ControlLayer {
  return {
    tints: view.squares.flatMap((s) => {
      const tint = tintOf(s.square, s.mine, s.theirs);
      return tint ? [tint] : [];
    }),
    rings: view.threatened.map((t) => t.square),
    fixes: [...new Set(view.fixes.map((f) => f.to))],
  };
}

/** The picked piece's squares, each safe or not (the Review board takes no moves). */
export function controlDots(view: SquareControl, from: string): ReachDot[] {
  const dots = new Map<string, boolean>();
  for (const m of view.moves.filter((x) => x.uci.startsWith(from))) {
    const to = m.uci.slice(2, 4);
    dots.set(to, (dots.get(to) ?? true) && m.safe);
  }
  return [...dots].map(([square, safe]) => ({ square, capture: false, safe }));
}

/** The words for the square the pointer is on. */
export function controlText(view: SquareControl, square: string | null): string {
  const count = view.squares.find((s) => s.square === square);
  if (!count) {
    return view.threatened.length === 0
      ? 'Nothing of yours can be taken. Point at a square to count who covers it.'
      : `Ringed: ${view.threatened.map((t) => `your ${t.piece} on ${t.square}`).join(', ')} can be taken. Point at a square to count who covers it.`;
  }
  const hanging = view.threatened.find((t) => t.square === square);
  const fixes = [...new Set(view.fixes.filter((f) => f.to === square).map((f) => f.words))];
  return [`${count.square}: You ${String(count.mine)} · Them ${String(count.theirs)}.`, hanging ? `Your ${hanging.piece} can be taken.` : '', ...fixes.map((w) => `${w}.`)].filter((p) => p !== '').join(' ');
}

/** Asks for the layer of `fen` seen from `side` while it is on. It is counting only, so no wait. */
export function useSquareControl(api: ApiClient, fen: string, side: 'white' | 'black', on: boolean): ControlView {
  const key = on ? `${fen}|${side}` : null;
  const [answer, setAnswer] = useState<{ key: string; state: ControlState } | null>(null);
  useEffect(() => {
    if (key === null) {
      return undefined;
    }
    let current = true;
    api
      .squareControl(fen, side)
      .then((view) => current && setAnswer({ key, state: { status: 'ready', view } }))
      .catch((thrown: unknown) => current && setAnswer({ key, state: { status: 'error', error: toFailure(thrown).error } }));
    return () => {
      current = false;
    };
  }, [api, fen, side, key]);
  const state: ControlState = key === null ? { status: 'off' } : answer?.key === key ? answer.state : { status: 'loading' };
  const view = state.status === 'ready' ? state.view : null;
  const layer = useMemo(() => (view ? layerOf(view) : null), [view]);
  const safety = useMemo(() => (view ? Object.fromEntries(view.moves.map((m) => [m.uci, m.safe])) : undefined), [view]);
  return { state, layer, safety };
}

/** The line under the board while the layer is on: counts and words, and what counting misses. */
export function ControlLine({ state, square }: { state: ControlState; square: string | null }) {
  if (state.status === 'off') {
    return null;
  }
  return (
    <div className="control-area">
      <p className="map-hover" data-testid="control-hover" data-state={state.status} aria-live="polite">
        {state.status === 'ready' ? controlText(state.view, square) : state.status === 'error' ? state.error.message : 'Counting…'}
      </p>
      <p className="help">Green: you cover it more. Yellow: equal. Red: they do. Deeper means by more. Counting misses pins, forks, discovered attacks and mates; the move map looks deeper.</p>
    </div>
  );
}
