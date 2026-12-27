import { render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter, Route, Routes, useNavigate } from 'react-router';
import { beforeEach, describe, expect, it } from 'vitest';
import { ApiFailure } from '../api/client';
import { ApiProvider } from '../api/context';
import { FakeClient, sampleGames } from '../api/fake';
import { FAMILIES, HITS, PAGES, TREES } from '../api/fixtures';
import { renderApp, withOverrides } from '../test-utils';
import { learnPath } from './Learn';
import { commonText, forgetOpeningsPlace, lossWords, treePath } from './Openings';
import { flatten, moveText, OpeningTreeScreen, worthText } from './OpeningTree';

const full = () => new FakeClient({ games: sampleGames(2), families: FAMILIES, trees: TREES, pages: PAGES, hits: HITS });

/** The user's own openings as boards. Somebody who has none starts on every opening (Step 10bs). */
const openPlayed = async () => userEvent.click(await screen.findByRole('button', { name: /^Played \d+$/ }));
/** Every opening of the book: one press away since the list opens on the user's own (Step 10bs). */
const openAll = async () => userEvent.click(await screen.findByRole('button', { name: /^All \d+$/ }));

// the list opens the way it was left, so each test starts from nothing
beforeEach(forgetOpeningsPlace);

describe('S10bk-2: the word for the end of a line', () => {
  it('names it with the score from his side, cut not rounded, so it never contradicts the word', () => {
    expect(worthText('bad', false, -120)).toBe('Avoid −1.2');
    expect(worthText('good', true, 140)).toBe('Their mistake +1.4');
    expect(worthText('good', false, 70)).toBe('Good for you +0.7');
    expect(worthText('level', false, -69)).toBe('Fair −0.6');
    expect(worthText('level', false, 4)).toBe('Fair 0.0');
    expect(worthText('bad', false, -1500)).toBe('Avoid, mate');
    expect(worthText('good', false, null)).toBe('Good for you');
  });
});

