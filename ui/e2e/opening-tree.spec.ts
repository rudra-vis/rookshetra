// Step 10p: the two opening lists, a family's tree at full width and at 360 px, the keys that walk it,
// a node's games in the Games list, and the empty states.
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
  test(`openings at ${width.name}: both lists, a tree, a node's games, empty`, async ({ page }, info) => {
    await page.setViewportSize({ width: width.width, height: width.height });
    const shot = (name: string) =>
      page.screenshot({ path: `../docs/evidence/step-10p/${name}-${width.name}-${info.project.name}.png`, fullPage: true });

    // the opening cards, one list per colour (Step 10ax: a button switches the colour)
    await page.goto('/?scenario=analysed#/openings');
    await expect(page.getByRole('heading', { name: 'Openings', level: 1 })).toBeVisible();
    await expect(page.getByRole('region', { name: 'Your most played openings as White' })).toBeVisible();
    await page.getByRole('button', { name: 'As Black' }).click();
    await expect(page.getByRole('region', { name: 'Your most played openings as Black' })).toBeVisible();
    await expectSound(page);
    await expectPlainWords(page);
    await shot('lists');

    // a family opens its page: the board at the end of the line, how he scores
    await page.getByRole('link', { name: /Scandinavian Defense/ }).click();
    const card = page.getByRole('region', { name: 'This opening' });
    await expect(card).toBeVisible();
    await expect(card.getByText('6 games as Black · about 1 in 16 games at your level')).toBeVisible();
    await expect(page.getByRole('img', { name: 'Position after 1... d5' })).toBeVisible();
    await expectSound(page);
    await expectPlainWords(page);
    await shot('tree-root');

    // the arrow keys walk the line, and the board follows
    await page.keyboard.press('ArrowLeft');
    await expect(page.getByRole('img', { name: 'Position after 1. e4' })).toBeVisible();
    await page.keyboard.press('Home');
    await expect(page.getByRole('img', { name: 'The starting position' })).toBeVisible();
    await page.getByRole('button', { name: 'Your moves' }).click();
    await expect(page.getByRole('heading', { name: 'They played here' })).toBeVisible();
    await expectSound(page);
    await shot('tree-node');

    // the games of a position: the Italian Game as White, whose games are the sample games
    await page.goto('/?scenario=analysed#/openings/Italian%20Game?side=white');
    const all = page.getByRole('link', { name: /^Show the \d+ games/ });
    await expect(all).toBeVisible();
    await all.click();
    await expect(page.getByRole('heading', { name: 'Your games' })).toBeVisible();
    await expect(page.locator('li.gc').first()).toBeVisible();
    await expectSound(page);
    await shot('node-games');

    // a name that is not in the book, and no games at all
    await page.goto('/?scenario=analysed#/openings/No%20Such%20Opening?side=white');
    await expect(page.getByText('The book has no line for this name.')).toBeVisible();
    await expectSound(page);
    await page.goto('/?scenario=returning#/openings');
    await page.getByRole('button', { name: /^Played \d+$/ }).click();
    await expect(page.getByRole('heading', { name: 'No openings to show yet' })).toBeVisible();
    await expectSound(page);
  });
}

for (const width of [{ width: 1280, height: 720 }, { width: 1100, height: 760 }, { width: 360, height: 740 }]) {
  test(`opening words at ${String(width.width)}: the word and its score are whole, with what each word means`, async ({ page }) => {
    await page.setViewportSize(width);
    await page.goto('/?scenario=analysed#/openings/Italian%20Game?side=white');
    const key = page.locator('.key1');
    for (const [word, means] of [
      ['Fair', 'about level at the end of the line'],
      ['Good for you', 'you end up ahead, by 0.7 of a pawn or more'],
      ['Their mistake', 'you end up ahead, because they slip on the way'],
      ['Avoid', 'you end up behind'],
    ] as const) {
      await expect(key.locator('div', { hasText: means }).locator('dt')).toHaveText(word);
    }
    const words = page.getByTestId('worth');
    await expect(words.filter({ hasText: 'Their mistake +1.4' })).toBeVisible();
    await expect(words.filter({ hasText: 'Avoid −1.2' })).toBeVisible();
    const cut = await page.evaluate(() =>
      [...document.querySelectorAll<HTMLElement>('.vr')].filter((r) => {
        const box = r.getBoundingClientRect();
        return [...r.querySelectorAll<HTMLElement>('.ct')].some((c) => c.scrollWidth > c.clientWidth + 1 || c.getBoundingClientRect().right > box.right + 1);
      }).map((r) => r.textContent),
    );
    expect(cut, 'rows whose words are cut').toEqual([]);
    await expectSound(page);
  });
}

// ---- Step 10br: every opening of the book, and the lesson on one ----

