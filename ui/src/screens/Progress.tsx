import { useState } from 'react';
import { Choose } from '../look/Choose';
import { Link } from 'react-router';
import { useApi } from '../api/context';
import { toFailure, type ApiError, type OpeningFamilies, type ProgressPage, type ProgressTrain } from '../api/client';
import { MiniBoard } from '../board/miniBoard';
import { Icon } from '../look/icons';
import { Empty, Loading, Problem } from './Feedback';
import { ChartView, Facts, type Line, type Mistake } from './ProgressChart';
import { NumbersView } from './ProgressNumbers';
import { lossWords, treePath } from './Openings';
import { useLoad } from './useLoad';
import { plural } from './words';
import './progress.css';

/** The Moments search for a group's words (Step 10ar), the same list the count beside Show me counts. */
export function showMeLink(words: string): string {
  return `/games?${new URLSearchParams({ view: 'moments', q: words }).toString()}`;
}

/** "5.8%" for a rate, "none" when there were no moves of that kind. */
export function percent(rate: number | null): string {
  return rate === null ? 'none' : `${rate.toFixed(1)}%`;
}

const nf = new Intl.NumberFormat('en-US');

/** "(116 of 2,000)": the count that stands beside every percentage. */
export function countOf(hits: number, base: number): string {
  return `${nf.format(hits)} of ${nf.format(base)}`;
}

function ShowMe({ words, count, unit }: { words: string; count: number; unit: string }) {
  if (words === '') {
    return null;
  }
  return (
    <Link className="button secondary" to={showMeLink(words)}>
      Show me ({nf.format(count)} {count === 1 ? unit.replace(/s$/, '') : unit})
    </Link>
  );
}

function TrainThis({ train }: { train: ProgressTrain | null }) {
  if (train === null) {
    return null;
  }
  return (
    <Link className="button" to={train.to}>
      {train.label}
    </Link>
  );
}

const cap = (text: string) => text.charAt(0).toUpperCase() + text.slice(1);

/** What the chart shows, kept while the app is open (one per client, so each test starts fresh). */
const chartChoice = new WeakMap<object, { line: Line; kind: string }>();

function useChartChoice(): [{ line: Line; kind: string }, (next: { line: Line; kind: string }) => void] {
  const api = useApi();
  const [choice, setChoice] = useState(() => chartChoice.get(api) ?? { line: 'accuracy' as Line, kind: 'weak:all' });
  return [
    choice,
    (next) => {
      chartChoice.set(api, next);
      setChoice(next);
    },
  ];
}

/** The chosen kind of mistake with its place in a point's counts and its row of All the numbers. */
function mistakeOf(page: ProgressPage, key: string): Mistake | null {
  const kinds = page.chart?.kinds ?? [];
  const at = kinds.findIndex((k) => k.key === key);
  const kind = kinds[at];
  return kind === undefined ? null : { label: kind.label, at: at === 0 ? null : at - 1, bar: page.bars.find((x) => x.key === key) ?? null };
}

/** "Am I getting better?": the verdict, one sentence, the chart of every game and three facts under it. */
function Better({ page }: { page: ProgressPage }) {
  const [{ line, kind }, setChoice] = useChartChoice();
  const chart = page.chart;
  const speed = chart?.speed ?? null;
  const mistake = mistakeOf(page, kind);
  const shownLine: Line = line === 'mistakes' && mistake !== null ? 'mistakes' : line === 'rating' && speed !== null ? 'rating' : 'accuracy';
  const b = page.better;
  return (
    <section className="pr-better" aria-label="Am I getting better?">
      <div className="pr-kick pr-krow">
        <span>Am I getting better?</span>
        {chart !== null && (
          <div className="pair pr-lsw" role="group" aria-label="The line on the chart">
            <button type="button" aria-pressed={shownLine === 'accuracy'} onClick={() => setChoice({ line: 'accuracy', kind })}>
              Accuracy
            </button>
            {speed !== null && (
              <button type="button" aria-pressed={shownLine === 'rating'} onClick={() => setChoice({ line: 'rating', kind })}>
                {cap(speed)} rating
              </button>
            )}
            <Choose
              label="The mistake on the chart"
              value={shownLine === 'mistakes' ? kind : ''}
              choices={chart.kinds.map((k) => ({ value: k.key, name: k.label }))}
              set={shownLine === 'mistakes'}
              onChoose={(k) => setChoice({ line: 'mistakes', kind: k })}
            />
          </div>
        )}
      </div>
      <div className="pr-head">
        {shownLine === 'mistakes' && mistake !== null ? (
          <>
            <h2>{mistake.label}</h2>
            <p>{`${mistake.bar ? mistake.bar.sentence : 'Moves of this kind in 100 of your moves.'} Lower is better.`}</p>
          </>
        ) : (
          <>
            <h2>{b ? b.title : 'Not enough games yet'}</h2>
            <p>{b ? b.sentence : (page.bars_note ?? page.headline)}</p>
          </>
        )}
      </div>
      {chart === null ? (
        <p className="pr-note pr-thin">No analysed game yet. Analyse one and your chart starts here.</p>
      ) : (
        <>
          {chart.points.length === 1 && <p className="pr-note pr-thin">One game so far. The next one starts the line.</p>}
          <ChartView chart={chart} line={shownLine} pile={page.pile} mistake={mistake} />
          <Facts page={page} chart={chart} line={shownLine} mistake={mistake} />
        </>
      )}
    </section>
  );
}

