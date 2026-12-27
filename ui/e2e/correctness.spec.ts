import { expect, test } from '@playwright/test';
import { expectSound, keep, problems, watch } from './support';

// Step 10al: Show threats says when there is none, Settings holds the endgame tablebases, About
// opens How the numbers work, and the drill rows say where each verdict comes from.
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
  test(`S10al-15 threats at ${width.name}: the line says what the arrow is`, async ({ page }) => {
    await page.setViewportSize({ width: width.width, height: width.height });
    await page.goto('/?scenario=analysed#/play');
    await page.getByRole('group', { name: 'You play' }).getByRole('button', { name: 'White', exact: true }).click();
    await page.getByRole('group', { name: 'Assist' }).getByRole('button', { name: 'Coach', exact: true }).click();
    await page.getByRole('button', { name: 'Start game' }).click();
    await expect(page.getByRole('heading', { name: 'Your move', level: 2 })).toBeVisible();
    const line = page.getByTestId('threat-line');
    await expect(line).toHaveCount(0);
    await page.getByRole('group', { name: 'Help' }).getByRole('button', { name: 'Threats' }).click();
    await expect(line).toHaveText('The arrow shows what the other side threatens.');
    await expectSound(page);
    await keep(page, `threats-${width.name}`, test.info().project.name);
  });

  test(`S10al-19 tablebases at ${width.name}: download, Ready, remove`, async ({ page }) => {
    await page.setViewportSize({ width: width.width, height: width.height });
    await page.goto('/?scenario=analysed#/settings');
    const area = page.getByRole('region', { name: 'Endgame tablebases' });
    await expect(area.getByRole('button', { name: 'Download (396 MB)' })).toBeVisible();
    await expectSound(page);
    await area.scrollIntoViewIfNeeded();
    await keep(page, `tablebases-none-${width.name}`, test.info().project.name);
    await area.getByRole('button', { name: 'Download (396 MB)' }).click();
    await expect(area.getByRole('progressbar', { name: 'Download progress' })).toBeVisible();
    await expectSound(page);
    await keep(page, `tablebases-busy-${width.name}`, test.info().project.name);
    await expect(area.getByText('Ready: all 145 files (396 MB).')).toBeVisible();
    await expectSound(page);
    await area.getByRole('button', { name: 'Remove the files' }).click();
    await expect(area.getByRole('button', { name: 'Download (396 MB)' })).toBeVisible();
  });

  test(`S10al-22 numbers at ${width.name}: About opens How the numbers work`, async ({ page }) => {
    await page.setViewportSize({ width: width.width, height: width.height });
    await page.goto('/?scenario=analysed#/about');
    await page.getByRole('link', { name: 'How the numbers work' }).click();
    await expect(page.getByRole('heading', { level: 1, name: 'How the numbers work' })).toBeVisible();
    await expectSound(page);
    await keep(page, `numbers-${width.name}`, test.info().project.name);
  });

  test(`S10al-20 drills at ${width.name}: each row says where its verdict comes from`, async ({ page }) => {
    await page.setViewportSize({ width: width.width, height: width.height });
    await page.goto('/?scenario=analysed#/play');
    const section = page.getByRole('region', { name: 'Endgame drills' });
    await expect(section).toContainText('(engine estimate)');
    await section.getByRole('link', { name: 'All drills' }).click();
    const list = page.getByRole('list', { name: 'All endgames' });
    await expect(list).toContainText('(engine estimate)');
    await expect(list).toContainText('(tablebase)');
    await expectSound(page);
    await keep(page, `drill-sources-${width.name}`, test.info().project.name);
  });
}
