import { fireEvent, render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { useRef, useState } from 'react';
import { describe, expect, it, vi } from 'vitest';
import { Choose } from './Choose';
import { BoardFrame, Deck, Say, Who } from './Deck';
import { MovesLine } from './MovesLine';
import { Pick, Pop, Switch } from './Pop';
import { PieceSprite, Art } from './Sprite';
import { Tour, type TourStep } from './Tour';

function PopDemo() {
  const [open, setOpen] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  const [on, setOn] = useState(false);
  return (
    <div>
      <button ref={button} type="button" onClick={() => setOpen(!open)}>
        Time
      </button>
      <Pop open={open} anchor={button} onClose={() => setOpen(false)} label="Time">
        <Pick on={!on} name="30 min" onPick={() => setOn(false)} />
        <Switch on={on} name="Pace" onToggle={() => setOn(!on)} />
      </Pop>
      <p>outside</p>
    </div>
  );
}

describe('the small windows (S10ax-6)', () => {
  it('opens beside its button, closes on Esc and gives the focus back', async () => {
    render(<PopDemo />);
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Time' }));
    expect(screen.getByRole('dialog', { name: 'Time' })).toBeInTheDocument();
    expect(screen.getByRole('radio', { name: /30 min/ })).toBeChecked();
    await userEvent.click(screen.getByRole('switch', { name: 'Pace' }));
    expect(screen.getByRole('switch', { name: 'Pace' })).toBeChecked();
    await userEvent.keyboard('{Escape}');
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Time' })).toHaveFocus();
  });

  it('closes on a press outside it', async () => {
    render(<PopDemo />);
    await userEvent.click(screen.getByRole('button', { name: 'Time' }));
    await userEvent.click(screen.getByText('outside'));
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
  });
});

const OPENINGS = [
  { value: '', name: 'Any opening' },
  { value: 'french', name: 'French Defense', count: 4 },
  { value: 'scandi', name: 'Scandinavian Defense', count: 9 },
  { value: 'sicilian', name: 'Sicilian Defense', count: 12 },
];

function ChooseDemo({ onChoose = () => undefined }: { onChoose?: (value: string) => void }) {
  const [value, setValue] = useState('');
  return (
    <div>
      <Choose
        label="Any opening"
        value={value}
        set={value !== ''}
        choices={OPENINGS}
        onChoose={(next) => {
          onChoose(next);
          setValue(next);
        }}
      />
      <button type="button">after</button>
    </div>
  );
}

describe('the drop-down (S10bj-8)', () => {
  const box = () => screen.getByRole('combobox', { name: 'Any opening' });
  const at = () => document.getElementById(box().getAttribute('aria-activedescendant') ?? 'none')?.textContent;

  it('opens with a press, shows the counts, marks the chosen one, and closes when one is picked', async () => {
    const onChoose = vi.fn();
    render(<ChooseDemo onChoose={onChoose} />);
    expect(screen.queryByRole('listbox')).toBeNull();
    await userEvent.click(box());
    expect(box()).toHaveAttribute('aria-expanded', 'true');
    expect(screen.getAllByRole('option').map((o) => o.textContent)).toEqual(['Any opening', 'French Defense 4', 'Scandinavian Defense 9', 'Sicilian Defense 12']);
    expect(screen.getByRole('option', { name: 'Any opening' })).toHaveAttribute('aria-selected', 'true');
    await userEvent.click(screen.getByRole('option', { name: 'Sicilian Defense 12' }));
    expect(screen.queryByRole('listbox')).toBeNull();
    expect(onChoose.mock.calls).toEqual([['sicilian']]);
    expect(box()).toHaveTextContent('Sicilian Defense');
    expect(box()).toHaveClass('on');
    // picking what is chosen already changes nothing
    await userEvent.click(box());
    await userEvent.click(screen.getByRole('option', { name: 'Sicilian Defense 12' }));
    expect(onChoose).toHaveBeenCalledTimes(1);
  });

  it('works from the keyboard: arrows, Home, End, first letters, Enter, Space, Tab and Esc', async () => {
    render(<ChooseDemo />);
    await userEvent.tab();
    expect(box()).toHaveFocus();
    await userEvent.keyboard('{ArrowDown}');
    expect(at()).toBe('Any opening');
    await userEvent.keyboard('{ArrowDown}{ArrowDown}');
    expect(at()).toBe('Scandinavian Defense 9');
    await userEvent.keyboard('{End}');
    expect(at()).toBe('Sicilian Defense 12');
    await userEvent.keyboard('{ArrowDown}');
    expect(at(), 'it stops at the last one').toBe('Sicilian Defense 12');
    await userEvent.keyboard('{Home}');
    expect(at()).toBe('Any opening');
    // "s" walks through the names with s, "si" goes to Sicilian
    await userEvent.keyboard('s');
    expect(at()).toBe('Scandinavian Defense 9');
    await userEvent.keyboard('i');
    expect(at()).toBe('Sicilian Defense 12');
    await userEvent.keyboard('{Enter}');
    expect(box()).toHaveTextContent('Sicilian Defense');
    expect(box()).toHaveFocus();
    // Space opens and picks; Esc leaves the choice as it was; Tab goes on
    await userEvent.keyboard(' {Home} ');
    expect(box()).toHaveTextContent('Any opening');
    await userEvent.keyboard(' {End}{Escape}');
    expect(screen.queryByRole('listbox')).toBeNull();
    expect(box()).toHaveTextContent('Any opening');
    expect(box()).toHaveFocus();
    await userEvent.keyboard(' ');
    await userEvent.tab();
    expect(screen.queryByRole('listbox')).toBeNull();
    expect(screen.getByRole('button', { name: 'after' })).toHaveFocus();
  });

  it('leaves the keys of the desktop alone while it is open', async () => {
    render(<ChooseDemo />);
    await userEvent.click(box());
    const taken = (key: string, held = {}) => !fireEvent.keyDown(box(), { key, ...held });
    expect(taken('PrintScreen')).toBe(false);
    expect(taken('F11')).toBe(false);
    expect(taken('ArrowUp', { metaKey: true })).toBe(false);
    expect(taken('Home', { altKey: true })).toBe(false);
    expect(taken('s', { ctrlKey: true })).toBe(false);
    expect(screen.getByRole('listbox')).toBeInTheDocument();
    expect(at(), 'none of them moved the list').toBe('Any opening');
    // its own keys it takes, so the page behind does not scroll
    expect(taken('ArrowDown')).toBe(true);
  });
});

const STEPS: TourStep[] = [
  { h: 'The board', p: 'Drag a piece to move it.', pic: <i>one</i>, at: '#target' },
  { h: 'Hint', p: 'Asks the engine.', k: 'H', pic: <i>two</i> },
];

describe('How this works (S10ax-6)', () => {
  it('shows one thing at a time with its key, rings the real thing, and walks with the arrows', async () => {
    const onClose = vi.fn();
    render(
      <>
        <div id="target">the real thing</div>
        <Tour steps={STEPS} onClose={onClose} />
      </>,
    );
    expect(screen.getByRole('heading', { name: 'The board' })).toBeInTheDocument();
    expect(document.getElementById('target')).toHaveClass('spot');
    await userEvent.keyboard('{ArrowRight}');
    expect(screen.getByRole('heading', { name: /Hint/ })).toBeInTheDocument();
    expect(screen.getByText('H')).toBeInTheDocument();
    expect(document.getElementById('target')).not.toHaveClass('spot');
    await userEvent.click(screen.getByRole('button', { name: 'Back' }));
    expect(screen.getByRole('heading', { name: 'The board' })).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Next' }));
    await userEvent.click(screen.getByRole('button', { name: 'Done' }));
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it('Esc closes it', async () => {
    const onClose = vi.fn();
    render(<Tour steps={STEPS} onClose={onClose} />);
    await userEvent.keyboard('{Escape}');
    expect(onClose).toHaveBeenCalled();
  });
});

function LineDemo({ locked = false }: { locked?: boolean }) {
  const [at, setAt] = useState(2);
  const moves = [{ san: 'e4' }, { san: 'e5' }, { san: 'Nf3', label: '2. Nf3, Best' }, { san: 'Nc6' }];
  return (
    <>
      <p data-testid="at">{at}</p>
      <MovesLine moves={moves} at={at} onAt={setAt} locked={locked} />
    </>
  );
}

describe('the moves line (S10ax-6)', () => {
  it('marks the move shown, steps with the arrows and shows them all behind the list button', async () => {
    render(<LineDemo />);
    expect(screen.getByRole('button', { name: 'e5' })).toHaveAttribute('aria-current', 'step');
    await userEvent.click(screen.getByRole('button', { name: 'One move on' }));
    expect(screen.getByTestId('at')).toHaveTextContent('3');
    expect(screen.getByRole('button', { name: '2. Nf3, Best' })).toHaveAttribute('aria-current', 'step');
    await userEvent.click(screen.getByRole('button', { name: 'All moves' }));
    const all = screen.getByRole('region', { name: 'All moves' });
    expect(all).toHaveTextContent('Nc6');
    await userEvent.click(screen.getByRole('button', { name: 'Close the list' }));
    expect(screen.queryByRole('region', { name: 'All moves' })).not.toBeInTheDocument();
  });

  it('a locked line (assist None) cannot be pressed and has no arrows', () => {
    render(<LineDemo locked />);
    expect(screen.queryByRole('button', { name: 'One move back' })).not.toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'e5' })).toBeDisabled();
  });
});

