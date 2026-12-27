// What the card of an endgame drill says (Step 10bs): before the first move the task, the game it comes
// from and what went wrong there; then how the position stands and the last move; and all the time
// what to do here, in at most three steps that show themselves on the board.
import type { BoardPicture, DrillState, PlayCard, Sentence } from '../api/client';
import { Shows } from '../look/Shows';
import type { Row } from './CardAbout';
import { GRADE_NAME } from './grades';
import { GradeBadge } from './PlayBoard';

interface Said {
  onShow: (picture: BoardPicture | null) => void;
}

/** One sentence, with its picture on the board while it is pointed at. */
function Line({ said, onShow }: { said: Sentence } & Said) {
  return (
    <Shows picture={said.show} onShow={onShow}>
      {said.text}
    </Shows>
  );
}

/** Where the drill comes from, and what went wrong there (or how it went). */
export function DrillFrom({ drill, onShow }: { drill: DrillState } & Said) {
  if (drill.from === null) {
    return drill.wrong ? <Line said={drill.wrong} onShow={onShow} /> : drill.card.then;
  }
  return (
    <>
      {`From your game ${drill.from}. `}
      {drill.wrong ? <Line said={drill.wrong} onShow={onShow} /> : drill.card.then?.replace(/^In your game you /, 'You ')}
    </>
  );
}

/** "You have a bishop more. Your chance is 93%." */
export function standingLine(drill: DrillState): string {
  const chance = drill.standing?.chance;
  return `${drill.balance}${chance == null ? '' : ` Your chance is ${String(chance)}%.`}`;
}

/** The facts under the plan, before the first move. */
export function drillRows(drill: DrillState): Row[] {
  return [
    ['Now', standingLine(drill)],
    ['It counts', drill.card.converted.replace(/^Converted means /, 'when ')],
  ];
}

/** What to do in this position. */
export function DrillPlan({ drill, onShow }: { drill: DrillState } & Said) {
  if (drill.plan.length === 0) {
    return null;
  }
  return (
    <section aria-label="What to do">
      <h3>What to do</h3>
      <ol className="plan">
        {drill.plan.map((step) => (
          <li key={step.text}>
            <Line said={step} onShow={onShow} />
          </li>
        ))}
      </ol>
    </section>
  );
}

/** The move that let the result go, with the way back to it. */
export function DrillSlipNote({ drill, busy, onBack, onShow }: { drill: DrillState; busy: boolean; onBack: () => void } & Said) {
  const slip = drill.slip;
  if (slip === null) {
    return null;
  }
  return (
    <div className="slip" role="status">
      <p>
        <Line said={slip.said} onShow={onShow} />
      </p>
      {slip.again && (
        <button type="button" className="btn" disabled={busy} onClick={onBack}>
          Try that move again
        </button>
      )}
    </div>
  );
}

/** Whether the slip is the move just played: then its note says all there is to say about it. */
export function justSlipped(drill: DrillState, card: PlayCard): boolean {
  return drill.slip?.said.text.startsWith(`${card.number} ${card.san} `) ?? false;
}

/** The player's last move with its grade: small, because the card's heading says how the drill stands. */
export function DrillMove({ card, onShow }: { card: PlayCard } & Said) {
  return (
    <section className="lastm" aria-label="Your last move">
      <h3>
        <GradeBadge grade={card.grade} /> {card.number} {card.san} · {GRADE_NAME[card.grade]}
      </h3>
      <p>
        {card.said.length === 0
          ? card.words
          : card.said.map((s, i) => (
              <span key={s.text}>
                {i > 0 && ' '}
                <Line said={s} onShow={onShow} />
              </span>
            ))}
      </p>
    </section>
  );
}
