// Step 10az: the layout checks every board screen must pass at both window sizes.
// They exist because three 10ax bugs reached the author with every other test green:
//  - the art sprite and the board sprite shared ids, so pieces were drawn huge;
//  - a route missing from the old isFlush list gave `main` no height, so a puzzle page was blank;
//  - old 32rem caps held every board at 512 px.
// So: every `<use href="#x">` finds exactly one element, no id repeats, the board is wide and at
// least 60% of the window height, and no piece is drawn wider than its square.
import { expect, test, type Page } from '@playwright/test';
import { problems, watch } from './support';

const SIZES = [
  { name: '1920 x 1080', width: 1920, height: 1080 },
  { name: '1280 x 720', width: 1280, height: 720 },
] as const;

const START = 'rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1';
const explore = `/?scenario=analysed#/explore?${new URLSearchParams({ fen: START, side: 'white', title: 'Explore: vs Rival, move 1', line: 'e2e4,e7e5,g1f3', played: 'd2d4' }).toString()}`;

type Route = { name: string; url: string; act?: (page: Page) => Promise<void> };
const ROUTES: Route[] = [
  { name: 'Review', url: '/?scenario=analysed#/games/12' },
  { name: 'Explore with a position', url: explore },
  {
    name: 'Play game',
    url: '/?scenario=analysed#/play',
    act: async (page) => {
      await page.getByRole('button', { name: 'Start game' }).click();
    },
  },
  { name: 'Puzzle', url: '/?scenario=analysed#/puzzles/1' },
  { name: 'Practice', url: '/?scenario=analysed#/practice/fork/0aBcD' },
  { name: 'One opening', url: '/?scenario=analysed#/openings/Italian%20Game?side=white' },
  { name: 'An opening that is new', url: '/?scenario=learned#/openings/Scotch%20Game?side=white' },
  { name: 'A lesson', url: `/?scenario=analysed#/learn/${encodeURIComponent('white:Scotch Game')}` },
  { name: 'Opening drill', url: `/?scenario=drills#/drill/${encodeURIComponent('black:e2e4 d7d5 e4d5 d8d5 b1c3 d5a5')}` },
];

/**
 * cm-chessboard draws its own arrow and marker sprites with a plain "Path" id (older than 10ax,
 * and nothing refers to #Path). It is the one id allowed to repeat.
 */
const ALLOWED_REPEATS = new Set(['Path']);

test.beforeEach(({ page }) => {
  watch(page);
});

test.afterEach(({ page }) => {
  expect(problems.get(page), 'console errors and failed requests').toEqual([]);
});

