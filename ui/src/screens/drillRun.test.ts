import { describe, expect, it } from 'vitest';
import { DRILL_LEGAL, DRILL_VIEW } from '../api/fixtures';
import { MAX_MISSES, START_RUN, giveUp, isOver, outcome, play, reply, scriptOf, typedMove } from './drillRun';

const script = () => {
  const s = scriptOf(DRILL_VIEW);
  if (s === null) {
    throw new Error('the sample line must set up');
  }
  return s;
};

describe('the drill script (S10q-9)', () => {
  it('lists his usual moves, the question and the better line, with the position before each', () => {
    const s = script();
    expect(s.moves.map((m) => m.san)).toEqual(['e4', 'd5', 'exd5', 'Qxd5', 'Nc3', 'Qd6', 'd4', 'Nf6', 'Nf3', 'a6']);
    expect(s.fens).toHaveLength(s.moves.length + 1);
    // Black's moves are his: the odd indexes
    expect(s.moves.map((m) => m.mine)).toEqual([false, true, false, true, false, true, false, true, false, true]);
    expect(s.moves.map((m) => m.kind)).toEqual(['path', 'path', 'path', 'path', 'path', 'question', 'follow', 'follow', 'follow', 'follow']);
  });

  it('refuses a line whose positions do not add up', () => {
    expect(scriptOf({ ...DRILL_VIEW, path_fens: DRILL_VIEW.path_fens.slice(1) })).toBeNull();
    expect(scriptOf({ ...DRILL_VIEW, fens: [] })).toBeNull();
  });

  it('is played only from the line: the right move goes on, any other counts a wrong move', () => {
    const s = script();
    let run = reply(START_RUN, s);
    expect(run.at).toBe(1);
    const wrong = play(run, s, 'e7e5', 'd5a5');
    expect(wrong.right).toBe(false);
    expect(wrong.run.misses).toBe(1);
    expect(wrong.run.at).toBe(1);
    expect(wrong.run.told?.san).toBe('d5');
    run = play(wrong.run, s, 'd7d5', 'd5a5').run;
    expect(run.at).toBe(2);
    expect(run.told).toBeNull();
  });

  it('is strict at the question: his usual slip is wrong, and says so', () => {
    const s = script();
    const there = { ...START_RUN, at: 5 };
    const slip = play(there, s, 'd5a5', 'd5a5');
    expect(slip.right).toBe(false);
    expect(slip.run.slipped).toBe(true);
    expect(slip.run.told?.san).toBe('Qd6');
    const other = play(there, s, 'd5d8', 'd5a5');
    expect(other.run.slipped).toBe(false);
    expect(other.run.misses).toBe(1);
    const right = play(there, s, 'd5d6', 'd5a5');
    expect(right.right).toBe(true);
    expect(right.run.at).toBe(6);
  });

  it('ends at the third wrong move, or when the line is played to its end', () => {
    const s = script();
    let run = { ...START_RUN, at: 1 };
    for (let i = 0; i < MAX_MISSES; i += 1) {
      expect(isOver(run, s)).toBe(false);
      run = giveUp(run, s);
    }
    expect(isOver(run, s)).toBe(true);
    expect(outcome(run)).toBe('failed');
    // nothing moves after the end
    expect(play(run, s, 'd7d5', 'd5a5').run).toBe(run);
    expect(giveUp(run, s)).toBe(run);
    const done = { ...START_RUN, at: s.moves.length };
    expect(isOver(done, s)).toBe(true);
    expect(outcome(done)).toBe('clean');
    expect(outcome({ ...done, misses: 2 })).toBe('misses');
  });

  it('takes a typed move as SAN or UCI, ignoring check marks', () => {
    const legal = DRILL_LEGAL[DRILL_VIEW.path_fens[4] ?? ''] ?? [];
    expect(typedMove('Qd6', legal)?.uci).toBe('d5d6');
    expect(typedMove('d5d6', legal)?.uci).toBe('d5d6');
    expect(typedMove(' Qd6+ ', legal)?.uci).toBe('d5d6');
    expect(typedMove('Qh5', legal)).toBeUndefined();
  });
});
