import { render, screen } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import type { EvalPoint } from '../api/client';
import { EvalBar, whiteShare } from './EvalBar';

const point = (score: string, white_chance: number, hover = 'numbers'): EvalPoint => ({ ply: 0, white_chance, hover, score });

describe('the eval bar (S10y-3, S10y-4)', () => {
  it('prints pawns with one decimal and fills by White’s win chance', () => {
    render(<EvalBar point={point('+10.0', 97.5)} orientation="white" />);
    const bar = screen.getByTestId('eval-bar');
    expect(bar).toHaveTextContent('+10.0');
    expect(bar).toHaveAttribute('data-white-share', '97.5');
    expect(bar).not.toHaveAttribute('data-flipped');
  });

  it('prints the mate and fills the bar for the side that mates', () => {
    const { unmount } = render(<EvalBar point={point('M3', 97.5)} orientation="white" />);
    expect(screen.getByTestId('eval-bar')).toHaveTextContent('M3');
    expect(screen.getByTestId('eval-bar')).toHaveAttribute('data-white-share', '100.0');
    unmount();
    render(<EvalBar point={point('-M2', 2.4)} orientation="white" />);
    expect(screen.getByTestId('eval-bar')).toHaveAttribute('data-white-share', '0.0');
  });

  // Step 10ag changed 10y's rule "hidden without an eval" to "empty", so the board never jumps
  it('S10ag-10: without an eval the bar keeps its place, empty', () => {
    render(<EvalBar point={null} orientation="white" />);
    const bar = screen.getByTestId('eval-bar');
    expect(bar).toHaveAttribute('data-state', 'empty');
    expect(bar).toHaveTextContent(/^$/);
    expect(bar).not.toHaveAttribute('data-white-share');
    expect(bar).toHaveAccessibleName('No evaluation for this position');
  });

  it('S10ag-10: while the engine scores, the last share stays, dimmed, with "…"; then the new one', () => {
    const { rerender } = render(<EvalBar point={point('+3.0', 80)} orientation="white" />);
    rerender(<EvalBar point={null} orientation="white" waiting />);
    const bar = screen.getByTestId('eval-bar');
    expect(bar).toHaveAttribute('data-state', 'waiting');
    expect(bar).toHaveAttribute('data-white-share', '80.0');
    expect(bar).toHaveTextContent('…');
    expect(bar).toHaveAccessibleName('Evaluation: the engine is scoring this position');
    rerender(<EvalBar point={point('-1.0', 40)} orientation="white" />);
    expect(screen.getByTestId('eval-bar')).toHaveAttribute('data-state', 'score');
    expect(screen.getByTestId('eval-bar')).toHaveAttribute('data-white-share', '40.0');
  });

  it('S10ag-10: waiting before any score shows an empty bar with "…"', () => {
    render(<EvalBar point={null} orientation="white" waiting />);
    const bar = screen.getByTestId('eval-bar');
    expect(bar).toHaveAttribute('data-state', 'waiting');
    expect(bar).not.toHaveAttribute('data-white-share');
    expect(bar).toHaveTextContent('…');
  });

  it('puts the user’s side at the bottom and the number at the end of the side that leads', () => {
    const { unmount } = render(<EvalBar point={point('+3.0', 80)} orientation="white" />);
    expect(screen.getByText('+3.0')).toHaveClass('on-white', 'at-bottom');
    unmount();
    // the board seen from Black: White's part is at the top, so the leader's number is at the top
    const { unmount: again } = render(<EvalBar point={point('+3.0', 80)} orientation="black" />);
    expect(screen.getByTestId('eval-bar')).toHaveAttribute('data-flipped', 'true');
    expect(screen.getByText('+3.0')).toHaveClass('on-white', 'at-top');
    again();
    render(<EvalBar point={point('-3.0', 20)} orientation="white" />);
    expect(screen.getByText('-3.0')).toHaveClass('on-black', 'at-top');
  });

  it('keeps the share inside 0 to 100', () => {
    expect(whiteShare(point('+1.0', 140))).toBe(100);
    expect(whiteShare(point('-1.0', -4))).toBe(0);
  });

  it('is named for screen readers with the score and the numbers', () => {
    render(<EvalBar point={point('-0.3', 48, '-0.30 (White’s view)')} orientation="white" />);
    expect(screen.getByRole('img', { name: 'Evaluation -0.3: -0.30 (White’s view)' })).toBeInTheDocument();
  });
});
