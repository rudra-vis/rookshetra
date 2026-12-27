// Proof that the e2e checks bite: each one is run against a page that is wrong on purpose, and
// must fail. A check that cannot fail would prove nothing about the real screens.
import { expect, test } from '@playwright/test';
import { expectPlainWords, expectSound, problems, watch } from './support';

test.beforeEach(({ page }) => {
  watch(page);
});

test('axe fails a page with a button that has no name', async ({ page }) => {
  await page.setContent('<html lang="en"><title>t</title><main><button></button></main></html>');
  await expect(expectSound(page)).rejects.toThrow(/button-name/);
});

test('axe fails a page with an image that has no alternative text', async ({ page }) => {
  await page.setContent(
    '<html lang="en"><title>t</title><main><img src="data:image/gif;base64,R0lGODlhAQABAAAAACH5BAEKAAEALAAAAAABAAEAAAICTAEAOw=="></main></html>',
  );
  await expect(expectSound(page)).rejects.toThrow(/image-alt/);
});

test('the scroll check fails a page that is wider than the screen', async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 740 });
  await page.setContent('<html lang="en"><title>t</title><main><h1>x</h1><div style="width:600px">wide</div></main></html>');
  await expect(expectSound(page)).rejects.toThrow(/sideways scroll/);
});

test('a console error is collected', async ({ page }) => {
  await page.setContent('<html lang="en"><title>t</title><main><h1>x</h1></main></html>');
  await page.evaluate(() => {
    console.error('boom');
  });
  await expect.poll(() => problems.get(page)).toEqual(['console error: boom']);
});

test('an uncaught page error and a failed request are collected', async ({ page }) => {
  await page.route('**/missing.js', (route) => route.abort());
  await page.setContent('<html lang="en"><title>t</title><main><h1>x</h1></main></html>');
  await page.evaluate(async () => {
    setTimeout(() => {
      throw new Error('late failure');
    }, 0);
    await fetch('http://127.0.0.1:4173/missing.js').catch(() => undefined);
  });
  await expect.poll(() => problems.get(page)?.length ?? 0).toBeGreaterThanOrEqual(2);
  const seen = (problems.get(page) ?? []).join('\n');
  expect(seen).toContain('page error: late failure');
  expect(seen).toContain('request failed: http://127.0.0.1:4173/missing.js');
});

test('an error status from a request is collected as a bad response', async ({ page }) => {
  await page.route('**/boom', (route) => route.fulfill({ status: 500, body: 'no' }));
  await page.goto('/');
  await page.evaluate(() => fetch('/boom'));
  await expect
    .poll(() => (problems.get(page) ?? []).some((p) => p.startsWith('bad response: 500')))
    .toBe(true);
});

const NOTE = '<section aria-label="This move"><p>Good. The best move keeps 56%, this one 50% (-5.9).</p></section>';

test('the plain-words check fails a bare engine number outside the move note', async ({ page }) => {
  await page.setContent(`<html lang="en"><title>t</title><main>${NOTE}<p>Better was Nf3 (-1.8)</p></main></html>`);
  await expect(expectPlainWords(page)).rejects.toThrow(/bare engine number/);
});

test('the plain-words check fails an engine number inside the move note, and passes the sentence shape', async ({ page }) => {
  await page.setContent('<html lang="en"><title>t</title><main><section aria-label="This move"><p>Good, -1.8 pawns.</p></section></main></html>');
  await expect(expectPlainWords(page)).rejects.toThrow(/bare engine number/);
  await page.setContent(`<html lang="en"><title>t</title><main>${NOTE}<p>Fine.</p></main></html>`);
  await expectPlainWords(page);
});
