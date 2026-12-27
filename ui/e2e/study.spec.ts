import { expect, test } from '@playwright/test';
import { expectSound, problems, watch } from './support';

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

const PGN = '[Event "Warsaw"]\n[White "Glucksberg"]\n[Black "Najdorf"]\n[Date "1930.??.??"]\n\n1. d4 f5 2. Nf3 Nf6 3. g3 e6 4. Bg2 Be7 5. O-O O-O *\n';

for (const width of WIDTHS) {
  test(`study games at ${width.name}: import a PGN file, open it, both sides are graded, My games is unchanged`, async ({ page }) => {
    await page.setViewportSize({ width: width.width, height: width.height });
    await page.goto('/?scenario=study#/');
    await expect(page.getByRole('heading', { name: 'Welcome back' })).toBeVisible();
    await page.getByLabel('Import a PGN file').setInputFiles({ name: 'najdorf.pgn', mimeType: 'application/x-chess-pgn', buffer: Buffer.from(PGN) });
    const result = page.getByRole('region', { name: 'PGN file import result' });
    await expect(result).toContainText('1 added');
    await expectSound(page);

    await result.getByRole('link', { name: 'See study games' }).click();
    await expect(page.getByRole('heading', { name: 'Study games' })).toBeVisible();
    await expect(page.locator('li.gc')).toHaveCount(1);
    await expect(page.locator('li.gc').getByText('Study', { exact: true })).toBeVisible();
    await expectSound(page);

    await page.locator('li.gc').getByRole('link').first().click();
    await expect(page.getByRole('heading', { name: 'Glucksberg vs Najdorf', level: 1 })).toBeVisible();
    // both sides carry grades: a White move and a Black move are marked as mistakes (the strip under the board)
    const strip = page.getByRole('group', { name: 'Moves', exact: true }).last().getByRole('button');
    const names = await strip.evaluateAll((b) => b.map((x) => x.getAttribute('aria-label') ?? ''));
    const weak = names.filter((n) => /, (Inaccuracy|Mistake|Miss|Blunder)$/.test(n));
    expect(weak.some((n) => /^\d+\. /.test(n)), 'a White mistake').toBe(true);
    expect(weak.some((n) => /^\d+\.\.\. /.test(n)), 'a Black mistake').toBe(true);
    await page.keyboard.press(']');
    await expect(page.locator('[aria-current="step"]').last()).toHaveAttribute('aria-label', /^\d+\.(\.\.)? /);
    await expectSound(page);

    await page.goto('/?scenario=study#/games');
    await expect(page.locator('li.gc')).toHaveCount(12);
    await expect(page.getByText('Study', { exact: true })).toHaveCount(0);
  });
}
