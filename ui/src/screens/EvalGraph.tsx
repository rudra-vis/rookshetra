import { type CSSProperties, type MouseEvent, useState } from 'react';
import type { EvalPoint, ReviewGrade } from '../api/client';
import { GRADE_COLOUR } from './PlayBoard';

const W = 200;
const H = 60;

/** A dot in a grade's colour: the position after the move, and the move's grade. */
export interface GraphMark {
  position: number;
  grade: ReviewGrade;
}

interface Props {
  points: EvalPoint[];
  /** The position being shown (0 is the start). */
  current: number;
  onSelect: (position: number) => void;
  /** Dots for the user's graded mistakes. */
  marks?: GraphMark[];
  /** Show Black's chance (a game played as Black) instead of White's. */
  flip?: boolean;
  /** The name of the move at a position ("13. Bb5"), for the line over the plot. */
  labelAt?: (position: number) => string;
  /** What the line is about: "Your chance to win" in your own game. */
  title?: string;
}

/** Move numbers for the x axis: every 5th move, and fewer ticks on a short game. */
export function axisTicks(points: number): number[] {
  const moves = Math.floor((points - 1) / 2);
  const step = moves > 10 ? 5 : moves > 4 ? 2 : 1;
  const ticks: number[] = [];
  for (let m = step; m <= moves; m += step) {
    ticks.push(m);
  }
  return ticks;
}

function summary(points: EvalPoint[], flip: boolean, title: string): string {
  const yours = title.startsWith('Your');
  const side = (chance: number) => {
    const mine = flip ? 100 - chance : chance;
    return mine > 56 ? (yours ? 'you are ahead' : 'White is ahead') : mine < 44 ? (yours ? 'you are behind' : 'Black is ahead') : 'the game is level';
  };
  const first = points[0];
  const last = points[points.length - 1];
  if (!first || !last) {
    return 'No chart yet.';
  }
  return `Chart of ${yours ? 'your chance to win' : 'who is winning'}, move by move. At the start ${side(first.white_chance)}; at the end ${side(last.white_chance)}. Press anywhere to go there; dots mark your mistakes.`;
}

/** Your chance to win, move by move, as a line with a dot for each mistake of yours (docs/design/step-10ax: "the line"). `flip` shows Black's chance (a game you played as Black); pointing at it names the move there, and a press jumps to it. */
export function EvalGraph({ points, current, onSelect, marks = [], flip = false, labelAt, title = 'White’s chance to win' }: Props) {
  const [peep, setPeep] = useState<number | null>(null);
  if (points.length < 2) {
    return null;
  }
  const last = points.length - 1;
  const chance = (i: number) => {
    const white = points[i]?.white_chance ?? 50;
    return flip ? 100 - white : white;
  };
  const x = (i: number) => (i / last) * W;
  const y = (c: number) => 5 + ((100 - c) / 100) * (H - 10);
  const line = points.map((_, i) => `${i === 0 ? 'M' : 'L'}${x(i).toFixed(1)} ${y(chance(i)).toFixed(1)}`).join(' ');
  const area = `${line} L${W} ${H} L0 ${H} Z`;
  const at = (e: MouseEvent<HTMLElement>) => {
    const box = e.currentTarget.getBoundingClientRect();
    if (box.width <= 0) {
      return null;
    }
    return Math.round(Math.min(Math.max((e.clientX - box.left) / box.width, 0), 1) * last);
  };
  const shown = peep ?? current;
  const name = labelAt?.(shown) ?? '';
  const pct = (i: number) => `${(i / last) * 100}%`;
  const top = (i: number) => `${(y(chance(i)) / H) * 100}%`;
  return (
    <figure className="chance">
      <div className="gh">
        <span>{title}</span>
        <b>
          {name === '' ? '' : `${name}: `}
          {Math.round(chance(shown))}%
        </b>
      </div>
      {/* the plot takes the click; each dot is also a click target for the same jump */}
      <div
        className="plot"
        onPointerMove={(e) => setPeep(at(e))}
        onPointerLeave={() => setPeep(null)}
        onClick={(e) => {
          const n = at(e);
          if (n !== null) {
            onSelect(n);
          }
        }}
      >
        <svg viewBox={`0 0 ${W} ${H}`} role="img" aria-label={summary(points, flip, title)} preserveAspectRatio="none">
          <line className="half" x1="0" x2={W} y1={H / 2} y2={H / 2} />
          <path className="fill" d={area} />
          <path className="line" d={line} />
          {peep !== null && <line className="peep" x1={x(peep)} x2={x(peep)} y1="0" y2={H} />}
          <line className="now" data-testid="graph-now" data-position={current} x1={x(current)} x2={x(current)} y1="0" y2={H} />
        </svg>
        <span className="spot" style={{ left: pct(current), top: top(current) }} aria-hidden="true" />
        {marks.map((m) => {
          const point = points[m.position];
          return point ? (
            <button
              key={`m${m.position}`}
              type="button"
              className="slip graph-bad"
              data-grade={m.grade}
              data-position={m.position}
              style={{ left: pct(m.position), top: top(m.position), '--g': GRADE_COLOUR[m.grade] } as CSSProperties}
              aria-label={`Your ${m.grade}, after ${m.position} ${m.position === 1 ? 'move' : 'moves'}: go to it`}
              data-tip={`Your ${m.grade}: ${point.hover}`}
              onClick={(e) => {
                e.stopPropagation();
                onSelect(m.position);
              }}
            />
          ) : null;
        })}
      </div>
      <div className="ticks graph-axis" aria-hidden="true">
        {axisTicks(points.length).map((m) => (
          <span key={m} style={{ left: pct(m * 2) }}>
            {m}
          </span>
        ))}
      </div>
    </figure>
  );
}
