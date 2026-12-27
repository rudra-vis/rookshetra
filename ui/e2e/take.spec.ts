// Step 10bq: the pieces taken beside the names, "Can you take it?", and sentences that show what
// they mean on the board. Real layout, pointer and keyboard; the words are the backend's own.
import { expect, test, type Page } from '@playwright/test';
import { expectSound, keep, problems, watch } from './support';

test.beforeEach(({ page }) => {
  watch(page);
});

test.afterEach(({ page }) => {
  expect(problems.get(page), 'console errors and failed requests').toEqual([]);
});

const WIDTHS = [
  { name: '1280', width: 1280, height: 720 },
  { name: '1100', width: 1100, height: 760 },
  { name: '760', width: 760, height: 900 },
  { name: '360', width: 360, height: 740 },
] as const;

/** Every piece of both strips is drawn at a size that can be read, beside nothing else, and inside the window. */
async function stripsFit(page: Page, side: 'w' | 'b', pieces: number): Promise<void> {
  const strip = page.getByTestId(`taken-${side}`);
  await expect(strip).toBeVisible();
  const found = await strip.evaluate((el) => {
    const box = (e: Element) => e.getBoundingClientRect();
    const row = el.closest('.who');
    if (row === null) {
      throw new Error('the strip stands in no row');
    }
    const icons = [...el.querySelectorAll('svg')].map(box);
    const others = [...row.querySelectorAll('.ava, b:not(.tk-n), .clk, .pace')].filter((e) => !el.contains(e)).map(box);
    const hits = (a: DOMRect, b: DOMRect) => a.left < b.right - 1 && b.left < a.right - 1 && a.top < b.bottom - 1 && b.top < a.bottom - 1;
    const board = document.querySelector('.board');
    return {
      count: icons.length,
      smallest: Math.min(...icons.map((b) => Math.min(b.width, b.height))),
      over: icons.filter((i) => others.some((o) => hits(i, o)) || (board !== null && hits(i, box(board)))).length,
      outside: icons.filter((i) => i.left < 0 || i.right > document.documentElement.clientWidth).length,
    };
  });
  expect(found).toMatchObject({ count: pieces, over: 0, outside: 0 });
  expect(found.smallest, 'the smallest piece, in px').toBeGreaterThanOrEqual(15);
}

for (const at of WIDTHS) {
  test(`S10bq-6 at ${at.name}: the fullest strips there are fit beside a long name`, async ({ page }) => {
    await page.setViewportSize({ width: at.width, height: at.height });
    await page.goto('/?scenario=two-tabs#/games/98?move=156');
    await stripsFit(page, 'w', 14);
    await stripsFit(page, 'b', 13);
    await expect(page.getByTestId('taken-w')).toContainText('+5');
    await expectSound(page);
    await keep(page, `strips-${at.name}`, test.info().project.name);
  });

  test(`S10bq-1 at ${at.name}: the card says why the knight cannot be taken, and its moves show it`, async ({ page }) => {
    await page.setViewportSize({ width: at.width, height: at.height });
    await page.goto('/?scenario=take#/games/96?move=5');
    const block = page.getByTestId('trap');
    await expect(block).toContainText('Can you take the knight? No: fxe5 wins it, but then you lose a pawn and a rook.');
    await block.getByRole('button', { name: 'Qxe5+', exact: true }).hover();
    await expect(page.getByLabel('This move')).toContainText('5. Qxe5+ attacks your king and your rook on h8.');
    await block.getByRole('button', { name: 'Qxh8', exact: true }).click();
    await expect(page.getByTestId('taken-w')).toHaveAttribute('aria-label', 'Taken: 2 pawns and a rook. 4 ahead.');
    await expect(page.getByRole('img', { name: 'Position after Qxh8 of the line' })).toBeVisible();
    await expectSound(page);
    await keep(page, `trap-${at.name}`, test.info().project.name);
  });
}

test('S10bq-5: a sentence shows itself for the pointer and the keyboard, and coming back to the window changes nothing', async ({ page }) => {
  await page.goto('/?scenario=take#/games/96?move=9');
  const sentence = page.getByRole('button', { name: 'Qxe5+ forks your king and your rook.' });
  const arrows = page.locator('.board .arrow-point');
  await expect(sentence).toBeVisible();
  await expect(arrows).toHaveCount(0);
  await sentence.hover();
  await expect(arrows).toHaveCount(2);
  await keep(page, 'sentence-fork', test.info().project.name);
  await page.mouse.move(2, 2);
  await expect(arrows).toHaveCount(0);
  // pressed with the mouse, left, and the window given its focus back: the board stays the game's
  await sentence.click();
  await expect(arrows).toHaveCount(2);
  await page.mouse.move(2, 2);
  await expect(arrows).toHaveCount(0);
  await sentence.evaluate((el: HTMLElement) => {
    el.blur();
    el.focus();
  });
  await expect(arrows).toHaveCount(0);
  await page.keyboard.press('Enter');
  await expect(arrows).toHaveCount(2);
  await page.keyboard.press('Escape');
  await expect(arrows).toHaveCount(0);
});

test('S10bq-5: in a live game the sentence brings back the position it speaks of', async ({ page }) => {
  await page.goto('/?scenario=take#/play');
  await page.getByRole('group', { name: 'You play' }).getByRole('button', { name: 'White', exact: true }).click();
  await page.getByRole('button', { name: 'Start game' }).click();
  await expect(page.getByRole('heading', { name: 'Your move', level: 2 })).toBeVisible();
  const board = page.locator('.board svg').first();
  const box = await board.boundingBox();
  if (!box) {
    throw new Error('no board on the page');
  }
  const square = (file: number, rank: number) => ({ x: box.x + ((file + 0.5) * box.width) / 8, y: box.y + ((8 - rank + 0.5) * box.height) / 8 });
  await page.mouse.move(square(4, 2).x, square(4, 2).y);
  await page.mouse.down();
  await page.mouse.move(square(4, 4).x, square(4, 4).y, { steps: 5 });
  await page.mouse.up();
  const sentence = page.getByRole('button', { name: 'e4 threatens the knight on d5.' });
  await sentence.hover();
  await expect(page.locator('.board .arrow-point')).toHaveCount(1);
  await expect(page.getByRole('img', { name: 'What the sentence means' })).toBeVisible();
  await expectSound(page);
  await keep(page, 'sentence-live', test.info().project.name);
  await page.mouse.move(2, 2);
  await expect(page.locator('.board .arrow-point')).toHaveCount(0);
});

test('S10bq-6: Explore has both strips, and its card says why a weak move is weak', async ({ page }) => {
  const q = new URLSearchParams({ fen: 'rnbqkbnr/pppp2pp/5p2/4N3/4P3/8/PPPP1PPP/RNBQKB1R b KQkq - 0 3', side: 'black', title: 'Explore: vs Coach Mid, move 3', line: 'f6e5,d1h5,g7g6,h5e5,d8e7,e5h8', start: 'rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1', moves: 'e2e4,e7e5,g1f3,f7f6,f3e5' });
  await page.goto(`/?scenario=take#/explore?${q.toString()}`);
  await page.getByRole('button', { name: 'One move on' }).click();
  await stripsFit(page, 'w', 1);
  await stripsFit(page, 'b', 1);
  await page.getByRole('button', { name: 'fxe5 takes the knight, but then Black loses a pawn and a rook.' }).hover();
  await expect(page.getByTestId('taken-w')).toHaveAttribute('aria-label', 'Taken: 2 pawns and a rook. 4 ahead.');
  await expectSound(page);
  await keep(page, 'explore-why', test.info().project.name);
});
