import { act, cleanup, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter, useLocation } from 'react-router';
import { describe, expect, it, vi } from 'vitest';
import { leftGame } from './Review';
import { FakeClient, sampleGames, savedSettings } from '../api/fake';
import { TEN_GRADES_GAME_ID } from '../api/fixtures';
import type { ApiClient } from '../api/client';
import { ApiProvider } from '../api/context';
import { Shell } from '../app/App';
import { resetHistory } from '../app/history';
import { recallMove, rememberMove, KEEP } from './reviewMemory';

/** Shows where the router is, so a test can read the address. */
function Where() {
  const l = useLocation();
  return <output data-testid="where">{`${l.pathname}${l.search}`}</output>;
}

function app(client: ApiClient, route: string) {
  return render(
    <ApiProvider client={client}>
      <MemoryRouter initialEntries={[route]}>
        <Where />
        <Shell />
      </MemoryRouter>
    </ApiProvider>,
  );
}

const ten = () => new FakeClient({ settings: savedSettings(), games: sampleGames(12), analysed: true });
const where = () => screen.getByTestId('where').textContent;
const GAME = `/games/${String(TEN_GRADES_GAME_ID)}`;
/** Opens the small window behind the ⋯ button of a review, and returns it. */
async function openMore() {
  await userEvent.click(await screen.findByRole('button', { name: 'More about this game' }));
  return screen.getByRole('dialog', { name: 'More about this game' });
}

describe('Back and Forward (S10aa-1, S10aa-2)', () => {
  it('S10aa-1: after a reload the entries behind the first one seen still count', () => {
    window.history.replaceState({ idx: 2 }, '');
    try {
      app(ten(), '/');
      expect(screen.getByRole('button', { name: 'Go back' })).toBeEnabled();
      expect(screen.getByRole('button', { name: 'Go forward' })).toBeDisabled();
    } finally {
      window.history.replaceState(null, '');
    }
  });

  it('S10aa-1: both are greyed on the first screen, Back works after a click, Forward after Back', async () => {
    app(ten(), '/');
    const back = screen.getByRole('button', { name: 'Go back' });
    const forward = screen.getByRole('button', { name: 'Go forward' });
    expect(back).toBeDisabled();
    expect(forward).toBeDisabled();
    await userEvent.click(screen.getByRole('link', { name: 'Games' }));
    await waitFor(() => expect(where()).toBe('/games'));
    expect(back).toBeEnabled();
    expect(forward).toBeDisabled();
    await userEvent.click(back);
    await waitFor(() => expect(where()).toBe('/'));
    expect(back).toBeDisabled();
    expect(forward).toBeEnabled();
    await userEvent.click(forward);
    await waitFor(() => expect(where()).toBe('/games'));
  });

  it('S10aa-1: a new screen after Back drops what was ahead', async () => {
    app(ten(), '/');
    await userEvent.click(screen.getByRole('link', { name: 'Games' }));
    await userEvent.click(screen.getByRole('button', { name: 'Go back' }));
    await userEvent.click(screen.getByRole('link', { name: 'Puzzles' }));
    await waitFor(() => expect(where()).toBe('/puzzles'));
    expect(screen.getByRole('button', { name: 'Go forward' })).toBeDisabled();
  });

  it('S10aa-2: Alt+Left and Alt+Right do the same, and only when there is somewhere to go', async () => {
    app(ten(), '/');
    await userEvent.keyboard('{Alt>}{ArrowLeft}{/Alt}');
    expect(where()).toBe('/');
    await userEvent.click(screen.getByRole('link', { name: 'Games' }));
    await userEvent.keyboard('{Alt>}{ArrowLeft}{/Alt}');
    await waitFor(() => expect(where()).toBe('/'));
    await userEvent.keyboard('{Alt>}{ArrowRight}{/Alt}');
    await waitFor(() => expect(where()).toBe('/games'));
  });

  it('S10aa-2: the mouse side buttons go back and forward', async () => {
    app(ten(), '/');
    await userEvent.click(screen.getByRole('link', { name: 'Games' }));
    act(() => {
      window.dispatchEvent(new MouseEvent('mouseup', { button: 3, cancelable: true }));
    });
    await waitFor(() => expect(where()).toBe('/'));
    act(() => {
      window.dispatchEvent(new MouseEvent('mouseup', { button: 4, cancelable: true }));
    });
    await waitFor(() => expect(where()).toBe('/games'));
  });

  it('S10aa-2: Alt with an arrow does not also step the review', async () => {
    app(ten(), `${GAME}?move=3`);
    await screen.findByRole('group', { name: 'Moves' });
    await userEvent.keyboard('{Alt>}{ArrowRight}{/Alt}');
    expect(screen.getByRole('button', { name: /^2\. Nf3/ })).toHaveAttribute('aria-current', 'step');
  });
});

