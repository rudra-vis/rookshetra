// The Rookshetra banner (Step 10bs): on the three moments something was won, and on no other.
import { act, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter } from 'react-router';
import { describe, expect, it } from 'vitest';
import { FakeClient, sampleGames, savedSettings } from '../api/fake';
import { sampleToday } from '../api/fixtures';
import { lastBoard } from '../board/fakeBoard';
import { SessionDone } from '../screens/Today';
import { renderApp, withOverrides } from '../test-utils';

const ready = () => new FakeClient({ settings: savedSettings(), games: sampleGames(12), analysed: true, puzzles: 'due' });

async function answer(move: string) {
  await screen.findByRole('heading', { name: 'Find the best move' });
  await again(move);
}

async function again(move: string) {
  if (screen.queryByLabelText('Your move') === null) {
    await userEvent.click(screen.getByRole('button', { name: 'Type a move' }));
  }
  await userEvent.clear(screen.getByLabelText('Your move'));
  await userEvent.type(screen.getByLabelText('Your move'), move);
  await userEvent.click(screen.getByRole('button', { name: 'Play' }));
}

const banner = () => screen.queryByTestId('banner');

describe('the banner', () => {
  it("S10bs-5: it hangs on the card that ends the day's training", () => {
    render(
      <MemoryRouter>
        <SessionDone summary="7 reviews, 5 new puzzles, 1 game" />
      </MemoryRouter>,
    );
    expect(screen.getByRole('heading', { name: 'Done for today' })).toBeInTheDocument();
    expect(banner()).toHaveClass('banner');
  });

  it('S10bs-6: it takes the place of the board when the puzzles of the day are done, not before', async () => {
    const day = { ...sampleToday(false), steps: [], new_puzzles: { key: '', line: '', ids: [1], done: 0, goal: '' } };
    const client = () => withOverrides(ready(), { todayPage: () => Promise.resolve(day) });
    const open = renderApp(client(), '/puzzles');
    await within(await screen.findByRole('region', { name: 'The next puzzle' })).findByRole('heading', { name: 'White to move' });
    expect(banner()).toBeNull();
    open.unmount();
    renderApp(client(), '/puzzles/1');
    await answer('d4');
    await screen.findByRole('heading', { name: 'Solved' });
    await userEvent.click(within(screen.getByRole('navigation', { name: 'Main' })).getByRole('link', { name: 'Puzzles' }));
    const next = await screen.findByRole('region', { name: 'The next puzzle' });
    expect(await within(next).findByRole('heading', { name: 'All 1 done' })).toBeInTheDocument();
    expect(within(next).getByTestId('banner')).toHaveClass('banner');
  });

  it('S10bs-6: a solved puzzle has it small in the corner; an open one and a missed one do not', async () => {
    const solved = renderApp(ready(), '/puzzles/1');
    await screen.findByRole('heading', { name: 'Find the best move' });
    expect(banner()).toBeNull();
    await answer('d4');
    await screen.findByRole('heading', { name: 'Solved' });
    expect(banner()).toHaveClass('banner-tile');
    solved.unmount();
    renderApp(ready(), '/puzzles/1');
    await answer('Bb5');
    await screen.findByText(/2 tries/);
    await again('Bc4');
    await screen.findByText(/last try/);
    await again('d3');
    await screen.findByText(/This puzzle comes back soon/);
    expect(banner()).toBeNull();
  });

  it('S10bs-6: a solved practice puzzle has it too', async () => {
    renderApp(ready(), '/practice/fork');
    await answer('d4');
    await screen.findByRole('heading', { name: 'Solved' });
    expect(banner()).toHaveClass('banner-tile');
  });

  it('S10bs-4: a game lost by checkmate has none', async () => {
    renderApp(ready(), '/play');
    await userEvent.click(await screen.findByRole('button', { name: 'Start game' }));
    for (const uci of ['f2f3', 'g2g4']) {
      await waitFor(() => expect(lastBoard().input).not.toBeNull());
      await act(async () => {
        await lastBoard().input?.onMove(uci);
      });
    }
    expect(await screen.findByRole('heading', { name: 'You lost' })).toBeInTheDocument();
    expect(screen.getByText(/By checkmate/)).toBeInTheDocument();
    expect(banner()).toBeNull();
    expect(within(document.body).queryByText('You won')).toBeNull();
  });
});
