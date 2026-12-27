import { useEffect, useRef, useState } from 'react';
import type { ApiClient, GameReview, Trap } from '../api/client';

const NONE: ReadonlyMap<number, Trap> = new Map();

/**
 * Asks why each capture that looks free is not (Step 10bq), one question at a time: the move on the
 * card first, then the ones after it, then the rest, so the answer is mostly there before the move
 * is. A question the engine cannot answer leaves its card as it was.
 */
export function useTraps(api: ApiClient, review: GameReview, position: number): ReadonlyMap<number, Trap> {
  const [found, setFound] = useState<{ review: GameReview; traps: ReadonlyMap<number, Trap> }>({ review, traps: NONE });
  const here = useRef(position);
  useEffect(() => {
    here.current = position;
  });
  useEffect(() => {
    let on = true;
    const left = new Set(review.moves.filter((m) => m.asks).map((m) => m.ply));
    async function ask() {
      while (on && left.size > 0) {
        const all = [...left].sort((a, b) => a - b);
        const ply = all.find((p) => p >= here.current - 1) ?? all[0];
        if (ply === undefined) {
          return;
        }
        left.delete(ply);
        const trap = await api.canTake(review.game.id, ply).catch(() => null);
        if (on && trap !== null) {
          setFound((old) => ({ review, traps: new Map(old.review === review ? old.traps : NONE).set(ply, trap) }));
        }
      }
    }
    void ask();
    return () => {
      on = false;
    };
  }, [api, review]);
  return found.review === review ? found.traps : NONE;
}
