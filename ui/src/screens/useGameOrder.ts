import { useEffect, useState } from 'react';
import { useApi } from '../api/context';
import { withView } from './SearchResults';

/** Where a game stands in the list or search it was opened from (Step 10aa). */
export interface GameOrder {
  /** 1 for the first game of the list. */
  position: number;
  total: number;
  previous: number | null;
  next: number | null;
}

const PAGE = 50;
/** Looking further than this many pages (500 games) is not worth it: no Previous and Next then. */
const MAX_PAGES = 10;

/** The minutes east of UTC the browser reports, for date words such as "today". */
function utcOffset(): number {
  return -new Date().getTimezoneOffset();
}

/**
 * The order of the list the review was opened from, read with the same search call Games uses
 * (no second list on the backend). `list` is `null` when the review was not opened from a list:
 * then there is no order and nothing is shown.
 */
export function useGameOrder(gameId: number, list: { q: string; study: boolean; engine?: boolean } | null): GameOrder | null {
  const api = useApi();
  const q = list?.q ?? null;
  const study = list?.study ?? false;
  const engine = list?.engine ?? false;
  // the answer belongs to one game in one list; an answer for another is never shown
  const key = q === null ? null : `${String(gameId)}|${q}|${String(study)}|${String(engine)}`;
  const [answer, setAnswer] = useState<{ key: string; order: GameOrder | null } | null>(null);
  useEffect(() => {
    if (key === null || q === null) {
      return undefined;
    }
    let current = true;
    const done = (order: GameOrder | null) => current && setAnswer({ key, order });
    void (async () => {
      let before: number | null = null;
      for (let page = 0; page < MAX_PAGES; page += 1) {
        const result = await api.searchGames(withView(q, study, engine), { offset: page * PAGE, limit: PAGE }, utcOffset());
        const ids = result.cards.map((c) => c.id);
        const at = ids.indexOf(gameId);
        if (at >= 0) {
          let next: number | null = ids[at + 1] ?? null;
          if (next === null && (page + 1) * PAGE < result.total) {
            const more = await api.searchGames(withView(q, study, engine), { offset: (page + 1) * PAGE, limit: 1 }, utcOffset());
            next = more.cards[0]?.id ?? null;
          }
          done({ position: page * PAGE + at + 1, total: result.total, previous: ids[at - 1] ?? before, next });
          return;
        }
        before = ids[ids.length - 1] ?? before;
        if ((page + 1) * PAGE >= result.total) {
          break;
        }
      }
      done(null);
    })().catch(() => done(null));
    return () => {
      current = false;
    };
  }, [api, gameId, key, q, study, engine]);
  return key !== null && answer?.key === key ? answer.order : null;
}
