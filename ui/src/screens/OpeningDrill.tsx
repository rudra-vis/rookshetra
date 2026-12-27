// Opening drills (Step 10q, 10ax): the run itself, on the same board page as a puzzle.
// A line is one habit: his usual moves up to his usual first slip, the better move there, then
// two more of his moves. The screen judges the run from the line alone.
import { type FormEvent, useCallback, useEffect, useRef, useState } from 'react';
import { Link, useParams } from 'react-router';
import { useApi } from '../api/context';
import { type ApiError, type DrillAnswer, type DrillLineView, type LegalMove, toFailure } from '../api/client';
import { Board } from '../board/Board';
import { Acts, BoardFrame, Deck, IconButton, Say, Tools } from '../look/Deck';
import { Icon } from '../look/icons';
import { Tour, type TourStep } from '../look/Tour';
import { Breadcrumb } from './Breadcrumb';
import { Loading, Problem } from './Feedback';
import { type Loaded, useLoad } from './useLoad';
import './puzzles.css';
import { useShowLegal } from './useShowLegal';
import { MAX_MISSES, START_RUN, giveUp, isOver, outcome, play, reply, scriptOf, typedMove } from './drillRun';
import { CardAbout, CardPiece, type Row } from './CardAbout';
import { dayText, plural } from './words';

/** The address of one drill run. */
export function drillPath(id: string): string {
  return `/drill/${encodeURIComponent(id)}`;
}

/** One run of one line. */
export function OpeningDrillScreen() {
  const { id = '' } = useParams();
  // "Run it again" starts a fresh screen that reads the line again, as its schedule has moved
  const [round, setRound] = useState(0);
  // one route element serves every line: a change of address starts a new run (B-191)
  return <DrillLoader key={`${id}|${String(round)}`} id={id} again={() => setRound((n) => n + 1)} />;
}

function DrillLoader({ id, again }: { id: string; again: () => void }) {
  const api = useApi();
  const [state, reload] = useLoad(() => api.drillLine(id));
  if (state.status === 'loading') {
    return <Loading what="this line" />;
  }
  if (state.status === 'error') {
    return (
      <>
        <Breadcrumb items={[{ label: 'Openings', to: '/openings' }, { label: 'Drill' }]} />
        <Problem error={state.error} onRetry={reload} />
        <p>
          <Link className="button secondary" to="/openings">
            Your openings
          </Link>
        </p>
      </>
    );
  }
  return <Run view={state.data} again={again} />;
}

const STEP_MS = 450;

