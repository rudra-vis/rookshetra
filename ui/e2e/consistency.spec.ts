// Step 10bi: the last consistency pass. The third tile of Today keeps its button in the square,
// Progress with its speed choice keeps one top row, and nothing is cut off.
import { type Locator, type Page, expect, test } from '@playwright/test';
import { openNumbers, openPlayedFrom, problems, watch } from './support';

test.beforeEach(({ page }) => {
  watch(page);
});

test.afterEach(({ page }) => {
  expect(problems.get(page), 'console errors and failed requests').toEqual([]);
});

const LONG = {
  h2: 'Look again at move 19 of your game against Quietmove_rk with the longer clock',
  p: 'You played gxf4 here and it ignored the threat to your bishop, which was the biggest loss of the whole game. Look at what your opponent wanted to do next, then find a move that stops it and keeps the pawn you won earlier.',
  meta: 'vs Quietmove_rk · 14 Nov 2026 · lost on time after a long endgame',
};

for (const size of [
  { width: 1280, height: 720 },
  { width: 1100, height: 760 },
]) {
  test(`today at ${size.width} x ${size.height}: every tile keeps its button inside, with long texts`, async ({ page }) => {
    await page.setViewportSize(size);
    await page.goto('/?scenario=analysed#/');
    const game = page.getByRole('region', { name: 'Part 3: One game' });
    await expect(game.getByRole('link', { name: 'Open move 19' })).toBeVisible();
    await page.evaluate((long) => {
      for (const tile of document.querySelectorAll('section[aria-label^="Part "]')) {
        const h2 = tile.querySelector('h2');
        const p = tile.querySelector('.in > p:not(.meta)');
        const meta = tile.querySelector('.in > p.meta');
        if (h2) h2.textContent = long.h2;
        if (p) p.textContent = long.p;
        if (meta) meta.textContent = long.meta;
      }
    }, LONG);
    const cut = await page.evaluate(() =>
      [...document.querySelectorAll('section[aria-label^="Part "]')].flatMap((tile) => {
        const box = tile.getBoundingClientRect();
        return [...tile.querySelectorAll('.foot .btn, .foot a')]
          .filter((b) => b.getBoundingClientRect().bottom > box.bottom - 4)
          .map((b) => `${tile.getAttribute('aria-label') ?? ''}: ${b.textContent ?? ''}`);
      }),
    );
    await page.screenshot({ path: `../target/b7b-run/today-long-${String(size.width)}.png`, scale: 'css' });
    expect(cut, 'buttons cut off by their tile').toEqual([]);
  });
}

for (const size of [
  { width: 1280, height: 720 },
  { width: 1280, height: 800 },
  { width: 1100, height: 760 },
]) {
  test(`progress at ${size.width} x ${size.height}: the top row is one line and nothing under it is cut`, async ({ page }) => {
    await page.setViewportSize(size);
    await page.goto('/?scenario=analysed#/dashboard');
    await expect(page.getByRole('group', { name: 'Speed' })).toBeVisible();
    const seen = await page.evaluate(() => {
      const top = document.querySelector('.progress-page .topline')?.getBoundingClientRect().height ?? 0;
      const cut = [...document.querySelectorAll('.pr-grid > section')].flatMap((section) => {
        const bottom = section.getBoundingClientRect().bottom;
        return [...section.querySelectorAll('h2, p, a, button, .mini-board, .pr-leg')]
          .filter((e) => !e.closest('.pr-rows') && e.getBoundingClientRect().bottom > bottom - 6)
          .map((e) => `${section.getAttribute('aria-label') ?? ''}: ${(e.textContent || e.className.toString()).slice(0, 40)}`);
      });
      // the won, drawn and lost bar must not be squeezed to a hairline
      const bar = document.querySelector('.pr-seg')?.getBoundingClientRect().height ?? 0;
      return { top: Math.round(top), bar: Math.round(bar), cut };
    });
    await page.screenshot({ path: `../target/b7b-run/progress-${String(size.width)}.png`, scale: 'css' });
    expect(seen.top, 'the top row wraps').toBeLessThanOrEqual(48);
    expect(seen.cut, 'cut off at the bottom of its box').toEqual([]);
    expect(seen.bar, 'the won and lost bar').toBeGreaterThanOrEqual(20);
  });
}

