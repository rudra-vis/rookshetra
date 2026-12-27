import { useEffect, useRef, useState } from 'react';
import { Link, useSearchParams } from 'react-router';
import { SearchBar } from './SearchBar';
import { SearchResults, withView } from './SearchResults';
import { FilterPanel } from './FilterPanel';
import { MomentFilters, MomentsView } from './Moments';
import { getSearchText, setSearchText, similarWords, useSearchState, withoutViewWords } from './searchStore';
import { useApi } from '../api/context';
import { type ApiError, type GameCard, type GameCardList, type MistakeCounts, type MomentFacets, type SearchFacets, toFailure } from '../api/client';
import { MiniBoard } from '../board/miniBoard';
import { Icon } from '../look/icons';
import { Pick, Pop } from '../look/Pop';
import { Art } from '../look/Sprite';
import { describeSpeed } from './clocks';
import { Loading, Problem } from './Feedback';
import { FetchStatus, FetchTop, useOnFetchDone } from './FetchGames';
import { More, PageSize } from './Paging';
import { pageSize, rememberRows, rowsOf, useKeptScroll, usePageSize } from './pageSize';
import { asksForStars, toggleStars } from './starWord';
import { useLoad } from './useLoad';
import './games.css';
import { gameDay } from './words';

const SITE = { lichess: 'Lichess', chesscom: 'Chess.com', file: 'PGN file', engine: 'Played here' } as const;

/** "Won", "Lost" or "Drew" from the user's side, or the plain score when the side is unknown. */
export function describeResult(g: { result: string; my_color: string | null }): string {
  if (g.result === '*') {
    return 'Unfinished';
  }
  if (g.result === '1/2-1/2') {
    return 'Drew';
  }
  if (g.my_color === null) {
    return g.result;
  }
  const whiteWon = g.result === '1-0';
  return whiteWon === (g.my_color === 'white') ? 'Won' : 'Lost';
}

/** The date of a card as exactly as it is known: a file may give only a year, a month or nothing. */
export function formatCardDate(card: Pick<GameCard, 'played_at' | 'date_precision'>): string {
  switch (card.date_precision) {
    case 'year':
      return gameDay(card.played_at).split(' ')[2] ?? '';
    case 'month':
      return gameDay(card.played_at).split(' ').slice(1).join(' ');
    case 'unknown':
      return 'No date';
    default:
      return gameDay(card.played_at);
  }
}

/** The mistake count (Inaccuracy, Mistake, Miss and Blunder together) and its breakdown for a hover. */
export function describeMistakes(m: MistakeCounts): { total: number; text: string; detail: string } {
  const total = m.inaccuracies + m.mistakes + m.misses + m.blunders;
  const detail = [
    `${String(m.inaccuracies)} inaccurac${m.inaccuracies === 1 ? 'y' : 'ies'}`,
    `${String(m.mistakes)} mistake${m.mistakes === 1 ? '' : 's'}`,
    `${String(m.misses)} miss${m.misses === 1 ? '' : 'es'}`,
    `${String(m.blunders)} blunder${m.blunders === 1 ? '' : 's'}`,
  ].join(' · ');
  return { total, text: `${String(total)} mistake${total === 1 ? '' : 's'}`, detail };
}


const STATE_TEXT = { analysed: 'Analysed', waiting: 'Waiting for analysis', failed: 'Analysis failed', older: 'Not analysed' } as const;
const RESULT_CLASS: Record<string, string> = { Won: 'rw', Lost: 'rl', Drew: 'rd' };

/** The file name at the end of a path the backend gave back. */
function fileName(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}

/** The two names of a game when no side is yours, else "against" the rival. */
function rivalOf(game: GameCard): string {
  return game.my_color === null ? `${game.white} vs ${game.black}` : game.my_color === 'white' ? game.black : game.white;
}

/** What the screen says after a delete: a site game stays deleted when new games are fetched. */
export function deletedNote(game: GameCard): string {
  const who = game.my_color === null ? `${game.white} vs ${game.black}` : `against ${rivalOf(game)}`;
  return `Deleted the game ${who}.${game.site_url === null ? '' : ' It stays deleted when you fetch new games.'}`;
}

