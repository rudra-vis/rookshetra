import { type ReactNode, useLayoutEffect, useMemo, useReducer, useState } from 'react';
import { useSearchParams } from 'react-router';
import { useApi } from '../api/context';
import type { BoardPicture, EvalPoint, ExploreStep, MapMoveView } from '../api/client';
import { Board } from '../board/Board';
import { squaresOf } from '../board/marks';
import { takenAlong } from '../look/captured';
import { Captured } from '../look/Captured';
import { Act, Acts, BoardFrame, Deck, Say, Tell, Tools } from '../look/Deck';
import { Icon, type IconName } from '../look/icons';
import { MovesLine } from '../look/MovesLine';
import { Shows } from '../look/Shows';
import { Art } from '../look/Sprite';
import { Tour, type TourStep } from '../look/Tour';
import { GRADE_NAME, isMistake } from './grades';
import { Bar, GradeBadge, GradeKey } from './PlayBoard';
import { pieceOfSan } from './ReviewCard';
import { canMoveFrom, mapTargets, reachDots, useLegal } from './MoveMapLayer';
import { Loading, Problem } from './Feedback';
import { useLoad } from './useLoad';
import { useMoveMap } from './useMoveMap';
import { useShowLegal } from './useShowLegal';
import { controlText, useSquareControl } from './squareControl';

/** The side to move in a FEN (its second field). */
function mover(fen: string): 'white' | 'black' {
  return fen.split(' ')[1] === 'b' ? 'black' : 'white';
}

/** "22. Nf4" or "22... Nf4": the number and the dots come from the position before the move. */
export function moveLabel(before: string, san: string): string {
  const number = Number(before.split(' ')[5]);
  const prefix = Number.isInteger(number) && number > 0 ? `${String(number)}${mover(before) === 'white' ? '.' : '...'} ` : '';
  return `${prefix}${san}`;
}

/**
 * The score the bar prints for White's win chance: the pawn score that gives that chance on
 * Lichess's curve (the one the backend uses the other way round), one decimal, at most 10.0; a
 * chance of 0 or 100 is a mate (the grades count a mate as 0 or 100), whose distance the map does not carry.
 */
export function scoreFromChance(white: number): string {
  if (white >= 99.99) {
    return 'M';
  }
  if (white <= 0.01) {
    return '-M';
  }
  const x = (white - 50) / 50;
  const pawns = Math.max(-10, Math.min(10, Math.log((1 + x) / (1 - x)) / 0.003_682_08 / 100));
  return `${pawns < 0 ? '-' : '+'}${Math.abs(pawns).toFixed(1)}`;
}

/** The bar's point for a win chance of the side to move in `before`: the share is White's, as the bar wants. */
export function barPoint(before: string, moverChance: number, depth: number): EvalPoint {
  const white = mover(before) === 'white' ? moverChance : 100 - moverChance;
  return { ply: 0, white_chance: white, score: scoreFromChance(white), hover: `White's chance to win: ${String(Math.round(white))}% (engine depth ${String(depth)})` };
}

type Which = 'engine' | 'yours';

interface Walk {
  /** The list being walked. */
  which: Which;
  /** Your moves from the start: a prefix of the engine line, or of your own earlier moves, then your new ones. */
  yours: ExploreStep[];
  /** 0 is the start; n is the position after the n-th move of the list. */
  index: number;
}

type Action =
  | { kind: 'go'; index: number; length: number }
  | { kind: 'pick'; which: Which; index: number }
  | { kind: 'play'; step: ExploreStep; base: ExploreStep[] }
  | { kind: 'reset' };

function walk(state: Walk, action: Action): Walk {
  switch (action.kind) {
    case 'go':
      return { ...state, index: Math.min(Math.max(action.index, 0), action.length) };
    case 'pick':
      return { ...state, which: action.which, index: action.index };
    case 'play': {
      // a move dragged from step n of either list makes (or cuts and extends) Yours
      const yours = [...action.base, action.step];
      return { which: 'yours', yours, index: yours.length };
    }
    case 'reset':
      return { which: 'engine', yours: [], index: 0 };
  }
}

