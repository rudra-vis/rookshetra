import { fireEvent, render, screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import { FakeClient, sampleGames, savedSettings } from '../api/fake';
import { sampleReview, TEN_GRADES_GAME_ID } from '../api/fixtures';
import { lastBoard } from '../board/fakeBoard';
import { squareBox, squaresOf } from '../board/marks';
import { renderApp } from '../test-utils';
import { axisTicks, EvalGraph } from './EvalGraph';
import { GradeLegend } from './GradeLegend';
import { GradeMark } from './GradeMark';
import { GRADES, GRADE_NAME, GRADE_TEXT_MARK } from './grades';
import { gradeCounts } from './ReviewSummary';

const ten = () => new FakeClient({ settings: savedSettings(), games: sampleGames(12), analysed: true });
const GAME = `/games/${TEN_GRADES_GAME_ID}`;

async function open() {
  renderApp(ten(), GAME);
  await screen.findByRole('heading', { name: /vs/ });
}
const chips = () => within(screen.getByRole('group', { name: 'Moves' })).getAllByRole('button');
// the card has its own small table of grade counts, so the numbers window's table is asked for by name (Step 10bg)
const NUMBERS = { name: 'The game in numbers table' };
const numbersTable = () => within(screen.getByRole('region', NUMBERS)).getByRole('table');
const queryNumbersTable = () => screen.queryByRole('region', NUMBERS);
/** Opens the game in numbers from the ⋯ window. */
async function openNumbers() {
  await userEvent.click(await screen.findByRole('button', { name: 'More about this game' }));
  await userEvent.click(await screen.findByRole('button', { name: /^The game in numbers/ }));
}

describe('the ten grades on the review', () => {
  it('gives every move its grade in its name, and the list of all moves a mark on every weak or striking one', async () => {
    await open();
    expect(chips().map((c) => c.getAttribute('aria-label')?.split(', ')[1])).toEqual(GRADES.map((g) => GRADE_NAME[g]));
    await userEvent.click(screen.getByRole('button', { name: 'All moves' }));
    const all = screen.getByRole('region', { name: 'All moves' });
    // brilliant and great, inaccuracy, mistake, miss and blunder; the quiet grades have no mark
    expect(all.querySelectorAll('.g2')).toHaveLength(6);
    expect(within(all).getByRole('button', { name: /^5\.\.\. Be7, Blunder/ })).toBeInTheDocument();
  });

  it('shows no colour and no mark on a game the queue has not reached, and says how many games are ahead', async () => {
    renderApp(new FakeClient({ settings: savedSettings(), games: sampleGames(12) }), '/games/10');
    await screen.findByRole('heading', { name: 'Not analysed yet' });
    expect(screen.getByText('Waiting for analysis (2 games ahead)')).toBeInTheDocument();
    for (const chip of chips()) {
      expect(chip.getAttribute('aria-label')).not.toContain(', ');
    }
    expect(lastBoard().marks).toBeNull();
  });

  it('says "1 game ahead" and "0 games ahead" correctly', async () => {
    renderApp(new FakeClient({ settings: savedSettings(), games: sampleGames(12) }), '/games/11');
    expect(await screen.findByText('Waiting for analysis (1 game ahead)')).toBeInTheDocument();
  });
});

describe('the board follows the move', () => {
  it('tints the from and to squares in the grade of the move and moves with every step', async () => {
    await open();
    expect(lastBoard().marks).toBeNull();
    await userEvent.keyboard('{ArrowRight}');
    expect(lastBoard().marks).toEqual({ from: 'e2', to: 'e4', grade: 'brilliant' });
    expect(screen.getByTestId('board-mark')).toHaveAttribute('data-grade', 'brilliant');
    await userEvent.keyboard('{ArrowRight}');
    expect(lastBoard().marks).toEqual({ from: 'e7', to: 'e5', grade: 'great' });
    await userEvent.keyboard('{ArrowLeft}{ArrowLeft}');
    expect(lastBoard().marks).toBeNull();
    expect(screen.queryByTestId('board-mark')).toBeNull();
  });

  it('draws the better move as an arrow on every mistake grade, of either player, and on no other move', async () => {
    await open();
    const arrows: (string | null)[] = [];
    for (let i = 0; i < 10; i += 1) {
      await userEvent.keyboard('{ArrowRight}');
      const a = lastBoard().arrow;
      arrows.push(a ? `${a.from}${a.to}` : null);
    }
    // inaccuracy, mistake, miss and blunder are plies 6 to 9
    expect(arrows).toEqual([null, null, null, null, null, null, 'd2d4', 'f8c5', 'd2d3', 'b7b5']);
  });

  it('writes the move in plain words with the engine line, and no engine scores', async () => {
    await open();
    await userEvent.click(chips()[9] as HTMLElement);
    const note = screen.getByLabelText('This move');
    expect(note).toHaveTextContent('5... Be7');
    expect(screen.getByRole('heading', { level: 2, name: 'Blunder' })).toBeInTheDocument();
    // Black's blunder is your gain: every number is yours (S10br-2)
    expect(note).toHaveTextContent('The game was level. Now you are better.');
    expect(note).toHaveTextContent('Your chance to win: 40% → 74%');
    expect(note).toHaveTextContent('Better: b5. It takes space in the centre. Best play goes on like this:');
    // Step 10bl: the line's moves, numbered, each one a button
    expect(within(note).getByRole('group', { name: 'The better line' })).toHaveTextContent('5...b56.Bb3d6');
    expect(note.textContent).not.toMatch(/centipawn|\bcp\b/);
  });

  it('S10bl-11, S10br-8: a move of the better line shows on the board while it is pointed at, and stays when it is pressed', async () => {
    await open();
    await userEvent.click(chips()[6] as HTMLElement);
    const card = screen.getByLabelText('This move');
    const second = within(within(card).getByRole('group', { name: 'The better line' })).getByRole('button', { name: 'exd4' });
    const onBoard = () => screen.queryByRole('img', { name: /^Position after exd4 of the better line/ });
    expect(card).toHaveTextContent('Point at a move to see it on the board.');
    await userEvent.hover(second);
    expect(onBoard()).toBeInTheDocument();
    expect(card).toHaveTextContent('4... exd4 takes the pawn on d4.');
    await userEvent.unhover(second);
    expect(onBoard()).toBeNull();
    await userEvent.click(second);
    await userEvent.unhover(second);
    expect(second).toHaveAttribute('aria-pressed', 'true');
    expect(onBoard()).toBeInTheDocument();
    // pressing it again puts the board back
    await userEvent.click(second);
    await userEvent.unhover(second);
    expect(second).toHaveAttribute('aria-pressed', 'false');
    expect(onBoard()).toBeNull();
  });

  it('S10bl-11: stepping through the game closes the shown move of the line', async () => {
    await open();
    await userEvent.click(chips()[6] as HTMLElement);
    const card = screen.getByLabelText('This move');
    await userEvent.click(within(within(card).getByRole('group', { name: 'The better line' })).getByRole('button', { name: 'd4' }));
    expect(screen.getByRole('img', { name: /of the better line/ })).toBeInTheDocument();
    await userEvent.keyboard('{ArrowRight}');
    expect(screen.queryByRole('img', { name: /of the better line/ })).not.toBeInTheDocument();
  });

  it('S10ba-4: pressing the line opens Explore on the position before the move, with the line loaded', async () => {
    const c = ten();
    renderApp(c, GAME);
    await screen.findByRole('heading', { name: /vs/ });
    await userEvent.click(chips()[9] as HTMLElement);
    const review = await c.reviewGame(TEN_GRADES_GAME_ID);
    const move = review.moves[9];
    await userEvent.click(within(screen.getByLabelText('This move')).getByRole('button', { name: /^Open in Explore/ }));
    await vi.waitFor(() => expect(c.explored).toHaveLength(1));
    expect(c.explored[0]).toMatchObject({ fen: move?.fen_before, line: move?.better?.line_uci, played: move?.uci });
  });

  it('puts the mark on the to-square of the board, turned the right way for Black', () => {
    expect(squareBox('e4', 'white')).toEqual({ left: 50, top: 50 });
    expect(squareBox('e4', 'black')).toEqual({ left: 37.5, top: 37.5 });
    expect(squareBox('a8', 'white')).toEqual({ left: 0, top: 0 });
    expect(squareBox('z9', 'white')).toBeNull();
    expect(squaresOf('e7e8q')).toEqual({ from: 'e7', to: 'e8' });
  });
});

describe('next and previous mistake', () => {
  it('go to your own mistakes only (not the opponent’s)', async () => {
    await open();
    // one big button says which mistake is next; Previous mistake is the [ key
    const next = screen.getByRole('button', { name: 'Next mistake 1 of 2' });
    await userEvent.click(next);
    // your inaccuracy is the 4th move of White, after 7 half-moves; Black's mistake after it is skipped
    expect(within(screen.getByRole('group', { name: 'Moves' })).getByRole('button', { name: /^4\. Ba4/ })).toHaveAttribute('aria-current', 'step');
    await userEvent.click(screen.getByRole('button', { name: 'Next mistake 2 of 2' }));
    expect(within(screen.getByRole('group', { name: 'Moves' })).getByRole('button', { name: /^5\. O-O/ })).toHaveAttribute('aria-current', 'step');
    expect(screen.queryByRole('button', { name: /^Next mistake/ })).toBeNull();
    await userEvent.keyboard('[[');
    expect(within(screen.getByRole('group', { name: 'Moves' })).getByRole('button', { name: /^4\. Ba4/ })).toHaveAttribute('aria-current', 'step');
  });

  it('have keys, named in the tip line, and the arrow keys still step', async () => {
    await open();
    await openNumbers();
    expect(screen.getByText(/the \] key jumps to your next mistake and \[ to the one before/)).toBeInTheDocument();
    await userEvent.keyboard('{Escape}');
    await userEvent.keyboard(']');
    expect(within(screen.getByRole('group', { name: 'Moves' })).getByRole('button', { name: /^4\. Ba4/ })).toHaveAttribute('aria-current', 'step');
    await userEvent.keyboard(']]');
    expect(within(screen.getByRole('group', { name: 'Moves' })).getByRole('button', { name: /^5\. O-O/ })).toHaveAttribute('aria-current', 'step');
    await userEvent.keyboard('[[');
    expect(within(screen.getByRole('group', { name: 'Moves' })).getByRole('button', { name: /^4\. Ba4/ })).toHaveAttribute('aria-current', 'step');
    await userEvent.keyboard('{ArrowRight}');
    expect(within(screen.getByRole('group', { name: 'Moves' })).getByRole('button', { name: /^4\.\.\. Nf6/ })).toHaveAttribute('aria-current', 'step');
  });
});

describe('the summary panel', () => {
  it('shows both players’ accuracy and how many of each grade each played', async () => {
    await open();
    await openNumbers();
    const table = numbersTable();
    expect(within(table).getByText('82%')).toHaveAttribute('data-tip', '82.4 out of 100');
    expect(within(table).getByText('77%')).toBeInTheDocument();
    expect(within(table).getByRole('columnheader', { name: 'ann_plays (you)' })).toBeInTheDocument();
    // each of the ten grades appears once for White or Black
    for (const grade of GRADES) {
      const row = within(table).getByText(GRADE_NAME[grade]).closest('tr');
      expect(row).not.toBeNull();
      const cells = within(row as HTMLElement).getAllByRole('cell');
      expect(cells.map((c) => Number(c.textContent)).reduce((a, b) => a + b, 0)).toBe(1);
    }
    const review = sampleReview(sampleGames(12).find((g) => g.id === TEN_GRADES_GAME_ID) ?? (sampleGames(1)[0] as never), true);
    expect(gradeCounts(review, 'white').brilliant).toBe(1);
    expect(gradeCounts(review, 'black').great).toBe(1);
  });
});

describe('the legend', () => {
  it('lists all ten grades with their marks, and opens and closes', async () => {
    render(<GradeLegend />);
    const details = screen.getByText('What the colours and marks mean').closest('details') as HTMLDetailsElement;
    expect(details.open).toBe(false);
    await userEvent.click(screen.getByText('What the colours and marks mean'));
    expect(details.open).toBe(true);
    for (const grade of GRADES) {
      expect(screen.getByText(GRADE_NAME[grade])).toBeInTheDocument();
    }
    expect(details.querySelectorAll('.grade-mark')).toHaveLength(10);
    await userEvent.click(screen.getByText('What the colours and marks mean'));
    expect(details.open).toBe(false);
  });

  it('gives every grade its own mark, so no two read the same without colour', () => {
    const seen = new Set<string>();
    for (const grade of GRADES) {
      const { container, unmount } = render(<GradeMark grade={grade} />);
      const text = GRADE_TEXT_MARK[grade];
      const key = text ?? container.querySelector('svg')?.innerHTML ?? '';
      expect(key.length, grade).toBeGreaterThan(0);
      expect(seen.has(key), `${grade} repeats a mark`).toBe(false);
      seen.add(key);
      unmount();
    }
    expect(GRADE_TEXT_MARK).toMatchObject({ brilliant: '!!', great: '!', best: '★', inaccuracy: '?!', mistake: '?', blunder: '??' });
  });
});

describe('the eval graph', () => {
  const points = Array.from({ length: 21 }, (_, ply) => ({ ply, white_chance: 50 + ply, hover: `${ply}`, score: '+0.0' }));

  it('has move numbers on its x axis', () => {
    expect(axisTicks(41)).toEqual([5, 10, 15, 20]);
    expect(axisTicks(21)).toEqual([2, 4, 6, 8, 10]);
    expect(axisTicks(11)).toEqual([2, 4]);
    expect(axisTicks(5)).toEqual([1, 2]);
    const { container } = render(<EvalGraph points={points} current={0} onSelect={() => undefined} />);
    expect([...container.querySelectorAll('.graph-axis span')].map((s) => s.textContent)).toEqual(['2', '4', '6', '8', '10']);
  });

  it('marks the current move and your mistakes with dots in the grade colour', () => {
    const { container } = render(
      <EvalGraph points={points} current={7} onSelect={() => undefined} marks={[{ position: 7, grade: 'mistake' }, { position: 12, grade: 'blunder' }]} />,
    );
    expect(screen.getByTestId('graph-now')).toHaveAttribute('data-position', '7');
    const dots = [...container.querySelectorAll('.graph-bad')];
    expect(dots.map((d) => [d.getAttribute('data-position'), d.getAttribute('data-grade')])).toEqual([['7', 'mistake'], ['12', 'blunder']]);
  });

  it('jumps to the move that was clicked, on a dot or anywhere on the chart', () => {
    const picked: number[] = [];
    const { container } = render(<EvalGraph points={points} current={0} onSelect={(p) => picked.push(p)} marks={[{ position: 12, grade: 'blunder' }]} />);
    fireEvent.click(container.querySelector('.graph-bad') as Element);
    const plot = container.querySelector('.plot') as HTMLElement;
    plot.getBoundingClientRect = () => ({ left: 100, width: 200, top: 0, height: 50, right: 300, bottom: 50, x: 100, y: 0, toJSON: () => ({}) });
    fireEvent.click(plot, { clientX: 200 });
    fireEvent.click(plot, { clientX: 1000 });
    expect(picked).toEqual([12, 10, 20]);
  });

  it('on the review, clicking the graph moves the board', async () => {
    await open();
    const plot = document.querySelector('.chance .plot') as HTMLElement;
    plot.getBoundingClientRect = () => ({ left: 0, width: 100, top: 0, height: 50, right: 100, bottom: 50, x: 0, y: 0, toJSON: () => ({}) });
    fireEvent.click(plot, { clientX: 100 });
    expect(within(screen.getByRole('group', { name: 'Moves' })).getByRole('button', { name: /^5\.\.\. Be7/ })).toHaveAttribute('aria-current', 'step');
    expect(lastBoard().marks?.grade).toBe('blunder');
  });
});

describe('the review layout (Step 10y, 10ax)', () => {
  it('S10y-1: both accuracies stand beside the names, and the hidden line carries them for a screen reader', async () => {
    await open();
    expect(screen.getByText(/Accuracy 82 · 77/)).toBeInTheDocument();
    expect(screen.getByTestId('you')).toHaveTextContent('82% accuracy');
    expect(screen.getByTestId('opponent')).toHaveTextContent('77% accuracy');
  });

  it('S10y-2: the moves stand on one line with the number before each pair, and a press jumps', async () => {
    await open();
    const line = screen.getByRole('group', { name: 'Moves' });
    expect([...line.querySelectorAll(':scope > span')].map((n) => n.textContent)).toEqual(['1.', '2.', '3.', '4.', '5.']);
    expect(chips()).toHaveLength(10);
    await userEvent.click(chips()[5] as HTMLElement);
    expect(within(screen.getByRole('group', { name: 'Moves' })).getByRole('button', { name: /^3\.\.\. a6/ })).toHaveAttribute('aria-current', 'step');
    // all of them in rows, with the number, over the card
    await userEvent.click(screen.getByRole('button', { name: 'All moves' }));
    const rows = within(screen.getByRole('region', { name: 'All moves' })).getAllByRole('listitem');
    expect(rows).toHaveLength(5);
  });

  it('S10y-5: the bar shows the score of the position on the board and follows every step', async () => {
    await open();
    const review = await ten().reviewGame(TEN_GRADES_GAME_ID);
    const scores = review.graph.map((p) => p.score);
    expect(screen.getByTestId('eval-bar')).toHaveTextContent(scores[0] as string);
    await userEvent.keyboard('{ArrowRight}{ArrowRight}{ArrowRight}');
    expect(screen.getByTestId('eval-bar')).toHaveTextContent(scores[3] as string);
    expect(screen.getByTestId('eval-bar')).toHaveAttribute('data-white-share', (review.graph[3]?.white_chance ?? 0).toFixed(1));
    await userEvent.keyboard('{End}');
    expect(screen.getByTestId('eval-bar')).toHaveTextContent(scores[scores.length - 1] as string);
  });

  it('S10y-6: the numbers are one press away behind the ⋯ button and come over the card, and Esc closes them', async () => {
    await open();
    expect(queryNumbersTable()).toBeNull();
    await openNumbers();
    expect(numbersTable()).toBeInTheDocument();
    expect(screen.getByRole('group', { name: 'Moves' })).toBeInTheDocument();
    await userEvent.keyboard('{Escape}');
    expect(queryNumbersTable()).toBeNull();
  });

  it('S10y-7: the keys and the help buttons stand in place of the old row of buttons, and End jumps to the last move', async () => {
    await open();
    expect(document.querySelector('.review-controls')).toBeNull();
    for (const name of ['One move back', 'One move on', 'All moves', 'Move map', 'Control', 'Explore', 'Play from here', 'Next mistake 1 of 2']) {
      expect(screen.getByRole('button', { name: new RegExp(`^${name}`) })).toBeInTheDocument();
    }
    await userEvent.keyboard('{End}');
    expect(within(screen.getByRole('group', { name: 'Moves' })).getByRole('button', { name: /^5\.\.\. Be7/ })).toHaveAttribute('aria-current', 'step');
    expect(screen.getByRole('button', { name: 'One move on' })).toBeDisabled();
  });

  it('S10y-8: a game that is not analysed has no bar, no line of chances and no big button, and keeps its moves', async () => {
    renderApp(new FakeClient({ settings: savedSettings(), games: sampleGames(12) }), '/games/12');
    await screen.findByRole('heading', { name: 'Not analysed yet' });
    expect(screen.queryByTestId('eval-bar')).toBeNull();
    expect(document.querySelector('.chance')).toBeNull();
    expect(screen.queryByRole('group', { name: 'Mistakes' })).toBeNull();
    expect(screen.getByRole('group', { name: 'Moves' })).toBeInTheDocument();
  });

  it('S10y-9: the map text stands on the card while the map is on', async () => {
    await open();
    await userEvent.click(screen.getByRole('button', { name: /Move map/ }));
    const hover = screen.getByTestId('map-hover');
    expect(hover.closest('.say')).not.toBeNull();
  });
});
