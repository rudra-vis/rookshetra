// The three moves of the approved pictures of Step 10br, as the backend answers them (written from it, not by
// hand): a king let off, a long mate and a slow loss. The words are the ones the core's own tests hold.
import { EXAMPLE, EXAMPLE_TRAP, type PicturedMove } from '../screens/cardExample';

/** A king let off: the example of the help window. */
export const KING_LET_OFF = EXAMPLE;
export const KING_LET_OFF_TRAP = EXAMPLE_TRAP;

const LONG_MATE_LINE = [
  { san: 'Ne5', uci: 'f3e5', fen: 'B2k1b1r/5ppp/2Q5/3pN3/3Pn3/1PP5/P4PPP/4RRK1 b - - 6 18', does: 'attacks the pawn on f7.' },
  { san: 'Ke7', uci: 'd8e7', fen: 'B4b1r/4kppp/2Q5/3pN3/3Pn3/1PP5/P4PPP/4RRK1 w - - 7 19', does: 'guards the pawn on f7.' },
  { san: 'Qb7+', uci: 'c6b7', fen: 'B4b1r/1Q2kppp/8/3pN3/3Pn3/1PP5/P4PPP/4RRK1 b - - 8 19', does: 'gives check and attacks the pawn on d5.' },
  { san: 'Kf6', uci: 'e7f6', fen: 'B4b1r/1Q3ppp/5k2/3pN3/3Pn3/1PP5/P4PPP/4RRK1 w - - 9 20', does: 'moves the king to f6.' },
  { san: 'Qxf7+', uci: 'b7f7', fen: 'B4b1r/5Qpp/5k2/3pN3/3Pn3/1PP5/P4PPP/4RRK1 b - - 0 20', does: 'attacks their king and their bishop on f8.' },
  { san: 'Kg5', uci: 'f6g5', fen: 'B4b1r/5Qpp/8/3pN1k1/3Pn3/1PP5/P4PPP/4RRK1 w - - 1 21', does: 'moves the king to g5.' },
  { san: 'f4+', uci: 'f2f4', fen: 'B4b1r/5Qpp/8/3pN1k1/3PnP2/1PP5/P5PP/4RRK1 b - - 0 21', does: 'gives check and takes space in the centre.' },
  { san: 'Kh4', uci: 'g5h4', fen: 'B4b1r/5Qpp/8/3pN3/3PnP1k/1PP5/P5PP/4RRK1 w - - 1 22', does: 'moves the king to h4.' },
  { san: 'Nf3+', uci: 'e5f3', fen: 'B4b1r/5Qpp/8/3p4/3PnP1k/1PP2N2/P5PP/4RRK1 b - - 2 22', does: 'gives check.' },
  { san: 'Kg4', uci: 'h4g4', fen: 'B4b1r/5Qpp/8/3p4/3PnPk1/1PP2N2/P5PP/4RRK1 w - - 3 23', does: 'moves the king to g4.' },
  { san: 'Qe6+', uci: 'f7e6', fen: 'B4b1r/6pp/4Q3/3p4/3PnPk1/1PP2N2/P5PP/4RRK1 b - - 4 23', does: 'attacks their king and their knight on e4.' },
  { san: 'Kxf4', uci: 'g4f4', fen: 'B4b1r/6pp/4Q3/3p4/3Pnk2/1PP2N2/P5PP/4RRK1 w - - 0 24', does: 'takes the pawn on f4.' },
  { san: 'Qe5+', uci: 'e6e5', fen: 'B4b1r/6pp/8/3pQ3/3Pnk2/1PP2N2/P5PP/4RRK1 b - - 1 24', does: 'attacks their king and their knight on e4.' },
  { san: 'Kg4', uci: 'f4g4', fen: 'B4b1r/6pp/8/3pQ3/3Pn1k1/1PP2N2/P5PP/4RRK1 w - - 2 25', does: 'moves the king to g4.' },
  { san: 'h3#', uci: 'h2h3', fen: 'B4b1r/6pp/8/3pQ3/3Pn1k1/1PP2N1P/P5P1/4RRK1 b - - 0 25', does: 'gives checkmate.' },
];

export const LONG_MATE: PicturedMove = {
  graph: [{ ply: 34, white_chance: 100.0, hover: 'White mates in 8', score: 'M8' }, { ply: 35, white_chance: 99.99, hover: "+24.06 (White's view)", score: '+24.1' }],
  move: {
    asks: false,
    better_san: null,
    clock_ms: 1521800,
    color: 'white',
    drop_points: null,
    fen_after: 'B2k1b1r/5ppp/8/3Q4/3Pn3/1PP2N2/P4PPP/4RRK1 b - - 0 18',
    fen_before: 'B2k1b1r/5ppp/2Q5/3p4/3Pn3/1PP2N2/P4PPP/4RRK1 w - - 5 18',
    gap: 0.0,
    grade: 'inaccuracy',
    label: null,
    mine: true,
    number: 18,
    ply: 34,
    san: 'Qxd5+',
    sentence: null,
    taken: null,
    uci: 'c6d5',
    words: null,
    better: { uci: 'f3e5', san: 'Ne5', line_uci: LONG_MATE_LINE.map((s) => s.uci), steps: LONG_MATE_LINE.slice(0, 6), mate: true },
    explanation: {
      calm: true,
      chance: 'Your chance to win: stays 100%',
      chance_after: 100,
      chance_before: 100,
      film: { better: true, steps: LONG_MATE_LINE },
      fix: 'Ne5, checkmate in 8 moves whatever they play. It starts like this:',
      little: null,
      main: 'Qxd5+ lets a forced checkmate go.',
      main_show: null,
      note: null,
      score: 'score mate in 8 → +24.1',
      situation: 'You were winning, and you still are.',
      verdict: 'Inaccuracy: a small slip',
      why: true,
    },
  },
};

