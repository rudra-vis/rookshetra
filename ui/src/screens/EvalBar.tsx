import { useState } from 'react';
import type { EvalPoint } from '../api/client';

interface Props {
  /** The graph point of the position shown; `null` when there is none (not analysed, or being scored). */
  point: EvalPoint | null;
  /** The side at the bottom of the board, the same as the board's. */
  orientation: 'white' | 'black';
  /** True while the engine is working out this position's score. */
  waiting?: boolean;
}

/** How much of the bar White fills, 0 to 100: a forced mate fills it for the side that mates. */
export function whiteShare(point: EvalPoint): number {
  if (point.score.startsWith('-M')) {
    return 0;
  }
  if (point.score.startsWith('M')) {
    return 100;
  }
  return Math.min(100, Math.max(0, point.white_chance));
}

/**
 * The eval bar beside the board (Step 10y): tall as the board, the user's side at the bottom, the
 * share of each colour is that side's win chance, and the score sits at the end of the side that leads.
 * It always keeps its place (Step 10ag), so the board never moves: with no eval it is empty, and
 * while the engine scores it shows the last share dimmed, labelled "…".
 */
export function EvalBar({ point, orientation, waiting = false }: Props) {
  const share = point === null ? null : whiteShare(point);
  // the share shown last, for the wait (React's own pattern for state that follows a prop)
  const [last, setLast] = useState<number | null>(share);
  if (share !== null && share !== last) {
    setLast(share);
  }
  const state = point !== null ? 'score' : waiting ? 'waiting' : 'empty';
  const white = state === 'empty' ? null : (share ?? last);
  const whiteLeads = (white ?? 50) >= 50;
  // White's part is at the bottom when White is at the bottom of the board
  const whiteAtBottom = orientation === 'white';
  const labelAtBottom = whiteLeads === whiteAtBottom;
  const name =
    point !== null ? `Evaluation ${point.score}: ${point.hover}` : state === 'waiting' ? 'Evaluation: the engine is scoring this position' : 'No evaluation for this position';
  return (
    <div
      className="eval-bar"
      role="img"
      aria-label={name}
      data-testid="eval-bar"
      data-state={state}
      data-white-share={white === null ? undefined : white.toFixed(1)}
      data-flipped={whiteAtBottom ? undefined : 'true'}
      data-tip={point?.hover ?? name}
    >
      <div className="eval-bar-white" style={{ height: `${white ?? 0}%` }} />
      {state !== 'empty' && (
        <span className={`eval-bar-score ${white === null ? 'on-none' : whiteLeads ? 'on-white' : 'on-black'} ${labelAtBottom ? 'at-bottom' : 'at-top'}`}>
          {point === null ? '…' : point.score}
        </span>
      )}
    </div>
  );
}
