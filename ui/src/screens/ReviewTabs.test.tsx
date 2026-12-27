// Step 10bm: the review card in two tabs, the room inside a move, and pointing at a move.
import { act, fireEvent, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { FakeClient, sampleGames, savedSettings } from '../api/fake';
import { TEN_GRADES_GAME_ID } from '../api/fixtures';
import type { GameReview, MoveExplanation, ReviewGrade } from '../api/client';
import { renderApp, withOverrides } from '../test-utils';

beforeEach(() => window.localStorage.clear());

const base = () => ({ settings: savedSettings(), games: sampleGames(12), analysed: true });

/** The game, changed as a test needs it. */
function changed(change: (r: GameReview) => GameReview) {
  const good = new FakeClient(base());
  return withOverrides(good, { reviewGame: (id) => good.reviewGame(id).then(change) });
}

/** Clocks of 10+0 where White takes 20 s a move and Black 10 s. */
const clocks = (r: GameReview): GameReview => ({
  ...r,
  game: { ...r.game, time_control: '600+0', speed: 'rapid', clock: '10+0' },
  moves: r.moves.map((m, i) => ({ ...m, clock_ms: 600_000 - (Math.floor(i / 2) + 1) * (m.color === 'white' ? 20_000 : 10_000) })),
});

const card = () => screen.getByRole('region', { name: 'This move' });
const ready = () => screen.findByRole('group', { name: 'Mistakes' }, { timeout: 3000 });
const tiles = (name: string) => within(card()).getByRole('group', { name });
const inTiles = (name: string) => within(tiles(name)).getAllByRole('button');
const box = () => within(card()).getByTestId('rv-box');
const sides = () => within(card()).getByRole('group', { name: 'Whose moves' });
const room = () => within(card()).getByRole('group', { name: 'Go around the game' });
const acts = () => screen.getByRole('group', { name: 'Mistakes' });
const stats = () => within(card()).getByTestId('rv-stats');

async function open(game = TEN_GRADES_GAME_ID, change: (r: GameReview) => GameReview = (r) => r) {
  renderApp(changed(change), `/games/${String(game)}`);
  await ready();
  await screen.findByRole('img', { name: /position/i });
}

/** The mouse moves onto a tile (a real movement), then rests past the 110 ms. */
async function pointAt(el: HTMLElement, x = 40) {
  fireEvent.mouseMove(el, { clientX: x, clientY: 40 });
  await act(() => new Promise((done) => setTimeout(done, 160)));
}

const boardLabel = () => screen.getByRole('img', { name: /position/i }).getAttribute('aria-label') ?? '';

describe('the two tabs (Step 10bm)', () => {
  it('S10bm-1: Moves is chosen first; Stats is kept while the game is open, on a move and back', async () => {
    await open();
    const tabs = within(card()).getByRole('tablist', { name: 'The card' });
    expect(within(tabs).getByRole('tab', { name: 'Moves' })).toHaveAttribute('aria-selected', 'true');
    await userEvent.click(within(tabs).getByRole('tab', { name: 'Stats' }));
    expect(stats()).toBeInTheDocument();
    await userEvent.keyboard('{ArrowRight}{Home}');
    expect(within(card()).getByRole('tab', { name: 'Stats' })).toHaveAttribute('aria-selected', 'true');
  });

  it('S10bm-2: a button for each of your moves, its number and name, coloured by grade; a press opens it', async () => {
    await open();
    expect(within(card()).getByRole('heading', { name: 'Your 5 moves' })).toBeInTheDocument();
    const all = inTiles('Your moves');
    expect(all).toHaveLength(5);
    expect(all[0]).toHaveAccessibleName('1. e4, Brilliant');
    expect(all[0]).toHaveTextContent('1e4!!');
    expect(all[0]?.style.getPropertyValue('--g')).not.toBe('');
    await userEvent.click(all[1] as HTMLElement);
    expect(card()).toHaveTextContent('2. Nf3');
    expect(within(card()).getByRole('heading', { level: 2 })).toHaveTextContent('Best');
  });

  it('S10bm-3: You, Them or Both is the menu’s choice; Both shows the number, White and Black', async () => {
    await open();
    await userEvent.click(within(sides()).getByRole('button', { name: 'Them' }));
    expect(within(card()).getByRole('heading', { name: 'Their 5 moves' })).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'More about this game' }));
    expect(within(screen.getByRole('group', { name: 'What this card shows' })).getByRole('button', { name: 'Them' })).toHaveAttribute('aria-pressed', 'true');
    await userEvent.keyboard('{Escape}');
    await userEvent.click(within(sides()).getByRole('button', { name: 'Both' }));
    expect(within(card()).getByRole('heading', { name: 'All 10 moves' })).toBeInTheDocument();
    const pairs = tiles('All moves');
    expect(within(pairs).getAllByRole('button')).toHaveLength(10);
    expect(pairs.children).toHaveLength(5);
  });

  it('S10bm-3: a missing half is empty when the last move was White’s', async () => {
    await open(TEN_GRADES_GAME_ID, (r) => ({ ...r, moves: r.moves.slice(0, 9), graph: r.graph.slice(0, 10) }));
    await userEvent.click(within(sides()).getByRole('button', { name: 'Both' }));
    const last = tiles('All moves').lastElementChild as HTMLElement;
    expect(within(last).getAllByRole('button')).toHaveLength(1);
    expect(last.children).toHaveLength(3);
  });
});