const SLOW_LOSS_LINE = [
  { san: 'Rxc1', uci: 'a1c1', fen: '4k1n1/2p2pp1/2P5/3p3p/4pPq1/2P1P1P1/rPN3BP/2r2RK1 w - - 0 23', does: 'takes the bishop on c1 and attacks the knight on c2.' },
  { san: 'Rxc1', uci: 'f1c1', fen: '4k1n1/2p2pp1/2P5/3p3p/4pPq1/2P1P1P1/rPN3BP/2R3K1 b - - 0 23', does: 'takes the rook on c1.' },
  { san: 'Qe2', uci: 'g4e2', fen: '4k1n1/2p2pp1/2P5/3p3p/4pP2/2P1P1P1/rPN1q1BP/2R3K1 w - - 1 24', does: 'attacks their knight on c2 and their bishop on g2.' },
  { san: 'Bh3', uci: 'g2h3', fen: '4k1n1/2p2pp1/2P5/3p3p/4pP2/2P1P1PB/rPN1q2P/2R3K1 b - - 2 24', does: 'moves the bishop to h3.' },
  { san: 'Qd2', uci: 'e2d2', fen: '4k1n1/2p2pp1/2P5/3p3p/4pP2/2P1P1PB/rPNq3P/2R3K1 w - - 3 25', does: 'attacks their rook on c1 and their knight on c2.' },
  { san: 'Rf1', uci: 'c1f1', fen: '4k1n1/2p2pp1/2P5/3p3p/4pP2/2P1P1PB/rPNq3P/5RK1 b - - 4 25', does: 'moves the rook to f1.' },
  { san: 'Qxc2', uci: 'd2c2', fen: '4k1n1/2p2pp1/2P5/3p3p/4pP2/2P1P1PB/rPq4P/5RK1 w - - 0 26', does: 'takes the knight on c2 and attacks the pawn on b2.' },
  { san: 'Rf2', uci: 'f1f2', fen: '4k1n1/2p2pp1/2P5/3p3p/4pP2/2P1P1PB/rPq2R1P/6K1 b - - 1 26', does: 'attacks the queen on c2.' },
  { san: 'Ra1+', uci: 'a2a1', fen: '4k1n1/2p2pp1/2P5/3p3p/4pP2/2P1P1PB/1Pq2R1P/r5K1 w - - 2 27', does: 'gives check.' },
  { san: 'Rf1', uci: 'f2f1', fen: '4k1n1/2p2pp1/2P5/3p3p/4pP2/2P1P1PB/1Pq4P/r4RK1 b - - 3 27', does: 'attacks the rook on a1.' },
  { san: 'Rxf1+', uci: 'a1f1', fen: '4k1n1/2p2pp1/2P5/3p3p/4pP2/2P1P1PB/1Pq4P/5rK1 w - - 0 28', does: 'takes the rook on f1 and gives check.' },
  { san: 'Bxf1', uci: 'h3f1', fen: '4k1n1/2p2pp1/2P5/3p3p/4pP2/2P1P1P1/1Pq4P/5BK1 b - - 0 28', does: 'takes the rook on f1.' },
  { san: 'Qxb2', uci: 'c2b2', fen: '4k1n1/2p2pp1/2P5/3p3p/4pP2/2P1P1P1/1q5P/5BK1 w - - 0 29', does: 'takes the pawn on b2 and attacks the pawn on c3.' },
];

export const SLOW_LOSS: PicturedMove = {
  graph: [{ ply: 42, white_chance: 5.96, hover: "-7.49 (White's view)", score: '-7.5' }, { ply: 43, white_chance: 4.69, hover: "-8.18 (White's view)", score: '-8.2' }],
  move: {
    asks: false,
    better_san: null,
    clock_ms: 1065800,
    color: 'white',
    drop_points: null,
    fen_after: '4k1n1/2p2pp1/2P5/3p3p/4pPq1/2P1P1P1/rPN3BP/r1B2RK1 b - - 2 22',
    fen_before: '4k1n1/2p2pp1/2P5/3p3p/3NpPq1/2P1P1P1/rP4BP/r1B2RK1 w - - 1 22',
    gap: 1.5783246737386705,
    grade: 'inaccuracy',
    label: null,
    mine: false,
    number: 22,
    ply: 42,
    san: 'Nc2',
    sentence: null,
    taken: null,
    uci: 'd4c2',
    words: null,
    better: null,
    explanation: {
      calm: true,
      chance: 'Your chance to win: 94% → 95%',
      chance_after: 95,
      chance_before: 94,
      film: { better: false, steps: SLOW_LOSS_LINE },
      fix: null,
      little: null,
      main: 'Nc2 loses 2 points of material within 7 moves.',
      main_show: { fen: '4k1n1/2p2pp1/2P5/3p3p/4pP2/2P1P1P1/1q5P/5BK1 w - - 0 1', uci: 'c2b2', arrows: [] },
      note: null,
      score: 'score −7.5 → −8.2',
      situation: 'You were winning, and you still are.',
      verdict: 'Inaccuracy: a small slip',
      why: true,
    },
  },
};

