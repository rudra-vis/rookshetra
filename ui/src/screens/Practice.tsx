// Practice on Lichess puzzles (Step 10aq): "Train this theme" on the Puzzles hub, the puzzle screen,
// and the link "More like this" that one of your own puzzles shows once it is over. These puzzles
// are practice only: never due, no schedule, not in your numbers; the screen says so.
import { CardAbout, CardPiece } from './CardAbout';
import { type FormEvent, useEffect, useState } from 'react';
import { Link, useNavigate, useParams } from 'react-router';
import { useApi } from '../api/context';
import {
  type ApiError,
  type LegalMove,
  type PracticeHub,
  type PracticeView,
  type PuzzleAnswer,
  type PuzzleSolution,
  toFailure,
} from '../api/client';
import { Board } from '../board/Board';
import { BannerTile } from '../look/Banner';
import { Art } from '../look/Sprite';
import { Loading, Problem } from './Feedback';
import { type Loaded, useLoad } from './useLoad';
import { useShowLegal } from './useShowLegal';
import { movedSquares } from './goal';
import { Acts, BoardFrame, Deck, IconButton, Say, Tell, Tools } from '../look/Deck';
import { Icon } from '../look/icons';
import { Tour, type TourStep } from '../look/Tour';
import './puzzles.css';

const INPUT_MISTAKES = ['no_move', 'illegal_move'];

/** The piece drawn on each pattern's tile. */
const PIECES: Record<string, string> = { fork: 'wn', pin: 'wb', hanging_piece: 'wr', back_rank_mate: 'wq' };

/** "Train one pattern": five themes from Lichess, each with the level he is on and how many he solved there. */
export function PracticeSection() {
  const api = useApi();
  const [hub, reload] = useLoad(() => api.practiceHub());
  if (hub.status === 'loading') {
    return <Loading what="the practice themes" />;
  }
  if (hub.status === 'error') {
    return <Problem error={hub.error} onRetry={reload} />;
  }
  return <Themes hub={hub.data} />;
}

function Themes({ hub }: { hub: PracticeHub }) {
  return (
    <section aria-label="Train this theme">
      <div className="h4">
        <h2>Train one pattern</h2>
        <span>From Lichess, harder as you get better</span>
      </div>
      <div className="block lich">
        {hub.themes.map((theme) => {
          const at = Math.max(0, theme.bands.findIndex((b) => b.current));
          const band = theme.bands[at];
          return (
            <Link key={theme.key} className="li1" to={`/practice/${theme.key}`}>
              <b>{theme.label}</b>
              <small>{band ? `${String(band.solved)} of ${String(band.total)}` : ''}</small>
              <span className="st3" role="img" aria-label={`Level ${String(at + 1)} of ${String(theme.bands.length)}, rated ${band?.label.replace('-', ' to ') ?? ''}`} data-tip={`Rated ${band?.label.replace('-', ' to ') ?? ''}`}>
                {theme.bands.map((b, i) => (
                  <i key={b.label} className={i <= at ? 'on' : ''} />
                ))}
              </span>
              <Art piece={PIECES[theme.key] ?? 'wk'} />
            </Link>
          );
        })}
      </div>
      <p className="note3 lines-note">
        Practice on puzzles from the Lichess puzzle database. They are never due and do not count in your numbers. You move up a band after 8 solved of your last 10.
      </p>
    </section>
  );
}

/** `/practice/:theme` finds the next puzzle in your band; `/practice/:theme/:id` is that puzzle. */
export function Practice() {
  const { theme, id } = useParams();
  if (theme === undefined) {
    return <Problem error={{ code: 'practice_theme', message: 'Pick a theme under Puzzles.' }} />;
  }
  return id === undefined ? <Next theme={theme} /> : <Loaded key={`${theme}:${id}`} theme={theme} id={id} />;
}

function Next({ theme }: { theme: string }) {
  const api = useApi();
  const navigate = useNavigate();
  const [next, reload] = useLoad(() => api.practiceNext(theme));
  useEffect(() => {
    if (next.status === 'ready') {
      void navigate(`/practice/${theme}/${next.data}`, { replace: true });
    }
  }, [next, navigate, theme]);
  if (next.status === 'error') {
    return <Problem error={next.error} onRetry={reload} />;
  }
  return <Loading what="a puzzle" />;
}

function Loaded({ theme, id }: { theme: string; id: string }) {
  const api = useApi();
  const [view, reload] = useLoad(() => api.getPracticePuzzle(id, theme));
  if (view.status === 'loading') {
    return <Loading what="the puzzle" />;
  }
  if (view.status === 'error') {
    return <Problem error={view.error} onRetry={reload} />;
  }
  return <Solve view={view.data} />;
}

