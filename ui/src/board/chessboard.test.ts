import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { LegalMove } from '../api/client';

vi.unmock('./chessboard');

const instances: FakeLib[] = [];
let handler: (event: { type: string; squareFrom: string; squareTo?: string }) => boolean | undefined = () => undefined;

class FakeLib {
  element: HTMLElement;
  props: Record<string, unknown>;
  position: string;
  orientation = '';
  markers: string[] = [];
  /** Every marker still there, as `<class or name>@<square>`. */
  typed: string[] = [];
  disabled = 0;
  enabledFor = '';
  destroyed = false;
  constructor(element: HTMLElement, props: Record<string, unknown>) {
    this.element = element;
    this.props = props;
    this.position = String(props.position);
    instances.push(this);
  }
  setPosition(fen: string) {
    this.position = fen;
    return Promise.resolve();
  }
  setOrientation(color: string) {
    this.orientation = color;
    return Promise.resolve();
  }
  enableMoveInput(h: typeof handler, color: string) {
    handler = h;
    this.enabledFor = color;
  }
  disableMoveInput() {
    this.disabled += 1;
  }
  cancelled = 0;
  cancelMoveInput() {
    this.cancelled += 1;
  }
  /** Every marker by its very type object, removed the library's way (by that object). */
  objects: { type: unknown; square: string }[] = [];
  addMarker(type: unknown, square: string) {
    this.objects.push({ type, square });
    this.markers.push(square);
    this.typed.push(`${typeof type === 'string' ? type : (type as { class: string }).class}@${square}`);
  }
  arrows: string[] = [];
  addArrow(type: unknown, from: string, to: string) {
    this.arrows.push(`${(type as { class: string }).class}:${from}${to}`);
  }
  removeArrows(type: unknown) {
    const name = (type as { class: string }).class;
    this.arrows = this.arrows.filter((a) => !a.startsWith(`${name}:`));
  }
  removeMarkers(type: unknown, square: string) {
    this.objects = this.objects.filter((m) => !(m.square === square && m.type === type));
    this.markers = this.markers.filter((m) => m !== square);
    const name = typeof type === 'string' ? type : (type as { class: string }).class;
    this.typed = this.typed.filter((m) => m !== `${name}@${square}`);
  }
  destroy() {
    this.destroyed = true;
  }
  /** The promotion picker, as the library's extension shows it (Step 10ba). */
  dialog: { square: string; color: string; answer: (r: { type: string; piece?: string }) => void } | null = null;
  showPromotionDialog(square: string, color: string, answer: (r: { type: string; piece?: string }) => void) {
    this.dialog = { square, color, answer };
  }
}

vi.mock('cm-chessboard', () => ({
  Chessboard: FakeLib,
  COLOR: { white: 'w', black: 'b' },
  INPUT_EVENT_TYPE: {
    moveInputStarted: 'started',
    validateMoveInput: 'validate',
    moveInputFinished: 'finished',
    moveInputCanceled: 'canceled',
    movingOverSquare: 'over',
  },
}));
vi.mock('cm-chessboard/src/extensions/promotion-dialog/PromotionDialog.js', () => ({
  PROMOTION_DIALOG_RESULT_TYPE: { pieceSelected: 'pieceSelected', canceled: 'canceled' },
  PromotionDialog: class PromotionDialog {
    redrawDialog() {
      return undefined;
    }
  },
}));
vi.mock('cm-chessboard/src/extensions/arrows/Arrows.js', () => ({
  ARROW_TYPE: { default: { class: 'arrow-success' } },
  Arrows: function Arrows() {
    return undefined;
  },
}));
vi.mock('cm-chessboard/src/extensions/markers/Markers.js', () => ({
  MARKER_TYPE: { frame: 'frame', framePrimary: 'framePrimary', dot: 'dot', circle: 'circle' },
  Markers: function Markers() {
    return undefined;
  },
}));

const LEGAL: LegalMove[] = [
  { uci: 'd2d4', san: 'd4' },
  { uci: 'g1f3', san: 'Nf3' },
  { uci: 'a7a8q', san: 'a8=Q' },
  { uci: 'a7a8n', san: 'a8=N' },
];

beforeEach(() => {
  instances.length = 0;
});

async function make() {
  const { createBoard } = await import('./chessboard');
  const element = document.createElement('div');
  const handle = createBoard(element, 'start-fen', 'white');
  const lib = instances[0];
  if (!lib) {
    throw new Error('the library was not created');
  }
  return { handle, lib };
}

