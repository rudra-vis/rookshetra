// Step 10t: Start becomes Today once a game is analysed, at full width and at 360 px: the four
// parts, one Start session walked step by step with its bar, the done screen, the Welcome page
// with no analysed game.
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
  test(`today at ${width.name}: four parts, the session bar, the done screen`, async ({ page }, info) => {
    await page.setViewportSize({ width: width.width, height: width.height });
    // at most 20 pictures a step: the done screen is kept for Chromium only
    const shot = async (name: string, both = true) => {
      if (both || info.project.name === 'chromium') {
        await page.screenshot({ path: `../docs/evidence/step-10t/${name}-${width.name}-${info.project.name}.png`, fullPage: true });
      }
    };

    await page.goto('/?scenario=analysed#/');
    await expect(page.getByRole('heading', { name: 'Three things to train today', level: 1 })).toBeVisible();
    const repeat = page.getByRole('region', { name: 'Part 1: Repeat' });
    await expect(repeat).toContainText('3 puzzles and 4 endgame drills to repeat');
    const fresh = page.getByRole('region', { name: 'Part 2: New puzzles' });
    await expect(fresh).toContainText('From your second weakness: Ignored a threat.');
    const game = page.getByRole('region', { name: 'Part 3: One game' });
    await expect(game).toContainText('ignores the threat to your bishop');
    await expect(game.getByRole('link', { name: 'Open move 19' })).toBeVisible();
    await expect(page.getByRole('button', { name: 'Fetch new games' })).toBeVisible();
    await expectSound(page);
    await expectPlainWords(page);
    await shot('today');

    // one session: the bar is on every screen, the first stop is a real puzzle
    await page.getByRole('button', { name: 'Start training' }).click();
    const bar = page.getByRole('region', { name: "Today's session" });
    await expect(bar).toContainText('1 of 10');
    await expect(page.getByRole('heading', { name: 'Find the best move' })).toBeVisible();
    await expectSound(page);
    await shot('session-puzzle');
    for (let n = 2; n <= 10; n += 1) {
      await bar.getByRole('button', { name: 'Next' }).click();
      await expect(bar).toContainText(`${n} of 10`);
    }
    // the last stop is the game's review, opened at that move
    await expect(bar).toContainText('Game to look at');
    await expect(page).toHaveURL(/#\/games\/275\?move=38/);
    await bar.getByRole('button', { name: 'Finish' }).click();
    await expect(page.getByRole('heading', { name: 'Done for today' })).toBeVisible();
    await expect(page.getByText('7 reviews, 5 new puzzles, 1 game.')).toBeVisible();
    await expect(page.getByRole('region', { name: "Today's session" })).toHaveCount(0);
    await expectSound(page);
    await shot('done', false);
  });
}

test('today: no analysed game keeps the Welcome page', async ({ page }, info) => {
  await page.goto('/?scenario=returning#/');
  await expect(page.getByRole('heading', { name: 'Welcome back' })).toBeVisible();
  await expect(page.getByRole('heading', { name: 'Today' })).toHaveCount(0);
  await expectSound(page);
  if (info.project.name === 'chromium') {
    await page.screenshot({ path: '../docs/evidence/step-10t/welcome-no-analysis-chromium.png', fullPage: true });
  }
});