describe('pointing at a move (Step 10bm)', () => {
  it('S10bm-4: the board and the box show it; leaving puts everything back', async () => {
    await open(TEN_GRADES_GAME_ID, clocks);
    const before = boardLabel();
    const [, , , fourth] = inTiles('Your moves');
    await pointAt(fourth as HTMLElement);
    expect(boardLabel()).toBe('Position after 4. Ba4');
    expect(box()).toHaveTextContent('4. Ba4');
    expect(box()).toHaveTextContent('Inaccuracy · 20 s');
    expect(box()).toHaveTextContent('Your chance to win');
    await pointAt(document.body, 400);
    expect(boardLabel()).toBe(before);
    expect(box()).not.toHaveTextContent('4. Ba4');
  });

  /** The game with this card on Black's fourth move, "4... Nf6" (made up). */
  const told = (card: Partial<MoveExplanation>, grade: ReviewGrade) => (r: GameReview): GameReview => ({
    ...r,
    graph: r.graph.map((p) => ({ ...p, white_chance: 52 })),
    moves: r.moves.map((m) => (m.ply === 7 && m.explanation ? { ...m, grade, better: grade === 'mistake' ? m.better : null, explanation: { ...m.explanation, ...card } } : m)),
  });
  /** The box while Black's fourth move is pointed at. */
  async function boxOf(card: Partial<MoveExplanation>, grade: ReviewGrade) {
    await open(TEN_GRADES_GAME_ID, told(card, grade));
    await userEvent.click(within(sides()).getByRole('button', { name: 'Both' }));
    await pointAt(within(tiles('All moves')).getByRole('button', { name: /^4\.\.\. / }));
    return [...box().querySelectorAll('p')].map((p) => p.textContent);
  }

  it('S10bm-4, S10bo-8, S10bo-12: a weak move has the card’s own numbers, the points and the better move in bold, and the reason', async () => {
    // their mistake is your gain: the numbers are yours, as on the card (S10br-2)
    expect(await boxOf({ chance_before: 30, chance_after: 80, main: 'Nf6 loses a piece at once.' }, 'mistake')).toEqual(['Your chance to win 30% → 80% (+50). Better: Bc5', 'Nf6 loses a piece at once.']);
    expect([...box().querySelectorAll('b')].map((b) => b.textContent)).toEqual(['(+50)', 'Bc5']);
  });

  it('S10bo-6: a small loss names the better move and why', async () => {
    const card = { chance_before: 50, chance_after: 54, calm: false, main: null, fix: null, note: null, little: { uci: 'f8c5', san: 'Bc5', why: 'It stops you from playing e5, which threatens the knight on f6.' } };
    expect(await boxOf(card, 'good')).toEqual(['Your chance to win 50% → 54% (+4). Better: Bc5', 'It stops you from playing e5, which threatens the knight on f6.']);
  });

  it('S10bo-7: no real change has the graph’s number and where the game stands', async () => {
    const card = { chance_before: 50, chance_after: 51, calm: true, main: null, fix: null, little: null, situation: 'The game was level, and it still is.' };
    expect(await boxOf(card, 'good')).toEqual(['Your chance to win 52%, no real change', 'The game was level, and it still is.']);
  });

  it('S10bo-7: a weak move under 2 points names no better move, as its card', async () => {
    const main = 'Nf6 loses a pawn at once.';
    expect(await boxOf({ chance_before: 4, chance_after: 5, calm: true, fix: null, main }, 'mistake')).toEqual(['Your chance to win 4% → 5% (+1)', main]);
  });

  it('S10bo-9: a slower mate says only that', async () => {
    const mate = { chance_before: 0, chance_after: 0, calm: true, main: 'Qh2+ gives check.', fix: null, little: null, score: 'score they mate in 4 → they mate in 6', note: 'Still a forced mate, only slower.' };
    expect(await boxOf(mate, 'good')).toEqual(['Your chance to win 52%, no real change', 'Still a forced mate, only slower.']);
  });

  it('S10bm-5: a mouse that did not move shows nothing; one that rested does; after a press it must move 8 px', async () => {
    await open();
    const before = boardLabel();
    const [first, second] = inTiles('Your moves');
    fireEvent.mouseMove(first as HTMLElement, { clientX: 40, clientY: 40 });
    expect(boardLabel()).toBe(before);
    await act(() => new Promise((done) => setTimeout(done, 160)));
    expect(boardLabel()).toBe('Position after 1. e4');
    await pointAt(document.body, 500);
    fireEvent.click(second as HTMLElement, { clientX: 60, clientY: 40 });
    await userEvent.keyboard('{Home}');
    const again = inTiles('Your moves')[0] as HTMLElement;
    await pointAt(again, 63);
    expect(boardLabel()).toBe(before);
    await pointAt(again, 90);
    expect(boardLabel()).toBe('Position after 1. e4');
  });

  it('S10bm-5: the keyboard focus does the same as the mouse', async () => {
    await open();
    const [first] = inTiles('Your moves');
    fireEvent.keyDown(window, { key: 'Tab' });
    act(() => (first as HTMLElement).focus());
    expect(boardLabel()).toBe('Position after 1. e4');
    act(() => (first as HTMLElement).blur());
    expect(boardLabel()).toBe('The starting position');
  });

  it('S10bm-4: the turning point stands in the box, and Show me goes there', async () => {
    await open(TEN_GRADES_GAME_ID, (r) => ({
      ...r,
      game: { ...r.game, result: '0-1', my_color: 'white' },
      turning_point: { ply: 6, number: 4, color: 'white', san: r.moves[6]?.san ?? '', was_level: false },
    }));
    expect(box()).toHaveTextContent('the turning point');
    await userEvent.click(within(box()).getByRole('button', { name: 'Show me move 4' }));
    expect(card()).toHaveTextContent('4. Ba4');
  });
});

