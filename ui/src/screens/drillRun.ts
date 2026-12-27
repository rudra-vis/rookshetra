// The run of an opening drill (Step 10q), judged from the drill line alone: no engine, no saved
// game. His usual moves up to the question are played from memory, the better move is the only
// answer at the question, and then the better line goes on.
import type { DrillLineView, LegalMove } from '../api/client';
import { START_FEN } from '../board/start';

/** The third wrong move ends the run (the puzzle rule). */
export const MAX_MISSES = 3;

export interface ScriptMove {
  uci: string;
  san: string;
  /** His move to play (the other side's replies are played by the app). */
  mine: boolean;
  /** Before the question, the question itself, or after it. */
  kind: 'path' | 'question' | 'follow';
}

export interface Script {
  moves: ScriptMove[];
  /** The position before each move, then the one after the last: `fens.length === moves.length + 1`. */
  fens: string[];
}

/** The moves of the run in order, each with the position it is played in; `null` when the line's positions do not add up. */
export function scriptOf(view: DrillLineView): Script | null {
  const white = view.side === 'white';
  const all = [
    ...view.path.map((s) => ({ ...s, kind: 'path' as const })),
    { ...view.answer, kind: 'question' as const },
    ...view.follow.map((s) => ({ ...s, kind: 'follow' as const })),
  ];
  const fens = [START_FEN, ...view.path_fens, ...view.fens];
  if (view.path_fens.length !== view.path.length || view.fens.length !== view.follow.length + 1 || fens.length !== all.length + 1) {
    return null;
  }
  return {
    moves: all.map((s, i) => ({ uci: s.uci, san: s.san, kind: s.kind, mine: (i % 2 === 0) === white })),
    fens,
  };
}

export interface Run {
  /** The index of the next move. */
  at: number;
  misses: number;
  /** The move he was told after a wrong move: the right one, until he plays it. */
  told: ScriptMove | null;
  /** What the last wrong move was, so the screen can say it was his usual slip. */
  slipped: boolean;
}

export const START_RUN: Run = { at: 0, misses: 0, told: null, slipped: false };

/** Over once the line is played to its end or the third wrong move was made. */
export function isOver(run: Run, script: Script): boolean {
  return run.misses >= MAX_MISSES || run.at >= script.moves.length;
}

/** His move `uci` at the current step: right moves on, a wrong one counts a miss and tells the right move. */
export function play(run: Run, script: Script, uci: string, usual: string): { run: Run; right: boolean } {
  const expected = script.moves[run.at];
  if (!expected || isOver(run, script)) {
    return { run, right: false };
  }
  if (uci === expected.uci) {
    return { run: { ...run, at: run.at + 1, told: null, slipped: false }, right: true };
  }
  return {
    run: { ...run, misses: run.misses + 1, told: expected, slipped: expected.kind === 'question' && uci === usual },
    right: false,
  };
}

/** "Show me the move": counts a wrong move and tells the right one. */
export function giveUp(run: Run, script: Script): Run {
  const expected = script.moves[run.at];
  if (!expected || isOver(run, script)) {
    return run;
  }
  return { ...run, misses: run.misses + 1, told: expected, slipped: false };
}

/** The app plays the other side's reply. */
export function reply(run: Run, script: Script): Run {
  return { ...run, at: Math.min(run.at + 1, script.moves.length), told: null, slipped: false };
}

/** The legal move that a typed move names ("Nf3", "g1f3"), or `undefined`. Check marks are ignored. */
export function typedMove(text: string, legal: LegalMove[]): LegalMove | undefined {
  const t = text.trim().replace(/[+#!?]+$/, '');
  return legal.find((m) => m.uci === t.toLowerCase() || m.san.replace(/[+#]+$/, '') === t);
}

/** "clean", "misses" or "failed": how a finished run went. */
export function outcome(run: Run): 'clean' | 'misses' | 'failed' {
  if (run.misses >= MAX_MISSES) {
    return 'failed';
  }
  return run.misses === 0 ? 'clean' : 'misses';
}
