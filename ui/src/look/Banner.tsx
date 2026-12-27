/**
 * The Rookshetra banner (Step 10bs, docs/design/name-and-logo): white rook on a black cloth, hung from
 * a pole. It stands on pink and nowhere else, and it is shown when something was won: a game by
 * checkmate, the day's training, a puzzle. It rolls out once and then hangs still.
 */
function Cloth() {
  return (
    <g transform="translate(256 260) scale(0.94) translate(-256 -262)">
      <path d="M126 92 H386 V462 L256 410 L126 462 Z" fill="none" stroke="#fffaf2" strokeWidth="26" strokeLinejoin="round" />
      <path d="M126 92 H386 V462 L256 410 L126 462 Z" fill="#231b15" />
      <path
        fill="#fffaf2"
        transform="translate(122.88 72.8) scale(0.52)"
        d="M89 410 Q82 410 82 403 V383 Q82 376 89 376 C153.4 376 184 330.7 184 230 V196.4 H143 Q136 196.4 136 189.4 V107 Q136 100 143 100 H177 Q184 100 184 107 V146 H232 V107 Q232 100 239 100 H273 Q280 100 280 107 V146 H328 V107 Q328 100 335 100 H369 Q376 100 376 107 V189.4 Q376 196.4 369 196.4 H328 V230 C328 330.7 358.6 376 423 376 Q430 376 430 383 V403 Q430 410 423 410 Z"
      />
      <path fill="#fffaf2" d="M148 302h43.2v43.2H148zM234.4 302h43.2v43.2h-43.2zM320.8 302H364v43.2h-43.2zM191.2 345.2h43.2v43.2h-43.2zM277.6 345.2h43.2v43.2h-43.2z" />
      <rect x="82" y="66" width="348" height="32" rx="16" fill="#fffaf2" />
    </g>
  );
}

/** The banner on its own, for a card that is pink itself. */
export function Banner() {
  return (
    <svg className="banner" viewBox="84 68 344 400" aria-hidden="true" data-testid="banner">
      <Cloth />
    </svg>
  );
}

/** The banner on its own pink tile, for the corner of a card of another colour. */
export function BannerTile() {
  return (
    <svg className="banner-tile" viewBox="0 0 512 512" aria-hidden="true" data-testid="banner">
      <rect width="512" height="512" rx="116" fill="#f4c4ba" />
      <g className="cloth">
        <Cloth />
      </g>
    </svg>
  );
}
