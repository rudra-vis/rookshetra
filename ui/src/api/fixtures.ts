// Fixtures for the in-memory client: one short game, three puzzles and the numbers around them.
// They are made up (not engine output); the real labels are checked against `coach report` by the
// Rust tests and the real-app test. The positions are real, so the board can draw them.
import { START_FEN } from '../board/start';
import { BOOK_COUNTED, BOOK_OPENINGS, LESSON_MAPS } from './openingSamples';
import type {
  BoardPicture,
  MomentView,
  BetterMove,
  MoveExplanation,
  Dashboard,
  DrillLineRow,
  DrillLineView,
  EvalPoint,
  GameReview,
  GameSummary,
  LegalMove,
  MapMoveView,
  MoveMapView,
  LineMoveView,
  OpeningFamilies,
  OpeningHit,
  OpeningPage,
  OpeningRow,
  OpeningTree,
  TreeNodeView,
  ProgressArrow,
  ProgressBar,
  ProgressCost,
  ProgressGameGroup,
  ProgressRate,
  ProgressPage,
  ProgressChart,
  ProgressPoint,
  ProgressTrain,
  TodayPage,
  MistakeKind,
  PuzzleFilters,
  PuzzleSummary,
  ReviewGrade,
  ReviewMove,
  Sentence,
  Trap,
} from './types.gen';
import { KING_LET_OFF, LONG_MATE, SLOW_LOSS } from './cardPictures';

/** The bar's score text for a fixture win chance: pawns with one decimal, signed (the real one is made in coach-api). */
export function scoreOf(whiteChance: number): string {
  const pawns = (whiteChance - 50) / 25;
  return `${pawns < 0 ? '-' : '+'}${Math.abs(pawns).toFixed(1)}`;
}

/** The day the fake app thinks it is. */
export const FAKE_TODAY = '2026-11-17';

export { START_FEN };

/** Ruy Lopez: [san, uci, fen after the move]; the position before a move is the one after the last. */
const LINE: [string, string, string][] = [
  ['e4', 'e2e4', 'rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1'],
  ['e5', 'e7e5', 'rnbqkbnr/pppp1ppp/8/4p3/4P3/8/PPPP1PPP/RNBQKBNR w KQkq - 0 2'],
  ['Nf3', 'g1f3', 'rnbqkbnr/pppp1ppp/8/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R b KQkq - 1 2'],
  ['Nc6', 'b8c6', 'r1bqkbnr/pppp1ppp/2n5/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R w KQkq - 2 3'],
  ['Bb5', 'f1b5', 'r1bqkbnr/pppp1ppp/2n5/1B2p3/4P3/5N2/PPPP1PPP/RNBQK2R b KQkq - 3 3'],
  ['a6', 'a7a6', 'r1bqkbnr/1ppp1ppp/p1n5/1B2p3/4P3/5N2/PPPP1PPP/RNBQK2R w KQkq - 0 4'],
  ['Ba4', 'b5a4', 'r1bqkbnr/1ppp1ppp/p1n5/4p3/B3P3/5N2/PPPP1PPP/RNBQK2R b KQkq - 1 4'],
  ['Nf6', 'g8f6', 'r1bqkb1r/1ppp1ppp/p1n2n2/4p3/B3P3/5N2/PPPP1PPP/RNBQK2R w KQkq - 2 5'],
  ['O-O', 'e1g1', 'r1bqkb1r/1ppp1ppp/p1n2n2/4p3/B3P3/5N2/PPPP1PPP/RNBQ1RK1 b kq - 3 5'],
  ['Be7', 'f8e7', 'r1bqk2r/1pppbppp/p1n2n2/4p3/B3P3/5N2/PPPP1PPP/RNBQ1RK1 w kq - 4 6'],
];

const WORDS: Record<string, string> = {
  inaccuracy: 'Inaccuracy. Better was d4 (keeps a small edge).',
  mistake: 'Mistake. Better was d4 (wins about a pawn).',
  blunder: 'Blunder. Better was Nc3 (wins a piece).',
};

const BEST_KIND: ReviewGrade[] = ['brilliant', 'great', 'best'];
/** The win-chance points each grade gives up in the fixtures. */
const FIXTURE_DROP: Record<ReviewGrade, number> = {
  brilliant: 0,
  great: 0,
  best: 0,
  excellent: 1,
  good: 1,
  book: 1,
  inaccuracy: 11.3,
  mistake: 21.5,
  miss: 25,
  blunder: 34.2,
};

/** What the backend's sentence looks like (made up: 60% on the best line, 60 minus the drop after the move). */
function sentenceFor(grade: ReviewGrade, drop: number, better: string | null): string {
  const name = `${grade[0]?.toUpperCase() ?? ''}${grade.slice(1)}`;
  const kept = Math.round(60 - drop);
  const body = BEST_KIND.includes(grade) ? 'It keeps 60%.' : `The best move keeps 60%, this one ${kept}% (-${drop.toFixed(1)}).`;
  return `${name}. ${body}${better ? ` Better was ${better}.` : ''}`;
}

const MEANING: Record<ReviewGrade, string> = {
  brilliant: 'a strong move that gives something up',
  great: 'the best move, and the others were clearly worse',
  best: "the engine's choice",
  excellent: 'almost as good as the best',
  good: 'a fine move',
  book: 'a known opening move',
  inaccuracy: 'a small slip',
  mistake: 'a clear error',
  miss: 'a chance that was not taken',
  blunder: 'a serious error',
};

export const SAW_FURTHER = 'The move itself changed nothing: the computer saw further once it was played.';

/** Whose move a card is about: yours or theirs, or a side of a game without a "you" (White's numbers then). */
type Whose = 'mine' | 'theirs' | 'white' | 'black';

function whoseOf(game: GameSummary, color: string): Whose {
  if (game.study || game.my_color === null) {
    return color === 'black' ? 'black' : 'white';
  }
  return color === game.my_color ? 'mine' : 'theirs';
}

/**
 * What the backend's card looks like (made up: a level game, 60% for the side that moves on the best line and 60 minus
 * the drop after the move; the real one is made in coach-core `explain`). The numbers are the user's, whoever moved
 * (Step 10br). `little`: the better move of a small loss, on a move that is not weak (Step 10bo).
 */
export function explanationFor(san: string, grade: ReviewGrade, drop: number, better: string | null, little: string | null = null, whose: Whose = 'mine'): MoveExplanation {
  const name = `${grade[0]?.toUpperCase() ?? ''}${grade.slice(1)}`;
  const calm = drop < 2;
  const you = whose === 'mine' || whose === 'theirs';
  const own = whose === 'mine' || whose === 'white';
  const [before, after] = own ? [60, Math.round(60 - drop)] : [40, Math.round(40 + drop)];
  const [plus, minus] = own ? ['+', '−'] : ['−', '+'];
  const now = drop >= 20 ? `Now ${you ? 'you are' : 'White is'} ${own ? 'worse' : 'better'}.` : null;
  return {
    verdict: `${name}: ${MEANING[grade]}`,
    situation: now === null ? 'The game was level, and it still is.' : `The game was level. ${now}`,
    chance: `${you ? 'Your' : "White's"} chance to win: ${before === after ? `stays ${String(after)}%` : `${String(before)}% → ${String(after)}%`}`,
    score: `score ${plus}0.2 → ${drop >= 20 ? `${minus}1.4` : `${plus}0.1`}`,
    chance_before: before,
    chance_after: after,
    note: null,
    main: better ? `${san} loses a pawn within 3 moves.` : null,
    why: MISTAKE_GRADES.includes(grade),
    main_show: null,
    // the moves behind that sentence, each with a position of its own on the made-up board
    film: better ? { better: false, steps: stepsOf(['Qh5+', 'g6', 'Qxe5+'], ['d1h5', 'g7g6', 'h5e5'], { 'Qh5+': 'gives check.', 'Qxe5+': 'takes the pawn on e5.' }, '4kp2') } : null,
    fix: better ? `${better}. It takes space in the centre. Best play goes on like this:` : null,
    little: little === null ? null : { uci: 'd2d4', san: little, why: `It stops them from playing e4, which threatens your knight.` },
    calm,
  };
}

/** White's chance to win before each move, then after the last one (11 points). */
const CHANCES = [52, 53, 52, 53, 52, 34, 36, 35, 37, 33, 34];

function number(ply: number): number {
  return Math.floor(ply / 2) + 1;
}

const MISTAKE_GRADES: ReviewGrade[] = ['inaccuracy', 'mistake', 'miss', 'blunder'];

const WORDS_FOR = (grade: string, better: string, swing = 'wins about a pawn') =>
  `${grade[0]?.toUpperCase() ?? ''}${grade.slice(1)}. Better was ${better} (${swing}).`;

/** The game that carries all ten grades, one on each move (the user is White: 6 and 8 are theirs). */
export const TEN_GRADES_GAME_ID = 10;
const TEN_GRADES: ReviewGrade[] = ['brilliant', 'great', 'best', 'excellent', 'good', 'book', 'inaccuracy', 'mistake', 'miss', 'blunder'];
/** The moves of a made-up line. The positions are not the real ones after each move: the fake board only has to change. */
function stepsOf(line: string[], uci: string[], does: Record<string, string> = {}, top = '4k3'): BetterMove['steps'] {
  return line.map((san, i) => ({
    san,
    uci: uci[i] ?? '',
    fen: `${top}/8/8/8/8/8/${String(i + 1)}P${String(6 - i)}/4K3 w - - 0 ${String(i + 1)}`,
    does: does[san] ?? null,
  }));
}

const better = (line: string[], line_uci: string[], does: Record<string, string> = {}): BetterMove => ({
  uci: line_uci[0] ?? '',
  san: line[0] ?? '',
  line_uci,
  steps: stepsOf(line, line_uci, does),
  mate: false,
});

const BETTER: Record<number, BetterMove> = {
  4: better(['d4', 'exd4', 'Nxd4'], ['d2d4', 'e5d4', 'f3d4'], { exd4: 'takes the pawn on d4.' }),
  5: better(['Nc3', 'Nf6', 'd3', 'Bc5', 'Bg5', 'd6'], ['b1c3', 'g8f6', 'd2d3', 'f8c5', 'c1g5', 'd7d6']),
  6: better(['d4', 'exd4', 'Nxd4'], ['d2d4', 'e5d4', 'f3d4'], { exd4: 'takes the pawn on d4.' }),
  7: better(['Bc5', 'c3', 'Nf6'], ['f8c5', 'c2c3', 'g8f6']),
  8: better(['d3', 'b5', 'Bb3', 'd6', 'c3', 'Be7'], ['d2d3', 'b7b5', 'a4b3', 'd7d6', 'c2c3', 'f8e7']),
  9: better(['b5', 'Bb3', 'd6'], ['b7b5', 'a4b3', 'd7d6']),
};

/** The game with 60 moves (120 plies: the knights go out and home again), for layout checks on a long game. */
export const LONG_GAME_ID = 99;
/** A game of 27 moves and one of 78 with every grade and long move names (Step 10bm, the card's checks). */
export const MIDDLE_GAME_ID = 97;
export const FULL_GAME_ID = 98;
const KNIGHT_DANCE: [string, string, string][] = [
  ['Nf3', 'g1f3', 'rnbqkbnr/pppppppp/8/8/8/5N2/PPPPPPPP/RNBQKB1R b KQkq -'],
  ['Nf6', 'g8f6', 'rnbqkb1r/pppppppp/5n2/8/8/5N2/PPPPPPPP/RNBQKB1R w KQkq -'],
  ['Ng1', 'f3g1', 'rnbqkb1r/pppppppp/5n2/8/8/8/PPPPPPPP/RNBQKBNR b KQkq -'],
  ['Ng8', 'f6g8', 'rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq -'],
];

/** Grades and move names as a real game has them: every grade, and the longest names there are. */
const BUSY_GRADES: ReviewGrade[] = ['book', 'best', 'excellent', 'mistake', 'good', 'great', 'blunder', 'best', 'miss', 'inaccuracy', 'brilliant'];
const BUSY_SANS = ['e4', 'Nbxd7+', 'Qxe3+', 'O-O-O', 'exd8=Q+', 'Raxd1', 'Nf3', 'Bxh7+', 'Kb1', 'R6a2'];

function busyReview(game: GameSummary, plies: number): GameReview {
  const base = longReview(game);
  // the longest one ends with almost everything taken, for the fullest strips there are (Step 10bq)
  const bare = (ply: number) => (plies > 100 && ply >= plies - 4 ? { fen_after: '4k3/5p2/8/8/8/8/5P2/4K2R w - - 0 78' } : {});
  const moves: ReviewMove[] = Array.from({ length: plies }, (_, ply) => {
    const from = { ...base.moves[ply % base.moves.length], ...bare(ply) } as ReviewMove;
    const grade = BUSY_GRADES[(ply + Math.floor(ply / 11)) % BUSY_GRADES.length] as ReviewGrade;
    const weak = MISTAKE_GRADES.includes(grade);
    const drop = weak ? FIXTURE_DROP[grade] : null;
    const san = BUSY_SANS[ply % BUSY_SANS.length] as string;
    const card = explanationFor(san, grade, grade === 'good' ? 3.4 : FIXTURE_DROP[grade], weak ? 'Nbxd7+' : null, grade === 'good' ? 'Nbxd7+' : null, ply % 2 === 0 ? 'mine' : 'theirs');
    return {
      ...from,
      ply,
      number: number(ply),
      color: ply % 2 === 0 ? 'white' : 'black',
      mine: ply % 2 === 0,
      san,
      grade,
      label: weak && grade !== 'miss' ? grade : null,
      better_san: weak ? 'Nbxd7+' : null,
      drop_points: drop,
      sentence: sentenceFor(grade, FIXTURE_DROP[grade], weak ? 'Nbxd7+' : null),
      clock_ms: Math.max(1_000, 1_800_000 - Math.floor(ply / 2) * 19_000),
      // the longest sentences a card has: 20 words in the main line, two sentences in the better move's
      explanation: weak
        ? {
            ...card,
            main: `A few moves after ${san}, 3 of your knights and bishops are still at home; after Nbxd7+ only a knight or bishop.`,
            fix: 'Nbxd7+. It opens the way for the bishop and the queen. Best play puts your pawns on d4, e4 and f4:',
            film: { better: false, steps: stepsOf(['Nbxd7+', 'Kxd7', 'Qxe3+', 'O-O-O', 'exd8=Q+', 'Rxd8', 'Qxe3+', 'Kxd7'], ['d2d4', 'd7d5', 'c2c4', 'e7e6', 'b1c3', 'g8f6', 'c1g5', 'f8e7']) },
          }
        : card,
      better: weak ? better(['Nbxd7+', 'Kxd7', 'Qxe3+', 'O-O-O', 'exd8=Q+', 'Rxd8'], ['d2d4', 'd7d5', 'c2c4', 'e7e6', 'b1c3', 'g8f6']) : null,
    };
  });
  const chance = (ply: number) => 50 + ((ply * 37) % 61) - 30;
  return {
    ...base,
    game: { ...game, plies },
    moves,
    graph: Array.from({ length: plies + 1 }, (_, ply) => ({ ply, white_chance: chance(ply), hover: `${ply} (White's view)`, score: scoreOf(chance(ply)) })),
    ...factsOf(game, moves),
  };
}

