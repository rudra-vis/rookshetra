import { useEffect, useMemo, useState } from 'react';
import type { ApiClient, ApiError, MapContext, MoveHistory, MoveMapView } from '../api/client';
import { toFailure } from '../api/client';

/** How long a position must stay in front of the person before the engine is asked (milliseconds). */
export const MAP_WAIT_MS = 300;

/** Where the move map of the position on the board is. */
export type MapState =
  | { status: 'off' }
  /** The position is new; the engine has not been asked yet (the first 300 ms). */
  | { status: 'waiting' }
  | { status: 'loading' }
  | { status: 'ready'; view: MoveMapView }
  /** Answered without a search: from this session's memory or from the saved maps. */
  | { status: 'cached'; view: MoveMapView }
  | { status: 'error'; error: ApiError };

// the moves are part of the key: after a repetition the same position scores differently
const positionKey = (fen: string, context: MapContext | undefined, told: string) => `${fen.split(' ').slice(0, 4).join(' ')}|${context?.ply ?? ''}|${told}`;

/**
 * Asks for the move map of `fen` once it has stayed in front of the person for `MAP_WAIT_MS`, and
 * stops the search when they move on or turn the map off. A map seen before in this session shows
 * at once, with no wait and no spinner.
 */
export function useMoveMap(api: ApiClient, fen: string, context: MapContext | undefined, enabled: boolean, history?: MoveHistory): [MapState, () => void] {
  const [attempt, setAttempt] = useState(0);
  // what the engine said (or is being asked), and which position it belongs to
  const [answer, setAnswer] = useState<{ key: string; state: MapState } | null>(null);
  const [seen, setSeen] = useState<ReadonlyMap<string, MoveMapView>>(new Map());
  const gameId = context?.game_id;
  const ply = context?.ply;
  const where = useMemo(() => (gameId === undefined || ply === undefined ? undefined : { game_id: gameId, ply }), [gameId, ply]);
  // one string for the history, so an equal one made again on a render asks nothing new
  const told = history === undefined ? '' : JSON.stringify(history);
  const past = useMemo(() => (told === '' ? undefined : (JSON.parse(told) as MoveHistory)), [told]);
  const key = positionKey(fen, where, told);
  const known = seen.get(key);
  const asking = enabled && known === undefined;
  const turn = `${key}#${attempt}`;

  // an answer belongs to the position it was given for: leaving it forgets it, so a quick step away
  // and back (inside the wait) shows the map from memory ('cached'), not the old 'ready'. This is
  // done while rendering, not in an effect's cleanup: a state change there counts as a nested update,
  // and after about 50 steps in a row React stopped with "Maximum update depth exceeded" (B-064).
  const [answerKey, setAnswerKey] = useState(key);
  if (answerKey !== key) {
    setAnswerKey(key);
    setAnswer(null);
  }

  useEffect(() => {
    if (!asking) {
      return undefined;
    }
    let current = true;
    let answered = false;
    let asked = false;
    const timer = setTimeout(() => {
      asked = true;
      setAnswer({ key: turn, state: { status: 'loading' } });
      api
        .moveMap(fen, where, past)
        .then((view) => {
          answered = true;
          if (current) {
            setSeen((old) => new Map(old).set(key, view));
            setAnswer({ key: turn, state: { status: view.cached ? 'cached' : 'ready', view } });
          }
        })
        .catch((thrown: unknown) => {
          answered = true;
          const { error } = toFailure(thrown);
          // a search stopped by this effect's own cleanup has `current` false and is not shown; one
          // stopped from outside (a stray cancel) leaves a message and the Try again button
          if (current) {
            setAnswer({ key: turn, state: { status: 'error', error } });
          }
        });
    }, MAP_WAIT_MS);
    return () => {
      current = false;
      clearTimeout(timer);
      if (asked && !answered) {
        // the person moved on: the engine stops searching a position nobody looks at
        api.cancelMoveMap().catch(() => undefined);
      }
    };
  }, [api, fen, where, past, key, turn, asking]);

  let state: MapState;
  if (!enabled) {
    state = { status: 'off' };
  } else if (answer?.key === turn) {
    // the answer for this very visit: a search ('ready') or the saved map ('cached')
    state = answer.state;
  } else if (known) {
    // seen before in this session: from memory at once
    state = { status: 'cached', view: known };
  } else {
    state = { status: 'waiting' };
  }
  return [state, () => setAttempt((n) => n + 1)];
}
