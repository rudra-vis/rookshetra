// Bundle gate: the UI's main JavaScript must stay under 300 KB gzipped.
// `pnpm build` first, then `pnpm bundle`. The Stockfish WASM, when it arrives, is not counted.
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { gzipSync } from 'node:zlib';

export const LIMIT_BYTES = 300 * 1024;

export interface Asset {
  name: string;
  gzipBytes: number;
}

/** The JavaScript files of a build folder with their gzipped sizes, biggest first. */
export function scriptAssets(dir: string): Asset[] {
  const assets = join(dir, 'assets');
  return readdirSync(assets)
    .filter((name) => name.endsWith('.js'))
    .map((name) => ({ name, gzipBytes: gzipSync(readFileSync(join(assets, name))).length }))
    .sort((a, b) => b.gzipBytes - a.gzipBytes);
}

/** Problems with a build: no script at all, or the biggest one over the limit. */
export function checkBundle(assets: Asset[], limit = LIMIT_BYTES): string[] {
  const main = assets[0];
  if (!main) {
    return ['no JavaScript found in the build: run `pnpm build` first'];
  }
  if (main.gzipBytes > limit) {
    return [
      `${main.name} is ${(main.gzipBytes / 1024).toFixed(1)} KB gzipped, over the ${(limit / 1024).toFixed(0)} KB limit`,
    ];
  }
  return [];
}

if (process.argv[1] === import.meta.filename) {
  const dir = join(import.meta.dirname, '..', 'dist');
  const assets = scriptAssets(dir);
  const problems = checkBundle(assets);
  for (const a of assets) {
    console.log(`${(a.gzipBytes / 1024).toFixed(1).padStart(7)} KB gzip  ${a.name}`);
  }
  if (problems.length > 0) {
    console.error(problems.join('\n'));
    process.exit(1);
  }
  console.log(`bundle: ok (limit ${LIMIT_BYTES / 1024} KB gzipped)`);
}