function Run({ view, again }: { view: DrillLineView; again: () => void }) {
  const api = useApi();
  const showDots = useShowLegal(api);
  const script = scriptOf(view);
  const [run, setRun] = useState(START_RUN);
  const [answer, setAnswer] = useState<DrillAnswer | null>(null);
  const [problem, setProblem] = useState<{ code: string; message: string } | null>(null);
  const [typed, setTyped] = useState('');
  const [typing, setTyping] = useState(false);
  const [how, setHow] = useState(false);
  const sent = useRef(false);
  const family = `${view.family} as ${view.side === 'white' ? 'White' : 'Black'}`;
  const crumbs = [{ label: 'Openings', to: '/openings' }, { label: `Drill: ${family}` }];

  const over = script !== null && isOver(run, script);
  const next = script?.moves[run.at];
  const myTurn = script !== null && !over && next?.mine === true;
  const fen = script ? (script.fens[Math.min(run.at, script.moves.length)] ?? script.fens[0] ?? '') : '';

  // the app plays the other side's reply after a short pause, so the move can be seen
  useEffect(() => {
    if (script === null || over || myTurn) {
      return undefined;
    }
    const timer = setTimeout(() => setRun((r) => reply(r, script)), STEP_MS);
    return () => clearTimeout(timer);
  }, [script, over, myTurn, run.at]);

  // the legal moves of the position his move is made in
  const [loaded, setLoaded] = useState<{ fen: string; state: Loaded<LegalMove[]> } | null>(null);
  useEffect(() => {
    if (!myTurn) {
      return undefined;
    }
    let active = true;
    api.legalMoves(fen).then(
      (data) => active && setLoaded({ fen, state: { status: 'ready', data } }),
      (thrown: unknown) => active && setLoaded({ fen, state: { status: 'error', error: toFailure(thrown).error } }),
    );
    return () => {
      active = false;
    };
  }, [api, fen, myTurn]);
  const legal: Loaded<LegalMove[]> = loaded?.fen === fen ? loaded.state : { status: 'loading' };

  // a finished run is one answer, once; when saving fails the end screen says so and offers Try again
  const [saveError, setSaveError] = useState<ApiError | null>(null);
  const save = useCallback(() => {
    setSaveError(null);
    api.answerDrill(view.id, run.misses).then(setAnswer, (thrown: unknown) => setSaveError(toFailure(thrown).error));
  }, [api, view.id, run.misses]);
  useEffect(() => {
    if (!over || sent.current) {
      return;
    }
    sent.current = true;
    save();
  }, [over, save]);

  if (script === null) {
    return (
      <>
        <Breadcrumb items={crumbs} />
        <Problem error={{ code: 'bad_line', message: 'This line could not be set up. Open your openings list and try another.' }} />
      </>
    );
  }

  function submit(uci: string): boolean {
    if (script === null) {
      return false;
    }
    const result = play(run, script, uci, view.slip.uci);
    setRun(result.run);
    setProblem(null);
    return result.right;
  }

  function onForm(e: FormEvent) {
    e.preventDefault();
    const found = legal.status === 'ready' ? typedMove(typed, legal.data) : undefined;
    if (!found) {
      setProblem({ code: 'illegal_move', message: 'That is not a legal move here. Type it like Nf3 or g1f3.' });
      return;
    }
    submit(found.uci);
    setTyped('');
  }

  const side = view.side === 'white' ? 'white' : 'black';
  const told = run.told;
  const arrow = told && !over ? { from: told.uci.slice(0, 2), to: told.uci.slice(2, 4) } : null;
  const last = run.at > 0 && script.moves[run.at - 1] ? script.moves[run.at - 1] : undefined;
  const lastMove = last ? { from: last.uci.slice(0, 2), to: last.uci.slice(2, 4) } : null;
  const left = MAX_MISSES - run.misses;

  let status: string;
  if (over) {
    status = '';
  } else if (told) {
    status = run.slipped
      ? `That is your usual move, and it is the slip. The better move is ${told.san}: play it.`
      : told.kind === 'question'
        ? `Not that one. The better move is ${told.san}: play it.`
        : told.kind === 'follow'
          ? `Not that one. The better line goes on with ${told.san}: play it.`
          : `Not that one. Your usual move here is ${told.san}: play it.`;
  } else if (myTurn && next?.kind === 'question') {
    status = `This is where you usually play ${view.slip.san}. Find a better move.`;
  } else if (myTurn && next?.kind === 'follow') {
    status = 'Good. Keep going with the better line.';
  } else if (myTurn) {
    status = 'Your move. Play what you usually play here.';
  } else {
    status = 'Their move.';
  }

  const steps: TourStep[] = [
    { h: 'A drill', p: 'Play the moves you always play. At the move you keep getting wrong, find the better one, then go on with the line.', pic: <Icon name="openings" className="i big" />, at: '.bbd' },
    { h: 'Three wrong moves', p: 'A wrong move, or asking for the move, costs one. Three end the run. A clean run comes back later, the others tomorrow.', pic: <Icon name="clock" className="i big" />, at: '.tries' },
  ];
  // the buttons are there only when the legal moves of the position are in (B-197)
  const tools =
    !over && myTurn && legal.status === 'ready'
      ? [
          { id: 'type', name: 'Type a move', icon: 'type' as const, on: typing, onPress: () => setTyping((t) => !t) },
          { id: 'show', name: 'Show me the move', icon: 'eye' as const, pressable: false, onPress: () => setRun((r) => giveUp(r, script)) },
        ]
      : [];
  return (
    <BoardFrame
      className="puzzle-page"
      bar={false}
      top={
        <div className="who">
          <Link className="ic back1" to="/openings" aria-label="Back to all openings" title="All openings">
            <Icon name="left" />
          </Link>
          <b>{view.family}</b>
          <span className="chip1">As {view.side === 'white' ? 'White' : 'Black'}</span>
        </div>
      }
      board={
        <div className="bbd">
          {myTurn && legal.status === 'ready' ? (
            <Board
              fen={fen}
              orientation={side}
              label={`Drill position, ${side === 'white' ? 'White' : 'Black'} to move`}
              legal={legal.data}
              side={side}
              showDots={showDots}
              onMove={submit}
              arrow={arrow}
              lastMove={lastMove}
              lastArrow={lastMove}
            />
          ) : (
            <Board fen={fen} orientation={side} label="Drill position" arrow={arrow} lastMove={lastMove} lastArrow={lastMove} />
          )}
        </div>
      }
      bottom={
        <div className="who">
          <span className={`ava ${side === 'white' ? 'w' : 'b'}`}>
            <svg viewBox="0 0 40 40" aria-hidden="true">
              <use href={side === 'white' ? '#pc-wk' : '#pc-bk'} />
            </svg>
          </span>
          <b>You</b>
          {myTurn && !over && (
            <span className={side === 'black' ? 'turn b' : 'turn'}>
              <i />
              {side === 'white' ? 'White' : 'Black'} to move
            </span>
          )}
        </div>
      }
      deck={
        <Deck label="The drill">
          <Say label="This drill">
            <div className="k-top">
              Drill
              <span className="k-gap" />
              <IconButton icon="ask" label="How this works" pressed={how} onClick={() => setHow(!how)} />
            </div>
            {over ? (
              <End view={view} run={run} answer={answer} saveError={saveError} retry={save} />
            ) : (
              <>
                <h2>Drill: {view.family}</h2>
                <p>
                  Play your usual moves from memory. At the question, find the move that is better than your usual one.{' '}
                  {view.practice && view.due_on !== null ? 'This is practice: it will not change your schedule.' : 'This one is due today.'}
                </p>
                <div className="drill-status" aria-live="polite">
                  <p>{status}</p>
                  {problem && <Problem error={problem} />}
                </div>
                {typing && myTurn && legal.status === 'ready' && (
                  <form className="typed" onSubmit={onForm} noValidate>
                    <input id="drill-move" aria-label="Your move" placeholder="Your move, like Nf3" autoComplete="off" spellCheck={false} value={typed} onChange={(e) => setTyped(e.target.value)} />
                    <button type="submit" className="btn">
                      Play it
                    </button>
                  </form>
                )}
                <div className="tries">
                  <span>
                    Wrong moves: {run.misses} of {MAX_MISSES}. {left === 1 ? 'One more ends the run.' : ''}
                  </span>
                  <span className="dots" aria-hidden="true">
                    {[0, 1, 2].map((i) => (
                      <i key={i} className={i < left ? 'on' : ''} />
                    ))}
                  </span>
                </div>
                <p>Showing the move counts as a wrong move.</p>
              </>
            )}
            {legal.status === 'error' && <Problem error={legal.error} />}
            <CardAbout rows={drillRows(view, answer)} />
            <CardPiece piece={side === 'white' ? 'wn' : 'bn'} />
          </Say>
          {tools.length > 0 && <Tools items={tools} />}
          {over && (
            <Acts label="This drill">
              <Link className="act side" to="/puzzles">
                Back to Puzzles
              </Link>
              <Link className="act side" to="/openings">
                Your openings
              </Link>
              <button type="button" className="act main" onClick={again}>
                Run it again
              </button>
            </Acts>
          )}
          {how && <Tour steps={steps} onClose={() => setHow(false)} />}
        </Deck>
      }
    />
  );
}