/** One game as a tile: the last position, the result and accuracy, the words, and the game's own buttons. */
function Card({ game, onOpen, onDeleted, onStarred, from }: { game: GameCard; onOpen: (url: string) => void; onDeleted: (game: GameCard) => void; onStarred: () => void; from: string }) {
  const api = useApi();
  // the star shows at once; a list that is read again brings what is kept (Step 10br)
  const [star, setStar] = useState({ on: game.starred, read: game.starred });
  if (star.read !== game.starred) {
    setStar({ on: game.starred, read: game.starred });
  }
  const [asking, setAsking] = useState(false);
  const [saved, setSaved] = useState<string | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const result = describeResult(game);
  const rival = rivalOf(game);
  const named = game.my_color === null ? rival : `against ${rival}`;
  const speed = describeSpeed(game);
  const mistakes = game.mistakes === null ? null : describeMistakes(game.mistakes);
  const opening =
    game.opening_family === null
      ? game.opening_eco
      : game.opening_eco === null
        ? game.opening_family
        : `${game.opening_family} (${game.opening_eco})`;
  const ratings =
    game.my_color === null
      ? game.white_rating === null && game.black_rating === null
        ? null
        : `Ratings: White ${String(game.white_rating ?? '?')}, Black ${String(game.black_rating ?? '?')}`
      : (() => {
          const mine = game.my_color === 'white' ? game.white_rating : game.black_rating;
          const theirs = game.my_color === 'white' ? game.black_rating : game.white_rating;
          return mine === null && theirs === null ? null : `Ratings: you ${String(mine ?? '?')}, rival ${String(theirs ?? '?')}`;
        })();
  const side = game.my_color === 'black' ? 'black' : 'white';
  const similar = similarWords(game);
  const bothAccuracies =
    game.study && (game.white_accuracy !== null || game.black_accuracy !== null)
      ? `White ${game.white_accuracy === null ? '–' : `${String(Math.round(game.white_accuracy))}%`} · Black ${game.black_accuracy === null ? '–' : `${String(Math.round(game.black_accuracy))}%`}`
      : null;
  const moves = Math.ceil(game.plies / 2);

  async function download() {
    if (busy) {
      return;
    }
    setBusy(true);
    setProblem(null);
    try {
      setSaved(fileName(await api.savePgn(game.id)));
    } catch (thrown) {
      setProblem(toFailure(thrown).error.message);
    } finally {
      setBusy(false);
    }
  }

  async function mark() {
    if (busy) {
      return;
    }
    const on = !star.on;
    setBusy(true);
    setProblem(null);
    setStar({ ...star, on });
    try {
      await api.setStar(game.id, on);
      onStarred();
    } catch (thrown) {
      setStar({ ...star, on: !on });
      setProblem(toFailure(thrown).error.message);
    } finally {
      setBusy(false);
    }
  }

  async function remove() {
    if (busy) {
      return;
    }
    setBusy(true);
    setProblem(null);
    try {
      await api.deleteGame(game.id);
      onDeleted(game);
    } catch (thrown) {
      setAsking(false);
      setProblem(toFailure(thrown).error.message);
      setBusy(false);
    }
  }

  return (
    <li className={`gc${game.final_fen === null ? ' nopic' : ''}`} data-state={game.state}>
      {game.final_fen !== null && (
        <div className="gpic">
          <MiniBoard
            fen={game.final_fen}
            side={side}
            label={`Final position, seen from ${game.study ? 'White' : game.my_color === null ? 'White (your side is not known)' : `your side, ${side}`}`}
          />
        </div>
      )}
      <div className="ginf">
        <div className="ghd">
          <span className={`gres ${RESULT_CLASS[result] ?? 'ru'}`}>
            <i aria-hidden="true" />
            {result}
          </span>
          {game.accuracy !== null && (
            <span className="gacc">
              <b>{String(Math.round(game.accuracy))}%</b> accuracy
            </span>
          )}
        </div>
        <h3>
          <Link className="gopen" to={`/games/${String(game.id)}${from}`}>
            {game.my_color === null ? rival : <>against <b>{rival}</b></>}
          </Link>
        </h3>
        <p className="gmeta">
          {formatCardDate(game)} · {SITE[game.site]} · {String(moves)} {moves === 1 ? 'move' : 'moves'}
        </p>
        {game.from !== null && <p className="gmeta">{game.from}</p>}
        <ul className="gtags" aria-label="About this game">
          {opening !== null && <li>{opening}</li>}
          {speed !== null && <li>{speed}</li>}
          {game.study && <li>Study</li>}
          {game.engine && <li>Vs engine</li>}
          {game.played_with !== null && <li>{game.played_with}</li>}
          {!game.study && <li>{game.my_color === null ? 'Side unknown' : `You played ${game.my_color}`}</li>}
          {ratings !== null && <li>{ratings}</li>}
          {game.ending !== null && <li>{game.ending}</li>}
          {bothAccuracies !== null && <li>{bothAccuracies}</li>}
          {mistakes !== null && (
            <li data-tip={mistakes.detail}>
              {mistakes.text}
              <span className="visually-hidden"> ({mistakes.detail})</span>
            </li>
          )}
          <li className={`state-${game.state}`}>{STATE_TEXT[game.state]}</li>
        </ul>
        <p className="glinks">
          {game.site_url !== null && (
            <a
              className="site-link"
              href={game.site_url}
              target="_blank"
              rel="noreferrer"
              onClick={(e) => {
                e.preventDefault();
                onOpen(game.site_url ?? '');
              }}
            >
              Open on {SITE[game.site]}
            </a>
          )}
          {similar !== '' && (
            <button type="button" className="similar-link" onClick={() => setSearchText(similar, { focus: true })}>
              Find similar games
              <span className="visually-hidden"> to the game against {rival}</span>
            </button>
          )}
        </p>
      </div>
      {asking ? (
        <div className="gask" role="group" aria-label="Delete this game?">
          <p>
            <b>Delete this game for good?</b> Its analysis and its puzzles go too.
          </p>
          <div className="gfoot">
            <button type="button" className="ga danger" disabled={busy} onClick={() => void remove()}>
              <Icon name="bin" />
              Delete it
            </button>
            <button type="button" className="ga" disabled={busy} onClick={() => setAsking(false)}>
              Keep it
            </button>
          </div>
        </div>
      ) : (
        <>
          <div className="gfoot">
            <button type="button" className={star.on ? 'ga st on' : 'ga st'} onClick={() => void mark()}>
              <Icon name="star" />
              {star.on ? 'Starred' : 'Star'}{' '}
              <span className="visually-hidden">{star.on ? `(press to take the star off the game ${named})` : `the game ${named}`}</span>
            </button>
            <button type="button" className="ga" disabled={busy} onClick={() => void download()}>
              <Icon name={saved === null ? 'save' : 'ok'} />
              {saved === null ? 'Download PGN' : 'Saved'}
              <span className="visually-hidden"> of the game {named}</span>
            </button>
            <button type="button" className="ga" disabled={busy} onClick={() => setAsking(true)}>
              <Icon name="bin" />
              Delete
              <span className="visually-hidden"> the game {named}</span>
            </button>
          </div>
          {saved !== null && (
            <p className="gnote" role="status">
              Saved in your Downloads folder as {saved}
            </p>
          )}
        </>
      )}
      {problem !== null && (
        <p className="gnote bad" role="alert">
          {problem}
        </p>
      )}
    </li>
  );
}