function Solve({ view }: { view: PracticeView }) {
  const api = useApi();
  const navigate = useNavigate();
  const showDots = useShowLegal(api);
  const [fen, setFen] = useState(view.fen);
  const [step, setStep] = useState(0);
  // the opponent's move that led to the position on the board (Step 10aw)
  const [lastMove, setLastMove] = useState(view.last_move);
  const [goalOpen, setGoalOpen] = useState(false);
  const [misses, setMisses] = useState(0);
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
  // the card's last answers gain the first finished one of this visit (Step 10bi)
  const [first, setFirst] = useState<boolean | null>(null);
  const [problem, setProblem] = useState<ApiError | null>(null);
  const [hint, setHint] = useState<string | null>(null);
  const [solution, setSolution] = useState<PuzzleSolution | null>(null);
  const [typed, setTyped] = useState('');
  const [busy, setBusy] = useState(false);
  const over = answer?.finished === true;
  const side = view.side === 'Black' ? 'black' : 'white';

  async function submit(move: string): Promise<boolean> {
    if (busy || over) {
      return false;
    }
    setBusy(true);
    setProblem(null);
    try {
      const result = await api.answerPractice(view.id, view.theme, move, step, misses);
      setAnswer(result);
      if (result.finished) {
        setFirst((had) => had ?? result.solved);
      }
      setMisses(result.misses);
      if (result.next_fen !== null) {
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
      setHint((await api.practiceHint(view.id, step)).from);
    } catch (thrown) {
      setProblem(toFailure(thrown).error);
    }
  }

  async function showSolution() {
    try {
      setSolution(await api.practiceSolution(view.id));
    } catch (thrown) {
      setProblem(toFailure(thrown).error);
    }
  }

  /** The same puzzle from its start, at once (Step 10bf). */
  function tryAgain() {
    setFen(view.fen);
    setStep(0);
    setLastMove(view.last_move);
    setAnswer(null);
    setMisses(0);
    setHint(null);
    setSolution(null);
    setProblem(null);
    setTyped('');
  }
  const started = answer !== null || step > 0;

  const triesLeft = view.misses_allowed - misses;
  const [how, setHow] = useState(false);
  const steps: TourStep[] = [
    { h: 'Practice', p: 'These puzzles come from Lichess. They are never due and do not count in your numbers.', pic: <Icon name="puzzles" className="i big" />, at: '.bbd' },
    { h: 'Solving', p: 'Press a piece, then the square it should go to. You have three tries.', pic: <Icon name="hint" className="i big" />, at: '.tset .tool' },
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
          <Link className="ic back1" to="/puzzles" aria-label="Back to all puzzles" title="All puzzles">
            <Icon name="left" />
          </Link>
          <b>Train {view.theme_label}</b>
          <span className="chip1">Practice</span>
        </div>
      }
      board={
        <div className="bbd">
          {legal.status === 'ready' ? (
            <Board
              fen={fen}
              orientation={side}
              label={`Practice position, ${view.side} to move`}
              legal={legal.data}
              side={side}
              showDots={showDots}
              onMove={over ? undefined : submit}
              hint={hint}
              lastMove={movedSquares(lastMove)}
              lastArrow={movedSquares(lastMove)}
            />
          ) : (
            <Board fen={fen} orientation={side} label={`Practice position, ${view.side} to move`} lastMove={movedSquares(lastMove)} lastArrow={movedSquares(lastMove)} />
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
              {view.theme_label}
              <span className="k-gap" />
              {started && <IconButton icon="again" label="Try again" onClick={tryAgain} />}
              <IconButton icon="ask" label="How this works" pressed={how} onClick={() => setHow(!how)} />
            </div>
            {over && answer?.solved && <BannerTile />}
            <h2>{over ? (answer?.solved ? 'Solved' : 'The answer') : 'Find the best move'}</h2>
            <p>Find the best move. This is practice: it never changes your schedule or your numbers.</p>
            <p className="story">
              {view.story}
            </p>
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
              {solution && (
                <>
                  <p>
                    The best move is <strong>{solution.best_san}</strong>. The line: {solution.line_san.join(' ')}.
                  </p>
                  <div className="linem" aria-hidden="true">
                    {solution.line_san.map((m, i) => (
                      <b key={`${String(i)}${m}`}>{m}</b>
                    ))}
                  </div>
                </>
              )}
            </div>
            {!over && (
              <div className="tries">
                <span>{triesLeft <= 1 ? 'last try' : `${String(triesLeft)} tries`}</span>
                <span className="dots" aria-hidden="true">
                  {[0, 1, 2].map((i) => (
                    <i key={i} className={i < triesLeft ? 'on' : ''} />
                  ))}
                </span>
              </div>
            )}
            {problem &&
              (INPUT_MISTAKES.includes(problem.code) ? (
                <p role="alert" className="alert">
                  {problem.message}
                </p>
              ) : (
                <Problem error={problem} />
              ))}
            {legal.status === 'error' && <Problem error={legal.error} />}
            <CardAbout
              rows={[
                ['Pattern', view.theme_label],
                ['Band', view.band.replace('-', ' to ')],
                ['Last 10', <LastAnswers key="last" solved={[...view.recent, ...(first === null ? [] : [first])].slice(-10)} />],
              ]}
            />
            <CardPiece piece={side === 'white' ? 'wk' : 'bk'} />
          </Say>
          <Tools items={tools} />
          {over && (
            <Acts label="This puzzle">
              <Link className="act side" to="/puzzles">
                Back to the puzzles
              </Link>
              <button type="button" className="act small" aria-label="Try again" data-tip="Try again" onClick={tryAgain}>
                <Icon name="again" />
              </button>
              <button type="button" className="act main" onClick={() => void navigate(`/practice/${view.theme}`)}>
                Next puzzle
              </button>
            </Acts>
          )}
          {how && <Tour steps={steps} onClose={() => setHow(false)} />}
        </Deck>
      }
    />
  );
}

/** The last answers in this theme, oldest first: a mark each and the count (Step 10bi). */
function LastAnswers({ solved }: { solved: boolean[] }) {
  if (solved.length === 0) {
    return <>No answers yet</>;
  }
  const right = solved.filter(Boolean).length;
  const words = `${String(right)} of ${String(solved.length)} solved`;
  return (
    <>
      <span className="marks" aria-hidden="true">
        {solved.map((ok, i) => (
          <i key={i} className={ok ? 'on' : ''} />
        ))}
      </span>
      {words}
    </>
  );
}
