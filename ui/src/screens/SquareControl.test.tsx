import { act, fireEvent, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { FakeClient, sampleGames, sampleSquareControl, savedSettings } from '../api/fake';
import { START_FEN } from '../api/fixtures';
import { boards, lastBoard } from '../board/fakeBoard';
import { renderApp, resign } from '../test-utils';
import { controlDots, controlText, layerOf, tintOf } from './squareControl';

const client = () => new FakeClient({ settings: savedSettings(), games: sampleGames(12), analysed: true });
const hover = () => screen.getByTestId('control-hover');
const press = (key: string) => fireEvent.keyDown(window, { key });
const pointAt = (square: string | null) => act(() => lastBoard().events?.onHover(square));

beforeEach(() => {
  boards.length = 0;
});

describe('Square control (Step 10ah)', () => {
  it('S10ah-9: tints the squares by who covers them more, rings what can be taken and marks the fixes once', () => {
    const view = sampleSquareControl(START_FEN, 'white');
    const layer = layerOf(view);
    // Step 10ak: a step by the margin, yellow for a tie, nothing where nobody covers it
    expect(layer.tints.filter((t) => t.square === 'a1')).toEqual([{ square: 'a1', who: 'mine', step: 3 }]);
    expect(layer.tints.filter((t) => t.square === 'a8')).toEqual([{ square: 'a8', who: 'theirs', step: 3 }]);
    expect(layer.tints.filter((t) => t.square === 'a4')).toEqual([{ square: 'a4', who: 'tie', step: 1 }]);
    expect(layer.tints.some((t) => t.square === 'a5')).toBe(false);
    expect(layer.rings).toEqual(['g1']);
    expect(layerOf({ ...view, fixes: [...view.fixes, ...view.fixes] }).fixes).toEqual(['f3']);
  });

  it('S10ah-10: the words say the counts, what can be taken and what a fix does', () => {
    const view = sampleSquareControl(START_FEN, 'white');
    expect(controlText(view, null)).toContain('your knight on g1 can be taken');
    expect(controlText(view, 'a1')).toBe('a1: You 3 · Them 0.');
    expect(controlText(view, 'g1')).toBe('g1: You 3 · Them 0. Your knight can be taken.');
    expect(controlText(view, 'f3')).toBe('f3: You 1 · Them 0. Moves the knight to safety.');
    expect(controlText({ ...view, threatened: [] }, null)).toContain('Nothing of yours can be taken');
  });

  it('S10ah-11: a picked piece shows each square as safe or not; a square any promotion loses is not safe', () => {
    const view = { ...sampleSquareControl(START_FEN, 'white'), moves: [{ uci: 'a7a8q', safe: true }, { uci: 'a7a8n', safe: false }, { uci: 'a7b8q', safe: true }] };
    expect(controlDots(view, 'a7')).toEqual([
      { square: 'a8', capture: false, safe: false },
      { square: 'b8', capture: false, safe: true },
    ]);
  });

  it('S10ah-12: in a review C turns the layer on and off, hovering counts, and a clicked piece shows safe squares', async () => {
    const c = client();
    renderApp(c, '/games/10');
    await screen.findByRole('group', { name: 'Moves' });
    // the board is drawn by an effect, a moment after the list shows
    await waitFor(() => expect(boards.length).toBeGreaterThan(0));
    expect(screen.queryByTestId('control-hover')).toBeNull();
    expect(lastBoard().control).toBeNull();
    press('c');
    await waitFor(() => expect(hover()).toHaveAttribute('data-state', 'ready'));
    expect(c.calls.some((call) => call.startsWith('squareControl:'))).toBe(true);
    await waitFor(() => expect(lastBoard().control?.rings).toHaveLength(1));
    await waitFor(() => expect(lastBoard().events).not.toBeNull());
    pointAt('a1');
    expect(hover()).toHaveTextContent('a1: You');
    act(() => lastBoard().events?.onClick('g1'));
    await waitFor(() => expect(lastBoard().reach.length).toBeGreaterThan(0));
    expect(lastBoard().reach.every((d) => d.safe !== undefined)).toBe(true);
    expect(screen.getByRole('button', { name: 'Control' })).toHaveAttribute('aria-pressed', 'true');
    await userEvent.click(screen.getByRole('button', { name: 'Control' }));
    expect(screen.queryByTestId('control-hover')).toBeNull();
    expect(lastBoard().control).toBeNull();
    expect(lastBoard().reach).toEqual([]);
  });

  it('S10ah-13: in Explore the layer follows the position and the dragged piece shows safe squares', async () => {
    renderApp(client(), `/explore?${new URLSearchParams({ fen: START_FEN, side: 'white', title: 'Explore', line: 'e2e4' }).toString()}`);
    await screen.findByRole('group', { name: 'Which line' });
    await waitFor(() => expect(boards.length).toBeGreaterThan(0));
    press('c');
    await waitFor(() => expect(hover()).toHaveAttribute('data-state', 'ready'));
    await waitFor(() => expect(lastBoard().input?.safety).toBeDefined());
    await waitFor(() => expect(lastBoard().control?.tints.length).toBeGreaterThan(0));
    press('c');
    await waitFor(() => expect(lastBoard().input?.safety).toBeUndefined());
  });

  it('S10ah-14: it is a helper in Play: shown in Full, not shown in None until the game ends', async () => {
    const c = client();
    renderApp(c, '/play');
    await userEvent.click(within(await screen.findByRole('group', { name: 'Assist' })).getByRole('button', { name: 'None' }));
    await userEvent.click(screen.getByRole('button', { name: 'Start game' }));
    await screen.findByRole('group', { name: 'Moves' });
    // Step 10ak: a level hides what it leaves out
    expect(screen.queryByRole('button', { name: /^Control/ })).toBeNull();
    press('c');
    expect(screen.queryByTestId('control-hover')).toBeNull();
    expect(c.calls.some((call) => call.startsWith('squareControl:'))).toBe(false);
    // the backend refuses it on the live game's position, whoever asks
    await expect(c.squareControl(START_FEN, 'white')).rejects.toMatchObject({ error: { code: 'helper_off' } });
    await resign();
    expect(await screen.findByRole('heading', { name: 'You lost' })).toBeInTheDocument();
    press('c');
    await waitFor(() => expect(hover()).toHaveAttribute('data-state', 'ready'));
    expect(screen.getByRole('button', { name: /^Control/ })).toHaveAttribute('aria-pressed', 'true');
  });

  it('S10ak-27: the fake refuses only the live position, and the review of another game keeps the layer', async () => {
    const c = client();
    await c.playNew({ fen: null, color: 'white', level: 9, assist: 'none', custom: [], clock: null, book_line: null });
    // one move each, so the live position is not the start a review opens on
    const live = await c.playMove('f2f3');
    // the live position, also with other move counters: refused, with the words
    await expect(c.squareControl(live.fen, 'white')).rejects.toMatchObject({
      error: { code: 'helper_off', message: 'This is the position of your game in progress in Play (level None).' },
    });
    await expect(c.moveMap(`${live.fen.split(' ').slice(0, 4).join(' ')} 9 30`)).rejects.toMatchObject({ error: { code: 'helper_off' } });
    await expect(c.openExplore({ fen: live.fen, line: [], played: null, side: 'white', title: 'Explore', history: null })).rejects.toMatchObject({ error: { code: 'helper_off' } });
    // another position answers
    await expect(c.squareControl('rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1', 'black')).resolves.toBeDefined();
    renderApp(c, '/games/10');
    await screen.findByRole('group', { name: 'Moves' });
    // the board and the keys are hooked up by effects, a moment after the list shows
    await waitFor(() => expect(boards.length).toBeGreaterThan(0));
    press('c');
    await waitFor(() => expect(hover()).toHaveAttribute('data-state', 'ready'));
  });

  it('S10ak-17: the margin gives the tint: three greens, three reds, yellow for a tie, nothing for 0-0', () => {
    expect([1, 2, 3, 5].map((m) => tintOf('e4', m, 0))).toEqual([
      { square: 'e4', who: 'mine', step: 1 },
      { square: 'e4', who: 'mine', step: 2 },
      { square: 'e4', who: 'mine', step: 3 },
      { square: 'e4', who: 'mine', step: 3 },
    ]);
    expect([1, 2, 3, 4].map((m) => tintOf('e4', 1, 1 + m)?.step)).toEqual([1, 2, 3, 3]);
    expect(tintOf('e4', 0, 2)?.who).toBe('theirs');
    expect(tintOf('e4', 2, 2)).toEqual({ square: 'e4', who: 'tie', step: 1 });
    expect(tintOf('e4', 1, 1)?.who).toBe('tie');
    expect(tintOf('e4', 0, 0)).toBeNull();
  });

  it('S10ak-18: with Square control on the board turns plain, and the help line says the colours', async () => {
    renderApp(client(), '/games/10');
    await screen.findByRole('group', { name: 'Moves' });
    await waitFor(() => expect(boards.length).toBeGreaterThan(0));
    const wrap = () => screen.getByTestId('board-wrap');
    expect(wrap()).not.toHaveClass('control-on');
    press('c');
    await waitFor(() => expect(wrap()).toHaveClass('control-on'));
    // S10ak-20: the words
    expect(screen.getByText(/Green: you cover it more\. Yellow: equal\. Red: they do\. Deeper means by more\./)).toBeInTheDocument();
    press('c');
    await waitFor(() => expect(wrap()).not.toHaveClass('control-on'));
  });
});
