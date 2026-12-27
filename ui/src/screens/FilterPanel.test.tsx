import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import { FakeClient, sampleGames, savedSettings } from '../api/fake';
import type { SearchFacets } from '../api/client';
import { renderApp } from '../test-utils';
import { buildText, FilterPanel, OPENINGS_SHOWN, rangeWord, setDates, setRange, toggleValue } from './FilterPanel';

const value = (word: string, label: string, count: number, selected = false) => ({ word, label, count, selected });

function facetsOf(over: Partial<SearchFacets> = {}): SearchFacets {
  return {
    total: 12,
    all: 12,
    view: 'own',
    applied: [],
    not_understood: [],
    groups: [
      { kind: 'result', title: 'Result', range: null, values: [value('won', 'Won', 5), value('lost', 'Lost', 4), value('drawn', 'Drawn', 0)] },
      { kind: 'accuracy', title: 'Accuracy', values: [], range: { min: 40, max: 95, from: null, to: null } },
      { kind: 'rating', title: 'Your rating', values: [], range: { min: 104, max: 2496, from: null, to: null } },
    ],
    ...over,
  };
}

describe('the words the panel makes (S10ab-7)', () => {
  it('S10ab-7: the text is the canonical words of the filters, then the words not understood', () => {
    expect(buildText([{ kind: 'result', word: 'lost' }, { kind: 'colour', word: 'black' }], ['blah'])).toBe('lost black blah');
    expect(buildText([], [])).toBe('');
  });

  it('S10ab-7: ticking adds a value, unticking takes it away, and the other words stay', () => {
    const f = facetsOf({ applied: [{ kind: 'colour', word: 'black' }], not_understood: ['blah'] });
    expect(toggleValue(f, 'result', value('lost', 'Lost', 4))).toBe('black lost blah');
    expect(toggleValue(f, 'colour', value('black', 'Black', 3, true))).toBe('blah');
  });

  it('S10o-11: the Has a values for a missed fork, pin, free piece and back-rank mate make their search words', () => {
    const f = facetsOf();
    for (const [word, label] of [
      ['has missed fork', 'Missed fork'],
      ['has missed pin', 'Missed pin'],
      ['has missed free piece', 'Missed free piece'],
      ['has missed back-rank mate', 'Missed back-rank mate'],
    ] as const) {
      expect(toggleValue(f, 'has', value(word, label, 0))).toBe(word);
    }
  });

  it('S10ab-7: a slider replaces the words of its own kind, and puts back the default when it is not cut', () => {
    const f = facetsOf({ applied: [{ kind: 'accuracy', word: 'accuracy between 20 and 90' }, { kind: 'result', word: 'lost' }] });
    expect(setRange(f, 'accuracy', 40, 60, 40, 95)).toBe('lost accuracy between 40 and 60');
    expect(setRange(f, 'accuracy', 40, 95, 40, 95)).toBe('lost');
    expect(rangeWord('rating', 100, 300)).toBe('rating between 100 and 300');
    expect(rangeWord('rival', 100, 300)).toBe('rival between 100 and 300');
    expect(rangeWord('moves', 20, 40)).toBe('between 20 and 40 moves');
  });

  it('S10ab-7: the date boxes make since or between, and keep the presets', () => {
    const f = facetsOf({ applied: [{ kind: 'date', word: 'last 7 days' }, { kind: 'date', word: 'since 2026-01-01' }, { kind: 'result', word: 'won' }] });
    expect(setDates(f, '2026-03-01', '')).toBe('last 7 days won since 2026-03-01');
    expect(setDates(f, '2026-03-01', '2026-04-01')).toBe('last 7 days won between 2026-03-01 and 2026-04-01');
    expect(setDates(f, '', '')).toBe('last 7 days won');
  });
});

