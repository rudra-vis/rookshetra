// The only file that imports cm-chessboard (MIT). It hides the library behind a small handle, so
// the board can be swapped and unit tests can replace it. The board draws and takes input; which
// moves are legal always comes from the backend (`legalMoves`): no chess rules live here.
import { Chessboard, COLOR, INPUT_EVENT_TYPE } from 'cm-chessboard';
import { ARROW_TYPE, Arrows } from 'cm-chessboard/src/extensions/arrows/Arrows.js';
import { MARKER_TYPE, Markers } from 'cm-chessboard/src/extensions/markers/Markers.js';
import { PROMOTION_DIALOG_RESULT_TYPE, PromotionDialog } from 'cm-chessboard/src/extensions/promotion-dialog/PromotionDialog.js';
import type { LegalMove } from '../api/client';
import { reachDots as dotsOf, squareAt } from './marks';

export type Side = 'white' | 'black';

export interface BoardHandle {
  setPosition(fen: string): void;
  setOrientation(side: Side): void;
  /** Frames one square (the hint), or none. */
  setHint(square: string | null): void;
  /** Tints the from-square and to-square of the move being shown in the colour of its grade, or clears them. */
  setMoveMarks(marks: MoveMarks | null): void;
  /** Tints the from-square and to-square of the last move in a neutral colour, or clears it (Step 10ag). */
  setLastMove(move: { from: string; to: string } | null): void;
  /** The square of a king in check, filled in red (Step 10bs); `null` when it is in none. */
  setCheck(square: string | null): void;
  /** Draws one arrow (the engine's better move), or none. */
  setArrow(arrow: { from: string; to: string } | null): void;
  /** Draws the engine's last move as a thin honey arrow beside the other arrows, or none (Step 10ax). */
  setLastArrow(arrow: { from: string; to: string } | null): void;
  /** Draws the arrows of the sentence being pointed at (Step 10bq). */
  setPoints(arrows: { from: string; to: string }[]): void;
  /** Draws the threat arrow (Show threats, Step 10af) in its own colour, or none. */
  setThreat(arrow: { from: string; to: string } | null): void;
  /** Dots on the squares the book moves go to (Step 10ae). */
  setBook(squares: string[]): void;
  /** Draws the Square control layer, or removes it. */
  setControl(layer: ControlLayer | null): void;
  /** Dots on the squares the side to move can reach; a ring where the move captures. */
  setReach(dots: ReachDot[]): void;
  /** Fills the squares in the colour of the grade a move there would get. */
  setTargets(targets: { square: string; grade: string }[]): void;
  /** Frames the clicked piece, or none. */
  setSelected(square: string | null): void;
  /** Reports the square the person clicks or hovers over (`null` when the pointer leaves); `null` turns it off. */
  setSquareEvents(events: SquareEvents | null): void;
  /** Lets `side` drag or click pieces onto the squares of `legal`; `null` turns input off. */
  setInput(input: BoardInput | null): void;
  destroy(): void;
}

export interface MoveMarks {
  from: string;
  to: string;
  /** A grade name; the tint colour is the CSS class `marker-grade-<grade>`. */
  grade: string;
}

export interface ReachDot {
  square: string;
  capture: boolean;
  /** With the Square control layer: whether the piece is safe there (Step 10ah). */
  safe?: boolean;
}

/** A Square control tint (Step 10ak): who covers the square more, and by how much (1, 2, 3 or more). */
export interface ControlTint {
  square: string;
  who: 'mine' | 'theirs' | 'tie';
  step: 1 | 2 | 3;
}

/** The Square control layer (Step 10ah): who covers a square more, what can be taken, the fixes. */
export interface ControlLayer {
  tints: ControlTint[];
  rings: string[];
  fixes: string[];
}

export interface SquareEvents {
  onClick: (square: string) => void;
  onHover: (square: string | null) => void;
}

export interface BoardInput {
  side: Side;
  legal: LegalMove[];
  /** Dots on a clicked piece's legal squares; the frame on the piece is drawn either way. On by default. */
  showDots?: boolean;
  /** With the Square control layer: by move, whether the piece is safe where it lands. */
  safety?: Record<string, boolean> | undefined;
  /** Resolves true to keep the moved piece where it landed, false to put it back. */
  onMove: (uci: string) => Promise<boolean> | boolean;
  /** Told the square of a piece picked up (its dots are drawn), and `null` when it is let go. */
  onPick?: ((square: string | null) => void) | undefined;
  /** Told the square of a piece of his that he tries to move and that has no legal move (Step 10bs). */
  onStuck?: ((square: string) => void) | undefined;
}

