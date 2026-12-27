// Step 10bi: the cards that were mostly empty say what they are about, and none gives the answer
// away before it is over (S10bi-4 to S10bi-8).
import { screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';
import { FakeClient, sampleGames, savedSettings } from '../api/fake';
import { renderApp } from '../test-utils';

const DRILL_ID = 'black:e2e4 d7d5 e4d5 d8d5 b1c3 d5a5';
const ready = () => new FakeClient({ settings: savedSettings(), games: sampleGames(12), analysed: true, puzzles: 'due' });

const about = () => screen.findByRole('group', { name: 'About this card' });

/** One row of the facts on a card, by its name. */
const row = async (name: string): Promise<string> => {
  const term = within(await about()).getByText(name, { selector: 'dt' });
  return term.nextElementSibling?.textContent ?? '';
};

describe('the puzzle card', () => {
  it('S10bi-4 S10bi-8: says the earlier tries, and the kind of mistake only once it is over', async () => {
    renderApp(ready(), '/puzzles/1');
    expect(await row('Before')).toBe('Not tried yet');
    const card = await about();
    expect(within(card).queryByText('Kind', { selector: 'dt' })).toBeNull();
    // nothing on the card names the move or the line before it is over
    expect(screen.queryByText(/The best move is/)).toBeNull();
    await userEvent.click(screen.getByRole('button', { name: 'The answer' }));
    await screen.findByText(/The best move is/);
    expect(await row('Kind')).not.toBe('');
  });
});

describe('the puzzle card after Try again', () => {
  it('S10bi-4: the try just finished counts as an earlier one', async () => {
    renderApp(ready(), '/puzzles/1');
    expect(await row('Before')).toBe('Not tried yet');
    await userEvent.click(screen.getByRole('button', { name: 'Type a move' }));
    await userEvent.type(screen.getByLabelText('Your move'), 'd4');
    await userEvent.click(screen.getByRole('button', { name: 'Play' }));
    await screen.findByRole('heading', { name: 'Solved' });
    await userEvent.click(screen.getAllByRole('button', { name: 'Try again' })[0] as HTMLElement);
    expect(await row('Before')).toBe('Solved just now');
  });
});

describe('the practice card', () => {
  it('S10bi-5: the pattern, the band and the last answers, and no move before it is over', async () => {
    renderApp(ready(), '/practice/fork/0aBcD');
    expect(await row('Pattern')).toBe('Fork');
    expect(await row('Band')).toBe('399 to 799');
    expect(await row('Last 10')).toBe('No answers yet');
    expect(within(await about()).queryByText(/Nxc7|Nc7/)).toBeNull();
    expect(screen.queryByText(/The best move is/)).toBeNull();
  });
});

describe('the opening drill card', () => {
  it('S10bi-6 S10bi-8: the line, how often it was done and when it comes back, not the better move', async () => {
    renderApp(new FakeClient({ settings: savedSettings(), games: sampleGames(12), analysed: true, drills: 'due' }), `/drill/${encodeURIComponent(DRILL_ID)}`);
    expect(await row('Line')).toBe('Scandinavian Defense, as Black');
    expect(await row('Done')).toBe('Not yet');
    expect(await row('Comes back')).toBe('Today');
    expect(screen.queryByText(/Qd6/)).toBeNull();
  });
});

describe('the play card', () => {
  const start = async (client: FakeClient, foe?: string) => {
    renderApp(client, '/play');
    if (foe !== undefined) {
      await userEvent.click(await screen.findByRole('button', { name: foe }));
    }
    await userEvent.click(await screen.findByRole('button', { name: 'Start game' }));
  };

  it('S10bi-7: says which bot plays and what it was made from', async () => {
    await start(new FakeClient({ settings: savedSettings(), games: sampleGames(12), analysed: true, bots: ['rapid'] }), 'Mid');
    expect(await row('Plays')).toMatch(/^Mid · Rapid bot/);
    expect(await row('Made from')).toBe('your last 100 games, 23 Dec 2026');
  });

  it('S10bi-7: a Stockfish game says its strength is its own', async () => {
    await start(ready(), 'Stockfish');
    expect(await row('Plays')).toMatch(/Level|Stockfish/);
    expect(await row('Made from')).toBe('the chess engine itself, held to that strength');
  });
});
