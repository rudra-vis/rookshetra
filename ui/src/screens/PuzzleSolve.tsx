import { type FormEvent, useEffect, useState } from 'react';
import { Link, useNavigate, useSearchParams } from 'react-router';
import { useApi } from '../api/context';
import {
  type ApiError,
  type LegalMove,
  type PracticeLink,
  type PuzzleAnswer,
  type PuzzleList,
  type PuzzleSolution,
  type PuzzleSummary,
  type PuzzleView,
  toFailure,
} from '../api/client';
import { Board } from '../board/Board';
import { BannerTile } from '../look/Banner';
import { Acts, BoardFrame, Deck, IconButton, Say, Tell, Tools } from '../look/Deck';
import { Icon } from '../look/icons';
import { Tour, type TourStep } from '../look/Tour';
import { Problem } from './Feedback';
import { type Loaded } from './useLoad';
import { hasFinished, recordFinished, walkIds } from './session';
import { useShowLegal } from './useShowLegal';
import { CardAbout, CardPiece, type Row } from './CardAbout';
import { kindOf, puzzleTried, stateLine } from './puzzleHistory';
import { dayText, whenText } from './words';
import { movedSquares } from './goal';
import { filterOf, queryOf, walkQuery } from './puzzleFilter';
import { chosenPuzzles, todayHere } from './puzzleHistory';
import { squareOf, useTen } from './puzzleTen';
import './puzzles.css';

/** Codes of mistakes the person made typing a move; they get a plain note, not an error box. */
const INPUT_MISTAKES = ['no_move', 'illegal_move'];

const triesText = (left: number): string => (left <= 1 ? 'last try' : `${String(left)} tries`);

