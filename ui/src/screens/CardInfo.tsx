// The names of moves, and the group in the three-dot menu that chooses what the card of an opened
// game shows (Step 10bg; the rows stand on the Stats tab since Step 10bm).
import type { GameReview, ReviewMove } from '../api/client';
import { Switch } from '../look/Pop';
import { type CardChoice, type CardKind, type Side, SIDES, SWITCHES, usualChoice } from './cardChoice';

export function moveName(m: ReviewMove): string {
  return `${m.number}${m.color === 'white' ? '.' : '...'} ${m.san}`;
}

/** Is this move one of the chosen side's? */
export function counts(m: ReviewMove, side: Side): boolean {
  return side === 'both' || m.color === side;
}

/** The group "What this card shows" of the three-dot menu; it stays open while its switches are pressed. */
export function CardMenu({ review, choice, onChoose }: { review: GameReview; choice: CardChoice; onChoose: (next: CardChoice) => void }) {
  const kind: CardKind = review.game.study || review.game.my_color === null ? 'study' : 'own';
  const sides = SIDES[kind];
  return (
    <div className="choices" role="group" aria-label="What this card shows">
      <h3>What this card shows</h3>
      <div className="pair" role="group" aria-label="Moves of">
        <span aria-hidden="true">Moves of</span>
        {sides.map(([id, name]) => (
          <button key={id} type="button" aria-pressed={choice.side === id} onClick={() => onChoose({ ...choice, side: id })}>
            {name}
          </button>
        ))}
      </div>
      {SWITCHES.map(([key, name]) => (
        <Switch key={key} name={name} on={choice.shows[key]} onToggle={() => onChoose({ ...choice, shows: { ...choice.shows, [key]: !choice.shows[key] } })} />
      ))}
      {!review.analysed && <p>Grade counts and the turning point need analysis.</p>}
      <p>Number, opening, time and grade counts are on the Stats tab of the first card (the Home key).</p>
      <button type="button" className="btn quiet" onClick={() => onChoose(usualChoice(kind))}>
        Back to the usual
      </button>
    </div>
  );
}
