// A stand-in for `createBoard` used by the unit tests (jsdom cannot draw cm-chessboard's SVG sprite).
// It records what the screens asked the board to do, and lets a test "drag" a piece.
import type { BoardHandle, BoardInput, ControlLayer, MoveMarks, ReachDot, Side, SquareEvents } from './chessboard';

export interface FakeBoard {
  fen: string;
  orientation: Side;
  hint: string | null;
  /** The from/to tint now on the board. */
  marks: MoveMarks | null;
  /** The last move tinted on the board (Step 10ag). */
  lastMove: { from: string; to: string } | null;
  /** The king in check, its square red (Step 10bs). */
  check: string | null;
  /** The book dots now on the board (Step 10ae). */
  book: string[];
  /** The Square control layer now on the board (Step 10ah). */
  control: ControlLayer | null;
  /** The threat arrow now on the board (Step 10af). */
  threat: { from: string; to: string } | null;
  /** The arrows of the sentence being pointed at (Step 10bq). */
  points: { from: string; to: string }[];
  /** How many times the screen told the board its position. */
  positions: number;
  /** The arrow now on the board. */
  arrow: { from: string; to: string } | null;
  /** The engine's last move, drawn as its own thin arrow (Step 10ax). */
  lastArrow: { from: string; to: string } | null;
  /** The dots and rings now on the board (Step 10d). */
  reach: ReachDot[];
  /** The squares now filled in a grade colour. */
  targets: { square: string; grade: string }[];
  /** The framed piece. */
  selected: string | null;
  /** What the board reports; a test calls these to "click" and "hover". */
  events: SquareEvents | null;
  input: BoardInput | null;
  destroyed: boolean;
  /** How many times the screen switched the move input on or off. */
  inputCalls: number;
}

/** Every board created so far, oldest first. */
export const boards: FakeBoard[] = [];

export function lastBoard(): FakeBoard {
  const board = boards[boards.length - 1];
  if (!board) {
    throw new Error('no board was created');
  }
  return board;
}

export function fakeCreateBoard(element: HTMLElement, fen: string, side: Side): BoardHandle {
  const board: FakeBoard = { fen, orientation: side, hint: null, marks: null, lastMove: null, check: null, arrow: null, lastArrow: null, threat: null, points: [], control: null, book: [], positions: 0, reach: [], targets: [], selected: null, events: null, input: null, destroyed: false, inputCalls: 0 };
  boards.push(board);
  element.appendChild(document.createElementNS('http://www.w3.org/2000/svg', 'svg'));
  return {
    setPosition(next) {
      board.fen = next;
      board.positions += 1;
    },
    setOrientation(next) {
      board.orientation = next;
    },
    setHint(square) {
      board.hint = square;
    },
    setMoveMarks(marks) {
      board.marks = marks;
    },
    setLastMove(move) {
      board.lastMove = move;
    },
    setCheck(square) {
      board.check = square;
    },
    setBook(squares) {
      board.book = squares;
    },
    setControl(layer) {
      board.control = layer;
    },
    setPoints(arrows) {
      board.points = arrows;
    },
    setThreat(arrow) {
      board.threat = arrow;
    },
    setArrow(arrow) {
      board.arrow = arrow;
    },
    setLastArrow(arrow) {
      board.lastArrow = arrow;
    },
    setReach(dots) {
      board.reach = dots;
    },
    setTargets(targets) {
      board.targets = targets;
    },
    setSelected(square) {
      board.selected = square;
    },
    setSquareEvents(events) {
      board.events = events;
    },
    setInput(input) {
      board.input = input;
      board.inputCalls += 1;
    },
    destroy() {
      board.destroyed = true;
    },
  };
}