describe('Openings', () => {
  it('says it is loading', () => {
    renderApp(new FakeClient({ hang: ['openingFamilies'] }), '/openings');
    expect(screen.getByRole('status')).toHaveTextContent('Loading your openings…');
  });

  it('says there is nothing yet and points to Start, where games are fetched', async () => {
    renderApp(new FakeClient(), '/openings');
    // every opening of the book is there to learn before a single game was fetched (S10br-5)
    expect(await screen.findByRole('region', { name: 'You choose these' })).toBeInTheDocument();
    await openPlayed();
    expect(await screen.findByRole('heading', { name: 'No openings to show yet' })).toBeInTheDocument();
    expect(screen.getByRole('link', { name: 'Fetch my games' })).toHaveAttribute('href', '/');
  });

  it('shows the reason and tries again', async () => {
    let attempts = 0;
    const good = full();
    const client = withOverrides(good, {
      openingFamilies: () => {
        attempts += 1;
        return attempts === 1 ? Promise.reject(new ApiFailure({ code: 'store_failed', message: 'The database is locked.' })) : good.openingFamilies();
      },
    });
    renderApp(client, '/openings');
    expect(await screen.findByRole('alert')).toHaveTextContent('database is locked');
    await userEvent.click(screen.getByRole('button', { name: 'Try again' }));
    expect(await screen.findByRole('region', { name: 'Your most played openings as White' })).toBeInTheDocument();
  });

  it('S10bs-8, S10bs-9: Played stands before All and is open; a side with no games opens on All', async () => {
    const first = renderApp(full(), '/openings');
    const played = await screen.findByRole('button', { name: /^Played \d+$/ });
    const all = screen.getByRole('button', { name: 'All 149' });
    expect(played.nextElementSibling).toBe(all);
    expect(played).toHaveAttribute('aria-pressed', 'true');
    expect(all).toHaveAttribute('aria-pressed', 'false');
    // what was picked stays picked, for the other colour and for the next visit
    await userEvent.click(all);
    await userEvent.click(screen.getByRole('button', { name: 'As Black' }));
    expect(all).toHaveAttribute('aria-pressed', 'true');
    first.unmount();
    const second = renderApp(full(), '/openings');
    expect(await screen.findByRole('button', { name: 'All 149' })).toHaveAttribute('aria-pressed', 'true');
    second.unmount();
    forgetOpeningsPlace();
    renderApp(new FakeClient(), '/openings');
    expect(await screen.findByRole('button', { name: 'All 149' })).toHaveAttribute('aria-pressed', 'true');
    expect(screen.getByRole('button', { name: 'Played 0' })).toHaveAttribute('aria-pressed', 'false');
  });

  it('S10ax-31: shows the openings as boards, White first, each linking to its page', async () => {
    renderApp(full(), '/openings');
    await openPlayed();
    const white = await screen.findByRole('region', { name: 'Your most played openings as White' });
    const italian = within(white).getByRole('link', { name: /Italian Game/ });
    expect(italian).toHaveAttribute('href', treePath('Italian Game', 'white'));
    expect(italian).toHaveTextContent('62%');
    expect(italian).toHaveTextContent('in 4 games');
    expect(italian).toHaveTextContent('2 won, 1 drawn, 1 lost');
    expect(within(italian).getByRole('img', { name: 'The Italian Game after its first moves' })).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'As Black' }));
    const black = screen.getByRole('region', { name: 'Your most played openings as Black' });
    const scan = within(black).getByRole('link', { name: /Scandinavian Defense/ });
    expect(scan).toHaveAttribute('href', '/openings/Scandinavian%20Defense?side=black');
  });

  it('S10bo-27: a full score has smaller digits, so that it stays in its tile', async () => {
    const families = { ...FAMILIES, white: FAMILIES.white.map((f) => ({ ...f, wins: 4, draws: 0, losses: 0, score: 1 })) };
    renderApp(new FakeClient({ games: sampleGames(2), families, trees: TREES, pages: PAGES, hits: HITS }), '/openings');
    await openPlayed();
    const white = await screen.findByRole('region', { name: 'Your most played openings as White' });
    expect(within(white).getByText('100%')).toHaveClass('full');
    await userEvent.click(screen.getByRole('button', { name: 'As Black' }));
    for (const score of screen.getAllByText(/^\d{1,2}%$/)) {
      expect(score).not.toHaveClass('full');
    }
  });

  it('S10ax-31: the opening to work on comes first and says so', async () => {
    renderApp(full(), '/openings');
    await openPlayed();
    await userEvent.click(await screen.findByRole('button', { name: 'As Black' }));
    const black = screen.getByRole('region', { name: 'Your most played openings as Black' });
    const tiles = within(black).getAllByRole('link');
    expect(tiles[0]).toHaveTextContent('Work on this one');
    expect(tiles[0]).toHaveTextContent('Scandinavian Defense');
    expect(within(tiles[1] as HTMLElement).queryByText('Work on this one')).toBeNull();
  });

  it('lists every opening with its early slips in words, and the numbers on hover', async () => {
    renderApp(full(), '/openings');
    await openPlayed();
    await userEvent.click(await screen.findByRole('button', { name: 'As Black' }));
    await userEvent.click(screen.getByRole('button', { name: 'All 2 openings' }));
    const list = screen.getByRole('region', { name: 'Openings as Black' });
    const rows = within(list).getAllByRole('link');
    expect(rows).toHaveLength(2);
    const scan = within(list).getByRole('link', { name: /Scandinavian Defense/ });
    expect(scan).toHaveTextContent('6 games');
    expect(scan).toHaveTextContent('42%');
    expect(within(scan).getByRole('img', { name: 'Early slips: large' })).toHaveAttribute('data-tip', '11.8 win-chance points per move');
    expect(within(list).getByRole('img', { name: 'Early slips: not analysed' })).toBeInTheDocument();
    // the way back
    await userEvent.click(screen.getByRole('button', { name: 'Show the boards' }));
    expect(screen.getByRole('region', { name: 'Your most played openings as Black' })).toBeInTheDocument();
  });

  it('says so when one colour has no games, and starts on the other', async () => {
    const rows = [{ family: 'Odd', games: 1, wins: 0, draws: 0, losses: 0, score: null, avg_loss: 7, variations: [], line: [], work_on: false }];
    renderApp(new FakeClient({ families: { ...FAMILIES, white: [], black: rows } }), '/openings');
    await openPlayed();
    expect(await screen.findByRole('region', { name: 'Your most played openings as Black' })).toBeInTheDocument();
    expect(screen.getByRole('link', { name: /Odd/ })).toHaveTextContent('–');
    await userEvent.click(screen.getByRole('button', { name: 'As White' }));
    expect(screen.getByText('No games as White yet.')).toBeInTheDocument();
  });

  it('offers the lines to drill under the boards', async () => {
    renderApp(new FakeClient({ games: sampleGames(2), families: FAMILIES, drills: 'due' }), '/openings');
    await openPlayed();
    const strip = await screen.findByRole('region', { name: 'Lines due' });
    expect(await within(strip).findByRole('link', { name: 'Drill them' })).toHaveAttribute('href', expect.stringMatching(/^\/drill\//));
  });

  it('words the average loss in three steps', () => {
    expect([lossWords(null), lossWords(0), lossWords(4.9), lossWords(5), lossWords(9.9), lossWords(10)]).toEqual([
      'Not analysed',
      'Small',
      'Small',
      'Medium',
      'Medium',
      'Large',
    ]);
  });

  it('S10ax-31: the search finds any opening of the book, played or not, and a variation opens on its own', async () => {
    renderApp(full(), '/openings');
    await userEvent.type(await screen.findByRole('searchbox', { name: 'Find any opening' }), 'sco');
    const never = await screen.findByRole('link', { name: /^Scotch Game/ });
    expect(never).toHaveTextContent('new to you');
    const variation = screen.getByRole('link', { name: /Lolli Variation/ });
    expect(variation).toHaveAttribute('href', treePath('Scotch Game', 'white', 'Lolli Variation'));
    expect(variation).toHaveTextContent('Scotch Game');
    await userEvent.clear(screen.getByRole('searchbox', { name: 'Find any opening' }));
    await userEvent.type(screen.getByRole('searchbox', { name: 'Find any opening' }), 'zzz');
    expect(await screen.findByText('No opening has that name.')).toBeInTheDocument();
  });
});

