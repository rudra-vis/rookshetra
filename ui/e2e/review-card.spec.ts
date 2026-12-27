// The card of an opened game (Steps 10bg and 10bm): two tabs, the room inside a move, pointing at a
// move. Layout and the flows a unit test cannot see: is anything cut or out of reach, is the card seen
// under the menu.
import { expect, test, type Page } from '@playwright/test';
import { expectPlainWords, expectSound, keep, problems, watch } from './support';

test.beforeEach(({ page }) => {
  watch(page);
});

test.afterEach(({ page }) => {
  expect(problems.get(page), 'console errors and failed requests').toEqual([]);
});

const SIZES = [
  { width: 1280, height: 720 },
  { width: 1100, height: 760 },
  // a common laptop height between the two
  { width: 1280, height: 800 },
] as const;

/** A 60-move game with clocks and a long opening name; your own five-move games; a study game. */
const CARDS = [
  { name: '60-move game', url: '/?scenario=long#/games/99' },
  { name: 'short game', url: '/?scenario=analysed#/games/10' },
  { name: 'study game', url: '/?scenario=study-card#/games/900' },
  { name: 'not analysed', url: '/?scenario=unanalysed#/games/11' },
] as const;

const card = (page: Page) => page.getByRole('region', { name: 'This move' });

/**
 * What is wrong with the card as it stands: something past its side edge, a word cut, or, inside a
 * move, the kinds or the moves out of reach even when the card is scrolled to the end.
 */
const faults = (page: Page) =>
  page.evaluate(() => {
    const out: string[] = [];
    const card = document.querySelector<HTMLElement>('.say .in');
    if (!card) {
      return ['no card'];
    }
    const edge = card.getBoundingClientRect();
    for (const e of card.querySelectorAll<HTMLElement>('*')) {
      const b = e.getBoundingClientRect();
      if (b.width > 0 && !e.closest('.rv-aroom') && !e.closest('.room') && (b.right > edge.right + 1 || b.left < edge.left - 1)) {
        out.push(`past the edge: ${e.className.toString()} ${e.textContent?.trim().slice(0, 30) ?? ''}`);
      }
    }
    // half a pair: the move is centred in it, so it is measured against the button itself
    for (const e of card.querySelectorAll<HTMLElement>('button.rv-half')) {
      const word = e.querySelector('[aria-hidden]')?.getBoundingClientRect().width ?? 0;
      if (word > e.getBoundingClientRect().width + 1) {
        out.push(`cut: ${e.textContent ?? ''} (half a pair)`);
      }
    }
    for (const e of card.querySelectorAll<HTMLElement>('.rv-tile > span[aria-hidden], .rv-kind, .rv-lk > span, .rv-mhead h3, .rv-tabs button, .rv-grades tbody th, .k-top .when')) {
      if (e.clientWidth > 0 && e.scrollWidth > e.clientWidth + 1) {
        out.push(`cut: ${e.textContent ?? ''} (${String(e.scrollWidth)} in ${String(e.clientWidth)})`);
      }
    }
    const room = card.querySelector('.rv-room');
    if (room) {
      const before = card.scrollTop;
      card.scrollTop = card.scrollHeight;
      const end = card.getBoundingClientRect().bottom;
      const kinds = room.querySelector('.rv-kinds')?.getBoundingClientRect();
      const tiles = room.querySelector('.rv-tiles')?.getBoundingClientRect();
      if (!kinds || kinds.bottom > end + 1) {
        out.push('the kinds cannot be reached');
      }
      if (tiles && (tiles.height < 27 || tiles.bottom > end + 1)) {
        out.push(`the moves cannot be reached (${String(Math.round(tiles.height))} px high)`);
      }
      // B-305: hidden words that nothing held stretched the scroll, so the card ended in empty space
      const last = Math.max(...[...card.children].map((c) => c.getBoundingClientRect().bottom));
      if (card.scrollHeight > card.clientHeight + 1 && end - last > 24) {
        out.push(`empty scroll under the card: ${String(Math.round(end - last))} px`);
      }
      card.scrollTop = before;
    }
    return out;
  });

