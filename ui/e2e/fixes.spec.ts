// Step 10ak: Play screen fixes in a real browser (Chromium and WebKit): the Square control board,
// and a review that keeps its helpers while a None game is live.
import { expect, test, type Page } from '@playwright/test';
import { expectSound, keep, problems, watch } from './support';

test.beforeEach(({ page }) => {
  watch(page);
});

test.afterEach(({ page }) => {
  expect(problems.get(page), 'console errors and failed requests').toEqual([]);
});

const TINTS = ['mine-1', 'mine-2', 'mine-3', 'tie', 'theirs-1', 'theirs-2', 'theirs-3'];

/** The fill colour the browser draws for a square of the board, by its class. */
async function squareFill(page: Page, kind: 'white' | 'black'): Promise<string> {
  return page.locator(`.board .square.${kind}`).first().evaluate((el) => getComputedStyle(el).fill);
}

// the fake layer gives every margin a rank of its own: each step lies on light and dark squares
for (const [name, move] of [
  ['start', '0'],
  ['opening', '6'],
  ['middlegame', '20'],
] as const) {
  test(`S10ak-19 Square control on the ${name} position: a plain board, every tint step, every piece readable`, async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 800 });
    await page.goto(`/?scenario=analysed#/games/10?move=${move}`);
    await expect(page.getByRole('group', { name: 'Moves', exact: true })).toBeVisible();
    await expect(page.locator('.board svg').first()).toBeVisible();
    // the squares are drawn a moment after the board shows
    await expect.poll(() => squareFill(page, 'white')).not.toBe('');
    const before = { white: await squareFill(page, 'white'), black: await squareFill(page, 'black') };
    await keep(page, `control-before-${name}`, test.info().project.name);
    await page.getByRole('group', { name: 'Help' }).getByRole('button', { name: 'Control', exact: true }).click();
    await expect(page.getByTestId('control-hover')).toHaveAttribute('data-state', 'ready');
    await expect(page.getByTestId('board-wrap')).toHaveClass(/control-on/);
    // the board turns plain: a pale cream and a mid grey (--control-light, --control-dark since Step 10ax)
    expect(await squareFill(page, 'white')).toBe('rgb(245, 241, 234)');
    expect(await squareFill(page, 'black')).toBe('rgb(123, 115, 108)');
    expect(before.black).not.toBe('rgb(123, 115, 108)');
    // every step is drawn, see-through, on a light and on a dark square
    for (const tint of TINTS) {
      const marks = page.locator(`.board .markers .marker-control-${tint}`);
      await expect(marks).toHaveCount(8);
      const opacity = Number(await marks.first().evaluate((el) => getComputedStyle(el).fillOpacity));
      expect(opacity).toBeGreaterThan(0.2);
      expect(opacity).toBeLessThan(0.75);
    }
    // a square nobody covers stays plain: the fake's fifth rank from his side
    await expect(page.locator('.board .markers [class*="marker-control-"]')).toHaveCount(7 * 8 + 2);
    await expect(page.getByText('Green: you cover it more. Yellow: equal. Red: they do. Deeper means by more.', { exact: false })).toBeVisible();
    await expectSound(page);
    await keep(page, `control-after-${name}`, test.info().project.name);
    await page.getByRole('group', { name: 'Help' }).getByRole('button', { name: 'Control', exact: true }).click();
    await expect(page.getByTestId('board-wrap')).not.toHaveClass(/control-on/);
    await expect.poll(() => squareFill(page, 'white')).toBe(before.white);
  });
}

test('S10ak-28 a review of an old game while a None game is live: a clicked piece gets graded squares, no Try again', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto('/?scenario=analysed#/play');
  await page.getByRole('group', { name: 'You play' }).getByRole('button', { name: 'White', exact: true }).click();
  await page.getByRole('group', { name: 'Assist' }).getByRole('button', { name: 'None', exact: true }).click();
  await page.getByRole('button', { name: 'Start game' }).click();
  await expect(page.getByRole('heading', { name: 'Your move', level: 2 })).toBeVisible();
  // one move each (1. f3 e5, by clicks), so the live position is not the start the review opens on
  const live = page.locator('.board svg').first();
  const area = await live.boundingBox();
  if (!area) {
    throw new Error('no board');
  }
  await live.click({ position: { x: (5.5 * area.width) / 8, y: (6.5 * area.height) / 8 } }); // f2
  await live.click({ position: { x: (5.5 * area.width) / 8, y: (5.5 * area.height) / 8 } }); // f3
  await expect(page.getByRole('group', { name: 'Moves', exact: true }).getByRole('button')).toHaveCount(2);
  // leave the live game for a review, in the same app (the fake keeps the game)
  await page.evaluate(() => {
    window.location.hash = '#/games/10';
  });
  await expect(page.getByRole('group', { name: 'Moves', exact: true })).toBeVisible();
  await page.getByRole('group', { name: 'Help' }).getByRole('button', { name: 'Move map', exact: true }).click();
  await expect(page.getByTestId('map-hover')).toHaveAttribute('data-state', /ready|cached/);
  const board = page.locator('.board svg').first();
  const box = await board.boundingBox();
  if (!box) {
    throw new Error('no board');
  }
  await board.click({ position: { x: (4.5 * box.width) / 8, y: (6.5 * box.height) / 8 } }); // e2, as S10ah-18
  await expect(page.locator('.board .markers [class*="marker-target-"]')).not.toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Try again' })).toHaveCount(0);
  await expectSound(page);
  await keep(page, 'review-while-none-live', test.info().project.name);
});
