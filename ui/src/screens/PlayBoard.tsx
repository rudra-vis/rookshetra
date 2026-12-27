import type { CSSProperties } from 'react';
import type { EvalPoint, PlayState, ReviewGrade } from '../api/client';
import { Icon } from '../look/icons';
import { GRADE_NAME, GRADES, GRADE_TEXT_MARK } from './grades';
import { whiteShare } from './EvalBar';

/** The colour of each grade on the card, in the squares of "Your moves so far" and in the tour (the mockup's table). */
export const GRADE_COLOUR: Record<ReviewGrade, string> = {
  brilliant: '#2cc0b4',
  great: '#6ea6f2',
  best: '#4fba75',
  excellent: '#7cc98a',
  good: '#a9d3a6',
  book: '#b59a7c',
  inaccuracy: '#f0cf4a',
  mistake: '#f08c3a',
  miss: '#f08a84',
  blunder: '#ee6a6c',
};

/** The mark of a grade inside its coloured circle: the text mark, or a small drawing. */
export function GradeGlyph({ grade }: { grade: ReviewGrade }) {
  const text = GRADE_TEXT_MARK[grade];
  if (text !== null) {
    return <>{text}</>;
  }
  if (grade === 'excellent') {
    return <Icon name="ok" />;
  }
  if (grade === 'book') {
    return <Icon name="book" />;
  }
  if (grade === 'good') {
    return (
      <svg className="i" viewBox="0 0 24 24" aria-hidden="true">
        <circle cx="12" cy="12" r="7" strokeWidth="2.6" />
        <circle cx="12" cy="12" r="2.4" fill="currentColor" />
      </svg>
    );
  }
  return (
    <svg className="i" viewBox="0 0 24 24" aria-hidden="true">
      <path d="M6.5 6.5l11 11M17.5 6.5l-11 11" strokeWidth="3" />
    </svg>
  );
}

/** A grade's circle, for the card's top line and the tour. */
export function GradeBadge({ grade, className = 'gm' }: { grade: ReviewGrade; className?: string }) {
  return (
    <span className={className} style={{ '--g': GRADE_COLOUR[grade] } as CSSProperties}>
      <GradeGlyph grade={grade} />
    </span>
  );
}

/** The ten grades as a key, for the tour. */
export function GradeKey() {
  return (
    <div className="paperbox key grades">
      {GRADES.map((g) => (
        <span key={g}>
          <GradeBadge grade={g} />
          {GRADE_NAME[g]}
        </span>
      ))}
    </div>
  );
}

/** "3. Bb5" or "3... Bb5" for the half-move `n` (from 1). */
export function moveLabel(n: number, san: string): string {
  return `${String(Math.ceil(n / 2))}.${n % 2 === 1 ? '' : '..'} ${san}`;
}

const PIECE_NAMES: Record<string, string> = { p: 'pawn', n: 'knight', b: 'bishop', r: 'rook', q: 'queen', k: 'king' };

/** The name of the piece on `square` in `fen` ("bishop"), or `null` when the square is empty. */
export function pieceAt(fen: string, square: string): string | null {
  const file = 'abcdefgh'.indexOf(square[0] ?? '');
  const rank = Number(square[1]);
  const row = fen.split(' ')[0]?.split('/')[8 - rank];
  if (file < 0 || row === undefined) {
    return null;
  }
  let at = 0;
  for (const c of row) {
    const gap = Number(c);
    if (Number.isNaN(gap)) {
      if (at === file) {
        return PIECE_NAMES[c.toLowerCase()] ?? null;
      }
      at += 1;
    } else {
      at += gap;
    }
  }
  return null;
}

/** The eval bar beside the board: the share of each colour, the score at the end of the side that leads (Steps 10y, 10ax). `off` keeps its place and draws nothing. */
export function Bar({ point, orientation, waiting = false, off = false }: { point: EvalPoint | null; orientation: 'white' | 'black'; waiting?: boolean; off?: boolean }) {
  const share = point === null ? null : whiteShare(point);
  const state = point !== null ? 'score' : waiting ? 'waiting' : 'empty';
  const white = state === 'empty' ? null : (share ?? 50);
  const whiteAtBottom = orientation === 'white';
  const whiteLeads = (white ?? 50) >= 50;
  const lo = whiteLeads === whiteAtBottom;
  const name = point !== null ? `Evaluation ${point.score}: ${point.hover}` : state === 'waiting' ? 'Evaluation: the engine is scoring this position' : 'No evaluation for this position';
  return (
    <div
      className={['bar2', whiteAtBottom ? '' : 'flip', off ? 'off' : ''].filter(Boolean).join(' ')}
      role="img"
      aria-label={name}
      data-tip={point?.hover ?? name}
      data-testid="eval-bar"
      data-state={off ? 'off' : state}
      data-white-share={white === null || off ? undefined : white.toFixed(1)}
      data-flipped={whiteAtBottom ? undefined : 'true'}
    >
      {!off && white !== null && <i style={{ height: `${String(white)}%` }} />}
      {!off && state !== 'empty' && (
        <b className={lo ? 'lo' : 'hi'} style={{ color: (white ?? 50) >= 50 ? '#231b15' : '#f5f1ea' }}>
          {point === null ? '…' : point.score}
        </b>
      )}
    </div>
  );
}