/** One puzzle on the board page (Step 10ax): the board, the app's words on one card, three tries, help, and today's ten. */
export function Solve({ view, list }: { view: PuzzleView; list: PuzzleList }) {
  const api = useApi();
  const navigate = useNavigate();
  const showDots = useShowLegal(api);
  // a puzzle of two or three moves: the board moves on after each right move (Step 10m)
  const [fen, setFen] = useState(view.fen);
  const [step, setStep] = useState(0);
  // the opponent's move that led to the position on the board (Step 10aw)
  const [lastMove, setLastMove] = useState(view.last_move);
  const [goalOpen, setGoalOpen] = useState(false);
  // the legal moves of the position on the board; while the next position's are on their way the
  // board takes no input
  const [loaded, setLoaded] = useState<{ fen: string; state: Loaded<LegalMove[]> } | null>(null);
  useEffect(() => {
    let active = true;
    api.legalMoves(fen).then(
      (data) => active && setLoaded({ fen, state: { status: 'ready', data } }),
      (thrown: unknown) => active && setLoaded({ fen, state: { status: 'error', error: toFailure(thrown).error } }),
    );
    return () => {
      active = false;
    };
  }, [api, fen]);
  const legal: Loaded<LegalMove[]> = loaded?.fen === fen ? loaded.state : { status: 'loading' };
  const [typing, setTyping] = useState(false);
  const [answer, setAnswer] = useState<PuzzleAnswer | null>(null);
  const [problem, setProblem] = useState<ApiError | null>(null);
  const [hint, setHint] = useState<string | null>(null);
  const [solution, setSolution] = useState<PuzzleSolution | null>(null);
  const [typed, setTyped] = useState('');
  const [busy, setBusy] = useState(false);
  const [how, setHow] = useState(false);
  // Step 10bf: the try this visit is kept in, the wrong moves the app has counted, and the day a
  // finished answer gave the puzzle: after that, trying again is practice
  const [tryId, setTryId] = useState<number | null>(null);
  const [misses, setMisses] = useState(view.misses);
  const [movedTo, setMovedTo] = useState<string | null>(null);
  const over = answer?.finished === true;
  const side = view.side === 'Black' ? 'black' : 'white';
  const ten = useTen(list);
  // once the puzzle is over, "More like this" opens Lichess practice in the same theme; a puzzle with
  // no theme gets no button rather than a guess (Step 10aq)
  const [more, setMore] = useState<PracticeLink | null>(null);
  useEffect(() => {
    if (!over || view.kind === 'punish') {
      return;
    }
    let active = true;
    api.moreLikeThis(view.id).then(
      (link) => active && setMore(link),
      () => undefined,
    );
    return () => {
      active = false;
    };
  }, [api, over, view.id, view.kind]);

  async function submit(move: string): Promise<boolean> {
    if (busy || over) {
      return false;
    }
    setBusy(true);
    setProblem(null);
    try {
      const result = await api.answerPuzzle(view.id, move, step, view.look, tryId);
      setAnswer(result);
      setTryId(result.try_id);
      setMisses(result.misses);
      if (result.next_due !== null) {
        setMovedTo(result.next_due);
      }
      // a later try that was only practice does not repaint today's square
      if (result.finished && (result.scheduled || !hasFinished(view.id))) {
        recordFinished(view.id, result.solved);
      }
      if (result.next_fen !== null) {
        // right, and the puzzle goes on: the app has replied, so show the position after its move
        setFen(result.next_fen);
        setStep(result.step);
        setLastMove(result.reply_uci);
        setHint(null);
      }
      return result.solved;
    } catch (thrown) {
      setProblem(toFailure(thrown).error);
      return false;
    } finally {
      setBusy(false);
    }
  }

  /** The position goes back at once, with no page load; what comes next is a try of its own. */
  function tryAgain() {
    // the try just finished is an earlier one now (Step 10bi)
    if (answer?.finished) {
      setBefore(answer.solved ? 'Solved just now' : 'Got wrong just now');
    }
    setFen(view.fen);
    setStep(0);
    setLastMove(view.last_move);
    setAnswer(null);
    setHint(null);
    setSolution(null);
    setProblem(null);
    setTyped('');
    setTryId(null);
    // a finished puzzle starts clean; one left half way keeps its wrong moves
    if (over) {
      setMisses(0);
    }
  }

  async function onForm(e: FormEvent) {
    e.preventDefault();
    if (typed.trim() === '') {
      setProblem({ code: 'no_move', message: 'Type a move first, for example Nf3 or g1f3.' });
      return;
    }
    if (await submit(typed)) {
      setTyped('');
    }
  }

  async function askHint() {
    try {
      setHint((await api.puzzleHint(view.id, step, view.look)).from);
    } catch (thrown) {
      setProblem(toFailure(thrown).error);
    }
  }

  async function showSolution() {
    try {
      setSolution(await api.puzzleSolution(view.id, view.look));
    } catch (thrown) {
      setProblem(toFailure(thrown).error);
    }
  }

  // "Next" walks today's ten first, then the hub's order: reviews due, then new puzzles and missed
  // wins in turn; only the puzzles the hub's chips keep (Step 10o)
  const [params] = useSearchParams();
  const keep = filterOf(params);
  const walk = walkIds();
  const at = params.get('walk') === '1' ? walk.indexOf(view.id) : -1;
  const walking = at >= 0;
  const chosen = chosenPuzzles(list, keep, todayHere()).map((p) => p.id);
  const kept = new Set(chosen);
  const inTen = ten !== null && ten.ids.includes(view.id) && queryOf(keep) === '' && !walking;
  // by history or in an order he chose, Next follows the list as shown, from this card on
  const byHistory = keep.state !== null || keep.q !== null || keep.order !== null;
  const here = chosen.indexOf(view.id);
  const shownOrder = [...chosen.slice(here + 1), ...chosen.slice(0, Math.max(here, 0))];
  const order = inTen ? [...ten.ids, ...list.order] : byHistory ? shownOrder : list.order;
  const nextId = walking ? walk[at + 1] : order.find((id) => id !== view.id && !hasFinished(id) && kept.has(id) && (!inTen || squareOf(id, list) === '' || !ten.ids.includes(id)));
  const nextQuery = walking ? walkQuery(keep) : queryOf(keep);
  const back = `/puzzles${queryOf(keep)}`;
  // a theme says what the puzzle was about: shown once it is over (or the answer is shown), never before
  const themes = over ? (answer?.themes ?? []) : (solution?.themes ?? []);
  const triesLeft = (answer?.misses_allowed ?? view.misses_allowed) - misses;
  // what the card says about this position (Step 10bi); the tries are those from before this visit
  const summary = list.puzzles.find((p) => p.id === view.id);
  const [before, setBefore] = useState(() => earlierTries(summary, list));
  const about: Row[] = [['Before', before]];
  if ((over || solution !== null) && summary !== undefined) {
    about.push(['Kind', kindOf(summary, list)]);
  }
  const label = view.kind === 'punish' ? 'Punish it' : 'Puzzle';
  const moveNumber = view.move_text.replace(/\.+$/, '');
  // the day it comes back when this is practice; `null` while the due answer is still open
  const practiceUntil = view.due_today ? (answer === null ? movedTo : null) : view.due;
  const dueLine = practiceUntil === null ? (movedTo === null ? 'This one is due today.' : '') : `Practice. It still comes back on ${dayText(practiceUntil)}.`;
  const started = answer !== null || step > 0;

  const steps: TourStep[] = [
    { h: 'Solving', p: 'Press a piece, then the square it should go to. You have three tries.', pic: <Icon name="puzzles" className="i big" />, at: '.bbd' },
    { h: 'Hint and goal', p: 'Hint shows the piece to move. Goal says what you are looking for.', pic: <Icon name="hint" className="i big" />, at: '.tset .tool' },
    { h: 'It comes back', p: 'A puzzle you solve comes back later and later. One you miss comes back tomorrow.', pic: <Icon name="clock" className="i big" />, at: '.ten' },
  ];

  const tools = [
    { id: 'hint', name: 'Hint', icon: 'hint' as const, pressable: false, disabled: over, onPress: () => void askHint() },
    { id: 'goal', name: 'Goal', icon: 'flag' as const, on: goalOpen, onPress: () => setGoalOpen((g) => !g) },
    { id: 'type', name: 'Type a move', icon: 'type' as const, on: typing, disabled: over, onPress: () => setTyping((t) => !t) },
    { id: 'show', name: 'The answer', icon: 'eye' as const, pressable: false, onPress: () => void showSolution() },
  ];

  return (
    <BoardFrame
      className="puzzle-page"
      bar={false}
      top={
        <div className="who">
          <Link className="ic back1" to={back} aria-label="Back to all puzzles" title="All puzzles">
            <Icon name="left" />
          </Link>
          <b>{label}</b>
          <span className="chip1">Move {moveNumber}</span>
          {walking && (
            <span className="chip1">
              {at + 1} of {walk.length}
            </span>
          )}
        </div>
      }
      board={
        <div className="bbd">
          {legal.status === 'ready' ? (
            <Board
              fen={fen}
              orientation={side}
              label={`Puzzle position, ${view.side} to move`}
              legal={legal.data}
              side={side}
              showDots={showDots}
              onMove={over ? undefined : submit}
              hint={hint}
              lastMove={movedSquares(lastMove)}
              lastArrow={movedSquares(lastMove)}
            />
          ) : (
            <Board fen={fen} orientation={side} label={`Puzzle position, ${view.side} to move`} lastMove={movedSquares(lastMove)} lastArrow={movedSquares(lastMove)} />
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
          {!over && (
            <span className={side === 'black' ? 'turn b' : 'turn'}>
              <i />
              {view.side} to move
            </span>
          )}
        </div>
      }
      deck={
        <Deck label="The puzzle">
          <Say label="This puzzle">
            <div className="k-top">
              {label}
              <span className="k-gap" />
              {started && <IconButton icon="again" label="Try again" onClick={tryAgain} />}
              <IconButton icon="ask" label="How this works" pressed={how} onClick={() => setHow(!how)} />
            </div>
            {over && answer?.solved && <BannerTile />}
            <h2>{over ? (answer?.solved ? 'Solved' : 'The answer') : view.kind === 'punish' ? 'Find what they missed' : 'Find the best move'}</h2>
            <p>
              {view.kind === 'punish'
                ? 'Your opponent could have been punished here: find the best move for them to have missed. You play their side.'
                : `Find the best move from your game (move ${moveNumber}).`}{' '}
              {dueLine}
            </p>
            <p className="story">{view.story}</p>
            {view.solver_moves > 1 && (
              <p>
                This puzzle takes {view.solver_moves} moves. Move {Math.min(step + 1, view.solver_moves)} of {view.solver_moves}.
              </p>
            )}
            {goalOpen && (
              <Tell icon="flag" testId="goal">
                Goal: <strong>{view.goal}</strong>.
              </Tell>
            )}
            {hint !== null && (
              <Tell icon="hint">
                Hint: look at the piece on <strong>{hint}</strong>.
              </Tell>
            )}
            {typing && (
              <form className="typed" onSubmit={onForm} noValidate>
                <input id="move" aria-label="Your move" placeholder="Your move, like Nf3" autoComplete="off" spellCheck={false} value={typed} disabled={over} onChange={(e) => setTyped(e.target.value)} />
                <button type="submit" className="btn" disabled={busy || over}>
                  Play
                </button>
              </form>
            )}
            <div aria-live="polite">
              {answer && <p className={answer.solved ? 'good' : 'bad'}>{answer.message}</p>}
              {answer?.next_due && (
                <p>
                  You will see this puzzle again {whenText(list.today, answer.next_due)} ({dayText(answer.next_due)}).
                </p>
              )}
              {solution && (
                <>
                  <p>
                    The best move is <strong>{solution.best_san}</strong>. The engine expects: {solution.line_san.join(' ')}.
                  </p>
                  <div className="linem" aria-hidden="true">
                    {solution.line_san.map((m, i) => (
                      <b key={`${String(i)}${m}`}>{m}</b>
                    ))}
                  </div>
                </>
              )}
              {over && view.look !== 'as_played' && (
                <p>
                  {view.look === 'colour_swap'
                    ? 'This puzzle was shown colour swapped: the same position with the colours turned over.'
                    : 'This puzzle was shown mirrored: the same position with the files turned left to right.'}
                </p>
              )}
            </div>
            {themes.length > 0 && (
              <div className="tags" aria-label={themes.length === 1 ? 'Theme' : 'Themes'}>
                {themes.map((t) => (
                  <span key={t}>{t}</span>
                ))}
              </div>
            )}
            {!over && practiceUntil === null && (
              <div className="tries">
                <span>{triesText(triesLeft)}</span>
                <span className="dots" aria-hidden="true">
                  {[0, 1, 2].map((i) => (
                    <i key={i} className={i < triesLeft ? 'on' : ''} />
                  ))}
                </span>
              </div>
            )}
            {problem &&
              (INPUT_MISTAKES.includes(problem.code) ? (
                // a move that is missing or not legal is not a fault of the app: no "Something went wrong"
                <p role="alert" className="alert">
                  {problem.message}
                </p>
              ) : (
                <Problem error={problem} />
              ))}
            {legal.status === 'error' && <Problem error={legal.error} />}
            {over && more && (
              <Link className="more1" to={`/practice/${more.theme}`}>
                More like this
                <Icon name="right" />
              </Link>
            )}
            <CardAbout rows={about} />
            <CardPiece piece={side === 'white' ? 'wk' : 'bk'} />
          </Say>
          {inTen && ten !== null && (
            <div className="ten" role="group" aria-label="Today's puzzles">
              {ten.ids.map((id, i) => {
                const state = squareOf(id, list);
                const words = state === 'right' ? ', solved' : state === 'wrong' ? ', not solved' : state === 'done' ? ', done' : '';
                return (
                  <Link key={id} to={`/puzzles/${String(id)}`} className={state} aria-current={id === view.id ? 'step' : undefined} aria-label={`Puzzle ${String(i + 1)} of ${String(ten.ids.length)}${words}`}>
                    {state === 'right' || state === 'done' ? <Icon name="ok" /> : state === 'wrong' ? <Icon name="close" /> : i + 1}
                  </Link>
                );
              })}
            </div>
          )}
          <Tools items={tools} />
          {over && (
            <Acts label="This puzzle">
              <Link className="act side" to={`/games/${view.game_id}?move=${String(view.ply + 1)}`}>
                See it in your game
              </Link>
              <button type="button" className="act small" aria-label="Try again" data-tip="Try again" onClick={tryAgain}>
                <Icon name="again" />
              </button>
              {nextId !== undefined ? (
                <button type="button" className="act main" onClick={() => void navigate(`/puzzles/${String(nextId)}${nextQuery}`)}>
                  Next puzzle
                </button>
              ) : (
                <Link className="act main" to={back}>
                  Back to the puzzles
                </Link>
              )}
            </Acts>
          )}
          {how && <Tour steps={steps} onClose={() => setHow(false)} />}
        </Deck>
      }
    />
  );
}

/** "Not tried yet", or what happened the last time, and how many tries there were. */
function earlierTries(p: PuzzleSummary | undefined, list: PuzzleList): string {
  if (p === undefined || p.state === 'new') {
    return 'Not tried yet';
  }
  const last = stateLine(puzzleTried(p, list));
  return p.tries > 1 ? `${last} (${String(p.tries)} tries)` : last;
}
