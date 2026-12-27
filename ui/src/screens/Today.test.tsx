import { screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { ApiFailure } from '../api/client';
import { FakeClient, sampleGames, savedSettings } from '../api/fake';
import { sampleToday } from '../api/fixtures';
import type { TodayPage } from '../api/client';
import { renderApp, withOverrides } from '../test-utils';
import { endSession } from './todaySession';

const today = () => new FakeClient({ settings: savedSettings(), games: sampleGames(12), analysed: true, today: true });
/** The sample day with some of it changed: the way to put the page in any state of the day. */
const day = (change: (page: TodayPage) => TodayPage) =>
  withOverrides(today(), { todayPage: () => Promise.resolve(change(sampleToday(false))) });

describe('Today', () => {
  beforeEach(() => endSession());

  it('S10t-1: Today has the four squares once a game is analysed', async () => {
    renderApp(today(), '/');
    expect(await screen.findByRole('heading', { name: 'Three things to train today', level: 1 })).toBeInTheDocument();
    expect(screen.getByText('Thursday 10 December')).toBeInTheDocument();
    const repeat = screen.getByRole('region', { name: 'Part 1: Repeat' });
    expect(repeat).toHaveTextContent('Get 7 old mistakes right');
    expect(repeat).toHaveTextContent('3 puzzles and 4 endgame drills to repeat');
    expect(within(repeat).getByRole('link', { name: '4 endgame drills' })).toHaveAttribute('href', '/play');
    expect(within(repeat).getByRole('link', { name: 'Repeat them' })).toHaveAttribute('href', '/puzzles/1');
    const fresh = screen.getByRole('region', { name: 'Part 2: New puzzles' });
    expect(fresh).toHaveTextContent('Spot the threat before you move');
    expect(fresh).toHaveTextContent('From your second weakness: Ignored a threat. 5 positions from your own games.');
    const game = screen.getByRole('region', { name: 'Part 3: One game' });
    expect(game).toHaveTextContent('See where this game turned');
    expect(game).toHaveTextContent('ignores the threat to your bishop');
    expect(game).toHaveTextContent('vs Slowstarter_rk');
    expect(within(game).getByRole('link', { name: 'Open move 19' })).toHaveAttribute('href', expect.stringContaining('/games/275?move=38'));
  });

  it('S10br-14: an opening that was learned is one of the things to repeat, and a day can have only that', async () => {
    const lesson = { kind: 'lesson', to: '/learn/white:Scotch Game', label: 'Scotch Game' };
    const both = renderApp(new FakeClient({ settings: savedSettings(), games: sampleGames(12), analysed: true, today: true, learned: 'due' }), '/');
    const repeat = await screen.findByRole('region', { name: 'Part 1: Repeat' });
    // it is not an old mistake
    expect(repeat).toHaveTextContent('Get 7 old mistakes right');
    expect(repeat).toHaveTextContent('3 puzzles, 4 endgame drills and 1 opening to repeat.');
    expect(within(repeat).getByRole('link', { name: '1 opening' })).toHaveAttribute('href', '/learn/white:Scotch Game');
    expect(screen.getByText(/^Every position comes from your own games, or from an opening you learned\./)).toBeInTheDocument();
    both.unmount();

    renderApp(day((p) => ({ ...p, reviews: { puzzles: 0, endgames: 0, lines: 0, lessons: 1 }, steps: [lesson, ...p.steps.filter((s) => s.kind !== 'review' && s.kind !== 'endgames')] })), '/');
    const only = await screen.findByRole('region', { name: 'Part 1: Repeat' });
    expect(only).toHaveTextContent('Repeat 1 opening you learned');
    expect(only).toHaveTextContent('Play it from memory. The better it goes, the longer it waits before it comes back.');
    await userEvent.click(within(only).getByRole('link', { name: 'Repeat it' }));
    // its address opens the lesson, on the part from memory
    expect(await screen.findByRole('heading', { name: 'Scotch Game' })).toBeInTheDocument();
  });

  it('S10ax-10: the five puzzles are five links, and Solve opens the first that is not done', async () => {
    renderApp(
      day((p) => ({ ...p, new_puzzles: p.new_puzzles && { ...p.new_puzzles, done: 2 }, steps: p.steps.filter((s) => s.to !== '/puzzles/16' && s.to !== '/puzzles/108') })),
      '/',
    );
    const fresh = await screen.findByRole('region', { name: 'Part 2: New puzzles' });
    const five = within(within(fresh).getByRole('group', { name: '2 of 5 done' })).getAllByRole('link');
    expect(five.map((l) => l.getAttribute('href'))).toEqual(['/puzzles/16', '/puzzles/108', '/puzzles/88', '/puzzles/30', '/puzzles/63']);
    expect(five[0]).toHaveAccessibleName('Puzzle 1 (done)');
    expect(five[2]).toHaveAccessibleName('Puzzle 3');
    expect(within(fresh).getByRole('link', { name: 'Solve the next 3' })).toHaveAttribute('href', '/puzzles/88');
    // one done: the hero goes on instead of starting
    expect(screen.getByRole('heading', { name: 'Three things to train today' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Go on with part 1' })).toBeInTheDocument();
  });

  it('S10ax-11: with every part done the first square says so and offers progress and play', async () => {
    renderApp(
      day((p) => ({
        ...p,
        reviews: { puzzles: 0, endgames: 0, lines: 0, lessons: 0 },
        new_puzzles: p.new_puzzles && { ...p.new_puzzles, done: 5 },
        games_today: 1,
        steps: [],
      })),
      '/',
    );
    expect(await screen.findByRole('heading', { name: 'Done for today', level: 1 })).toBeInTheDocument();
    expect(screen.getByText('You solved 5 and looked at 1 game. Tomorrow brings five new puzzles.')).toBeInTheDocument();
    expect(screen.getByRole('link', { name: 'See my progress' })).toHaveAttribute('href', '/dashboard');
    expect(screen.getByRole('link', { name: 'Play a game' })).toHaveAttribute('href', '/play');
    expect(screen.getByRole('region', { name: 'Part 1: Repeat' })).toHaveTextContent('Nothing is due today.');
    expect(screen.getByRole('region', { name: 'Part 2: New puzzles' })).toHaveTextContent('puzzles solved');
  });

  it('shows a day with nothing in it without a dead button', async () => {
    renderApp(day((p) => ({ ...p, reviews: { puzzles: 0, endgames: 0, lines: 0, lessons: 0 }, new_puzzles: null, game: null, steps: [] })), '/');
    expect(await screen.findByRole('heading', { name: 'Nothing to do today', level: 1 })).toBeInTheDocument();
    expect(screen.getByRole('link', { name: 'Play a game' })).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Start training' })).toBeNull();
  });

  it('S10ax-11: Fetch new games and Import a PGN file sit on top, with the account and its newest game', async () => {
    renderApp(today(), '/');
    expect(await screen.findByText('Chess.com, newest game 18 Nov 2026')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Fetch new games' })).toBeEnabled();
    expect(screen.getByRole('button', { name: 'Import a PGN file' })).toBeEnabled();
    expect(screen.getByLabelText('Import a PGN file')).toHaveAttribute('type', 'file');
  });

  it('S10t-6: with no analysed game Start is the Welcome page of today', async () => {
    renderApp(new FakeClient({ settings: savedSettings(), games: sampleGames(3) }), '/');
    expect(await screen.findByRole('heading', { name: 'Welcome back' })).toBeInTheDocument();
    expect(screen.queryByRole('heading', { name: 'Today' })).toBeNull();
  });

  it('a Today that cannot be read leaves the Welcome page, not an error', async () => {
    const good = today();
    const client = withOverrides(good, {
      todayPage: () => Promise.reject(new ApiFailure({ code: 'store_failed', message: 'locked' })),
    });
    renderApp(client, '/');
    expect(await screen.findByRole('heading', { name: 'Welcome back' })).toBeInTheDocument();
    expect(screen.queryByRole('alert')).toBeNull();
  });

  it('S10t-5: Start session walks the steps in order with a bar, then the done screen', async () => {
    renderApp(today(), '/');
    await userEvent.click(await screen.findByRole('button', { name: 'Start training' }));
    const bar = screen.getByRole('region', { name: "Today's session" });
    expect(bar).toHaveTextContent('1 of 10');
    expect(within(bar).getByRole('progressbar', { name: 'Session progress' })).toHaveAttribute('aria-valuenow', '1');
    expect(within(bar).getByText('Puzzle review')).toBeInTheDocument();
    // three puzzle reviews, then the endgame drills under Play
    for (let n = 2; n <= 3; n += 1) {
      await userEvent.click(within(bar).getByRole('button', { name: 'Next' }));
      expect(bar).toHaveTextContent(`${n} of 10`);
    }
    await userEvent.click(within(bar).getByRole('button', { name: 'Next' }));
    expect(bar).toHaveTextContent('4 of 10');
    expect(bar).toHaveTextContent('Endgame drills (4 due)');
    // the five new puzzles, then the game
    for (let n = 5; n <= 9; n += 1) {
      await userEvent.click(within(bar).getByRole('button', { name: 'Next' }));
      expect(bar).toHaveTextContent(`${n} of 10`);
      expect(bar).toHaveTextContent('New puzzle');
    }
    await userEvent.click(within(bar).getByRole('button', { name: 'Next' }));
    expect(bar).toHaveTextContent('10 of 10');
    expect(bar).toHaveTextContent('Game to look at');
    await userEvent.click(within(bar).getByRole('button', { name: 'Finish' }));
    expect(await screen.findByRole('heading', { name: 'Done for today' })).toBeInTheDocument();
    expect(screen.getByText('7 reviews, 5 new puzzles, 1 game.')).toBeInTheDocument();
    expect(screen.queryByRole('region', { name: "Today's session" })).toBeNull();
    await userEvent.click(screen.getByRole('button', { name: 'Back to Today' }));
    // the walk opened the game's review, so that part is done and the first square counts it
    expect(await screen.findByRole('heading', { name: 'One done, two to go', level: 1 })).toBeInTheDocument();
    expect(screen.getByRole('region', { name: 'Part 3: One game' })).toHaveTextContent('Game looked at');
  });

  it('Stop leaves the session and the bar', async () => {
    renderApp(today(), '/');
    await userEvent.click(await screen.findByRole('button', { name: 'Start training' }));
    await userEvent.click(within(screen.getByRole('region', { name: "Today's session" })).getByRole('button', { name: 'Stop' }));
    expect(screen.queryByRole('region', { name: "Today's session" })).toBeNull();
  });

  it('S10t-3: opening a game review notes it, and Today then offers the next game on request', async () => {
    const client = today();
    const { unmount } = renderApp(client, '/games/12');
    await screen.findByRole('heading', { level: 1 });
    expect(client.reviewedGames).toEqual([12]);
    unmount();
    renderApp(client, '/');
    const game = await screen.findByRole('region', { name: 'Part 3: One game' });
    // the part is done after one game; the next one waits behind a button, with no limit
    expect(game).toHaveTextContent('Game looked at');
    expect(game).toHaveTextContent('That is enough for today.');
    await userEvent.click(within(game).getByRole('button', { name: 'Show me another' }));
    expect(within(game).getByRole('link', { name: 'Open move 16' })).toHaveAttribute('href', expect.stringContaining('/games/280?move=32'));
    expect(game).toHaveTextContent('vs Quietmove_rk');
    expect(within(game).queryByRole('button', { name: 'Show me another' })).toBeNull();
  });

  it('S10t-7: the session never links to Lichess practice', async () => {
    renderApp(today(), '/');
    await screen.findByRole('heading', { name: 'Three things to train today', level: 1 });
    for (const link of screen.getAllByRole('link')) {
      expect(link.getAttribute('href') ?? '').not.toContain('/practice');
    }
  });
});