/** What does not fit: words cut off at the side, or one thing lying over another, inside `selector`. */
const cutIn = (selector: string) => {
  const out: string[] = [];
  for (const e of document.querySelectorAll<HTMLElement>(selector)) {
    const [box, row] = [e.getBoundingClientRect(), e.closest('.obr')?.getBoundingClientRect()];
    // cut off by its own box, or running out of the row it belongs to
    if ((e.scrollWidth > e.clientWidth + 1 && getComputedStyle(e).overflowX !== 'visible') || (row && box.right > row.right + 1)) {
      out.push(`cut: ${e.innerText}`);
    }
  }
  return out;
};

for (const width of [{ width: 1920, height: 1048 }, { width: 1100, height: 700 }, { width: 760, height: 900 }, { width: 360, height: 740 }]) {
  test(`every opening at ${String(width.width)}: two groups, no name cut, a page with the answers, then its lesson`, async ({ page }) => {
    await page.setViewportSize(width);
    await page.goto('/?scenario=learned#/openings');
    await page.getByRole('button', { name: /^All \d+$/ }).click();
    const mine = page.getByRole('region', { name: 'You choose these' });
    await expect(mine.getByRole('link')).toHaveCount(67);
    await expect(page.getByRole('region', { name: 'They choose these' }).getByRole('link')).toHaveCount(82);
    await expect(mine.getByRole('link', { name: /^Scotch Game/ })).toContainText('back today');
    expect(await page.evaluate(cutIn, '.obr .on1, .obr small, .obr .new1')).toEqual([]);
    await expectSound(page);
    await expectPlainWords(page);

    await mine.getByRole('link', { name: /^Scotch Game/ }).click();
    const answers = page.getByRole('region', { name: 'What players answer' });
    await answers.scrollIntoViewIfNeeded();
    await expect(answers.locator('.an1')).toHaveCount(5);
    await expect(answers.locator('.an1').first()).toHaveText(/^exd4\d\d of 100 · you play Nxd4$/);
    // each answer is on one line
    const lines = await answers.locator('.an1 span').evaluateAll((all) => all.map((e) => Math.round(e.getBoundingClientRect().height / Number.parseFloat(getComputedStyle(e).lineHeight))));
    expect(lines).toEqual([1, 1, 1, 1, 1]);
    await expectSound(page);

    // the opening was learned and is back today: the lesson starts from memory
    await page.getByRole('link', { name: 'Play it from memory' }).click();
    await expect(page.getByRole('heading', { name: 'Scotch Game' })).toBeVisible();
    await expect(page.getByRole('button', { name: '3 From memory' })).toHaveAttribute('aria-current', 'step');
    await expectSound(page);
  });
}

test('the lesson: a move on the board, the answer of the other side, a wrong move, the hint', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto(`/?scenario=analysed#/learn/${encodeURIComponent('white:Scotch Game')}`);
  const card = page.getByRole('region', { name: 'This lesson' });
  await expect(card).toContainText('Watch the opening once, move by move.');
  await page.keyboard.press('ArrowRight');
  await expect(card).toContainText('You play 1. e4.');
  await expect(page.getByRole('img', { name: 'Position after 1. e4' })).toBeVisible();
  await page.getByRole('button', { name: 'Skip to playing' }).click();
  // the app answers on its own, and the board waits for the user again
  const board = page.locator('.bbd');
  const square = async (name: string) => {
    const box = await board.boundingBox();
    if (box === null) {
      throw new Error('the board is not on the screen');
    }
    const size = box.width / 8;
    return { x: box.x + (name.charCodeAt(0) - 97 + 0.5) * size, y: box.y + (8 - Number(name[1]) + 0.5) * size };
  };
  const drag = async (from: string, to: string) => {
    const [a, b] = [await square(from), await square(to)];
    await page.mouse.move(a.x, a.y);
    await page.mouse.down();
    await page.mouse.move(b.x, b.y, { steps: 6 });
    await page.mouse.up();
  };
  await expect(card).toContainText('Your move.');
  await drag('e2', 'e4');
  await expect(card).toContainText('They played: 1... e5.');
  await drag('d2', 'd4');
  // not the lesson's move: the piece is back where it was
  await expect(card.getByTestId('verdict')).toContainText('2. d4');
  await expect(page.locator('.hist')).not.toContainText('d4');
  await page.getByRole('button', { name: 'Give me a hint' }).click();
  await expect(card).toContainText('Your knight on g1 moves.');
  await drag('g1', 'f3');
  await expect(card).toContainText('They played: 2... Nc6.');
  await drag('d2', 'd4');
  await expect(card).toContainText('They took: 3... exd4.');
  await expect(card).toContainText('Your move. Take the pawn back.');
  await expectSound(page);
});
