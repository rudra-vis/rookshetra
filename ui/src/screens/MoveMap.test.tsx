import { act, fireEvent, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { FakeClient, sampleGames, savedSettings } from '../api/fake';
import { TEN_GRADES_GAME_ID } from '../api/fixtures';
import { boards, lastBoard } from '../board/fakeBoard';
import { renderApp } from '../test-utils';
import { MAP_WAIT_MS } from './useMoveMap';

const GAME = `/games/${TEN_GRADES_GAME_ID}`;
const client = (options: ConstructorParameters<typeof FakeClient>[0] = {}) =>
  new FakeClient({ settings: savedSettings(), games: sampleGames(12), analysed: true, ...options });
const mapCalls = (c: FakeClient) => c.calls.filter((x) => x.startsWith('moveMap'));

async function open(c: FakeClient = client()) {
  renderApp(c, GAME);
  await screen.findByRole('heading', { name: /vs/ });
  // the board is made in an effect; with fake timers it needs a nudge
  await act(async () => { await vi.advanceTimersByTimeAsync(0); });
  return c;
}
const wait = (ms: number) => act(async () => { await vi.advanceTimersByTimeAsync(ms); });
const press = (key: string) => fireEvent.keyDown(window, { key });
const click = (square: string) => act(() => lastBoard().events?.onClick(square));
const hover = (square: string | null) => act(() => lastBoard().events?.onHover(square));

beforeEach(() => {
  boards.length = 0;
  vi.useFakeTimers({ shouldAdvanceTime: true });
  window.localStorage.clear();
});
afterEach(() => {
  vi.useRealTimers();
  window.localStorage.clear();
});

describe('the move map: off', () => {
  it('is off to begin with: no dots, no clicks reported, no engine asked', async () => {
    const c = await open();
    expect(screen.getByRole('button', { name: 'Move map' })).toHaveAttribute('aria-pressed', 'false');
    expect(lastBoard().reach).toEqual([]);
    expect(lastBoard().events).toBeNull();
    await wait(MAP_WAIT_MS * 3);
    expect(mapCalls(c)).toEqual([]);
    expect(screen.queryByTestId('map-hover')).toBeNull();
  });

  it('the M key and the button turn it on and off, and the choice is remembered', async () => {
    await open();
    press('m');
    expect(screen.getByRole('button', { name: 'Move map' })).toHaveAttribute('aria-pressed', 'true');
    expect(window.localStorage.getItem('chess-coach.move-map')).toBe('on');
    press('M');
    expect(screen.getByRole('button', { name: 'Move map' })).toHaveAttribute('aria-pressed', 'false');
    expect(window.localStorage.getItem('chess-coach.move-map')).toBe('off');
    fireEvent.click(screen.getByRole('button', { name: 'Move map' }));
    expect(screen.getByRole('button', { name: 'Move map' })).toHaveAttribute('aria-pressed', 'true');
    // a ctrl-M is the browser's, not ours
    fireEvent.keyDown(window, { key: 'm', ctrlKey: true });
    expect(screen.getByRole('button', { name: 'Move map' })).toHaveAttribute('aria-pressed', 'true');
  });

  it('starts on when it was left on, and still works when the browser store is blocked', async () => {
    window.localStorage.setItem('chess-coach.move-map', 'on');
    await open();
    expect(screen.getByRole('button', { name: 'Move map' })).toHaveAttribute('aria-pressed', 'true');
    const blocked = vi.spyOn(Storage.prototype, 'getItem').mockImplementation(() => {
      throw new Error('blocked');
    });
    const set = vi.spyOn(Storage.prototype, 'setItem').mockImplementation(() => {
      throw new Error('blocked');
    });
    renderApp(client(), GAME);
    await screen.findAllByRole('heading', { name: /vs/ });
    press('m');
    blocked.mockRestore();
    set.mockRestore();
  });
});

describe('the move map: reach and waiting', () => {
  it('shows a dot on every square the side to move can reach, with nothing clicked, straight away', async () => {
    const c = await open();
    press('m');
    await act(async () => { await vi.advanceTimersByTimeAsync(0); });
    const squares = lastBoard().reach.map((d) => d.square).sort();
    expect(squares).toHaveLength(16);
    expect(squares).toEqual([...'abcdefgh'].flatMap((f) => [`${f}3`, `${f}4`]).sort());
    expect(lastBoard().reach.every((d) => !d.capture)).toBe(true);
    expect(mapCalls(c)).toEqual([]);
  });

  it('follows the position: after 1. e4 e5 the dots are the squares White can reach there', async () => {
    const c = await open();
    press('m');
    await userEvent.keyboard('{ArrowRight}{ArrowRight}');
    await act(async () => { await vi.advanceTimersByTimeAsync(0); });
    // a pawn, knight, bishop, queen and king move; squares reached twice get one dot
    expect(lastBoard().reach).toHaveLength(18);
    expect(c.calls.filter((x) => x.startsWith('legalMoves:')).pop()).toBe('legalMoves:rnbqkbnr/pppp1ppp/8/4p3/4P3/8/PPPP1PPP/RNBQKBNR');
  });

  it('asks the engine only after the position has stayed for 300 ms, and shows a spinner meanwhile', async () => {
    const c = await open(client({ mapMs: 2000 }));
    press('m');
    await wait(MAP_WAIT_MS - 50);
    expect(mapCalls(c)).toEqual([]);
    expect(screen.queryByTestId('map-spinner')).toBeNull();
    await wait(100);
    expect(mapCalls(c)).toHaveLength(1);
    expect(screen.getByTestId('map-spinner')).toHaveTextContent('Scoring every move');
    await wait(2100);
    expect(screen.queryByTestId('map-spinner')).toBeNull();
  });

  it('stepping quickly through five positions asks for none of them, then for the last one only', async () => {
    const c = await open();
    press('m');
    for (let i = 0; i < 5; i += 1) {
      await userEvent.keyboard('{ArrowRight}');
      await wait(100);
    }
    expect(mapCalls(c)).toEqual([]);
    expect(c.calls).not.toContain('cancelMoveMap');
    await wait(MAP_WAIT_MS);
    expect(mapCalls(c)).toHaveLength(1);
    expect(mapCalls(c)[0]).toContain('r1bqkbnr/pppp1ppp/2n5/1B2p3/4P3/5N2/PPPP1PPP/RNBQK2R b KQkq -:5');
  });

  it('stops the search when the person moves on, or turns the map off', async () => {
    const c = await open(client({ mapMs: 5000 }));
    press('m');
    await wait(MAP_WAIT_MS + 50);
    expect(mapCalls(c)).toHaveLength(1);
    await userEvent.keyboard('{ArrowRight}');
    expect(c.calls.filter((x) => x === 'cancelMoveMap')).toHaveLength(1);
    await wait(MAP_WAIT_MS + 50);
    expect(mapCalls(c)).toHaveLength(2);
    press('m');
    expect(c.calls.filter((x) => x === 'cancelMoveMap')).toHaveLength(2);
  });
});

describe('the move map: ready and cached', () => {
  async function ready() {
    const c = await open();
    press('m');
    await wait(MAP_WAIT_MS + 50);
    await wait(10);
    return c;
  }

  it('colours the targets of a clicked piece with the grade each move would get, and frames the piece', async () => {
    await ready();
    await click('e2');
    expect(lastBoard().selected).toBe('e2');
    // the fixture grades moves in list order: e2e3 is Best; e2e4 is the move that was played (Brilliant chip)
    expect(lastBoard().targets).toEqual([
      { square: 'e3', grade: 'best' },
      { square: 'e4', grade: 'brilliant' },
    ]);
    expect(screen.getAllByTestId('target-mark')).toHaveLength(2);
    // the squares that have a colour have no dot on top
    expect(lastBoard().reach.map((d) => d.square).sort()).toEqual([]);
  });

  it('the played move takes its chip grade; every other move takes the map grade', async () => {
    await ready();
    await click('d2');
    // d2d3 is index 6 (great), d2d4 index 7 (miss), neither was played
    expect(lastBoard().targets).toEqual([
      { square: 'd3', grade: 'great' },
      { square: 'd4', grade: 'miss' },
    ]);
  });

  it('shows the words and the numbers on hover, and clears them when the pointer leaves', async () => {
    await ready();
    await click('b1');
    await hover('c3');
    const text = screen.getByTestId('map-hover').textContent ?? '';
    expect(text).toContain('Nc3');
    // the backend's sentence: what the best move keeps and what this one keeps
    expect(text).toMatch(/Nc3: \w+\. (The best move keeps \d+%, this one \d+% \(-\d+\.\d\)\.|It keeps \d+%\.)/);
    await hover('h8');
    expect(screen.getByTestId('map-hover')).toHaveTextContent('Point at a coloured square');
  });

  it('clicking the piece again, or an empty square, clears the choice', async () => {
    await ready();
    await click('g1');
    expect(lastBoard().selected).toBe('g1');
    await click('g1');
    expect(lastBoard().selected).toBeNull();
    await click('g1');
    await click('e5');
    expect(lastBoard().selected).toBeNull();
    expect(lastBoard().targets).toEqual([]);
  });

  it('forgets the clicked piece when the position changes', async () => {
    await ready();
    await click('g1');
    await userEvent.keyboard('{ArrowRight}');
    expect(lastBoard().selected).toBeNull();
    expect(lastBoard().targets).toEqual([]);
  });

  it('shows the dots of one piece while the map is still loading, uncoloured', async () => {
    const c = await open(client({ mapMs: 3000 }));
    press('m');
    await wait(MAP_WAIT_MS + 50);
    await click('b1');
    expect(screen.getByTestId('map-spinner')).toBeInTheDocument();
    expect(lastBoard().reach.map((d) => d.square).sort()).toEqual(['a3', 'c3']);
    expect(lastBoard().targets).toEqual([]);
    expect(mapCalls(c)).toHaveLength(1);
  });

  it('says ready after a search and cached when the map comes from memory or the saved maps', async () => {
    const c = await ready();
    expect(screen.getByTestId('map-hover')).toHaveAttribute('data-state', 'ready');
    await userEvent.keyboard('{ArrowRight}');
    await wait(MAP_WAIT_MS + 50);
    await userEvent.keyboard('{ArrowLeft}');
    expect(screen.getByTestId('map-hover')).toHaveAttribute('data-state', 'cached');
    // a position the backend had saved in an earlier session: cached after the one request
    await userEvent.keyboard('{ArrowRight}{ArrowRight}');
    await wait(MAP_WAIT_MS + 50);
    expect(screen.getByTestId('map-hover')).toHaveAttribute('data-state', 'ready');
    expect(mapCalls(c)).toHaveLength(3);
  });

  it('says cached, not ready, when a quick step forward and back returns to a position seen before', async () => {
    const c = await ready();
    expect(screen.getByTestId('map-hover')).toHaveAttribute('data-state', 'ready');
    // back inside the wait: the new position never asked, so the old answer must not come back
    await userEvent.keyboard('{ArrowRight}{ArrowLeft}');
    expect(screen.getByTestId('map-hover')).toHaveAttribute('data-state', 'cached');
    expect(mapCalls(c)).toHaveLength(1);
  });

  it('shows what the backend said when it answers from its saved maps', async () => {
    const c = client();
    const real = c.moveMap.bind(c);
    c.moveMap = async (fen, context) => ({ ...(await real(fen, context)), cached: true });
    await open(c);
    press('m');
    await wait(MAP_WAIT_MS + 50);
    await wait(10);
    expect(screen.getByTestId('map-hover')).toHaveAttribute('data-state', 'cached');
  });

  it('answers a position seen before at once, with no wait, no spinner and no new request', async () => {
    const c = await ready();
    await userEvent.keyboard('{ArrowRight}');
    await wait(MAP_WAIT_MS + 50);
    expect(mapCalls(c)).toHaveLength(2);
    await userEvent.keyboard('{ArrowLeft}');
    await click('e2');
    // no timers advanced: the map is there already
    expect(screen.queryByTestId('map-spinner')).toBeNull();
    expect(lastBoard().targets).toHaveLength(2);
    expect(mapCalls(c)).toHaveLength(2);
  });
});

describe('the move map: error', () => {
  it('says what went wrong, keeps the dots, and tries again on request', async () => {
    const c = client({ fail: { moveMap: { code: 'engine_failed', message: 'The chess engine (Stockfish) did not work.' } } });
    await open(c);
    press('m');
    await wait(MAP_WAIT_MS + 50);
    await wait(10);
    expect(screen.getByTestId('map-error')).toHaveTextContent('The chess engine (Stockfish) did not work.');
    expect(lastBoard().reach).toHaveLength(16);
    expect(mapCalls(c)).toHaveLength(1);
    await click('e2');
    expect(lastBoard().targets).toEqual([]);
    fireEvent.click(screen.getByRole('button', { name: 'Try again' }));
    await wait(MAP_WAIT_MS + 50);
    expect(mapCalls(c)).toHaveLength(2);
  });

  it('does not show a search the person moved on from as a problem, but does show one stopped from outside', async () => {
    const c = client({ mapMs: 5000 });
    await open(c);
    press('m');
    await wait(MAP_WAIT_MS + 50);
    await userEvent.keyboard('{ArrowRight}');
    expect(screen.queryByTestId('map-error')).toBeNull();
    const outside = client();
    outside.moveMap = () => Promise.reject({ code: 'cancelled', message: 'The move map was stopped.' });
    renderApp(outside, GAME);
    await screen.findAllByRole('heading', { name: /vs/ });
    await wait(MAP_WAIT_MS + 50);
    await wait(10);
    expect(screen.getAllByTestId('map-error').at(-1)).toHaveTextContent('stopped');
  });
});

describe('the move map is only on the review', () => {
  it('has no button on the puzzles screen', async () => {
    renderApp(client(), '/puzzles');
    await screen.findAllByRole('heading');
    expect(screen.queryByRole('button', { name: /Move map/ })).toBeNull();
  });
});

describe('reachDots', () => {
  it('rings a square a move captures on and dots the others, once each', async () => {
    const { reachDots, canMoveFrom } = await import('./MoveMapLayer');
    const legal = [
      { uci: 'g1f3', san: 'Nf3' },
      { uci: 'e4d5', san: 'exd5' },
      { uci: 'd4d5', san: 'd5' },
      { uci: 'c3d5', san: 'Nxd5' },
    ];
    expect(reachDots(legal, null)).toEqual([
      { square: 'f3', capture: false },
      { square: 'd5', capture: true },
    ]);
    expect(reachDots(legal, 'd4')).toEqual([{ square: 'd5', capture: false }]);
    expect(canMoveFrom(legal, 'g1')).toBe(true);
    expect(canMoveFrom(legal, 'h8')).toBe(false);
  });
});
