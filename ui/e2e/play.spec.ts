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

/** Drags a piece the way a person does: press, move, release (`side` at the bottom). */
async function drag(page: Page, from: string, to: string, side: 'white' | 'black' = 'white') {
  const board = page.locator('.board svg').first();
  const size = await board.boundingBox();
  if (!size) {
    throw new Error('no board on the page');
  }
  /** The middle of a square, from the board's top left corner. */
  const inside = (square: string) => {
    const file = 'abcdefgh'.indexOf(square[0] ?? 'a');
    const rank = Number(square[1]) - 1;
    // a Black board is turned round
    const column = side === 'white' ? file : 7 - file;
    const row = side === 'white' ? 7 - rank : rank;
    return { x: ((column + 0.5) * size.width) / 8, y: ((row + 0.5) * size.height) / 8 };
  };
  // hovering scrolls the start square into view first: with other fonts (CI) it can be below the
  // window (B-114); the board is measured again after the scroll
  await board.hover({ position: inside(from) });
  const box = (await board.boundingBox()) ?? size;
  const centre = (square: string) => ({ x: box.x + inside(square).x, y: box.y + inside(square).y });
  const a = centre(from);
  const b = centre(to);
  await page.mouse.move(a.x, a.y);
  await page.mouse.down();
  await page.mouse.move((a.x + b.x) / 2, (a.y + b.y) / 2, { steps: 4 });
  await page.mouse.move(b.x, b.y, { steps: 4 });
  await page.mouse.up();
}

const movesOf = (page: Page) => page.getByRole('group', { name: 'Moves', exact: true }).getByRole('button');
/** Clicks the middle of a square (White at the bottom). */
async function clickSquare(page: Page, square: string) {
  const board = page.locator('.board svg').first();
  const box = await board.boundingBox();
  if (!box) {
    throw new Error('no board on the page');
  }
  const file = 'abcdefgh'.indexOf(square[0] ?? 'a');
  // a click on the element scrolls the point into view first: with other fonts (CI) the square can
  // be below the window, where a plain mouse click does nothing (B-114)
  await board.click({ position: { x: ((file + 0.5) * box.width) / 8, y: ((8 - Number(square[1]) + 0.5) * box.height) / 8 } });
}
/** Picks a colour in the New game panel and starts the game. */
async function startAs(page: Page, colour: 'White' | 'Black', assist?: string) {
  await page.getByRole('group', { name: 'You play' }).getByRole('button', { name: colour, exact: true }).click();
  if (assist !== undefined) {
    await page.getByRole('group', { name: 'Assist' }).getByRole('button', { name: assist, exact: true }).click();
  }
  await page.getByRole('button', { name: 'Start game' }).click();
  await expect(page.getByRole('heading', { name: 'Your move', level: 2 })).toBeVisible();
}

// Step 10ax drew the Play screens again: four opponents to pick, the bot, time and opening behind buttons,
// the assist as one row, and the game on a card. These checks keep what each of them promised.
for (const width of WIDTHS) {
  test(`play at ${width.name}: a short game to mate, Save, it is under Engine games and not under My games`, async ({ page }) => {
    await page.setViewportSize({ width: width.width, height: width.height });
    await page.goto('/?scenario=analysed#/play');
    await expect(page.getByRole('heading', { name: 'Pick your opponent', level: 1 })).toBeVisible();
    const panel = page.getByRole('region', { name: 'New game' });
    await expect(panel.getByRole('button', { name: 'Mid', exact: true })).toHaveAttribute('aria-pressed', 'true');
    // the bot window has the button that makes a bot
    await panel.getByRole('button', { name: /Natural/ }).click();
    await expect(page.getByRole('dialog', { name: 'Bot' }).getByRole('button', { name: 'Make it: Rapid' })).toBeVisible();
    await expectSound(page);
    await page.keyboard.press('Escape');
    await keep(page, `play-new-${width.name}`, test.info().project.name);

    await startAs(page, 'White');
    await drag(page, 'f2', 'f3');
    await expect(movesOf(page)).toHaveCount(2);
    await keep(page, `play-game-${width.name}`, test.info().project.name);
    await drag(page, 'g2', 'g4');
    await expect(page.getByRole('heading', { name: 'You lost', level: 2 })).toBeVisible();
    await expect(page.getByText('By checkmate (0-1), against Mid.')).toBeVisible();
    await expectSound(page);
    await keep(page, `play-ended-${width.name}`, test.info().project.name);

    await page.getByRole('button', { name: 'Save the game' }).click();
    await expect(page.getByRole('link', { name: 'Review it' })).toBeVisible();
    // under Engine games, not under My games
    await page.goto('/?scenario=analysed#/games');
    await expect(page.getByRole('heading', { name: 'Your games' })).toBeVisible();
    await expect(page.getByText('Vs engine')).toHaveCount(0);
    await page.getByRole('button', { name: 'Engine games' }).click();
    await expect(page.getByRole('heading', { name: 'Engine games' })).toBeVisible();
    await expect(page.getByText('Vs engine')).toHaveCount(1);
    await expect(page.getByRole('list', { name: 'Engine games' }).getByRole('link').first()).toBeVisible();
    await expectSound(page);
    await keep(page, `play-engine-games-${width.name}`, test.info().project.name);
    await page.getByRole('button', { name: 'My games' }).click();
    await expect(page.getByText('Vs engine')).toHaveCount(0);
  });
}