describe('S10br-5: every opening of the book', () => {
  it('lists them in two groups, those the user chooses and those the other side does, for each colour', async () => {
    renderApp(full(), '/openings');
    await openAll();
    const mine = await screen.findByRole('region', { name: 'You choose these' });
    const theirs = screen.getByRole('region', { name: 'They choose these' });
    expect(within(mine).getByRole('heading')).toHaveTextContent('You choose these 67');
    expect(within(theirs).getByRole('heading')).toHaveTextContent('They choose these 82');
    expect(within(mine).getAllByRole('link')).toHaveLength(67);
    expect(within(theirs).getAllByRole('link')).toHaveLength(82);
    expect(screen.getByRole('button', { name: 'All 149' })).toHaveAttribute('aria-pressed', 'true');
    expect(screen.getByText(/^The most common first, from [\d,]+ games by players under 1000 on Lichess\.$/)).toBeInTheDocument();
    expect(within(mine).getByRole('link', { name: /^Scotch Game/ })).toHaveAttribute('href', treePath('Scotch Game', 'white'));
    // the other colour chooses the others
    await userEvent.click(screen.getByRole('button', { name: 'As Black' }));
    expect(within(screen.getByRole('region', { name: 'You choose these' })).getAllByRole('link')).toHaveLength(82);
    expect(screen.getByRole('link', { name: /^Caro-Kann Defense/ })).toHaveAttribute('href', treePath('Caro-Kann Defense', 'black'));
  });

  it('gives each its moves, how common it is, and the score or "new to you"', async () => {
    renderApp(full(), '/openings');
    await openAll();
    const italian = await screen.findByRole('link', { name: /^Italian Game/ });
    expect(italian).toHaveTextContent('1. e4 e5 2. Nf3 Nc6 3. Bc4');
    expect(italian).toHaveTextContent(/1 in \d+/);
    expect(italian).toHaveTextContent('62%');
    expect(italian).toHaveTextContent('4 games');
    expect(screen.getByRole('link', { name: /^Scotch Game/ })).toHaveTextContent('new to you');
    expect([commonText(57), commonText(11386), commonText(null)]).toEqual(['1 in 57', '1 in 11,386', 'very rare']);
  });

  it('marks what was learned, and what is back today', async () => {
    renderApp(new FakeClient({ families: FAMILIES, learned: 'due' }), '/openings');
    await openAll();
    expect(await screen.findByText('back today')).toBeInTheDocument();
    expect(screen.getByRole('link', { name: /^Scotch Game/ })).toHaveTextContent('back today');
    // it was learned as White only
    await userEvent.click(screen.getByRole('button', { name: 'As Black' }));
    expect(screen.queryByText('back today')).toBeNull();
  });

  it('opens again the way it was left', async () => {
    const first = renderApp(full(), '/openings');
    await openPlayed();
    await userEvent.click(screen.getByRole('button', { name: 'As Black' }));
    first.unmount();
    renderApp(full(), '/openings');
    expect(await screen.findByRole('region', { name: 'Your most played openings as Black' })).toBeInTheDocument();
  });
});