test('review at 1100 x 760: every action under the card keeps its words inside it', async ({ page }) => {
  await page.setViewportSize({ width: 1100, height: 760 });
  await page.goto('/?scenario=analysed#/games/10?move=10');
  await expect(page.getByRole('button', { name: 'Play from here' })).toBeVisible();
  const tight = await page.getByRole('button', { name: 'Play from here' }).evaluate((button) => {
    const row = button.closest('.deck')?.getBoundingClientRect();
    const words = document.createRange();
    words.selectNodeContents(button);
    const text = words.getBoundingClientRect();
    return { spare: Math.round((row?.right ?? 0) - text.right), over: button.scrollWidth - button.clientWidth };
  });
  expect(tight.over, 'the words are wider than the button').toBeLessThanOrEqual(0);
  expect(tight.spare, 'room between the words and the edge of the card').toBeGreaterThanOrEqual(2);
});

// Step 10bo. A link inherits the page's 16 px and its taller lines, so beside a button it was the bigger one.
test('S10bo-23: a link that looks like a button is as big as the buttons beside it', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 720 });
  const pairs: string[] = [];
  for (const at of ['returning#/', 'analysed#/settings', 'hub#/puzzles', 'analysed#/play']) {
    await page.goto('about:blank');
    await page.goto(`/?scenario=${at}`);
    await expect(page.locator('a.btn').first()).toBeVisible();
    pairs.push(
      ...(await page.locator('a.btn').evaluateAll((links) =>
        links.flatMap((link) =>
          [...(link.parentElement?.children ?? [])]
            .filter((b) => b.matches('button.btn'))
            .map((b) => {
              const [mine, its] = [link, b].map((e) => `${getComputedStyle(e).fontSize} ${String(Math.round(e.getBoundingClientRect().height))}`);
              return mine === its ? 'same' : `"${link.textContent ?? ''}" is ${mine ?? ''} px, "${b.textContent ?? ''}" ${its ?? ''} px`;
            }),
        ),
      )),
    );
  }
  expect(pairs.length).toBeGreaterThanOrEqual(4);
  expect(pairs.filter((p) => p !== 'same')).toEqual([]);
});

/** How many points where the date stands (the box's left part, its edge left out: one browser has a calendar sign at the right) are not its ground colour. */
const inked = async (page: Page, box: Locator) =>
  page.evaluate(
    async (png) => {
      const picture = new Image();
      picture.src = `data:image/png;base64,${png}`;
      await picture.decode();
      const [w, h] = [Math.round(picture.width * 0.6), picture.height - 8];
      const draw = Object.assign(document.createElement('canvas'), { width: w, height: h }).getContext('2d');
      draw?.drawImage(picture, -4, -4);
      const at = draw?.getImageData(0, 0, w, h).data ?? new Uint8ClampedArray();
      let n = 0;
      for (let i = 0; i < at.length; i += 4) {
        n += [0, 1, 2].some((c) => Math.abs((at[i + c] ?? 0) - (at[c] ?? 0)) > 24) ? 1 : 0;
      }
      return n;
    },
    (await box.screenshot()).toString('base64'),
  );

// The window's web engine draws today's date in an empty date box, so a day nobody chose looked chosen.
test('S10bo-22: an empty date box shows no date, it says "any day"', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.goto('/?scenario=analysed#/games');
  await page.getByRole('button', { name: /^Filters/ }).click();
  const box = page.getByRole('dialog', { name: 'Filters' }).locator('.fd input').first();
  await box.scrollIntoViewIfNeeded();
  const words = () => box.evaluate((e) => (e.parentElement ? getComputedStyle(e.parentElement, '::after').content : 'none'));
  expect(await words()).toBe('"any day"');
  // without our own words the box is empty
  const only = await page.addStyleTag({ content: '.dbox::after{color:transparent!important}' });
  expect(await inked(page, box)).toBe(0);
  // typing one needs the day, month and year of the box itself
  await box.focus();
  expect(await words()).toBe('none');
  expect(await inked(page, box)).toBeGreaterThan(40);
  await box.fill('2026-11-01');
  await expect(page).toHaveURL(/2026-11-01/);
  expect(await words()).toBe('none');
  expect(await inked(page, box)).toBeGreaterThan(40);
  await only.dispose();
});

