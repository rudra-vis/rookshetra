import { act, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { ApiFailure } from '../api/client';
import { FakeClient, sampleGames, savedSettings } from '../api/fake';
import { DRILL_ID, FAMILIES, PAGES, TREES } from '../api/fixtures';
import { lastBoard } from '../board/fakeBoard';
import { renderApp, withOverrides } from '../test-utils';
import { drillPath } from './OpeningDrill';
import { forgetOpeningsPlace } from './Openings';

const SLOW = { timeout: 4000 };
const due = () => new FakeClient({ settings: savedSettings(), games: sampleGames(3), drills: 'due' });

/** "Drags" his move on the board; the app answers after a pause. */
async function move(uci: string) {
  await waitFor(() => expect(lastBoard().destroyed || lastBoard().input === null).toBe(false), SLOW);
  const kept = await act(async () => lastBoard().input?.onMove(uci));
  return kept;
}

describe('a drill run (S10q-9)', () => {
  it('plays their replies, judges his moves from the line, and ends clean after the better move and two more', async () => {
    const client = due();
    renderApp(client, drillPath(DRILL_ID));
    expect(await screen.findByRole('heading', { name: /Drill: Scandinavian Defense/ })).toBeInTheDocument();
    expect(client.drillAnswers).toEqual([]);
    expect(await move('d7d5')).toBe(true);
    expect(await move('d8d5')).toBe(true);
    // the question: his usual slip is named, the better move is not
    expect(await screen.findByText(/This is where you usually play Qa5/, undefined, SLOW)).toBeInTheDocument();
    expect(screen.queryByText(/Qd6/)).toBeNull();
    expect(await move('d5d6')).toBe(true);
    expect(await move('g8f6')).toBe(true);
    expect(await move('a7a6')).toBe(true);
    expect(await screen.findByRole('heading', { name: 'Clean run: every move from memory.' }, SLOW)).toBeInTheDocument();
    await waitFor(() => expect(client.drillAnswers).toEqual([{ id: DRILL_ID, misses: 0 }]));
    expect(await screen.findByText(/The line comes back on 18 Nov 2026/)).toBeInTheDocument();
    expect(screen.getByText(/the opening book/)).toBeInTheDocument();
  });

  it('shows the right move after a wrong one and counts it; his usual slip says so', async () => {
    const client = due();
    renderApp(client, drillPath(DRILL_ID));
    await move('d7d5');
    await move('d8d5');
    await screen.findByText(/This is where you usually play Qa5/, undefined, SLOW);
    // the slip itself is wrong
    expect(await move('d5a5')).toBe(false);
    expect(await screen.findByText(/That is your usual move, and it is the slip. The better move is Qd6: play it./)).toBeInTheDocument();
    expect(screen.getByText(/Wrong moves: 1 of 3/)).toBeInTheDocument();
    expect(lastBoard().arrow).toEqual({ from: 'd5', to: 'd6' });
    // then the right one goes on
    expect(await move('d5d6')).toBe(true);
    await move('g8f6');
    await move('a7a6');
    expect(await screen.findByRole('heading', { name: 'Done, with 1 wrong move.' }, SLOW)).toBeInTheDocument();
    await waitFor(() => expect(client.drillAnswers).toEqual([{ id: DRILL_ID, misses: 1 }]));
  });

  it('tells a wrong usual move before the question what the usual move is', async () => {
    renderApp(due(), drillPath(DRILL_ID));
    expect(await move('e7e5')).toBe(false);
    expect(await screen.findByText(/Not that one. Your usual move here is d5: play it./)).toBeInTheDocument();
  });

  it('ends the run at the third wrong move and answers it once', async () => {
    const client = due();
    renderApp(client, drillPath(DRILL_ID));
    await move('e7e5');
    await move('g8f6');
    await move('e7e5');
    expect(await screen.findByRole('heading', { name: 'The run ended at the third wrong move.' })).toBeInTheDocument();
    await waitFor(() => expect(client.drillAnswers).toEqual([{ id: DRILL_ID, misses: 3 }]));
    expect(screen.queryByRole('button', { name: 'Show me the move' })).toBeNull();
  });

  it('takes a typed move and the button that shows the move (a wrong move)', async () => {
    renderApp(due(), drillPath(DRILL_ID));
    await screen.findByRole('button', { name: 'Type a move' }, SLOW);
    await userEvent.click(screen.getByRole('button', { name: 'Type a move' }));
    await userEvent.type(screen.getByLabelText('Your move'), 'Qh5');
    await userEvent.click(screen.getByRole('button', { name: 'Play it' }));
    expect(await screen.findByText(/That is not a legal move here/)).toBeInTheDocument();
    expect(screen.getByText(/Wrong moves: 0 of 3/)).toBeInTheDocument();
    await userEvent.clear(screen.getByLabelText('Your move'));
    await userEvent.type(screen.getByLabelText('Your move'), 'd5');
    await userEvent.click(screen.getByRole('button', { name: 'Play it' }));
    await waitFor(() => expect(screen.getByText(/Their move/)).toBeInTheDocument());
    await userEvent.click(await screen.findByRole('button', { name: 'Show me the move' }, SLOW));
    expect(await screen.findByText(/Wrong moves: 1 of 3/)).toBeInTheDocument();
  });

  it('B-199: says so when the answer could not be saved, and saves it on Try again', async () => {
    const good = due();
    let tries = 0;
    const client = withOverrides(good, {
      answerDrill: (id, misses) => {
        tries += 1;
        return tries === 1 ? Promise.reject(new ApiFailure({ code: 'store_failed', message: 'Cannot save your answer.' })) : good.answerDrill(id, misses);
      },
    });
    renderApp(client, drillPath(DRILL_ID));
    await move('d7d5');
    await move('d8d5');
    await move('d5d6');
    await move('g8f6');
    await move('a7a6');
    expect(await screen.findByText(/Cannot save your answer/, undefined, SLOW)).toBeInTheDocument();
    expect(screen.queryByText(/Saving the answer/)).toBeNull();
    await userEvent.click(screen.getByRole('button', { name: /try again/i }));
    expect(await screen.findByText(/The line comes back on 18 Nov 2026/)).toBeInTheDocument();
    expect(good.drillAnswers).toEqual([{ id: DRILL_ID, misses: 0 }]);
  });

  it('B-200: a wrong move in the better line does not call the move "your usual move"', async () => {
    renderApp(due(), drillPath(DRILL_ID));
    await move('d7d5');
    await move('d8d5');
    await move('d5d6');
    expect(await move('b8c6')).toBe(false);
    expect(await screen.findByText(/Not that one. The better line goes on with Nf6: play it./)).toBeInTheDocument();
    expect(screen.queryByText(/usual move here/)).toBeNull();
  });

  it('B-197: offers Type a move and Show me the move only when the legal moves are in', async () => {
    renderApp(new FakeClient({ settings: savedSettings(), games: sampleGames(3), drills: 'due', hang: ['legalMoves'] }), drillPath(DRILL_ID));
    await screen.findByRole('heading', { name: /Drill: Scandinavian Defense/ });
    // their first move is played; then it is his turn but the legal moves never come
    await waitFor(() => expect(screen.getByText(/Your move. Play what you usually play here./)).toBeInTheDocument(), SLOW);
    expect(screen.queryByRole('button', { name: 'Type a move' })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Show me the move' })).toBeNull();
  });

  it('is practice when the line is not due: it says so and the schedule does not move', async () => {
    const client = new FakeClient({ settings: savedSettings(), games: sampleGames(3), drills: 'later' });
    renderApp(client, drillPath(DRILL_ID));
    expect(await screen.findByText(/This is practice: it will not change your schedule./)).toBeInTheDocument();
    await move('d7d5');
    await move('d8d5');
    await move('d5d6');
    await move('g8f6');
    await move('a7a6');
    expect(await screen.findByText(/This was practice: your schedule did not change. The line comes back on 20 Nov 2026./, undefined, SLOW)).toBeInTheDocument();
  });

  it('says so when the line is not one of his habits any more, and when the line cannot be read', async () => {
    renderApp(new FakeClient({ settings: savedSettings(), games: sampleGames(3) }), drillPath('white:e2e4'));
    expect(await screen.findByText(/no longer one of your habits/)).toBeInTheDocument();
    expect(screen.getByRole('link', { name: 'Your openings' })).toHaveAttribute('href', '/openings');
  });

  it('shows the reason when the line fails to load, and tries again', async () => {
    let attempts = 0;
    const good = due();
    const client = withOverrides(good, {
      drillLine: (id) => {
        attempts += 1;
        return attempts === 1 ? Promise.reject(new ApiFailure({ code: 'store_failed', message: 'Cannot read your data.' })) : good.drillLine(id);
      },
    });
    renderApp(client, drillPath(DRILL_ID));
    expect(await screen.findByText(/Cannot read your data/)).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: /try again/i }));
    expect(await screen.findByRole('heading', { name: /Drill: Scandinavian Defense/ })).toBeInTheDocument();
  });
});

