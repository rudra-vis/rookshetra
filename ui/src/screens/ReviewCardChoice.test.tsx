import { act, cleanup, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { FakeClient, sampleGames, savedSettings, studyCardOf } from '../api/fake';
import { sampleReview } from '../api/fixtures';
import { ApiFailure, type GameReview, type GameSummary } from '../api/client';
import { renderApp, withOverrides } from '../test-utils';
import { saveChoice, usualChoice } from './cardChoice';
import { rememberMove } from './reviewMemory';

beforeEach(() => window.localStorage.clear());

const SWITCHES = ['Number of moves', 'Grade counts', 'Time used', 'Opening', 'Turning point'];
const base = () => ({ settings: savedSettings(), games: sampleGames(12), analysed: true });

/** The game, changed as a test needs it. */
function changed(change: (r: GameReview) => GameReview) {
  const good = new FakeClient(base());
  return withOverrides(good, { reviewGame: (id) => good.reviewGame(id).then(change) });
}

const clocks = (r: GameReview): GameReview => ({
  ...r,
  turning_point: { ply: 4, number: 3, color: 'white', san: r.moves[4]?.san ?? '', was_level: true },
  game: { ...r.game, time_control: '600+0' },
  moves: r.moves.map((m, i) => ({ ...m, clock_ms: 600_000 - Math.floor(i / 2) * (m.color === 'white' ? 20_000 : 10_000) })),
});

const card = () => screen.getByRole('region', { name: 'This move' });
// Step 10bm: the squares are the move buttons of the Moves tab; the rows of facts are on the Stats tab
const squares = () => within(within(card()).getByRole('group', { name: /^(Your|Their|All|White’s|Black’s) moves$/ })).queryAllByRole('button');
const tab = (name: 'Moves' | 'Stats') => userEvent.click(within(card()).getByRole('tab', { name }));
/** A move button's spoken name, "3... a6, Mistake". */
const spoken = (b: HTMLElement) => b.querySelector('.visually-hidden')?.textContent ?? '';
/** A row of numbers on the Stats tab as its cells read, "Moves|5|5". */
const cells = (id: string) => [...within(card()).getByTestId(id).children].map((c) => c.textContent ?? '').join('|');
const ready = () => screen.findByRole('group', { name: 'Mistakes' }, { timeout: 3000 });
const menu = async () => {
  await userEvent.click(screen.getByRole('button', { name: 'More about this game' }));
  return screen.getByRole('group', { name: 'What this card shows' });
};
const press = (group: HTMLElement, name: string) => userEvent.click(within(group).getByRole('button', { name }));
const flip = (group: HTMLElement, name: string) => userEvent.click(within(group).getByRole('switch', { name }));

describe('the turning point in the box', () => {
  // S10bl-3: "turned the game" only when the loser stood level just before the move. S10bo-15: nothing else is said about it
  const lost = (was_level: boolean, result: '1-0' | '0-1') => (r: GameReview): GameReview => ({
    ...r,
    game: { ...r.game, result, my_color: 'white', study: false },
    turning_point: { ply: result === '0-1' ? 4 : 5, number: 3, color: result === '0-1' ? 'white' : 'black', san: r.moves[4]?.san ?? '', was_level },
    moves: r.moves.map((m) => (m.explanation === null ? m : { ...m, explanation: { ...m.explanation, calm: false } })),
  });
  it.each([
    [true, '0-1', 'turned the game'],
    [false, '0-1', 'the turning point'],
    [true, '1-0', 'turned the game'],
    [false, '1-0', 'the turning point'],
  ] as const)('level before %s, result %s', async (was, result, words) => {
    renderApp(changed(lost(was, result)), '/games/11');
    await ready();
    const box = within(card()).getByTestId('rv-box');
    expect(box).toHaveTextContent(words);
    expect(box).not.toHaveTextContent(/until then|decided it/);
    // the first line, the chance and the card's own sentence
    expect(box.children).toHaveLength(3);
  });
});

describe('the usual card', () => {
  it('shows your moves, the opening, the grades and the turning point; the count of moves only when it is asked for (S10bo-14)', async () => {
    renderApp(changed(clocks), '/games/11');
    await ready();
    expect(within(card()).getByRole('heading', { name: 'Your 5 moves' })).toBeInTheDocument();
    expect(squares()).toHaveLength(5);
    expect(within(card()).getByRole('button', { name: /^Show me move/ })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: /^Next mistake/ })).toBeInTheDocument();
    await tab('Stats');
    expect(within(card()).queryByTestId('card-number')).toBeNull();
    await flip(await menu(), 'Number of moves');
    expect(cells('card-number')).toBe('Moves|5|5');
    expect(within(card()).getByTestId('card-opening')).toHaveTextContent('Italian Game · C50');
    expect(cells('card-time')).toMatch(/^Time used\|40 s\|1:20\|Longest\|2\.\.\. Nc610 s\|[^|]+20 s$/);
    expect(within(card()).getByRole('table', { name: 'Grade counts' })).toBeInTheDocument();
  });

  it('counts the grades as The game in numbers does, only those that happened', async () => {
    renderApp(new FakeClient(base()), '/games/10');
    await ready();
    await tab('Stats');
    const table = within(card()).getByRole('table', { name: 'Grade counts' });
    const heads = within(table).getAllByRole('columnheader').slice(1).map((h) => h.getAttribute('aria-label') ?? h.textContent);
    const values = within(table)
      .getAllByRole('row')
      .slice(1)
      .map((r) => within(r).getAllByRole('cell').map((c) => c.textContent));
    const group = await menu();
    expect(group).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: /^The game in numbers/ }));
    const numbers = within(screen.getByRole('region', { name: 'The game in numbers table' })).getByRole('table');
    for (const [i, grade] of heads.entries()) {
      const row = within(numbers).getByRole('row', { name: new RegExp(`^${grade ?? ''} `) });
      const [white, black] = within(row).getAllByRole('cell').map((c) => c.textContent);
      expect([values[0]?.[i], values[1]?.[i]], grade ?? '').toEqual([white, black]);
      expect(white !== '0' || black !== '0').toBe(true);
    }
  });

  it('says nothing about an opening it does not know, and no time without clocks', async () => {
    renderApp(new FakeClient(base()), '/games/12');
    await ready();
    await tab('Stats');
    expect(within(card()).queryByTestId('card-opening')).toBeNull();
    expect(within(card()).queryByTestId('card-time')).toBeNull();
  });
});

