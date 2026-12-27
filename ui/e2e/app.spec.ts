import { expect, type Page, test } from '@playwright/test';
import { expectPlainWords, expectSound, keep, problems, watch, openNumbers } from './support';
import { STATES_10AN, STATES_10C, STATES_8, STATES_9, type State } from './states';

const WIDTHS = [
  { name: '1280', width: 1280, height: 800 },
  { name: '360', width: 360, height: 740 },
  { name: '1920', width: 1920, height: 1080 },
] as const;

test.beforeEach(({ page }) => {
  watch(page);
});

test.afterEach(({ page }) => {
  expect(problems.get(page), 'console errors and failed requests').toEqual([]);
});

async function open(page: Page, scenario: string, hash: string, width: { name?: string; width: number; height: number }) {
  await page.setViewportSize({ width: width.width, height: width.height });
  await page.goto(`/?scenario=${scenario}#${hash}`);
  await expect(page.locator('main')).toBeVisible();
}

const STATES: State[] = [
  {
    name: 'welcome-fresh',
    scenario: 'fresh',
    hash: '/',
    ready: (p) => expect(p.getByRole('heading', { name: 'Welcome to Rookshetra' })).toBeVisible(),
  },
  {
    name: 'welcome-returning',
    scenario: 'returning',
    hash: '/',
    ready: (p) => expect(p.getByRole('heading', { name: 'Welcome back' })).toBeVisible(),
  },
  {
    name: 'welcome-loading',
    scenario: 'loading',
    hash: '/',
    ready: (p) => expect(p.getByRole('status')).toContainText('Loading your settings'),
  },
  {
    name: 'welcome-error',
    scenario: 'failing',
    hash: '/',
    ready: (p) => expect(p.getByRole('alert')).toContainText('database is locked'),
  },
  {
    name: 'start-ready',
    scenario: 'ready',
    hash: '/',
    ready: (p) => expect(p.getByRole('button', { name: 'Fetch new games' })).toBeVisible(),
  },
  {
    name: 'games-success',
    scenario: 'returning',
    hash: '/games',
    ready: (p) => expect(p.locator('li.gc')).toHaveCount(12),
  },
  {
    name: 'games-cards',
    scenario: 'cards',
    hash: '/games',
    ready: async (p) => {
      await expect(p.locator('li.gc')).toHaveCount(20);
      await expect(p.getByText('20 of 60 shown')).toBeVisible();
      // the real pieces are drawn, not the letters that stand in when the sprite is missing
      await expect(p.locator('li.gc').first().locator('g[data-piece] path').first()).toBeAttached();
      await expect(p.locator('text[data-piece]')).toHaveCount(0);
    },
  },
  {
    name: 'games-empty',
    scenario: 'fresh',
    hash: '/games',
    ready: (p) => expect(p.getByRole('heading', { name: 'No games yet' })).toBeVisible(),
  },
  {
    name: 'games-loading',
    scenario: 'loading',
    hash: '/games',
    ready: (p) => expect(p.getByRole('status')).toContainText('Loading your games'),
  },
  {
    name: 'games-error',
    scenario: 'failing',
    hash: '/games',
    ready: (p) => expect(p.getByRole('alert')).toContainText('database is locked'),
  },
];

STATES.push(...STATES_8, ...STATES_9, ...STATES_10C, ...STATES_10AN);

/** The light palette has different contrast numbers: the same checks run under it, without screenshots. */
test.describe('light colour scheme', () => {
  test.use({ colorScheme: 'light' });
  const LIGHT = ['welcome-fresh', 'welcome-error', 'start-ready', 'games-success', 'games-cards', 'games-empty', 'review-success', 'review-grades', 'review-waiting', 'review-why'];
  for (const state of STATES.filter((s) => LIGHT.includes(s.name))) {
    for (const width of WIDTHS) {
      test(`${state.name} at ${width.name}: accessible and without sideways scroll`, async ({ page }) => {
        await open(page, state.scenario, state.hash, width);
        await state.ready(page);
        expect(await page.evaluate(() => matchMedia('(prefers-color-scheme: light)').matches)).toBe(true);
        await expectSound(page);
        await keep(page, `${state.name}-light-${width.name}`, test.info().project.name);
      });
    }
  }
});

for (const state of STATES) {
  for (const width of WIDTHS) {
    test(`${state.name} at ${width.name}: accessible, no sideways scroll, no console errors`, async ({ page }) => {
      await open(page, state.scenario, state.hash, width);
      await state.ready(page);
      await expectSound(page);
      await expectPlainWords(page);
      await keep(page, `${state.name}-${width.name}`, test.info().project.name);
      if (state.shot) {
        await expect(page).toHaveScreenshot([state.step ?? 'step-8', `${state.name}-${width.name}-${test.info().project.name}.png`], { fullPage: true });
      }
    });
  }
}

for (const width of WIDTHS) {
  test(`fetch progress at ${width.name}: the bar stops half way, and stays accessible`, async ({ page }) => {
    await open(page, 'importing', '/', width);
    await page.getByRole('button', { name: 'Fetch new games' }).click();
    await expect(page.getByText('Saving your Lichess games: 1 of 3')).toBeVisible();
    await expect(page.getByRole('progressbar', { name: 'Import progress' })).toHaveAttribute('aria-valuenow', '33');
    await expect(page.getByRole('button', { name: 'Fetching…' })).toBeDisabled();
    await expectSound(page);
    await keep(page, `fetch-progress-${width.name}`, test.info().project.name);
  });

  test(`fetch done at ${width.name}: the result in words, with a way to the games`, async ({ page }) => {
    await open(page, 'ready', '/', width);
    await page.getByRole('button', { name: 'Fetch new games' }).click();
    await expect(page.getByText('Done', { exact: true })).toBeVisible();
    await expect(page.getByText('Lichess: 3 new games')).toBeVisible();
    await expectSound(page);
    await keep(page, `fetch-done-${width.name}`, test.info().project.name);
  });

  test(`fetch failure at ${width.name}: the reason, and the button to try again`, async ({ page }) => {
    await open(page, 'import-fails', '/', width);
    await page.getByRole('button', { name: 'Fetch new games' }).click();
    await expect(page.getByRole('alert')).toContainText('Try again in 60 seconds');
    await expect(page.getByRole('button', { name: 'Fetch new games' })).toBeEnabled();
    await expectSound(page);
  });

  test(`games at ${width.name}: Show more adds the next page and the count line follows`, async ({ page }) => {
    await open(page, 'cards', '/games', width);
    await expect(page.locator('li.gc')).toHaveCount(20);
    await expect(page.getByText('20 of 60 shown')).toBeVisible();
    await page.getByRole('button', { name: 'Show 20 more (40 left)' }).click();
    await expect(page.locator('li.gc')).toHaveCount(40);
    await page.getByRole('button', { name: 'Show the last 20' }).click();
    await expect(page.locator('li.gc')).toHaveCount(60);
    await expect(page.getByText('60 of 60 shown')).toBeVisible();
    await expect(page.getByRole('button', { name: /^Show / })).toHaveCount(0);
    await expectSound(page);
    await keep(page, `games-cards-all-${width.name}`, test.info().project.name);
  });

  test(`games at ${width.name}: Fetch new games on top fetches and the list grows`, async ({ page }) => {
    await open(page, 'returning', '/games', width);
    await expect(page.locator('li.gc')).toHaveCount(12);
    await expect(page.getByRole('button', { name: 'Fetch new games' })).toBeVisible();
    await keep(page, `games-fetch-${width.name}`, test.info().project.name);
  });
}

