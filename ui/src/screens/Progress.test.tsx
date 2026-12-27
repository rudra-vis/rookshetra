import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';
import { ApiFailure } from '../api/client';
import { FakeClient, sampleGames, savedSettings } from '../api/fake';
import { FAMILIES, PROGRESS_BARS, emptyProgress, sampleProgress } from '../api/fixtures';
import { renderApp, withOverrides } from '../test-utils';
import { countOf, percent, showMeLink } from './Progress';
import { dayText, lostText } from './words';

// every game counted, as the older tests of the page expect; the speed choice has its own tests
const full = () => new FakeClient({ settings: { ...savedSettings(), progress_speed: 'all' }, games: sampleGames(12), analysed: true, progress: true });
const unchosen = () => new FakeClient({ settings: savedSettings(), games: sampleGames(12), analysed: true, progress: true });

/** Opens the page and presses "All the numbers". */
async function numbers(client: FakeClient = full()) {
  renderApp(client, '/dashboard');
  await userEvent.click(await screen.findByRole('button', { name: 'All the numbers' }));
}

/** The numbers view's section with this heading. */
async function sectionOf(name: string): Promise<HTMLElement> {
  const heading = await screen.findByRole('heading', { level: 2, name });
  return heading.closest('section') as HTMLElement;
}

/** The row of a section whose first text is this name. */
function rowOf(section: HTMLElement, name: string): HTMLElement {
  const row = [...section.querySelectorAll<HTMLElement>('.nr')].find((r) => r.querySelector('span')?.textContent === name);
  if (!row) {
    throw new Error(`no row "${name}"`);
  }
  return row;
}

describe('Progress by speed (Step 10bi)', () => {
  const speeds = () => screen.findByRole('group', { name: 'Speed' });

  it('S10bi-9: offers each speed with its count, starts on the biggest and counts its games', async () => {
    renderApp(unchosen(), '/dashboard');
    const group = await speeds();
    expect(within(group).getAllByRole('button').map((b) => b.textContent)).toEqual(['All speeds 150', 'Bullet 7', 'Blitz 8', 'Rapid 135']);
    expect(within(group).getByRole('button', { name: 'Rapid 135' })).toHaveAttribute('aria-pressed', 'true');
  });

  it('S10bi-9: the choice is kept as a setting and the page reads again', async () => {
    const client = unchosen();
    renderApp(client, '/dashboard');
    await userEvent.click(within(await speeds()).getByRole('button', { name: 'Blitz 8' }));
    await waitFor(async () => expect((await client.getSettings()).progress_speed).toBe('blitz'));
    await waitFor(() => expect(screen.getByRole('button', { name: 'Blitz 8' })).toHaveAttribute('aria-pressed', 'true'));
    // eight games are too few to compare: the page says how many more, as before
    await userEvent.click(screen.getByRole('button', { name: 'All the numbers' }));
    expect(await screen.findByText(/8 analysed so far, 42 more needed\./)).toBeInTheDocument();
  });

  it('S10bi-9: a library with no games offers no choice', async () => {
    renderApp(new FakeClient({ settings: savedSettings() }), '/dashboard');
    expect(await screen.findByRole('heading', { name: 'Nothing to show yet' })).toBeInTheDocument();
    expect(screen.queryByRole('group', { name: 'Speed' })).toBeNull();
  });
});