for (const size of SIZES) {
  for (const route of ROUTES) {
    test(`${route.name} at ${size.name}: ids resolve once, the board is big, pieces are one square`, async ({ page }) => {
      await page.setViewportSize({ width: size.width, height: size.height });
      await page.goto(route.url);
      if (route.act) {
        await route.act(page);
      }
      await expect(page.locator('.board svg use.piece').first()).toBeAttached();

      const seen = await page.evaluate(() => {
        const ids: Record<string, number> = {};
        for (const e of document.querySelectorAll('[id]')) {
          ids[e.id] = (ids[e.id] ?? 0) + 1;
        }
        const uses = [...document.querySelectorAll('use')].map((u) => (u.getAttribute('href') ?? u.getAttribute('xlink:href') ?? '').replace(/^#/, '')).filter((x) => x !== '');
        const board = document.querySelector('.board')?.getBoundingClientRect();
        const square = board ? board.width / 8 : 0;
        const pieces = [...document.querySelectorAll('.board use.piece')].map((p) => {
          const b = p.getBoundingClientRect();
          return { id: p.getAttribute('href') ?? '', w: Math.round(b.width), h: Math.round(b.height) };
        });
        return {
          ids,
          uses,
          board: board ? { w: Math.round(board.width), h: Math.round(board.height) } : null,
          square,
          pieces,
          windowH: window.innerHeight,
        };
      });

      // (a) ids: every <use href="#x"> finds exactly one element; no id appears twice except the listed vendor one
      const missing = [...new Set(seen.uses)].filter((id) => seen.ids[id] !== 1);
      expect.soft(missing, 'a <use href="#x"> whose x is not exactly one element (a clash draws pieces huge)').toEqual([]);
      const repeated = Object.entries(seen.ids).filter(([id, n]) => n > 1 && !ALLOWED_REPEATS.has(id)).map(([id, n]) => `${id} x${n}`);
      expect.soft(repeated, 'an id used twice on the page').toEqual([]);

      // (b) the board: wider than 0 and at least 60% of the window height (81 to 83% today; capped 47%; blank 0)
      expect.soft(seen.board, 'a .board on the page').not.toBeNull();
      expect.soft(seen.board?.w ?? 0, 'board width px').toBeGreaterThan(0);
      const share = (seen.board?.h ?? 0) / seen.windowH;
      expect.soft(share, `board ${seen.board?.w} x ${seen.board?.h} px in a window ${seen.windowH} px high`).toBeGreaterThanOrEqual(0.6);

      // no piece drawn wider than one square (a huge piece is several squares wide)
      expect.soft(seen.pieces.length, 'pieces on the board').toBeGreaterThan(0);
      const wide = seen.pieces.filter((p) => p.w > seen.square + 1 || p.h > seen.square + 1);
      expect.soft(wide, `pieces wider or taller than a square (${seen.square.toFixed(1)} px)`).toEqual([]);
    });
  }
}

// Openings list with one opening (found by the 2026-12-18 sweep): the panel of tiles is as wide as its
// tiles (a quarter of the area each, as in the mockup), never a full-width panel with one tile in a
// corner; and its mini board grows with the tile.
for (const size of SIZES) {
  test(`Openings list with one opening at ${size.name}: the panel is one tile wide and the mini board fills its tile`, async ({ page }) => {
    await page.setViewportSize({ width: size.width, height: size.height });
    await page.goto('/?scenario=analysed#/openings');
    await page.getByRole('button', { name: /^Played \d+$/ }).click();
    await expect(page.getByRole('region', { name: 'Your most played openings as White' })).toBeVisible();
    const m = await page.evaluate(() => {
      const panel = document.querySelector('.ots')?.getBoundingClientRect();
      const tile = document.querySelector('.ots .ot')?.getBoundingClientRect();
      const mini = document.querySelector('.ots .ot .mini-board')?.getBoundingClientRect();
      const area = document.querySelector('main')?.getBoundingClientRect();
      return { panel: panel?.width ?? 0, tile: tile?.width ?? 0, mini: mini?.width ?? 0, area: area?.width ?? 0 };
    });
    expect.soft(m.panel / m.area, `the panel is ${Math.round(m.panel)} px in an area ${Math.round(m.area)} px wide`).toBeLessThan(0.34);
    expect.soft(m.tile, 'the tile is as wide as the panel').toBeGreaterThan(m.panel - 4);
    // the mini board is 61% of the tile's width (the mockup's rule), so it is not a thumbnail in a corner
    expect.soft(m.mini / m.tile, `mini board ${Math.round(m.mini)} px in a tile ${Math.round(m.tile)} px`).toBeGreaterThan(0.5);
  });
}

// The Filters panel on Games: its last section can be reached by scrolling (the 2026-12-18 write-up
// could not confirm it). The last section is a closed group; once opened, its last row must end
// inside the panel when the panel is scrolled to its end.
for (const size of SIZES) {
  test(`Games Filters at ${size.name}: the last section can be reached by scrolling`, async ({ page }) => {
    await page.setViewportSize({ width: size.width, height: size.height });
    await page.goto('/?scenario=analysed#/games');
    await page.getByRole('button', { name: /^Filters/ }).first().click();
    const panel = page.getByRole('dialog');
    await expect(panel).toBeVisible();
    await panel.locator('summary').last().click();
    // scroll the way a person does (the wheel over the panel); a panel with overflow hidden would not move
    const box = await panel.boundingBox();
    await page.mouse.move((box?.x ?? 0) + 40, (box?.y ?? 0) + 200);
    await page.mouse.wheel(0, 5000);
    await expect.poll(() => panel.evaluate((d) => d.scrollHeight - d.clientHeight - d.scrollTop)).toBeLessThanOrEqual(1);
    const m = await panel.evaluate((d) => {
      const rows = [...d.querySelectorAll('details[open] .fv')];
      const last = rows[rows.length - 1];
      const box = last?.getBoundingClientRect();
      // what is under the middle of the row: the row itself when it is really on screen, not clipped
      const hit = box ? document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2) : null;
      return { panelBottom: d.getBoundingClientRect().bottom, rowBottom: box ? box.bottom : -1, rows: rows.length, onScreen: hit !== null && last !== undefined && last.contains(hit) };
    });
    expect(m.rows, 'rows in the last section').toBeGreaterThan(0);
    expect(m.onScreen, 'the last row is what the eye sees at its place (not clipped)').toBe(true);
    expect(m.rowBottom, `last row bottom ${Math.round(m.rowBottom)} px, panel bottom ${Math.round(m.panelBottom)} px`).toBeLessThanOrEqual(m.panelBottom);
  });
}

// Step 10ba: Progress, All the numbers, fits the window and scrolls inside it (as the mockup does), so
// the heading and the switch stay in sight; it was a page 996 px long in a 760 px window.
for (const size of SIZES) {
  test(`Progress numbers at ${size.name}: the page is as tall as the window and the lists scroll inside it`, async ({ page }) => {
    await page.setViewportSize({ width: size.width, height: size.height });
    await page.goto('/?scenario=analysed#/dashboard');
    await page.getByRole('button', { name: 'All the numbers' }).click();
    await expect(page.getByRole('heading', { level: 2, name: 'In short' })).toBeVisible();
    const m = await page.evaluate(() => ({ page: document.documentElement.scrollHeight, window: innerHeight, nums: document.querySelector('.pr-nums')?.getBoundingClientRect().bottom ?? 0 }));
    expect.soft(m.page, `the page is ${m.page} px in a window ${m.window} px tall`).toBeLessThanOrEqual(m.window);
    expect.soft(m.nums, 'the lists end inside the window').toBeLessThanOrEqual(m.window);
  });
}

// Step 10bb part 2 (B-260): a name in the numbers lists ("You were winning") stays on one line; at 1100 wide
// the long note beside the number ("won 87, drew 12, lost 70") squeezed it to one word per line.
for (const size of [...SIZES, { name: '1100 x 760', width: 1100, height: 760 }]) {
  test(`Progress numbers at ${size.name}: a row's name is not squeezed into one word per line`, async ({ page }) => {
    await page.setViewportSize({ width: size.width, height: size.height });
    await page.goto('/?scenario=analysed#/dashboard');
    await page.getByRole('button', { name: 'All the numbers' }).click();
    const name = page.locator('.nr > span', { hasText: 'You were winning' }).first();
    await expect(name).toBeVisible();
    const h = await name.evaluate((el) => el.getBoundingClientRect().height);
    expect(h, `"You were winning" is ${Math.round(h)} px tall`).toBeLessThan(26);
  });
}

// Step 10bb part 2 (B-261): with a bigger pile the rating tab's third fact ("189 on average, 117 in the 100
// before") was longer, wrapped under the other two and ran out of the card, behind the cards below it.
for (const size of [...SIZES, { name: '1100 x 760', width: 1100, height: 760 }]) {
  test(`Progress rating tab with 50 games a pile at ${size.name}: the facts stay inside the chart card`, async ({ page }) => {
    await page.setViewportSize({ width: size.width, height: size.height });
    await page.goto('/?scenario=analysed#/dashboard');
    await page.getByRole('button', { name: 'All the numbers' }).click();
    await page.getByRole('button', { name: '50', exact: true }).click();
    await page.getByRole('button', { name: 'Back to the answers' }).click();
    await page.getByRole('button', { name: /rating$/ }).click();
    await expect(page.locator('.pr-facts .pr-fact').nth(2)).toBeVisible();
    const m = await page.evaluate(() => {
      const card = document.querySelector('.pr-better')?.getBoundingClientRect();
      const facts = [...document.querySelectorAll('.pr-facts .pr-fact')].map((f) => f.getBoundingClientRect().bottom);
      const tops = new Set([...document.querySelectorAll('.pr-facts .pr-fact')].map((f) => Math.round(f.getBoundingClientRect().top)));
      return { card: card?.bottom ?? 0, facts: Math.max(...facts), rows: tops.size };
    });
    expect(m.rows, 'the three facts stand in one row').toBe(1);
    expect(m.facts, `the facts end at ${Math.round(m.facts)} px, the card at ${Math.round(m.card)} px`).toBeLessThanOrEqual(m.card + 0.5);
  });
}

// Step 10ba: the promotion picker sits on the square the pawn reached (the library put it half a square
// to the right and down), at both sizes, and opens upward from the first rank for Black.
for (const size of SIZES) {
  for (const way of [
    { name: 'White', fen: '8/P6k/8/8/8/8/8/K7 w - - 0 1', from: [0.5, 1.5], to: [0.5, 0.5], square: 'a8' },
    { name: 'Black', fen: '7k/8/8/8/8/7K/1p6/8 b - - 0 1', from: [1.5, 6.5], to: [1.5, 7.5], square: 'b1' },
  ]) {
    test(`Promotion picker for ${way.name} at ${size.name}: it covers the square of the pawn`, async ({ page }) => {
      await page.setViewportSize({ width: size.width, height: size.height });
      const url = `/?scenario=analysed#/explore?${new URLSearchParams({ fen: way.fen, side: 'white', title: 'Explore: promotion', line: way.name === 'White' ? 'a7a8q' : 'b2b1q' }).toString()}`;
      await page.goto(url);
      const board = page.locator('svg.cm-chessboard').first();
      await expect(board).toBeVisible();
      const box = await board.boundingBox();
      if (box === null) throw new Error('no board');
      const s = box.width / 8;
      const at = ([x, y]: number[]) => ({ x: box.x + s * (x ?? 0), y: box.y + s * (y ?? 0) });
      const a = at(way.from);
      const b = at(way.to);
      await page.mouse.move(a.x, a.y);
      await page.mouse.down();
      await page.mouse.move(b.x, (a.y + b.y) / 2, { steps: 4 });
      await page.mouse.move(b.x, b.y, { steps: 4 });
      await page.mouse.up();
      const buttons = page.locator('.promotion-dialog-button');
      await expect(buttons).toHaveCount(4);
      const square = page.locator(`svg.cm-chessboard [data-square="${way.square}"]`).first();
      const q = await square.boundingBox();
      const first = await buttons.first().boundingBox();
      if (q === null || first === null) throw new Error('no boxes');
      // the first button is on the square itself (the queen), never half a square off
      expect.soft(Math.abs(first.x - q.x), `x: button ${Math.round(first.x)}, square ${Math.round(q.x)}`).toBeLessThan(3);
      expect.soft(Math.abs(first.y - q.y), `y: button ${Math.round(first.y)}, square ${Math.round(q.y)}`).toBeLessThan(3);
    });
  }
}

// Step 10bb: the Progress chart fills its card and nothing overlaps: the page is as tall as the window,
// the chart is most of the card's width and a good part of its height, its labels never touch each
// other, and the facts and the dots stay inside the card. Both tabs, 150 games and 400 dots.
for (const size of SIZES) {
  for (const scenario of ['analysed', 'big450']) {
    for (const tab of ['Accuracy', 'rating']) {
      test(`Progress chart (${scenario}, ${tab}) at ${size.name}: it fills its card and nothing overlaps`, async ({ page }) => {
        await page.setViewportSize({ width: size.width, height: size.height });
        await page.goto(`/?scenario=${scenario}#/dashboard`);
        if (tab !== 'Accuracy') {
          await page.getByRole('button', { name: /rating$/ }).click();
        }
        await expect(page.locator('.pr-chart g.dot').first()).toBeAttached();
        await page.waitForTimeout(300);
        const m = await page.evaluate(() => {
          const box = (e: Element | null) => {
            const b = e?.getBoundingClientRect();
            return b ? { x: b.x, y: b.y, w: b.width, h: b.height, r: b.right, b: b.bottom } : null;
          };
          const card = box(document.querySelector('.pr-better'));
          const chart = box(document.querySelector('.pr-chart'));
          const facts = box(document.querySelector('.pr-facts'));
          const svg = box(document.querySelector('.pr-chart svg'));
          const labels = [...document.querySelectorAll('.pr-chart text')].map((t) => ({ t: t.textContent ?? '', ...box(t) }));
          const overlaps: string[] = [];
          for (let i = 0; i < labels.length; i++) {
            for (let j = i + 1; j < labels.length; j++) {
              const a = labels[i];
              const c = labels[j];
              if (a?.x === undefined || c?.x === undefined) continue;
              const hit = a.x < (c.r ?? 0) && c.x < (a.r ?? 0) && (a.y ?? 0) < (c.b ?? 0) && (c.y ?? 0) < (a.b ?? 0);
              if (hit) overlaps.push(`${a.t} / ${c.t}`);
            }
          }
          const outside = labels.filter((l) => chart !== null && ((l.x ?? 0) < chart.x - 1 || (l.r ?? 0) > chart.r + 1 || (l.y ?? 0) < chart.y - 1 || (l.b ?? 0) > chart.b + 1)).map((l) => l.t);
          const dots = [...document.querySelectorAll('.pr-chart g.dot circle')].map((c) => box(c));
          const dotsOut = dots.filter((d) => chart !== null && d !== null && (d.x < chart.x - 1 || d.r > chart.r + 1 || d.y < chart.y - 1 || d.b > chart.b + 1)).length;
          return { card, chart, facts, svg, overlaps, outside, dotsOut, dots: dots.length, pageH: document.documentElement.scrollHeight, win: innerHeight };
        });
        const { card, chart, facts, svg } = m;
        if (!card || !chart || !facts || !svg) throw new Error('the card, chart, facts or drawing is not drawn');
        expect.soft(m.pageH, `the page is ${m.pageH} px in a window ${m.win} px tall`).toBeLessThanOrEqual(m.win);
        expect.soft(chart.w / card.w, 'the chart is most of the card width').toBeGreaterThan(0.85);
        expect.soft(chart.h / card.h, `the chart is ${Math.round(chart.h)} px of a card ${Math.round(card.h)} px tall`).toBeGreaterThan(0.38);
        expect.soft(Math.abs(svg.w - chart.w), 'the drawing is as wide as its box').toBeLessThan(3);
        expect.soft(Math.abs(svg.h - chart.h), 'the drawing is as tall as its box').toBeLessThan(3);
        expect.soft(facts.b, 'the facts end inside the card').toBeLessThanOrEqual(card.b + 1);
        expect.soft(m.overlaps, 'labels that touch each other').toEqual([]);
        expect.soft(m.outside, 'labels outside the chart').toEqual([]);
        expect.soft(m.dotsOut, 'dots outside the chart').toBe(0);
        expect(m.dots).toBeGreaterThan(40);
      });
    }
  }
}

// B-255: below 760 px the menu must be a bar under the page and the page the whole width. The rule that did
// this named a class the shell no longer had, so for a whole batch every page was squeezed into 68 px at 360
// and no check noticed (they looked for scroll and axe only).
for (const width of [360, 600]) {
  test(`shell at ${width}: the menu is a bar at the bottom and the page has the whole width`, async ({ page }) => {
    await page.setViewportSize({ width, height: 740 });
    await page.goto('/?scenario=analysed#/games');
    await expect(page.getByRole('heading', { name: 'Your games' })).toBeVisible();
    const rail = await page.locator('.rail').boundingBox();
    const main = await page.locator('main').boundingBox();
    expect(rail, 'the menu').not.toBeNull();
    expect(main, 'the page').not.toBeNull();
    expect(rail?.width ?? 0, 'the menu spans the window').toBeGreaterThanOrEqual(width - 2);
    expect((rail?.y ?? 0) + (rail?.height ?? 0), 'the menu sits at the bottom').toBeGreaterThanOrEqual(738);
    expect(main?.width ?? 0, 'the page uses the window').toBeGreaterThanOrEqual(width - 20);
  });
}

test('shell at 1280: the menu is a column on the left', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.goto('/?scenario=analysed#/games');
  await expect(page.getByRole('heading', { name: 'Your games' })).toBeVisible();
  const rail = await page.locator('.rail').boundingBox();
  expect(rail?.width ?? 999, 'a narrow column').toBeLessThanOrEqual(100);
  expect(rail?.x ?? 1, 'on the left').toBe(0);
});
