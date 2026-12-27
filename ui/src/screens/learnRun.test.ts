import { describe, expect, it } from 'vitest';
import type { LessonMoveView, LessonView, MapMoveView } from '../api/client';
import { START_FEN } from '../api/fixtures';
import { allOver, fenAt, forgive, goodToo, nextOf, nextWalk, shareText, show, startRun, step, tryMove, walkOver, walksOf } from './learnRun';

const move = (san: string, more: Partial<LessonMoveView> = {}): LessonMoveView => ({ san, uci: `uci-${san}`, fen: `after ${san}`, says: `does ${san}.`, ask: null, hint: null, of_100: null, who: null, ...more });
const view = (side: string, line: string[], rounds: string[][]): LessonView => ({
  id: `${side}:Test`,
  family: 'Test',
  variation: null,
  side,
  line: line.map((s) => move(s)),
  rounds: rounds.map((r) => r.map((s) => move(s))),
  done: 0,
  last_done: null,
  due: true,
  due_on: null,
});
const SCOTCH = view('white', ['e4', 'e5', 'd4'], [['exd4', 'Nxd4'], ['d6', 'd5'], ['Nf6', 'dxe5']]);
const sans = (walks: ReturnType<typeof walksOf>) => walks.map((w) => `${w.moves.map((m) => m.san).join(' ')} from ${String(w.from)}`);

describe('the run of a lesson (Step 10br)', () => {
  it('S10br-14: watches the opening with the most usual answer, and plays every answer', () => {
    expect(sans(walksOf(SCOTCH, 'watch'))).toEqual(['e4 e5 d4 exd4 Nxd4 from 0']);
    // the first answer comes with the whole opening, the others from its end
    expect(sans(walksOf(SCOTCH, 'play'))).toEqual(['e4 e5 d4 exd4 Nxd4 from 0', 'e4 e5 d4 d6 d5 from 3', 'e4 e5 d4 Nf6 dxe5 from 3']);
  });

  it('S10br-14: from memory another answer comes first each time', () => {
    const firsts = [0, 1, 2, 3].map((done) => walksOf(SCOTCH, 'memory', done)[0]?.moves[3]?.san);
    expect(firsts).toEqual(['exd4', 'd6', 'Nf6', 'exd4']);
    expect(walksOf(SCOTCH, 'memory', 1).map((w) => w.from)).toEqual([0, 3, 3]);
  });

  it('S10br-14: knows whose move it is for both colours, and works with no answers at all', () => {
    expect(walksOf(SCOTCH, 'play')[0]?.moves.map((m) => m.mine)).toEqual([true, false, true, false, true]);
    const black = walksOf(view('black', ['e4', 'd5'], []), 'play');
    expect(black).toHaveLength(1);
    expect(black[0]?.moves.map((m) => m.mine)).toEqual([false, true]);
  });

  it('S10br-14: a right move goes on, a wrong one stays and counts, and is taken back when it was good too', () => {
    const walks = walksOf(SCOTCH, 'memory');
    let run = startRun(walks);
    const wrong = tryMove(walks, run, 'uci-a3');
    expect(wrong.right).toBe(false);
    expect(wrong.run).toMatchObject({ at: 0, misses: 1, wrong: 'uci-a3' });
    expect(forgive(wrong.run)).toMatchObject({ misses: 0, wrong: 'uci-a3' });
    const right = tryMove(walks, wrong.run, 'uci-e4');
    expect(right.right).toBe(true);
    expect(right.run).toMatchObject({ at: 1, misses: 1, wrong: null });
    // asking for the move counts too, and is over once it is played
    run = show({ ...right.run, at: 2 });
    expect(run).toMatchObject({ misses: 2, shown: true });
    expect(tryMove(walks, run, 'uci-d4').run).toMatchObject({ at: 3, misses: 2, shown: false });
  });

  it('S10br-14: never ends early: ten wrong moves and the run still waits for the right one', () => {
    const walks = walksOf(SCOTCH, 'memory');
    let run = startRun(walks);
    for (let i = 0; i < 10; i += 1) {
      run = tryMove(walks, run, 'uci-a3').run;
    }
    expect(run.misses).toBe(10);
    expect(walkOver(walks, run)).toBe(false);
    expect(nextOf(walks, run)?.san).toBe('e4');
  });

  it('S10br-14: goes back to the end of the opening for the next answer, and is over after the last', () => {
    const walks = walksOf(SCOTCH, 'play');
    let run = startRun(walks);
    for (let i = 0; i < 5; i += 1) {
      run = step(run);
    }
    expect(walkOver(walks, run)).toBe(true);
    expect(allOver(walks, run)).toBe(false);
    run = nextWalk(walks, run);
    expect(run).toMatchObject({ walk: 1, at: 3 });
    expect(nextOf(walks, run)?.san).toBe('d6');
    run = nextWalk(walks, { ...run, at: 5 });
    expect(allOver(walks, { ...run, at: 5 })).toBe(true);
    expect(nextWalk(walks, run).walk).toBe(2);
  });

  it('S10br-14: knows the position after each move', () => {
    const [walk] = walksOf(SCOTCH, 'play');
    expect(fenAt(walk, 0)).toBe(START_FEN);
    expect(fenAt(walk, 3)).toBe('after d4');
    expect(fenAt(undefined, 2)).toBe(START_FEN);
  });

  it('S10br-14: a good move that is not the one is told apart from a weak one', () => {
    const map = (grade: MapMoveView['grade']): MapMoveView => ({ uci: 'd1d4', san: 'Qxd4', grade, drop_points: 41.6, chance_before: 53, chance_after: 11, words: '', fact: null, said: [], why_not: null });
    expect((['brilliant', 'great', 'best', 'excellent', 'good', 'book'] as const).every((g) => goodToo(map(g)))).toBe(true);
    expect((['inaccuracy', 'mistake', 'miss', 'blunder'] as const).some((g) => goodToo(map(g)))).toBe(false);
  });

  it('S10br-12: says how many players answer so, and whose games say it', () => {
    expect(shareText(move('exd4', { of_100: 47, who: 'under1000' }))).toBe('47 of 100 players under 1000 do.');
    expect(shareText(move('exd4', { of_100: 47, who: 'everyone' }))).toBe('47 of 100 players do.');
    expect(shareText(move('e5'))).toBe('');
  });
});