/** "What costs me most?": the top weakness with its actions, then the ranked kinds of mistake. */
function Costs({ page }: { page: ProgressPage }) {
  const top = page.top;
  const most = Math.max(1, ...page.costs.map((c) => c.rate));
  return (
    <section className="pr-costs top-card" aria-label="What costs me most?">
      <div className="pr-kick">What costs me most?</div>
      <h2>{top ? top.label : 'Your weakest spot'}</h2>
      <p>{top ? top.sentence : page.headline}</p>
      {top && (
        <>
          <div className="pr-top">
            <ShowMe words={top.show_me} count={top.show_count} unit={top.show_unit} />
            <TrainThis train={top.train} />
          </div>
          {top.few_puzzles !== null && <p className="pr-note">{top.few_puzzles}</p>}
          {top.train_now && (
            <p className="pr-note">
              <Link to={top.train_now.train.to}>{top.train_now.sentence}</Link>
            </p>
          )}
        </>
      )}
      {page.costs.length > 0 && (
        <div className="pr-rows" role="list" aria-label="Winning chance lost in 100 moves">
          {page.costs.map((c, i) => {
            const inside = (
              <>
                <b>{c.label}</b>
                <em>{Math.round(c.rate)}</em>
                {c.train ? <Icon name="right" /> : <span />}
                <span className="br" aria-hidden="true">
                  <i style={{ width: `${String((c.rate / most) * 100)}%` }} />
                </span>
              </>
            );
            const cls = i === 0 ? 'pr-row first' : 'pr-row';
            return c.train ? (
              <Link key={c.key} role="listitem" className={cls} to={c.train.to} title={c.train.label}>
                {inside}
              </Link>
            ) : (
              <div key={c.key} role="listitem" className={cls}>
                {inside}
              </div>
            );
          })}
        </div>
      )}
      <p className="pr-note">Winning chance you lose by each kind of mistake, in 100 moves. A row with puzzles opens them.</p>
    </section>
  );
}

/** "Do I win my won games?": the counts and the bar, never a percentage of an empty pile. */
function Wins({ page }: { page: ProgressPage }) {
  const w = page.won;
  if (w === null || w.reached === 0) {
    return (
      <section className="pr-wins" aria-label="Do I win my won games?">
        <div className="pr-kick">Do I win my won games?</div>
        <h2>No won position yet</h2>
        <p>Games where you stood clearly better show up here once some are analysed.</p>
      </section>
    );
  }
  return (
    <section className="pr-wins" aria-label="Do I win my won games?">
      <div className="pr-kick">Do I win my won games?</div>
      <h2>
        {w.won} of {w.reached}
      </h2>
      <p>
        {w.lost_reached === 0 ? 'None of your games reached a lost position.' : `You also saved ${String(w.saved)} of ${plural(w.lost_reached, 'lost one', 'lost ones')}.`}
        {w.too_few ? ' That is too few games to say much yet.' : ''}
      </p>
      <div className="pr-seg" role="img" aria-label={`${String(w.won)} won, ${String(w.drawn)} drawn, ${String(w.lost)} lost`}>
        <i className="w" style={{ flex: w.won }} />
        <i className="d" style={{ flex: w.drawn }} />
        <i className="l" style={{ flex: w.lost }} />
      </div>
      <div className="pr-leg">
        <span>
          <i className="w" />
          <b>{w.won}</b>won
        </span>
        <span>
          <i className="d" />
          <b>{w.drawn}</b>drawn
        </span>
        <span>
          <i className="l" />
          <b>{w.lost}</b>lost
        </span>
      </div>
      {w.show_me !== '' && (
        <Link className="pr-more" to={showMeLink(w.show_me)}>
          Show me the {plural(w.show_count, 'game', 'games')} where I was winning
        </Link>
      )}
    </section>
  );
}

/**
 * The opening to work on, from the openings list (the one marked "Work on this one" there). Until that list has come
 * the card names none: the weakest one of the numbers is often another, and stood there for a moment (Step 10bt).
 */
