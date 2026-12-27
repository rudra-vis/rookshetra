import '@testing-library/jest-dom/vitest';
import { cleanup, configure, getConfig } from '@testing-library/react';
import { afterEach, vi } from 'vitest';
import { resetHistory } from './app/history';
import { forgetPlaces } from './screens/pageSize';
import { resetSearch } from './screens/searchStore';

// jsdom cannot draw the board, so every test gets the recording stand-in (board/chessboard.test.ts
// unmocks it to test the real wrapper against a stand-in for the library itself)
vi.mock('./board/chessboard', async () => {
  const { fakeCreateBoard } = await import('./board/fakeBoard');
  return { createBoard: fakeCreateBoard };
});

// 48 test files run at once: a screen that needs a moment more must not fail a test that only waits
// for it (findBy and waitFor give up after 4 s, not 1 s; a missing element still fails, a bit later)
configure({ asyncUtilTimeout: 4000 });

// React draws a screen first and runs its effects (requests, the board, the keys) a moment later, in
// `setImmediate`. A findBy could answer in between when the machine was busy, and the test went on too
// early. So whatever a test waited for, the effects of that drawing have run too. Taken here, before any
// test puts the clock on hold.
const afterEffects = globalThis.setImmediate;
const { asyncWrapper } = getConfig();
configure({
  asyncWrapper: (waitFor) =>
    asyncWrapper(async () => {
      const found = await waitFor();
      await new Promise<void>((resolve) => afterEffects(resolve));
      return found;
    }),
});

// jsdom has no scrolling: the screens ask for it, the test only needs the call to exist
window.scrollTo = vi.fn();

afterEach(() => {
  cleanup();
  window.localStorage.clear();
  resetSearch();
  resetHistory();
  forgetPlaces();
});