function longReview(game: GameSummary): GameReview {
  const left = { white: 600_000, black: 600_000 };
  const moves: ReviewMove[] = Array.from({ length: 120 }, (_, ply) => {
    const [san, uci, placement] = KNIGHT_DANCE[ply % 4] as [string, string, string];
    const before = ply === 0 ? START_FEN : (KNIGHT_DANCE[(ply - 1) % 4]?.[2] ?? START_FEN);
    const color = ply % 2 === 0 ? 'white' : 'black';
    const grade: ReviewGrade = ply === 30 ? 'inaccuracy' : ply === 50 ? 'mistake' : 'good';
    const mistake = MISTAKE_GRADES.includes(grade);
    const fen = (p: string, n: number) => `${p} ${n} ${Math.floor(n / 2) + 1}`;
    return {
      ply,
      number: number(ply),
      color,
      san,
      uci,
      fen_before: ply === 0 ? START_FEN : fen(before, ply),
      fen_after: fen(placement, ply + 1),
      mine: color === 'white',
      label: mistake ? grade : null,
      words: null,
      better_san: mistake ? 'd4' : null,
      drop_points: mistake ? FIXTURE_DROP[grade] : null,
      grade,
      sentence: sentenceFor(grade, FIXTURE_DROP[grade], mistake ? 'd4' : null),
      // a made-up clock of 10+5 with one long think
      clock_ms: (left[color] -= (ply === 50 ? 73 : 2 + (ply % 9)) * 1000 - 5000),
      gap: ply % 9,
      asks: false,
      taken: null,
      explanation: explanationFor(san, grade, FIXTURE_DROP[grade], mistake ? 'd4' : null, null, color === 'white' ? 'mine' : 'theirs'),
      better: mistake ? better(['d4', 'd5', 'c4'], ['d2d4', 'd7d5', 'c2c4']) : null,
    };
  });
  return {
    game,
    analysed: true,
    book_note: null,
    played_with: null,
    from: null,
    played_from: [],
    final_note: null,
    start_fen: START_FEN,
    moves,
    graph: Array.from({ length: 121 }, (_, ply) => ({ ply, white_chance: 50 + ((ply % 7) - 3), hover: `${ply} (White's view)`, score: scoreOf(50 + ((ply % 7) - 3)) })),
    counts: { inaccuracies: 1, mistakes: 1, blunders: 0 },
    accuracy: { white: 84.2, black: 79.9 },
    queue_ahead: null,
    starred: false,
    ...factsOf(game, moves),
  };
}

/** 1. e4 e5 2. Nf3 f6 3. Nxe5 fxe5 4. Qh5+ (Step 10bq): the knight that looks free, taken. You are Black. */
export const TAKE_GAME_ID = 96;
const TAKE_LINE: [string, string, string][] = [
  ['e4', 'e2e4', 'rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1'],
  ['e5', 'e7e5', 'rnbqkbnr/pppp1ppp/8/4p3/4P3/8/PPPP1PPP/RNBQKBNR w KQkq - 0 2'],
  ['Nf3', 'g1f3', 'rnbqkbnr/pppp1ppp/8/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R b KQkq - 1 2'],
  ['f6', 'f7f6', 'rnbqkbnr/pppp2pp/5p2/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R w KQkq - 0 3'],
  ['Nxe5', 'f3e5', 'rnbqkbnr/pppp2pp/5p2/4N3/4P3/8/PPPP1PPP/RNBQKB1R b KQkq - 0 3'],
  ['fxe5', 'f6e5', 'rnbqkbnr/pppp2pp/8/4p3/4P3/8/PPPP1PPP/RNBQKB1R w KQkq - 0 4'],
  ['Qh5+', 'd1h5', 'rnbqkbnr/pppp2pp/8/4p2Q/4P3/8/PPPP1PPP/RNB1KB1R b KQkq - 1 4'],
  ['g6', 'g7g6', 'rnbqkbnr/pppp3p/6p1/4p2Q/4P3/8/PPPP1PPP/RNB1KB1R w KQkq - 0 5'],
  ['Qxe5+', 'h5e5', 'rnbqkbnr/pppp3p/6p1/4Q3/4P3/8/PPPP1PPP/RNB1KB1R b KQkq - 0 5'],
  ['Qe7', 'd8e7', 'rnb1kbnr/ppppq2p/6p1/4Q3/4P3/8/PPPP1PPP/RNB1KB1R w KQkq - 1 6'],
  ['Qxh8', 'e5h8', 'rnb1kbnQ/ppppq2p/6p1/8/4P3/8/PPPP1PPP/RNB1KB1R b KQq - 0 6'],
];
const TAKE_DOES = [null, 'gives check.', 'attacks the queen on h5.', 'attacks your king and your rook on h8.', null, 'takes the rook on h8.'];
const takeSteps = () => TAKE_LINE.slice(5).map(([san, uci, fen], i) => ({ san, uci, fen, does: TAKE_DOES[i] ?? null }));
const takeTrap = (lead: string, text: string, after: string | null): Trap => ({ lead, text, fen: TAKE_LINE[4]?.[2] ?? '', number: 3, color: 'black', after, line_uci: TAKE_LINE.slice(5).map(([, uci]) => uci), steps: takeSteps(), key: 3 });

/** The answer to "Can you take the knight?" after 3. Nxe5, word for word the backend's (`s10bq_1_…`). */
export const TAKE_TRAP: Trap = takeTrap('Can you take the knight?', ' No: fxe5 wins it, but then you lose a pawn and a rook.', 'f3e5');

/** The fork that wins the rook, on the board: 5. Qxe5+ with an arrow to the king and one to the rook. */
export const FORK_PICTURE: BoardPicture = { fen: TAKE_LINE[8]?.[2] ?? '', uci: 'h5e5', arrows: [{ from: 'e5', to: 'e8' }, { from: 'e5', to: 'h8' }] };

/** Why fxe5 is weak, as Explore's card says it, with the rook gone on the board. */
const TAKES_IT: Sentence = {
  text: 'fxe5 takes the knight, but then Black loses a pawn and a rook.',
  show: { fen: TAKE_LINE[10]?.[2] ?? '', uci: 'e5h8', arrows: [] },
  better: false,
};

function takeReview(game: GameSummary): GameReview {
  const grades: ReviewGrade[] = ['book', 'book', 'book', 'mistake', 'best', 'blunder', 'best', 'good', 'best', 'good', 'best'];
  const queen = better(['Qe7', 'Nf3', 'd5', 'd3', 'dxe4', 'dxe4'], ['d8e7', 'e5f3', 'd7d5', 'd2d3', 'd5e4', 'd3e4']);
  const moves: ReviewMove[] = TAKE_LINE.map(([san, uci, after], ply) => {
    const grade = grades[ply] ?? 'good';
    const weak = MISTAKE_GRADES.includes(grade);
    const card = explanationFor(san, grade, FIXTURE_DROP[grade], weak ? (ply === 5 ? 'Qe7' : 'd6') : null, null, ply % 2 === 1 ? 'mine' : 'theirs');
    return {
      ply,
      number: number(ply),
      color: ply % 2 === 0 ? 'white' : 'black',
      san,
      uci,
      fen_before: ply === 0 ? START_FEN : (TAKE_LINE[ply - 1]?.[2] ?? START_FEN),
      fen_after: after,
      mine: ply % 2 === 1,
      label: weak && ply % 2 === 1 ? grade : null,
      words: null,
      better_san: weak ? (ply === 5 ? 'Qe7' : 'd6') : null,
      drop_points: weak ? FIXTURE_DROP[grade] : null,
      grade,
      sentence: sentenceFor(grade, FIXTURE_DROP[grade], weak ? (ply === 5 ? 'Qe7' : 'd6') : null),
      clock_ms: 1_800_000 - Math.floor(ply / 2) * 14_000,
      gap: null,
      explanation:
        ply === 5
          ? {
              ...card,
              main: 'fxe5 takes the knight, but then you lose a pawn and a rook.',
              main_show: { fen: TAKE_LINE[10]?.[2] ?? '', uci: 'e5h8', arrows: [] },
              film: { better: false, steps: takeSteps().slice(1) },
              fix: 'Qe7. Best play wins you a pawn:',
            }
          : ply === 8
            ? { ...card, main: 'Qxe5+ forks your king and your rook.', main_show: FORK_PICTURE }
            : card,
      better: ply === 5 ? queen : ply === 3 ? better(['d6', 'd4'], ['d7d6', 'd2d4']) : null,
      asks: ply === 4,
      taken: ply === 5 ? takeTrap('After fxe5', ', best play for both:', null) : null,
    };
  });
  const base = longReview(game);
  return {
    ...base,
    game: { ...game, plies: moves.length },
    moves,
    graph: Array.from({ length: moves.length + 1 }, (_, ply) => ({ ply, white_chance: ply < 4 ? 53 : ply < 6 ? 68 : 81, hover: `${String(ply)} (White's view)`, score: scoreOf(ply < 4 ? 53 : ply < 6 ? 68 : 81) })),
    ...factsOf(game, moves),
  };
}

/** The cards of the approved pictures of Step 10br: your king let off and a long mate (you are White), a slow loss (Black). */
export const CARDS_WHITE_ID = 94;
export const CARDS_BLACK_ID = 95;

/** The long game with those moves in their places: only their cards, their positions and the chart are real. */
function picturedReview(game: GameSummary): GameReview {
  const base = longReview(game);
  const moves = base.moves.map((m) => ({ ...m, mine: m.color === game.my_color }));
  const graph = [...base.graph];
  for (const { move, graph: points } of game.id === CARDS_BLACK_ID ? [SLOW_LOSS] : [KING_LET_OFF, LONG_MATE]) {
    moves[move.ply] = move;
    points.forEach((p) => (graph[p.ply] = p));
  }
  return { ...base, moves, graph, ...factsOf(game, moves) };
}

/** Made-up reasons for the sample reviews: one per weak grade, in the order the app lists them. */
const FIXTURE_REASONS: { reason: string; label: string; grade: ReviewGrade }[] = [
  { reason: 'hung_piece', label: 'Hung a piece', grade: 'blunder' },
  { reason: 'missed_win', label: 'Missed a win', grade: 'miss' },
  { reason: 'silly', label: 'Silly (an easy position)', grade: 'mistake' },
  { reason: 'other', label: 'Other', grade: 'inaccuracy' },
];

/** The reasons and the turning point of a sample review, from its moves. */
function factsOf(game: GameSummary, moves: ReviewMove[]): Pick<GameReview, 'why' | 'turning_point'> {
  const why =
    game.study || game.my_color === null
      ? null
      : FIXTURE_REASONS.map(({ reason, label, grade }) => ({ reason, label, count: moves.filter((m) => m.mine && m.grade === grade).length })).filter((r) => r.count > 0);
  const loser = game.result === '1-0' ? 'black' : game.result === '0-1' ? 'white' : null;
  const turned = moves.find((m) => m.color === loser && m.grade !== null && MISTAKE_GRADES.includes(m.grade));
  return {
    why,
    turning_point: turned ? { ply: turned.ply, number: turned.number, color: turned.color, san: turned.san, was_level: true } : null,
  };
}

/**
 * The review of `game`: ten moves, and when `analysed`, a graph and labels on the user's moves
 * (a mistake and an inaccuracy for White, a blunder and an inaccuracy for Black). Game
 * `TEN_GRADES_GAME_ID` instead carries every grade once. A game that is not analysed waits
 * behind `queueAhead` others.
 */