describe('Lines due (S10q-10): the four states', () => {
  beforeEach(forgetOpeningsPlace);
  /** The drills are about lines from the user's own games, so they stand with those (Step 10br). */
  const openPlayed = async () => userEvent.click(await screen.findByRole('button', { name: /^Played \d+$/ }));

  it('S10ax-31: on the Openings page, says how many moves to drill, with the way in', async () => {
    renderApp(new FakeClient({ settings: savedSettings(), games: sampleGames(3), families: FAMILIES, drills: 'due' }), '/openings');
    await openPlayed();
    const section = await screen.findByRole('region', { name: 'Lines due' });
    expect(await within(section).findByRole('heading', { name: '1 move to drill' })).toBeInTheDocument();
    expect(within(section).getByText(/You got each of them wrong more than once/)).toBeInTheDocument();
    expect(within(section).getByRole('link', { name: 'Drill them' })).toHaveAttribute('href', drillPath(DRILL_ID));
  });

  it('says nothing is due when the only line comes back later', async () => {
    renderApp(new FakeClient({ settings: savedSettings(), games: sampleGames(3), families: FAMILIES, drills: 'later' }), '/openings');
    await openPlayed();
    const section = await screen.findByRole('region', { name: 'Lines due' });
    expect(await within(section).findByRole('heading', { name: 'No line is due' })).toBeInTheDocument();
    expect(within(section).getByText(/One comes back on a later day./)).toBeInTheDocument();
    expect(within(section).queryByRole('link', { name: 'Drill them' })).toBeNull();
  });

  it('has no drill talk when he has no lines', async () => {
    renderApp(new FakeClient({ settings: savedSettings(), games: sampleGames(3), families: FAMILIES }), '/openings');
    await openPlayed();
    const section = await screen.findByRole('region', { name: 'Lines due' });
    await waitFor(() => expect(within(section).getByRole('heading', { name: /openings? as White/ })).toBeInTheDocument());
    expect(within(section).queryByRole('link', { name: 'Drill them' })).toBeNull();
  });

  it('shows the reason when the lines cannot be read', async () => {
    const good = new FakeClient({ settings: savedSettings(), games: sampleGames(3), families: FAMILIES, drills: 'due' });
    const client = withOverrides(good, { drillLines: () => Promise.reject(new ApiFailure({ code: 'store_failed', message: 'Cannot read your lines.' })) });
    renderApp(client, '/openings');
    await openPlayed();
    expect(await screen.findByText(/Cannot read your lines/)).toBeInTheDocument();
  });

  it('is one button on the Puzzles hub too', async () => {
    renderApp(new FakeClient({ settings: savedSettings(), games: sampleGames(12), analysed: true, puzzles: 'hub', drills: 'due' }), '/puzzles');
    expect(await screen.findByRole('link', { name: '1 opening drill' })).toHaveAttribute('href', drillPath(DRILL_ID));
  });
});

