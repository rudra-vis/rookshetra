// The example of "How to read the card" (Step 10br): the backend's own answer for a move of a real game, with no names in
// it. The sample game of the browser tests uses the same data.
import type { EvalPoint, ReviewMove, Trap } from '../api/client';

/** A move with the chart's points before and after it. */
export interface PicturedMove {
  move: ReviewMove;
  graph: [EvalPoint, EvalPoint];
}

const LINE = [
  { san: 'Qh4+', uci: 'f6h4', fen: 'rnb1k2r/ppp2pp1/7p/2bPp3/6Pq/3P1P2/PPP4P/RN1QKBNR w KQkq - 1 8', does: 'gives check.' },
  { san: 'Kd2', uci: 'e1d2', fen: 'rnb1k2r/ppp2pp1/7p/2bPp3/6Pq/3P1P2/PPPK3P/RN1Q1BNR b kq - 2 8', does: 'moves the king to d2.' },
  { san: 'Qg5+', uci: 'h4g5', fen: 'rnb1k2r/ppp2pp1/7p/2bPp1q1/6P1/3P1P2/PPPK3P/RN1Q1BNR w kq - 3 9', does: 'gives check.' },
  { san: 'Kc3', uci: 'd2c3', fen: 'rnb1k2r/ppp2pp1/7p/2bPp1q1/6P1/2KP1P2/PPP4P/RN1Q1BNR b kq - 4 9', does: 'moves the king to c3.' },
  { san: 'Bd4+', uci: 'c5d4', fen: 'rnb1k2r/ppp2pp1/7p/3Pp1q1/3b2P1/2KP1P2/PPP4P/RN1Q1BNR w kq - 5 10', does: 'attacks your king and your knight on g1.' },
  { san: 'Kb3', uci: 'c3b3', fen: 'rnb1k2r/ppp2pp1/7p/3Pp1q1/3b2P1/1K1P1P2/PPP4P/RN1Q1BNR b kq - 6 10', does: 'moves the king to b3.' },
];

export const EXAMPLE: PicturedMove = {
  graph: [{ ply: 13, white_chance: 10.16, hover: "-5.92 (White's view)", score: '-5.9' }, { ply: 14, white_chance: 23.08, hover: "-3.27 (White's view)", score: '-3.3' }],
  move: {
    asks: true,
    better_san: null,
    clock_ms: 1751800,
    color: 'black',
    drop_points: null,
    fen_after: 'rn2k2r/ppp2pp1/5q1p/2bPp3/6b1/3P1P2/PPP4P/RN1QKBNR w KQkq - 0 8',
    fen_before: 'rnb1k2r/ppp2pp1/5q1p/2bPp3/6P1/3P1P2/PPP4P/RN1QKBNR b KQkq - 0 7',
    gap: 8.71775666619699,
    grade: 'mistake',
    label: null,
    mine: false,
    number: 7,
    ply: 13,
    san: 'Bxg4',
    sentence: null,
    taken: null,
    uci: 'c8g4',
    words: null,
    better: { uci: 'f6h4', san: 'Qh4+', line_uci: LINE.map((s) => s.uci), steps: LINE.slice(0, 6), mate: false },
    explanation: {
      calm: false,
      chance: 'Your chance to win: 10% → 23%',
      chance_after: 23,
      chance_before: 10,
      film: { better: true, steps: LINE },
      fix: 'Qh4+. Best play goes on like this:',
      little: null,
      main: 'Bxg4 lets your king off. Qh4+ gives 3 checks in a row and drives it out to b3.',
      main_show: { fen: 'rnb1k2r/ppp2pp1/7p/3Pp1q1/3b2P1/1K1P1P2/PPP4P/RN1Q1BNR b kq - 0 1', uci: 'c3b3', arrows: [] },
      note: null,
      score: 'score −5.9 → −3.3',
      situation: 'You were losing, and you still are.',
      verdict: 'Mistake: a clear error',
      why: true,
    },
  },
};

/** The answer to 'Can you take the bishop?' after 7... Bxg4. */
export const EXAMPLE_TRAP: Trap = {
  lead: 'Can you take the bishop?',
  text: ' No: fxg4 wins it, but then Qf2# gives checkmate.',
  fen: 'rn2k2r/ppp2pp1/5q1p/2bPp3/6b1/3P1P2/PPP4P/RN1QKBNR w KQkq - 0 8',
  number: 8,
  color: 'white',
  after: 'c8g4',
  line_uci: ['f3g4', 'f6f2'],
  steps: [
    { san: 'fxg4', uci: 'f3g4', fen: 'rn2k2r/ppp2pp1/5q1p/2bPp3/6P1/3P4/PPP4P/RN1QKBNR b KQkq - 0 8', does: 'takes the bishop on g4.' },
    { san: 'Qf2#', uci: 'f6f2', fen: 'rn2k2r/ppp2pp1/7p/2bPp3/6P1/3P4/PPP2q1P/RN1QKBNR w KQkq - 1 9', does: 'gives checkmate.' },
  ],
  key: 1,
};