export function sampleReview(game: GameSummary, analysed: boolean, queueAhead: number | null = null): GameReview {
  if (game.id === LONG_GAME_ID && analysed) {
    return longReview(game);
  }
  if ((game.id === MIDDLE_GAME_ID || game.id === FULL_GAME_ID) && analysed) {
    return busyReview(game, game.id === MIDDLE_GAME_ID ? 54 : 156);
  }
  if (game.id === TAKE_GAME_ID && analysed) {
    return takeReview(game);
  }
  if ((game.id === CARDS_WHITE_ID || game.id === CARDS_BLACK_ID) && analysed) {
    return picturedReview(game);
  }
  // a study game carries every grade once, like the game of ten grades, so both sides have marks
  const ten = analysed && (game.id === TEN_GRADES_GAME_ID || game.study);
  const labelled: Record<number, string> =
    game.my_color === 'black' ? { 5: 'blunder', 9: 'inaccuracy' } : { 4: 'mistake', 8: 'inaccuracy' };
  const moves: ReviewMove[] = LINE.map(([san, uci, after], ply) => {
    const color = ply % 2 === 0 ? 'white' : 'black';
    const mine = color === game.my_color;
    const label = analysed && !ten && mine ? (labelled[ply] ?? null) : null;
    // made-up grades: a labelled move shows its label, every other move is Good
    const grade: ReviewGrade | null = !analysed ? null : ten ? (TEN_GRADES[ply] ?? 'good') : ((label as ReviewGrade | null) ?? 'good');
    const better = grade !== null && MISTAKE_GRADES.includes(grade) ? (BETTER[ply] ?? null) : null;
    const swing = grade === 'blunder' ? 'wins a piece' : 'wins about a pawn';
    return {
      ply,
      number: number(ply),
      color,
      san,
      uci,
      fen_before: ply === 0 ? START_FEN : (LINE[ply - 1]?.[2] ?? START_FEN),
      fen_after: after,
      mine,
      label: ten ? (mine && grade !== null && MISTAKE_GRADES.includes(grade) && grade !== 'miss' ? grade : null) : label,
      words: better && grade ? (label ? (WORDS[label] ?? null) : WORDS_FOR(grade, better.san, swing)) : null,
      better_san: label ? (label === 'blunder' ? 'Nc3' : 'd4') : null,
      drop_points: label ? (label === 'blunder' ? 34.2 : label === 'mistake' ? 21.5 : 11.3) : null,
      grade,
      sentence: grade
        ? sentenceFor(grade, FIXTURE_DROP[grade], (label ? BETTER[label === 'blunder' ? 5 : 4] : better)?.san ?? null)
        : null,
      clock_ms: null,
      gap: null,
      asks: false,
      taken: null,
      explanation: grade
        ? explanationFor(san, grade, FIXTURE_DROP[grade], (label ? BETTER[label === 'blunder' ? 5 : 4] : better)?.san ?? null, null, whoseOf(game, color))
        : null,
      better: label ? (BETTER[label === 'blunder' ? 5 : 4] ?? null) : better,
    };
  });
  const graph: EvalPoint[] = analysed
    ? CHANCES.map((white_chance, ply) => ({
        ply,
        white_chance,
        hover: `${((white_chance - 50) / 25).toFixed(2)} (White's view)`,
        score: scoreOf(white_chance),
      }))
    : [];
  const count = (label: string) => moves.filter((m) => m.label === label).length;
  return {
    game,
    analysed,
    book_note: null,
    played_with: null,
    from: null,
    played_from: [],
    final_note: null,
    start_fen: START_FEN,
    moves,
    graph,
    counts: {
      inaccuracies: count('inaccuracy'),
      mistakes: count('mistake'),
      blunders: count('blunder'),
    },
    accuracy: analysed ? { white: 82.4, black: 77.1 } : { white: null, black: null },
    queue_ahead: analysed ? null : queueAhead,
    starred: false,
    ...(analysed ? factsOf(game, moves) : { why: null, turning_point: null }),
  };
}

/** A puzzle's position, its best move and the moves a board may accept (made up, not computed). */
export interface PuzzleFixture {
  id: number;
  game_id: number;
  /** Who he played in that game (Step 10bf); `loosepawn_rk` when left out. */
  opponent?: string;
  ply: number;
  fen: string;
  best_uci: string;
  best_san: string;
  line_san: string[];
  legal: LegalMove[];
  /** Where the position comes from (Step 10m). */
  story: string;
  /** `mistake` unless said (Step 10n); `punish` is a Punish it puzzle (Step 10ap). */
  kind?: 'mistake' | 'missed_win' | 'punish';
  /** The picture shown, `as_played` unless said (Step 10ap), and who has to move. */
  look?: 'as_played' | 'colour_swap' | 'mirror';
  side?: 'White' | 'Black';
  /** The opponent's move that led here, and what "Show the goal" says (Step 10aw). */
  last_move?: string;
  goal?: string;
  /** The theme keys of its ply, `phase` and `family` (Step 10o); none when left out. */
  themes?: string[];
  /** The weakness groups its move falls in (Step 10s), for the hub's group filter. */
  groups?: string[];
  phase?: 'opening' | 'middlegame' | 'endgame';
  family?: string;
  /** A puzzle of two moves: the app's reply and what he faces next (made up, not computed). */
  then?: { reply_uci: string; reply_san: string; fen: string; second_uci: string; second_san: string; legal: LegalMove[] };
}

export const PUZZLES: PuzzleFixture[] = [
  {
    id: 1,
    story: 'From your game vs bob, 14 Nov 2023, move 3: you played Bb5 (Blunder).',
    themes: ['fork'],
    phase: 'opening',
    groups: ['reason:missed_win', 'theme:fork', 'phase:opening'],
    family: 'Ruy Lopez',
    game_id: 3,
    ply: 4,
    fen: 'r1bqkbnr/pppp1ppp/2n5/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R w KQkq - 2 3',
    last_move: 'b8c6',
    goal: 'Get a clear advantage',
    best_uci: 'd2d4',
    best_san: 'd4',
    line_san: ['d4', 'exd4', 'Nxd4'],
    legal: [
      { uci: 'd2d4', san: 'd4' },
      { uci: 'f1b5', san: 'Bb5' },
      { uci: 'f1c4', san: 'Bc4' },
      { uci: 'b1c3', san: 'Nc3' },
      { uci: 'd2d3', san: 'd3' },
    ],
  },
  {
    id: 2,
    story: 'From your game vs bob, 14 Nov 2023, move 4: you played Bxc6 (Mistake).',
    // a quiet best move: no theme
    themes: [],
    phase: 'opening',
    groups: ['reason:ignored_threat', 'phase:opening'],
    family: 'Ruy Lopez',
    game_id: 3,
    ply: 6,
    fen: 'r1bqkbnr/1ppp1ppp/p1n5/1B2p3/4P3/5N2/PPPP1PPP/RNBQK2R w KQkq - 0 4',
    last_move: 'a7a6',
    goal: 'Hold the balance',
    best_uci: 'b5c6',
    best_san: 'Bxc6',
    line_san: ['Bxc6', 'dxc6', 'Nxe5'],
    legal: [
      { uci: 'b5c6', san: 'Bxc6' },
      { uci: 'b5a4', san: 'Ba4' },
      { uci: 'd2d4', san: 'd4' },
      { uci: 'e1g1', san: 'O-O' },
      { uci: 'd2d3', san: 'd3' },
    ],
  },
  {
    id: 3,
    story: 'From your game vs bob, 14 Nov 2023, move 5: you played d3 (Miss).',
    kind: 'missed_win',
    themes: ['hanging_piece'],
    phase: 'middlegame',
    groups: ['reason:hung_piece', 'theme:hanging_piece', 'phase:middlegame'],
    family: 'Italian Game',
    game_id: 5,
    ply: 8,
    fen: 'r1bqkb1r/1ppp1ppp/p1n2n2/4p3/B3P3/5N2/PPPP1PPP/RNBQK2R w KQkq - 2 5',
    last_move: 'g8f6',
    goal: 'Win decisively',
    best_uci: 'e1g1',
    best_san: 'O-O',
    line_san: ['O-O', 'Be7', 'Re1'],
    legal: [
      { uci: 'e1g1', san: 'O-O' },
      { uci: 'a4c6', san: 'Bxc6' },
      { uci: 'd2d3', san: 'd3' },
      { uci: 'b1c3', san: 'Nc3' },
      { uci: 'd2d4', san: 'd4' },
    ],
  },
];

/** A puzzle of two moves, 1. Qf7 Kb8 2. Qb7#: it exists only with `puzzles: 'two_move'` (Step 10m). */
export const TWO_MOVE_PUZZLE: PuzzleFixture = {
  id: 4,
  game_id: 6,
  ply: 40,
  story: 'From your game vs Quietmove_rk, 14 Nov 2023, move 21: you played Qh5 (Miss).',
  themes: ['mate_in_2'],
  phase: 'endgame',
  groups: ['reason:missed_mate', 'theme:mate_in_2', 'phase:endgame'],
  family: "Queen's Pawn Game",
  fen: 'k7/8/2K5/8/8/8/8/5Q2 w - - 0 21',
    last_move: 'b8a8',
    goal: 'Mate in 2',
  best_uci: 'f1f7',
  best_san: 'Qf7',
  line_san: ['Qf7', 'Kb8', 'Qb7#'],
  legal: [
    { uci: 'f1f7', san: 'Qf7' },
    { uci: 'f1f8', san: 'Qf8+' },
    { uci: 'f1a1', san: 'Qa1+' },
    { uci: 'f1e1', san: 'Qe1' },
  ],
  then: {
    reply_uci: 'a8b8',
    reply_san: 'Kb8',
    fen: '1k6/5Q2/2K5/8/8/8/8/8 w - - 2 22',
    second_uci: 'f7b7',
    second_san: 'Qb7#',
    legal: [
      { uci: 'f7b7', san: 'Qb7#' },
      { uci: 'f7e7', san: 'Qe7' },
      { uci: 'f7f8', san: 'Qf8+' },
    ],
  },
};

/**
 * The puzzles of `puzzles: 'variants'` (Step 10ap): puzzle 1 shown with the colours swapped (Black to
 * move) and a Punish it puzzle from the opponent's side. Made up, not computed.
 */
export const VARIANT_PUZZLES: PuzzleFixture[] = [
  {
    id: 1,
    story: 'From your game vs bob, 14 Nov 2023, move 3.',
    look: 'colour_swap',
    side: 'Black',
    themes: ['fork'],
    phase: 'opening',
    groups: ['reason:missed_win', 'theme:fork', 'phase:opening'],
    family: 'Ruy Lopez',
    game_id: 3,
    ply: 4,
    fen: 'rnbqkb1r/pppp1ppp/5n2/4p3/4P3/2N5/PPPP1PPP/R1BQKBNR b KQkq - 2 3',
    last_move: 'b1c3',
    goal: 'Get a clear advantage',
    best_uci: 'd7d5',
    best_san: 'd5',
    line_san: ['d5', 'exd5', 'Nxd5'],
    legal: [
      { uci: 'd7d5', san: 'd5' },
      { uci: 'f8b4', san: 'Bb4' },
      { uci: 'f8c5', san: 'Bc5' },
      { uci: 'b8c6', san: 'Nc6' },
      { uci: 'd7d6', san: 'd6' },
    ],
  },
  {
    id: 5,
    story: 'After 3. Bb5 in your game vs bob, Black to move: find what your opponent missed.',
    kind: 'punish',
    side: 'Black',
    themes: [],
    phase: 'opening',
    groups: ['reason:ignored_threat', 'phase:opening'],
    family: 'Ruy Lopez',
    game_id: 3,
    ply: 5,
    fen: 'r1bqkbnr/pppp1ppp/2n5/1B2p3/4P3/5N2/PPPP1PPP/RNBQK2R b KQkq - 3 3',
    last_move: 'f1b5',
    goal: 'Hold the balance',
    best_uci: 'g8f6',
    best_san: 'Nf6',
    line_san: ['Nf6', 'O-O', 'Nxe4'],
    legal: [
      { uci: 'g8f6', san: 'Nf6' },
      { uci: 'a7a6', san: 'a6' },
      { uci: 'd7d6', san: 'd6' },
      { uci: 'f8c5', san: 'Bc5' },
      { uci: 'g8e7', san: 'Ne7' },
    ],
  },
];

/** The list line of a fixture puzzle that is due on `due`. */
export function puzzleSummary(
  p: PuzzleFixture,
  due: string,
  tried: boolean,
  solved: boolean,
  tries: { day: string; at: number | null; solved: boolean }[] = [],
): PuzzleSummary {
  const last = tries[tries.length - 1];
  return {
    id: p.id,
    game_id: p.game_id,
    ply: p.ply,
    side: p.side ?? 'White',
    due,
    due_today: due <= FAKE_TODAY,
    tried,
    solved,
    kind: p.kind ?? 'mistake',
    themes: p.themes ?? [],
    phase: p.phase ?? '',
    family: p.family ?? '',
    groups: p.groups ?? [],
    fen: p.fen,
    last_move: p.last_move ?? null,
    ever_solved: solved,
    state: last === undefined ? 'new' : last.solved ? 'solved' : 'wrong',
    last_day: last?.day ?? null,
    last_at: last?.at ?? null,
    tries: tries.length,
    opponent: p.opponent ?? 'loosepawn_rk',
    // the sample games are a day apart, the newest is game 12
    played_at: 1_700_000_000 - (12 - p.game_id) * 86_400,
  };
}

/** `count` puzzles made from the sample ones, each from a game of its own, for a long list (Step 10bj). */
export function manyPuzzles(count: number): PuzzleFixture[] {
  return Array.from({ length: count }, (_, i) => ({ ...(PUZZLES[i % PUZZLES.length] as PuzzleFixture), id: i + 1, game_id: i + 1 }));
}

/** The kinds of mistake of the sample puzzles, each with how many are solved (the hub's "Train one mistake"). */
export function puzzleReasons(rows: PuzzleSummary[]): MistakeKind[] {
  const keys = [...new Set(rows.flatMap((r) => r.groups).filter((g) => g.startsWith('reason:')))];
  return keys
    .map((key) => {
      const mine = rows.filter((r) => r.groups.includes(key));
      return { key, label: GROUP_LABELS[key] ?? key, total: mine.length, solved: mine.filter((r) => r.ever_solved).length };
    })
    .sort((a, b) => b.total - b.solved - (a.total - a.solved) || a.key.localeCompare(b.key));
}

/** The words the app shows for each theme key (coach-core themes.rs). */
export const THEME_LABELS: Record<string, string> = {
  mate_in_1: 'Mate in 1',
  mate_in_2: 'Mate in 2',
  mate_in_3: 'Mate in 3',
  mate_in_4_plus: 'Mate in 4 or more',
  back_rank_mate: 'Back-rank mate',
  fork: 'Fork',
  pin: 'Pin',
  hanging_piece: 'Hanging piece',
};