/** The cards in the colour of their area, with controls on them. */
const COLOURED = '.say, .pnext, .ghero, .acct, .ahero, .pr-better';

// On a card of the area's colour the page's ring had that same colour, so nobody could see where the keyboard stood.
for (const colorScheme of ['dark', 'light'] as const) {
  test(`S10bo-26: the keyboard's ring can be seen on every coloured card, ${colorScheme}`, async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 720 });
    await page.emulateMedia({ colorScheme });
    const faint: string[] = [];
    let looked = 0;
    for (const at of ['analysed#/games/10', 'analysed#/games/10?move=10', 'hub#/puzzles', 'hub#/puzzles/1', 'ready#/games', 'analysed#/openings/Italian%20Game?side=white', 'analysed#/settings', 'analysed#/about', 'analysed#/dashboard']) {
      await page.goto('about:blank');
      await page.goto(`/?scenario=${at}`);
      await expect(page.locator(COLOURED).first(), at).toBeVisible();
      await page.keyboard.press('Tab'); // from now on a focus is the keyboard's
      const rings = await page.locator(COLOURED).evaluateAll((cards) => {
        const pen = Object.assign(document.createElement('canvas'), { width: 1, height: 1 }).getContext('2d', { willReadFrequently: true });
        /** The colours painted over each other, the first at the bottom; as red, green and blue. */
        const mix = (colours: string[]) => {
          pen?.clearRect(0, 0, 1, 1);
          for (const c of colours) {
            if (pen) pen.fillStyle = c;
            pen?.fillRect(0, 0, 1, 1);
          }
          return [...(pen?.getImageData(0, 0, 1, 1).data ?? [])].slice(0, 3);
        };
        const light = (rgb: number[]) => {
          const [r = 0, g = 0, b = 0] = rgb.map((v) => (v / 255 <= 0.03928 ? v / 255 / 12.92 : ((v / 255 + 0.055) / 1.055) ** 2.4));
          return 0.2126 * r + 0.7152 * g + 0.0722 * b;
        };
        return cards.flatMap((card) =>
          [...card.querySelectorAll<HTMLElement>('button, a[href], input')]
            .filter((e) => e.checkVisibility() && !e.closest('.pop') && !(e as HTMLButtonElement).disabled)
            .map((e) => {
              e.focus();
              const css = getComputedStyle(e);
              const under: string[] = [];
              // a ring outside the control lies on what is behind it, a ring inside it on the control
              for (let on: Element | null = parseFloat(css.outlineOffset) < 0 ? e : e.parentElement; on; on = on.parentElement) {
                under.unshift(getComputedStyle(on).backgroundColor);
              }
              const [a, b] = [light(mix(under)), light(mix([...under, css.outlineColor]))].sort((x, y) => y - x);
              const contrast = css.outlineStyle === 'none' || parseFloat(css.outlineWidth) === 0 ? 0 : ((a ?? 0) + 0.05) / ((b ?? 0) + 0.05);
              return { name: (e.getAttribute('aria-label') ?? e.textContent ?? e.id).trim().slice(0, 30), contrast: Math.round(contrast * 10) / 10 };
            }),
        );
      });
      looked += rings.length;
      faint.push(...rings.filter((r) => r.contrast < 3).map((r) => `${at} "${r.name}": ${String(r.contrast)}`));
    }
    expect(faint).toEqual([]);
    expect(looked).toBeGreaterThan(40);
  });
}

