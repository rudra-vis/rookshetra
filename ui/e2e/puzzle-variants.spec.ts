// Step 10ap: a puzzle shown colour swapped, a Punish it puzzle and the hub's Punish it section.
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
  test(`looks and Punish it at ${width.name}: the hub section, a swapped puzzle and a Punish it puzzle`, async ({ page }, info) => {
    await page.setViewportSize({ width: width.width, height: width.height });
    const shot = (name: string) =>
      page.screenshot({ path: `../docs/evidence/step-10ap/${name}-${width.name}-${info.project.name}.png`, fullPage: true });

    await page.goto('/?scenario=variants#/puzzles');
    await page.goto('/?scenario=variants#/puzzles?all=1');
    await expect(page.getByRole('heading', { name: 'All puzzles' })).toBeVisible();
    await expect(page.getByRole('group', { name: 'Filters' }).getByRole('button', { name: /^Punish it/ })).toContainText('1');
    await expectSound(page);
    await shot('hub-punish-it');

    // a colour swapped puzzle: Black to move, and the look is named only after the end
    await page.goto('/?scenario=variants#/puzzles/1');
    await expect(page.getByRole('heading', { name: 'Find the best move' })).toBeVisible();
    await expect(page.getByText('Black to move').first()).toBeVisible();
    await expect(page.getByText(/shown colour swapped/)).toHaveCount(0);
    await expectSound(page);
    await expectPlainWords(page);
    await shot('puzzle-colour-swapped');
    await page.getByRole('button', { name: 'Type a move' }).click();
    await page.getByLabel('Your move').fill('d5');
    await page.getByRole('button', { name: 'Play', exact: true }).click();
    await expect(page.getByText(/This puzzle was shown colour swapped/)).toBeVisible();
    await shot('puzzle-colour-swapped-after');

    // Punish it: the opponent's side, and what it is
    await page.goto('/?scenario=variants#/puzzles/5');
    await expect(page.getByRole('heading', { name: 'Find what they missed' })).toBeVisible();
    await expect(page.getByText('Black to move').first()).toBeVisible();
    await expect(page.getByText(/You play their side/)).toBeVisible();
    await expectSound(page);
    await expectPlainWords(page);
    await shot('punish-it');
  });
}
