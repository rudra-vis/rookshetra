import { useState } from 'react';
import { Link, useNavigate } from 'react-router';
import { useApi } from '../api/context';
import { type ApiError, type DrillView, type PuzzleList as List, type PuzzleSummary, toFailure } from '../api/client';
import { MiniBoard } from '../board/miniBoard';
import { type Choice, Choose } from '../look/Choose';
import { Icon } from '../look/icons';
import { DrillOptions, drillStartOf } from './Drills';
import { Problem } from './Feedback';
import { More, PageSize } from './Paging';
import { useKeptPage, useRows } from './pageSize';
import { type Chosen, NOTHING, filtering, queryOf, statesOf, walkQuery, withState } from './puzzleFilter';
import { ORDERS, type Tried, chosenDrills, chosenPuzzles, drillTried, keeps, kindOf, puzzleTried, stateLine, todayHere } from './puzzleHistory';
import { rememberWalk, useDrillChoice } from './session';
import { useLoad } from './useLoad';
import { dayText, plural, whenText } from './words';

const sideOf = (side: string): 'white' | 'black' => (side.toLowerCase() === 'black' ? 'black' : 'white');
export const moveOf = (p: PuzzleSummary): number => Math.floor(p.ply / 2) + 1;
export const tint = (uci: string | null): string[] => (uci === null ? [] : [uci.slice(0, 2), uci.slice(2, 4)]);

export function whenWords(p: PuzzleSummary, today: string): string {
  if (!p.tried && p.state === 'new') {
    return 'New';
  }
  return p.due_today ? 'Due today' : `Due ${whenText(today, p.due)}, ${dayText(p.due)}`;
}

/** "Any opening", then each one there is with its count. */
const orAny = (any: string, chips: List['filters']['themes'], name = (c: { key: string; label: string }) => c.label): Choice[] => [{ value: '', name: any }, ...chips.map((c) => ({ value: c.key, name: name(c), count: c.count }))];

const AREAS: Record<string, string> = { opening: 'Opening', middlegame: 'Middlegame', endgame: 'Endgame' };
const STATES = [
  ['new', 'New'],
  ['solved', 'Solved'],
  ['wrong', 'Got wrong'],
  ['due', 'Due today'],
] as const;

const Mark = ({ state }: { state: string }) => (state === 'solved' ? <Icon name="ok" /> : state === 'wrong' ? <Icon name="close" className="i miss" /> : null);

function chip(on: boolean, text: string, press: () => void, count?: number) {
  return (
    <button key={text} type="button" aria-pressed={on} onClick={press}>
      {text}
      {count !== undefined && <small>{count}</small>}
    </button>
  );
}

/** The search box and the order. */
function Bar({ chosen, set }: { chosen: Chosen; set: (patch: Partial<Chosen>) => void }) {
  // the box holds its own words, so typing never waits for the address; Back and "Show all" still reach it
  const [seen, setSeen] = useState(chosen.q);
  const [text, setText] = useState(chosen.q ?? '');
  if (chosen.q !== seen) {
    setSeen(chosen.q);
    setText(chosen.q ?? '');
  }
  const type = (words: string) => {
    setText(words);
    setSeen(words || null);
    set({ q: words || null });
  };
  const endgames = chosen.view === 'endgames';
  return (
    <div className="lbar">
      <div className="pair" role="group" aria-label="What to list">
        <button type="button" aria-pressed={!endgames} onClick={() => set({ view: null })}>
          Puzzles
        </button>
        <button type="button" aria-pressed={endgames} onClick={() => set({ view: 'endgames', theme: null, family: null, phase: null, group: null, kind: null, fresh: false })}>
          Endgames
        </button>
      </div>
      <div className="find" role="search">
        <Icon name="find" className="i" />
        <input
          type="search"
          aria-label="Search this list"
          placeholder="opponent, opening, 20 dec or last 7 days"
          autoComplete="off"
          spellCheck={false}
          value={text}
          onChange={(e) => type(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Escape') {
              e.preventDefault();
              type('');
            }
          }}
        />
      </div>
      <Choose label="Order" value={chosen.order ?? ''} set={chosen.order !== null} choices={ORDERS} onChoose={(order) => set({ order: order || null })} />
    </div>
  );
}