/** The library removes markers by this very object, so it is made once. */
const LAST_MOVE = { class: 'marker-last', slice: 'markerSquare' };
/** The king in check (Step 10bs). */
const CHECK = { class: 'marker-check', slice: 'markerSquare' };

/** The threat arrow's own type, so it is drawn and removed apart from the move arrow. */
const THREAT = { class: 'arrow-threat' };

/** What a sentence of the card means: its own type, so it is drawn and removed apart from the others. */
const POINT = { class: 'arrow-point' };

/** The engine's last move: its own type, so it is drawn and removed apart from the hint's arrow. */
const LAST_ARROW = { class: 'arrow-last' };

// the Square control layer's markers; the library removes them by these very objects
const square = (cls: string) => ({ class: cls, slice: 'markerSquare' });
const CONTROL_TINTS: Record<string, unknown> = {
  'mine-1': square('marker-control-mine-1'),
  'mine-2': square('marker-control-mine-2'),
  'mine-3': square('marker-control-mine-3'),
  'theirs-1': square('marker-control-theirs-1'),
  'theirs-2': square('marker-control-theirs-2'),
  'theirs-3': square('marker-control-theirs-3'),
  tie: square('marker-control-tie'),
};
const CONTROL = {
  ring: { class: 'marker-control-ring', slice: 'markerCircle' },
  fix: { class: 'marker-control-fix', slice: 'markerDot', position: 'above' },
};
const BOOK = { class: 'marker-book', slice: 'markerDot', position: 'above' };

/** The marker of a tint: its side and step. */
export function tintType(t: ControlTint): unknown {
  return CONTROL_TINTS[t.who === 'tie' ? 'tie' : `${t.who}-${String(t.step)}`];
}

/**
 * One set of dot markers per layer. The library's removeMarkers(type, square) removes every marker
 * of that very object on the square, so two layers that shared MARKER_TYPE.dot wiped each other's
 * dots on shared squares (Step 10ak). Same look, separate objects.
 */
function dotSet() {
  return {
    dot: { class: 'marker-dot', slice: 'markerDot', position: 'above' },
    circle: { class: 'marker-circle', slice: 'markerCircle' },
    safe: { class: 'marker-safe', slice: 'markerDot', position: 'above' },
    unsafe: { class: 'marker-unsafe', slice: 'markerCircle' },
  };
}
type DotSet = ReturnType<typeof dotSet>;
/** The move map's reach dots (and a review's safe dots). */
const REACH = dotSet();
/**
 * cm-chessboard 8.15.4 puts the picker at the centre of the square instead of its corner (half a
 * square too far right and down), so the group is moved back after each draw (Step 10ba). A picker
 * that opens upward (a black pawn on the first rank) needs half a square down instead.
 */
class AlignedPromotionDialog extends PromotionDialog {
  override redrawDialog(): void {
    super.redrawDialog();
    const view = this.chessboard.view;
    const dx = -view.squareWidth / 2;
    const dy = (this.turned ? 1 : -1) * (view.squareHeight / 2);
    this.promotionDialogGroup.setAttribute('transform', `translate(${String(dx)} ${String(dy)})`);
  }
}

/** The dots of the piece being moved, and its own frame. */
const PICKED = dotSet();
const PICKED_FRAME = { class: 'marker-frame-primary', slice: 'markerFrame' };

/** The marker of a reachable square: safe or not with the control layer, else dot or capture ring. */
function dotType(dot: ReachDot, set: DotSet): unknown {
  if (dot.safe !== undefined) {
    return dot.safe ? set.safe : set.unsafe;
  }
  return dot.capture ? set.circle : set.dot;
}

const color = (side: Side): 'w' | 'b' => (side === 'white' ? COLOR.white : COLOR.black);

