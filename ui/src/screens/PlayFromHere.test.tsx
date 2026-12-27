import { screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { FakeClient, sampleGames, savedSettings } from '../api/fake';
import { boards, lastBoard } from '../board/fakeBoard';
import { renderApp } from '../test-utils';

const client = () => new FakeClient({ settings: savedSettings(), games: sampleGames(12), analysed: true });

beforeEach(() => {
  boards.length = 0;
});

/** From any screen: open the first game of the list, step two moves in, and press Play from here. */
async function playFromHereInAnOldGame() {
  await userEvent.click(screen.getByRole('link', { name: 'Games' }));
  const list = await screen.findByRole('list', { name: 'Your games' });
  await userEvent.click(within(list).getAllByRole('link', { name: /against/i })[0] as HTMLElement);
  await screen.findByRole('group', { name: 'Moves' });
  await userEvent.click(screen.getByRole('button', { name: 'One move on' }));
  await userEvent.click(screen.getByRole('button', { name: 'One move on' }));
  const fen = lastBoard().fen;
  await userEvent.click(screen.getByRole('button', { name: 'Play from here' }));
  return fen;
}

describe('Play from here (Step 10aw)', () => {
  it('S10aw-1: with a drill left open, Play from here shows the New game panel with the clicked position, not the drill', async () => {
    const c = client();
    renderApp(c, '/play');
    await userEvent.click(await screen.findByRole('button', { name: /the drill vs loosepawn_rk/ }));
    await screen.findByTestId('drill-goal');

    const fen = await playFromHereInAnOldGame();

    const panel = await screen.findByRole('region', { name: 'New game' });
    expect(screen.queryByTestId('drill-goal')).toBeNull();
    expect(within(panel).getByRole('heading', { name: /^Play on from move/ })).toBeInTheDocument();
    // the panel shows that position, and Start plays it
    expect(within(panel).getByTestId('from-position')).toHaveAttribute('data-fen', fen);
    await userEvent.click(within(panel).getByRole('button', { name: 'Start game' }));
    await screen.findByRole('group', { name: 'Moves' });
    expect((await c.playState())?.start_fen).toBe(fen);
  });
});