test('play: Resign and Throw it away, and the review card offers Play from here', async ({ page }) => {
  await page.goto('/?scenario=analysed#/play');
  await page.getByRole('button', { name: 'Start game' }).click();
  await page.getByRole('group', { name: 'The game' }).getByRole('button', { name: 'Resign' }).click();
  await expect(page.getByRole('heading', { name: 'Resign this game?' })).toBeVisible();
  await page.getByRole('button', { name: 'Resign', exact: true }).first().click();
  await expect(page.getByRole('heading', { name: 'You lost', level: 2 })).toBeVisible();
  await expect(page.getByText(/By resignation \(0-1\)/)).toBeVisible();
  await page.getByRole('button', { name: 'Throw it away' }).click();
  await expect(page.getByRole('region', { name: 'New game' })).toBeVisible();
  await page.goto('/?scenario=analysed#/games/10?move=2');
  await page.getByRole('button', { name: 'Play from here', exact: true }).click();
  await expect(page.getByRole('heading', { name: 'Play on from move 2' })).toBeVisible();
  await expect(page.getByTestId('from-position')).toBeVisible();
  await expectSound(page);
});

// ---- Step 10af: assist levels ----

for (const width of WIDTHS) {
  test(`S10af-26 at ${width.name}: a Full game has the bar, the card, threats, a hint and Undo`, async ({ page }) => {
    await page.setViewportSize({ width: width.width, height: width.height });
    await page.goto('/?scenario=analysed#/play');
    await expect(page.getByRole('group', { name: 'Assist' }).getByRole('button', { name: 'Full', exact: true })).toHaveAttribute('aria-pressed', 'true');
    await startAs(page, 'White');
    await drag(page, 'f2', 'f3');
    await expect(page.getByTestId('eval-bar')).toHaveAttribute('data-state', 'score');
    await expect(movesOf(page)).toHaveCount(2);
    const help = page.getByRole('group', { name: 'Help' });
    await help.getByRole('button', { name: 'Threats' }).click();
    await expect(help.getByRole('button', { name: 'Threats' })).toHaveAttribute('aria-pressed', 'true');
    await expect(page.locator('.board .arrows .arrow-threat')).toHaveCount(1);
    await help.getByRole('button', { name: 'Hint' }).click();
    await expect(page.locator('.board .markers .marker-frame')).toHaveCount(1);
    await help.getByRole('button', { name: 'Hint' }).click();
    await expect(page.locator('.board .arrows .arrow-success')).toHaveCount(1);
    await expectSound(page);
    await keep(page, `play-full-${width.name}`, test.info().project.name);
    await page.getByRole('button', { name: 'Undo', exact: true }).click();
    await expect(movesOf(page)).toHaveCount(0);
  });

  test(`S10af-27 at ${width.name}: a None game shows no help, no looking back, and dots only when asked`, async ({ page }) => {
    await page.setViewportSize({ width: width.width, height: width.height });
    await page.goto('/?scenario=analysed#/play');
    await startAs(page, 'White', 'None');
    await drag(page, 'f2', 'f3');
    await expect(movesOf(page)).toHaveCount(2);
    await expect(page.getByTestId('eval-bar')).toHaveCount(0);
    // Step 10ak: what None leaves out is not shown at all
    for (const name of ['Hint', 'Threats', 'Move map', 'Control', 'Explore', 'Undo']) {
      await expect(page.getByRole('button', { name, exact: true })).toHaveCount(0);
    }
    await expect(movesOf(page).first()).toBeDisabled();
    await page.keyboard.press('m');
    await expect(page.getByTestId('map-hover')).toHaveCount(0);
    // the clicked piece is framed; its squares get dots only once the switch is on
    await expect(page.getByRole('heading', { name: 'Your move', level: 2 })).toBeVisible();
    await clickSquare(page, 'g2');
    await expect(page.locator('.board .markers .marker-frame-primary')).toHaveCount(1);
    await expect(page.locator('.board .markers .marker-dot')).toHaveCount(0);
    await clickSquare(page, 'g2');
    await page.getByRole('button', { name: 'What you see' }).click();
    await page.getByRole('dialog', { name: 'What you see' }).getByRole('button', { name: /^Dots/ }).click();
    await page.keyboard.press('Escape');
    await clickSquare(page, 'g2');
    await expect(page.locator('.board .markers .marker-dot')).not.toHaveCount(0);
    await expectSound(page);
    await keep(page, `play-none-${width.name}`, test.info().project.name);
  });
}

