/**
 * The star in the search words (Step 10br). The Starred button next to the search has no list of its
 * own: it writes the word `starred` into the search, as the filter panel writes its words, so it goes
 * with every other word (`starred lost`).
 */

const wordsOf = (text: string): string[] => text.split(/\s+/).filter((w) => w !== '');

/** The word at `i` means the star; after `vs` it is a player's name. */
const isStar = (words: string[], i: number): boolean => words[i]?.toLowerCase() === 'starred' && words[i - 1]?.toLowerCase() !== 'vs';

const isNot = (words: string[], i: number): boolean => words[i]?.toLowerCase() === 'not' && isStar(words, i + 1);

/** True when the words ask for games with a star, and not also for the others. */
export function asksForStars(text: string): boolean {
  const words = wordsOf(text);
  const stars = words.flatMap((_, i) => (isStar(words, i) ? [isNot(words, i - 1)] : []));
  return stars.length > 0 && !stars.includes(true);
}

/** The words after the Starred button: `starred` comes, or every star word goes when it was on. */
export function toggleStars(text: string): string {
  const words = wordsOf(text);
  const rest = words.filter((_, i) => !isStar(words, i) && !isNot(words, i));
  return (asksForStars(text) ? rest : [...rest, 'starred']).join(' ');
}
