// Step 10q: Lines due on the hub and the openings list, the slip mark and the drill button on a
// tree, a whole run (wrong move at the question, then the right one), the end screen, practice
// when the line is not due, and a line that is not his habit any more. Full width and 360 px.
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

/** Waits for the board's pictures before the page is left: an aborted request is a console error to the watcher (B-203). */
async function settle(page: import('@playwright/test').Page) {
  await page.waitForLoadState('networkidle');
}

/** Types his move in the box (the board is the other way in; the box works with the keyboard). */
async function type(page: import('@playwright/test').Page, move: string) {
  // the buttons appear when it is his turn and the legal moves are in
  await page.getByRole('button', { name: 'Show me the move' }).waitFor();
  const box = page.getByLabel('Your move');
  if (!(await box.isVisible())) {
    await page.getByRole('button', { name: 'Type a move' }).click();
  }
  await box.fill(move);
  await page.getByRole('button', { name: 'Play it' }).click();
}

for (const width of WIDTHS) {
  test(`opening drills at ${width.name}: the hub, the tree, a run with one wrong move, practice`, async ({ page }, info) => {
    await page.setViewportSize({ width: width.width, height: width.height });
    const shot = (name: string) =>
      page.screenshot({ path: `../docs/evidence/step-10q/${name}-${width.name}-${info.project.name}.png`, fullPage: true });

    // the openings page shows the lines due, without the better move (Step 10ax: it moved from the hub)
    await settle(page);
    await page.goto('/?scenario=drills#/openings');
    await page.getByRole('button', { name: /^Played \d+$/ }).click();
    const lines = page.getByRole('region', { name: 'Lines due' });
    await expect(lines.getByRole('heading', { name: '1 move to drill' })).toBeVisible();
    await expect(lines.getByText(/You got each of them wrong more than once/)).toBeVisible();
    await expect(lines.getByText(/Qd6/)).toHaveCount(0);
    await expect(lines.getByRole('link', { name: 'Drill them' })).toBeVisible();
    await expectSound(page);
    await expectPlainWords(page);
    await shot('hub-lines-due');

    // the opening page marks the slip and where the games leave the book
    await settle(page);
    await page.goto('/?scenario=drills#/openings/Scandinavian%20Defense?side=black');
    await expect(page.getByRole('region', { name: 'This opening' })).toBeVisible();
    await page.keyboard.press('Home');
    await page.getByRole('button', { name: 'Your moves' }).click();
    const list = page.getByRole('region', { name: 'Your moves' });
    for (const move of [/1\. e4/, /1\.\.\. d5/, /2\. exd5/, /2\.\.\. Qxd5/, /3\. Nc3/]) {
      await list.getByRole('button', { name: move }).click();
    }
    await expect(list.getByText('Slip 2 of 3')).toBeVisible();
    await expect(list.getByText('Leaves the book').first()).toBeVisible();
    await expect(list.getByText(/is a slip, 2 of 3 times/)).toBeVisible();
    await expectSound(page);
    await shot('tree-slip');

    // a run: his usual moves, then a wrong move at the question, then the better one
    await list.getByRole('link', { name: 'Drill this line' }).click();
    await expect(page.getByRole('heading', { name: /Drill: Scandinavian Defense/ })).toBeVisible();
    await type(page, 'd5');
    await type(page, 'Qxd5');
    await expect(page.getByText('This is where you usually play Qa5. Find a better move.')).toBeVisible();
    await expectSound(page);
    await shot('drill-question');
    await type(page, 'Qa5');
    await expect(page.getByText(/That is your usual move, and it is the slip. The better move is Qd6: play it./)).toBeVisible();
    await expect(page.getByText('Wrong moves: 1 of 3.')).toBeVisible();
    await expectSound(page);
    await shot('drill-wrong');
    await type(page, 'Qd6');
    await type(page, 'Nf6');
    await type(page, 'a6');
    await expect(page.getByRole('heading', { name: 'Done, with 1 wrong move.' })).toBeVisible();
    await expect(page.getByText(/The line comes back on 18 Nov 2026/)).toBeVisible();
    await expectSound(page);
    await expectPlainWords(page);
    await shot('drill-end');

    // not due: practice, and the hub says nothing is due
    await settle(page);
    await page.goto('/?scenario=drills-later#/openings');
    await page.getByRole('button', { name: /^Played \d+$/ }).click();
    await expect(page.getByRole('region', { name: 'Lines due' }).getByRole('heading', { name: 'No line is due' })).toBeVisible();
    await shot('hub-lines-later');
    await settle(page);
    await page.goto(`/?scenario=drills-later#/drill/${encodeURIComponent('black:e2e4 d7d5 e4d5 d8d5 b1c3 d5a5')}`);
    await expect(page.getByText(/This is practice: it will not change your schedule/)).toBeVisible();

    // a line that is not his habit any more
    await settle(page);
    await page.goto('/?scenario=drills#/drill/white%3Ae2e4');
    await expect(page.getByText(/no longer one of your habits/)).toBeVisible();
    await expectSound(page);
  });
}
