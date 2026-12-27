import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join, relative, sep } from 'node:path';
import { describe, expect, it } from 'vitest';

const SRC = join(import.meta.dirname, '.');

function files(dir: string): string[] {
  return readdirSync(dir).flatMap((name) => {
    const path = join(dir, name);
    return statSync(path).isDirectory() ? files(path) : [path];
  });
}

/** The module names a source file imports from or loads dynamically. */
function imports(text: string): string[] {
  const found = [...text.matchAll(/(?:from|import)\s*\(?\s*['"]([^'"]+)['"]/g)];
  return found.flatMap((m) => (m[1] ? [m[1]] : []));
}

describe('the Tauri door', () => {
  it('is used only by files in src/api/', () => {
    const offenders = files(SRC)
      .filter((f) => /\.(ts|tsx)$/.test(f) && !f.endsWith('guard.test.ts'))
      .filter((f) => !relative(SRC, f).startsWith(`api${sep}`))
      .filter((f) => imports(readFileSync(f, 'utf8')).some((m) => m.startsWith('@tauri-apps/')))
      .map((f) => relative(SRC, f));
    expect(offenders).toEqual([]);
  });

  it('is used by src/api/tauri.ts, so the check is looking at the right thing', () => {
    const text = readFileSync(join(SRC, 'api', 'tauri.ts'), 'utf8');
    expect(imports(text).filter((m) => m.startsWith('@tauri-apps/'))).toEqual([
      '@tauri-apps/api/core',
      '@tauri-apps/api/event',
    ]);
  });

  it('would catch a file outside src/api/ that imported it', () => {
    const bad = `import { invoke } from '@tauri-apps/api/core';\nconst x = await import("@tauri-apps/plugin-fs");`;
    expect(imports(bad)).toEqual(['@tauri-apps/api/core', '@tauri-apps/plugin-fs']);
  });
});

/** Files that are one and the same module on Windows and macOS, where capitals in a name do not count. */
function clashes(paths: string[]): string[][] {
  const same = new Map<string, string[]>();
  for (const p of paths) {
    const key = p.replace(/\.tsx?$/, '').toLowerCase();
    same.set(key, [...(same.get(key) ?? []), p]);
  }
  return [...same.values()].filter((names) => names.length > 1);
}

describe('file names', () => {
  it('differ in more than capitals, or the Windows build takes one file for the other', () => {
    const names = files(SRC).filter((f) => /\.tsx?$/.test(f)).map((f) => relative(SRC, f));
    expect(names.length).toBeGreaterThan(50);
    expect(clashes(names)).toEqual([]);
  });

  it('would catch the pair that broke the first trial build', () => {
    expect(clashes(['look/Captured.tsx', 'look/captured.ts', 'look/captured.test.ts'])).toEqual([['look/Captured.tsx', 'look/captured.ts']]);
  });
});
