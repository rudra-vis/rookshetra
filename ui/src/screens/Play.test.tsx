import { act, cleanup, fireEvent, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { FakeClient, sampleGames, savedSettings } from '../api/fake';
import { START_FEN } from '../api/fixtures';
import { boards, lastBoard } from '../board/fakeBoard';
import { renderApp, resign, withOverrides } from '../test-utils';

const client = (options: ConstructorParameters<typeof FakeClient>[0] = {}) => new FakeClient({ settings: savedSettings(), games: sampleGames(12), analysed: true, ...options });

async function start(route = '/play', c: FakeClient = client()) {
  renderApp(c, route);
  // the page before a game, or the game itself when one is already running
  await waitFor(() => expect(screen.queryByRole('heading', { name: 'Pick your opponent' }) ?? screen.queryByRole('group', { name: 'Moves' })).not.toBeNull());
  return c;
}
const begin = async () => {
  await userEvent.click(await screen.findByRole('button', { name: 'Start game' }));
  await screen.findByRole('group', { name: 'Moves' });
};
const drag = async (uci: string) => {
  await waitFor(() => expect(lastBoard().input).not.toBeNull());
  let kept = false;
  await act(async () => {
    kept = (await lastBoard().input?.onMove(uci)) ?? false;
  });
  return kept;
};
/** The moves of the game, as the buttons of the move line show them ("f3", "e5"). */
const moves = () => within(screen.getByRole('group', { name: 'Moves' })).queryAllByRole('button').map((b) => b.textContent);

beforeEach(() => {
  boards.length = 0;
});

/** Step 10aj's engine, chosen in Settings. */
const aj = () => ({ settings: { ...savedSettings(), human_engine: '10aj' } });

describe('Play the engine (Step 10k)', () => {
  it('S10bh-8: the bot window has a line for each speed, and a button only where a bot can be made', async () => {
    await start('/play', client({ bots: ['mixed'] }));
    await userEvent.click(screen.getByRole('button', { name: /Natural/ }));
    const lines = within(within(screen.getByRole('dialog', { name: 'Bot' })).getByRole('list', { name: 'Your bots' })).getAllByRole('listitem');
    // S10bp-3: a green or a red square (with its word), the speed, how far it is, and who plays instead
    expect(lines.map((l) => [within(l).getByRole('img').getAttribute('aria-label'), l.querySelector('b')?.textContent, l.querySelector('p')?.firstChild?.textContent, l.querySelector('p span')?.textContent ?? null])).toEqual([
      ['Not made', 'Bullet', '7 of 100 games', 'All-speeds bot plays instead'],
      ['Not made', 'Blitz', '8 of 100 games', 'All-speeds bot plays instead'],
      ['Not made', 'Rapid', 'You have enough games', 'All-speeds bot plays instead'],
      ['Not made', 'Classical', '0 of 100 games', 'All-speeds bot plays instead'],
      ['Made', 'All speeds', 'From your last 100 games, 23 Dec 2026', null],
    ]);
    expect(lines.map((l) => within(l).getByRole('img').className)).toEqual(['no', 'no', 'no', 'no', 'yes']);
    expect(lines.map((l) => within(l).queryByRole('button')?.textContent ?? null)).toEqual([null, null, 'Make it', null, null]);
  });

  it('S10bh-8: Make it shows how far it is in place of its button, then the line says it is made and the others follow', async () => {
    const c = client({ bots: ['mixed'] });
    await start('/play', c);
    await userEvent.click(screen.getByRole('button', { name: /Natural/ }));
    const window = within(screen.getByRole('dialog', { name: 'Bot' }));
    await userEvent.click(window.getByRole('button', { name: 'Make it: Rapid' }));
    expect(await window.findByRole('progressbar', { name: 'Progress' })).toHaveAttribute('max', '3');
    expect(window.queryByRole('button', { name: 'Make it: Rapid' })).toBeNull();
    expect(c.calls).toContain('humanRemake:rapid');
    expect(await window.findByText('Your Rapid bot is made: 3 positions, 3 searched now.', {}, { timeout: 5000 })).toBeInTheDocument();
    const row = (speed: string) => window.getAllByRole('listitem').find((l) => l.dataset.speed === speed);
    expect(row('rapid')).toHaveTextContent('From your last 100 games, 23 Dec 2026');
    expect(within(row('rapid') as HTMLElement).getByRole('img', { name: 'Made' })).toBeInTheDocument();
    expect(row('blitz')).toHaveTextContent('8 of 100 games');
    expect(row('blitz')).toHaveTextContent('Rapid bot plays instead');
    expect(row('mixed')).toBeUndefined();
  });

  it('S10bh-8: before the positions are counted it says it reads the games, not "0 of 0"', async () => {
    const remake = { state: 'running', done: 0, total: 0, searched: 0, message: null, speed: 'rapid' };
    const bots = [{ speed: 'rapid', name: 'Rapid', ready: false, text: 'You have enough games', instead: 'All-speeds bot plays instead', button: 'Make it' }];
    await start('/play', client({ human: { remake, bots } }));
    await userEvent.click(screen.getByRole('button', { name: /Natural/ }));
    const window = within(screen.getByRole('dialog', { name: 'Bot' }));
    expect(window.getByRole('status')).toHaveTextContent('Reading your games');
    expect(window.queryByText(/0 of 0/)).toBeNull();
  });

  it('S10bh-8: while one bot is made no other can be', async () => {
    const remake = { state: 'running', done: 5, total: 90, searched: 5, message: null, speed: 'blitz' };
    const bots = [
      { speed: 'blitz', name: 'Blitz', ready: false, text: 'You have enough games', instead: 'All-speeds bot plays instead', button: 'Make it' },
      { speed: 'rapid', name: 'Rapid', ready: false, text: 'You have enough games', instead: 'All-speeds bot plays instead', button: 'Make it' },
    ];
    await start('/play', client({ human: { remake, bots } }));
    await userEvent.click(screen.getByRole('button', { name: /Natural/ }));
    const window = within(screen.getByRole('dialog', { name: 'Bot' }));
    expect(window.getByText('5 of 90 positions')).toBeInTheDocument();
    expect(window.getByRole('button', { name: 'Make it: Rapid' })).toBeDisabled();
    expect(window.queryByRole('button', { name: 'Make it: Blitz' })).toBeNull();
  });

  it('S10bh-9: the picked clock says before Start which bot plays, and why; Stockfish says nothing', async () => {
    await start('/play', client({ bots: ['rapid'] }));
    expect(screen.getByTestId('plays')).toHaveTextContent('Plays your Rapid bot.');
    const pickTime = async (name: string) => {
      await userEvent.click(screen.getByRole('button', { name: /^Time/ }));
      await userEvent.click(within(screen.getByRole('dialog', { name: 'Time' })).getByRole('button', { name }));
    };
    await pickTime('5 min');
    expect(screen.getByTestId('plays')).toHaveTextContent('Plays your Rapid bot: only 8 of 100 blitz games so far.');
    await pickTime('No clock');
    expect(screen.getByTestId('plays')).toHaveTextContent('Plays your Rapid bot: most of your games are rapid.');
    await userEvent.keyboard('{Escape}');
    await userEvent.click(within(screen.getByRole('region', { name: 'Opponents' })).getByRole('button', { name: 'Stockfish' }));
    expect(screen.queryByTestId('plays')).toBeNull();
  });

  it('S10bh-10: in the game the name says which bot plays', async () => {
    await start('/play', client({ bots: ['rapid'] }));
    await begin();
    expect(await screen.findByTestId('opponent')).toHaveTextContent(/Mid.*Rapid bot · Natural/);
  });

  it('S10aj-25: four opponents, one picked, one plain line each; Stockfish is one opponent with a slider over its eight strengths', async () => {
    await start('/play', client(aj()));
    const foes = within(screen.getByRole('region', { name: 'Opponents' }));
    expect(foes.getAllByRole('button').filter((b) => b.closest('h2')).map((b) => b.textContent)).toEqual(['Easy', 'Mid', 'Best', 'Stockfish']);
    // Mid is picked, as the suggestion says, and nothing says "(suggested)"
    expect(foes.getByRole('button', { name: 'Mid' })).toHaveAttribute('aria-pressed', 'true');
    expect(screen.queryByText(/suggested/)).toBeNull();
    // the app's own profile is not yours: "a weaker opponent", not "your weaker opponents"
    expect(foes.getByText('Plays like a weaker opponent.')).toBeInTheDocument();
    expect(foes.getByText('Plays like a middle opponent.')).toBeInTheDocument();
    expect(foes.getByText('Plays like a stronger opponent.')).toBeInTheDocument();
    expect(foes.getByText('The chess engine, held to a rating you pick.')).toBeInTheDocument();
    // the slider belongs to Stockfish and shows up when it is picked
    expect(foes.queryByRole('slider')).toBeNull();
    await userEvent.click(foes.getByRole('button', { name: 'Stockfish' }));
    const slider = foes.getByRole('slider', { name: 'Stockfish rating' });
    expect(slider).toHaveAttribute('max', '7');
    expect(slider).toHaveAttribute('aria-valuetext', 'Stockfish 1320');
    fireEvent.change(slider, { target: { value: '5' } });
    expect(slider).toHaveAttribute('aria-valuetext', 'Stockfish 2400');
    expect(foes.getByText('2400')).toBeInTheDocument();
  });

  it('S10ax-1: under each opponent his score; only what is above 0; the last game; "Not played yet"', async () => {
    const c = client();
    renderApp(c, '/play');
    await screen.findByRole('heading', { name: 'Pick your opponent' });
    expect(screen.getAllByText('Not played yet')).toHaveLength(4);
    for (const [level, color] of [[18, 'white'], [9, 'white']] as const) {
      await c.playNew({ fen: null, color, level, assist: null, custom: [], clock: null, book_line: null });
      await c.playResign();
      await c.playSave();
    }
    cleanup();
    renderApp(c, '/play');
    await screen.findByRole('heading', { name: 'Pick your opponent' });
    const mid = within(screen.getByRole('region', { name: 'Mid' }));
    expect(mid.getByText('lost').parentElement).toHaveTextContent('1 lost');
    expect(mid.queryByText('won')).toBeNull();
    expect(mid.queryByText('drawn')).toBeNull();
    expect(mid.getByText(/^Last: lost · \d{1,2} \w{3} \d{4}$/)).toBeInTheDocument();
    // Stockfish counts all its strengths together and names the one of the last game
    expect(within(screen.getByRole('region', { name: 'Stockfish' })).getByText(/^Last: lost at 1320 · /)).toBeInTheDocument();
    expect(within(screen.getByRole('region', { name: 'Easy' })).getByText('Not played yet')).toBeInTheDocument();
  });

  it('S10aj-25: Remake shows a progress bar that fills, then says the profile is made and the lines say "your"', async () => {
    const c = client(aj());
    await start('/play', c);
    await userEvent.click(screen.getByRole('button', { name: /Natural/ }));
    const window = within(screen.getByRole('dialog', { name: 'Bot' }));
    await userEvent.click(window.getByRole('button', { name: /^Remake/ }));
    const bar = await screen.findByRole('progressbar', { name: 'Progress' });
    expect(bar).toHaveAttribute('max', '3');
    // the progress takes the place of the button
    expect(window.queryByRole('button', { name: /^Remake/ })).toBeNull();
    await waitFor(() => expect(window.getByRole('status')).toHaveTextContent('Your profile is made: 3 positions'), { timeout: 5000 });
    await waitFor(() => expect(screen.getByText('Plays like your weaker opponents.')).toBeInTheDocument());
    expect(window.getByRole('listitem')).toHaveTextContent('play like the opponents in your last 50 analysed games');
    expect(window.getByRole('button', { name: /^Remake/ })).toBeEnabled();
    expect(c.calls).toContain('humanRemake:mixed');
  });

  it('S10aj-25: with fewer than 50 analysed games there is no Remake and the note says how many there are', async () => {
    await start('/play', client({ ...aj(), human: { can_remake: false, games: 12, note: 'Easy, Mid and Best use the profile that ships with the app, because your own needs 50 analysed games and you have 12.' } }));
    await userEvent.click(screen.getByRole('button', { name: /Natural/ }));
    const window = within(screen.getByRole('dialog', { name: 'Bot' }));
    expect(window.queryByRole('button', { name: /^Remake/ })).toBeNull();
    expect(window.getByRole('listitem')).toHaveTextContent('you have 12');
  });

  it('S10ax-2: the engine\'s pace is off by itself without a clock, on with one, and the Time window switches it', async () => {
    const c = client();
    await start('/play', c);
    // 30 min is the clock used first: the engine takes its time
    const time = screen.getByRole('button', { name: /Time · the engine takes its time/ });
    await userEvent.click(time);
    const window = within(screen.getByRole('dialog', { name: 'Time' }));
    await userEvent.click(window.getByRole('button', { name: 'No clock' }));
    // No clock keeps the window open, so the switch is at hand; it says it answers at once
    expect(screen.getByRole('button', { name: /Time · the engine answers at once/ })).toHaveTextContent('No clock');
    const pace = window.getByRole('switch', { name: /The engine takes its time/ });
    expect(pace).toHaveAttribute('aria-checked', 'false');
    await userEvent.click(pace);
    expect(screen.getByRole('button', { name: /Time · the engine takes its time/ })).toHaveTextContent('No clock');
    await userEvent.keyboard('{Escape}');
    await userEvent.click(screen.getByRole('button', { name: 'Start game' }));
    await screen.findByRole('group', { name: 'Moves' });
    expect((await c.playState())?.pace).toBe(true);
  });

  it('S10ax-3: Stockfish has no pace switch', async () => {
    await start('/play', client());
    await userEvent.click(screen.getByRole('button', { name: 'Stockfish' }));
    await userEvent.click(screen.getByRole('button', { name: /^Time/ }));
    expect(within(screen.getByRole('dialog', { name: 'Time' })).queryByRole('switch')).toBeNull();
  });

  it('S10k-2: a game from the normal start: his move, the engine\'s reply, a mate, Save', async () => {
    const c = await start();
    await begin();
    await waitFor(() => expect(lastBoard().fen).toBe(START_FEN));
    expect(screen.getByRole('heading', { name: 'Your move' })).toBeInTheDocument();
    expect(await drag('f2f3')).toBe(true);
    await waitFor(() => expect(moves()).toEqual(['f3', 'e5']));
    expect(lastBoard().fen).toBe('rnbqkbnr/pppp1ppp/8/4p3/8/5P2/PPPPP1PP/RNBQKBNR w KQkq - 0 2');
    expect(lastBoard().lastArrow).toEqual({ from: 'e7', to: 'e5' });
    expect(await drag('g2g4')).toBe(true);
    expect(await screen.findByRole('heading', { name: 'You lost' })).toBeInTheDocument();
    expect(screen.getByText('By checkmate (0-1), against Mid.')).toBeInTheDocument();
    expect(moves()).toEqual(['f3', 'e5', 'g4', 'Qh4#']);
    // the game is over: Save or Discard, no Resign
    expect(screen.queryByRole('button', { name: 'Resign' })).toBeNull();
    await userEvent.click(screen.getByRole('button', { name: 'Save the game' }));
    const saved = await screen.findByText(/Saved\./);
    expect(saved.parentElement).toHaveTextContent('Review it');
    expect(screen.getByRole('link', { name: 'Review it' })).toHaveAttribute('href', '/games/3000');
    expect(c.calls).toContain('playSave');
    // the panel is back for the next game
    expect(screen.getByRole('region', { name: 'New game' })).toBeInTheDocument();
  });

  it('S10aj-16: while the engine thinks for a long time his move is on the board and in the list, and the reply comes after', async () => {
    await start('/play', client({ thinkMs: 1200 }));
    await begin();
    await waitFor(() => expect(lastBoard().fen).toBe(START_FEN));
    // the move is sent and not waited for: the reply takes more than a second
    await waitFor(() => expect(lastBoard().input).not.toBeNull());
    act(() => {
      void lastBoard().input?.onMove('f2f3');
    });
    // the reply is not there yet, but his move is, and the engine is to move
    await waitFor(() => expect(moves()).toEqual(['f3']), { timeout: 3000 });
    expect(within(screen.getByTestId('opponent')).getByText('thinking…')).toBeInTheDocument();
    await waitFor(() => expect(moves()).toEqual(['f3', 'e5']), { timeout: 4000 });
    // his turn again: the engine stopped thinking and the board takes a move. The card's heading is
    // not asked: it reads "Your move" only until the grade of f3 arrives (B-274)
    await waitFor(() => expect(within(screen.getByTestId('opponent')).queryByText('thinking…')).toBeNull());
    await waitFor(() => expect(lastBoard().input).not.toBeNull());
  });

  it('S10k-3: as Black the engine moves first and the board is seen from Black\'s side', async () => {
    await start();
    await userEvent.click(screen.getByRole('button', { name: 'Black' }));
    await begin();
    await waitFor(() => expect(moves()).toEqual(['e4']));
    expect(lastBoard().orientation).toBe('black');
    expect(lastBoard().lastArrow).toEqual({ from: 'e2', to: 'e4' });
    expect(await drag('e7e5')).toBe(true);
    await waitFor(() => expect(moves()).toEqual(['e4', 'e5', 'Nf3']));
  });

  it('S10k-4: a move the backend refuses is told and the piece goes back', async () => {
    await start();
    await begin();
    await waitFor(() => expect(lastBoard().input).not.toBeNull());
    expect(await drag('e2e5')).toBe(false);
    expect(await screen.findByRole('alert')).toHaveTextContent('e2e5 is not a legal move');
    expect(moves()).toEqual([]);
  });

  it('S10k-5: Resign ends the game at once with a loss, and Discard throws it away', async () => {
    const c = await start();
    await begin();
    await resign();
    expect(await screen.findByRole('heading', { name: 'You lost' })).toBeInTheDocument();
    expect(screen.getByText(/By resignation \(0-1\)/)).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Throw it away' }));
    await screen.findByRole('region', { name: 'New game' });
    expect(c.calls).toContain('playDiscard');
    expect(c.calls).not.toContain('playSave');
  });

  it('S10k-6: a game in progress is there when the screen opens again', async () => {
    const c = client();
    await c.playNew({ fen: null, color: 'white', level: 12, assist: null, custom: [], clock: null, book_line: null });
    await start('/play', c);
    // no panel: the live game is shown, with its level
    expect(screen.queryByRole('region', { name: 'New game' })).toBeNull();
    expect(screen.getByText('You play White')).toBeInTheDocument();
    expect(screen.getByText(/Against Stockfish 1900/)).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Resign' })).toBeInTheDocument();
  });

  it('S10k-7: Play from here opens the panel on the position and the side you came from', async () => {
    const c = client();
    renderApp(c, '/games/10?move=2');
    await screen.findByRole('group', { name: 'Moves' });
    // the board is drawn by an effect: once it is there the key listener is too (B-111)
    await waitFor(() => expect(boards.length).toBeGreaterThan(0));
    fireEvent.keyDown(window, { key: 'p' });
    await screen.findByRole('heading', { name: 'Play on from move 2' });
    const panel = screen.getByRole('region', { name: 'New game' });
    // the position and the side he came from: no choice of where to start, no opening
    expect(within(panel).getByTestId('from-position')).toBeInTheDocument();
    expect(within(panel).getByRole('button', { name: 'White' })).toHaveAttribute('aria-pressed', 'true');
    expect(within(panel).queryByRole('button', { name: /^Opening/ })).toBeNull();
    expect(within(panel).queryByRole('button', { name: /Book help/ })).toBeNull();
    await userEvent.click(within(panel).getByRole('button', { name: 'Start game' }));
    await waitFor(() => expect(c.calls.some((x) => x.startsWith('playNew:white:18:rnbqkbnr/pppp1ppp/8/4p3/4P3/8/PPPP1PPP/RNBQKBNR'))).toBe(true));
  });

  it('S10k-8: the review card has a Play from here button', async () => {
    renderApp(client(), '/games/10?move=2');
    await userEvent.click(await screen.findByRole('button', { name: 'Play from here' }));
    expect(await screen.findByRole('heading', { name: 'Play on from move 2' })).toBeInTheDocument();
  });

  it('S10k-9: a failure to start says why', async () => {
    const c = withOverrides(client(), { playNew: () => Promise.reject(new Error('The level must be from 1 to 16.')) });
    await start('/play', c as FakeClient);
    await userEvent.click(await screen.findByRole('button', { name: 'Start game' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('The level must be from 1 to 16.');
    expect(screen.getByRole('region', { name: 'New game' })).toBeInTheDocument();
  });

  it('S10k-10: when the engine could not answer the game says so and Try again asks it once more', async () => {
    const c = client();
    await c.playNew({ fen: null, color: 'black', level: 9, assist: null, custom: [], clock: null, book_line: null });
    // a game the fake engine cannot answer: it is Black's game from a position with no scripted reply
    const base = await c.playState();
    expect(base?.my_turn).toBe(true);
    const broken = withOverrides(c, {
      playState: () => Promise.resolve(base && { ...base, my_turn: false, legal: [], problem: 'The chess engine (Stockfish) was not found.' }),
    });
    await start('/play', broken as FakeClient);
    expect(screen.getByRole('alert')).toHaveTextContent('Stockfish) was not found');
    await userEvent.click(screen.getByRole('button', { name: 'Try again' }));
    await waitFor(() => expect(c.calls).toContain('playEngineMove'));
  });

  it('S10k-11: three wins in a row say which level is next', async () => {
    await start('/play', client({ playSuggestion: { level: 19, label: 'Best', next_after_wins: 19, next_label: 'Best' } }));
    // the next opponent says it, and the level used last is the one picked
    expect(within(screen.getByRole('region', { name: 'Best' })).getByText('Three wins in a row: Best is next.')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Best' })).toHaveAttribute('aria-pressed', 'true');
  });

  it('S10k-12: saved games are their own view, Engine games, and are not in My games', async () => {
    const c = client();
    await c.playNew({ fen: null, color: 'white', level: 9, assist: null, custom: [], clock: null, book_line: null });
    await c.playResign();
    await c.playSave();
    renderApp(c, '/games');
    await screen.findByRole('button', { name: 'Engine games' });
    expect(screen.getByRole('button', { name: 'My games' })).toHaveAttribute('aria-pressed', 'true');
    expect(screen.queryByText('Vs engine')).toBeNull();
    await userEvent.click(screen.getByRole('button', { name: 'Engine games' }));
    expect(await screen.findByRole('heading', { name: 'Engine games' })).toBeInTheDocument();
    expect(await screen.findByText('Vs engine')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Engine games' })).toHaveAttribute('aria-pressed', 'true');
    // the address carries the view
    await userEvent.click(screen.getByRole('button', { name: 'My games' }));
    await waitFor(() => expect(screen.queryByText('Vs engine')).toBeNull());
  });
});

describe('Board feel on the Play screen (Step 10ag)', () => {
  const view = () => screen.queryByTestId('looking-back');
  const moveButton = (name: string) => within(screen.getByRole('group', { name: 'Moves' })).getByRole('button', { name });
  const F3 = 'rnbqkbnr/pppppppp/8/8/8/5P2/PPPPP1PP/RNBQKBNR b KQkq - 0 1';
  const AFTER_E5 = 'rnbqkbnr/pppp1ppp/8/4p3/8/5P2/PPPPP1PP/RNBQKBNR w KQkq - 0 2';
  const oneMove = async (c: FakeClient = client()) => {
    await start('/play', c);
    await begin();
    expect(await drag('f2f3')).toBe(true);
    await waitFor(() => expect(moves()).toHaveLength(2));
    return c;
  };

  it('S10ag-5: the board gets the setting for the legal-move dots', async () => {
    await oneMove(client({ settings: { ...savedSettings(), show_legal_moves: false } }));
    await waitFor(() => expect(lastBoard().input?.showDots).toBe(false));
  });

  it('S10ag-5: dots are on when the setting is on', async () => {
    await oneMove();
    await waitFor(() => expect(lastBoard().input?.showDots).toBe(true));
  });

  it('S10ag-6: the last move is tinted next to the engine\'s arrow', async () => {
    await oneMove();
    expect(lastBoard().lastMove).toEqual({ from: 'e7', to: 'e5' });
    expect(lastBoard().lastArrow).toEqual({ from: 'e7', to: 'e5' });
  });

  it('S10ag-8: clicking a move shows that position, takes no move, and End returns', async () => {
    await oneMove();
    await userEvent.click(moveButton('f3'));
    expect(view()).toHaveTextContent('Looking at move 1 · End to return');
    expect(lastBoard().fen).toBe(F3);
    expect(lastBoard().input).toBeNull();
    expect(lastBoard().lastMove).toEqual({ from: 'f2', to: 'f3' });
    expect(lastBoard().lastArrow).toBeNull();
    expect(moveButton('f3')).toHaveAttribute('aria-current', 'step');
    fireEvent.keyDown(window, { key: 'End' });
    expect(view()).toBeNull();
    expect(lastBoard().fen).toBe(AFTER_E5);
    await waitFor(() => expect(lastBoard().input).not.toBeNull());
  });

  it('S10ag-8: the last move is the live position, and Left, Right and Home step through the game', async () => {
    await oneMove();
    await userEvent.click(moveButton('e5'));
    expect(view()).toBeNull();
    fireEvent.keyDown(window, { key: 'ArrowLeft' });
    expect(view()).toHaveTextContent('Looking at move 1 · End to return');
    expect(lastBoard().fen).toBe(F3);
    fireEvent.keyDown(window, { key: 'Home' });
    expect(view()).toHaveTextContent('Looking at the start · End to return');
    expect(lastBoard().fen).toBe(START_FEN);
    expect(lastBoard().lastMove).toBeNull();
    fireEvent.keyDown(window, { key: 'ArrowLeft' });
    expect(lastBoard().fen).toBe(START_FEN);
    fireEvent.keyDown(window, { key: 'ArrowRight' });
    fireEvent.keyDown(window, { key: 'ArrowRight' });
    expect(view()).toBeNull();
    expect(lastBoard().fen).toBe(AFTER_E5);
    // Right at the live position stays there
    fireEvent.keyDown(window, { key: 'ArrowRight' });
    expect(view()).toBeNull();
  });

  it('S10ag-9: a reply that comes while he looks back leaves his view alone and is marked', async () => {
    const good = client();
    let answer: () => void = () => undefined;
    let held = false;
    const c: FakeClient = withOverrides(good, {
      playMove: async (uci) => {
        if (held) {
          await new Promise<void>((resolve) => {
            answer = resolve;
          });
        }
        // the override's own object holds the live game (it reads everything else from `good`)
        return good.playMove.call(c, uci);
      },
    }) as FakeClient;
    await start('/play', c);
    await begin();
    expect(await drag('f2f3')).toBe(true);
    await waitFor(() => expect(moves()).toHaveLength(2));
    held = true;
    await waitFor(() => expect(lastBoard().input).not.toBeNull());
    let pending: unknown;
    act(() => {
      pending = lastBoard().input?.onMove('g2g4');
    });
    await userEvent.click(moveButton('f3'));
    expect(lastBoard().fen).toBe(F3);
    await act(async () => {
      answer();
      await pending;
    });
    await waitFor(() => expect(moves()).toHaveLength(4));
    expect(lastBoard().fen).toBe(F3);
    expect(view()).toHaveTextContent('Looking at move 1');
    expect(moveButton('Qh4#, new')).toHaveAttribute('data-new', 'true');
    fireEvent.keyDown(window, { key: 'End' });
    expect(within(screen.getByRole('group', { name: 'Moves' })).queryByRole('button', { name: /new/ })).toBeNull();
  });
});

describe('Assist levels on the Play screen (Step 10af)', () => {
  const group = (name: string) => within(screen.getByRole('group', { name: 'Assist' })).getByRole('button', { name });
  const tile = (name: string) => within(screen.getByRole('group', { name: 'What is on' })).getByRole('button', { name: new RegExp(`^${name}`) });
  const help = () => screen.getByRole('group', { name: 'Help' });
  /** The eye's window: the bar, the card and the dots can be hidden. */
  const eye = async (name: string | RegExp) => {
    await userEvent.click(screen.getByRole('button', { name: 'What you see' }));
    await userEvent.click(within(screen.getByRole('dialog', { name: 'What you see' })).getByRole('button', { name }));
    await userEvent.keyboard('{Escape}');
  };
  const helpButton = (name: RegExp | string) => within(help()).getByRole('button', { name });
  const beginAs = async (level: string, c: FakeClient = client()) => {
    await start('/play', c);
    await userEvent.click(group(level));
    await begin();
    return c;
  };
  const move = async (uci: string) => {
    expect(await drag(uci)).toBe(true);
    await waitFor(() => expect(lastBoard().input).not.toBeNull());
  };
  /** The move card is the grade of his last move as the card's heading. */
  const card = () => screen.queryByRole('heading', { name: /^(Brilliant|Great|Best|Excellent|Good|Book|Inaccuracy|Mistake|Miss|Blunder)$/ });

  it('S10af-19: five levels, Full the first time, and eight tiles that show what is on', async () => {
    await start();
    for (const name of ['Full', 'Coach', 'Light', 'None', 'Custom']) {
      expect(group(name)).toBeInTheDocument();
    }
    expect(group('Full')).toHaveAttribute('aria-pressed', 'true');
    const names = ['Eval bar', 'Move card', 'Hint', 'Threats', 'Move map', 'Control', 'Undo', 'Book help'];
    for (const name of names) {
      expect(tile(name)).toHaveAttribute('aria-pressed', 'true');
    }
    // each level lights its own tiles
    await userEvent.click(group('Coach'));
    expect(names.filter((n) => tile(n).getAttribute('aria-pressed') === 'true')).toEqual(['Move card', 'Threats', 'Control', 'Undo', 'Book help']);
    await userEvent.click(group('Light'));
    expect(names.filter((n) => tile(n).getAttribute('aria-pressed') === 'true')).toEqual(['Move card']);
    await userEvent.click(group('None'));
    expect(names.filter((n) => tile(n).getAttribute('aria-pressed') === 'true')).toEqual([]);
    // a press on a tile switches that one help, and the level becomes Custom
    await userEvent.click(tile('Hint'));
    expect(group('Custom')).toHaveAttribute('aria-pressed', 'true');
    expect(names.filter((n) => tile(n).getAttribute('aria-pressed') === 'true')).toEqual(['Hint']);
    // switching it off again is None; the sentence about when the level is fixed is there
    await userEvent.click(tile('Hint'));
    expect(group('None')).toHaveAttribute('aria-pressed', 'true');
    expect(screen.getByText(/The level is fixed at your first move/)).toBeInTheDocument();
    // pointing at a tile says what it does
    expect(within(tile('Threats')).getByRole('tooltip')).toHaveTextContent('A red arrow shows what they would do next.');
  });

  it('S10af-20: the ticks of a Custom game are sent, and exactly those helpers work', async () => {
    const c = client();
    await start('/play', c);
    await userEvent.click(group('None'));
    await userEvent.click(tile('Hint'));
    await userEvent.click(tile('Undo'));
    expect(group('Custom')).toHaveAttribute('aria-pressed', 'true');
    await begin();
    expect(c.calls).toContain('playNew:random:18::custom:hint,undo');
    expect(helpButton('Hint')).toBeEnabled();
    // what the level leaves out is not shown at all (Step 10ak)
    for (const name of [/Threats/, /Move map/, /Explore/]) {
      expect(within(help()).queryByRole('button', { name })).toBeNull();
    }
    expect(screen.queryByTestId('eval-bar')).toBeNull();
    expect(card()).toBeNull();
  });

  it('S10af-21: a Full game has the bar, the card, the map, threats, a two-click hint and Undo', async () => {
    const c = await beginAs('Full');
    // the level can change until his first move, from the Assist chip
    expect(screen.getByRole('button', { name: /^Assist: Full/ })).toBeInTheDocument();
    await move('f2f3');
    expect(await screen.findByTestId('eval-bar')).toHaveAttribute('data-state', 'score');
    await waitFor(() => expect(card()).toHaveTextContent('Excellent'));
    expect(screen.getByText(/1\. f3/)).toBeInTheDocument();
    // once he has moved the level is fixed
    expect(screen.queryByRole('button', { name: /^Assist:/ })).toBeNull();
    await userEvent.click(helpButton(/^Threats/));
    await waitFor(() => expect(lastBoard().threat).toEqual({ from: 'g8', to: 'f6' }));
    await userEvent.click(helpButton('Hint'));
    await waitFor(() => expect(lastBoard().hint).not.toBeNull());
    expect(screen.getByTestId('you')).toHaveTextContent('1 hint');
    await userEvent.click(helpButton('Hint'));
    await waitFor(() => expect(lastBoard().arrow?.from).toBe(lastBoard().hint));
    expect(screen.getByTestId('you')).toHaveTextContent('1 hint');
    await userEvent.click(helpButton(/Explore/));
    expect(c.explored.at(-1)?.title).toBe('Explore: your game');
    fireEvent.keyDown(window, { key: 'm' });
    expect(helpButton(/Move map/)).toHaveAttribute('aria-pressed', 'true');
    // with the map on, the pieces are clicked, not dragged
    expect(lastBoard().input).toBeNull();
    fireEvent.keyDown(window, { key: 'm' });
    // hiding a helper is allowed
    await eye('Eval bar');
    expect(screen.getByTestId('eval-bar')).toHaveAttribute('data-state', 'off');
    await eye('Move card');
    expect(card()).toBeNull();
  });

  it('S10al-15: with nothing threatened Show threats says so and draws no arrow', async () => {
    await beginAs('Coach', client({ threat: null }));
    expect(screen.queryByTestId('threat-line')).toBeNull();
    await userEvent.click(helpButton(/^Threats/));
    await waitFor(() => expect(screen.getByTestId('threat-line')).toHaveTextContent('No threat right now.'));
    expect(lastBoard().threat).toBeNull();
    await userEvent.click(helpButton(/^Threats/));
    expect(screen.queryByTestId('threat-line')).toBeNull();
  });

  it('S10al-15: a real threat is drawn and the line says what the arrow is', async () => {
    await beginAs('Coach');
    await userEvent.click(helpButton(/^Threats/));
    await waitFor(() => expect(screen.getByTestId('threat-line')).toHaveTextContent('The arrow shows what the other side threatens.'));
    expect(lastBoard().threat).toEqual({ from: 'g8', to: 'f6' });
  });

  it('S10al-15: while the engine looks it says so, and a failure to look says why', async () => {
    await beginAs('Coach', client({ hang: ['playThreats'] }));
    await userEvent.click(helpButton(/^Threats/));
    expect(screen.getByTestId('threat-line')).toHaveTextContent('Looking for a threat…');
  });

  it('S10al-15: in check the line says why there is no arrow', async () => {
    const c = await beginAs('Coach');
    await userEvent.click(helpButton(/^Threats/));
    await waitFor(() => expect(screen.getByTestId('threat-line')).toHaveTextContent('The arrow shows'));
    c.putInCheck();
    await move('f2f3');
    await waitFor(() => expect(screen.getByTestId('threat-line')).toHaveTextContent('Threats are not shown while you are in check.'));
    expect(lastBoard().threat).toBeNull();
  });

  it('S10bs-17, S10bs-18: in an ordinary game the king in check is red, a stuck piece says why, and a move ends both', async () => {
    const c = await beginAs('None');
    expect(lastBoard().check).toBeNull();
    act(() => lastBoard().input?.onStuck?.('a1'));
    expect(screen.getByTestId('tell')).toHaveTextContent('Your rook on a1 has nowhere to go: your own pieces stand in its way.');
    c.putInCheck();
    await move('f2f3');
    await waitFor(() => expect(lastBoard().check).toBe('e1'));
    expect(screen.queryByTestId('tell')).not.toBeInTheDocument();
    expect(screen.getByTestId('in-check')).toHaveTextContent('You are in check from');
  });

  it('S10al-15: a failed look says why', async () => {
    await beginAs('Coach', client({ fail: { playThreats: { code: 'engine_failed', message: 'The engine stopped.' } } }));
    await userEvent.click(helpButton(/^Threats/));
    await waitFor(() => expect(screen.getByTestId('threat-line')).toHaveTextContent('Could not look for a threat: The engine stopped.'));
  });

  it('S10af-22: Undo and Ctrl+Z take back his move and the reply, and the header counts them', async () => {
    await beginAs('Coach');
    const undo = () => screen.getByRole('button', { name: /Undo/ });
    expect(undo()).toBeDisabled();
    await move('f2f3');
    expect(moves()).toEqual(['f3', 'e5']);
    await userEvent.click(undo());
    await waitFor(() => expect(moves()).toEqual([]));
    expect(lastBoard().fen).toBe(START_FEN);
    expect(screen.getByTestId('you')).toHaveTextContent('1 undo');
    await move('f2f3');
    fireEvent.keyDown(window, { key: 'z', ctrlKey: true });
    await waitFor(() => expect(moves()).toEqual([]));
    expect(screen.getByTestId('you')).toHaveTextContent('2 undos');
    // a Coach game: no bar, no map, no hint
    expect(screen.queryByTestId('eval-bar')).toBeNull();
    expect(within(help()).queryByRole('button', { name: 'Hint' })).toBeNull();
    expect(within(help()).queryByRole('button', { name: /Move map/ })).toBeNull();
    expect(helpButton(/^Threats/)).toBeEnabled();
  });

  it('S10af-23: None shows no help, no looking back and no dots until asked', async () => {
    const c = await beginAs('None');
    await move('f2f3');
    expect(screen.queryByTestId('eval-bar')).toBeNull();
    expect(card()).toBeNull();
    // only Show legal moves is offered; Undo is not shown (Step 10ak)
    expect(screen.queryByRole('group', { name: 'Help' })).toBeNull();
    expect(screen.queryByRole('button', { name: /Undo/ })).toBeNull();
    fireEvent.keyDown(window, { key: 'm' });
    fireEvent.keyDown(window, { key: 'e' });
    fireEvent.keyDown(window, { key: 'z', ctrlKey: true });
    expect(c.explored).toEqual([]);
    expect(c.calls.filter((call) => call === 'playUndo' || call.startsWith('moveMap'))).toEqual([]);
    // the moves cannot be clicked or stepped through
    expect(within(screen.getByRole('group', { name: 'Moves' })).getByRole('button', { name: 'f3' })).toBeDisabled();
    fireEvent.keyDown(window, { key: 'Home' });
    expect(screen.queryByTestId('looking-back')).toBeNull();
    expect(lastBoard().input?.showDots).toBe(false);
    await eye(/^Dots/);
    await waitFor(() => expect(lastBoard().input?.showDots).toBe(true));
    // after the end everything comes back
    await resign();
    await waitFor(() => expect(helpButton(/Explore/)).toBeEnabled());
    expect(within(screen.getByRole('group', { name: 'Moves' })).getByRole('button', { name: 'f3' })).toBeEnabled();
    expect(screen.getByTestId('eval-bar')).toBeInTheDocument();
  });

  it('S10af-24: Undo while the engine thinks takes the move back on the board too', async () => {
    const good = client();
    let answer: () => void = () => undefined;
    const c: FakeClient = withOverrides(good, {
      playMove: async (uci) => {
        // like the backend: his move is in the game at once, the answer comes later
        await good.playMove.call(c, uci);
        await new Promise<void>((resolve) => {
          answer = resolve;
        });
        const now = await good.playState.call(c);
        if (!now) {
          throw new Error('the game is gone');
        }
        return now;
      },
    }) as FakeClient;
    await start('/play', c);
    await userEvent.click(group('Full'));
    await begin();
    await waitFor(() => expect(lastBoard().input).not.toBeNull());
    let pending: unknown;
    act(() => {
      pending = lastBoard().input?.onMove('f2f3');
    });
    const resets = lastBoard().positions;
    await userEvent.click(screen.getByRole('button', { name: /Undo/ }));
    await act(async () => {
      answer();
      await pending;
    });
    // the board is told its position again, so the piece goes back
    expect(lastBoard().positions).toBeGreaterThan(resets);
    expect(lastBoard().fen).toBe(START_FEN);
  });
});

describe('The bots the menu offers (Step 10as part 5, Step 10ay)', () => {
  const panel = () => screen.getByRole('region', { name: 'New game' });

  // Step 10ay replaces the "no picker choice" test of Step 10as part 5: the menu offers two bots
  const botWindow = async () => {
    await userEvent.click(screen.getByRole('button', { name: /^(Unpredictable|Natural)/ }));
    return within(screen.getByRole('dialog', { name: 'Bot' }));
  };

  it('S10ay-14, S10bp-7: the picked opponent has a small button for the bot: Natural, Unpredictable, the first marked', async () => {
    await start();
    // the button sits on Mid, the opponent picked, and on none of the others
    expect(within(screen.getByRole('region', { name: 'Mid' })).getByRole('button', { name: /Natural/ })).toBeInTheDocument();
    expect(within(screen.getByRole('region', { name: 'Best' })).queryByRole('button', { name: /Natural|Unpredictable/ })).toBeNull();
    const bots = await botWindow();
    expect(bots.getAllByRole('radio').map((r) => r.querySelector('b')?.textContent)).toEqual(['Natural', 'Unpredictable']);
    expect(bots.getByRole('radio', { name: /^Natural/ })).toHaveAttribute('aria-checked', 'true');
    expect(bots.getByRole('radio', { name: /Unpredictable/ })).toHaveAttribute('aria-checked', 'false');
    // S10bp-2: each says what it is like and whose games it learned from; S10bp-8: and whom it suits
    const [second, first] = bots.getAllByRole('radio');
    expect(second).toHaveTextContent('Best if you are rated 800 or more');
    expect(first).toHaveTextContent('Best if you are rated under 800');
    expect(bots.getByText('Try both and keep the one that suits you.')).toBeInTheDocument();
    expect(first).toHaveTextContent('Plays like Natural, but often lets a won game slip away.');
    expect(first).toHaveTextContent('Learned from the games in the app and Lichess players');
    expect(second).toHaveTextContent('Closer to a real person. Common openings, and it wins more of the games it should.');
    expect(second).toHaveTextContent('Learned from the games in the app and Lichess players');
    expect(panel()).not.toHaveTextContent('10aj');
    expect(panel()).not.toHaveTextContent('Rolls for a kind of mistake');
  });

  it('S10ay-14: choosing Natural is saved at once, names the band in the window and heads the next game', async () => {
    const c = client({ settings: { ...savedSettings(), human_engine: 'one-pick-habits-plain' } });
    await start('/play', c);
    const bots = await botWindow();
    await userEvent.click(bots.getByRole('radio', { name: /^Natural/ }));
    await waitFor(() => expect(bots.getByRole('radio', { name: /^Natural/ })).toHaveAttribute('aria-checked', 'true'));
    expect((await c.getSettings()).human_engine).toBe('one-pick-habits');
    expect(await screen.findByTestId('profile-note')).toHaveTextContent('Natural learned from Lichess players rated 600-700.');
    // the button on the opponent says which bot now
    expect(within(screen.getByRole('region', { name: 'Mid' })).getByRole('button', { name: /Natural/ })).toBeInTheDocument();
    await userEvent.keyboard('{Escape}');
    await begin();
    expect(await screen.findByTestId('opponent')).toHaveTextContent(/Mid.*Natural/);
    expect((await c.playState())?.played_with).toBe('Mid · Natural');
  });

  it('S10ay-14: a saved Natural is the one marked when the screen opens, and choosing the other saves it back', async () => {
    const c = client({ settings: { ...savedSettings(), human_engine: 'one-pick-habits' } });
    await start('/play', c);
    const bots = await botWindow();
    expect(bots.getByRole('radio', { name: /^Natural/ })).toHaveAttribute('aria-checked', 'true');
    await userEvent.click(bots.getByRole('radio', { name: /Unpredictable/ }));
    await waitFor(() => expect(bots.getByRole('radio', { name: /Unpredictable/ })).toHaveAttribute('aria-checked', 'true'));
    expect((await c.getSettings()).human_engine).toBe('one-pick-habits-plain');
    await waitFor(() => expect(screen.getByTestId('profile-note')).toHaveTextContent('Unpredictable learned from Lichess players rated 600-700.'));
  });

  it('S10ay-14: a game played with Natural says so on its card and in its review', async () => {
    const c = client({ settings: { ...savedSettings(), human_engine: 'one-pick-habits' } });
    await start('/play', c);
    await begin();
    await resign();
    await userEvent.click(await screen.findByRole('button', { name: 'Save the game' }));
    await userEvent.click(await screen.findByRole('link', { name: 'Review it' }));
    expect(await screen.findByTestId('played-with')).toHaveTextContent('Played at Mid · Natural.');
  });

  it('S10bp-2: with a bot of his own the cards say it learned from his opponents', async () => {
    await start('/play', client({ bots: ['rapid'] }));
    const bots = await botWindow();
    expect(bots.getByRole('radio', { name: /^Unpredictable/ })).toHaveTextContent('Learned from your opponents and Lichess players');
    expect(bots.getByRole('radio', { name: /^Natural/ })).toHaveTextContent('Learned from your opponents and Lichess players');
  });

  it('S10bp-2: "How this works" tells the two apart, with what was measured', async () => {
    await start();
    await userEvent.click(screen.getByRole('button', { name: 'How this works' }));
    const tour = within(screen.getByRole('complementary', { name: 'How this works' }));
    await userEvent.click(tour.getByRole('button', { name: /Natural or Unpredictable/ }));
    expect(tour.getByRole('heading', { name: 'Natural or Unpredictable' })).toBeInTheDocument();
    expect(tour.getByText(/Natural is best if you are rated 800 or more, Unpredictable if under\. Try both/)).toBeInTheDocument();
    expect(tour.getByText(/^They play alike until the bot is far ahead: then Natural wins more often\./)).toBeInTheDocument();
    expect(tour.getByRole('row', { name: /Wins when far ahead 57% 46% 69%/ })).toBeInTheDocument();
    expect(tour.getByRole('row', { name: /Draws when far ahead 29% 45% 3%/ })).toBeInTheDocument();
  });

  it('S10as-62: a new game is headed by its level and its bot', async () => {
    const c = await start();
    await begin();
    expect(await screen.findByTestId('opponent')).toHaveTextContent(/Mid.*Natural/);
    expect((await c.playState())?.played_with).toBe('Mid · Natural');
  });

  it('S10as-62: a Stockfish game names no picker', async () => {
    await start();
    await userEvent.click(screen.getByRole('button', { name: 'Stockfish' }));
    await begin();
    expect(await screen.findByTestId('opponent')).toHaveTextContent('Stockfish 1320');
    expect(screen.getByTestId('opponent').textContent).not.toMatch(/Stockfish 1320 ·/);
    // Stockfish has no pace: nothing to switch beside its name
    expect(screen.queryByRole('button', { name: /Takes its time|Answers at once/ })).toBeNull();
  });

  it('S10as-64: a game saved with One pick still says so on its card and in its review', async () => {
    // saved before the screens stopped offering One pick
    const c = client({ settings: { ...savedSettings(), human_engine: 'one-pick' } });
    await start('/play', c);
    await begin();
    await resign();
    await userEvent.click(await screen.findByRole('button', { name: 'Save the game' }));
    await userEvent.click(await screen.findByRole('link', { name: 'Review it' }));
    expect(await screen.findByTestId('played-with')).toHaveTextContent('Played at Mid · One pick.');
    // the Games link of the app's own menu (the breadcrumb has one too)
    const [games] = screen.getAllByRole('link', { name: 'Games' });
    if (games === undefined) {
      throw new Error('no Games link');
    }
    await userEvent.click(games);
    await userEvent.click(await screen.findByRole('button', { name: 'Engine games' }));
    const tags = await screen.findAllByRole('list', { name: 'About this game' });
    expect(tags[0]).toHaveTextContent('Mid · One pick');
    expect(tags[0]).not.toHaveTextContent(/Natural|Unpredictable/);
  });
});

describe('Practise an opening from its page (Step 10ax)', () => {
  it('S10ax-31: opens with the opening picked and the side it is played from', async () => {
    await start(`/play?line=${encodeURIComponent('e2e4 e7e5 g1f3')}&name=${encodeURIComponent('Italian Game')}&color=black`);
    const panel = screen.getByRole('region', { name: 'New game' });
    expect(within(panel).getByRole('button', { name: /^Opening/ })).toHaveTextContent('Italian Game');
    expect(within(panel).getByRole('button', { name: 'Black' })).toHaveAttribute('aria-pressed', 'true');
  });
});
