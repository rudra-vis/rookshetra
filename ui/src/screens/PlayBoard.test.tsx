// Step 10ax: the board page of Play: the card, "Your moves so far", Resign asking first, the pace button, the hint sentence.
import { act, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { FakeClient, sampleGames, savedSettings } from '../api/fake';
import { boards, lastBoard } from '../board/fakeBoard';
import { renderApp } from '../test-utils';
import { moveLabel, pieceAt } from './PlayBoard';

const client = () => new FakeClient({ settings: savedSettings(), games: sampleGames(12), analysed: true });

async function startGame(c: FakeClient = client()) {
  renderApp(c, '/play');
  await userEvent.click(await screen.findByRole('button', { name: 'Start game' }));
  await screen.findByRole('group', { name: 'Moves' });
  await waitFor(() => expect(lastBoard().input).not.toBeNull());
  return c;
}

beforeEach(() => {
  boards.length = 0;
});

describe('the board page of Play (Step 10ax)', () => {
  it('S10ax-20: names a half-move and the piece on a square', () => {
    expect(moveLabel(1, 'e4')).toBe('1. e4');
    expect(moveLabel(4, 'Nf6')).toBe('2... Nf6');
    const start = 'rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1';
    expect(pieceAt(start, 'g1')).toBe('knight');
    expect(pieceAt(start, 'd8')).toBe('queen');
    expect(pieceAt(start, 'e4')).toBeNull();
  });

  it('S10ax-21: each move of his gets a small square in its grade colour under "Your moves so far"; a press looks back at it', async () => {
    await startGame();
    expect(screen.queryByRole('group', { name: 'Your moves' })).toBeNull();
    await act(async () => {
      await lastBoard().input?.onMove('f2f3');
    });
    const squares = await screen.findByRole('group', { name: 'Your moves' });
    const first = within(squares).getByRole('button', { name: '1. f3, Excellent' });
    await userEvent.click(first);
    expect(screen.getByTestId('looking-back')).toHaveTextContent('Looking at move 1');
    expect(screen.getByRole('button', { name: '1. f3, Excellent' })).toHaveAttribute('aria-current', 'step');
  });

  it('S10ax-22: Resign asks first; Keep playing leaves the game as it was, Resign ends it', async () => {
    const c = await startGame();
    await userEvent.click(screen.getByRole('button', { name: 'Resign' }));
    expect(screen.getByRole('heading', { name: 'Resign this game?' })).toBeInTheDocument();
    expect(c.calls).not.toContain('playResign');
    await userEvent.click(screen.getByRole('button', { name: 'Keep playing' }));
    expect(screen.getByRole('heading', { name: 'Your move' })).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Resign' }));
    await userEvent.keyboard('{Escape}');
    expect(screen.queryByRole('heading', { name: 'Resign this game?' })).toBeNull();
    await userEvent.click(screen.getByRole('button', { name: 'Resign' }));
    await userEvent.click(screen.getAllByRole('button', { name: 'Resign' }).find((b) => !(b as HTMLButtonElement).disabled) as HTMLElement);
    expect(await screen.findByRole('heading', { name: 'You lost' })).toBeInTheDocument();
    expect(c.calls).toContain('playResign');
  });

  it('S10ax-23: the hint says the piece first and the square on the second press', async () => {
    await startGame();
    await userEvent.click(screen.getByRole('button', { name: 'Hint' }));
    const said = await screen.findByTestId('tell');
    expect(said).toHaveTextContent(/^(Pawn|Knight|Bishop|Rook|Queen|King|Piece)?.*Press again for the square\.$|Move the .* on [a-h][1-8]\./);
    await userEvent.click(screen.getByRole('button', { name: 'Hint' }));
    await waitFor(() => expect(screen.getByTestId('tell')).toHaveTextContent(/^\w+ to [a-h][1-8]\.$/));
  });

  it('S10ax-24: the engine’s pace button switches it at any moment and says which it is', async () => {
    const c = await startGame();
    const pace = await screen.findByRole('button', { name: /Takes its time/ });
    await userEvent.click(pace);
    expect(await screen.findByRole('button', { name: /Answers at once/ })).toBeInTheDocument();
    expect((await c.playState())?.pace).toBe(false);
  });

  it('S10ax-25: the list button opens all the moves over the card, and Escape closes it', async () => {
    await startGame();
    await act(async () => {
      await lastBoard().input?.onMove('f2f3');
    });
    await waitFor(() => expect(within(screen.getByRole('group', { name: 'Moves' })).getAllByRole('button')).toHaveLength(2));
    await userEvent.click(screen.getByRole('button', { name: 'All moves' }));
    const all = screen.getByRole('region', { name: 'All moves' });
    expect(within(all).getAllByRole('button').map((b) => b.textContent)).toEqual(expect.arrayContaining(['f3', 'e5']));
    await userEvent.keyboard('{Escape}');
    expect(screen.queryByRole('region', { name: 'All moves' })).toBeNull();
  });
});
