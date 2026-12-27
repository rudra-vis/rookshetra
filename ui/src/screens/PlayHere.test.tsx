import { screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { ApiFailure, type PlayStart } from '../api/client';
import { FakeClient, sampleGames, savedSettings } from '../api/fake';
import { boards, lastBoard } from '../board/fakeBoard';
import { renderApp, withOverrides } from '../test-utils';

const client = () => new FakeClient({ settings: savedSettings(), games: sampleGames(12), analysed: true });

beforeEach(() => {
  boards.length = 0;
  window.localStorage.clear();
});

const start = (patch: Partial<PlayStart> = {}): PlayStart => ({ fen: null, color: 'white', level: 9, assist: null, custom: [], clock: 'unlimited', book_line: null, ...patch });

/** Opens game 12 from the list, steps `plies` half-moves in and presses Play from here. */
async function playFromGame12(plies = 2) {
  await userEvent.click(screen.getAllByRole('link', { name: 'Games' })[0] as HTMLElement);
  const list = await screen.findByRole('list', { name: 'Your games' });
  await userEvent.click(within(list).getAllByRole('link', { name: /against/i })[0] as HTMLElement);
  await screen.findByRole('group', { name: 'Moves' });
  await userEvent.keyboard('{Home}');
  for (let i = 0; i < plies; i += 1) {
    await userEvent.click(screen.getByRole('button', { name: 'One move on' }));
  }
  const fen = lastBoard().fen;
  await userEvent.click(screen.getByRole('button', { name: 'Play from here' }));
  return fen;
}

describe('Play from here with a game in progress (Step 10aw)', () => {
  it('S10aw-2: asks first; going back leaves the game as it was, discarding starts from the clicked position', async () => {
    const c = client();
    await c.playNew(start());
    const before = await c.playState();
    renderApp(c, '/');

    await playFromGame12();
    const box = await screen.findByRole('region', { name: 'Your game in progress' });
    expect(box).toHaveTextContent(/You have a game in progress: Stockfish 1320, move 1\./);
    await userEvent.click(within(box).getByRole('button', { name: 'Go back to it' }));
    await screen.findByRole('group', { name: 'Moves' });
    expect((await c.playState())?.moves).toEqual(before?.moves);
    expect(screen.queryByRole('region', { name: 'Your game in progress' })).toBeNull();

    const fen = await playFromGame12();
    await userEvent.click(within(await screen.findByRole('region', { name: 'Your game in progress' })).getByRole('button', { name: 'Discard it and play from here' }));
    const panel = await screen.findByRole('region', { name: 'New game' });
    expect(within(panel).getByTestId('from-position')).toHaveAttribute('data-fen', fen);
    await userEvent.click(within(panel).getByRole('button', { name: 'Start game' }));
    await screen.findByRole('group', { name: 'Moves' });
    expect((await c.playState())?.start_fen).toBe(fen);
  });

  it('S10aw-3: a finished game that is not saved is saved or discarded first', async () => {
    const c = client();
    await c.playNew(start());
    await c.playResign();
    renderApp(c, '/');

    const fen = await playFromGame12();
    const box = await screen.findByRole('region', { name: 'Your game in progress' });
    expect(box).toHaveTextContent(/finished and not saved/);
    expect(within(box).getByRole('button', { name: 'Discard it' })).toBeInTheDocument();
    await userEvent.click(within(box).getByRole('button', { name: 'Save it' }));
    const panel = await screen.findByRole('region', { name: 'New game' });
    expect(c.calls).toContain('playSave');
    expect(within(panel).getByTestId('from-position')).toHaveAttribute('data-fen', fen);
  });

  it('S10aw-4: at a last position with nothing to play, Play from here says why and stays', async () => {
    const note = 'The game ends here in checkmate, so there is nothing to play from this position.';
    const c = client();
    const over = withOverrides(c, { reviewGame: async (id) => ({ ...(await c.reviewGame(id)), final_note: note }) });
    renderApp(over, '/games/12?move=0');
    await screen.findByRole('group', { name: 'Moves' });
    expect(screen.queryByText(note)).toBeNull();
    await userEvent.keyboard('{End}');
    await userEvent.click(screen.getByRole('button', { name: 'Play from here' }));
    expect(await screen.findByText(note)).toBeInTheDocument();
    expect(screen.getByRole('group', { name: 'Moves' })).toBeInTheDocument();
    // one step back there is something to play
    await userEvent.click(screen.getByRole('button', { name: 'One move back' }));
    expect(screen.queryByText(note)).toBeNull();
  });

  it('S10aw-5: the start names the game and the position; the normal start does not', async () => {
    const c = client();
    const asked: PlayStart[] = [];
    const spy = withOverrides(c, {
      playNew: (s) => {
        asked.push(s);
        return c.playNew(s);
      },
    });
    renderApp(spy, '/');
    await playFromGame12(3);
    const panel = await screen.findByRole('region', { name: 'New game' });
    await userEvent.click(within(panel).getByRole('button', { name: 'Start game' }));
    await screen.findByRole('group', { name: 'Moves' });
    expect(asked[0]).toMatchObject({ from_game: 12, from_ply: 3 });
    await c.playDiscard();

    // the normal start is not offered from here: the position is the start, and the page says so
    await c.playDiscard();
    await playFromGame12(3);
    const again = await screen.findByRole('region', { name: 'New game' });
    expect(within(again).getByRole('heading', { name: 'Play on from move 2' })).toBeInTheDocument();
    expect(within(again).queryByRole('radio', { name: 'The normal start' })).toBeNull();
    expect(within(again).queryByRole('button', { name: /^Opening/ })).toBeNull();
    expect(within(again).getByRole('link', { name: 'Back to the review' })).toHaveAttribute('href', '/games/12?move=3');
  });
});

describe('Games played from a game (Step 10aw)', () => {
  it('S10aw-7: the game lists them, marks the move list, and each one links back; the Games row says so', async () => {
    const c = client();
    const sources = await c.reviewGame(12);
    for (const ply of [4, 2, 4]) {
      await c.playNew(start({ fen: sources.moves[ply - 1]?.fen_after ?? null, from_game: 12, from_ply: ply }));
      await c.playResign();
      await c.playSave();
    }
    renderApp(c, '/games/12?move=0');
    await userEvent.click(await screen.findByRole('button', { name: 'More about this game' }));
    await userEvent.click(await screen.findByRole('button', { name: /^Played from this game \(3\)/ }));
    const list = screen.getByRole('list', { name: 'Played from this game' });
    const links = within(list).getAllByRole('link');
    expect(links.map((l) => l.textContent)).toEqual([
      expect.stringMatching(/^Move 1.*you were White.*Stockfish 1320.*you lost/),
      expect.stringMatching(/^Move 2.*you were White/),
      expect.stringMatching(/^Move 2/),
    ]);
    // the moves a game was played from carry a mark, the others do not
    await userEvent.keyboard('{Escape}');
    expect(within(screen.getByRole('group', { name: 'Moves' })).getAllByRole('button', { name: /a game was played from here/ })).toHaveLength(2);
    await userEvent.click(screen.getByRole('button', { name: 'All moves' }));
    const moves = screen.getByRole('region', { name: 'All moves' });
    expect(within(moves).getAllByTestId('played-mark')).toHaveLength(2);
    expect(within(moves).getAllByRole('button', { name: /a game was played from here/ })).toHaveLength(2);
    await userEvent.click(screen.getByRole('button', { name: 'Close the list' }));

    await userEvent.click(screen.getByRole('button', { name: 'More about this game' }));
    await userEvent.click(await screen.findByRole('button', { name: /^Played from this game \(3\)/ }));
    await userEvent.click(within(screen.getByRole('list', { name: 'Played from this game' })).getAllByRole('link')[0] as HTMLElement);
    const from = await screen.findByTestId('played-from');
    expect(from).toHaveTextContent(/^Played from move 1 of .+ vs .+, \d{1,2} \w{3} \d{4}\.$/);
    await userEvent.click(within(from).getByRole('link'));
    await userEvent.click(await screen.findByRole('button', { name: 'More about this game' }));
    await screen.findByRole('button', { name: /^Played from this game \(3\)/ });

    await userEvent.click(within(screen.getByRole('navigation', { name: 'Main' })).getByRole('link', { name: 'Games' }));
    await userEvent.click(await screen.findByRole('button', { name: 'Engine games' }));
    expect((await screen.findAllByText(/^from .+ vs .+, move [12]$/)).length).toBe(3);
  });
});

describe('Download PGN (Step 10aw)', () => {
  it('S10aw-8: the Game menu saves the PGN and says where; a second download gets another name', async () => {
    renderApp(client(), '/games/12');
    const button = await screen.findByRole('button', { name: 'More about this game' });
    expect(screen.queryByRole('button', { name: 'Download PGN' })).toBeNull();
    await userEvent.click(button);
    await userEvent.click(screen.getByRole('button', { name: 'Download PGN' }));
    expect(await screen.findByText(/^Saved to \/home\/ann\/Downloads\/.+-12\.pgn$/)).toBeInTheDocument();
    await userEvent.click(button);
    await userEvent.click(screen.getByRole('button', { name: 'Download PGN' }));
    expect(await screen.findByText(/^Saved to .+-12-2\.pgn$/)).toBeInTheDocument();
  });

  it('S10aw-8: says why when the file cannot be written', async () => {
    const c = client();
    const broken = withOverrides(c, {
      savePgn: () => Promise.reject(new ApiFailure({ code: 'pgn_not_saved', message: 'The PGN could not be saved.' })),
    });
    renderApp(broken, '/games/12');
    await userEvent.click(await screen.findByRole('button', { name: 'More about this game' }));
    await userEvent.click(screen.getByRole('button', { name: 'Download PGN' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('could not be saved');
  });
});

describe('what the step review found (Step 10aw)', () => {
  const flagging = () => new FakeClient({ settings: savedSettings(), games: sampleGames(12), analysed: true, clockStartMs: 3000 });

  for (const button of ['Discard it and play from here', 'Go back to it']) {
    it(`a clock that ran out while the box was up: "${button}" does not throw the finished game away`, async () => {
      const c = flagging();
      await c.playNew(start({ clock: '600+0' }));
      renderApp(c, '/');
      await playFromGame12();
      const box = await screen.findByRole('region', { name: 'Your game in progress' });
      expect(box).toHaveTextContent('You have a game in progress');
      await new Promise((done) => setTimeout(done, 3100));
      await userEvent.click(within(box).getByRole('button', { name: button }));
      expect(await screen.findByRole('button', { name: /^Save( it| the game)?$/ })).toBeVisible();
      expect((await c.playState())?.ended?.by).toBe('Time');
    }, 15_000);
  }

  it('a held drill that cannot be cleared offers to try again', async () => {
    const c = client();
    const drill = (await c.drillsList()).drills[0];
    if (!drill) {
      throw new Error('no drill');
    }
    await c.drillStart({ game_id: drill.game_id, ply: drill.ply, assist: null, custom: [], clock: 'unlimited' });
    let broken = true;
    const flaky = withOverrides(c, {
      playDiscard: () => (broken ? Promise.reject(new ApiFailure({ code: 'storage', message: 'The database did not answer.' })) : c.playDiscard()),
    });
    renderApp(flaky, '/');
    await playFromGame12();
    expect(await screen.findByRole('alert')).toHaveTextContent('The database did not answer.');
    broken = false;
    await userEvent.click(screen.getByRole('button', { name: 'Try again' }));
    expect(await screen.findByRole('region', { name: 'New game' })).toBeVisible();
  });

  it('Escape takes the "Saved to" line away', async () => {
    renderApp(client(), '/');
    await userEvent.click(screen.getAllByRole('link', { name: 'Games' })[0] as HTMLElement);
    const list = await screen.findByRole('list', { name: 'Your games' });
    await userEvent.click(within(list).getAllByRole('link', { name: /against/i })[0] as HTMLElement);
    await userEvent.click(await screen.findByRole('button', { name: 'More about this game' }));
    await userEvent.click(screen.getByRole('button', { name: 'Download PGN' }));
    expect(await screen.findByText(/^Saved to /)).toBeVisible();
    await userEvent.keyboard('{Escape}');
    expect(screen.queryByText(/^Saved to /)).toBeNull();
  });
});