describe('What this card shows', () => {
  it('has each switch, takes its row off the card at once and puts it back, and stays open', async () => {
    renderApp(changed(clocks), '/games/11');
    await ready();
    const present: Record<string, () => unknown> = {
      'Number of moves': () => within(card()).queryByTestId('card-number'),
      'Grade counts': () => within(card()).queryByRole('table', { name: 'Grade counts' }),
      'Time used': () => within(card()).queryByTestId('card-time'),
      Opening: () => within(card()).queryByTestId('card-opening'),
    };
    await tab('Stats');
    const group = await menu();
    // the usual card does not have the number of moves: the heading of the other tab says it
    expect(present['Number of moves']?.()).toBeNull();
    await flip(group, 'Number of moves');
    for (const name of Object.keys(present)) {
      expect(present[name]?.(), name).not.toBeNull();
      await flip(group, name);
      expect(present[name]?.(), name).toBeNull();
      expect(within(group).getByRole('switch', { name })).toHaveAttribute('aria-checked', 'false');
    }
    // the turning point is on the Moves tab: the box and the heading
    await userEvent.keyboard('{Escape}');
    await tab('Moves');
    const turn = () => within(card()).queryByRole('button', { name: /^Show me move/ });
    expect(turn()).not.toBeNull();
    const again = await menu();
    await flip(again, 'Turning point');
    expect(turn()).toBeNull();
    expect(within(card()).getByRole('heading', { level: 2 })).toHaveTextContent('You won');
    await press(again, 'Back to the usual');
    expect(turn()).not.toBeNull();
    await userEvent.keyboard('{Escape}');
    await tab('Stats');
    for (const name of Object.keys(present)) {
      expect(present[name]?.() !== null, name).toBe(name !== 'Number of moves');
    }
    expect(SWITCHES).toHaveLength(Object.keys(present).length + 1);
  });

  it('says where these rows are', async () => {
    renderApp(new FakeClient(base()), '/games/10?move=3');
    await ready();
    expect(await menu()).toHaveTextContent('are on the Stats tab of the first card (the Home key).');
  });

  it('Them: their squares, their grades to step through, and the button says so', async () => {
    renderApp(new FakeClient(base()), '/games/10');
    await ready();
    const group = await menu();
    await press(group, 'Them');
    expect(within(card()).getByRole('heading', { name: 'Their 5 moves' })).toBeInTheDocument();
    const marked = squares().filter((s) => /(Inaccuracy|Mistake|Miss|Blunder)$/.test(spoken(s)));
    expect(marked.every((s) => /^\d+\.\.\. /.test(spoken(s)))).toBe(true);
    const button = screen.getByRole('button', { name: /^Their next mistake/ });
    expect(button).toHaveTextContent(`1 of ${String(marked.length)}`);
    await userEvent.keyboard('{Escape}]');
    expect(card()).toHaveTextContent('their move');
  });

  it('Both: the moves in pairs, and the button says whose mistake is next', async () => {
    renderApp(new FakeClient(base()), '/games/10');
    await ready();
    await press(await menu(), 'Both');
    expect(within(card()).getByRole('heading', { name: 'All 10 moves' })).toBeInTheDocument();
    expect(squares()).toHaveLength(10);
    const all = squares().filter((s) => /(Inaccuracy|Mistake|Miss|Blunder)$/.test(spoken(s)));
    const button = screen.getByRole('button', { name: /^(Your|Their) next mistake/ });
    expect(button).toHaveTextContent(`1 of ${String(all.length)}`);
  });

  it('is remembered for the next game and after a restart, own and study games apart', async () => {
    const client = new FakeClient({ ...base(), studyCards: [studyCardOf(900, 'analysed')] });
    renderApp(client, '/games/10');
    await ready();
    const group = await menu();
    await press(group, 'Both');
    await flip(group, 'Grade counts');
    cleanup();
    renderApp(client, '/games/11');
    await ready();
    expect(squares()).toHaveLength(10);
    await tab('Stats');
    expect(within(card()).queryByRole('table', { name: 'Grade counts' })).toBeNull();
    cleanup();
    renderApp(client, '/games/900');
    await ready();
    await tab('Stats');
    expect(within(card()).getByRole('table', { name: 'Grade counts' })).toBeInTheDocument();
    await tab('Moves');
    const study = await menu();
    expect(within(study).getByRole('button', { name: 'Both' })).toHaveAttribute('aria-pressed', 'true');
    await press(study, 'Black');
    await userEvent.keyboard('{Escape}');
    expect(within(card()).getByRole('heading', { name: 'Black’s 5 moves' })).toBeInTheDocument();
    expect(screen.getByRole('button', { name: /^Next mistake/ })).toBeInTheDocument();
  });

  it('a study game counts White and Black, and Both says whose mistake is next', async () => {
    renderApp(new FakeClient({ ...base(), studyCards: [studyCardOf(900, 'analysed')] }), '/games/900');
    await ready();
    expect(screen.getByRole('button', { name: /^(White|Black)’s next mistake/ })).toBeInTheDocument();
    await tab('Stats');
    await flip(await menu(), 'Number of moves');
    expect(cells('card-number')).toBe('Moves|5|5');
    expect(within(card()).getByTestId('rv-stats')).toHaveTextContent(/White.*Black/);
  });

  it('a game with no colour known offers no You and Them and shows both sides', async () => {
    renderApp(changed((r) => ({ ...r, game: { ...r.game, my_color: null }, moves: r.moves.map((m) => ({ ...m, mine: false })) })), '/games/10');
    await ready();
    expect(within(card()).getByRole('heading', { name: 'All 10 moves' })).toBeInTheDocument();
    const group = await menu();
    expect(within(group).queryByRole('button', { name: 'You' })).toBeNull();
    expect(within(group).queryByRole('button', { name: 'Them' })).toBeNull();
  });

  it('a game not analysed yet shows what needs no engine', async () => {
    const good = new FakeClient({ ...base(), analysed: false });
    renderApp(withOverrides(good, { reviewGame: (id) => good.reviewGame(id).then(clocks) }), '/games/11');
    expect(await screen.findByRole('heading', { name: 'Not analysed yet' })).toBeInTheDocument();
    expect(squares()).toHaveLength(5);
    expect(squares()[0]?.style.getPropertyValue('--g'), 'no grade, no colour').toBe('');
    await tab('Stats');
    await flip(await menu(), 'Number of moves');
    expect(cells('card-number')).toBe('Moves|5|5');
    expect(within(card()).getByTestId('card-opening')).toBeInTheDocument();
    expect(within(card()).getByTestId('card-time')).toBeInTheDocument();
    expect(within(card()).queryByRole('table')).toBeNull();
    await flip(screen.getByRole('group', { name: 'What this card shows' }), 'Time used');
    expect(within(card()).queryByTestId('card-time')).toBeNull();
  });

  it('counts a very short game and a very long one', async () => {
    saveChoice('own', { ...usualChoice('own'), shows: { ...usualChoice('own').shows, number: true } });
    renderApp(changed((r) => ({ ...r, moves: r.moves.slice(0, 1) })), '/games/11');
    await ready();
    await tab('Stats');
    expect(cells('card-number')).toBe('Moves|0|1');
    cleanup();
    const long = sampleReview({ ...(sampleGames(12)[1] as GameSummary), id: 99 }, true);
    const many = Array.from({ length: 240 }, (_, i) => ({ ...(long.moves[i % 4] as GameReview['moves'][number]), ply: i, number: Math.floor(i / 2) + 1, color: i % 2 === 0 ? 'white' : 'black', mine: i % 2 === 1 }));
    renderApp(changed((r) => ({ ...r, moves: many, graph: [] })), '/games/11');
    await ready();
    expect(squares()).toHaveLength(120);
    await tab('Stats');
    expect(cells('card-number')).toBe('Moves|120|120');
  });
});