describe('inside a move (Step 10bm)', () => {
  it('S10bm-6, S10br-2: the top line has whose move it was and the time it took; the room holds the kinds, the sides and the moves', async () => {
    await open(TEN_GRADES_GAME_ID, clocks);
    await userEvent.keyboard('{ArrowRight}');
    expect(card().querySelector('.k-top')).toHaveTextContent('1. e4 · your move · 20 s');
    const r = room();
    // White made 5 moves: brilliant, best, good, inaccuracy, miss
    expect(within(r).getByRole('button', { name: 'Mistakes 2' })).toHaveAttribute('aria-pressed', 'true');
    expect(within(r).getByRole('button', { name: 'All 5' })).toBeInTheDocument();
    expect(within(r).getByRole('button', { name: '1 miss' })).toBeInTheDocument();
    expect(within(within(r).getByRole('group', { name: 'Your moves' })).getAllByRole('button')).toHaveLength(2);
    await userEvent.click(within(r).getByRole('button', { name: 'All 5' }));
    expect(within(within(room()).getByRole('group', { name: 'Your moves' })).getAllByRole('button')).toHaveLength(5);
  });

  it('S10bm-7: the big buttons name the kind, and [ and ] walk the same list', async () => {
    await open();
    await userEvent.keyboard('{ArrowRight}');
    expect(within(acts()).getByRole('button', { name: /^Next mistake/ })).toHaveTextContent('1 of 2');
    await userEvent.click(within(room()).getByRole('button', { name: '1 miss' }));
    expect(within(acts()).getByRole('button', { name: /^Next miss/ })).toHaveTextContent('1 of 1');
    await userEvent.keyboard(']');
    expect(card()).toHaveTextContent('5. ');
    expect(within(acts()).getByRole('button', { name: 'Previous miss' })).toBeDisabled();
    expect(within(acts()).getByRole('button', { name: 'To the start' })).toBeEnabled();
    await userEvent.click(within(room()).getByRole('button', { name: /^Mistakes/ }));
    // the tour that told about the two keys is gone (Step 10br): the buttons say them, as the others do
    expect(within(acts()).getByRole('button', { name: 'Previous mistake' })).toHaveAttribute('data-tip', expect.stringMatching(/ \(\[\)$/));
    await userEvent.click(within(acts()).getByRole('button', { name: 'Previous mistake' }));
    expect(card()).toHaveTextContent('4. Ba4');
  });

  it('S10bo-13: the next button ends with its arrow, and shows the place in the list before it', async () => {
    await open();
    const next = within(acts()).getByRole('button', { name: /^Next mistake/ });
    expect(next.textContent).toBe('Next mistake 1 of 2');
    expect(next).toHaveAttribute('data-tip', expect.stringMatching(/ \(\]\)$/));
    expect(next.lastElementChild?.tagName.toLowerCase()).toBe('svg');
  });

  it('S10bm-7: for them the words say whose', async () => {
    await open();
    await userEvent.click(within(sides()).getByRole('button', { name: 'Them' }));
    await userEvent.keyboard('{ArrowRight}');
    expect(within(acts()).getByRole('button', { name: /^Their next mistake/ })).toBeInTheDocument();
  });
});

