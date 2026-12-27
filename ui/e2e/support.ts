import AxeBuilder from '@axe-core/playwright';
import { expect, type Page } from '@playwright/test';

/** What went wrong on each page so far: console errors, page errors, failed requests, 4xx and 5xx. */
export const problems = new WeakMap<Page, string[]>();

/** Starts collecting problems for `page`; call it before the page loads anything. */
export function watch(page: Page): void {
  const seen: string[] = [];
  problems.set(page, seen);
  page.on('console', (m) => {
    if (m.type() === 'error') {
      seen.push(`console error: ${m.text()}`);
    }
  });
  page.on('pageerror', (e) => seen.push(`page error: ${e.message}`));
  page.on('requestfailed', (r) => seen.push(`request failed: ${r.url()} ${r.failure()?.errorText ?? ''}`));
  page.on('response', (r) => {
    if (r.status() >= 400) {
      seen.push(`bad response: ${r.status()} ${r.url()}`);
    }
  });
}

/** The checks every screen state passes: no serious accessibility issue, no sideways scroll. */
export async function expectSound(page: Page): Promise<void> {
  // a colour change that is still running (the tabs and cards fade for 0.35 s) would be measured half way
  await page.evaluate(() => Promise.all(document.getAnimations().map((a) => a.finished.catch(() => undefined))).then(() => undefined));
  const result = await new AxeBuilder({ page }).analyze();
  const bad = result.violations.filter((v) => v.impact === 'serious' || v.impact === 'critical');
  expect(
    bad.map((v) => `${v.id} (${v.impact}): ${v.nodes.map((n) => n.target.join(' ')).join(', ')}`),
    'axe serious or critical issues',
  ).toEqual([]);
  const overflow = await page.evaluate(
    () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
  );
  expect(overflow, 'sideways scroll in px').toBeLessThanOrEqual(0);
}

/**
 * The plain-words rule: no bare engine number such as -1.8 or +0.4 in the text a person reads
 * (numbers belong in hover text, which `innerText` does not include). Only the move note and the
 * map hover may carry one number, and only in the shape "this one 50% (-5.9)": win-chance points,
 * the wording the author chose in Step 10v. The one exception is the eval bar (Step 10y): its label
 * is the score he asked for, pawns with one decimal ("+10.0") or the mate ("M3"), and nothing else.
 * Step 10bk: the engine's word for a line of an opening carries its score (the author asked for it beside the
 * word, docs/batch-7c-plan.md); only in the marked element, and only in the shape "Avoid −1.2" (10br: the
 * word starts with a capital and "Fair" is short for "fair for both"; the card's Worth row says it in a sentence).
 * Step 10av and 10br: the card's sentences carry no score; one line of it does, in one shape: "Your chance to win:
 * 52% → 2% score +0.2 → −10.0".
 */
export async function expectPlainWords(page: Page): Promise<void> {
  // the two places that carry the sentence are read apart: nowhere else may show a bare number
  const sentence = '[aria-label="This move"], [data-testid="map-hover"]';
  const bar = '[data-testid="eval-bar"]';
  const worth = '[data-testid="worth"]';
  for (const text of await page.locator(worth).allInnerTexts()) {
    expect(text, 'an opening word with its score').toMatch(/^((Avoid|Their mistake|Good for you|Fair)( [−+]?\d+\.\d|, mate)?|(Avoid|Their mistake|Good for you|Fair)\. [A-Z][a-z ,]+( \([−+]?\d+\.\d\))?\.)$/);
  }
  // an empty bar and a bar waiting for its score (Step 10ag) say so in their state, never with a number
  for (const shown of await page.locator(bar).evaluateAll((bars) => bars.map((b) => ({ state: b.getAttribute('data-state'), text: (b as HTMLElement).innerText.trim() })))) {
    const expected = shown.state === 'empty' ? /^$/ : shown.state === 'waiting' ? /^…$/ : /^([+-]\d+\.\d|-?M\d+)$/;
    expect(shown.text, `the eval bar (${shown.state ?? ''}) shows only a score such as +0.3, -10.0 or M3`).toMatch(expected);
  }
  const rest = await page.locator('main').evaluate((main, hide) => {
    const parts = [...main.querySelectorAll<HTMLElement>(hide)];
    const before = parts.map((p) => p.style.display);
    parts.forEach((p) => (p.style.display = 'none'));
    const text = (main as HTMLElement).innerText;
    parts.forEach((p, i) => (p.style.display = before[i] ?? ''));
    return text;
  }, `${sentence}, ${bar}, ${worth}`);
  expect(rest.match(/(^|[\s(])[−+-]\d+\.\d+/g), 'a bare engine number in the visible text').toBeNull();
  for (const text of await page.locator(sentence).allInnerTexts()) {
    const withoutDrop = text.replace(/this one \d+% \(-\d+\.\d\)/g, '').replace(/^(Your|White’s) chance to win: (stays \d+%|\d+% → \d+%)\s+score .*$/gm, '');
    // the situation line of the card: "equal (+0.2)", "lost (-10.0)"
    const plain = withoutDrop.replace(/[a-z]+ \([−+-]\d+\.\d\)/gi, '');
    expect(plain.match(/(^|[\s(])[−+-]\d+\.\d+/g), `a bare engine number in "${text}"`).toBeNull();
  }
}

/** Every state is also saved to target/screens-all so it can be looked at; only some are evidence. */
export async function keep(page: Page, name: string, project: string): Promise<void> {
  // a phone-width page with 60 cards is taller than WebKit can photograph (32767 px): keep the top
  const height = await page.evaluate(() => document.documentElement.scrollHeight);
  const path = `../target/screens-all/${name}-${project}.png`;
  if (height > 12000) {
    await page.screenshot({ path, clip: { x: 0, y: 0, width: page.viewportSize()?.width ?? 1280, height: 12000 }, fullPage: true });
  } else {
    await page.screenshot({ path, fullPage: true });
  }
}

/** Opens the "The game in numbers" window of a review (it was the Numbers tab before Step 10ax). */
export async function openNumbers(page: Page): Promise<void> {
  await page.getByRole('button', { name: 'More about this game' }).click();
  await page.getByRole('button', { name: /^The game in numbers/ }).click();
}

/** Plays on from the open move, resigns, saves, and opens "Played from this game" of the first game (Step 10bo). */
export async function openPlayedFrom(page: Page): Promise<void> {
  const game = page.url().split('#')[1]?.split('?')[0] ?? '/games';
  await page.getByRole('button', { name: 'Play from here', exact: true }).click();
  await page.getByRole('button', { name: 'Start game' }).click();
  await page.getByRole('button', { name: 'Resign' }).click();
  await page.locator('button:not([disabled])', { hasText: 'Resign' }).last().click();
  await page.getByRole('button', { name: 'Save the game' }).click();
  await page.evaluate((to) => (window.location.hash = `#${to}`), game);
  await page.getByRole('button', { name: 'More about this game' }).click();
  await page.getByRole('button', { name: /^Played from this game/ }).click();
}