// The card's top row covers the lines that scroll under it; it covered the upper side of its own ring too.
test("S10bo-26: the ring of a button in the card's top row is whole", async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.emulateMedia({ colorScheme: 'light' });
  await page.goto('/?scenario=analysed#/games/10');
  const more = page.getByRole('button', { name: 'More about this game' });
  await expect(more).toBeVisible();
  await page.keyboard.press('Tab');
  await more.focus();
  const [box, ring] = [await more.boundingBox(), await more.evaluate((e) => getComputedStyle(e).outlineColor)];
  // the ring is 3 px wide and stands 2 px off: a line through its upper side, clear of the corners
  const png = await page.screenshot({ clip: { x: (box?.x ?? 0) + 12, y: Math.round((box?.y ?? 0) - 4), width: Math.round((box?.width ?? 0) - 24), height: 1 } });
  const off = await page.evaluate(
    async ({ data, colour }) => {
      const picture = new Image();
      picture.src = `data:image/png;base64,${data}`;
      await picture.decode();
      const pen = Object.assign(document.createElement('canvas'), { width: picture.width, height: 2 }).getContext('2d', { willReadFrequently: true });
      pen?.drawImage(picture, 0, 0);
      if (pen) pen.fillStyle = colour;
      pen?.fillRect(0, 1, 1, 1);
      const [line, want] = [pen?.getImageData(0, 0, picture.width, 1).data ?? [], pen?.getImageData(0, 1, 1, 1).data ?? []];
      return [...line].filter((v, i) => Math.abs(v - (want[i % 4] ?? 0)) > 12).length;
    },
    { data: png.toString('base64'), colour: ring },
  );
  expect(off, 'points of the upper side that do not have the ring’s colour').toBe(0);
});

// Step 10bo: what the browser and the old base styles added by themselves, and the approved design
// (docs/design/step-10ax) does not have: B-325 and B-326.
/** Top, bottom, left, right and middle of an element, in whole tenths. */
const box = (at: Locator) =>
  at.evaluate((e) => {
    const b = e.getBoundingClientRect();
    return { top: b.top, bottom: b.bottom, left: b.left, right: b.right, middle: (b.top + b.bottom) / 2 };
  });

test('S10bo-27: a page heading stands level with what is beside it', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 720 });
  for (const [at, beside] of [
    ['analysed#/games', '.topline .pair'],
    ['many#/games?view=moments&q=lost', '.topline .pair'],
    ['analysed#/openings', '.topline .pair'],
    ['analysed#/dashboard', '.topline .pair'],
    ['hub#/puzzles', '.topline .r .btn'],
    ['analysed#/play', '.topline .r .btn'],
    ['analysed#/settings', '.topline .r .btn'],
  ] as const) {
    await page.goto('about:blank');
    await page.goto(`/?scenario=${at}`);
    const heading = page.locator('.topline h1');
    await expect(heading, at).toBeVisible();
    const [h1, other] = [await box(heading), await box(page.locator(beside).first())];
    expect(Math.abs(h1.middle - other.middle), at).toBeLessThanOrEqual(1.5);
  }
});

test('S10bo-27: the tiles of a list start at its edge, with their lines together', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 720 });
  for (const at of ['analysed#/games', 'many#/games?view=moments&q=lost']) {
    await page.goto('about:blank');
    await page.goto(`/?scenario=${at}`);
    const list = page.locator('ul.gl');
    const tile = list.locator('li.gc').first();
    await expect(tile, at).toBeVisible();
    const [outer, first] = [await box(list), await box(tile)];
    expect(first.left - outer.left, `${at}: an empty strip before the first tile`).toBeLessThanOrEqual(1);
    expect(first.top - outer.top, at).toBeLessThanOrEqual(1);
    const [head, title, meta] = [await box(tile.locator('.ghd')), await box(tile.locator('h3')), await box(tile.locator('.gmeta').first())];
    expect(title.top - head.bottom, `${at}: above the title`).toBeLessThanOrEqual(4);
    if (at.startsWith('analysed')) {
      expect(meta.top - title.bottom, `${at}: under the title`).toBeLessThanOrEqual(4);
    }
  }
});

test('S10bo-27: the heading of a strip and its line belong together', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 720 });
  for (const at of ['analysed#/openings', 'analysed#/play', 'fresh#/']) {
    await page.goto('about:blank');
    await page.goto(`/?scenario=${at}`);
    if (at.endsWith('/openings')) {
      // the strip is with the user's own openings, one press from the list of all of them (Step 10br)
      await page.getByRole('button', { name: /^Played \d+$/ }).click();
    }
    const strip = page.locator('.strip').first();
    await expect(strip, at).toBeVisible();
    const [h2, p] = [await box(strip.locator('h2')), await box(strip.locator('p').first())];
    expect(p.top - h2.bottom, at).toBeLessThanOrEqual(4);
  }
});

