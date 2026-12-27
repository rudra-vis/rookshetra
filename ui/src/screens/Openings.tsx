import { type CSSProperties, useEffect, useMemo, useState } from 'react';
import { Link } from 'react-router';
import { useApi } from '../api/context';
import type { BookOpeningView, FamilyView, LessonRow, OpeningFamilies, OpeningHit } from '../api/client';
import { START_FEN } from '../board/start';
import { MiniBoard } from '../board/miniBoard';
import { Icon } from '../look/icons';
import { Empty, Loading, Problem } from './Feedback';
import { drillPath } from './OpeningDrill';
import { useLoad } from './useLoad';
import { plural } from './words';
import './openings.css';

type Side = 'white' | 'black';

/** Which list was open when the screen was left: coming back from an opening shows it again. */
let place: { side: Side | null; view: 'all' | 'played' | null } = { side: null, view: null };

/** Forget it (a test starts from nothing). */
export function forgetOpeningsPlace(): void {
  place = { side: null, view: null };
}

/** Words for how much the first ten moves lose on average (the number is on hover). */
export function lossWords(avg: number | null): string {
  if (avg === null) {
    return 'Not analysed';
  }
  if (avg < 5) {
    return 'Small';
  }
  return avg < 10 ? 'Medium' : 'Large';
}

/** The address of an opening's page; `variation` opens it with one variation picked. */
export function treePath(family: string, side: Side, variation?: string | null): string {
  const base = `/openings/${encodeURIComponent(family)}?side=${side}`;
  return variation ? `${base}&variation=${encodeURIComponent(variation)}` : base;
}

/** "62%", or a dash for an opening with no finished game. */
export function scoreText(score: number | null): string {
  return score === null ? '–' : `${String(Math.round(score * 100))}%`;
}

/** "1 in 57"; "very rare" for an opening that hardly anybody was seen to play (Step 10br). */
export function commonText(oneIn: number | null): string {
  return oneIn === null ? 'very rare' : `1 in ${oneIn.toLocaleString('en-US')}`;
}

/** The green, grey and red bar of won, drawn and lost games. */
export function Wdl({ wins, draws, losses }: { wins: number; draws: number; losses: number }) {
  if (wins + draws + losses === 0) {
    return null;
  }
  return (
    <span className="wdl" aria-hidden="true">
      {wins > 0 && <i className="w" style={{ flex: wins }} />}
      {draws > 0 && <i className="d" style={{ flex: draws }} />}
      {losses > 0 && <i className="l" style={{ flex: losses }} />}
    </span>
  );
}

/** One to three dots for the early slips of an opening, with the word for a screen reader. */
function SlipDots({ avg }: { avg: number | null }) {
  const word = lossWords(avg).toLowerCase();
  const on = ['small', 'medium', 'large'].indexOf(word) + 1;
  const hover = avg === null ? undefined : `${avg.toFixed(1)} win-chance points per move`;
  return (
    <span className="sl" role="img" aria-label={`Early slips: ${word}`} data-tip={hover ?? `Early slips: ${word}`}>
      {[1, 2, 3].map((i) => (
        <i key={i} className={i <= on ? 'on' : ''} />
      ))}
    </span>
  );
}

function Row({ row, side }: { row: FamilyView; side: Side }) {
  return (
    <Link className="or" to={treePath(row.family, side)}>
      <b>{row.family}</b>
      <span>{row.games > 0 ? plural(row.games, 'game', 'games') : 'new to you'}</span>
      {row.games > 0 ? <SlipDots avg={row.avg_loss} /> : <span />}
      <span>{row.games > 0 && row.score !== null ? scoreText(row.score) : ''}</span>
    </Link>
  );
}

function HitRow({ hit, side }: { hit: OpeningHit; side: Side }) {
  const played = hit.games > 0;
  return (
    <Link className="or" to={treePath(hit.family, side, hit.variation)}>
      <b>{hit.variation ?? hit.family}</b>
      <span>{hit.variation !== null ? hit.family : played ? plural(hit.games, 'game', 'games') : 'new to you'}</span>
      {hit.variation === null && played ? <SlipDots avg={hit.avg_loss} /> : <span />}
      <span>{played && hit.score !== null ? scoreText(hit.score) : ''}</span>
    </Link>
  );
}

function Tile({ row, side }: { row: FamilyView; side: Side }) {
  const last = row.line.at(-1);
  const marks = last ? [last.uci.slice(0, 2), last.uci.slice(2, 4)] : [];
  return (
    <Link className={row.work_on ? 'ot on' : 'ot'} to={treePath(row.family, side)}>
      {row.work_on && <span className="tag1">Work on this one</span>}
      <MiniBoard fen={last?.fen ?? START_FEN} side={side} label={`The ${row.family} after its first moves`} marks={marks} />
      <span className="sc" data-tip="Your score: a win counts 1, a draw a half">
        <b className={scoreText(row.score).length > 3 ? 'full' : undefined}>{scoreText(row.score)}</b>
        <span>in {plural(row.games, 'game', 'games')}</span>
      </span>
      <span className="nm">{row.family}</span>
      <Wdl wins={row.wins} draws={row.draws} losses={row.losses} />
      <span className="rec">
        {row.wins} won, {row.draws} drawn, {row.losses} lost
      </span>
    </Link>
  );
}

