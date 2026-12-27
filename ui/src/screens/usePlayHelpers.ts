import { useEffect, useRef, useState } from 'react';
import { type ApiClient, type PlayState, type PlayThreat, toFailure } from '../api/client';

/**
 * Asks for the eval and the card of the position when the level has them and they are not there
 * yet (Step 10af). Each state of the game is asked once; returns true while the engine works.
 */
export function usePlayCard(api: ApiClient, game: PlayState, busy: boolean, update: (change: (game: PlayState) => PlayState) => void): boolean {
  const bar = game.helpers.includes('eval_bar') && game.eval === null;
  const card = game.helpers.includes('card') && game.card === null && game.moves.some((m) => !m.engine);
  const key = `${String(game.moves.length)}|${game.fen}|${game.helpers.join(',')}`;
  const wanted = (bar || card) && !busy ? key : null;
  const asked = useRef<string | null>(null);
  const [waiting, setWaiting] = useState<string | null>(null);
  useEffect(() => {
    if (wanted === null || asked.current === wanted) {
      return;
    }
    asked.current = wanted;
    setWaiting(wanted);
    api
      .playCard()
      .then((state) => {
        // only the eval and the card, and only while the game is still at the position asked about
        update((now) => (now.fen === state.fen && now.moves.length === state.moves.length ? { ...now, eval: state.eval, card: state.card } : now));
      })
      // an engine that cannot answer leaves the bar empty; the game itself says what is wrong
      .catch(() => undefined)
      .finally(() => setWaiting((now) => (now === wanted ? null : now)));
  }, [api, wanted, update]);
  return waiting !== null && waiting === wanted;
}

/** What Show threats has to show: the arrow, when there is one, and a line saying how it stands. */
export interface Threat {
  arrow: PlayThreat | null;
  line: string;
}

/**
 * The threat while Show threats is on and it is his turn. Only a real threat is drawn (Step 10al):
 * otherwise the line says there is none, so a missing arrow is never a puzzle.
 */
export function useThreat(api: ApiClient, game: PlayState, on: boolean): Threat {
  const key = on && game.my_turn && !game.in_check ? game.fen : null;
  const [found, setFound] = useState<{ key: string; threat: Threat } | null>(null);
  useEffect(() => {
    if (key === null) {
      return undefined;
    }
    let current = true;
    api
      .playThreats()
      .then((arrow) => {
        const line = arrow ? 'The arrow shows what the other side threatens.' : 'No threat right now.';
        if (current) {
          setFound({ key, threat: { arrow, line } });
        }
      })
      .catch((thrown: unknown) => {
        if (current) {
          setFound({ key, threat: { arrow: null, line: `Could not look for a threat: ${toFailure(thrown).error.message}` } });
        }
      });
    return () => {
      current = false;
    };
  }, [api, key]);
  if (on && game.my_turn && game.in_check) {
    return IN_CHECK;
  }
  if (key === null) {
    return NO_THREAT;
  }
  return found !== null && found.key === key ? found.threat : LOOKING;
}

const NO_THREAT: Threat = { arrow: null, line: '' };
const IN_CHECK: Threat = { arrow: null, line: 'Threats are not shown while you are in check.' };
const LOOKING: Threat = { arrow: null, line: 'Looking for a threat…' };
