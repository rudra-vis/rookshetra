// Draws a chess board as SVG from a position written as FEN. No library, no chess rules: it only draws what it is told.
//
//   <div class="bd" data-fen="..." data-label="what the picture shows"
//        data-side="white"            who sits at the bottom
//        data-last="c8g4"             the two squares of the last move
//        data-arrows="f6h4 e2e4:soft" arrows, `soft` for a quieter one
//        data-dots="e5:best g4:good"  where a move can go, in the colour of a grade (`move` for a plain dot, `take` for a ring)
//        data-badges="g4:mistake"     the sign of a grade on a square
//        data-rings="g4"></div>       a ring around a piece
(function () {
  const TEXT = { brilliant: '!!', great: '!', best: '★', inaccuracy: '?!', mistake: '?', blunder: '??' };
  const PATHS = {
    excellent: 'M3 8.5 6.5 12 13 4.5',
    good: 'M8 2.8a5.2 5.2 0 1 0 .01 0M8 7.2v1.6',
    book: 'M8 4.2C6.6 3.3 4.6 3 2.5 3.2v8.6c2.1-.2 4.1.1 5.5 1M8 4.2c1.4-.9 3.4-1.2 5.5-1v8.6c-2.1-.2-4.1.1-5.5 1M8 4.2v8.6',
    miss: 'M4 4l8 8M12 4l-8 8',
  };
  const esc = (s) => String(s).replace(/&/g, '&amp;').replace(/"/g, '&quot;').replace(/</g, '&lt;');
  const words = (s) => (s || '').trim().split(/\s+/).filter(Boolean);

  /** The round sign of a grade: a coloured disc with its mark. */
  function badge(grade, x, y, r) {
    const mark = TEXT[grade]
      ? `<text x="${x}" y="${y + r * 0.42}" text-anchor="middle" font-size="${r * (TEXT[grade].length > 1 ? 1.05 : 1.25)}" font-weight="800" class="on">${TEXT[grade]}</text>`
      : `<path transform="translate(${x - r * 0.68} ${y - r * 0.68}) scale(${(r * 1.36) / 16})" d="${PATHS[grade] || ''}" class="line"/>`;
    return `<g class="badge g-${grade}"><circle cx="${x}" cy="${y}" r="${r}"/>${mark}</g>`;
  }

  /** The board as an SVG string, 400 by 400. */
  function boardSVG(o) {
    const white = o.side !== 'black';
    const at = (sq) => {
      const f = sq.charCodeAt(0) - 97;
      const r = Number(sq[1]) - 1;
      return [(white ? f : 7 - f) * 50, (white ? 7 - r : r) * 50];
    };
    let s = '';
    for (let row = 0; row < 8; row++) {
      for (let col = 0; col < 8; col++) {
        s += `<rect x="${col * 50}" y="${row * 50}" width="50" height="50" class="${(row + col) % 2 ? 'dk' : 'lt'}"/>`;
      }
    }
    const last = o.last ? [o.last.slice(0, 2), o.last.slice(2, 4)] : [];
    for (const sq of last) {
      const [x, y] = at(sq);
      s += `<rect x="${x}" y="${y}" width="50" height="50" class="last"/>`;
    }
    for (let i = 0; i < 8; i++) {
      s += `<text x="3.5" y="${i * 50 + 12}" class="co ${i % 2 ? 'on-dk' : 'on-lt'}">${white ? 8 - i : i + 1}</text>`;
      s += `<text x="${i * 50 + 46.5}" y="396" text-anchor="end" class="co ${i % 2 ? 'on-lt' : 'on-dk'}">${'abcdefgh'[white ? i : 7 - i]}</text>`;
    }
    const rows = o.fen.split(' ')[0].split('/');
    rows.forEach((row, ri) => {
      let f = 0;
      for (const c of row) {
        if (/\d/.test(c)) {
          f += Number(c);
          continue;
        }
        const [x, y] = at('abcdefgh'[f] + (8 - ri));
        s += `<use href="#pc-${c === c.toUpperCase() ? 'w' : 'b'}${c.toLowerCase()}" x="${x}" y="${y}" width="50" height="50"/>`;
        f++;
      }
    });
    for (const d of words(o.dots)) {
      const [sq, kind] = d.split(':');
      const [x, y] = at(sq);
      s += kind === 'take' ? `<circle cx="${x + 25}" cy="${y + 25}" r="21" class="take"/>` : `<circle cx="${x + 25}" cy="${y + 25}" r="9" class="dot g-${kind || 'move'}"/>`;
    }
    for (const sq of words(o.rings)) {
      const [x, y] = at(sq);
      s += `<circle cx="${x + 25}" cy="${y + 25}" r="22" class="ring"/>`;
    }
    for (const a of words(o.arrows)) {
      const [mv, kind] = a.split(':');
      const [x1, y1] = at(mv.slice(0, 2)).map((n) => n + 25);
      const [x2, y2] = at(mv.slice(2, 4)).map((n) => n + 25);
      const len = Math.hypot(x2 - x1, y2 - y1);
      const [ux, uy] = [(x2 - x1) / len, (y2 - y1) / len];
      const p = (d, w) => `${(x1 + ux * d - uy * w).toFixed(1)},${(y1 + uy * d + ux * w).toFixed(1)}`;
      s += `<polygon class="arr ${kind || ''}" points="${p(14, 4)} ${p(len - 22, 4)} ${p(len - 22, 12)} ${p(len - 2, 0)} ${p(len - 22, -12)} ${p(len - 22, -4)} ${p(14, -4)}"/>`;
    }
    for (const b of words(o.badges)) {
      const [sq, grade] = b.split(':');
      const [x, y] = at(sq);
      s += badge(grade, Math.min(x + 43, 388), Math.max(y + 7, 12), 12);
    }
    return `<svg viewBox="0 0 400 400" role="img" aria-label="${esc(o.label || 'A chess position')}">${s}</svg>`;
  }

  globalThis.boardSVG = boardSVG;
  globalThis.drawBoards = function () {
    if (!document.getElementById('pc-wk')) {
      document.body.insertAdjacentHTML('afterbegin', `<svg width="0" height="0" style="position:absolute" aria-hidden="true"><defs>${window.PIECES}</defs></svg>`);
    }
    for (const el of document.querySelectorAll('.bd[data-fen]')) {
      el.innerHTML = boardSVG(el.dataset);
    }
    for (const el of document.querySelectorAll('i.gr[data-grade]')) {
      el.innerHTML = `<svg viewBox="0 0 24 24" aria-hidden="true">${badge(el.dataset.grade, 12, 12, 11)}</svg>`;
    }
  };
})();