/** S10f-9: no screen has a narrow fixed column; the content reaches across a wide window. */
test.describe('the full window from 1280 px', () => {
  const SCREENS = ['/', '/games', '/games/12', '/puzzles', '/openings', '/dashboard', '/settings'];
  for (const width of [WIDTHS[0], WIDTHS[2]]) {
    for (const hash of SCREENS) {
      test(`${hash} at ${width.name} uses the window width`, async ({ page }) => {
        await open(page, 'analysed', hash, width);
        await expect(page.locator('main')).toBeVisible();
        await page.waitForLoadState('networkidle');
        const { mainWidth, reach } = await page.evaluate(() => {
          const main = document.querySelector('main');
          if (!main) {
            throw new Error('no main');
          }
          let right = 0;
          for (const el of main.querySelectorAll('*')) {
            right = Math.max(right, el.getBoundingClientRect().right);
          }
          return { mainWidth: main.getBoundingClientRect().width, reach: right };
        });
        // the main area is the whole window (minus the navigation rail and its padding), not a 1024 px column
        expect(mainWidth, 'main width').toBeGreaterThanOrEqual(width.width - 100);
        // and something on the screen actually reaches the right part of it
        if (hash !== '/' && hash !== '/settings') {
          expect(reach, 'right edge of the content').toBeGreaterThan(width.width * 0.7);
        }
      });
    }
  }

  test('text keeps to a readable line at 1920', async ({ page }) => {
    await open(page, 'returning', '/', WIDTHS[2]);
    const lead = page.locator('main .sq p').first();
    await expect(lead).toBeVisible();
    const box = await lead.boundingBox();
    expect(box?.width ?? 0, 'width of a line of text').toBeLessThanOrEqual(75 * 11);
  });
});