const WIDE = [
  { width: 1280, height: 720 },
  { width: 1100, height: 760 },
  { width: 1920, height: 1080 },
] as const;

const GAMES = [
  { name: 'short', url: '/?scenario=analysed#/games/10' },
  { name: 'middle', url: '/?scenario=two-tabs#/games/97' },
  { name: 'full', url: '/?scenario=two-tabs#/games/98' },
] as const;

for (const size of WIDE) {
  for (const game of GAMES) {
    test(`the ${game.name} game at ${size.width} x ${size.height}: first card, Both, Stats and every move card, nothing cut or out of reach`, async ({ page }) => {
      test.setTimeout(180_000);
      await page.setViewportSize(size);
      await page.goto(game.url);
      await expect(card(page).getByRole('tab', { name: 'Moves' })).toBeVisible();
      expect(await faults(page), 'the first card').toEqual([]);
      await card(page).getByRole('group', { name: 'Whose moves' }).getByRole('button', { name: 'Both' }).click();
      expect(await faults(page), 'Both').toEqual([]);
      await card(page).getByRole('group', { name: 'Whose moves' }).getByRole('button', { name: 'You' }).click();
      await card(page).getByRole('tab', { name: 'Stats' }).click();
      expect(await faults(page), 'Stats').toEqual([]);
      await expectSound(page);
      await card(page).getByRole('tab', { name: 'Moves' }).click();
      const moves = game.name === 'full' ? 156 : game.name === 'middle' ? 54 : 10;
      const wrong: string[] = [];
      for (let at = 1; at <= moves; at += 1) {
        await page.keyboard.press('ArrowRight');
        for (const one of await faults(page)) {
          wrong.push(`move ${String(at)}: ${one}`);
        }
      }
      expect(wrong.slice(0, 12), `${String(wrong.length)} faults`).toEqual([]);
      // inside a move with Both chosen, the pairs
      await card(page).getByRole('group', { name: 'Whose moves' }).getByRole('button', { name: 'Both' }).click();
      await card(page).getByRole('button', { name: /^All \d+$/ }).click();
      expect(await faults(page), 'all moves, both sides').toEqual([]);
    });
  }
}

/**
 * Step 10bo: the card is as big as in the agreed preview (docs/design/review-card/mockup.html, measured with
 * its own page at these three windows). A tighter setting for small windows had made every one of these smaller.
 */
const PREVIEW = [
  { width: 1280, height: 720, h2: '42px', tiles: '14px', box: '14px', count: '14px', arrow: 17 },
  { width: 1100, height: 760, h2: '30px', tiles: '13px', box: '13px', count: '13px', arrow: 0 },
  { width: 1920, height: 1080, h2: '42px', tiles: '17px', box: '14px', count: '14px', arrow: 17 },
] as const;

/** Size, weight and the gap above of one part of the card: "16px 400 7px". */
const looks = (page: Page, part: string) =>
  page
    .locator(`.say .in ${part}`)
    .first()
    .evaluate((e) => {
      const c = getComputedStyle(e);
      return `${c.fontSize} ${c.fontWeight} ${c.marginTop}`;
    });
/** The empty space between each part of the card and the next, in px: a margin under one part adds to the one above the next. */
const gaps = (page: Page) =>
  page.locator('.say .in').evaluate((e) => {
    const parts = [...e.children].filter((c) => c.getBoundingClientRect().height > 0);
    return parts.slice(1).map((c, i) => {
      const above = parts[i] as Element;
      const name = (c.classList.contains('card-situation') ? 'situation' : c.classList[0]) ?? c.tagName.toLowerCase();
      return `${name} ${String(Math.round(c.getBoundingClientRect().top - above.getBoundingClientRect().bottom))}`;
    });
  });
