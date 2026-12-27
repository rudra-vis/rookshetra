// Steps 10s, 10ax, 10ba, 10bb: the Progress page in the new look. The four answers, the chart of every
// game (both tabs, a dot's card, a click to Review), the Last 100 / All games switch, the pile switch of
// All the numbers, and the states (loading, empty, error, fewer than 2N analysed games).
import { expect, test } from '@playwright/test';
import { expectSound, problems, watch } from './support';

test.beforeEach(({ page }) => {
  watch(page);
});

test.afterEach(({ page }) => {
  expect(problems.get(page), 'console errors and failed requests').toEqual([]);
});

test('progress: the four answers, All games re-ranks, Train this opens the hub on that group', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.goto('/?scenario=analysed#/dashboard');
  const costs = page.getByRole('region', { name: 'What costs me most?' });
  await expect(costs.getByRole('heading', { name: 'Silly move' })).toBeVisible();
  await expect(costs.getByRole('link', { name: 'Show me (413 moves)' })).toBeVisible();
  await expect(costs.getByText('Few puzzles of this kind yet: look at the moments instead.')).toBeVisible();
  await expect(costs.getByRole('link', { name: 'To train now: Ignored a threat (32 puzzles)' })).toBeVisible();
  await expect(page.getByRole('region', { name: 'Do I win my won games?' }).getByRole('heading', { name: '87 of 169' })).toBeVisible();
  await expectSound(page);
  await page.getByRole('button', { name: 'All games' }).click();
  await expect(costs.getByRole('heading', { name: 'Hung a piece' })).toBeVisible();
  await costs.getByRole('link', { name: 'Train this (16 puzzles)' }).click();
  await expect(page.getByRole('heading', { name: 'All puzzles' })).toBeVisible();
  await expect(page.getByRole('group', { name: 'Filters' }).getByRole('button', { name: /^Hung a piece/ })).toHaveAttribute('aria-pressed', 'true');
});