describe('createBoard', () => {
  it('draws the position from the static files under board/ and turns auto markers off', async () => {
    const { lib } = await make();
    expect(lib.props.position).toBe('start-fen');
    expect(lib.props.orientation).toBe('w');
    expect(String(lib.props.assetsUrl)).toMatch(/board\/$/);
    expect(JSON.stringify(lib.props.extensions)).toContain('"autoMarkers":null');
  });

  it('moves, turns and frames a hint square, and clears the old one', async () => {
    const { handle, lib } = await make();
    handle.setPosition('next-fen');
    handle.setOrientation('black');
    handle.setHint('d2');
    expect([lib.position, lib.orientation, lib.markers]).toEqual(['next-fen', 'b', ['d2']]);
    handle.setHint('g1');
    expect(lib.markers).toEqual(['g1']);
    handle.setHint(null);
    expect(lib.markers).toEqual([]);
    handle.destroy();
    expect(lib.destroyed).toBe(true);
  });

  it('only lets a piece start a move when the backend says it can move', async () => {
    const { handle, lib } = await make();
    handle.setInput({ side: 'black', legal: LEGAL, onMove: () => true });
    expect(lib.enabledFor).toBe('b');
    expect(handler({ type: 'started', squareFrom: 'd2' })).toBe(true);
    expect(handler({ type: 'started', squareFrom: 'h5' })).toBe(false);
    expect(handler({ type: 'over', squareFrom: 'd2' })).toBeUndefined();
  });

  it('accepts only the squares the backend listed', async () => {
    const { handle } = await make();
    const moved: string[] = [];
    handle.setInput({
      side: 'white',
      legal: LEGAL,
      onMove: (uci) => {
        moved.push(uci);
        return true;
      },
    });
    expect(handler({ type: 'validate', squareFrom: 'd2', squareTo: 'd5' })).toBe(false);
    expect(handler({ type: 'validate', squareFrom: 'd2', squareTo: 'd4' })).toBe(true);
    await Promise.resolve();
    expect(moved).toEqual(['d2d4']);
  });

  it('S10ba-3: a pawn on the last rank opens the picker and plays the piece that was picked', async () => {
    const { handle, lib } = await make();
    const moved: string[] = [];
    handle.setInput({
      side: 'white',
      legal: LEGAL,
      onMove: (uci) => {
        moved.push(uci);
        return true;
      },
    });
    expect(handler({ type: 'validate', squareFrom: 'a7', squareTo: 'a8' })).toBe(true);
    // nothing is played until a piece is picked
    expect(moved).toEqual([]);
    expect([lib.dialog?.square, lib.dialog?.color]).toEqual(['a8', 'w']);
    lib.dialog?.answer({ type: 'pieceSelected', piece: 'wn' });
    await Promise.resolve();
    expect(moved).toEqual(['a7a8n']);
    handler({ type: 'validate', squareFrom: 'a7', squareTo: 'a8' });
    lib.dialog?.answer({ type: 'pieceSelected', piece: 'wq' });
    await Promise.resolve();
    expect(moved).toEqual(['a7a8n', 'a7a8q']);
  });

  it('S10ba-3: cancelling the picker puts the pawn back and plays nothing', async () => {
    const { handle, lib } = await make();
    handle.setPosition('before-the-pawn-move');
    let moves = 0;
    handle.setInput({
      side: 'white',
      legal: LEGAL,
      onMove: () => {
        moves += 1;
        return true;
      },
    });
    lib.position = 'pawn-shown-on-a8';
    handler({ type: 'validate', squareFrom: 'a7', squareTo: 'a8' });
    lib.dialog?.answer({ type: 'canceled' });
    await vi.waitFor(() => expect(lib.position).toBe('before-the-pawn-move'));
    expect(moves).toBe(0);
  });

  it('S10ba-3: a piece the backend did not list is not played, and the pawn goes back', async () => {
    const { handle, lib } = await make();
    handle.setPosition('before');
    let moves = 0;
    handle.setInput({
      side: 'white',
      legal: LEGAL,
      onMove: () => {
        moves += 1;
        return true;
      },
    });
    lib.position = 'shown';
    handler({ type: 'validate', squareFrom: 'a7', squareTo: 'a8' });
    // LEGAL lists a queen and a knight only
    lib.dialog?.answer({ type: 'pieceSelected', piece: 'wr' });
    await vi.waitFor(() => expect(lib.position).toBe('before'));
    expect(moves).toBe(0);
  });

  it('puts the piece back when the screen says the move did not count, and keeps it otherwise', async () => {
    const { handle, lib } = await make();
    handle.setPosition('puzzle-fen');
    handle.setInput({ side: 'white', legal: LEGAL, onMove: () => false });
    lib.position = 'piece-dropped-somewhere';
    handler({ type: 'validate', squareFrom: 'g1', squareTo: 'f3' });
    await vi.waitFor(() => expect(lib.position).toBe('puzzle-fen'));
    handle.setInput({ side: 'white', legal: LEGAL, onMove: () => Promise.resolve(true) });
    lib.position = 'kept';
    handler({ type: 'validate', squareFrom: 'g1', squareTo: 'f3' });
    await Promise.resolve();
    await Promise.resolve();
    expect(lib.position).toBe('kept');
  });

  it('turns input off with null', async () => {
    const { handle, lib } = await make();
    const before = lib.disabled;
    handle.setInput(null);
    expect(lib.disabled).toBe(before + 1);
  });
});