/** What a list of tiles is given: how to draw one, and a counter that says a game was deleted. */
interface ListProps {
  renderCard: (card: GameCard) => React.ReactNode;
  deletes: number;
}

/** The line above a list: what it holds on the left, how many are shown and how many at a time on the right. */
function Info({ lead, count }: { lead: React.ReactNode; count: string }) {
  return (
    <div className="ginfo">
      {lead}
      <p className="gcount" role="status">
        {count}
      </p>
      <PageSize />
    </div>
  );
}

/** Your own imported games, most recently imported first. */
function OwnGames({ renderCard, deletes, onEmpty }: ListProps & { onEmpty: (empty: boolean | null) => void }) {
  const api = useApi();
  const size = usePageSize();
  const [first, reload] = useLoad(() => api.listGameCards({ offset: 0, limit: rowsOf('own') }));
  const [more, setMore] = useState<GameCard[]>([]);
  const [moreError, setMoreError] = useState<ApiError | null>(null);
  const [loadingMore, setLoadingMore] = useState(false);
  // the list after a fetch: it replaces the first page without blanking the screen
  const [refreshed, setRefreshed] = useState<GameCardList | null>(null);

  // a retry starts the list again, so rows from an earlier load must not stay behind
  function retry() {
    setMore([]);
    setMoreError(null);
    setRefreshed(null);
    reload();
  }

  // how many cards are on screen, so a refresh can keep every page the person has opened
  const loaded = useRef(rowsOf('own'));

  async function refresh(keepPages = false) {
    try {
      const next = await api.listGameCards({
        offset: 0,
        limit: keepPages ? Math.max(pageSize(), loaded.current) : pageSize(),
      });
      loaded.current = next.cards.length;
      setRefreshed(next);
      setMore([]);
    } catch {
      // the old list stays; the fetch result above already says what happened
    }
  }

  // The subscription below lives as long as the client, so it reaches the newest `refresh`
  // through this ref.
  const refreshNow = useRef(refresh);
  useEffect(() => {
    refreshNow.current = refresh;
  });
  useOnFetchDone(() => void refresh());

  // another number at a time: the list starts again with one page of it (Step 10bj)
  const lastSize = useRef(size);
  useEffect(() => {
    if (lastSize.current !== size) {
      lastSize.current = size;
      void refreshNow.current();
    }
  }, [size]);

  // a game was deleted: the list is read again, keeping every page that was opened
  const lastDeletes = useRef(deletes);
  useEffect(() => {
    if (lastDeletes.current !== deletes) {
      lastDeletes.current = deletes;
      void refreshNow.current(true);
    }
  }, [deletes]);

  // A game finishes analysing (or fails, or is retried) while this screen is open: its card must
  // leave Waiting, so the loaded cards are read again, in one call.
  const lastQueue = useRef<string | null>(null);
  // games older than the window "Analyse on its own" takes (Step 10ba), and how many a click adds
  const [older, setOlder] = useState({ count: 0, more: 0 });
  const [adding, setAdding] = useState(false);
  useEffect(() => {
    let stop: (() => void) | undefined;
    let gone = false;
    api
      .queueStatus()
      .then((s) => {
        if (!gone) {
          setOlder({ count: s.older, more: s.more });
        }
      })
      .catch(() => undefined);
    api
      .watchQueue((status) => {
        setOlder({ count: status.older, more: status.more });
        const key = `${String(status.done)}:${String(status.failed)}`;
        if (lastQueue.current !== null && lastQueue.current !== key) {
          void refreshNow.current(true);
        }
        lastQueue.current = key;
      })
      .then((unwatch) => {
        if (gone) {
          unwatch();
        } else {
          stop = unwatch;
        }
      })
      .catch(() => undefined);
    return () => {
      gone = true;
      stop?.();
    };
  }, [api]);

  const total = first.status === 'ready' ? (refreshed ?? first.data).total : null;
  useEffect(() => {
    onEmpty(total === null ? null : total === 0);
    return () => onEmpty(null);
  }, [total, onEmpty]);

  if (first.status === 'loading') {
    return <Loading what="your games" />;
  }
  if (first.status === 'error') {
    return <Problem error={first.error} onRetry={retry} />;
  }
  const { cards: games, total: all } = refreshed ?? first.data;
  if (all === 0) {
    return (
      <section className="ghero" aria-labelledby="empty-title">
        <div className="in">
          <h2 id="empty-title">No games yet</h2>
          <p>Fetch your games from Lichess or Chess.com, and they will show up here.</p>
          <div className="row">
            <FetchTop className="btn" />
          </div>
        </div>
        <Art piece="wn" />
      </section>
    );
  }
  const shown = [...games, ...more];

  async function analyseMore() {
    setAdding(true);
    try {
      const s = await api.analyseMore();
      setOlder({ count: s.older, more: s.more });
      void refreshNow.current(true);
    } catch {
      // the status line says where the queue is; the button stays for another try
    } finally {
      setAdding(false);
    }
  }

  async function loadMore() {
    if (loadingMore) {
      return;
    }
    setLoadingMore(true);
    setMoreError(null);
    try {
      const next = await api.listGameCards({ offset: shown.length, limit: size });
      // games that arrived since the list was read shift the pages: never show a card twice
      const have = new Set(shown.map((g) => g.id));
      const fresh = next.cards.filter((c) => !have.has(c.id));
      loaded.current = shown.length + fresh.length;
      rememberRows('own', loaded.current);
      setMore((current) => [...current, ...fresh]);
    } catch (thrown) {
      setMoreError(toFailure(thrown).error);
    } finally {
      setLoadingMore(false);
    }
  }

  return (
    <>
      <Info lead={<p>{all === 1 ? '1 game' : `${all} games`}, the most recently imported first.</p>} count={`${shown.length} of ${all} shown`} />
      {older.count > 0 && (
        <p className="gline gold">
          <span>{`${older.count.toLocaleString('en-US')} older ${older.count === 1 ? 'game is' : 'games are'} not analysed.`}</span>
          {older.more > 0 && (
            <button type="button" className="btn quiet" disabled={adding} onClick={() => void analyseMore()}>
              {`Analyse the next ${older.more.toLocaleString('en-US')}`}
            </button>
          )}
        </p>
      )}
      <ul className="block gl" aria-label="Your games">
        {shown.map((g) => renderCard(g))}
      </ul>
      {moreError && <Problem error={moreError} />}
      <More left={all - shown.length} busy={loadingMore} onMore={() => void loadMore()} />
    </>
  );
}

