// A button for each move, its number in a darker end and the move beside it, coloured by grade
// (Step 10bm). Three sizes: the largest that fits without scrolling; past that the list scrolls.
import { type CSSProperties, useLayoutEffect, useRef } from 'react';
import type { ReviewMove } from '../api/client';
import { moveName } from './CardInfo';
import { GRADE_NAME } from './grades';
import { MARKS, suffixed } from './moveSets';
import { GRADE_COLOUR } from './PlayBoard';

const SIZES = ['big', 'mid', 'small'] as const;

/** A longer move is set narrower, so it is never cut; eight letters and more ("exd8=Q+?") are smaller too. */
function narrow(m: ReviewMove): string {
  const n = suffixed(m).length;
  return n > 7 ? ' n4' : n > 6 ? ' n3' : n > 5 ? ' n2' : n > 4 ? ' n1' : '';
}

/** The move and its mark; the cross of a miss is drawn small, at the letters' size it is the loudest mark of all. */
function Written({ move }: { move: ReviewMove }) {
  return move.grade === 'miss' ? (
    <>
      {move.san}
      <small>{MARKS.miss}</small>
    </>
  ) : (
    suffixed(move)
  );
}

const colour = (m: ReviewMove) => (m.grade === null ? undefined : ({ '--g': GRADE_COLOUR[m.grade] } as CSSProperties));

const label = (m: ReviewMove) => (m.grade === null ? moveName(m) : `${moveName(m)}, ${GRADE_NAME[m.grade]}`);

interface Props {
  moves: ReviewMove[];
  /** Both sides: the number once, then White's move and Black's. */
  pairs: boolean;
  /** The half-move shown on the board, marked in the list. */
  current?: number | null;
  /** The half-move the game turned on, marked on the first card. */
  turn?: number | null;
  /** The group's name: "Your moves". */
  name: string;
  /** Sizes are only as large as leave the whole card without scrolling (inside a move). */
  wholeCard?: boolean;
  onPress: (move: ReviewMove) => void;
}

export function MoveTiles({ moves, pairs, current = null, turn = null, name, wholeCard = false, onPress }: Props) {
  const list = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const el = list.current;
    const card = el?.closest('.in');
    if (!el || !card) {
      return undefined;
    }
    const fit = () => {
      for (const size of SIZES) {
        el.dataset.size = size;
        if (el.scrollHeight <= el.clientHeight + 1 && (!wholeCard || size === 'small' || card.scrollHeight <= card.clientHeight + 1)) {
          break;
        }
      }
      // the marked move in the middle of the list, when it is out of sight
      const mark = el.querySelector('[aria-current]');
      if (mark) {
        const a = mark.getBoundingClientRect();
        const b = el.getBoundingClientRect();
        if (a.top < b.top || a.bottom > b.bottom) {
          el.scrollTop += a.top - b.top - b.height / 2 + a.height / 2;
        }
      }
    };
    fit();
    if (typeof ResizeObserver === 'undefined') {
      return undefined;
    }
    const watch = new ResizeObserver(fit);
    watch.observe(card);
    return () => watch.disconnect();
  });

  if (moves.length === 0) {
    return <p className="rv-none">No moves here.</p>;
  }

  const mark = (m: ReviewMove) => ({ 'data-tile': m.ply, 'data-turn': turn === m.ply ? 'yes' : undefined, 'aria-current': current === m.ply ? ('step' as const) : undefined });
  const press = (m: ReviewMove) => () => onPress(m);

  if (pairs) {
    const numbers = [...new Set(moves.map((m) => m.number))];
    return (
      <div ref={list} className="rv-tiles pairs" role="group" aria-label={name} data-tiles="">
        {numbers.map((n) => (
          <div key={n} className="rv-pair">
            <i>{n}</i>
            {(['white', 'black'] as const).map((side) => {
              const m = moves.find((x) => x.number === n && x.color === side);
              return m ? (
                <button key={side} type="button" className={`rv-half${narrow(m)}`} style={colour(m)} {...mark(m)} onClick={press(m)}>
                  <span aria-hidden="true">
                    <Written move={m} />
                  </span>
                  <span className="visually-hidden">{label(m)}</span>
                </button>
              ) : (
                <span key={side} className="rv-half no" />
              );
            })}
          </div>
        ))}
      </div>
    );
  }
  return (
    <div ref={list} className="rv-tiles" role="group" aria-label={name} data-tiles="">
      {moves.map((m) => (
        <button key={m.ply} type="button" className={`rv-tile${narrow(m)}`} style={colour(m)} {...mark(m)} onClick={press(m)}>
          <i aria-hidden="true">{m.number}</i>
          <span aria-hidden="true">
            <Written move={m} />
          </span>
          <span className="visually-hidden">{label(m)}</span>
        </button>
      ))}
    </div>
  );
}
