import { chromium, expect, test, type BrowserContextOptions } from '@playwright/test';

// Windows shows many laptops at 125 %, so a window can be 889.6 px high, and its scroll bars take room. The board
// fills the height: a hundredth of a pixel too much put a scroll bar beside it, and the page moved (B-360, seen on a
// real Windows laptop in the trial v1.0.0-rc.2). The usual test window is a whole number high and hides its bars, so this
// opens one of its own, always in Chromium: that draws the window on Windows.
const SCREENS: [string, string, string][] = [
  ['a game', 'analysed', '/games/10?move=7'],
  ['a long game', 'long', '/games/99'],
  ['a puzzle', 'analysed', '/puzzles/1'],
  ['practice', 'analysed', '/practice/fork/0aBcD'],
  ['the moves of an opening', 'analysed', '/openings/Italian%20Game?side=white'],
  ['a lesson', 'learned', `/learn/${encodeURIComponent('white:Scotch Game')}`],
];

// the window itself sets the size and the scale: without the two names here the test runner puts its own in
const AS_THE_WINDOW = { viewport: null, deviceScaleFactor: undefined, colorScheme: 'dark' } as unknown as BrowserContextOptions;

for (const height of [889, 890, 891]) {
  test(`at 125 % and ${String(height)} px high no board screen has a scroll bar for nothing`, async ({ baseURL }) => {
    const browser = await chromium.launch({ ignoreDefaultArgs: ['--hide-scrollbars'], args: ['--force-device-scale-factor=1.25', `--window-size=1536,${String(height)}`] });
    try {
      const page = await (await browser.newContext(AS_THE_WINDOW)).newPage();
      for (const [name, scenario, hash] of SCREENS) {
        await page.goto(`${baseURL ?? ''}/?scenario=${scenario}#${hash}`);
        await expect(page.locator('.bp').first(), name).toBeVisible();
        await page.waitForTimeout(300);
        const seen = await page.evaluate(() => {
          const area = document.querySelector<HTMLElement>('.bp');
          return area && { bar: area.offsetWidth - area.clientWidth, over: area.scrollHeight - area.clientHeight, whole: Number.isInteger(window.visualViewport?.height) };
        });
        expect.soft(seen, name).toEqual({ bar: 0, over: 0, whole: false });
      }
    } finally {
      await browser.close();
    }
  });
}
