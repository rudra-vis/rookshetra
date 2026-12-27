/** The colour theme and the soft colour of the open place, both set on <html> (Step 10ax). */

export type Theme = 'system' | 'dark' | 'light';

/** "dark" and "light" are set on <html>; "system" takes the attribute away so the computer decides. */
export function applyTheme(theme: string): void {
  const root = document.documentElement;
  if (theme === 'dark' || theme === 'light') {
    root.dataset.theme = theme;
  } else {
    delete root.dataset.theme;
  }
}

/** The places that have their own soft colour; every other place is cream. */
export type Part = 'today' | 'games' | 'play' | 'puzzles' | 'openings' | 'progress' | 'settings';

/** Which place an address belongs to: a review is part of Games, a drill part of Openings. */
export function partOf(pathname: string): Part {
  const first = pathname.split('/')[1] ?? '';
  switch (first) {
    case 'games':
      return 'games';
    case 'play':
      return 'play';
    case 'puzzles':
    case 'practice':
      return 'puzzles';
    case 'openings':
    case 'drill':
    case 'learn':
      return 'openings';
    case 'dashboard':
      return 'progress';
    case 'settings':
    case 'about':
      return 'settings';
    default:
      return 'today';
  }
}

export function applyPart(part: Part): void {
  document.documentElement.dataset.part = part;
}