/** Study games: games from PGN files, newest first. They never count in your numbers. */
function StudyGames({ renderCard, deletes }: ListProps) {
  const api = useApi();
  const size = usePageSize();
  const [first, reload] = useLoad(() => api.listStudyCards({ offset: 0, limit: rowsOf('study') }));
  const [more, setMore] = useState<GameCard[]>([]);
  const [moreError, setMoreError] = useState<ApiError | null>(null);
  const [loadingMore, setLoadingMore] = useState(false);
  const [refreshed, setRefreshed] = useState<GameCardList | null>(null);
  const loaded = useRef(rowsOf('study'));
  const refreshNow = useRef<(keepPages: boolean) => Promise<void>>(() => Promise.resolve());
  useEffect(() => {
    refreshNow.current = async (keepPages) => {
      try {
        const next = await api.listStudyCards({ offset: 0, limit: keepPages ? Math.max(pageSize(), loaded.current) : pageSize() });
        loaded.current = next.cards.length;
        setRefreshed(next);
        setMore([]);
      } catch {
        // the list on screen stays
      }
    };
  });
  const lastDeletes = useRef(deletes);
  useEffect(() => {
    if (lastDeletes.current !== deletes) {
      lastDeletes.current = deletes;
      void refreshNow.current(true);
    }
  }, [deletes]);
  const lastSize = useRef(size);
  useEffect(() => {
    if (lastSize.current !== size) {
      lastSize.current = size;
      void refreshNow.current(false);
    }
  }, [size]);

  // a study game finishes analysing while this list is open: its card must leave Waiting
  const lastQueue = useRef<string | null>(null);
  useEffect(() => {
    let stop: (() => void) | undefined;
    let gone = false;
    api
      .watchQueue((status) => {
        const key = `${String(status.study_waiting)}:${String(status.failed)}`;
        if (lastQueue.current !== null && lastQueue.current !== key) {
          void refreshNow.current(true);
        }
        lastQueue.current = key;
      })
      .then((unwatch) => {
        if (gone) {
          unwatch();
        } else {
          stop = unwatch;
        }
      })
      .catch(() => undefined);
    return () => {
      gone = true;
      stop?.();
    };
  }, [api]);

  if (first.status === 'loading') {
    return <Loading what="your study games" />;
  }
  if (first.status === 'error') {
    return (
      <Problem
        error={first.error}
        onRetry={() => {
          // a retry starts the list again, so a refreshed copy from before must not stay behind
          setRefreshed(null);
          setMore([]);
          reload();
        }}
      />
    );
  }
  const { cards: games, total } = refreshed ?? first.data;
  if (total === 0) {
    return (
      <section className="block gnone" aria-labelledby="empty-title">
        <h2 id="empty-title">No study games yet</h2>
        <p>Open a PGN file on Start and its games show up here. They are kept apart from your own games.</p>
        <Link className="btn quiet" to="/">
          Import a PGN file on Start
        </Link>
      </section>
    );
  }
  const shown = [...games, ...more];

  async function loadMore() {
    if (loadingMore) {
      return;
    }
    setLoadingMore(true);
    setMoreError(null);
    try {
      const next = await api.listStudyCards({ offset: shown.length, limit: size });
      const have = new Set(shown.map((g) => g.id));
      const fresh = next.cards.filter((c) => !have.has(c.id));
      loaded.current = shown.length + fresh.length;
      rememberRows('study', loaded.current);
      setMore((current) => [...current, ...fresh]);
    } catch (thrown) {
      setMoreError(toFailure(thrown).error);
    } finally {
      setLoadingMore(false);
    }
  }

  return (
    <>
      <Info
        lead={<p>{total === 1 ? '1 game' : `${total} games`} from PGN files. Both sides are marked, and none of it counts in your progress.</p>}
        count={`${shown.length} of ${total} shown`}
      />
      <ul className="block gl" aria-label="Study games">
        {shown.map((g) => renderCard(g))}
      </ul>
      {moreError && <Problem error={moreError} />}
      <More left={total - shown.length} busy={loadingMore} onMore={() => void loadMore()} />
    </>
  );
}