const between = (page: Page, above: string, below: string) =>
  page.locator('.say .in').evaluate((e, [a, b]) => {
    const at = (q: string | undefined) => e.querySelector(q ?? '')?.getBoundingClientRect() ?? new DOMRect();
    return Math.round(at(b).top - at(a).bottom);
  }, [above, below]);
const height = async (page: Page, part: string) => Math.round((await page.locator(part).first().boundingBox())?.height ?? 0);

for (const size of PREVIEW) {
  test(`S10bo-11, S10bo-14, S10bo-16: at ${size.width} x ${size.height} the card has the preview's sizes, and no second scroll bar`, async ({ page }) => {
    await page.setViewportSize(size);
    // the first card
    await page.goto('/?scenario=two-tabs#/games/97');
    await expect(card(page).getByRole('tab', { name: 'Moves' })).toBeVisible();
    const inner = page.locator('.say .in');
    expect(await inner.evaluate((e) => getComputedStyle(e).paddingTop)).toBe('18px');
    expect(await looks(page, 'h2')).toBe(`${size.h2} 700 0px`);
    expect(await page.locator('.k-top').evaluate((e) => getComputedStyle(e).marginBottom)).toBe('8px');
    expect(await looks(page, '.rv-tabs button')).toBe('14px 600 0px');
    expect((await looks(page, '.rv-tile')).split(' ')[0]).toBe(size.tiles);
    expect(await looks(page, '.rv-under')).toBe('16px 400 10px');
    expect(await height(page, '.rv-under')).toBeGreaterThanOrEqual(88);
    expect(await looks(page, '.rv-box p')).toBe(`${size.box} 400 4px`);
    expect(await looks(page, '.rv-box p b')).toBe(`${size.box} 700 0px`);
    expect(await height(page, '.act.main .i')).toBe(size.arrow);
    // the largest squares have 4 px more above and below them, as in the preview
    const more = (await page.locator('.rv-tiles').getAttribute('data-size')) === 'big' ? 4 : 0;
    expect((await gaps(page)).slice(0, 4)).toEqual(['h2 4', 'rv-mhead 17', `rv-tiles ${String(6 + more)}`, `rv-under ${String(10 + more)}`]);
    // the letters of the box's first line are a little narrower, and the cross of a miss is smaller than its letters
    expect(await page.locator('.rv-l1').evaluate((e) => getComputedStyle(e).fontStretch)).toBe('88%');
    const crosses = await page.locator('.rv-tile span[aria-hidden]').evaluateAll((all) =>
      all.flatMap((e) => {
        const cross = e.textContent.endsWith('✕') ? (e.lastElementChild ?? e) : null;
        return cross === null ? [] : [Math.round((100 * parseFloat(getComputedStyle(cross).fontSize)) / parseFloat(getComputedStyle(e).fontSize))];
      }),
    );
    expect([...new Set(crosses)]).toEqual([72]);
    // a list that scrolls has all the height there is: no empty strip is kept under the box
    const list = await page.locator('.rv-tiles').evaluate((e) => ({
      scrolls: e.scrollHeight > e.clientHeight,
      under: Math.round((e.closest('.say')?.getBoundingClientRect().bottom ?? 0) - (document.querySelector('.rv-under')?.getBoundingClientRect().bottom ?? 0)),
    }));
    expect(list.scrolls).toBe(size.height < 800);
    expect(list.scrolls ? list.under : 0).toBe(0);
    // a long name is set narrower, not smaller: only eight letters and more need both
    const names = await page.locator('.rv-tile').evaluateAll((all) =>
      all.map((e) => {
        const text = e.querySelector('span[aria-hidden]');
        return { long: (text?.textContent ?? '').trim().length, same: text !== null && getComputedStyle(text).fontSize === getComputedStyle(e).fontSize };
      }),
    );
    expect(names.some((n) => n.long === 7), 'a name of seven letters to look at').toBe(true);
    expect(names.filter((n) => n.same !== n.long < 8)).toEqual([]);
    // Stats: every button fills its column and is 25 px high
    await card(page).getByRole('tab', { name: 'Stats' }).click();
    const rows = await page.evaluate(() =>
      [...document.querySelectorAll<HTMLElement>('.rv-stats [role=group] .rv-lk')].map((e) => {
        const [a, b] = [e.getBoundingClientRect(), document.querySelector('.rv-hd')?.getBoundingClientRect()];
        return [Math.round(a.height), Math.round(a.width - (b?.width ?? 0))];
      }),
    );
    expect(rows).toEqual([[25, 0], [25, 0], [25, 0], [25, 0]]);
    expect(await page.locator('.rv-stats .rv-wide').evaluateAll((all) => all.map((e) => Math.round(e.getBoundingClientRect().height)))).toEqual([25, 25]);
    expect(await looks(page, '.rv-grades button')).toBe(`${size.count} 700 0px`);
    expect(await height(page, '.rv-grades button')).toBe(23);
    // the drawn marks are as big in their circle as in the preview, and the names take their share of a wide table
    expect(await page.locator('.rv-grades thead svg').evaluateAll((all) => [...new Set(all.map((e) => Math.round(e.getBoundingClientRect().width)))])).toEqual([17]);
    const share = await page.locator('.rv-grades').evaluate((e) => {
      const first = e.querySelector('th, td')?.getBoundingClientRect().width ?? 0;
      return { first: Math.round(first), wide: Math.round((e.getBoundingClientRect().width * 43) / (43 + 30 * e.querySelectorAll('thead .gm').length)) };
    });
    expect(Math.abs(share.first - (size.width === 1100 ? 42 : share.wide)), JSON.stringify(share)).toBeLessThanOrEqual(1);
    // and drawn with the thin lines of the marks under a move, not with the thick ones of the legend
    expect(await page.locator('.rv-grades thead .grade-mark').count()).toBe(0);
    expect(await between(page, 'h2', '.rv-stats')).toBe(17);
    expect(await between(page, '.rv-stats', '.rv-grades')).toBe(7);
    // a weak move
    await page.keyboard.press(']');
    await expect(card(page).getByRole('heading', { level: 2 })).toHaveText('Blunder');
    expect(await inner.evaluate((e) => getComputedStyle(e).paddingTop)).toBe('18px');
    expect(await looks(page, 'h2')).toBe(`${size.h2} 700 0px`);
    // Step 10br: the parts of the card, as in its approved pictures
    expect(await looks(page, '.card-situation')).toBe('16px 400 7px');
    expect(await looks(page, '.card-numbers')).toBe('16px 400 2px');
    expect(await looks(page, '.card-numbers b')).toBe('16px 700 0px');
    expect(await looks(page, '.card-numbers span')).toBe('13.5px 400 0px');
    expect(await looks(page, '.rc-p')).toBe('16px 400 13px');
    expect(await looks(page, '.rc-p b')).toBe('16px 700 0px');
    expect(await looks(page, '.rc-box')).toBe('16px 400 13px');
    expect(await looks(page, '.rc-box p')).toBe('16px 400 0px');
    expect(await looks(page, '.rc-box .route')).toBe('16px 400 7px');
    expect(await looks(page, '.route .steps button')).toBe('13.5px 600 0px');
    expect(await looks(page, '.rc-foot')).toBe('13.5px 400 9px');
    expect(await looks(page, '.rv-room')).toBe('16px 400 12px');
    expect(await page.locator('.rv-kind b').evaluateAll((all) => [...new Set(all.map((e) => getComputedStyle(e).fontWeight))])).toEqual(['700']);
    // a paragraph's own 16 px under it had set the lines 23 to 26 apart
    expect(await gaps(page)).toEqual(['h2 4', 'situation 15', 'card-numbers 2', 'rc-p 13', 'route 7', 'rc-box 13', 'rc-foot 9', 'rv-room 12']);
    // the card scrolls down only: its top line stood 10 px outside, which gave it a second bar along the bottom
    expect(await inner.evaluate((e) => [getComputedStyle(e).overflowX, e.scrollLeft])).toEqual(['hidden', 0]);
    expect(await inner.evaluate((e) => (e as HTMLElement).offsetHeight - e.clientHeight), 'no bar along the bottom').toBe(0);
  });
}