describe('the move map layer of the board', () => {
  it('puts a dot on a reachable square and a ring on a capture, and replaces them on the next call', async () => {
    const { handle, lib } = await make();
    handle.setReach([
      { square: 'e3', capture: false },
      { square: 'd5', capture: true },
    ]);
    expect(lib.typed).toEqual(['marker-dot@e3', 'marker-circle@d5']);
    handle.setReach([{ square: 'a3', capture: false }]);
    expect(lib.typed).toEqual(['marker-dot@a3']);
    handle.setReach([]);
    expect(lib.typed).toEqual([]);
  });

  it('fills target squares in a class of their own, so the shown move keeps its tint', async () => {
    const { handle, lib } = await make();
    handle.setMoveMarks({ from: 'e2', to: 'e4', grade: 'best' });
    handle.setTargets([{ square: 'e4', grade: 'best' }, { square: 'e3', grade: 'blunder' }]);
    expect(lib.typed).toEqual(['marker-grade-best@e2', 'marker-grade-best@e4', 'marker-target-best@e4', 'marker-target-blunder@e3']);
    handle.setTargets([]);
    expect(lib.typed).toEqual(['marker-grade-best@e2', 'marker-grade-best@e4']);
  });

  it('frames the clicked piece and clears the frame', async () => {
    const { handle, lib } = await make();
    handle.setSelected('g1');
    expect(lib.typed).toEqual(['framePrimary@g1']);
    handle.setSelected('b1');
    expect(lib.typed).toEqual(['framePrimary@b1']);
    handle.setSelected(null);
    expect(lib.typed).toEqual([]);
  });

  it('reports the square under the pointer, turned round for Black, and the pointer leaving', async () => {
    const { createBoard } = await import('./chessboard');
    const element = document.createElement('div');
    element.getBoundingClientRect = () => ({ left: 100, top: 50, width: 800, height: 800 }) as DOMRect;
    const handle = createBoard(element, 'start-fen', 'white');
    const clicked: string[] = [];
    const hovered: (string | null)[] = [];
    handle.setSquareEvents({ onClick: (s) => clicked.push(s), onHover: (s) => hovered.push(s) });
    const point = (type: string, x: number, y: number) =>
      element.dispatchEvent(Object.assign(new Event(type), { clientX: x, clientY: y }));
    point('pointerdown', 100 + 4 * 100 + 50, 50 + 6 * 100 + 50); // file e, rank 2
    point('pointermove', 100 + 50, 50 + 50); // a8
    point('pointerdown', 5, 5); // outside the board: no click
    element.dispatchEvent(new Event('pointerleave'));
    expect(clicked).toEqual(['e2']);
    expect(hovered).toEqual(['a8', null]);
    handle.setOrientation('black');
    point('pointerdown', 100 + 50, 50 + 50); // top left is now h1
    expect(clicked).toEqual(['e2', 'h1']);
    // off: no more reports
    handle.setSquareEvents(null);
    point('pointerdown', 150, 100);
    expect(clicked).toEqual(['e2', 'h1']);
  });
});