/** The words the app shows for the weakness groups the fixtures use (coach-core progress.rs). */
export const GROUP_LABELS: Record<string, string> = {
  'reason:missed_win': 'Missed a win',
  'reason:missed_mate': 'Missed a mate',
  'reason:hung_piece': 'Hung a piece',
  'reason:ignored_threat': 'Ignored a threat',
  'reason:silly': 'Silly move',
  'theme:fork': 'Missed fork',
  'theme:hanging_piece': 'Missed hanging piece',
  'theme:mate_in_2': 'Missed mate in 2',
  'phase:opening': 'Opening',
  'phase:middlegame': 'Middlegame',
  'phase:endgame': 'Endgame',
};

/** The chips of the hub: only what at least one puzzle has, counted over all of them. */
export function puzzleChips(rows: PuzzleSummary[]): PuzzleFilters {
  const count = (test: (r: PuzzleSummary) => boolean) => rows.filter(test).length;
  const themes = Object.entries(THEME_LABELS)
    .map(([key, label]) => ({ key, label, count: count((r) => r.themes.includes(key)) }))
    .filter((c) => c.count > 0);
  const names = [...new Set(rows.map((r) => r.family).filter((f) => f !== ''))];
  const families = names
    .map((name) => ({ key: name, label: name, count: count((r) => r.family === name) }))
    .sort((a, b) => b.count - a.count || a.key.localeCompare(b.key));
  const phases = (['opening', 'middlegame', 'endgame'] as const)
    .map((key) => ({ key, label: key[0]?.toUpperCase() + key.slice(1), count: count((r) => r.phase === key) }))
    .filter((c) => c.count > 0);
  const groupKeys = [...new Set(rows.flatMap((r) => r.groups))];
  const groups = groupKeys
    .map((key) => ({ key, label: GROUP_LABELS[key] ?? key, count: count((r) => r.groups.includes(key)) }))
    .sort((a, b) => b.count - a.count || a.key.localeCompare(b.key));
  return { themes, families, phases, groups };
}

export const OPENINGS: OpeningRow[] = [
  { eco: 'C65', name: 'Ruy Lopez: Berlin Defence', games: 5, wins: 3, draws: 1, losses: 1, score: 0.7, avg_loss: 3.1 },
  { eco: 'B01', name: 'Scandinavian Defence', games: 4, wins: 1, draws: 0, losses: 3, score: 0.25, avg_loss: 11.8 },
  { eco: 'D00', name: "Queen's Pawn Game", games: 2, wins: 1, draws: 1, losses: 0, score: 0.75, avg_loss: null },
];

const E4: LineMoveView = {
  san: 'e4',
  uci: 'e2e4',
  fen: 'rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1',
  says: 'opens the way for the bishop and the queen and takes space in the centre.',
};
const D5: LineMoveView = { san: 'd5', uci: 'd7d5', fen: 'rnbqkbnr/ppp1pppp/8/3p4/4P3/8/PPPP1PPP/RNBQKBNR w KQkq - 0 2', says: 'opens the way for the bishop and takes space in the centre.' };
const E5: LineMoveView = { san: 'e5', uci: 'e7e5', fen: 'rnbqkbnr/pppp1ppp/8/4p3/4P3/8/PPPP1PPP/RNBQKBNR w KQkq - 0 2', says: 'opens the way for the bishop and the queen and takes space in the centre.' };
const NF3: LineMoveView = { san: 'Nf3', uci: 'g1f3', fen: 'rnbqkbnr/pppp1ppp/8/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R b KQkq - 1 2', says: 'brings the knight out.' };
const NC6: LineMoveView = { san: 'Nc6', uci: 'b8c6', fen: 'r1bqkbnr/pppp1ppp/2n5/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R w KQkq - 2 3', says: 'brings the knight out.' };
const BC4: LineMoveView = { san: 'Bc4', uci: 'f1c4', fen: 'r1bqkbnr/pppp1ppp/2n5/4p3/2B1P3/5N2/PPPP1PPP/RNBQK2R b KQkq - 3 3', says: 'brings the bishop out.' };
const BC5: LineMoveView = { san: 'Bc5', uci: 'f8c5', fen: 'r1bqk1nr/pppp1ppp/2n5/2b1p3/2B1P3/5N2/PPPP1PPP/RNBQK2R w KQkq - 4 4', says: 'brings the bishop out.' };
const C3: LineMoveView = { san: 'c3', uci: 'c2c3', fen: 'r1bqk1nr/pppp1ppp/2n5/2b1p3/2B1P3/2P2N2/PP1P1PPP/RNBQK2R b KQkq - 0 4', says: 'takes b4 and d4 away from Black\u2019s pieces.' };

/** The Openings screen's two lists: the Scandinavian as Black with its variations, the Italian Game as White (Step 10p), and every opening of the book. */
export const FAMILIES: OpeningFamilies = {
  all: BOOK_OPENINGS,
  counted: BOOK_COUNTED,
  white: [
    {
      family: 'Italian Game',
      games: 4,
      wins: 2,
      draws: 1,
      losses: 1,
      score: 0.62,
      avg_loss: 3.1,
      variations: [{ eco: 'C50', name: 'Italian Game', games: 4, wins: 2, draws: 1, losses: 1, score: 0.62, avg_loss: 3.1 }],
      line: [E4, E5, NF3, NC6, BC4],
      work_on: false,
    },
  ],
  black: [
    {
      family: 'Scandinavian Defense',
      games: 6,
      wins: 2,
      draws: 1,
      losses: 3,
      score: 0.42,
      avg_loss: 11.8,
      variations: [
        { eco: 'B01', name: 'Scandinavian Defense', games: 4, wins: 1, draws: 0, losses: 3, score: 0.25, avg_loss: 11.8 },
        { eco: 'B01', name: 'Scandinavian Defense: Main Line', games: 2, wins: 1, draws: 1, losses: 0, score: 0.75, avg_loss: null },
      ],
      line: [E4, D5],
      work_on: true,
    },
    {
      family: "Queen's Pawn Game",
      games: 2,
      wins: 1,
      draws: 1,
      losses: 0,
      score: 0.75,
      avg_loss: null,
      variations: [{ eco: 'D00', name: "Queen's Pawn Game", games: 2, wins: 1, draws: 1, losses: 0, score: 0.75, avg_loss: null }],
      line: [{ san: 'd4', uci: 'd2d4', fen: 'rnbqkbnr/pppppppp/8/8/3P4/8/PPP1PPPP/RNBQKBNR b KQkq - 0 1', says: 'opens the way for the bishop and takes space in the centre.' }],
      work_on: false,
    },
  ],
};

/** The pages of the sample openings, keyed `side|family` (Step 10ax). The games named are the sample games. */
export const PAGES: Record<string, OpeningPage> = {
  'white|Italian Game': {
    family: 'Italian Game',
    side: 'white',
    line: [E4, E5, NF3, NC6, BC4],
    games: 4,
    wins: 2,
    draws: 1,
    losses: 1,
    score: 0.62,
    avg_loss: 3.1,
    word: 'level', cp: 20, their_slip: false,
    best: { game_id: 3, opponent: 'finch_22', played_at: '2026-02-08', result: 'won', accuracy: 91 },
    worst: { game_id: 5, opponent: 'heron_81', played_at: '2026-01-20', result: 'lost', accuracy: 44 },
    variations: [
      {
        name: 'Giuoco Piano',
        line: [E4, E5, NF3, NC6, BC4, BC5],
        games: 3,
        wins: 2,
        draws: 0,
        losses: 1,
        score: 0.67,
        word: 'level', cp: 20, their_slip: false,
        best: { game_id: 3, opponent: 'finch_22', played_at: '2026-02-08', result: 'won', accuracy: 91 },
        worst: { game_id: 5, opponent: 'heron_81', played_at: '2026-01-20', result: 'lost', accuracy: 44 },
      },
      { name: 'Two Knights Defense', line: [E4, E5, NF3, NC6, BC4], games: 1, wins: 0, draws: 1, losses: 0, score: 0.5, word: 'good', cp: 90, their_slip: false, best: null, worst: null },
    ],
    never: [
      { name: 'Evans Gambit', line: [E4, E5, NF3, NC6, BC4, BC5, { san: 'b4', uci: 'b2b4', fen: 'r1bqk1nr/pppp1ppp/2n5/2b1p3/1PB1P3/5N2/P1PP1PPP/RNBQK2R b KQkq b3 0 4', says: 'takes space in the centre.' }], games: 0, wins: 0, draws: 0, losses: 0, score: null, word: 'good', cp: 140, their_slip: true, best: null, worst: null },
      { name: 'Giuoco Pianissimo', line: [E4, E5, NF3, NC6, BC4, BC5, C3], games: 0, wins: 0, draws: 0, losses: 0, score: null, word: 'bad', cp: -120, their_slip: false, best: null, worst: null },
    ],
    chooser: 'white',
    one_in: 18,
    at_level: true,
    reply: null,
    answers: {
      who: 'under1000',
      games: 3400,
      rows: [
        { san: 'Nf6', of_100: 30, reply: 'Ng5' },
        { san: 'Bc5', of_100: 26, reply: 'c3' },
        { san: 'd6', of_100: 13, reply: 'c3' },
      ],
    },
    idea: { text: 'The bishop looks at f7, Black’s weakest pawn, and White is ready to castle.', url: 'https://en.wikibooks.org/wiki/Chess_Opening_Theory/1._e4/1...e5/2._Nf3/2...Nc6/3._Bc4' },
  },
  'black|Scandinavian Defense': {
    family: 'Scandinavian Defense',
    side: 'black',
    line: [E4, D5],
    games: 6,
    wins: 2,
    draws: 1,
    losses: 3,
    score: 0.42,
    avg_loss: 11.8,
    word: 'level', cp: 20, their_slip: false,
    best: { game_id: 4, opponent: 'swift_04', played_at: '2026-02-01', result: 'won', accuracy: 88 },
    worst: { game_id: 6, opponent: 'wren_15', played_at: '2026-01-11', result: 'lost', accuracy: 31 },
    variations: [{ name: 'Main Line', line: [E4, D5], games: 2, wins: 1, draws: 1, losses: 0, score: 0.75, word: 'level', cp: 20, their_slip: false, best: { game_id: 4, opponent: 'swift_04', played_at: '2026-02-01', result: 'won', accuracy: 88 }, worst: { game_id: 7, opponent: 'plover_61', played_at: '2026-01-30', result: 'drawn', accuracy: 60 } }],
    never: [{ name: 'Icelandic Gambit', line: [E4, D5], games: 0, wins: 0, draws: 0, losses: 0, score: null, word: 'bad', cp: -150, their_slip: false, best: null, worst: null }],
    chooser: 'black',
    one_in: 16,
    at_level: true,
    reply: null,
    answers: { who: 'under1000', games: 3900, rows: [{ san: 'exd5', of_100: 63, reply: 'Qxd5' }, { san: 'e5', of_100: 12, reply: 'c5' }] },
    idea: { text: 'Black breaks up White’s centre at once, even if it costs some time.', url: 'https://en.wikibooks.org/wiki/Chess_Opening_Theory/1._e4/1...d5' },
  },
};

/** What the book search finds in the sample app (Step 10ax): two he played and two he never did. */
export const HITS: OpeningHit[] = [
  { family: 'Italian Game', variation: null, games: 4, score: 0.62, avg_loss: 3.1 },
  { family: 'Scandinavian Defense', variation: null, games: 6, score: 0.42, avg_loss: 11.8 },
  { family: 'Scotch Game', variation: null, games: 0, score: null, avg_loss: null },
  { family: 'Italian Game', variation: 'Giuoco Piano', games: 3, score: 0.67, avg_loss: null },
  { family: 'Scotch Game', variation: 'Lolli Variation', games: 0, score: null, avg_loss: null },
];

/** The one drill line of the sample app: the Scandinavian as Black, slipping with 3...Qa5 (Step 10q). */
export const DRILL_ID = 'black:e2e4 d7d5 e4d5 d8d5 b1c3 d5a5';

function treeNode(
  ply: number,
  san: string,
  uci: string,
  fen: string,
  games: number,
  of: number,
  record: [number, number, number],
  path: string,
  book: boolean,
  children: TreeNodeView[] = [],
  words = 'opening scandinavian defense black',
): TreeNodeView {
  const finished = record[0] + record[1] + record[2];
  return {
    uci,
    san,
    ply,
    mover: ply % 2 === 0 ? 'white' : 'black',
    games,
    of,
    wins: record[0],
    draws: record[1],
    losses: record[2],
    score: finished > 0 ? (record[0] + record[1] / 2) / finished : null,
    book,
    fen,
    says: ply === 0 ? 'opens the way for the bishop and the queen and takes space in the centre.' : `moves the piece to ${uci.slice(2, 4)}.`,
    search: `${words} starts with ${path}`,
    slip: null,
    children,
  };
}

