import { describe, expect, it } from 'vitest';
import { START_FEN } from '../api/fixtures';
import { takenAlong, takenWords } from './captured';

const none = { p: 0, n: 0, b: 0, r: 0, q: 0 };
/** Only the board matters here. */
const at = (board: string) => `${board} w - - 0 1`;

describe('the pieces taken so far (S10bq-6)', () => {
  it('counts what is gone along a game, and who is ahead on the board', () => {
    expect(takenAlong([])).toEqual({ w: none, b: none, lead: 0 });
    expect(takenAlong([START_FEN])).toEqual({ w: none, b: none, lead: 0 });
    // 1. e4 e5 2. Nf3 f6 3. Nxe5 fxe5
    const knight = takenAlong([START_FEN, 'rnbqkbnr/pppp2pp/5p2/4N3/4P3/8/PPPP1PPP/RNBQKB1R b KQkq - 0 3', 'rnbqkbnr/pppp2pp/8/4p3/4P3/8/PPPP1PPP/RNBQKB1R w KQkq - 0 4']);
    expect(knight).toEqual({ w: { ...none, n: 1 }, b: { ...none, p: 1 }, lead: -2 });
  });

  it('a pawn that becomes a queen was not taken, and what it takes on the way was', () => {
    const before = at('1r2k3/P7/8/8/8/8/8/4K3');
    const played = takenAlong([before, at('1r2k3/P7/8/8/8/8/8/4K3'), at('1Q2k3/8/8/8/8/8/8/4K3')]);
    const start = takenAlong([before]);
    // the rook is gone, the pawn is not
    expect(played.b.r - start.b.r).toBe(1);
    expect(played.w).toEqual(start.w);
    expect(played.lead).toBe(9);
    // promoting without taking takes nothing from anyone
    const quiet = takenAlong([before, at('Qr2k3/8/8/8/8/8/8/4K3')]);
    expect([quiet.w, quiet.b]).toEqual([start.w, start.b]);
    // and the new queen can be taken in its turn
    const back = takenAlong([before, at('Qr2k3/8/8/8/8/8/8/4K3'), at('r3k3/8/8/8/8/8/8/4K3')]);
    expect(back.w.q - start.w.q).toBe(1);
    expect(back.w.p).toBe(start.w.p);
  });

  it('a game that starts from a position counts what that position misses, and an extra piece as a pawn that made it', () => {
    const drill = takenAlong([at('4k3/5p2/8/8/8/8/5P2/4K2R')]);
    expect(drill.b).toEqual({ p: 7, n: 2, b: 2, r: 2, q: 1 });
    expect(drill.w).toEqual({ p: 7, n: 2, b: 2, r: 1, q: 1 });
    expect(drill.lead).toBe(5);
    // two white queens and seven pawns: nothing of White's was taken
    expect(takenAlong([at('rnbqkbnr/pppppppp/8/8/8/8/PPPPPPP1/RNBQKBNQ')]).w).toEqual({ ...none, r: 1 });
  });

  it('says them in words', () => {
    expect(takenWords(none)).toBe('');
    expect(takenWords({ ...none, p: 1 })).toBe('a pawn');
    expect(takenWords({ ...none, p: 2, r: 1 })).toBe('2 pawns and a rook');
    expect(takenWords({ p: 7, n: 2, b: 1, r: 1, q: 1 })).toBe('7 pawns, 2 knights, a bishop, a rook and a queen');
  });
});
