// Step 10bf: get a puzzle wrong, find it under Got wrong with today's date, try it again, solve it,
// and see it under Solved.
import { expect, test, type Page } from '@playwright/test';
import { expectSound, problems, watch } from './support';

test.beforeEach(({ page }) => {
  watch(page);
});

test.afterEach(({ page }) => {
  expect(problems.get(page), 'console errors and failed requests').toEqual([]);
});

async function typeMove(page: Page, move: string) {
  const box = page.getByLabel('Your move');
  if (!(await box.isVisible())) {
    await page.getByRole('button', { name: 'Type a move' }).click();
  }
  await box.fill(move);
  await page.getByRole('button', { name: 'Play', exact: true }).click();
}

/** Every button of the finished card shows its whole name, inside the card. */
async function buttonsFit(page: Page) {
  const cut = await page.locator('.acts').evaluate((row) => {
    const card = row.getBoundingClientRect();
    return [...row.children]
      .filter((b) => b.scrollWidth > b.clientWidth + 1 || b.scrollHeight > b.clientHeight + 1 || b.getBoundingClientRect().right > card.right + 1)
      .map((b) => b.textContent);
  });
  expect(cut, 'buttons cut off').toEqual([]);
}

const toPuzzles = (page: Page) => page.getByRole('navigation', { name: 'Main' }).getByRole('link', { name: 'Puzzles' }).click();

for (const size of [
  { width: 1280, height: 720 },
  { width: 1100, height: 760 },
]) {
  test(`a wrong puzzle is found and done again at ${String(size.width)} x ${String(size.height)}`, async ({ page }) => {
    await page.setViewportSize(size);
    await page.goto('/?scenario=hub#/puzzles/1');
    await typeMove(page, 'd3');
    await expect(page.getByText(/Not quite/)).toBeVisible();

    await toPuzzles(page);
    await page.getByRole('button', { name: 'All 3 puzzles' }).click();
    await expect(page.getByRole('heading', { level: 1, name: 'All puzzles and endgames' })).toBeVisible();
    await page.getByRole('button', { name: /^Got wrong/ }).click();
    const cards = page.getByRole('list', { name: 'All puzzles' }).getByRole('listitem');
    await expect(cards).toHaveCount(1);
    const today = await page.evaluate(() => new Date().toLocaleDateString('en-GB', { day: 'numeric', month: 'short', year: 'numeric' }));
    await expect(cards.first()).toContainText(`Got wrong, ${today}, `);
    await expectSound(page);

    await cards.first().click();
    await typeMove(page, 'd4');
    await expect(page.getByRole('heading', { name: 'Solved' })).toBeVisible();
    await buttonsFit(page);
    await page.getByRole('group', { name: 'This puzzle' }).getByRole('button', { name: 'Try again' }).click();
    await expect(page.getByText(/Practice\. It still comes back on /)).toBeVisible();
    await expectSound(page);
    await typeMove(page, 'd4');
    await expect(page.getByRole('heading', { name: 'Solved' })).toBeVisible();

    await toPuzzles(page);
    await page.getByRole('button', { name: 'All 3 puzzles' }).click();
    await page.getByRole('button', { name: /^Solved/ }).click();
    await expect(cards).toHaveCount(1);
    await expect(cards.first()).toContainText(`Solved, ${today}, `);

    // the chip stays on across the switch: take it off to see every endgame
    await page.getByRole('button', { name: /^Solved/ }).click();
    await page.getByRole('button', { name: 'Endgames', exact: true }).click();
    await expect(page.getByRole('list', { name: 'All endgames' })).toBeVisible();
    await expectSound(page);
  });
}