describe('the board aids on a clicked piece (Step 10ag)', () => {
  const AIDS: LegalMove[] = [
    { uci: 'g1f3', san: 'Nf3' },
    { uci: 'g1h3', san: 'Nxh3' },
    { uci: 'a7a8q', san: 'a8=Q' },
    { uci: 'a7a8n', san: 'a8=N' },
  ];

  it('S10ag-1: a clicked piece is framed and every legal square gets a dot, a capture a ring', async () => {
    const { handle, lib } = await make();
    handle.setInput({ side: 'white', legal: AIDS, showDots: true, onMove: () => true });
    expect(handler({ type: 'started', squareFrom: 'g1' })).toBe(true);
    expect(lib.typed).toEqual(['marker-frame-primary@g1', 'marker-dot@f3', 'marker-circle@h3']);
    // a pawn on the last rank has one dot, whatever piece it can become
    expect(handler({ type: 'canceled', squareFrom: 'g1' })).toBeUndefined();
    handler({ type: 'started', squareFrom: 'a7' });
    expect(lib.typed).toEqual(['marker-frame-primary@a7', 'marker-dot@a8']);
    // a piece that cannot move is not framed
    handler({ type: 'canceled', squareFrom: 'a7' });
    expect(handler({ type: 'started', squareFrom: 'h5' })).toBe(false);
    expect(lib.typed).toEqual([]);
  });

  it('S10ag-2: playing the move, cancelling, a new position and switching input off all clear them', async () => {
    const { handle, lib } = await make();
    const moved: string[] = [];
    handle.setInput({ side: 'white', legal: AIDS, showDots: true, onMove: (uci) => (moved.push(uci), true) });
    handler({ type: 'started', squareFrom: 'g1' });
    expect(handler({ type: 'validate', squareFrom: 'g1', squareTo: 'f3' })).toBe(true);
    handler({ type: 'finished', squareFrom: 'g1', squareTo: 'f3' });
    await Promise.resolve();
    expect(moved).toEqual(['g1f3']);
    expect(lib.typed).toEqual([]);
    // a click elsewhere cancels
    handler({ type: 'started', squareFrom: 'g1' });
    handler({ type: 'canceled', squareFrom: 'g1' });
    expect(lib.typed).toEqual([]);
    handler({ type: 'started', squareFrom: 'g1' });
    handle.setPosition('another-fen');
    expect(lib.typed).toEqual([]);
    handler({ type: 'started', squareFrom: 'g1' });
    const cancels = lib.cancelled;
    handle.setInput(null);
    expect(lib.typed).toEqual([]);
    // the library forgets the picked piece too
    expect(lib.cancelled).toBeGreaterThan(cancels);
  });

  it('S10ag-3: with Show legal moves off only the frame is drawn', async () => {
    const { handle, lib } = await make();
    handle.setInput({ side: 'white', legal: AIDS, showDots: false, onMove: () => true });
    handler({ type: 'started', squareFrom: 'g1' });
    expect(lib.typed).toEqual(['marker-frame-primary@g1']);
  });

  it('S10ag-6: the last move is tinted, replaced by the next one, and cleared', async () => {
    const { handle, lib } = await make();
    handle.setLastMove({ from: 'e7', to: 'e5' });
    expect(lib.typed).toEqual(['marker-last@e7', 'marker-last@e5']);
    handle.setLastMove({ from: 'g1', to: 'f3' });
    expect(lib.typed).toEqual(['marker-last@g1', 'marker-last@f3']);
    handle.setLastMove(null);
    expect(lib.typed).toEqual([]);
  });
});

describe('a check on the board (Step 10bs)', () => {
  it('S10bs-17: the king in check has a red square, beside the tint of the last move, until it is out of it', async () => {
    const { handle, lib } = await make();
    handle.setLastMove({ from: 'd1', to: 'c1' });
    handle.setCheck('c4');
    expect(lib.typed).toEqual(['marker-last@d1', 'marker-last@c1', 'marker-check@c4']);
    handle.setCheck('d4');
    expect(lib.typed).toEqual(['marker-last@d1', 'marker-last@c1', 'marker-check@d4']);
    handle.setCheck(null);
    expect(lib.typed).toEqual(['marker-last@d1', 'marker-last@c1']);
  });

  it('S10bs-18: a piece without a legal move is not picked up, and the page is told which one', async () => {
    const { handle, lib } = await make();
    const tried: string[] = [];
    handle.setInput({ side: 'white', legal: [{ uci: 'g1f3', san: 'Nf3' }], onMove: () => true, onStuck: (square) => tried.push(square) });
    expect(handler({ type: 'started', squareFrom: 'a1' })).toBe(false);
    expect([tried, lib.typed]).toEqual([['a1'], []]);
    expect(handler({ type: 'started', squareFrom: 'g1' })).toBe(true);
    expect(tried).toEqual(['a1']);
  });
});

describe('the threat arrow of the board (Step 10af)', () => {
  it('S10af-25: is drawn beside the move arrow and removed on its own', async () => {
    const { handle, lib } = await make();
    handle.setArrow({ from: 'e7', to: 'e5' });
    handle.setThreat({ from: 'g8', to: 'f6' });
    expect(lib.arrows).toEqual(['arrow-success:e7e5', 'arrow-threat:g8f6']);
    handle.setArrow(null);
    expect(lib.arrows).toEqual(['arrow-threat:g8f6']);
    handle.setThreat(null);
    expect(lib.arrows).toEqual([]);
  });
});

