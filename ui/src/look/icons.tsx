import type { ReactElement } from 'react';

// Small drawn icons, one stroke, 24 x 24 (the shapes of docs/design/step-10ax). Colour is the text
// colour, so an icon is never the only signal: every button that has one also has words.
const PATHS: Record<string, ReactElement> = {
  today: (
    <>
      <rect x="3.5" y="3.5" width="17" height="17" rx="3" />
      <path d="M12 3.5v17M3.5 12h17" />
      <path d="M12 3.5h5.5a3 3 0 0 1 3 3V12H12zM3.5 12H12v8.500H6.500a3 3 0 0 1-3-3z" fill="currentColor" stroke="none" />
    </>
  ),
  games: (
    <>
      <path d="M10 6h10M10 12h10M10 18h10" />
      <rect x="3.5" y="4.5" width="3" height="3" />
      <rect x="3.5" y="10.5" width="3" height="3" />
      <rect x="3.5" y="16.5" width="3" height="3" />
    </>
  ),
  play: (
    <>
      <circle cx="12" cy="6.5" r="3" />
      <path d="M9 10.5h6M10.5 10.5c0 3.500-1 5.500-3 7.500h9c-2-2-3-4-3-7.500M6.5 20.5h11" />
    </>
  ),
  puzzles: <path d="M9.500 5.500a2.200 2.200 0 1 1 4.400 0V7H18v4.300h-1.300a2.200 2.200 0 1 0 0 4.400H18V20H5v-4.300h1.200a2.200 2.200 0 1 0 0-4.400H5V7h4.500z" />,
  openings: <path d="M12 6.500C9.800 5 7 4.600 3.500 5v13c3.500-.4 6.300 0 8.500 1.500 2.200-1.500 5-1.900 8.500-1.500V5C17 4.600 14.200 5 12 6.500zM12 6.500v13" />,
  progress: <path d="M4 4v16h16M8 15.500l3.500-4.500 3 2.500L20 7" />,
  settings: (
    <>
      <path d="M4 8h8M18 8h2M4 16h2M12 16h8" />
      <circle cx="15" cy="8" r="2.600" />
      <circle cx="9" cy="16" r="2.600" />
    </>
  ),
  ask: (
    <>
      <circle cx="12" cy="12" r="8.8" />
      <path d="M9.500 9.600a2.500 2.500 0 1 1 3.700 2.200c-.8.500-1.200 1-1.200 1.900M12 16.700v.1" />
    </>
  ),
  down: <path d="M6.500 9.500L12 15l5.500-5.500" />,
  ok: <path d="M5 12.500l4.500 4.500L19 7.500" />,
  close: <path d="M6 6l12 12M18 6L6 18" />,
  left: <path d="M14.500 6L8.500 12l6 6" />,
  right: <path d="M9.500 6l6 6-6 6" />,
  list: <path d="M5 7h14M5 12h14M5 17h14" />,
  eye: (
    <>
      <path d="M2.500 12S6 5.500 12 5.500 21.500 12 21.500 12 18 18.500 12 18.500 2.500 12 2.500 12z" />
      <circle cx="12" cy="12" r="2.800" />
    </>
  ),
  hint: (
    <>
      <path d="M9.500 17.500h5M10.500 20.500h3" />
      <path d="M12 3.500a6 6 0 0 0-3.800 10.600c.8.700 1.300 1.500 1.300 2.400v1h5v-1c0-.9.5-1.700 1.300-2.400A6 6 0 0 0 12 3.500z" />
    </>
  ),
  threats: (
    <>
      <circle cx="12" cy="12" r="6.500" />
      <path d="M12 2.500v5M12 16.500v5M2.500 12h5M16.500 12h5" />
    </>
  ),
  map: (
    <>
      <rect x="3.5" y="3.5" width="7.500" height="7.500" rx="1.500" fill="currentColor" />
      <rect x="13" y="3.5" width="7.500" height="7.500" rx="1.500" />
      <rect x="3.5" y="13" width="7.500" height="7.500" rx="1.500" />
      <rect x="13" y="13" width="7.500" height="7.500" rx="1.500" fill="currentColor" />
    </>
  ),
  control: (
    <>
      <path d="M12 3.500l7 2.600v5.400c0 4.300-2.900 7.500-7 9-4.100-1.500-7-4.700-7-9V6.100z" />
      <path d="M12 3.500v17" />
    </>
  ),
  explore: <path d="M14 4.500h5.500V10M19.500 4.500L11 13M17.500 14v4a1.500 1.500 0 0 1-1.500 1.500H6A1.500 1.500 0 0 1 4.500 18V8A1.500 1.500 0 0 1 6 6.500h4" />,
  undo: (
    <>
      <path d="M8.500 5.500L4.500 9.500l4 4" />
      <path d="M4.500 9.500H14a5 5 0 0 1 0 10h-3" />
    </>
  ),
  pause: <path d="M9 6v12M15 6v12" />,
  go: <path d="M8 5.500v13l10.500-6.500z" />,
  flag: <path d="M6 21V4.500M6 5c4-2 7.500 2 12.500 0v9C13.500 16 10 12 6 14" />,
  clock: (
    <>
      <circle cx="12" cy="12" r="8.500" />
      <path d="M12 7v5l3.500 2" />
    </>
  ),
  book: <path d="M12 6.500C9.800 5 7 4.600 3.500 5v13c3.500-.4 6.300 0 8.500 1.500 2.200-1.500 5-1.900 8.500-1.500V5C17 4.600 14.200 5 12 6.500zM12 6.500v13" />,
  save: <path d="M12 4v11M7.500 11l4.500 4.500L16.500 11M5 19.500h14" />,
  bin: <path d="M4.500 7h15M9.500 7V4.500h5V7M6.500 7l1 12.500h9l1-12.500M10.200 10.500v5.500M13.800 10.500v5.500" />,
  bolt: <path d="M13 3L5.500 13.500H11L10 21l8-11h-5.800z" />,
  bar: (
    <>
      <rect x="8.500" y="3.500" width="7" height="17" rx="2" />
      <path d="M8.500 11h7v7.500a2 2 0 0 1-2 2h-3a2 2 0 0 1-2-2z" fill="currentColor" stroke="none" />
    </>
  ),
  card: (
    <>
      <rect x="4" y="4.500" width="16" height="15" rx="3" />
      <path d="M8 9.500h5M8 13.500h8" />
    </>
  ),
  more: <path d="M6 12h.01M12 12h.01M18 12h.01" strokeWidth="3.200" />,
  find: (
    <>
      <circle cx="11" cy="11" r="6.200" />
      <path d="M15.800 15.800L20 20" />
    </>
  ),
  board: (
    <>
      <rect x="3.5" y="3.5" width="17" height="17" rx="2.500" />
      <path d="M12 3.500v17M3.500 12h17" />
    </>
  ),
  type: (
    <>
      <rect x="3" y="6.500" width="18" height="11" rx="2.500" />
      <path d="M7 10.500h.01M11 10.500h.01M15 10.500h.01M8 14h8" />
    </>
  ),
  up: <path d="M12 19V5.500M6 11l6-5.500L18 11" />,
  drop: <path d="M12 5v13.500M6 13l6 5.500L18 13" />,
  table: <path d="M4 6h16M4 12h16M4 18h10" />,
  fire: <path d="M12 3.500c.6 3.400 5 5 5 9.700a5 5 0 0 1-10 0c0-1.900.9-3.100 2-4 .1 1.400.7 2.200 1.500 2.500C10.200 8.800 10.700 5.700 12 3.500z" />,
  star: <path d="M12 3.600l2.600 5.300 5.800.8-4.200 4.100 1 5.800-5.200-2.700-5.200 2.700 1-5.800-4.200-4.100 5.800-.8z" />,
  filter: <path d="M4 7h16M7 12h10M10 17h4" />,
  sort: <path d="M8 5v14M4.500 15.500L8 19l3.500-3.500M16 19V5M12.500 8.500L16 5l3.500 3.500" />,
  again: <path d="M19 12a7 7 0 1 1-2.050-4.950M18 3.500v4.500h-4.500" />,
  folder: <path d="M3.500 7a1.500 1.500 0 0 1 1.500-1.500h4l2 2.500h8A1.500 1.500 0 0 1 20.500 9.500V17a1.500 1.500 0 0 1-1.500 1.500H5A1.500 1.500 0 0 1 3.500 17z" />,
};

export type IconName = keyof typeof PATHS;

/** A drawn icon; hidden from screen readers because its button has words. */
export function Icon({ name, className = 'i' }: { name: IconName; className?: string }) {
  return (
    <svg className={className} viewBox="0 0 24 24" aria-hidden="true">
      {PATHS[name]}
    </svg>
  );
}