test('pointing at a move moves the board, the graph and the box, and leaving puts them back', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.goto('/?scenario=two-tabs#/games/97');
  const board = page.getByRole('img', { name: /position/i });
  const spot = page.locator('.chance .spot');
  const before = await board.getAttribute('aria-label');
  const spotBefore = await spot.getAttribute('style');
  const tile = card(page).getByRole('group', { name: 'Your moves' }).getByRole('button').nth(3);
  await tile.hover();
  await expect(board).not.toHaveAttribute('aria-label', before ?? '');
  await expect(spot).not.toHaveAttribute('style', spotBefore ?? '');
  await expect(card(page).getByTestId('rv-box')).toContainText('4. ');
  await page.mouse.move(5, 700);
  await expect(board).toHaveAttribute('aria-label', before ?? '');
  await expect(spot).toHaveAttribute('style', spotBefore ?? '');
  await expectSound(page);
});

test('a press never shows another move under a still mouse', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.goto('/?scenario=two-tabs#/games/97');
  const tile = card(page).getByRole('group', { name: 'Your moves' }).getByRole('button').nth(3);
  await tile.click();
  await expect(card(page).getByRole('heading', { level: 2 })).toBeVisible();
  const board = page.getByRole('img', { name: /position/i });
  const shown = await board.getAttribute('aria-label');
  await page.waitForTimeout(400);
  await expect(board).toHaveAttribute('aria-label', shown ?? '');
});

