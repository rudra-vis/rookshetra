// "Learn it" (Step 10br): one opening in three parts. Watch it, play it against the answers players
// really give, then play it from memory. A wrong move is explained and tried again; the opening comes
// back on later days, like the drills. The run itself is `learnRun.ts`; this is what it looks like.
import { type FormEvent, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { Link, useParams } from 'react-router';
import { useApi } from '../api/context';
import { type ApiError, type DrillAnswer, type LegalMove, type LessonView, toFailure } from '../api/client';
import { Board } from '../board/Board';
import { Acts, BoardFrame, Deck, IconButton, Say } from '../look/Deck';
import { Icon } from '../look/icons';
import { MovesLine } from '../look/MovesLine';
import { Tour, type TourStep } from '../look/Tour';
import { CardPiece } from './CardAbout';
import { typedMove } from './drillRun';
import { Loading, Problem } from './Feedback';
import { allOver, fenAt, forgive, goodToo, nextOf, nextWalk, shareText, show, type Stage, startRun, step, tryMove, walkOver, walksOf } from './learnRun';
import { treePath } from './Openings';
import { moveLabel } from './PlayBoard';
import { type Loaded, useLoad } from './useLoad';
import { useShowLegal } from './useShowLegal';
import { dayText, plural } from './words';
import './openings.css';
import './puzzles.css';

/** The address of a lesson; `id` is `white:Scotch Game` or `white:Scotch Game: Lolli Variation`. */
export function learnPath(id: string): string {
  return `/learn/${encodeURIComponent(id)}`;
}

export function LearnScreen() {
  const { id = '' } = useParams();
  // "Do it again" starts a fresh screen that reads the lesson again, as its day has moved
  const [round, setRound] = useState(0);
  return <LessonLoader key={`${id}|${String(round)}`} id={id} again={() => setRound((n) => n + 1)} />;
}

function LessonLoader({ id, again }: { id: string; again: () => void }) {
  const api = useApi();
  const [state, reload] = useLoad(() => api.lesson(id));
  if (state.status === 'loading') {
    return (
      <div className="page">
        <Loading what="this lesson" />
      </div>
    );
  }
  if (state.status === 'error') {
    return (
      <div className="page">
        <Problem error={state.error} onRetry={reload} />
        <p>
          <Link to="/openings">Back to your openings</Link>
        </p>
      </div>
    );
  }
  return <Lesson view={state.data} again={again} />;
}

const STAGES: [Stage, string][] = [
  ['watch', 'Watch'],
  ['play', 'Play it'],
  ['memory', 'From memory'],
];

const TOUR: TourStep[] = [
  { h: 'Watch', p: 'See the opening once, move by move, with the answer most players give.', pic: <Icon name="eye" className="i big" />, at: '.prog1' },
  { h: 'Play it', p: 'Now you make your moves. The card says what to look for, and a wrong move tells you why it is wrong.', pic: <Icon name="hint" className="i big" />, at: '.bbd' },
  { h: 'From memory', p: 'The same with no help. The opening then comes back on a later day, on Today. The fewer wrong moves, the later.', pic: <Icon name="clock" className="i big" />, at: '.prog1' },
];

/** The other side's move is played after a short wait, so that it can be seen; longer after the board went back. */
const REPLY_MS = 450;
const BACK_MS = 1000;

/** What the engine says about a wrong move: nothing yet, the reason, or that it was a good one too. */
type Verdict = { uci: string; san: string; good: boolean; text: string | null };

function Lesson({ view, again }: { view: LessonView; again: () => void }) {
  const api = useApi();
  const showDots = useShowLegal(api);
  const side = view.side === 'black' ? 'black' : 'white';
  const name = view.variation ?? view.family;
  const page = treePath(view.family, side, view.variation);

  // an opening that is back today starts from memory; a new one, or one learned again, from the start
  const [stage, setStage] = useState<Stage>(view.done > 0 && view.due ? 'memory' : 'watch');
  const walks = useMemo(() => walksOf(view, stage, view.done), [view, stage]);
  const [run, setRun] = useState(() => startRun(walks));
  // the position being looked at, when the user went back with the arrows; `null` is the one to play
  const [back, setBack] = useState<number | null>(null);
  const [verdict, setVerdict] = useState<Verdict | null>(null);
  const [typing, setTyping] = useState(false);
  const [typed, setTyped] = useState('');
  const [typedWrong, setTypedWrong] = useState(false);
  const [how, setHow] = useState(false);

  const walk = walks[run.walk];
  const moves = walk?.moves ?? [];
  const next = nextOf(walks, run);
  const finished = stage === 'memory' && allOver(walks, run);
  const myTurn = stage !== 'watch' && next?.mine === true;
  const at = back ?? run.at;
  const shown = at === 0 ? undefined : moves[at - 1];
  const fen = fenAt(walk, at);
  const live = back === null && myTurn;

  // which run it is, and which move of it was tried last: the engine's answer can come late
  const turn = useRef(0);
  const asked = useRef(0);
  const go = (to: Stage) => {
    turn.current += 1;
    asked.current += 1;
    setStage(to);
    setRun(startRun(walksOf(view, to, view.done)));
    setBack(null);
    setVerdict(null);
    setTyping(false);
  };

  // the other side's move
  const theirs = stage !== 'watch' && next !== undefined && !next.mine && back === null;
  const returned = run.walk > 0 && run.at === walk?.from;
  useEffect(() => {
    if (!theirs) {
      return undefined;
    }
    const timer = setTimeout(() => setRun(step), returned ? BACK_MS : REPLY_MS);
    return () => clearTimeout(timer);
  }, [theirs, returned, run.at, run.walk]);

  // the legal moves of the position the user is to play in
  const [loaded, setLoaded] = useState<{ fen: string; state: Loaded<LegalMove[]> } | null>(null);
  useEffect(() => {
    if (!live) {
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
  }, [api, fen, live]);
  const legal: Loaded<LegalMove[]> = loaded?.fen === fen ? loaded.state : { status: 'loading' };

  // a run from memory is one answer, saved once; a failed save can be tried again
  const [saved, setSaved] = useState<DrillAnswer | null>(null);
  const [saveError, setSaveError] = useState<ApiError | null>(null);
  const sent = useRef(false);
  const save = useCallback(() => {
    setSaveError(null);
    api.finishLesson(view.id, run.misses).then(setSaved, (thrown: unknown) => setSaveError(toFailure(thrown).error));
  }, [api, view.id, run.misses]);
  useEffect(() => {
    if (finished && !sent.current) {
      sent.current = true;
      save();
    }
  }, [finished, save]);

  function submit(uci: string): boolean {
    const result = tryMove(walks, run, uci);
    asked.current += 1;
    setRun(result.run);
    setTypedWrong(false);
    if (result.right) {
      setVerdict(null);
      return true;
    }
    const [mine, ofRun] = [asked.current, turn.current];
    const san = legal.status === 'ready' ? (legal.data.find((m) => m.uci === uci)?.san ?? uci) : uci;
    setVerdict({ uci, san, good: false, text: null });
    api.moveMap(fen).then(
      (map) => {
        const found = map.moves.find((m) => m.uci === uci);
        const good = found !== undefined && goodToo(found);
        // a good move is never counted, also when the user has gone on; a run that is saved is over
        if (good && turn.current === ofRun && !sent.current) {
          setRun(forgive);
        }
        if (asked.current === mine) {
          setVerdict({ uci, san, good, text: good ? 'This lesson plays another one.' : (found?.why_not ?? '') });
        }
      },
      // without the engine there is no reason to give, and the move is still not the one
      () => asked.current === mine && setVerdict({ uci, san, good: false, text: '' }),
    );
    return false;
  }

  function onForm(e: FormEvent) {
    e.preventDefault();
    const found = legal.status === 'ready' ? typedMove(typed, legal.data) : undefined;
    if (!found) {
      setTypedWrong(true);
      return;
    }
    submit(found.uci);
    setTyped('');
  }

  const look = (n: number) => {
    if (stage === 'watch') {
      setRun((r) => ({ ...r, at: Math.max(0, Math.min(moves.length, n)) }));
    } else {
      setBack(n >= run.at ? null : Math.max(0, n));
    }
  };

  // the arrow keys step through the moves, as on every other board; before the paint, so that a key
  // pressed as soon as the card says so is not lost
  useLayoutEffect(() => {
    function onKey(e: KeyboardEvent) {
      if (e.target instanceof HTMLElement && ['INPUT', 'TEXTAREA', 'SELECT'].includes(e.target.tagName)) {
        return;
      }
      if (e.altKey || e.ctrlKey || e.metaKey || how) {
        return;
      }
      const to = { ArrowRight: at + 1, ArrowLeft: at - 1, Home: 0, End: moves.length }[e.key];
      if (to !== undefined) {
        look(to);
        e.preventDefault();
      }
    }
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  });

  const last = run.at === 0 ? undefined : moves[run.at - 1];
  const squares = (uci: string) => ({ from: uci.slice(0, 2), to: uci.slice(2, 4) });
  const told = live && run.shown && next ? squares(next.uci) : null;
  const left = walks.length - 1 - run.walk;

  /** "They took: 3... exd4." with how many players do so. */
  const theirMove = last && !last.mine && run.at > (walk?.from ?? 0) && (
    <p className="ask1">
      <b>
        {run.walk > 0 && run.at === (walk?.from ?? 0) + 1 ? 'This time they' : 'They'} {last.san.includes('x') ? 'took' : 'played'}: {moveLabel(run.at, last.san)}.
      </b>{' '}
      {shareText(last)}
    </p>
  );

  let body;
  if (stage === 'watch') {
    body =
      run.at === 0 ? (
        <p className="ask1">Watch the opening once, move by move. Press Next move, or the right arrow key.</p>
      ) : (
        <>
          <p className="ask1">
            <b>
              {last?.mine ? 'You play' : 'They play'} {moveLabel(run.at, last?.san ?? '')}.
            </b>{' '}
            It {last?.says}
          </p>
          {last && shareText(last) !== '' && <p className="sm1">{shareText(last)}</p>}
          {walkOver(walks, run) && <p className="ask1">{view.rounds.length > 0 ? 'That is the opening, and what most players answer. Now play it yourself.' : 'That is the opening. Now play it yourself.'}</p>}
        </>
      );
  } else if (finished) {
    body = (
      <>
        <p className="ask1">
          <b>{run.misses === 0 ? 'Every move from memory.' : `Done, with ${plural(run.misses, 'wrong move', 'wrong moves')}.`}</b>
        </p>
        {saveError !== null ? (
          <>
            <Problem error={saveError} onRetry={save} />
            <p className="sm1">This is not saved yet, so the opening does not come back until it is.</p>
          </>
        ) : saved === null ? (
          <p className="sm1">Saving…</p>
        ) : (
          <p className="ask1">{saved.practice ? `This was practice. The opening comes back on ${dayText(saved.next_due)}, as before.` : `The opening comes back on ${dayText(saved.next_due)}.`}</p>
        )}
      </>
    );
  } else if (walkOver(walks, run)) {
    body = (
      <p className="ask1">
        {left > 0 ? (
          <>
            <b>Good.</b> {plural(left, 'more answer', 'more answers')} to go: the board goes back to {moveLabel(view.line.length, view.line.at(-1)?.san ?? '')}, and they play something else.
          </>
        ) : (
          <>
            <b>Good, you played it all.</b> Now the same from memory: no help, and wrong moves count.
          </>
        )}
      </p>
    );
  } else if (returned) {
    body = <p className="ask1">Back to {moveLabel(run.at, last?.san ?? '')}. This time they play something else.</p>;
  } else {
    body = (
      <>
        {theirMove}
        {myTurn && next && (
          <>
            <p className="ask1">
              Your move. {run.shown ? (
                <>
                  Play <b>{moveLabel(run.at + 1, next.san)}</b>. It {next.says}
                </>
              ) : (
                stage === 'play' && next.ask
              )}
            </p>
            {run.hinted && !run.shown && <p className="ask1">{next.hint}</p>}
            {verdict !== null && !run.shown ? (
              <p className="ask1" role="status" data-testid="verdict">
                <b>
                  {verdict.good ? `${moveLabel(run.at + 1, verdict.san)} is a good move too.` : `Not ${moveLabel(run.at + 1, verdict.san)}.`}
                </b>{' '}
                {verdict.text ?? 'Looking why…'} {verdict.text !== null && 'Try again.'}
              </p>
            ) : (
              <p className="sm1">
                {stage === 'play'
                  ? 'Wrong move? It shows you why, and you try again.'
                  : `Wrong moves so far: ${String(run.misses)}. Asking for the move counts as one.`}
              </p>
            )}
          </>
        )}
      </>
    );
  }

  let acts;
  if (stage === 'watch') {
    const end = walkOver(walks, run);
    acts = (
      <>
        <button type="button" className="act main" onClick={() => (end ? go('play') : look(run.at + 1))}>
          {end ? 'Play it' : 'Next move'}
        </button>
        <button type="button" className="act" onClick={() => (end ? look(0) : go('play'))}>
          {end ? 'Watch it again' : 'Skip to playing'}
        </button>
      </>
    );
  } else if (finished) {
    acts = (
      <>
        <Link className="act main" to={page}>
          Back to the opening
        </Link>
        <button type="button" className="act" onClick={again}>
          Do it again
        </button>
      </>
    );
  } else if (walkOver(walks, run)) {
    acts = (
      <>
        <button
          type="button"
          className="act main"
          onClick={() => {
            setBack(null);
            if (left > 0) {
              setRun((r) => nextWalk(walks, r));
            } else {
              go('memory');
            }
          }}
        >
          {left > 0 ? 'The next answer' : 'From memory'}
        </button>
        {left === 0 && (
          <button type="button" className="act" onClick={() => go('play')}>
            Play it again
          </button>
        )}
      </>
    );
  } else {
    const ready = live && legal.status === 'ready' && !run.shown;
    acts = (
      <>
        {stage === 'play' && (
          <button type="button" className="act" disabled={!ready || run.hinted} onClick={() => setRun((r) => ({ ...r, hinted: true }))}>
            <Icon name="hint" />
            Give me a hint
          </button>
        )}
        <button
          type="button"
          className="act"
          disabled={!ready}
          onClick={() => {
            asked.current += 1;
            setVerdict(null);
            setRun(show);
          }}
        >
          <Icon name="eye" />
          Show me the move
        </button>
      </>
    );
  }

  // while watching, every move of the walk is on the line; while playing, only those already made
  const line = stage === 'watch' ? moves : moves.slice(0, run.at);
  const label = shown ? `Position after ${moveLabel(at, shown.san)}` : 'The starting position';
  const marks = shown ? squares(shown.uci) : null;
  return (
    <BoardFrame
      className="opening-page learn-page"
      bar={false}
      top={
        <div className="who">
          <Link className="ic back1" to={page} aria-label={`Back to the ${view.family}`} title="Back to the opening">
            <Icon name="left" />
          </Link>
          <b>{view.family}</b>
          <span className="chip1">As {side === 'white' ? 'White' : 'Black'}</span>
        </div>
      }
      board={
        <div className="bbd">
          {live && legal.status === 'ready' ? (
            <Board
              fen={fen}
              orientation={side}
              label={`${label}. Your move.`}
              legal={legal.data}
              side={side}
              showDots={showDots}
              onMove={submit}
              hint={run.hinted && !run.shown && next ? next.uci.slice(0, 2) : null}
              arrow={told}
              lastMove={marks}
              lastArrow={marks}
            />
          ) : (
            <Board fen={fen} orientation={side} label={label} lastMove={marks} lastArrow={marks} />
          )}
        </div>
      }
      bottom={
        <div className="who does">
          {stage === 'watch' ? (
            <>
              <b>{shown ? moveLabel(at, shown.san) : 'The start'}</b>
              <span>{plural(moves.length - at, 'more move', 'more moves')} to watch</span>
            </>
          ) : shown ? (
            <>
              <b>{moveLabel(at, shown.san)}</b>
              <span>{shown.says}</span>
            </>
          ) : (
            <>
              <b>The start</b>
              <span>{side === 'white' ? 'You play White, so you begin.' : 'White begins.'}</span>
            </>
          )}
        </div>
      }
      deck={
        <Deck label="The lesson">
          <Say label="This lesson">
            <div className="k-top">
              Learn it
              <span className="k-gap" />
              {live && legal.status === 'ready' && <IconButton icon="type" label="Type a move" pressed={typing} onClick={() => setTyping((t) => !t)} />}
              <IconButton icon="ask" label="How this works" pressed={how} onClick={() => setHow(!how)} />
            </div>
            <h2>{name}</h2>
            <div className="prog1" role="group" aria-label="The three parts">
              {STAGES.map(([id, text], i) => (
                <button key={id} type="button" className={i <= STAGES.findIndex(([s]) => s === stage) ? 'on' : ''} aria-current={id === stage ? 'step' : undefined} onClick={() => go(id)}>
                  {i + 1} {text}
                </button>
              ))}
            </div>
            {back !== null ? <p className="ask1">You are looking back. Press the right arrow to return to your move.</p> : body}
            {typing && live && legal.status === 'ready' && (
              <form className="typed" onSubmit={onForm} noValidate>
                <input aria-label="Your move" placeholder="Your move, like Nf3" autoComplete="off" spellCheck={false} value={typed} onChange={(e) => setTyped(e.target.value)} />
                <button type="submit" className="btn">
                  Play it
                </button>
              </form>
            )}
            {typing && typedWrong && <p className="sm1">That is not a legal move here. Type it like Nf3 or g1f3.</p>}
            {live && legal.status === 'error' && <Problem error={legal.error} />}
            <CardPiece piece={side === 'white' ? 'wb' : 'bb'} />
          </Say>
          <MovesLine moves={line.map((m, i) => ({ san: m.san, label: moveLabel(i + 1, m.san) }))} at={at} onAt={look} list={false} empty="The start" ask={myTurn} />
          <Acts label="This lesson">{acts}</Acts>
          {how && <Tour steps={TOUR} onClose={() => setHow(false)} />}
        </Deck>
      }
    />
  );
}