interface Start {
  fen: string;
  side: 'white' | 'black';
  title: string;
  line: string[];
  played: string | null;
  /** The moves that led to `fen`; from `fen` itself when the window was opened without them. */
  history: { start: string; moves: string[] };
}

const NO_MARKS: never[] = [];

function ExploreOf({ start }: { start: Start }) {
  const api = useApi();
  // the engine line and the game's move, played out once; a bad position or move ends here
  const [loaded, reload] = useLoad(async () => {
    const [engine, played, past] = await Promise.all([
      api.exploreSteps(start.fen, start.line),
      start.played === null ? Promise.resolve<ExploreStep[]>([]) : api.exploreSteps(start.fen, [start.played]),
      // the positions before this one, for the pieces taken by then (Step 10bq); without them the board itself says
      start.history.moves.length === 0 ? Promise.resolve<ExploreStep[]>([]) : api.exploreSteps(start.history.start, start.history.moves).catch((): ExploreStep[] => []),
    ]);
    return { engine, played: played[0] ?? null, past: past.map((s) => s.fen) };
  });
  if (loaded.status === 'loading') {
    return <Loading what="the position" />;
  }
  if (loaded.status === 'error') {
    return <Problem error={loaded.error} onRetry={reload} />;
  }
  return <Exploring start={start} engine={loaded.data.engine} played={loaded.data.played} past={loaded.data.past} />;
}

