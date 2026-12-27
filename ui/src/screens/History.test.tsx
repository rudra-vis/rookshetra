// Step 10am: the screens send the moves that led to a position, so the engine can see a
// repetition in the move map and in an Explore window.
import { act, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import type { ApiClient, ExploreStart, MoveHistory } from '../api/client';
import { FakeClient, sampleGames, savedSettings } from '../api/fake';
import { START_FEN, TEN_GRADES_GAME_ID } from '../api/fixtures';
import { boards, lastBoard } from '../board/fakeBoard';
import { renderApp } from '../test-utils';

const GAME = TEN_GRADES_GAME_ID;
const client = () => new FakeClient({ settings: savedSettings(), games: sampleGames(12), analysed: true });

/** Every move map asked for, with the history sent along. */
function spy(fake: FakeClient) {
  // seen as the interface, whose methods take every argument the screens may send
  const c: ApiClient = fake;
  const maps: { fen: string; history: MoveHistory | undefined }[] = [];
  const windows: ExploreStart[] = [];
  const map = c.moveMap.bind(c);
  c.moveMap = (fen, context, history) => {
    maps.push({ fen, history });
    return map(fen, context, history);
  };
  const open = c.openExplore.bind(c);
  c.openExplore = (start) => {
    windows.push(start);
    return open(start);
  };
  return { maps, windows };
}

const last = <T,>(list: T[]): T | undefined => list[list.length - 1];

beforeEach(() => {
  boards.length = 0;
  localStorage.clear();
});

describe('the moves that led to a position (Step 10am)', () => {
  it('S10am-9: the review’s map sends the game’s moves up to the position shown', async () => {
    const c = client();
    const { maps, windows } = spy(c);
    renderApp(c, `/games/${String(GAME)}?move=2`);
    await screen.findByRole('heading', { name: /vs/ });
    await userEvent.keyboard('m');
    await waitFor(() => expect(maps.length).toBeGreaterThan(0));
    const review = await c.reviewGame(GAME);
    const moves = review.moves.slice(0, 2).map((m) => m.uci);
    expect(last(maps)?.history).toEqual({ start: review.start_fen, moves });
    // Explore opens the position before the card's move: one move led there
    await userEvent.keyboard('e');
    await waitFor(() => expect(windows).toHaveLength(1));
    expect(windows[0]?.history).toEqual({ start: review.start_fen, moves: moves.slice(0, 1) });
  });

  it('S10am-9: an Explore window sends the game’s moves followed by its own', async () => {
    const c = client();
    const { maps } = spy(c);
    const q = new URLSearchParams({ fen: START_FEN, side: 'white', title: 'Explore', line: 'e2e4,e7e5,g1f3', start: START_FEN, moves: 'g1f3,g8f6,f3g1,f6g8' });
    renderApp(c, `/explore?${q.toString()}`);
    await screen.findByRole('group', { name: 'Which line' });
    await waitFor(() => expect(maps.length).toBeGreaterThan(0));
    const before = ['g1f3', 'g8f6', 'f3g1', 'f6g8'];
    expect(last(maps)?.history).toEqual({ start: START_FEN, moves: before });
    await userEvent.click(screen.getByRole('button', { name: 'One move on' }));
    await userEvent.click(screen.getByRole('button', { name: 'One move on' }));
    // two steps in: the card scores the position before the last step
    await waitFor(() => expect(last(maps)?.history).toEqual({ start: START_FEN, moves: [...before, 'e2e4'] }));
    // the map of the position on the board has both steps
    await userEvent.keyboard('m');
    await waitFor(() => expect(last(maps)?.history).toEqual({ start: START_FEN, moves: [...before, 'e2e4', 'e7e5'] }));
  });

  it('S10am-9: without a game, an Explore window’s history starts at its own position', async () => {
    const c = client();
    const { maps } = spy(c);
    renderApp(c, `/explore?${new URLSearchParams({ fen: START_FEN, side: 'white', title: 'Explore', line: 'e2e4' }).toString()}`);
    await screen.findByRole('group', { name: 'Which line' });
    await waitFor(() => expect(last(maps)?.history).toEqual({ start: START_FEN, moves: [] }));
  });

  it('S10am-8: Play’s map and Explore send the game’s moves', async () => {
    const c = client();
    const { maps, windows } = spy(c);
    renderApp(c, '/play');
    await screen.findByRole('region', { name: 'New game' });
    await userEvent.click(screen.getByRole('button', { name: 'White' }));
    await userEvent.click(within(screen.getByRole('group', { name: 'Assist' })).getByRole('button', { name: 'Full' }));
    await userEvent.click(screen.getByRole('button', { name: 'Start game' }));
    await screen.findByRole('group', { name: 'Moves' });
    await waitFor(() => expect(lastBoard().input).not.toBeNull());
    await act(async () => {
      await lastBoard().input?.onMove('e2e4');
    });
    await userEvent.click(screen.getByRole('button', { name: 'Move map' }));
    await waitFor(() => expect(last(maps)?.history?.moves.length).toBeGreaterThan(0));
    const game = await c.playState();
    const moves = game?.moves.map((m) => m.uci) ?? [];
    expect(last(maps)?.history).toEqual({ start: game?.start_fen, moves });
    await userEvent.click(screen.getByRole('button', { name: /Explore/ }));
    await waitFor(() => expect(windows).toHaveLength(1));
    expect(windows[0]?.history).toEqual({ start: game?.start_fen, moves });
  });
});
