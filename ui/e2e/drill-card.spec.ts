// Step 10bs in a real browser: the card of an endgame drill from its start to its slip and its win,
// and the banner on a win by checkmate.
import { expect, test, type Page } from '@playwright/test';
import { expectPlainWords, expectSound, keep, problems, watch } from './support';

const WIDTHS = [
  { name: '1280', width: 1280, height: 720 },
  { name: '360', width: 360, height: 740 },
  { name: '1920', width: 1920, height: 1080 },
] as const;

test.beforeEach(({ page }) => {
  watch(page);
});

test.afterEach(({ page }) => {
  expect(problems.get(page), 'console errors and failed requests').toEqual([]);
});

/** Clicks a piece, sees the dots of its moves, and clicks the square it goes to. */
async function play(page: Page, from: string, to: string): Promise<void> {
  const click = async (square: string) => {
    const target = page.locator(`.bbd rect[data-square="${square}"]`).first();
    await target.scrollIntoViewIfNeeded();
    const box = await target.boundingBox();
    expect(box, `square ${square} is on the page`).not.toBeNull();
    if (box !== null) {
      await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
    }
  };
  const dots = page.locator('.board .markers .marker-dot, .board .markers .marker-circle');
  // the board takes moves a moment after it is drawn
  await expect(async () => {
    if ((await dots.count()) === 0) {
      await click(from);
    }
    await expect(dots.first()).toBeAttached({ timeout: 500 });
  }).toPass({ timeout: 10_000 });
  await click(to);
}

async function open(page: Page, name: RegExp): Promise<void> {
  await page.goto('/?scenario=history#/puzzles?all=1&view=endgames');
  await page.getByRole('list', { name: 'All endgames' }).getByRole('button', { name }).click();
  await expect(page.getByTestId('drill-goal')).toBeVisible();
}

for (const width of WIDTHS) {
  test(`S10bs-10, S10bs-11, S10bs-14 at ${width.name}: the task, the plan, a slip, and the same move again`, async ({ page }, info) => {
    await page.setViewportSize({ width: width.width, height: width.height });
    await open(page, /vs pawnstorm/);
    const goal = page.getByTestId('drill-goal');
    await expect(goal).toHaveText('You are winning. Finish it.');
    await expect(page.getByRole('region', { name: 'What to do' }).getByRole('listitem')).toHaveCount(3);
    await expect(page.getByRole('group', { name: 'About this card' })).toContainText('You have a bishop more. Your chance is 92%.');
    if (width.width >= 1280) {
      // the whole first card is there without scrolling it
      const cut = await page.locator('.say .in').evaluate((box) => box.scrollHeight - box.clientHeight);
      expect(cut, 'pixels of the first card under its edge').toBeLessThanOrEqual(8);
    }
    await expectPlainWords(page);
    await expectSound(page);
    await keep(page, `drill-card-start-${width.name}`, info.project.name);

    // `play` waits for the dots of the piece: they are there without asking for them
    await play(page, 'd1', 'd7');
    await expect(goal).toHaveText('Still winning');
    await play(page, 'd7', 'b7');
    await expect(goal).toHaveText('Now it is level');
    const slip = page.getByRole('status').filter({ hasText: 'let the win go' });
    await expect(slip).toContainText('42. Rxb7 let the win go: your chance fell from 93% to 49%.');
    await expectPlainWords(page);
    await expectSound(page);
    await keep(page, `drill-card-slip-${width.name}`, info.project.name);
    await slip.getByRole('button', { name: 'Try that move again' }).click();
    await expect(goal).toHaveText('Still winning');
    await expect(slip).toHaveCount(0);
    // the rook is back where it can choose again
    await expect(page.locator('.bbd g[data-square="d7"]').first()).toBeAttached();
  });

  test(`S10bs-4 at ${width.name}: mate turns the card pink, with the whole banner on it`, async ({ page }, info) => {
    await page.setViewportSize({ width: width.width, height: width.height });
    await open(page, /vs loosepawn_rk/);
    await play(page, 'a1', 'a8');
    await expect(page.getByRole('heading', { name: 'You won' })).toBeVisible();
    await expect(page.locator('.say')).toHaveCSS('background-color', 'rgb(244, 196, 186)');
    await expectSound(page);
    if (width.width >= 1280) {
      const banner = page.getByTestId('banner');
      await expect(banner).toBeVisible();
      const [b, room] = await Promise.all([banner.boundingBox(), page.locator('.say .room').boundingBox()]);
      if (b === null || room === null) {
        throw new Error('no banner on the card');
      }
      expect(b.height).toBeGreaterThan(120);
      expect(b.y).toBeGreaterThanOrEqual(room.y - 1);
      expect(b.y + b.height).toBeLessThanOrEqual(room.y + room.height + 1);
    }
    await keep(page, `drill-card-won-${width.name}`, info.project.name);
  });
}

test('S10bs-4: the banner stands still for someone who asked for less motion', async ({ page }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await open(page, /vs loosepawn_rk/);
  await play(page, 'a1', 'a8');
  await expect(page.getByRole('heading', { name: 'You won' })).toBeVisible();
  expect(await page.getByTestId('banner').evaluate((el) => el.getAnimations({ subtree: true }).length)).toBe(0);
});
