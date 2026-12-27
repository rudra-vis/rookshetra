// The box under the moves on the first card (Step 10bm): the move pointed at, or the move the game
// turned on. It says only what the app has: the grade, the time, the chance, the engine's move and
// the card's own reason. Its lines are the preview's (Step 10bo).
import type { GameReview, ReviewMove } from '../api/client';
import { moveName } from './CardInfo';
import { durationWords } from './cardFacts';
import { GRADE_NAME, isMistake } from './grades';
import { changeOf, chancesOf, isCalm, moveTimes, turnWords } from './moveSets';
import { GradeBadge } from './PlayBoard';

/** Yours whoever moved, as on the card and the chart (Step 10br); White's in a game without a "you". */
function whose(review: GameReview): string {
  return !review.game.study && review.game.my_color !== null ? 'Your chance to win' : 'White’s chance to win';
}

/** "Your chance to win 96% → 44% (−52). Better: Qd3", or "Your chance to win 53%, no real change" with the graph's number. */
function Chance({ review, move }: { review: GameReview; move: ReviewMove }) {
  const card = move.explanation;
  const weak = move.grade !== null && isMistake(move.grade);
  const calm = isCalm(review, move);
  const change = changeOf(review, move);
  if (change === null) {
    return null;
  }
  if (calm && !weak) {
    const now = chancesOf(review, move) ?? change;
    return <p>{`${whose(review)} ${String(Math.round(now.after))}%, no real change`}</p>;
  }
  const before = Math.round(change.before);
  const after = Math.round(change.after);
  const step = after - before;
  // under 2 points the card names no better move, so neither does the box; a mate keeps its own
  const better = weak ? (card !== null && card.fix === null ? null : (move.better?.san ?? null)) : (card?.little?.san ?? null);
  return (
    <p>
      {`${whose(review)} ${String(before)}% → ${String(after)}%`}
      {step !== 0 && (
        <>
          {' '}
          <b>{`(${step > 0 ? '+' : '−'}${String(Math.abs(step))})`}</b>
        </>
      )}
      {better !== null && (
        <>
          . Better: <b>{better}</b>
        </>
      )}
    </p>
  );
}

/** The one sentence under the chance: why the better move was a little better, that a mate is only slower, the card's main sentence, or where the game stands. */
function reasonOf(move: ReviewMove): string | null {
  const card = move.explanation;
  if (card === null) {
    return null;
  }
  if (card.little !== null) {
    return card.little.why;
  }
  if (card.note !== null && card.score.includes('mate')) {
    return card.note;
  }
  return card.main ?? card.situation;
}

interface Props {
  review: GameReview;
  /** The move to tell about, or `null` for the hint. */
  move: ReviewMove | null;
  /** Set when the box stands for the turning point: whether the loser stood level before it. */
  turning: { wasLevel: boolean; onShow: () => void } | null;
  /** What the box says with no move, or `null` for no box. */
  hint: string | null;
}

export function MoveBox({ review, move, turning, hint }: Props) {
  if (move === null) {
    return hint === null ? null : (
      <div className="rv-box" data-testid="rv-box">
        <p className="rv-q">{hint}</p>
      </div>
    );
  }
  const took = moveTimes(review).get(move.ply);
  const reason = reasonOf(move);
  return (
    <div className="rv-box" data-testid="rv-box">
      <div className="rv-l1">
        {move.grade !== null && <GradeBadge grade={move.grade} />}
        <span>{moveName(move)}</span>
        {turning === null ? (
          <span className="rv-r">
            {[move.grade === null ? null : GRADE_NAME[move.grade], took === undefined ? null : durationWords(took)].filter(Boolean).join(' · ')}
          </span>
        ) : (
          <>
            <span className="rv-turn">{turnWords(turning.wasLevel, isCalm(review, move))}</span>
            <button type="button" className="btn rv-show" aria-label={`Show me move ${String(move.number)}`} onClick={turning.onShow}>
              Show me
            </button>
          </>
        )}
      </div>
      <Chance review={review} move={move} />
      {reason !== null && <p className="rv-q">{reason}</p>}
    </div>
  );
}
