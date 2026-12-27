// Small jobs: the name and logo from brand.js, the look, the knob of chapter 5 and the "draw a move" demo of chapter 10.
(function () {
  const $ = (s, el = document) => [...el.querySelectorAll(s)];

  // the name and the logo, in one place: brand.js
  const brand = window.BRAND || {};
  if (brand.name) {
    $('[data-brand="name"]').forEach((el) => (el.textContent = brand.name));
    document.title = document.title.replace('Rookshetra', brand.name);
  }
  if (brand.logo) {
    $('img[data-brand="logo"]').forEach((el) => el.setAttribute('src', brand.logo));
    $('link[rel="icon"]').forEach((el) => el.setAttribute('href', brand.logo));
  }

  // the look: kept on this computer only
  const looks = $('.looks button');
  const show = (name) => {
    document.documentElement.dataset.theme = name;
    looks.forEach((b) => b.setAttribute('aria-pressed', String(b.dataset.look === name)));
  };
  looks.forEach((b) =>
    b.addEventListener('click', () => {
      show(b.dataset.look);
      try {
        localStorage.setItem('look', b.dataset.look);
      } catch {
        // a browser that keeps nothing still changes the look
      }
    }),
  );
  show(document.documentElement.dataset.theme || 'navy');

  drawBoards();

  // the chapter being read is marked in the list; on a small screen the list starts closed
  const toc = document.querySelector('.toc');
  const small = matchMedia('(max-width: 1000px)');
  const fold = () => (toc.open = !small.matches);
  fold();
  small.addEventListener('change', fold);
  toc.addEventListener('click', (e) => e.target.closest('a') && small.matches && (toc.open = false));
  const links = new Map($('.toc a').map((a) => [a.getAttribute('href').slice(1), a]));
  const seen = new IntersectionObserver(
    (entries) =>
      entries.forEach((e) => {
        if (e.isIntersecting) {
          links.forEach((a) => a.removeAttribute('aria-current'));
          links.get(e.target.id)?.setAttribute('aria-current', 'true');
        }
      }),
    { rootMargin: '-15% 0px -75% 0px' },
  );
  $('.ch').forEach((c) => seen.observe(c));

  // points and grades: the knob of chapter 5; the limits stand in the list under it
  const points = document.getElementById('points');
  if (points) {
    const BEFORE = 62;
    const knob = points.querySelector('input');
    const rows = $('[data-from]', points);
    const move = () => {
      const lost = Number(knob.value);
      const row = rows.filter((r) => lost >= Number(r.dataset.from)).pop();
      const said = `${lost === 0 ? 'Nothing' : lost === 1 ? '1 point' : `${lost} points`} given away`;
      rows.forEach((r) => r.classList.toggle('hit', r === row));
      points.querySelector('.after').textContent = `${BEFORE - lost}%`;
      points.querySelector('.lost').textContent = said;
      knob.setAttribute('aria-valuetext', `${said}: ${row.querySelector('b').textContent}`);
    };
    knob.addEventListener('input', move);
    move();
  }

  // draw a move: how likely each first move is, from the app's own habit files (Lichess games, CC0)
  const demo = document.getElementById('draw');
  if (!demo) {
    return;
  }
  const FIRST = {
    low: { e4: 55.6, Nf3: 8.6, d4: 7, Nc3: 6, e3: 5.1, d3: 3.3, c3: 1.8, c4: 1.7, f3: 1.5, b4: 1.4, f4: 1.3, g3: 1.2, g4: 1.1, Nh3: 1, b3: 0.7, h3: 0.6, a3: 0.6, Na3: 0.5, h4: 0.5, a4: 0.4 },
    high: { e4: 45, d4: 12.9, Nf3: 10.3, Nc3: 6.4, e3: 6.3, c4: 4.5, d3: 4.2, c3: 3.3, h3: 1.2, a3: 1.2, b4: 0.9, f4: 0.9, g3: 0.8, b3: 0.6, f3: 0.4, g4: 0.3, a4: 0.3, h4: 0.2, Nh3: 0.2, Na3: 0.1 },
  };
  const FROM = { Nf3: 'g1', Nc3: 'b1', Nh3: 'g1', Na3: 'b1' };
  const START = 'rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR';
  const rows = demo.querySelector('.rows');
  const said = demo.querySelector('.said');
  const board = demo.querySelector('.bd');
  const who = demo.querySelector('select');
  const SHOWN = 8;
  let counts = {};
  let last = null;

  const table = () => Object.entries(FIRST[who.value]);
  function pick() {
    const all = table();
    let left = Math.random() * all.reduce((sum, [, p]) => sum + p, 0);
    for (const [move, p] of all) {
      left -= p;
      if (left < 0) {
        return move;
      }
    }
    return all[0][0];
  }
  function draw() {
    const all = table();
    const rest = all.slice(SHOWN);
    const top = all[0][1];
    const total = Object.values(counts).reduce((a, b) => a + b, 0);
    const row = (name, chance, count, hit) =>
      `<div class="r${hit ? ' hit' : ''}"><b>${name}</b><span><i style="--w:${((chance / top) * 100).toFixed(1)}%"></i></span><em>${Math.round(chance)}%</em><em>${total ? count : ''}</em></div>`;
    rows.innerHTML =
      '<div class="r hd4"><span></span><span></span><em>chance</em><em>drawn</em></div>' +
      all.slice(0, SHOWN).map(([m, p]) => row(m, p, counts[m] || 0, m === last)).join('') +
      row('other', rest.reduce((s, [, p]) => s + p, 0), rest.reduce((s, [m]) => s + (counts[m] || 0), 0), last !== null && rest.some(([m]) => m === last));
    const to = last && last.slice(-2);
    const from = last && (FROM[last] || to[0] + '2');
    board.dataset.arrows = last ? from + to : '';
    board.innerHTML = boardSVG({ ...board.dataset, fen: START, label: last ? `The first position, with the move ${last} drawn` : 'The first position of a game' });
    said.textContent = total === 0 ? 'Press Draw one move.' : total === 1 ? `This game starts with 1. ${last}.` : `${total} games: 1. e4 came up ${counts.e4 || 0} times. The last one starts with 1. ${last}.`;
  }
  function play(times) {
    for (let i = 0; i < times; i++) {
      last = pick();
      counts[last] = (counts[last] || 0) + 1;
    }
    draw();
  }
  function reset() {
    counts = {};
    last = null;
    draw();
  }
  demo.querySelector('[data-do="one"]').addEventListener('click', () => play(1));
  demo.querySelector('[data-do="many"]').addEventListener('click', () => play(100));
  demo.querySelector('[data-do="again"]').addEventListener('click', reset);
  who.addEventListener('change', reset);
  draw();
})();
