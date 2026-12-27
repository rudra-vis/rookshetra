// Step 10m: a puzzle of two moves, before his first move, between the moves and after the last one.
import { expect, type Page, test } from '@playwright/test';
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

/** Drags a piece of the white side from one square to another on the puzzle board. */
async function drag(page: Page, from: string, to: string) {
  await page.locator('.board svg').first().scrollIntoViewIfNeeded();
  const box = await page.locator('.board svg').first().boundingBox();
  if (!box) {
    throw new Error('no board on the page');
  }
  const centre = (square: string) => {
    const file = 'abcdefgh'.indexOf(square[0] ?? 'a');
    const rank = Number(square[1]) - 1;
    return { x: box.x + ((file + 0.5) * box.width) / 8, y: box.y + ((7 - rank + 0.5) * box.height) / 8 };
  };
  const a = centre(from);
  const b = centre(to);
  await page.mouse.move(a.x, a.y);
  await page.mouse.down();
  await page.mouse.move((a.x + b.x) / 2, (a.y + b.y) / 2, { steps: 4 });
  await page.mouse.move(b.x, b.y, { steps: 4 });
  await page.mouse.up();
}

for (const width of WIDTHS) {
  test(`puzzle of two moves at ${width.name}: story, reply between the moves, and the way back to the game`, async ({ page }, info) => {
    await page.setViewportSize({ width: width.width, height: width.height });
    await page.goto('/?scenario=two-move#/puzzles/4');
    const shot = (name: string) =>
      page.screenshot({ path: `../docs/evidence/step-10m/${name}-${width.name}-${info.project.name}.png`, fullPage: true });

    // before: the story, the move count, no typing box
    await expect(page.getByRole('heading', { name: 'Find the best move' })).toBeVisible();
    await expect(page.getByText(/From your game vs Quietmove_rk, 14 Nov 2023, move 21: you played Qh5 \(Miss\)\./)).toBeVisible();
    await expect(page.getByText(/This puzzle takes 2 moves. Move 1 of 2./)).toBeVisible();
    await expect(page.getByLabel('Your move')).toBeHidden();
    await expectSound(page);
    await expectPlainWords(page);
    await shot('before');

    // between: the right first move, dragged; the app replies and the second move is asked for
    await drag(page, 'f1', 'f7');
    await expect(page.getByText(/Your move again/)).toBeVisible();
    await expect(page.getByText(/Move 2 of 2./)).toBeVisible();
    await expect(page.getByRole('button', { name: 'Next puzzle' })).toBeHidden();
    await expectSound(page);
    await shot('between');

    // after: typed, through the Type a move button
    await page.getByRole('button', { name: 'Type a move' }).click();
    await page.getByLabel('Your move').fill('Qb7#');
    await page.getByRole('button', { name: 'Play', exact: true }).click();
    await expect(page.getByText('Correct. Qb7# is the best move.')).toBeVisible();
    await expect(page.getByRole('link', { name: 'See it in your game' })).toHaveAttribute('href', '#/games/6?move=41');
    await expectSound(page);
    await expectPlainWords(page);
    await shot('after');
  });
}
