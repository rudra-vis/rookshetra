// Step 10br: the web engine's own right-click menu ("Open link in new tab", "Reload") does not belong in a program with
// one window. It stays where there is something to cut, copy or paste.
import { expect, test, type Page } from '@playwright/test';
import { problems, watch } from './support';

test.beforeEach(async ({ page }) => {
  watch(page);
  // added before the app's own listener and heard after it: did the menu of the web engine stay away?
  await page.addInitScript(() => {
    window.addEventListener('contextmenu', (e) => {
      document.documentElement.dataset.menu = e.defaultPrevented ? 'none' : 'open';
    });
  });
});

test.afterEach(({ page }) => {
  expect(problems.get(page), 'console errors and failed requests').toEqual([]);
});

const menu = async (page: Page, press: () => Promise<void>) => {
  await page.evaluate(() => delete document.documentElement.dataset.menu);
  await press();
  await expect(page.locator('html')).toHaveAttribute('data-menu', /./);
  return page.evaluate(() => document.documentElement.dataset.menu);
};

test('S10br-1: a game, the board, the menu and the empty page open no menu; a search box and marked words do', async ({ page }) => {
  await page.goto('/?scenario=analysed#/games');
  const game = page.locator('main a[href^="#/games/"]').first();
  await expect(game).toBeVisible();
  expect(await menu(page, () => game.click({ button: 'right' })), 'a game').toBe('none');
  expect(await menu(page, () => page.getByRole('navigation', { name: 'Main' }).getByRole('link', { name: 'Play' }).click({ button: 'right' })), 'the menu').toBe('none');
  expect(await menu(page, () => page.mouse.click(700, 5, { button: 'right' })), 'the page').toBe('none');
  expect(await menu(page, () => page.getByRole('combobox').or(page.getByRole('searchbox')).first().click({ button: 'right' })), 'the search box').toBe('open');

  await page.goto('/?scenario=card-pictures#/games/94?move=14');
  await expect(page.locator('.board svg').first()).toBeVisible();
  expect(await menu(page, () => page.locator('.board').first().click({ button: 'right' })), 'the board').toBe('none');
  const words = page.locator('.card-situation');
  expect(await menu(page, () => words.click({ button: 'right' })), 'plain words').toBe('none');
  await words.selectText();
  expect(await menu(page, () => words.click({ button: 'right', position: { x: 20, y: 10 } })), 'marked words').toBe('open');
});
