// Step 10ay: the Bot group in the New game panel (S10ay-14, S10ay-23). Natural is marked
// first (Step 10bp), Unpredictable can be chosen, the choice is remembered, and the game says who plays.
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

/** The bot window, opened by the small button on the opponent that is picked (Step 10ay, drawn again by 10ax). */
async function botWindow(page: Page) {
  await page.getByRole('region', { name: 'New game' }).getByRole('button', { name: /^(Unpredictable|Natural)/ }).click();
  return page.getByRole('dialog', { name: 'Bot' });
}

for (const width of WIDTHS) {
  test(`play at ${width.name}: the Bot window offers two bots, the choice is kept and the game names it`, async ({ page }) => {
    await page.setViewportSize({ width: width.width, height: width.height });
    await page.goto('/?scenario=analysed#/play');
    const bot = await botWindow(page);
    await expect(bot.getByRole('radio')).toHaveCount(2);
    await expect(bot.getByRole('radio', { name: /^Natural/ })).toHaveAttribute('aria-checked', 'true');
    await expect(bot.getByRole('radio', { name: /Unpredictable/ })).toHaveAttribute('aria-checked', 'false');
    // the note names the band the bot's habits come from
    await expect(bot.getByTestId('profile-note')).toContainText('rated 600-700');
    // Step 10bp: a square and its word for each speed, how far it is, and who plays instead
    const blitz = bot.locator('.bots [data-speed=blitz]');
    await expect(blitz.getByRole('img', { name: 'Not made' })).toBeVisible();
    await expect(blitz).toContainText('8 of 100 games');
    await expect(blitz).toContainText('plays instead');
    // nothing in the window is cut off or needs a sideways scroll
    expect(await bot.evaluate((w) => w.scrollWidth - w.clientWidth)).toBeLessThanOrEqual(0);
    await expectSound(page);
    await keep(page, `play-bot-menu-${width.name}`, test.info().project.name);

    await bot.getByRole('radio', { name: /Unpredictable/ }).click();
    await expect(bot.getByRole('radio', { name: /Unpredictable/ })).toHaveAttribute('aria-checked', 'true');
    // the other bot learned from the same players
    await expect(bot.getByTestId('profile-note')).toContainText('Unpredictable learned from Lichess players rated 600-700');
    await keep(page, `play-bot-control-${width.name}`, test.info().project.name);
    await page.keyboard.press('Escape');

    // another screen and back: the choice was saved, not only ticked
    await page.goto('/?scenario=analysed#/games');
    await expect(page.getByRole('heading', { name: 'Your games' })).toBeVisible();
    await page.getByRole('link', { name: 'Play', exact: true }).first().click();
    await expect(page.getByRole('region', { name: 'Mid' }).getByRole('button', { name: /Unpredictable/ })).toBeVisible();

    await page.getByRole('group', { name: 'You play' }).getByRole('button', { name: 'White', exact: true }).click();
    await page.getByRole('button', { name: 'Start game' }).click();
    await expect(page.getByRole('heading', { name: 'Your move', level: 2 })).toBeVisible();
    await expect(page.getByTestId('opponent')).toContainText('Unpredictable');
    await expectSound(page);
    await keep(page, `play-bot-game-${width.name}`, test.info().project.name);
  });
}

test('play: Stockfish names no bot in the header', async ({ page }) => {
  await page.goto('/?scenario=analysed#/play');
  const bot = await botWindow(page);
  await bot.getByRole('radio', { name: /Unpredictable/ }).click();
  await page.keyboard.press('Escape');
  await page.getByRole('region', { name: 'Opponents' }).getByRole('button', { name: 'Stockfish', exact: true }).click();
  await page.getByRole('button', { name: 'Start game' }).click();
  await expect(page.getByRole('heading', { name: 'Your move', level: 2 })).toBeVisible();
  await expect(page.getByTestId('opponent')).not.toContainText(/Natural|Unpredictable/);
});