describe('Stats (Step 10bm)', () => {
  const toStats = () => userEvent.click(within(card()).getByRole('tab', { name: 'Stats' }));

  it('S10bm-8: opening, speed, time, longest think, best and worst of both, the counts', async () => {
    await open(TEN_GRADES_GAME_ID, clocks);
    await toStats();
    await userEvent.click(screen.getByRole('button', { name: 'More about this game' }));
    await userEvent.click(screen.getByRole('switch', { name: 'Number of moves' }));
    await userEvent.keyboard('{Escape}');
    const s = stats();
    expect(within(s).getByRole('link', { name: /Italian Game · C50/ })).toHaveAttribute('href', expect.stringContaining('/openings/Italian%20Game?side=white'));
    expect(within(s).getByRole('link', { name: /Rapid 10\+0/ })).toHaveAttribute('href', expect.stringContaining('/games?q=rapid'));
    expect(within(s).getByTestId('card-time')).toHaveTextContent('1:40');
    expect(within(s).getByTestId('card-time')).toHaveTextContent('50 s');
    expect(within(s).getByTestId('card-number')).toHaveTextContent('5');
    expect(s).toHaveTextContent('Longest');
    expect(s).toHaveTextContent('Best move');
    expect(s).toHaveTextContent('Worst move');
    expect(within(s).getByRole('table', { name: 'Grade counts' })).toBeInTheDocument();
  });

  it('S10bm-8: a move goes to that move on the Moves tab; a count shows those moves until all are asked for', async () => {
    await open();
    await toStats();
    await userEvent.click(within(within(stats()).getByRole('group', { name: 'Best move' })).getByRole('button', { name: /^1\. e4/ }));
    expect(card()).toHaveTextContent('Brilliant');
    await userEvent.keyboard('{Home}');
    expect(within(card()).getByRole('tab', { name: 'Moves' })).toHaveAttribute('aria-selected', 'true');
    await toStats();
    await userEvent.click(within(stats()).getByRole('button', { name: 'Show Opponent: 1 blunder' }));
    expect(within(card()).getByRole('tab', { name: 'Moves' })).toHaveAttribute('aria-selected', 'true');
    expect(within(card()).getByRole('heading', { name: 'Their 1 blunder' })).toBeInTheDocument();
    expect(inTiles('Their moves')).toHaveLength(1);
    await userEvent.click(within(card()).getByRole('button', { name: 'Show all moves' }));
    expect(within(card()).getByRole('heading', { name: 'Your 5 moves' })).toBeInTheDocument();
  });

  it('S10bm-9: the switches act on Stats, and an old stored choice is read', async () => {
    window.localStorage.setItem('chess-coach.card.own', JSON.stringify({ side: 'opp', shows: { squares: false, time: false } }));
    await open(TEN_GRADES_GAME_ID, clocks);
    expect(within(card()).getByRole('heading', { name: 'Their 5 moves' })).toBeInTheDocument();
    await toStats();
    expect(within(stats()).queryByTestId('card-time')).toBeNull();
    expect(within(stats()).getByTestId('card-opening')).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'More about this game' }));
    const group = screen.getByRole('group', { name: 'What this card shows' });
    expect(within(group).queryByRole('switch', { name: 'Moves as coloured squares' })).toBeNull();
    await userEvent.click(within(group).getByRole('switch', { name: 'Grade counts' }));
    expect(within(stats()).queryByRole('table', { name: 'Grade counts' })).toBeNull();
  });
});

