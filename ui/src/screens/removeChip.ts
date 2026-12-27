import type { GameSearchResult } from '../api/client';

type Search = (text: string) => Promise<GameSearchResult>;

const sameList = (a: string[], b: string[]) => a.length === b.length && [...a].sort().join('\n') === [...b].sort().join('\n');

/**
 * The text without the words that made one chip. The backend names what it understood ("as Black",
 * "last month") but not which typed words made each, so this tries to drop 1 to 6 words in a row,
 * shortest first, and keeps the first text whose search loses exactly that chip and nothing else.
 * Returns null when no such text exists (the person edits the words by hand).
 */
export async function textWithoutChip(text: string, current: GameSearchResult, phrase: string, search: Search): Promise<string | null> {
  const words = text.split(/\s+/).filter((w) => w !== '');
  const wanted = [...current.understood];
  const at = wanted.indexOf(phrase);
  if (at < 0) {
    return null;
  }
  wanted.splice(at, 1);
  for (let length = 1; length <= 6; length += 1) {
    for (let start = 0; start + length <= words.length; start += 1) {
      const candidate = [...words.slice(0, start), ...words.slice(start + length)].join(' ');
      const found = await search(candidate);
      if (sameList(found.understood, wanted) && sameList(found.not_understood, current.not_understood)) {
        return candidate;
      }
    }
  }
  return null;
}

/** The text without one word that was not understood (the first time it appears). */
export function textWithoutWord(text: string, word: string): string {
  const words = text.split(/\s+/).filter((w) => w !== '');
  const at = words.findIndex((w) => w.toLowerCase() === word.toLowerCase());
  return at < 0 ? text : [...words.slice(0, at), ...words.slice(at + 1)].join(' ');
}