/** A graded move of his, kept while the screen is open. */
export interface Graded {
  grade: ReviewGrade;
  san: string;
}

/** "Your moves so far": a small square in the colour of its grade for each move of his; a press shows that move. */
export function MoveMarks({ graded, at, onAt }: { graded: [number, Graded][]; at: number | null; onAt: (n: number) => void }) {
  if (graded.length === 0) {
    return null;
  }
  return (
    <>
      <h3>Your moves so far</h3>
      <div className="gts" role="group" aria-label="Your moves">
        {graded.map(([n, m]) => (
          <button
            key={n}
            type="button"
            className="gt"
            style={{ '--g': GRADE_COLOUR[m.grade] } as CSSProperties}
            aria-current={n === at ? 'step' : undefined}
            aria-label={`${moveLabel(n, m.san)}, ${GRADE_NAME[m.grade]}`}
            data-tip={`${moveLabel(n, m.san)}, ${GRADE_NAME[m.grade]}`}
            onClick={() => onAt(n)}
          >
            <GradeGlyph grade={m.grade} />
          </button>
        ))}
      </div>
    </>
  );
}

/** The moves in rows of two, when the help buttons are not there and the moves get the room (Light and None). */
export function MoveSheet({ state, at, onAt, locked, marks, empty }: { state: PlayState; at: number; onAt: (n: number) => void; locked: boolean; marks: Map<number, Graded> | null; empty: string }) {
  if (state.moves.length === 0) {
    return (
      <div className="sheet" role="group" aria-label="Moves">
        <p className="none">{empty}</p>
      </div>
    );
  }
  const button = (i: number) => {
    const m = state.moves[i];
    const n = i + 1;
    const graded = marks?.get(n);
    if (!m) {
      return null;
    }
    return (
      <button key={`b${String(i)}`} type="button" className="mv" disabled={locked} aria-current={at === n ? 'step' : undefined} aria-label={graded ? `${moveLabel(n, m.san)}, ${GRADE_NAME[graded.grade]}` : undefined} onClick={() => onAt(n)}>
        {m.san}
        {graded && <GradeBadge grade={graded.grade} className="g2" />}
      </button>
    );
  };
  const rows = Array.from({ length: Math.ceil(state.moves.length / 2) }, (_, r) => (
    <li key={r}>
      <span>{String(r + 1)}.</span>
      {button(r * 2)}
      {button(r * 2 + 1)}
    </li>
  ));
  return (
    <div className="sheet" role="group" aria-label="Moves">
      <ol className="rows">{rows}</ol>
    </div>
  );
}

/** The moves of the opening you practise: played ones with a tick, the one you are at in dark, the rest pale. */
export function BookList({ line, at }: { line: string[]; at: number }) {
  const rows: { n: number; white: number; black: number | null }[] = [];
  line.forEach((_, i) => {
    if (i % 2 === 0) {
      rows.push({ n: i / 2 + 1, white: i, black: null });
    } else {
      const row = rows[rows.length - 1];
      if (row) {
        row.black = i;
      }
    }
  });
  const cell = (i: number | null) => {
    if (i === null) {
      return <b className="later" />;
    }
    const state = i < at ? 'done' : i === at ? 'now' : 'later';
    return (
      <b className={state} aria-current={state === 'now' ? 'step' : undefined}>
        {state === 'done' && <Icon name="ok" />}
        {line[i]}
      </b>
    );
  };
  return (
    <ol className="book" aria-label="The line">
      {rows.map((r) => (
        <li key={r.n}>
          <span>{r.n}.</span>
          {cell(r.white)}
          {cell(r.black)}
        </li>
      ))}
    </ol>
  );
}
