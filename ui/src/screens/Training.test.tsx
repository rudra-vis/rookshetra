import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { FakeClient, sampleGames, savedSettings } from '../api/fake';
import { PRACTICE_IDS } from '../api/fixtures';
import { boards, lastBoard } from '../board/fakeBoard';
import { renderApp } from '../test-utils';

const client = (more: ConstructorParameters<typeof FakeClient>[0] = {}) =>
  new FakeClient({ settings: savedSettings(), games: sampleGames(12), analysed: true, puzzles: 'due', ...more });

beforeEach(() => {
  boards.length = 0;
});

describe('Training boards (Step 10aw)', () => {
  it("S10aw-10, S10aw-12: a puzzle marks the opponent's move and shows its goal only when asked, without spending a hint", async () => {
    const c = client();
    renderApp(c, '/puzzles/1');
    await screen.findByRole('heading', { name: 'Find the best move' });
    // the board is drawn a moment after the card
    await waitFor(() => expect(lastBoard().lastMove).toEqual({ from: 'b8', to: 'c6' }));
    expect(screen.queryByText(/Get a clear advantage/)).toBeNull();
    await userEvent.click(screen.getByRole('button', { name: 'Goal' }));
    expect(screen.getByTestId('goal')).toHaveTextContent('Goal: Get a clear advantage.');
    expect(c.calls.filter((call) => call.startsWith('puzzleHint'))).toEqual([]);
    expect(lastBoard().hint).toBeNull();
    expect(screen.getByRole('button', { name: 'Hint' })).toBeEnabled();
  });

  it('S10aw-10: after the reply in a longer puzzle, the reply is the marked move', async () => {
    renderApp(client({ puzzles: 'two_move' }), '/puzzles/4');
    await screen.findByRole('heading', { name: 'Find the best move' });
    await waitFor(() => expect(lastBoard().lastMove).toEqual({ from: 'b8', to: 'a8' }));
    await userEvent.click(screen.getByRole('button', { name: 'Type a move' }));
    await userEvent.type(screen.getByLabelText('Your move'), 'Qf7{Enter}');
    await screen.findByText(/Move 2 of 2/);
    expect(lastBoard().lastMove).toEqual({ from: 'a8', to: 'b8' });
  });

  it("S10aw-10, S10aw-12: a practice puzzle marks the opponent's first move and has Show the goal", async () => {
    renderApp(client(), `/practice/fork/${PRACTICE_IDS[0]}`);
    await screen.findByRole('button', { name: 'Goal' });
    await waitFor(() => expect(lastBoard().lastMove).toEqual({ from: 'b8', to: 'c6' }));
    await userEvent.click(screen.getByRole('button', { name: 'Goal' }));
    expect(screen.getByTestId('goal')).toHaveTextContent('Goal: Get a clear advantage.');
  });

  it('S10aw-13, S10bs-13: the endgame drill says what the task is, and marks the move that led there', async () => {
    renderApp(client(), '/play');
    await userEvent.click(await screen.findByRole('button', { name: /the drill vs loosepawn_rk/ }));
    // the card says the goal, where the drill is, whose move it is and what happened in his game
    const goal = await screen.findByTestId('drill-goal');
    expect(goal).toHaveTextContent('You are winning. Finish it.');
    for (const text of ['Move 1 of 50', 'From your game vs loosepawn_rk, 13 Nov 2026.', 'You gave up while it was still winning.', 'You have a rook more.', 'You can give mate with this move.']) {
      expect(screen.getByText(new RegExp(text.replace('.', '\\.')))).toBeInTheDocument();
    }
    // the pieces and the rules are in "How this works"
    await userEvent.click(screen.getByRole('button', { name: 'How this works' }));
    const tour = within(screen.getByRole('complementary', { name: 'How this works' }));
    expect(tour.getByRole('heading', { name: 'This drill' })).toBeInTheDocument();
    for (const text of ['White: king, rook, 3 pawns', 'Black: king, 3 pawns', 'tablebase', 'Converted means you win.']) {
      expect(tour.getByText(new RegExp(text))).toBeInTheDocument();
    }
    expect(lastBoard().lastMove).toEqual({ from: 'g8', to: 'h8' });
  });
});
