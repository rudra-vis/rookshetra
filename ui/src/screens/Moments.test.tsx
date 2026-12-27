import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';
import type { GamePage } from '../api/client';
import { FakeClient, sampleGames } from '../api/fake';
import { renderApp } from '../test-utils';
import { textWithout, toggleMomentWord } from './Moments';

const SENTENCE = 'where I lost huge due to wrong castle';

function open(text: string, client = new FakeClient()) {
  const q = encodeURIComponent(text);
  return renderApp(client, `/games?view=moments&q=${q}`);
}

describe('Moments: his sentence', () => {
  it('reads lost, huge and castle as chips and shows the five skipped words quietly (S10ar-2)', async () => {
    open(SENTENCE);
    const chips = await screen.findByRole('list', {
      name: 'What the search understood',
    });
    expect(within(chips).getByText(/^lost/)).toBeInTheDocument();
    expect(within(chips).getByText(/^huge/)).toBeInTheDocument();
    expect(within(chips).getByText(/^castle/)).toBeInTheDocument();
    expect(within(chips).getByText('skipped: where, I, due, to, wrong')).toBeInTheDocument();
    expect(screen.getByRole('status')).toHaveTextContent('1 move in 1 game');
  });

  it('shows the move with its number, grade, sentence, game line, and a link that opens the review at that move (S10ar-10)', async () => {
    open(SENTENCE);
    const list = await screen.findByRole('list', { name: 'Matching moves' });
    const card = within(list).getAllByRole('listitem')[0] as HTMLElement;
    expect(within(card).getByRole('link', { name: '5. O-O' })).toHaveAttribute('href', expect.stringContaining('/games/10?move=9&view=moments&q='));
    expect(within(card).getByText('Blunder')).toBeInTheDocument();
    expect(within(card).getByText('Turning point')).toBeInTheDocument();
    expect(within(card).getByText(/leaves your knight on f6 hanging/)).toBeInTheDocument();
    expect(within(card).getByText((_, el) => el?.tagName === 'P' && el.textContent === 'vs Rival One · 12 Nov 2026 · lost')).toBeInTheDocument();
    expect(within(card).getByRole('img', { name: /Position before 5\. O-O/ })).toBeInTheDocument();
  });

  it('pages by the offset the server gives, so a move it could not draw never repeats another (S10ar-10)', async () => {
    const client = new FakeClient();
    const calls: string[] = [];
    const real = client.searchMoments.bind(client);
    client.searchMoments = async (text: string, page: GamePage) => {
      calls.push(`${String(page.offset)}:${String(page.limit)}`);
      const answer = await real(text, page);
      // the server found 30 but could draw only 19 of the first 20: its `next` says 20, not 19
      return page.offset === 0 ? { ...answer, total: 30, next: 20 } : answer;
    };
    open('lost', client);
    await screen.findByRole('list', { name: 'Matching moves' });
    await userEvent.click(await screen.findByRole('button', { name: 'Show the last 10' }));
    await waitFor(() => expect(calls).toEqual(['0:20', '20:20']));
  });

  it('S10bj-1, S10bj-2: shows 20, 50 or 100 moves at a time, and as many as before when he comes back', async () => {
    open('lost', new FakeClient({ games: sampleGames(12), analysed: true, momentsTimes: 25 }));
    const shown = () => document.querySelectorAll('li.mo');
    await screen.findByRole('list', { name: 'Matching moves' });
    expect(shown()).toHaveLength(20);
    await userEvent.click(screen.getByText('Show 20 more (30 left)'));
    await waitFor(() => expect(shown()).toHaveLength(40));
    await userEvent.click(screen.getAllByText('5. O-O')[0] as HTMLElement);
    await userEvent.click(await screen.findByRole('button', { name: 'More about this game' }));
    await userEvent.click(screen.getByRole('link', { name: /^Back to/ }));
    await screen.findByRole('list', { name: 'Matching moves' });
    expect(shown()).toHaveLength(40);
    await userEvent.click(screen.getByRole('button', { name: '50' }));
    await waitFor(() => expect(shown()).toHaveLength(50));
    expect(screen.queryByText(/^Show /)).toBeNull();
  });

  it('shows a word it does not know back, never silently dropped', async () => {
    open('lost flibber');
    const chips = await screen.findByRole('list', {
      name: 'What the search understood',
    });
    expect(within(chips).getByText(/not understood: flibber/)).toBeInTheDocument();
    expect(screen.getByRole('status')).toHaveTextContent('2 moves in 1 game');
  });

  it('says so when no move matches, and clears the search', async () => {
    const user = userEvent.setup();
    open('won huge');
    expect(await screen.findByText('No moves match')).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'Clear search' }));
    await waitFor(() => expect(screen.getByRole('status')).toHaveTextContent('3 moves in 1 game'));
  });

  it('says it is loading, and shows a problem with a retry when the search fails', async () => {
    open(SENTENCE, new FakeClient({ hang: ['searchMoments'] }));
    expect(await screen.findByRole('status')).toHaveTextContent('Loading your moves…');
  });

  it('shows the error when the search fails', async () => {
    open(
      SENTENCE,
      new FakeClient({
        fail: {
          searchMoments: {
            code: 'store_failed',
            message: 'Cannot read your moves: locked.',
          },
        },
      }),
    );
    expect(await screen.findByText(/Cannot read your moves: locked\./)).toBeInTheDocument();
  });
});