test('the keyboard reaches a move and shows it', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.goto('/?scenario=two-tabs#/games/97');
  const board = page.getByRole('img', { name: /position/i });
  const before = await board.getAttribute('aria-label');
  const tile = card(page).getByRole('group', { name: 'Your moves' }).getByRole('button').first();
  await page.keyboard.press('Tab');
  await tile.focus();
  await expect(board).not.toHaveAttribute('aria-label', before ?? '');
});

for (const size of SIZES) {
  test(`at ${size.width} x ${size.height}: the menu stands beside the card, whole, and the card changes under it`, async ({ page }) => {
    await page.setViewportSize(size);
    await page.goto('/?scenario=long#/games/99');
    await card(page).getByRole('tab', { name: 'Stats' }).click();
    await expect(card(page).getByTestId('card-time')).toBeVisible();
    await page.getByRole('button', { name: 'More about this game' }).click();
    const menu = page.getByRole('dialog', { name: 'More about this game' });
    const box = await menu.boundingBox();
    const cardBox = await card(page).boundingBox();
    if (box === null || cardBox === null) {
      throw new Error('no menu or card on screen');
    }
    expect(box.x + box.width, 'the menu ends where the card starts').toBeLessThanOrEqual(cardBox.x);
    expect(box.x).toBeGreaterThanOrEqual(0);
    expect(box.y).toBeGreaterThanOrEqual(0);
    expect(box.y + box.height).toBeLessThanOrEqual(size.height);
    expect(await menu.evaluate((e) => e.scrollHeight - e.clientHeight), 'scroll inside the menu').toBeLessThanOrEqual(1);
    const shows = menu.getByRole('group', { name: 'What this card shows' });
    // every choice of "Moves of" is inside the menu (the first picture had "Both" cut off)
    const both = await shows.getByRole('button', { name: 'Both', exact: true }).boundingBox();
    expect((both?.x ?? 0) + (both?.width ?? 0)).toBeLessThanOrEqual(box.x + box.width - 8);
    // S10br-9: the group is no sentence that can be pointed at: it stays unfilled and without a line under a mouse
    await shows.getByRole('heading').hover();
    expect(await shows.evaluate((e) => { const c = getComputedStyle(e); return [c.backgroundColor, c.textDecorationLine, c.cursor]; })).toEqual(['rgba(0, 0, 0, 0)', 'none', 'auto']);
    await shows.getByRole('switch', { name: 'Time used' }).click();
    await expect(card(page).getByTestId('card-time')).toHaveCount(0);
    await expect(shows).toBeVisible();
    await expectSound(page);
  });

  test(`at ${size.width} x ${size.height}: Both is kept after a restart and the top buttons stay`, async ({ page }) => {
    await page.setViewportSize(size);
    await page.goto('/?scenario=long#/games/99');
    await page.getByRole('button', { name: 'More about this game' }).click();
    await page.getByRole('dialog', { name: 'More about this game' }).getByRole('button', { name: 'Both', exact: true }).click();
    await page.keyboard.press('Escape');
    await expect(card(page).getByRole('heading', { name: 'All 120 moves' })).toBeAttached();
    await page.locator('.say .in').evaluate((e) => e.scrollTo(0, e.scrollHeight));
    await expect(page.getByRole('button', { name: 'More about this game' })).toBeInViewport();
    await expect(page.getByRole('button', { name: /^(Your|Their) next mistake/ })).toBeInViewport();
    expect(await page.evaluate(() => document.scrollingElement?.scrollTop ?? 0), 'the page itself never scrolls').toBe(0);
    await page.reload();
    await expect(card(page).getByRole('heading', { name: 'All 120 moves' })).toBeAttached();
  });
}