describe('Progress', () => {
  it('says it is loading', () => {
    renderApp(new FakeClient({ hang: ['progressPage'] }), '/dashboard');
    expect(screen.getByRole('status')).toHaveTextContent('Loading your progress…');
  });

  it('says there is nothing yet and points to Start, where games are fetched', async () => {
    renderApp(new FakeClient(), '/dashboard');
    expect(await screen.findByRole('heading', { name: 'Nothing to show yet' })).toBeInTheDocument();
    expect(screen.getByRole('link', { name: 'Fetch my games' })).toHaveAttribute('href', '/');
  });

  it('shows the reason and tries again', async () => {
    let attempts = 0;
    const good = full();
    const client = withOverrides(good, {
      progressPage: (all: boolean) => {
        attempts += 1;
        return attempts === 1 ? Promise.reject(new ApiFailure({ code: 'store_failed', message: 'The database is locked.' })) : good.progressPage(all);
      },
    });
    renderApp(client, '/dashboard');
    expect(await screen.findByRole('alert')).toHaveTextContent('database is locked');
    await userEvent.click(screen.getByRole('button', { name: 'Try again' }));
    expect(await screen.findByRole('heading', { name: 'Progress' })).toBeInTheDocument();
  });

  it('S10s-1: the top card names the biggest weakness, with Show me and the few-puzzles line', async () => {
    renderApp(full(), '/dashboard');
    const card = await screen.findByRole('region', { name: 'What costs me most?' });
    expect(within(card).getByRole('heading', { name: 'Silly move', level: 2 })).toBeInTheDocument();
    expect(within(card).getByText(/Your biggest weakness lately: silly moves/)).toBeInTheDocument();
    expect(within(card).getByRole('link', { name: 'Show me (413 moves)' })).toHaveAttribute('href', '/games?view=moments&q=silly');
    expect(within(card).queryByRole('link', { name: /^Train this/ })).toBeNull();
    expect(within(card).getByText('Few puzzles of this kind yet: look at the moments instead.')).toBeInTheDocument();
    expect(within(card).getByRole('link', { name: 'To train now: Ignored a threat (32 puzzles)' })).toHaveAttribute('href', '/puzzles?group=reason:ignored_threat');
  });

  it('S10s-2: All games re-ranks, and Train this opens the hub on that group', async () => {
    renderApp(full(), '/dashboard');
    await screen.findByRole('heading', { name: 'Silly move', level: 2 });
    await userEvent.click(screen.getByRole('button', { name: 'All games' }));
    const card = await screen.findByRole('region', { name: 'What costs me most?' });
    await within(card).findByRole('heading', { name: 'Hung a piece', level: 2 });
    expect(within(card).getByRole('link', { name: 'Train this (16 puzzles)' })).toHaveAttribute('href', '/puzzles?group=reason:hung_piece');
    expect(within(card).getByRole('link', { name: 'Show me (164 moves)' })).toHaveAttribute('href', '/games?view=moments&q=hung+piece');
    expect(screen.getByRole('button', { name: 'All games' })).toHaveAttribute('aria-pressed', 'true');
  });

  it('S10ax-33: the four questions are answered in big words and nothing else is on the page', async () => {
    renderApp(new FakeClient({ settings: savedSettings(), games: sampleGames(12), analysed: true, progress: true, families: FAMILIES }), '/dashboard');
    const better = await screen.findByRole('region', { name: 'Am I getting better?' });
    expect(within(better).getByRole('heading', { name: 'No real change yet' })).toBeInTheDocument();
    expect(better).toHaveTextContent('33 in 100 moves were weak in your last 25 games, 38 in the 25 before. That can still be luck.');
    const wins = screen.getByRole('region', { name: 'Do I win my won games?' });
    expect(within(wins).getByRole('heading', { name: '87 of 169' })).toBeInTheDocument();
    expect(wins).toHaveTextContent('You also saved 19 of 95 lost ones.');
    expect(within(wins).getByRole('img', { name: '87 won, 12 drawn, 70 lost' })).toBeInTheDocument();
    expect(within(wins).getByRole('link', { name: 'Show me the 169 games where I was winning' })).toHaveAttribute('href', '/games?view=moments&q=was+winning');
    const opening = screen.getByRole('region', { name: 'Which opening needs work?' });
    expect(await within(opening).findByRole('heading', { name: 'Scandinavian Defense' })).toBeInTheDocument();
    expect(within(opening).getByRole('link', { name: 'Open it' })).toHaveAttribute('href', '/openings/Scandinavian%20Defense?side=black');
    expect(opening).toHaveTextContent('6 games as Black, 2 won.');
    // every other number is behind one button
    expect(screen.queryByRole('heading', { name: 'The numbers' })).toBeNull();
    expect(screen.getByRole('button', { name: 'All the numbers' })).toBeInTheDocument();
  });

  it('S10ax-33: with no opening marked to work on, the weakest one of the old numbers stands in', async () => {
    renderApp(full(), '/dashboard');
    const opening = await screen.findByRole('region', { name: 'Which opening needs work?' });
    expect(await within(opening).findByRole('heading', { name: 'Scandinavian Defence' })).toBeInTheDocument();
    expect(opening).toHaveTextContent('Early mistakes large, in 4 games.');
    expect(within(opening).getByRole('link', { name: 'Your openings' })).toHaveAttribute('href', '/openings');
  });

  it('S10bt-8: names no opening until the list of openings has come', async () => {
    let answer: (families: typeof FAMILIES) => void = () => undefined;
    const client = withOverrides(full(), { openingFamilies: () => new Promise((resolve) => (answer = resolve)) });
    renderApp(client, '/dashboard');
    const opening = await screen.findByRole('region', { name: 'Which opening needs work?' });
    expect(opening).toHaveAttribute('aria-busy', 'true');
    // not the weakest one of the numbers (it is often another), and not "None yet"
    expect(opening).toHaveTextContent(/^Which opening needs work\?$/);
    answer(FAMILIES);
    expect(await within(opening).findByRole('heading', { name: 'Scandinavian Defense' })).toBeInTheDocument();
    expect(opening).toHaveAttribute('aria-busy', 'false');
  });

  it('S10bt-8: when that list cannot be read, the weakest one of the numbers stands in', async () => {
    const broken = { code: 'store_failed', message: 'Cannot read your games.' };
    renderApp(new FakeClient({ settings: { ...savedSettings(), progress_speed: 'all' }, games: sampleGames(12), analysed: true, progress: true, families: FAMILIES, fail: { openingFamilies: broken } }), '/dashboard');
    const opening = await screen.findByRole('region', { name: 'Which opening needs work?' });
    expect(await within(opening).findByRole('heading', { name: 'Scandinavian Defence' })).toBeInTheDocument();
  });

  it('S10ax-33: the rows under the top weakness are ranked, and those with puzzles open them', async () => {
    renderApp(full(), '/dashboard');
    const list = await screen.findByRole('list', { name: 'Winning chance lost in 100 moves' });
    const rows = within(list).getAllByRole('listitem');
    expect(rows.map((r) => r.textContent)).toEqual(['Silly move89', 'Ignored a threat87', 'Hung a piece76', 'Missed a win66', 'Missed a mate7']);
    expect(rows[0]?.tagName).toBe('DIV');
    expect(rows[1]).toHaveAttribute('href', '/puzzles?group=reason:ignored_threat');
  });

  it('S10bb-4: the chart has a dot for each of the last 100 games, and All games shows every one', async () => {
    renderApp(full(), '/dashboard');
    const better = await screen.findByRole('region', { name: 'Am I getting better?' });
    expect(within(better).getByRole('group', { name: /Accuracy of each of your last 100 games/ })).toBeInTheDocument();
    expect(within(better).getAllByRole('link', { name: /^Game against / })).toHaveLength(100);
    expect(better.querySelectorAll('.band')).toHaveLength(2);
    // the bands are labelled with the pile and its average
    expect(better).toHaveTextContent(/Last 25: \d\d\.\d%/);
    expect(better).toHaveTextContent(/25 before: \d\d\.\d%/);
    await userEvent.click(screen.getByRole('button', { name: 'All games' }));
    const all = await screen.findByRole('region', { name: 'Am I getting better?' });
    expect(within(all).getAllByRole('link', { name: /^Game against / })).toHaveLength(150);
  });

  it('S10bb-4: the rating tab names its speed and has a dot for each rated game', async () => {
    renderApp(full(), '/dashboard');
    const better = await screen.findByRole('region', { name: 'Am I getting better?' });
    await userEvent.click(within(better).getByRole('button', { name: 'Rapid rating' }));
    expect(within(better).getByRole('button', { name: 'Rapid rating' })).toHaveAttribute('aria-pressed', 'true');
    expect(within(better).getByRole('group', { name: /Rapid rating of each of your last \d+ games/ })).toBeInTheDocument();
    // a game with no rating has no dot: nothing is made up
    const dots = within(better).getAllByRole('link', { name: /^Game against / });
    expect(dots.length).toBeLessThan(100);
    expect(dots.length).toBeGreaterThan(90);
    expect(dots.every((d) => /rating \d{4}/.test(d.getAttribute('aria-label') ?? ''))).toBe(true);
    await userEvent.click(within(better).getByRole('button', { name: 'Accuracy' }));
    expect(within(better).getByRole('group', { name: /Accuracy of each/ })).toBeInTheDocument();
  });

  it('S10bb-5: hovering a dot shows its card, and leaving hides it', async () => {
    renderApp(full(), '/dashboard');
    const better = await screen.findByRole('region', { name: 'Am I getting better?' });
    const dots = within(better).getAllByRole('link', { name: /^Game against / });
    const last = dots[dots.length - 1] as HTMLElement;
    expect(within(better).queryByRole('status')).toBeNull();
    await userEvent.hover(last);
    const card = within(better).getByRole('status');
    expect(card).toHaveTextContent(dayText('2026-12-14'));
    expect(card).toHaveTextContent(/(Won|Drawn|Lost) against /);
    expect(card).toHaveTextContent(/Accuracy \d\d\.\d%/);
    expect(card).toHaveTextContent(/\d weak moves?/);
  });

  it('S10bb-5: a click or Enter on a dot opens the game in Review; the arrow keys move between dots', async () => {
    const client = full();
    renderApp(client, '/dashboard');
    const better = await screen.findByRole('region', { name: 'Am I getting better?' });
    const dots = within(better).getAllByRole('link', { name: /^Game against / });
    const last = dots[dots.length - 1] as HTMLElement;
    expect(last).toHaveAttribute('tabindex', '0');
    expect(dots[0]).toHaveAttribute('tabindex', '-1');
    last.focus();
    await userEvent.keyboard('{ArrowLeft}');
    expect(dots[dots.length - 2]).toHaveFocus();
    await userEvent.keyboard('{ArrowRight}{Home}');
    expect(dots[0]).toHaveFocus();
    await userEvent.keyboard('{Enter}');
    await waitFor(() => expect(client.calls).toContain('reviewGame:1050'));
  });

  it('S10bb-6: three facts under the chart: best and worst game open it, the change says luck or not', async () => {
    const client = full();
    renderApp(client, '/dashboard');
    const better = await screen.findByRole('region', { name: 'Am I getting better?' });
    const best = within(better).getByRole('button', { name: /^Best game/ });
    expect(best).toHaveTextContent(/\d\d\.\d%against .+, \d+ \w{3} 2026/);
    expect(within(better).getByRole('button', { name: /^Worst game/ })).toBeInTheDocument();
    expect(better).toHaveTextContent('Against the 25 beforeAbout the samecould be luck');
    await userEvent.click(within(better).getByRole('button', { name: 'Rapid rating' }));
    expect(within(better).getByRole('button', { name: /^Highest rating/ })).toBeInTheDocument();
    expect(within(better).getByRole('button', { name: /^Lowest rating/ })).toBeInTheDocument();
    expect(better).toHaveTextContent(/Over the last 25 games[+−]\d+ points/);
    await userEvent.click(within(better).getByRole('button', { name: /^Best game|Highest rating/ }).closest('button') ?? better);
  });

  it('S10bb-6: a verdict beyond luck says so, and with no rating in the games there is no rating choice', async () => {
    const page = sampleProgress(false);
    const chart = page.chart;
    const client = withOverrides(full(), {
      progressPage: () =>
        Promise.resolve({
          ...page,
          chart: chart === null ? null : { ...chart, speed: null, points: chart.points.map((p) => ({ ...p, rating: null })) },
          better: { trend: 'better', title: 'Fewer weak moves now', sentence: '6 in 100 moves were weak in your last 25 games, 14 in the 25 before. That is more than luck.' },
        }),
    });
    renderApp(client, '/dashboard');
    const better = await screen.findByRole('region', { name: 'Am I getting better?' });
    expect(within(better).getByRole('heading', { name: 'Fewer weak moves now' })).toBeInTheDocument();
    // Step 10bk: accuracy and the mistake menu stay, the rating choice does not
    expect(within(within(better).getByRole('group', { name: 'The line on the chart' })).getAllByRole('button').map((b) => b.textContent)).toEqual(['Accuracy']);
    expect(better).toHaveTextContent('Against the 25 beforeBettermore than luck');
  });

  it('S10bb-9: no analysed game, one game, and too few games each say so in plain words', async () => {
    const hang = (analysed: number) => new FakeClient({ settings: savedSettings(), games: sampleGames(12), analysed: true, progress: true, progressGames: analysed });
    const { unmount } = renderApp(hang(0), '/dashboard');
    expect(await screen.findByText(/No analysed game yet\. Analyse one/)).toBeInTheDocument();
    expect(screen.queryByRole('group', { name: /of each of your last/ })).toBeNull();
    unmount();
    const one = renderApp(hang(1), '/dashboard');
    expect(await screen.findByText(/One game so far/)).toBeInTheDocument();
    expect(screen.getAllByRole('link', { name: /^Game against / })).toHaveLength(1);
    one.unmount();
    renderApp(hang(8), '/dashboard');
    const better = await screen.findByRole('region', { name: 'Am I getting better?' });
    expect(within(better).getByRole('heading', { name: 'Not enough games yet' })).toBeInTheDocument();
    expect(better).toHaveTextContent('The bars compare your last 25 games with the 25 before: 8 analysed so far, 42 more needed.');
    expect(within(better).getAllByRole('link', { name: /^Game against / })).toHaveLength(8);
    expect(better.querySelectorAll('.band')).toHaveLength(0);
    expect(within(better).queryByRole('button', { name: /^Best game/ })).toBeNull();
  });

  it('S10bb-8: All the numbers has a five-way switch; a choice the games cannot fill is off, says why and offers Analyse more', async () => {
    const client = new FakeClient({ settings: { ...savedSettings(), progress_speed: 'all' }, games: sampleGames(12), analysed: true, progress: true, progressGames: 150, families: FAMILIES });
    await numbers(client);
    const section = await sectionOf('Last 25 games and the 25 before');
    const choice = (n: number) => within(section).getByRole('button', { name: String(n) });
    expect(choice(25)).toHaveAttribute('aria-pressed', 'true');
    for (const n of [10, 25, 50]) {
      expect(choice(n)).toBeEnabled();
    }
    for (const n of [100, 200]) {
      expect(choice(n)).toBeDisabled();
    }
    expect(choice(100)).toHaveAttribute('data-tip', '100 needs 200 analysed games, you have 150');
    expect(section).toHaveTextContent('100 needs 200 analysed games, you have 150.');
    await userEvent.click(within(section).getByRole('button', { name: 'Analyse more' }));
    expect(client.calls).toContain('analyseMore');
    expect(section).toHaveTextContent('Analysing more games now');
  });

  it('S10bb-8: a choice is saved, the numbers and the sentence follow it, and it is remembered', async () => {
    const client = new FakeClient({ settings: { ...savedSettings(), progress_speed: 'all' }, games: sampleGames(12), analysed: true, progress: true, progressGames: 150, families: FAMILIES });
    await numbers(client);
    await userEvent.click(within(await sectionOf('Last 25 games and the 25 before')).getByRole('button', { name: '10' }));
    // the page reads again and stays on the numbers view
    const section = await sectionOf('Last 10 games and the 10 before');
    expect(within(section).getByRole('button', { name: '10' })).toHaveAttribute('aria-pressed', 'true');
    expect((await client.getSettings()).progress_window).toBe(10);
    await userEvent.click(screen.getByRole('button', { name: 'Back to the answers' }));
    expect(await screen.findByText(/in your last 10 games, 38 in the 10 before/)).toBeInTheDocument();
    expect(screen.getByText(/Last 10: \d\d\.\d%/)).toBeInTheDocument();
  });

  it('S10ax-33: no won position yet says so and shows no bar and no share', async () => {
    const page = sampleProgress(false);
    const client = withOverrides(full(), {
      progressPage: () => Promise.resolve({ ...page, won: { ...(page.won as NonNullable<typeof page.won>), reached: 0, won: 0, drawn: 0, lost: 0 } }),
    });
    renderApp(client, '/dashboard');
    const wins = await screen.findByRole('region', { name: 'Do I win my won games?' });
    expect(within(wins).getByRole('heading', { name: 'No won position yet' })).toBeInTheDocument();
    expect(within(wins).queryByRole('img')).toBeNull();
    expect(wins).not.toHaveTextContent('%');
  });

  it('S10ba-6: the numbers view has the mockup’s sections, in its order', async () => {
    await numbers();
    const names = (await screen.findAllByRole('heading', { level: 2 })).map((h) => h.textContent);
    expect(names).toEqual([
      'In short',
      'Last 25 games and the 25 before',
      'Why moves went wrong',
      'By part of the game',
      'By piece',
      'By clock',
      'Castling',
      'What lost your games',
      'Won and lost positions',
    ]);
  });

  it('S10ba-6 (was S10s-3): each row of the last 25 games shows now, was and an arrow only for a change bigger than luck', async () => {
    await numbers();
    const section = await sectionOf('Last 25 games and the 25 before');
    // better (down in weak moves) has an up arrow, worse a down one, the same none; "was" always shows
    const silly = rowOf(section, 'Silly move');
    expect(silly).toHaveTextContent('2.3was 10.6');
    expect(silly.querySelector('.arw')).toHaveClass('arw-better');
    expect(silly.querySelector('.arw')).toHaveTextContent('down, better');
    const hung = rowOf(section, 'Hung a piece');
    expect(hung).toHaveTextContent('6.9was 1.2');
    expect(hung.querySelector('.arw')).toHaveClass('arw-worse');
    expect(hung.querySelector('.arw')).toHaveTextContent('up, worse');
    // Step 10bk: a change that could be luck has a grey arrow that still follows the number
    expect(rowOf(section, 'Ignored a threat').querySelector('.arw')).toHaveClass('arw-luck');
    expect(rowOf(section, 'Ignored a threat')).toHaveTextContent('3.7was 1.7');
  });

  it('S10ba-6: the list starts with the rows that moved and a few of the rest, and Show all opens every row', async () => {
    await numbers();
    const section = await sectionOf('Last 25 games and the 25 before');
    const before = section.querySelectorAll('.nr').length;
    // two moved, plus three that did not
    expect(before).toBe(5);
    await userEvent.click(within(section).getByRole('button', { name: `Show all ${String(PROGRESS_BARS.length)}` }));
    expect(section.querySelectorAll('.nr').length).toBe(PROGRESS_BARS.length);
    await userEvent.click(within(section).getByRole('button', { name: 'Show fewer' }));
    expect(section.querySelectorAll('.nr').length).toBe(before);
  });

  it('S10ba-6 (was S10s-4): a row with no moves in one pile of games shows a dash and no arrow', async () => {
    await numbers();
    const section = await sectionOf('Last 25 games and the 25 before');
    await userEvent.click(within(section).getByRole('button', { name: /^Show all/ }));
    const row = rowOf(section, 'Clock 3 to 10 percent left');
    expect(row).toHaveTextContent('–was 33.3');
    expect(row.querySelector('.arw')).toBeNull();
  });

  it('S10ba-6 (was S10s-6): with fewer than 50 games analysed it says how many more are needed instead of rows', async () => {
    const client = new FakeClient({ settings: savedSettings(), games: sampleGames(12), analysed: true });
    renderApp(client, '/dashboard');
    await userEvent.click(await screen.findByRole('button', { name: 'All the numbers' }));
    const section = await sectionOf('Last 25 games and the 25 before');
    expect(section).toHaveTextContent(/12 analysed so far, 38 more needed/);
    expect(section.querySelectorAll('.nr')).toHaveLength(0);
  });

  it('S10ba-6 (was S10s-9): In short has the games, the moves, the accuracy, the weak moves and the puzzles', async () => {
    await numbers();
    const short = await sectionOf('In short');
    expect(rowOf(short, 'Games analysed')).toHaveTextContent('100');
    expect(rowOf(short, 'Your moves')).toHaveTextContent('1,998');
    expect(rowOf(short, 'Accuracy')).toHaveTextContent('64.3%');
    expect(rowOf(short, 'Weak moves')).toHaveTextContent('65833 in 100');
    // the dashboard's own number: 67% of 3 puzzles tried
    expect(rowOf(short, 'Puzzles right')).toHaveTextContent('67%12 tried');
  });

  it('S10ba-6 (was the old numbers with no data): In short says there are no puzzle answers yet', async () => {
    await numbers(new FakeClient({ settings: savedSettings(), games: sampleGames(3) }));
    const short = await sectionOf('In short');
    expect(rowOf(short, 'Puzzles right')).toHaveTextContent('none yet');
  });

  it('S10ba-6: the lists by part of the game, piece and clock show the rate with its count, and each row opens its moments', async () => {
    await numbers();
    const phase = await sectionOf('By part of the game');
    expect(rowOf(phase, 'Opening')).toHaveTextContent('14130 of 948');
    const mid = rowOf(phase, 'Middlegame');
    expect(mid).toHaveTextContent('52392 of 760');
    expect(mid).toHaveAttribute('href', '/games?view=moments&q=middlegame');
    expect(rowOf(await sectionOf('By piece'), 'Queen')).toHaveTextContent('40150 of 374');
    const clock = await sectionOf('By clock');
    expect(rowOf(clock, 'Less than a quarter left')).toHaveTextContent('3799 of 270');
    expect(rowOf(clock, 'More than half left')).toHaveTextContent('23140 of 600');
  });

  it('S10ba-6: why moves went wrong lists every kind, with its weak moves and games, and opens its moments', async () => {
    await numbers();
    const section = await sectionOf('Why moves went wrong');
    expect(section.querySelectorAll('.nr')).toHaveLength(6);
    const silly = rowOf(section, 'Silly move');
    expect(silly).toHaveTextContent('89161 in 62 games');
    expect(silly).toHaveAttribute('href', '/games?view=moments&q=silly');
    expect(rowOf(section, 'Missed only move')).toHaveTextContent('46 in 5 games');
  });

  it('S10bo-29: one lost game is not "each of 1 lost games"', () => {
    expect(lostText(0)).toBe('');
    expect(lostText(1)).toBe('The move that turned your one lost game.');
    expect(lostText(1200)).toBe('The move that turned each of 1,200 lost games.');
  });

  it('S10ba-6: castling, what lost your games and the won and lost positions', async () => {
    await numbers();
    const castling = await sectionOf('Castling');
    expect(rowOf(castling, 'Castled kingside')).toHaveTextContent('56%62 games');
    expect(rowOf(castling, 'Never castled')).toHaveTextContent('75of 146 games');
    const lost = await sectionOf('What lost your games');
    expect(lost).toHaveTextContent('The move that turned each of 79 lost games.');
    expect(rowOf(lost, 'Other mistake')).toHaveTextContent('28');
    // the biggest first
    expect([...lost.querySelectorAll('.nr')].map((r) => r.querySelector('span')?.textContent)).toEqual(['Other mistake', 'Hung piece', 'Ignored threat']);
    const positions = await sectionOf('Won and lost positions');
    expect(rowOf(positions, 'You were winning')).toHaveTextContent('169won 87, drew 12, lost 70');
    expect(rowOf(positions, 'You were losing')).toHaveTextContent('95saved 19');
  });

  it('S10ba-6 (was S10s-8): a percentage in the numbers view has its count in the same row', async () => {
    await numbers();
    await sectionOf('In short');
    const rows = [...document.querySelectorAll('.pr-nums .nr')];
    expect(rows.length).toBeGreaterThan(30);
    for (const row of rows) {
      const text = row.textContent ?? '';
      if (/\d%/.test(text) && row.querySelector('small') === null) {
        throw new Error(`a percentage has no count beside it in: ${text}`);
      }
    }
    // and the check can fail: a bare percentage row has no small text
    const bare = document.createElement('div');
    bare.innerHTML = '<div class="nr"><span>Accuracy</span><b>64%</b></div>';
    expect(/\d%/.test(bare.textContent ?? '') && bare.querySelector('small') === null).toBe(true);
  });

  it('S10ba-6 (was the All weak moves check): the rows of the last 25 games are plain rows, and a row with no Show me words is not a link', async () => {
    await numbers();
    const section = await sectionOf('Last 25 games and the 25 before');
    await userEvent.click(within(section).getByRole('button', { name: /^Show all/ }));
    expect(rowOf(section, 'All weak moves').tagName).toBe('DIV');
    expect(rowOf(section, 'Missed pin').tagName).toBe('DIV');
    // a list that has the words for it links; one that has none does not
    const page = sampleProgress(false);
    expect(page.all_costs.every((c) => c.show_me !== '')).toBe(true);
    expect(within(await sectionOf('Why moves went wrong')).queryAllByRole('link').length).toBe(page.all_costs.length);
  });

  it('S10ba-6 (was S10s-5): a cost row whose group has only Lichess puzzles opens the Lichess practice page', async () => {
    const page = sampleProgress(false);
    const [first, ...rest] = page.costs;
    const client = withOverrides(full(), {
      progressPage: () => Promise.resolve({ ...page, costs: [{ ...(first as NonNullable<typeof first>), train: { kind: 'lichess', puzzles: 0, to: '/practice/pin', label: 'Train this (Lichess puzzles)' } }, ...rest] }),
    });
    renderApp(client, '/dashboard');
    const costs = await screen.findByRole('region', { name: 'What costs me most?' });
    expect(within(costs).getAllByRole('listitem')[0]).toHaveAttribute('href', '/practice/pin');
  });

  it('S10ba-6: the Last 100 and All games switch stays and counts the other games', async () => {
    await numbers();
    expect(await sectionOf('In short')).toHaveTextContent('Games analysed100');
    await userEvent.click(screen.getByRole('button', { name: 'All games' }));
    // the numbers view stays open when the games change
    const short = await sectionOf('In short');
    expect(rowOf(short, 'Games analysed')).toHaveTextContent('283');
    expect(rowOf(short, 'Weak moves')).toHaveTextContent('1,764');
  });

  it('the helpers word and link the numbers', () => {
    expect(percent(5.84)).toBe('5.8%');
    expect(percent(null)).toBe('none');
    expect(countOf(116, 2000)).toBe('116 of 2,000');
    expect(showMeLink('hung piece')).toBe('/games?view=moments&q=hung+piece');
    expect(dayText('2026-03-04')).toBe('4 Mar 2026');
    expect(PROGRESS_BARS.every((b) => b.show_me === '' || b.show_count > 0)).toBe(true);
    expect(sampleProgress(true).window).toBe('all');
    expect(emptyProgress(3, 0, 1).bars_note).toBeNull();
  });
});