function End({
  view,
  run,
  answer,
  saveError,
  retry,
}: {
  view: DrillLineView;
  run: { misses: number };
  answer: DrillAnswer | null;
  saveError: ApiError | null;
  retry: () => void;
}) {
  const how = outcome({ ...START_RUN, misses: run.misses });
  const headline =
    how === 'clean'
      ? 'Clean run: every move from memory.'
      : how === 'misses'
        ? `Done, with ${String(run.misses)} wrong ${run.misses === 1 ? 'move' : 'moves'}.`
        : 'The run ended at the third wrong move.';
  return (
    <div className="drill-end" aria-live="polite">
      <h2>{headline}</h2>
      <p>
        At the question the better move was <strong>{view.answer.san}</strong>, not {view.slip.san}
        {view.source === 'book' ? ' (a move of the opening book).' : ' (the move the engine found in your games).'}
      </p>
      {saveError !== null ? (
        <>
          <Problem error={saveError} onRetry={retry} />
          <p className="note">The run is not saved yet: the schedule and the streak miss it until it is.</p>
        </>
      ) : answer === null ? (
        <p className="note">Saving the answer…</p>
      ) : answer.practice ? (
        <p className="note">This was practice: your schedule did not change. The line comes back on {dayText(answer.next_due)}.</p>
      ) : (
        <p className="note">The line comes back on {dayText(answer.next_due)}.</p>
      )}
    </div>
  );
}

/** The line, how often it was done on its day, and when it comes back (Step 10bi). */
function drillRows(view: DrillLineView, answer: DrillAnswer | null): Row[] {
  const counted = answer !== null && !answer.practice;
  const done = view.done + (counted ? 1 : 0);
  const last = counted ? 'today' : view.last_done === null ? null : dayText(view.last_done);
  const back = answer !== null ? dayText(answer.next_due) : view.practice && view.due_on !== null ? dayText(view.due_on) : 'Today';
  return [
    ['Line', `${view.family}, as ${view.side === 'white' ? 'White' : 'Black'}`],
    ['Done', done === 0 ? 'Not yet' : `${plural(done, 'time', 'times')}${last === null ? '' : `, last ${last}`}`],
    ['Comes back', back],
  ];
}
