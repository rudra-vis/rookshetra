import { fireEvent, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';
import { FakeClient, sampleGames, savedSettings } from '../api/fake';
import { renderApp } from '../test-utils';

const ready = () => new FakeClient({ settings: savedSettings(), games: sampleGames(12), analysed: true, puzzles: 'due' });

async function check(move: string) {
  if (screen.queryByLabelText('Your move') === null) {
    await userEvent.click(screen.getByRole('button', { name: 'Type a move' }));
  }
  await userEvent.clear(screen.getByLabelText('Your move'));
  await userEvent.type(screen.getByLabelText('Your move'), move);
  await userEvent.click(screen.getByRole('button', { name: 'Play' }));
}

describe('Practice (Step 10aq)', () => {
  it('S10aq-12: the hub lists the five themes with solved counts per band and says it is practice only', async () => {
    renderApp(ready(), '/puzzles');
    const section = await screen.findByRole('region', { name: 'Train this theme' });
    expect(within(section).getByText(/never due and do not count in your numbers/)).toBeInTheDocument();
    for (const label of ['Fork', 'Pin', 'Hanging piece', 'Back-rank mate', 'Mate in 1-3']) {
      expect(within(section).getByRole('link', { name: new RegExp(`^${label}`) })).toBeInTheDocument();
    }
    // the band he practises in now, with how many he solved there
    expect(within(section).getAllByText('0 of 300')).toHaveLength(5);
  });

  it('S10aq-12: the section is there with no puzzles of your own too', async () => {
    renderApp(new FakeClient({ settings: savedSettings(), games: sampleGames(3) }), '/puzzles');
    expect(await screen.findByRole('heading', { name: 'No puzzles yet' })).toBeInTheDocument();
    expect(await screen.findByRole('region', { name: 'Train this theme' })).toBeInTheDocument();
  });

  it('S10aq-12: a theme opens a Lichess puzzle with its source line, judged by the listed move', async () => {
    const client = ready();
    renderApp(client, '/puzzles');
    await userEvent.click(await screen.findByRole('link', { name: /^Fork/ }));
    expect(await screen.findByRole('heading', { name: 'Find the best move' })).toBeInTheDocument();
    expect(screen.getByText('Train Fork')).toBeInTheDocument();
    expect(screen.getByText(/From the Lichess puzzle database, puzzle 0aBcD/)).toBeInTheDocument();
    expect(screen.getByText(/never changes your schedule or your numbers/)).toBeInTheDocument();
    await check('Nc3');
    expect(await screen.findByText(/Not quite: Nc3 is not the move/)).toBeInTheDocument();
    expect(screen.getByText('2 tries')).toBeInTheDocument();
    await check('d4');
    expect(await screen.findByText('Correct. d4 is the move.')).toBeInTheDocument();
    expect(client.practiceAnswers).toEqual(['0aBcD:fork:true']);
    // the next one comes from the same theme
    await userEvent.click(screen.getByRole('button', { name: 'Next puzzle' }));
    await waitFor(() => expect(screen.getByText(/puzzle 1eFgH/)).toBeInTheDocument());
  });

  it('S10aq-12: three wrong answers end the puzzle as failed, and the answer can be shown', async () => {
    const client = ready();
    renderApp(client, '/practice/pin/0aBcD');
    expect(await screen.findByRole('heading', { name: 'Find the best move' })).toBeInTheDocument();
    await check('Nc3');
    await check('d3');
    await check('Bc4');
    expect(await screen.findByText(/Not this time. The move was d4/)).toBeInTheDocument();
    expect(client.practiceAnswers).toEqual(['0aBcD:pin:false']);
    await userEvent.click(screen.getByRole('button', { name: 'The answer' }));
    expect(await screen.findByText(/The best move is/)).toHaveTextContent('d4');
  });

  it('S10aq-10: an own puzzle with a theme shows More like this when it is over; one without a theme shows none', async () => {
    renderApp(ready(), '/puzzles/1');
    await screen.findByRole('heading', { name: 'Find the best move' });
    await check('d4');
    const more = await screen.findByRole('link', { name: 'More like this' });
    expect(more).toHaveAttribute('href', '/practice/fork');
  });

  it('S10aq-10: a puzzle with no theme gets no More like this', async () => {
    renderApp(ready(), '/puzzles/2');
    await screen.findByRole('heading', { name: 'Find the best move' });
    await check('Bxc6');
    await screen.findByText(/Correct/);
    await waitFor(() => expect(screen.getByRole('link', { name: 'See it in your game' })).toBeInTheDocument());
    expect(screen.queryByRole('link', { name: 'More like this' })).toBeNull();
  });

  it('S10aq-7: pressing Check my move twice at once saves one answer, not two', async () => {
    const client = ready();
    renderApp(client, '/practice/fork/0aBcD');
    await screen.findByRole('heading', { name: 'Find the best move' });
    await userEvent.click(screen.getByRole('button', { name: 'Type a move' }));
    await userEvent.type(screen.getByLabelText('Your move'), 'd4');
    const form = screen.getByLabelText('Your move').closest('form');
    expect(form).not.toBeNull();
    // two submits in the same tick, before the screen has drawn its "busy" state
    fireEvent.submit(form as HTMLFormElement);
    fireEvent.submit(form as HTMLFormElement);
    expect(await screen.findByText('Correct. d4 is the move.')).toBeInTheDocument();
    await waitFor(() => expect(client.practiceAnswers).toHaveLength(1));
  });
});