describe('the arrows of a sentence (Step 10bq)', () => {
  it('S10bq-5: are drawn beside the others and removed on their own', async () => {
    const { handle, lib } = await make();
    handle.setThreat({ from: 'g8', to: 'f6' });
    handle.setPoints([{ from: 'e5', to: 'e8' }, { from: 'e5', to: 'h8' }]);
    expect(lib.arrows).toEqual(['arrow-threat:g8f6', 'arrow-point:e5e8', 'arrow-point:e5h8']);
    handle.setPoints([{ from: 'f3', to: 'g4' }]);
    expect(lib.arrows).toEqual(['arrow-threat:g8f6', 'arrow-point:f3g4']);
    handle.setPoints([]);
    expect(lib.arrows).toEqual(['arrow-threat:g8f6']);
  });
});

describe('the Square control layer on the board (Step 10ah)', () => {
  it('S10ah-16: draws tints, rings and fix dots, replaces them and removes them', async () => {
    const { handle, lib } = await make();
    // Step 10ak: a tint has a step (1, 2, 3 or more), and its marker says it
    handle.setControl({ tints: [{ square: 'e4', who: 'mine', step: 1 }, { square: 'e5', who: 'theirs', step: 1 }], rings: ['g1'], fixes: ['f3'] });
    expect(lib.typed).toEqual(['marker-control-mine-1@e4', 'marker-control-theirs-1@e5', 'marker-control-ring@g1', 'marker-control-fix@f3']);
    handle.setControl({ tints: [], rings: ['b1'], fixes: [] });
    expect(lib.typed).toEqual(['marker-control-ring@b1']);
    handle.setControl(null);
    expect(lib.typed).toEqual([]);
  });

  it('S10ah-17: with the layer on, a picked piece’s squares are safe or not, whatever they capture', async () => {
    const { handle, lib } = await make();
    handle.setInput({
      side: 'white',
      legal: [{ uci: 'g1f3', san: 'Nf3' }, { uci: 'g1h3', san: 'Nxh3' }],
      safety: { g1f3: true, g1h3: false },
      onMove: () => true,
    });
    handler({ type: 'started', squareFrom: 'g1' });
    expect(lib.typed).toEqual(['marker-frame-primary@g1', 'marker-safe@f3', 'marker-unsafe@h3']);
    handler({ type: 'canceled', squareFrom: 'g1' });
    expect(lib.typed).toEqual([]);
    handle.setReach([{ square: 'a3', capture: false, safe: false }]);
    expect(lib.typed).toEqual(['marker-unsafe@a3']);
    handle.setReach([]);
    expect(lib.typed).toEqual([]);
  });

  it('S10ak-16: a clicked piece keeps its dots when the move map turns on and off (each layer its own markers)', async () => {
    const { handle, lib } = await make();
    handle.setInput({ side: 'white', legal: LEGAL, onMove: () => true });
    handler({ type: 'started', squareFrom: 'd2' });
    const dotsOn = (sq: string) => lib.objects.filter((m) => m.square === sq).length;
    expect(dotsOn('d4')).toBe(1);
    // the map draws its own dot on the same square, then clears it
    handle.setReach([{ square: 'd4', capture: false }]);
    expect(dotsOn('d4')).toBe(2);
    handle.setReach([]);
    expect(dotsOn('d4')).toBe(1);
    // and the other way round: the piece's dots go, the map's stay
    handle.setReach([{ square: 'd4', capture: false }]);
    handler({ type: 'canceled', squareFrom: 'd2' });
    expect(dotsOn('d4')).toBe(1);
    // the clicked piece's frame and a selected square's frame are separate too
    handler({ type: 'started', squareFrom: 'd2' });
    handle.setSelected('d2');
    handle.setSelected(null);
    expect(dotsOn('d2')).toBe(1);
  });

  it('S10ak-17: Square control tints have a marker per side and step, and a tie its own', async () => {
    const { handle, lib } = await make();
    handle.setControl({
      tints: [
        { square: 'a1', who: 'mine', step: 1 },
        { square: 'a2', who: 'mine', step: 3 },
        { square: 'a3', who: 'tie', step: 1 },
        { square: 'a4', who: 'theirs', step: 2 },
      ],
      rings: [],
      fixes: [],
    });
    expect(lib.typed).toEqual(['marker-control-mine-1@a1', 'marker-control-mine-3@a2', 'marker-control-tie@a3', 'marker-control-theirs-2@a4']);
    handle.setControl(null);
    expect(lib.objects).toEqual([]);
  });
});
