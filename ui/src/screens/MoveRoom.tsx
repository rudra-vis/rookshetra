// The room under a move's card (Step 10bm): which moves to go through (Mistakes, All, one kind), for
// whom, those moves as buttons, and the piece drawing in what is left.
import type { CSSProperties, ReactNode } from 'react';
import type { GameReview, ReviewMove } from '../api/client';
import { Art } from '../look/Sprite';
import type { Side } from './cardChoice';
import { GRADES } from './grades';
import { inSet, type Kind, kindWords } from './moveSets';
import { MoveTiles } from './MoveTiles';
import { GradeBadge } from './PlayBoard';

/** How many rows of moves the room asks for, so that a small window scrolls to it instead of losing it. */
const ROWS = 3;

/** How many kinds stand in one row of a wide and of a narrow card; more take two rows. */
const IN_ROW = { wide: 9, narrow: 6 } as const;

interface Props {
  review: GameReview;
  side: Side;
  kind: Kind;
  current: number;
  name: string;
  sides: ReactNode;
  piece: string;
  onKind: (kind: Kind) => void;
  onPress: (move: ReviewMove) => void;
}

export function MoveRoom({ review, side, kind, current, name, sides, piece, onKind, onPress }: Props) {
  const count = (k: Kind) => review.moves.filter((m) => inSet(m, side, k)).length;
  const set = review.moves.filter((m) => inSet(m, side, kind));
  const grades = [...GRADES].reverse().filter((g) => count(g) > 0);
  const chip = (k: Kind, body: ReactNode, label?: string) => (
    <button key={k} type="button" className="rv-kind" aria-pressed={kind === k} aria-label={label} data-tip={label} onClick={() => onKind(k)}>
      {body}
    </button>
  );
  // the columns of the kinds, and the room the head, the kinds and up to three rows of moves need
  const columns = (row: number) => (grades.length > row ? Math.ceil(grades.length / 2) : Math.max(grades.length, 5));
  const need = (row: number) => `${String(94 + (grades.length > row ? 32 : 0) + Math.min(ROWS, Math.ceil(set.length / 4)) * 32)}px`;
  const sizes = { '--n': columns(IN_ROW.wide), '--n-narrow': columns(IN_ROW.narrow), '--need': need(IN_ROW.wide), '--need-narrow': need(IN_ROW.narrow) } as CSSProperties;
  return (
    <div className="rv-room" role="group" aria-label="Go around the game" style={sizes}>
      <div className="rv-jtop">
        <span className="rv-jset">
          {chip(
            'weak',
            <>
              Mistakes <b>{count('weak')}</b>
            </>,
          )}
          {chip(
            'all',
            <>
              All <b>{count('all')}</b>
            </>,
          )}
        </span>
        {sides}
      </div>
      <div className="rv-kinds">
        {grades.map((g) =>
          chip(
            g,
            <>
              <GradeBadge grade={g} />
              <b>{count(g)}</b>
            </>,
            `${String(count(g))} ${kindWords(g, count(g))}`,
          ),
        )}
      </div>
      <MoveTiles moves={set} pairs={side === 'both'} current={current} name={name} wholeCard onPress={onPress} />
      <div className="rv-aroom">
        <Art piece={piece} className="art" />
      </div>
    </div>
  );
}
