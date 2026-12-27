// Reads the code and writes facts.json: the commands, the tables, which screen calls what, the core's modules.
// The sheets with long lists are drawn from it, so they say what the code says.
//   node facts.mjs [folder of the repository]
// It only reads the repository. Nothing is built or started.
import { readFileSync, readdirSync, statSync, writeFileSync, existsSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
import { DatabaseSync } from 'node:sqlite';
import { dirname, join, normalize, relative } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const repo = process.argv[2] ?? join(here, '../../../..');
const read = (p) => readFileSync(join(repo, p), 'utf8');
const walk = (dir) =>
  readdirSync(join(repo, dir)).flatMap((n) => (statSync(join(repo, dir, n)).isDirectory() ? walk(`${dir}/${n}`) : [`${dir}/${n}`]));

// ---- the commands the window can call: main.rs
const main = read('crates/coach-desktop/src/main.rs');
const registered = main.match(/generate_handler!\[([\s\S]*?)\]/)[1].split(',').map((s) => s.trim()).filter(Boolean);
const commands = registered.map((name) => {
  const m = main.match(new RegExp(`((?:///.*\\n|//.*\\n)*)#\\[tauri::command\\]\\n(?:pub )?(async )?fn ${name}\\(([\\s\\S]*?)\\)(?: -> ([\\s\\S]*?))? \\{`));
  let deep = 0; // a comma inside <...> does not end an argument
  const args = [...m[3]]
    .reduce((out, c) => ((deep += (c === '<') - (c === '>')), c === ',' && !deep ? out.push('') : (out[out.length - 1] += c), out), [''])
    .map((a) => a.replace(/\s+/g, ' ').trim())
    .filter((a) => a && !/State<|AppHandle|Window/.test(a));
  const back = (m[4] ?? '()').replace(/\s+/g, ' ').replace(/coach_api::(screens::)?/g, '').replace(/^Result<([\s\S]*), ApiError>$/, '$1');
  return { name, args, back, fails: /ApiError/.test(m[4] ?? ''), waits: Boolean(m[2]) };
});
const events = [...main.matchAll(/const \w+_EVENT: &str = "([\w-]+)"/g)].map((m) => m[1]);

// ---- the client: which method calls which command
const tauri = read('ui/src/api/tauri.ts');
const methods = {};
let method = null;
for (const line of tauri.split('\n')) {
  const start = line.match(/^ {2}(?:async )?(\w+)(?:<[^>]*>)?\(/);
  if (start) method = start[1];
  for (const c of line.matchAll(/call(?:<[^']*>)?\('(\w+)'/g)) (methods[method] ??= []).push(c[1]);
}

// ---- which screen calls what: the files of a screen, never through another screen
const app = read('ui/src/app/App.tsx');
const routes = [...app.matchAll(/<Route path="([^"]+)" element=\{<(\w+) \/>\}/g)].filter(([, , c]) => c !== 'NotFound').map(([, path, c]) => ({ path, component: c }));
routes.push({ path: '/explore', component: 'Explore' });
const fileOf = (c) => `ui/src/screens/${app.match(new RegExp(`import \\{ ${c} \\} from '../screens/(\\w+)'`))[1]}.tsx`;
const screenFiles = new Set(routes.map((r) => fileOf(r.component)));
const resolve = (from, to) => {
  const base = normalize(join(dirname(from), to));
  return [base, `${base}.ts`, `${base}.tsx`].find((p) => /\.tsx?$/.test(p) && existsSync(join(repo, p)));
};
function callsOf(root) {
  const seen = new Set([root]);
  const todo = [root];
  const calls = new Set();
  while (todo.length) {
    const f = todo.pop();
    const text = read(f);
    for (const m of text.matchAll(/\bapi\s*\.\s*(\w+)/g)) (methods[m[1]] ?? []).forEach((c) => calls.add(c));
    for (const m of text.matchAll(/(?:import|export)\s+(type\s+)?[^;]*?from '(\.[^']+)'/g)) {
      const to = m[1] ? null : resolve(f, m[2]);
      // a part of another screen (such as the list of patterns on the Puzzles page) counts with what it calls itself
      if (to && to !== root && screenFiles.has(to)) {
        for (const [part] of m[0].matchAll(/\b[A-Z]\w+/g)) {
          const own = read(to).match(new RegExp(`^export function ${part}\\([\\s\\S]*?^}`, 'm'));
          for (const c of (own?.[0] ?? '').matchAll(/\bapi\s*\.\s*(\w+)/g)) (methods[c[1]] ?? []).forEach((x) => calls.add(x));
        }
      }
      if (to && !seen.has(to) && !screenFiles.has(to) && !to.includes('/api/')) {
        seen.add(to);
        todo.push(to);
      }
    }
  }
  return { files: [...seen].map((f) => f.replace('ui/src/', '')).sort(), calls: [...calls].sort() };
}
const screens = routes.map((r) => ({ ...r, file: fileOf(r.component).replace('ui/src/', ''), ...callsOf(fileOf(r.component)) }));

// ---- the tables: every migration, one after the other, into an empty database in memory
const db = new DatabaseSync(':memory:');
db.exec('PRAGMA foreign_keys = OFF');
const migrations = readdirSync(join(repo, 'crates/coach-adapters/migrations/sqlite')).sort();
migrations.forEach((f) => db.exec(read(`crates/coach-adapters/migrations/sqlite/${f}`)));
const tables = db
  .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name")
  .all()
  .map(({ name }) => ({
    name,
    columns: db.prepare(`PRAGMA table_info(${name})`).all().map((c) => ({ name: c.name, type: c.type, key: c.pk > 0, empty: !c.notnull && !c.pk })),
    links: db.prepare(`PRAGMA foreign_key_list(${name})`).all().map((l) => ({ from: l.from, to: l.table, on_delete: l.on_delete })),
  }));

// ---- the core: modules, what each says it is, who uses whom
const core = {};
for (const f of walk('crates/coach-core/src').filter((p) => p.endsWith('.rs'))) {
  const name = f.replace('crates/coach-core/src/', '').replace(/\.rs$/, '').split('/')[0];
  const text = read(f);
  const m = (core[name] ??= { lines: 0, says: '', uses: new Set() });
  m.lines += text.split('\n').length;
  if (!m.says && f.endsWith(`src/${name}.rs`)) m.says = (text.match(/^\/\/! ?(.*)/m) ?? ['', ''])[1];
  const body = text.split(/#\[cfg\(test\)\]\nmod tests/)[0];
  for (const u of body.matchAll(/(?:use |\b)crate::(?:\{([^}]*)\}|(\w+))/g)) {
    (u[1] ? u[1].split(',').map((s) => s.trim().split(/::|\s/)[0]) : [u[2]]).filter((x) => x && x !== name && /^[a-z]/.test(x)).forEach((x) => m.uses.add(x));
  }
}
const modules = Object.fromEntries(Object.entries(core).filter(([n]) => n !== 'lib').map(([n, m]) => [n, { ...m, uses: [...m.uses].filter((u) => core[u]).sort() }]));

// ---- size, tests, version
const crates = {};
for (const c of readdirSync(join(repo, 'crates'))) {
  const files = walk(`crates/${c}`).filter((p) => p.endsWith('.rs'));
  const lines = (keep) => files.filter(keep).reduce((n, f) => n + read(f).split('\n').length - 1, 0);
  crates[c] = {
    source: lines((f) => f.includes('/src/')),
    tests: lines((f) => f.includes('/tests/')),
    test_count: files.reduce((n, f) => n + (read(f).match(/^\s*#\[(tokio::)?test(\(.*\))?\]\s*$/gm) ?? []).length, 0),
  };
}
const count = (dir, keep, pattern) => walk(dir).filter(keep).reduce((n, f) => n + (read(f).match(pattern) ?? []).length, 0);
// the files a reader is sent to: a drawing that names one that does not exist stops the build
const names = (dir, keep) => readdirSync(join(repo, dir)).filter(keep).sort();
const files = {
  screens: names('ui/src/screens', (n) => /\.tsx?$/.test(n) && !/\.test\./.test(n)),
  desktop: names('crates/coach-desktop/src', (n) => n.endsWith('.rs')),
  'core/': names('crates/coach-core/tests', (n) => n.endsWith('.rs')),
  'adapters/': names('crates/coach-adapters/tests', (n) => n.endsWith('.rs')),
  'desktop/': names('crates/coach-desktop/tests', (n) => n.endsWith('.rs')),
  ui: names('ui/src/screens', (n) => /\.test\.tsx?$/.test(n)),
  e2e: names('ui/e2e', (n) => n.endsWith('.spec.ts')),
};
const folders = Object.fromEntries(['screens', 'board', 'look'].map((d) => [d, names(`ui/src/${d}`, (n) => /\.tsx?$/.test(n) && !/\.test\./.test(n)).length]));
const other_tests = {
  xtask: count('xtask', (f) => f.endsWith('.rs'), /^\s*#\[test\]\s*$/gm),
  live: ['crates', 'xtask'].reduce((n, d) => n + count(d, (f) => f.endsWith('.rs'), /^\s*#\[ignore = "live/gm), 0),
  ui: count('ui/src', (f) => /\.test\.tsx?$/.test(f), /^\s*(it|test)(\.each\([^)]*\))?\(/gm),
  e2e: count('ui/e2e', (f) => f.endsWith('.spec.ts'), /^\s*test\(/gm),
};

// ---- the play engine: the weights of the bot that ships, by level and tag (`one-pick-habits`)
const weights = {};
for (const line of read('crates/coach-core/data/human2-profile.tsv').split('\n')) {
  const [kind, level, picker, tag, value] = line.split('\t');
  if (kind === 'weight' && picker === 'one-pick-habits') (weights[level] ??= {})[tag] = Number(value);
}
// the day of the newest commit; a copy without history has the day it was read
const day = () => {
  try {
    return execFileSync('git', ['-C', repo, 'log', '-1', '--format=%cs'], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] }).trim();
  } catch {
    return new Date().toISOString().slice(0, 10);
  }
};
const facts = {
  date: day(),
  version: read('Cargo.toml').match(/^version = "([^"]+)"/m)[1],
  commands, events, methods, screens, tables, modules, crates, other_tests, files, folders, weights,
  migrations: migrations.length,
};
writeFileSync(join(here, 'facts.json'), JSON.stringify(facts, null, 1) + '\n');
console.log(`${relative(process.cwd(), join(here, 'facts.json'))}: ${commands.length} commands, ${events.length} events, ${screens.length} screens, ${tables.length} tables, ${Object.keys(modules).length} core modules`);