describe('the board frame and the card (S10ax-6)', () => {
  it('holds the board, the two names and one panel with the card', () => {
    render(
      <BoardFrame
        top={<Who colour="b" name="Coach Mid" status="thinking…" clock="9:58" clockOn />}
        board={<div>the board</div>}
        bottom={<Who colour="w" name="You" clock="10:00" />}
        deck={
          <Deck label="Your game">
            <Say level="coach">the card</Say>
          </Deck>
        }
      />,
    );
    expect(screen.getByText('the board')).toBeInTheDocument();
    expect(screen.getByRole('timer', { name: "Coach Mid's clock" })).toHaveTextContent('9:58');
    expect(screen.getByRole('region', { name: 'Your game' })).toHaveTextContent('the card');
    expect(document.querySelector('.say')).toHaveAttribute('data-level', 'coach');
  });

  it('draws the pieces from one sprite', () => {
    const { container } = render(
      <>
        <PieceSprite />
        <Art piece="wk" />
      </>,
    );
    expect(container.querySelectorAll('symbol').length).toBe(12);
    expect(container.querySelector('use')?.getAttribute('href')).toBe('#pc-wk');
  });

  it('never reuses an id of the board sprite (a clash drew the board pieces huge, 2026-12-17)', async () => {
    const { container } = render(<PieceSprite />);
    const board = (await import('../../public/board/pieces/standard.svg?raw')).default;
    const boardIds = [...board.matchAll(/\bid="([^"]+)"/g)].map((m) => m[1]);
    const ours = [...container.querySelectorAll('symbol')].map((s) => s.id);
    expect(boardIds.length).toBeGreaterThan(0);
    expect(ours.filter((id) => boardIds.includes(id))).toEqual([]);
  });
});
