// Step 10aw: Play from here, the games played from a game, Download PGN.
import { expect, test, type Page } from '@playwright/test';
import { expectSound, keep, problems, watch } from './support';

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

/** From any screen: the first game of the list, two moves in, Play from here. */
async function playFromHereInAnOldGame(page: Page) {
  await page.getByRole('link', { name: 'Games' }).click();
  await page.getByRole('list', { name: 'Your games' }).getByRole('link', { name: /against/i }).first().click();
  await page.getByRole('group', { name: 'Moves', exact: true }).waitFor();
  await page.getByRole('button', { name: 'One move on' }).click();
  await page.getByRole('button', { name: 'One move on' }).click();
  await page.getByRole('button', { name: 'Play from here', exact: true }).click();
}

for (const width of WIDTHS) {
  test(`play from here at ${width.name}: a drill left open does not come back`, async ({ page }, info) => {
    await page.setViewportSize({ width: width.width, height: width.height });
    await page.goto('/?scenario=drills#/play');
    await page.getByRole('button', { name: /the drill vs loosepawn_rk/ }).click();
    await expect(page.getByRole('heading', { name: 'Endgame drill' })).toBeVisible();

    await playFromHereInAnOldGame(page);

    const panel = page.getByRole('region', { name: 'New game' });
    await expect(panel.getByRole('heading', { name: /^Play on from move/ })).toBeVisible();
    await expect(page.getByRole('heading', { name: 'Endgame drill', exact: true })).toHaveCount(0);
    await expect(panel.getByTestId('from-position').locator('svg')).toBeVisible();
    await expectSound(page);
    await keep(page, `10aw-from-position-${width.name}`, info.project.name);
  });
}
