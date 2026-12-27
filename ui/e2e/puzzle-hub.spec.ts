// Step 10n: the puzzle hub with all its sections, empty, and the redirect from the old Due today address.
import { expect, test } from '@playwright/test';
import { expectPlainWords, expectSound, problems, watch } from './support';

const WIDTHS = [
  { name: '1280', width: 1280, height: 800 },
  { name: '360', width: 360, height: 740 },
] as const;

test.beforeEach(({ page }) => {
  watch(page);
});

test.afterEach(({ page }) => {
  expect(problems.get(page), 'console errors and failed requests').toEqual([]);
});

for (const width of WIDTHS) {
  test(`hub at ${width.name}: every section, then empty, then the old /due address`, async ({ page }, info) => {
    await page.setViewportSize({ width: width.width, height: width.height });
    const shot = (name: string) =>
      page.screenshot({ path: `../docs/evidence/step-10n/${name}-${width.name}-${info.project.name}.png`, fullPage: true });

    // all sections: a review due, a new puzzle, a missed win, a streak and endgames due
    await page.goto('/?scenario=hub#/puzzles');
    await expect(page.getByRole('heading', { name: 'Puzzles', level: 1 })).toBeVisible();
    await expect(page.getByRole('region', { name: 'Your puzzles in numbers' })).toContainText('4days in a row');
    await expect(page.getByRole('region', { name: 'The next puzzle' })).toBeVisible();
    await expect(page.getByRole('heading', { name: 'Train one mistake' })).toBeVisible();
    await expect(page.getByRole('link', { name: /^Hung a piece 1/ })).toBeVisible();
    await expect(page.getByRole('link', { name: /^Missed a win 1/ })).toBeVisible();
    await expect(page.getByRole('link', { name: '2 endgames' })).toBeVisible();
    await expect(page.getByRole('navigation', { name: 'Main' }).getByRole('link', { name: 'Due today' })).toHaveCount(0);
    await expectSound(page);
    await expectPlainWords(page);
    await shot('hub-all-sections');

    // empty: no puzzles at all
    await page.goto('/?scenario=returning#/puzzles');
    await expect(page.getByRole('heading', { name: 'No puzzles yet' })).toBeVisible();
    await expectSound(page);
    await shot('hub-empty');

    // the old address lands on the hub
    await page.goto('/?scenario=hub#/due');
    await expect(page.getByRole('heading', { name: 'Puzzles', level: 1 })).toBeVisible();
    await expect(page).toHaveURL(/#\/puzzles$/);
    await shot('hub-from-due');
  });
}
