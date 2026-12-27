// Step 10o: the hub's theme, family and phase chips, the filter at work, and a puzzle that names its theme only at the end.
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
  test(`themes at ${width.name}: chips with counts, a filter, and the theme after the puzzle`, async ({ page }, info) => {
    await page.setViewportSize({ width: width.width, height: width.height });
    const shot = (name: string) =>
      page.screenshot({ path: `../docs/evidence/step-10o/${name}-${width.name}-${info.project.name}.png`, fullPage: true });

    // all puzzles, with a choice for each theme, family and phase some puzzle has, and how many (Step 10ax)
    await page.goto('/?scenario=analysed#/puzzles?all=1');
    await expect(page.getByRole('heading', { name: 'All puzzles' })).toBeVisible();
    // Step 10bj: the app's own drop-downs; each opens its rows in the small window
    const menu = (label: string) => page.getByRole('combobox', { name: label });
    const rows = async (label: string) => {
      await menu(label).click();
      const names = await page.getByRole('listbox', { name: label }).getByRole('option').allTextContents();
      await page.keyboard.press('Escape');
      return names;
    };
    expect(await rows('Any pattern')).toEqual(['Any pattern', 'Fork 1', 'Hanging piece 1']);
    expect(await rows('Any opening')).toContain('Ruy Lopez 2');
    expect(await rows('Any part of the game')).toContain('Middlegame 1');
    await expectSound(page);
    await expectPlainWords(page);
    await shot('hub-chips');

    // one theme keeps one puzzle
    const cards = page.getByRole('list', { name: 'All puzzles' }).getByRole('listitem');
    await expect(cards).toHaveCount(3);
    await menu('Any pattern').click();
    await page.getByRole('option', { name: 'Fork 1' }).click();
    await expect(cards).toHaveCount(1);
    await expect(cards.first()).toHaveAttribute('href', /#\/puzzles\/1\?theme=fork&all=1$|\/puzzles\/1\?theme=fork&all=1$/);
    await expectSound(page);
    await shot('hub-filtered-fork');

    // two choices that no puzzle has together
    await menu('Any part of the game').click();
    await page.getByRole('option', { name: 'Middlegame 1' }).click();
    await expect(page.getByText(/No puzzle matches those filters/)).toBeVisible();
    await shot('hub-filtered-none');

    // a puzzle gives no theme before it ends, and names it after
    await page.goto('/?scenario=analysed#/puzzles/1');
    await expect(page.getByRole('heading', { name: 'Find the best move' })).toBeVisible();
    await expect(page.getByText('Fork', { exact: true })).toHaveCount(0);
    await page.getByRole('button', { name: 'The answer', exact: true }).click();
    await expect(page.getByText('Fork', { exact: true })).toBeVisible();
    await expectSound(page);
    await shot('puzzle-theme-shown');
  });
}
