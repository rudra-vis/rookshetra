import type { GameReview, TurningPoint } from '../api/client';

/** "3... a6, your move. After it, or after the reply to it, you never got back to an even game." */
function turnedSentence(turn: TurningPoint, mine: string | null): string {
  const move = `${turn.number}${turn.color === 'white' ? '.' : '...'} ${turn.san}`;
  const side = turn.color === 'white' ? 'White' : 'Black';
  const [whose, who] = mine === null ? [`${side}’s move`, side] : turn.color === mine ? ['your move', 'you'] : ['their move', 'they'];
  // the position right after the move may still look even until it is answered
  return `${move}, ${whose}. After it, or after the reply to it, ${who} never got back to an even game.`;
}

/** Why your weak moves went wrong, and the move the game turned on (Step 10an). */
export function ReviewWhy({ review }: { review: GameReview }) {
  const { why, turning_point: turn } = review;
  return (
    <>
      {why && (
        <section className="why-panel" aria-labelledby="why-title">
          <h2 id="why-title">Why it went wrong</h2>
          {why.length === 0 ? (
            <p className="help">None of your moves was graded Inaccuracy or worse.</p>
          ) : (
            <>
              <ul className="why-list" aria-label="Reasons">
                {why.map((r) => (
                  <li key={r.reason}>
                    <span>{r.label}</span>
                    <span className="why-count">{r.count}</span>
                  </li>
                ))}
              </ul>
              <p className="help">Your moves graded Inaccuracy or worse, one reason each.</p>
            </>
          )}
        </section>
      )}
      {turn && (
        <p className="turning-point">
          <strong>Turning point: move {turn.number}</strong>
          <span className="help">{turnedSentence(turn, review.game.study ? null : review.game.my_color)}</span>
        </p>
      )}
    </>
  );
}
