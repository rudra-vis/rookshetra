// Step 10bj: long lists come 20, 50 or 100 at a time and stand where they were left, "Redo my wrong
// ones" opens a list with a Start button, and the drop-downs are the app's own.
import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';
import { expectSound, problems, watch } from './support';

test.beforeEach(({ page }) => {
  watch(page);
});

test.afterEach(({ page }) => {
  expect(problems.get(page), 'console errors and failed requests').toEqual([]);
});

const SIZES = [
  { width: 1280, height: 720 },
  { width: 1100, height: 760 },
  { width: 360, height: 740 },
];

const top = (page: Page) => page.evaluate(() => Math.round(window.scrollY));

for (const size of SIZES) {
  const at = `${String(size.width)} x ${String(size.height)}`;

  test(`S10bj-1, S10bj-2: 130 puzzles come 20 at a time and stand where they were left at ${at}`, async ({ page }) => {
    await page.setViewportSize(size);
    await page.goto('/?scenario=many#/puzzles?all=1');
    const cards = page.getByRole('list', { name: 'All puzzles' }).getByRole('listitem');
    await expect(cards).toHaveCount(20);
    await expect(page.getByText('20 of 130 shown')).toBeVisible();
    // only what is shown is drawn: that is what made the list slow
    expect(await page.locator('.pall .mini-board').count()).toBe(20);
    await expectSound(page);
    await page.getByRole('button', { name: 'Show 20 more (110 left)' }).click();
    await expect(cards).toHaveCount(40);

    // back from a puzzle, by the link and by the Back button, stands on the same rows at the same place
    for (const back of [() => page.getByRole('link', { name: 'Back to all puzzles' }).click(), () => page.goBack()]) {
      await cards.nth(33).scrollIntoViewIfNeeded();
      const was = await top(page);
      expect(was).toBeGreaterThan(400);
      await cards.nth(33).click();
      await expect(page.getByRole('heading', { name: 'Find the best move' })).toBeVisible();
      await back();
      await expect(cards).toHaveCount(40);
      await expect.poll(() => top(page), { message: 'the list stands where it was' }).toBe(was);
    }
    // the menu on the left opens it fresh
    await page.getByRole('navigation', { name: 'Main' }).getByRole('link', { name: 'Puzzles' }).click();
    await page.getByRole('button', { name: 'All 130 puzzles' }).click();
    await expect(cards).toHaveCount(20);

    // 50 at a time, and still after the app is opened again
    await page.getByRole('button', { name: '50', exact: true }).click();
    await expect(cards).toHaveCount(50);
    await page.reload();
    await expect(cards).toHaveCount(50);
    await expect(page.getByRole('button', { name: 'Show 50 more (80 left)' })).toBeAttached();
  });

  test(`S10bj-6: Redo my wrong ones opens a list, and Start walks through it at ${at}`, async ({ page }) => {
    await page.setViewportSize(size);
    await page.goto('/?scenario=many#/puzzles');
    await page.getByRole('link', { name: /^Redo my wrong ones/ }).click();
    const pressed = page.getByRole('group', { name: 'Filters' }).getByRole('button', { pressed: true });
    await expect(pressed).toHaveText([/^New/, /^Got wrong/, 'Every kind']);
    const cards = page.getByRole('list', { name: 'All puzzles' }).getByRole('listitem');
    await expect(cards.first()).toContainText('Got wrong');
    await expect(page.getByText('The ones you got wrong come first')).toBeVisible();
    await expectSound(page);
    await page.getByRole('button', { name: /^Start \(/ }).click();
    await expect(page.getByRole('heading', { name: 'Find the best move' })).toBeVisible();
    await expect(page.getByText(/^1 of \d+$/)).toBeVisible();
    await page.getByRole('link', { name: 'Back to all puzzles' }).click();
    await expect(cards.first()).toContainText('Got wrong');
    await expect(pressed).toHaveText([/^New/, /^Got wrong/, 'Every kind']);
  });

  // one test a page: all seven menus in one test came close to the time limit on a busy laptop (B-354)
  for (const [where, url, labels] of [
    ['all puzzles', '/?scenario=many#/puzzles?all=1', ['Order', 'Any part of the game', 'Any opening', 'Any pattern']],
    ['endgames', '/?scenario=history#/puzzles?all=1&view=endgames', ['Drill help', 'Drill clock']],
    ['Settings', '/?scenario=analysed#/settings', ['Analyse on its own']],
  ] as const) {
    test(`S10bj-8: every drop-down of ${where} opens inside the window, takes the keys of a list and no others at ${at}`, async ({ page }) => {
      await page.setViewportSize(size);
      await page.goto(url);
      await expect(page.locator('select')).toHaveCount(0);
      for (const label of labels) {
        const button = page.getByRole('combobox', { name: label });
        await button.scrollIntoViewIfNeeded();
        await button.click();
        const list = page.getByRole('listbox', { name: label });
        await expect(list).toBeVisible();
        const fits = await page.locator('.pop.menu').evaluate((el) => {
          const b = el.getBoundingClientRect();
          return b.left >= 0 && b.top >= 0 && b.right <= innerWidth && b.bottom <= innerHeight && b.width >= 150;
        });
        expect(fits, `${label} opens inside the window`).toBe(true);
        // B-288: the chosen row is readable in both themes, also when the theme is chosen in Settings
        for (const theme of at.startsWith('1280') ? ['light', 'dark'] : []) {
          await page.evaluate((t) => {
            document.documentElement.dataset['theme'] = t;
          }, theme);
          await page.evaluate(() => Promise.all(document.getAnimations().map((a) => a.finished.catch(() => undefined))).then(() => undefined));
          const { violations } = await new AxeBuilder({ page }).include('.pop.menu').withRules(['color-contrast']).analyze();
          expect(violations.flatMap((v) => v.nodes.map((n) => n.target.join(' '))), `${label} in ${theme}: rows that are hard to read`).toEqual([]);
        }
        // the last row can be reached with the keys, inside the window even when the list is long
        await page.keyboard.press('End');
        await expect(list.getByRole('option').last()).toBeInViewport({ ratio: 0.9 });
        await page.keyboard.press('Escape');
        await expect(list).toHaveCount(0);
        await expect(button).toBeFocused();
      }
    });
  }

  test(`S10bj-3, S10bj-4: what a size and a standing mean is never cut, however many moves there are, at ${at}`, async ({ page }) => {
    await page.setViewportSize(size);
    await page.goto('/?scenario=many#/games?view=moments');
    await page.getByRole('button', { name: /^Filters/ }).click();
    const notes = page.getByRole('dialog', { name: 'Filters' }).locator('.fv span small');
    await expect(notes).toHaveCount(9);
    const cut = await notes.evaluateAll((all) =>
      all.flatMap((note) => {
        const count = note.closest('.fv')?.querySelector('b');
        if (count) count.textContent = '12,498';
        const name = note.parentElement;
        return name && name.scrollWidth > name.clientWidth ? [name.textContent] : [];
      }),
    );
    expect(cut, 'names that end in dots').toEqual([]);
  });
}

// Step 10bn (B-309): the real window's web view draws a scroll bar over the right edge of the list's box
test('S10bn: the count row of Games and Moments keeps clear of the scroll bar', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 720 });
  for (const path of ['/?scenario=many#/games', '/?scenario=many#/games?view=moments']) {
    await page.goto(path);
    const size = page.getByRole('group', { name: 'How many at a time' });
    await expect(size).toBeVisible();
    const clear = await size.evaluate((el) => (el.closest('.gbody')?.getBoundingClientRect().right ?? 0) - el.getBoundingClientRect().right);
    expect(clear, path).toBeGreaterThanOrEqual(10);
  }
});
