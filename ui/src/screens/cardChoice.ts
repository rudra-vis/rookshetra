// What the card of an opened game shows (Step 10bg): whose moves, and which rows. One choice for
// own games and one for study games, kept in the webview's store so it holds after a restart.
import { useCallback, useState } from 'react';
import type { GameSummary } from '../api/client';

/** A colour, or both: whose moves the squares, the big button, the [ ] keys and the graph dots follow. */
export type Side = 'both' | 'white' | 'black';

/** "You" and "Them" in your own games, "White" and "Black" in a study game, "Both" in either. */
export type SideChoice = 'me' | 'opp' | Side;

export type CardKind = 'own' | 'study';

export const SWITCHES = [
  ['number', 'Number of moves'],
  ['grades', 'Grade counts'],
  ['time', 'Time used'],
  ['opening', 'Opening'],
  ['turning', 'Turning point'],
] as const;

export type CardShows = Record<(typeof SWITCHES)[number][0], boolean>;

export interface CardChoice {
  side: SideChoice;
  shows: CardShows;
}

export const SIDES: Record<CardKind, readonly (readonly [SideChoice, string])[]> = {
  own: [
    ['me', 'You'],
    ['opp', 'Them'],
    ['both', 'Both'],
  ],
  study: [
    ['white', 'White'],
    ['black', 'Black'],
    ['both', 'Both'],
  ],
};

/**
 * The usual card: your own moves (a study game has no "you": both), and every row but the number of
 * moves, which the heading of the other tab says already (Step 10bo, as in the preview).
 */
export function usualChoice(kind: CardKind): CardChoice {
  const shows = Object.fromEntries(SWITCHES.map(([key]) => [key, key !== 'number'])) as CardShows;
  return { side: kind === 'own' ? 'me' : 'both', shows };
}

const storeKey = (kind: CardKind) => `chess-coach.card.${kind}`;

/** The choice that was kept; anything that cannot be read is the usual. */
export function readChoice(kind: CardKind): CardChoice {
  const choice = usualChoice(kind);
  try {
    const kept = JSON.parse(window.localStorage.getItem(storeKey(kind)) ?? '{}') as { side?: unknown; shows?: Record<string, unknown> };
    const side = SIDES[kind].find(([id]) => id === kept.side);
    if (side) {
      choice.side = side[0];
    }
    for (const [key] of SWITCHES) {
      const on = kept.shows?.[key];
      if (typeof on === 'boolean') {
        choice.shows[key] = on;
      }
    }
  } catch {
    // a blocked store or broken text: the usual
  }
  return choice;
}

export function saveChoice(kind: CardKind, choice: CardChoice): void {
  try {
    window.localStorage.setItem(storeKey(kind), JSON.stringify(choice));
  } catch {
    // the choice just is not remembered
  }
}

export function useCardChoice(kind: CardKind): [CardChoice, (next: CardChoice) => void] {
  const [choice, setChoice] = useState(() => readChoice(kind));
  const choose = useCallback(
    (next: CardChoice) => {
      setChoice(next);
      saveChoice(kind, next);
    },
    [kind],
  );
  return [choice, choose];
}

/** The colour the choice means in this game. With no colour known there is no "me": both sides. */
export function sideColour(game: GameSummary, choice: SideChoice): Side {
  if (choice === 'white' || choice === 'black' || choice === 'both') {
    return game.study || game.my_color === null ? choice : 'both';
  }
  if (game.study || game.my_color === null) {
    return 'both';
  }
  const mine = game.my_color === 'black' ? 'black' : 'white';
  return choice === 'me' ? mine : mine === 'white' ? 'black' : 'white';
}
