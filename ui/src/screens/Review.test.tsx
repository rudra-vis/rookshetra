import { act, cleanup, fireEvent, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';
import { ApiFailure } from '../api/client';
import { FakeClient, IDLE_QUEUE, sampleGames, savedSettings, studyCardOf } from '../api/fake';
import { sampleReview } from '../api/fixtures';
import { boards, lastBoard } from '../board/fakeBoard';
import { renderApp, withOverrides } from '../test-utils';
import type { GameReview, GameSummary, QueueStatus } from '../api/client';
import { describeAnalysis } from './Review';

const BROKEN = { code: 'store_failed', message: 'Cannot read your games: the database is locked.' };
/** The review is ready when its graded line of moves and its big button are there (the numbers are behind the ⋯ button since Step 10ax). */
async function analysed() {
  await screen.findByRole('group', { name: 'Mistakes' }, { timeout: 3000 });
}

/** Opens the game in numbers from the ⋯ window and returns its panel. */
async function openNumbers() {
  await userEvent.click(await screen.findByRole('button', { name: 'More about this game' }, { timeout: 3000 }));
  await userEvent.click(await screen.findByRole('button', { name: /^The game in numbers/ }, { timeout: 3000 }));
  return screen.getByRole('group', { name: 'The game in numbers' });
}

/** Opens the numbers, checks a sentence there, and closes them again. */
async function numbers(text: string | RegExp) {
  await openNumbers();
  expect(await screen.findByText(text, {}, { timeout: 3000 })).toBeInTheDocument();
  await userEvent.click(screen.getByRole('button', { name: 'Close' }));
}

const base = () => ({ settings: savedSettings(), games: sampleGames(12) });

describe('Review: loading, error', () => {
  it('says it is loading', () => {
    renderApp(new FakeClient({ hang: ['reviewGame'] }), '/games/12');
    expect(screen.getByRole('status')).toHaveTextContent('Loading the game…');
  });

  it('shows the reason, with a way back, and tries again', async () => {
    let attempts = 0;
    const good = new FakeClient(base());
    const client = withOverrides(good, {
      reviewGame: (id) => {
        attempts += 1;
        return attempts === 1 ? Promise.reject(new ApiFailure(BROKEN)) : good.reviewGame(id);
      },
    });
    renderApp(client, '/games/12');
    expect(await screen.findByRole('alert')).toHaveTextContent('database is locked');
    expect(screen.getByRole('link', { name: 'Back to your games' })).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Try again' }));
    expect(await screen.findByRole('heading', { name: 'ann_plays vs rival0' })).toBeInTheDocument();
  });

  it('says a game that is not there is not there', async () => {
    renderApp(new FakeClient(base()), '/games/999');
    expect(await screen.findByRole('alert')).toHaveTextContent('not in your list any more');
  });

  it('says an address that is not a game is not a game', async () => {
    renderApp(new FakeClient(base()), '/games/abc');
    expect(await screen.findByRole('heading', { name: 'No such game' })).toBeInTheDocument();
    expect(screen.getByRole('link', { name: 'Back to your games' })).toBeInTheDocument();
  });
});

describe('Review: not analysed yet (empty)', () => {
  it('shows the board and the moves, and says what to do next', async () => {
    renderApp(new FakeClient(base()), '/games/12');
    expect(await screen.findByRole('heading', { name: 'Not analysed yet' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Analyse this game' })).toBeInTheDocument();
    expect(within(screen.getByRole('group', { name: 'Moves' })).getAllByRole('button')).toHaveLength(10);
    expect(lastBoard().orientation).toBe('white');
    expect(lastBoard().input).toBeNull();
  });

  it('shows the engine progress in words, then the labels', async () => {
    renderApp(new FakeClient({ ...base(), analysisHoldAfter: 5 }), '/games/12');
    await userEvent.click(await screen.findByRole('button', { name: 'Analyse this game' }));
    expect(await screen.findByRole('status', {}, { timeout: 2000 })).toBeInTheDocument();
    await waitFor(() => expect(screen.getByRole('progressbar', { name: 'Analysis progress' })).toHaveAttribute('aria-valuenow', '36'));
    expect(screen.getByText('Checking every move: 5 of 11')).toBeInTheDocument();
  });

  it('after the analysis the labels are there', async () => {
    renderApp(new FakeClient(base()), '/games/12');
    await userEvent.click(await screen.findByRole('button', { name: 'Analyse this game' }));
    await numbers('You made 1 mistake, 1 inaccuracy.');
    expect(screen.queryByRole('heading', { name: 'Not analysed yet' })).not.toBeInTheDocument();
  });

  it('keeps the move you were looking at when the analysis finishes', async () => {
    renderApp(new FakeClient(base()), '/games/12');
    await screen.findByRole('heading', { name: 'Not analysed yet' });
    await userEvent.keyboard('{ArrowRight}{ArrowRight}{ArrowRight}');
    await userEvent.click(screen.getByRole('button', { name: 'Analyse this game' }));
    await numbers('You made 1 mistake, 1 inaccuracy.');
    expect(within(screen.getByRole('group', { name: 'Moves' })).getByRole('button', { name: /^2\. Nf3/ })).toHaveAttribute('aria-current', 'step');
  });

  it('shows why the analysis failed and offers to try again', async () => {
    const good = new FakeClient(base());
    const client = withOverrides(good, {
      analyseGame: () =>
        Promise.reject(new ApiFailure({ code: 'engine_failed', message: 'The chess engine (Stockfish) did not work: gone. Reinstall Rookshetra.' })),
    });
    renderApp(client, '/games/12');
    await userEvent.click(await screen.findByRole('button', { name: 'Analyse this game' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('Reinstall Rookshetra');
    expect(screen.getByRole('button', { name: 'Analyse this game' })).toBeEnabled();
  });
});

describe('Review: success', () => {
  it('steps with the buttons and the arrow keys and says what was better in plain words', async () => {
    renderApp(new FakeClient({ ...base(), analysed: true }), '/games/12');
    await analysed();
    const note = screen.getByLabelText('This move');
    expect(note).toHaveTextContent('Your 5 moves');
    expect(screen.getByRole('button', { name: 'One move back' })).toBeDisabled();
    const start = lastBoard().fen;
    await userEvent.click(screen.getByRole('button', { name: 'One move on' }));
    expect(lastBoard().fen).not.toBe(start);
    await userEvent.keyboard('{ArrowRight}{ArrowRight}{ArrowRight}{ArrowRight}');
    expect(within(screen.getByRole('group', { name: 'Moves' })).getByRole('button', { name: /^3\. Bb5/ })).toHaveAttribute('aria-current', 'step');
    expect(note).toHaveTextContent('Mistake');
    expect(note).toHaveTextContent('The game was level. Now you are worse.');
    expect(note).toHaveTextContent('Your chance to win: 60% → 39%');
    expect(note).toHaveTextContent('Better: d4. It takes space in the centre. Best play goes on like this:');
    expect(note.textContent).not.toMatch(/centipawn|\bcp\b/);
    await userEvent.keyboard('{ArrowLeft}');
    expect(note).toHaveTextContent('2... Nc6');
    await userEvent.keyboard('{End}');
    expect(screen.getByRole('button', { name: 'One move on' })).toBeDisabled();
    await userEvent.keyboard('{ArrowRight}');
    expect(within(screen.getByRole('group', { name: 'Moves' })).getByRole('button', { name: /^5\.\.\. Be7/ })).toHaveAttribute('aria-current', 'step');
    await userEvent.keyboard('{Home}');
    expect(lastBoard().fen).toBe(start);
    await userEvent.click(within(screen.getByRole('group', { name: 'Moves' })).getByRole('button', { name: /^3\. Bb5/ }));
    expect(note).toHaveTextContent('Better: d4.');
    // the numbers are only on hover
    expect(within(screen.getByRole('group', { name: 'Moves' })).getByRole('button', { name: /^3\. Bb5/ })).toHaveAttribute('data-tip', '21.5 win-chance points lost');
    // the arrow at the top of the card takes you back to the start
    await userEvent.click(screen.getByRole('button', { name: 'To the start' }));
    expect(lastBoard().fen).toBe(start);
    expect(screen.queryByRole('button', { name: 'To the start' })).toBeNull();
  });

  it('ignores the arrow keys while typing, and other keys always', async () => {
    renderApp(new FakeClient({ ...base(), analysed: true }), '/games/12');
    await analysed();
    const input = document.createElement('input');
    document.body.appendChild(input);
    input.focus();
    await userEvent.keyboard('{ArrowRight}');
    expect(screen.getByLabelText('This move')).toHaveTextContent('Your 5 moves');
    input.remove();
    await userEvent.keyboard('a');
    expect(screen.getByLabelText('This move')).toHaveTextContent('Your 5 moves');
  });

  it('turns the board for a game played as Black, and the graph can pick a position', async () => {
    renderApp(new FakeClient({ ...base(), analysed: true }), '/games/11');
    await screen.findByRole('heading', { name: 'rival1 vs ann_plays' });
    await waitFor(() => expect(boards.some((b) => b.orientation === 'black')).toBe(true));
    await screen.findByRole('group', { name: 'Mistakes' });
    // a press at the middle of the line goes to the middle of the game
    const plot = document.querySelector('.chance .plot') as HTMLElement;
    plot.getBoundingClientRect = () => ({ left: 0, width: 100, top: 0, height: 66, right: 100, bottom: 66, x: 0, y: 0, toJSON: () => ({}) });
    await act(async () => {
      fireEvent.click(plot, { clientX: 50 });
    });
    expect(within(screen.getByRole('group', { name: 'Moves' })).getByRole('button', { name: /^3\. Bb5/ })).toHaveAttribute('aria-current', 'step');
    expect(screen.getByLabelText('This move')).toHaveTextContent('3. Bb5');
    // what the card says about this move (the room under it, Step 10bm, counts every kind)
    const about = screen.getByLabelText('This move').cloneNode(true) as HTMLElement;
    about.querySelector('.rv-room')?.remove();
    expect(about.textContent).not.toMatch(/Blunder|Mistake/);
    await userEvent.click(within(screen.getByRole('group', { name: 'Moves' })).getByRole('button', { name: /^3\.\.\. a6/ }));
    expect(screen.getByLabelText('This move')).toHaveTextContent('Blunder');
    expect(screen.getByLabelText('This move')).toHaveTextContent('Your chance to win: 60% → 26%');
    expect(screen.getByLabelText('This move')).toHaveTextContent('Better: Nc3. It takes space in the centre. Best play goes on like this:');
  });

  it('says so when none of your moves were marked, or the side is unknown', async () => {
    const [g] = sampleGames(1);
    if (!g) {
      throw new Error('no game');
    }
    const base0 = sampleReview(g, true);
    const clean = { ...base0, moves: base0.moves.map((m) => (m.mine ? { ...m, grade: 'good' as const } : m)) };
    const unknown = { ...clean, game: { ...g, my_color: null } };
    const client = (review: typeof clean) => withOverrides(new FakeClient(base()), { reviewGame: () => Promise.resolve(review) });
    renderApp(client(clean), '/games/1');
    await numbers(/A clean game/);
    cleanup();
    renderApp(client(unknown), '/games/1');
    await numbers(/could not tell which side you played/);
  });

  it('names blunders, mistakes, misses and inaccuracies in one sentence, counted from the grades', async () => {
    const [g] = sampleGames(1);
    if (!g) {
      throw new Error('no game');
    }
    const base0 = sampleReview(g, true);
    const wanted = ['blunder', 'blunder', 'mistake', 'miss', 'inaccuracy'] as const;
    let i = 0;
    const moves = base0.moves.map((m) => (m.mine ? { ...m, grade: wanted[i++] ?? ('good' as const) } : m));
    const review = { ...base0, moves };
    renderApp(withOverrides(new FakeClient(base()), { reviewGame: () => Promise.resolve(review) }), '/games/1');
    await numbers('You made 2 blunders, 1 mistake, 1 miss, 1 inaccuracy.');
  });

  it('describes an analysis event in words', () => {
    expect(describeAnalysis(null)).toEqual({ text: 'Starting the chess engine…', fraction: 0 });
    expect(describeAnalysis({ kind: 'analysing', game_id: 1, done: 5, total: 10 })).toEqual({ text: 'Checking every move: 5 of 10', fraction: 0.4 });
    expect(describeAnalysis({ kind: 'analysing', game_id: 1, done: 0, total: 0 }).fraction).toBe(0);
    expect(describeAnalysis({ kind: 'finding_puzzles', done: 1, total: 2 })).toEqual({ text: 'Looking for puzzles in your mistakes: 1 of 2', fraction: 0.9 });
    expect(describeAnalysis({ kind: 'finding_puzzles', done: 0, total: 0 })).toEqual({ text: 'Looking for puzzles in your mistakes…', fraction: 0.8 });
    expect(describeAnalysis({ kind: 'finished', summary: { game_id: 1, positions: 1, inaccuracies: 0, mistakes: 0, blunders: 0, puzzles_created: 0 } })).toEqual({ text: 'Done.', fraction: 1 });
    expect(describeAnalysis({ kind: 'failed', error: { code: 'x', message: 'It broke.' } })).toEqual({ text: 'It broke.', fraction: 0 });
  });
});

/** Gives the line of moves and its chips a place, so a test can see where the line scrolls (sideways, as one line). */
function layOutLine() {
  const line = screen.getByRole('group', { name: 'Moves' });
  let left = 0;
  Object.defineProperty(line, 'scrollLeft', { get: () => left, set: (v: number) => (left = v), configurable: true });
  Object.defineProperty(line, 'clientWidth', { get: () => 200, configurable: true });
  const chips = within(line).getAllByRole('button');
  // every chip is 40 px wide, one after the other
  chips.forEach((chip, i) => {
    Object.defineProperty(chip, 'offsetLeft', { get: () => i * 40, configurable: true });
    Object.defineProperty(chip, 'offsetWidth', { get: () => 40, configurable: true });
  });
  return { line, chips, scrolled: () => left };
}

describe('Review: the current move stays in view on the line of moves (S10v-10)', () => {
  const open = async () => {
    renderApp(new FakeClient({ ...base(), analysed: true }), '/games/12');
    await analysed();
    return layOutLine();
  };

  it('has a line that can be reached by keyboard and is named', async () => {
    const { line, chips } = await open();
    expect(line).toHaveAccessibleName('Moves');
    expect(chips.every((c) => c.tagName === 'BUTTON' && !c.hasAttribute('disabled'))).toBe(true);
  });

  it('follows the arrow keys and the big button, and goes back to the start with Home', async () => {
    const { scrolled } = await open();
    await userEvent.keyboard('{End}');
    // the last chip (index 9) ends at 400; the line shows 200 and keeps 24 px beyond it
    expect(scrolled()).toBe(9 * 40 - 200 + 40 + 24);
    await userEvent.keyboard('{Home}');
    expect(scrolled()).toBe(0);
  });

  it('follows the mistake keys and a press on the line of chances', async () => {
    const { scrolled } = await open();
    await userEvent.keyboard(']');
    expect(within(screen.getByRole('group', { name: 'Moves' })).getByRole('button', { name: /^3\. Bb5/ })).toHaveAttribute('aria-current', 'step');
    expect(scrolled()).toBe(4 * 40 - 200 + 40 + 24);
    await userEvent.keyboard('{Home}');
    expect(scrolled()).toBe(0);
    const plot = document.querySelector('.chance .plot') as HTMLElement;
    plot.getBoundingClientRect = () => ({ left: 0, width: 100, top: 0, height: 66, right: 100, bottom: 66, x: 0, y: 0, toJSON: () => ({}) });
    await act(async () => {
      fireEvent.click(plot, { clientX: 100 });
    });
    expect(scrolled()).toBe(9 * 40 - 200 + 40 + 24);
  });
});

function gameOf(id: number) {
  const game = sampleGames(12).find((g) => g.id === id);
  if (!game) {
    throw new Error(`no game ${id}`);
  }
  return game;
}

describe('Review: an open review fills in when the queue finishes its game (B-058)', () => {
  const running = (game: number | null, state: QueueStatus['state']): QueueStatus => ({
    state,
    done: 0,
    total: 3,
    current_game: game,
    game_done: 0,
    game_total: 0,
    seconds_left: null,
    time_left: null,
    failed: 0,
    study_waiting: 0,
    older: 0,
    more: 0,
  });

  /** A client whose review has grades only once `finished()` is true; `finish` is called by the queue's last status. */
  function slowGame(fake: FakeClient) {
    let finished = false;
    let calls = 0;
    const client = withOverrides(fake, {
      reviewGame: (id: number) => {
        calls += 1;
        return Promise.resolve(sampleReview(gameOf(id), finished, 2));
      },
      watchQueue: (cb: (s: QueueStatus) => void) =>
        fake.watchQueue((s) => {
          if (s.state === 'idle') {
            finished = true;
          }
          cb(s);
        }),
    });
    return { client, calls: () => calls, finishNow: () => (finished = true) };
  }

  it('loads the grades without leaving the screen and keeps the position', async () => {
    const fake = new FakeClient({
      ...base(),
      stepMs: 200,
      queueSteps: [running(12, 'running'), running(null, 'idle')],
    });
    const { client } = slowGame(fake);
    renderApp(client, '/games/12');
    await screen.findByRole('heading', { name: 'Not analysed yet' });
    await userEvent.keyboard('{ArrowRight}{ArrowRight}{ArrowRight}');
    await numbers('You made 1 mistake, 1 inaccuracy.');
    expect(screen.queryByRole('heading', { name: 'Not analysed yet' })).not.toBeInTheDocument();
    expect(within(screen.getByRole('group', { name: 'Moves' })).getByRole('button', { name: /^2\. Nf3/ })).toHaveAttribute('aria-current', 'step');
  });

  it('also catches a game the queue finished before the screen began to listen', async () => {
    const fake = new FakeClient({ ...base(), queueSteps: [] });
    const { client, finishNow } = slowGame(fake);
    // the first answer is "not analysed"; the queue finishes right after it, with no status event to say so
    const first = client.reviewGame.bind(client);
    let answered = false;
    client.reviewGame = async (id: number) => {
      const review = await first(id);
      if (!answered) {
        answered = true;
        finishNow();
      }
      return review;
    };
    renderApp(client, '/games/12');
    await numbers('You made 1 mistake, 1 inaccuracy.');
  });

  it('does nothing while the queue works on other games', async () => {
    const fake = new FakeClient({
      ...base(),
      stepMs: 50,
      queueSteps: [running(3, 'running'), running(4, 'running'), running(null, 'idle')],
    });
    let calls = 0;
    const client = withOverrides(fake, {
      reviewGame: (id: number) => {
        calls += 1;
        return Promise.resolve(sampleReview(gameOf(id), false, 2));
      },
    });
    renderApp(client, '/games/12');
    await screen.findByRole('heading', { name: 'Not analysed yet' });
    await act(async () => {
      await new Promise((r) => setTimeout(r, 400));
    });
    // the first fetch and the one check made when the screen began to listen, and no more
    expect(calls).toBe(2);
    expect(screen.getByRole('heading', { name: 'Not analysed yet' })).toBeInTheDocument();
  });
});

describe('Review: the card says when the analysis is running (Step 10bp)', () => {
  const on = (game: number | null, done = 5, total = 8) => ({ ...IDLE_QUEUE, state: 'running' as const, done: 3, total: 12, current_game: game, game_done: done, game_total: total });

  it('S10bp-4: the queue was on this game before the screen opened: how far it is, and no button', async () => {
    renderApp(new FakeClient({ ...base(), queue: on(12) }), '/games/12');
    expect(await screen.findByRole('heading', { name: 'Analysing now' })).toBeInTheDocument();
    expect(screen.getByText('Checking every move: 5 of 8')).toBeInTheDocument();
    expect(screen.getByRole('progressbar', { name: 'Analysis progress' })).toHaveAttribute('aria-valuenow', '50');
    expect(screen.queryByRole('button', { name: 'Analyse this game' })).toBeNull();
    expect(screen.queryByRole('heading', { name: 'Not analysed yet' })).toBeNull();
    expect(screen.queryByRole('alert')).toBeNull();
  });

  it('S10bp-4: the queue is on another game: the button stays', async () => {
    renderApp(new FakeClient({ ...base(), queue: on(3) }), '/games/12');
    expect(await screen.findByRole('button', { name: 'Analyse this game' })).toBeInTheDocument();
    expect(screen.queryByRole('progressbar', { name: 'Analysis progress' })).toBeNull();
  });

  it('S10bp-5: pressed while the engine is busy, it says so and nothing "went wrong"', async () => {
    const message = 'This game is being analysed in the background right now. It will be ready soon.';
    const client = withOverrides(new FakeClient(base()), { analyseGame: () => Promise.reject(new ApiFailure({ code: 'analysis_running', message })) });
    renderApp(client, '/games/12');
    await userEvent.click(await screen.findByRole('button', { name: 'Analyse this game' }));
    expect(await screen.findByText(message)).toBeInTheDocument();
    expect(screen.queryByRole('alert')).toBeNull();
    expect(screen.queryByText(/Something went wrong/)).toBeNull();
  });

  it('S10bp-5: left and opened again while it runs, it still shows how far it is and starts nothing twice', async () => {
    const client = new FakeClient({ ...base(), analysisHoldAfter: 5 });
    const { unmount } = renderApp(client, '/games/12');
    await userEvent.click(await screen.findByRole('button', { name: 'Analyse this game' }));
    await screen.findByText('Checking every move: 5 of 11');
    unmount();
    renderApp(client, '/games/12');
    expect(await screen.findByRole('heading', { name: 'Analysing now' })).toBeInTheDocument();
    expect(screen.getByText('Checking every move: 5 of 11')).toBeInTheDocument();
    expect(client.calls.filter((c) => c === 'analyseGame:12')).toHaveLength(1);
  });
});

describe('Review: a study game marks both sides and has a side switch (S10w-9)', () => {
  const study = () => new FakeClient({ studyCards: [studyCardOf(1000, 'analysed')] });
  // the line of moves under the graph, not the tiles on the card
  const current = () => document.querySelector('[aria-label="Moves"] [aria-current="step"]')?.getAttribute('aria-label') ?? '';

  it('names the players, counts both sides and never says "you"', async () => {
    renderApp(study(), '/games/1000');
    expect(await screen.findByRole('heading', { name: 'Glucksberg vs Najdorf' })).toBeInTheDocument();
    await numbers(/White made 1 miss, 1 inaccuracy/);
    await numbers(/Black made 1 blunder, 1 mistake/);
    await openNumbers();
    expect(document.body.textContent).not.toMatch(/You made|which side you played/);
  });

  it('has White, Black and Both, Both first, and the keys follow the choice', async () => {
    renderApp(study(), '/games/1000');
    await screen.findByRole('heading', { name: 'Glucksberg vs Najdorf' });
    await userEvent.click(await screen.findByRole('button', { name: 'More about this game' }));
    const group = screen.getByRole('group', { name: 'Moves of' });
    expect(within(group).getByRole('button', { name: 'Both' })).toHaveAttribute('aria-pressed', 'true');
    await userEvent.keyboard(']');
    expect(current()).toMatch(/^4\. Ba4/);
    await userEvent.keyboard(']');
    expect(current()).toMatch(/^4\.\.\. Nf6/);
    await userEvent.click(within(group).getByRole('button', { name: 'White' }));
    await userEvent.keyboard('{Home}]');
    expect(current()).toMatch(/^4\. Ba4/);
    await userEvent.keyboard(']');
    expect(current()).toMatch(/^5\. O-O/);
    await userEvent.keyboard(']');
    expect(current()).toMatch(/^5\. O-O/);
    await userEvent.click(within(group).getByRole('button', { name: 'Black' }));
    await userEvent.keyboard('{Home}]');
    expect(current()).toMatch(/^4\.\.\. Nf6/);
    await userEvent.keyboard('{Escape}');
    await userEvent.click(screen.getByRole('button', { name: /^Next mistake/ }));
    expect(current()).toMatch(/^5\.\.\. Be7/);
    // no mistake left: the big button gives way to the way back to the start
    expect(screen.queryByRole('button', { name: /^Next mistake/ })).toBeNull();
    expect(screen.getAllByRole('button', { name: 'To the start' })).toHaveLength(2);
  });

  it('offers You, Them and Both for your own game, You first, as the card itself does (S10bo-20)', async () => {
    renderApp(new FakeClient({ ...base(), analysed: true }), '/games/12');
    await analysed();
    await userEvent.click(screen.getByRole('button', { name: 'More about this game' }));
    const own = screen.getByRole('group', { name: 'Moves of' });
    expect(within(own).getAllByRole('button').map((b) => b.textContent)).toEqual(['You', 'Them', 'Both']);
    expect(within(own).getByRole('button', { name: 'You' })).toHaveAttribute('aria-pressed', 'true');
    // the coloured squares on the first card are the moves of yours
    await userEvent.keyboard('{Escape}');
    expect(screen.getByRole('group', { name: 'Your moves' })).toBeInTheDocument();
  });
});

describe('Review: why it went wrong (S10an)', () => {
  const gameOf = (over: Partial<GameSummary> = {}): GameSummary => ({ ...(sampleGames(12)[0] as GameSummary), ...over });
  /** The review of one game with these facts, with its numbers open. */
  async function numbersOf(game: GameSummary, facts: Partial<GameReview>) {
    const client = withOverrides(new FakeClient(base()), {
      reviewGame: () => Promise.resolve({ ...sampleReview(game, true), ...facts }),
    });
    renderApp(client, `/games/${game.id}`);
    return openNumbers();
  }
  const WHY = [
    { reason: 'hung_piece', label: 'Hung a piece', count: 2 },
    { reason: 'silly', label: 'Silly (an easy position)', count: 1 },
  ];
  const turned = (color: string) => ({ ply: color === 'white' ? 4 : 5, number: 3, color, san: color === 'white' ? 'Bb5' : 'a6', was_level: true });

  it('S10an-25 counts your reasons in order and names the turning point', async () => {
    const panel = await numbersOf(gameOf({ result: '0-1' }), { why: WHY, turning_point: turned('white') });
    const why = within(panel).getByRole('region', { name: 'Why it went wrong' });
    expect(within(why).getAllByRole('listitem').map((li) => li.textContent)).toEqual(['Hung a piece2', 'Silly (an easy position)1']);
    expect(within(why).getByText(/Your moves graded Inaccuracy or worse/)).toBeInTheDocument();
    expect(panel).toHaveTextContent('Turning point: move 3');
    expect(panel).toHaveTextContent('3. Bb5, your move. After it, or after the reply to it, you never got back to an even game.');
  });

  it('S10an-25 says whose the turning point was when it was not yours', async () => {
    const panel = await numbersOf(gameOf({ result: '1-0' }), { why: [], turning_point: turned('black') });
    expect(panel).toHaveTextContent('3... a6, their move. After it, or after the reply to it, they never got back to an even game.');
    expect(within(panel).getByText('None of your moves was graded Inaccuracy or worse.')).toBeInTheDocument();
    expect(within(panel).queryByRole('list', { name: 'Reasons' })).not.toBeInTheDocument();
  });

  it('S10an-26 a draw shows no turning point', async () => {
    const panel = await numbersOf(gameOf({ result: '1/2-1/2' }), { why: WHY, turning_point: null });
    expect(panel).not.toHaveTextContent('Turning point');
    expect(within(panel).getByRole('region', { name: 'Why it went wrong' })).toBeInTheDocument();
  });

  it('S10an-26 a study game has no reasons row, and its turning point names a colour', async () => {
    const panel = await numbersOf(gameOf({ study: true, my_color: null, result: '1-0' }), { why: null, turning_point: turned('black') });
    expect(within(panel).queryByRole('region', { name: 'Why it went wrong' })).not.toBeInTheDocument();
    expect(panel).toHaveTextContent('3... a6, Black’s move. After it, or after the reply to it, Black never got back to an even game.');
  });
});