// ---- Step 10ad: the clock ----

for (const width of WIDTHS) {
  test(`S10ad-23 at ${width.name}: a timed game runs down and the flag shows the loss`, async ({ page }) => {
    await page.setViewportSize({ width: width.width, height: width.height });
    await page.goto('/?scenario=quick-flag#/play');
    await page.getByRole('group', { name: 'You play' }).getByRole('button', { name: 'White', exact: true }).click();
    await page.getByRole('button', { name: /^Time/ }).click();
    const time = page.getByRole('dialog', { name: 'Time' });
    await time.getByRole('button', { name: '1 min' }).click();
    await expectSound(page);
    await keep(page, `play-clock-choice-${width.name}`, test.info().project.name);
    await page.keyboard.press('Escape');
    await page.getByRole('button', { name: 'Start game' }).click();
    await expect(page.getByTestId('clock-you')).toContainText('0:');
    await expect(page.getByTestId('clock-engine')).toBeVisible();
    await keep(page, `play-clock-running-${width.name}`, test.info().project.name);
    await expect(page.getByRole('heading', { name: 'You lost', level: 2 })).toBeVisible({ timeout: 10_000 });
    await expect(page.getByText(/By time \(0-1\)/)).toBeVisible();
    await expect(page.getByTestId('clock-you')).toContainText('0:00.0');
    await expectSound(page);
    await keep(page, `play-clock-flag-${width.name}`, test.info().project.name);
  });
}

// ---- Step 10ae: book practice ----

for (const width of WIDTHS) {
  test(`S10ae-16 at ${width.name}: a Full Scandinavian as Black shows the book and says when he leaves it`, async ({ page }) => {
    await page.setViewportSize({ width: width.width, height: width.height });
    await page.goto('/?scenario=analysed#/play');
    await page.getByRole('button', { name: /^Opening/ }).click();
    const opening = page.getByRole('dialog', { name: 'Opening' });
    await opening.getByRole('searchbox', { name: 'Search the book' }).fill('Scandinavian');
    await opening.getByRole('radio', { name: /^Scandinavian Defense B01/ }).first().click();
    await expectSound(page);
    await keep(page, `play-book-choice-${width.name}`, test.info().project.name);
    await page.keyboard.press('Escape');
    await page.getByRole('group', { name: 'You play' }).getByRole('button', { name: 'Black', exact: true }).click();
    await page.getByRole('button', { name: 'Start game' }).click();
    await expect(page.getByText('Book moves: d5, Nf6.')).toBeVisible();
    // Step 10ak: one dot, the line's next move (the sentence still names both book moves)
    await expect(page.locator('.board .markers .marker-book')).toHaveCount(1);
    await keep(page, `play-book-${width.name}`, test.info().project.name);
    await drag(page, 'e7', 'e5', 'black');
    await expect(page.getByText(/You left the book here/)).toBeVisible();
    await expectSound(page);
    await keep(page, `play-book-left-${width.name}`, test.info().project.name);
  });
}

// ---- Step 10l: endgame drills ----

for (const width of WIDTHS) {
  test(`S10l-17 at ${width.name}: a drill is listed, played, resigned and comes back later`, async ({ page }) => {
    await page.setViewportSize({ width: width.width, height: width.height });
    await page.goto('/?scenario=analysed#/play');
    const drills = page.getByRole('region', { name: 'Endgame drills' });
    await expect(drills).toContainText('1 due today');
    await drills.scrollIntoViewIfNeeded();
    await expectSound(page);
    await keep(page, `play-drills-${width.name}`, test.info().project.name);
    await drills.getByRole('button', { name: /the drill vs loosepawn_rk/ }).click();
    await expect(page.getByRole('heading', { name: 'Endgame drill' })).toBeVisible();
    await expect(page.getByRole('heading', { name: 'You are winning. Finish it.' })).toBeVisible();
    await expectSound(page);
    await keep(page, `play-drill-${width.name}`, test.info().project.name);
    await page.getByRole('group', { name: 'The game' }).getByRole('button', { name: 'Resign' }).click();
    await page.getByRole('button', { name: 'Resign', exact: true }).first().click();
    await expect(page.getByText('Not converted. It comes back on 26 Nov 2026.')).toBeVisible();
    await expectSound(page);
    await keep(page, `play-drill-over-${width.name}`, test.info().project.name);
    await page.getByRole('button', { name: 'Back to the drills' }).click();
    await expect(page.getByRole('region', { name: 'Endgame drills' })).toContainText('None due today');
  });
}
