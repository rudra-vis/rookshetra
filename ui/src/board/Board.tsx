import { useEffect, useRef } from 'react';
import type { LegalMove, ReviewGrade } from '../api/client';
import { GradeMark } from '../screens/GradeMark';
import { type BoardHandle, type BoardInput, createBoard, type ControlLayer, type ReachDot, type Side, type SquareEvents } from './chessboard';
import { squareBox } from './marks';
import './board.css';

interface BoardProps {
  fen: string;
  orientation: Side;
  /** What a screen reader hears instead of the picture. */
  label: string;
  /** With `side` and `onMove`, the board takes moves from these squares to those. */
  legal?: LegalMove[];
  side?: Side;
  onMove?: BoardInput['onMove'] | undefined;
  /** The square to frame (the hint). */
  hint?: string | null;
  /** The move being shown: its squares are tinted in the grade's colour and the grade's mark sits on `to`. */
  moveMarks?: { from: string; to: string; grade: ReviewGrade } | null;
  /** The last move of a live game: its squares tinted (Step 10ag). */
  lastMove?: { from: string; to: string } | null;
  /** The square of a king in check (Step 10bs). */
  check?: string | null;
  /** Dots on a clicked piece's legal squares (the Show legal moves setting). */
  showDots?: boolean;
  /** Squares the book moves go to (Step 10ae): lavender dots. */
  book?: string[];
  /** The Square control layer (Step 10ah). */
  control?: ControlLayer | null;
  /** With the layer on, whether each move leaves the piece safe: the dots of a picked piece show it. */
  safety?: Record<string, boolean> | undefined;
  /** The opponent's threat (Step 10af), drawn beside the other arrow. */
  threat?: { from: string; to: string } | null;
  /** The arrows of the sentence being pointed at on the card (Step 10bq); the caller keeps the array the same. */
  points?: { from: string; to: string }[] | undefined;
  /** A number that changes when the board must be told `fen` again (a move was taken back). */
  revision?: number;
  /** An arrow for the engine's better move. */
  arrow?: { from: string; to: string } | null;
  /** The engine's last move in a live game: a thin honey arrow, drawn beside the other (Step 10ax). */
  lastArrow?: { from: string; to: string } | null;
  /** The move map (Step 10d): a dot on every square the side to move can reach, a ring on a capture. */
  reach?: ReachDot[];
  /** The move map: squares filled in the grade a move there would get, each with its mark. */
  targets?: { square: string; grade: ReviewGrade }[];
  /** The move map: the piece that was clicked. */
  selected?: string | null;
  /** Clicks and hovers on squares; only the move map uses them. */
  onSquare?: SquareEvents | undefined;
  /** Told the square of a piece picked up to move, and `null` when it is let go (Step 10ak). */
  onPick?: ((square: string | null) => void) | undefined;
  /** Told the square of a piece that has no legal move when he tries to move it (Step 10bs). */
  onStuck?: ((square: string) => void) | undefined;
}

/** A chessboard. It draws `fen`; it never decides what is legal. */
const NONE: never[] = [];