describe('the panel on its own (S10ab-3, S10ab-4, S10ab-5)', () => {
  it('S10ab-3: every value is a checkbox with its count; a zero is grey, never hidden', () => {
    render(<FilterPanel facets={facetsOf()} onText={() => undefined} onClear={() => undefined} onClose={() => undefined} />);
    const drawn = screen.getByRole('checkbox', { name: 'Drawn 0' });
    expect(drawn.closest('label')).toHaveAttribute('data-zero');
    expect(screen.getByRole('checkbox', { name: 'Lost 4' })).not.toBeChecked();
  });

  it('S10ab-3: ticking calls onText with the new words', async () => {
    const onText = vi.fn();
    render(<FilterPanel facets={facetsOf()} onText={onText} onClear={() => undefined} onClose={() => undefined} />);
    await userEvent.click(screen.getByRole('checkbox', { name: 'Lost 4' }));
    expect(onText).toHaveBeenCalledWith('lost');
  });

  it('S10ab-4: a slider sends one search after a pause, not one per step', async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    const onText = vi.fn();
    render(<FilterPanel facets={facetsOf()} onText={onText} onClear={() => undefined} onClose={() => undefined} />);
    const to = screen.getByRole('slider', { name: 'Accuracy, to' });
    fireEvent.change(to, { target: { value: '70' } });
    fireEvent.change(to, { target: { value: '60' } });
    expect(onText).not.toHaveBeenCalled();
    await act(async () => {
      await vi.advanceTimersByTimeAsync(400);
    });
    expect(onText).toHaveBeenCalledTimes(1);
    expect(onText).toHaveBeenCalledWith('accuracy between 40 and 60');
    vi.useRealTimers();
  });

  it('S10ab-4: rating sliders snap to 10 points', () => {
    render(<FilterPanel facets={facetsOf()} onText={() => undefined} onClear={() => undefined} onClose={() => undefined} />);
    const from = screen.getByRole('slider', { name: 'Your rating, from' });
    expect(from).toHaveAttribute('step', '10');
    expect(from).toHaveAttribute('min', '100');
    expect(screen.getByRole('slider', { name: 'Your rating, to' })).toHaveAttribute('max', '2500');
  });

  it('S10ab-5: the opening list shows the top 10 and More shows the rest', async () => {
    const families = Array.from({ length: 14 }, (_, i) => value(`family ${String(i)}`, `Family ${String(i)}`, 14 - i));
    const f = facetsOf({ groups: [{ kind: 'opening', title: 'Opening', range: null, values: families }] });
    render(<FilterPanel facets={f} onText={() => undefined} onClear={() => undefined} onClose={() => undefined} />);
    expect(screen.getAllByRole('checkbox')).toHaveLength(OPENINGS_SHOWN);
    await userEvent.click(screen.getByRole('button', { name: 'More (4)' }));
    expect(screen.getAllByRole('checkbox')).toHaveLength(14);
    await userEvent.click(screen.getByRole('button', { name: 'Fewer' }));
    expect(screen.getAllByRole('checkbox')).toHaveLength(OPENINGS_SHOWN);
  });

  it('S10ab-5: a ticked family past the top 10 stays on the list', () => {
    const families = Array.from({ length: 14 }, (_, i) => value(`family ${String(i)}`, `Family ${String(i)}`, 14 - i, i === 12));
    render(<FilterPanel facets={facetsOf({ groups: [{ kind: 'opening', title: 'Opening', range: null, values: families }] })} onText={() => undefined} onClear={() => undefined} onClose={() => undefined} />);
    expect(screen.getByRole('checkbox', { name: 'Family 12 2' })).toBeChecked();
  });

  it('S10ab-8: before the counts arrive the panel says so, and Clear all and Done work', async () => {
    const onClear = vi.fn();
    const onClose = vi.fn();
    render(<FilterPanel facets={null} onText={() => undefined} onClear={onClear} onClose={onClose} />);
    expect(screen.getByText('Counting your games…')).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Clear all' }));
    await userEvent.click(screen.getByRole('button', { name: 'Done' }));
    expect(onClear).toHaveBeenCalled();
    expect(onClose).toHaveBeenCalled();
  });
});