for (const size of SIZES) {
  for (const one of CARDS) {
    test(`first card, ${one.name} at ${size.width} x ${size.height}: its words are plain and nothing is cut`, async ({ page }) => {
      await page.setViewportSize(size);
      await page.goto(one.url);
      if (one.name === 'not analysed') {
        await expect(card(page).getByRole('heading', { name: 'Not analysed yet' })).toBeVisible();
      } else {
        await expect(card(page).getByRole('tab', { name: 'Moves' })).toBeVisible();
      }
      expect(await faults(page)).toEqual([]);
      await expectPlainWords(page);
      await expectSound(page);
    });
  }
}

// Step 10bl: the moves of the engine's line stand on the card and each can be seen on the board
for (const size of SIZES.slice(0, 2)) {
  test(`the line of the better move at ${size.width} x ${size.height}: a pressed move is on the board, pressed again it is gone`, async ({ page }) => {
    await page.setViewportSize(size);
    await page.goto('/?scenario=analysed#/games/10?move=7');
    const line = card(page).getByRole('group', { name: 'The better line' });
    const onBoard = page.getByRole('img', { name: /of the better line/ });
    await expect(card(page)).toContainText(/Better: .+\. Best play .+:/);
    await expect(card(page)).toContainText('Point at a move to see it on the board.');
    const second = line.getByRole('button').nth(1);
    // pointed at: on the board while the pointer is there, and nothing under it moves
    const place = await line.boundingBox();
    await second.hover();
    await expect(onBoard).toBeVisible();
    await expect(second).toHaveAttribute('aria-pressed', 'false');
    expect(await line.boundingBox()).toEqual(place);
    await page.mouse.move(2, 2);
    await expect(onBoard).toHaveCount(0);
    await second.click();
    await expect(second).toHaveAttribute('aria-pressed', 'true');
    await page.mouse.move(2, 2);
    await expect(onBoard).toBeVisible();
    await expect(card(page)).not.toContainText('Point at a move to see it on the board.');
    await second.click();
    await page.mouse.move(2, 2);
    await expect(onBoard).toHaveCount(0);
    await expect(card(page)).toContainText('Point at a move to see it on the board.');
    // Explore stays one press away, and the card does not scroll sideways
    await expect(card(page).getByRole('button', { name: /^Open in Explore/ })).toBeVisible();
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(size.width);
    await expectPlainWords(page);
    await expectSound(page);
  });
}

