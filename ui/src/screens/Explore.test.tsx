import { act, fireEvent, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { FakeClient, sampleGames, savedSettings } from '../api/fake';
import { LONG_MATE } from '../api/cardPictures';
import { START_FEN } from '../api/fixtures';
import { boards, lastBoard } from '../board/fakeBoard';
import { renderApp } from '../test-utils';
import { barPoint, moveLabel, scoreFromChance } from './Explore';

const address = (extra: Record<string, string> = {}, fen = START_FEN) => {
  const q = new URLSearchParams({ fen, side: 'white', title: 'Explore: vs Rival, move 1', line: 'e2e4,e7e5,g1f3', played: 'd2d4', ...extra });
  return `/explore?${q.toString()}`;
};
const open = async (route = address(), client = new FakeClient({ settings: savedSettings(), games: sampleGames(12) })) => {
  renderApp(client, route);
  await screen.findByRole('group', { name: 'Which line' });
  return client;
};
/** The names of the moves on the one line that is showing. */
const line = () => within(screen.getByRole('group', { name: 'Moves' })).queryAllByRole('button').map((b) => b.getAttribute('aria-label'));
const press = (key: string) => fireEvent.keyDown(window, { key });

beforeEach(() => {
  boards.length = 0;
});

describe('a line that ends in checkmate (Step 10br)', () => {
  const { move } = LONG_MATE;
  const route = address({ line: move.better?.line_uci.join(',') ?? '', played: move.uci }, move.fen_before);
  const words = () => screen.getByLabelText('This move').querySelector('.card-situation')?.textContent;

  it('S10br-7: counts down to it, move by move, and the last move says itself', async () => {
    await open(route);
    const said: (string | undefined)[] = [];
    const card = screen.getByLabelText('This move');
    for (let i = 0; i < 15; i += 1) {
      press('ArrowRight');
      // read by the element, not by role: a role query reads the whole page, and this asks 15 times
      await waitFor(() => expect(card.querySelector('h2')?.textContent).toBe('Best'));
      said.push(words());
    }
    const more = (n: number) => `${String(n)} more moves to checkmate`;
    expect(said).toEqual([more(7), more(7), more(6), more(6), more(5), more(5), more(4), more(4), more(3), more(3), more(2), more(2), '1 more move to checkmate', '1 more move to checkmate', 'It keeps a forced mate.']);
    // fifteen moves with the window's own pause after each are 4.5 s of waiting: too near the usual 5
  }, 20_000);

  it('S10br-7: any other line keeps its words', async () => {
    await open();
    press('ArrowRight');
    await waitFor(() => expect(words()).toMatch(/keeps 52%/));
  });
});

describe('the Explore window (Step 10j)', () => {
  it('S10j-1: has no menu and no Back and Forward, and shows the engine line and an empty Yours', async () => {
    await open();
    expect(screen.queryByRole('navigation', { name: 'Main' })).toBeNull();
    expect(screen.queryByRole('button', { name: /back to the previous/i })).toBeNull();
    expect(screen.getByRole('button', { name: 'Engine line' })).toHaveAttribute('aria-pressed', 'true');
    expect(line()).toEqual(['1. e4', '1... e5', '2. Nf3']);
    await userEvent.click(screen.getByRole('button', { name: 'Yours' }));
    expect(line()).toEqual([]);
    expect(screen.getByRole('group', { name: 'Moves' })).toHaveTextContent('Drag a piece to start your own line.');
    expect(lastBoard().fen).toBe(START_FEN);
  });

  it('S10j-2: the arrow button and the arrow keys step the engine line; the card gives the grade and the words of that move', async () => {
    await open();
    await userEvent.click(screen.getByRole('button', { name: 'One move on' }));
    expect(lastBoard().fen).toBe('rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1');
    const card = screen.getByLabelText('This move');
    await waitFor(() => expect(within(card).getByRole('heading', { name: 'Excellent' })).toBeInTheDocument());
    expect(card).toHaveTextContent('1. e4');
    expect(card).toHaveTextContent('The best move keeps 52%');
    press('ArrowRight');
    await waitFor(() => expect(screen.getByLabelText('This move')).toHaveTextContent('1... e5'));
    press('ArrowLeft');
    press('ArrowLeft');
    expect(lastBoard().fen).toBe(START_FEN);
    expect(screen.getByRole('button', { name: 'One move back' })).toBeDisabled();
  });

  it('S10j-3: the eval bar follows the map of the move shown', async () => {
    await open();
    await waitFor(() => expect(screen.getByTestId('eval-bar')).toHaveAttribute('data-white-share', '52.0'));
    press('ArrowRight');
    // e4 keeps 50.5% for White (the fake map: 52 minus a drop of 1.5)
    await waitFor(() => expect(screen.getByTestId('eval-bar')).toHaveAttribute('data-white-share', '50.5'));
  });

  it('S10j-4: a move dragged from a step starts Yours, with a grade and words, and Reset to line clears it', async () => {
    await open();
    press('ArrowRight');
    await waitFor(() => expect(lastBoard().input).not.toBeNull());
    // Yours is a new line from here: the engine's e4, then the dragged reply
    let kept = false;
    await act(async () => {
      kept = (await lastBoard().input?.onMove('e7e5')) ?? false;
    });
    expect(kept).toBe(true);
    expect(screen.getByRole('button', { name: 'Yours' })).toHaveAttribute('aria-pressed', 'true');
    expect(line()).toEqual(['1. e4', '1... e5']);
    expect(lastBoard().fen).toBe('rnbqkbnr/pppp1ppp/8/4p3/4P3/8/PPPP1PPP/RNBQKBNR w KQkq - 0 2');
    await waitFor(() => expect(screen.getByLabelText('This move')).toHaveTextContent('1... e5'));
    // the engine line is untouched
    await userEvent.click(screen.getByRole('button', { name: 'Engine line' }));
    expect(line()).toHaveLength(3);
    await userEvent.click(screen.getByRole('button', { name: 'Yours' }));
    await userEvent.click(screen.getByRole('button', { name: 'Reset to line' }));
    expect(lastBoard().fen).toBe(START_FEN);
    expect(screen.getByRole('button', { name: 'Engine line' })).toHaveAttribute('aria-pressed', 'true');
    await userEvent.click(screen.getByRole('button', { name: 'Yours' }));
    expect(screen.getByRole('group', { name: 'Moves' })).toHaveTextContent('Drag a piece');
  });

  it('S10j-5: a move dragged in the middle of Yours cuts it and goes on from there', async () => {
    await open();
    await userEvent.click(screen.getByRole('button', { name: 'Play the game move (1. d4)' }));
    expect(line()).toEqual(['1. d4']);
    expect(lastBoard().fen).toBe('rnbqkbnr/pppppppp/8/8/3P4/8/PPP1PPPP/RNBQKBNR b KQkq - 0 1');
    press('Home');
    await waitFor(() => expect(lastBoard().input?.legal.length).toBeGreaterThan(0));
    await act(async () => {
      await lastBoard().input?.onMove('e2e4');
    });
    expect(line()).toEqual(['1. e4']);
  });

  it('S10j-6: a move the backend refuses is told and changes nothing', async () => {
    await open();
    await waitFor(() => expect(lastBoard().input).not.toBeNull());
    let kept = true;
    await act(async () => {
      kept = (await lastBoard().input?.onMove('a2a5')) ?? true;
    });
    expect(kept).toBe(false);
    expect(await screen.findByText(/a2a5 is not a legal move/)).toBeInTheDocument();
    expect(lastBoard().fen).toBe(START_FEN);
  });

  it('S10j-7: M turns the move map on: click a piece, then a coloured square plays that move', async () => {
    await open();
    press('m');
    await waitFor(() => expect(screen.getByTestId('map-hover')).toHaveTextContent('Click a piece'));
    // with the map on the board takes clicks, not drags
    await waitFor(() => expect(lastBoard().events).not.toBeNull());
    expect(lastBoard().input).toBeNull();
    await act(async () => lastBoard().events?.onClick('e2'));
    await waitFor(() => expect(lastBoard().targets.map((t) => t.square)).toContain('e4'));
    await act(async () => lastBoard().events?.onHover('e4'));
    expect(screen.getByTestId('map-hover')).toHaveTextContent('e4: Excellent.');
    await act(async () => lastBoard().events?.onClick('e4'));
    await waitFor(() => expect(lastBoard().fen).toBe('rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1'));
    expect(line()).toHaveLength(1);
  });

  it('S10j-8: a bad position shows the error, not a board', async () => {
    renderApp(new FakeClient({ settings: savedSettings() }), address({ line: '', played: '' }, '8/8/8/8/8/8/8/8 w - - 0 1'));
    expect(await screen.findByRole('alert')).toHaveTextContent('not a legal chess position');
    expect(boards).toHaveLength(0);
  });

  it('S10j-9: an address without a position says so', async () => {
    renderApp(new FakeClient({ settings: savedSettings() }), '/explore');
    expect(await screen.findByRole('alert')).toHaveTextContent('no position to show');
  });

  it('S10j-10: an engine line that cannot be played shows the error with Try again', async () => {
    renderApp(new FakeClient({ settings: savedSettings() }), address({ line: 'e2e4,e2e4' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('e2e4 is not a legal move');
    expect(screen.getByRole('button', { name: 'Try again' })).toBeInTheDocument();
  });

  it('S10j-11: a game with no better move has an empty engine line, and the game move is one click away', async () => {
    await open(address({ line: '' }));
    expect(screen.getByRole('group', { name: 'Moves' })).toHaveTextContent('The engine had nothing better here.');
    expect(screen.getByRole('button', { name: /Play the game move/ })).toBeInTheDocument();
  });

  it('S10j-12: E on a review card asks for a window at the position before that move, with the engine line, and the review stays', async () => {
    const client = new FakeClient({ settings: savedSettings(), games: sampleGames(12), analysed: true });
    renderApp(client, '/games/1');
    await screen.findByRole('group', { name: 'Moves' });
    // the board is drawn by an effect: once it is there the key listener is too (B-111)
    await waitFor(() => expect(boards.length).toBeGreaterThan(0));
    for (let i = 0; i < 6; i += 1) {
      press('ArrowRight');
    }
    // game 1 is played as Black; its 3...a6 is the sample's blunder, with a better move
    const card = screen.getByLabelText('This move');
    await waitFor(() => expect(card).toHaveTextContent('a6'));
    press('e');
    await waitFor(() => expect(client.explored).toHaveLength(1));
    const [start] = client.explored;
    expect(start?.fen).toBe('r1bqkbnr/pppp1ppp/2n5/1B2p3/4P3/5N2/PPPP1PPP/RNBQK2R b KQkq - 3 3');
    expect(start?.line).toEqual(['b1c3', 'g8f6', 'd2d3', 'f8c5', 'c1g5', 'd7d6']);
    expect(start).toMatchObject({ played: 'a7a6', side: 'black' });
    expect(start?.title).toMatch(/^Explore: vs .*, move 3$/);
    // the review did not move
    expect(card).toHaveTextContent('a6');
    await userEvent.click(screen.getByRole('button', { name: 'Explore' }));
    await waitFor(() => expect(client.explored).toHaveLength(2));
  });

  it('S10j-12b: a window that cannot open (four are open) tells why on the review', async () => {
    const client = new FakeClient({ settings: savedSettings(), games: sampleGames(12), analysed: true, fail: { openExplore: { code: 'too_many_windows', message: 'Close an Explore window first: four are open.' } } });
    renderApp(client, '/games/1');
    await screen.findByRole('group', { name: 'Moves' });
    await userEvent.click(screen.getByRole('button', { name: 'Explore' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('Close an Explore window first');
  });
});

describe('the Explore window in the new look (Step 10ax)', () => {
  it('S10ax-33: the keys Home, End and the arrows step the line; there are no Start, Back, Next or End buttons', async () => {
    await open();
    for (const name of ['Start', 'Back', 'Next', 'End']) {
      expect(screen.queryByRole('button', { name })).toBeNull();
    }
    press('End');
    expect(lastBoard().fen).toBe('rnbqkbnr/pppp1ppp/8/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R b KQkq - 1 2');
    expect(screen.getByRole('button', { name: 'One move on' })).toBeDisabled();
    press('Home');
    expect(lastBoard().fen).toBe(START_FEN);
  });

  it('S10ax-34: the line is one moves line with a switch; the card before a move says whose turn it is', async () => {
    await open();
    expect(screen.getByRole('heading', { name: 'White to move' })).toBeInTheDocument();
    expect(screen.getByLabelText('This move')).toHaveTextContent('Step through the engine’s line with the arrow keys, or drag a piece to try your own move.');
    // the list button is not on this line: the line is short and the window small
    expect(screen.queryByRole('button', { name: 'All moves' })).toBeNull();
    await userEvent.click(screen.getByRole('button', { name: 'Play the game move (1. d4)' }));
    expect(screen.getByLabelText('This move')).toHaveTextContent('the game move');
  });

  it('S10ax-35: Move map and Square control are the two help buttons, with M and C', async () => {
    await open();
    const map = screen.getByRole('button', { name: 'Move map' });
    expect(map).toHaveAttribute('aria-pressed', 'false');
    press('m');
    expect(map).toHaveAttribute('aria-pressed', 'true');
    press('c');
    expect(map).toHaveAttribute('aria-pressed', 'true');
    expect(screen.getByRole('button', { name: 'Square control' })).toHaveAttribute('aria-pressed', 'true');
    await waitFor(() => expect(screen.getByTestId('control-hover')).toBeInTheDocument());
    expect(screen.getByText(/Green: you cover it more/)).toBeInTheDocument();
  });

  it('S10ax-36: the window takes the colour of the place it was opened from', async () => {
    await open(address({ part: 'play' }));
    expect(document.documentElement.dataset.part).toBe('play');
  });

  it('S10ax-36b: without a place in the address the window is the colour of Games', async () => {
    await open(address());
    expect(document.documentElement.dataset.part).toBe('games');
  });

  it('S10ax-37: a line that starts with Black numbers its first move with three dots', async () => {
    const black = 'rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1';
    await open(address({ line: 'e7e5,g1f3', played: '' }, black));
    expect(line()).toEqual(['1... e5', '2. Nf3']);
    expect(within(screen.getByRole('group', { name: 'Moves' })).getByText('1...')).toBeInTheDocument();
    expect(within(screen.getByRole('group', { name: 'Moves' })).getByText('2.')).toBeInTheDocument();
  });
});

describe('Explore helpers', () => {
  it('S10j-13: move labels use the number and the dots of the position before the move', () => {
    expect(moveLabel(START_FEN, 'e4')).toBe('1. e4');
    expect(moveLabel('rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1', 'e5')).toBe('1... e5');
    expect(moveLabel('bad', 'e5')).toBe('e5');
  });

  it('S10j-14: the bar point is White’s share whoever moves, printed as a pawn score', () => {
    expect(barPoint(START_FEN, 60, 12)).toMatchObject({ white_chance: 60, score: '+1.1' });
    expect(barPoint('rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1', 60, 12)).toMatchObject({ white_chance: 40, score: '-1.1' });
    expect(barPoint(START_FEN, 60, 12).hover).toBe("White's chance to win: 60% (engine depth 12)");
  });

  it('S10j-15: a win chance becomes the pawn score on the same curve, a mate stays a mate, and it stops at 10.0', () => {
    expect(scoreFromChance(50)).toBe('+0.0');
    expect(scoreFromChance(75)).toBe('+3.0');
    expect(scoreFromChance(25)).toBe('-3.0');
    expect(scoreFromChance(99.5)).toBe('+10.0');
    expect(scoreFromChance(100)).toBe('M');
    expect(scoreFromChance(0)).toBe('-M');
  });
});

describe('Board feel in the Explore window (Step 10ag)', () => {
  it('S10ag-5: the dots follow the setting', async () => {
    await open(address(), new FakeClient({ settings: { ...savedSettings(), show_legal_moves: false }, games: sampleGames(12) }));
    await waitFor(() => expect(lastBoard().input?.showDots).toBe(false));
  });

  it('S10ag-10: the bar keeps its place while a move is scored, and says so', async () => {
    await open(address(), new FakeClient({ settings: savedSettings(), games: sampleGames(12), mapMs: 50 }));
    expect(screen.getByTestId('eval-bar')).toHaveAttribute('data-state', 'waiting');
    await waitFor(() => expect(screen.getByTestId('eval-bar')).toHaveAttribute('data-state', 'score'));
    press('ArrowRight');
    press('ArrowRight');
    expect(screen.getByTestId('eval-bar')).toHaveAttribute('data-state', 'waiting');
    expect(screen.getByTestId('eval-bar')).toHaveAttribute('data-white-share');
    await waitFor(() => expect(screen.getByTestId('eval-bar')).toHaveAttribute('data-state', 'score'));
  });
});