/** The Scandinavian Defense as Black, six games (Step 10p). */
const SCANDINAVIAN_TREE: OpeningTree = {
  family: 'Scandinavian Defense',
  side: 'black',
  games: 6,
  wins: 2,
  draws: 1,
  losses: 3,
  score: 0.42,
  search: 'opening scandinavian defense black',
  children: [
    treeNode(0, 'e4', 'e2e4', 'rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1', 6, 6, [2, 1, 3], 'e4', true, [
      treeNode(1, 'd5', 'd7d5', 'rnbqkbnr/ppp1pppp/8/3p4/4P3/8/PPPP1PPP/RNBQKBNR w KQkq - 0 2', 6, 6, [2, 1, 3], 'e4 d5', true, [
        treeNode(2, 'exd5', 'e4d5', 'rnbqkbnr/ppp1pppp/8/3P4/8/8/PPPP1PPP/RNBQKBNR b KQkq - 0 2', 4, 6, [1, 1, 2], 'e4 d5 exd5', false, [
          treeNode(3, 'Qxd5', 'd8d5', 'rnb1kbnr/ppp1pppp/8/3q4/8/8/PPPP1PPP/RNBQKBNR w KQkq - 0 3', 4, 4, [1, 1, 2], 'e4 d5 exd5 Qxd5', true, [
            treeNode(4, 'Nc3', 'b1c3', 'rnb1kbnr/ppp1pppp/8/3q4/8/2N5/PPPP1PPP/R1BQKBNR b KQkq - 1 3', 3, 4, [1, 0, 2], 'e4 d5 exd5 Qxd5 Nc3', true, [
              {
                ...treeNode(5, 'Qa5', 'd5a5', 'rnb1kbnr/ppp1pppp/8/q7/8/2N5/PPPP1PPP/R1BQKBNR w KQkq - 2 4', 2, 3, [0, 0, 2], 'e4 d5 exd5 Qxd5 Nc3 Qa5', false),
                slip: { games: 2, of: 3, drill: DRILL_ID },
              },
              treeNode(5, 'Qd6', 'd5d6', 'rnb1kbnr/ppp1pppp/3q4/8/8/2N5/PPPP1PPP/R1BQKBNR w KQkq - 2 4', 1, 3, [1, 0, 0], 'e4 d5 exd5 Qxd5 Nc3 Qd6', true),
            ]),
            treeNode(4, 'Nf3', 'g1f3', 'rnb1kbnr/ppp1pppp/8/3q4/8/5N2/PPPP1PPP/RNBQKB1R b KQkq - 1 3', 1, 4, [0, 1, 0], 'e4 d5 exd5 Qxd5 Nf3', false),
          ]),
        ]),
        treeNode(2, 'Nc3', 'b1c3', 'rnbqkbnr/ppp1pppp/8/3p4/4P3/2N5/PPPP1PPP/R1BQKBNR b KQkq - 1 2', 2, 6, [1, 0, 1], 'e4 d5 Nc3', false),
      ]),
    ]),
  ],
};

/** The Italian Game as White, four games: the sample games are Italian Games, so its links find them. */
const ITALIAN_WORDS = 'opening italian game white';
const ITALIAN_TREE: OpeningTree = {
  family: 'Italian Game',
  side: 'white',
  games: 4,
  wins: 2,
  draws: 1,
  losses: 1,
  score: 0.62,
  search: ITALIAN_WORDS,
  children: [
    treeNode(0, 'e4', 'e2e4', 'rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1', 4, 4, [2, 1, 1], 'e4', true, [
      treeNode(1, 'e5', 'e7e5', 'rnbqkbnr/pppp1ppp/8/4p3/4P3/8/PPPP1PPP/RNBQKBNR w KQkq - 0 2', 4, 4, [2, 1, 1], 'e4 e5', true, [
        treeNode(2, 'Nf3', 'g1f3', 'rnbqkbnr/pppp1ppp/8/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R b KQkq - 1 2', 4, 4, [2, 1, 1], 'e4 e5 Nf3', true, [
          treeNode(3, 'Nc6', 'b8c6', 'r1bqkbnr/pppp1ppp/2n5/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R w KQkq - 2 3', 4, 4, [2, 1, 1], 'e4 e5 Nf3 Nc6', true, [
            treeNode(4, 'Bc4', 'f1c4', 'r1bqkbnr/pppp1ppp/2n5/4p3/2B1P3/5N2/PPPP1PPP/RNBQK2R b KQkq - 3 3', 3, 4, [2, 1, 0], 'e4 e5 Nf3 Nc6 Bc4', true, [], ITALIAN_WORDS),
            treeNode(4, 'd4', 'd2d4', 'r1bqkbnr/pppp1ppp/2n5/4p3/3PP3/5N2/PPP2PPP/RNBQKB1R b KQkq - 0 3', 1, 4, [0, 0, 1], 'e4 e5 Nf3 Nc6 d4', true, [], ITALIAN_WORDS),
          ], ITALIAN_WORDS),
        ], ITALIAN_WORDS),
      ], ITALIAN_WORDS),
    ], ITALIAN_WORDS),
  ],
};

/** The trees of the sample app, keyed `side|family` (Step 10p). */
export const TREES: Record<string, OpeningTree> = {
  'black|Scandinavian Defense': SCANDINAVIAN_TREE,
  'white|Italian Game': ITALIAN_TREE,
};

export function sampleDashboard(): Dashboard {
  return {
    games_total: 12,
    games_analysed: 4,
    mistakes_per_game: [
      { game_id: 9, played_at: 1_699_000_000, mistakes: 4 },
      { game_id: 10, played_at: 1_699_500_000, mistakes: 3 },
      { game_id: 11, played_at: 1_699_900_000, mistakes: 3 },
      { game_id: 12, played_at: 1_700_000_000, mistakes: 1 },
    ],
    puzzle_accuracy: 66.7,
    puzzles_tried: 12,
    reviews_due: 2,
    weakest_opening: OPENINGS[1] ?? null,
  };
}

// ---- the move map (Step 10d) ----

const mv = (uci: string, san: string): LegalMove => ({ uci, san });
const FILES = 'abcdefgh';
const pawnMoves = (rank: number, forward: number, two: boolean): LegalMove[] =>
  [...FILES].flatMap((f) => {
    const one = mv(`${f}${rank}${f}${rank + forward}`, `${f}${rank + forward}`);
    return two ? [one, mv(`${f}${rank}${f}${rank + 2 * forward}`, `${f}${rank + 2 * forward}`)] : [one];
  });

/**
 * Legal moves for the first three positions of the sample line, written by hand for the fake client
 * (the real list comes from the backend; no chess rules live in TypeScript). Keyed by the first
 * four FEN fields.
 */
export const REVIEW_LEGAL: Record<string, LegalMove[]> = {
  // Step 10bq: the knight on e5 looks free
  'rnbqkbnr/pppp2pp/5p2/4N3/4P3/8/PPPP1PPP/RNBQKB1R b KQkq -': [mv('d8e7', 'Qe7'), mv('f6e5', 'fxe5')],
  // Step 10ba: a pawn one step from the last rank, for the promotion picker (a7 to a8: four pieces)
  '8/P6k/8/8/8/8/8/K7 w - -': [
    mv('a7a8q', 'a8=Q+'),
    mv('a7a8r', 'a8=R+'),
    mv('a7a8b', 'a8=B'),
    mv('a7a8n', 'a8=N'),
    mv('a1a2', 'Ka2'),
    mv('a1b1', 'Kb1'),
    mv('a1b2', 'Kb2'),
  ],
  // and a black pawn on b2 for the picker that opens upward
  '7k/8/8/8/8/7K/1p6/8 b - -': [
    mv('b2b1q', 'b1=Q'),
    mv('b2b1r', 'b1=R'),
    mv('b2b1b', 'b1=B'),
    mv('b2b1n', 'b1=N'),
    mv('h8g8', 'Kg8'),
    mv('h8h7', 'Kh7'),
  ],
  'rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq -': [
    ...pawnMoves(2, 1, true),
    mv('b1a3', 'Na3'),
    mv('b1c3', 'Nc3'),
    mv('g1f3', 'Nf3'),
    mv('g1h3', 'Nh3'),
  ],
  'rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq -': [
    ...pawnMoves(7, -1, true),
    mv('b8a6', 'Na6'),
    mv('b8c6', 'Nc6'),
    mv('g8f6', 'Nf6'),
    mv('g8h6', 'Nh6'),
  ],
  // after 1. f3 e5, White to move (a short list: the fake game needs g4)
  'rnbqkbnr/pppp1ppp/8/4p3/8/5P2/PPPPP1PP/RNBQKBNR w KQkq -': [mv('g2g4', 'g4'), mv('a2a3', 'a3'), mv('b1c3', 'Nc3'), mv('e1f2', 'Kf2')],
  'rnbqkbnr/pppp1ppp/8/4p3/4P3/8/PPPP1PPP/RNBQKBNR w KQkq -': [
    ...[...FILES]
      .filter((f) => f !== 'e')
      .flatMap((f) => [mv(`${f}2${f}3`, `${f}3`), mv(`${f}2${f}4`, `${f}4`)]),
    mv('b1a3', 'Na3'),
    mv('b1c3', 'Nc3'),
    mv('g1e2', 'Ne2'),
    mv('g1f3', 'Nf3'),
    mv('g1h3', 'Nh3'),
    mv('f1e2', 'Be2'),
    mv('f1d3', 'Bd3'),
    mv('f1c4', 'Bc4'),
    mv('f1b5', 'Bb5'),
    mv('f1a6', 'Ba6'),
    mv('d1e2', 'Qe2'),
    mv('d1f3', 'Qf3'),
    mv('d1g4', 'Qg4'),
    mv('d1h5', 'Qh5'),
    mv('e1e2', 'Ke2'),
  ],
  // 1. e4 e5 2. Nf3, Black to move, and 2... Nc6, White to move (short lists: a five-move line, Step 10ag)
  'rnbqkbnr/pppp1ppp/8/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R b KQkq -': [mv('b8c6', 'Nc6'), mv('g8f6', 'Nf6'), mv('d7d6', 'd6')],
  'r1bqkbnr/pppp1ppp/2n5/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R w KQkq -': [mv('f1b5', 'Bb5'), mv('f1c4', 'Bc4'), mv('d2d4', 'd4')],
};

/** The legal moves of a fixture position, or none for a position the fixtures do not list. */
export function reviewLegal(fen: string): LegalMove[] {
  return REVIEW_LEGAL[fen.split(' ').slice(0, 4).join(' ')] ?? [];
}

/**
 * What playing a move does in the fake (Step 10j), written by hand like `REVIEW_LEGAL`: the real
 * answer comes from the backend (shakmaty). Keyed by the first four FEN fields and the move.
 */
const EXPLORE_STEPS: Record<string, { san: string; fen: string }> = Object.fromEntries([
  ...LINE.map(([san, uci, after], ply): [string, { san: string; fen: string }] => [exploreKey(ply === 0 ? START_FEN : (LINE[ply - 1]?.[2] ?? START_FEN), uci), { san, fen: after }]),
  [exploreKey('r1bqkbnr/pppp1ppp/2n5/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R w KQkq - 2 3', 'd2d4'), { san: 'd4', fen: 'r1bqkbnr/pppp1ppp/2n5/4p3/3PP3/5N2/PPP2PPP/RNBQKB1R b KQkq - 0 3' }],
  [exploreKey('r1bqkbnr/pppp1ppp/2n5/4p3/3PP3/5N2/PPP2PPP/RNBQKB1R b KQkq - 0 3', 'e5d4'), { san: 'exd4', fen: 'r1bqkbnr/pppp1ppp/2n5/8/3pP3/5N2/PPP2PPP/RNBQKB1R w KQkq - 0 4' }],
  [exploreKey('r1bqkbnr/pppp1ppp/2n5/8/3pP3/5N2/PPP2PPP/RNBQKB1R w KQkq - 0 4', 'f3d4'), { san: 'Nxd4', fen: 'r1bqkbnr/pppp1ppp/2n5/8/3NP3/8/PPP2PPP/RNBQKB1R b KQkq - 0 4' }],
  // Step 10k: the fake game against the engine (1. f3 e5 2. g4 Qh4#, and 1. e4 e5 2. Nf3 Nc6)
  [exploreKey(START_FEN, 'f2f3'), { san: 'f3', fen: 'rnbqkbnr/pppppppp/8/8/8/5P2/PPPPP1PP/RNBQKBNR b KQkq - 0 1' }],
  [exploreKey('rnbqkbnr/pppppppp/8/8/8/5P2/PPPPP1PP/RNBQKBNR b KQkq - 0 1', 'e7e5'), { san: 'e5', fen: 'rnbqkbnr/pppp1ppp/8/4p3/8/5P2/PPPPP1PP/RNBQKBNR w KQkq - 0 2' }],
  [exploreKey('rnbqkbnr/pppp1ppp/8/4p3/8/5P2/PPPPP1PP/RNBQKBNR w KQkq - 0 2', 'g2g4'), { san: 'g4', fen: 'rnbqkbnr/pppp1ppp/8/4p3/6P1/5P2/PPPPP2P/RNBQKBNR b KQkq - 0 2' }],
  [exploreKey('rnbqkbnr/pppp1ppp/8/4p3/6P1/5P2/PPPPP2P/RNBQKBNR b KQkq - 0 2', 'd8h4'), { san: 'Qh4#', fen: 'rnb1kbnr/pppp1ppp/8/4p3/6Pq/5P2/PPPPP2P/RNBQKBNR w KQkq - 1 3' }],
  // Step 10bq: the knight that looks free, taken
  ...TAKE_LINE.map(([san, uci, after], ply): [string, { san: string; fen: string }] => [exploreKey(ply === 0 ? START_FEN : (TAKE_LINE[ply - 1]?.[2] ?? START_FEN), uci), { san, fen: after }]),
  // Step 10ba: the promotion position
  [exploreKey('8/P6k/8/8/8/8/8/K7 w - - 0 1', 'a7a8q'), { san: 'a8=Q+', fen: 'Q7/7k/8/8/8/8/8/K7 b - - 0 1' }],
  [exploreKey('8/P6k/8/8/8/8/8/K7 w - - 0 1', 'a7a8r'), { san: 'a8=R+', fen: 'R7/7k/8/8/8/8/8/K7 b - - 0 1' }],
  [exploreKey('8/P6k/8/8/8/8/8/K7 w - - 0 1', 'a7a8b'), { san: 'a8=B', fen: 'B7/7k/8/8/8/8/8/K7 b - - 0 1' }],
  [exploreKey('8/P6k/8/8/8/8/8/K7 w - - 0 1', 'a7a8n'), { san: 'a8=N', fen: 'N7/7k/8/8/8/8/8/K7 b - - 0 1' }],
  [exploreKey('7k/8/8/8/8/7K/1p6/8 b - - 0 1', 'b2b1q'), { san: 'b1=Q', fen: '7k/8/8/8/8/7K/8/1q6 w - - 0 2' }],
  [exploreKey('7k/8/8/8/8/7K/1p6/8 b - - 0 1', 'b2b1n'), { san: 'b1=N', fen: '7k/8/8/8/8/7K/8/1n6 w - - 0 2' }],
  [exploreKey(START_FEN, 'd2d4'), { san: 'd4', fen: 'rnbqkbnr/pppppppp/8/8/3P4/8/PPP1PPPP/RNBQKBNR b KQkq - 0 1' }],
  [exploreKey('rnbqkbnr/pppppppp/8/8/3P4/8/PPP1PPPP/RNBQKBNR b KQkq - 0 1', 'd7d5'), { san: 'd5', fen: 'rnbqkbnr/ppp1pppp/8/3p4/3P4/8/PPP1PPPP/RNBQKBNR w KQkq - 0 2' }],
  [exploreKey('rnbqkbnr/ppp1pppp/8/3p4/3P4/8/PPP1PPPP/RNBQKBNR w KQkq - 0 2', 'c2c4'), { san: 'c4', fen: 'rnbqkbnr/ppp1pppp/8/3p4/2PP4/8/PP2PPPP/RNBQKBNR b KQkq - 0 2' }],
]);