describe('S10br-6: the page of an opening', () => {
  const scotch = '/openings/Scotch%20Game?side=white';

  it('says how common a new one is, who chooses it, what it is about and what it is worth', async () => {
    renderApp(full(), scotch);
    const card = await screen.findByRole('region', { name: 'This opening' });
    expect(card).toHaveTextContent(/^New to you · about 1 in \d+ games by players under 1000/);
    expect(card).toHaveTextContent('After 1. e4 e5 2. Nf3 Nc6. You choose it.');
    expect(card).toHaveTextContent('Play 3. d4. It opens the way for the bishop and takes space in the centre.');
    expect(card).toHaveTextContent('White looks to open up the centre.');
    expect(within(card).getByRole('link', { name: /^From Wikibooks/ })).toHaveAttribute('href', 'https://en.wikibooks.org/wiki/Chess_Opening_Theory/1._e4/1...e5/2._Nf3/2...Nc6/3._d4');
    expect(card).toHaveTextContent(/Fair\. Neither side is ahead at the end \([+−]?\d\.\d\)\./);
  });

  it('S10br-12: shows what players answer, each with the reply to know', async () => {
    renderApp(full(), scotch);
    const answers = await screen.findByRole('region', { name: 'What players answer' });
    expect(within(answers).getByRole('heading')).toHaveTextContent('What players under 1000 answer to 3. d4');
    const rows = [...answers.querySelectorAll('.an1')].map((r) => r.textContent);
    expect(rows[0]).toMatch(/^exd4\d\d of 100 · you play Nxd4$/);
    expect(rows.length).toBeGreaterThan(2);
  });

  it('gives the answer to an opening that the other side chooses', async () => {
    renderApp(full(), '/openings/Scandinavian%20Defense?side=white');
    const card = await screen.findByRole('region', { name: 'This opening' });
    expect(card).toHaveTextContent('After 1. e4. Black chooses it.');
    expect(card).toHaveTextContent('Expect 1... d5.');
    expect(card).toHaveTextContent('Play 2. exd5. It takes the pawn on d5');
    expect(screen.getByRole('heading', { name: 'What players under 1000 answer to 2. exd5' })).toBeInTheDocument();
  });

  it('lists every variation of the book', async () => {
    renderApp(full(), scotch);
    expect(await screen.findByRole('heading', { name: 'All 47 variations' })).toBeInTheDocument();
    expect(within(screen.getByRole('region', { name: 'Variations' })).getAllByRole('button')).toHaveLength(47);
  });

  it('S10br-14: goes to the lesson of the opening, or of the variation that is picked', async () => {
    renderApp(full(), scotch);
    expect(await screen.findByRole('link', { name: 'Learn it' })).toHaveAttribute('href', learnPath('white:Scotch Game'));
    expect(screen.getByRole('button', { name: 'Play it against a bot' })).toBeEnabled();
    await userEvent.click(screen.getByRole('button', { name: /^Lolli Variation/ }));
    expect(screen.getByRole('link', { name: 'Learn it' })).toHaveAttribute('href', learnPath('white:Scotch Game: Lolli Variation'));
  });

  it('S10br-14: says when a learned opening comes back', async () => {
    const at = (learned: 'due' | 'later') => renderApp(new FakeClient({ learned }), scotch);
    const later = at('later');
    expect(await screen.findByText('You learned it. It comes back on 20 Nov 2026.')).toBeInTheDocument();
    expect(screen.getByRole('link', { name: 'Learn it again' })).toBeInTheDocument();
    // a variation of it was not learned
    await userEvent.click(screen.getByRole('button', { name: /^Lolli Variation/ }));
    expect(screen.getByRole('link', { name: 'Learn it' })).toBeInTheDocument();
    later.unmount();
    at('due');
    expect(await screen.findByText('You learned it, and it is back today: play it from memory.')).toBeInTheDocument();
    expect(screen.getByRole('link', { name: 'Play it from memory' })).toBeInTheDocument();
  });
});