/** The ways to order a search (Step 10ab); the keys are the backend's `Sort::key`. */
const SORTS = [
  { key: 'newest', label: 'Newest first' },
  { key: 'oldest', label: 'Oldest first' },
  { key: 'accuracy-low', label: 'Accuracy, lowest first' },
  { key: 'accuracy-high', label: 'Accuracy, highest first' },
  { key: 'mistakes', label: 'Most mistakes' },
  { key: 'rating-gap', label: 'Biggest rating gap' },
  { key: 'longest', label: 'Longest first' },
  { key: 'shortest', label: 'Shortest first' },
] as const;

/** The minutes east of UTC the browser reports, for date words such as "today". */
function utcOffset(): number {
  return -new Date().getTimezoneOffset();
}

/**
 * The filter panel's counts for the words being searched; an older answer never replaces a newer one.
 * `changes` goes up when a game was deleted or starred: the counts are read again.
 */
function useFacets(text: string, changes: number): SearchFacets | null {
  const api = useApi();
  const [shown, setShown] = useState<{ text: string; facets: SearchFacets } | null>(null);
  useEffect(() => {
    let current = true;
    api
      .searchFacets(text, utcOffset())
      .then((facets) => current && setShown({ text, facets }))
      .catch(() => undefined);
    return () => {
      current = false;
    };
  }, [api, text, changes]);
  return shown?.facets ?? null;
}

