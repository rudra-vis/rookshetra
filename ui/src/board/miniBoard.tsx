// A small, still picture of a position, for the game cards. This is display only: it reads the
// piece placement of a FEN and draws it. It knows no chess rules (those stay in the backend).
// The pieces are the review board's own sprite (`board/pieces/standard.svg`, CC BY-SA 3.0, see
// `public/board/LICENSE-cm-chessboard.txt`), read once and drawn as inline SVG. Inline drawing
// needs no extra permission from the window's content-security-policy. If the sprite cannot be
// read, letters stand in for the pieces, so the position is still shown.
import { createElement, type ReactNode, useSyncExternalStore } from 'react';

export type BoardSide = 'white' | 'black';

/** One cell of the picture: a piece code like `wk` or `bp`, or null for an empty square. */
export type Cell = string | null;

/** The 64 squares of a FEN's piece placement, rank 8 first and file a first. `null` when it is not a placement. */
export function placementCells(fen: string): Cell[] | null {
  const placement = fen.split(' ')[0] ?? '';
  const ranks = placement.split('/');
  if (ranks.length !== 8) {
    return null;
  }
  const cells: Cell[] = [];
  for (const rank of ranks) {
    let width = 0;
    for (const ch of rank) {
      const empty = Number(ch);
      if (Number.isInteger(empty) && empty >= 1 && empty <= 8) {
        for (let k = 0; k < empty; k += 1) {
          cells.push(null);
        }
        width += empty;
      } else if ('pnbrqkPNBRQK'.includes(ch)) {
        cells.push(`${ch === ch.toUpperCase() ? 'w' : 'b'}${ch.toLowerCase()}`);
        width += 1;
      } else {
        return null;
      }
    }
    if (width !== 8) {
      return null;
    }
  }
  return cells;
}

/** The cells in drawing order for the side at the bottom: White's view as is, Black's turned round. */
export function inViewOf(cells: Cell[], side: BoardSide): Cell[] {
  return side === 'white' ? cells : [...cells].reverse();
}

const LETTERS: Record<string, string> = {
  wk: 'K', wq: 'Q', wr: 'R', wb: 'B', wn: 'N', wp: 'P',
  bk: 'k', bq: 'q', br: 'r', bb: 'b', bn: 'n', bp: 'p',
};

interface SpriteNode {
  tag: string;
  attrs: Record<string, string>;
  children: SpriteNode[];
}

type Sprite = Map<string, SpriteNode>;

/** `stroke-width` becomes `strokeWidth`, as React wants it. */
function camel(name: string): string {
  return name.replace(/-([a-z])/g, (_, c: string) => c.toUpperCase());
}

function toNode(el: Element): SpriteNode {
  const attrs: Record<string, string> = {};
  for (const a of Array.from(el.attributes)) {
    if (a.name !== 'id') {
      attrs[camel(a.name)] = a.value;
    }
  }
  return { tag: el.tagName, attrs, children: Array.from(el.children).map(toNode) };
}

/** Reads the piece groups (`wk`, `bp`, ...) out of the sprite text. */
export function parseSprite(text: string): Sprite | null {
  const doc = new DOMParser().parseFromString(text, 'image/svg+xml');
  if (doc.querySelector('parsererror')) {
    return null;
  }
  const sprite: Sprite = new Map();
  for (const id of Object.keys(LETTERS)) {
    const group = doc.getElementById(id);
    if (group) {
      sprite.set(id, toNode(group));
    }
  }
  return sprite.size === 12 ? sprite : null;
}

// The piece drawings, read once for the whole app: not asked for yet, being read, not readable, or
// here. A board drawn after that has its pieces from the first picture on (each used to start with
// letters and draw itself a second time: Step 10bj).
let sprite: Sprite | 'unasked' | 'reading' | 'none' = 'unasked';
const boards = new Set<() => void>();

function loadSprite(): void {
  if (sprite !== 'unasked') {
    return;
  }
  sprite = 'reading';
  void fetch(`${import.meta.env.BASE_URL}board/pieces/standard.svg`)
    .then((r) => (r.ok ? r.text() : Promise.reject(new Error(String(r.status)))))
    .then(parseSprite)
    .catch(() => null)
    .then((read) => {
      sprite = read ?? 'none';
      boards.forEach((drawAgain) => drawAgain());
    });
}

function watchSprite(drawAgain: () => void): () => void {
  boards.add(drawAgain);
  loadSprite();
  return () => boards.delete(drawAgain);
}

/** Forgets the loaded sprite (tests only). */
export function resetSpriteForTests(): void {
  sprite = 'unasked';
}

function draw(node: SpriteNode, key: number): ReactNode {
  return createElement(
    node.tag,
    { key, ...node.attrs },
    ...node.children.map((child, i) => draw(child, i)),
  );
}

/** The square name of cell `i` (0 is the top left of what is drawn) when the board is seen from `side`. */
function squareOfCell(i: number, side: BoardSide): string {
  const col = i % 8;
  const row = Math.floor(i / 8);
  const file = side === 'white' ? col : 7 - col;
  const rank = side === 'white' ? 8 - row : row + 1;
  return `${'abcdefgh'.charAt(file)}${String(rank)}`;
}

/** One piece: its drawing, nothing while the drawings are being read, a letter when they cannot be. */
function Piece({ cell, pieces }: { cell: string; pieces: typeof sprite }) {
  if (pieces === 'none') {
    return (
      <text className="mini-letter" data-piece={cell} x="20" y="28" textAnchor="middle">
        {LETTERS[cell]}
      </text>
    );
  }
  const drawing = typeof pieces === 'string' ? undefined : pieces.get(cell);
  return <g data-piece={cell}>{drawing !== undefined && draw(drawing, 0)}</g>;
}

/** `marks` are squares painted in the last-move colour (the opening tiles mark the last move). */
export function MiniBoard({ fen, side, label, marks = [] }: { fen: string; side: BoardSide; label: string; marks?: string[] }) {
  const pieces = useSyncExternalStore(watchSprite, () => sprite);
  const cells = placementCells(fen);
  if (cells === null) {
    return null;
  }
  const shown = inViewOf(cells, side);
  return (
    <svg className="mini-board" viewBox="0 0 320 320" role="img" aria-label={label} data-side={side}>
      {shown.map((cell, i) => {
        const col = i % 8;
        const row = Math.floor(i / 8);
        const dark = (col + row) % 2 === 1;
        return (
          <g key={i} transform={`translate(${String(col * 40)} ${String(row * 40)})`}>
            <rect className={dark ? 'mini-dark' : 'mini-light'} width="40" height="40" />
            {marks.includes(squareOfCell(i, side)) && <rect className="mini-last" width="40" height="40" />}
            {cell !== null && <Piece cell={cell} pieces={pieces} />}
          </g>
        );
      })}
    </svg>
  );
}