test('S10bo-27: a slider has no frame around it', async ({ page }) => {
  await page.goto('/?scenario=analysed#/settings');
  const sliders = page.locator('input[type=range]');
  await expect(sliders).toHaveCount(2);
  for (const slider of await sliders.all()) {
    const s = await slider.evaluate((e) => [getComputedStyle(e).borderTopWidth, getComputedStyle(e).paddingLeft]);
    expect(s).toEqual(['0px', '0px']);
  }
});

test('S10bo-27: the cards of Progress start at one height', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.goto('/?scenario=analysed#/dashboard');
  await expect(page.locator('.pr-costs')).toBeVisible();
  const [grid, better, costs] = [await box(page.locator('.pr-grid')), await box(page.locator('.pr-better')), await box(page.locator('.pr-costs'))];
  expect([better.top - grid.top, costs.top - grid.top, grid.bottom - costs.bottom].map(Math.round)).toEqual([0, 0, 0]);
});

for (const size of [
  { width: 1280, height: 720 },
  { width: 1280, height: 800 },
  { width: 1920, height: 1080 },
]) {
  test(`S10bo-27: a score of 100% stays in its tile at ${size.width} x ${size.height}`, async ({ page }) => {
    await page.setViewportSize(size);
    await page.goto('/?scenario=analysed#/openings');
    await page.getByRole('button', { name: /^Played \d+$/ }).click();
    const score = page.locator('.ot .sc b').first();
    await expect(score).toBeVisible();
    // the class a full score gets (Openings.test.tsx), on a sample tile
    await score.evaluate((e) => {
      e.textContent = '100%';
      e.classList.add('full');
    });
    const over = await score.evaluate((e) => {
      const range = document.createRange();
      range.selectNodeContents(e);
      const tile = e.closest('.ot');
      if (tile === null) throw new Error('no tile');
      return range.getBoundingClientRect().right - (tile.getBoundingClientRect().right - parseFloat(getComputedStyle(tile).paddingRight));
    });
    expect(over).toBeLessThanOrEqual(1);
  });
}

for (const size of [
  { width: 1280, height: 720 },
  { width: 1100, height: 760 },
]) {
  test(`S10bo-28: "The game in numbers" has its two columns side by side at ${size.width} x ${size.height}`, async ({ page }) => {
    await page.setViewportSize(size);
    await page.goto('/?scenario=analysed#/games/10');
    await openNumbers(page);
    const rows = page.getByRole('region', { name: 'The game in numbers table' }).getByRole('row');
    await expect(rows).toHaveCount(12);
    const found = await rows.evaluateAll((trs) =>
      trs.map((tr) => {
        const [, a, b] = [...tr.children].map((c) => c.getBoundingClientRect());
        if (a === undefined || b === undefined) return 'no two numbers';
        return Math.abs(a.top - b.top) < 1 && b.left >= a.right - 1 ? 'beside' : 'stacked';
      }),
    );
    expect(found).toEqual(Array.from({ length: 12 }, () => 'beside'));
    const cut = await rows.first().evaluate((tr) => [...tr.children].filter((c) => c.scrollWidth > c.clientWidth + 1).length);
    expect(cut, 'names that are cut off').toBe(0);
  });
}

test('S10bo-27: the count of a list stands beside its page sizes, at the right', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 720 });
  for (const at of ['analysed#/games', 'many#/games?view=moments&q=lost', 'many#/puzzles?all=1']) {
    await page.goto('about:blank');
    await page.goto(`/?scenario=${at}`);
    const sizes = page.getByRole('group', { name: 'How many at a time' });
    await expect(sizes, at).toBeVisible();
    const [count, group] = [await box(page.locator('.gcount').first()), await box(sizes)];
    expect(group.left - count.right, at).toBeLessThanOrEqual(24);
    expect(group.left - count.right, at).toBeGreaterThanOrEqual(0);
  }
});

