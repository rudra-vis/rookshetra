// A small drawing kit: boxes, labelled lines, tables, sequence charts, and the sheet frame with zones and a title block.
// Every text is measured before it is drawn, and `check()` names whatever runs out of its box or over something else.
import { readFileSync } from 'node:fs';

const LETTERS = JSON.parse(readFileSync(new URL('./letters.json', import.meta.url), 'utf8'));
const OTHER = { '→': 1000, '←': 1000, '≥': 600, '≤': 600 };
const MONO = 0.61;
const LEAD = 1.32;
const esc = (s) => String(s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
const r1 = (n) => Math.round(n * 10) / 10;

export const width = (text, size, { bold = false, mono = false } = {}) =>
  mono ? [...text].length * size * MONO : ([...text].reduce((n, c) => n + (LETTERS[bold ? 600 : 400][c] ?? OTHER[c] ?? 700), 0) * size) / 1000;

/** `words with \`code\` and **bold**` cut into lines no wider than `max`; each line is a list of pieces. */
export function wrap(text, max, size, base = {}) {
  const lines = [];
  for (const row of String(text).split('\n')) {
    let mono = Boolean(base.mono);
    let bold = Boolean(base.bold);
    let line = [];
    let used = 0;
    for (const word of row.split(' ')) {
      const pieces = [];
      for (const part of word.split(/(`|\*\*)/)) {
        if (part === '`') mono = !mono;
        else if (part === '**') bold = !bold;
        else if (part) pieces.push({ t: part, mono, bold });
      }
      const w = pieces.reduce((n, p) => n + width(p.t, size, p), 0);
      const space = line.length && pieces.length ? width(' ', size, { mono: pieces[0].mono && line.at(-1).at(-1).mono }) : 0;
      if (line.length && used + space + w > max) {
        lines.push(line);
        line = [];
        used = 0;
      }
      if (pieces.length) {
        used += (line.length ? space : 0) + w;
        line.push(pieces);
      }
    }
    lines.push(line);
  }
  return lines.map((words) => {
    const out = [];
    words.forEach((pieces, i) =>
      pieces.forEach((p, j) => {
        const last = out.at(-1);
        const gap = i > 0 && j === 0 ? ' ' : '';
        if (last && last.mono === p.mono && last.bold === p.bold) last.t += gap + p.t;
        else if (gap && !last.mono) {
          last.t += gap; // the narrow space of the words, not the wide one of the code
          out.push({ ...p });
        } else out.push({ ...p, t: gap + p.t });
      }),
    );
    return out;
  });
}
const lineWidth = (pieces, size) => pieces.reduce((n, p) => n + width(p.t, size, p), 0);

const hit = (a, b, pad = 0) => a.x < b.x + b.w - pad && b.x < a.x + a.w - pad && a.y < b.y + b.h - pad && b.y < a.y + a.h - pad;
const crosses = ([x1, y1, x2, y2], r, pad = 0) =>
  Math.min(x1, x2) < r.x + r.w - pad && Math.max(x1, x2) > r.x + pad && Math.min(y1, y2) < r.y + r.h - pad && Math.max(y1, y2) > r.y + pad;

export class Sheet {
  constructor({ w = 1400, h = 990 } = {}) {
    Object.assign(this, { w, h, under: [], lines: [], shapes: [], over: [], rects: new Map(), solid: [], labels: [], words: [], segs: [], flags: [], problems: [], auto: 0 });
    this.area = { x: 46, y: 46, w: w - 92, h: h - 92 - 62 };
  }

  // ---- text
  /** Text from `x`,`y` (its first baseline), wrapped to `max`. Returns the height it takes. */
  text(x, y, text, { size = 13, max = Infinity, bold, mono, tone = '', anchor = 'start', into = this.over, label = false, lead = LEAD } = {}) {
    const lines = wrap(text, max, size, { bold, mono });
    const widest = Math.max(...lines.map((l) => lineWidth(l, size)));
    const left = anchor === 'middle' ? x - widest / 2 : anchor === 'end' ? x - widest : x;
    const box = { x: left, y: y - size * 0.8, w: widest, h: (lines.length - 1) * size * lead + size };
    if (max !== Infinity && widest > max + 0.6) this.problems.push(`"${text.slice(0, 50)}" is ${Math.round(widest - max)} wider than its place`);
    if (label) this.labels.push({ ...box, text });
    this.words.push({ ...box, text });
    this.inside(box, text);
    lines.forEach((line, i) => {
      const spans = line.map((p) => {
        const c = [p.mono && 'm', p.bold && 'b'].filter(Boolean).join(' ');
        const words = esc(p.t).replace(/^ | $/g, '\u00a0'); // a plain space at the edge of a piece is dropped by some programs
        return c ? `<tspan class="${c}">${words}</tspan>` : words;
      });
      into.push(`<text x="${r1(x)}" y="${r1(y + i * size * lead)}" font-size="${size}"${anchor === 'start' ? '' : ` text-anchor="${anchor}"`}${tone ? ` class="${tone}"` : ''}>${spans.join('')}</text>`);
    });
    return lines.length * size * lead;
  }

  inside(b, what) {
    const a = this.area;
    if (b.x < a.x - 4 || b.y < a.y - 6 || b.x + b.w > a.x + a.w + 4 || b.y + b.h > a.y + a.h + 6) this.problems.push(`"${String(what).slice(0, 40)}" leaves the drawing area`);
  }

  // ---- shapes
  /** A labelled frame behind other things. */
  group(x, y, w, h, label, { kind = '', size = 12.5, tone = 'soft', note } = {}) {
    this.under.push(`<rect class="g ${kind}" x="${x}" y="${y}" width="${w}" height="${h}"/>`);
    this.inside({ x, y, w, h }, label);
    if (label) this.text(x + 12, y + 19, label, { size, bold: true, tone, max: w - 20, into: this.under });
    if (note) this.text(x + 12, y + 35, note, { size: 12, tone: 'soft', max: w - 20, into: this.under });
    return { x, y, w, h };
  }

  /** A box with a title and wrapped lines; the height follows the words unless `h` is given. */
  box(id, x, y, w, { h, title, tag, body, kind = 'own', shape = 'rect', mono = false, align = 'start', size = 12.5, titleSize = 14, pad = 12, vpad = pad, min = 0 } = {}) {
    const mid = align === 'middle';
    const tx = mid ? x + w / 2 : x + pad;
    const max = w - 2 * pad;
    const parts = [];
    let used = 0;
    const add = (text, o, gap) => {
      const lines = wrap(text, max, o.size, o);
      parts.push({ text, o, at: used + gap + o.size * 0.82 });
      used += gap + lines.length * o.size * LEAD;
    };
    if (tag) add(tag, { size: 11, tone: 'tag' }, 0);
    if (title) add(title, { size: titleSize, bold: !mono, mono }, tag ? 2 : 0);
    for (const b of [body ?? []].flat()) add(b, { size, tone: 'soft' }, b === '' ? 0 : 4);
    const top = shape === 'cyl' ? 21 : vpad - 1;
    const need = used + top + vpad - 4;
    const hh = h ?? Math.max(min, need);
    if (need > hh + 1) this.problems.push(`box ${id}: the words need ${Math.round(need)}, the box has ${hh}`);
    const from = y + top + (h || min ? (hh - need) / 2 : 0);
    const r = { x, y, w, h: hh, id };
    const cls = `s ${kind}`;
    if (shape === 'cyl') {
      const e = 7;
      this.shapes.push(`<path class="${cls}" d="M${x} ${y + e}a${w / 2} ${e} 0 0 1 ${w} 0v${r1(hh - 2 * e)}a${w / 2} ${e} 0 0 1 ${-w} 0z"/><path class="${cls} nofill" d="M${x} ${y + e}a${w / 2} ${e} 0 0 0 ${w} 0"/>`);
    } else if (shape === 'file') {
      this.shapes.push(`<path class="${cls}" d="M${x} ${y}h${w - 14}l14 14v${r1(hh - 14)}h${-w}z"/><path class="${cls} nofill" d="M${x + w - 14} ${y}v14h14"/>`);
    } else if (shape === 'ask') {
      const k = 14;
      this.shapes.push(`<path class="${cls}" d="M${x + k} ${y}h${w - 2 * k}l${k} ${r1(hh / 2)}l${-k} ${r1(hh / 2)}h${-(w - 2 * k)}l${-k} ${r1(-hh / 2)}z"/>`);
    } else {
      const rx = shape === 'pill' ? Math.min(hh / 2, 18) : shape === 'oval' ? hh / 2 : 0;
      this.shapes.push(`<rect class="${cls}" x="${x}" y="${r1(y)}" width="${w}" height="${r1(hh)}"${rx ? ` rx="${r1(rx)}"` : ''}/>`);
    }
    for (const p of parts) if (p.text !== '') this.text(tx, from + p.at, p.text, { ...p.o, max, anchor: mid ? 'middle' : 'start' });
    this.keep(id, r);
    return r;
  }

  keep(id, r) {
    this.inside(r, id);
    for (const other of this.solid) if (hit(r, other, 0.5)) this.problems.push(`${id} lies over ${other.id}`);
    this.solid.push({ ...r, id });
    if (id) this.rects.set(id, r);
  }

  person(id, x, y, name, sub, max = 124) {
    this.shapes.push(`<g class="s own person"><circle cx="${x}" cy="${y + 11}" r="10"/><path class="nofill" d="M${x} ${y + 21}v24M${x - 17} ${y + 30}h34M${x} ${y + 45}l-14 20M${x} ${y + 45}l14 20"/></g>`);
    this.text(x, y + 84, name, { bold: true, size: 14, anchor: 'middle', max });
    if (sub) this.text(x, y + 101, sub, { size: 12.5, tone: 'soft', anchor: 'middle', max });
    this.keep(id, { x: x - 20, y, w: 40, h: 66, id });
  }

  dot(id, x, y, end = false) {
    this.shapes.push(end ? `<circle class="s own" cx="${x}" cy="${y}" r="9"/><circle class="fill" cx="${x}" cy="${y}" r="5"/>` : `<circle class="fill" cx="${x}" cy="${y}" r="8"/>`);
    this.keep(id, { x: x - 9, y: y - 9, w: 18, h: 18, id });
  }

  /** A numbered note, explained under the drawing; its zone is worked out from where it stands. */
  flag(n, x, y) {
    this.over.push(`<g class="flag" data-n="${n}"><circle cx="${x}" cy="${y}" r="16" fill="none" pointer-events="all"/><path d="M${x} ${y - 10}l9.5 5v10l-9.5 5l-9.5 -5v-10z"/><text x="${x}" y="${y + 4}" font-size="11.5" text-anchor="middle">${n}</text></g>`);
    this.words.push({ x: x - 9, y: y - 9, w: 18, h: 18, text: `note ${n}` });
    this.flags.push({ n, zone: this.zone(x, y) });
  }

  // ---- lines
  side(r, side, at) {
    const k = at ?? 0.5;
    if (side === 'l') return [r.x, r.y + r.h * k];
    if (side === 'r') return [r.x + r.w, r.y + r.h * k];
    if (side === 't') return [r.x + r.w * k, r.y];
    return [r.x + r.w * k, r.y + r.h];
  }

  /**
   * A line from one thing to another along the grid. `out` and `into` are the sides (l r t b), `oa` and `ob` where on them
   * (0 to 1). When neither is given and the two overlap, the line is straight. `mid` moves the bend, `via` gives the corners.
   */
  link(a, b, o = {}) {
    const A = typeof a === 'string' ? this.rects.get(a) : a;
    const B = typeof b === 'string' ? this.rects.get(b) : b;
    if (!A || !B) throw new Error(`link ${a} to ${b}: one of them is not drawn`);
    const isPoint = (r) => Array.isArray(r);
    let { out, into } = o;
    if (!out || !into) {
      const c = (r) => (isPoint(r) ? r : [r.x + r.w / 2, r.y + r.h / 2]);
      const [ax, ay] = c(A);
      const [bx, by] = c(B);
      const apartX = isPoint(A) || isPoint(B) ? Math.abs(ax - bx) : Math.max(B.x - A.x - A.w, A.x - B.x - B.w);
      const apartY = isPoint(A) || isPoint(B) ? Math.abs(ay - by) : Math.max(B.y - A.y - A.h, A.y - B.y - B.h);
      const flat = apartX >= apartY;
      out ??= flat ? (bx > ax ? 'r' : 'l') : by > ay ? 'b' : 't';
      into ??= flat ? (bx > ax ? 'l' : 'r') : by > ay ? 't' : 'b';
    }
    const flatA = 'lr'.includes(out);
    const flatB = 'lr'.includes(into);
    let p = isPoint(A) ? A : this.side(A, out, o.oa);
    let q = isPoint(B) ? B : this.side(B, into, o.ob);
    if (!isPoint(A) && !isPoint(B) && flatA === flatB && o.oa === undefined && o.ob === undefined && !o.via) {
      const [s, l] = flatA ? ['y', 'h'] : ['x', 'w'];
      const from = Math.max(A[s], B[s]);
      const to = Math.min(A[s] + A[l], B[s] + B[l]);
      if (to - from > 8) (flatA ? ((p = [p[0], (from + to) / 2]), (q = [q[0], (from + to) / 2])) : ((p = [(from + to) / 2, p[1]]), (q = [(from + to) / 2, q[1]])));
    } else if (!isPoint(A) && !isPoint(B) && flatA === flatB && !o.via) {
      if (o.oa !== undefined && o.ob === undefined) q = flatA ? [q[0], p[1]] : [p[0], q[1]];
      else if (o.ob !== undefined && o.oa === undefined) p = flatA ? [p[0], q[1]] : [q[0], p[1]];
    }
    let pts;
    if (o.via) pts = [p, ...o.via, q];
    else if (flatA && flatB) pts = Math.abs(p[1] - q[1]) < 0.6 ? [p, q] : [p, [o.mid ?? (p[0] + q[0]) / 2, p[1]], [o.mid ?? (p[0] + q[0]) / 2, q[1]], q];
    else if (!flatA && !flatB) pts = Math.abs(p[0] - q[0]) < 0.6 ? [p, q] : [p, [p[0], o.mid ?? (p[1] + q[1]) / 2], [q[0], o.mid ?? (p[1] + q[1]) / 2], q];
    else pts = flatA ? [p, [q[0], p[1]], q] : [p, [p[0], q[1]], q];
    this.path(pts, { ...o, ends: [A.id, B.id] });
    return pts;
  }

  /** A line through the given points, with its arrow head, its label and what it must not cross. */
  path(pts, { kind = '', dash = false, both = false, head = 'arrow', tail = '', label, lw = 170, seg, t = 0.5, side, dx = 0, dy = 0, ls = 12.5, tone = '', ends = [] } = {}) {
    const cls = `l ${kind}${dash ? ' dash' : ''}`;
    this.lines.push(`<path class="${cls}" d="M${pts.map((p) => p.map(r1).join(' ')).join('L')}"/>`);
    const headAt = (from, to, shape) => {
      const a = Math.atan2(to[1] - from[1], to[0] - from[0]);
      const at = (d, w) => `${r1(to[0] - d * Math.cos(a) + w * Math.sin(a))} ${r1(to[1] - d * Math.sin(a) - w * Math.cos(a))}`;
      if (shape === 'arrow') this.lines.push(`<path class="h ${kind}" d="M${at(0, 0)}L${at(9.5, 4)}L${at(9.5, -4)}z"/>`);
      if (shape === 'hollow') this.lines.push(`<path class="h open ${kind}" d="M${at(0, 0)}L${at(12, 6.5)}L${at(12, -6.5)}z"/>`);
      if (shape === 'open') this.lines.push(`<path class="l ${kind}" d="M${at(9, 5)}L${at(0, 0)}L${at(9, -5)}"/>`);
      if (shape === 'many') this.lines.push(`<path class="l ${kind}" d="M${at(0, 6)}L${at(10, 0)}L${at(0, -6)}M${at(13, 5)}L${at(13, -5)}"/>`);
      if (shape === 'one') this.lines.push(`<path class="l ${kind}" d="M${at(7, 5)}L${at(7, -5)}M${at(11, 5)}L${at(11, -5)}"/>`);
      if (shape === 'whole') this.lines.push(`<path class="h ${kind}" d="M${at(0, 0)}L${at(8, 4.5)}L${at(16, 0)}L${at(8, -4.5)}z"/>`);
    };
    if (head) headAt(pts.at(-2), pts.at(-1), head);
    if (both) headAt(pts[1], pts[0], 'arrow');
    if (tail) headAt(pts[1], pts[0], tail);
    const mine = pts.slice(1).map((p, i) => [...pts[i], ...p]);
    mine.forEach((s) => this.segs.push({ s, ends, label }));
    if (!label) return;
    const long = seg ?? mine.reduce((best, s, i) => (Math.hypot(s[2] - s[0], s[3] - s[1]) > Math.hypot(mine[best][2] - mine[best][0], mine[best][3] - mine[best][1]) + 1 ? i : best), 0);
    const [x1, y1, x2, y2] = mine[long];
    const flat = Math.abs(y1 - y2) < Math.abs(x1 - x2);
    const cx = x1 + (x2 - x1) * t + dx;
    const cy = y1 + (y2 - y1) * t + dy;
    const rows = wrap(label, lw, ls).length;
    const o = { size: ls, max: lw, label: true, tone, lead: 1.22 };
    if (flat) {
      const under = side === 'b';
      this.text(cx, under ? cy + 15 : cy - 6 - (rows - 1) * ls * 1.22, label, { ...o, anchor: 'middle' });
    } else {
      const left = side === 'l';
      this.text(cx + (left ? -8 : 8), cy + 4 - ((rows - 1) * ls * 1.22) / 2, label, { ...o, anchor: left ? 'end' : 'start' });
    }
  }

  // ---- tables
  /** `cols`: [{ w, head, mono, bold, tone, anchor }], `rows`: lists of texts. Returns the bottom edge. */
  table(x, y, cols, rows, { size = 12.5, headSize = 12, pad = 8, gap = 5, rule = true, keep = '', stripe = false } = {}) {
    const w = cols.reduce((n, c) => n + c.w, 0);
    let at = y;
    const row = (cells, o, head) => {
      const heights = cells.map((c, i) => (c === undefined || c === '' ? 0 : wrap(c, cols[i].w - 2 * pad, o.size, head ? { bold: true } : cols[i]).length * o.size * LEAD));
      const h = Math.max(...heights, o.size) + 2 * gap;
      if (stripe && !head && cells.stripe) this.under.push(`<rect class="stripe" x="${x}" y="${r1(at)}" width="${w}" height="${r1(h)}"/>`);
      let cx = x;
      cells.forEach((c, i) => {
        const col = cols[i];
        if (c !== undefined && c !== '')
          this.text(col.anchor === 'end' ? cx + col.w - pad : col.anchor === 'middle' ? cx + col.w / 2 : cx + pad, at + gap + o.size * 0.9, c, { size: o.size, max: col.w - 2 * pad, mono: !head && col.mono, bold: head || col.bold, tone: head ? 'soft' : (col.tone ?? ''), anchor: col.anchor ?? 'start' });
        cx += col.w;
      });
      at += h;
      if (rule) this.under.push(`<path class="rule${head ? ' top' : ''}" d="M${x} ${r1(at)}h${w}"/>`);
    };
    if (cols.some((c) => c.head)) row(cols.map((c) => c.head ?? ''), { size: headSize }, true);
    rows.forEach((r) => row(r, { size }, false));
    if (keep) this.keep(keep, { x, y, w, h: at - y, id: keep });
    return at;
  }

  // ---- sequence charts
  /**
   * `actors`: [{ id, x, w, title, tag, kind }]; `steps`, top to bottom: `['a','b','text']` a call, `{ back: ['b','a','text'] }`
   * an answer, `{ self: ['a','text'] }` work done alone, `{ frame: 'loop', text, steps }`, `{ over: ['a','b','text'] }` a remark,
   * `{ gap: 10 }`. Returns the lowest point.
   */
  seq(actors, steps, { y = 60, gap = 17 } = {}) {
    const at = {};
    let deep = 0;
    actors.forEach((a) => {
      const w = a.w ?? 150;
      const r = this.box(`q-${a.id}-${this.auto++}`, a.x - w / 2, y, w, { title: a.title, tag: a.tag, body: a.body, kind: a.kind ?? 'own', align: 'middle', titleSize: 13.5, size: 12, pad: 9, h: a.h });
      at[a.id] = a.x;
      deep = Math.max(deep, r.y + r.h);
    });
    const top = deep;
    let now = deep + 14;
    const run = (list, box) => {
      for (const s of list) {
        if (s.gap) now += s.gap;
        else if (s.frame) {
          const from = now + 2;
          const xs = s.span ? s.span.map((id) => at[id]) : [Math.min(...Object.values(at)), Math.max(...Object.values(at))];
          const pad = 70 - 14 * box;
          const x = xs[0] - (s.left ?? pad);
          const w = xs[1] + (s.right ?? pad) - x;
          now += 24;
          run(s.steps, box + 1);
          now += 6;
          this.under.push(`<rect class="g frame" x="${r1(x)}" y="${r1(from)}" width="${r1(w)}" height="${r1(now - from)}"/>`);
          const tw = width(s.frame, 12, { bold: true }) + 18;
          this.under.push(`<path class="g tab" d="M${r1(x)} ${r1(from)}h${r1(tw)}v12l-8 7H${r1(x)}z"/>`);
          this.text(x + 8, from + 14, s.frame, { size: 12, bold: true, into: this.under });
          if (s.text) this.text(x + tw + 8, from + 14, s.text, { size: 12.5, tone: 'soft', into: this.under, max: w - tw - 16 });
          now += 10;
        } else if (s.over) {
          const [a, b, text] = s.over;
          const x1 = Math.min(at[a], at[b]) - (s.pad ?? 60);
          const w = Math.abs(at[a] - at[b]) + 2 * (s.pad ?? 60);
          const lines = wrap(text, w - 20, 12.5).length;
          const h = lines * 12.5 * LEAD + 11;
          this.shapes.push(`<rect class="s remark" x="${r1(x1)}" y="${r1(now)}" width="${r1(w)}" height="${r1(h)}"/>`);
          this.text(x1 + 10, now + 16.5, text, { size: 12.5, max: w - 20 });
          if (s.flag) this.flag(s.flag, x1 + w - 2, now + 2);
          now += h + 11;
        } else if (s.self) {
          const [a, text] = s.self;
          const lw = s.lw ?? 200;
          const lines = wrap(text, lw, 12.5).length;
          const h = Math.max(18, lines * 12.5 * 1.22);
          const dir = s.left ? -1 : 1;
          this.lines.push(`<path class="l" d="M${at[a]} ${r1(now + 2)}h${26 * dir}v${r1(h)}h${-22 * dir}"/><path class="h" d="M${at[a] + 1 * dir} ${r1(now + 2 + h)}l${9.5 * dir} -4v8z"/>`);
          this.text(at[a] + 34 * dir, now + 13, text, { size: 12.5, max: lw, lead: 1.22, anchor: s.left ? 'end' : 'start', label: true });
          if (s.flag) this.flag(s.flag, at[a] + dir * (46 + Math.max(...wrap(text, lw, 12.5).map((l) => lineWidth(l, 12.5)))), now + 11);
          now += h + gap;
        } else {
          const back = s.back;
          const [a, b, text] = back ?? s;
          const o = s.o ?? s[3] ?? {};
          const from = at[a];
          const to = at[b];
          const lw = o.lw ?? Math.abs(to - from) - 26;
          const rows = wrap(text, lw, 12.5).length;
          now += rows * 12.5 * 1.22 + 3;
          const d = Math.sign(to - from);
          this.lines.push(`<path class="l ${o.kind ?? ''}${back || o.dash ? ' dash' : ''}" d="M${from} ${r1(now)}H${to}"/>`);
          this.lines.push(back || o.dash ? `<path class="l ${o.kind ?? ''}" d="M${to - 9 * d} ${r1(now - 5)}L${to} ${r1(now)}L${to - 9 * d} ${r1(now + 5)}"/>` : `<path class="h ${o.kind ?? ''}" d="M${to} ${r1(now)}l${-9.5 * d} -4v8z"/>`);
          this.text((from + to) / 2, now - 5 - (rows - 1) * 12.5 * 1.22, text, { size: 12.5, max: lw, lead: 1.22, anchor: 'middle', label: true });
          if (o.flag) this.flag(o.flag, to - d * 22, now - 14);
          now += gap - 5;
        }
      }
    };
    const first = this.words.length;
    run(steps, 0);
    // a lifeline stops where a text lies over it
    const said = this.words.slice(first);
    actors.forEach((a) => {
      let from = top;
      let d = '';
      const cuts = said.filter((t) => t.x - 4 < a.x && a.x < t.x + t.w + 4).sort((p, q) => p.y - q.y);
      for (const t of cuts) {
        if (t.y - 2 > from) d += `M${a.x} ${r1(from)}V${r1(t.y - 2)}`;
        from = Math.max(from, t.y + t.h + 3);
      }
      this.under.push(`<path class="life" d="${d}M${a.x} ${r1(from)}V${r1(now + 4)}"/>`);
    });
    return now;
  }

  // ---- the frame
  zone(x, y) {
    const [cols, rows] = this.grid();
    const col = Math.min(cols, Math.max(1, Math.ceil(((x - 34) / (this.w - 68)) * cols)));
    const row = Math.min(rows, Math.max(1, Math.ceil(((y - 34) / (this.h - 68)) * rows)));
    return `${'ABCDEFGHIJKLMNOP'[row - 1]}${col}`;
  }
  grid() {
    return [8, Math.round((this.h - 68) / 154)];
  }

  frame({ no, of, title, kind, drawn }) {
    const { w, h } = this;
    const [cols, rows] = this.grid();
    const out = [`<rect class="f thin" x="14" y="14" width="${w - 28}" height="${h - 28}"/><rect class="f" x="34" y="34" width="${w - 68}" height="${h - 68}"/>`];
    const mark = (x, y, t) => out.push(`<text class="zone" x="${r1(x)}" y="${r1(y)}" font-size="11" text-anchor="middle">${t}</text>`);
    for (let i = 0; i < cols; i++) {
      const step = (w - 68) / cols;
      const x = 34 + step * i;
      if (i) out.push(`<path class="f thin" d="M${r1(x)} 14V34M${r1(x)} ${h - 34}V${h - 14}"/>`);
      mark(x + step / 2, 28, i + 1);
      mark(x + step / 2, h - 20, i + 1);
    }
    for (let i = 0; i < rows; i++) {
      const step = (h - 68) / rows;
      const y = 34 + step * i;
      if (i) out.push(`<path class="f thin" d="M14 ${r1(y)}H34M${w - 34} ${r1(y)}H${w - 14}"/>`);
      mark(24, y + step / 2 + 4, 'ABCDEFGHIJKLMNOP'[i]);
      mark(w - 24, y + step / 2 + 4, 'ABCDEFGHIJKLMNOP'[i]);
    }
    const y = h - 34 - 62;
    const cell = (x, head, text, o = {}) => out.push(`<text class="tag" x="${x}" y="${y + 19}" font-size="11">${esc(head)}</text><text x="${x}" y="${y + 42}" font-size="${o.size ?? 14}" class="${o.cls ?? ''}">${text}</text>`);
    out.push(`<path class="f" d="M34 ${y}H${w - 34}M290 ${y}v62M${w - 520} ${y}v62M${w - 310} ${y}v62M${w - 150} ${y}v62"/>`);
    out.push(`<image data-brand="logo" href="logo.svg" x="48" y="${y + 13}" width="36" height="36"/><text x="96" y="${y + 37}" font-size="16" class="b" data-brand="name">Rookshetra</text>`);
    cell(306, 'Title', esc(title), { size: 19, cls: 'b' });
    cell(w - 504, 'Kind of drawing', esc(kind));
    cell(w - 294, 'Drawn from', esc(drawn));
    cell(w - 134, 'Sheet', `${no} of ${of}`, { size: 19, cls: 'b' });
    return out.join('');
  }

  svg(meta) {
    const label = `Sheet ${meta.no}: ${meta.title}. ${meta.asks}`;
    return `<svg class="dwg" viewBox="0 0 ${this.w} ${this.h}"${meta.table ? '' : ' role="img"'} aria-label="${esc(label).replace(/"/g, '&quot;')}">${this.frame(meta)}${this.under.join('')}${this.lines.join('')}${this.shapes.join('')}${this.over.join('')}</svg>`;
  }

  check() {
    const out = [...this.problems];
    for (const l of this.labels) {
      for (const b of this.solid) if (hit(l, b, 1.5)) out.push(`label "${l.text.slice(0, 40)}" touches ${b.id}`);
      for (const { s, label } of this.segs) if (label !== l.text && crosses(s, l, 1.5)) out.push(`a line crosses the label "${l.text.slice(0, 40)}"`);
    }
    this.words.forEach((a, i) => {
      for (const b of this.words.slice(i + 1)) if (hit(a, b, 1.5)) out.push(`"${a.text.slice(0, 36)}" and "${b.text.slice(0, 36)}" lie over each other`);
      const within = (r) => a.x >= r.x - 1 && a.y >= r.y - 1 && a.x + a.w <= r.x + r.w + 1 && a.y + a.h <= r.y + r.h + 1;
      if (!a.text.startsWith('note ')) for (const r of this.solid) if (hit(a, r, 1.5) && !within(r)) out.push(`"${a.text.slice(0, 40)}" crosses the edge of ${r.id}`);
    });
    for (const { s, ends } of this.segs) for (const b of this.solid) if (!ends.includes(b.id) && crosses(s, b, 1.5)) out.push(`a line from ${ends[0] ?? 'a point'} to ${ends[1] ?? 'a point'} runs through ${b.id}`);
    return [...new Set(out)];
  }
}
