import { type ReactNode, useEffect, useRef, useState } from 'react';
import { type ApiError, type GameCard, type GameSearchResult, toFailure } from '../api/client';
import { useApi } from '../api/context';
import { Icon } from '../look/icons';
import { Loading, Problem } from './Feedback';
import { textWithoutChip, textWithoutWord } from './removeChip';
import { More, PageSize } from './Paging';
import { rememberRows, rowsOf, usePageSize } from './pageSize';
import { getSearchText, setSearchText } from './searchStore';

/** The minutes east of UTC the browser reports, for date words such as "today". */
function utcOffset(): number {
  return -new Date().getTimezoneOffset();
}

/** The view is part of what is sent: a search in Study games always starts with the word `study`. */
export function withView(text: string, study: boolean, engine = false): string {
  if (engine) {
    return `engine games ${text}`.trim();
  }
  return study ? `study ${text}`.trim() : text;
}

interface Shown {
  readonly text: string;
  readonly result: GameSearchResult;
  readonly more: GameCard[];
}

/**
 * The cards that match the words in the bar, with a chip for each word the search understood and a
 * grey chip for each it did not (Step 10i). `text` is already debounced by the screen.
 */
export function SearchResults({
  text,
  study,
  engine = false,
  sort,
  deletes = 0,
  renderCard,
  onView,
}: {
  text: string;
  study: boolean;
  /** The games he played against the engine (Step 10k). */
  engine?: boolean;
  /** The key of the sort control; `newest` is the default. */
  sort: string;
  /** Goes up when a game was deleted: the search is read again. */
  deletes?: number;
  renderCard: (card: GameCard) => ReactNode;
  /** A typed word such as "study" can change the view; the screen follows. */
  onView: (view: 'own' | 'study' | 'engine') => void;
}) {
  const api = useApi();
  const size = usePageSize();
  // the list of these words, for the rows that were open when a game was opened from it
  const list = `search:${withView(text, study, engine)}:${sort}`;
  const [shown, setShown] = useState<Shown | null>(null);
  const [error, setError] = useState<ApiError | null>(null);
  const [all, setAll] = useState<number | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [loadingMore, setLoadingMore] = useState(false);
  const [attempt, setAttempt] = useState(0);
  const latest = useRef(0);
  const lastText = useRef<string | null>(null);
  const [removing, setRemoving] = useState(false);
  // the screen's onView changes on every render; the search must not run again because of it
  const followView = useRef(onView);
  useEffect(() => {
    followView.current = onView;
  });

  // every game in this view, for "12 of 282 games"
  useEffect(() => {
    let current = true;
    api
      .searchGames(withView('', study, engine), { offset: 0, limit: 1 }, utcOffset())
      .then((r) => current && setAll(r.total))
      .catch(() => current && setAll(null));
    return () => {
      current = false;
    };
  }, [api, study, engine, text, deletes]);

  // the search itself: an older answer never replaces a newer one
  useEffect(() => {
    const mine = (latest.current += 1);
    api
      .searchGames(withView(text, study, engine), { offset: 0, limit: rowsOf(list) }, utcOffset(), sort)
      .then((result) => {
        if (mine === latest.current) {
          setError(null);
          setShown({ text, result, more: [] });
          setNotice(null);
          // a typed view word moves the switch, but a click on the switch (same words) must win
          const typed = lastText.current !== text;
          lastText.current = text;
          const now = engine ? 'engine' : study ? 'study' : 'own';
          if (typed && result.view !== now) {
            followView.current(result.view === 'study' ? 'study' : result.view === 'engine' ? 'engine' : 'own');
          }
        }
      })
      .catch((thrown: unknown) => {
        if (mine === latest.current) {
          setError(toFailure(thrown).error);
        }
      });
  }, [api, text, study, engine, sort, attempt, deletes, list, size]);

  if (error !== null) {
    return <Problem error={error} onRetry={() => setAttempt((n) => n + 1)} />;
  }
  if (shown === null) {
    return <Loading what="the matching games" />;
  }
  const { result } = shown;
  const cards = [...result.cards, ...shown.more];

  async function remove(phrase: string) {
    if (removing) {
      return;
    }
    setNotice(null);
    setRemoving(true);
    const base = shown?.text ?? text;
    try {
      const next = await textWithoutChip(base, result, phrase, (t) =>
        api.searchGames(withView(t, study, engine), { offset: 0, limit: 1 }, utcOffset()),
      );
      if (getSearchText().trim() !== base) {
        // the person kept typing while this ran: their words win
      } else if (next === null) {
        setNotice(`Could not remove "${phrase}" on its own. Edit the words in the bar.`);
      } else {
        setSearchText(next);
      }
    } catch (thrown) {
      setError(toFailure(thrown).error);
    } finally {
      setRemoving(false);
    }
  }

  async function loadMore() {
    if (loadingMore) {
      return;
    }
    setLoadingMore(true);
    const mine = latest.current;
    try {
      const next = await api.searchGames(withView(shown?.text ?? text, study, engine), { offset: cards.length, limit: size }, utcOffset(), sort);
      if (mine !== latest.current) {
        return; // the words changed while this page was coming: it belongs to an old search
      }
      const have = new Set(cards.map((c) => c.id));
      const fresh = next.cards.filter((c) => !have.has(c.id));
      rememberRows(list, cards.length + fresh.length);
      setShown((s) => (s === null ? s : { ...s, more: [...s.more, ...fresh] }));
    } catch (thrown) {
      if (mine === latest.current) {
        setError(toFailure(thrown).error);
      }
    } finally {
      setLoadingMore(false);
    }
  }

  const chips = (
    <ul className="chips1" aria-label="What the search understood">
      {result.understood.map((phrase) => (
        <li key={`u:${phrase}`}>
          {phrase}
          <button type="button" aria-label={`Remove ${phrase}`} disabled={removing} onClick={() => void remove(phrase)}>
            <Icon name="close" />
          </button>
        </li>
      ))}
      {result.not_understood.map((word, i) => (
        <li key={`n:${word}:${String(i)}`} className="no1">
          not understood: {word}
          <button type="button" aria-label={`Remove ${word}`} onClick={() => setSearchText(textWithoutWord(shown.text, word))}>
            <Icon name="close" />
          </button>
        </li>
      ))}
    </ul>
  );
  // only the star was asked for: the page says how a game gets one (Step 10br)
  const noStars = result.understood.length === 1 && result.understood[0] === 'starred' && result.not_understood.length === 0;
  const hasChips = result.understood.length > 0 || result.not_understood.length > 0;
  const count = `${String(result.total)} of ${all === null ? String(result.total) : String(Math.max(all, result.total))} games`;

  return (
    <>
      {notice !== null && (
        <p role="status" className="gline">
          {notice}
        </p>
      )}
      <div className="ginfo">
        {hasChips ? chips : <span />}
        {result.total > 0 && (
          <>
            <p className="gcount" role="status">
              {count}
            </p>
            <PageSize />
          </>
        )}
      </div>
      {result.total === 0 ? (
        <section className="block gnone" aria-labelledby="empty-title">
          {noStars ? (
            <>
              <h2 id="empty-title">No game has a star yet</h2>
              <p>Press Star under a game, or in the three-dot menu of its review, and find it again here.</p>
            </>
          ) : (
            <>
              <h2 id="empty-title">No games match</h2>
              <p>
                Nothing matches <b>{shown.text}</b>
                {all === null ? '' : ` (${String(all)} games searched)`}.
              </p>
            </>
          )}
          <button type="button" className="btn quiet" onClick={() => setSearchText('')}>
            Clear search
          </button>
        </section>
      ) : (
        <>
          <ul className="block gl" aria-label={engine ? 'Engine games' : study ? 'Study games' : 'Matching games'}>
            {cards.map((c) => renderCard(c))}
          </ul>
          <More left={result.total - cards.length} busy={loadingMore} onMore={() => void loadMore()} />
        </>
      )}
    </>
  );
}