test('S10bo-27: the three fields of the first page have one frame', async ({ page }) => {
  await page.goto('/?scenario=fresh#/');
  const fields = page.locator('.wside .fld input');
  await expect(fields).toHaveCount(3);
  const frames = await fields.evaluateAll((es) => es.map((e) => `${getComputedStyle(e).borderTopWidth} ${getComputedStyle(e).borderTopColor}`));
  expect(new Set(frames).size, frames.join(' | ')).toBe(1);
});

test('S10bo-28: a line of "Played from this game" is one line, not a word a row', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.goto('/?scenario=analysed#/games/10?move=5');
  await openPlayedFrom(page);
  const line = page.getByRole('list', { name: 'Played from this game' }).getByRole('listitem').first();
  await expect(line).toBeVisible();
  const { top, bottom } = await box(line);
  expect(bottom - top).toBeLessThanOrEqual(64);
});

test('S10bo-27: on Settings a label is not smaller than its explanation, and the help texts look the same', async ({ page }) => {
  await page.goto('/?scenario=analysed#/settings');
  const legal = page.getByRole('switch', { name: /^Show legal moves/ });
  await expect(legal).toBeVisible();
  const size = (e: Element) => parseFloat(getComputedStyle(e).fontSize);
  expect(await legal.locator('b').evaluate(size)).toBeGreaterThanOrEqual(await legal.locator('small').evaluate(size));
  const helps = await page.locator('.sets .help, .sets .fld small').evaluateAll((es) => es.map((e) => `${getComputedStyle(e).fontSize} ${getComputedStyle(e).color}`));
  expect(helps.length).toBeGreaterThan(3);
  expect(new Set(helps).size, helps.join(' | ')).toBe(1);
});

test('S10bo-28: the marks of the colour legend are round and readable', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.goto('/?scenario=analysed#/games/10');
  await openNumbers(page);
  await page.getByText('What the colours and marks mean').click();
  const marks = page.locator('.legend .grade-mark');
  await expect(marks).toHaveCount(10);
  const muted = await page.locator('.legend li > span').last().evaluate((e) => getComputedStyle(e).color);
  const wrong = await marks.evaluateAll(
    (es, faint) => es.filter((e) => e.getBoundingClientRect().width > 26 || getComputedStyle(e).color === faint).map((e) => `${e.className} ${String(Math.round(e.getBoundingClientRect().width))}`),
    muted,
  );
  expect(wrong).toEqual([]);
});

test('S10bo-27: the columns of "All the numbers" start at one height', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 720 });
  /** For each column (one left edge), where its first card starts. */
  const starts = (es: Element[]) => {
    const first = new Map<number, number>();
    for (const e of es) {
      const { left, top } = e.getBoundingClientRect();
      first.set(Math.round(left), Math.min(first.get(Math.round(left)) ?? Infinity, Math.round(top)));
    }
    return [...first.values()];
  };
  await page.goto('/?scenario=analysed#/dashboard');
  await page.getByRole('button', { name: 'All the numbers' }).click();
  const cards = await page.locator('.pr-nums section').evaluateAll(starts);
  expect(cards.length).toBe(3);
  expect(Math.max(...cards) - Math.min(...cards), cards.join(' ')).toBeLessThanOrEqual(1);
});

test('S10bo-28: a short name stays whole over its column in the small window', async ({ page }) => {
  await page.setViewportSize({ width: 1100, height: 760 });
  await page.goto('/?scenario=analysed#/games/10');
  await openNumbers(page);
  const heads = page.locator('.summary-panel thead th');
  await heads.nth(1).evaluate((e) => (e.textContent = 'pawnstorm'));
  await heads.nth(2).evaluate((e) => (e.textContent = 'quietmover (you)'));
  const rows = await heads.nth(1).evaluate((e) => {
    const text = document.createRange();
    text.selectNodeContents(e);
    return new Set([...text.getClientRects()].map((r) => Math.round(r.top))).size;
  });
  expect(rows).toBe(1);
  const [table, panel] = [await box(page.locator('.summary-panel table')), await box(page.locator('.summary-panel'))];
  expect(table.right).toBeLessThanOrEqual(panel.right + 0.5);
});