function exploreKey(fen: string, uci: string): string {
  return `${fen.split(' ').slice(0, 4).join(' ')}|${uci}`;
}

/** A move of the lines on the three pictured cards (Step 10br), so that Explore can walk them. */
function picturedStepOf(fen: string, uci: string): { san: string; fen: string } | null {
  const key = exploreKey(fen, uci);
  for (const { move } of [KING_LET_OFF, LONG_MATE, SLOW_LOSS]) {
    let at = move.explanation?.film?.better === true ? move.fen_before : move.fen_after;
    for (const step of [{ uci: move.uci, san: move.san, fen: move.fen_after, from: move.fen_before }, ...(move.explanation?.film?.steps ?? [])]) {
      if (exploreKey('from' in step ? step.from : at, step.uci) === key) {
        return step;
      }
      at = 'from' in step ? at : step.fen;
    }
  }
  return null;
}

/** The move and the position after it, or `null` for a move the fixtures do not know. */
export function exploreStepOf(fen: string, uci: string): { san: string; fen: string } | null {
  return EXPLORE_STEPS[exploreKey(fen, uci)] ?? picturedStepOf(fen, uci);
}

/** The grades the fake gives candidate moves, in the order of the move list (the first is the best). */
const MAP_GRADES: ReviewGrade[] = ['best', 'excellent', 'good', 'inaccuracy', 'mistake', 'blunder', 'great', 'miss'];
/** The sentence body the backend writes for a candidate (see `sentence_body` in coach-core). */
function mapWords(grade: ReviewGrade, drop: number): string {
  if (BEST_KIND.includes(grade) || drop < 0.05) {
    return 'It keeps 52%.';
  }
  const lost = grade === 'blunder' ? ' It loses about a knight.' : '';
  return `The best move keeps 52%, this one ${(52 - drop).toFixed(0)}% (-${drop.toFixed(1)}).${lost}`;
}

/** A made-up move map: the fixture legal moves, graded in a fixed order so a test can name the colour of a square. */
export function sampleMoveMap(fen: string, depth: number, cached: boolean): MoveMapView {
  const real = LESSON_MAPS[fen];
  if (real) {
    return { ...real, depth, cached };
  }
  const moves: MapMoveView[] = reviewLegal(fen).map((m, i) => {
    const grade = MAP_GRADES[i % MAP_GRADES.length] ?? 'good';
    const drop = [0, 1.5, 5, 12, 24, 45, 0, 20][i % MAP_GRADES.length] ?? 0;
    return {
      uci: m.uci,
      san: m.san,
      grade,
      drop_points: drop,
      chance_before: 52,
      chance_after: 52 - drop,
      words: mapWords(grade, drop),
      fact: null,
      said: [],
      why_not: ['inaccuracy', 'mistake', 'blunder', 'miss'].includes(grade) ? `Your chance to win goes from 52% to ${String(52 - drop)}%.` : null,
      ...(m.uci === 'f6e5' && { grade: 'blunder' as const, drop_points: 31, chance_after: 21, words: mapWords('blunder', 31), fact: TAKES_IT.text, said: [TAKES_IT] }),
    };
  });
  // the one move of the pictured mate that is known here: the engine's own
  const mate = LONG_MATE.move.explanation?.film?.steps ?? [];
  const next = mate.find((s) => picturedStepOf(fen, s.uci)?.fen === s.fen);
  if (moves.length === 0 && next !== undefined) {
    moves.push({ uci: next.uci, san: next.san, grade: 'best', drop_points: 0, chance_before: 100, chance_after: 100, words: 'It keeps a forced mate.', fact: null, said: [], why_not: null });
  }
  return { fen, depth, cached, moves };
}

/**
 * Lichess practice puzzles for the fake (Step 10aq). They share one real position (the first
 * puzzle's: White plays d4) so the board has its legal moves; the real set comes from the backend.
 */
export const PRACTICE_THEMES: Array<{ key: string; label: string }> = [
  { key: 'fork', label: 'Fork' },
  { key: 'pin', label: 'Pin' },
  { key: 'hanging_piece', label: 'Hanging piece' },
  { key: 'back_rank_mate', label: 'Back-rank mate' },
  { key: 'mate', label: 'Mate in 1-3' },
];
export const PRACTICE_BANDS = ['399-799', '800-1199', '1200-1599'];
export const PRACTICE_IDS = ['0aBcD', '1eFgH', '2iJkL'];
export const PRACTICE_PER_BAND = 300;

const DRILL_MOVES: { uci: string; san: string }[] = [
  { uci: 'e2e4', san: 'e4' },
  { uci: 'd7d5', san: 'd5' },
  { uci: 'e4d5', san: 'exd5' },
  { uci: 'd8d5', san: 'Qxd5' },
  { uci: 'b1c3', san: 'Nc3' },
];

/** The positions after each move of the sample line: his five usual moves, then the better move and its follow-up. */
const DRILL_PATH_FENS = [
  'rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1',
  'rnbqkbnr/ppp1pppp/8/3p4/4P3/8/PPPP1PPP/RNBQKBNR w KQkq - 0 2',
  'rnbqkbnr/ppp1pppp/8/3P4/8/8/PPPP1PPP/RNBQKBNR b KQkq - 0 2',
  'rnb1kbnr/ppp1pppp/8/3q4/8/8/PPPP1PPP/RNBQKBNR w KQkq - 0 3',
  'rnb1kbnr/ppp1pppp/8/3q4/8/2N5/PPPP1PPP/R1BQKBNR b KQkq - 1 3',
];
const DRILL_AFTER_FENS = [
  'rnb1kbnr/ppp1pppp/3q4/8/8/2N5/PPPP1PPP/R1BQKBNR w KQkq - 2 4',
  'rnb1kbnr/ppp1pppp/3q4/8/3P4/2N5/PPP2PPP/R1BQKBNR b KQkq - 0 4',
  'rnb1kb1r/ppp1pppp/3q1n2/8/3P4/2N5/PPP2PPP/R1BQKBNR w KQkq - 1 5',
  'rnb1kb1r/ppp1pppp/3q1n2/8/3P4/2N2N2/PPP2PPP/R1BQKB1R b KQkq - 2 5',
  'rnb1kb1r/1pp1pppp/p2q1n2/8/3P4/2N2N2/PPP2PPP/R1BQKB1R w KQkq - 0 6',
];

/** The sample line a run is judged against (Step 10q). */
export const DRILL_VIEW: DrillLineView = {
  id: DRILL_ID,
  family: 'Scandinavian Defense',
  side: 'black',
  path: DRILL_MOVES,
  fen: DRILL_PATH_FENS[4] ?? '',
  slip: { uci: 'd5a5', san: 'Qa5' },
  slip_games: 2,
  of_games: 3,
  answer: { uci: 'd5d6', san: 'Qd6' },
  source: 'book',
  follow: [
    { uci: 'd2d4', san: 'd4' },
    { uci: 'g8f6', san: 'Nf6' },
    { uci: 'g1f3', san: 'Nf3' },
    { uci: 'a7a6', san: 'a6' },
  ],
  path_fens: DRILL_PATH_FENS,
  fens: DRILL_AFTER_FENS,
  practice: false,
  due_on: null,
  done: 0,
  last_done: null,
};

export const DRILL_ROW: DrillLineRow = {
  id: DRILL_ID,
  family: 'Scandinavian Defense',
  side: 'black',
  text: 'After 1.e4 d5 2.exd5 Qxd5 3.Nc3 you often play 3...Qa5.',
  slip_games: 2,
  of_games: 3,
  due: true,
  due_on: null,
};

/** Where his moves are made in the sample line: the right move, the usual slip and one more legal move. */
export const DRILL_LEGAL: Record<string, LegalMove[]> = {
  [DRILL_PATH_FENS[0] ?? '']: [
    { uci: 'd7d5', san: 'd5' },
    { uci: 'e7e5', san: 'e5' },
    { uci: 'g8f6', san: 'Nf6' },
  ],
  [DRILL_PATH_FENS[2] ?? '']: [
    { uci: 'd8d5', san: 'Qxd5' },
    { uci: 'g8f6', san: 'Nf6' },
  ],
  [DRILL_PATH_FENS[4] ?? '']: [
    { uci: 'd5d6', san: 'Qd6' },
    { uci: 'd5a5', san: 'Qa5' },
    { uci: 'd5d8', san: 'Qd8' },
  ],
  [DRILL_AFTER_FENS[1] ?? '']: [
    { uci: 'g8f6', san: 'Nf6' },
    { uci: 'b8c6', san: 'Nc6' },
  ],
  [DRILL_AFTER_FENS[3] ?? '']: [
    { uci: 'a7a6', san: 'a6' },
    { uci: 'e7e6', san: 'e6' },
  ],
};

/**
 * The moves the fake client finds (Step 10ar): three of the White moves of game 10. `words` are
 * the moment words each move carries, the way the real search reads them; the fake client reads
 * a typed sentence with the same longest-phrase rule over these words (and the filler words).
 */
export const MOMENT_FILLER = ['where', 'i', 'my', 'me', 'due', 'to', 'wrong', 'the', 'a', 'an', 'in', 'with', 'when'];
export const MOMENT_FIXTURES: Array<{ words: string[]; move: MomentView }> = [
  {
    words: ['lost', 'huge', 'blunder', 'castle', 'opening', 'silly', 'rapid', 'king', 'even', 'turning point'],
    move: {
      game_id: TEN_GRADES_GAME_ID,
      ply: 8,
      number: '5. O-O',
      san: 'O-O',
      uci: 'e1g1',
      fen_before: LINE[7]?.[2] ?? START_FEN,
      color: 'white',
      grade: 'blunder',
      sentence: 'O-O leaves your knight on f6 hanging: your opponent takes it with Bxf6.',
      swing: 42.5,
      turning_point: true,
      game_line: 'vs Rival One \u00b7 2026-11-12 \u00b7 lost',
    },
  },
  {
    words: ['lost', 'mistake', 'bishop', 'middlegame', 'ignored threat', 'blitz', 'medium', 'even'],
    move: {
      game_id: TEN_GRADES_GAME_ID,
      ply: 6,
      number: '4. Ba4',
      san: 'Ba4',
      uci: 'b5a4',
      fen_before: LINE[5]?.[2] ?? START_FEN,
      color: 'white',
      grade: 'mistake',
      sentence: 'Ba4 ignores the threat to your pawn on e4.',
      swing: 17.3,
      turning_point: false,
      game_line: 'vs Rival Two \u00b7 2026-11-10 \u00b7 lost',
    },
  },
  {
    words: ['won', 'inaccuracy', 'bishop', 'opening', 'rapid', 'better'],
    move: {
      game_id: TEN_GRADES_GAME_ID,
      ply: 4,
      number: '3. Bb5',
      san: 'Bb5',
      uci: 'f1b5',
      fen_before: LINE[3]?.[2] ?? START_FEN,
      color: 'white',
      grade: 'inaccuracy',
      sentence: '',
      swing: 4.1,
      turning_point: false,
      game_line: 'vs Rival Three \u00b7 2026-11-02 \u00b7 won',
    },
  },
];

/** The panel's groups as the app has them: the words, and what a word stands for when it does not say so. */
export const MOMENT_GROUPS: Array<{ key: string; title: string; words: Array<string | [string, string]> }> = [
  { key: 'reason', title: 'Why it went wrong', words: ['missed mate', 'greedy capture', 'hung piece', 'ignored threat', 'only move', 'missed win', 'time trouble', 'silly', 'other mistake', 'not weak'] },
  { key: 'theme', title: 'What you missed', words: ['missed fork', 'missed pin', 'missed free piece', 'missed back-rank mate', 'missed mate in 1', 'missed mate in 2', 'missed mate in 3', 'missed mate in 4'] },
  { key: 'grade', title: 'Grade', words: ['brilliant', 'great', 'best', 'excellent', 'good', 'book', 'inaccuracy', 'mistake', 'miss', 'blunder'] },
  { key: 'size', title: 'Size', words: [['small', '5 to 10 points'], ['medium', '10 to 20'], ['big', '20 to 40'], ['huge', '40 or more']] },
  { key: 'stood', title: 'Where you stood', words: [['winning', '3+ pawns up'], ['better', '1 to 3 up'], ['even', 'within 1 pawn'], ['worse', '1 to 3 down'], ['losing', '3+ pawns down']] },
  { key: 'phase', title: 'Phase', words: ['opening', 'middlegame', 'endgame'] },
  { key: 'clock', title: 'Time left', words: ['clock under 3', 'clock 3 to 10', 'clock 10 to 25', 'clock 25 to 50', 'clock 50 or more'] },
  { key: 'piece', title: 'Piece moved', words: ['pawn', 'knight', 'bishop', 'rook', 'queen', 'king'] },
  { key: 'move', title: 'Kind of move', words: ['capture', 'check', 'castle', 'promotion', 'turning point'] },
  { key: 'story', title: 'The game', words: ['never castled', 'was winning', 'was lost', 'castled kingside', 'castled queenside'] },
  { key: 'result', title: 'Result', words: ['won', 'lost', 'drawn'] },
  { key: 'speed', title: 'Speed', words: ['bullet', 'blitz', 'rapid', 'classical', 'daily'] },
];