/** Draws a board in `element`. Pieces and markers are static files under `<base>/board/`. */
export function createBoard(element: HTMLElement, fen: string, side: Side): BoardHandle {
  let current = fen;
  const board = new Chessboard(element, {
    position: fen,
    orientation: color(side),
    assetsUrl: `${import.meta.env.BASE_URL}board/`,
    style: { cssClass: 'default', showCoordinates: true, pieces: { file: 'pieces/standard.svg' } },
    extensions: [
      { class: Markers, props: { autoMarkers: null, sprite: 'extensions/markers/markers.svg' } },
      { class: Arrows, props: { sprite: 'extensions/arrows/arrows.svg' } },
      // the picker for a pawn that reaches the last rank (Step 10ba)
      { class: AlignedPromotionDialog, props: { language: 'en' } },
    ],
  });
  let orientation = side;
  let reachDots: ReachDot[] = [];
  let control: { type: unknown; square: string }[] = [];
  let bookSquares: string[] = [];
  let targetTints: { type: { class: string; slice: string }; square: string }[] = [];
  let selected: string | null = null;
  let events: { listeners: [string, (e: PointerEvent) => void][] } | null = null;
  let hinted: string | null = null;
  let tinted: { type: { class: string; slice: string }; squares: string[] } | null = null;
  let lastMove: string[] = [];
  let checked: string | null = null;
  // the frame and dots of the piece being moved (Step 10ag)
  let picked: { type: unknown; square: string }[] = [];
  let onPick: BoardInput['onPick'];
  const clearPicked = () => {
    for (const p of picked) {
      board.removeMarkers(p.type, p.square);
    }
    if (picked.length > 0) {
      onPick?.(null);
    }
    picked = [];
  };
  const drawPicked = (from: string, input: BoardInput) => {
    clearPicked();
    onPick = input.onPick;
    onPick?.(from);
    picked.push({ type: PICKED_FRAME, square: from });
    if (input.showDots !== false) {
      for (const d of dotsOf(input.legal, from)) {
        const move = input.legal.find((m) => m.uci.startsWith(`${from}${d.square}`));
        const safe = move ? input.safety?.[move.uci] : undefined;
        picked.push({ type: dotType(safe === undefined ? d : { ...d, safe }, PICKED), square: d.square });
      }
    }
    for (const p of picked) {
      board.addMarker(p.type, p.square);
    }
  };
  // a piece held while the position or the input changes is let go, by the library too
  const letGo = () => {
    if (picked.length > 0) {
      board.cancelMoveInput();
      clearPicked();
    }
  };
  return {
    setPosition(next) {
      letGo();
      current = next;
      void board.setPosition(next, false);
    },
    setOrientation(next) {
      orientation = next;
      void board.setOrientation(color(next), false);
    },
    setReach(dots) {
      for (const d of reachDots) {
        board.removeMarkers(dotType(d, REACH), d.square);
      }
      reachDots = dots;
      for (const d of dots) {
        board.addMarker(dotType(d, REACH), d.square);
      }
    },
    setBook(squares) {
      for (const square of bookSquares) {
        board.removeMarkers(BOOK, square);
      }
      bookSquares = squares;
      for (const square of squares) {
        board.addMarker(BOOK, square);
      }
    },
    setControl(layer) {
      for (const m of control) {
        board.removeMarkers(m.type, m.square);
      }
      control =
        layer === null
          ? []
          : [
              ...layer.tints.map((t) => ({ type: tintType(t), square: t.square })),
              ...layer.rings.map((square) => ({ type: CONTROL.ring as unknown, square })),
              ...layer.fixes.map((square) => ({ type: CONTROL.fix as unknown, square })),
            ];
      for (const m of control) {
        board.addMarker(m.type, m.square);
      }
    },
    setTargets(targets) {
      for (const t of targetTints) {
        board.removeMarkers(t.type, t.square);
      }
      targetTints = targets.map((t) => ({
        // a class of its own, so it never removes the tint of the move being shown (same grade, same square)
        type: { class: `marker-target-${t.grade}`, slice: 'markerSquare' },
        square: t.square,
      }));
      for (const t of targetTints) {
        board.addMarker(t.type, t.square);
      }
    },
    setSelected(square) {
      if (selected !== null) {
        board.removeMarkers(MARKER_TYPE.framePrimary, selected);
      }
      selected = square;
      if (square !== null) {
        board.addMarker(MARKER_TYPE.framePrimary, square);
      }
    },
    setSquareEvents(next) {
      if (events !== null) {
        for (const [type, listener] of events.listeners) {
          element.removeEventListener(type, listener as EventListener);
        }
        events = null;
      }
      if (next === null) {
        return;
      }
      const at = (e: PointerEvent) => squareAt(e.clientX, e.clientY, element.getBoundingClientRect(), orientation);
      const listeners: [string, (e: PointerEvent) => void][] = [
        ['pointerdown', (e) => {
          const square = at(e);
          if (square !== null) {
            next.onClick(square);
          }
        }],
        ['pointermove', (e) => next.onHover(at(e))],
        ['pointerleave', () => next.onHover(null)],
      ];
      for (const [type, listener] of listeners) {
        element.addEventListener(type, listener as EventListener);
      }
      events = { listeners };
    },
    setHint(square) {
      if (hinted !== null) {
        board.removeMarkers(MARKER_TYPE.frame, hinted);
      }
      hinted = square;
      if (square !== null) {
        board.addMarker(MARKER_TYPE.frame, square);
      }
    },
    setMoveMarks(marks) {
      if (tinted !== null) {
        for (const square of tinted.squares) {
          board.removeMarkers(tinted.type, square);
        }
        tinted = null;
      }
      if (marks !== null) {
        // a custom marker type; the library only needs a class (for the colour) and a sprite slice
        const type = { class: `marker-grade-${marks.grade}`, slice: 'markerSquare' };
        tinted = { type, squares: [marks.from, marks.to] };
        board.addMarker(type, marks.from);
        board.addMarker(type, marks.to);
      }
    },
    setLastMove(move) {
      for (const square of lastMove) {
        board.removeMarkers(LAST_MOVE, square);
      }
      lastMove = move === null ? [] : [move.from, move.to];
      for (const square of lastMove) {
        board.addMarker(LAST_MOVE, square);
      }
    },
    setCheck(square) {
      if (checked !== null) {
        board.removeMarkers(CHECK, checked);
      }
      checked = square;
      if (square !== null) {
        board.addMarker(CHECK, square);
      }
    },
    setPoints(arrows) {
      board.removeArrows(POINT);
      for (const arrow of arrows) {
        board.addArrow(POINT, arrow.from, arrow.to);
      }
    },
    setThreat(arrow) {
      board.removeArrows(THREAT);
      if (arrow !== null) {
        board.addArrow(THREAT, arrow.from, arrow.to);
      }
    },
    setLastArrow(arrow) {
      board.removeArrows(LAST_ARROW);
      if (arrow !== null) {
        board.addArrow(LAST_ARROW, arrow.from, arrow.to);
      }
    },
    setArrow(arrow) {
      board.removeArrows(ARROW_TYPE.default);
      if (arrow !== null) {
        board.addArrow(ARROW_TYPE.default, arrow.from, arrow.to);
      }
    },
    setInput(input) {
      letGo();
      board.disableMoveInput();
      if (input === null) {
        return;
      }
      board.enableMoveInput((event) => {
        if (event.type === INPUT_EVENT_TYPE.moveInputStarted) {
          const movable = input.legal.some((m) => m.uci.startsWith(event.squareFrom));
          if (movable) {
            drawPicked(event.squareFrom, input);
          } else {
            input.onStuck?.(event.squareFrom);
          }
          return movable;
        }
        // a click elsewhere, the same piece again, a right click, or the end of the move
        if (event.type === INPUT_EVENT_TYPE.moveInputCanceled || event.type === INPUT_EVENT_TYPE.moveInputFinished) {
          clearPicked();
          return undefined;
        }
        if (event.type === INPUT_EVENT_TYPE.validateMoveInput) {
          const options = input.legal.filter(
            (m) => m.uci.slice(0, 2) === event.squareFrom && m.uci.slice(2, 4) === event.squareTo,
          );
          const promotions = options.filter((m) => m.uci.length === 5);
          if (promotions.length > 0 && event.squareTo !== undefined) {
            // a pawn on the last rank: the picker asks (queen, rook, bishop or knight) and the move
            // is played when a piece is picked; cancelling puts the pawn back (Step 10ba)
            clearPicked();
            board.showPromotionDialog(event.squareTo, color(input.side), (result) => {
              const piece = result.type === PROMOTION_DIALOG_RESULT_TYPE.pieceSelected ? result.piece?.charAt(1) : undefined;
              const chosen = promotions.find((m) => m.uci.endsWith(piece ?? '-'));
              if (!chosen) {
                void board.setPosition(current, false);
                return;
              }
              void Promise.resolve(input.onMove(chosen.uci)).then((keep) => {
                if (!keep) {
                  void board.setPosition(current, false);
                }
              });
            });
            return true;
          }
          const pick = options[0];
          if (!pick) {
            return false;
          }
          // the move is made: the frame and dots go now, and nothing is left to cancel
          clearPicked();
          void Promise.resolve(input.onMove(pick.uci)).then((keep) => {
            if (!keep) {
              void board.setPosition(current, false);
            }
          });
          return true;
        }
        return undefined;
      }, color(input.side));
    },
    destroy() {
      board.destroy();
    },
  };
}