describe('games without everything (Step 10bm)', () => {
  it('S10bm-10: a study game has White and Black', async () => {
    await open(TEN_GRADES_GAME_ID, (r) => ({ ...r, game: { ...r.game, study: true } }));
    expect(within(sides()).getByRole('button', { name: 'White' })).toBeInTheDocument();
    expect(within(card()).getByRole('heading', { name: 'All 10 moves' })).toBeInTheDocument();
  });

  it('S10bm-10: with no colour known there is no You, and each colour can be chosen', async () => {
    await open(TEN_GRADES_GAME_ID, (r) => ({ ...r, game: { ...r.game, my_color: null }, turning_point: null }));
    expect(within(sides()).queryByRole('button', { name: 'You' })).toBeNull();
    await userEvent.click(within(sides()).getByRole('button', { name: 'Black' }));
    expect(within(card()).getByRole('heading', { name: 'Black’s 5 moves' })).toBeInTheDocument();
  });

  it('S10bm-10: not analysed has its moves and no grades; no clocks has no time', async () => {
    const good = new FakeClient({ ...base(), analysed: false });
    renderApp(good, '/games/11');
    expect(await screen.findByRole('heading', { name: 'Not analysed yet' })).toBeInTheDocument();
    expect(inTiles('Your moves')).toHaveLength(5);
    await userEvent.click(within(card()).getByRole('tab', { name: 'Stats' }));
    expect(within(stats()).queryByRole('table', { name: 'Grade counts' })).toBeNull();
    expect(stats()).not.toHaveTextContent('Best move');
    expect(within(stats()).queryByTestId('card-time')).toBeNull();
  });

  it('S10bm-10: one move and no moves', async () => {
    await open(TEN_GRADES_GAME_ID, (r) => ({ ...r, moves: r.moves.slice(0, 1), graph: r.graph.slice(0, 2), turning_point: null }));
    expect(within(card()).getByRole('heading', { name: 'Your 1 move' })).toBeInTheDocument();
  });

  it('S10bm-10: a game of no moves says so', async () => {
    await open(TEN_GRADES_GAME_ID, (r) => ({ ...r, moves: [], graph: r.graph.slice(0, 1), turning_point: null }));
    expect(within(card()).getByRole('heading', { name: 'Your 0 moves' })).toBeInTheDocument();
    expect(card()).toHaveTextContent('No moves here.');
  });
});