describe('the review keeps its place in the address (S10aa-3, S10aa-4)', () => {
  it('S10aa-3: ?move= opens the review at that move, and out-of-range values are clamped', async () => {
    app(ten(), `${GAME}?move=4`);
    await screen.findByRole('group', { name: 'Moves' });
    expect(screen.getByRole('button', { name: /^2\.\.\. Nc6/ })).toHaveAttribute('aria-current', 'step');
    cleanup();
    resetHistory();
    app(ten(), `${GAME}?move=999`);
    await screen.findByRole('group', { name: 'Moves' });
    expect(screen.getByRole('button', { name: /^5\.\.\. Be7/ })).toHaveAttribute('aria-current', 'step');
  });

  it('S10aa-3: stepping writes the position to the address after a pause, replacing the entry', async () => {
    app(ten(), GAME);
    await screen.findByRole('group', { name: 'Moves' });
    await userEvent.keyboard('{ArrowRight}{ArrowRight}{ArrowRight}');
    await waitFor(() => expect(where()).toBe(`${GAME}?move=3`), { timeout: 2000 });
    // replacing: the history did not grow, so Back is still greyed
    expect(screen.getByRole('button', { name: 'Go back' })).toBeDisabled();
  });

  it('S10aa-4: a game opened without a move goes to the last move viewed, with a way to start again', async () => {
    rememberMove(TEN_GRADES_GAME_ID, 6);
    app(ten(), GAME);
    await screen.findByRole('group', { name: 'Moves' });
    expect(screen.getByRole('button', { name: /^3\.\.\. a6/ })).toHaveAttribute('aria-current', 'step');
    await userEvent.click(screen.getByRole('button', { name: 'Start from the beginning' }));
    expect(document.querySelector('[aria-current="step"]')).toBeNull();
    expect(screen.queryByRole('button', { name: 'Start from the beginning' })).toBeNull();
  });

  it('S10aa-4: a ?move= in the address wins over the remembered one, and a game never seen starts at the beginning', async () => {
    rememberMove(TEN_GRADES_GAME_ID, 6);
    app(ten(), `${GAME}?move=2`);
    await screen.findByRole('group', { name: 'Moves' });
    expect(screen.getByRole('button', { name: /^1\.\.\. e5/ })).toHaveAttribute('aria-current', 'step');
    expect(screen.queryByRole('button', { name: 'Start from the beginning' })).toBeNull();
    cleanup();
    resetHistory();
    app(ten(), `/games/12`);
    await screen.findByRole('heading', { name: /vs/ });
    expect(document.querySelector('[aria-current="step"]')).toBeNull();
  });

  it('S10aa-4: the memory keeps the newest 200 games and survives a blocked store', () => {
    for (let id = 1; id <= KEEP + 5; id += 1) {
      rememberMove(id, id);
    }
    expect(recallMove(1)).toBeNull();
    expect(recallMove(6)).toBe(6);
    expect(recallMove(KEEP + 5)).toBe(KEEP + 5);
    const broken = vi.spyOn(Storage.prototype, 'getItem').mockImplementation(() => {
      throw new Error('blocked');
    });
    expect(recallMove(6)).toBeNull();
    broken.mockRestore();
  });
});

