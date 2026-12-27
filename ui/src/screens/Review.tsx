import { type ReactNode, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { Link, useNavigate, useParams, useSearchParams } from 'react-router';
import { setSearchText, similarWords } from './searchStore';
import { useApi } from '../api/context';
import { type AnalysisProgress, type ApiError, type BoardPicture, type GameReview, type QueueStatus, type ReviewGrade, type ReviewMove, toFailure } from '../api/client';
import { Board } from '../board/Board';
import { squaresOf } from '../board/marks';
import { takenAlong } from '../look/captured';
import { Captured } from '../look/Captured';
import { Act, Acts, BoardFrame, Deck, Say, Tell, Tools, Who } from '../look/Deck';
import { Icon, type IconName } from '../look/icons';
import { AllMoves, type LineMove, MovesLine } from '../look/MovesLine';
import { Pop } from '../look/Pop';
import { Art } from '../look/Sprite';
import { canMoveFrom, hoverText, mapTargets, reachDots, useLegal } from './MoveMapLayer';
import { describeSpeed, formatClock } from './clocks';
import { controlDots, controlText, useSquareControl } from './squareControl';
import { type AnalysisRun, currentRun, startRun } from './analysisRun';
import { useMoveMap } from './useMoveMap';
import { EvalGraph, type GraphMark } from './EvalGraph';
import { Bar, GradeBadge, moveLabel } from './PlayBoard';
import { GRADE_NAME, isMistake } from './grades';
import { gradeCounts, ReviewSummary } from './ReviewSummary';
import { ReviewWhy } from './ReviewWhy';
import { BackLink, reviewCard } from './ReviewCard';
import { exploreLine, type LineAt, type LineName, linesOf, trapOf } from './cardLines';
import { CardHelp } from './CardHelp';
import { CardMenu, counts, moveName } from './CardInfo';
import { type Side, type SideChoice, SIDES, sideColour, useCardChoice } from './cardChoice';
import { GameStats } from './GameStats';
import { MoveBox } from './MoveBox';
import { MoveRoom } from './MoveRoom';
import { MoveTiles } from './MoveTiles';
import { inSet, type Kind, kindWords } from './moveSets';
import { usePointing } from './usePointing';
import type { Colour } from './cardFacts';
import { GradeLegend } from './GradeLegend';
import { Empty, Loading, Problem } from './Feedback';
import { useLoad } from './useLoad';
import { recallMove, rememberMove } from './reviewMemory';
import { useGameOrder } from './useGameOrder';
import { useTraps } from './useTraps';
import { dayText, plural } from './words';
import './review.css';

export { describeAnalysis } from './ReviewCard';

/**
 * Positions (1 = after the first move) of the moves of `side` and `kind` (the marked mistakes, all,
 * or one grade): what the big buttons and the [ ] keys walk (Step 10bm).
 */
function walkPositions(review: GameReview, side: Side, kind: Kind): number[] {
  return review.moves.filter((m) => inSet(m, side, kind)).map((m) => m.ply + 1);
}

/** The big button's words: "Their next mistake" for the opponent's, and whose it is when both count. */
function nextWords(review: GameReview, side: Side, next: ReviewMove | undefined, kind: Kind): string {
  const g = review.game;
  const word = kindWords(kind, 1);
  if (side !== 'both') {
    return !g.study && g.my_color !== null && side !== g.my_color ? `Their next ${word}` : `Next ${word}`;
  }
  if (g.study || g.my_color === null) {
    return `${next?.color === 'black' ? 'Black' : 'White'}’s next ${word}`;
  }
  return next?.color === g.my_color ? `Your next ${word}` : `Their next ${word}`;
}

/** Whose moves stand on the first card, for its heading and the list's name: "Your", "Their", "All", "White’s". */
function whoseMoves(review: GameReview, side: Side): string {
  const g = review.game;
  if (side === 'both') {
    return 'All';
  }
  if (g.study || g.my_color === null) {
    return side === 'white' ? 'White’s' : 'Black’s';
  }
  return side === g.my_color ? 'Your' : 'Their';
}

/** "1 blunder, 2 mistakes": the marked moves of one side, worst first. */
function mistakeParts(n: Record<ReviewGrade, number>): string[] {
  return [
    n.blunder > 0 ? plural(n.blunder, 'blunder', 'blunders') : null,
    n.mistake > 0 ? plural(n.mistake, 'mistake', 'mistakes') : null,
    n.miss > 0 ? plural(n.miss, 'miss', 'misses') : null,
    n.inaccuracy > 0 ? plural(n.inaccuracy, 'inaccuracy', 'inaccuracies') : null,
  ].filter((p) => p !== null);
}

function Summary({ review }: { review: GameReview }) {
  if (review.game.study) {
    // a study game has no "you": each side is told on its own
    return (
      <>
        {(['white', 'black'] as const).map((color) => {
          const parts = mistakeParts(gradeCounts(review, color));
          const name = color === 'white' ? 'White' : 'Black';
          return <p key={color}>{parts.length === 0 ? `${name} made no marked mistakes.` : `${name} made ${parts.join(', ')}.`}</p>;
        })}
      </>
    );
  }
  if (review.game.my_color === null) {
    return <p>We could not tell which side you played, so no move is marked as yours.</p>;
  }
  // Counted from the grades of your moves, the same source as the table, so the two always agree.
  const parts = mistakeParts(gradeCounts(review, review.game.my_color));
  if (parts.length === 0) {
    return <p>None of your moves lost enough to be marked. A clean game.</p>;
  }
  return <p>You made {parts.join(', ')}.</p>;
}

const MAP_CHOICE = 'chess-coach.move-map';

/** The move map is off until the person turns it on; the choice is remembered (never needed: a blocked store means off). */
function useMapChoice(): [boolean, (on: boolean) => void] {
  const [on, setOn] = useState(() => {
    try {
      return window.localStorage.getItem(MAP_CHOICE) === 'on';
    } catch {
      return false;
    }
  });
  const choose = useCallback((next: boolean) => {
    setOn(next);
    try {
      window.localStorage.setItem(MAP_CHOICE, next ? 'on' : 'off');
    } catch {
      // the choice just is not remembered
    }
  }, []);
  return [on, choose];
}

/** True when the app's address (a `#/` address) is no longer this game's review. */
export function leftGame(hash: string, id: number): boolean {
  return hash.startsWith('#/') && !new RegExp(`^#/games/${String(id)}(\\?|$)`).test(hash);
}

type PanelId = 'all' | 'numbers' | 'played';

/** A panel over the card: the numbers of the game, or the games played from this one. */
function Panel({ title, tall = false, onClose, children }: { title: string; tall?: boolean; onClose: () => void; children: ReactNode }) {
  return (
    <div className={tall ? 'all tall' : 'all'} role="group" aria-label={title}>
      <header>
        <span>{title}</span>
        <button type="button" className="ic" aria-label="Close" onClick={onClose}>
          <Icon name="close" />
        </button>
      </header>
      {children}
    </div>
  );
}

/** One line of the small "more" window: an icon, a name and a line about it. */
function Item({ icon, name, about, onPress, disabled = false, on = false }: { icon: IconName; name: string; about?: string; onPress: () => void; disabled?: boolean; on?: boolean }) {
  return (
    <button type="button" className={on ? 'menu1 on' : 'menu1'} disabled={disabled} onClick={onPress}>
      <Icon name={icon} />
      <span>
        {name}
        {about !== undefined && <small>{about}</small>}
      </span>
    </button>
  );
}

function Reviewing({ review, onAnalyse, analysing, failure, busy }: {
  review: GameReview;
  onAnalyse: () => void;
  analysing: AnalysisProgress | 'idle' | null;
  failure: ApiError | null;
  busy: string | null;
}) {
  const api = useApi();
  const navigate = useNavigate();
  const last = review.moves.length;
  // the position is in the address (#/games/200?move=51); without one the last move looked at in
  // this game is used, and a link starts again from the beginning (Step 10aa)
  const [params, setParams] = useSearchParams();
  const moveParam = params.get('move');
  const clampMove = (n: number) => Math.min(Math.max(Math.trunc(n), 0), last);
  const [{ start, resumed }] = useState(() => {
    const fromUrl = moveParam === null ? Number.NaN : Number(moveParam);
    if (Number.isFinite(fromUrl)) {
      return { start: clampMove(fromUrl), resumed: false };
    }
    const kept = recallMove(review.game.id);
    return kept !== null && clampMove(kept) > 0 ? { start: clampMove(kept), resumed: true } : { start: 0, resumed: false };
  });
  const [position, setPosition] = useState(start);
  const [showResumed, setShowResumed] = useState(resumed);
  // The address follows the position after a short pause (replacing the entry, so Back does not walk
  // move by move; WebKit also refuses more than 100 address changes in 30 seconds, which a held arrow
  // key would reach). The last position is also kept for the next visit to this game.
  useEffect(() => {
    const wait = setTimeout(() => {
      rememberMove(review.game.id, position);
      // a link clicked a moment ago has already changed the address, though this screen is still
      // drawn (the router changes screens in a transition): writing now would take him back (B-105)
      if (moveParam !== String(position) && !leftGame(window.location.hash, review.game.id)) {
        setParams(
          (prev) => {
            const next = new URLSearchParams(prev);
            next.set('move', String(position));
            return next;
          },
          { replace: true },
        );
      }
    }, 250);
    return () => clearTimeout(wait);
  }, [position, moveParam, setParams, review.game.id]);
  const [mapOn, setMapOn] = useMapChoice();
  // the Square control layer (Step 10ah), seen from the side at the bottom
  const [controlOn, setControlOn] = useState(false);
  // which of the two help buttons was pressed last: its words stand on the card
  const [lastTool, setLastTool] = useState<'map' | 'control'>('map');
  const [panel, setPanel] = useState<PanelId | null>(null);
  const [more, setMore] = useState(false);
  const [how, setHow] = useState(false);
  const moreButton = useRef<HTMLButtonElement>(null);
  const [saved, setSaved] = useState<string | null>(null);
  const [saveFailure, setSaveFailure] = useState<string | null>(null);
  const [pick, setPick] = useState<string | null>(null);
  const [hover, setHover] = useState<string | null>(null);
  // the clicked piece belongs to one visit of one position: any step forgets it (React's own
  // pattern for state that depends on a changed value, so there is no stale frame)
  // the move of one of the card's lines that was pressed and stays on the board (Step 10bl), and the one pointed at
  // or played by a sentence (Step 10br), for this visit of this position too
  const [step, setStep] = useState<LineAt | null>(null);
  const [aimed, setAimed] = useState<LineAt | null>(null);
  // what the sentence being pointed at means, on the board (Step 10bq)
  const [picture, setPicture] = useState<BoardPicture | null>(null);
  const [shown, setShown] = useState(position);
  if (shown !== position) {
    setShown(position);
    setPick(null);
    setHover(null);
    setStep(null);
    setAimed(null);
    setPicture(null);
    // the note counts from where the game was opened: a step later its number would be wrong (Step 10br)
    setShowResumed(false);
  }
  // the positions a game was played from (Step 10aw): half-moves before each
  const playedAt = useMemo(() => new Set(review.played_from.map((p) => p.ply)), [review.played_from]);
  // Play from here at a last position with nothing to play says why (Step 10aw)
  const [overAt, setOverAt] = useState<number | null>(null);
  // what the card shows and whose moves count (Step 10bg): one choice for own games, one for games
  // without a "you" (study games, or a colour not known), which have White, Black and Both
  const noYou = review.game.study || review.game.my_color === null;
  const [choice, setChoice] = useCardChoice(noYou ? 'study' : 'own');
  // Step 10bm: the tab of the first card, the kind of move walked, and the "only these" a count asked for
  const [tab, setTab] = useState<'moves' | 'stats'>('moves');
  const [kind, setKind] = useState<Kind>('weak');
  const [only, setOnly] = useState<{ grade: ReviewGrade; side: Colour } | null>(null);
  const side: Side = only?.side ?? sideColour(review.game, choice.side);
  const walked: Kind = only?.grade ?? kind;
  const mistakes = useMemo(() => walkPositions(review, side, walked), [review, side, walked]);
  const nextIndex = mistakes.findIndex((p) => p > position);
  const prevAt = [...mistakes].reverse().find((p) => p < position);
  const [pointed, clearPointed] = usePointing();
  const top = useRef<HTMLDivElement>(null);
  // another move: its card starts at the top
  useLayoutEffect(() => {
    top.current?.closest('.in')?.scrollTo?.(0, 0);
    clearPointed();
  }, [position, tab, clearPointed]);
  // the key handler is set up once per game, so it reads the current choice through a ref
  const mapOnRef = useRef(mapOn);
  const exploreRef = useRef<() => void>(() => undefined);
  const playRef = useRef<() => void>(() => undefined);
  const panelRef = useRef(panel);
  useEffect(() => {
    mapOnRef.current = mapOn;
    panelRef.current = panel;
  });
  const toggleMap = useCallback(() => {
    setMapOn(!mapOnRef.current);
    setLastTool('map');
  }, [setMapOn]);
  const toggleControl = useCallback(() => {
    setControlOn((on) => !on);
    setLastTool('control');
  }, []);
  useEffect(() => {
    function onKey(e: KeyboardEvent) {
      if (e.target instanceof HTMLElement && ['INPUT', 'TEXTAREA', 'SELECT'].includes(e.target.tagName)) {
        return;
      }
      // Alt with an arrow is the history's (Back and Forward), not a step
      if (e.altKey) {
        return;
      }
      if (e.key === 'Escape') {
        setSaved(null);
        setSaveFailure(null);
        if (panelRef.current !== null) {
          setPanel(null);
          e.preventDefault();
        }
        return;
      }
      const plain = !e.ctrlKey && !e.metaKey && !e.altKey;
      if (e.key === 'ArrowRight') {
        setPosition((p) => Math.min(p + 1, last));
      } else if (e.key === 'ArrowLeft') {
        setPosition((p) => Math.max(p - 1, 0));
      } else if (e.key === 'Home') {
        setPosition(0);
      } else if (e.key === 'End') {
        setPosition(last);
      } else if ((e.key === 'm' || e.key === 'M') && plain) {
        toggleMap();
      } else if ((e.key === 'c' || e.key === 'C') && plain) {
        toggleControl();
      } else if ((e.key === 'e' || e.key === 'E') && plain) {
        exploreRef.current();
      } else if ((e.key === 'p' || e.key === 'P') && plain) {
        playRef.current();
      } else if ((e.key === ']' || e.key === '[') && plain) {
        // next and previous mistake of yours
        const forward = e.key === ']';
        setPosition((p) => (forward ? mistakes.find((m) => m > p) : [...mistakes].reverse().find((m) => m < p)) ?? p);
      } else {
        return;
      }
      e.preventDefault();
    }
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [last, mistakes, toggleMap, toggleControl]);

  const move = position === 0 ? null : (review.moves[position - 1] ?? null);
  // the position on the board, the bar, the clocks and the graph: the move pointed at, when there is one
  const at = pointed === null ? position : pointed + 1;
  const shownMove = at === 0 ? null : (review.moves[at - 1] ?? null);
  const fen = shownMove ? shownMove.fen_after : review.start_fen;
  const g = review.game;
  // the list or search this review was opened from rides in the address (?q=...&view=study)
  const q = params.get('q');
  const study = params.get('view') === 'study';
  const engine = params.get('view') === 'engine';
  // opened from a moment (Step 10ar): `q` is a moment sentence, not a game search, so Back returns to
  // the Moments view and there is no previous or next game
  const moments = params.get('view') === 'moments';
  const listParams = () => {
    const out = new URLSearchParams();
    if (q !== null) {
      out.set('q', q);
    }
    if (study || engine || moments) {
      out.set('view', moments ? 'moments' : engine ? 'engine' : 'study');
    }
    return out.toString() === '' ? '' : `?${out.toString()}`;
  };
  const order = useGameOrder(g.id, q === null || moments ? null : { q, study, engine });
  const running = analysing !== 'idle';
  const context = useMemo(() => ({ game_id: g.id, ply: position }), [g.id, position]);
  const history = { start: review.start_fen, moves: review.moves.slice(0, at).map((m) => m.uci) };
  const [map, retryMap] = useMoveMap(api, fen, context, mapOn, history);
  const legal = useLegal(api, fen, mapOn);
  const orientation = g.my_color === 'black' ? 'black' : 'white';
  const control = useSquareControl(api, fen, orientation, controlOn);
  const selected = (mapOn || controlOn) && pointed === null ? pick : null;
  const playedNext = review.moves[position] ?? null;
  const playedUci = playedNext?.uci ?? null;
  const playedGrade = playedNext?.grade ?? null;
  // kept the same until an input changes, so the board redraws its markers only then
  const targets = useMemo(
    () => (selected === null || !mapOn ? [] : mapTargets(legal, selected, map, playedUci === null ? null : { uci: playedUci, grade: playedGrade })),
    [legal, selected, mapOn, map, playedUci, playedGrade],
  );
  const boardTargets = useMemo(() => targets.map((t) => ({ square: t.square, grade: t.grade })), [targets]);
  const reach = useMemo(() => {
    if (!mapOn) {
      return control.state.status === 'ready' && selected !== null ? controlDots(control.state.view, selected) : [];
    }
    const coloured = new Set(targets.map((t) => t.square));
    return reachDots(legal, selected).filter((d) => !coloured.has(d.square));
  }, [mapOn, legal, selected, targets, control.state]);
  const hovered = targets.find((t) => t.square === hover);
  const marks = shownMove && shownMove.grade ? { ...squaresOf(shownMove.uci), grade: shownMove.grade } : null;
  const arrow = shownMove?.better ? squaresOf(shownMove.better.uci) : null;
  const graphMarks: GraphMark[] = review.moves
    .filter((m) => counts(m, side) && m.grade !== null && isMistake(m.grade))
    .map((m) => ({ position: m.ply + 1, grade: m.grade as ReviewGrade }));
  const barPoint = review.analysed ? (review.graph[at] ?? null) : null;
  const traps = useTraps(api, review, position);
  const trap = move === null ? null : trapOf(move, traps.get(move.ply) ?? null);
  const lines = move === null ? {} : linesOf(move, trap);
  const gamesLink = (() => {
    const out = new URLSearchParams();
    if (q !== null && q !== '') {
      out.set('q', q);
    }
    if (study || engine || moments) {
      out.set('view', moments ? 'moments' : engine ? 'engine' : 'study');
    }
    return out.toString() === '' ? '/games' : `/games?${out.toString()}`;
  })();
  const listName = moments ? 'Moments' : engine ? 'Engine games' : study ? 'Study games' : 'Games';
  // Explore opens the position before the move on the card, with the engine's line from it and the
  // move the game played; at the start it opens the first position. The review stays where it is (Step 10j)
  const [exploreFailure, setExploreFailure] = useState<string | null>(null);
  // It opens the line of the card that was asked for (Step 10br): where a capture looks free, from the position it is
  // looked at in (Step 10bq)
  const exploreFrom = (of: LineName | null) => {
    setExploreFailure(null);
    const card = move ?? review.moves[0] ?? null;
    const opponent = g.my_color === 'black' ? g.white : g.black;
    const before = review.moves.slice(0, card ? review.moves.indexOf(card) : 0).map((m) => m.uci);
    const { fen: from, line, played, led } = card === null ? { fen: review.start_fen, line: [], played: null, led: null } : exploreLine(card, of, trap);
    api
      .openExplore({
        fen: from,
        line,
        played,
        side: orientation,
        part: 'games',
        history: { start: review.start_fen, moves: led === null ? before : [...before, led] },
        title: g.study ? `Explore: ${g.white} vs ${g.black}, move ${String(card?.number ?? 1)}` : `Explore: vs ${opponent}, move ${String(card?.number ?? 1)}`,
      })
      .catch((thrown: unknown) => setExploreFailure(toFailure(thrown).error.message));
  };
  const exploreHere = () => exploreFrom(lines.better === undefined && lines.after !== undefined ? 'after' : null);
  // Play from here (Step 10k): a game against the engine from the position on the board, on your side
  const playHere = () => {
    if (position === last && review.final_note !== null) {
      setOverAt(position);
      return;
    }
    const query = new URLSearchParams({ fen, color: g.my_color ?? 'white', from: String(g.id), ply: String(position) });
    void navigate(`/play?${query.toString()}`);
  };
  useEffect(() => {
    exploreRef.current = exploreHere;
    playRef.current = playHere;
  });
  const gameLink = (id: number) => `/games/${String(id)}${listParams()}`;
  const download = () => {
    setMore(false);
    setSaved(null);
    setSaveFailure(null);
    api.savePgn(g.id).then(setSaved, (thrown: unknown) => setSaveFailure(toFailure(thrown).error.message));
  };

  // the star of this game (Step 10br): the menu stays open and shows what the press did
  const [starred, setStarred] = useState(review.starred);
  const starring = useRef(false);
  const star = () => {
    if (starring.current) {
      return;
    }
    const on = !starred;
    starring.current = true;
    setStarred(on);
    setSaveFailure(null);
    api
      .setStar(g.id, on)
      .catch((thrown: unknown) => {
        setStarred(!on);
        setSaveFailure(toFailure(thrown).error.message);
      })
      .finally(() => {
        starring.current = false;
      });
  };

  // ---- what the card says
  const sides = (
    <span className="rv-sides" role="group" aria-label="Whose moves">
      {SIDES[noYou ? 'study' : 'own'].map(([id, name]: readonly [SideChoice, string]) => (
        <button
          key={id}
          type="button"
          aria-pressed={only === null && choice.side === id}
          onClick={() => {
            setOnly(null);
            setChoice({ ...choice, side: id });
          }}
        >
          {name}
        </button>
      ))}
    </span>
  );
  const listed = review.moves.filter((m) => inSet(m, side, only?.grade ?? 'all'));
  const tilesName = `${whoseMoves(review, side)} moves`;
  const turn = choice.shows.turning ? review.turning_point : null;
  const turnMove = turn === null ? null : (review.moves.find((m) => m.ply === turn.ply) ?? null);
  const pointedMove = pointed === null ? null : (review.moves[pointed] ?? null);
  const boxTurns = pointedMove === null && only === null && turn !== null && turnMove !== null;
  const openMove = (m: ReviewMove) => {
    setTab('moves');
    setPosition(m.ply + 1);
  };
  const tabs = (
    <div className="rv-tabs" role="tablist" aria-label="The card">
      {(['moves', 'stats'] as const).map((id) => (
        <button key={id} type="button" role="tab" aria-selected={tab === id} onClick={() => setTab(id)}>
          {id === 'moves' ? 'Moves' : 'Stats'}
        </button>
      ))}
    </div>
  );
  const tabBody =
    tab === 'stats' ? (
      <GameStats
        review={review}
        shows={choice.shows}
        onMove={openMove}
        onCount={(grade, colour) => {
          setOnly({ grade, side: colour });
          setTab('moves');
        }}
      />
    ) : (
      <>
        <div className="rv-mhead">
          <h3>{`${whoseMoves(review, side)} ${String(listed.length)} ${kindWords(only?.grade ?? 'all', listed.length)}`}</h3>
          {only === null ? (
            sides
          ) : (
            <button type="button" className="rv-chip2" onClick={() => setOnly(null)}>
              Show all moves
            </button>
          )}
        </div>
        <MoveTiles moves={listed} pairs={side === 'both' && only === null} turn={turn?.ply ?? null} name={tilesName} onPress={openMove} />
        {review.analysed && (
          <div className="rv-under">
            <MoveBox
              review={review}
              move={pointedMove ?? (boxTurns ? turnMove : null)}
              turning={boxTurns && turn ? { wasLevel: turn.was_level, onShow: () => setPosition(turn.ply + 1) } : null}
              hint={only === null ? 'Point at a move to see it on the board.' : null}
            />
          </div>
        )}
      </>
    );
  // a move of one of the card's lines stands on the board instead of the game, with nothing laid over it
  const onBoard = aimed ?? step;
  const card = reviewCard({ review, move, shows: choice.shows, running, analysing, failure, busy, onAnalyse, trap, on: { lines, at: onBoard, pressed: step, onPoint: setAimed, onPress: setStep, onShow: setPicture, onExplore: exploreFrom }, tabs, tabBody });
  const lineOf = onBoard === null ? null : (lines[onBoard.of]?.steps ?? null);
  const pressed = onBoard === null || pointed !== null ? null : (lineOf?.[onBoard.i] ?? null);
  // what the sentence under the pointer means goes before everything (Step 10bq)
  const seen = picture === null || pointed !== null ? null : picture;
  const preview = seen !== null ? { fen: seen.fen, uci: seen.uci, label: 'What the sentence means' } : pressed !== null ? { fen: pressed.fen, uci: pressed.uci, label: `Position after ${pressed.san} of ${onBoard?.of === 'better' ? 'the better line' : 'the line'}` } : null;
  // the positions up to the one on the board, for the pieces taken so far (Step 10bq)
  const ahead = seen !== null ? [seen.fen] : pressed !== null && onBoard !== null ? [...(onBoard.of === 'trap' && trap !== null ? [trap.fen] : []), ...(lineOf ?? []).slice(0, onBoard.i + 1).map((s) => s.fen)] : null;
  // what follows the move starts from the position it led to; the other lines from the one before it
  const kept = ahead === null ? at : onBoard?.of === 'after' && seen === null ? position : position - 1;
  const taken = takenAlong([review.start_fen, ...review.moves.slice(0, kept).map((m) => m.fen_after), ...(ahead ?? [])]);
  const tell = (): { icon: IconName; text: ReactNode } | null => {
    if (saveFailure !== null) {
      return { icon: 'save', text: <span role="alert">{saveFailure}</span> };
    }
    if (saved !== null) {
      return { icon: 'save', text: `Saved to ${saved}` };
    }
    const tool = mapOn && controlOn ? lastTool : mapOn ? 'map' : controlOn ? 'control' : null;
    if (tool === 'map') {
      const words = hoverText(hovered);
      const idle =
        selected === null
          ? 'The dots show where your pieces can go. Click a piece to see how good each of its moves is.'
          : map.status === 'ready' || map.status === 'cached'
            ? 'Point at a coloured square to read what that move does.'
            : '';
      return {
        icon: 'map',
        text: (
          <>
            <span data-testid="map-hover" data-state={map.status}>
              {words || idle}
            </span>
            {map.status === 'loading' && (
              <span role="status" className="map-status" data-testid="map-spinner">
                {' '}
                <span className="spinner" aria-hidden="true" /> Scoring every move…
              </span>
            )}
            {map.status === 'error' && (
              <span role="alert" data-testid="map-error">
                {' '}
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
    if (tool === 'control') {
      const s = control.state;
      return {
        icon: 'control',
        text: (
          <>
            <span data-testid="control-hover" data-state={s.status}>
              {s.status === 'ready' ? controlText(s.view, hover) : s.status === 'error' ? s.error.message : 'Counting…'}
            </span>
            <span className="go1">Green: you cover it more. Yellow: equal. Red: they do. Deeper means by more. Counting misses pins, forks, discovered attacks and mates; the move map looks deeper.</span>
          </>
        ),
      };
    }
    return null;
  };
  const said = tell();

  // ---- the line of moves, the help buttons, the big button
  const lineMoves: LineMove[] = review.moves.map((m) => {
    const played = playedAt.has(m.ply + 1);
    return {
      san: m.san,
      title: m.drop_points === null ? undefined : `${m.drop_points.toFixed(1)} win-chance points lost`,
      label: `${moveName(m)}${m.grade ? `, ${GRADE_NAME[m.grade]}` : ''}${played ? ', a game was played from here' : ''}`,
      mark: (
        <>
          {played && (
            <span className="played-mark" data-testid="played-mark" data-tip="A game was played from here" aria-hidden="true">
              ▸
            </span>
          )}
          {m.grade && !['book', 'best', 'excellent', 'good'].includes(m.grade) && <GradeBadge grade={m.grade} className="g2" />}
        </>
      ),
    };
  });
  const toolItems = [
    { id: 'map', name: 'Move map', icon: 'map' as const, on: mapOn, onPress: toggleMap, title: 'Move map (M)' },
    { id: 'control', name: 'Control', icon: 'control' as const, on: controlOn, onPress: toggleControl, title: 'Square control (C)' },
    { id: 'explore', name: 'Explore', icon: 'explore' as const, pressable: false, onPress: exploreHere, title: 'Explore (E)' },
    { id: 'from', name: 'Play from here', icon: 'go' as const, pressable: false, onPress: playHere, title: 'Play from here (P)' },
  ];
  const nextGame = order?.next ?? null;
  const clockOf = (colour: 'white' | 'black') => {
    // what that side had left after its last move up to the one shown (Step 10ad)
    for (let i = at - 1; i >= 0; i--) {
      const m = review.moves[i];
      if (m && m.color === colour && m.clock_ms !== null) {
        return formatClock(m.clock_ms);
      }
    }
    return undefined;
  };
  const withClocks = review.moves.some((m) => m.clock_ms !== null);
  const who = (colour: 'white' | 'black') => {
    const mine = g.my_color === colour;
    const name = g.my_color === null || g.study ? g[colour] : mine ? 'You' : g[colour];
    const accuracy = review.analysed ? review.accuracy[colour] : null;
    const clock = withClocks ? clockOf(colour) : undefined;
    return (
      <Who
        colour={colour === 'white' ? 'w' : 'b'}
        name={name}
        testId={mine ? 'you' : 'opponent'}
        {...(clock === undefined ? {} : { clock })}
        clockOn={at > 0 && shownMove?.color === colour}
        extra={
          <>
            {accuracy !== null && (
              <span className="acc">
                <b>{Math.round(accuracy)}%</b> accuracy
              </span>
            )}
            <Captured side={colour === 'white' ? 'w' : 'b'} taken={taken} />
          </>
        }
      />
    );
  };

  const owner = review.analysed && g.my_color !== null && !g.study;
  return (
    <BoardFrame
      bar={review.analysed || running}
      top={who(orientation === 'white' ? 'black' : 'white')}
      bottom={who(orientation)}
      board={
        <>
          {(review.analysed || running) && <Bar point={barPoint} orientation={orientation} waiting={!review.analysed && running} />}
          <div className="bbd">
            <Board
              fen={preview?.fen ?? fen}
              orientation={orientation}
              label={preview ? preview.label : shownMove ? `Position after ${moveName(shownMove)}` : 'The starting position'}
              moveMarks={preview ? null : marks}
              lastMove={preview && preview.uci !== null ? squaresOf(preview.uci) : null}
              points={seen?.arrows}
              arrow={preview ? null : arrow}
              reach={preview || pointed !== null ? [] : reach}
              targets={preview || pointed !== null ? [] : boardTargets}
              selected={preview ? null : selected}
              control={preview || pointed !== null ? null : control.layer}
              onSquare={
                !preview && pointed === null && (mapOn || controlOn)
                  ? {
                      onClick: (square) => {
                        const movable = mapOn ? canMoveFrom(legal, square) : control.safety !== undefined && Object.keys(control.safety).some((uci) => uci.startsWith(square));
                        setPick(square === selected || !movable ? null : square);
                      },
                      onHover: setHover,
                    }
                  : undefined
              }
            />
          </div>
        </>
      }
      deck={
        <Deck label="The review">
          <h1 className="visually-hidden">
            {g.white} vs {g.black}
          </h1>
          <p className="visually-hidden">
            {describeSpeed(g) ?? 'No clock'} · {g.result} · {plural(Math.ceil(g.plies / 2), 'move', 'moves')}
            {review.analysed && (review.accuracy.white !== null || review.accuracy.black !== null) && ` · Accuracy ${review.accuracy.white === null ? '–' : String(Math.round(review.accuracy.white))} · ${review.accuracy.black === null ? '–' : String(Math.round(review.accuracy.black))}`}
          </p>
          <Say
            label="This move"
            inClass={move === null ? 'rv-card' : 'rv-card rv-near'}
            overlay={
              panel === 'all' ? (
                <AllMoves moves={lineMoves} at={position} onAt={setPosition} onClose={() => setPanel(null)} />
              ) : panel === 'numbers' && review.analysed ? (
                <Panel title="The game in numbers" tall onClose={() => setPanel(null)}>
                  <Summary review={review} />
                  <ReviewWhy review={review} />
                  <ReviewSummary review={review} />
                  <GradeLegend />
                  <p className="help">Tip: the left and right arrow keys step through the moves; the ] key jumps to {g.study || side === 'both' ? 'the next mistake' : side === g.my_color ? 'your next mistake' : 'their next mistake'} and [ to the one before.</p>
                </Panel>
              ) : panel === 'played' ? (
                <Panel title="Played from this game" onClose={() => setPanel(null)}>
                  <div className="played" id="panel-played">
                    <ul aria-label="Played from this game">
                      {review.played_from.map((p) => (
                        <li key={p.game_id}>
                          <Link to={`/games/${String(p.game_id)}`}>
                            {p.move_number === 0 ? 'The start' : `Move ${String(p.move_number)}`} · you were {p.side === 'black' ? 'Black' : 'White'} · {p.level_label} · {p.outcome} · {dayText(p.date)}
                          </Link>
                        </li>
                      ))}
                    </ul>
                  </div>
                </Panel>
              ) : undefined
            }
          >
            <div className="k-top" ref={top}>
              {position > 0 && (
                <button type="button" className="ic back2" aria-label="To the start" data-tip="To the start (Home)" onClick={() => setPosition(0)}>
                  <Icon name="left" />
                </button>
              )}
              {card.k}
              <span className="k-gap" />
              {card.end}
              <button ref={moreButton} type="button" className="ic" aria-label="More about this game" data-tip="More" aria-expanded={more} onClick={() => setMore(!more)}>
                <Icon name="more" />
              </button>
              <button type="button" className="ic" aria-label="How to read the card" data-tip="How to read the card" aria-haspopup="dialog" onClick={() => setHow(true)}>
                <Icon name="ask" />
              </button>
            </div>
            <h2 data-testid={card.hid}>{card.h}</h2>
            {card.body}
            {said && <Tell icon={said.icon}>{said.text}</Tell>}
            {overAt === position && review.final_note !== null && (
              <p role="status" className="over-note">
                {review.final_note}
              </p>
            )}
            {exploreFailure && (
              <p role="alert" className="alert">
                {exploreFailure}
              </p>
            )}
            {position === 0 && review.played_with !== null && (
              <p className="small" data-testid="played-with">
                Played at {review.played_with}.
              </p>
            )}
            {position === 0 && review.from !== null && (
              <p className="small" data-testid="played-from">
                Played from{' '}
                <Link to={`/games/${String(review.from.game_id)}?move=${String(review.from.ply)}`}>
                  {review.from.move_number === 0 ? 'the start' : `move ${String(review.from.move_number)}`} of {review.from.game}, {dayText(review.from.date)}
                </Link>
                .
              </p>
            )}
            {position === 0 && review.book_note && (
              <p className="small" data-testid="book-note">
                {review.book_note}
              </p>
            )}
            {showResumed && position > 0 && (
              <p className="small">
                Resumed at move {Math.ceil(position / 2)}.{' '}
                <button
                  type="button"
                  onClick={() => setPosition(0)}
                >
                  Start from the beginning
                </button>
              </p>
            )}
            {move !== null && review.analysed ? (
              <MoveRoom
                review={review}
                side={side}
                kind={walked}
                current={move.ply}
                name={tilesName}
                sides={sides}
                piece={card.piece}
                onKind={(k) => {
                  setOnly(null);
                  setKind(k);
                }}
                onPress={openMove}
              />
            ) : (
              <div className="room">
                <Art piece={card.piece} />
              </div>
            )}
          </Say>
          {review.analysed && (
            <EvalGraph
              points={review.graph}
              current={at}
              onSelect={setPosition}
              marks={graphMarks}
              flip={owner && g.my_color === 'black'}
              title={owner ? 'Your chance to win' : 'White’s chance to win'}
              labelAt={(n) => (n === 0 ? '' : moveLabel(n, review.moves[n - 1]?.san ?? ''))}
            />
          )}
          <MovesLine moves={lineMoves} at={position} onAt={setPosition} open={panel === 'all'} onOpen={(open) => setPanel(open ? 'all' : null)} />
          <Tools items={toolItems} />
          {review.analysed && (
            <Acts label="Mistakes" extra="rv-acts">
              {position > 0 && (
                <button
                  type="button"
                  className="act prev"
                  disabled={prevAt === undefined}
                  aria-label={`Previous ${kindWords(walked, 1)}`}
                  data-tip={prevAt === undefined ? undefined : `${moveLabel(prevAt, review.moves[prevAt - 1]?.san ?? '')} ([)`}
                  onClick={() => setPosition(prevAt ?? position)}
                >
                  <Icon name="left" />
                  <span className="rv-word">{`Previous ${kindWords(walked, 1)}`}</span>
                </button>
              )}
              {nextIndex >= 0 ? (
                <button type="button" className="act main rv-next" data-tip={`${moveLabel(mistakes[nextIndex] ?? 1, review.moves[(mistakes[nextIndex] ?? 1) - 1]?.san ?? '')} (])`} onClick={() => setPosition(mistakes[nextIndex] ?? position)}>
                  {nextWords(review, side, review.moves[(mistakes[nextIndex] ?? 1) - 1], walked)} <span>{`${String(nextIndex + 1)} of ${String(mistakes.length)}`}</span>
                  <Icon name="right" />
                </button>
              ) : (
                <>
                  <Act icon="undo" name="To the start" disabled={position === 0} onClick={() => setPosition(0)} />
                  {nextGame !== null && order && (
                    <Link className="act main" to={gameLink(nextGame)}>
                      Next game
                      <Icon name="right" />
                    </Link>
                  )}
                </>
              )}
            </Acts>
          )}
          <Pop open={more} anchor={moreButton} onClose={() => setMore(false)} label="More about this game" wide beside extra="cardmenu">
            <div className="acts1">
              <BackLink to={gamesLink} label={`Back to ${listName}`} about={order ? `Game ${String(order.position)} of ${String(order.total)} in your list` : `${g.white} vs ${g.black}`} />
              <Item
                icon="star"
                on={starred}
                name={starred ? 'Starred' : 'Star this game'}
                about={starred ? 'Press to take the star off' : 'Find it again under Starred, on Games'}
                onPress={star}
              />
              {review.analysed && (
                <Item
                  icon="table"
                  name="The game in numbers"
                  about="Accuracy, grades and time, yours and theirs"
                  onPress={() => {
                    setMore(false);
                    setPanel('numbers');
                  }}
                />
              )}
              {review.played_from.length > 0 && (
                <Item
                  icon="go"
                  name={`Played from this game (${String(review.played_from.length)})`}
                  about={plural(review.played_from.length, 'game', 'games')}
                  onPress={() => {
                    setMore(false);
                    setPanel('played');
                  }}
                />
              )}
              {similarWords(g) !== '' && (
                <Item
                  icon="find"
                  name="Find similar games"
                  about={similarWords(g)}
                  onPress={() => {
                    setSearchText(similarWords(g), { focus: true });
                    void navigate(g.study ? '/games?view=study' : '/games');
                  }}
                />
              )}
              <Item icon="save" name="Download PGN" onPress={download} />
              {order && (
                <>
                  <hr />
                  {order.previous !== null ? <BackLink icon="left" to={gameLink(order.previous)} label="Previous game" /> : <Item icon="left" name="Previous game" disabled onPress={() => undefined} />}
                  {order.next !== null ? <BackLink icon="right" to={gameLink(order.next)} label="Next game" /> : <Item icon="right" name="Next game" disabled onPress={() => undefined} />}
                </>
              )}
            </div>
            <CardMenu review={review} choice={choice} onChoose={(next) => { setOnly(null); setChoice(next); }} />
          </Pop>
          {how && <CardHelp onClose={() => setHow(false)} />}
        </Deck>
      }
    />
  );
}

/** One game, move by move, with your mistakes marked in plain words. */
export function Review() {
  const { id } = useParams();
  const gameId = Number(id);
  if (!Number.isInteger(gameId)) {
    return (
      <Empty title="No such game">
        <p>That address is not a game.</p>
        <Link className="button" to="/games">
          Back to your games
        </Link>
      </Empty>
    );
  }
  // keyed by the game, so going from one game to another starts again with fresh state
  return <ReviewOf key={gameId} gameId={gameId} />;
}

function ReviewOf({ gameId }: { gameId: number }) {
  const api = useApi();
  const [loaded, reload] = useLoad(() => api.reviewGame(gameId));
  // Today offers a game he has not looked at yet: opening its review notes it (an own game only)
  useEffect(() => {
    api.markReviewed(gameId).catch(() => undefined);
  }, [api, gameId]);
  // the review fetched after an analysis replaces the loaded one without a loading flash
  const [fresh, setFresh] = useState<GameReview | null>(null);
  const review = fresh ? ({ status: 'ready', data: fresh } as const) : loaded;
  // "Analyse this game" pressed here, or before he left this screen and came back
  const [run, setRun] = useState<AnalysisRun | undefined>(() => currentRun(api, gameId));
  const [progress, setProgress] = useState<AnalysisProgress | null>(() => run?.progress ?? null);
  const [failure, setFailure] = useState<ApiError | null>(null);
  // the engine is on another game, or on this one: not a fault of the app
  const [busy, setBusy] = useState<string | null>(null);
  const [queue, setQueue] = useState<QueueStatus | null>(null);

  // B-058: a game that is not analysed yet may be analysed by the background queue while it is
  // open. When the queue moves on from this game, fetch the review again; Reviewing stays mounted,
  // so the move being looked at is kept. While the queue is on it, the card shows how far (Step 10bp).
  const open = review.status === 'ready' && !review.data.analysed;
  useEffect(() => {
    if (!open) {
      return undefined;
    }
    let active = true;
    let stop: (() => void) | undefined;
    let sawThisGame = false;
    let heardEvent = false;
    const refetch = () =>
      api
        .reviewGame(gameId)
        .then((updated) => active && updated.analysed && setFresh(updated))
        .catch(() => undefined);
    const look = (status: QueueStatus) => {
      if (!active) {
        return;
      }
      setQueue(status);
      if (status.current_game === gameId) {
        sawThisGame = true;
      } else if (sawThisGame) {
        sawThisGame = false;
        setBusy(null);
        void refetch();
      }
    };
    api
      .watchQueue((status) => {
        heardEvent = true;
        look(status);
      })
      .then((unlisten) => {
        if (active) {
          stop = unlisten;
          // the queue may have finished this game between the first fetch and the subscription
          void refetch();
        } else {
          unlisten();
        }
        return api.queueStatus();
      })
      // the queue may have been on this game before the screen opened; an event is newer than this answer
      .then((now) => !heardEvent && look(now))
      .catch(() => undefined);
    return () => {
      active = false;
      stop?.();
    };
  }, [api, gameId, open]);

  useEffect(() => {
    if (!run) {
      return undefined;
    }
    let active = true;
    const hear = (p: AnalysisProgress) => setProgress(p);
    run.listeners.add(hear);
    run.review
      .then((updated) => active && setFresh(updated))
      .catch((thrown: unknown) => {
        if (!active) {
          return;
        }
        const { error } = toFailure(thrown);
        if (error.code === 'analysis_running') {
          setBusy(error.message);
        } else {
          setFailure(error);
        }
      })
      .finally(() => active && setRun(undefined));
    return () => {
      active = false;
      run.listeners.delete(hear);
    };
  }, [run]);

  function analyse() {
    setFailure(null);
    setBusy(null);
    setProgress(null);
    setRun(startRun(api, gameId));
  }

  // his own press first, then the background queue when it is on this very game
  const queued: AnalysisProgress | null = queue !== null && queue.game_total > 0 ? { kind: 'analysing', game_id: gameId, done: queue.game_done, total: queue.game_total } : null;
  const analysing = run ? progress : queue?.current_game === gameId ? queued : 'idle';

  if (review.status === 'loading') {
    return (
      <div className="page">
        <Loading what="the game" />
      </div>
    );
  }
  if (review.status === 'error') {
    return (
      <div className="page">
        <Problem error={review.error} onRetry={reload} />
        <p>
          <Link to="/games">Back to your games</Link>
        </p>
      </div>
    );
  }
  return <Reviewing review={review.data} onAnalyse={analyse} analysing={analysing} failure={failure} busy={busy} />;
}