export function Board({
  fen,
  orientation,
  label,
  legal,
  side,
  onMove,
  hint = null,
  moveMarks = null,
  lastMove = null,
  check = null,
  showDots = true,
  arrow = null,
  lastArrow = null,
  threat = null,
  points = NONE,
  control = null,
  book = NONE,
  safety,
  revision = 0,
  reach = NONE,
  targets = NONE,
  selected = null,
  onSquare,
  onPick,
  onStuck,
}: BoardProps) {
  const host = useRef<HTMLDivElement>(null);
  const handle = useRef<BoardHandle | null>(null);
  const first = useRef({ fen, orientation });

  useEffect(() => {
    const element = host.current;
    if (!element) {
      return undefined;
    }
    const board = createBoard(element, first.current.fen, first.current.orientation);
    handle.current = board;
    return () => {
      board.destroy();
      handle.current = null;
    };
  }, []);
  // the library draws an <svg>; it gets the description so screen readers have something to say
  useEffect(() => {
    const svg = host.current?.querySelector('svg');
    svg?.setAttribute('role', 'img');
    svg?.setAttribute('aria-label', label);
  }, [label, fen, orientation]);
  useEffect(() => handle.current?.setPosition(fen), [fen, revision]);
  useEffect(() => handle.current?.setOrientation(orientation), [orientation]);
  useEffect(() => handle.current?.setHint(hint), [hint, fen]);
  const markFrom = moveMarks?.from ?? null;
  const markTo = moveMarks?.to ?? null;
  const markGrade = moveMarks?.grade ?? null;
  useEffect(() => {
    handle.current?.setMoveMarks(markFrom !== null && markTo !== null && markGrade !== null ? { from: markFrom, to: markTo, grade: markGrade } : null);
  }, [markFrom, markTo, markGrade, fen]);
  const lastFrom = lastMove?.from ?? null;
  const lastTo = lastMove?.to ?? null;
  useEffect(() => {
    handle.current?.setLastMove(lastFrom !== null && lastTo !== null ? { from: lastFrom, to: lastTo } : null);
  }, [lastFrom, lastTo, fen]);
  const arrowFrom = arrow?.from ?? null;
  const arrowTo = arrow?.to ?? null;
  useEffect(() => {
    handle.current?.setArrow(arrowFrom !== null && arrowTo !== null ? { from: arrowFrom, to: arrowTo } : null);
  }, [arrowFrom, arrowTo, fen]);
  const lastArrowFrom = lastArrow?.from ?? null;
  const lastArrowTo = lastArrow?.to ?? null;
  useEffect(() => {
    handle.current?.setLastArrow(lastArrowFrom !== null && lastArrowTo !== null ? { from: lastArrowFrom, to: lastArrowTo } : null);
  }, [lastArrowFrom, lastArrowTo, fen]);
  const threatFrom = threat?.from ?? null;
  const threatTo = threat?.to ?? null;
  useEffect(() => {
    handle.current?.setThreat(threatFrom !== null && threatTo !== null ? { from: threatFrom, to: threatTo } : null);
  }, [threatFrom, threatTo, fen]);
  useEffect(() => handle.current?.setPoints(points), [points, fen]);
  useEffect(() => handle.current?.setBook(book), [book, fen]);
  // the caller keeps `control` the same object until it changes, so this redraws only then
  useEffect(() => handle.current?.setCheck(check), [check, fen]);
  useEffect(() => handle.current?.setControl(control), [control, fen]);
  useEffect(() => handle.current?.setReach(reach), [reach, fen]);
  // the caller keeps `reach` and `targets` the same array until they change, so these redraw only then
  useEffect(() => handle.current?.setTargets(targets), [targets, fen]);
  useEffect(() => handle.current?.setSelected(selected), [selected, fen]);
  // like `onMove`: the latest handlers are read through a ref, so the listeners are set up once
  const squares = useRef(onSquare);
  useEffect(() => {
    squares.current = onSquare;
  });
  const listening = onSquare !== undefined;
  useEffect(() => {
    handle.current?.setSquareEvents(
      listening ? { onClick: (sq) => squares.current?.onClick(sq), onHover: (sq) => squares.current?.onHover(sq) } : null,
    );
  }, [listening]);
  // the latest handler is read through a ref, so a new function on every render does not
  // switch the board's move input off and on again (which could drop a piece being dragged)
  const latest = useRef(onMove);
  const picking = useRef(onPick);
  const trying = useRef(onStuck);
  useEffect(() => {
    latest.current = onMove;
    picking.current = onPick;
    trying.current = onStuck;
  });
  const taking = onMove !== undefined;
  useEffect(() => {
    if (legal && side && taking) {
      handle.current?.setInput({ side, legal, showDots, safety, onMove: (uci) => latest.current?.(uci) ?? false, onPick: (square) => picking.current?.(square), onStuck: (square) => trying.current?.(square) });
    } else {
      handle.current?.setInput(null);
    }
  }, [legal, side, taking, showDots, safety]);

  const box = moveMarks ? squareBox(moveMarks.to, orientation) : null;
  return (
    // with Square control on the board turns plain (light and dark grey squares) under its tints (Step 10ak)
    <div className={control ? 'board-wrap control-on' : 'board-wrap'} data-testid="board-wrap">
      <div className="board" ref={host} />
      {moveMarks && box && (
        <span className="board-mark" data-testid="board-mark" data-square={moveMarks.to} data-grade={moveMarks.grade} style={{ left: `${box.left + 12.5}%`, top: `${box.top}%` }}>
          <GradeMark grade={moveMarks.grade} />
        </span>
      )}
      {targets.map((t) => {
        const at = squareBox(t.square, orientation);
        return at ? (
          <span
            key={t.square}
            className="board-mark board-target-mark"
            data-testid="target-mark"
            data-square={t.square}
            data-grade={t.grade}
            style={{ left: `${at.left + 12.5}%`, top: `${at.top}%` }}
          >
            <GradeMark grade={t.grade} />
          </span>
        ) : null;
      })}
    </div>
  );
}
