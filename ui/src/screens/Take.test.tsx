// Step 10bq: the pieces taken beside the names, "Can you take it?", and sentences that show
// themselves on the board. Game 96 is 1. e4 e5 2. Nf3 f6 3. Nxe5 fxe5 4. Qh5+ g6 5. Qxe5+ Qe7 6. Qxh8.
import { act, fireEvent, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import type { ApiClient, Trap } from '../api/client';
import { type FakeClient, SCENARIOS } from '../api/fake';
import { FORK_PICTURE, START_FEN, TAKE_GAME_ID, TAKE_TRAP } from '../api/fixtures';
import { boards, lastBoard } from '../board/fakeBoard';
import { renderApp, withOverrides } from '../test-utils';

const take = () => (SCENARIOS['take'] as () => FakeClient)();
const taken = (side: 'w' | 'b') => screen.queryByTestId(`taken-${side}`)?.getAttribute('aria-label') ?? null;
const shownFen = () => lastBoard().fen;
const sentence = () => {
  const [first] = document.querySelectorAll<HTMLElement>('.shows');
  if (!first) {
    throw new Error('no sentence shows itself');
  }
  return first;
};

async function review(move: number, client: ApiClient = take()) {
  renderApp(client, `/games/${String(TAKE_GAME_ID)}?move=${String(move)}`);
  await screen.findByLabelText('This move');
  // the board and the keys are hooked up by effects, a moment after the card shows
  await waitFor(() => expect(boards.length).toBeGreaterThan(0));
  return client;
}

beforeEach(() => {
  boards.length = 0;
});

describe('the pieces taken, in a replay (S10bq-6)', () => {
  it('stand beside the name of who took them, with the lead, and follow the moves', async () => {
    await review(4);
    expect([taken('w'), taken('b')]).toEqual([null, null]);
    fireEvent.keyDown(window, { key: 'ArrowRight' });
    await waitFor(() => expect(taken('w')).toBe('Taken: a pawn. 1 ahead.'));
    expect(taken('b')).toBeNull();
    fireEvent.keyDown(window, { key: 'ArrowRight' });
    await waitFor(() => expect(taken('b')).toBe('Taken: a knight. 2 ahead.'));
    expect(taken('w')).toBe('Taken: a pawn.');
    // the black pawn White took is a black one
    expect(screen.getByTestId('taken-w').querySelector('use')?.getAttribute('href')).toBe('#pc-bp');
  });

  it('follow a move of the line that is pressed, and come back', async () => {
    await review(5);
    const last = within(await screen.findByTestId('trap')).getByRole('button', { name: 'Qxh8' });
    await userEvent.click(last);
    await userEvent.unhover(last);
    expect([taken('w'), taken('b')]).toEqual(['Taken: 2 pawns and a rook. 4 ahead.', 'Taken: a knight.']);
    await userEvent.click(last);
    await userEvent.unhover(last);
    expect([taken('w'), taken('b')]).toEqual(['Taken: a pawn. 1 ahead.', null]);
  });
});

describe('"Can you take it?" on the review card (S10bq-1)', () => {
  it('says why not, with the moves that show it', async () => {
    await review(5);
    const block = await screen.findByTestId('trap');
    expect(block).toHaveTextContent('Can you take the knight? No: fxe5 wins it, but then you lose a pawn and a rook.');
    expect(within(block).getByRole('group', { name: 'Why not' })).toHaveTextContent('3...fxe54.Qh5+g65.Qxe5+Qe76.Qxh8');
    await userEvent.hover(within(block).getByRole('button', { name: 'Qxe5+' }));
    expect(screen.getByLabelText('This move')).toHaveTextContent('5. Qxe5+ attacks your king and your rook on h8.');
  });

  it('a pressed move stands on the board and says what it does', async () => {
    await review(5);
    const block = await screen.findByTestId('trap');
    const before = shownFen();
    const g6 = within(block).getByRole('button', { name: 'g6' });
    await userEvent.click(g6);
    await userEvent.unhover(g6);
    expect(shownFen()).toBe(TAKE_TRAP.steps[2]?.fen);
    expect(screen.getByLabelText('This move')).toHaveTextContent('4... g6 attacks the queen on h5.');
    await userEvent.click(g6);
    await userEvent.unhover(g6);
    expect(shownFen()).toBe(before);
  });

  it('opens Explore where the knight stands, with the line that shows why', async () => {
    const client = (await review(5)) as FakeClient;
    await screen.findByTestId('trap');
    await userEvent.click(screen.getByRole('button', { name: /^Open in Explore: 3\.\.\. fxe5 4\. Qh5\+/ }));
    await waitFor(() => expect(client.explored).toHaveLength(1));
    expect(client.explored[0]).toMatchObject({ fen: TAKE_TRAP.fen, line: TAKE_TRAP.line_uci, played: null, history: { start: START_FEN, moves: ['e2e4', 'e7e5', 'g1f3', 'f7f6', 'f3e5'] } });
  });

  it('S10br-8: after the capture itself its moves stand once, under the reason, and one link opens the line that is looked at', async () => {
    const client = (await review(6)) as FakeClient;
    const after = await screen.findByRole('group', { name: 'What follows' });
    expect(after).toHaveTextContent('4.Qh5+g65.Qxe5+Qe76.Qxh8');
    expect(screen.queryByTestId('trap')).toBeNull();
    const links = () => screen.getAllByRole('button', { name: /^Open in Explore/ }).map((b) => b.getAttribute('aria-label'));
    expect(links()).toEqual(['Open in Explore: 3... Qe7 4. Nf3 d5 5. d3 dxe4 6. dxe4']);
    const g6 = within(after).getByRole('button', { name: 'g6' });
    await userEvent.click(g6);
    expect([taken('w'), taken('b')]).toEqual(['Taken: a pawn.', 'Taken: a knight. 2 ahead.']);
    expect(links()).toEqual(['Open in Explore: 4. Qh5+ g6 5. Qxe5+ Qe7 6. Qxh8']);
    await userEvent.click(screen.getByRole('button', { name: /^Open in Explore/ }));
    await waitFor(() => expect(client.explored).toHaveLength(1));
    expect(client.explored[0]).toMatchObject({ fen: TAKE_TRAP.fen, line: TAKE_TRAP.line_uci, played: 'f6e5' });
  });

  it('asks about the move on the card first, and once for each', async () => {
    const asked: number[] = [];
    const base = take();
    const found = await base.reviewGame(TAKE_GAME_ID);
    const all = { ...found, moves: found.moves.map((m) => ({ ...m, asks: m.ply < 6 })) };
    await review(5, withOverrides(base, { reviewGame: () => Promise.resolve(all), canTake: (_id, ply) => (asked.push(ply), Promise.resolve(null)) }));
    await waitFor(() => expect(asked).toHaveLength(6));
    expect(asked).toEqual([4, 5, 0, 1, 2, 3]);
    expect(screen.queryByTestId('trap')).toBeNull();
  });

  it('an engine that fails leaves the card as it was', async () => {
    const calls: number[] = [];
    await review(5, withOverrides(take(), { canTake: (_id, ply) => (calls.push(ply), Promise.reject<Trap>(new Error('no engine'))) }));
    await waitFor(() => expect(calls).toEqual([4]));
    expect(screen.queryByTestId('trap')).toBeNull();
    expect(screen.queryByRole('alert')).toBeNull();
    expect(screen.getByLabelText('This move')).toHaveTextContent('3. Nxe5');
  });
});

describe('a sentence shows what it means on the board (S10bq-5)', () => {
  it('in a review: the fork with an arrow to each piece, while it is pointed at', async () => {
    await review(9);
    const board = lastBoard();
    expect(board.points).toEqual([]);
    await userEvent.hover(sentence());
    expect(board.points).toEqual(FORK_PICTURE.arrows);
    expect(shownFen()).toBe(FORK_PICTURE.fen);
    await userEvent.unhover(sentence());
    expect(board.points).toEqual([]);
  });

  it('from the keyboard, and Escape puts the game back', async () => {
    await review(9);
    const s = sentence();
    expect(s).toHaveAttribute('role', 'button');
    fireEvent.keyDown(s, { key: 'Enter' });
    expect(lastBoard().points).toEqual(FORK_PICTURE.arrows);
    fireEvent.keyDown(s, { key: 'Escape' });
    expect(lastBoard().points).toEqual([]);
  });

  it('a step to another move takes the picture away', async () => {
    await review(9);
    await userEvent.hover(sentence());
    fireEvent.keyDown(window, { key: 'ArrowRight' });
    await waitFor(() => expect(lastBoard().points).toEqual([]));
  });

  it('in a live game: the position right after the move, the pieces taken in it, and no moves meanwhile', async () => {
    renderApp(take(), '/play');
    await userEvent.click(await screen.findByRole('button', { name: 'White' }));
    await userEvent.click(screen.getByRole('button', { name: 'Start game' }));
    await waitFor(() => expect(lastBoard().input).not.toBeNull());
    await act(async () => {
      await lastBoard().input?.onMove('e2e4');
    });
    await waitFor(() => expect(document.querySelector('.shows')).not.toBeNull());
    const now = shownFen();
    expect(sentence()).toHaveTextContent('e4 threatens the knight on d5.');
    // the second sentence has no picture: it is only its words
    expect(document.querySelectorAll('.shows')).toHaveLength(1);
    expect(document.querySelector('.said')).toHaveTextContent('It lets Black play Nf6');
    await userEvent.hover(sentence());
    expect(shownFen()).toContain('3n4/4P3');
    expect(lastBoard().points).toEqual([{ from: 'e4', to: 'd5' }]);
    expect(lastBoard().input).toBeNull();
    await userEvent.unhover(sentence());
    expect(shownFen()).toBe(now);
    await waitFor(() => expect(lastBoard().input).not.toBeNull());
  });

  it('in Explore, whose card says why a weak move is weak', async () => {
    const q = new URLSearchParams({ fen: TAKE_TRAP.fen, side: 'black', title: 'Explore', line: 'f6e5,d1h5', start: START_FEN, moves: 'e2e4,e7e5,g1f3,f7f6,f3e5' });
    renderApp(take(), `/explore?${q.toString()}`);
    await screen.findByRole('group', { name: 'Which line' });
    expect([taken('w'), taken('b')]).toEqual(['Taken: a pawn. 1 ahead.', null]);
    await userEvent.click(screen.getByRole('button', { name: 'One move on' }));
    await waitFor(() => expect(screen.getByLabelText('This move')).toHaveTextContent('fxe5 takes the knight, but then Black loses a pawn and a rook.'));
    expect(taken('b')).toBe('Taken: a knight. 2 ahead.');
    await userEvent.hover(sentence());
    expect(shownFen()).toBe('rnb1kbnQ/ppppq2p/6p1/8/4P3/8/PPPP1PPP/RNB1KB1R b KQq - 0 6');
    expect(taken('w')).toBe('Taken: 2 pawns and a rook. 4 ahead.');
  });
});