describe('One opening', () => {
  const route = '/openings/Scandinavian%20Defense?side=black';
  const italian = '/openings/Italian%20Game?side=white';

  it('says it is loading, and shows the reason and tries again', async () => {
    renderApp(new FakeClient({ hang: ['openingPage'] }), route);
    expect(screen.getByRole('status')).toHaveTextContent('Loading this opening…');
    let attempts = 0;
    const good = full();
    renderApp(
      withOverrides(good, {
        openingPage: (f, s) => {
          attempts += 1;
          return attempts === 1 ? Promise.reject(new ApiFailure({ code: 'store_failed', message: 'The database is locked.' })) : good.openingPage(f, s);
        },
      }),
      route,
    );
    expect(await screen.findByRole('alert')).toHaveTextContent('database is locked');
    await userEvent.click(screen.getByRole('button', { name: 'Try again' }));
    expect(await screen.findByRole('region', { name: 'The opening' })).toBeInTheDocument();
  });

  it('S10ax-31: names the opening, the colour, the way back, and how he scores', async () => {
    renderApp(full(), route);
    const card = await screen.findByRole('region', { name: 'This opening' });
    expect(screen.getByText('Scandinavian Defense')).toBeInTheDocument();
    expect(screen.getByText('As Black')).toBeInTheDocument();
    expect(screen.getByRole('link', { name: 'Back to all openings' })).toHaveAttribute('href', '/openings');
    expect(within(card).getByText('6 games as Black · about 1 in 16 games at your level')).toBeInTheDocument();
    expect(within(card).getByRole('heading', { name: 'You score 42%' })).toBeInTheDocument();
    expect(card).toHaveTextContent('2 won, 1 drawn, 3 lost.');
    expect(card).toHaveTextContent('Early slips: large.');
  });

  it('S10ax-30: the card links his best and his worst game to their reviews', async () => {
    renderApp(full(), route);
    const card = await screen.findByRole('region', { name: 'This opening' });
    const best = within(card).getByRole('link', { name: /Best: won/ });
    expect(best).toHaveAttribute('href', '/games/4');
    expect(best).toHaveTextContent('88%, swift_04');
    expect(within(card).getByRole('link', { name: /Worst: lost/ })).toHaveAttribute('href', '/games/6');
  });

  it('plays the line with the arrow keys and says what each move does', async () => {
    renderApp(full(), route);
    await screen.findByRole('region', { name: 'This opening' });
    // it opens at the end of the opening's line
    expect(screen.getByRole('img', { name: 'Position after 1... d5' })).toBeInTheDocument();
    await userEvent.keyboard('{ArrowLeft}');
    expect(screen.getByRole('img', { name: 'Position after 1. e4' })).toBeInTheDocument();
    expect(screen.getByText(/opens the way for the bishop and the queen/)).toBeInTheDocument();
    await userEvent.keyboard('{Home}');
    expect(screen.getByRole('img', { name: 'The starting position' })).toBeInTheDocument();
    expect(screen.getByText('Press the arrows to play the moves.')).toBeInTheDocument();
    await userEvent.keyboard('{End}');
    expect(screen.getByRole('img', { name: 'Position after 1... d5' })).toBeInTheDocument();
  });

  it('S10ax-30: lists the variations he played with his games, and the ones he never did', async () => {
    renderApp(full(), italian);
    const list = await screen.findByRole('button', { name: /Giuoco Piano/ });
    expect(list).toHaveTextContent('3 games');
    // Step 10br: all of them, the ones the user has not met yet under their own heading
    expect(screen.getByRole('heading', { name: 'All 4 variations' })).toBeInTheDocument();
    expect(screen.getByRole('heading', { name: 'New to you' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: /Evans Gambit/ })).toHaveTextContent('Their mistake +1.4');
    expect(screen.getByRole('button', { name: /Giuoco Pianissimo/ })).toHaveTextContent('Avoid −1.2');
    expect(screen.getByRole('button', { name: /Two Knights/ })).not.toHaveTextContent('Good for you');
    // Steps 10bk and 10br: the page says what each word means
    const words = [...document.querySelectorAll('.key1 > div')].map((d) => [d.querySelector('dt')?.textContent, d.querySelector('dd')?.textContent]);
    expect(words).toEqual([
      ['Fair', 'about level at the end of the line'],
      ['Good for you', 'you end up ahead, by 0.7 of a pawn or more'],
      ['Their mistake', 'you end up ahead, because they slip on the way'],
      ['Avoid', 'you end up behind'],
    ]);
  });

  it('S10ax-30: a variation he never played says when, how, and what the engine thinks', async () => {
    renderApp(full(), italian);
    await userEvent.click(await screen.findByRole('button', { name: /Evans Gambit/ }));
    const card = screen.getByRole('region', { name: 'This opening' });
    expect(within(card).getByText('New to you')).toBeInTheDocument();
    expect(within(card).getByRole('heading', { name: 'Evans Gambit' })).toBeInTheDocument();
    expect(card).toHaveTextContent('After 1. e4 e5 2. Nf3 Nc6 3. Bc4 Bc5. You choose it.');
    expect(card).toHaveTextContent('Play 4. b4. It takes space in the centre.');
    expect(card).toHaveTextContent('Their mistake. You end up ahead, because they slip on the way (+1.4).');
    // pressing it again goes back to the whole opening
    await userEvent.click(screen.getByRole('button', { name: /Evans Gambit/ }));
    expect(screen.getByRole('heading', { name: 'You score 62%' })).toBeInTheDocument();
  });

  it('a variation he played shows its own score', async () => {
    renderApp(full(), italian);
    await userEvent.click(await screen.findByRole('button', { name: /Giuoco Piano/ }));
    const card = screen.getByRole('region', { name: 'This opening' });
    expect(within(card).getByRole('heading', { name: 'Giuoco Piano' })).toBeInTheDocument();
    expect(card).toHaveTextContent('You score 67%: 2 won, 0 drawn, 1 lost.');
  });

  it('opens on a variation named in the address', async () => {
    renderApp(full(), `${italian}&variation=${encodeURIComponent('Evans Gambit')}`);
    expect(await screen.findByRole('heading', { name: 'Evans Gambit' })).toBeInTheDocument();
    expect(screen.getByRole('img', { name: 'Position after 4. b4' })).toBeInTheDocument();
  });

  it('S10ax-31: Your moves lists what he played here, with the book, the slip and where he leaves it', async () => {
    renderApp(full(), route);
    await screen.findByRole('region', { name: 'This opening' });
    await userEvent.keyboard('{Home}');
    await userEvent.click(screen.getByRole('button', { name: 'Your moves' }));
    expect(screen.getByRole('heading', { name: 'They played here' })).toBeInTheDocument();
    const list = screen.getByRole('region', { name: 'Your moves' });
    const e4 = within(list).getByRole('button', { name: /1\. e4/ });
    expect(e4).toHaveTextContent('6 games');
    expect(e4).toHaveTextContent('Book');
    await userEvent.click(e4);
    expect(screen.getByRole('heading', { name: 'You played here' })).toBeInTheDocument();
    await userEvent.click(within(list).getByRole('button', { name: /1\.\.\. d5/ }));
    expect(within(list).getByRole('button', { name: /2\. exd5/ })).toHaveTextContent('4 games');
    expect(screen.getByText(/most of your games leave the book/)).toBeInTheDocument();
  });

  it('shows the Variations list only; no Your moves tab, when he never played it', async () => {
    renderApp(full(), '/openings/No%20Such%20Opening?side=white');
    expect(await screen.findByRole('region', { name: 'This opening' })).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Your moves' })).toBeNull();
    expect(screen.getByText('The book has no line for this name.')).toBeInTheDocument();
  });

  it('links the position on the board to exactly its games', async () => {
    renderApp(full(), route);
    const all = await screen.findByRole('link', { name: 'Show the 6 games' });
    expect(all).toHaveAttribute('href', expect.stringContaining(encodeURIComponent('opening scandinavian defense black')));
    // one move back: the games that went through 1. e4
    await userEvent.keyboard('{ArrowLeft}');
    expect(screen.getByRole('link', { name: 'Show the 6 games' })).toHaveAttribute('href', expect.stringContaining(encodeURIComponent('starts with e4')));
    // the start of the line: every game of the opening
    await userEvent.keyboard('{Home}');
    expect(screen.getByRole('link', { name: 'Show the 6 games' })).toHaveAttribute('href', `/games?q=${encodeURIComponent('opening scandinavian defense black')}`);
  });

  it('reads a tree in order and names moves as players write them', () => {
    const tree = TREES['black|Scandinavian Defense'];
    expect(tree).toBeDefined();
    const rows = flatten(tree as NonNullable<typeof tree>);
    expect(rows.map((r) => moveText(r.node))).toEqual(['1.e4', '1...d5', '2.exd5', '2...Qxd5', '3.Nc3', '3...Qa5', '3...Qd6', '3.Nf3', '2.Nc3']);
    expect(rows.map((r) => r.parent)).toEqual([-1, 0, 1, 2, 3, 4, 4, 3, 1]);
  });

  it('B-191: reads the page again when only the address changes (Back, Forward, an edited address)', async () => {
    function Go() {
      const navigate = useNavigate();
      return (
        <button type="button" onClick={() => void navigate(italian)}>
          Other opening
        </button>
      );
    }
    render(
      <ApiProvider client={full()}>
        <MemoryRouter initialEntries={[route]}>
          <Routes>
            <Route path="/openings/:family" element={<OpeningTreeScreen />} />
          </Routes>
          <Go />
        </MemoryRouter>
      </ApiProvider>,
    );
    expect(await screen.findByText('Scandinavian Defense')).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Other opening' }));
    expect(await screen.findByText('Italian Game')).toBeInTheDocument();
    expect(screen.queryByText('Scandinavian Defense')).toBeNull();
    expect(screen.getByRole('heading', { name: 'You score 62%' })).toBeInTheDocument();
  });
});
