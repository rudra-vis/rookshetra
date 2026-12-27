import symbols from './pieces-symbols.txt?raw';

/**
 * The twelve pieces as <symbol>s, drawn once, for the big pieces on the soft squares and for
 * `<use href="#pc-wk">` anywhere else. White pieces fill with `--fill`, black ones carry a thin edge
 * in `--piece-edge` (pieces-with-edge.svg, from the cm-chessboard set, CC BY-SA 3.0; never the
 * Staunty set, whose licence is non-commercial).
 */
export function PieceSprite() {
  return (
    <svg width="0" height="0" style={{ position: 'absolute' }} aria-hidden="true" focusable="false" dangerouslySetInnerHTML={{ __html: symbols }} />
  );
}

/** A big piece standing in a corner of a soft square or card. `piece` is 'wk', 'bn' and so on. */
export function Art({ piece, className = 'art' }: { piece: string; className?: string }) {
  return (
    <svg className={className} viewBox="0 0 40 40" aria-hidden="true">
      <use href={`#pc-${piece}`} />
    </svg>
  );
}