/** The chips of the kinds of mistake and the other filters puzzles have. */
function KindChips({ list, chosen, set }: { list: List; chosen: Chosen; set: (patch: Partial<Chosen>) => void }) {
  const reasons = list.reasons;
  // the kinds of mistake have a chip each; a theme, phase or other group only shows when a link from Progress chose it
  const odd = list.filters.groups.find((c) => c.key === chosen.group && !c.key.startsWith('reason:'));
  const punish = list.puzzles.filter((p) => p.kind === 'punish').length;
  return (
    <>
      {chip(chosen.group === null && chosen.kind === null, 'Every kind', () => set({ group: null, kind: null }))}
      {reasons.map((r) => chip(chosen.group === r.key, r.label, () => set({ group: chosen.group === r.key ? null : r.key, kind: null }), r.total))}
      {odd && chip(true, odd.label, () => set({ group: null }), odd.count)}
      {punish > 0 && chip(chosen.kind === 'punish', 'Punish it', () => set({ kind: chosen.kind === 'punish' ? null : 'punish', group: null }), punish)}
      {/* an old link can still ask for it */}
      {chosen.fresh && chip(true, 'Not solved yet', () => set({ fresh: false }))}
      <Choose label="Any part of the game" value={chosen.phase ?? ''} set={chosen.phase !== null} choices={orAny('Any part of the game', list.filters.phases, (c) => AREAS[c.key] ?? c.label)} onChoose={(phase) => set({ phase: phase || null })} />
      <Choose label="Any opening" value={chosen.family ?? ''} set={chosen.family !== null} choices={orAny('Any opening', list.filters.families)} onChoose={(family) => set({ family: family || null })} />
      <Choose label="Any pattern" value={chosen.theme ?? ''} set={chosen.theme !== null} choices={orAny('Any pattern', list.filters.themes)} onChoose={(theme) => set({ theme: theme || null })} />
    </>
  );
}

function PuzzleCards({ list, kept, query }: { list: List; kept: PuzzleSummary[]; query: string }) {
  return (
    <>
      {kept.map((p) => (
        <Link key={p.id} role="listitem" className="pa" to={`/puzzles/${String(p.id)}${query}`}>
          <MiniBoard fen={p.fen} side={sideOf(p.side)} label={`Puzzle ${String(p.id)}, ${p.side} to move`} marks={tint(p.last_move)} />
          <b>
            <Mark state={p.state} />
            {kindOf(p, list)}
          </b>
          <small>
            {p.side} to move, move {moveOf(p)}
          </small>
          {p.opponent !== '' && <small>vs {p.opponent}</small>}
          <small className="tline">{stateLine(puzzleTried(p, list))}</small>
          {(p.state !== 'new' || p.tried) && <small>{whenWords(p, list.today)}</small>}
        </Link>
      ))}
    </>
  );
}

function DrillCards({ kept, onStart }: { kept: DrillView[]; onStart: (drill: DrillView) => void }) {
  return (
    <>
      {kept.map((d) => (
        <div key={`${String(d.game_id)}:${String(d.ply)}`} role="listitem">
          <button type="button" className="pa" onClick={() => onStart(d)}>
            <MiniBoard fen={d.fen} side={sideOf(d.color)} label={`Endgame against ${d.opponent}, move ${String(d.move_number)}`} />
            <b>
              <Mark state={d.state} />
              vs {d.opponent}, move {d.move_number}
            </b>
            {/* what happened in the game and what the position was worth, from the drill's own words */}
            <small>{d.text.slice(d.text.indexOf(': ') + 2)}</small>
            <small className="tline">{stateLine(drillTried(d))}</small>
            <small>{d.due ? 'Due today' : d.due_on !== null ? `Comes back ${dayText(d.due_on)}` : `Game of ${dayText(d.date)}`}</small>
          </button>
        </div>
      ))}
    </>
  );
}