describe('the star in the three-dot menu (S10br-10)', () => {
  it('says where the game is found again, stays open, and takes the star off again', async () => {
    const client = new FakeClient(base());
    renderApp(client, '/games/11');
    await ready();
    await menu();
    const items = screen.getByRole('dialog', { name: 'More about this game' });
    const names = () => within(items).getAllByRole('button').concat(within(items).getAllByRole('link')).map((b) => b.textContent);
    expect(names()).toContain('Star this gameFind it again under Starred, on Games');
    await userEvent.click(within(items).getByRole('button', { name: /^Star this game/ }));
    expect(client.calls).toContain('setStar:11:true');
    expect(within(items).getByRole('button', { name: /^Starred/ })).toHaveTextContent('Press to take the star off');
    await userEvent.click(within(items).getByRole('button', { name: /^Starred/ }));
    expect(client.calls).toContain('setStar:11:false');
    expect(within(items).getByRole('button', { name: /^Star this game/ })).toBeInTheDocument();
  });

  it('shows a star that was put on before, and says why when one cannot be kept', async () => {
    const good = new FakeClient({ ...base(), starred: [11] });
    renderApp(withOverrides(good, { setStar: () => Promise.reject(new ApiFailure({ code: 'not_found', message: 'That game is not here any more.' })) }), '/games/11');
    await ready();
    await menu();
    await userEvent.click(screen.getByRole('button', { name: /^Starred/ }));
    expect(await screen.findByRole('alert')).toHaveTextContent('That game is not here any more.');
    expect(screen.getByRole('button', { name: /^Starred/ })).toBeInTheDocument();
  });

  it('keeps one star at a time: a press while one is being kept does nothing', async () => {
    const asked: boolean[] = [];
    let kept: () => void = () => undefined;
    const slow = withOverrides(new FakeClient(base()), {
      setStar: (_, on) => {
        asked.push(on);
        return new Promise<void>((done) => (kept = done));
      },
    });
    renderApp(slow, '/games/11');
    await ready();
    await menu();
    await userEvent.click(screen.getByRole('button', { name: /^Star this game/ }));
    await userEvent.click(screen.getByRole('button', { name: /^Starred/ }));
    expect(asked, 'two at once could be kept in the wrong order').toEqual([true]);
    await act(async () => kept());
    await userEvent.click(screen.getByRole('button', { name: /^Starred/ }));
    expect(asked).toEqual([true, false]);
  });
});

describe('Resumed at move N (S10br-4)', () => {
  it('is said once when a game opens where it was left, and goes away with the first step', async () => {
    rememberMove(11, 6);
    renderApp(new FakeClient(base()), '/games/11');
    await ready();
    expect(card()).toHaveTextContent('Resumed at move 3. Start from the beginning');
    await userEvent.keyboard('{ArrowRight}');
    expect(card()).not.toHaveTextContent('Resumed');
    await userEvent.keyboard('{ArrowLeft}');
    expect(card()).not.toHaveTextContent('Resumed');
  });

  it('is not said when a link names the move, or the game was left at its start', async () => {
    rememberMove(11, 6);
    renderApp(new FakeClient(base()), '/games/11?move=4');
    await ready();
    expect(card()).not.toHaveTextContent('Resumed');
    cleanup();
    rememberMove(11, 0);
    renderApp(new FakeClient(base()), '/games/11');
    await ready();
    expect(screen.queryByText(/Resumed/)).toBeNull();
  });
});