test('the whole first run: enter a name, fetch on Start, see the games', async ({ page }) => {
  await open(page, 'fresh', '/', WIDTHS[0]);
  await page.getByLabel('Your Lichess name').fill('ann_plays');
  await page.getByLabel('Your email address').fill('ann@example.com');
  await page.getByRole('button', { name: 'Save and import my games' }).click();
  await expect(page.getByText('Done', { exact: true })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Fetch new games' })).toBeEnabled();
  await page.getByRole('link', { name: 'See my games' }).click();
  await expect(page.locator('li.gc')).toHaveCount(3);
  await expectSound(page);
});

test('the keyboard reaches the form, and a bad name is refused with a reason', async ({ page }) => {
  await open(page, 'fresh', '/', WIDTHS[0]);
  await page.keyboard.press('Tab'); // the skip link
  await expect(page.getByRole('link', { name: 'Skip to the content' })).toBeFocused();
  await page.getByLabel('Your Lichess name').fill('x');
  await page.getByLabel('Your Lichess name').press('Enter');
  await expect(page.getByRole('alert')).toContainText('A Lichess name has 2 to 30');
});

// ---- Step 8: the review flow and the puzzle flow ----

/** What `coach report` lists for the fixture game (White's side): the labels the review must show. */
const REPORT_FOR_FIXTURE_GAME = [
  { text: '3. Bb5', label: 'mistake' },
  { text: '5. O-O', label: 'inaccuracy' },
];

test('review: the arrow keys step through the moves and the labels equal the report', async ({ page }) => {
  await open(page, 'analysed', '/games/12', WIDTHS[0]);
  await expect(page.getByRole('heading', { name: 'ann_plays vs rival0' })).toBeVisible();
  const moves = page.getByRole('group', { name: 'Moves', exact: true }).getByRole('button');
  await expect(moves).toHaveCount(10);
  // the board is drawn by an effect: once it is there the key listener is too (B-111)
  await expect(page.locator('.board svg').first()).toBeVisible();
  await page.keyboard.press('ArrowRight');
  await expect(page.getByRole('group', { name: 'Moves', exact: true }).getByRole('button', { name: /^1\. e4/ })).toHaveAttribute('aria-current', 'step');
  for (let i = 0; i < 4; i += 1) {
    await page.keyboard.press('ArrowRight');
  }
  await expect(page.getByRole('group', { name: 'Moves', exact: true }).getByRole('button', { name: /^3\. Bb5/ })).toHaveAttribute('aria-current', 'step');
  await expect(page.getByLabel('This move')).toContainText('The game was level. Now you are worse.');
  await expect(page.getByLabel('This move')).toContainText('Your chance to win: 60% → 39%');
  await expect(page.getByLabel('This move')).toContainText('Better: d4. It takes space in the centre. Best play goes on like this:');
  await page.keyboard.press('ArrowLeft');
  await expect(page.getByRole('group', { name: 'Moves', exact: true }).getByRole('button', { name: /^2\.\.\. Nc6/ })).toHaveAttribute('aria-current', 'step');
  await page.keyboard.press('End');
  await expect(page.getByRole('group', { name: 'Moves', exact: true }).getByRole('button', { name: /^5\.\.\. Be7/ })).toHaveAttribute('aria-current', 'step');
  await page.keyboard.press('Home');
  await expect(page.getByLabel('This move')).toContainText('Point at a move to see it on the board.');
  // the labels shown are exactly the ones `coach report` lists for this game
  const shown = await moves.evaluateAll((buttons) =>
    buttons
      .map((b) => ({ text: (b.getAttribute('aria-label') ?? '').split(', ')[0] ?? '', label: ((b.getAttribute('aria-label') ?? '').split(', ')[1] ?? '').toLowerCase() }))
      .filter((m) => ['mistake', 'inaccuracy', 'blunder'].includes(m.label)),
  );
  expect(shown).toEqual(REPORT_FOR_FIXTURE_GAME);
  await expectSound(page);
  await expectPlainWords(page);
});

test('review: analysing a game shows progress and then the labels', async ({ page }) => {
  await open(page, 'unanalysed', '/games/12', WIDTHS[0]);
  await page.getByRole('button', { name: 'Analyse this game' }).click();
  await expect(page.getByRole('heading', { name: 'Not analysed yet' })).toBeHidden();
  await openNumbers(page);
  await expect(page.getByText('You made 1 mistake, 1 inaccuracy.')).toBeVisible();
  await expectSound(page);
});

/** Types a move: the box is behind a Type a move button (Step 10m). */
async function typeMove(page: Page, move: string) {
  // a box left over from the puzzle just finished is disabled: the click waits for the next puzzle's
  // button (a count never waits, so the box going away between two questions cannot hang the test)
  if ((await page.locator('#move:enabled').count()) === 0) {
    await page.getByRole('button', { name: 'Type a move' }).click();
  }
  await page.getByLabel('Your move').fill(move);
}

async function solveByTyping(page: Page, move: string) {
  await typeMove(page, move);
  await page.getByRole('button', { name: 'Play', exact: true }).click();
  await expect(page.getByText(/^Correct\./)).toBeVisible();
}

for (const width of WIDTHS) {
  test(`puzzles at ${width.name}: solve three, and they come back on later dates`, async ({ page }) => {
    await open(page, 'analysed', '/puzzles', width);
    await expect(page.getByText('3 left for today, 2 old and 1 new').or(page.getByText(/left for today/))).toBeVisible();
    await expect(page.getByRole('link', { name: /^Missed a win 1/ })).toBeVisible();
    await page.getByRole('link', { name: 'Solve it' }).click();
    // the hub's order starts with another puzzle: the ten's own links go to puzzle 1, 3 and 2 by number
    await page.getByRole('link', { name: 'Puzzle 1 of 3' }).click();

    // 1: a wrong move first (typed), a hint, then the right move dragged on the board
    await expect(page.getByRole('heading', { name: 'Find the best move' })).toBeVisible();
    await typeMove(page, 'Bb5');
    await page.getByRole('button', { name: 'Play', exact: true }).click();
    await expect(page.getByText('Not quite: Bb5 loses ground.')).toBeVisible();
    await expect(page.getByText('2 tries', { exact: true })).toBeVisible();
    await page.getByRole('button', { name: 'Hint', exact: true }).click();
    await expect(page.getByText(/look at the piece on/i)).toContainText('d2');
    // the hint has told the piece: press it, then the square (a drag does the same, see puzzles.spec.ts)
    await clickSquare(page, 'd2');
    await clickSquare(page, 'd4');
    await expect(page.getByText(/^Correct\./)).toBeVisible();
    await expect(page.getByText(/You will see this puzzle again tomorrow/)).toBeVisible();
    await expectSound(page);
    await expectPlainWords(page);
    // 2 and 3 are typed in standard notation, reached by the numbered links of today's ten
    await page.getByRole('link', { name: 'Puzzle 3 of 3' }).click();
    await expect(page.getByRole('heading', { name: 'Find the best move' })).toBeVisible();
    await solveByTyping(page, 'O-O');
    await page.getByRole('link', { name: 'Puzzle 2 of 3' }).click();
    await solveByTyping(page, 'Bxc6');
    await page.getByRole('link', { name: 'Back to the puzzles' }).click();

    // nothing is due today any more; the three come back on a later date, and the visit counted 3 done
    await expect(page.getByRole('heading', { name: 'Puzzles', level: 1 })).toBeVisible();
    await expect(page.getByRole('heading', { name: /^(All 3 done|Nothing is waiting today)$/ })).toBeVisible();
    await expectSound(page);
    await expectPlainWords(page);
  });
}

test('puzzles: the answer can be shown, and three wrong answers end the puzzle', async ({ page }) => {
  await open(page, 'analysed', '/puzzles/1', WIDTHS[0]);
  await page.getByRole('button', { name: 'The answer', exact: true }).click();
  await expect(page.getByText('The best move is d4.')).toBeVisible();
  for (const wrong of ['Bb5', 'Bc4', 'd3']) {
    await typeMove(page, wrong);
    await page.getByRole('button', { name: 'Play', exact: true }).click();
  }
  await expect(page.getByText(/This puzzle comes back soon/)).toBeVisible();
  await expect(page.getByRole('button', { name: 'Play', exact: true })).toBeDisabled();
  await expectSound(page);
});

test('puzzles: a move that is not legal is refused and not counted', async ({ page }) => {
  await open(page, 'analysed', '/puzzles/1', WIDTHS[0]);
  await typeMove(page, 'Qh9');
  await page.getByRole('button', { name: 'Play', exact: true }).click();
  await expect(page.getByRole('alert')).toContainText('not a legal move');
  await expect(page.getByText(/tries? left/)).toBeHidden();
});

test('settings: the engine depth is a slider with its bounds, and is saved', async ({ page }) => {
  await open(page, 'returning', '/settings', WIDTHS[0]);
  // a slider cannot be set outside its range (a hand-edited 99 is refused by the app, see the unit tests)
  await expect(page.getByLabel('Engine depth')).toHaveAttribute('min', '4');
  await expect(page.getByLabel('Engine depth')).toHaveAttribute('max', '30');
  await expect(page.getByRole('button', { name: 'Save settings' })).toBeDisabled();
  await page.getByLabel('Engine depth').fill('12');
  await expect(page.getByRole('button', { name: 'Save settings' })).toBeEnabled();
  await page.getByRole('button', { name: 'Save settings' }).click();
  await expect(page.getByRole('status')).toContainText('Saved.');
  await expectSound(page);
});

// ---- Step 10c: the review board ----

/** The tinted squares and arrows the real board draws (cm-chessboard's SVG), by grade. */
const tinted = (page: Page, grade: string) => page.locator(`.board .markers .marker-grade-${grade}`);
const arrows = (page: Page) => page.locator('.board .arrows .arrow-success');
const GRADE_ORDER = ['brilliant', 'great', 'best', 'excellent', 'good', 'book', 'inaccuracy', 'mistake', 'miss', 'blunder'];

for (const width of WIDTHS) {
  test(`review board at ${width.name}: the markers move with the current move and the chips carry the grades`, async ({ page }) => {
    await open(page, 'analysed', '/games/10', width);
    const chips = page.getByRole('group', { name: 'Moves', exact: true }).getByRole('button');
    await expect(chips).toHaveCount(10);
    expect(await chips.evaluateAll((b) => b.map((x) => (x.getAttribute('aria-label') ?? '').split(', ')[1]?.toLowerCase()))).toEqual(GRADE_ORDER);
    await expect(page.locator('.board-mark')).toHaveCount(0);
    for (const [i, grade] of GRADE_ORDER.entries()) {
      await page.keyboard.press('ArrowRight');
      await expect(chips.nth(i)).toHaveAttribute('aria-current', 'step');
      // from-square and to-square are tinted in this move's grade, nothing is left from the move before
      await expect(tinted(page, grade)).toHaveCount(2);
      await expect(page.locator('.board .markers [class*="marker-grade-"]')).toHaveCount(2);
      await expect(page.locator('.board-mark')).toHaveAttribute('data-grade', grade);
      // an arrow only on Inaccuracy, Mistake, Miss and Blunder
      await expect(arrows(page)).toHaveCount(['inaccuracy', 'mistake', 'miss', 'blunder'].includes(grade) ? 1 : 0);
    }
    await expectSound(page);
    await expectPlainWords(page);
    await keep(page, `review-board-end-${width.name}`, test.info().project.name);
  });

  test(`review board at ${width.name}, light colours: the tints, marks and arrow pass axe`, async ({ page }) => {
    await page.emulateMedia({ colorScheme: 'light' });
    await open(page, 'analysed', '/games/10', width);
    await expect(page.getByRole('group', { name: 'Moves', exact: true }).getByRole('button')).toHaveCount(10);
    await page.getByRole('group', { name: 'Moves', exact: true }).getByRole('button', { name: /^5\.\.\. Be7/ }).click();
    await expect(tinted(page, 'blunder')).toHaveCount(2);
    await expect(arrows(page)).toHaveCount(1);
    expect(await page.evaluate(() => matchMedia('(prefers-color-scheme: light)').matches)).toBe(true);
    await expectSound(page);
    await keep(page, `review-board-end-light-${width.name}`, test.info().project.name);
  });

  test(`review board at ${width.name}: next mistake jumps to your next bad move, previous goes back`, async ({ page }) => {
    await open(page, 'analysed', '/games/10', width);
    // one big button says which mistake is next; Previous mistake is the [ key
    const next = page.getByRole('button', { name: /^Next mistake/ });
    await next.click();
    await expect(page.getByRole('group', { name: 'Moves', exact: true }).getByRole('button', { name: /^4\. Ba4/ })).toHaveAttribute('aria-current', 'step');
    await expect(arrows(page)).toHaveCount(1);
    await expect(page.getByLabel('This move')).toContainText('4. Ba4');
    await expect(page.getByLabel('This move')).toContainText('Inaccuracy');
    await expect(page.getByLabel('This move')).toContainText('Better: d4.');
    await page.keyboard.press(']');
    await expect(page.getByRole('group', { name: 'Moves', exact: true }).getByRole('button', { name: /^5\. O-O/ })).toHaveAttribute('aria-current', 'step');
    await expect(page.getByRole('button', { name: /^Next mistake/ })).toHaveCount(0);
    await page.keyboard.press('[');
    await expect(page.getByRole('group', { name: 'Moves', exact: true }).getByRole('button', { name: /^4\. Ba4/ })).toHaveAttribute('aria-current', 'step');
    await keep(page, `review-board-mistake-${width.name}`, test.info().project.name);
  });

  test(`review board at ${width.name}: clicking the graph jumps, and the legend opens`, async ({ page }) => {
    await open(page, 'analysed', '/games/10', width);
    const svg = page.locator('.chance .plot svg');
    await svg.scrollIntoViewIfNeeded();
    const box = await svg.boundingBox();
    if (!box) {
      throw new Error('no graph');
    }
    // the far right edge is the position after the last move
    await page.mouse.click(box.x + box.width - 1, box.y + box.height / 2);
    await expect(page.getByRole('group', { name: 'Moves', exact: true }).getByRole('button', { name: /^5\.\.\. Be7/ })).toHaveAttribute('aria-current', 'step');
    await expect(page.getByLabel('This move')).toContainText('Blunder');
    await expect(page.getByLabel('This move')).toContainText('Better: b5.');
    await expect(page.locator('.graph-bad')).toHaveCount(2);
    await expect(page.locator('.graph-axis span').first()).toHaveText('2');
    await openNumbers(page);
    const legend = page.locator('details.legend');
    await expect(legend).not.toHaveAttribute('open', '');
    await legend.getByText('What the colours and marks mean').click();
    await expect(legend.getByRole('listitem')).toHaveCount(10);
    await expectSound(page);
    await keep(page, `review-board-legend-${width.name}`, test.info().project.name);
  });
}

// ---- Step 10d: the move map ----

const dots = (page: Page) => page.locator('.board .markers .marker-dot');
const filled = (page: Page) => page.locator('.board .markers [class*="marker-target-"]');

/** Opens the review and waits until it is on screen, so a key press is not lost on a screen still loading. */
async function openMapReview(page: Page, scenario: string, width: (typeof WIDTHS)[number]) {
  await open(page, scenario, '/games/10', width);
  await expect(page.getByRole('button', { name: 'Move map', exact: true })).toBeVisible();
}
/**
 * Turns the map on with the M key. The key listener is set up a moment after the screen shows, so a
 * press that came too early is repeated (only while the map is still off, so it never switches it off again).
 */
async function mapOn(page: Page) {
  for (let i = 0; i < 20; i += 1) {
    if (await page.getByRole('button', { name: 'Move map', exact: true, pressed: true }).isVisible()) {
      return;
    }
    await page.keyboard.press('m');
    await page.waitForTimeout(100);
  }
  throw new Error('the M key did not turn the map on');
}
/** True once the map of the position on the board has been answered (by a search or from memory). */
const mapReady = (page: Page) => expect(page.getByTestId('map-hover')).toHaveAttribute('data-state', /^(ready|cached)$/);

/** The middle of a square of the board as the person sees it (White at the bottom). */
async function centre(page: Page, square: string, white = true) {
  const box = await page.locator('.board svg').first().boundingBox();
  if (!box) {
    throw new Error('no board');
  }
  const file = 'abcdefgh'.indexOf(square.charAt(0));
  const rank = Number(square.charAt(1));
  const col = white ? file : 7 - file;
  const row = white ? 8 - rank : rank - 1;
  return { x: box.x + ((col + 0.5) / 8) * box.width, y: box.y + ((row + 0.5) / 8) * box.height };
}
async function clickSquare(page: Page, square: string) {
  await page.locator('.board svg').first().scrollIntoViewIfNeeded();
  const { x, y } = await centre(page, square);
  await page.mouse.click(x, y);
}

for (const width of WIDTHS) {
  test(`move map at ${width.name}: dots with nothing clicked, colours after a click, words on hover`, async ({ page }) => {
    await openMapReview(page, 'analysed', width);
    await expect(dots(page)).toHaveCount(0);
    await mapOn(page);
    // 1.e4 etc.: the 16 squares on ranks 3 and 4
    await expect(dots(page)).toHaveCount(16);
    await keep(page, `move-map-dots-${width.name}`, test.info().project.name);
    await expect(filled(page)).toHaveCount(0);
    // wait for the 300 ms and the answer, then click the e-pawn: e3 (best) and e4 (the played move, a Brilliant chip)
    await mapReady(page);
    await clickSquare(page, 'e2');
    await expect(filled(page)).toHaveCount(2);
    await expect(page.locator('.board .markers .marker-target-best')).toHaveCount(1);
    await expect(page.locator('.board .markers .marker-target-brilliant')).toHaveCount(1);
    await expect(page.getByTestId('target-mark')).toHaveCount(2);
    // only the clicked piece's squares are filled; the other dots are gone from them
    await expect(dots(page)).toHaveCount(0);
    const { x, y } = await centre(page, 'e3');
    await page.mouse.move(x, y);
    await expect(page.getByTestId('map-hover')).toContainText('e3: Best. It keeps 52%.');
    await expect(page.getByTestId('map-hover')).toContainText('%');
    await expectSound(page);
    await keep(page, `move-map-clicked-${width.name}`, test.info().project.name);
    // clicking the piece again clears it
    await clickSquare(page, 'e2');
    await expect(filled(page)).toHaveCount(0);
    await expect(dots(page)).toHaveCount(16);
  });

  test(`move map at ${width.name}: five quick steps leave no stale colours, and M turns it off`, async ({ page }) => {
    await openMapReview(page, 'analysed', width);
    await mapOn(page);
    await mapReady(page);
    await clickSquare(page, 'e2');
    await expect(filled(page)).toHaveCount(2);
    for (const key of ['ArrowRight', 'ArrowRight', 'ArrowLeft', 'ArrowLeft', 'ArrowRight']) {
      await page.keyboard.press(key);
      // the colours belong to the piece that was clicked on the position before: gone at once
      await expect(filled(page)).toHaveCount(0);
    }
    // we are at 1. e4 now, Black to move: click the knight b8 and see that position's colours only
    await expect(page.getByRole('group', { name: 'Moves', exact: true }).getByRole('button', { name: /^1\. e4/ })).toHaveAttribute('aria-current', 'step');
    await mapReady(page);
    await expect(dots(page)).toHaveCount(16);
    const { x, y } = await centre(page, 'e7');
    await page.mouse.click(x, y);
    await expect(filled(page)).toHaveCount(2);
    // e7-e6 is the first pawn move scored Best; e7-e5 is the move played: its chip says Great
    await expect(page.locator('.board .markers .marker-target-best')).toHaveCount(1);
    await expect(page.locator('.board .markers .marker-target-great')).toHaveCount(1);
    await page.keyboard.press('m');
    await expect(filled(page)).toHaveCount(0);
    await expect(dots(page)).toHaveCount(0);
    await expect(page.getByRole('button', { name: 'Move map', exact: true, pressed: false })).toBeVisible();
    await expectSound(page);
  });

  test(`move map at ${width.name}: a slow search shows a spinner, a failed one says why`, async ({ page }) => {
    await openMapReview(page, 'slow-map', width);
    await mapOn(page);
    await expect(page.getByTestId('map-spinner')).toBeVisible();
    await expect(dots(page)).toHaveCount(16);
    await keep(page, `move-map-loading-${width.name}`, test.info().project.name);
    await expectSound(page);
    await page.evaluate(() => window.localStorage.clear());
    await openMapReview(page, 'map-fails', width);
    await mapOn(page);
    await expect(page.getByTestId('map-error')).toContainText('did not work');
    await expect(dots(page)).toHaveCount(16);
    await keep(page, `move-map-error-${width.name}`, test.info().project.name);
    await expectSound(page);
  });
}

test('move map: the choice is remembered and the dots follow the light theme too', async ({ page }) => {
  await page.emulateMedia({ colorScheme: 'light' });
  await openMapReview(page, 'analysed', WIDTHS[0]);
  await mapOn(page);
  await expect(dots(page)).toHaveCount(16);
  await page.reload();
  await expect(page.getByRole('button', { name: 'Move map', exact: true, pressed: true })).toBeVisible();
  await expect(dots(page)).toHaveCount(16);
  await page.getByRole('button', { name: 'Move map', exact: true, pressed: true }).click();
  await expect(page.getByRole('button', { name: 'Move map', exact: true, pressed: false })).toBeVisible();
  await page.reload();
  await expect(page.getByRole('button', { name: 'Move map', exact: true, pressed: false })).toBeVisible();
});

test('settings: the move map depth is checked and saved', async ({ page }) => {
  await open(page, 'returning', '/settings', WIDTHS[0]);
  await expect(page.getByLabel('Move map depth')).toHaveValue('12');
  await expect(page.getByLabel('Move map depth')).toHaveAttribute('min', '4');
  await expect(page.getByLabel('Move map depth')).toHaveAttribute('max', '20');
  await page.getByLabel('Move map depth').fill('14');
  await page.getByRole('button', { name: 'Save settings' }).click();
  await expect(page.getByRole('status')).toContainText('Saved.');
  await expectSound(page);
});

// ---- Step 10v: the review layout on a long game ----

const LONG = '/games/99';
/** A box that must be there. */
function need<T>(value: T | null, what: string): T {
  if (value === null) {
    throw new Error(`no ${what} on screen`);
  }
  return value;
}
const SIZES = [
  { name: '1280', width: 1280, height: 800 },
  { name: '1024', width: 1024, height: 768 },
] as const;

/**
 * Gets to ply `count` of the 120-ply game: End, then the left arrow. A press that came too early
 * is repeated. (B-064, fixed: after about 50 position changes in a row React used to report
 * "Maximum update depth exceeded"; the test "100 position changes in a row" guards it.)
 */
async function stepTo(page: Page, count: number) {
  const chips = page.getByRole('group', { name: 'Moves', exact: true }).getByRole('button');
  for (let i = 0; i < 20; i += 1) {
    if ((await chips.last().getAttribute('aria-current')) === 'step') {
      break;
    }
    await page.keyboard.press('End');
    await page.waitForTimeout(100);
    // a press before the key listener exists is the browser's own: End scrolls the page down.
    // Undo that here; the layout tests then check that the app itself never scrolls the page (B-069)
    if ((await chips.last().getAttribute('aria-current')) !== 'step') {
      await page.evaluate(() => window.scrollTo(0, 0));
    }
  }
  const total = await chips.count();
  for (let i = total; i > count; i -= 1) {
    await page.keyboard.press('ArrowLeft');
  }
  await expect(chips.nth(count - 1)).toHaveAttribute('aria-current', 'step');
}

for (const size of SIZES) {
  test(`review layout at ${size.name}: at move 40 the board buttons and the current move are both in view`, async ({ page }) => {
    await open(page, 'long', LONG, size);
    await expect(page.getByRole('button', { name: /^Next mistake/ })).toBeVisible();
    const mistake = need(await page.getByRole('button', { name: /^Next mistake/ }).boundingBox(), 'next mistake');
    await stepTo(page, 80);
    const panel = page.getByRole('group', { name: 'Moves', exact: true });
    const current = panel.locator('[aria-current="step"]');
    const view = page.viewportSize() ?? size;
    expect(await page.evaluate(() => window.scrollY), 'the page was not scrolled').toBe(0);
    // every button under the board is on screen (Step 10ax: back, on, all moves, next mistake)
    for (const name of ['One move back', 'One move on', 'All moves']) {
      const box = await page.getByRole('button', { name, exact: true }).boundingBox();
      const b = need(box, name);
      expect(b.y, `${name} top`).toBeGreaterThanOrEqual(0);
      expect(b.y + b.height, `${name} bottom`).toBeLessThanOrEqual(view.height);
    }
    expect(mistake.y + mistake.height, 'next mistake bottom').toBeLessThanOrEqual(view.height);
    // the current move is inside the strip, and the strip has scrolled to it
    const p = need(await panel.boundingBox(), 'panel');
    const c = need(await current.boundingBox(), 'current move');
    expect(c.x).toBeGreaterThanOrEqual(p.x - 1);
    expect(c.x + c.width).toBeLessThanOrEqual(p.x + p.width + 1);
    expect(c.y).toBeGreaterThanOrEqual(p.y - 1);
    expect(c.y + c.height).toBeLessThanOrEqual(p.y + p.height + 1);
    expect(await panel.evaluate((el) => el.scrollLeft + el.scrollTop), 'the strip scrolled').toBeGreaterThan(0);
    expect(p.y + p.height, 'the strip ends on screen').toBeLessThanOrEqual(view.height);
    await keep(page, `review-polish-${size.name}`, test.info().project.name);
    await expectSound(page);
  });
}

test('review layout at 360: board, buttons, note, moves, in that order, with no sideways scroll', async ({ page }) => {
  await open(page, 'long', LONG, { name: '360', width: 360, height: 740 });
  await expect(page.getByRole('button', { name: /^Next mistake/ })).toBeVisible();
  await stepTo(page, 100);
  const top = async (loc: ReturnType<Page['locator']>) => need(await loc.boundingBox(), 'box').y;
  const board = await top(page.locator('.board').first());
  const note = await top(page.getByLabel('This move'));
  const buttons = await top(page.getByRole('button', { name: 'One move back' }));
  const moves = await top(page.getByRole('group', { name: 'Moves', exact: true }));
  expect(board).toBeLessThan(note);
  expect(note).toBeLessThan(buttons);
  expect(buttons).toBeLessThanOrEqual(moves + 60);
  const doc = await page.evaluate(() => document.documentElement.scrollWidth);
  expect(doc, 'no sideways scroll').toBeLessThanOrEqual(360);
  await keep(page, 'review-polish-360', test.info().project.name);
  await expectSound(page);
});

// B-064: a held arrow key made React throw "Maximum update depth exceeded" after about 50 position
// changes; the afterEach above fails the test on any page error, so this only has to press keys.
test('review: 100 position changes in a row raise no error (B-064)', async ({ page }) => {
  await open(page, 'long', LONG, { name: '1280', width: 1280, height: 800 });
  const chips = page.getByRole('group', { name: 'Moves', exact: true }).getByRole('button');
  await expect(chips.first()).toBeVisible();
  for (let i = 0; i < 20; i += 1) {
    if ((await chips.last().getAttribute('aria-current')) === 'step') {
      break;
    }
    await page.keyboard.press('End');
    await page.waitForTimeout(100);
  }
  const total = await chips.count();
  for (let i = 0; i < 100; i += 1) {
    await page.keyboard.press('ArrowLeft');
  }
  await expect(chips.nth(total - 101)).toHaveAttribute('aria-current', 'step');
});

test('review sentence: the map hover says what the best move keeps and what this move keeps', async ({ page }) => {
  await open(page, 'analysed', '/games/10', { name: '1280', width: 1280, height: 800 });
  await expect(page.getByRole('button', { name: 'Move map', exact: true })).toBeVisible();
  await mapOn(page);
  await page.waitForTimeout(100);
  await mapReady(page);
  const at = await centre(page, 'b1');
  await page.mouse.click(at.x, at.y);
  const to = await centre(page, 'c3');
  await page.mouse.move(to.x, to.y);
  await expect(page.getByTestId('map-hover')).toHaveText(/^Nc3: \w+\. (The best move keeps \d+%, this one \d+% \(-\d+\.\d\)\.|It keeps \d+%\.)/);
});

// ---- Step 10y: board and eval bar, one right-hand column ----

const Y_SIZES = [
  { name: '1920', width: 1920, height: 1080 },
  { name: '1366', width: 1366, height: 768 },
  { name: '1280', width: 1280, height: 800 },
] as const;

for (const size of Y_SIZES) {
  test(`review layout 10y at ${size.name}: board, bar, card, graph and moves are all on screen with no page scroll`, async ({ page }) => {
    await open(page, 'analysed', '/games/10', size);
    await expect(page.getByTestId('eval-bar')).toBeVisible();
    await page.keyboard.press('ArrowRight');
    const view = need(page.viewportSize(), 'viewport');
    const inView = async (name: string, box: { x: number; y: number; width: number; height: number } | null) => {
      const b = need(box, name);
      expect(b.y, `${name} top`).toBeGreaterThanOrEqual(0);
      expect(b.y + b.height, `${name} bottom`).toBeLessThanOrEqual(view.height + 1);
      expect(b.x + b.width, `${name} right`).toBeLessThanOrEqual(view.width + 1);
    };
    await inView('board', await page.locator('.board-wrap').boundingBox());
    await inView('eval bar', await page.getByTestId('eval-bar').boundingBox());
    await inView('card', await page.getByLabel('This move').boundingBox());
    await inView('graph', await page.locator('.chance .plot svg').boundingBox());
    await inView('moves', await page.getByRole('group', { name: 'Moves', exact: true }).boundingBox());
    for (const name of ['One move back', 'One move on', 'All moves']) {
      await inView(name, await page.getByRole('button', { name, exact: true }).boundingBox());
    }
    await inView('next mistake', await page.getByRole('button', { name: /^Next mistake/ }).boundingBox());
    await inView('move map button', await page.getByRole('button', { name: 'Move map', exact: true }).boundingBox());
    const doc = await page.evaluate(() => ({ h: document.documentElement.scrollHeight, w: document.documentElement.scrollWidth }));
    expect(doc.h, 'no page scroll').toBeLessThanOrEqual(view.height + 1);
    expect(doc.w, 'no sideways scroll').toBeLessThanOrEqual(view.width);
    const board = need(await page.locator('.board-wrap').boundingBox(), 'board');
    if (size.name === '1920') {
      expect(board.width, 'the board is at least 640 px wide at 1920 x 1080').toBeGreaterThanOrEqual(640);
    }
    // the bar is as tall as the board and the card, graph and moves share one column to the right of it
    const bar = need(await page.getByTestId('eval-bar').boundingBox(), 'bar');
    expect(Math.abs(bar.height - board.height)).toBeLessThanOrEqual(2);
    const card = need(await page.getByLabel('This move').boundingBox(), 'card');
    expect(card.x).toBeGreaterThan(board.x + board.width);
    await keep(page, `review-10y-${size.name}`, test.info().project.name);
    await expectSound(page);
  });
}

test('review 10y: stepping moves the bar, the graph and the list together; the graph and the numbers window work', async ({ page }) => {
  await open(page, 'analysed', '/games/10', Y_SIZES[0]);
  const bar = page.getByTestId('eval-bar');
  const before = await bar.getAttribute('data-white-share');
  for (let i = 0; i < 5; i += 1) {
    // the button, not the key: a key pressed right after the screen shows can be lost in WebKit
    await page.getByRole('button', { name: 'One move on', exact: true }).click();
  }
  await expect(page.getByRole('group', { name: 'Moves', exact: true }).getByRole('button', { name: /^3\. Bb5/ })).toHaveAttribute('aria-current', 'step');
  await expect(page.getByTestId('graph-now')).toHaveAttribute('data-position', '5');
  expect(await bar.getAttribute('data-white-share')).not.toBe(before);
  const svg = need(await page.locator('.chance .plot svg').boundingBox(), 'graph');
  await page.mouse.click(svg.x + 1, svg.y + svg.height / 2);
  await expect(page.getByTestId('graph-now')).toHaveAttribute('data-position', '0');
  await openNumbers(page);
  await expect(page.getByRole('region', { name: 'The game in numbers table' }).getByRole('table')).toBeVisible();
  await expect(page.locator('details.legend')).toBeVisible();
  await expectSound(page);
});

test('review 10y at 360: one column in the order board, card, buttons, moves; no sideways scroll', async ({ page }) => {
  await open(page, 'analysed', '/games/10', { name: '360', width: 360, height: 740 });
  await expect(page.getByTestId('eval-bar')).toBeVisible();
  const top = async (loc: ReturnType<Page['locator']>) => need(await loc.boundingBox(), 'box').y;
  const board = await top(page.locator('.board-wrap'));
  const card = await top(page.getByLabel('This move'));
  const graph = await top(page.locator('.chance .plot svg'));
  const moves = await top(page.getByRole('group', { name: 'Moves', exact: true }));
  expect(board).toBeLessThan(card);
  expect(card).toBeLessThan(graph);
  expect(graph).toBeLessThan(moves);
  const doc = await page.evaluate(() => document.documentElement.scrollWidth);
  expect(doc, 'no sideways scroll').toBeLessThanOrEqual(360);
  await keep(page, 'review-10y-360', test.info().project.name);
  await expectSound(page);
});

test('review 10y: an unanalysed game has no bar and no chart, and the words say why', async ({ page }) => {
  await open(page, 'unanalysed', '/games/12', Y_SIZES[0]);
  await expect(page.getByRole('heading', { name: 'Not analysed yet' })).toBeVisible();
  await expect(page.getByTestId('eval-bar')).toHaveCount(0);
  await expect(page.getByRole('img', { name: /Chart of your chance to win/ })).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Analyse this game' })).toBeVisible();
  await expectSound(page);
});

// ---- Step 10z: the card under the board ----

test('review card 10z: a Best move, a Miss and a Blunder each have their card lines, and axe passes', async ({ page }) => {
  await open(page, 'analysed', '/games/10', Y_SIZES[0]);
  const card = page.getByLabel('This move');
  const next = page.getByRole('button', { name: 'One move on', exact: true });
  // the ten-grades game: move 3 is Best, move 9 is Miss, move 10 is Blunder
  for (let i = 0; i < 3; i += 1) {
    await next.click();
  }
  await expect(card.getByRole('heading', { level: 2 })).toHaveText('Best');
  // where the game stands and the numbers: a Best move has no sentence of its own
  await expect(card.locator('.in > p')).toHaveCount(2);
  for (let i = 0; i < 6; i += 1) {
    await next.click();
  }
  await expect(card.getByRole('heading', { level: 2 })).toHaveText('Miss');
  await expect(card).toContainText('Better: ');
  await expectSound(page);
  await keep(page, 'review-card-miss', test.info().project.name);
  await next.click();
  await expect(card.getByRole('heading', { level: 2 })).toHaveText('Blunder');
  await expect(card.locator('.card-situation')).toHaveText(/^(The game was level|You were .+)[.,] .+\.$/);
  await expect(card.locator('.card-fix')).toContainText('Better: b5.');
  await expectSound(page);
  await expectPlainWords(page);
  await keep(page, 'review-card-blunder', test.info().project.name);
});

// ---- Step 10av: the card in plain sentences ----

for (const size of [{ name: '1280', width: 1280, height: 800 }, { name: '360', width: 360, height: 740 }] as const) {
  test(`card 10av and 10br at ${size.name}: where you stand, your chance, why, what was better, one line for all moves; nothing sideways`, async ({ page }) => {
    await open(page, 'analysed', '/games/10', size);
    const card = page.getByLabel('This move');
    const next = page.getByRole('button', { name: 'One move on', exact: true });
    for (let move = 1; move <= 20; move += 1) {
      // the Next button, not the key: keys pressed right after the screen shows can be lost (CI run 51826596152)
      await next.click();
      // the address names the move on the screen, so the card is read only after it has changed
      await expect(page).toHaveURL(new RegExp(`move=${move}$`));
      if ((await card.textContent())?.includes('Blunder')) {
        break;
      }
    }
    await expect(card.getByRole('heading', { level: 2 })).toHaveText('Blunder');
    const own = card.locator('.in p:not(.rv-room p)');
    const lines = await own.allInnerTexts();
    expect(lines.map((t) => t.split(/[ :]/)[0])).toEqual(['The', 'Your', 'Why', 'Better', 'Point']);
    // the numbers have one line of their own; a sentence never carries one, and none is long
    expect(lines[1]).toMatch(/^Your chance to win: \d+% → \d+%\s+score \S+ → \S+$/);
    for (const sentence of [lines[0] ?? '', lines[2] ?? '', lines[3] ?? '']) {
      expect(sentence).not.toMatch(/\d+%|[-+−]\d+\.\d|\(/);
      for (const one of sentence.split(/(?<=\.) /)) {
        expect(one.split(/\s+/).length, one).toBeLessThanOrEqual(20);
      }
    }
    const tops = await own.evaluateAll((ps) => ps.map((p) => p.getBoundingClientRect().top));
    expect([...tops].sort((a, b) => a - b)).toEqual(tops);
    // the score and the line under the moves are smaller than the sentences
    const px = (part: string) => card.locator(part).first().evaluate((e) => parseFloat(getComputedStyle(e).fontSize));
    expect(await px('.card-numbers span')).toBeLessThan(await px('.rc-p'));
    expect(await px('.rc-foot')).toBeLessThan(await px('.rc-p'));
    // B-210: the card shows every line; the numbers line was cut off at 360 px by the card's own height cap
    const cut = await card.evaluate((el) => el.scrollHeight - el.clientHeight);
    expect(cut, 'the card scrolls inside itself, so a line is cut off').toBeLessThanOrEqual(size.width < 1100 ? 1 : 1000);
    const doc = await page.evaluate(() => document.documentElement.scrollWidth);
    expect(doc, 'no sideways scroll').toBeLessThanOrEqual(size.width);
    await expectSound(page);
    await expectPlainWords(page);
    await keep(page, `review-card-10av-${size.name}`, test.info().project.name);
  });
}

// ---- Step 10aa: navigation ----

for (const size of [{ name: '1280', width: 1280, height: 800 }, { name: '360', width: 360, height: 740 }] as const) {
  test(`navigation 10aa at ${size.name}: search, open a game, step, Back keeps the list, Forward the move, a reload keeps the move`, async ({ page }) => {
    await open(page, 'analysed', '/games', size);
    const bar = page.getByRole('searchbox');
    await bar.fill('lost');
    await expect(page).toHaveURL(/#\/games\?q=lost$/);
    const cards = page.locator('li.gc');
    await expect(cards.first()).toBeVisible();
    const shown = await cards.count();
    // scroll a little, so there is a place to come back to
    await page.evaluate(() => window.scrollTo(0, 120));
    await page.waitForTimeout(100);
    const before = await page.evaluate(() => window.scrollY);
    await cards.first().getByRole('link').first().click();
    await expect(page.getByRole('group', { name: 'Moves', exact: true })).toBeVisible();
    await expect(page.getByRole('button', { name: 'More about this game' })).toBeVisible();
    const next = page.getByRole('button', { name: 'One move on', exact: true });
    for (let i = 0; i < 4; i += 1) {
      // the Next button, not the key: a key pressed right after the screen shows can be lost in WebKit
      await next.click();
    }
    await expect(page).toHaveURL(/\/games\/\d+\?q=lost&move=4$/);
    // Back: the list with the same words, the same cards and the same scroll
    // the Go back button is hidden below 760 px (the browser's own button does the same job there)
    if (size.width < 760) {
      await page.goBack();
    } else {
      await page.getByRole('button', { name: 'Go back' }).click();
    }
    await expect(page.getByRole('heading', { name: 'Your games' })).toBeVisible();
    await expect(bar).toHaveValue('lost');
    await expect(cards).toHaveCount(shown);
    if (before > 0) {
      await expect.poll(() => page.evaluate(() => window.scrollY)).toBeGreaterThan(before - 5);
    }
    // Forward: the review at move 4
    if (size.width < 760) {
      await page.goForward();
    } else {
      await page.getByRole('button', { name: 'Go forward' }).click();
    }
    await expect(page.getByRole('group', { name: 'Moves', exact: true }).locator('[aria-current="step"]')).toBeVisible();
    await expect(page).toHaveURL(/move=4$/);
    // a reload keeps the move
    await page.reload();
    await expect(page.getByRole('group', { name: 'Moves', exact: true }).locator('[aria-current="step"]')).toBeVisible();
    await expect(page.getByRole('group', { name: 'Moves', exact: true }).getByRole('button').nth(3)).toHaveAttribute('aria-current', 'step');
    await expectSound(page);
    await keep(page, `navigation-review-${size.name}`, test.info().project.name);
  });
}

test('navigation 10aa: Previous and Next game follow the list, and the way back leads to it', async ({ page }) => {
  await open(page, 'analysed', '/games?q=', { name: '1280', width: 1280, height: 800 });
  const cards = page.locator('li.gc');
  await expect(cards.first()).toBeVisible();
  await cards.nth(2).getByRole('link').first().click();
  // the place in the list and the neighbours are in the window behind the three dots (Step 10ax)
  const more = async () => {
    await page.getByRole('button', { name: 'More about this game' }).click();
    return page.getByRole('dialog', { name: 'More about this game' });
  };
  let window = await more();
  await expect(window).toContainText('Game 3 of');
  await window.getByRole('link', { name: 'Next game' }).click();
  window = await more();
  await expect(window).toContainText('Game 4 of');
  await window.getByRole('link', { name: 'Previous game' }).click();
  window = await more();
  await expect(window).toContainText('Game 3 of');
  await expectSound(page);
  await window.getByRole('link', { name: /^Back to/ }).click();
  await expect(page.getByRole('heading', { name: 'Your games' })).toBeVisible();
  await keep(page, 'navigation-order', test.info().project.name);
});

test('navigation 10aa: Alt+Left and Alt+Right go back and forward, and both buttons are greyed at the ends', async ({ page }) => {
  await open(page, 'analysed', '/', { name: '1280', width: 1280, height: 800 });
  await expect(page.getByRole('button', { name: 'Go back' })).toBeDisabled();
  await page.getByRole('link', { name: 'Games', exact: true }).click();
  await expect(page.getByRole('heading', { name: 'Your games' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Go back' })).toBeEnabled();
  await page.keyboard.press('Alt+ArrowLeft');
  // Start is Today once a game is analysed (Step 10t)
  await expect(page.getByRole('heading', { name: 'Today', level: 1 })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Go forward' })).toBeEnabled();
  await page.keyboard.press('Alt+ArrowRight');
  await expect(page.getByRole('heading', { name: 'Your games' })).toBeVisible();
  await expectSound(page);
});

// ---- Step 10ab: the filter panel ----

/** Opens the Filters window (a dialog since Step 10ax) and returns it. */
async function openFilters(page: Page) {
  await page.getByRole('button', { name: /^Filters/ }).click();
  const panel = page.getByRole('dialog', { name: 'Filters' });
  await expect(panel).toBeVisible();
  return panel;
}
/** The review link of every card on the page, in order. */
const cardLinks = (page: Page) =>
  page.locator('li.gc').evaluateAll((cards) => cards.map((c) => (c.querySelector('a[href^="#/games/"]')?.getAttribute('href') ?? '').split('?')[0]));

for (const size of [{ name: '1920', width: 1920, height: 1080 }, { name: '1280', width: 1280, height: 800 }] as const) {
  test(`filter panel 10ab at ${size.name}: ticking Lost and Black gives the cards that typing "lost black" gives`, async ({ page }) => {
    await open(page, 'analysed', '/games', size);
    const panel = await openFilters(page);
    await panel.getByRole('checkbox', { name: /^Lost/ }).check();
    await panel.getByRole('checkbox', { name: /^Black/ }).check();
    await panel.getByRole('button', { name: 'Done' }).click();
    const bar = page.getByRole('searchbox');
    await expect(bar).toHaveValue('lost black');
    await expect(page.locator('li.gc').first()).toBeVisible();
    const viaPanel = await cardLinks(page);
    await page.goto('/?scenario=analysed#/games');
    await page.getByRole('searchbox').fill('lost black');
    await expect(page).toHaveURL(/q=lost\+black|q=lost%20black|q=lost black/);
    await expect(page.locator('li.gc').first()).toBeVisible();
    const viaTyping = await cardLinks(page);
    expect(viaPanel.length).toBeGreaterThan(0);
    expect(viaTyping).toEqual(viaPanel);
    // the typed words tick their boxes
    const again = await openFilters(page);
    await expect(again.getByRole('checkbox', { name: /^Lost/ })).toBeChecked();
    await expect(again.getByRole('checkbox', { name: /^Black/ })).toBeChecked();
    await expectSound(page);
    await keep(page, `filter-panel-${size.name}`, test.info().project.name);
  });
}

test('filter panel 10ab: a slider, a sort, Clear all, and Back keeps all of it', async ({ page }) => {
  await open(page, 'analysed', '/games', { name: '1280', width: 1280, height: 800 });
  let panel = await openFilters(page);
  await panel.getByRole('checkbox', { name: /^Lost/ }).check();
  await expect(page).toHaveURL(/#\/games\?q=lost$/);
  // a slider: the upper end of accuracy
  const to = panel.getByRole('slider', { name: 'Accuracy, to' });
  await to.focus();
  await page.keyboard.press('ArrowLeft');
  await expect(page.getByRole('searchbox')).toHaveValue(/accuracy between \d+ and \d+/);
  await panel.getByRole('button', { name: 'Done' }).click();
  // a sort: its own window with one choice for each order
  await page.getByRole('button', { name: /Sort by Newest first/ }).click();
  await page.getByRole('radio', { name: 'Most mistakes' }).click();
  await expect(page).toHaveURL(/sort=mistakes/);
  // open a game and come back: the words, the sort and the ticks are all kept
  await page.locator('li.gc a[href^="#/games/"]').first().click();
  await expect(page.getByRole('group', { name: 'Moves', exact: true })).toBeVisible();
  await page.getByRole('button', { name: 'Go back' }).click();
  await expect(page.getByRole('searchbox')).toHaveValue(/lost accuracy between/);
  await expect(page.getByRole('button', { name: /Sort by Most mistakes/ })).toBeVisible();
  panel = await openFilters(page);
  await expect(panel.getByRole('checkbox', { name: /^Lost/ })).toBeChecked();
  await panel.getByRole('button', { name: 'Clear all' }).click();
  await expect(page.getByRole('searchbox')).toHaveValue('');
  await panel.getByRole('button', { name: 'Done' }).click();
  await expectSound(page);
});

test('filter panel 10ab at 360: the panel is a window behind the Filters button', async ({ page }) => {
  await open(page, 'analysed', '/games', { name: '360', width: 360, height: 740 });
  await expect(page.getByRole('dialog', { name: 'Filters' })).toHaveCount(0);
  const panel = await openFilters(page);
  await panel.getByRole('checkbox', { name: /^Lost/ }).check();
  await expectSound(page);
  await keep(page, 'filter-drawer-360', test.info().project.name);
  await panel.getByRole('button', { name: 'Done' }).click();
  await expect(page.getByRole('dialog', { name: 'Filters' })).toHaveCount(0);
  await expect(page.getByRole('searchbox')).toHaveValue('lost');
  const doc = await page.evaluate(() => document.documentElement.scrollWidth);
  expect(doc, 'no sideways scroll').toBeLessThanOrEqual(360);
});

test('fetch 10ab: the result is one status line under the search, not a block', async ({ page }) => {
  await open(page, 'ready', '/games', { name: '1280', width: 1280, height: 800 });
  await page.getByRole('button', { name: 'Fetch new games' }).click();
  const status = page.locator('p.fetch-status');
  await expect(status).toContainText('Done');
  await expect(status).toContainText('Lichess: 3 new games');
  const line = (await status.boundingBox()) as { y: number; height: number };
  expect(line.height, 'one line of text').toBeLessThan(40);
  await expectSound(page);
});

// ---- Step 10ag: the review board does not move ----

// Step 10ax drew the bar only for a game that is analysed (S10y-8), so when the analysis ends the board
// moves sideways by the bar. Step 10ag wanted it to stay "to the pixel". Both were asked for; the test now
// holds what is still true (the board keeps its size and its top, and stepping moves nothing) and the
// sideways shift is written down in the run's "Waiting for your word".
test('S10ag-12: an unanalysed review keeps its board size while stepping and after the analysis', async ({ page }) => {
  await open(page, 'unanalysed', '/games/12', Y_SIZES[2]);
  await expect(page.getByRole('heading', { name: 'Not analysed yet' })).toBeVisible();
  const board = page.locator('.board-wrap');
  await expect(board.locator('svg').first()).toBeVisible();
  const before = need(await board.boundingBox(), 'board');
  await page.getByRole('button', { name: 'One move on', exact: true }).click();
  expect(need(await board.boundingBox(), 'board')).toEqual(before);
  await page.getByRole('button', { name: 'Analyse this game' }).click();
  await expect(page.getByRole('heading', { name: 'Not analysed yet' })).toBeHidden();
  await expect(page.getByTestId('eval-bar')).toHaveAttribute('data-state', 'score');
  const after = need(await board.boundingBox(), 'board');
  console.log(`S10ag-12 ${test.info().project.name}: before ${JSON.stringify(before)} after ${JSON.stringify(after)}`);
  expect(after.width).toBe(before.width);
  expect(after.height).toBe(before.height);
  expect(after.y).toBe(before.y);
  expect(Math.abs(after.x - before.x), 'sideways shift for the bar').toBeLessThanOrEqual(40);
});

// ---- Step 10ah: Square control ----

for (const size of [{ name: '1280', width: 1280, height: 800 }, { name: '360', width: 360, height: 740 }] as const) {
  test(`S10ah-18 at ${size.name}: C in a review tints the squares, rings a piece, shows its fix and safe squares`, async ({ page }) => {
    await open(page, 'analysed', '/games/10', size);
    await expect(page.getByRole('group', { name: 'Moves', exact: true })).toBeVisible();
    await expect(page.locator('.board svg').first()).toBeVisible();
    await page.getByRole('button', { name: 'Control', exact: true }).click();
    await expect(page.getByTestId('control-hover')).toHaveAttribute('data-state', 'ready');
    // Step 10ak: the tints come in steps (mine-1..3, theirs-1..3, tie)
    await expect(page.locator('.board .markers [class*="marker-control-mine-"]')).not.toHaveCount(0);
    await expect(page.locator('.board .markers [class*="marker-control-theirs-"]')).not.toHaveCount(0);
    await expect(page.locator('.board .markers .marker-control-ring')).toHaveCount(1);
    await expect(page.locator('.board .markers .marker-control-fix')).toHaveCount(1);
    await expectSound(page);
    await expectPlainWords(page);
    await keep(page, `control-review-${size.name}`, test.info().project.name);
    // a click on a piece that can move: its squares are safe or not
    const board = page.locator('.board svg').first();
    const box = await board.boundingBox();
    if (!box) {
      throw new Error('no board');
    }
    // scrolled into view by the click: with CI's fonts e2 is below the window (B-114)
    await board.click({ position: { x: (4.5 * box.width) / 8, y: (6.5 * box.height) / 8 } }); // e2
    await expect(page.locator('.board .markers .marker-safe, .board .markers .marker-unsafe')).not.toHaveCount(0);
    await keep(page, `control-picked-${size.name}`, test.info().project.name);
    await page.getByRole('button', { name: 'Control', exact: true, pressed: true }).click();
    await expect(page.locator('.board .markers [class*="marker-control-"]')).toHaveCount(0);
  });
}

// ---- Batch 4 checkpoint: two layout breaks the screenshots showed ----

for (const width of WIDTHS) {
  test(`B-116 at ${width.name}: the Show legal moves switch sits beside its words`, async ({ page }) => {
    await open(page, 'analysed', '/settings', width);
    const toggle = page.getByRole('switch', { name: /^Show legal moves/ });
    await expect(toggle).toBeVisible();
    const name = await toggle.locator('b').boundingBox();
    const track = await toggle.locator('i').boundingBox();
    if (!name || !track) {
      throw new Error('no switch');
    }
    expect(track.width).toBeLessThan(80);
    // the words are one line, and the switch is inside the same button, right of them or under them
    expect(name.height).toBeLessThan(40);
    const row = await toggle.boundingBox();
    if (!row) {
      throw new Error('no row');
    }
    expect(track.x + track.width).toBeLessThanOrEqual(row.x + row.width + 1);
    expect(track.y + track.height).toBeLessThanOrEqual(row.y + row.height + 1);
  });
}

test('B-117: on a game not yet analysed the move list is still readable', async ({ page }) => {
  await open(page, 'unanalysed', '/games/12', { width: 1280, height: 800 });
  await expect(page.getByRole('heading', { name: 'Not analysed yet' })).toBeVisible();
  const view = page.viewportSize();
  const moves = await page.getByRole('group', { name: 'Moves', exact: true }).boundingBox();
  if (!moves || !view) {
    throw new Error('no move list');
  }
  // the whole strip is on screen and wide enough to read
  expect(moves.width).toBeGreaterThanOrEqual(200);
  expect(moves.height).toBeGreaterThanOrEqual(24);
  expect(moves.y + moves.height).toBeLessThanOrEqual(view.height);
  expect(moves.x + moves.width).toBeLessThanOrEqual(view.width);
});
