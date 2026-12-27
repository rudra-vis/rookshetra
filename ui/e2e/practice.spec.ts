// Step 10aq: "Train this theme" on the Puzzles hub, a Lichess practice puzzle, and More like this.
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
  test(`practice at ${width.name}: the hub section, a Lichess puzzle, More like this and the About credit`, async ({ page }, info) => {
    await page.setViewportSize({ width: width.width, height: width.height });
    const shot = (name: string) =>
      page.screenshot({ path: `../docs/evidence/step-10aq/${name}-${width.name}-${info.project.name}.png`, fullPage: true });

    await page.goto('/?scenario=hub#/puzzles');
    const section = page.getByRole('region', { name: 'Train this theme' });
    await expect(section).toBeVisible();
    await expect(section.getByRole('link', { name: 'Fork' })).toBeVisible();
    await expectSound(page);
    await section.scrollIntoViewIfNeeded();
    await shot('hub-train-this-theme');

    await section.getByRole('link', { name: 'Fork' }).click();
    await expect(page.getByRole('heading', { name: 'Find the best move' })).toBeVisible();
    await expect(page.getByText('Fork', { exact: true }).first()).toBeVisible();
    await expect(page.getByText(/From the Lichess puzzle database, puzzle/)).toBeVisible();
    await expectSound(page);
    await expectPlainWords(page);
    await shot('practice-puzzle');
    await page.getByRole('button', { name: 'Type a move' }).click();
    await page.getByLabel('Your move').fill('d4');
    await page.getByRole('button', { name: 'Play', exact: true }).click();
    await expect(page.getByText('Correct. d4 is the move.')).toBeVisible();
    await shot('practice-puzzle-solved');

    // More like this: one of his own puzzles with a theme, after it ends
    await page.goto('/?scenario=hub#/puzzles/1');
    await expect(page.getByRole('link', { name: 'More like this' })).toHaveCount(0);
    await page.getByRole('button', { name: 'Type a move' }).click();
    await page.getByLabel('Your move').fill('d4');
    await page.getByRole('button', { name: 'Play', exact: true }).click();
    await expect(page.getByRole('link', { name: 'More like this' })).toBeVisible();
    await shot('more-like-this');

    await page.goto('/?scenario=hub#/about');
    await expect(page.getByText(/public domain/)).toBeVisible();
    await shot('about-credit');
  });
}