describe('Games keeps its words and view in the address (S10aa-5)', () => {
  it('S10aa-5: ?q= fills the search bar and searches', async () => {
    app(ten(), '/games?q=lost');
    expect(await screen.findByRole('searchbox')).toHaveValue('lost');
    await waitFor(() => expect(screen.getByText(/of \d+ games/)).toBeInTheDocument());
  });

  it('S10aa-5: typing writes ?q= after the pause, the view switch keeps it, and a card carries it to its review', async () => {
    app(ten(), '/games');
    const bar = await screen.findByRole('searchbox');
    await userEvent.type(bar, 'lost');
    await waitFor(() => expect(where()).toBe('/games?q=lost'), { timeout: 2000 });
    await userEvent.click(screen.getByRole('button', { name: 'Study games' }));
    await waitFor(() => expect(where()).toBe('/games?q=lost&view=study'), { timeout: 2000 });
    await userEvent.click(screen.getByRole('button', { name: 'My games' }));
    await waitFor(() => expect(where()).toBe('/games?q=lost'), { timeout: 2000 });
    const card = (await screen.findAllByRole('link', { name: /against|vs/ }))[0];
    expect(card?.getAttribute('href')).toMatch(/^\/games\/\d+\?q=lost$/);
  });

  it('S10aa-5: the plain list also tells the review where it came from', async () => {
    app(ten(), '/games');
    const card = (await screen.findAllByRole('link', { name: /against/ }))[0];
    expect(card?.getAttribute('href')).toMatch(/^\/games\/\d+\?q=$/);
  });
});

describe('Previous and next game, and the way back to the list (S10aa-6, S10aa-7, 10ax)', () => {
  it('S10aa-6: a review opened from a list shows its place and links to the neighbours in the ⋯ window', async () => {
    const client = ten();
    const all = await client.searchGames('', { offset: 0, limit: 50 }, 0);
    const ids = all.cards.map((c) => c.id);
    const third = ids[2] as number;
    app(client, `/games/${String(third)}?q=`);
    const more = await openMore();
    await waitFor(() => expect(more).toHaveTextContent(`Game 3 of ${String(all.total)}`));
    expect(within(more).getByRole('link', { name: 'Previous game' })).toHaveAttribute('href', `/games/${String(ids[1])}?q=`);
    expect(within(more).getByRole('link', { name: 'Next game' })).toHaveAttribute('href', `/games/${String(ids[3])}?q=`);
  });

  it('S10aa-6: the first game has no Previous, the last has no Next, and a review not opened from a list shows nothing', async () => {
    const client = ten();
    const all = await client.searchGames('', { offset: 0, limit: 50 }, 0);
    const ids = all.cards.map((c) => c.id);
    app(client, `/games/${String(ids[0])}?q=`);
    const more = await openMore();
    await waitFor(() => expect(within(more).getByRole('link', { name: 'Next game' })).toBeInTheDocument());
    expect(within(more).queryByRole('link', { name: 'Previous game' })).toBeNull();
    expect(within(more).getByRole('button', { name: 'Previous game' })).toBeDisabled();
    cleanup();
    resetHistory();
    app(client, `/games/${String(ids[ids.length - 1])}?q=`);
    const last = await openMore();
    await waitFor(() => expect(within(last).getByRole('link', { name: 'Previous game' })).toBeInTheDocument());
    expect(within(last).queryByRole('link', { name: 'Next game' })).toBeNull();
    cleanup();
    resetHistory();
    app(client, `/games/${String(ids[0])}`);
    const alone = await openMore();
    expect(within(alone).queryByText(/Previous game|Next game/)).toBeNull();
  });

  it('S10aa-6: following Next goes to the next game at its last move viewed or the start', async () => {
    const client = ten();
    const all = await client.searchGames('', { offset: 0, limit: 50 }, 0);
    const ids = all.cards.map((c) => c.id);
    app(client, `/games/${String(ids[0])}?q=`);
    const more = await openMore();
    await userEvent.click(await within(more).findByRole('link', { name: 'Next game' }));
    await waitFor(() => expect(where()).toContain(`/games/${String(ids[1])}`));
    expect(where()).not.toContain('move=3');
  });

  it('S10aa-7: the ⋯ window leads back to the list with its words, and the card names the move', async () => {
    app(ten(), `${GAME}?q=lost&move=4`);
    const more = await openMore();
    expect(within(more).getByRole('link', { name: /^Back to Games/ })).toHaveAttribute('href', '/games?q=lost');
    await userEvent.keyboard('{Escape}');
    expect(screen.getByLabelText('This move')).toHaveTextContent('2... Nc6');
  });

  it('S10aa-7: the arrow on the card goes back to the start without a new history entry', async () => {
    app(ten(), `${GAME}?move=4`);
    await userEvent.click(await screen.findByRole('button', { name: 'To the start' }));
    expect(document.querySelector('[aria-current="step"]')).toBeNull();
    expect(screen.getByRole('button', { name: 'Go back' })).toBeDisabled();
  });

  it('S10ar-10: a review opened from a moment goes back to the Moments with the same words and has no next game', async () => {
    const q = encodeURIComponent('lost huge');
    app(ten(), `${GAME}?move=9&view=moments&q=${q}`);
    const more = await openMore();
    expect(within(more).getByRole('link', { name: /^Back to Moments/ })).toHaveAttribute('href', '/games?q=lost+huge&view=moments');
    expect(screen.queryByRole('link', { name: /Next game/ })).toBeNull();
    expect(screen.queryByText(/Game \d+ of/)).toBeNull();
  });

  it('S10aa-7: a study review says Study games', async () => {
    app(ten(), `${GAME}?view=study&q=`);
    const more = await openMore();
    expect(within(more).getByRole('link', { name: /^Back to Study games/ })).toHaveAttribute('href', '/games?view=study');
  });
});