function Opening({ page }: { page: ProgressPage }) {
  const api = useApi();
  const [state] = useLoad(() => api.openingFamilies());
  const found = state.status === 'ready' ? workOn(state.data) : null;
  const weak = page.numbers.weakest_opening;
  return (
    <section className="pr-opening" aria-label="Which opening needs work?" aria-busy={state.status === 'loading'}>
      <div className="pr-kick">Which opening needs work?</div>
      {state.status === 'loading' ? null : found ? (
        <>
          <h2>{found.family.family}</h2>
          <div className="pr-open">
            <div>
              <p>
                {plural(found.family.games, 'game', 'games')} as {found.side === 'white' ? 'White' : 'Black'}, {found.family.wins === 0 ? 'none won' : `${String(found.family.wins)} won`}.
              </p>
              <Link className="btn" to={treePath(found.family.family, found.side)}>
                Open it
              </Link>
            </div>
            {found.family.line.length > 0 && (
              <MiniBoard
                fen={found.family.line[found.family.line.length - 1]?.fen ?? ''}
                side={found.side}
                label={`${found.family.family}, the main line`}
                marks={[]}
              />
            )}
          </div>
        </>
      ) : weak ? (
        <>
          <h2>{weak.name}</h2>
          <p>
            Early mistakes {lossWords(weak.avg_loss).toLowerCase()}, in {plural(weak.games, 'game', 'games')}.
          </p>
          <Link className="btn" to="/openings">
            Your openings
          </Link>
        </>
      ) : (
        <>
          <h2>None yet</h2>
          <p>Analyse a few games and your weakest opening shows here.</p>
        </>
      )}
    </section>
  );
}

function workOn(all: OpeningFamilies): { family: OpeningFamilies['white'][number]; side: 'white' | 'black' } | null {
  const white = all.white.find((f) => f.work_on);
  if (white) {
    return { family: white, side: 'white' };
  }
  const black = all.black.find((f) => f.work_on);
  return black ? { family: black, side: 'black' } : null;
}

/** All games, or one speed, with how many games each holds (Step 10bi); no choice with one kind only. */
function SpeedChoice({ page, onSpeed }: { page: ProgressPage; onSpeed: (speed: string) => void }) {
  if (page.speeds.length < 2) {
    return null;
  }
  const total = page.speeds.reduce((sum, s) => sum + s.games, 0);
  return (
    <div className="pair" role="group" aria-label="Speed">
      {[{ key: 'all', label: 'All speeds', games: total }, ...page.speeds].map((s) => (
        <button key={s.key} type="button" aria-pressed={page.speed === s.key} onClick={() => onSpeed(s.key)}>
          {s.label} <small>{nf.format(s.games)}</small>
        </button>
      ))}
    </div>
  );
}

function Page({ page, all, setAll, nums, setNums, onPile, onSpeed }: { page: ProgressPage; all: boolean; setAll: (all: boolean) => void; nums: boolean; setNums: (nums: boolean) => void; onPile: (n: number) => void; onSpeed: (speed: string) => void }) {
  return (
    <div className={`page progress-page${nums ? ' nums' : ''}`}>
      <div className="topline">
        <div className="l">
          <h1>Progress</h1>
          <div className="pair" role="group" aria-label="Which games">
            <button type="button" aria-pressed={!all} onClick={() => setAll(false)}>
              Last 100 games
            </button>
            <button type="button" aria-pressed={all} onClick={() => setAll(true)}>
              All games
            </button>
          </div>
          <SpeedChoice page={page} onSpeed={onSpeed} />
        </div>
        <div className="r">
          <button type="button" className="btn quiet" aria-pressed={nums} onClick={() => setNums(!nums)}>
            {nums ? 'Back to the answers' : 'All the numbers'}
          </button>
        </div>
      </div>
      <div className="pr-body">
        {nums ? (
          <NumbersView page={page} onPile={onPile} />
        ) : (
          <div className="block pr-grid">
            <Better page={page} />
            <Costs page={page} />
            <Wins page={page} />
            <Opening page={page} />
          </div>
        )}
      </div>
    </div>
  );
}

function Loaded({ all, setAll, nums, setNums }: { all: boolean; setAll: (all: boolean) => void; nums: boolean; setNums: (nums: boolean) => void }) {
  const api = useApi();
  const [state, reload] = useLoad(() => api.progressPage(all));
  // the pile size is a setting, changed only here; the page then reads again with the new size
  const [saving, setSaving] = useState<ApiError | null>(null);
  const keep = (change: { progress_window: number } | { progress_speed: string }) => {
    setSaving(null);
    api
      .getSettings()
      .then((settings) => api.saveSettings({ ...settings, ...change }))
      .then(reload, (thrown: unknown) => setSaving(toFailure(thrown).error));
  };
  if (state.status === 'loading') {
    return <Loading what="your progress" />;
  }
  if (state.status === 'error') {
    return <Problem error={state.error} onRetry={reload} />;
  }
  if (state.data.games_total === 0) {
    return (
      <Empty title="Nothing to show yet">
        <p>Import your games first, then analyse one, and your progress will show up here.</p>
        <Link className="button" to="/">
          Fetch my games
        </Link>
      </Empty>
    );
  }
  return (
    <>
      {saving && <Problem error={saving} />}
      <Page page={state.data} all={all} setAll={setAll} nums={nums} setNums={setNums} onPile={(progress_window) => keep({ progress_window })} onSpeed={(progress_speed) => keep({ progress_speed })} />
    </>
  );
}

/** Your weaknesses ranked, whether they are improving, and where to go next (Step 10s). */
export function Progress() {
  const [all, setAll] = useState(false);
  const [nums, setNums] = useState(false);
  return <Loaded key={all ? 'all' : 'last'} all={all} setAll={setAll} nums={nums} setNums={setNums} />;
}
