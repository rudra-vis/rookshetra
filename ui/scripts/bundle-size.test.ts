import { mkdirSync, mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import { LIMIT_BYTES, checkBundle, scriptAssets } from './bundle-size';

describe('checkBundle', () => {
  it('accepts a build under the limit and says nothing', () => {
    expect(checkBundle([{ name: 'index.js', gzipBytes: 90_000 }])).toEqual([]);
    expect(checkBundle([{ name: 'index.js', gzipBytes: LIMIT_BYTES }])).toEqual([]);
  });

  it('fails a build over the limit, naming the file and the sizes', () => {
    const problems = checkBundle([{ name: 'index-abc.js', gzipBytes: LIMIT_BYTES + 1 }]);
    expect(problems).toHaveLength(1);
    expect(problems[0]).toMatch(/index-abc\.js is 300\.0 KB gzipped, over the 300 KB limit/);
  });

  it('judges the biggest script, and a custom limit', () => {
    const assets = [
      { name: 'big.js', gzipBytes: 200 },
      { name: 'small.js', gzipBytes: 10 },
    ];
    expect(checkBundle(assets, 150)[0]).toMatch(/big\.js/);
    expect(checkBundle(assets, 200)).toEqual([]);
  });

  it('fails when there is no script at all', () => {
    expect(checkBundle([])[0]).toMatch(/run `pnpm build` first/);
  });
});

describe('scriptAssets', () => {
  it('lists only .js files, biggest gzip first', () => {
    const dir = mkdtempSync(join(tmpdir(), 'bundle-'));
    mkdirSync(join(dir, 'assets'));
    writeFileSync(join(dir, 'assets', 'a.js'), 'x'.repeat(10));
    writeFileSync(join(dir, 'assets', 'b.js'), Array.from({ length: 2000 }, (_, i) => String(i * 7919)).join(','));
    writeFileSync(join(dir, 'assets', 'style.css'), 'body{}');
    const assets = scriptAssets(dir);
    expect(assets.map((a) => a.name)).toEqual(['b.js', 'a.js']);
    expect(assets[0]?.gzipBytes).toBeGreaterThan(assets[1]?.gzipBytes ?? 0);
  });
});