/** The three cards of the approved pictures of Step 10br. */
const PICTURED = [
  { name: 'a king let off', url: '/?scenario=card-pictures#/games/94?move=14' },
  { name: 'a mate in 8', url: '/?scenario=card-pictures#/games/94?move=35' },
  { name: 'a slow loss', url: '/?scenario=card-pictures#/games/95?move=43' },
] as const;

for (const size of [...SIZES.slice(0, 2), { width: 1920, height: 1048 }, { width: 760, height: 900 }, { width: 360, height: 740 }]) {
  test(`S10br-2, S10br-7, S10br-8: the three approved cards at ${size.width} x ${size.height}, whole and in plain words`, async ({ page }) => {
    await page.setViewportSize(size);
    for (const one of PICTURED) {
      await page.goto('about:blank');
      await page.goto(one.url);
      await expect(card(page).locator('.rc-foot')).toBeVisible();
      expect(await faults(page), one.name).toEqual([]);
      await expectPlainWords(page);
      await expectSound(page);
      await keep(page, `card-10br-${one.name.replaceAll(' ', '-')}-${String(size.width)}`, test.info().project.name);
    }
  });
}

test('S10br-8: pointing at the sentence plays the moves in between; the card stays still and leaving stops it', async ({ page }) => {
  await page.setViewportSize({ width: 1920, height: 1048 });
  await page.goto(PICTURED[2].url);
  const foot = card(page).locator('.rc-foot');
  await expect(foot).toContainText('Point at a move');
  const before = await card(page).locator('.rv-room').boundingBox();
  await card(page).locator('.shows').hover();
  const seen = new Set<string>();
  await expect
    .poll(async () => {
      seen.add((await foot.innerText()).split(/\s(?=takes|attacks|gives|moves|Move)/)[0] ?? '');
      return seen.size;
    }, { intervals: [120], timeout: 6_000 })
    .toBeGreaterThanOrEqual(5);
  expect((await card(page).locator('.rv-room').boundingBox())?.y, 'the moves under it did not jump').toBe(before?.y);
  await page.mouse.move(2, 2);
  await expect(foot).toContainText('Point at a move');
  await expect(page.getByRole('img', { name: /of the line/ })).toHaveCount(0);
});

test('S10br-8: a card that changes under a still mouse leaves the move on the board; the sentence plays once the mouse moves', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 720 });
  await page.goto(PICTURED[2].url);
  const foot = card(page).locator('.rc-foot');
  const sentence = card(page).locator('.shows');
  const place = await sentence.boundingBox();
  const at = { x: (place?.x ?? 0) + 40, y: (place?.y ?? 0) + (place?.height ?? 0) / 2 };
  // the mouse comes to rest while the card of the move before stands there, then the keys go on
  await page.keyboard.press('ArrowLeft');
  await expect(card(page)).not.toContainText('Nc2 loses');
  await page.mouse.move(at.x, at.y);
  await page.keyboard.press('ArrowRight');
  await expect(sentence).toBeVisible();
  // time for two moves of its film
  await page.waitForTimeout(1_600);
  await expect(foot).toContainText('Point at a move');
  await expect(page.getByRole('img', { name: /of the line/ })).toHaveCount(0);
  await page.mouse.move(at.x + 12, at.y);
  await expect(page.getByRole('img', { name: /of the line/ })).toBeVisible();
});

