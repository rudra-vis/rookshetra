import { Link, useSearchParams } from 'react-router';
import { useApi } from '../api/context';
import type { PuzzleList } from '../api/client';
import { MiniBoard } from '../board/miniBoard';
import { Banner } from '../look/Banner';
import { learnPath } from './Learn';
import { drillPath } from './OpeningDrill';
import { PracticeSection } from './Practice';
import { type Chosen, NOTHING, filterOf, filtering, queryOf } from './puzzleFilter';
import { PuzzleList as AllOfThem, moveOf, tint } from './PuzzleList';
import { squareOf, useTen } from './puzzleTen';
import { useSession } from './session';
import { useLoad } from './useLoad';
import { plural } from './words';
import './puzzles.css';

/** The next puzzle with its board, and four numbers about all of them. */
function Next({ list, chosen }: { list: PuzzleList; chosen: Chosen }) {
  const ten = useTen(list);
  // the squares read what this visit has finished; re-draw when that changes
  useSession();
  const query = queryOf(chosen);
  const ids = ten?.ids ?? [];
  const states = ids.map((id) => squareOf(id, list));
  const todo = ids.filter((_, i) => states[i] === '');
  // today's ten first; with no ten (Today cannot say), whatever is waiting
  const nextId = todo[0] ?? list.order[0];
  const p = nextId === undefined ? undefined : list.puzzles.find((x) => x.id === nextId);
  const sideOf = p?.side === 'Black' ? 'black' : 'white';
  const finished = ids.length > 0 && todo.length === 0;
  const doneCount = ids.length - todo.length;
  const kick = finished ? 'Done for today' : ids.length > 0 ? `Puzzle ${String(doneCount + 1)} of ${String(ids.length)}` : 'Next puzzle';
  const left = ids.length > 0 ? todo.length : list.order.length;
  const old = ten?.old ?? 0;
  return (
    <div className="block pz1">
      <section className={finished ? 'pnext won' : 'pnext'} aria-label="The next puzzle">
        <div className="tx">
          <div className="kick">{kick}</div>
          {p === undefined ? (
            <>
              <h2>{finished ? `All ${String(ids.length)} done` : 'Nothing is waiting today'}</h2>
              <p>{list.later > 0 ? `${plural(list.later, 'puzzle comes', 'puzzles come')} back on later days.` : 'Answer a puzzle from the list of all of them.'}</p>
            </>
          ) : (
            <>
              <h2>{finished ? `All ${String(ids.length)} done` : `${p.side} to move`}</h2>
              <p>{finished ? 'Tomorrow brings new ones. You can go on with the next one waiting.' : `From your game, move ${String(moveOf(p))}. Find the best move.`}</p>
              <Link className="btn" to={`/puzzles/${String(p.id)}${query}`}>
                {finished ? 'Go on' : doneCount > 0 ? 'Go on' : 'Solve it'}
              </Link>
            </>
          )}
        </div>
        {finished && <Banner />}
        {p !== undefined && !finished && <MiniBoard fen={p.fen} side={sideOf} label={`The next puzzle, ${p.side} to move`} marks={tint(p.last_move)} />}
      </section>
      <section className="pinfo" aria-label="Your puzzles in numbers">
        <div>
          <b>{left}</b>
          <span>{ids.length > 0 ? `left for today, ${String(old)} old and ${String(ids.length - old)} new` : 'waiting today'}</span>
        </div>
        <div>
          <b>{list.streak}</b>
          <span>{list.streak > 0 ? (list.streak === 1 ? 'day in a row' : 'days in a row') : 'days in a row. Answer a puzzle today to start a streak.'}</span>
        </div>
        <div>
          <b>{list.numbers.first_try_percent === null ? '–' : `${String(list.numbers.first_try_percent)}%`}</b>
          <span>right the first time</span>
        </div>
        <div>
          <b>{list.numbers.solved}</b>
          <span>solved of {list.numbers.total}</span>
        </div>
      </section>
    </div>
  );
}

