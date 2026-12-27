import { squaresOf } from '../board/marks';

/** "Show the goal" (Step 10aw): the words stay hidden until he asks, and asking is never a hint. */
export function GoalButton({ open, onOpen }: { open: boolean; onOpen: () => void }) {
  return (
    <button type="button" className="button secondary" onClick={onOpen} disabled={open}>
      Show the goal
    </button>
  );
}

export function GoalLine({ open, goal }: { open: boolean; goal: string }) {
  if (!open) {
    return null;
  }
  return (
    <p data-testid="goal">
      Goal: <strong>{goal}</strong>.
    </p>
  );
}

/** The squares of the opponent's move, for the board's tint. */
export function movedSquares(uci: string | null | undefined): { from: string; to: string } | null {
  return uci ? squaresOf(uci) : null;
}