for (const size of [{ width: 1920, height: 1048 }, { width: 1280, height: 720 }, { width: 1100, height: 760 }, { width: 760, height: 900 }, { width: 360, height: 740 }]) {
  test(`S10br-3 at ${size.width} x ${size.height}: the help window is whole, its numbers stand on their parts, and it closes`, async ({ page }) => {
    await page.setViewportSize(size);
    await page.goto(PICTURED[0].url);
    await expect(page.getByTestId('trap')).toBeVisible();
    const ask = page.getByRole('button', { name: 'How to read the card' });
    await ask.click();
    const help = page.getByRole('dialog', { name: 'How to read the card' });
    const box = await help.boundingBox();
    if (box === null) {
      throw new Error('no window');
    }
    expect(box.x).toBeGreaterThanOrEqual(0);
    expect(box.y).toBeGreaterThanOrEqual(0);
    expect(box.x + box.width).toBeLessThanOrEqual(size.width);
    expect(box.y + box.height).toBeLessThanOrEqual(size.height);
    for (const at of ['The card', 'The signs']) {
      await help.getByRole('button', { name: at, exact: true }).click();
      const wrong = await help.evaluate((e) => {
        const body = e.querySelector('.help-body') as HTMLElement;
        const edge = body.getBoundingClientRect();
        return [
          ...(body.scrollWidth > body.clientWidth + 1 ? [`scrolls sideways: ${String(body.scrollWidth)} in ${String(body.clientWidth)}`] : []),
          ...[...body.querySelectorAll('li, p, h2, h3, .bbd')].filter((x) => x.getBoundingClientRect().right > edge.right + 1).map((x) => `past the edge: ${x.textContent.slice(0, 30)}`),
        ];
      });
      expect(wrong, at).toEqual([]);
      // the end of a page can be reached, and "Got it" stands under it at all times
      await help.locator('.help-body').evaluate((e) => e.scrollTo(0, e.scrollHeight));
      await expect(help.getByRole('button', { name: 'Got it' })).toBeInViewport({ ratio: 1 });
      await keep(page, `card-help-${at === 'The card' ? 'card' : 'signs'}-${String(size.width)}`, test.info().project.name);
    }
    // the eight on the mark of the move: under the bishop on g4, not on another square
    await help.getByRole('button', { name: 'The card', exact: true }).click();
    const [eight, board] = [await help.locator('.on-board').boundingBox(), await help.locator('.bbd').boundingBox()];
    if (eight === null || board === null) {
      throw new Error('no board in the window');
    }
    const [file, rank] = [Math.floor((8 * (eight.x + eight.width / 2 - board.x)) / board.width), 8 - Math.floor((8 * (eight.y + eight.height / 2 - board.y)) / board.height)];
    expect(`${'abcdefgh'[file] ?? ''}${String(rank)}`).toBe('g3');
    await page.keyboard.press('Escape');
    await expect(help).toHaveCount(0);
    await expect(ask).toBeFocused();
    await expectSound(page);
  });
}

// Step 10bm: the app's own hover bubble, in place of the system's
for (const size of SIZES.slice(0, 2)) {
  test(`at ${size.width} x ${size.height}: the hover bubble stands inside the window, beside its button, and Esc takes it`, async ({ page }) => {
    await page.setViewportSize(size);
    await page.goto('/?scenario=two-tabs#/games/97');
    // the last button on the card's top line and the first of the line of moves: at the edges of the panel
    for (const name of ['How to read the card', 'All moves']) {
      const button = page.getByRole('button', { name, exact: true });
      await button.hover();
      const tip = page.getByRole('tooltip');
      await expect(tip).toHaveText(name);
      const [a, b] = [await tip.boundingBox(), await button.boundingBox()];
      if (a === null || b === null) {
        throw new Error('no bubble');
      }
      expect(a.x).toBeGreaterThanOrEqual(0);
      expect(a.x + a.width).toBeLessThanOrEqual(size.width);
      expect(a.y).toBeGreaterThanOrEqual(0);
      expect(a.y + a.height <= b.y || a.y >= b.y + b.height, 'not over the button').toBe(true);
      await page.keyboard.press('Escape');
      await expect(tip).toHaveCount(0);
      await page.mouse.move(2, 2);
    }
    await expectSound(page);
  });
}
