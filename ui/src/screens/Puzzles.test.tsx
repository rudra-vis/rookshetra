import { act, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { ApiFailure } from '../api/client';
import { FakeClient, sampleGames, savedSettings } from '../api/fake';
import { sampleToday } from '../api/fixtures';
import { resetSession } from './session';
import { lastBoard } from '../board/fakeBoard';
import { choose, renderApp, withOverrides } from '../test-utils';

const BROKEN = { code: 'store_failed', message: 'Cannot read your data: the database is locked.' };
const ready = (puzzles: 'due' | 'later' = 'due') => new FakeClient({ settings: savedSettings(), games: sampleGames(12), analysed: true, puzzles });

/** Opens the typed-move box when it is closed (Step 10m: the board is the way in, the box is the other). */
async function check(move: string) {
  if (screen.queryByLabelText('Your move') === null) {
    await userEvent.click(screen.getByRole('button', { name: 'Type a move' }));
  }
  await userEvent.clear(screen.getByLabelText('Your move'));
  await userEvent.type(screen.getByLabelText('Your move'), move);
  await userEvent.click(screen.getByRole('button', { name: 'Play' }));
}

describe('Puzzles: loading, empty, error', () => {
  it('says it is loading', () => {
    renderApp(new FakeClient({ hang: ['listPuzzles'] }), '/puzzles');
    expect(screen.getByRole('status')).toHaveTextContent('Loading your puzzles…');
  });

  it('says there are none yet and points to the games', async () => {
    renderApp(new FakeClient({ settings: savedSettings(), games: sampleGames(3) }), '/puzzles');
    expect(await screen.findByRole('heading', { name: 'No puzzles yet' })).toBeInTheDocument();
    expect(screen.getByRole('link', { name: 'Pick a game to analyse' })).toHaveAttribute('href', '/games');
  });

  it('shows the reason and tries again', async () => {
    let attempts = 0;
    const good = ready();
    const client = withOverrides(good, {
      listPuzzles: () => {
        attempts += 1;
        return attempts === 1 ? Promise.reject(new ApiFailure(BROKEN)) : good.listPuzzles();
      },
    });
    renderApp(client, '/puzzles');
    expect(await screen.findByRole('alert')).toHaveTextContent('database is locked');
    await userEvent.click(screen.getByRole('button', { name: 'Try again' }));
    expect(await screen.findByRole('heading', { name: 'Puzzles' })).toBeInTheDocument();
  });

  it('shows the reason when one puzzle cannot be loaded', async () => {
    const good = ready();
    renderApp(withOverrides(good, { getPuzzle: () => Promise.reject(new ApiFailure(BROKEN)) }), '/puzzles/1');
    expect(await screen.findByRole('alert')).toHaveTextContent('database is locked');
  });
});

describe('Puzzles: solving', () => {
  it('takes legal moves from the backend, never gives the answer away, and hints at the piece', async () => {
    const client = ready();
    renderApp(client, '/puzzles/1');
    await screen.findByRole('heading', { name: 'Find the best move' });
    await waitFor(() => expect(lastBoard().input?.legal.length).toBe(5));
    expect(client.calls).toContain('legalMoves:r1bqkbnr/pppp1ppp/2n5/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R');
    expect(screen.queryByText(/The best move is/)).not.toBeInTheDocument();
    expect(screen.getByText(/This one is due today/)).toBeInTheDocument();
    expect(screen.getByText(/move 3\)/)).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Hint' }));
    expect(await screen.findByText(/look at the piece on/i)).toHaveTextContent('d2');
    expect(lastBoard().hint).toBe('d2');
  });

  it('counts wrong answers, accepts the right one, and offers the next puzzle', async () => {
    renderApp(ready(), '/puzzles/1');
    await screen.findByRole('heading', { name: 'Find the best move' });
    await check('Bb5');
    expect(await screen.findByText('Not quite: Bb5 loses ground. Try again, or ask for a hint.')).toBeInTheDocument();
    expect(screen.getByText('2 tries')).toBeInTheDocument();
    await check('d4');
    expect(await screen.findByText('Correct. d4 is the best move.')).toBeInTheDocument();
    expect(screen.getByText(/You will see this puzzle again tomorrow \(18 Nov 2026\)/)).toBeInTheDocument();
    expect(screen.getByLabelText('Your move')).toBeDisabled();
    expect(screen.getByRole('link', { name: 'See it in your game' })).toHaveAttribute('href', '/games/3?move=5');
    // Next walks the hub's order: the new puzzle 1, then the missed win 3, then the new puzzle 2
    await userEvent.click(screen.getByRole('button', { name: 'Next puzzle' }));
    await waitFor(() => expect(screen.getByRole('button', { name: 'Type a move' })).toBeEnabled());
    await check('O-O');
    await userEvent.click(await screen.findByRole('button', { name: 'Next puzzle' }));
    await waitFor(() => expect(screen.getByRole('button', { name: 'Type a move' })).toBeEnabled());
    await check('Bxc6');
    expect(await screen.findByRole('link', { name: 'Back to the puzzles' })).toHaveAttribute('href', '/puzzles');
  });

  it('takes a move dragged on the board and keeps the piece only when it was right', async () => {
    renderApp(ready(), '/puzzles/1');
    await screen.findByRole('heading', { name: 'Find the best move' });
    await waitFor(() => expect(lastBoard().input).not.toBeNull());
    const input = lastBoard().input;
    if (!input) {
      throw new Error('the board takes no input');
    }
    let kept = true;
    await act(async () => {
      kept = await input.onMove('d2d3');
    });
    expect(kept).toBe(false);
    expect(await screen.findByText(/Not quite: d3 loses ground/)).toBeInTheDocument();
    await act(async () => {
      kept = await input.onMove('d2d4');
    });
    expect(kept).toBe(true);
    expect(await screen.findByText('Correct. d4 is the best move.')).toBeInTheDocument();
    await waitFor(() => expect(lastBoard().input).toBeNull());
  });

  it('does not switch the board input off and on when the screen re-renders', async () => {
    renderApp(ready(), '/puzzles/1');
    await screen.findByRole('heading', { name: 'Find the best move' });
    await waitFor(() => expect(lastBoard().input).not.toBeNull());
    const before = lastBoard().inputCalls;
    await userEvent.click(screen.getByRole('button', { name: 'Type a move' }));
    await userEvent.type(screen.getByLabelText('Your move'), 'Nf');
    expect(lastBoard().inputCalls).toBe(before);
  });

  it('refuses a move that is not legal without counting it', async () => {
    renderApp(ready(), '/puzzles/1');
    await screen.findByRole('heading', { name: 'Find the best move' });
    await check('Qh9');
    const alert = await screen.findByRole('alert');
    expect(alert).toHaveTextContent('not a legal move here');
    expect(alert).not.toHaveTextContent('Something went wrong');
    // not counted: still three tries
    expect(screen.getByText('3 tries')).toBeInTheDocument();
  });

  it('asks for a move before checking an empty box', async () => {
    renderApp(ready(), '/puzzles/1');
    await screen.findByRole('heading', { name: 'Find the best move' });
    await userEvent.click(screen.getByRole('button', { name: 'Type a move' }));
    await userEvent.click(screen.getByRole('button', { name: 'Play' }));
    const alert = await screen.findByRole('alert');
    expect(alert).toHaveTextContent('Type a move first');
    expect(alert).not.toHaveTextContent('Something went wrong');
  });

  it('ends the puzzle after three wrong answers and says it comes back', async () => {
    renderApp(ready(), '/puzzles/1');
    await screen.findByRole('heading', { name: 'Find the best move' });
    await check('Bb5');
    await screen.findByText(/2 tries/);
    await check('Bc4');
    await screen.findByText(/last try/);
    await check('d3');
    expect(await screen.findByText(/This puzzle comes back soon/)).toBeInTheDocument();
    expect(screen.getByLabelText('Your move')).toBeDisabled();
    expect(screen.getByRole('button', { name: 'Play' })).toBeDisabled();
  });

  it('shows the answer and the engine line when asked', async () => {
    renderApp(ready(), '/puzzles/2');
    await screen.findByRole('heading', { name: 'Find the best move' });
    await userEvent.click(screen.getByRole('button', { name: 'The answer' }));
    expect(await screen.findByText(/The best move is/)).toHaveTextContent('Bxc6');
    expect(screen.getByText(/The engine expects: Bxc6 dxc6 Nxe5/)).toBeInTheDocument();
  });

  it('says when a puzzle is practice, and a hint or answer failing shows the reason', async () => {
    const good = ready('later');
    const client = withOverrides(good, {
      puzzleHint: () => Promise.reject(new ApiFailure(BROKEN)),
      puzzleSolution: () => Promise.reject(new ApiFailure(BROKEN)),
    });
    renderApp(client, '/puzzles/1');
    expect(await screen.findByText(/Practice\. It still comes back on 18 Nov 2026\./)).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Hint' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('database is locked');
    await userEvent.click(screen.getByRole('button', { name: 'The answer' }));
    await waitFor(() => expect(screen.getAllByRole('alert')).toHaveLength(1));
    await check('d4');
    expect(await screen.findByText('Correct. d4 is the best move.')).toBeInTheDocument();
    expect(screen.queryByText(/You will see this puzzle again/)).not.toBeInTheDocument();
  });

  it('opens the puzzle named in the address, and says so when it does not exist', async () => {
    renderApp(ready(), '/puzzles/3');
    expect(await screen.findByText(/move 5\)/)).toBeInTheDocument();
  });

  it('says so when the puzzle in the address does not exist', async () => {
    renderApp(ready(), '/puzzles/99');
    expect(await screen.findByRole('alert')).toHaveTextContent('does not exist');
  });

  it('keeps going when the legal moves cannot be loaded, and says why', async () => {
    const client = withOverrides(ready(), { legalMoves: () => Promise.reject(new ApiFailure(BROKEN)) });
    renderApp(client, '/puzzles/1');
    expect(await screen.findByRole('alert')).toHaveTextContent('database is locked');
    expect(lastBoard().input).toBeNull();
  });
});