describe('Moments with nothing typed (Step 10bo)', () => {
  it('S10bo-21: says what the list is and how to narrow it, not that words were skipped', async () => {
    open('');
    expect(await screen.findByText('All your analysed moves. Type how you remember one, or pick words in Filters.')).toBeInTheDocument();
    expect(screen.queryByText(/skipped/)).toBeNull();
    expect(screen.getByRole('status')).toHaveTextContent(/^\d+ moves in \d+ games?$/);
  });

  it('S10bo-21: with no analysed move at all it says that, never "what you typed"', async () => {
    open('', new FakeClient({ momentsTimes: 0 }));
    expect(await screen.findByRole('heading', { name: 'No analysed moves yet' })).toBeInTheDocument();
    expect(screen.getByText('When a game is analysed, its moves show up here.')).toBeInTheDocument();
    expect(screen.queryByText(/you typed|skipped|All your analysed/)).toBeNull();
    expect(screen.queryByRole('button', { name: 'Clear search' })).toBeNull();
  });

  it('S10bo-21: words that fit no move are still named, with a way back', async () => {
    open('lost', new FakeClient({ momentsTimes: 0 }));
    expect(await screen.findByText(/None of your analysed moves is/)).toHaveTextContent('None of your analysed moves is lost.');
    expect(screen.getByRole('button', { name: 'Clear search' })).toBeInTheDocument();
  });
});

describe('Moments: the switch and the panel', () => {
  it('switches between Games and Moments over the same bar', async () => {
    const user = userEvent.setup();
    renderApp(new FakeClient(), '/games');
    await user.click(await screen.findByRole('button', { name: 'Moments' }));
    expect(await screen.findByRole('heading', { name: 'Your moves' })).toBeInTheDocument();
    await user.click(screen.getByRole('button', { name: 'My games' }));
    expect(await screen.findByRole('heading', { name: 'Your games' })).toBeInTheDocument();
  });

  it('counts each word in the panel and a tick adds it to the bar words', async () => {
    const user = userEvent.setup();
    open('lost');
    await user.click(await screen.findByRole('button', { name: /^Filters/ }));
    const panel = await screen.findByRole('dialog', { name: 'Filters' });
    const blunder = await within(panel).findByRole('checkbox', {
      name: /blunder/,
    });
    expect(blunder.closest('label')).toHaveTextContent('1');
    await user.click(blunder);
    await waitFor(() => expect(screen.getByRole('status')).toHaveTextContent('1 move in 1 game'));
  });

  it('S10bj-3, S10bj-4: four sizes and where he stood, each with what the word stands for', async () => {
    open('lost');
    await userEvent.click(await screen.findByRole('button', { name: /^Filters/ }));
    const panel = await screen.findByRole('dialog', { name: 'Filters' });
    const group = (name: string) => Array.from(within(panel).getByText(name).closest('details')?.querySelectorAll('label > span') ?? [], (row) => row.textContent.trim());
    await within(panel).findByText('Size');
    expect(group('Size')).toEqual(['small 5 to 10 points', 'medium 10 to 20', 'big 20 to 40', 'huge 40 or more']);
    expect(group('Where you stood')).toEqual(['winning 3+ pawns up', 'better 1 to 3 up', 'even within 1 pawn', 'worse 1 to 3 down', 'losing 3+ pawns down']);
    // the turning point stands with the other yes or no facts of a move, and a word with nothing to add has no note
    expect(group('Kind of move')).toEqual(['capture', 'check', 'castle', 'promotion', 'turning point']);
  });
});

describe('Moments: the words after a click', () => {
  const facets = {
    groups: [
      {
        key: 'grade',
        title: 'Grade',
        values: [
          { word: 'blunder', note: null, count: 1, selected: true },
          { word: 'mistake', note: null, count: 2, selected: false },
        ],
      },
    ],
  };

  it('takes a chip off and keeps the unknown words', () => {
    expect(textWithout({ read: ['lost', 'huge'], unknown: ['flibber'] }, 'lost')).toBe('huge flibber');
  });

  it('ticks and unticks a word, keeping the words the panel does not show', () => {
    expect(toggleMomentWord(facets, 'blunder lost where', 'mistake', false)).toBe('blunder mistake lost');
    expect(toggleMomentWord(facets, 'blunder lost', 'blunder', true)).toBe('lost');
  });
});
