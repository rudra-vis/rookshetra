import { act, fireEvent, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import { FakeClient, SCENARIOS } from '../api/fake';
import { CARDS_WHITE_ID } from '../api/fixtures';
import { boards } from '../board/fakeBoard';
import { FRAME_MS } from '../look/Shows';
import { renderApp } from '../test-utils';
import { EXAMPLE, EXAMPLE_TRAP } from './cardExample';

async function openHelp() {
  renderApp((SCENARIOS['card-pictures'] as () => FakeClient)(), `/games/${String(CARDS_WHITE_ID)}?move=14`);
  await screen.findByTestId('trap');
  const button = screen.getByRole('button', { name: 'How to read the card' });
  await userEvent.click(button);
  return { button, help: screen.getByRole('dialog', { name: 'How to read the card' }) };
}
/** The board inside the window: the last one made. */
const shown = () => boards.at(-1)?.fen;

describe('the help window of the card (Step 10br)', () => {
  it('S10br-3: the ? opens one example with eight numbered parts, in the approved words', async () => {
    const { help } = await openHelp();
    expect(help).toHaveTextContent('An example: you are White. Black’s bishop has just taken your pawn on g4.');
    const parts = within(within(help).getByRole('list', { name: 'The parts of the card' })).getAllByRole('listitem');
    expect(parts.map((p) => p.textContent)).toEqual([
      '1The move7... Bxg4 is Black’s 7th move: the bishop takes on g4. White’s 7th would be “7.” with one dot.',
      '2The gradeHow much the move gave away. All ten are under “The signs”.',
      '3Your chance to winAlways yours, before → after. Here it goes up: their mistake helps you.',
      '4WhyThe reason, in one sentence. Point at an underlined one and the board plays it, move by move.',
      '5BetterWhat the computer would play, and how it goes on if both sides play their best. Point at a move to see it.',
      '6Can you take it?Only there when a piece looks free. The moves show what happens if you take it.',
      '7The bar and the scoreWho is ahead, counted in pawns: + is White, − is Black. Here −3.3: Black is about 3 pawns ahead.',
      '8On the boardOrange squares: the move that was played. Green arrow: the better move.',
    ]);
    // the example is the card itself, with the same parts and words
    const card = within(help).getByLabelText('The example’s card');
    expect(card).toHaveTextContent('7... Bxg4 · their move');
    expect(within(card).getByRole('heading', { name: 'Mistake' })).toBeInTheDocument();
    expect(card).toHaveTextContent('Your chance to win: 10% → 23%');
    expect(card).toHaveTextContent('Can you take the bishop? No: fxg4 wins it, but then Qf2# gives checkmate.');
    // nothing in the example leaves it
    expect(within(card).queryByRole('button', { name: /Explore/ })).toBeNull();
    expect(shown()).toBe(EXAMPLE.move.fen_after);
  });

  it('S10br-3: the example works: a move and the sentence show on its own board', async () => {
    const { help } = await openHelp();
    const behind = boards.at(-2);
    await userEvent.hover(within(help).getByRole('button', { name: 'Qf2#' }));
    expect(shown()).toBe(EXAMPLE_TRAP.steps[1]?.fen);
    expect(behind?.fen).toBe(EXAMPLE.move.fen_after);
    await userEvent.unhover(within(help).getByRole('button', { name: 'Qf2#' }));
    vi.useFakeTimers();
    try {
      fireEvent.pointerEnter(help.querySelector('.shows') as HTMLElement);
      act(() => vi.advanceTimersByTime(FRAME_MS));
      expect(shown()).toBe(EXAMPLE.move.explanation?.film?.steps[1]?.fen);
    } finally {
      vi.useRealTimers();
    }
  });

  it('S10br-3: the second page has the ten grades, how a move is written and what the pieces are worth', async () => {
    const { help } = await openHelp();
    await userEvent.click(within(help).getByRole('button', { name: 'The signs' }));
    expect(within(help).getAllByRole('heading', { level: 3 }).map((h) => h.textContent)).toEqual(['The ten grades, best first', 'How a move is written', 'What the pieces are worth']);
    const grades = within(within(help).getByRole('list', { name: 'The ten grades, best first' })).getAllByRole('listitem');
    expect(grades.map((g) => g.querySelector('b')?.textContent)).toEqual(['Brilliant', 'Great', 'Best', 'Excellent', 'Good', 'Book', 'Inaccuracy', 'Mistake', 'Miss', 'Blunder']);
    expect(help).toHaveTextContent('“Loses 2 points of material” is like giving a rook (5) for a bishop (3).');
    expect(within(help).queryByLabelText('The example’s card')).toBeNull();
    await userEvent.click(within(help).getByRole('button', { name: 'The card' }));
    expect(within(help).getByLabelText('The example’s card')).toBeInTheDocument();
  });

  it('S10br-3: Escape, the cross, Got it and a press beside it close it, and the ? has the focus again', async () => {
    const { button } = await openHelp();
    const close: (() => Promise<unknown>)[] = [
      () => userEvent.keyboard('{Escape}'),
      () => userEvent.click(within(screen.getByRole('dialog')).getByRole('button', { name: 'Close' })),
      () => userEvent.click(within(screen.getByRole('dialog')).getByRole('button', { name: 'Got it' })),
      () => userEvent.click(document.querySelector('.help-veil') as HTMLElement),
    ];
    for (const one of close) {
      if (screen.queryByRole('dialog') === null) {
        await userEvent.click(button);
      }
      await one();
      await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
      expect(button).toHaveFocus();
    }
  });

  it('S10br-3: the keys of the review do nothing behind it', async () => {
    const { help } = await openHelp();
    const before = screen.getByLabelText('This move').textContent;
    await userEvent.keyboard('{ArrowRight}e]');
    expect(screen.getByLabelText('This move').textContent).toBe(before);
    expect(help).toBeInTheDocument();
  });
});
