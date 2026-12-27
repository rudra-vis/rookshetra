import { render, screen, waitFor } from '@testing-library/react';
import { readFileSync } from 'node:fs';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { inViewOf, MiniBoard, parseSprite, placementCells, resetSpriteForTests } from './miniBoard';

const START = 'rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1';
const SPRITE = readFileSync('public/board/pieces/standard.svg', 'utf8');

afterEach(() => {
  vi.unstubAllGlobals();
  resetSpriteForTests();
});

describe('placementCells', () => {
  it('reads the 64 squares of the start position, rank 8 first', () => {
    const cells = placementCells(START);
    expect(cells).toHaveLength(64);
    expect(cells?.[0]).toBe('br');
    expect(cells?.[4]).toBe('bk');
    expect(cells?.[8]).toBe('bp');
    expect(cells?.[28]).toBeNull();
    expect(cells?.[60]).toBe('wk');
    expect(cells?.filter((c) => c !== null)).toHaveLength(32);
  });

  it('refuses text that is not a piece placement', () => {
    for (const bad of ['', 'x', '8/8/8/8/8/8/8', '9/8/8/8/8/8/8/8', '7/8/8/8/8/8/8/8', 'zzzzzzzz/8/8/8/8/8/8/8', '8/8/8/8/8/8/8/8/8']) {
      expect(placementCells(bad), bad).toBeNull();
    }
  });
});

describe('inViewOf', () => {
  it('shows White at the bottom as is and turns the board round for Black', () => {
    const cells = placementCells(START) ?? [];
    expect(inViewOf(cells, 'white')[60]).toBe('wk');
    const black = inViewOf(cells, 'black');
    expect(black[0]).toBe('wr');
    expect(black[3]).toBe('wk');
    expect(black[63]).toBe('br');
  });
});

describe('parseSprite', () => {
  it('finds all twelve pieces in the real sprite file and nothing else', () => {
    const sprite = parseSprite(SPRITE);
    expect(sprite?.size).toBe(12);
    expect(sprite?.get('wk')?.tag).toBe('g');
    // the pieces with an edge keep their stroke on the group inside
    expect(sprite?.get('wk')?.children[0]?.attrs.strokeWidth).toBe('1.5');
    expect(sprite?.get('wk')?.attrs.id).toBeUndefined();
  });

  it('gives null for text that is not a sprite', () => {
    expect(parseSprite('not xml <')).toBeNull();
    expect(parseSprite('<svg xmlns="http://www.w3.org/2000/svg"><g id="wk"/></svg>')).toBeNull();
  });
});

describe('MiniBoard', () => {
  it('draws the real pieces once the sprite is read', async () => {
    vi.stubGlobal('fetch', vi.fn(() => Promise.resolve(new Response(SPRITE, { status: 200 }))));
    const { container } = render(<MiniBoard fen={START} side="white" label="start" />);
    await waitFor(() => {
      expect(container.querySelectorAll('g[data-piece] path').length).toBeGreaterThan(20);
    });
    expect(container.querySelectorAll('[data-piece]')).toHaveLength(32);
    expect(container.querySelector('text')).toBeNull();
    expect(screen.getByRole('img', { name: 'start' })).toHaveAttribute('data-side', 'white');
  });

  it('S10bj-1: never shows letters while the sprite is on its way, and a later board has its pieces at once', async () => {
    const fetched = vi.fn(() => Promise.resolve(new Response(SPRITE, { status: 200 })));
    vi.stubGlobal('fetch', fetched);
    const { container } = render(<MiniBoard fen={START} side="white" label="first" />);
    expect(container.querySelectorAll('rect'), 'the squares are there from the start').toHaveLength(64);
    expect(container.querySelector('text')).toBeNull();
    await waitFor(() => {
      expect(container.querySelectorAll('g[data-piece] path').length).toBeGreaterThan(20);
    });
    const later = render(<MiniBoard fen={START} side="white" label="later" />);
    expect(later.container.querySelectorAll('g[data-piece] path').length, 'in the first drawing').toBeGreaterThan(20);
    expect(fetched).toHaveBeenCalledTimes(1);
  });

  it('falls back to letters when the sprite cannot be read, and still shows every piece', async () => {
    vi.stubGlobal('fetch', vi.fn(() => Promise.resolve(new Response('', { status: 404 }))));
    const { container } = render(<MiniBoard fen={START} side="black" label="start" />);
    await waitFor(() => {
      expect(container.querySelectorAll('text[data-piece]')).toHaveLength(32);
    });
    expect(container.querySelectorAll('rect')).toHaveLength(64);
  });

  it('draws nothing for a position that is not a FEN', () => {
    vi.stubGlobal('fetch', vi.fn(() => Promise.resolve(new Response(SPRITE))));
    const { container } = render(<MiniBoard fen="nonsense" side="white" label="x" />);
    expect(container).toBeEmptyDOMElement();
  });
});
