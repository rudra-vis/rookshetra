import { expect, test } from '@playwright/test';
import { expectSound, keep, problems, watch } from './support';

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
  test(`search at ${width.name}: type words, see chips and only matching cards, remove a chip, no matches, Find similar`, async ({ page }, info) => {
    await page.setViewportSize({ width: width.width, height: width.height });
    await page.goto('/?scenario=returning#/games');
    await expect(page.locator('li.gc')).toHaveCount(12);
    if (width.width >= 760) {
      // the hint is hidden on a narrow window (Step 10ax)
      await expect(page.getByText('try: lost black sicilian last month')).toBeVisible();
    }
    await expectSound(page);

    // / focuses the bar; the typed words become chips and the list shrinks to the matches
    await page.keyboard.press('/');
    await expect(page.getByRole('searchbox')).toBeFocused();
    await page.keyboard.type('lost black blah');
    const chips = page.getByRole('list', { name: 'What the search understood' });
    if (width.width >= 760) {
      await expect(chips).toContainText('lost');
      await expect(chips).toContainText('as Black');
      await expect(chips).toContainText('not understood: blah');
    } else {
      // the chips are hidden on a narrow window (Step 10ax); the Filters button counts what was understood
      await expect(chips).toBeHidden();
      await expect(page.getByRole('button', { name: /^Filters/ })).toContainText('2');
    }
    await expect(page.getByRole('status').filter({ hasText: /of 12 (games|shown)/ })).toBeVisible();
    const matching = await page.locator('li.gc').count();
    expect(matching).toBeGreaterThan(0);
    expect(matching).toBeLessThan(12);
    for (const badge of await page.locator('li.gc .badge').allInnerTexts()) {
      expect(badge).toBe('Lost');
    }
    for (const tag of await page.locator('li.gc').getByText(/^You played /).allInnerTexts()) {
      expect(tag).toBe('You played black');
    }
    await expectSound(page);
    await keep(page, 'search-results', `${info.project.name}-${width.name}`);
    await page.screenshot({ path: `../docs/evidence/step-10i/search-${width.name}-${info.project.name}.png`, fullPage: true });

    // removing a chip searches again without it
    if (width.width >= 760) {
      await page.getByRole('button', { name: 'Remove as Black' }).click();
    } else {
      await page.getByRole('searchbox').fill('lost blah');
    }
    await expect(page.getByRole('searchbox')).toHaveValue('lost blah');
    await expect(page.locator('li.gc')).not.toHaveCount(matching);

    // nothing matches: the words are shown back with a way out
    await page.getByRole('searchbox').fill('bullet');
    await expect(page.getByRole('heading', { name: 'No games match' })).toBeVisible();
    await expect(page.getByRole('button', { name: 'Clear search' })).toBeVisible();
    await expectSound(page);
    await keep(page, 'search-none', `${info.project.name}-${width.name}`);
    await page.screenshot({ path: `../docs/evidence/step-10i/search-none-${width.name}-${info.project.name}.png`, fullPage: true });

    // Escape clears the bar
    await page.getByRole('searchbox').press('Escape');
    await expect(page.getByRole('searchbox')).toHaveValue('');
    await expect(page.locator('li.gc')).toHaveCount(12);
  });
}

test('Find similar from a review lands on Games with its words searched', async ({ page }) => {
  await page.goto('/?scenario=returning#/games/2');
  await page.getByRole('button', { name: 'More about this game' }).click();
  await page.getByRole('button', { name: /^Find similar games/ }).click();
  await expect(page.getByRole('searchbox')).toHaveValue('Italian Game white rapid');
  await expect(page.getByRole('list', { name: 'What the search understood' })).toContainText('Italian');
  await expect(page.locator('li.gc').first()).toBeVisible();
  await expectSound(page);
});

for (const theme of ['dark', 'light'] as const) {
  for (const width of WIDTHS) {
    test(`stars at ${width.name}, ${theme}: a star on a card, the Starred button, its list and its empty page (S10br-10)`, async ({ page }, info) => {
      await page.emulateMedia({ colorScheme: theme });
      await page.setViewportSize({ width: width.width, height: width.height });
      await page.goto('/?scenario=stars#/games');
      const button = page.getByRole('button', { name: /^Starred( \d+)?$/ });
      await expect(button).toHaveText('Starred 3');
      await expect(button).toHaveAttribute('aria-pressed', 'false');
      const card = page.locator('li.gc').first();
      await card.getByRole('button', { name: /^Star / }).click();
      await expect(card.getByRole('button', { name: /^Starred / })).toBeVisible();
      await expect(button).toHaveText('Starred 4');
      // a filled star is told from an empty one by more than its colour
      expect(await card.locator('.ga.st .i').evaluate((i) => getComputedStyle(i).fill)).not.toBe('none');
      expect(await page.locator('li.gc').filter({ hasText: 'against rival2' }).locator('.ga.st .i').evaluate((i) => getComputedStyle(i).fill)).toBe('none');
      await expectSound(page);

      await button.click();
      await expect(page.getByRole('searchbox')).toHaveValue('starred');
      await expect(button).toHaveAttribute('aria-pressed', 'true');
      await expect(page.locator('li.gc')).toHaveCount(4);
      await expectSound(page);
      await keep(page, `stars-${theme}`, `${info.project.name}-${width.name}`);

      // a star goes with every other word
      await page.getByRole('searchbox').fill('starred lost');
      await expect(page.locator('li.gc')).not.toHaveCount(4);
      for (const badge of await page.locator('li.gc .badge').allInnerTexts()) {
        expect(badge).toBe('Lost');
      }

      // nobody has a star yet: the page says how a game gets one
      await page.goto('/?scenario=returning#/games?q=starred');
      await expect(page.getByRole('heading', { name: 'No game has a star yet' })).toBeVisible();
      await expectSound(page);
      await keep(page, `stars-none-${theme}`, `${info.project.name}-${width.name}`);
    });
  }
}