describe('One kind of mistake on the chart (Step 10bk)', () => {
  const chart = () => screen.findByRole('region', { name: 'Am I getting better?' });
  const pick = async (name: string) => {
    await userEvent.click(within(await chart()).getByRole('combobox', { name: 'The mistake on the chart' }));
    await userEvent.click(screen.getByRole('option', { name }));
  };

  it('S10bk-6: the third choice is a menu of all weak moves and each reason', async () => {
    renderApp(full(), '/dashboard');
    await userEvent.click(within(await chart()).getByRole('combobox', { name: 'The mistake on the chart' }));
    expect(screen.getAllByRole('option').map((o) => o.textContent)).toEqual(['All weak moves', 'Missed a mate', 'Greedy capture', 'Hung a piece', 'Ignored a threat', 'Missed the only move', 'Missed a win', 'Moved in time trouble', 'Silly move', 'Other mistake']);
  });

  it('S10bk-7, S10bk-8: per 100 moves, lower is better, and the bands are the rows of the numbers', async () => {
    renderApp(full(), '/dashboard');
    await pick('Silly move');
    const card = await chart();
    expect(within(card).getByRole('heading', { name: 'Silly move' })).toBeInTheDocument();
    expect(card).toHaveTextContent('Lower is better.');
    // the row of All the numbers: 8 of 347 lately, 44 of 415 before (the sample bars)
    expect(card).toHaveTextContent('Last 25: 2.3 in 100');
    expect(card).toHaveTextContent('25 before: 10.6 in 100');
    expect(within(card).getByRole('group', { name: /Silly move per 100 moves of each of your last/ })).toBeInTheDocument();
    const dot = within(card).getAllByRole('link', { name: /silly move: \d+ of \d+ moves/i })[0];
    expect(dot).toBeDefined();
  });

  it('S10bk-6: the chosen kind stays while the app is open', async () => {
    const client = full();
    renderApp(client, '/dashboard');
    await pick('Hung a piece');
    await userEvent.click(screen.getByRole('button', { name: 'All the numbers' }));
    await userEvent.click(screen.getByRole('button', { name: 'Back to the answers' }));
    expect(within(await chart()).getByRole('heading', { name: 'Hung a piece' })).toBeInTheDocument();
    expect(within(await chart()).getByRole('combobox', { name: 'The mistake on the chart' })).toHaveTextContent('Hung a piece');
  });
});

