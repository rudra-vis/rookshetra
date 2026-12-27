import { fireEvent, screen } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { FakeClient } from '../api/fake';
import { renderApp } from '../test-utils';

describe('About', () => {
  it('names the licences and links to the source of Stockfish and of the app', async () => {
    renderApp(new FakeClient(), '/about');
    expect(await screen.findByRole('heading', { name: 'About Rookshetra' })).toBeInTheDocument();
    expect(screen.getByText(/GNU General Public License, version 3 or later/)).toBeInTheDocument();
    expect(screen.getByText(/COPYING/)).toBeInTheDocument();
    expect(screen.getByRole('link', { name: 'Copying.txt' })).toHaveAttribute(
      'href',
      'https://github.com/official-stockfish/Stockfish/blob/sf_19/Copying.txt',
    );
    expect(screen.getByRole('link', { name: 'github.com/official-stockfish/Stockfish' })).toBeInTheDocument();
    expect(screen.getByRole('link', { name: 'github.com/rudra-vis/rookshetra' })).toBeInTheDocument();
  });

  it('credits the Lichess puzzle database for the practice puzzles (Step 10aq)', async () => {
    renderApp(new FakeClient(), '/about');
    expect(await screen.findByText(/practice puzzles/)).toBeInTheDocument();
    expect(screen.getByText(/public domain/)).toBeInTheDocument();
    expect(screen.getByRole('link', { name: 'database.lichess.org' })).toHaveAttribute(
      'href',
      'https://database.lichess.org/#puzzles',
    );
  });

  it('credits the Lichess open database for what the Natural bot learned (Steps 10ay, 10bp)', async () => {
    renderApp(new FakeClient(), '/about');
    expect(await screen.findByText(/What the two bots on Play know of other players/)).toBeInTheDocument();
    expect(screen.getByText(/released under CC0, in six/)).toBeInTheDocument();
    expect(screen.getByRole('link', { name: 'Lichess open database' })).toHaveAttribute('href', 'https://database.lichess.org/');
    // the credit of the puzzles stays where it was, once
    expect(screen.getAllByRole('link', { name: 'database.lichess.org' })).toHaveLength(1);
  });

  it('S10br-12, S10br-13: credits Lichess for the counts of the openings, and Wikibooks for the idea of each, with its licence', async () => {
    renderApp(new FakeClient(), '/about');
    const counts = (await screen.findByText('How common each opening is and what players answer')).closest('li');
    expect(counts).toHaveTextContent('released under CC0. The file holds counts only: no names, ratings or game ids.');
    expect(screen.getByRole('link', { name: 'open game database' })).toHaveAttribute('href', 'https://database.lichess.org/#standard_games');
    const ideas = screen.getByText('The line on the idea of an opening').closest('li');
    expect(ideas).toHaveTextContent('is our short version of its page in Chess Opening Theory, a book on Wikibooks by its contributors');
    expect(screen.getByRole('link', { name: 'Chess Opening Theory' })).toHaveAttribute('href', 'https://en.wikibooks.org/wiki/Chess_Opening_Theory');
    expect(screen.getByRole('link', { name: 'CC BY-SA 4.0' })).toHaveAttribute('href', 'https://creativecommons.org/licenses/by-sa/4.0/');
  });

  it('credits the pictures of the pieces, which have a licence of their own, and says what was changed (Step 10br)', async () => {
    renderApp(new FakeClient(), '/about');
    const pieces = (await screen.findByText('The pieces on the board')).closest('li');
    expect(pieces).toHaveTextContent('are pictures by Cburnett and Rfc1394 from Wikimedia Commons, adapted for cm-chessboard, under the licence CC BY-SA 3.0.');
    expect(pieces).toHaveTextContent('Here the black ones have a thin light edge; the changed pictures are under the same licence.');
    expect(screen.getByRole('link', { name: 'Wikimedia Commons' })).toHaveAttribute('href', 'https://commons.wikimedia.org/wiki/Category:SVG_chess_pieces/Standard');
    expect(screen.getByRole('link', { name: 'CC BY-SA 3.0' })).toHaveAttribute('href', 'https://creativecommons.org/licenses/by-sa/3.0/');
  });

  it('S10ax-8: names the typeface and its licence, and opens the numbers page from a button with its line', async () => {
    renderApp(new FakeClient(), '/about');
    expect(await screen.findByText(/archivo-OFL.txt/)).toBeInTheDocument();
    const numbers = screen.getByRole('link', { name: /How the numbers work/ });
    expect(numbers).toHaveAttribute('href', expect.stringMatching(/\/about\/numbers$/));
    expect(numbers).toHaveTextContent('Where every score, count and verdict comes from');
    expect(screen.getByText(/There is no warranty/)).toBeInTheDocument();
    expect(screen.getByText(/The Rust libraries and the web libraries/)).toBeInTheDocument();
  });

  it('S10bi-12: a link to a website is handed to the system browser, not followed by the window', async () => {
    const client = new FakeClient();
    renderApp(client, '/about');
    const link = await screen.findByRole('link', { name: 'github.com/rudra-vis/rookshetra' });
    // false: the click's default (the window navigating) was prevented
    expect(fireEvent.click(link)).toBe(false);
    expect(client.calls).toContain('openSiteLink:https://github.com/rudra-vis/rookshetra');
  });

  it('S10bi-12: when no browser can be started the screen says so, with the address', async () => {
    const client = new FakeClient({ fail: { openSiteLink: { code: 'open_failed', message: 'Cannot open your browser. The address is https://github.com/x' } } });
    renderApp(client, '/about');
    fireEvent.click(await screen.findByRole('link', { name: 'Copying.txt' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('Cannot open your browser');
  });
});
