import { act, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { FakeClient, sampleGames, savedSettings } from '../api/fake';
import { boards, lastBoard } from '../board/fakeBoard';
import { renderApp, resign, withOverrides } from '../test-utils';
import { bookWords, playedAfterBook } from './PlayGame';

const client = () => new FakeClient({ settings: savedSettings(), games: sampleGames(12), analysed: true });
const open = async (c: FakeClient = client()) => {
  renderApp(c, '/play');
  await screen.findByRole('region', { name: 'New game' });
  return c;
};
/** The Opening window, open. */
const openingWindow = async () => {
  await userEvent.click(screen.getByRole('button', { name: /^Opening/ }));
  return within(screen.getByRole('dialog', { name: 'Opening' }));
};
/** Picks one of his own openings in the window; the window closes with the pick. */
const practise = async (name: RegExp) => {
  const win = await openingWindow();
  await userEvent.click(await win.findByRole('radio', { name }));
};
const startAt = async (level: string) => {
  await userEvent.click(within(screen.getByRole('group', { name: 'Assist' })).getByRole('button', { name: level }));
  await userEvent.click(screen.getByRole('button', { name: 'Start game' }));
  await screen.findByRole('group', { name: 'Moves' });
};
const drag = async (uci: string) => {
  await waitFor(() => expect(lastBoard().input).not.toBeNull());
  await act(async () => {
    await lastBoard().input?.onMove(uci);
  });
};
const book = () => screen.queryByRole('region', { name: 'Book' });

beforeEach(() => {
  boards.length = 0;
});

describe('book practice (Step 10ae)', () => {
  it('S10ae-11: offers his own openings by colour and picks the colour with them; the search finds lines', async () => {
    await open();
    const win = await openingWindow();
    expect(win.getByRole('radio', { name: /Any opening/ })).toHaveAttribute('aria-checked', 'true');
    await userEvent.click(await win.findByRole('radio', { name: /Scandinavian Defense As Black, 24 games/ }));
    // the window closes with the pick; the button names the line and the colour follows it
    expect(screen.getByRole('button', { name: /^Opening/ })).toHaveTextContent('Scandinavian Defense');
    expect(screen.getByRole('button', { name: 'Black' })).toHaveAttribute('aria-pressed', 'true');
    const again = await openingWindow();
    await userEvent.type(again.getByRole('searchbox', { name: 'Search the book' }), 'scandinavian modern');
    expect(await again.findByRole('radio', { name: /Modern Variation/ })).toBeInTheDocument();
    await userEvent.clear(again.getByRole('searchbox', { name: 'Search the book' }));
    await userEvent.type(again.getByRole('searchbox', { name: 'Search the book' }), 'zzz');
    expect(await again.findByText('No line of the book has those words.')).toBeInTheDocument();
  });

  it('S10ae-12: a Full Scandinavian shows the book dots and moves, and says when he leaves it', async () => {
    const c = await open();
    await practise(/Scandinavian/);
    await startAt('Full');
    expect(c.calls.some((call) => call.startsWith('playNew:black'))).toBe(true);
    expect(screen.getByText('Practising Scandinavian Defense')).toBeInTheDocument();
    expect(screen.getByText('Book moves: d5, Nf6.')).toBeInTheDocument();
    // the card lists the whole line, with the move to play next marked
    expect(within(book() as HTMLElement).getByRole('list', { name: 'The line' })).toHaveTextContent('1.e4d5');
    // Step 10ak: one dot, the line's next move; the sentence still names every book move
    await waitFor(() => expect(lastBoard().book).toEqual(['d5']));
    await drag('e7e5');
    expect(await screen.findByRole('heading', { name: 'You left the book' })).toBeInTheDocument();
    expect(screen.getByText('You left the book here: book moves were d5, Nf6.')).toBeInTheDocument();
  });

  it('S10ba-2: "You left the book" shows for that one move, then the normal cards come back', async () => {
    const c = await open();
    await practise(/Scandinavian/);
    await startAt('Full');
    await drag('e7e5');
    expect(await screen.findByRole('heading', { name: 'You left the book' })).toBeInTheDocument();
    // the engine answers; the card still belongs to the move he left with
    await waitFor(() => expect(lastBoard().input).not.toBeNull());
    expect(screen.getByRole('heading', { name: 'You left the book' })).toBeInTheDocument();
    // his next move: the normal card for it, and the practice card never comes back
    await drag('b8c6');
    await waitFor(() => expect(screen.queryByRole('heading', { name: 'You left the book' })).toBeNull());
    expect(book()).toBeNull();
    expect(screen.queryByText('Practising Scandinavian Defense')).toBeNull();
    expect(c.calls.filter((call) => call.startsWith('playMove')).length).toBeGreaterThanOrEqual(2);
  });

  it('S10ba-2: the practice card gives way at his next move after the book ended, never before', () => {
    const mine = { engine: false };
    const theirs = { engine: true };
    // still in the book: never
    expect(playedAfterBook([theirs, mine], null)).toBe(false);
    // the line (two half-moves) is played out: his answer to the engine's next move ends the card
    expect(playedAfterBook([theirs, mine], 2)).toBe(false);
    expect(playedAfterBook([theirs, mine, theirs], 2)).toBe(false);
    expect(playedAfterBook([theirs, mine, theirs, mine], 2)).toBe(true);
    // he left with his move (four half-moves in): the engine's answer does not end it either
    expect(playedAfterBook([theirs, mine, theirs, mine, theirs], 4)).toBe(false);
    expect(playedAfterBook([theirs, mine, theirs, mine, theirs, mine], 4)).toBe(true);
  });

  it('S10ba-2: while he is still in the book the practice card stays', async () => {
    await open();
    await practise(/Scandinavian/);
    await startAt('Full');
    expect(book()).not.toBeNull();
    expect(screen.getByText('Practising Scandinavian Defense')).toBeInTheDocument();
  });

  it('S10ae-13: a None game shows nothing of the book while playing', async () => {
    await open();
    await practise(/Scandinavian/);
    await startAt('None');
    await drag('e7e5');
    expect(book()).toBeNull();
    expect(lastBoard().book).toEqual([]);
  });

  it('S10ae-17: a long list of book moves names six and counts the rest', () => {
    expect(bookWords(['d5', 'e5'])).toBe('d5, e5');
    expect(bookWords(['d5', 'e5', 'c5', 'e6', 'c6', 'd6', 'g6', 'Nc6'])).toBe('d5, e5, c5, e6, c6, d6 and 2 more');
  });

  it('S10ae-14: untick the opening and the game is a normal one', async () => {
    const asked: (string | null)[] = [];
    const good = client();
    const c = withOverrides(good, {
      playNew: (start) => {
        asked.push(start.book_line);
        return good.playNew(start);
      },
    }) as FakeClient;
    await open(c);
    await practise(/King's Pawn/);
    // a press on the one picked unticks it: "Any opening" is picked again
    const win = await openingWindow();
    await userEvent.click(win.getByRole('radio', { name: /King's Pawn/ }));
    expect(screen.getByRole('button', { name: /^Opening/ })).toHaveTextContent('Any');
    await userEvent.click(screen.getByRole('button', { name: 'Start game' }));
    await waitFor(() => expect(asked).toEqual([null]));
  });

  it('S10ae-18: leaving a game works where scrollTo answers with a promise, as newer Chromium does (B-112)', async () => {
    const scroll = vi.spyOn(window, 'scrollTo').mockImplementation((() => Promise.resolve()) as unknown as typeof window.scrollTo);
    await open();
    await startAt('Full');
    expect(scroll).toHaveBeenCalledWith(0, 0);
    await resign();
    await userEvent.click(await screen.findByRole('button', { name: 'Throw it away' }));
    expect(await screen.findByRole('region', { name: 'New game' })).toBeInTheDocument();
    scroll.mockRestore();
  });

  it('S10ae-15: the review of a practice game says where the book was left', async () => {
    const good = client();
    const c = withOverrides(good, {
      reviewGame: async (id) => ({ ...(await good.reviewGame(id)), book_note: 'Practised Scandinavian Defense. Left the book at move 3; book moves were Qxd5, Nf6.' }),
    }) as FakeClient;
    renderApp(c, '/games/10');
    expect(await screen.findByTestId('book-note')).toHaveTextContent('Left the book at move 3');
  });
});