/** "Train one mistake": the kinds of mistake his puzzles come from, each with how many are solved. */
function Mistakes({ list }: { list: PuzzleList }) {
  const shown = list.reasons.slice(0, 6);
  if (shown.length === 0) {
    return null;
  }
  const start = shown.findIndex((r) => r.total > r.solved);
  return (
    <>
      <div className="h4">
        <h2>Train one mistake</h2>
        <span>From your own games</span>
      </div>
      <div className="block weak" role="group" aria-label="Weakness">
        {shown.map((r, i) => (
          <Link key={r.key} className={i === start ? 'wk on' : 'wk'} to={`/puzzles${queryOf({ ...NOTHING, group: r.key })}`}>
            <b>{r.label}</b>
            <span className="nn">{r.total}</span>
            <span className="pr" aria-hidden="true">
              <i style={{ width: `${String(r.total === 0 ? 0 : (r.solved / r.total) * 100)}%` }} />
            </span>
            <small>
              {r.solved} solved{i === start ? '. Start here.' : ''}
            </small>
          </Link>
        ))}
      </div>
    </>
  );
}

/** The one place to train: the next puzzle, what to train, all of them (Steps 10n, 10ax). */
export function Hub({ list }: { list: PuzzleList }) {
  const api = useApi();
  const [params, setParams] = useSearchParams();
  const chosen = filterOf(params);
  const showAll = chosen.all || filtering(chosen);
  const set = (patch: Partial<Chosen>) => setParams(queryOf({ ...chosen, ...patch, all: true }).replace(/^\?/, ''), { replace: true });
  const [lines] = useLoad(() => api.drillLines());
  const due = lines.status === 'ready' ? lines.data.due : [];
  const first = due[0];
  // the openings that were learned and are back today (Step 10br)
  const [learned] = useLoad(() => api.lessons());
  const back = learned.status === 'ready' ? learned.data.filter((l) => l.due) : [];
  const lesson = back[0];
  // the list with the wrong ones and those not done yet; Start there walks through them (Step 10bj)
  const wrong = list.puzzles.filter((p) => p.state === 'wrong').length;
  const redoing = queryOf({ ...NOTHING, state: 'wrong,new' });
  const redo = wrong > 0 && chosen.view === null && chosen.state !== 'wrong,new' && (
    <Link className="btn quiet" to={`/puzzles${redoing}`}>
      Redo my wrong ones ({wrong})
    </Link>
  );
  return (
    <div className="page puzzle-hub">
      <div className="topline">
        <div className="l">
          <h1>{showAll ? 'All puzzles and endgames' : 'Puzzles'}</h1>
          <span className="note3">{chosen.view === 'endgames' ? 'From your own games, against full-strength Stockfish' : showAll ? `${plural(list.numbers.total, 'puzzle', 'puzzles')}, all from your own games` : list.later > 0 ? plural(list.later, 'more comes back on a later day', 'more come back on later days') : ''}</span>
        </div>
        <div className="r">
          {redo}
          {showAll ? (
            <button type="button" className="btn quiet" onClick={() => setParams('', { replace: true })}>
              Back to the overview
            </button>
          ) : (
            <>
              {first && (
                <Link className="btn quiet" to={drillPath(first.id)}>
                  {plural(due.length, 'opening drill', 'opening drills')}
                </Link>
              )}
              {lesson && (
                <Link className="btn quiet" to={learnPath(lesson.id)}>
                  {plural(back.length, 'opening to repeat', 'openings to repeat')}
                </Link>
              )}
              {list.endgames_due > 0 && (
                <Link className="btn quiet" to="/puzzles?all=1&view=endgames">
                  {plural(list.endgames_due, 'endgame', 'endgames')}
                </Link>
              )}
              <button type="button" className="btn quiet" onClick={() => setParams('all=1', { replace: true })}>
                All {list.numbers.total} puzzles
              </button>
            </>
          )}
        </div>
      </div>
      <div className="pzbody">
        {showAll ? (
          <AllOfThem list={list} chosen={chosen} set={set} />
        ) : (
          <>
            <Next list={list} chosen={chosen} />
            <Mistakes list={list} />
            <PracticeSection />
          </>
        )}
      </div>
    </div>
  );
}
