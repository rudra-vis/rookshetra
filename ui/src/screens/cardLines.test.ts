import { describe, expect, it } from 'vitest';
import { KING_LET_OFF, KING_LET_OFF_TRAP, LONG_MATE, SLOW_LOSS } from '../api/cardPictures';
import { TAKE_GAME_ID, TAKE_TRAP } from '../api/fixtures';
import { SCENARIOS } from '../api/fake';
import type { ReviewMove, Trap } from '../api/client';
import { exploreLine, firstLine, linesOf, moveNumber, numberedLine, trapOf } from './cardLines';

/** Move `ply` of the game with the knight that looks free. */
async function taken(ply: number): Promise<ReviewMove> {
  const move = (await SCENARIOS['take']?.().reviewGame(TAKE_GAME_ID))?.moves[ply];
  if (!move) {
    throw new Error('no such move');
  }
  return move;
}

describe('the lines of a review card (Step 10br)', () => {
  it('S10br-8: a king let off has the better line and the capture that is not free', () => {
    const { move } = KING_LET_OFF;
    const trap = trapOf(move, KING_LET_OFF_TRAP);
    const lines = linesOf(move, trap);
    expect(Object.keys(lines)).toEqual(['better', 'trap']);
    expect(lines.better).toMatchObject({ total: 6, number: 7, color: 'black' });
    expect(lines.trap).toMatchObject({ total: 2, number: 8, color: 'white' });
    expect(firstLine(lines)).toBe('better');
    expect(exploreLine(move, 'better', trap)).toEqual({ fen: move.fen_before, line: ['f6h4', 'e1d2', 'h4g5', 'd2c3', 'c5d4', 'c3b3'], played: 'c8g4', led: null });
    // the bishop stands on g4 only after the move, so that move leads there
    expect(exploreLine(move, 'trap', trap)).toEqual({ fen: move.fen_after, line: ['f3g4', 'f6f2'], played: null, led: 'c8g4' });
  });

  it('S10br-7: a long mate has every move of it for the board, and goes to Explore whole', () => {
    const { move } = LONG_MATE;
    const lines = linesOf(move, null);
    expect(lines.better).toMatchObject({ total: 15, number: 18, color: 'white' });
    expect(lines.better?.steps).toHaveLength(15);
    expect(move.better?.steps).toHaveLength(6);
    expect(exploreLine(move, 'better', null).line).toHaveLength(15);
    expect(exploreLine(move, 'better', null).line.at(-1)).toBe('h2h3');
  });

  it('S10br-8: what follows the move that was played starts with the reply, and Explore with the move', () => {
    const { move } = SLOW_LOSS;
    const lines = linesOf(move, null);
    expect(lines).toEqual({ after: { steps: move.explanation?.film?.steps, total: 13, number: 22, color: 'black' } });
    expect(firstLine(lines)).toBe('after');
    const opened = exploreLine(move, 'after', null);
    expect(opened).toMatchObject({ fen: move.fen_before, played: 'd4c2', led: null });
    expect(opened.line).toHaveLength(14);
    expect(opened.line.slice(0, 2)).toEqual(['d4c2', 'a1c1']);
  });

  it('S10br-8: after a move of Black the reply is White’s next move', async () => {
    const lines = linesOf(await taken(5), null);
    expect(lines.after).toMatchObject({ number: 4, color: 'white', total: 5 });
  });

  it('S10br-8: a capture that was played shows its line once, under the reason', async () => {
    const move = await taken(5);
    expect(move.taken).not.toBeNull();
    expect(trapOf(move, null)).toBeNull();
    // without those moves under the reason the line of the capture is the only one there is
    const other = { ...move, explanation: move.explanation && { ...move.explanation, film: null } };
    expect(trapOf(other, null)).toBe(move.taken);
    expect(exploreLine(other, 'trap', move.taken)).toMatchObject({ fen: move.fen_before, played: 'f6e5', led: null });
    // the question about a free piece is always asked
    const asked: Trap = TAKE_TRAP;
    expect(trapOf(await taken(4), asked)).toBe(asked);
  });

  it('S10br-8: a move with nothing to show has no line, and Explore opens its position', async () => {
    const quiet = await taken(0);
    expect(linesOf(quiet, null)).toEqual({});
    expect(firstLine({})).toBeNull();
    expect(exploreLine(quiet, null, null)).toEqual({ fen: quiet.fen_before, line: [], played: 'e2e4', led: null });
    // one move is the arrow on the board, and no line
    const { move } = KING_LET_OFF;
    const one = { ...move, explanation: null, better: move.better && { ...move.better, steps: move.better.steps.slice(0, 1) } };
    expect(linesOf(one, null)).toEqual({});
  });

  it('S8 and S10bl: the numbers of a line, from White’s move or Black’s', () => {
    expect(numberedLine(5, 'black', ['b5', 'Bb3', 'd6'])).toBe('5... b5 6. Bb3 d6');
    expect(numberedLine(4, 'white', ['d4', 'exd4', 'Nxd4'])).toBe('4. d4 exd4 5. Nxd4');
    expect([0, 1, 2].map((i) => moveNumber(7, 'black', i))).toEqual(['7...', '8.', '8...']);
    expect([0, 1, 2].map((i) => moveNumber(7, 'white', i))).toEqual(['7.', '7...', '8.']);
  });
});
