import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';
import { ApiFailure } from '../api/client';
import { cardOf, FakeClient, savedSettings, sampleGames, studyCardOf } from '../api/fake';
import { renderApp, withOverrides } from '../test-utils';
import { setSearchText, similarWords } from './searchStore';

const GAMES = sampleGames(12);

function client() {
  return new FakeClient({ settings: savedSettings(), games: GAMES, analysed: true });
}

const cards = () => Array.from(document.querySelectorAll<HTMLElement>('li.gc'));
const searched = (c: FakeClient) => c.calls.filter((call) => call.startsWith('searchGames:') && !call.includes(':0:1:'));
const bar = () => screen.getByRole('searchbox', { name: 'Search your games' });

/** The games of the sample list that a card of `lost black` should be. */
function lostBlack() {
  return GAMES.filter((g) => g.my_color === 'black' && g.result === '1-0');
}

describe('Games search bar (Step 10i)', () => {
  it('shows an example under the empty bar, and the normal list', async () => {
    renderApp(client(), '/games');
    expect(await screen.findByText('try: lost black sicilian last month')).toBeInTheDocument();
    expect(cards()).toHaveLength(12);
  });

  it('S10i-1: typing makes one backend call after a pause, and Enter searches at once', async () => {
    const api = client();
    renderApp(api, '/games');
    await screen.findByText('try: lost black sicilian last month');
    const user = userEvent.setup();
    await user.type(bar(), 'lost black');
    expect(searched(api)).toHaveLength(0); // nobody has searched before the pause
    await waitFor(() => expect(searched(api)).toHaveLength(1));
    expect(searched(api)[0]).toContain('searchGames:lost black:0:20:');
    await user.type(bar(), ' rapid{Enter}');
    await waitFor(() => expect(searched(api).some((c) => c.includes('lost black rapid'))).toBe(true));
  });

  it('S10i-2, S10i-5: understood words become chips and the count line says N of M', async () => {
    const api = client();
    renderApp(api, '/games');
    const user = userEvent.setup();
    await user.type(await screen.findByRole('searchbox'), 'lost black');
    const chips = await screen.findByRole('list', { name: 'What the search understood' });
    expect(within(chips).getByText('lost')).toBeInTheDocument();
    expect(within(chips).getByText('as Black')).toBeInTheDocument();
    expect(within(chips).getByRole('button', { name: 'Remove lost' })).toBeInTheDocument();
    await waitFor(() => expect(cards()).toHaveLength(lostBlack().length));
    expect(screen.getByText(`${String(lostBlack().length)} of 12 games`)).toBeInTheDocument();
  });

  it('S10i-3: removing a chip searches again without it', async () => {
    renderApp(client(), '/games');
    const user = userEvent.setup();
    await user.type(await screen.findByRole('searchbox'), 'lost black');
    await user.click(await screen.findByRole('button', { name: 'Remove as Black' }));
    await waitFor(() => expect(bar()).toHaveValue('lost'));
    const lost = GAMES.filter((g) => (g.result === '1-0' && g.my_color === 'black') || (g.result === '0-1' && g.my_color === 'white'));
    await waitFor(() => expect(cards()).toHaveLength(lost.length));
    expect(screen.queryByRole('button', { name: 'Remove as Black' })).not.toBeInTheDocument();
  });

  it('S10i-4, S10i-6: a word nobody understands is a grey chip, and no matches says so', async () => {
    renderApp(client(), '/games');
    const user = userEvent.setup();
    await user.type(await screen.findByRole('searchbox'), 'blah');
    expect(await screen.findByText('not understood: blah')).toBeInTheDocument();
    // "blah" alone widens nothing: every game still matches, so add a word that matches none
    await user.clear(bar());
    await user.type(bar(), 'bullet');
    expect(await screen.findByRole('heading', { name: 'No games match' })).toBeInTheDocument();
    expect(within(screen.getByRole('region')).getByText('bullet')).toBeInTheDocument(); // the searched words are shown back
    await user.click(screen.getByRole('button', { name: 'Clear search' }));
    await waitFor(() => expect(bar()).toHaveValue(''));
    await waitFor(() => expect(cards()).toHaveLength(12));
  });

  it('S10i-4: the rest of the words still filter, and the grey chip can be removed', async () => {
    renderApp(client(), '/games');
    const user = userEvent.setup();
    await user.type(await screen.findByRole('searchbox'), 'black blah');
    await screen.findByText('not understood: blah');
    await waitFor(() => expect(cards()).toHaveLength(GAMES.filter((g) => g.my_color === 'black').length));
    await user.click(screen.getByRole('button', { name: 'Remove blah' }));
    await waitFor(() => expect(bar()).toHaveValue('black'));
  });

  it('S10i-7: Escape clears the bar and shows the normal list', async () => {
    renderApp(client(), '/games');
    const user = userEvent.setup();
    await user.type(await screen.findByRole('searchbox'), 'lost black');
    await screen.findByRole('list', { name: 'What the search understood' });
    await user.keyboard('{Escape}');
    expect(bar()).toHaveValue('');
    await waitFor(() => expect(cards()).toHaveLength(12));
    expect(screen.queryByRole('list', { name: 'What the search understood' })).not.toBeInTheDocument();
  });

  it('S10i-8: / focuses the bar, but not while typing in a field', async () => {
    renderApp(client(), '/games');
    await screen.findByRole('searchbox');
    const user = userEvent.setup();
    await user.keyboard('/');
    expect(bar()).toHaveFocus();
    expect(bar()).toHaveValue(''); // the slash was a shortcut, not a letter
    await user.type(bar(), 'a/b');
    expect(bar()).toHaveValue('a/b');
  });

  it('S10i-9: the example goes away once there are words', async () => {
    renderApp(client(), '/games');
    const user = userEvent.setup();
    await user.type(await screen.findByRole('searchbox'), 'lost');
    expect(screen.queryByText('try: lost black sicilian last month')).not.toBeInTheDocument();
  });

  it('S10i-10: the words stay when you leave Games and come back in one run', async () => {
    renderApp(client(), '/games');
    const user = userEvent.setup();
    await user.type(await screen.findByRole('searchbox'), 'black');
    await screen.findByRole('list', { name: 'What the search understood' });
    await user.click(screen.getByRole('link', { name: 'Openings' }));
    await user.click(await screen.findByRole('link', { name: 'Games' }));
    expect(await screen.findByRole('searchbox')).toHaveValue('black');
    await screen.findByRole('list', { name: 'What the search understood' });
  });

  it('S10i-10: a search in Study games stays in the study games', async () => {
    const api = new FakeClient({ settings: savedSettings(), games: GAMES, studyCards: [studyCardOf(1001, 'analysed'), studyCardOf(1002, 'waiting')] });
    renderApp(api, '/games?view=study');
    const user = userEvent.setup();
    await user.type(await screen.findByRole('searchbox'), 'black');
    await waitFor(() => expect(searched(api).some((c) => c.startsWith('searchGames:study black:'))).toBe(true));
    await screen.findByRole('heading', { name: 'Study games' });
  });

  it('S10i-11: Find similar on a card fills the bar with its family, colour and speed', async () => {
    renderApp(client(), '/games');
    const user = userEvent.setup();
    await screen.findByRole('searchbox');
    const buttons = await screen.findAllByRole('button', { name: /Find similar games/ });
    const [firstGame] = GAMES;
    const [firstButton] = buttons;
    if (!firstGame || !firstButton) {
      throw new Error('the sample list has no game or no Find similar button');
    }
    const card = cardOf(firstGame, 'analysed');
    await user.click(firstButton);
    expect(bar()).toHaveValue(similarWords(card));
    expect(bar()).toHaveFocus();
    await screen.findByRole('list', { name: 'What the search understood' });
  });

  it('S10i-11: words are left out when the card does not know them', () => {
    expect(similarWords({ opening_family: 'Sicilian Defense', my_color: 'black', speed: 'blitz' })).toBe('Sicilian Defense black blitz');
    expect(similarWords({ opening_family: null, my_color: null, speed: 'unknown' })).toBe('');
  });

  it('S10i-12: Find similar in a review lands on Games with the words searched', async () => {
    const api = client();
    renderApp(api, '/games/2');
    const user = userEvent.setup();
    await user.click(await screen.findByRole('button', { name: 'More about this game' }));
    await user.click(await screen.findByRole('button', { name: /^Find similar games/ }));
    expect(await screen.findByRole('searchbox')).toHaveValue('Italian Game white rapid');
    await waitFor(() => expect(searched(api).some((c) => c.includes('Italian Game white rapid'))).toBe(true));
  });

  it('S10i-13: a slow older answer never replaces a newer one', async () => {
    const base = client();
    const slow = withOverrides(base, {
      searchGames: async (text, page, offset) => {
        const answer = await base.searchGames(text, page, offset);
        if (text === 'lost') {
          await new Promise((r) => setTimeout(r, 700));
        }
        return answer;
      },
    });
    renderApp(slow, '/games');
    const user = userEvent.setup();
    await user.type(await screen.findByRole('searchbox'), 'lost');
    await new Promise((r) => setTimeout(r, 400)); // the slow search has started
    await user.type(bar(), ' black');
    await waitFor(() => expect(cards()).toHaveLength(lostBlack().length));
    await new Promise((r) => setTimeout(r, 900)); // the slow answer arrives late
    expect(cards()).toHaveLength(lostBlack().length);
    expect(screen.getByRole('list', { name: 'What the search understood' })).toHaveTextContent('as Black');
  });

  it('S10i-13: a failed search says what went wrong and can be retried', async () => {
    const base = client();
    let fail = true;
    const flaky = withOverrides(base, {
      searchGames: (text, page, offset) =>
        fail && text === 'lost' ? Promise.reject(new ApiFailure({ code: 'store_failed', message: 'Cannot search your games: the database is locked.' })) : base.searchGames(text, page, offset),
    });
    renderApp(flaky, '/games');
    const user = userEvent.setup();
    await user.type(await screen.findByRole('searchbox'), 'lost');
    expect(await screen.findByRole('alert')).toHaveTextContent('the database is locked');
    fail = false;
    await user.click(screen.getByRole('button', { name: 'Try again' }));
    await waitFor(() => expect(screen.queryByRole('alert')).not.toBeInTheDocument());
    expect(cards().length).toBeGreaterThan(0);
  });

  it('review fix: a grey chip is removed even when typed with capitals', async () => {
    renderApp(client(), '/games');
    const user = userEvent.setup();
    await user.type(await screen.findByRole('searchbox'), 'black Blah');
    await user.click(await screen.findByRole('button', { name: 'Remove blah' }));
    await waitFor(() => expect(bar()).toHaveValue('black'));
  });

  it('review fix: clicking My games after a typed "study" leaves the study games for good', async () => {
    const api = new FakeClient({ settings: savedSettings(), games: GAMES, studyCards: [studyCardOf(1001, 'analysed')] });
    renderApp(api, '/games');
    const user = userEvent.setup();
    await user.type(await screen.findByRole('searchbox'), 'study black');
    await waitFor(() => expect(screen.getByRole('button', { name: 'Study games' })).toHaveAttribute('aria-pressed', 'true'));
    await user.click(screen.getByRole('button', { name: 'My games' }));
    await waitFor(() => expect(bar()).toHaveValue('black'));
    await waitFor(() => expect(screen.getByRole('button', { name: 'My games' })).toHaveAttribute('aria-pressed', 'true'));
    await new Promise((r) => setTimeout(r, 500));
    expect(screen.getByRole('button', { name: 'My games' })).toHaveAttribute('aria-pressed', 'true');
  });

  it('review fix: coming back to Games does not take the focus again after Find similar was used', async () => {
    renderApp(client(), '/games');
    const user = userEvent.setup();
    const [button] = await screen.findAllByRole('button', { name: /Find similar games/ });
    if (!button) {
      throw new Error('no Find similar button');
    }
    await user.click(button);
    expect(bar()).toHaveFocus();
    await user.click(screen.getByRole('link', { name: 'Openings' }));
    await user.click(await screen.findByRole('link', { name: 'Games' }));
    await screen.findByRole('searchbox');
    expect(bar()).not.toHaveFocus();
  });

  it('S10i-10: the words are not kept after a restart (a fresh page starts empty)', () => {
    setSearchText('lost');
    // a restart is a new page load: the module is new, so nothing was written anywhere to read back
    expect(window.localStorage.length).toBe(0);
    expect(window.sessionStorage.length).toBe(0);
  });
});