describe('screens come back as they were left (S10aa-8)', () => {
  it('S10aa-8: going to a new screen scrolls to the top; going back returns to where it was', async () => {
    const scrollTo = vi.mocked(window.scrollTo);
    scrollTo.mockClear();
    app(ten(), '/games');
    await screen.findByRole('searchbox');
    Object.defineProperty(window, 'scrollY', { configurable: true, value: 640 });
    act(() => {
      window.dispatchEvent(new Event('scroll'));
    });
    await userEvent.click(screen.getByRole('link', { name: 'Puzzles' }));
    await waitFor(() => expect(scrollTo).toHaveBeenCalledWith(0, 0));
    scrollTo.mockClear();
    await userEvent.click(screen.getByRole('button', { name: 'Go back' }));
    await waitFor(() => expect(scrollTo).toHaveBeenCalledWith(0, 640));
    Object.defineProperty(window, 'scrollY', { configurable: true, value: 0 });
  });
});

describe('the way back from a puzzle (S10aa-7, 10ax)', () => {
  it('S10aa-7: a puzzle has an arrow back to the list and names its move (the breadcrumb is gone)', async () => {
    const client = new FakeClient({ settings: savedSettings(), games: sampleGames(12), analysed: true, puzzles: 'due' });
    const list = await client.listPuzzles();
    const first = list.puzzles[0];
    expect(first).toBeDefined();
    app(client, `/puzzles/${String(first?.id)}`);
    expect(await screen.findByRole('link', { name: 'Back to all puzzles' })).toHaveAttribute('href', '/puzzles');
    expect(screen.queryByRole('navigation', { name: 'Breadcrumb' })).toBeNull();
    expect(screen.getByText('Move 3')).toBeInTheDocument();
  });
});

describe('the review’s late address write (B-105)', () => {
  it('B-105: is not made once the address has left this game', () => {
    expect(leftGame('#/games/10?q=', 10)).toBe(false);
    expect(leftGame('#/games/10', 10)).toBe(false);
    // Next game, the list, another screen, and a game whose number starts the same
    expect(leftGame('#/games/9?q=', 10)).toBe(true);
    expect(leftGame('#/games?q=lost', 10)).toBe(true);
    expect(leftGame('#/play', 10)).toBe(true);
    expect(leftGame('#/games/10', 1)).toBe(true);
    // no # address (the tests' in-memory router): nothing to compare, so the write is made
    expect(leftGame('', 10)).toBe(false);
  });
});