describe('Arrows on All the numbers (Step 10bk)', () => {
  const arrowOf = (row: HTMLElement) => row.querySelector('.arw');

  it('S10bk-9: each row that moved says which way and whether that is better, worse or luck', async () => {
    await numbers();
    const short = await sectionOf('In short');
    expect(arrowOf(rowOf(short, 'Accuracy'))).toHaveTextContent('up, better');
    expect(arrowOf(rowOf(short, 'Accuracy'))).toHaveClass('arw-better');
    expect(arrowOf(rowOf(short, 'Weak moves'))).toHaveTextContent('down, could be luck');
    expect(arrowOf(rowOf(short, 'Weak moves'))).toHaveClass('arw-luck');
    const parts = await sectionOf('By part of the game');
    expect(arrowOf(rowOf(parts, 'Endgame'))).toHaveTextContent('up, worse');
    expect(arrowOf(rowOf(parts, 'Endgame'))).toHaveClass('arw-worse');
    // a reason row follows its own number, the winning chance lost
    const why = await sectionOf('Why moves went wrong');
    expect(arrowOf(rowOf(why, 'Silly move'))).toHaveTextContent('down, better');
  });

  it('S10bk-10: totals, never castled and rows with nothing before have no arrow, and one line explains the signs', async () => {
    await numbers();
    const short = await sectionOf('In short');
    expect(arrowOf(rowOf(short, 'Games analysed'))).toBeNull();
    expect(arrowOf(rowOf(short, 'Your moves'))).toBeNull();
    expect(arrowOf(rowOf(await sectionOf('Castling'), 'Never castled'))).toBeNull();
    expect(screen.getByText(/^Arrows compare your last 25 games with the 25 before/)).toBeInTheDocument();
  });

  it('S10bo-24: Puzzles right has its arrow, and the line on top says what every arrow and a missing one mean', async () => {
    await numbers();
    expect(arrowOf(rowOf(await sectionOf('In short'), 'Puzzles right'))).toHaveTextContent('up, could be luck');
    expect(screen.getByText(/^Arrows compare/)).toHaveTextContent(
      /^Arrows compare your last 25 games with the 25 before, and your last 6 puzzle tries with the 6 before: .* could be luck\. No arrow: no change, or nothing to compare\.$/,
    );
  });

  it('S10bk-10: with too few games there is no line about arrows and none are drawn', async () => {
    await numbers(new FakeClient({ settings: { ...savedSettings(), progress_speed: 'all' }, games: sampleGames(12), analysed: true, progress: true, progressGames: 30 }));
    await sectionOf('In short');
    expect(screen.queryByText(/^Arrows compare/)).toBeNull();
    expect(document.querySelector('.arw')).toBeNull();
  });
});