/** The Moments panel's counts for the words being searched; an older answer never replaces a newer one. */
function useMomentFacets(text: string, on: boolean): MomentFacets | null {
  const api = useApi();
  const [shown, setShown] = useState<MomentFacets | null>(null);
  useEffect(() => {
    if (!on) {
      return undefined;
    }
    let current = true;
    api
      .momentFacets(text)
      .then((facets) => current && setShown(facets))
      .catch(() => undefined);
    return () => {
      current = false;
    };
  }, [api, text, on]);
  return shown;
}

/** The Games screen: your own games, the study games, the games against the engine, or your moves. */
export function Games() {
  const api = useApi();
  const [params, setParams] = useSearchParams();
  const study = params.get('view') === 'study';
  // the games he played against the engine (Step 10k): their own view, always shown as a search
  const engine = params.get('view') === 'engine';
  // his moves instead of his games (Step 10ar): the same bar, a different answer
  const moments = params.get('view') === 'moments';
  const view = moments ? 'moments' : engine ? 'engine' : study ? 'study' : 'own';
  const choose = (next: 'own' | 'study' | 'engine' | 'moments') => setParams(next === 'own' ? {} : { view: next }, { replace: true });
  const { text } = useSearchState();
  // a click on the switch decides the view, so a typed "study" no longer applies
  const pick = (next: 'own' | 'study' | 'engine' | 'moments') => {
    if (/\b(study|my|engine)\b/i.test(text)) {
      setSearchText(withoutViewWords(text));
    }
    setNote(null);
    choose(next);
  };
  // the words that are searched: they follow the bar after 250 ms, or at once on Enter. The address
  // carries them (?q=lost black&view=study), so a reload, Back and Forward bring the list back (Step 10aa)
  const qParam = params.get('q') ?? '';
  // like the words, the sort is state that the address mirrors (the address is written by the effect below)
  const [sort, setSort] = useState<string>(() => (SORTS.some((o) => o.key === params.get('sort')) ? (params.get('sort') as string) : 'newest'));
  const [active, setActive] = useState(qParam !== '' ? qParam : text.trim());
  const adopted = useRef(false);
  useEffect(() => {
    // the first visit with words in the address puts them in the bar
    if (!adopted.current) {
      adopted.current = true;
      if (qParam !== '' && qParam !== getSearchText()) {
        setSearchText(qParam);
      }
    }
  }, [qParam]);
  useEffect(() => {
    const want = new URLSearchParams();
    if (active !== '') {
      want.set('q', active);
    }
    if (study || engine || moments) {
      want.set('view', moments ? 'moments' : engine ? 'engine' : 'study');
    }
    if (sort !== 'newest') {
      want.set('sort', sort);
    }
    if (want.toString() !== params.toString()) {
      setParams(want, { replace: true });
    }
  }, [active, study, engine, moments, sort, params, setParams]);
  // what a card passes on to its review, so the review knows the list it came from
  const from = (() => {
    const out = new URLSearchParams();
    out.set('q', active);
    if (study || engine) {
      out.set('view', engine ? 'engine' : 'study');
    }
    return `?${out.toString()}`;
  })();
  useEffect(() => {
    const wait = setTimeout(() => setActive(text.trim()), 250);
    return () => clearTimeout(wait);
  }, [text]);
  const [openError, setOpenError] = useState<ApiError | null>(null);
  async function open(url: string) {
    setOpenError(null);
    try {
      await api.openGameLink(url);
    } catch (thrown) {
      setOpenError(toFailure(thrown).error);
    }
  }
  // a game was deleted: what the screen says, and a count the lists read again on
  const [note, setNote] = useState<string | null>(null);
  const [deletes, setDeletes] = useState(0);
  const deleted = (game: GameCard) => {
    setNote(deletedNote(game));
    setDeletes((n) => n + 1);
  };
  // a star was put on or taken off: only the counts are read again. The list stays as it is, so a
  // star taken off by mistake can be put back where it was (Step 10br)
  const [stars, setStars] = useState(0);
  const renderCard = (c: GameCard) => <Card key={c.id} game={c} onOpen={(url) => void open(url)} onDeleted={deleted} onStarred={() => setStars((n) => n + 1)} from={from} />;
  // "No games yet" takes the whole page: no search, no filters
  // (null until the list has been read, so the top button is not there for a moment and then gone)
  const [noGames, setNoGames] = useState<boolean | null>(null);
  const searching = active !== '' || sort !== 'newest' || engine;
  // the counts behind the filter panel follow the words that are searched
  const facets = useFacets(withView(active, study, engine), deletes + stars);
  const starred = facets?.groups.find((g) => g.kind === 'starred')?.values.find((v) => v.word === 'starred')?.count ?? null;
  const momentFacets = useMomentFacets(active, moments);
  const [filtersOpen, setFiltersOpen] = useState(false);
  const [sortOpen, setSortOpen] = useState(false);
  const filtersButton = useRef<HTMLButtonElement>(null);
  const sortButton = useRef<HTMLButtonElement>(null);
  // the panel changes the words: the bar and the search take them at once
  const applyText = (next: string) => {
    setSearchText(next);
    setActive(next.trim());
  };
  const clearAll = () => {
    setSearchText('');
    setActive('');
    setSort('newest');
  };
  const clearBar = () => {
    setSearchText('');
    setActive('');
  };
  const onFilters = moments ? (momentFacets?.groups.reduce((n, g) => n + g.values.filter((v) => v.selected).length, 0) ?? 0) : (facets?.applied.length ?? 0);
  // the list comes back scrolled as it was left; other words, another sort or another view start at the top
  const body = useKeptScroll<HTMLDivElement>(`games:${view}:${active}:${sort}`);
  const none = noGames === true && !searching && view === 'own';
  const waiting = noGames === null && !searching && view === 'own';
  const title = { own: 'Your games', study: 'Study games', engine: 'Engine games', moments: 'Your moves' }[view];
  const tabs = [
    ['own', 'My games'],
    ['study', 'Study games'],
    ['engine', 'Engine games'],
    ['moments', 'Moments'],
  ] as const;
  return (
    <div className={`page gpage${none ? ' none' : ''}`}>
      <div className="topline">
        <div className="l">
          <h1>{title}</h1>
          <div className="pair" role="group" aria-label="What to show">
            {tabs.map(([key, name]) => (
              <button key={key} type="button" aria-pressed={view === key} onClick={() => pick(key)}>
                {name}
              </button>
            ))}
          </div>
        </div>
        <div className="r gtop">{!none && !waiting && <FetchTop className="btn gfetch" />}</div>
      </div>
      <div className="gbar">
        <SearchBar moments={moments} onSubmit={() => setActive(text.trim())} onClear={clearBar} />
        <span className="gctl">
          {!moments && (
            <button type="button" className="btn quiet gbtn sf" aria-pressed={asksForStars(text)} onClick={() => applyText(toggleStars(text))}>
              <Icon name="star" />
              Starred{' '}
              {starred !== null && <b>{starred.toLocaleString('en-US')}</b>}
            </button>
          )}
          <button
            ref={filtersButton}
            type="button"
            className="btn quiet gbtn"
            aria-expanded={filtersOpen}
            aria-controls="filter-panel"
            onClick={() => {
              setSortOpen(false);
              setFiltersOpen((o) => !o);
            }}
          >
            <Icon name="filter" />
            Filters
            {onFilters > 0 && <span className="n1">{String(onFilters)}</span>}
          </button>
          {!moments && (
            <button
              ref={sortButton}
              type="button"
              className="btn quiet gbtn"
              aria-expanded={sortOpen}
              onClick={() => {
                setFiltersOpen(false);
                setSortOpen((o) => !o);
              }}
            >
              <Icon name="sort" />
              <span className="visually-hidden">Sort by</span>{' '}
              {SORTS.find((o) => o.key === sort)?.label ?? 'Newest first'}
            </button>
          )}
        </span>
      </div>
      <div ref={body} className="gbody" role="group" aria-label="The games page" tabIndex={0}>
        <div className="gstatus">
          <FetchStatus />
        </div>
        {note !== null && (
          <p className="gline" role="status">
            {note}
          </p>
        )}
        {openError && <Problem error={openError} />}
        {moments ? (
          <MomentsView text={active} />
        ) : searching ? (
          <SearchResults text={active} study={study} engine={engine} sort={sort} deletes={deletes} onView={choose} renderCard={renderCard} />
        ) : study ? (
          <StudyGames renderCard={renderCard} deletes={deletes} />
        ) : (
          <OwnGames renderCard={renderCard} deletes={deletes} onEmpty={setNoGames} />
        )}
      </div>
      <Pop open={filtersOpen} anchor={filtersButton} onClose={() => setFiltersOpen(false)} label="Filters" extra="wide2">
        {moments ? (
          <MomentFilters facets={momentFacets} text={active} onText={applyText} onClear={clearAll} onClose={() => setFiltersOpen(false)} />
        ) : (
          <FilterPanel facets={facets} onText={applyText} onClear={clearAll} onClose={() => setFiltersOpen(false)} />
        )}
      </Pop>
      <Pop open={sortOpen} anchor={sortButton} onClose={() => setSortOpen(false)} label="Sort by">
        <h3>Sort by</h3>
        {SORTS.map((o) => (
          <Pick
            key={o.key}
            on={sort === o.key}
            name={o.label}
            onPick={() => {
              setSort(o.key);
              setSortOpen(false);
            }}
          />
        ))}
      </Pop>
    </div>
  );
}
