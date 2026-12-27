import { expect, test } from '@playwright/test';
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

const START = 'rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1';
const address = (extra: Record<string, string> = {}) =>
  `/?scenario=analysed#/explore?${new URLSearchParams({ fen: START, side: 'white', title: 'Explore: vs Rival, move 1', line: 'e2e4,e7e5,g1f3', played: 'd2d4', ...extra }).toString()}`;

for (const width of WIDTHS) {
  test(`explore at ${width.name}: a tool window with the engine line, the card, the bar and the map`, async ({ page }) => {
    await page.setViewportSize({ width: width.width, height: width.height });
    await page.goto(address());
    await expect(page.getByRole('heading', { name: 'Explore: vs Rival, move 1' })).toBeVisible();
    // no menu, no Back and Forward: it is a tool window
    await expect(page.getByRole('navigation', { name: 'Main' })).toHaveCount(0);
    await expect(page.getByRole('group', { name: 'Moves', exact: true }).getByRole('button')).toHaveCount(3);
    await expect(page.getByTestId('eval-bar')).toBeVisible();
    await keep(page, `explore-start-${width.name}`, test.info().project.name);

    await page.getByRole('button', { name: 'One move on' }).click();
    await expect(page.getByLabel('This move')).toContainText(/1\. e4\s*Excellent/);
    await expect(page.locator('.board-mark')).toHaveCount(1);
    await expectSound(page);
    await keep(page, `explore-step-${width.name}`, test.info().project.name);

    // the map: click the e-pawn of White (the line stepped back to the start first), then a coloured square plays it
    await page.getByRole('button', { name: 'One move back' }).click();
    await page.getByRole('button', { name: 'Move map', exact: true }).click();
    await expect(page.getByTestId('map-hover')).toContainText('Click a piece');
    const box = await page.locator('.board svg').first().boundingBox();
    if (!box) {
      throw new Error('no board');
    }
    const at = (file: string, rank: number) => ({ x: box.x + (('abcdefgh'.indexOf(file) + 0.5) / 8) * box.width, y: box.y + ((8 - rank + 0.5) / 8) * box.height });
    await page.mouse.click(at('e', 2).x, at('e', 2).y);
    await expect(page.locator('.board .markers [class*="marker-target-"]')).toHaveCount(2);
    await page.mouse.click(at('e', 4).x, at('e', 4).y);
    await expect(page.getByRole('button', { name: 'Yours' })).toHaveAttribute('aria-pressed', 'true');
    await expect(page.getByRole('group', { name: 'Moves', exact: true }).getByRole('button')).toHaveCount(1);
    await expect(page.getByLabel('This move')).toContainText('1. e4');
    await expectSound(page);
    await keep(page, `explore-yours-${width.name}`, test.info().project.name);

    await page.getByRole('button', { name: 'Reset to line' }).click();
    await expect(page.getByRole('button', { name: 'Engine line' })).toHaveAttribute('aria-pressed', 'true');
    await page.getByRole('button', { name: 'Yours' }).click();
    await expect(page.getByRole('group', { name: 'Moves', exact: true })).toContainText('Drag a piece');
  });
}

test('explore: a bad position and a missing position say what is wrong', async ({ page }) => {
  await page.goto('/?scenario=analysed#/explore');
  await expect(page.getByRole('alert')).toContainText('no position to show');
  await page.goto(address({ line: 'e2e4,e2e4' }));
  await expect(page.getByRole('alert')).toContainText('not a legal move');
  await expectSound(page);
});

for (const width of WIDTHS) {
  test(`S10ag-11 at ${width.name}: five moves leave the board and the line lists where they are, while a move is scored too`, async ({ page }) => {
    test.setTimeout(90_000);
    await page.setViewportSize({ width: width.width, height: width.height });
    // 2.5 s a map, so the wait for a score can be seen and measured
    await page.goto(address({ line: 'e2e4,e7e5,g1f3,b8c6,f1b5' }).replace('scenario=analysed', 'scenario=slow-map'));
    const bar = page.getByTestId('eval-bar');
    const card = page.getByLabel('This move');
    await expect(bar).toHaveAttribute('data-state', 'score', { timeout: 15_000 });
    // positions in the page, so a scroll that follows a click does not look like a move
    const boxes = () =>
      page.evaluate(() =>
        // measured from the top of the page content: the window scrolls inside its own box
        ['.board svg', '[data-testid="eval-bar"]', '[role="group"][aria-label="Moves"]'].map((selector) => {
          const r = document.querySelector(selector)?.getBoundingClientRect();
          const top = document.querySelector('.gwrap')?.getBoundingClientRect() ?? { x: 0, y: 0 };
          return r ? { x: r.x - top.x, y: r.y - top.y, width: r.width, height: r.height } : null;
        }),
      );
    const start = await boxes();
    let waited = 0;
    for (let move = 1; move <= 5; move += 1) {
      await page.getByRole('button', { name: 'One move on' }).click();
      if (move > 1) {
        await expect(card).toContainText('scoring the move');
      }
      expect(await boxes(), `while move ${String(move)} is scored`).toEqual(start);
      if (move > 1) {
        await expect(bar).toHaveAttribute('data-state', 'waiting');
        await expect(bar).toContainText('…');
        waited += 1;
      }
      if (move === 2) {
        await keep(page, `explore-scoring-${width.name}`, test.info().project.name);
      }
      await expect(bar).toHaveAttribute('data-state', 'score', { timeout: 15_000 });
      expect(await boxes(), `after move ${String(move)} is scored`).toEqual(start);
    }
    expect(waited).toBe(4);
    console.log(`S10ag-11 ${test.info().project.name} at ${width.name}: board, bar, Moves = ${JSON.stringify(start)} before, while scoring and after, on 5 moves`);
  });
}

for (const width of WIDTHS) {
  test(`B-159 at ${width.name}: a card with a long sentence leaves the line lists where they are`, async ({ page }) => {
    await page.setViewportSize({ width: width.width, height: width.height });
    await page.goto(address());
    await page.getByRole('button', { name: 'One move on' }).click();
    const card = page.getByLabel('This move');
    await expect(card).toContainText(/1\. e4\s*Excellent/);
    const lists = () =>
      page.evaluate(() =>
        ['[role="group"][aria-label="Moves"]'].map((selector) => {
          const r = document.querySelector(selector)?.getBoundingClientRect();
          const top = document.querySelector('.gwrap')?.getBoundingClientRect() ?? { x: 0, y: 0 };
          return r ? { x: r.x - top.x, y: r.y - top.y } : null;
        }),
      );
    const start = await lists();
    // the engine's words can run to several lines ("e5 threatens the knight on f6 and ...")
    await card.evaluate((section) => {
      const p = document.createElement('p');
      p.className = 'card-main';
      p.textContent = 'e5 forks the rook on f1 and the knight on d4 and moves the queen on e2 out of attack; White’s best answer is Qxe5, taking the knight on e5, and the pawn on e4 is lost too.';
      section.append(p);
    });
    if (width.width > 980) {
      expect(await lists()).toEqual(start);
    } else {
      // Step 10ax: below 980px the card is a block under the board that grows with its words, so the
      // lists go down with it; the page must still not scroll sideways
      expect(await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth)).toBeLessThanOrEqual(0);
    }
    // all of it can still be read: the card scrolls, and the keyboard can reach it
    await expectSound(page);
  });
}
