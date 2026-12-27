// The openings of the pretend client (Step 10br): what the app really answers for them, written to
// `samples/openings.json` by its own functions, so a test never looks at made-up chess.
import type { BookOpeningView, LegalMove, LessonView, MoveMapView, OpeningPage } from './types.gen';
import data from './samples/openings.json';

/** Every opening of the book; `[name, moves, one in how many games]` in the file. */
export const BOOK_OPENINGS: BookOpeningView[] = (data.all as [string, string, number | null][]).map(([family, moves, one_in]) => ({
  family,
  moves,
  one_in,
  // White plays the first, third, fifth move
  chooser: moves.split(' ').filter((t) => !t.endsWith('.')).length % 2 === 1 ? 'white' : 'black',
}));

export const BOOK_COUNTED: number = data.counted;

/** The pages of two openings that the sample user never played, keyed `side|opening`. */
export const BOOK_PAGES: Record<string, OpeningPage> = data.pages;

/** The lessons on the same two, by id. */
export const LESSONS: Record<string, LessonView> = data.lessons;

/** The legal moves of every position a lesson asks a move in. */
export const LESSON_LEGAL: Record<string, LegalMove[]> = data.legal;

/** What the engine says about every move where 4. Nxd4 is asked, for the reasons of a wrong move. */
export const LESSON_MAPS: Record<string, MoveMapView> = data.maps as Record<string, MoveMapView>;