describe('Board feel on puzzles (Step 10ag)', () => {
  it('S10ag-5: the puzzle board follows the setting for the dots', async () => {
    renderApp(new FakeClient({ settings: { ...savedSettings(), show_legal_moves: false }, games: sampleGames(12), analysed: true, puzzles: 'due' }), '/puzzles/1');
    await screen.findByRole('heading', { name: 'Find the best move' });
    await waitFor(() => expect(lastBoard().input?.showDots).toBe(false));
  });
});

describe('Puzzles of more than one move (Step 10m)', () => {
  const two = () =>
    new FakeClient({ settings: savedSettings(), games: sampleGames(12), analysed: true, puzzles: 'two_move' });

  it('S10m-8: shows the story and how many moves the puzzle takes', async () => {
    renderApp(ready(), '/puzzles/1');
    expect(await screen.findByText(/From your game vs bob, 14 Nov 2023, move 3: you played Bb5 \(Blunder\)\./)).toBeInTheDocument();
    expect(screen.queryByText(/This puzzle takes/)).not.toBeInTheDocument();
  });

  it('S10m-7: the box for typing is closed until Type a move opens it; the board is the first way in', async () => {
    renderApp(ready(), '/puzzles/1');
    await screen.findByRole('heading', { name: 'Find the best move' });
    expect(screen.queryByLabelText('Your move')).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Type a move' }));
    expect(screen.getByLabelText('Your move')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Hint' })).toBeEnabled();
    expect(screen.getByRole('button', { name: 'The answer' })).toBeEnabled();
  });

  it('S10m-3: a right first move shows the app reply and the next position, then the last move ends it', async () => {
    const client = two();
    renderApp(client, '/puzzles/4');
    expect(await screen.findByText(/This puzzle takes 2 moves. Move 1 of 2./)).toBeInTheDocument();
    await check('Qf7');
    expect(await screen.findByText(/Correct. Qf7 keeps the win, and the reply is Kb8. Your move again./)).toBeInTheDocument();
    expect(screen.getByText(/Move 2 of 2./)).toBeInTheDocument();
    // the board shows the position after the app's reply and asks the backend for its moves
    await waitFor(() => expect(lastBoard().fen).toBe('1k6/5Q2/2K5/8/8/8/8/8 w - - 2 22'));
    expect(client.calls).toContain('legalMoves:1k6/5Q2/2K5/8/8/8/8/8');
    // not over yet: nothing scheduled, no next-puzzle button
    expect(screen.queryByRole('button', { name: 'Next puzzle' })).not.toBeInTheDocument();
    expect(screen.queryByText(/You will see this puzzle again/)).not.toBeInTheDocument();
    await check('Qb7#');
    expect(await screen.findByText('Correct. Qb7# is the best move.')).toBeInTheDocument();
    expect(screen.getByText(/You will see this puzzle again tomorrow/)).toBeInTheDocument();
    expect(screen.getByRole('link', { name: 'See it in your game' })).toHaveAttribute('href', '/games/6?move=41');
  });

  it('S10m-3: a wrong second move stays on the second move and counts a try', async () => {
    renderApp(two(), '/puzzles/4');
    await screen.findByRole('heading', { name: 'Find the best move' });
    await check('Qf7');
    await screen.findByText(/Your move again/);
    await check('Qe7');
    expect(await screen.findByText('Not quite: Qe7 loses ground. Try again, or ask for a hint.')).toBeInTheDocument();
    expect(screen.getByText('2 tries')).toBeInTheDocument();
    expect(screen.getByText(/Move 2 of 2./)).toBeInTheDocument();
  });

  it('S10m-7: a hint at the second move names the square of that move', async () => {
    renderApp(two(), '/puzzles/4');
    await screen.findByRole('heading', { name: 'Find the best move' });
    await check('Qf7');
    await screen.findByText(/Your move again/);
    await userEvent.click(screen.getByRole('button', { name: 'Hint' }));
    expect(await screen.findByText(/look at the piece on/i)).toHaveTextContent('f7');
  });

  it('S10m-8: a move dragged on the board plays the same two steps', async () => {
    renderApp(two(), '/puzzles/4');
    await screen.findByRole('heading', { name: 'Find the best move' });
    await waitFor(() => expect(lastBoard().input).not.toBeNull());
    await act(async () => {
      await lastBoard().input?.onMove('f1f7');
    });
    await screen.findByText(/Your move again/);
    await waitFor(() => expect(lastBoard().input?.legal.length).toBe(3));
    await act(async () => {
      await lastBoard().input?.onMove('f7b7');
    });
    expect(await screen.findByText('Correct. Qb7# is the best move.')).toBeInTheDocument();
  });
});

const TEN_FOR = (reviews: number[], fresh: number[]) => ({
  ...sampleToday(false),
  steps: reviews.map((id) => ({ kind: 'review', to: `/puzzles/${String(id)}`, label: 'Puzzle review' })),
  new_puzzles: { key: '', line: '', ids: fresh, done: 0, goal: '' },
});

describe('The puzzle hub (Steps 10n, 10ax)', () => {
  beforeEach(() => resetSession());
  const hub = (extra: ConstructorParameters<typeof FakeClient>[0] = {}) =>
    new FakeClient({ settings: savedSettings(), games: sampleGames(12), analysed: true, puzzles: 'due', ...extra });
  const numbers = () => screen.getByRole('region', { name: 'Your puzzles in numbers' });

  it('S10ax-32: shows the next puzzle on a small board with a way in, and four numbers', async () => {
    renderApp(hub({ firstTry: 62 }), '/puzzles');
    expect(await screen.findByRole('heading', { name: 'Puzzles' })).toBeInTheDocument();
    const next = screen.getByRole('region', { name: 'The next puzzle' });
    expect(within(next).getByRole('heading', { name: 'White to move' })).toBeInTheDocument();
    expect(within(next).getByRole('img', { name: 'The next puzzle, White to move' })).toBeInTheDocument();
    expect(within(next).getByRole('link', { name: 'Solve it' })).toHaveAttribute('href', '/puzzles/1');
    expect(numbers()).toHaveTextContent('62%right the first time');
    expect(numbers()).toHaveTextContent('0solved of 3');
  });

  it('S10ax-32: no percentage before any answer', async () => {
    renderApp(hub(), '/puzzles');
    await screen.findByRole('heading', { name: 'Puzzles' });
    expect(numbers()).toHaveTextContent('–right the first time');
  });

  it('S10n-8: says how long the streak is, or how to start one', async () => {
    renderApp(hub({ streak: 3 }), '/puzzles');
    expect(await screen.findByText('days in a row')).toBeInTheDocument();
    expect(numbers()).toHaveTextContent('3days in a row');
  });

  it('S10n-8: the streak line without a streak invites one answer', async () => {
    renderApp(hub(), '/puzzles');
    expect(await screen.findByText(/Answer a puzzle today to start a streak/)).toBeInTheDocument();
  });

  it('S10n-8: an endgames line links to the drills when any are due, and is absent otherwise', async () => {
    renderApp(hub({ endgamesDue: 2 }), '/puzzles');
    expect(await screen.findByRole('link', { name: '2 endgames' })).toHaveAttribute('href', '/puzzles?all=1&view=endgames');
  });

  it('S10n-8: no endgames line when none are due', async () => {
    renderApp(hub(), '/puzzles');
    await screen.findByRole('heading', { name: 'Puzzles' });
    expect(screen.queryByRole('link', { name: /endgames?$/ })).toBeNull();
  });

  it('S10br-14: the openings that are back today are one button beside the drills', async () => {
    const back = renderApp(new FakeClient({ settings: savedSettings(), games: sampleGames(3), analysed: true, puzzles: 'due', learned: 'due' }), '/puzzles');
    expect(await screen.findByRole('link', { name: '1 opening to repeat' })).toHaveAttribute('href', '/learn/white%3AScotch%20Game');
    back.unmount();
    // one that comes back on a later day is not offered
    renderApp(new FakeClient({ settings: savedSettings(), games: sampleGames(3), analysed: true, puzzles: 'due', learned: 'later' }), '/puzzles');
    await screen.findByRole('heading', { name: 'Puzzles' });
    expect(screen.queryByRole('link', { name: /to repeat/ })).toBeNull();
  });

  it('S10q-10: the opening drills that are due are one button in the corner', async () => {
    renderApp(hub({ drills: 'due' }), '/puzzles');
    expect(await screen.findByRole('link', { name: '1 opening drill' })).toHaveAttribute('href', expect.stringMatching(/^\/drill\//));
  });

  it('S10ax-32: today\'s ten is the reviews Today offers and the day\'s new puzzles, and the card says where he is in it', async () => {
    const client = withOverrides(hub(), { todayPage: () => Promise.resolve(TEN_FOR([3], [1, 2])) });
    renderApp(client, '/puzzles');
    const next = await screen.findByRole('region', { name: 'The next puzzle' });
    await waitFor(() => expect(within(next).getByText('Puzzle 1 of 3')).toBeInTheDocument());
    // the old one first
    expect(within(next).getByRole('link', { name: 'Solve it' })).toHaveAttribute('href', '/puzzles/3');
    expect(numbers()).toHaveTextContent('3left for today, 1 old and 2 new');
  });

  it('S10ax-32: the ten keeps its squares while he answers: green for solved, red for failed, and the card moves on', async () => {
    const client = withOverrides(hub(), { todayPage: () => Promise.resolve(TEN_FOR([3], [1, 2])) });
    renderApp(client, '/puzzles/3');
    await screen.findByRole('heading', { name: 'Find the best move' });
    const ten = await screen.findByRole('group', { name: "Today's puzzles" });
    expect(within(ten).getAllByRole('link')).toHaveLength(3);
    expect(within(ten).getByRole('link', { name: 'Puzzle 1 of 3' })).toHaveAttribute('aria-current', 'step');
    await check('O-O');
    await userEvent.click(await screen.findByRole('button', { name: 'Next puzzle' }));
    await screen.findByRole('heading', { name: 'Find the best move' });
    // the first is solved now and stays in the ten, on its square
    expect(within(screen.getByRole('group', { name: "Today's puzzles" })).getByRole('link', { name: 'Puzzle 1 of 3, solved' })).toBeInTheDocument();
    expect(within(screen.getByRole('group', { name: "Today's puzzles" })).getByRole('link', { name: 'Puzzle 2 of 3' })).toHaveAttribute('aria-current', 'step');
    await waitFor(() => expect(screen.getByRole('button', { name: 'Type a move' })).toBeEnabled());
    for (let i = 0; i < 3; i += 1) {
      await check('Nc3');
    }
    await screen.findByText(/This puzzle comes back soon/);
    expect(within(screen.getByRole('group', { name: "Today's puzzles" })).getByRole('link', { name: 'Puzzle 2 of 3, not solved' })).toBeInTheDocument();
  });

  it('S10ax-32: a ten that is all done says so', async () => {
    const client = withOverrides(hub(), { todayPage: () => Promise.resolve(TEN_FOR([], [1])) });
    renderApp(client, '/puzzles/1');
    await screen.findByRole('heading', { name: 'Find the best move' });
    await check('d4');
    await screen.findByText('Correct. d4 is the best move.');
    await userEvent.click(within(screen.getByRole('navigation', { name: 'Main' })).getByRole('link', { name: 'Puzzles' }));
    const next = await screen.findByRole('region', { name: 'The next puzzle' });
    expect(await within(next).findByText('Done for today')).toBeInTheDocument();
    expect(within(next).getByRole('heading', { name: 'All 1 done' })).toBeInTheDocument();
  });

  it('S10bi-11: one puzzle that comes back later is said in the singular', async () => {
    const base = hub();
    const client = withOverrides(base, { listPuzzles: async () => ({ ...(await base.listPuzzles()), later: 1 }) });
    renderApp(client, '/puzzles');
    expect(await screen.findByText('1 more comes back on a later day')).toBeInTheDocument();
  });

  it('S10n-8: a hub with nothing waiting says so and shows what comes later', async () => {
    const base = hub();
    const client = withOverrides(base, { listPuzzles: async () => ({ ...(await base.listPuzzles()), order: [], later: 3 }) });
    renderApp(client, '/puzzles');
    expect(await screen.findByRole('heading', { name: 'Nothing is waiting today' })).toBeInTheDocument();
    expect(screen.getByText('3 puzzles come back on later days.')).toBeInTheDocument();
    expect(screen.getByText('3 more come back on later days')).toBeInTheDocument();
  });

  it('S10n-9: the empty hub points to the games', async () => {
    renderApp(new FakeClient({ settings: savedSettings(), games: sampleGames(3) }), '/puzzles');
    expect(await screen.findByRole('heading', { name: 'No puzzles yet' })).toBeInTheDocument();
  });

  it('S10n-10: an old /due link lands on the hub, and the nav has no Due today tab', async () => {
    renderApp(hub(), '/due');
    expect(await screen.findByRole('heading', { name: 'Puzzles' })).toBeInTheDocument();
    expect(screen.queryByRole('link', { name: 'Due today' })).toBeNull();
  });

  it('B-180: the hub reads the list again after a puzzle was answered', async () => {
    renderApp(hub(), '/puzzles/1');
    await screen.findByRole('heading', { name: 'Find the best move' });
    await check('d4');
    await screen.findByText('Correct. d4 is the best move.');
    await userEvent.click(within(screen.getByRole('navigation', { name: 'Main' })).getByRole('link', { name: 'Puzzles' }));
    // puzzle 1 is solved now: one of three
    await waitFor(() => expect(numbers()).toHaveTextContent('1solved of 3'));
  });

  it('S10ax-32: "Train one mistake" counts each kind and how many are solved, and Start here marks the first', async () => {
    renderApp(hub(), '/puzzles');
    const row = await screen.findByRole('group', { name: 'Weakness' });
    const links = within(row).getAllByRole('link');
    expect(links).toHaveLength(3);
    expect(links[0]).toHaveTextContent('0 solved. Start here.');
    expect(links[1]).not.toHaveTextContent('Start here');
    const hung = within(row).getByRole('link', { name: /Hung a piece/ });
    expect(hung).toHaveAttribute('href', '/puzzles?group=reason%3Ahung_piece');
    expect(hung).toHaveTextContent('1');
  });

  it('S10aq-12: "Train one pattern" is the Lichess themes with the level he is on', async () => {
    renderApp(hub(), '/puzzles');
    const section = await screen.findByRole('region', { name: 'Train this theme' });
    expect(within(section).getByRole('heading', { name: 'Train one pattern' })).toBeInTheDocument();
    expect(within(section).getAllByRole('link')).toHaveLength(5);
    expect(within(section).getAllByRole('img', { name: /^Level \d of \d, rated / }).length).toBe(5);
  });
});

describe('All puzzles and the filters (Steps 10o, 10s, 10ax)', () => {
  beforeEach(() => resetSession());
  const hub = () => new FakeClient({ settings: savedSettings(), games: sampleGames(12), analysed: true, puzzles: 'due' });
  // with nothing to show there is no list, only the words that say so
  const cards = () => {
    const shown = screen.queryByRole('list', { name: 'All puzzles' });
    return shown === null ? [] : within(shown).queryAllByRole('listitem');
  };
  const kind = (name: RegExp | string) => within(screen.getByRole('group', { name: 'Filters' })).getByRole('button', { name });
  /** Opens a menu of the list and reads its rows. */
  const rows = async (label: string) => {
    await userEvent.click(screen.getByRole('combobox', { name: label }));
    const names = within(screen.getByRole('listbox', { name: label })).getAllByRole('option').map((o) => o.textContent);
    await userEvent.keyboard('{Escape}');
    return names;
  };

  it('S10ax-32: all puzzles are small boards, each with its kind, its side and when it is due', async () => {
    renderApp(hub(), '/puzzles');
    await userEvent.click(await screen.findByRole('button', { name: 'All 3 puzzles' }));
    expect(screen.getByRole('heading', { name: 'All puzzles and endgames' })).toBeInTheDocument();
    expect(cards()).toHaveLength(3);
    const first = cards()[0] as HTMLElement;
    expect(first).toHaveAttribute('href', '/puzzles/1?all=1');
    expect(within(first).getByRole('img', { name: 'Puzzle 1, White to move' })).toBeInTheDocument();
    expect(first).toHaveTextContent('White to move, move 3');
    expect(first).toHaveTextContent('New');
    await userEvent.click(screen.getByRole('button', { name: 'Back to the overview' }));
    expect(screen.getByRole('heading', { name: 'Puzzles' })).toBeInTheDocument();
  });

  it('S10ax-32: "Not solved yet" leaves out what he solved, and a solved puzzle wears a tick', async () => {
    renderApp(hub(), '/puzzles/1');
    await screen.findByRole('heading', { name: 'Find the best move' });
    await check('d4');
    await screen.findByText('Correct. d4 is the best move.');
    await userEvent.click(within(screen.getByRole('navigation', { name: 'Main' })).getByRole('link', { name: 'Puzzles' }));
    await userEvent.click(await screen.findByRole('button', { name: 'All 3 puzzles' }));
    expect(cards()).toHaveLength(3);
    // Step 10bf: the state chips say what "Not solved yet" said, each with its count
    expect(kind(/^Solved/)).toHaveTextContent('1');
    await userEvent.click(kind(/^New/));
    expect(kind(/^New/)).toHaveAttribute('aria-pressed', 'true');
    expect(cards()).toHaveLength(2);
    // S10bj-6: the chips can be combined, so New is taken off again
    await userEvent.click(kind(/^New/));
    await userEvent.click(kind(/^Solved/));
    expect(cards()).toHaveLength(1);
    expect(cards()[0]?.querySelector('b svg')).not.toBeNull();
  });

  it('S10o-9: the filters offer each theme, family and part of the game with its count, and none for a theme nobody has', async () => {
    renderApp(hub(), '/puzzles?all=1');
    await screen.findByRole('heading', { name: 'All puzzles and endgames' });
    expect(await rows('Any pattern')).toEqual(['Any pattern', 'Fork 1', 'Hanging piece 1']);
    expect(await rows('Any opening')).toEqual(['Any opening', 'Ruy Lopez 2', 'Italian Game 1']);
    expect(await rows('Any part of the game')).toEqual(['Any part of the game', 'Opening 2', 'Middlegame 1']);
  });

  it('S10o-9: a pattern keeps only those puzzles, and Any pattern lets them all back', async () => {
    renderApp(hub(), '/puzzles?all=1');
    await screen.findByRole('heading', { name: 'All puzzles and endgames' });
    await choose('Any pattern', /^Fork/);
    expect(cards()).toHaveLength(1);
    expect(cards()[0]).toHaveAttribute('href', '/puzzles/1?theme=fork&all=1');
    await choose('Any pattern', 'Any pattern');
    expect(cards()).toHaveLength(3);
  });

  it('S10o-9: filters of different kinds work together, and none left says so and can be cleared', async () => {
    renderApp(hub(), '/puzzles?all=1');
    await screen.findByRole('heading', { name: 'All puzzles and endgames' });
    await choose('Any pattern', /^Fork/);
    await choose('Any part of the game', /^Middlegame/);
    expect(screen.getByText(/No puzzle matches those filters/)).toBeInTheDocument();
    expect(cards()).toHaveLength(0);
    await userEvent.click(screen.getByRole('button', { name: 'Show all puzzles' }));
    expect(cards()).toHaveLength(3);
    expect(screen.getByRole('combobox', { name: 'Any pattern' })).toHaveTextContent('Any pattern');
  });

  it('S10s-6: a ?group= link from the Progress page keeps only that group and shows it pressed', async () => {
    renderApp(hub(), '/puzzles?group=reason:hung_piece');
    await screen.findByRole('heading', { name: 'All puzzles and endgames' });
    expect(kind(/^Hung a piece/)).toHaveAttribute('aria-pressed', 'true');
    expect(kind(/^Missed a win/)).toHaveAttribute('aria-pressed', 'false');
    expect(cards()).toHaveLength(1);
    await userEvent.click(kind('Every kind'));
    expect(kind(/^Hung a piece/)).toHaveAttribute('aria-pressed', 'false');
    expect(cards()).toHaveLength(3);
  });

  it('S10s-6: a link from Progress to a phase group is shown as a pressed chip and can be cleared', async () => {
    renderApp(hub(), '/puzzles?group=phase:middlegame');
    await screen.findByRole('heading', { name: 'All puzzles and endgames' });
    expect(kind(/^Middlegame/)).toHaveAttribute('aria-pressed', 'true');
    expect(cards()).toHaveLength(1);
    await userEvent.click(kind(/^Middlegame/));
    expect(cards()).toHaveLength(3);
  });

  it('S10s-6: a group that is not a kind of mistake has no chip of its own while nobody chose it', async () => {
    renderApp(hub(), '/puzzles?all=1');
    await screen.findByRole('heading', { name: 'All puzzles and endgames' });
    expect(within(screen.getByRole('group', { name: 'Filters' })).queryByRole('button', { name: /^Middlegame/ })).toBeNull();
  });

  it('S10o-10: a puzzle names its theme only after it is over', async () => {
    renderApp(hub(), '/puzzles/1');
    await screen.findByRole('heading', { name: 'Find the best move' });
    expect(screen.queryByLabelText('Theme')).toBeNull();
    // a wrong answer that does not end the puzzle gives nothing away either
    await check('Nc3');
    await screen.findByText(/Not quite/);
    expect(screen.queryByLabelText('Theme')).toBeNull();
    await check('d4');
    expect(within(await screen.findByLabelText('Theme')).getByText('Fork')).toBeInTheDocument();
  });

  it('S10o-10: showing the answer shows the theme too', async () => {
    renderApp(hub(), '/puzzles/3');
    await screen.findByRole('heading', { name: 'Find the best move' });
    expect(screen.queryByLabelText('Theme')).toBeNull();
    await userEvent.click(screen.getByRole('button', { name: 'The answer' }));
    expect(within(await screen.findByLabelText('Theme')).getByText('Hanging piece')).toBeInTheDocument();
  });

  it('S10o-10: a puzzle with no theme shows none', async () => {
    renderApp(hub(), '/puzzles/2');
    await screen.findByRole('heading', { name: 'Find the best move' });
    await check('Bxc6');
    await screen.findByText(/Correct/);
    expect(screen.queryByLabelText('Theme')).toBeNull();
  });

  it('S10o-9: Next keeps the chosen filters', async () => {
    renderApp(hub(), '/puzzles?phase=opening');
    await screen.findByRole('heading', { name: 'All puzzles and endgames' });
    expect(cards()).toHaveLength(2);
    expect(cards()[0]).toHaveAttribute('href', '/puzzles/1?phase=opening');
    await userEvent.click(cards()[0] as HTMLElement);
    await screen.findByRole('heading', { name: 'Find the best move' });
    await check('d4');
    // without the filter the next one would be the missed win (3); with it, the other opening puzzle
    await userEvent.click(await screen.findByRole('button', { name: 'Next puzzle' }));
    await screen.findByText(/move 4: you played Bxc6/);
    await check('Bxc6');
    await screen.findByText(/Correct/);
    expect(screen.getByRole('link', { name: 'Back to the puzzles' })).toHaveAttribute('href', '/puzzles?phase=opening');
  });

  it('S10o-9: every opening he has is in the list, not only the first few', async () => {
    const base = hub();
    const many = Array.from({ length: 11 }, (_, n) => ({ key: `Family ${String(n)}`, label: `Family ${String(n)}`, count: 11 - n }));
    const client = withOverrides(base, {
      listPuzzles: async () => {
        const list = await base.listPuzzles();
        return { ...list, filters: { ...list.filters, families: many } };
      },
    });
    renderApp(client, '/puzzles?all=1');
    await screen.findByRole('heading', { name: 'All puzzles and endgames' });
    const names = await rows('Any opening');
    expect(names).toHaveLength(12);
    expect(names[11]).toBe('Family 10 1');
  });
});

describe('Looks and Punish it (Step 10ap)', () => {
  const variants = () =>
    new FakeClient({ settings: savedSettings(), games: sampleGames(12), analysed: true, puzzles: 'variants' });

  it('S10ap-12: a colour swapped puzzle is played from the other side and says so only after it ends', async () => {
    renderApp(variants(), '/puzzles/1');
    expect(await screen.findByRole('heading', { name: 'Find the best move' })).toBeInTheDocument();
    // the story does not name his move: it is not in this picture
    expect(screen.getByText('From your game vs bob, 14 Nov 2023, move 3.')).toBeInTheDocument();
    // the board is turned for the side that moves
    await waitFor(() => expect(lastBoard().orientation).toBe('black'));
    // the note must not come before the end: it does not give the answer away, but it is the end's
    expect(screen.queryByText(/shown colour swapped/)).not.toBeInTheDocument();
    await check('d5');
    expect(await screen.findByText(/Correct\. d5 is the best move\./)).toBeInTheDocument();
    expect(screen.getByText(/This puzzle was shown colour swapped: the same position with the colours turned over\./)).toBeInTheDocument();
  });

  it('S10ap-12: a mirrored puzzle is named as mirrored after it ends', async () => {
    const client = variants();
    const mirrored = withOverrides(client, {
      getPuzzle: async (id) => ({ ...(await client.getPuzzle(id)), look: 'mirror' }),
    });
    renderApp(mirrored, '/puzzles/1');
    await screen.findByRole('heading', { name: 'Find the best move' });
    await check('d5');
    expect(await screen.findByText(/This puzzle was shown mirrored: the same position with the files turned left to right\./)).toBeInTheDocument();
  });

  it('S10ap-12: a puzzle shown as played says nothing about a look', async () => {
    renderApp(ready(), '/puzzles/1');
    await screen.findByRole('heading', { name: 'Find the best move' });
    await check('d4');
    await screen.findByText(/Correct\./);
    expect(screen.queryByText(/This puzzle was shown/)).not.toBeInTheDocument();
  });

  it('S10ap-12: a Punish it puzzle is called that, tells whose side you play and is solved like any other', async () => {
    renderApp(variants(), '/puzzles/5');
    expect(await screen.findByRole('heading', { name: 'Find what they missed' })).toBeInTheDocument();
    expect(screen.getByText('Black to move')).toBeInTheDocument();
    expect(screen.getByText(/You play their side\./)).toBeInTheDocument();
    expect(
      screen.getByText('After 3. Bb5 in your game vs bob, Black to move: find what your opponent missed.'),
    ).toBeInTheDocument();
    await waitFor(() => expect(lastBoard().orientation).toBe('black'));
    await check('Nf6');
    expect(await screen.findByText(/Correct\. Nf6 is the best move\./)).toBeInTheDocument();
  });

  it('S10ap-12: the list names a Punish it puzzle as that and has a chip for them', async () => {
    renderApp(variants(), '/puzzles?all=1');
    expect(await screen.findByRole('heading', { name: 'All puzzles and endgames' })).toBeInTheDocument();
    const chip = within(screen.getByRole('group', { name: 'Filters' })).getByRole('button', { name: /^Punish it/ });
    expect(chip).toHaveTextContent('1');
    await userEvent.click(chip);
    const cards = within(screen.getByRole('list', { name: 'All puzzles' })).getAllByRole('listitem');
    expect(cards).toHaveLength(1);
    expect(cards[0]).toHaveTextContent('Punish it');
    expect(cards[0]).toHaveTextContent('Black to move');
  });

  it('S10ap-12: there is no Punish it chip when there are none', async () => {
    renderApp(ready(), '/puzzles?all=1');
    await screen.findByRole('heading', { name: 'All puzzles and endgames' });
    expect(within(screen.getByRole('group', { name: 'Filters' })).queryByRole('button', { name: /^Punish it/ })).toBeNull();
  });

  it('S10ap-12: the answer and the hint are asked for the picture that was drawn', async () => {
    const client = variants();
    const seen: Array<string | undefined> = [];
    const watching = withOverrides(client, {
      puzzleSolution: (id, look) => {
        seen.push(look);
        return client.puzzleSolution(id, look);
      },
      puzzleHint: (id, step, look) => {
        seen.push(look);
        return client.puzzleHint(id, step, look);
      },
    });
    renderApp(watching, '/puzzles/1');
    await screen.findByRole('heading', { name: 'Find the best move' });
    await userEvent.click(screen.getByRole('button', { name: 'Hint' }));
    await userEvent.click(screen.getByRole('button', { name: 'The answer' }));
    await screen.findByText(/The best move is/);
    expect(seen).toEqual(['colour_swap', 'colour_swap']);
  });
});