// ---- the Progress page (Step 10s) ----

const own = (key: string, puzzles: number): ProgressTrain => ({
  kind: 'own',
  puzzles,
  to: `/puzzles?group=${key}`,
  label: `Train this (${puzzles} puzzles)`,
});

const lichess = (theme: string): ProgressTrain => ({
  kind: 'lichess',
  puzzles: 0,
  to: `/practice/${theme}`,
  label: 'Train this (Lichess puzzles)',
});

/** One bar: `recent` and `before` are [weak moves, moves it is out of]. */
function bar(
  key: string,
  section: string,
  section_title: string,
  label: string,
  words: string,
  found: [number, string],
  recent: [number, number],
  before: [number, number],
  trend: ProgressBar['trend'],
  range: [number, number] | null,
  train: ProgressTrain | null,
): ProgressBar {
  const rate = ([h, b]: [number, number]) => (b === 0 ? null : (h * 100) / b);
  const word = trend === 'better' ? 'Better' : trend === 'worse' ? 'Worse' : 'About the same';
  const pct = (x: number | null) => (x === null ? '' : x.toFixed(1));
  return {
    key,
    section,
    section_title,
    label,
    sentence:
      rate(recent) === null || rate(before) === null
        ? `${label}: no moves of this kind in one of the two piles of games.`
        : `${label}: ${pct(rate(recent))}% lately (${recent[0]} of ${recent[1]}), ${pct(rate(before))}% before (${before[0]} of ${before[1]}). ${word}.`,
    recent_hits: recent[0],
    recent_base: recent[1],
    before_hits: before[0],
    before_base: before[1],
    recent_rate: rate(recent),
    before_rate: rate(before),
    trend,
    low: range ? range[0] : null,
    high: range ? range[1] : null,
    show_me: words,
    show_count: found[0],
    show_unit: found[1],
    train,
  };
}

const REASONS = 'Why your moves went wrong';

/** The bars of the sample page: better, worse, about the same and no rate, with and without Train this. */
export const PROGRESS_BARS: ProgressBar[] = [
  bar('weak:all', 'reasons', REASONS, 'All weak moves', '', [0, 'moves'], [115, 347], [159, 415], 'same', [-8.2, 7.8], null),
  bar('reason:silly', 'reasons', REASONS, 'Silly move', 'silly', [413, 'moves'], [8, 347], [44, 415], 'better', [-5.3, 5.1], null),
  bar('reason:ignored_threat', 'reasons', REASONS, 'Ignored a threat', 'ignored threat', [159, 'moves'], [13, 347], [7, 415], 'same', [-2.1, 2.1], own('reason:ignored_threat', 32)),
  bar('reason:hung_piece', 'reasons', REASONS, 'Hung a piece', 'hung piece', [164, 'moves'], [24, 347], [5, 415], 'worse', [-2.3, 2.2], own('reason:hung_piece', 16)),
  bar('reason:missed_mate', 'reasons', REASONS, 'Missed a mate', 'missed mate', [189, 'moves'], [5, 347], [15, 415], 'same', [-4.2, 4.2], own('reason:missed_mate', 139)),
  bar('theme:fork', 'themes', 'What you missed', 'Missed fork', 'missed fork', [121, 'moves'], [6, 347], [5, 415], 'same', [-1.7, 1.6], own('theme:fork', 44)),
  bar('theme:pin', 'themes', 'What you missed', 'Missed pin', 'missed pin', [11, 'moves'], [0, 347], [1, 415], 'same', [-0.3, 0.3], lichess('pin')),
  bar('phase:opening', 'phase', 'By phase of the game', 'Opening', 'opening', [948, 'moves'], [64, 191], [70, 192], 'same', [-10.3, 9.6], null),
  bar('phase:endgame', 'phase', 'By phase of the game', 'Endgame', 'endgame', [298, 'moves'], [6, 26], [15, 52], 'same', [-27.3, 24.1], null),
  bar('clock:3-10', 'clock', 'By time left on your clock', 'Clock 3 to 10 percent left', 'clock 3 to 10', [22, 'moves'], [0, 0], [2, 6], 'unknown', null, null),
  bar('piece:queen', 'piece', 'By piece moved', 'Queen moves', 'queen', [374, 'moves'], [21, 52], [24, 51], 'same', [-19.9, 20.6], null),
  bar('castle:moves', 'castling', 'Castling', 'Castling moves', 'castle', [79, 'moves'], [2, 10], [4, 6], 'same', [-50, 50], null),
];

const GAME_GROUPS: ProgressGameGroup[] = [
  { key: 'castle:kingside', section: 'castling', section_title: 'Castling', label: 'Castled kingside', sentence: 'Castled kingside in 62 games: you scored 56%.', count: 62, show_me: 'castled kingside', show_count: 62, show_unit: 'games', score: 56, of: null },
  { key: 'castle:queenside', section: 'castling', section_title: 'Castling', label: 'Castled queenside', sentence: 'Castled queenside in 9 games: you scored 39%.', count: 9, show_me: 'castled queenside', show_count: 9, show_unit: 'games', score: 39, of: null },
  { key: 'castle:never', section: 'castling', section_title: 'Castling', label: 'Never castled', sentence: 'Never castled in 75 of 146 games of 15 or more moves.', count: 75, show_me: 'never castled', show_count: 75, show_unit: 'games' , score: null, of: 146 },
  { key: 'convert:won', section: 'conversion', section_title: 'Winning and saving games', label: 'Converting won positions', sentence: 'Reached a won position in 169 games: you won 87, drew 12 and lost 70.', count: 169, show_me: 'was winning', show_count: 169, show_unit: 'games' , score: null, of: null },
  { key: 'convert:saved', section: 'conversion', section_title: 'Winning and saving games', label: 'Saving lost positions', sentence: 'Reached a lost position in 95 games: you saved 19 (won 16, drew 3).', count: 95, show_me: 'was lost', show_count: 95, show_unit: 'games' , score: null, of: null },
  { key: 'lost:hung_piece', section: 'lost', section_title: 'What lost you games', label: 'A hung piece', sentence: 'A hung piece was the turning point in 27 of 141.', count: 27, show_me: 'turning point hung piece', show_count: 27, show_unit: 'moves' , score: null, of: null },
  { key: 'lost:ignored_threat', section: 'lost', section_title: 'What lost you games', label: 'An ignored threat', sentence: 'An ignored threat was the turning point in 24 of 141.', count: 24, show_me: 'turning point ignored threat', show_count: 24, show_unit: 'moves' , score: null, of: null },
  { key: 'lost:other', section: 'lost', section_title: 'What lost you games', label: 'Another mistake', sentence: 'Another mistake was the turning point in 28 of 141.', count: 28, show_me: 'turning point other mistake', show_count: 28, show_unit: 'moves' , score: null, of: null },
];

/** Accuracy by week: a point for a week with 5 or more games, a grey mark with its count for the rest. */

/** The sample Progress page: silly moves first over the newest 100 games, hung pieces over all of them. */
export function sampleProgress(all: boolean, pile = 25, analysed = 150): ProgressPage {
  const numbers = sampleDashboard();
  const comparable = analysed >= 2 * pile;
  const lately = 'Your biggest weakness lately: silly moves in easy positions. They cost you 89 points of win chance per 100 moves.';
  const overall = 'Your biggest weakness over all your games: hung pieces. They cost you 93 points of win chance per 100 moves.';
  return {
    games_total: numbers.games_total,
    games_analysed: numbers.games_analysed,
    speeds: [],
    speed: 'all',
    window: all ? 'all' : 'last100',
    headline: all ? overall : lately,
    top: all
      ? {
          key: 'reason:hung_piece',
          label: 'Hung a piece',
          sentence: overall,
          moves: 164,
          games: 118,
          show_me: 'hung piece',
          show_count: 164,
          show_unit: 'moves',
          train: own('reason:hung_piece', 16),
          few_puzzles: null,
          train_now: null,
        }
      : {
          key: 'reason:silly',
          label: 'Silly move',
          sentence: lately,
          moves: 161,
          games: 62,
          show_me: 'silly',
          show_count: 413,
          show_unit: 'moves',
          train: null,
          few_puzzles: 'Few puzzles of this kind yet: look at the moments instead.',
          train_now: {
            key: 'reason:ignored_threat',
            sentence: 'To train now: Ignored a threat (32 puzzles)',
            train: own('reason:ignored_threat', 32),
          },
        },
    bars: comparable ? PROGRESS_BARS : [],
    bars_note: comparable ? null : notEnough(analysed, pile),
    game_groups: GAME_GROUPS,
    pile,
    analysed_rows: analysed,
    accuracy: 64.3,
    moves: all ? 5350 : 1998,
    games: all ? 283 : 100,
    numbers,
    weak: all ? 1764 : 658,
    rates: sampleRates(all),
    all_costs: allCosts(all),
    better: comparable
      ? { trend: 'same', title: 'No real change yet', sentence: `33 in 100 moves were weak in your last ${pile} games, 38 in the ${pile} before. That can still be luck.` }
      : null,
    costs: all
      ? [
          { key: 'reason:hung_piece', label: 'Hung a piece', rate: 93, train: own('reason:hung_piece', 16), moves: 164, games: 118, show_me: 'hung piece', show_count: 164, show_unit: 'moves' },
          { key: 'reason:silly', label: 'Silly move', rate: 89, train: null, moves: 161, games: 62, show_me: 'silly', show_count: 161, show_unit: 'moves' },
          { key: 'reason:ignored_threat', label: 'Ignored a threat', rate: 80, train: own('reason:ignored_threat', 32), moves: 159, games: 101, show_me: 'ignored threat', show_count: 159, show_unit: 'moves' },
        ]
      : [
          { key: 'reason:silly', label: 'Silly move', rate: 89, train: null, moves: 161, games: 62, show_me: 'silly', show_count: 161, show_unit: 'moves' },
          { key: 'reason:ignored_threat', label: 'Ignored a threat', rate: 87, train: own('reason:ignored_threat', 32), moves: 159, games: 101, show_me: 'ignored threat', show_count: 159, show_unit: 'moves' },
          { key: 'reason:hung_piece', label: 'Hung a piece', rate: 76, train: own('reason:hung_piece', 16), moves: 164, games: 118, show_me: 'hung piece', show_count: 164, show_unit: 'moves' },
          { key: 'reason:missed_win', label: 'Missed a win', rate: 66, train: own('reason:missed_win', 169), moves: 140, games: 88, show_me: 'missed win', show_count: 140, show_unit: 'moves' },
          { key: 'reason:missed_mate', label: 'Missed a mate', rate: 7, train: null, moves: 12, games: 9, show_me: 'missed mate', show_count: 12, show_unit: 'moves' },
        ],
    won: { reached: 169, won: 87, drawn: 12, lost: 70, lost_reached: 95, saved: 19, too_few: false, show_me: 'was winning', show_count: 169, show_unit: 'games' },
    chart: sampleChart(analysed, all, pile),
    arrows: comparable ? SAMPLE_ARROWS : [],
    puzzle_pile: comparable ? 6 : 0,
  };
}

/** Which way the sample rows moved: some better, some worse, most could be luck (Step 10bk). */
const SAMPLE_ARROWS: ProgressArrow[] = (
  [
    ['accuracy', true, 'better'],
    ['weak:all', false, 'same'],
    ['puzzles:right', true, 'same'],
    ['cost:reason:silly', false, 'better'],
    ['cost:reason:hung_piece', true, 'worse'],
    ['cost:reason:ignored_threat', true, 'same'],
    ['phase:opening', false, 'same'],
    ['phase:middlegame', false, 'better'],
    ['phase:endgame', true, 'worse'],
    ['piece:queen', true, 'same'],
    ['piece:knight', false, 'same'],
    ['clock:3-10', false, 'same'],
    ['castle:kingside', true, 'same'],
    ['castle:queenside', false, 'worse'],
    ['lost:hung_piece', true, 'same'],
    ['lost:ignored_threat', false, 'better'],
    ['convert:won', true, 'same'],
    ['convert:saved', true, 'worse'],
  ] as const
).map(([key, up, trend]) => ({ key, up, trend }));

