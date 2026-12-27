import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';
import { ApiFailure, type GameCard, type GameSummary, type QueueStatus } from '../api/client';
import { cardOf, FakeClient, sampleGames, studyCardOf } from '../api/fake';
import { renderApp, withOverrides } from '../test-utils';
import { describeSpeed } from './clocks';
import { deletedNote, describeMistakes, describeResult } from './Games';
import { gameDay } from './words';

const IDLE: QueueStatus = {
  state: 'idle',
  done: 0,
  total: 60,
  current_game: null,
  game_done: 0,
  game_total: 0,
  seconds_left: null,
  time_left: null,
  failed: 0,
  study_waiting: 0,
  older: 0,
  more: 0,
};

const BROKEN = { code: 'store_failed', message: 'Cannot read your games: the database is locked.' };

function game(over: Partial<GameSummary>): GameSummary {
  const [first] = sampleGames(1);
  if (!first) {
    throw new Error('sampleGames(1) gave no game');
  }
  return { ...first, ...over };
}

/** The cards on the screen (each card is one list item; its tags are a list inside it). */
function cards(): HTMLElement[] {
  return Array.from(document.querySelectorAll<HTMLElement>('li.gc'));
}

function card(over: Partial<GameCard>): GameCard {
  return { ...cardOf(game({}), 'analysed'), ...over };
}

describe('Games: loading', () => {
  it('says it is loading while the list comes', () => {
    renderApp(new FakeClient({ hang: ['listGameCards'] }), '/games');
    expect(screen.getByRole('status')).toHaveTextContent('Loading your games…');
  });
});

describe('Games: older games (Step 10ba)', () => {
  const BIG: QueueStatus = { ...IDLE, done: 100, total: 100, older: 1100, more: 100 };

  it('a card older than the window says it is not analysed, not that it waits', async () => {
    renderApp(new FakeClient({ games: sampleGames(2), cards: [card({ state: 'older' })] }), '/games');
    await waitFor(() => {
      expect(cards()).toHaveLength(1);
    });
    expect(cards()[0]).toHaveTextContent('Not analysed');
    expect(cards()[0]).not.toHaveTextContent('Waiting for analysis');
  });

  it('says how many older games are not analysed, and Analyse more adds the next ones', async () => {
    const client = new FakeClient({ games: sampleGames(5), queue: BIG });
    renderApp(client, '/games');
    expect(await screen.findByText(/1,100 older games are not analysed/)).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Analyse the next 100' }));
    expect(client.calls).toContain('analyseMore');
    expect(await screen.findByText(/1,000 older games are not analysed/)).toBeInTheDocument();
  });

  it('shows nothing when no game is older than the window', async () => {
    renderApp(new FakeClient({ games: sampleGames(5) }), '/games');
    await screen.findByRole('list', { name: 'Your games' });
    expect(screen.queryByText(/older games? (is|are) not analysed/)).toBeNull();
    expect(screen.queryByRole('button', { name: /Analyse the next/ })).toBeNull();
  });
});

describe('Games: empty', () => {
  it('says there are no games and, with no names saved, points to Start', async () => {
    renderApp(new FakeClient(), '/games');
    expect(await screen.findByRole('heading', { name: 'No games yet' })).toBeInTheDocument();
    await userEvent.click(await screen.findByRole('link', { name: 'Enter my names' }));
    expect(await screen.findByRole('heading', { name: 'Welcome to Rookshetra' })).toBeInTheDocument();
  });
});

describe('Games: error', () => {
  it('shows the reason and tries again', async () => {
    let attempts = 0;
    const good = new FakeClient({ games: sampleGames(2) });
    const client = withOverrides(good, {
      listGameCards: (page) => {
        attempts += 1;
        return attempts === 1 ? Promise.reject(new ApiFailure(BROKEN)) : good.listGameCards(page);
      },
    });
    renderApp(client, '/games');
    expect(await screen.findByRole('alert')).toHaveTextContent('the database is locked');
    await userEvent.click(screen.getByRole('button', { name: 'Try again' }));
    expect(await screen.findByRole('heading', { name: 'Your games' })).toBeInTheDocument();
  });
});