/** The strip under the boards: the lines to drill (a press starts the first one) and the way to the full list. */
function Strip({ side, count, all, onAll }: { side: Side; count: number; all: boolean; onAll: () => void }) {
  const api = useApi();
  const [state, reload] = useLoad(() => api.drillLines());
  const due = state.status === 'ready' ? state.data.due : [];
  const later = state.status === 'ready' ? state.data.later.length : 0;
  const first = due[0];
  const failed = state.status === 'error' ? state.error : null;
  const drills = !all && (due.length > 0 || later > 0);
  return (
    <section className="strip ostrip" aria-label="Lines due">
      <span className="pic">
        <svg viewBox="0 0 40 40" aria-hidden="true">
          <use href="#pc-wb" />
        </svg>
      </span>
      <div>
        <h2>
          {drills
            ? due.length > 0
              ? `${plural(due.length, 'move', 'moves')} to drill`
              : 'No line is due'
            : `${plural(count, 'opening', 'openings')} as ${side === 'white' ? 'White' : 'Black'}`}
        </h2>
        <p>
          {drills
            ? due.length > 0
              ? `You got each of them wrong more than once. Play the better one until it sticks.${later > 0 ? ` ${plural(later, 'more comes', 'more come')} back on later days.` : ''}`
              : `${later === 1 ? 'One comes' : `${String(later)} come`} back on a later day.`
            : 'The dots are slips in your first ten moves: one is fine, three needs work.'}
        </p>
      </div>
      {failed !== null && <Problem error={failed} onRetry={reload} />}
      {drills && first && (
        <Link className="btn quiet" to={drillPath(first.id)}>
          Drill them
        </Link>
      )}
      <button type="button" className="btn quiet" onClick={onAll}>
        {all ? 'Show the boards' : `All ${plural(count, 'opening', 'openings')}`}
      </button>
    </section>
  );
}

/** What the search found: openings and variations of the whole book, played or not. */
function Found({ text, side }: { text: string; side: Side }) {
  const api = useApi();
  const [state, setState] = useState<{ text: string; hits: OpeningHit[] | null }>({ text: '', hits: null });
  useEffect(() => {
    let current = true;
    const wait = setTimeout(() => {
      api
        .openingFind(text, side)
        .then((hits) => current && setState({ text, hits }))
        .catch(() => current && setState({ text, hits: [] }));
    }, 150);
    return () => {
      current = false;
      clearTimeout(wait);
    };
  }, [api, text, side]);
  const hits = state.text === text ? state.hits : null;
  return (
    <div className="block osplit two">
      {hits === null ? (
        <p className="none" role="status">
          Looking…
        </p>
      ) : hits.length === 0 ? (
        <p className="none">No opening has that name.</p>
      ) : (
        <div className="ocols">
          {hits.map((h) => (
            <HitRow key={`${h.family}|${h.variation ?? ''}`} hit={h} side={side} />
          ))}
        </div>
      )}
    </div>
  );
}

/** One opening of the book: how common it is, how the user scores in it, and whether it was learned. */
function BookRow({ row, played, lesson, side }: { row: BookOpeningView; played: FamilyView | undefined; lesson: LessonRow | undefined; side: Side }) {
  return (
    <Link className="obr" to={treePath(row.family, side)}>
      <span>
        <b>
          <span className="on1">{row.family}</span>
          {lesson && <i className={lesson.due ? 'ol1 due' : 'ol1'}>{lesson.due ? 'back today' : 'learned'}</i>}
        </b>
        <small>{row.moves}</small>
      </span>
      <span>
        <b>{commonText(row.one_in)}</b>
      </span>
      <span>
        {played && played.games > 0 ? (
          <>
            <b>{scoreText(played.score)}</b>
            <small>{plural(played.games, 'game', 'games')}</small>
          </>
        ) : (
          <span className="new1">new to you</span>
        )}
      </span>
    </Link>
  );
}

/** Every opening of the book in two lists: those this side decides on, and those the other side does. */
function Book({ data, side, lessons }: { data: OpeningFamilies; side: Side; lessons: LessonRow[] }) {
  const own = new Map(data[side].map((r) => [r.family, r]));
  const learned = new Map(lessons.filter((l) => l.side === side && l.variation === null).map((l) => [l.family, l]));
  const panel = (title: string, text: string, rows: BookOpeningView[]) => (
    <section className="opan" aria-label={title}>
      <header>
        <h2>
          {title} <span>{rows.length}</span>
        </h2>
        <p>{text}</p>
      </header>
      <div className="orows">
        <div className="obr oh" aria-hidden="true">
          <span />
          <span>how common</span>
          <span>your score</span>
        </div>
        {rows.map((r) => (
          <BookRow key={r.family} row={r} played={own.get(r.family)} lesson={learned.get(r.family)} side={side} />
        ))}
      </div>
    </section>
  );
  return (
    <div className="otwo">
      {panel('You choose these', 'Pick one or two and learn them well.', data.all.filter((o) => o.chooser === side))}
      {panel('They choose these', 'You cannot stop them. Know your answer to the first few.', data.all.filter((o) => o.chooser !== side))}
    </div>
  );
}

