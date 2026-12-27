// Step 10bp: a game the engine is on says so on its review, with how far it is, whoever started the analysis.
import { expect, test } from '@playwright/test';
import { expectSound, keep, problems, watch } from './support';

test.beforeEach(({ page }) => {
  watch(page);
});

test.afterEach(({ page }) => {
  expect(problems.get(page), 'console errors and failed requests').toEqual([]);
});

for (const [name, width, height] of [
  ['1280', 1280, 800],
  ['360', 360, 740],
  ['1920', 1920, 1080],
] as const) {
  test(`review at ${name}: the background queue is on this game`, async ({ page }) => {
    await page.setViewportSize({ width, height });
    await page.goto('/?scenario=queued#/games/12');
    await expect(page.getByRole('heading', { name: 'Analysing now' })).toBeVisible();
    await expect(page.getByText('Checking every move: 5 of 8')).toBeVisible();
    await expect(page.getByRole('progressbar', { name: 'Analysis progress' })).toBeVisible();
    await expect(page.getByRole('button', { name: 'Analyse this game' })).toHaveCount(0);
    await expect(page.getByText('Something went wrong')).toHaveCount(0);
    await expectSound(page);
    await keep(page, `review-analysing-${name}`, test.info().project.name);
  });
}
