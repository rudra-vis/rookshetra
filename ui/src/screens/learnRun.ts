// "Learn it" (Step 10br): the lesson of an opening as a run, judged from the lesson alone. It knows
// no chess: which move is right comes with the lesson, and what a wrong move does comes from the engine.
import type { LessonMoveView, LessonView, MapMoveView } from '../api/client';
import { START_FEN } from '../board/start';

export type Stage = 'watch' | 'play' | 'memory';

export interface LearnMove extends LessonMoveView {
  /** A move of the user; the other ones are played by the app. */
  mine: boolean;
}

/** One way through: the opening's own moves, then one usual answer with what follows it. */
export interface Walk {
  moves: LearnMove[];
  /** The first move that is played: the moves before it are on the board already. */
  from: number;
}

/**
 * The walks of a stage. Watching shows the opening and the most usual answer. Playing goes through
 * every answer, each from the end of the opening. From memory does the same, but `done` runs later
 * another answer comes first.
 */
export function walksOf(view: LessonView, stage: Stage, done = 0): Walk[] {
  const white = view.side === 'white';
  const walk = (round: LessonMoveView[], from: number): Walk => ({
    moves: [...view.line, ...round].map((m, i) => ({ ...m, mine: (i % 2 === 0) === white })),
    from,
  });
  const n = view.rounds.length;
  if (n === 0) {
    return [walk([], 0)];
  }
  if (stage === 'watch') {
    return [walk(view.rounds[0] ?? [], 0)];
  }
  const first = stage === 'memory' ? done % n : 0;
  return view.rounds.map((_, i) => walk(view.rounds[(first + i) % n] ?? [], i === 0 ? 0 : view.line.length));
}

export interface Run {
  /** Which walk, from 0. */
  walk: number;
  /** The index of the next move of that walk. */
  at: number;
  /** Wrong moves so far, and moves that were shown. Only the run from memory counts them. */
  misses: number;
  /** The move was asked for: it is shown until it is played. */
  shown: boolean;
  /** The hint was asked for. */
  hinted: boolean;
  /** The last wrong move at this position, in UCI. */
  wrong: string | null;
}

export function startRun(walks: Walk[]): Run {
  return { walk: 0, at: walks[0]?.from ?? 0, misses: 0, shown: false, hinted: false, wrong: null };
}

/** The move to be played now; `undefined` when the walk is at its end. */
export function nextOf(walks: Walk[], run: Run): LearnMove | undefined {
  return walks[run.walk]?.moves[run.at];
}

/** The walk is played to its end. */
export function walkOver(walks: Walk[], run: Run): boolean {
  return nextOf(walks, run) === undefined;
}

/** Every walk is played to its end. */
export function allOver(walks: Walk[], run: Run): boolean {
  return walkOver(walks, run) && run.walk >= walks.length - 1;
}

/** One move on, whoever plays it. */
export function step(run: Run): Run {
  return { ...run, at: run.at + 1, shown: false, hinted: false, wrong: null };
}

/** The user's move `uci`: the right one goes on, another one stays where it is and counts. */
export function tryMove(walks: Walk[], run: Run, uci: string): { run: Run; right: boolean } {
  if (nextOf(walks, run)?.uci === uci) {
    return { run: step(run), right: true };
  }
  return { run: { ...run, misses: run.misses + 1, wrong: uci }, right: false };
}

/** The engine says that the last move was good too: it does not count as wrong. */
export function forgive(run: Run): Run {
  return { ...run, misses: Math.max(0, run.misses - 1) };
}

/** "Show me the move": it counts like a wrong one. */
export function show(run: Run): Run {
  return { ...run, misses: run.misses + 1, shown: true, wrong: null };
}

/** The next answer, from the end of the opening. */
export function nextWalk(walks: Walk[], run: Run): Run {
  const walk = Math.min(run.walk + 1, walks.length - 1);
  return { ...run, walk, at: walks[walk]?.from ?? 0, shown: false, hinted: false, wrong: null };
}

/** The position after the first `n` moves of a walk. */
export function fenAt(walk: Walk | undefined, n: number): string {
  return walk?.moves[n - 1]?.fen ?? START_FEN;
}

const GOOD = ['brilliant', 'great', 'best', 'excellent', 'good', 'book'];

/** Another move than the lesson's, but a good one: it is not a mistake. */
export function goodToo(move: MapMoveView): boolean {
  return GOOD.includes(move.grade);
}

/** "47 of 100 players under 1000 do."; empty for a move of the opening itself. */
export function shareText(move: LessonMoveView): string {
  if (move.of_100 === null) {
    return '';
  }
  return `${String(move.of_100)} of 100 players${move.who === 'under1000' ? ' under 1000' : ''} do.`;
}