function Loaded({ data }: { data: OpeningFamilies }) {
  const api = useApi();
  const { white, black } = data;
  const [side, setSide] = useState<Side>(place.side ?? (white.length > 0 || black.length === 0 ? 'white' : 'black'));
  const [picked, setView] = useState<'all' | 'played' | null>(place.view);
  const [all, setAll] = useState(false);
  const [text, setText] = useState('');
  const [learned] = useLoad(() => api.lessons());
  // the list opens again the way it was left, for as long as the app is open
  useEffect(() => {
    place = { side, view: picked };
  }, [side, picked]);
  const rows = side === 'white' ? white : black;
  // your own openings first (Step 10bs); somebody with no games on this side starts with the book
  const view = picked ?? (rows.length > 0 ? 'played' : 'all');
  // the one to work on first, then the others by games played; eight boards fit
  const tiles = useMemo(() => [...rows.filter((r) => r.work_on), ...rows.filter((r) => !r.work_on)].slice(0, 8), [rows]);
  const finding = text.trim() !== '';
  return (
    <div className="page opening-list">
      <div className="topline">
        <div className="l">
          <h1>Openings</h1>
          <div className="pair" role="group" aria-label="Which colour">
            {(['white', 'black'] as const).map((s) => (
              <button key={s} type="button" aria-pressed={side === s} onClick={() => setSide(s)}>
                As {s === 'white' ? 'White' : 'Black'}
              </button>
            ))}
          </div>
        </div>
        <div className="r">
          <label className="find">
            <Icon name="find" />
            <input type="search" placeholder="Find any opening" aria-label="Find any opening" value={text} onChange={(e) => setText(e.target.value)} />
          </label>
        </div>
      </div>
      {!finding && (
        <div className="obar">
          <div className="pair" role="group" aria-label="Which openings">
            <button type="button" aria-pressed={view === 'played'} onClick={() => setView('played')}>
              Played {rows.length}
            </button>
            <button type="button" aria-pressed={view === 'all'} onClick={() => setView('all')}>
              All {data.all.length}
            </button>
          </div>
          {view === 'all' && <span>The most common first, from {data.counted.toLocaleString('en-US')} games by players under 1000 on Lichess.</span>}
        </div>
      )}
      <div className="obody">
        {finding ? (
          <Found text={text.trim()} side={side} />
        ) : view === 'all' ? (
          <Book data={data} side={side} lessons={learned.status === 'ready' ? learned.data : []} />
        ) : rows.length === 0 ? (
          white.length === 0 && black.length === 0 ? (
            <Empty title="No openings to show yet">
              <p>Import your games and the openings you play will be listed here, with how well each one goes.</p>
              <Link className="button" to="/">
                Fetch my games
              </Link>
            </Empty>
          ) : (
            <p className="none" role="status">
              No games as {side === 'white' ? 'White' : 'Black'} yet.
            </p>
          )
        ) : all ? (
          <>
            <div className="block osplit" role="region" aria-label={`Openings as ${side === 'white' ? 'White' : 'Black'}`}>
              <div className="ocols">
                {rows.map((r) => (
                  <Row key={r.family} row={r} side={side} />
                ))}
              </div>
            </div>
            <Strip side={side} count={rows.length} all onAll={() => setAll(false)} />
          </>
        ) : (
          <>
            {/* with fewer than four openings the panel is as wide as its tiles (a quarter of the area each, as in the mockup) */}
            <div
              className={`block ots${tiles.length < 4 ? ' few' : ''}`}
              style={{ '--n': Math.min(tiles.length, 4) } as CSSProperties}
              role="region" aria-label={`Your most played openings as ${side === 'white' ? 'White' : 'Black'}`}>
              {tiles.map((r) => (
                <Tile key={r.family} row={r} side={side} />
              ))}
            </div>
            <Strip side={side} count={rows.length} all={false} onAll={() => setAll(true)} />
          </>
        )}
      </div>
    </div>
  );
}

/** Your openings: the ones you play as small boards, White or Black; each opens its page. */
export function Openings() {
  const api = useApi();
  const [state, reload] = useLoad(() => api.openingFamilies());
  if (state.status === 'loading') {
    return (
      <div className="page">
        <Loading what="your openings" />
      </div>
    );
  }
  if (state.status === 'error') {
    return (
      <div className="page">
        <Problem error={state.error} onRetry={reload} />
      </div>
    );
  }
  return <Loaded data={state.data} />;
}
