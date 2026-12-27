import { describe, expect, it } from 'vitest';
import type { DrillView } from '../api/client';
import { filterOf, filtering, queryOf, statesOf, walkQuery, withState } from './puzzleFilter';
import { type Tried, chosenDrills, inOrder, keeps, stateLine } from './puzzleHistory';

const TODAY = '2026-12-22';
const at = (y: number, m: number, d: number, h = 12, min = 0) => new Date(y, m - 1, d, h, min).getTime() / 1000;

const row = (patch: Partial<Tried>): Tried => ({ state: 'solved', at: null, day: '2026-12-20', dueToday: false, game: '2026-12-01', words: 'rival7 Sicilian Defense Hung a piece', number: 12, ...patch });
const chosen = (query: string) => filterOf(new URLSearchParams(query));
const found = (r: Tried, q: string) => keeps(r, chosen(`q=${encodeURIComponent(q)}`), TODAY);

describe('the list of all puzzles and endgames (Step 10bf)', () => {
  it('10bf-7: search finds the opponent, the opening, the kind of mistake and the puzzle number', () => {
    const r = row({});
    for (const q of ['rival', 'sicilian', 'hung a piece', 'RIVAL7 sicilian', '12', 'puzzle 12', '#12', '']) {
      expect(found(r, q), q).toBe(true);
    }
    for (const q of ['french', '13', 'puzzle 1', 'runmate french']) {
      expect(found(r, q), q).toBe(false);
    }
  });

  it('10bf-7: dates the way people type them', () => {
    const r = row({ day: '2026-12-20' });
    for (const q of ['20 dec', '20 december', '20 dec 2026', 'dec 20', 'dec 2026', 'december', '20th Dec', '20 dec sicilian']) {
      expect(found(r, q), q).toBe(true);
    }
    for (const q of ['21 dec', '20 nov', '20 dec 2025', 'nov 2026', 'today', 'yesterday', '2 dec']) {
      expect(found(r, q), q).toBe(false);
    }
    expect(found(row({ day: '2026-12-22' }), 'today')).toBe(true);
    expect(found(row({ day: '2026-12-21' }), 'yesterday')).toBe(true);
    expect(found(row({ state: 'new', day: null }), '20 dec')).toBe(false);
  });

  it('10bf-7: the day of a try with a time is the laptop day, whatever day was stored', () => {
    expect(found(row({ day: '2026-12-19', at: at(2026, 12, 20, 0, 30) }), '20 dec')).toBe(true);
  });

  it('10bf-6: state chips, and due today never counts a new one', () => {
    const is = (r: Tried, state: string) => keeps(r, chosen(`state=${state}`), TODAY);
    expect(is(row({ state: 'wrong' }), 'wrong')).toBe(true);
    expect(is(row({ state: 'solved' }), 'wrong')).toBe(false);
    expect(is(row({ state: 'new', day: null }), 'new')).toBe(true);
    expect(is(row({ state: 'wrong', dueToday: true }), 'due')).toBe(true);
    expect(is(row({ state: 'new', day: null, dueToday: true }), 'due')).toBe(false);
    expect(is(row({ state: 'solved' }), 'due')).toBe(false);
  });

  it('S10bj-6: more than one state may be chosen, and any of them keeps a row', () => {
    const is = (r: Tried, state: string) => keeps(r, chosen(`state=${encodeURIComponent(state)}`), TODAY);
    expect(is(row({ state: 'wrong' }), 'wrong,new')).toBe(true);
    expect(is(row({ state: 'new', day: null }), 'wrong,new')).toBe(true);
    expect(is(row({ state: 'solved' }), 'wrong,new')).toBe(false);
    expect(is(row({ state: 'solved', dueToday: true }), 'wrong,due')).toBe(true);
    // a chip adds its state or takes it off, and the last one off leaves no state at all
    expect(withState(chosen('state=wrong'), 'new')).toBe('wrong,new');
    expect(withState(chosen('state=wrong,new'), 'wrong')).toBe('new');
    expect(withState(chosen('state=new'), 'new')).toBeNull();
    expect(statesOf(chosen(''))).toEqual([]);
  });

  it('S10bj-7: "last 7 days", "last 30 days" and two dates are read in the search box', () => {
    const is = (day: string | null, q: string) => found(row({ day, state: day === null ? 'new' : 'solved' }), q);
    expect(is('2026-12-16', 'last 7 days')).toBe(true);
    expect(is('2026-12-15', 'last 7 days')).toBe(false);
    expect(is('2026-12-23', 'last 7 days')).toBe(false);
    expect(is('2026-11-23', 'in the last 30 days')).toBe(true);
    expect(is('2026-11-22', 'last 30 days')).toBe(false);
    expect(is('2026-12-22', 'last 1 day')).toBe(true);
    expect(is('2026-12-21', 'last 1 day')).toBe(false);
    expect(is(null, 'last 30 days')).toBe(false);
    expect(is('2026-12-20', 'sicilian last 7 days')).toBe(true);
    expect(is('2026-12-20', 'french last 7 days')).toBe(false);
    for (const q of ['10 dec to 12 dec', 'between 10 dec and 12 dec', 'from 10 december to 12 december 2026', '10 dec - 12 dec']) {
      expect(['2026-12-09', '2026-12-10', '2026-12-12', '2026-12-13'].map((day) => is(day, q)), q).toEqual([false, true, true, false]);
    }
    // with no year it is the last such time: over the turn of a year too, and up to a day still to come
    expect(['2025-12-27', '2025-12-28', '2026-01-03', '2026-01-04'].map((day) => is(day, '28 dec to 3 jan'))).toEqual([false, true, true, false]);
    expect(['2026-12-20', '2026-12-22'].map((day) => is(day, '20 dec to 25 dec'))).toEqual([true, true]);
    // two dates with words between them are no range, and "last 7 moves" is no date
    expect(is('2026-12-20', 'last 7 moves')).toBe(false);
  });

  it('S10bj-7: one sort for every row: by the game, or by the last try, with what is not known at the end', () => {
    const rows = [
      row({ number: 1, state: 'new', day: null, game: '2026-12-03' }),
      row({ number: 2, day: '2026-12-01', game: '2026-12-01' }),
      row({ number: 3, day: '2026-12-05', at: at(2026, 12, 5, 9), game: '' }),
      row({ number: 4, day: '2026-12-05', at: at(2026, 12, 5, 18), game: '2026-12-02' }),
    ];
    const ids = (order: string | null) => inOrder(rows, order, (r) => r).map((r) => r.number);
    expect(ids(null)).toEqual([1, 2, 3, 4]);
    expect(ids('newest-game')).toEqual([1, 4, 2, 3]);
    expect(ids('oldest-game')).toEqual([2, 4, 1, 3]);
    expect(ids('last')).toEqual([4, 3, 2, 1]);
    // a name nobody knows is the usual order
    expect(ids('sideways')).toEqual([1, 2, 3, 4]);
  });

  it('S10bj-6: with more than one state the wrong ones come first, the newest try first, then the new, then the solved', () => {
    const drill = (n: number, state: string, last_at: number | null) => ({ game_id: n, date: `2026-12-0${String(n)}`, state, last_at, due: false, opponent: 'x', opening: '' }) as unknown as DrillView;
    const rows = [drill(1, 'solved', at(2026, 12, 9)), drill(2, 'wrong', at(2026, 12, 5)), drill(3, 'new', null), drill(4, 'wrong', at(2026, 12, 7)), drill(5, 'new', null)];
    const ids = (query: string) => chosenDrills(rows, chosen(query), TODAY).map((d) => d.game_id);
    expect(ids('state=wrong,new')).toEqual([4, 2, 3, 5]);
    expect(ids('state=new,wrong,solved')).toEqual([4, 2, 3, 5, 1]);
    // one state keeps the usual order, and a sort that was asked for wins
    expect(ids('state=wrong')).toEqual([2, 4]);
    expect(ids('state=wrong,new&order=newest-game')).toEqual([5, 4, 3, 2]);
  });

  it('10bf-9: the line on a card, with no made-up time', () => {
    expect(stateLine(row({ state: 'solved', at: at(2026, 12, 22, 21, 14) }))).toBe('Solved, 22 Dec 2026, 21:14');
    expect(stateLine(row({ state: 'wrong', day: '2026-12-20' }))).toBe('Got wrong, 20 Dec 2026');
    expect(stateLine(row({ state: 'new', day: null }))).toBe('New');
  });

  it('10bf-10: the choice is in the address, and old addresses still work', () => {
    const query = '?all=1&view=endgames&state=wrong%2Cnew&q=20%20dec&order=oldest-game';
    expect(queryOf(chosen(query.slice(1)))).toBe(query);
    expect(filtering(chosen('state=solved'))).toBe(true);
    expect(filtering(chosen('q=x'))).toBe(true);
    expect(filtering(chosen('order=last'))).toBe(true);
    expect(filtering(chosen('all=1'))).toBe(false);
    // Start keeps the list's choice in the address, so Back opens the same list
    expect(walkQuery(chosen('state=wrong,new'))).toBe('?state=wrong%2Cnew&walk=1');
    expect(walkQuery(chosen(''))).toBe('?walk=1');
    const old = chosen('group=reason%3Asilly&fresh=1');
    expect(old.fresh).toBe(true);
    expect(queryOf(old)).toBe('?group=reason%3Asilly&fresh=1');
  });
});
