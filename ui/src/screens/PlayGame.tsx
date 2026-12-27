import { type ReactNode, useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { useApi } from '../api/context';
import { type ApiError, type BoardPicture, type DrillStart, type HumanStatus, type LegalMove, type PlayState, toFailure } from '../api/client';
import { Board } from '../board/Board';
import { squaresOf } from '../board/marks';
import { Banner } from '../look/Banner';
import { takenAlong } from '../look/captured';
import { Captured } from '../look/Captured';
import { Act, Acts, BoardFrame, Deck, Say, Tell, Tools, Who } from '../look/Deck';
import { Icon, type IconName } from '../look/icons';
import { AllMoves, MovesLine } from '../look/MovesLine';
import { Pop } from '../look/Pop';
import { Shows } from '../look/Shows';
import { Art } from '../look/Sprite';
import { Tour, type TourStep } from '../look/Tour';
import { AssistRow, HELP_TILES, levelOf } from './assist';
import { CardAbout, type Row } from './CardAbout';
import { DrillFrom, DrillMove, DrillPlan, drillRows, DrillSlipNote, justSlipped, standingLine } from './DrillCard';
import { controlName, formatClock, isLow, useCountdown } from './clocks';
import { Problem } from './Feedback';
import { GRADE_NAME } from './grades';
import { canMoveFrom, hoverText, mapTargets, reachDots } from './MoveMapLayer';
import { Bar, BookList, GradeBadge, GradeKey, type Graded, MoveMarks, MoveSheet, moveLabel, pieceAt } from './PlayBoard';
import { controlText, useSquareControl } from './squareControl';
import { useMoveMap } from './useMoveMap';
import { usePlayCard, useThreat } from './usePlayHelpers';
import { useShowLegal } from './useShowLegal';

const NO_MOVES: LegalMove[] = [];
const NO_DOTS: never[] = [];
const NO_BOOK: string[] = [];

/** True once he has made a move after the book ended (`endedAt` half-moves in): his next move. */
export function playedAfterBook(moves: { engine: boolean }[], endedAt: number | null): boolean {
  return endedAt !== null && moves.slice(endedAt).some((m) => !m.engine);
}

/** "d5, e5, c5, e6, c6, d6 and 13 more": the first book moves are the line's and the main ones. */
export function bookWords(moves: string[]): string {
  const named = moves.slice(0, 6).join(', ');
  return moves.length > 6 ? `${named} and ${String(moves.length - 6)} more` : named;
}

/** "2 hints, 1 undo", or nothing when there were none. */
export function counts(hints: number, undos: number): string {
  const part = (n: number, one: string) => (n === 0 ? null : `${String(n)} ${one}${n === 1 ? '' : 's'}`);
  return [part(hints, 'hint'), part(undos, 'undo')].filter((p) => p !== null).join(', ');
}

const cap = (word: string) => word.charAt(0).toUpperCase() + word.slice(1);

/** The big piece on the card: the piece of the move graded, or the king. */
function pieceOfSan(san: string): string {
  const first = san.charAt(0);
  return 'NBRQK'.includes(first) && first !== '' ? first.toLowerCase() : first === 'O' ? 'k' : 'p';
}

/** What one card says: a line above, a heading, a few words, what else stands on it, and its buttons. */
interface CardView {
  k?: ReactNode;
  h: string;
  hid?: string;
  p?: ReactNode;
  x?: ReactNode;
  buttons?: { name: string; run: () => void; disabled?: boolean }[];
  piece: string;
  /** The Assist chip, while the level can still change. */
  level?: boolean;
  /** Who is playing and what it was made from, while no move has a card yet (Step 10bi). */
  about?: Row[];
  /** He gave checkmate: the card is pink, with the banner instead of a piece (Step 10bs). */
  won?: boolean;
}

interface Props {
  game: PlayState;
  setGame: (game: PlayState) => void;
  updateGame: (change: (game: PlayState) => PlayState) => void;
  /** The game was saved (its id) or thrown away (null). */
  onGone: (saved: number | null) => void;
  /** Ends the finished drill and starts the same one again (Step 10bf). */
  onAgain: (start: DrillStart) => void;
}

/** The game in progress (Step 10ax): the board with the two names, and one panel with the card, the moves, the help and the game's own buttons. */
export function LiveGame({ game, setGame, updateGame, onGone, onAgain }: Props) {
  const api = useApi();
  // the grades of his moves given while this screen has been open, by half-move (from 1): the backend keeps only the latest card
  const [grades, setGrades] = useState<Record<number, Graded>>({});
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<ApiError | null>(null);
  // looking back (Step 10ag): the number of moves on the board, and how many there were when he
  // left the live position; null while he is at the live position
  const [looking, setLooking] = useState<{ at: number; known: number } | null>(null);
  // a move taken back: the board is told its position again
  const [revision, setRevision] = useState(0);
  const [hidden, setHidden] = useState<string[]>([]);
  const [dotsChoice, setDotsChoice] = useState<boolean | null>(null);
  const [mapWanted, setMapWanted] = useState(false);
  const [pick, setPick] = useState<string | null>(null);
  const [hover, setHover] = useState<string | null>(null);
  const [threatsOn, setThreatsOn] = useState(false);
  const [controlWanted, setControlWanted] = useState(false);
  const [hint, setHint] = useState<{ fen: string; from: string; to: string | null } | null>(null);
  // the help button that spoke last, and the Explore window being open: what the card says under its heading
  // the piece he tried that has no legal move, at this point of the game (Step 10bs)
  const [tried, setTried] = useState<{ moves: number; square: string } | null>(null);
  const [lastTool, setLastTool] = useState<'threats' | 'map' | 'control' | 'explore' | null>(null);
  // Resign asks first; the list of all moves; the small windows; the tour
  const [asking, setAsking] = useState(false);
  const [allOpen, setAllOpen] = useState(false);
  const [popFor, setPopFor] = useState<'view' | 'assist' | null>(null);
  const [how, setHow] = useState(false);
  const eyeButton = useRef<HTMLButtonElement>(null);
  const assistButton = useRef<HTMLButtonElement>(null);

  const over = game.ended !== null;
  const paused = game.clock?.paused === true;
  const mine = game.my_color === 'black' ? 'black' : 'white';
  const theirs = mine === 'white' ? 'black' : 'white';
  // while his move is on its way, the engine's time runs
  const times = useCountdown(game.clock, busy ? theirs : null, () => {
    api
      .playState()
      .then((state) => state && setGame(state))
      .catch((thrown: unknown) => setFailure(toFailure(thrown).error));
  });
  const has = (helper: string) => game.helpers.includes(helper);
  const shows = (helper: string) => has(helper) && !hidden.includes(helper);
  // in a None game there is no looking back until it ends, and the dots start off (the player's picks)
  const noHelp = game.mode === 'none' && !over;
  const settingsDots = useShowLegal(api);
  // an endgame drill shows them at every help level (Step 10bs)
  const showDots = dotsChoice ?? (game.mode === 'none' && game.drill === null ? false : settingsDots);

  const total = game.moves.length;
  // a view of a game that has fewer moves than it shows is the live position
  const back = !noHelp && looking !== null && looking.at < total ? looking : null;
  const shown = back?.at ?? total;
  /** Shows the position after `moves` moves; the last one is the live position. */
  const show = useCallback(
    (moves: number) => {
      setLooking((old) => (moves >= total ? null : { at: Math.max(moves, 0), known: old?.known ?? total }));
    },
    [total],
  );

  const scoring = usePlayCard(api, game, busy, updateGame);
  const threat = useThreat(api, game, threatsOn && has('threats') && !over && back === null && !busy);
  const mapOn = mapWanted && has('map') && back === null;
  const played = { start: game.start_fen, moves: game.moves.map((m) => m.uci) };
  const [map, retryMap] = useMoveMap(api, game.fen, undefined, mapOn && !busy && (game.my_turn || over), played);
  // the clicked piece belongs to one position
  const [picked, setPicked] = useState(game.fen);
  if (picked !== game.fen) {
    setPicked(game.fen);
    setPick(null);
    setHover(null);
  }
  const targets = useMemo(() => (pick === null || !mapOn ? [] : mapTargets(game.legal, pick, map, null)), [game.legal, pick, map, mapOn]);
  const boardTargets = useMemo(() => targets.map((t) => ({ square: t.square, grade: t.grade })), [targets]);
  const reach = useMemo(() => {
    // Play's map draws no dots until a piece is clicked (Step 10ak); then that piece's squares
    if (!mapOn || pick === null) {
      return NO_DOTS;
    }
    const coloured = new Set(targets.map((t) => t.square));
    return reachDots(game.legal, pick).filter((d) => !coloured.has(d.square));
  }, [mapOn, game.legal, pick, targets]);

  const fail = (thrown: unknown) => setFailure(toFailure(thrown).error);
  // a game opened while it is the engine's turn (the screen was left while it thought, or the app
  // closed): ask for the move once, or it would sit at "thinking" (B-109). A reply that is still on
  // its way and this one cannot both be played: the backend drops the second.
  const [opened] = useState(() => game);
  // the page before a game is long: a game that opens shows its board, not where that page was scrolled
  useEffect(() => {
    // braces matter: newer Chromium answers with a promise, which React would call as a cleanup (B-112)
    void window.scrollTo(0, 0);
  }, []);
  useEffect(() => {
    if (!opened.my_turn && opened.ended === null && opened.problem === null && opened.clock?.paused !== true) {
      api
        .playEngineMove()
        .then(setGame)
        .catch((thrown: unknown) => setFailure(toFailure(thrown).error));
    }
  }, [api, opened, setGame]);
  // the grade of his last move is kept, so "Your moves so far" can show every one (set while drawing, as the page does for `picked`)
  const mineIndex = game.moves.findLastIndex((m) => !m.engine);
  if (game.card !== null && mineIndex >= 0 && game.moves[mineIndex]?.san === game.card.san) {
    const kept = grades[mineIndex + 1];
    if (kept?.san !== game.card.san || kept.grade !== game.card.grade) {
      setGrades({ ...grades, [mineIndex + 1]: { grade: game.card.grade, san: game.card.san } });
    }
  }
  const run = (call: () => Promise<PlayState>) => {
    setBusy(true);
    setFailure(null);
    call()
      .then(setGame)
      .catch(fail)
      .finally(() => setBusy(false));
  };

  async function play(uci: string): Promise<boolean> {
    setBusy(true);
    setFailure(null);
    setHint(null);
    // Easy, Mid and Best may think for a while: when the reply is slow his move is shown at once
    // (the game as it stands holds it and says the engine is to move), and the reply replaces it
    const seen = game.moves.length;
    const early = window.setTimeout(() => {
      api
        .playState()
        .then((state) => state && updateGame((now) => (state.moves.length > now.moves.length && state.moves.length > seen && !state.my_turn ? state : now)))
        .catch(() => undefined);
    }, 400);
    try {
      const answered = await api.playMove(uci);
      window.clearTimeout(early);
      setGame(answered);
      return true;
    } catch (thrown: unknown) {
      fail(thrown);
      window.clearTimeout(early);
      // the move was refused: the time may have run out, so ask what the game is now
      api
        .playState()
        .then((state) => state && setGame(state))
        .catch(fail);
      return false;
    } finally {
      setBusy(false);
    }
  }

  const canUndo = has('undo') && !over && (game.can_undo || busy);
  function undo() {
    if (canUndo) {
      takeBack(() => api.playUndo());
    }
  }

  /** Moves go back: the board is told its position again, and nothing said of the old one stays. */
  function takeBack(call: () => Promise<PlayState>) {
    setFailure(null);
    setPointedAt(null);
    call()
      .then((state) => {
        setGame(state);
        setRevision((n) => n + 1);
        setLooking(null);
        setHint(null);
      })
      .catch(fail);
  }

  function resume() {
    setBusy(true);
    setFailure(null);
    api
      .playResume()
      // a reply stopped by the pause is asked for again
      .then((state) => (state.my_turn || state.ended !== null ? state : api.playEngineMove()))
      .then(setGame)
      .catch(fail)
      .finally(() => setBusy(false));
  }

  // Hint, Threats and Move map work in the newest position on his turn
  const acting = !over && game.my_turn && !busy && !paused && back === null;
  const canHint = has('hint') && acting;
  function askHint() {
    setFailure(null);
    const fen = game.fen;
    api
      .playHint()
      .then((answer) => {
        setHint({ fen, from: answer.from, to: answer.to });
        updateGame((now) => ({ ...now, hints: answer.hints }));
        setLastTool(null);
      })
      .catch(fail);
  }

  const orientation = mine;
  // the position on the board: the live one, or an earlier one, read only
  const shownMove = shown === 0 ? null : (game.moves[shown - 1] ?? null);
  const boardFen = back === null ? game.fen : (shownMove?.fen_after ?? game.start_fen);
  function explore() {
    if (!has('map')) {
      return;
    }
    setFailure(null);
    setLastTool('explore');
    const history = { start: game.start_fen, moves: game.moves.slice(0, shown).map((m) => m.uci) };
    api.openExplore({ fen: boardFen, line: [], played: null, side: orientation, title: 'Explore: your game', history, part: 'play' }).catch(fail);
  }

  const controlOn = controlWanted && has('control');
  const control = useSquareControl(api, boardFen, orientation, controlOn);
  const toggleTool = (tool: 'threats' | 'map' | 'control') => {
    const set = { threats: setThreatsOn, map: setMapWanted, control: setControlWanted }[tool];
    const now = { threats: threatsOn, map: mapOn, control: controlOn }[tool];
    set(!now);
    setLastTool(now ? null : tool);
    setHint(null);
  };

  // one lavender dot: the chosen line's next move, while the game follows it, on the live position
  // only (Steps 10ae, 10ak); off the line no dot, and the Book moves sentence stays
  const bookSquare = back === null ? (game.book?.next?.to ?? null) : null;
  const bookDots = useMemo(() => (bookSquare === null ? NO_BOOK : [bookSquare]), [bookSquare]);

  // the key handler reads the latest functions; it is set up again after every render
  useEffect(() => {
    function onKey(e: KeyboardEvent) {
      if (e.target instanceof HTMLElement && ['INPUT', 'TEXTAREA', 'SELECT'].includes(e.target.tagName) && (e.target as HTMLInputElement).type !== 'checkbox') {
        return;
      }
      if (e.key === 'Escape') {
        if (asking) {
          setAsking(false);
        } else if (allOpen) {
          setAllOpen(false);
        }
        return;
      }
      if ((e.ctrlKey || e.metaKey) && !e.altKey && e.key.toLowerCase() === 'z') {
        e.preventDefault();
        undo();
        return;
      }
      if (e.altKey || e.ctrlKey || e.metaKey) {
        return;
      }
      const to = e.key === 'ArrowLeft' ? shown - 1 : e.key === 'ArrowRight' ? shown + 1 : e.key === 'Home' ? 0 : e.key === 'End' ? total : null;
      if (to !== null) {
        if (!noHelp) {
          e.preventDefault();
          show(to);
        }
      } else if ((e.key === 'm' || e.key === 'M') && has('map')) {
        e.preventDefault();
        toggleTool('map');
      } else if ((e.key === 'c' || e.key === 'C') && has('control')) {
        e.preventDefault();
        toggleTool('control');
      } else if (e.key === 'e' || e.key === 'E') {
        e.preventDefault();
        explore();
      }
    }
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  });

  // before a drill's first move, the mark is the move that led there in his own game (Step 10aw)
  const led = game.drill?.last_move;
  const tint = shownMove ? squaresOf(shownMove.uci) : led ? squaresOf(led) : null;
  // the engine's last move: a thin honey arrow beside the two squares; in a None game the squares only (Step 10ak)
  const lastArrow = back === null && !noHelp && game.last_engine_move ? squaresOf(game.last_engine_move) : null;
  const hintNow = hint !== null && hint.fen === game.fen && back === null ? hint : null;
  const taking = back === null && !busy && game.my_turn && !paused;
  // in a None game a pause hides the board and the moves (no thinking on a stopped clock)
  const hiddenByPause = paused && game.mode === 'none';
  const hovered = targets.find((t) => t.square === hover);
  const used = counts(game.hints, game.undos);
  const thinking = !over && !paused && (busy || !game.my_turn);

  // his graded moves, only those still in the game
  const graded = useMemo(
    () =>
      Object.entries(grades)
        .map(([n, g]) => [Number(n), g] as [number, Graded])
        .filter(([n, g]) => game.moves[n - 1]?.san === g.san && !game.moves[n - 1]?.engine)
        .sort((a, b) => a[0] - b[0]),
    [grades, game.moves],
  );
  const cardShown = shows('card');
  // what a sentence of the card means, while it is pointed at (Step 10bq); it belongs to one card of
  // one position, so a card that goes away under the pointer leaves nothing on the board
  const [pointedAt, setPointedAt] = useState<{ moves: number; picture: BoardPicture } | null>(null);
  const picture = pointedAt !== null && pointedAt.moves === total && (cardShown || game.drill !== null) && !hiddenByPause ? pointedAt.picture : null;
  const onShow = (p: BoardPicture | null) => setPointedAt(p === null ? null : { moves: total, picture: p });
  const taken = useMemo(() => {
    // the card speaks of the player's own last move, so its pictures start from the position before it
    const upTo = picture === null ? shown : mineIndex;
    return takenAlong([game.start_fen, ...game.moves.slice(0, Math.max(0, upTo)).map((m) => m.fen_after), ...(picture === null ? [] : [picture.fen])]);
  }, [game.start_fen, game.moves, shown, picture, mineIndex]);
  const marksOn = cardShown && game.mode !== 'light' && game.mode !== 'none';
  const marks = marksOn ? <MoveMarks graded={graded} at={back === null && !over ? null : shown} onAt={show} /> : null;
  const sheetMarks = useMemo(() => (cardShown ? new Map(graded) : null), [cardShown, graded]);

  // ---- the card ----
  const engineName = game.drill ? 'Stockfish' : game.level_label;
  // the lines of the bots say what each was made from (Step 10bi); without them that row is left out
  const [human, setHuman] = useState<HumanStatus | null>(null);
  useEffect(() => {
    let active = true;
    api.humanStatus().then(
      (status) => active && setHuman(status),
      () => undefined,
    );
    return () => {
      active = false;
    };
  }, [api]);
  // the bot of the game's clock, then the way it picks its moves (Step 10bh)
  const bot = game.drill ? 'full strength' : [game.bot, game.played_with?.split(' · ')[1]].filter((n) => n != null).map((n, i) => (i === 0 ? n.charAt(0).toUpperCase() + n.slice(1) : n)).join(' · ');
  const colour = mine === 'white' ? 'w' : 'b';
  const king = `${colour}k`;
  const hisFirst = !game.moves.some((m) => !m.engine);
  const timeWords = game.clock ? `${controlName(game.clock.control, true).replace(' min', ' minutes')} each` : 'with no clock';

  const lookNote = (
    <span data-testid="looking-back">
      {shownMove === null ? 'Looking at the start' : `Looking at move ${String(Number.parseInt(shownMove.number, 10))}`} · End to return. Your game has not changed.
    </span>
  );

  function opponentRows(): Row[] {
    const plays = [engineName, game.played_with === null ? '' : bot].filter((part) => part !== '').join(' · ');
    const from = madeFrom(game.played_with, game.bot, human);
    return from === null ? [['Plays', plays]] : [['Plays', plays], ['Made from', from]];
  }

  // the move numbers of the game a drill comes from, as its card says them (Step 10bs)
  const first = game.drill === null ? undefined : game.moves[0];
  const firstMove = first === undefined ? null : { number: parseInt(first.number, 10), black: first.number.endsWith('...') };

  function card(): CardView {
    if (asking && !over) {
      return {
        h: 'Resign this game?',
        p: 'It ends now, as a loss. You can still save it and review it.',
        buttons: [
          {
            name: 'Resign',
            run: () => {
              setAsking(false);
              run(() => api.playResign());
            },
          },
          { name: 'Keep playing', run: () => setAsking(false) },
        ],
        piece: king,
      };
    }
    if (paused && !over) {
      return { h: 'Paused', p: 'Both clocks stand still.', buttons: [{ name: 'Resume', run: resume, disabled: busy }], piece: king };
    }
    if (game.ended) {
      const end = game.ended;
      const headline = end.you === 'won' ? 'You won' : end.you === 'lost' ? 'You lost' : 'It is a draw';
      const winner = end.you === 'won' ? colour : end.you === 'lost' ? (colour === 'w' ? 'b' : 'w') : colour;
      return {
        k: 'The game is over',
        h: headline,
        p: (
          <>
            {`By ${end.by.toLowerCase()} (${end.result})${game.drill ? '' : `, against ${engineName}`}.`}
            {used !== '' && ` You used ${used.replace(', ', ' and ')}.`}
            {game.drill?.outcome && (
              <span className={game.drill.outcome.converted ? 'drill-outcome converted' : 'drill-outcome'} role="status">
                {' '}
                {game.drill.outcome.text}
              </span>
            )}
          </>
        ),
        x: (
          <>
            {back !== null && <p>{lookNote}</p>}
            {game.drill?.slip && <DrillSlipNote drill={game.drill} busy={busy} onBack={() => undefined} onShow={onShow} />}
            {marks}
            {failure && <Problem error={failure} />}
          </>
        ),
        buttons: game.drill
          ? [
              {
                name: 'Play it again',
                disabled: busy,
                run: () => {
                  const drill = game.drill;
                  if (drill) {
                    // the same position, help and clock
                    onAgain({ game_id: drill.game_id, ply: drill.ply, assist: game.mode, custom: game.mode === 'custom' ? game.helpers : [], clock: game.clock?.control ?? 'unlimited' });
                  }
                },
              },
              {
                name: 'Back to the drills',
                disabled: busy,
                run: () => {
                  api
                    .playDiscard()
                    .then(() => onGone(null))
                    .catch(fail);
                },
              },
            ]
          : [
              {
                name: 'Save the game',
                disabled: busy,
                run: () => {
                  setBusy(true);
                  api
                    .playSave()
                    .then(onGone)
                    .catch(fail)
                    .finally(() => setBusy(false));
                },
              },
              {
                name: 'Throw it away',
                disabled: busy,
                run: () => {
                  api
                    .playDiscard()
                    .then(() => onGone(null))
                    .catch(fail);
                },
              },
            ],
        piece: `${winner}k`,
        won: end.you === 'won' && end.by === 'Checkmate',
      };
    }
    if (game.problem) {
      return {
        h: 'The engine could not answer',
        p: <span role="alert">{game.problem}</span>,
        buttons: [{ name: 'Try again', run: () => run(() => api.playEngineMove()), disabled: busy }],
        x: failure && <Problem error={failure} />,
        piece: king,
      };
    }
    if (back !== null) {
      return {
        k: 'Looking back',
        h: shownMove === null ? 'The start' : `Move ${String(Number.parseInt(shownMove.number, 10))}`,
        p: (
          lookNote
        ),
        buttons: [{ name: 'Back to the game', run: () => show(total) }],
        x: marks,
        piece: shownMove ? `${shownMove.engine ? (colour === 'w' ? 'b' : 'w') : colour}${pieceOfSan(shownMove.san)}` : king,
      };
    }
    // The practice card keeps "End of the line" or "You left the book" for his next move only
    // (Step 10ba): once he has moved after the book ended, the normal cards come back.
    const book = game.book !== null && !playedAfterBook(game.moves, game.book.ended_at) ? game.book : null;
    if (book !== null) {
      const at = book.at;
      const next = at === null ? undefined : book.line[at];
      const practising = `Practising ${book.chosen}${book.reached && book.reached !== book.chosen ? ` · now ${book.reached}` : ''}`;
      return {
        k: practising,
        h: book.left ? 'You left the book' : next === undefined ? (at === null ? 'Your move' : 'End of the line') : game.my_turn ? `Play ${next}` : 'Their move',
        p: book.left ?? (at !== null && next === undefined ? 'You know the book up to here. From now on it is a normal game.' : book.moves.length > 0 ? `Book moves: ${bookWords(book.moves.map((m) => m.san))}.` : ''),
        x: (
          <section aria-label="Book">
            <BookList line={book.line} at={at ?? total} />
            {failure && <Problem error={failure} />}
          </section>
        ),
        piece: `${colour}${next === undefined ? 'k' : pieceOfSan(next)}`,
        level: game.level_open,
      };
    }
    if (game.drill) {
      const drill = game.drill;
      // the heading is the task, and once he has moved how it stands (Step 10bs)
      const standing = hisFirst ? null : drill.standing;
      return {
        k: `Endgame drill · ${drill.card.moves}`,
        h: standing?.words ?? drill.headline,
        hid: 'drill-goal',
        p: standing === null ? <DrillFrom drill={drill} onShow={onShow} /> : standingLine(drill),
        x: (
          <>
            {failure && <Problem error={failure} />}
            <DrillSlipNote drill={drill} busy={busy} onBack={() => takeBack(() => api.drillBack())} onShow={onShow} />
            <DrillPlan drill={drill} onShow={onShow} />
            {cardShown && game.card !== null && !justSlipped(drill, game.card) && <DrillMove card={game.card} onShow={onShow} />}
            {cardShown && game.card !== null && game.mode !== 'light' && marks}
          </>
        ),
        piece: `${colour}${game.card === null ? 'k' : pieceOfSan(game.card.san)}`,
        level: game.level_open,
        ...(standing === null ? { about: drillRows(drill) } : {}),
      };
    }
    if (hisFirst) {
      return { k: `You play ${cap(mine)}`, h: 'Your move', p: `Against ${engineName}, ${timeWords}.`, x: failure && <Problem error={failure} />, piece: king, level: game.level_open, about: opponentRows() };
    }
    if (!cardShown) {
      return { k: `You play ${cap(mine)}`, h: 'Your move', p: game.mode === 'none' ? 'No help in this game.' : '', x: failure && <Problem error={failure} />, piece: king, about: opponentRows() };
    }
    const c = game.card;
    if (c === null) {
      return { h: 'Your move', p: scoring || busy ? 'Scoring your move…' : 'Your move gets a card here.', x: failure && <Problem error={failure} />, piece: king, about: opponentRows() };
    }
    return {
      k: (
        <>
          <GradeBadge grade={c.grade} /> {c.number} {c.san}
        </>
      ),
      h: GRADE_NAME[c.grade],
      p: c.words,
      x: (
        <>
          {c.said.length > 0 && (
            <p className="said">
              {c.said.map((s, i) => (
                <span key={s.text}>
                  {i > 0 && ' '}
                  <Shows picture={s.show} onShow={onShow}>
                    {s.text}
                  </Shows>
                </span>
              ))}
            </p>
          )}
          {game.mode !== 'light' && marks}
          {failure && <Problem error={failure} />}
        </>
      ),
      piece: `${colour}${pieceOfSan(c.san)}`,
    };
  }

  const stuckWhy = tried !== null && tried.moves === total && back === null && !paused && !over ? game.stuck.find((p) => p.square === tried.square)?.why : undefined;

  /** What a help button answers, or why the piece he tried cannot move: it stands on the card. */
  function tell(): { icon: IconName; text: ReactNode } | null {
    if (stuckWhy !== undefined) {
      return { icon: 'ask', text: <span role="status">{stuckWhy}</span> };
    }
    if (lastTool === 'explore') {
      return { icon: 'explore', text: 'This position is open in its own window. Your game has not changed.' };
    }
    if (hintNow) {
      const name = pieceAt(game.fen, hintNow.from) ?? 'piece';
      return { icon: 'hint', text: hintNow.to ? `${cap(name)} to ${hintNow.to}.` : `Move the ${name} on ${hintNow.from}. Press again for the square.` };
    }
    if (lastTool === 'threats' && threatsOn && has('threats')) {
      return { icon: 'threats', text: <span data-testid="threat-line">{threat.line}</span> };
    }
    if (lastTool === 'map' && mapOn) {
      const words = hoverText(hovered);
      const idle = map.status === 'ready' || map.status === 'cached' ? (pick === null ? 'Click a piece to see its moves graded.' : 'Click a coloured square to play that move.') : map.status === 'error' ? '' : 'Scoring every move…';
      return {
        icon: 'map',
        text: (
          <>
            <span data-testid="map-hover">{words || idle}</span>
            {map.status === 'error' && (
              <span role="alert">
                {map.error.message}{' '}
                <button type="button" className="k-chip again" onClick={retryMap}>
                  Try again
                </button>
              </span>
            )}
          </>
        ),
      };
    }
    if (lastTool === 'control' && controlOn) {
      const s = control.state;
      return {
        icon: 'control',
        text: (
          <span data-testid="control-hover" data-state={s.status}>
            {s.status === 'ready' ? controlText(s.view, hover) : s.status === 'error' ? s.error.message : 'Counting…'}
          </span>
        ),
      };
    }
    return null;
  }

  const view = card();
  const said = tell();
  const toolItems = [
    has('hint') && { id: 'hint', name: 'Hint', icon: 'hint' as const, pressable: false, disabled: !canHint, onPress: askHint },
    has('threats') && { id: 'threats', name: 'Threats', icon: 'threats' as const, on: threatsOn, disabled: !acting && !threatsOn, onPress: () => toggleTool('threats') },
    has('map') && { id: 'map', name: 'Move map', icon: 'map' as const, on: mapOn, disabled: !acting && !mapOn, onPress: () => toggleTool('map') },
    has('control') && { id: 'control', name: 'Control', icon: 'control' as const, on: controlOn, onPress: () => toggleTool('control') },
    has('map') && { id: 'explore', name: 'Explore', icon: 'explore' as const, pressable: false, onPress: explore, title: 'Explore (E)' },
  ].filter((t): t is Exclude<typeof t, false> => t !== false);
  const plain = toolItems.length === 0;

  const lineMoves = game.moves.map((m, i) => {
    const fresh = back !== null && m.engine && i >= back.known;
    return { san: m.san, label: fresh ? `${m.san}, new` : m.san, fresh };
  });

  const clockOf = (side: 'white' | 'black') => (times && game.clock ? formatClock(times[side]) : undefined);
  const control_ = game.clock?.control ?? '';
  const engineClock = clockOf(theirs);
  const myClock = clockOf(mine);
  const pace = game.pace;

  const steps: TourStep[] = [
    ...(game.drill
      ? [
          {
            h: 'This drill',
            p: `${game.drill.card.converted} ${game.drill.card.ends}`,
            pic: (
              <div className="paperbox">
                <p>{game.drill.card.white}</p>
                <p>{game.drill.card.black}</p>
              </div>
            ),
          },
        ]
      : []),
    ...(has('card') ? [{ h: 'The card', p: 'Every move you make gets one of these grades. The percentages are your chance to win. Point at an underlined sentence to see it on the board.', pic: <GradeKey />, at: '.say h2' }] : []),
    ...(has('eval_bar') ? [{ h: 'Eval bar', p: 'Who is winning. The more of your colour, the better for you.', pic: <Icon name="bar" className="i big" />, at: '.bar2' }] : []),
    ...(has('book') && game.book !== null ? [{ h: 'Opening practice', p: 'When you practise an opening, the dot is the book move. The card shows the whole line and where you are.', pic: <Icon name="book" className="i big" /> }] : []),
    ...(has('hint') ? [{ h: 'Hint', p: 'Press once for the piece, and again for the square.', pic: <Icon name="hint" className="i big" />, at: '.tset .tool' }] : []),
    ...(has('threats') ? [{ h: 'Threats', p: 'A red arrow shows what they would do next. No arrow means no threat.', pic: <Icon name="threats" className="i big" /> }] : []),
    ...(has('map') ? [{ h: 'Move map', k: 'M', p: 'Press a piece. Every square it can go to gets the colour of how good that move is.', pic: <Icon name="map" className="i big" /> }] : []),
    ...(has('control')
      ? [{ h: 'Square control', k: 'C', p: 'Green squares are covered more by you, red ones more by them. Yellow: equal. Counting misses pins, forks, discovered attacks and mates; the move map looks deeper.', pic: <Icon name="control" className="i big" /> }]
      : []),
    ...(has('map') ? [{ h: 'Explore', k: 'E', p: 'Opens the position in its own window, to try moves. Your game stays as it is.', pic: <Icon name="explore" className="i big" /> }] : []),
    ...(game.mode !== 'none' ? [{ h: 'Looking back', k: '← →', p: 'The arrows and the moves show earlier positions. Honey marks the move just played, and a thin honey arrow the engine’s last move.', pic: <Icon name="left" className="i big" />, at: '.hist' }] : []),
    ...(has('undo') ? [{ h: 'Undo', k: 'Ctrl Z', p: 'Takes back your last move, and theirs.', pic: <Icon name="undo" className="i big" /> }] : []),
    { h: 'What you see', p: 'The eye hides the bar, the card or the dots, when you want to think alone.', pic: <Icon name="eye" className="i big" />, at: '[aria-label="What you see"]' },
  ];

  const hidden1 = (id: string) => (hidden.includes(id) ? hidden.filter((h) => h !== id) : [...hidden, id]);
  const views: { id: string; name: string; on: boolean; toggle: () => void }[] = [
    ...(has('eval_bar') ? [{ id: 'eval_bar', name: 'Eval bar', on: shows('eval_bar'), toggle: () => setHidden(hidden1('eval_bar')) }] : []),
    ...(has('card') ? [{ id: 'card', name: 'Move card', on: shows('card'), toggle: () => setHidden(hidden1('card')) }] : []),
    { id: 'dots', name: 'Dots on the squares a piece can go to', on: showDots, toggle: () => setDotsChoice(!showDots) },
  ];

  return (
    <>
      <BoardFrame
        bar={has('eval_bar')}
        top={
          <Who
            colour={theirs === 'white' ? 'w' : 'b'}
            name={engineName}
            status={thinking ? 'thinking…' : bot}
            thinking={thinking}
            testId="opponent"
            clockId="clock-engine"
            {...(engineClock === undefined ? {} : { clock: engineClock })}
            clockOn={game.clock !== null && game.clock.running !== null && (busy || game.clock.running === theirs)}
            low={times !== null && game.clock !== null && isLow(times[theirs], control_)}
            extra={
              <>
              {!hiddenByPause && <Captured side={theirs === 'white' ? 'w' : 'b'} taken={taken} />}
              {pace !== null && !over ? (
                <button
                  type="button"
                  className="pace"
                  disabled={busy}
                  data-tip={pace ? 'It waits as long as a person would. Press to make it answer at once.' : 'Press to let it wait as long as a person would.'}
                  onClick={() => run(() => api.playSetPace(!pace))}
                >
                  <Icon name={pace ? 'clock' : 'bolt'} />
                  {pace ? 'Takes its time' : 'Answers at once'}
                </button>
              ) : null}
              </>
            }
          />
        }
        board={
          <>
            {has('eval_bar') && <Bar point={shows('eval_bar') && back === null ? game.eval : null} orientation={orientation} waiting={shows('eval_bar') && scoring && back === null} off={!shows('eval_bar')} />}
            <div className="bbd">
              <Board
                fen={picture?.fen ?? boardFen}
                revision={revision}
                orientation={orientation}
                label={picture !== null ? 'What the sentence means' : back !== null ? 'An earlier position' : over ? 'The final position' : game.my_turn ? 'Your move' : 'The engine is thinking'}
                legal={back === null && picture === null ? game.legal : NO_MOVES}
                side={orientation}
                showDots={showDots}
                check={picture === null && back === null ? (game.check?.square ?? null) : null}
                onPick={(square) => square !== null && setTried(null)}
                onStuck={(square) => setTried({ moves: total, square })}
                lastMove={picture === null ? tint : picture.uci === null ? null : squaresOf(picture.uci)}
                points={picture?.arrows}
                // with the map on, a piece is clicked and then a square, as in Explore
                onMove={taking && !mapOn && picture === null ? play : undefined}
                hint={picture === null ? (hintNow?.from ?? null) : null}
                arrow={picture === null && hintNow?.to ? { from: hintNow.from, to: hintNow.to } : null}
                lastArrow={picture === null ? lastArrow : null}
                threat={picture === null ? threat.arrow : null}
                book={picture === null ? bookDots : NO_BOOK}
                reach={picture === null ? reach : NO_DOTS}
                targets={picture === null ? boardTargets : NO_DOTS}
                selected={mapOn && picture === null ? pick : null}
                control={picture === null ? control.layer : null}
                safety={control.safety}
                onSquare={
                  (mapOn || controlOn) && picture === null
                    ? {
                        onClick: (square) => {
                          if (!mapOn) {
                            return;
                          }
                          const target = targets.find((t) => t.square === square);
                          setTried({ moves: total, square });
                          if (pick !== null && target && taking) {
                            setPick(null);
                            void play(target.move.uci);
                          } else {
                            setPick(square === pick || !canMoveFrom(game.legal, square) ? null : square);
                          }
                        },
                        onHover: setHover,
                      }
                    : undefined
                }
              />
              {hiddenByPause && <div className="cover">Paused. The board is hidden until you resume.</div>}
            </div>
          </>
        }
        bottom={
          <Who
            colour={colour}
            name="You"
            status={`${over || paused || thinking ? '' : 'your move'}${used === '' ? '' : `${over || paused || thinking ? '' : ' · '}${used}`}`}
            testId="you"
            clockId="clock-you"
            {...(myClock === undefined ? {} : { clock: myClock })}
            clockOn={game.clock !== null && !busy && game.clock.running === mine}
            low={times !== null && game.clock !== null && isLow(times[mine], control_)}
            extra={!hiddenByPause && <Captured side={colour} taken={taken} />}
          />
        }
        deck={
          <Deck plain={plain} label="The game">
            <h1 className="visually-hidden">{game.drill ? 'Endgame drill' : 'Play the engine'}</h1>
            {/* the red square, in words */}
            {game.check && back === null && !over && (
              <p className="visually-hidden" role="status" data-testid="in-check">
                {game.check.text}
              </p>
            )}
            <Say
              level={game.mode === 'custom' ? 'coach' : game.mode}
              won={view.won ?? false}
              overlay={allOpen && !plain && !hiddenByPause ? <AllMoves moves={lineMoves} {...(firstMove === null ? {} : { from: firstMove })} at={shown} onAt={show} onClose={() => setAllOpen(false)} /> : undefined}
            >
              <div className="k-top">
                {view.k}
                <span className="k-gap" />
                <button ref={eyeButton} type="button" className="ic" aria-label="What you see" data-tip="What you see" aria-expanded={popFor === 'view'} onClick={() => setPopFor(popFor === 'view' ? null : 'view')}>
                  <Icon name="eye" />
                </button>
                <button type="button" className="ic" aria-label="How this works" data-tip="How this works" aria-expanded={how} onClick={() => setHow(!how)}>
                  <Icon name="ask" />
                </button>
              </div>
              <h2 className={view.hid} data-testid={view.hid}>{view.h}</h2>
              {view.p !== undefined && view.p !== '' && <p>{view.p}</p>}
              {view.level && (
                <div className="row">
                  <button ref={assistButton} type="button" className="k-chip" aria-expanded={popFor === 'assist'} onClick={() => setPopFor(popFor === 'assist' ? null : 'assist')}>
                    <span>{`Assist: ${cap(game.mode)}`}</span>
                    <Icon name="down" />
                  </button>
                </div>
              )}
              {said && (
                <Tell icon={said.icon} testId="tell">
                  {said.text}
                </Tell>
              )}
              {view.x}
              {/* the None card of a game is short: the reason takes the place of who plays */}
              {view.about && !(plain && game.drill === null && stuckWhy !== undefined) && <CardAbout rows={view.about} />}
              {view.buttons && (
                <div className="row">
                  {view.buttons.map((b, i) => (
                    <button key={b.name} type="button" className={i === 0 ? 'btn' : 'btn alt'} disabled={b.disabled ?? false} onClick={b.run}>
                      {b.name}
                    </button>
                  ))}
                </div>
              )}
              <div className="room">
                {view.won ? <Banner /> : <Art piece={view.piece} />}
              </div>
            </Say>
            {plain ? (
              hiddenByPause ? (
                <div className="sheet">
                  <p className="none">The moves are hidden until you resume.</p>
                </div>
              ) : (
                <MoveSheet state={game} at={shown} onAt={show} locked={noHelp} marks={sheetMarks} empty={game.drill ? 'Your moves appear here.' : 'The moves appear here.'} />
              )
            ) : (
              <>
                <MovesLine moves={lineMoves} {...(firstMove === null ? {} : { from: firstMove })} at={shown} onAt={show} open={allOpen} onOpen={setAllOpen} locked={noHelp} empty={game.drill ? 'Your moves appear here.' : 'The moves appear here.'} />
                <Tools items={toolItems} />
              </>
            )}
            {!over && (
              <Acts label="The game">
                {has('undo') && <Act icon="undo" name="Undo" title="Takes back your last move (Ctrl+Z)" disabled={!canUndo} onClick={undo} />}
                {game.clock && (paused ? <Act icon="go" name="Resume" disabled={busy} onClick={resume} /> : <Act icon="pause" name="Pause" onClick={() => api.playPause().then(setGame).catch(fail)} />)}
                <Act icon="flag" name="Resign" disabled={asking} onClick={() => setAsking(true)} />
              </Acts>
            )}
            <Pop open={popFor === 'view'} anchor={eyeButton} onClose={() => setPopFor(null)} label="What you see">
              {views.map((v) => (
                <button key={v.id} type="button" className="pick" aria-pressed={v.on} onClick={v.toggle}>
                  <b>{v.name}</b>
                  <svg className="i" viewBox="0 0 24 24" aria-hidden="true">
                    <path d="M5 12.500l4.500 4.500L19 7.500" />
                  </svg>
                </button>
              ))}
            </Pop>
            <Pop open={popFor === 'assist' && game.level_open} anchor={assistButton} onClose={() => setPopFor(null)} label="Assist" wide>
              <AssistRow
                level={game.mode}
                on={game.helpers}
                label={false}
                tips={false}
                disabled={busy}
                book={game.book !== null}
                onLevel={(level) => run(() => api.playSetAssist(level, level === 'custom' ? game.helpers : []))}
                onTiles={(ticks) => {
                  const level = levelOf(ticks);
                  run(() => api.playSetAssist(level, level === 'custom' ? ticks : []));
                }}
              />
              <p>You can change it until your first move.</p>
            </Pop>
            {how && <Tour steps={steps} onClose={() => setHow(false)} />}
          </Deck>
        }
      />
    </>
  );
}

export { HELP_TILES, moveLabel };

/** What the opponent was made from: the engine itself, a bot's line from the Bot window, or nothing known. */
function madeFrom(playedWith: string | null, bot: string | null, human: HumanStatus | null): string | null {
  if (playedWith === null) {
    return 'the chess engine itself, held to that strength';
  }
  if (bot === null) {
    return null;
  }
  if (bot === "the app's bot") {
    return 'it comes with the app, not from your games';
  }
  const speed = bot === 'all-speeds bot' ? 'mixed' : bot.replace(' bot', '').toLowerCase();
  const line = human?.bots.find((b) => b.speed === speed)?.text;
  return line === undefined ? null : line.replace(/^From /, '');
}