/** Weak moves by part of the game, by clock and by piece, over the games the page counts (Step 10ba). */
function sampleRates(all: boolean): ProgressRate[] {
  const k = all ? 2.68 : 1;
  const row = (key: string, section: string, label: string, weak: number, moves: number, show_me: string): ProgressRate => ({
    key,
    section,
    label,
    rate: moves < 20 ? null : Math.round((weak / moves) * 1000) / 10,
    weak: Math.round(weak * k),
    moves: Math.round(moves * k),
    show_me,
    show_count: Math.round(weak * k),
    show_unit: 'moves',
  });
  return [
    row('phase:opening', 'phase', 'Opening', 130, 948, 'opening'),
    row('phase:middlegame', 'phase', 'Middlegame', 392, 760, 'middlegame'),
    row('phase:endgame', 'phase', 'Endgame', 136, 290, 'endgame'),
    row('clock:0-3', 'clock', 'Clock under 3 percent left', 11, 22, 'clock under 3'),
    row('clock:3-10', 'clock', 'Clock 3 to 10 percent left', 37, 98, 'clock 3 to 10'),
    row('clock:10-25', 'clock', 'Clock 10 to 25 percent left', 99, 270, 'clock 10 to 25'),
    row('clock:25-50', 'clock', 'Clock 25 to 50 percent left', 130, 420, 'clock 25 to 50'),
    row('clock:50-100', 'clock', 'Clock 50 or more percent left', 140, 600, 'clock 50 or more'),
    row('piece:pawn', 'piece', 'Pawn moves', 160, 700, 'pawn'),
    row('piece:knight', 'piece', 'Knight moves', 110, 300, 'knight'),
    row('piece:bishop', 'piece', 'Bishop moves', 96, 280, 'bishop'),
    row('piece:rook', 'piece', 'Rook moves', 120, 260, 'rook'),
    row('piece:queen', 'piece', 'Queen moves', 150, 374, 'queen'),
    row('piece:king', 'piece', 'King moves', 22, 84, 'king'),
  ];
}

/** Every kind of mistake with its cost, the card's rows and the small ones after them (Step 10ba). */
function allCosts(all: boolean): ProgressCost[] {
  const shown = all
    ? [
        { key: 'reason:hung_piece', label: 'Hung a piece', rate: 93, train: own('reason:hung_piece', 16), moves: 164, games: 118, show_me: 'hung piece', show_count: 164, show_unit: 'moves' },
        { key: 'reason:silly', label: 'Silly move', rate: 89, train: null, moves: 161, games: 62, show_me: 'silly', show_count: 161, show_unit: 'moves' },
        { key: 'reason:ignored_threat', label: 'Ignored a threat', rate: 80, train: own('reason:ignored_threat', 32), moves: 159, games: 101, show_me: 'ignored threat', show_count: 159, show_unit: 'moves' },
      ]
    : [
        { key: 'reason:silly', label: 'Silly move', rate: 89, train: null, moves: 161, games: 62, show_me: 'silly', show_count: 161, show_unit: 'moves' },
        { key: 'reason:ignored_threat', label: 'Ignored a threat', rate: 87, train: own('reason:ignored_threat', 32), moves: 159, games: 101, show_me: 'ignored threat', show_count: 159, show_unit: 'moves' },
        { key: 'reason:hung_piece', label: 'Hung a piece', rate: 76, train: own('reason:hung_piece', 16), moves: 164, games: 118, show_me: 'hung piece', show_count: 164, show_unit: 'moves' },
        { key: 'reason:missed_win', label: 'Missed a win', rate: 66, train: own('reason:missed_win', 169), moves: 140, games: 88, show_me: 'missed win', show_count: 140, show_unit: 'moves' },
        { key: 'reason:missed_mate', label: 'Missed a mate', rate: 7, train: null, moves: 12, games: 9, show_me: 'missed mate', show_count: 12, show_unit: 'moves' },
      ];
  return [...shown, { key: 'reason:missed_only_move', label: 'Missed only move', rate: 4, train: null, moves: 6, games: 5, show_me: 'missed only move', show_count: 6, show_unit: 'moves' }];
}

/** What the bars say when the account has fewer than two piles of analysed games. */
function notEnough(analysed: number, pile: number): string | null {
  return analysed === 0 ? null : `The bars compare your last ${pile} games with the ${pile} before: ${analysed} analysed so far, ${Math.max(0, 2 * pile - analysed)} more needed.`;
}

const DAY = 86_400_000;
const OPPONENTS = ['Rival', 'Nimzo88', 'ana_k', 'knightfall', 'bluebird', 'MateIn3', 'pawnstar', 'Dorothea', 'quietmove', 'tal_fan'];

/** The date of sample game `i` of `n`: about 1.4 days apart, with one pause of 11 weeks after game 20. */
function sampleDay(i: number, n: number): string {
  const start = Date.UTC(2026, 11, 14) - Math.round((n - 1) * 1.4) * DAY - (n > 40 ? 77 * DAY : 0);
  const at = start + Math.round(i * 1.4) * DAY + (n > 40 && i > 20 ? 77 * DAY : 0);
  return new Date(at).toISOString().slice(0, 10);
}

/** The kinds the chart can draw, in the order the Rust side gives them (Step 10bk). */
const CHART_KINDS = [
  { key: 'weak:all', label: 'All weak moves' },
  ...[
    ['missed_mate', 'Missed a mate'],
    ['greedy_capture', 'Greedy capture'],
    ['hung_piece', 'Hung a piece'],
    ['ignored_threat', 'Ignored a threat'],
    ['missed_only_move', 'Missed the only move'],
    ['missed_win', 'Missed a win'],
    ['time_trouble', 'Moved in time trouble'],
    ['silly', 'Silly move'],
    ['other', 'Other mistake'],
  ].map(([key, label]) => ({ key: `reason:${String(key)}`, label: String(label) })),
];

/** The last 10 sample games up to `i`, summed; nothing before the third game. */
function sampleLastTen(i: number): { last_ten_moves: number; last_ten_reasons: number[] } {
  const games = i < 2 ? [] : Array.from({ length: Math.min(10, i + 1) }, (_, k) => sampleCounts(i - k));
  return {
    last_ten_moves: games.reduce((sum, g) => sum + g.moves, 0),
    last_ten_reasons: Array.from({ length: CHART_KINDS.length - 1 }, (_, r) => games.reduce((sum, g) => sum + (g.reasons[r] ?? 0), 0)),
  };
}

/** Sample game `i`: his moves, and his weak ones by reason (made up, the same every time). */
function sampleCounts(i: number): { moves: number; reasons: number[] } {
  return { moves: 24 + ((i * 7) % 17), reasons: [(i % 9 === 4 ? 1 : 0), i % 5 === 2 ? 1 : 0, (i * 3) % 4 === 1 ? 1 : 0, (i * 5) % 3 === 0 ? 1 : 0, 0, i % 4 === 3 ? 1 : 0, i % 11 === 6 ? 1 : 0, (i * 7) % 5 === 1 ? 2 : 0, i % 8 === 5 ? 1 : 0] };
}

/**
 * The sample chart: `n` analysed games (made up, the same every time), oldest first, in the shape
 * the Rust side gives: the range of Last 100 / All, the bands of the last `pile` games and the
 * `pile` before, the trailing average, and the facts of the last `pile` games.
 */
export function sampleChart(n: number, all: boolean, pile: number): ProgressChart | null {
  if (n === 0) {
    return null;
  }
  const comparable = n >= 2 * pile;
  const start = all ? 0 : Math.max(0, n - Math.max(100, 2 * pile));
  const accuracy = (i: number): number => Math.round((60 + 9 * Math.sin(i / 8) + (i * 29) / n / 2 + ((i * 37) % 11) - 5) * 10) / 10;
  const accs = Array.from({ length: n }, (_, i) => accuracy(i));
  // every 17th game has no rating (a game the site gave none): no dot, nothing made up
  const rating = (i: number): number | null => (i % 17 === 5 ? null : Math.round(1450 + i * 0.6 + 40 * Math.sin(i / 11)));
  const points: ProgressPoint[] = [];
  for (let i = start; i < n; i++) {
    const known = accs.slice(Math.max(0, i - 9), i + 1);
    const roll = (i * 7) % 10;
    points.push({
      game: 1000 + i,
      date: sampleDay(i, n),
      opponent: OPPONENTS[i % OPPONENTS.length] ?? 'Rival',
      result: roll < 5 ? 'won' : roll < 6 ? 'drawn' : 'lost',
      accuracy: accs[i] ?? null,
      rating: rating(i),
      weak: sampleCounts(i).reasons.reduce((a, b) => a + b, 0),
      ...sampleCounts(i),
      ...sampleLastTen(i),
      band: !comparable ? 'older' : i >= n - pile ? 'recent' : i >= n - 2 * pile ? 'before' : 'older',
      trailing: known.length >= 3 ? Math.round((known.reduce((a, b) => a + b, 0) / known.length) * 10) / 10 : null,
    });
  }
  const inBand = (band: string) => points.filter((p) => p.band === band);
  const recent = inBand('recent');
  const before = inBand('before');
  const mean = (v: number[]): number | null => (v.length === 0 ? null : v.reduce((a, b) => a + b, 0) / v.length);
  const pick = (v: ProgressPoint[], high: boolean, key: (p: ProgressPoint) => number | null): number | null => {
    let found: ProgressPoint | null = null;
    let at = 0;
    for (const p of v) {
      const k = key(p);
      if (k !== null && (found === null || (high ? k >= at : k <= at))) {
        found = p;
        at = k;
      }
    }
    return found === null ? null : found.game;
  };
  const acc = (p: ProgressPoint) => p.accuracy;
  const rat = (p: ProgressPoint) => p.rating;
  const newestRating = (v: ProgressPoint[]) => [...v].reverse().find((p) => p.rating !== null)?.rating ?? null;
  const now = newestRating(recent);
  const then = newestRating(before);
  const ratings = points.some((p) => p.rating !== null);
  return {
    speed: ratings ? 'rapid' : null,
    comparable,
    points,
    kinds: CHART_KINDS,
    recent_accuracy: mean(recent.flatMap((p) => (p.accuracy === null ? [] : [p.accuracy]))),
    before_accuracy: mean(before.flatMap((p) => (p.accuracy === null ? [] : [p.accuracy]))),
    recent_rating: mean(recent.flatMap((p) => (p.rating === null ? [] : [p.rating]))),
    before_rating: mean(before.flatMap((p) => (p.rating === null ? [] : [p.rating]))),
    best: pick(recent, true, acc),
    worst: pick(recent, false, acc),
    rating_high: pick(recent, true, rat),
    rating_low: pick(recent, false, rat),
    rating_change: now !== null && then !== null ? now - then : null,
  };
}

/** A page with nothing to compare yet: `analysed` of `total` games, no top weakness, no bars. */
export function emptyProgress(total: number, analysed: number, due: number, pile = 25): ProgressPage {
  return {
    games_total: total,
    games_analysed: analysed,
    speeds: [],
    speed: 'all',
    window: 'last100',
    headline: 'Too few games to name a weakness yet.',
    top: null,
    bars: [],
    bars_note: notEnough(analysed, pile),
    game_groups: [],
    pile,
    analysed_rows: analysed,
    accuracy: null,
    moves: 0,
    games: 0,
    numbers: { games_total: total, games_analysed: analysed, mistakes_per_game: [], puzzle_accuracy: null, puzzles_tried: 0, reviews_due: due, weakest_opening: null },
    weak: 0,
    rates: [],
    all_costs: [],
    better: null,
    costs: [],
    won: null,
    chart: sampleChart(analysed, false, pile),
    arrows: [],
    puzzle_pile: 0,
  };
}

// ---- the Today page (Step 10t) ----

/** Nothing to do yet: no analysed game, so Start stays the Welcome page. */
export function emptyToday(): TodayPage {
  return {
    today: '2026-12-10',
    analysed: 0,
    reviews: { puzzles: 0, endgames: 0, lines: 0, lessons: 0 },
    new_puzzles: null,
    game: null,
    sites: [],
    steps: [],
    done_line: '0 reviews, 0 new puzzles, 0 games',
    games_today: 0,
  };
}

/**
 * The sample day, shaped like his copy: puzzle reviews (the fake's puzzles 1 to 3) and 4 endgame
 * drills, five new puzzles from his second weakness, and game 275 to look at (game 280 once 275
 * was reviewed).
 */
export function sampleToday(reviewed: boolean): TodayPage {
  const newIds = [16, 108, 88, 30, 63];
  const reviews = [1, 2, 3];
  const game = reviewed
    ? { id: 280, number: '16... Nf6', swing: 77.0, sentence: 'Nf6 misses the only good move here.', line: 'vs Quietmove_rk · 2026-11-14 · won', ply: 31 }
    : { id: 275, number: '19... gxf4', swing: 81.1, sentence: 'gxf4 ignores the threat to your bishop on a5: your opponent takes it with Bxa5.', line: 'vs Slowstarter_rk · 2026-11-10 · lost', ply: 37 };
  const to = `/games/${game.id}?move=${game.ply + 1}`;
  const steps = [
    ...reviews.map((id) => ({ kind: 'review', to: `/puzzles/${id}`, label: 'Puzzle review' })),
    { kind: 'endgames', to: '/play', label: 'Endgame drills (4 due)' },
    ...newIds.map((id) => ({ kind: 'new', to: `/puzzles/${id}`, label: 'New puzzle' })),
    { kind: 'game', to, label: 'Game to look at' },
  ];
  return {
    today: '2026-12-10',
    analysed: 12,
    reviews: { puzzles: 3, endgames: 4, lines: 0, lessons: 0 },
    new_puzzles: { key: 'reason:ignored_threat', line: 'From your second weakness: Ignored a threat', ids: newIds, done: 0, goal: 'Spot the threat before you move' },
    game: {
      to,
      moment: {
        game_id: game.id,
        ply: game.ply,
        number: game.number,
        san: game.number.split(' ')[1] ?? '',
        uci: 'g6f4',
        fen_before: 'r1bqk2r/pppp1ppp/2n2n2/b3p3/2B1P3/2NP1N2/PPP2PPP/R1BQ1RK1 b kq - 0 6',
        color: 'black',
        grade: 'blunder',
        sentence: game.sentence,
        swing: game.swing,
        turning_point: true,
        game_line: game.line,
      },
    },
    sites: [{ site: 'Chess.com', username: '7thrank_rk', newest_game: '2026-11-18' }],
    steps,
    done_line: '7 reviews, 5 new puzzles, 1 game',
    games_today: reviewed ? 1 : 0,
  };
}