test('progress: Show me opens the Moments search for those words', async ({ page }) => {
  await page.goto('/?scenario=analysed#/dashboard');
  await page.getByRole('region', { name: 'What costs me most?' }).getByRole('link', { name: 'Show me (413 moves)' }).click();
  await expect(page.getByRole('heading', { name: 'Your moves' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Moments' })).toHaveAttribute('aria-pressed', 'true');
  await expect(page).toHaveURL(/(?=.*view=moments)(?=.*q=silly)/);
});

test('progress chart: a dot a game on both tabs, a dot’s card, and a click opens the game in Review', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.goto('/?scenario=analysed#/dashboard');
  // the page starts on the speed with most games (Step 10bi); this test counts them all
  await page.getByRole('button', { name: /^All speeds/ }).click();
  await expect(page.getByRole('button', { name: /^All speeds/ })).toHaveAttribute('aria-pressed', 'true');
  const better = page.getByRole('region', { name: 'Am I getting better?' });
  await expect(better.getByRole('link', { name: /^Game against / })).toHaveCount(100);
  await expect(better.locator('.band')).toHaveCount(2);
  await expect(better).toContainText(/Last 25: \d\d\.\d%/);
  await expect(better.getByRole('button', { name: /^Best game/ })).toBeVisible();
  await expectSound(page);
  // the card of a dot opens on hover
  await better.locator('g.dot').nth(60).hover({ force: true });
  await expect(better.getByRole('status')).toContainText(/(Won|Drawn|Lost) against /);
  // the rating tab: a dot for each rated game, and its three facts
  await better.getByRole('button', { name: 'Rapid rating' }).click();
  await expect(better.getByRole('group', { name: /Rapid rating of each of your last/ })).toBeVisible();
  await expect(better.getByRole('button', { name: /^Highest rating/ })).toBeVisible();
  await expect(better).toContainText(/Over the last 25 games[+−]\d+ points/);
  await better.getByRole('button', { name: 'Accuracy' }).click();
  // All games shows every one of the 150
  await page.getByRole('button', { name: 'All games' }).click();
  await expect(page.getByRole('region', { name: 'Am I getting better?' }).getByRole('link', { name: /^Game against / })).toHaveCount(150);
  // a click on a dot opens that game
  await page.getByRole('region', { name: 'Am I getting better?' }).locator('g.dot').nth(40).click({ force: true });
  await expect(page).toHaveURL(/#\/games\/10\d\d$/);
  await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
});

test('progress numbers: the pile switch changes the group and the sentence, and a choice without enough games is off', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.goto('/?scenario=analysed#/dashboard');
  await page.getByRole('button', { name: /^All speeds/ }).click();
  await expect(page.getByRole('button', { name: /^All speeds/ })).toHaveAttribute('aria-pressed', 'true');
  await page.getByRole('button', { name: 'All the numbers' }).click();
  await expect(page.getByRole('heading', { level: 2, name: 'Last 25 games and the 25 before' })).toBeVisible();
  await expect(page.getByRole('button', { name: '100', exact: true })).toBeDisabled();
  await expect(page.getByText('100 needs 200 analysed games, you have 150.')).toBeVisible();
  await page.getByRole('button', { name: '50', exact: true }).click();
  await expect(page.getByRole('heading', { level: 2, name: 'Last 50 games and the 50 before' })).toBeVisible();
  await page.getByRole('button', { name: 'Back to the answers' }).click();
  await expect(page.getByRole('region', { name: 'Am I getting better?' })).toContainText(/in your last 50 games, 38 in the 50 before/);
  await expectSound(page);
});

test('progress states: loading, empty, error, none, one and eight analysed games', async ({ page }) => {
  await page.goto('/?scenario=loading#/dashboard');
  await expect(page.getByRole('status')).toContainText('Loading your progress');
  await page.goto('/?scenario=fresh#/dashboard');
  await expect(page.getByRole('heading', { name: 'Nothing to show yet' })).toBeVisible();
  await expectSound(page);
  await page.goto('/?scenario=thin0#/dashboard');
  await expect(page.getByText(/No analysed game yet\. Analyse one/)).toBeVisible();
  await page.goto('/?scenario=thin1#/dashboard');
  await expect(page.getByText(/One game so far/)).toBeVisible();
  await expect(page.getByRole('link', { name: /^Game against / })).toHaveCount(1);
  await page.goto('/?scenario=thin8#/dashboard');
  await expect(page.getByText(/8 analysed so far, 42 more needed/)).toBeVisible();
  await expect(page.getByRole('link', { name: /^Game against / })).toHaveCount(8);
  await expectSound(page);
  await page.goto('/?scenario=failing#/dashboard');
  await expect(page.getByRole('alert')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Try again' })).toBeVisible();
  // the failing scenario fails on purpose; its failed calls are not a problem of this page
  problems.set(page, []);
});

// Step 10bk: one kind of mistake on the chart, and the arrows of All the numbers
for (const size of [
  { width: 1280, height: 720 },
  { width: 1100, height: 760 },
  { width: 360, height: 740 },
]) {
  test(`progress at ${String(size.width)}: a kind of mistake from the menu, and arrows that are not cut`, async ({ page }) => {
    await page.setViewportSize(size);
    await page.goto('/?scenario=analysed#/dashboard');
    await page.getByRole('button', { name: /^All speeds/ }).click();
    await expect(page.getByRole('button', { name: /^All speeds/ })).toHaveAttribute('aria-pressed', 'true');
    const better = page.getByRole('region', { name: 'Am I getting better?' });
    // the three choices are whole, inside the card
    const inside = async () => {
      const card = await better.boundingBox();
      for (const b of await better.getByRole('group', { name: 'The line on the chart' }).locator('button').all()) {
        const r = await b.boundingBox();
        expect((r?.x ?? 0) + (r?.width ?? 0), 'a choice of the chart ends inside its card').toBeLessThanOrEqual((card?.x ?? 0) + (card?.width ?? 0) - 4);
      }
    };
    await inside();
    await better.getByRole('combobox', { name: 'The mistake on the chart' }).click();
    const list = page.getByRole('listbox', { name: 'The mistake on the chart' });
    await expect(list.getByRole('option')).toHaveCount(10);
    // the menu stays inside the window
    const box = await list.boundingBox();
    expect((box?.x ?? 0) + (box?.width ?? 0)).toBeLessThanOrEqual(size.width);
    await list.getByRole('option', { name: 'Ignored a threat' }).click();
    await expect(better.getByRole('heading', { name: 'Ignored a threat' })).toBeVisible();
    await expect(better).toContainText('Lower is better.');
    await inside();
    await expect(better).toContainText(/Last 25: \d+\.\d in 100/);
    await expect(better.getByRole('group', { name: /Ignored a threat per 100 moves/ })).toBeVisible();
    await expect(better.locator('g.dot')).toHaveCount(100);
    await better.locator('g.dot').nth(70).hover({ force: true });
    await expect(better.getByRole('status')).toContainText(/Ignored a threat: \d+ of \d+ moves/);
    await expectSound(page);
    await page.getByRole('button', { name: 'All the numbers' }).click();
    await expect(page.getByText(/^Arrows compare your last 25 games with the 25 before/)).toBeVisible();
    const arrows = page.locator('.pr-nums .nr .arw');
    expect(await arrows.count()).toBeGreaterThan(8);
    // every row keeps its arrow and numbers inside its card, the folded rows too (B-293)
    await page.getByRole('button', { name: /^Show all \d+$/ }).click();
    const out = await page.evaluate(() =>
      [...document.querySelectorAll<HTMLElement>('.pr-nums .nr')].filter((row) => {
        const card = row.closest('section')?.getBoundingClientRect();
        return row.scrollWidth > row.clientWidth + 1 || (card !== undefined && row.getBoundingClientRect().right > card.right + 1);
      }).map((row) => row.textContent),
    );
    expect(out, 'rows wider than their card').toEqual([]);
    await expectSound(page);
  });
}

// B-293: the arrow's width pushed "Clock 50 or more percent left … 34.0 was 40.8" past its card in the real
// window. The sample numbers are shorter, so every folded row gets numbers of the real length first.
for (const width of [1100, 1280]) {
  test(`progress numbers at ${String(width)} wide: no row, folded ones too, is wider than its card`, async ({ page }) => {
    await page.setViewportSize({ width, height: 760 });
    await page.goto('/?scenario=analysed#/dashboard');
    await page.getByRole('button', { name: 'All the numbers' }).click();
    await page.getByRole('button', { name: /^Show all \d+$/ }).click();
    await expect(page.getByRole('button', { name: 'Show fewer' })).toBeVisible();
    const out = await page.evaluate(() => {
      const group = document.querySelector('.pr-nums .more-rows')?.closest('section');
      const rows = [...(group?.querySelectorAll<HTMLElement>('.nr') ?? [])];
      for (const row of rows) {
        const name = row.querySelector(':scope > span');
        const value = [...(row.querySelector('b')?.childNodes ?? [])].find((n) => n.nodeType === Node.TEXT_NODE);
        const note = row.querySelector('small');
        if (name) name.textContent = 'Clock 50 or more percent left';
        if (value) value.textContent = '34.0';
        if (note) note.textContent = 'was\u00a040.8';
      }
      return rows
        .filter((row) => row.scrollWidth > row.clientWidth + 1)
        .map((row) => `${row.textContent ?? ''} (${String(row.scrollWidth - row.clientWidth)} px)`);
    });
    expect(out, 'rows wider than their card').toEqual([]);
  });
}

// B-294: the shared switch's hover colour is for a dark panel; on the chart's card it wrote cream on cream.
for (const scheme of ['dark', 'light'] as const) {
  test(`progress chart switch, ${scheme}: a button under the mouse keeps a colour that can be read`, async ({ page }) => {
    await page.emulateMedia({ colorScheme: scheme });
    await page.goto('/?scenario=analysed#/dashboard');
    const group = page.getByRole('group', { name: 'The line on the chart' });
    for (const button of [group.getByRole('button', { name: /rating$/ }), group.getByRole('combobox'), group.getByRole('button', { name: 'Accuracy' })]) {
      await page.mouse.move(0, 0);
      const colour = () => button.evaluate((el) => getComputedStyle(el).color);
      const still = await colour();
      await button.hover();
      await expect.poll(colour, { timeout: 1000 }).toBe(still);
    }
  });
}
