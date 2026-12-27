import { act, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';
import { ApiFailure, type LessonView, type MapMoveView, type MoveMapView } from '../api/client';
import { FakeClient } from '../api/fake';
import { LESSONS } from '../api/openingSamples';
import { lastBoard } from '../board/fakeBoard';
import { renderApp, withOverrides } from '../test-utils';
import { learnPath } from './Learn';
import { treePath } from './Openings';

const SLOW = { timeout: 4000 };
const ID = 'white:Scotch Game';
const SCOTCH = LESSONS[ID] as LessonView;
/** The lesson with two answers of one move each, so that a whole run is short: 3... exd4 4. Nxd4, then the next one. */
const SHORT: LessonView = { ...SCOTCH, rounds: SCOTCH.rounds.slice(0, 2).map((r) => r.slice(0, 2)) };
const SECOND = SHORT.rounds[1] ?? [];

/** The pretend client with the short lesson; what else a test needs goes into `patch`. */
const short = (base: FakeClient, patch: Parameters<typeof withOverrides>[1] = {}, more: Partial<LessonView> = {}) =>
  withOverrides(base, { lesson: () => Promise.resolve({ ...SHORT, ...more }), ...patch });

/** "Drags" a move on the board once it is the user's turn. */
async function move(uci: string) {
  await waitFor(() => expect(lastBoard().destroyed || lastBoard().input === null).toBe(false), SLOW);
  return act(async () => lastBoard().input?.onMove(uci));
}
const press = (name: string | RegExp) => userEvent.click(screen.getByRole('button', { name }));
const card = () => screen.getByRole('region', { name: 'This lesson' });
/** The opening itself, played by the user as White. */
async function playOpening() {
  for (const uci of ['e2e4', 'g1f3', 'd2d4']) {
    expect(await move(uci)).toBe(true);
  }
}
const mapOf = (...moves: Partial<MapMoveView>[]): MoveMapView => ({
  fen: '',
  depth: 14,
  cached: false,
  moves: moves.map((m) => ({ uci: '', san: '', grade: 'mistake', drop_points: 20, chance_before: 55, chance_after: 35, words: '', fact: null, said: [], why_not: null, ...m })),
});

describe('S10br-14: Learn it', () => {
  it('watches the opening move by move, with who plays each and what it does', async () => {
    renderApp(new FakeClient(), learnPath(ID));
    expect(await screen.findByRole('heading', { name: 'Scotch Game' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: '1 Watch' })).toHaveAttribute('aria-current', 'step');
    // the menu says where the lesson belongs
    expect(within(screen.getByRole('navigation', { name: 'Main' })).getByRole('link', { name: 'Openings' })).toHaveAttribute('aria-current', 'page');
    expect(card()).toHaveTextContent('Watch the opening once, move by move.');
    await press('Next move');
    expect(card()).toHaveTextContent('You play 1. e4. It opens the way for the bishop and the queen and takes space in the centre.');
    await userEvent.keyboard('{ArrowRight}');
    expect(card()).toHaveTextContent('They play 1... e5.');
    // nobody was counted for the moves of the opening itself, only for the answers to it
    expect(card()).not.toHaveTextContent('of 100');
    await userEvent.keyboard('{ArrowRight}{ArrowRight}{ArrowRight}{ArrowRight}');
    expect(card()).toHaveTextContent('They play 3... exd4. It takes the pawn on d4');
    expect(card()).toHaveTextContent(/\d\d of 100 players under 1000 do\./);
    await userEvent.keyboard('{End}');
    expect(card()).toHaveTextContent('That is the opening, and what most players answer. Now play it yourself.');
    await press('Play it');
    expect(screen.getByRole('button', { name: '2 Play it' })).toHaveAttribute('aria-current', 'step');
  });

  it('asks for each move in words, and tells what they played with how many do so', async () => {
    renderApp(short(new FakeClient()), learnPath(ID));
    await screen.findByRole('heading', { name: 'Scotch Game' });
    await press('Skip to playing');
    expect(card()).toHaveTextContent('Your move. Open the way for the bishop and the queen and take space in the centre.');
    // the move itself is not given away
    expect(card()).not.toHaveTextContent('e4');
    await playOpening();
    await waitFor(() => expect(card()).toHaveTextContent('They took: 3... exd4.'), SLOW);
    expect(card()).toHaveTextContent(/\d\d of 100 players under 1000 do\. ?Your move\. Take the pawn back\./);
    expect(card()).toHaveTextContent('Wrong move? It shows you why, and you try again.');
    expect(screen.getByLabelText('your move')).toHaveTextContent('?');
    // the hint names the piece and marks its square
    await press('Give me a hint');
    expect(card()).toHaveTextContent('Your knight on f3 moves.');
    expect(lastBoard().hint).toBe('f3');
    await press('Show me the move');
    expect(card()).toHaveTextContent('Play 4. Nxd4. It takes the pawn on d4');
    expect(lastBoard().arrow).toEqual({ from: 'f3', to: 'd4' });
  });

  it('says why a wrong move is wrong, and that a good one is good too', { timeout: 20_000 }, async () => {
    // the app's own sentence for the player who tried it; the ones for the map name the better move
    const said = [{ text: 'Qxd4 misses Nxd4, which wins a pawn.', show: null, better: true }];
    const why_not = 'It lets them play Nxd4, which takes the queen on d4.';
    const client = short(new FakeClient(), {
      moveMap: () => Promise.resolve(mapOf({ uci: 'd1d4', san: 'Qxd4', grade: 'blunder', said, why_not }, { uci: 'f1c4', san: 'Bc4', grade: 'excellent' })),
    });
    renderApp(client, learnPath(ID));
    await screen.findByRole('heading', { name: 'Scotch Game' });
    await press('Skip to playing');
    await playOpening();
    await waitFor(() => expect(card()).toHaveTextContent('They took: 3... exd4.'), SLOW);
    expect(await move('d1d4')).toBe(false);
    const verdict = await screen.findByTestId('verdict');
    await waitFor(() => expect(verdict).toHaveTextContent('Not 4. Qxd4. It lets them play Nxd4, which takes the queen on d4. Try again.'));
    expect(verdict).not.toHaveTextContent('misses');
    expect(await move('f1c4')).toBe(false);
    await waitFor(() => expect(screen.getByTestId('verdict')).toHaveTextContent('4. Bc4 is a good move too. This lesson plays another one. Try again.'));
    expect(await move('f3d4')).toBe(true);
    expect(screen.queryByTestId('verdict')).toBeNull();
  });

  it('works without the engine: the move is still not the one', async () => {
    const client = short(new FakeClient(), { moveMap: () => Promise.reject(new ApiFailure({ code: 'engine_failed', message: 'No engine.' })) });
    renderApp(client, learnPath(ID));
    await screen.findByRole('heading', { name: 'Scotch Game' });
    await press('Skip to playing');
    expect(await move('d2d4')).toBe(false);
    await waitFor(() => expect(screen.getByTestId('verdict')).toHaveTextContent('Not 1. d4. Try again.'));
  });

  it('goes back for the next answer, then plays it all from memory and saves it once', { timeout: 20_000 }, async () => {
    const client = new FakeClient();
    renderApp(short(client), learnPath(ID));
    await screen.findByRole('heading', { name: 'Scotch Game' });
    await press('Skip to playing');
    await playOpening();
    await move('f3d4');
    expect(card()).toHaveTextContent('Good. 1 more answer to go: the board goes back to 3. d4, and they play something else.');
    await press('The next answer');
    expect(card()).toHaveTextContent('Back to 3. d4. This time they play something else.');
    await waitFor(() => expect(card()).toHaveTextContent(`This time they ${SECOND[0]?.san.includes('x') ? 'took' : 'played'}: 3... ${SECOND[0]?.san ?? ''}.`), SLOW);
    await move(SECOND[1]?.uci ?? '');
    expect(card()).toHaveTextContent('Good, you played it all. Now the same from memory: no help, and wrong moves count.');
    expect(client.lessonRuns).toEqual([]);

    await press('From memory');
    expect(card()).toHaveTextContent('Your move.');
    expect(card()).not.toHaveTextContent('Open the way');
    expect(card()).toHaveTextContent('Wrong moves so far: 0. Asking for the move counts as one.');
    expect(screen.queryByRole('button', { name: 'Give me a hint' })).toBeNull();
    expect(await move('d2d4')).toBe(false);
    await waitFor(() => expect(screen.getByTestId('verdict')).toHaveTextContent('Not 1. d4.'));
    await playOpening();
    await move('f3d4');
    await press('The next answer');
    await move(SECOND[1]?.uci ?? '');
    expect(await screen.findByText('Done, with 1 wrong move.')).toBeInTheDocument();
    expect(await screen.findByText('The opening comes back on 18 Nov 2026.')).toBeInTheDocument();
    expect(client.lessonRuns).toEqual([{ id: ID, misses: 1 }]);
    expect(screen.getByRole('link', { name: 'Back to the opening' })).toHaveAttribute('href', treePath('Scotch Game', 'white'));
  });

  it('an opening that is back today starts from memory; one learned again starts from the beginning', async () => {
    const due = renderApp(new FakeClient({ learned: 'due' }), learnPath(ID));
    expect(await screen.findByRole('button', { name: '3 From memory' })).toHaveAttribute('aria-current', 'step');
    due.unmount();
    renderApp(new FakeClient({ learned: 'later' }), learnPath(ID));
    expect(await screen.findByRole('button', { name: '1 Watch' })).toHaveAttribute('aria-current', 'step');
  });

  it('says when a save fails and tries it again, and that a run before its day was practice', { timeout: 20_000 }, async () => {
    const client = new FakeClient({ learned: 'later' });
    let attempts = 0;
    const one = short(
      client,
      {
        finishLesson: (id, misses) => {
          attempts += 1;
          return attempts === 1 ? Promise.reject(new ApiFailure({ code: 'store_failed', message: 'The database is locked.' })) : client.finishLesson(id, misses);
        },
      },
      { rounds: [] },
    );
    renderApp(one, learnPath(ID));
    await userEvent.click(await screen.findByRole('button', { name: '3 From memory' }));
    await playOpening();
    expect(await screen.findByText('Every move from memory.')).toBeInTheDocument();
    expect(await screen.findByRole('alert')).toHaveTextContent('database is locked');
    await press('Try again');
    expect(await screen.findByText('This was practice. The opening comes back on 20 Nov 2026, as before.')).toBeInTheDocument();
  });

  it('looks back with the arrows without playing, and takes a typed move', async () => {
    renderApp(short(new FakeClient()), learnPath(ID));
    await screen.findByRole('heading', { name: 'Scotch Game' });
    await press('Skip to playing');
    await waitFor(() => expect(screen.getByRole('button', { name: 'Type a move' })).toBeInTheDocument());
    await press('Type a move');
    await userEvent.type(screen.getByRole('textbox', { name: 'Your move' }), 'e9{Enter}');
    expect(card()).toHaveTextContent('That is not a legal move here.');
    await userEvent.clear(screen.getByRole('textbox', { name: 'Your move' }));
    await userEvent.type(screen.getByRole('textbox', { name: 'Your move' }), 'e4{Enter}');
    await waitFor(() => expect(card()).toHaveTextContent('They played: 1... e5.'), SLOW);
    act(() => (document.activeElement as HTMLElement).blur());
    await userEvent.keyboard('{ArrowLeft}');
    expect(card()).toHaveTextContent('You are looking back.');
    expect(screen.getByRole('img', { name: 'Position after 1. e4' })).toBeInTheDocument();
    await userEvent.keyboard('{ArrowRight}');
    expect(card()).toHaveTextContent('Your move.');
  });

  it('says it is loading, and what is wrong with an address of no opening', async () => {
    const waiting = renderApp(new FakeClient({ hang: ['lesson'] }), learnPath(ID));
    expect(screen.getByRole('status')).toHaveTextContent('Loading this lesson…');
    waiting.unmount();
    renderApp(new FakeClient(), learnPath('white:No Such Opening'));
    expect(await screen.findByRole('alert')).toHaveTextContent('The book has no opening with that name.');
    expect(screen.getByRole('link', { name: 'Back to your openings' })).toHaveAttribute('href', '/openings');
  });

  it('explains its three parts', async () => {
    renderApp(new FakeClient(), learnPath(ID));
    await userEvent.click(await screen.findByRole('button', { name: 'How this works' }));
    const tour = screen.getByRole('complementary', { name: 'How this works' });
    expect(within(tour).getByRole('heading', { name: 'Watch' })).toBeInTheDocument();
    await userEvent.click(within(tour).getByRole('button', { name: 'Next' }));
    expect(within(tour).getByRole('heading', { name: 'Play it' })).toBeInTheDocument();
  });
});
