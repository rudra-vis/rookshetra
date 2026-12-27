// Step 10ar: the Moments view of the Games screen at full width and at 360 px: his sentence read
// as chips with the skipped words, the moves with their boards and sentences, the filter panel, a
// click that opens the review at that move, a word nobody knows, and the empty state.
import { expect, type Page, test } from '@playwright/test';
import { expectPlainWords, expectSound, problems, watch } from './support';

const WIDTHS = [
  { name: '1280', width: 1280, height: 800 },
  { name: '360', width: 360, height: 740 },
] as const;

/** A fresh load of the address: the Games screen reads `?q=` when it first opens, not on a later hash change. */
async function load(page: Page, url: string) {
  await page.goto('about:blank');
  await page.goto(url);
}

const SENTENCE = 'where I lost huge due to wrong castle';

test.beforeEach(({ page }) => {
  watch(page);
});

test.afterEach(({ page }) => {
  expect(problems.get(page), 'console errors and failed requests').toEqual([]);
});

for (const width of WIDTHS) {
  test(`moments at ${width.name}: his sentence, the panel, a click to the review, unknown and empty`, async ({ page }, info) => {
    await page.setViewportSize({ width: width.width, height: width.height });
    // at most 20 pictures a step: two of the six are kept for Chromium only
    const shot = async (name: string, both = true) => {
      if (both || info.project.name === 'chromium') {
        await page.screenshot({ path: `../docs/evidence/step-10ar/${name}-${width.name}-${info.project.name}.png`, fullPage: true });
      }
    };

    // the switch on Games
    await page.goto('/?scenario=analysed#/games');
    await page.getByRole('button', { name: 'Moments' }).click();
    await expect(page.getByRole('heading', { name: 'Your moves' })).toBeVisible();
    await expect(page.getByRole('button', { name: 'Moments' })).toHaveAttribute('aria-pressed', 'true');
    await shot('all-moves', false);

    // his sentence: three chips, one quiet 'skipped' note, one move with its board and sentence
    await load(page, `/?scenario=analysed#/games?view=moments&q=${encodeURIComponent(SENTENCE)}`);
    const chips = page.getByRole('list', {
      name: 'What the search understood',
    });
    await expect(chips.getByText(/^lost/)).toBeVisible();
    await expect(chips.getByText(/^huge/)).toBeVisible();
    await expect(chips.getByText(/^castle/)).toBeVisible();
    await expect(chips.getByText('skipped: where, I, due, to, wrong')).toBeVisible();
    await expect(page.getByRole('status').filter({ hasText: '1 move in 1 game' })).toBeVisible();
    const card = page.getByRole('list', { name: 'Matching moves' }).getByRole('listitem').first();
    await expect(card.getByRole('img', { name: /Position before 5\. O-O/ })).toBeVisible();
    await expect(card.getByText(/leaves your knight on f6 hanging/)).toBeVisible();
    await expect(card.getByText(/vs Rival One · 12 Nov 2026 · lost/)).toBeVisible();
    await expectSound(page);
    await expectPlainWords(page);
    await shot('sentence');

    // the window counts what a click would find (a dialog behind the Filters button, Step 10ax)
    await page.getByRole('button', { name: /^Filters/ }).click();
    const panel = page.getByRole('dialog', { name: 'Filters' });
    await expect(panel.getByRole('checkbox', { name: /blunder/ })).toBeVisible();
    await expectSound(page);
    await shot('panel');
    await panel.getByRole('button', { name: 'Done' }).click();

    // a click lands on that move in the review
    await card.getByRole('link', { name: '5. O-O' }).click();
    await expect(page).toHaveURL(/#\/games\/10\?move=9/);
    // wait for the review itself, with its pieces drawn (the Moments heading is still on screen
    // until the route changes), the breadcrumb goes back to the Moments, no next game
    await expect(page.getByRole('heading', { name: 'ann_plays vs rival2' })).toBeVisible();
    const board = page.getByRole('img', { name: 'Position after 5. O-O' });
    await expect(board).toBeVisible();
    // all 32 pieces are drawn (move 5 is early; a sprite that is missing would draw none)
    await expect(board.locator('g[data-piece]')).toHaveCount(32);
    await expect(page.locator('text[data-piece]')).toHaveCount(0);
    await page.getByRole('button', { name: 'More about this game' }).click();
    await expect(page.getByRole('dialog', { name: 'More about this game' }).getByRole('link', { name: /^Back to Moments/ })).toBeVisible();
    await page.keyboard.press('Escape');
    await expectSound(page);
    await shot('review');

    // a word nobody knows is shown back; a search with no moves says so
    await load(page, `/?scenario=analysed#/games?view=moments&q=${encodeURIComponent('lost flibber')}`);
    await expect(page.getByText('not understood: flibber')).toBeVisible();
    await expectSound(page);
    await shot('unknown', false);
    await load(page, `/?scenario=analysed#/games?view=moments&q=${encodeURIComponent('won huge')}`);
    await expect(page.getByRole('heading', { name: 'No moves match' })).toBeVisible();
    await expectSound(page);
    await shot('empty');
  });
}
