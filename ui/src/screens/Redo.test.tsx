import { screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { FakeClient, sampleGames, savedSettings } from '../api/fake';
import { renderApp, resign } from '../test-utils';
import { resetSession } from './session';

const hub = () => new FakeClient({ settings: savedSettings(), games: sampleGames(12), analysed: true, puzzles: 'due' });
const history = () => new FakeClient({ settings: savedSettings(), games: sampleGames(12), analysed: true, puzzles: 'hub', history: true });

async function type(move: string) {
  if (screen.queryByLabelText('Your move') === null) {
    await userEvent.click(screen.getByRole('button', { name: 'Type a move' }));
  }
  await userEvent.clear(screen.getByLabelText('Your move'));
  await userEvent.type(screen.getByLabelText('Your move'), move);
  await userEvent.click(screen.getByRole('button', { name: 'Play' }));
}

const cards = () => within(screen.getByRole('list', { name: 'All puzzles' })).queryAllByRole('listitem');
const chip = (name: RegExp) => within(screen.getByRole('group', { name: 'Filters' })).getByRole('button', { name });

describe('Try again and Redo my wrong ones (Step 10bf)', () => {
  beforeEach(() => resetSession());

  it('10bf-14: Try again is there from the first move on and puts the position back', async () => {
    const c = hub();
    renderApp(c, '/puzzles/1');
    await screen.findByRole('heading', { name: 'Find the best move' });
    expect(screen.queryByRole('button', { name: 'Try again' })).toBeNull();
    await type('d3');
    await screen.findByText(/Not quite/);
    await userEvent.click(screen.getByRole('button', { name: 'Try again' }));
    expect(screen.queryByText(/Not quite/)).toBeNull();
    // it was not finished: still the due answer, with the wrong move counted
    expect(screen.getByText('2 tries')).toBeInTheDocument();
    expect(screen.getByText(/This one is due today/)).toBeInTheDocument();
  });

  it('10bf-14: after it is over, trying again is practice and the card says when it still comes back', async () => {
    const c = hub();
    renderApp(c, '/puzzles/1');
    await screen.findByRole('heading', { name: 'Find the best move' });
    await type('d4');
    await screen.findByRole('heading', { name: 'Solved' });
    const acts = within(screen.getByRole('group', { name: 'This puzzle' }));
    await userEvent.click(acts.getByRole('button', { name: 'Try again' }));
    expect(screen.getByRole('heading', { name: 'Find the best move' })).toBeInTheDocument();
    expect(screen.getByText(/Practice\. It still comes back on 18 Nov 2026\./)).toBeInTheDocument();
    expect(screen.queryByText(/tries/)).toBeNull();
    const before = c.calls.filter((call) => call.startsWith('getPuzzle')).length;
    await type('d3');
    await screen.findByText(/Not quite/);
    expect(c.calls.filter((call) => call.startsWith('getPuzzle'))).toHaveLength(before);
    await type('d4');
    expect(await screen.findByRole('heading', { name: 'Solved' })).toBeInTheDocument();
    // no date was given this time
    expect(screen.queryByText(/You will see this puzzle again/)).toBeNull();
  });

  it('10bf-16: got wrong, found under Got wrong with its date, tried again, then under Solved', async () => {
    renderApp(hub(), '/puzzles/1');
    await screen.findByRole('heading', { name: 'Find the best move' });
    await type('d3');
    await screen.findByText(/Not quite/);
    await userEvent.click(within(screen.getByRole('navigation', { name: 'Main' })).getByRole('link', { name: 'Puzzles' }));
    await userEvent.click(await screen.findByRole('button', { name: 'All 3 puzzles' }));
    await userEvent.click(chip(/^Got wrong/));
    expect(cards()).toHaveLength(1);
    const today = new Date().toLocaleDateString('en-GB', { day: 'numeric', month: 'short', year: 'numeric' });
    expect(cards()[0]).toHaveTextContent(new RegExp(`Got wrong, ${today}, \\d\\d:\\d\\d`));
    await userEvent.click(cards()[0] as HTMLElement);
    await screen.findByRole('heading', { name: 'Find the best move' });
    await type('d4');
    await screen.findByRole('heading', { name: 'Solved' });
    await userEvent.click(within(screen.getByRole('navigation', { name: 'Main' })).getByRole('link', { name: 'Puzzles' }));
    await userEvent.click(await screen.findByRole('button', { name: 'All 3 puzzles' }));
    await userEvent.click(chip(/^Solved/));
    expect(cards()).toHaveLength(1);
    expect(cards()[0]).toHaveTextContent('Solved, ');
  });

  it('S10bj-6: Redo my wrong ones opens the list of wrong and new ones, wrong first; Start walks through it', async () => {
    const none = renderApp(hub(), '/puzzles');
    await screen.findByRole('heading', { name: 'Puzzles' });
    expect(screen.queryByRole('link', { name: /Redo my wrong ones/ })).toBeNull();
    none.unmount();
    // puzzle 1 was got wrong, 2 solved, 3 is new
    renderApp(history(), '/puzzles');
    await userEvent.click(await screen.findByRole('link', { name: 'Redo my wrong ones (1)' }));
    expect(chip(/^Got wrong/)).toHaveAttribute('aria-pressed', 'true');
    expect(chip(/^New/)).toHaveAttribute('aria-pressed', 'true');
    expect(chip(/^Solved/)).toHaveAttribute('aria-pressed', 'false');
    expect(cards().map((c) => c.getAttribute('href'))).toEqual(['/puzzles/1?state=wrong%2Cnew', '/puzzles/3?state=wrong%2Cnew']);
    expect(screen.getByText('The ones you got wrong come first')).toBeInTheDocument();
    // the button that opened it has done its work
    expect(screen.queryByRole('link', { name: /Redo my wrong ones/ })).toBeNull();

    await userEvent.click(screen.getByRole('button', { name: 'Start (2)' }));
    expect(await screen.findByText('1 of 2')).toBeInTheDocument();
    await type('d4');
    await screen.findByRole('heading', { name: 'Solved' });
    // it goes on with the next of the list as it was, and ends back at the list with the same choice
    await userEvent.click(screen.getByRole('button', { name: 'Next puzzle' }));
    expect(await screen.findByText('2 of 2')).toBeInTheDocument();
    expect(screen.getByRole('link', { name: 'Back to all puzzles' })).toHaveAttribute('href', '/puzzles?state=wrong%2Cnew');
  });

  it('S10bj-6: Start is there for any choice of puzzles, not for the whole list and not for endgames', async () => {
    renderApp(history(), '/puzzles?all=1');
    await screen.findByRole('list', { name: 'All puzzles' });
    expect(screen.queryByRole('button', { name: /^Start/ })).toBeNull();
    await userEvent.click(chip(/^Solved/));
    expect(screen.getByRole('button', { name: 'Start (1)' })).toBeInTheDocument();
    expect(screen.queryByText('The ones you got wrong come first')).toBeNull();
    await userEvent.click(screen.getByRole('button', { name: 'Endgames' }));
    await screen.findByRole('list', { name: 'All endgames' });
    expect(screen.queryByRole('button', { name: /^Start/ })).toBeNull();
  });

  it('10bf-15: a practice puzzle can be tried again', async () => {
    const c = hub();
    renderApp(c, '/practice/fork');
    await screen.findByRole('heading', { name: 'Find the best move' });
    expect(screen.queryByRole('button', { name: 'Try again' })).toBeNull();
    await type('d4');
    await screen.findByRole('heading', { name: 'Solved' });
    await userEvent.click(within(screen.getByRole('group', { name: 'This puzzle' })).getByRole('button', { name: 'Try again' }));
    expect(screen.getByRole('heading', { name: 'Find the best move' })).toBeInTheDocument();
    await type('d4');
    expect(await screen.findByText(/Practice: it was counted the first time\./)).toBeInTheDocument();
    expect(c.practiceAnswers).toHaveLength(1);
  });

  it('10bf-15: Play it again ends an endgame drill and starts the same one', async () => {
    const c = history();
    renderApp(c, '/play');
    await userEvent.click(await screen.findByRole('button', { name: /the drill vs loosepawn_rk/ }));
    await screen.findByTestId('drill-goal');
    await resign();
    await userEvent.click(await screen.findByRole('button', { name: 'Play it again' }));
    expect(await screen.findByTestId('drill-goal')).toBeInTheDocument();
    expect(c.calls.filter((call) => call === 'drillStart:5:full:unlimited')).toHaveLength(2);
    await resign();
    expect(await screen.findByText('Not converted. Practice. It still comes back on 26 Nov 2026.')).toBeInTheDocument();
  });
});
