// Step 10ak: Play screen fixes. Book lines by id, switch states, the board key, one book dot, the
// map without dots until a piece is clicked, and levels that hide what they leave out.
import { act, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { PlayStart } from '../api/client';
import { FakeClient, sampleGames, savedSettings } from '../api/fake';
import { boards, lastBoard } from '../board/fakeBoard';
import { renderApp, resign, withOverrides } from '../test-utils';
import { lineMoves } from './PlaySetup';

const client = () => new FakeClient({ settings: savedSettings(), games: sampleGames(12), analysed: true });
const search = () => screen.getByRole('searchbox', { name: 'Search the book' });
const lineRows = () => within(screen.getByRole('dialog', { name: 'Opening' })).getAllByRole('radio').filter((r) => r.getAttribute('data-id') !== null);
const help = () => screen.getByRole('group', { name: 'Help' });
const tool = (name: string) => within(help()).getByRole('button', { name });

/** Opens the Play menu; with `practise`, opens the Opening window to search the book. */
async function panel(c: FakeClient, practise = false) {
  renderApp(c, '/play');
  await screen.findByRole('region', { name: 'New game' });
  if (practise) {
    await userEvent.click(screen.getByRole('button', { name: /^Opening/ }));
  }
}

async function startAs(level: string, color?: 'White' | 'Black') {
  if (color) {
    await userEvent.click(screen.getByRole('button', { name: color }));
  }
  await userEvent.click(within(screen.getByRole('group', { name: 'Assist' })).getByRole('button', { name: level }));
  await userEvent.click(screen.getByRole('button', { name: 'Start game' }));
  await screen.findByRole('group', { name: 'Moves' });
}

let errors: ReturnType<typeof vi.spyOn>;
beforeEach(() => {
  boards.length = 0;
  errors = vi.spyOn(console, 'error');
});
afterEach(() => {
  errors.mockRestore();
});

describe('book lines by id (Step 10ak)', () => {
  it('S10ak-7: typing "c", "ca", "car" gives no duplicate rows and no React key warning', async () => {
    await panel(client(), true);
    for (const typed of ['c', 'a', 'r']) {
      await userEvent.type(search(), typed);
      await waitFor(() => expect(lineRows().length).toBeGreaterThan(0));
      const ids = lineRows().map((r) => r.getAttribute('data-id'));
      expect(new Set(ids).size).toBe(ids.length);
    }
    expect(lineRows().filter((r) => r.getAttribute('data-id')?.startsWith('e2e4 c7c6'))).toHaveLength(8);
    const warned = errors.mock.calls.some((call: unknown[]) => String(call[0]).includes('same key'));
    expect(warned).toBe(false);
  });

  it('S10ak-8: picking the fourth "Caro-Kann Defense" checks only that row; every row shows its moves; the game gets its id', async () => {
    const asked: (string | null)[] = [];
    const good = client();
    const c = withOverrides(good, {
      playNew: (start: PlayStart) => {
        asked.push(start.book_line);
        return good.playNew(start);
      },
    }) as FakeClient;
    await panel(c, true);
    await userEvent.type(search(), 'caro');
    await waitFor(() => expect(lineRows().length).toBeGreaterThan(0));
    const caro = within(screen.getByRole('dialog', { name: 'Opening' })).getAllByRole('radio', { name: /^Caro-Kann Defense B1/ });
    expect(caro).toHaveLength(7);
    const fourth = caro[3];
    if (!fourth) {
      throw new Error('no fourth row');
    }
    expect(fourth).toHaveAccessibleName('Caro-Kann Defense B12 1. e4 c6 2. d4');
    const id = fourth.getAttribute('data-id');
    await userEvent.click(fourth);
    // the window closes with the pick and the button names the line; open again, only that row is picked
    expect(screen.getByRole('button', { name: /^Opening/ })).toHaveTextContent('Caro-Kann Defense');
    await userEvent.click(screen.getByRole('button', { name: /^Opening/ }));
    await userEvent.type(search(), 'caro');
    await waitFor(() => expect(lineRows().length).toBeGreaterThan(0));
    expect(lineRows().filter((r) => r.getAttribute('aria-checked') === 'true').map((r) => r.getAttribute('data-id'))).toEqual([id]);
    await userEvent.keyboard('{Escape}');
    await startAs('Full', 'Black');
    expect(asked).toEqual(['e2e4 c7c6 d2d4']);
    expect(lineMoves(['e4', 'c6', 'd4', 'd5', 'Nc3'])).toBe('1. e4 c6 2. d4 d5 3. Nc3');
  });

  it('S10ak-13: a Petrov game at move 1 has one book dot, though every first move is a book move', async () => {
    await panel(client(), true);
    await userEvent.type(search(), 'petrov');
    await userEvent.click(await within(screen.getByRole('dialog', { name: 'Opening' })).findByRole('radio', { name: /^Petrov's Defense/ }));
    await startAs('Full', 'White');
    expect(screen.getByText('Book moves: e4, d4, c4, Nf3.')).toBeInTheDocument();
    await waitFor(() => expect(lastBoard().book).toEqual(['e4']));
    // the card lists the line and marks the move to play
    expect(within(screen.getByRole('region', { name: 'Book' })).getByRole('list', { name: 'The line' })).toHaveTextContent('1.e4');
  });

  it('S10ak-14: off the line there is no book dot, and the Book moves sentence stays', async () => {
    const good = client();
    const c = withOverrides(good, {
      playNew: async (start: PlayStart) => {
        const state = await good.playNew(start);
        return { ...state, book: { chosen: 'Scandinavian Defense', reached: null, moves: [{ san: 'd5', to: 'd5' }, { san: 'Nf6', to: 'f6' }], next: null, left: null, line: [], at: null, ended_at: null } };
      },
    }) as FakeClient;
    await panel(c);
    await startAs('Full', 'White');
    expect(screen.getByText('Book moves: d5, Nf6.')).toBeInTheDocument();
    expect(lastBoard().book).toEqual([]);
  });
});

describe('the help buttons and the eye (Steps 10ak, 10ax)', () => {
  it('S10ak-10: a help that is on is pressed; off it is not', async () => {
    await panel(client());
    await startAs('Full', 'White');
    const off = tool('Move map');
    expect(off).toHaveAttribute('aria-pressed', 'false');
    await userEvent.click(off);
    expect(tool('Move map')).toHaveAttribute('aria-pressed', 'true');
    for (const name of ['Threats', 'Control']) {
      expect(tool(name)).toHaveAttribute('aria-pressed', 'false');
    }
  });

  it('S10ak-11: Hint and Explore press once and stay up; the other three are switches', async () => {
    await panel(client());
    await startAs('Full', 'White');
    expect(within(help()).getAllByRole('button').map((b) => b.textContent)).toEqual(['Hint', 'Threats', 'Move map', 'Control', 'Explore']);
    expect(tool('Hint')).not.toHaveAttribute('aria-pressed');
    expect(tool('Explore')).not.toHaveAttribute('aria-pressed');
    // the dots are in the eye window, not among the helps
    await userEvent.click(screen.getByRole('button', { name: 'What you see' }));
    expect(within(screen.getByRole('dialog', { name: 'What you see' })).getAllByRole('button').map((b) => b.textContent)).toEqual(['Eval bar', 'Move card', 'Dots on the squares a piece can go to']);
  });

  it('S10ak-12: the colour key is gone by his decision; the tour says what each help does', async () => {
    await panel(client());
    await startAs('Full', 'White');
    expect(screen.queryByTestId('board-key')).toBeNull();
    await userEvent.click(screen.getByRole('button', { name: 'How this works' }));
    const tour = within(screen.getByRole('complementary', { name: 'How this works' }));
    expect(tour.getByRole('heading', { name: 'The card' })).toBeInTheDocument();
    expect(tour.getAllByRole('button').map((b) => b.getAttribute('data-tip')).filter(Boolean)).toEqual(expect.arrayContaining(['Hint', 'Threats', 'Move map', 'Square control', 'Explore']));
  });

  it('S10ak-15: Play’s map draws no dots until a piece is clicked, and says so', async () => {
    await panel(client());
    await startAs('Full', 'White');
    await userEvent.click(tool('Move map'));
    await waitFor(() => expect(screen.getByTestId('map-hover')).toHaveTextContent('Click a piece to see its moves graded.'));
    expect(lastBoard().reach).toEqual([]);
    await waitFor(() => expect(lastBoard().events).not.toBeNull());
    act(() => lastBoard().events?.onClick('g1'));
    await waitFor(() => expect(lastBoard().targets.length + lastBoard().reach.length).toBeGreaterThan(0));
  });

  it('S10ak-21: a None game shows no helper, no bar and no Undo; the dots start off', async () => {
    await panel(client());
    await startAs('None', 'White');
    expect(screen.queryByRole('group', { name: 'Help' })).toBeNull();
    expect(screen.queryByTestId('eval-bar')).toBeNull();
    expect(screen.queryByRole('button', { name: /Undo/ })).toBeNull();
    expect(screen.queryByTestId('threat-line')).toBeNull();
    await userEvent.click(screen.getByRole('button', { name: 'What you see' }));
    expect(within(screen.getByRole('dialog', { name: 'What you see' })).getByRole('button', { name: /Dots/ })).toHaveAttribute('aria-pressed', 'false');
  });

  it('S10ak-22: in None the engine’s last move is the tint only; in Full it has its thin arrow too', async () => {
    await panel(client());
    await startAs('None', 'Black');
    await waitFor(() => expect(lastBoard().lastMove).toEqual({ from: 'e2', to: 'e4' }));
    expect(lastBoard().lastArrow).toBeNull();
    expect(lastBoard().arrow).toBeNull();
    await resign();
    await userEvent.click(await screen.findByRole('button', { name: 'Throw it away' }));
    await screen.findByRole('region', { name: 'New game' });
    await startAs('Full', 'Black');
    await waitFor(() => expect(lastBoard().lastArrow).toEqual({ from: 'e2', to: 'e4' }));
    // the arrow of a hint is the other one
    expect(lastBoard().arrow).toBeNull();
  });
});
