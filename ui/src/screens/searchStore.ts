import { useSyncExternalStore } from 'react';

/**
 * The words in the Games search bar (Step 10i). They live here, not in a screen, so they survive
 * a trip to a review and back inside one run; nothing is saved, so a restart starts empty.
 */
interface SearchState {
  readonly text: string;
  /** Goes up each time something outside the bar (Find similar) fills it: the bar then takes focus. */
  readonly focus: number;
}

let state: SearchState = { text: '', focus: 0 };
let focusWanted = false;
const listeners = new Set<() => void>();

function emit(next: SearchState): void {
  state = next;
  listeners.forEach((l) => l());
}

export function getSearchText(): string {
  return state.text;
}

/** Types into the bar. `focus` also asks the bar to take the cursor (used by Find similar). */
export function setSearchText(text: string, options: { focus?: boolean } = {}): void {
  focusWanted = focusWanted || options.focus === true;
  emit({ text, focus: options.focus === true ? state.focus + 1 : state.focus });
}

/** True once after a request to focus the bar (Find similar); a later visit to Games must not steal focus again. */
export function takeFocusRequest(): boolean {
  const wanted = focusWanted;
  focusWanted = false;
  return wanted;
}

/** The text without the words that pick the view ("study", "study games", "my games", "engine games", "vs engine"). */
export function withoutViewWords(text: string): string {
  return text
    .replace(/\b(?:study|my|engine)\s+games?\b/gi, ' ')
    .replace(/\bvs\s+engine\b/gi, ' ')
    .replace(/\b(?:study|engine)\b/gi, ' ')
    .replace(/\s+/g, ' ')
    .trim();
}

/** Empties the bar. Tests call it between cases. */
export function resetSearch(): void {
  focusWanted = false;
  emit({ text: '', focus: 0 });
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

export function useSearchState(): SearchState {
  return useSyncExternalStore(subscribe, () => state);
}

/** What "Find similar games" needs from a card or a review header. */
export interface SimilarSource {
  opening_family: string | null;
  my_color: string | null;
  speed: string;
}

/** The words of "Find similar games": same opening family, same colour, same speed (whichever are known). */
export function similarWords(game: SimilarSource): string {
  const words: string[] = [];
  if (game.opening_family !== null && game.opening_family.trim() !== '') {
    words.push(game.opening_family.trim());
  }
  if (game.my_color === 'white' || game.my_color === 'black') {
    words.push(game.my_color);
  }
  if (game.speed !== 'unknown' && game.speed !== '') {
    words.push(game.speed);
  }
  return words.join(' ');
}