describe('the panel and the search bar are one model (S10ab-1, S10ab-2, S10ab-6, S10ab-9)', () => {
  const client = () => new FakeClient({ settings: savedSettings(), games: sampleGames(12), analysed: true });
  /** The Filters button opens the window (Step 10ax: one button at every window size). */
  const open = async () => {
    await userEvent.click(await screen.findByRole('button', { name: /^Filters/ }));
    return screen.findByRole('dialog', { name: 'Filters' });
  };
  const panel = () => screen.getByRole('dialog', { name: 'Filters' });

  it('S10ab-1: ticking Lost writes the word into the bar, shows the chip and narrows the cards', async () => {
    renderApp(client(), '/games');
    const lost = await within(await open()).findByRole('checkbox', { name: /^Lost/ });
    await userEvent.click(lost);
    expect(screen.getByRole('searchbox')).toHaveValue('lost');
    await waitFor(() => expect(screen.getByRole('checkbox', { name: /^Lost/ })).toBeChecked());
    expect(await screen.findByText(/\d+ of 12 games/)).toBeInTheDocument();
    const results = await screen.findAllByText('Lost', { selector: '.gres' });
    expect(results.length).toBeGreaterThan(0);
  });

  it('S10ab-2: typing a word ticks its box (typing sicilian ticks Opening: Sicilian)', async () => {
    renderApp(client(), '/games');
    const bar = await screen.findByRole('searchbox');
    await userEvent.type(bar, 'sicilian');
    await open();
    await waitFor(() => expect(within(panel()).getByRole('checkbox', { name: /^Sicilian/ })).toBeChecked(), { timeout: 3000 });
  });

  it('S10ab-1: ticking and typing give the same cards', async () => {
    const ticked = renderApp(client(), '/games');
    await userEvent.click(await within(await open()).findByRole('checkbox', { name: /^Lost/ }));
    await userEvent.click(within(panel()).getByRole('checkbox', { name: /^Black/ }));
    const names = async () => (await screen.findAllByRole('link', { name: /against/ })).map((a) => a.getAttribute('href'));
    await waitFor(async () => expect(await screen.findByText(/\d+ of 12 games/)).toBeInTheDocument());
    const viaPanel = await names();
    ticked.unmount();
    renderApp(client(), '/games?q=lost black');
    await screen.findByText(/\d+ of 12 games/);
    expect(await names()).toEqual(viaPanel);
  });

  it('S10ab-6: Sort is a button with the order\'s name; a pick writes the key to the address and most mistakes puts the game with the most first', async () => {
    renderApp(client(), '/games');
    const sort = await screen.findByRole('button', { name: /Sort by Newest first/ });
    const before = (await screen.findAllByRole('link', { name: /against/ })).map((a) => a.getAttribute('href'));
    await userEvent.click(sort);
    // the six orders of Step 10ab stand in the window, and the two by length of Step 10bj
    expect(within(screen.getByRole('dialog', { name: 'Sort by' })).getAllByRole('radio').map((r) => r.textContent.trim())).toEqual([
      'Newest first',
      'Oldest first',
      'Accuracy, lowest first',
      'Accuracy, highest first',
      'Most mistakes',
      'Biggest rating gap',
      'Longest first',
      'Shortest first',
    ]);
    await userEvent.click(screen.getByRole('radio', { name: 'Most mistakes' }));
    await waitFor(async () => {
      const after = (await screen.findAllByRole('link', { name: /against/ })).map((a) => a.getAttribute('href'));
      expect(after).not.toEqual(before);
    });
    expect(screen.getByRole('button', { name: /Sort by Most mistakes/ })).toBeInTheDocument();
    expect(screen.queryByRole('dialog', { name: 'Sort by' })).not.toBeInTheDocument();
  });

  it('S10ab-9: Clear all empties the bar, the ticks and the sort', async () => {
    renderApp(client(), '/games?q=lost&sort=oldest');
    const bar = await screen.findByRole('searchbox');
    await waitFor(() => expect(bar).toHaveValue('lost'));
    await open();
    await userEvent.click(within(panel()).getByRole('button', { name: 'Clear all' }));
    await waitFor(() => expect(bar).toHaveValue(''));
    await waitFor(() => expect(screen.getByRole('button', { name: /Sort by Newest first/ })).toBeInTheDocument());
    await waitFor(() => expect(within(panel()).getByRole('checkbox', { name: /^Lost/ })).not.toBeChecked());
  });

  it('S10ab-8: the Filters button opens the window, shows how many words are on, and Done closes it', async () => {
    renderApp(client(), '/games?q=lost');
    const button = await screen.findByRole('button', { name: /^Filters/ });
    await waitFor(() => expect(button).toHaveTextContent('Filters1'));
    expect(button).toHaveAttribute('aria-expanded', 'false');
    await userEvent.click(button);
    expect(button).toHaveAttribute('aria-expanded', 'true');
    await userEvent.click(within(panel()).getByRole('button', { name: 'Done' }));
    expect(screen.queryByRole('dialog', { name: 'Filters' })).not.toBeInTheDocument();
  });
});