/** Every puzzle and endgame as small boards, with their history and the ways to find one (Step 10bf). */
export function PuzzleList({ list, chosen, set }: { list: List; chosen: Chosen; set: (patch: Partial<Chosen>) => void }) {
  const api = useApi();
  const navigate = useNavigate();
  const choice = useDrillChoice();
  const [drills, reload] = useLoad(() => api.drillsList());
  const [problem, setProblem] = useState<ApiError | null>(null);
  const today = todayHere();
  const endgames = chosen.view === 'endgames';
  const ready = drills.status === 'ready' ? drills.data : null;
  const all: Tried[] = endgames ? (ready?.drills ?? []).map(drillTried) : list.puzzles.map((p) => puzzleTried(p, list));
  // no number while the endgames are still being read: a 0 would say there are none
  const count = (state: string) => (endgames && ready === null ? undefined : all.filter((t) => keeps(t, { ...NOTHING, state }, today)).length);
  const kept = endgames ? [] : chosenPuzzles(list, chosen, today);
  const keptDrills = chosenDrills(ready?.drills ?? [], chosen, today);
  // a page at a time (Step 10bj): 499 boards at once took seconds to draw
  const query = queryOf(chosen);
  const [rows, more] = useRows(`puzzles${query}`);
  useKeptPage(`puzzles${query}`);
  const found = endgames ? keptDrills.length : kept.length;
  const states = statesOf(chosen);

  /** Walks through what the choice keeps, in the order shown, as it is now. */
  function walk() {
    rememberWalk(kept.map((p) => p.id));
    void navigate(`/puzzles/${String(kept[0]?.id)}${walkQuery(chosen)}`);
  }

  async function start(drill: DrillView) {
    setProblem(null);
    try {
      // a finished drill that is still on the board is already kept: it makes way
      const now = await api.playState();
      if (now?.drill && now.ended !== null) {
        await api.playDiscard();
      }
      await api.drillStart(drillStartOf(drill, choice));
      void navigate('/play');
    } catch (thrown) {
      setProblem(toFailure(thrown).error);
    }
  }

  const none = (what: string, all: string) => (
    <p className="note3 none">
      {what}{' '}
      <button type="button" className="btn quiet" onClick={() => set({ ...NOTHING, all: true, view: chosen.view })}>
        {all}
      </button>
    </p>
  );

  return (
    <>
      <Bar chosen={chosen} set={set} />
      <div className="chips2" role="group" aria-label="Filters">
        {STATES.map(([key, label]) => chip(states.includes(key), label, () => set({ state: withState(chosen, key) }), count(key)))}
        <span className="sep" />
        {endgames ? (
          <span className="dopts">
            <DrillOptions />
          </span>
        ) : (
          <KindChips list={list} chosen={chosen} set={set} />
        )}
      </div>
      {problem && (
        <div className="lproblem">
          <Problem error={problem} />
          {problem.code === 'game_in_progress' && (
            <Link className="btn quiet" to="/play">
              Go to the game
            </Link>
          )}
        </div>
      )}
      {found > 0 && (
        <div className="ginfo">
          {endgames ? (
            <p>
              A drill is not a game: it counts in none of your numbers.
              {ready !== null && ready.waiting > 0 ? ` ${plural(ready.waiting, 'more endgame', 'more endgames')} after analysis.` : ''}
            </p>
          ) : (
            filtering(chosen) && (
              <span className="walk">
                <button type="button" className="btn" onClick={walk}>
                  Start ({found})
                </button>
                {chosen.order === null && states.length > 1 && states.includes('wrong') && <span>The ones you got wrong come first</span>}
              </span>
            )
          )}
          <p className="gcount" role="status">
            {Math.min(rows, found)} of {found} shown
          </p>
          <PageSize />
        </div>
      )}
      {/* a list holds cards only: a message in its place is not one */}
      <div className="block pall">
        {!endgames ? (
          kept.length === 0 ? (
            none('No puzzle matches those filters. Take one filter away.', 'Show all puzzles')
          ) : (
            <div role="list" aria-label="All puzzles">
              <PuzzleCards list={list} kept={kept.slice(0, rows)} query={query} />
            </div>
          )
        ) : drills.status === 'loading' ? (
          <p className="note3 none" role="status">
            Loading your endgames…
          </p>
        ) : drills.status === 'error' ? (
          <div className="none">
            <Problem error={drills.error} onRetry={reload} />
          </div>
        ) : drills.data.drills.length === 0 ? (
          <p className="note3 none">No endgame drills yet. They come from your analysed games that reach an endgame.</p>
        ) : keptDrills.length === 0 ? (
          none('No endgame matches those filters. Take one filter away.', 'Show all endgames')
        ) : (
          <div role="list" aria-label="All endgames">
            <DrillCards kept={keptDrills.slice(0, rows)} onStart={(d) => void start(d)} />
          </div>
        )}
        {found > rows && <More left={found - rows} onMore={more} />}
      </div>
    </>
  );
}
