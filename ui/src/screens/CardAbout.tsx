// The facts a card says about itself, with its big piece under them (Step 10bi): the cards that
// were mostly empty now say what the position is from, how often it was done, or who is playing.
import type { ReactNode } from 'react';
import { Art } from '../look/Sprite';

export type Row = [name: string, value: ReactNode];

export function CardAbout({ rows }: { rows: Row[] }) {
  return (
    <div className="about-card" role="group" aria-label="About this card">
      <dl>
        {rows.map(([name, value]) => (
          <div key={name}>
            <dt>{name}</dt>
            <dd>{value}</dd>
          </div>
        ))}
      </dl>
    </div>
  );
}

/** The room under the words, where the big piece stands, as on the Review card. */
export function CardPiece({ piece }: { piece: string }) {
  return (
    <div className="room">
      <Art piece={piece} />
    </div>
  );
}