describe('Games: success', () => {
  it('lists the games as cards in plain words, newest import first', async () => {
    renderApp(new FakeClient({ games: sampleGames(3), analysed: true }), '/games');
    expect(await screen.findByRole('heading', { name: 'Your games' })).toBeInTheDocument();
    expect(screen.getByText('3 games, the most recently imported first.')).toBeInTheDocument();
    expect(screen.getByText('3 of 3 shown')).toBeInTheDocument();
    const items = cards();
    expect(items).toHaveLength(3);
    expect(items[0]).toHaveTextContent('Won');
    expect(items[0]).toHaveTextContent('against rival0');
    expect(items[0]).toHaveTextContent('14 Nov 2023 · Lichess');
    expect(items[0]).toHaveTextContent('20 moves');
    expect(items[0]).toHaveTextContent('Blitz 3+0');
    expect(items[0]).toHaveTextContent('You played white');
    expect(items[0]).toHaveTextContent('Ratings: you 1503, rival 1489');
    expect(items[0]).toHaveTextContent('On time');
    expect(items[0]).toHaveTextContent('accuracy');
    expect(items[0]).toHaveTextContent('Analysed');
    expect(items[1]).toHaveTextContent('Won');
    expect(items[1]).toHaveTextContent('Chess.com');
    expect(within(items[0] as HTMLElement).getByRole('img')).toHaveAccessibleName(/Final position, seen from your side, white/);
  });

  it('shows waiting and failed games without numbers about you', async () => {
    renderApp(new FakeClient({ games: sampleGames(3), failedGames: [2], analysed: false }), '/games');
    await screen.findByRole('heading', { name: 'Your games' });
    const items = cards();
    expect(items[0]).toHaveTextContent('Waiting for analysis');
    expect(items[1]).toHaveTextContent('Analysis failed');
    for (const item of items) {
      expect(item).not.toHaveTextContent('accuracy');
      expect(item).not.toHaveTextContent(/\d+ mistakes?/);
    }
  });

  it('shows 1 game in the singular, and a game without a known side by its names', async () => {
    renderApp(
      new FakeClient({
        cards: [card({ my_color: null, white: 'ann', black: 'bob', result: '1-0', opening_eco: null, opening_family: null, accuracy: null, mistakes: null, white_rating: null, black_rating: null, ending: null, clock: null, speed: 'unknown', final_fen: null })],
        games: sampleGames(1),
      }),
      '/games',
    );
    expect(await screen.findByText('1 game, the most recently imported first.')).toBeInTheDocument();
    const [item] = cards();
    expect(item).toHaveTextContent('1-0');
    expect(item).toHaveTextContent('ann vs bob');
    expect(item).toHaveTextContent('Side unknown');
    expect(item).not.toHaveTextContent('Ratings');
    expect(item).not.toHaveTextContent('accuracy');
    expect(within(item as HTMLElement).queryByRole('img')).not.toBeInTheDocument();
  });

  it('draws the board from White when your side is unknown and from Black when you played Black', async () => {
    renderApp(
      new FakeClient({
        games: sampleGames(2),
        cards: [card({ id: 2, my_color: null }), card({ id: 1, my_color: 'black' })],
      }),
      '/games',
    );
    await screen.findByRole('heading', { name: 'Your games' });
    const boards = screen.getAllByRole('img');
    expect(boards[0]).toHaveAttribute('data-side', 'white');
    expect(boards[0]).toHaveAccessibleName(/seen from White \(your side is not known\)/);
    expect(boards[1]).toHaveAttribute('data-side', 'black');
  });

  it('opens the game on its site without opening the review', async () => {
    const client = new FakeClient({ games: sampleGames(1), analysed: true });
    renderApp(client, '/games');
    await userEvent.click(await screen.findByRole('link', { name: 'Open on Lichess' }));
    expect(client.calls).toContain('openGameLink:https://lichess.org/g0000001');
    expect(screen.getByRole('heading', { name: 'Your games' })).toBeInTheDocument();
  });

  it('says so when the browser cannot be opened', async () => {
    const good = new FakeClient({ games: sampleGames(1), analysed: true });
    const client = withOverrides(good, { openGameLink: () => Promise.reject(new ApiFailure({ code: 'open_failed', message: 'Cannot open the browser: no handler.' })) });
    renderApp(client, '/games');
    await userEvent.click(await screen.findByRole('link', { name: 'Open on Lichess' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('Cannot open the browser');
  });

  it('opens the review when the card is clicked', async () => {
    renderApp(new FakeClient({ games: sampleGames(1), analysed: true }), '/games');
    await userEvent.click(await screen.findByRole('link', { name: /against rival0/ }));
    expect(await screen.findByRole('heading', { name: 'ann_plays vs rival0' })).toBeInTheDocument();
  });

  it('shows more games when there are more than a page, and says when that fails', async () => {
    let fail = true;
    const good = new FakeClient({ games: sampleGames(30) });
    const client = withOverrides(good, {
      listGameCards: (page) =>
        page.offset > 0 && fail ? Promise.reject(new ApiFailure(BROKEN)) : good.listGameCards(page),
    });
    renderApp(client, '/games');
    const more = await screen.findByRole('button', { name: 'Show the last 10' });
    expect(cards()).toHaveLength(20);
    await userEvent.click(more);
    expect(await screen.findByRole('alert')).toHaveTextContent('the database is locked');
    fail = false;
    await userEvent.click(screen.getByRole('button', { name: 'Show the last 10' }));
    await waitFor(() => {
      expect(cards()).toHaveLength(30);
    });
    expect(screen.queryByRole('button', { name: /Show more/ })).not.toBeInTheDocument();
    expect(screen.queryByRole('alert')).not.toBeInTheDocument();
    expect(screen.getByText('30 of 30 shown')).toBeInTheDocument();
  });
});

describe('Games: show more', () => {
  it('asks once for a page even when the button is pressed twice, and never repeats a game', async () => {
    const good = new FakeClient({ games: sampleGames(30) });
    let pending: (() => void) | undefined;
    const client = withOverrides(good, {
      listGameCards: (page) =>
        page.offset === 0
          ? good.listGameCards(page)
          : new Promise((resolve) => {
              pending = () => {
                resolve(good.listGameCards(page));
              };
            }),
    });
    renderApp(client, '/games');
    const more = await screen.findByRole('button', { name: 'Show the last 10' });
    await userEvent.dblClick(more);
    expect(screen.getByRole('button', { name: 'Show the last 10' })).toBeDisabled();
    pending?.();
    await waitFor(() => {
      expect(cards()).toHaveLength(30);
    });
    const names = cards().map((li) => li.textContent);
    expect(new Set(names).size).toBe(30);
  });

  it('starts the list again from the first page when you press try again', async () => {
    const good = new FakeClient({ games: sampleGames(30) });
    let failFirst = false;
    const client = withOverrides(good, {
      listGameCards: (page) =>
        page.offset === 0 && failFirst ? Promise.reject(new ApiFailure(BROKEN)) : good.listGameCards(page),
    });
    renderApp(client, '/games');
    await userEvent.click(await screen.findByRole('button', { name: 'Show the last 10' }));
    await waitFor(() => {
      expect(cards()).toHaveLength(30);
    });
    // the list is reloaded (here by going away and back) and fails once, then works
    failFirst = true;
    await userEvent.click(screen.getByRole('link', { name: 'Today' }));
    await userEvent.click(screen.getByRole('link', { name: 'Games' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('the database is locked');
    failFirst = false;
    await userEvent.click(screen.getByRole('button', { name: 'Try again' }));
    await waitFor(() => {
      expect(cards()).toHaveLength(20);
    });
  });
});

describe('Games: how many at a time (Step 10bj)', () => {
  const size = (n: string) => within(screen.getByRole('group', { name: 'How many at a time' })).getByRole('button', { name: n });

  it('S10bj-1: shows 20 at first, and 50 or 100 when that is chosen, in every list and after a restart', async () => {
    const first = renderApp(new FakeClient({ games: sampleGames(60), analysed: true }), '/games');
    expect(await screen.findByText('20 of 60 shown')).toBeInTheDocument();
    expect(cards()).toHaveLength(20);
    expect(size('20')).toHaveAttribute('aria-pressed', 'true');
    expect(screen.getByText('Show 20 more (40 left)')).toBeInTheDocument();
    await userEvent.click(size('50'));
    expect(await screen.findByText('50 of 60 shown')).toBeInTheDocument();
    expect(cards()).toHaveLength(50);
    // the press does not take the focus away from the choice
    expect(size('50')).toHaveFocus();
    expect(screen.getByText('Show the last 10')).toBeInTheDocument();
    // a smaller number starts the list again with one page of it
    await userEvent.click(size('20'));
    expect(await screen.findByText('20 of 60 shown')).toBeInTheDocument();
    expect(cards()).toHaveLength(20);
    await userEvent.click(size('50'));
    await screen.findByText('50 of 60 shown');
    first.unmount();
    // the app closed and opened again, and another list
    renderApp(new FakeClient({ games: sampleGames(60), analysed: true }), '/games?q=rival');
    await waitFor(() => {
      expect(cards()).toHaveLength(50);
    });
    expect(size('50')).toHaveAttribute('aria-pressed', 'true');
  });

  it('S10bj-2: coming back from a game shows as many as before; the menu starts the list fresh', async () => {
    renderApp(new FakeClient({ games: sampleGames(45), analysed: true }), '/games');
    await userEvent.click(await screen.findByText('Show 20 more (25 left)'));
    expect(await screen.findByText('40 of 45 shown')).toBeInTheDocument();
    await userEvent.click(screen.getByRole('link', { name: /against rival30/ }));
    await userEvent.click(await screen.findByRole('button', { name: 'More about this game' }));
    await userEvent.click(screen.getByRole('link', { name: /^Back to/ }));
    expect(await screen.findByText('40 of 45 shown')).toBeInTheDocument();
    await userEvent.click(screen.getByRole('link', { name: 'Today' }));
    await userEvent.click(screen.getByRole('link', { name: 'Games' }));
    expect(await screen.findByText('20 of 45 shown')).toBeInTheDocument();
  });

  it('S10bj-5: sorts from the longest game to the shortest and the other way round', async () => {
    const lengths = [40, 12, 90];
    const list = sampleGames(3).map((g, i) => ({ ...cardOf(g, 'analysed'), plies: lengths[i] ?? 0 }));
    renderApp(new FakeClient({ games: sampleGames(3), cards: list }), '/games');
    const sort = async (now: string, next: string) => {
      await userEvent.click(await screen.findByRole('button', { name: `Sort by ${now}` }));
      await userEvent.click(within(screen.getByRole('dialog', { name: 'Sort by' })).getByRole('radio', { name: next }));
    };
    const shown = () => cards().map((c) => /(\d+) moves/.exec(c.textContent)?.[1]);
    await sort('Newest first', 'Longest first');
    await waitFor(() => {
      expect(shown()).toEqual(['45', '20', '6']);
    });
    await sort('Longest first', 'Shortest first');
    await waitFor(() => {
      expect(shown()).toEqual(['6', '20', '45']);
    });
  });
});

describe('describeResult', () => {
  it('speaks from the side the user played', () => {
    expect(describeResult(game({ my_color: 'white', result: '1-0' }))).toBe('Won');
    expect(describeResult(game({ my_color: 'white', result: '0-1' }))).toBe('Lost');
    expect(describeResult(game({ my_color: 'black', result: '0-1' }))).toBe('Won');
    expect(describeResult(game({ my_color: 'black', result: '1-0' }))).toBe('Lost');
    expect(describeResult(game({ my_color: 'black', result: '1/2-1/2' }))).toBe('Drew');
    expect(describeResult(game({ my_color: 'white', result: '*' }))).toBe('Unfinished');
    expect(describeResult(game({ my_color: null, result: '0-1' }))).toBe('0-1');
  });
});

describe('gameDay', () => {
  it('writes day, month and year in UTC', () => {
    expect(gameDay(1_700_000_000)).toBe('14 Nov 2023');
    expect(gameDay(0)).toBe('1 Jan 1970');
  });
});

describe('Games: the queue moves while the screen is open', () => {
  it('reads the cards again when a game finishes analysing, keeping every page that was opened', async () => {
    const base = new FakeClient({ games: sampleGames(30) });
    const pages: string[] = [];
    let analysedNow = false;
    const listeners: ((s: QueueStatus) => void)[] = []; // the status line listens too
    const client = withOverrides(base, {
      listGameCards: async (page) => {
        pages.push(`${String(page.offset)}:${String(page.limit)}`);
        const all = (await base.listGameCards({ offset: 0, limit: 100 })).cards.map((c) =>
          c.id === 30 && analysedNow ? { ...c, state: 'analysed' as const, accuracy: 77, mistakes: { inaccuracies: 1, mistakes: 0, misses: 0, blunders: 0 } } : { ...c, state: c.id === 30 ? ('waiting' as const) : c.state },
        );
        return { cards: all.slice(page.offset, page.offset + page.limit), total: all.length };
      },
      watchQueue: (cb) => {
        listeners.push(cb);
        return Promise.resolve(() => undefined);
      },
    });
    renderApp(client, '/games');
    await userEvent.click(await screen.findByRole('button', { name: 'Show the last 10' }));
    await waitFor(() => {
      expect(cards()).toHaveLength(30);
    });
    expect(cards()[0]).toHaveTextContent('Waiting for analysis');
    const status = (done: number, failed: number): QueueStatus => ({ ...IDLE, done, failed });
    const push = (s: QueueStatus) => {
      listeners.forEach((l) => {
        l(s);
      });
    };
    push(status(5, 0)); // the first status only says where the queue is
    analysedNow = true;
    push(status(6, 0)); // a game finished
    await waitFor(() => {
      expect(cards()[0]).toHaveTextContent('77% accuracy');
    });
    expect(cards()[0]).toHaveTextContent('Analysed');
    expect(cards(), 'the second page stays').toHaveLength(30);
    expect(pages.at(-1), 'one call for everything on screen').toBe('0:30');
  });

  it('never shows a card twice when games arrive between two pages', async () => {
    const base = new FakeClient({ games: sampleGames(30) });
    const client = withOverrides(base, {
      listGameCards: async (page) => {
        const first = await base.listGameCards(page);
        // from the second page on, one newer game has been added at the top: every row shifts by one
        if (page.offset > 0) {
          const before = await base.listGameCards({ offset: page.offset - 1, limit: page.limit });
          return before;
        }
        return first;
      },
    });
    renderApp(client, '/games');
    await userEvent.click(await screen.findByRole('button', { name: 'Show the last 10' }));
    await waitFor(() => {
      expect(screen.getByText(/of 30 shown/)).toBeInTheDocument();
    });
    const links = cards().map((c) => c.querySelector('a.gopen')?.getAttribute('href'));
    expect(new Set(links).size, 'no card twice').toBe(links.length);
    expect(screen.queryByText(/same key/)).not.toBeInTheDocument();
  });
});

describe('card words', () => {
  it('speed reads like people say it, and is left out when nothing is known', () => {
    expect(describeSpeed({ speed: 'blitz', clock: '3+2' })).toBe('Blitz 3+2');
    expect(describeSpeed({ speed: 'rapid', clock: null })).toBe('Rapid');
    expect(describeSpeed({ speed: 'unknown', clock: '10+0' })).toBe('10+0');
    expect(describeSpeed({ speed: 'unknown', clock: null })).toBeNull();
  });

  it('counts mistakes together and breaks them down for the hover', () => {
    expect(describeMistakes({ inaccuracies: 1, mistakes: 1, misses: 0, blunders: 2 })).toEqual({
      total: 4,
      text: '4 mistakes',
      detail: '1 inaccuracy · 1 mistake · 0 misses · 2 blunders',
    });
    expect(describeMistakes({ inaccuracies: 0, mistakes: 0, misses: 0, blunders: 0 }).text).toBe('0 mistakes');
    expect(describeMistakes({ inaccuracies: 0, mistakes: 1, misses: 0, blunders: 0 }).text).toBe('1 mistake');
  });
});

describe('Games: My games and Study games (S10w-9)', () => {
  const own = () => new FakeClient({ games: sampleGames(3), studyCards: [studyCardOf(1000, 'analysed'), studyCardOf(1001, 'waiting', 'unknown')] });

  it('opens on My games, has a switch, and does not ask for study games until asked', async () => {
    const client = own();
    renderApp(client, '/games');
    expect(await screen.findByRole('heading', { name: 'Your games' })).toBeInTheDocument();
    const group = screen.getByRole('group', { name: 'What to show' });
    expect(within(group).getByRole('button', { name: 'My games' })).toHaveAttribute('aria-pressed', 'true');
    expect(within(group).getByRole('button', { name: 'Study games' })).toHaveAttribute('aria-pressed', 'false');
    expect(client.calls.some((c) => c.startsWith('listStudyCards'))).toBe(false);
    expect(cards()).toHaveLength(3);
  });

  it('shows study games with a Study tag, both accuracies and none of the "your" tags', async () => {
    renderApp(own(), '/games');
    await screen.findByRole('heading', { name: 'Your games' });
    await userEvent.click(screen.getByRole('button', { name: 'Study games' }));
    expect(await screen.findByRole('heading', { name: 'Study games' })).toBeInTheDocument();
    await waitFor(() => expect(cards()).toHaveLength(2));
    const [analysed, waiting] = cards();
    if (!analysed || !waiting) {
      throw new Error('two study cards expected');
    }
    expect(within(analysed).getByText('Study')).toBeInTheDocument();
    expect(within(analysed).getByText('White 62% · Black 88%')).toBeInTheDocument();
    expect(within(analysed).getByRole('link', { name: 'Glucksberg vs Najdorf' })).toHaveAttribute('href', '/games/1000?q=&view=study');
    expect(analysed.textContent).not.toMatch(/You played|Side unknown|Accuracy \d/);
    expect(within(waiting).getByText('Waiting for analysis')).toBeInTheDocument();
    expect(screen.getByText('2 of 2 shown')).toBeInTheDocument();
    // My games has no Study tag at all
    await userEvent.click(screen.getByRole('button', { name: 'My games' }));
    expect(await screen.findByRole('heading', { name: 'Your games' })).toBeInTheDocument();
    expect(cards()).toHaveLength(3);
    expect(screen.queryByText('Study')).not.toBeInTheDocument();
  });

  it('shows the date only as exactly as the file gave it', async () => {
    const client = new FakeClient({
      games: sampleGames(1),
      studyCards: [
        studyCardOf(1, 'waiting', 'year'),
        { ...studyCardOf(2, 'waiting', 'month'), played_at: 1_751_328_000 },
        { ...studyCardOf(3, 'waiting', 'day'), played_at: 1_751_414_400 },
        studyCardOf(4, 'waiting', 'unknown'),
      ],
    });
    renderApp(client, '/games?view=study');
    await waitFor(() => expect(cards()).toHaveLength(4));
    const meta = cards().map((c) => c.querySelector('.gmeta')?.textContent ?? '');
    expect(meta[0]).toMatch(/^1930 · PGN file/);
    expect(meta[1]).toMatch(/^Jul 2025 · PGN file/);
    expect(meta[2]).toMatch(/^2 Jul 2025 · PGN file/);
    expect(meta[3]).toMatch(/^No date · PGN file/);
  });

  it('opens on Study games from the address, and says so when there are none', async () => {
    renderApp(new FakeClient({ games: sampleGames(1) }), '/games?view=study');
    expect(await screen.findByRole('heading', { name: 'No study games yet' })).toBeInTheDocument();
    expect(screen.getByRole('link', { name: 'Import a PGN file on Start' })).toHaveAttribute('href', '/');
    expect(screen.getByRole('button', { name: 'My games' })).toBeInTheDocument();
  });

  it('shows the reason when study games cannot be read', async () => {
    renderApp(new FakeClient({ games: sampleGames(1), fail: { listStudyCards: BROKEN } }), '/games?view=study');
    expect(await screen.findByRole('alert')).toHaveTextContent('the database is locked');
  });
});

describe('Games: Download PGN and Delete on a tile (Step 10ax)', () => {
  const two = () => new FakeClient({ games: sampleGames(2), analysed: true });

  it('Download PGN saves the file and says where it went', async () => {
    const client = two();
    renderApp(client, '/games');
    await screen.findByRole('heading', { name: 'Your games' });
    await userEvent.click(within(cards()[0] as HTMLElement).getByRole('button', { name: /^Download PGN/ }));
    expect(client.calls).toContain('savePgn:2');
    const tile = cards()[0] as HTMLElement;
    expect(await within(tile).findByRole('status')).toHaveTextContent('Saved in your Downloads folder as ann_plays-vs-rival0-2023-11-14-2.pgn');
    expect(within(tile).getByRole('button', { name: /^Saved/ })).toBeInTheDocument();
  });

  it('says why a file could not be saved, and the tile stays', async () => {
    const good = two();
    const client = withOverrides(good, { savePgn: () => Promise.reject(new ApiFailure({ code: 'save_failed', message: 'Cannot write to the Downloads folder.' })) });
    renderApp(client, '/games');
    await screen.findByRole('heading', { name: 'Your games' });
    await userEvent.click(within(cards()[0] as HTMLElement).getByRole('button', { name: /^Download PGN/ }));
    expect(await within(cards()[0] as HTMLElement).findByRole('alert')).toHaveTextContent('Cannot write to the Downloads folder.');
    expect(cards()).toHaveLength(2);
  });

  it('Delete asks once inside the tile; Keep it leaves everything as it was', async () => {
    const client = two();
    renderApp(client, '/games');
    await screen.findByRole('heading', { name: 'Your games' });
    await userEvent.click(within(cards()[0] as HTMLElement).getByRole('button', { name: /^Delete/ }));
    const ask = within(cards()[0] as HTMLElement).getByRole('group', { name: 'Delete this game?' });
    expect(ask).toHaveTextContent('Delete this game for good? Its analysis and its puzzles go too.');
    expect(client.calls.some((c) => c.startsWith('deleteGame'))).toBe(false);
    await userEvent.click(within(ask).getByRole('button', { name: 'Keep it' }));
    expect(within(cards()[0] as HTMLElement).queryByRole('group', { name: 'Delete this game?' })).not.toBeInTheDocument();
    expect(client.calls.some((c) => c.startsWith('deleteGame'))).toBe(false);
    expect(cards()).toHaveLength(2);
  });

  it('Delete it removes the game, says it stays deleted, and the list is read again', async () => {
    const client = two();
    renderApp(client, '/games');
    await screen.findByRole('heading', { name: 'Your games' });
    await userEvent.click(within(cards()[0] as HTMLElement).getByRole('button', { name: /^Delete/ }));
    await userEvent.click(screen.getByRole('button', { name: 'Delete it' }));
    expect(client.calls).toContain('deleteGame:2');
    await waitFor(() => expect(cards()).toHaveLength(1));
    expect(await screen.findByText('Deleted the game against rival0. It stays deleted when you fetch new games.')).toBeInTheDocument();
    expect(screen.getByText('1 game, the most recently imported first.')).toBeInTheDocument();
  });

  it('a game that is being analysed is not deleted: the tile says why and stays', async () => {
    const good = two();
    const client = withOverrides(good, { deleteGame: () => Promise.reject(new ApiFailure({ code: 'analysis_running', message: 'This game is being analysed right now. Try again when it is done.' })) });
    renderApp(client, '/games');
    await screen.findByRole('heading', { name: 'Your games' });
    await userEvent.click(within(cards()[0] as HTMLElement).getByRole('button', { name: /^Delete/ }));
    await userEvent.click(screen.getByRole('button', { name: 'Delete it' }));
    expect(await within(cards()[0] as HTMLElement).findByRole('alert')).toHaveTextContent('This game is being analysed right now');
    expect(cards()).toHaveLength(2);
  });

  it('a study game can be downloaded and deleted too', async () => {
    renderApp(new FakeClient({ games: sampleGames(1), studyCards: [studyCardOf(1000, 'analysed')] }), '/games?view=study');
    await waitFor(() => expect(cards()).toHaveLength(1));
    const tile = cards()[0] as HTMLElement;
    expect(within(tile).getByRole('button', { name: /^Download PGN/ })).toBeInTheDocument();
    await userEvent.click(within(tile).getByRole('button', { name: /^Delete/ }));
    await userEvent.click(screen.getByRole('button', { name: 'Delete it' }));
    await waitFor(() => expect(screen.getByRole('heading', { name: 'No study games yet' })).toBeInTheDocument());
  });

  it('what the screen says after a delete: only a game from a site is remembered as deleted', () => {
    const site = card({ my_color: 'white', black: 'rival0', site_url: 'https://lichess.org/g1' });
    expect(deletedNote(site)).toBe('Deleted the game against rival0. It stays deleted when you fetch new games.');
    const file = card({ my_color: null, white: 'ann', black: 'bob', site_url: null });
    expect(deletedNote(file)).toBe('Deleted the game ann vs bob.');
  });
});

describe('Games: stars (S10br-10)', () => {
  const four = () => new FakeClient({ games: sampleGames(4), analysed: true, starred: [2] });
  const starredButton = () => screen.findByRole('button', { name: /^Starred \d+$/ });
  const stars = () => cards().map((c) => (within(c).queryByRole('button', { name: /^Starred \(press to take the star off the game/ }) === null ? '-' : '*')).join('');

  it('Star under a game keeps it, Starred takes it off again, and the count next to the search follows', async () => {
    const client = four();
    renderApp(client, '/games');
    await screen.findByRole('list', { name: 'Your games' });
    expect(await starredButton()).toHaveTextContent('Starred 1');
    expect(stars()).toBe('--*-');
    await userEvent.click(within(cards()[0] as HTMLElement).getByRole('button', { name: 'Star the game against rival0' }));
    expect(client.calls).toContain('setStar:4:true');
    expect(stars()).toBe('*-*-');
    await waitFor(() => {
      expect(screen.getByRole('button', { name: 'Starred 2' })).toHaveAttribute('aria-pressed', 'false');
    });
    await userEvent.click(within(cards()[0] as HTMLElement).getByRole('button', { name: 'Starred (press to take the star off the game against rival0)' }));
    expect(client.calls).toContain('setStar:4:false');
    expect(stars()).toBe('--*-');
    expect(await screen.findByRole('button', { name: 'Starred 1' })).toBeInTheDocument();
    // a star is kept: another visit to the list shows it
    await userEvent.click(within(cards()[3] as HTMLElement).getByRole('button', { name: /^Star the game/ }));
    await userEvent.click(screen.getByRole('button', { name: 'Study games' }));
    await userEvent.click(screen.getByRole('button', { name: 'My games' }));
    await waitFor(() => {
      expect(stars()).toBe('--**');
    });
  });

  it('one press of Starred shows only the starred games, and another shows them all again', async () => {
    renderApp(four(), '/games');
    await userEvent.click(await starredButton());
    const bar = screen.getByRole('searchbox', { name: 'Search your games' });
    expect(bar).toHaveValue('starred');
    await screen.findByRole('list', { name: 'Matching games' });
    expect(cards()).toHaveLength(1);
    expect(screen.getByText('1 of 4 games')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Starred 1' })).toHaveAttribute('aria-pressed', 'true');
    await userEvent.click(screen.getByRole('button', { name: 'Starred 1' }));
    expect(bar).toHaveValue('');
    await waitFor(() => {
      expect(cards()).toHaveLength(4);
    });
    expect(screen.getByRole('button', { name: 'Starred 1' })).toHaveAttribute('aria-pressed', 'false');
  });

  it('goes with every other word, typed or ticked', async () => {
    const all = sampleGames(4);
    renderApp(new FakeClient({ games: all, analysed: true, starred: all.map((g) => g.id) }), '/games');
    const bar = await screen.findByRole('searchbox', { name: 'Search your games' });
    await userEvent.type(bar, 'starred lost');
    await waitFor(() => {
      expect(screen.getByRole('list', { name: 'What the search understood' })).toHaveTextContent(/starred.*lost/);
    });
    const lost = cards().length;
    expect(lost).toBeGreaterThan(0);
    expect(lost).toBeLessThan(4);
    // the count next to the search is what a press would show with the other words on
    expect(await screen.findByRole('button', { name: `Starred ${String(lost)}` })).toHaveAttribute('aria-pressed', 'true');
    await userEvent.click(screen.getByRole('button', { name: `Starred ${String(lost)}` }));
    expect(bar).toHaveValue('lost');
    // the filter window has the two boxes
    await userEvent.click(screen.getByRole('button', { name: /^Filters/ }));
    const window1 = screen.getByRole('dialog', { name: 'Filters' });
    await userEvent.click(await within(window1).findByRole('checkbox', { name: /^Not starred/ }));
    expect(bar).toHaveValue('lost not starred');
  });

  it('a star taken off in the starred list stays in sight until the list is read again, so it can be put back', async () => {
    renderApp(four(), '/games?q=starred');
    await screen.findByRole('list', { name: 'Matching games' });
    await userEvent.click(within(cards()[0] as HTMLElement).getByRole('button', { name: /^Starred/ }));
    expect(await screen.findByRole('button', { name: 'Starred 0' })).toBeInTheDocument();
    expect(cards()).toHaveLength(1);
    expect(within(cards()[0] as HTMLElement).getByRole('button', { name: /^Star the game/ })).toBeInTheDocument();
  });

  it('says how a game gets a star when none has one', async () => {
    renderApp(new FakeClient({ games: sampleGames(2) }), '/games?q=starred');
    expect(await screen.findByRole('heading', { name: 'No game has a star yet' })).toBeInTheDocument();
    expect(screen.getByText('Press Star under a game, or in the three-dot menu of its review, and find it again here.')).toBeInTheDocument();
  });

  it('says why a star could not be kept, and the star is off again', async () => {
    const good = four();
    renderApp(withOverrides(good, { setStar: () => Promise.reject(new ApiFailure({ code: 'store_failed', message: 'Cannot keep the star: the disk is full' })) }), '/games');
    await screen.findByRole('list', { name: 'Your games' });
    await userEvent.click(within(cards()[0] as HTMLElement).getByRole('button', { name: /^Star the game/ }));
    expect(await within(cards()[0] as HTMLElement).findByRole('alert')).toHaveTextContent('Cannot keep the star: the disk is full');
    expect(stars()).toBe('--*-');
  });

  it('study games can have one too; Moments, which are moves, have no such button', async () => {
    const client = new FakeClient({ games: sampleGames(2), studyCards: [studyCardOf(900, 'analysed'), studyCardOf(901, 'analysed')], starred: [901] });
    renderApp(client, '/games?view=study');
    await screen.findByRole('list', { name: 'Study games' });
    expect(stars()).toBe('-*');
    await userEvent.click(await screen.findByRole('button', { name: 'Starred 1' }));
    await waitFor(() => {
      expect(cards()).toHaveLength(1);
    });
    await userEvent.click(screen.getByRole('button', { name: 'Moments' }));
    expect(screen.queryByRole('button', { name: /^Starred/ })).toBeNull();
  });
});