/** On the Scandinavian page: Your moves, then the moves of the sample line up to 3. Nc3. */
async function toThirdMove() {
  await screen.findByRole('region', { name: 'This opening' });
  await userEvent.keyboard('{Home}');
  await userEvent.click(screen.getByRole('button', { name: 'Your moves' }));
  const list = () => screen.getByRole('region', { name: 'Your moves' });
  for (const move of [/1\. e4/, /1\.\.\. d5/, /2\. exd5/, /2\.\.\. Qxd5/, /3\. Nc3/]) {
    await userEvent.click(within(list()).getByRole('button', { name: move }));
  }
  return list();
}

describe('the slip mark on the opening page (S10q-10, S10ax-31)', () => {
  it('marks the move he slips at, and the move where his games leave the book, with the way in to the drill', async () => {
    renderApp(new FakeClient({ settings: savedSettings(), games: sampleGames(3), families: FAMILIES, trees: TREES, pages: PAGES, drills: 'due' }), '/openings/Scandinavian%20Defense?side=black');
    const list = await toThirdMove();
    expect(within(list).getByText('Slip 2 of 3')).toBeInTheDocument();
    expect(within(list).getByText(/is a slip, 2 of 3 times/)).toBeInTheDocument();
    expect(within(list).getByRole('link', { name: 'Drill this line' })).toHaveAttribute('href', drillPath(DRILL_ID));
    expect(within(list).getAllByText('Leaves the book').length).toBeGreaterThan(0);
  });

  it('has no drill button where he does not slip', async () => {
    renderApp(new FakeClient({ settings: savedSettings(), games: sampleGames(3), families: FAMILIES, trees: TREES, pages: PAGES }), '/openings/Italian%20Game?side=white');
    await screen.findByRole('region', { name: 'This opening' });
    await userEvent.keyboard('{Home}');
    await userEvent.click(screen.getByRole('button', { name: 'Your moves' }));
    await userEvent.click(within(screen.getByRole('region', { name: 'Your moves' })).getByRole('button', { name: /1\. e4/ }));
    expect(screen.queryByRole('link', { name: 'Drill this line' })).toBeNull();
    expect(screen.queryByText(/is a slip/)).toBeNull();
  });
});
