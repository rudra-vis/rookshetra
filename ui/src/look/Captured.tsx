import { PIECES, type Taken, takenWords } from './captured';

/**
 * The pieces a player has taken, beside the name, and the lead in points of the one who is ahead
 * (Step 10bq). Nothing taken and no lead: an empty strip, so that on a phone, where it has a line of
 * its own, the first capture does not push the board down.
 */
export function Captured({ side, taken }: { side: 'w' | 'b'; taken: Taken }) {
  const theirs = side === 'w' ? 'b' : 'w';
  const lead = side === 'w' ? taken.lead : -taken.lead;
  const groups = PIECES.filter((p) => taken[theirs][p] > 0);
  if (groups.length === 0 && lead <= 0) {
    return <span className="taken" aria-hidden="true" />;
  }
  const words = takenWords(taken[theirs]);
  const said = [words === '' ? '' : `Taken: ${words}.`, lead > 0 ? `${String(lead)} ahead.` : ''].filter(Boolean).join(' ');
  return (
    <span className="taken" role="img" aria-label={said} data-tip={`${said}${lead > 0 ? ' A pawn counts 1, a knight or bishop 3, a rook 5, a queen 9.' : ''}`} data-testid={`taken-${side}`}>
      {groups.map((p) => (
        <span key={p} className="tk-g">
          {Array.from({ length: taken[theirs][p] }, (_, i) => (
            <svg key={i} className={`tk-${theirs}`} viewBox="0 0 40 40" aria-hidden="true">
              <use href={`#pc-${theirs}${p}`} />
            </svg>
          ))}
        </span>
      ))}
      {lead > 0 && <b className="tk-n">+{lead}</b>}
    </span>
  );
}
