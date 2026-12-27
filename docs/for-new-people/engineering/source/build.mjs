// Draws every sheet and writes ../index.html. It stops with a list when words leave their box or lines run over things.
//   node facts.mjs <repository> && node build.mjs
import { readFileSync, writeFileSync } from 'node:fs';
import { Sheet } from './kit.mjs';
import { parts } from './sheets.mjs';

const facts = JSON.parse(readFileSync(new URL('./facts.json', import.meta.url), 'utf8'));
const esc = (s) => String(s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
const words = (s) => esc(s).replace(/`([^`]+)`/g, '<code>$1</code>').replace(/\*\*([^*]+)\*\*/g, '<b>$1</b>');
const all = parts.flatMap((p) => p.sheets);
const date = new Date(facts.date).toLocaleDateString('en-GB', { day: 'numeric', month: 'long', year: 'numeric', timeZone: 'UTC' });
const drawn = `v${facts.version}, ${facts.date}`;

export function drawSheet(def) {
  const s = new Sheet({ h: def.h });
  def.draw(s, facts);
  const no = all.indexOf(def) + 1;
  return { no, s, svg: s.svg({ ...def, no, of: all.length, drawn }), problems: s.check() };
}

function page() {
  let bad = 0;
  const sheets = all.map((def) => {
    const { no, s, svg, problems } = drawSheet(def);
    bad += problems.length;
    problems.forEach((p) => console.error(`sheet ${no}: ${p}`));
    const zones = new Map(s.flags.map((f) => [f.n, f.zone]));
    const notes = (def.notes ?? []).map((n, i) => {
      if (!zones.has(i + 1)) (bad++, console.error(`sheet ${no}: note ${i + 1} has no mark on the drawing`));
      return `<li><i>${i + 1} · ${zones.get(i + 1)}</i><span>${words(n)}</span></li>`;
    });
    if (zones.size !== notes.length) (bad++, console.error(`sheet ${no}: ${zones.size} marks, ${notes.length} notes`));
    return `<section class="sheet" id="s${no}">
<header><h2><span>${no}</span>${esc(def.title)}</h2><p>${words(def.asks)}</p></header>
<div class="paper" tabindex="0" role="region" aria-label="Drawing of sheet ${no}">${svg}</div>
<div class="under">${notes.length ? `<div><h3>Notes to the numbered marks, with row and column</h3><ol class="notes">${notes.join('')}</ol></div>` : '<div></div>'}<div><h3>Checked against</h3><ul class="files">${def.files.map((f) => `<li><code>${esc(f.replace(/`/g, ''))}</code></li>`).join('')}</ul></div></div>
</section>`;
  });
  const list = parts
    .map((p) => `<section><h2>${esc(p.name)}</h2><ol>${p.sheets.map((d) => `<li><a href="#s${all.indexOf(d) + 1}"${d.first ? ' class="first"' : ''}><i>${String(all.indexOf(d) + 1).padStart(2, '0')}</i><span><b>${esc(d.title)}</b><span>${words(d.asks)}</span></span></a></li>`).join('')}</ol></section>`)
    .join('\n');
  const html = readFileSync(new URL('./page.html', import.meta.url), 'utf8');
  const fill = { list, sheets: sheets.join('\n\n'), ruler: all.map((d, i) => `<a href="#s${i + 1}" title="${esc(d.title)}" aria-label="Sheet ${i + 1}: ${esc(d.title)}">${i + 1}</a>`).join(''), count: all.length, version: facts.version, date };
  writeFileSync(new URL('../index.html', import.meta.url), html.replace(/\{\{(\w+)\}\}/g, (_, k) => fill[k]));
  console.log(`${all.length} sheets, ${bad} problems`);
  process.exitCode = bad ? 1 : 0;
}
if (import.meta.url === `file://${process.argv[1]}`) page();