function Exploring({ start, engine, played, past }: { start: Start; engine: ExploreStep[]; played: ExploreStep | null; past: string[] }) {
  const api = useApi();
  const showDots = useShowLegal(api);
  const [state, dispatch] = useReducer(walk, { which: 'engine', yours: [], index: 0 });
  const [mapOn, setMapOn] = useState(false);
  const [controlOn, setControlOn] = useState(false);
  // both helps can be on; the card answers for the one pressed last
  const [lastTool, setLastTool] = useState<'map' | 'control'>('map');
  const [pick, setPick] = useState<string | null>(null);
  const [hover, setHover] = useState<string | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  // what the sentence being pointed at means, on the board (Step 10bq)
  const [picture, setPicture] = useState<BoardPicture | null>(null);

  const steps = state.which === 'engine' ? engine : state.yours;
  const index = Math.min(state.index, steps.length);
  const here = index === 0 ? start.fen : (steps[index - 1]?.fen ?? start.fen);
  const before = index <= 1 ? start.fen : (steps[index - 2]?.fen ?? start.fen);
  const last = index === 0 ? null : (steps[index - 1] ?? null);

  // the clicked piece belongs to one position: any step forgets it
  const [shown, setShown] = useState(here);
  if (shown !== here) {
    setShown(here);
    setPick(null);
    setHover(null);
    setPicture(null);
  }

  // The map of the position before the last move grades that move, and its win chance feeds the bar.
  // At the start it is the map of the start position itself. One search at a time per window: the
  // map of the position on the board (M) waits until this one has answered.
  // every position of the window is reached by the game's moves, then the steps taken here
  const historyAt = (n: number) => ({ start: start.history.start, moves: [...start.history.moves, ...steps.slice(0, n).map((s) => s.uci)] });
  const [scoring, retryScoring] = useMoveMap(api, before, undefined, true, historyAt(Math.max(index - 1, 0)));
  const scored = scoring.status === 'ready' || scoring.status === 'cached' ? scoring.view : null;
  const settled = scored !== null || scoring.status === 'error';
  const [overlay] = useMoveMap(api, here, undefined, mapOn && settled, historyAt(index));
  const legal = useLegal(api, here, true);
  const control = useSquareControl(api, here, start.side, controlOn);
  const entry: MapMoveView | null = last === null ? null : (scored?.moves.find((m) => m.uci === last.uci) ?? null);
  const point = useMemo(() => {
    if (scored === null) {
      return null;
    }
    const chance = last === null ? scored.moves[0]?.chance_before : entry?.chance_after;
    return chance === undefined ? null : barPoint(before, chance, scored.depth);
  }, [scored, last, entry, before]);

  const targets = useMemo(() => (pick === null || !mapOn ? [] : mapTargets(legal, pick, overlay, null)), [legal, pick, overlay, mapOn]);
  const boardTargets = useMemo(() => targets.map((t) => ({ square: t.square, grade: t.grade })), [targets]);
  const reach = useMemo(() => {
    if (!mapOn) {
      return [];
    }
    const coloured = new Set(targets.map((t) => t.square));
    return reachDots(legal, pick).filter((d) => !coloured.has(d.square));
  }, [mapOn, legal, pick, targets]);
  const hovered = targets.find((t) => t.square === hover);

  function play(uci: string): Promise<boolean> {
    setProblem(null);
    return api.exploreSteps(here, [uci]).then(
      ([step]) => {
        if (!step) {
          return false;
        }
        dispatch({ kind: 'play', step, base: steps.slice(0, index) });
        setPick(null);
        return true;
      },
      (thrown: unknown) => {
        setProblem(thrown instanceof Error ? thrown.message : 'That move could not be played.');
        return false;
      },
    );
  }

  const length = steps.length;
  // a layout effect: the keys work from the moment the screen is drawn, not a moment after (B-295)
  useLayoutEffect(() => {
    function onKey(e: KeyboardEvent) {
      if (e.target instanceof HTMLElement && ['INPUT', 'TEXTAREA', 'SELECT'].includes(e.target.tagName)) {
        return;
      }
      if (e.altKey || e.ctrlKey || e.metaKey) {
        return;
      }
      if (e.key === 'ArrowRight') {
        dispatch({ kind: 'go', index: index + 1, length });
      } else if (e.key === 'ArrowLeft') {
        dispatch({ kind: 'go', index: index - 1, length });
      } else if (e.key === 'Home') {
        dispatch({ kind: 'go', index: 0, length });
      } else if (e.key === 'End') {
        dispatch({ kind: 'go', index: length, length });
      } else if (e.key === 'm' || e.key === 'M') {
        setMapOn((on) => !on);
        setLastTool('map');
      } else if (e.key === 'c' || e.key === 'C') {
        setControlOn((on) => !on);
        setLastTool('control');
      } else {
        return;
      }
      e.preventDefault();
    }
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [index, length]);

  const orientation = start.side;
  const taken = useMemo(() => takenAlong([start.history.start, ...past, start.fen, ...steps.slice(0, picture === null ? index : Math.max(0, index - 1)).map((s) => s.fen), ...(picture === null ? [] : [picture.fen])]), [start, past, steps, index, picture]);
  const toMove = mover(here);
  const marks = last && entry ? { ...squaresOf(last.uci), grade: entry.grade } : null;
  const [how, setHow] = useState(false);
  // the move on the card is the game's own when Yours is exactly that one move
  const gameMove = state.which === 'yours' && played !== null && state.yours.length === 1 && state.yours[0]?.uci === played.uci;
  const firstNumber = Number(start.fen.split(' ')[5]);
  const from = { number: Number.isInteger(firstNumber) && firstNumber > 0 ? firstNumber : 1, black: mover(start.fen) === 'black' };
  const lineMoves = steps.map((s, i) => ({ san: s.san, label: moveLabel(i === 0 ? start.fen : (steps[i - 1]?.fen ?? start.fen), s.san) }));

  // a line that ends in checkmate counts down to it; the move that lets the mate in keeps its own words (Step 10br)
  const left = steps.length - index;
  const mateIn = state.which === 'engine' && left > 0 && steps.at(-1)?.san.endsWith('#') === true && entry !== null && !isMistake(entry.grade) ? Math.ceil(left / 2) : null;

  /** The card: the move on the board with its grade and the app's words, or what to do before a move. */
  function card(): { k: ReactNode; h: string; body: ReactNode; piece: string } {
    if (last === null) {
      return {
        k: <span>The position before the move</span>,
        h: `${toMove === 'white' ? 'White' : 'Black'} to move`,
        body: <p>Step through the engine’s line with the arrow keys, or {mapOn ? 'click a piece and then a square' : 'drag a piece'} to try your own move.</p>,
        piece: `${toMove === 'white' ? 'w' : 'b'}k`,
      };
    }
    const name = moveLabel(before, last.san);
    const note = gameMove ? <span className="by">the game move</span> : state.which === 'yours' ? <span className="by">your line</span> : null;
    const k = (
      <>
        {entry && <GradeBadge grade={entry.grade} />}
        <b>{name}</b>
        {note}
      </>
    );
    const piece = `${toMove === 'white' ? 'b' : 'w'}${pieceOfSan(last.san)}`;
    if (entry) {
      return {
        k,
        h: GRADE_NAME[entry.grade],
        body: (
          <>
            {mateIn === null ? <p className="card-situation">{entry.words}</p> : <p className="card-situation mate-in">{`${String(mateIn)} more ${mateIn === 1 ? 'move' : 'moves'} to checkmate`}</p>}
            {entry.said.length > 0 && (
              <p className="card-did said">
                {entry.said.map((s, i) => (
                  <span key={s.text}>
                    {i > 0 && ' '}
                    <Shows picture={s.show} onShow={setPicture}>
                      {s.text}
                    </Shows>
                  </span>
                ))}
              </p>
            )}
          </>
        ),
        piece,
      };
    }
    if (scoring.status === 'error') {
      return {
        k,
        h: name,
        body: (
          <>
            <p role="alert">{scoring.error.message}</p>
            <div className="row">
              <button type="button" className="btn" onClick={retryScoring}>
                Try again
              </button>
            </div>
          </>
        ),
        piece,
      };
    }
    return {
      k,
      h: scored === null ? 'Scoring the move…' : name,
      body: (
        <>
          <p role="status">{scored === null ? `${name}: scoring the move…` : `${name}: no grade for this move.`}</p>
        </>
      ),
      piece,
    };
  }

  /** What a help button answers, on the card. */
  function tell(): { icon: IconName; text: ReactNode } | null {
    if (mapOn && (lastTool === 'map' || !controlOn)) {
      return {
        icon: 'map',
        text: (
          <span data-testid="map-hover" data-state={overlay.status}>
            {hovered
              ? `${hovered.move.san}: ${GRADE_NAME[hovered.grade]}. ${hovered.move.words}${hovered.move.fact ? ` ${hovered.move.fact}` : ''}`
              : overlay.status === 'ready' || overlay.status === 'cached'
                ? pick === null
                  ? 'Click a piece to see how good each of its moves is, then click a square to play it.'
                  : 'Point at a coloured square to read what that move does.'
                : overlay.status === 'error'
                  ? overlay.error.message
                  : 'Scoring every move…'}
          </span>
        ),
      };
    }
    if (controlOn) {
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
  }

  const view = card();
  const said = tell();
  const steps_: TourStep[] = [
    { h: 'The card', p: 'What the move on the board is worth, and what it does. Point at an underlined sentence to see it on the board.', pic: <GradeKey />, at: '.say h2' },
    { h: 'Two lines', p: 'The engine’s line, and your own once you try a move. Step through either with the arrows, or with Home and End.', pic: <Icon name="up" className="i big" />, at: '.xsw' },
    { h: 'Move map', k: 'M', p: 'Press a piece: every square it can go to gets the colour of how good that move is. Press one to play it.', pic: <Icon name="map" className="i big" />, at: '.tset .tool' },
    { h: 'Square control', k: 'C', p: 'Green squares are covered more by you, red ones more by them.', pic: <Icon name="control" className="i big" /> },
  ];

  return (
    <div data-testid="explore" className="explore-window">
      <BoardFrame
        top={
          <div className="who xtitle">
            <h1>{start.title}</h1>
            <Captured side={orientation === 'white' ? 'b' : 'w'} taken={taken} />
          </div>
        }
        board={
          <>
            <Bar point={point} orientation={orientation} waiting={scoring.status === 'waiting' || scoring.status === 'loading'} />
            <div className="bbd">
              <Board
                fen={picture?.fen ?? here}
                orientation={orientation}
                label={picture !== null ? 'What the sentence means' : last ? `Position after ${moveLabel(before, last.san)}` : 'The position before the move'}
                moveMarks={picture === null ? marks : null}
                lastMove={picture !== null && picture.uci !== null ? squaresOf(picture.uci) : null}
                points={picture?.arrows}
                legal={legal}
                side={toMove}
                showDots={showDots}
                onMove={mapOn || picture !== null ? undefined : play}
                reach={picture === null ? reach : NO_MARKS}
                targets={picture === null ? boardTargets : NO_MARKS}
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
                          if (pick !== null && target) {
                            void play(target.move.uci);
                          } else {
                            setPick(square === pick || !canMoveFrom(legal, square) ? null : square);
                          }
                        },
                        onHover: setHover,
                      }
                    : undefined
                }
              />
            </div>
          </>
        }
        bottom={
          <div className="who strip-only">
            <Captured side={orientation === 'white' ? 'w' : 'b'} taken={taken} />
          </div>
        }
        deck={
          <Deck label="Explore">
            <Say label="This move">
              <div className="k-top">
                {view.k}
                <span className="k-gap" />
                <button type="button" className="ic" aria-label="How this works" data-tip="How this works" aria-expanded={how} onClick={() => setHow(!how)}>
                  <Icon name="ask" />
                </button>
              </div>
              <h2>{view.h}</h2>
              {view.body}
              {problem && (
                <p role="alert" className="alert">
                  {problem}
                </p>
              )}
              {said && <Tell icon={said.icon}>{said.text}</Tell>}
              <div className="room">
                <Art piece={view.piece} />
              </div>
            </Say>
            <div className="xsw">
              <div className="pair" role="group" aria-label="Which line">
                <button type="button" aria-pressed={state.which === 'engine'} onClick={() => dispatch({ kind: 'pick', which: 'engine', index })}>
                  Engine line
                </button>
                <button type="button" aria-pressed={state.which === 'yours'} onClick={() => dispatch({ kind: 'pick', which: 'yours', index })}>
                  Yours
                </button>
              </div>
            </div>
            <MovesLine
              moves={lineMoves}
              at={index}
              onAt={(n) => dispatch({ kind: 'go', index: n, length })}
              list={false}
              from={from}
              empty={state.which === 'engine' ? 'The engine had nothing better here.' : 'Drag a piece to start your own line.'}
            />
            <Tools
              items={[
                { id: 'map', name: 'Move map', icon: 'map', on: mapOn, onPress: () => {
                    setMapOn(!mapOn);
                    setLastTool('map');
                  }, title: 'Move map (M)' },
                { id: 'control', name: 'Square control', icon: 'control', on: controlOn, onPress: () => {
                    setControlOn(!controlOn);
                    setLastTool('control');
                  }, title: 'Square control (C)' },
              ]}
            />
            <Acts label="The line">
              <Act icon="undo" name="Reset to line" onClick={() => dispatch({ kind: 'reset' })} />
              {played && <Act icon="go" name={`Play the game move (${moveLabel(start.fen, played.san)})`} onClick={() => dispatch({ kind: 'play', step: played, base: [] })} />}
            </Acts>
            {how && <Tour steps={steps_} onClose={() => setHow(false)} />}
          </Deck>
        }
      />
    </div>
  );
}

/** The Explore window (Step 10j): a position, the engine's line from it and your own moves. Nothing here is saved. */
export function Explore() {
  const [params] = useSearchParams();
  const fen = params.get('fen');
  if (fen === null || fen === '') {
    return <Problem error={{ code: 'no_position', message: 'This window has no position to show. Open it from a game with the Explore button.' }} />;
  }
  const side = params.get('side') === 'black' ? 'black' : 'white';
  const line = (params.get('line') ?? '').split(',').filter((m) => m !== '');
  const played = params.get('played');
  const from = params.get('start');
  const moves = (params.get('moves') ?? '').split(',').filter((m) => m !== '');
  const history = from === null || from === '' ? { start: fen, moves: [] } : { start: from, moves };
  const start: Start = { fen, side, title: params.get('title') ?? 'Explore', line, played: played === '' ? null : played, history };
  // a new address is a new exploration: nothing of the old one carries over
  return <ExploreOf key={`${fen}|${side}|${line.join(',')}|${played ?? ''}|${history.moves.join(',')}`} start={start} />;
}
