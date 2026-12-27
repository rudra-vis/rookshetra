// Theme: the computer decides until the button is used. The guide and the drawings keep the choice under the same name.
(() => {
  const root = document.documentElement;
  const button = document.getElementById('theme');
  const system = matchMedia('(prefers-color-scheme: light)');
  const read = () => { try { const look = localStorage.getItem('look'); return ['light', 'dark'].includes(look) ? look : null; } catch { return null; } };
  const now = () => root.dataset.theme || (system.matches ? 'light' : 'dark');
  const label = () => { button.textContent = now() === 'dark' ? 'Light' : 'Dark'; };
  if (read()) root.dataset.theme = read();
  button.addEventListener('click', () => {
    root.dataset.theme = now() === 'dark' ? 'light' : 'dark';
    try { localStorage.setItem('look', root.dataset.theme); } catch { /* a private window: not kept */ }
    label();
  });
  system.addEventListener('change', label);
  label();
})();

(() => {
  const D = JSON.parse(document.getElementById('data').textContent);
  const $ = (id) => document.getElementById(id);
  const HABIT = 42;

  // ---- words ----
  const FACTS = [
    ['How good the move is', [['g_great', 'Great or Brilliant'], ['g_exc', 'Excellent'], ['g_good', 'Good']]],
    ['What kind of mistake it is, if it is one', [['k_missed_mate', 'Missed a mate'], ['k_hung_piece', 'Hung a piece'], ['k_ignored_threat', 'Ignored a threat'], ['k_missed_only_move', 'Missed the only good move'], ['k_missed_win', 'Missed a win'], ['k_greedy_capture', 'Greedy capture'], ['k_pawn_takes_capture', 'Captures where a pawn takes back'], ['k_pawn_takes_quiet', 'Quiet move to where a pawn takes it'], ['k_slip_better', 'Slip, better half'], ['k_slip_worse', 'Slip, worse half']]],
    ['Which piece moves', [['p_N', 'Knight move'], ['p_B', 'Bishop move'], ['p_R', 'Rook move'], ['p_Q', 'Queen move'], ['p_K', 'King move']]],
    ['What the move does', [['capture', 'Takes something'], ['takes_back', 'Takes back on the same square'], ['hits_mover', 'Takes the piece that just moved'], ['check', 'Gives check'], ['threat', 'Makes a new threat'], ['escape', 'Moves a piece out of danger'], ['same_piece', 'Moves the same piece again'], ['capture_ahead', 'Takes something when already well ahead'], ['castle', 'Castles'], ['underpromote', 'Promotes to less than a queen']]],
    ['When a mistake happens', [['weak_after_weak', 'A mistake right after a mistake'], ['weak_mid', 'A mistake in moves 11 to 20'], ['weak_end', 'A mistake from move 21 on']]],
    ['Squares and safety', [['control_unsafe', 'Lands where it can be won'], ['control_focus', 'Uses a piece already in the fight'], ['control_new_piece', 'Brings a new piece into the fight'], ['control_own_ctrl', 'Each square more that you control'], ['control_opp_ctrl', 'Each square more that they control'], ['control_space', 'Each square more in their half'], ['control_escape', 'Saves a piece in danger'], ['control_my_danger', 'Each other piece left in danger'], ['control_material', 'Each point of material won']]],
    ['What Stockfish sees coming', [['drops_3', 'Ends 3 or more points down'], ['drops_5', 'Ends 5 or more points down']]],
    ['What people usually do', [['habit', 'Habit score, each point']]],
  ];
  const label = Object.fromEntries(FACTS.flatMap((g) => g[1]));
  const FIN = { habit: 'Habit score, each point', mate_queen: 'Mate with a queen', mate_rook: 'Mate with a rook', mate_other: 'Mate with another piece', stalemate: 'Stalemate', threatens_mate: 'Threatens mate next move', misses_mate: 'Skips a mate in one', king_closer: 'King steps closer to theirs, each square', king_closer_one_heavy: 'The same, with only one queen or rook', piece_closer: 'Piece goes closer to their king (squares ÷ 7)', lets_pawn_queen: 'Lets their pawn queen', stops_pawn_queen: 'Stops their pawn from queening', lets_pawn_7th: 'Lets their pawn reach its 7th rank', stops_pawn_7th: 'Stops that', takes_far_passer: 'Takes a far passed pawn', undoes_own: 'Undoes your last move', same_piece: 'Moves the same piece again', goes_nowhere: 'Leads nowhere', check_exits_0: 'Check, king has no square left', check_exits_1: 'Check, 1 square left', check_exits_2: 'Check, 2 squares left', check_exits_3: 'Check, 3 or more squares left', quiet_exits_0: 'Quiet, king has no square left', quiet_exits_1: 'Quiet, 1 square left', quiet_exits_2: 'Quiet, 2 squares left', quiet_exits_3: 'Quiet, 3 squares left', quiet_exits_4: 'Quiet, 4 squares left', quiet_exits_5: 'Quiet, 5 or more squares left', area: 'Area their king can walk in (ln)', area_change: 'Change of that area (ln)', check_loses: 'Check that loses the piece', beside_king_covered: 'Beside their king, protected', beside_king_bare: 'Beside their king, not protected', cuts_king_off: 'Cuts their king off', still_hangs: 'Leaves a piece hanging', saves_hanging: 'Saves a hanging piece', moves_pawn: 'Pawn move', moves_knight: 'Knight move', moves_bishop: 'Bishop move', moves_rook: 'Rook move', moves_queen: 'Queen move', moves_king: 'King move', takes_pawn: 'Takes a pawn', takes_piece: 'Takes a piece' };
  const GROUPS = ['Which piece, from where, to where', 'What it wins or loses', 'Your own pieces in danger', 'Threats and checks', 'How it answers their last move', 'Where it lands and what it sees', 'Your last move, castling, promotion', 'How often people play it (the counts)'];
  const GRADE = { best: 'the best move', great: 'a great move', brilliant: 'a brilliant move', excellent: 'an excellent move', good: 'a good move', inaccuracy: 'an inaccuracy', mistake: 'a mistake', miss: 'a miss', blunder: 'a blunder' };
  const POS = {
    threat: { name: 'A threat', first: 'g8f6', text: 'Black to move. White threatens mate on f7. Best is g6. Nf6 attacks the queen and gets mated.' },
    trap: { name: 'A trap', first: 'f3e5', text: 'White to move. The pawn on e5 looks free. Taking it is a mistake.' },
    won: { name: 'A won game', first: 'c7c1', text: 'Black to move, a queen and a rook ahead. There is a mate in one.' },
  };
  const LEVEL = { easy: 'Easy', mid: 'Mid', best: 'Best' };

  // ---- the engine: the same sums as the app ----
  const scoreOf = (m, w, plain) => m.t.reduce((s, [i, v]) => s + v * w[i], 0) + (plain ? m.h : m.f) * w[HABIT];
  function chances(pos, level, { plain = false, habit = null } = {}) {
    const w = D.w[level].slice();
    if (habit !== null) w[HABIT] = habit;
    const score = pos.m.map((m) => scoreOf(m, w, plain));
    const e = score.map(Math.exp);
    const all = e.reduce((a, b) => a + b, 0);
    return { w, score, e, all, p: e.map((v) => v / all) };
  }
  window.engine = { D, chances };

  // ---- what is shown ----
  const now = { pos: D.P[0], level: 'mid', move: 0, habit: null, rolled: null, at: null, open: false };
  const at = (pos, uci) => pos.m.findIndex((m) => m.u === uci);
  const pct = (v) => { const x = 100 * v; return x >= 9.95 ? `${Math.round(x)}%` : x >= 0.095 ? `${x.toFixed(1)}%` : 'under 0.1%'; };
  const num = (v, d = 2) => (Math.abs(v) < 0.5 / 10 ** d ? 0 : v).toFixed(d).replace('-', '−');
  const plus = (v, d = 2) => (v > 0.5 / 10 ** d ? '+' : '') + num(v, d);
  const count = (v) => v.toLocaleString('en-US');
  const evalOf = (m) => (m.mt === null ? plus(m.cp / 100) : m.mt === 0 ? 'mate' : `${m.mt < 0 ? 'mated' : 'mate'} in ${Math.abs(m.mt)}`);
  const title = (g) => g[0].toUpperCase() + g.slice(1);
  const kind = (m) => (m.k ? label[`k_${m.k}`] : '');
  const pm = (v, top) => `<td class="pm"><div><i class="${v >= 0 ? 'plus' : 'minus'}" style="width:${Math.min(50, (50 * Math.abs(v)) / top).toFixed(2)}%"></i></div></td>`;
  const barCell = (v, top, bad, text) => `<td class="bar"><div><span class="of"><i class="${bad ? 'bad' : ''}" style="width:${((100 * v) / top).toFixed(2)}%"></i></span><span class="val">${text}</span></div></td>`;

  // the board, White below
  const xy = (s) => [s.charCodeAt(0) - 97, 8 - Number(s[1])];
  function drawBoard() {
    const { pos } = now;
    const m = pos.m[now.move];
    let html = [pos.last.slice(0, 2), pos.last.slice(2)].map((s) => { const [x, y] = xy(s); return `<div class="sq hl" style="left:${x * 12.5}%;top:${y * 12.5}%"></div>`; }).join('');
    pos.fen.split(' ')[0].split('/').forEach((row, y) => {
      let x = 0;
      for (const c of row) {
        if (c >= '1' && c <= '8') { x += Number(c); continue; }
        html += `<svg class="sq" style="left:${x * 12.5}%;top:${y * 12.5}%"><use href="#${c < 'a' ? 'w' : 'b'}${c.toLowerCase()}"/></svg>`;
        x += 1;
      }
    });
    const [x1, y1] = xy(m.u.slice(0, 2));
    const [x2, y2] = xy(m.u.slice(2, 4));
    const len = Math.hypot(x2 - x1, y2 - y1) - 0.12;
    const turn = (Math.atan2(y2 - y1, x2 - x1) * 180) / Math.PI;
    html += `<svg class="arrow" viewBox="0 0 8 8"><path transform="translate(${x1 + 0.5} ${y1 + 0.5}) rotate(${turn})" d="M.3-.09H${len - 0.36}V-.26L${len} 0 ${len - 0.36} .26V.09H.3Z"/></svg>`;
    $('board').innerHTML = html;
    $('board').setAttribute('aria-label', `${POS[pos.id].text} The arrow shows ${m.s}.`);
  }

  function drawStrip(c) {
    let left = 0;
    $('strip').innerHTML = c.p.map((p, i) => {
      const m = now.pos.m[i];
      const html = `<i data-move="${i}" class="${m.k ? 'bad ' : ''}${i === now.move ? 'on' : ''}" data-tip="${m.s}: ${pct(p)}" style="left:${(100 * left).toFixed(3)}%;width:max(1px, calc(${(100 * p).toFixed(3)}% - 1px))"></i>`;
      left += p;
      return html;
    }).join('') + (now.at === null ? '' : `<b style="left:${(100 * now.at).toFixed(3)}%"></b>`);
  }

  function drawMoves(c) {
    const { pos } = now;
    const order = pos.m.map((_, i) => i).sort((a, b) => c.p[b] - c.p[a]);
    const short = order.slice(0, 7);
    if (!short.includes(now.move)) short[6] = now.move;
    const top = c.p[order[0]];
    $('table-title').textContent = `What comes out here, on ${LEVEL[now.level]}`;
    $('rolled').hidden = !now.rolled;
    $('moves').tBodies[0].innerHTML = (now.open ? order : short).map((i) => {
      const m = pos.m[i];
      return `<tr data-move="${i}" aria-current="${i === now.move}"><th scope="row"><button type="button">${m.s}</button></th><td class="num">${evalOf(m)}</td><td>${title(m.g)}</td><td class="num hide-s">${num(m.f)}</td>${barCell(c.p[i], top, m.k, pct(c.p[i]))}${now.rolled ? `<td class="num">${now.rolled[i]}</td>` : ''}</tr>`;
    }).join('');
    $('all').textContent = now.open ? 'Show fewer moves' : `Show all ${pos.m.length} moves`;
    $('all').setAttribute('aria-expanded', now.open);
  }

  function drawJudge() {
    const { pos } = now;
    const m = pos.m[now.move];
    const W = $('curve').clientWidth || 600;
    $('curve').setAttribute('viewBox', `0 0 ${W} 250`);
    const X = (cp) => 45 + ((Math.max(-1000, Math.min(1000, cp)) + 1000) / 2000) * (W - 60);
    const Y = (v) => 205 - (v / 100) * 185;
    const win = (cp) => 50 + 50 * (2 / (1 + Math.exp(-0.00368208 * cp)) - 1);
    let s = [0, 50, 100].map((v) => `<line class="grid" x1="45" x2="${W - 15}" y1="${Y(v)}" y2="${Y(v)}"/><text x="32" y="${Y(v) + 4}" text-anchor="end">${v}</text>`).join('');
    s += [-1000, -500, 0, 500, 1000].map((v) => `<text x="${X(v)}" y="226" text-anchor="middle">${v ? `${v > 0 ? '+' : '−'}${Math.abs(v) / 100}` : '0'}</text>`).join('');
    s += `<text x="${X(0)}" y="246" text-anchor="middle">Stockfish’s score in pawns</text><text x="45" y="12">Win chance</text>`;
    s += `<path class="line" d="M${Array.from({ length: 81 }, (_, i) => -1000 + 25 * i).map((v) => `${X(v).toFixed(1)} ${Y(win(v)).toFixed(1)}`).join('L')}"/>`;
    const dot = (q) => [X(q.mt === null ? q.cp : q.a > 50 ? 1000 : q.a < 50 ? -1000 : 0), Y(q.a)];
    pos.m.map((q, i) => i).sort((a, b) => (a === now.move) - (b === now.move)).forEach((i) => {
      const q = pos.m[i];
      const [x, y] = dot(q);
      s += `<circle data-move="${i}" data-tip="${q.s}: ${num(q.a, 1)}" class="${q.k ? 'bad ' : ''}${i === now.move ? 'on' : ''}" cx="${x.toFixed(1)}" cy="${y.toFixed(1)}" r="${i === now.move ? 8 : 6}"/>`;
    });
    const [x, y] = dot(m);
    s += `<text class="label" x="${x > W - 120 ? x - 14 : x + 14}" y="${y > 100 ? y - 12 : y + 22}" text-anchor="${x > W - 120 ? 'end' : 'start'}">${m.s}</text>`;
    $('curve').innerHTML = s;
    const loss = m.b - m.a;
    const mates = pos.m.every((q) => q.mt !== null || q.a === 50) && m.a === 100;
    let text = `<p><b>${m.s}:</b> ${num(m.b, 1)} for the best move − ${num(m.a, 1)} for this one = a loss of <b>${num(loss, 1)}</b>. Grade: <b>${title(m.g)}</b>${m.k ? `. Kind: <b>${kind(m)}</b>` : ''}.</p>`;
    if (mates) text += `<p class="soft">Almost every move here still wins by force, so win chance cannot tell them apart. The grade counts how much slower the mate gets.</p>`;
    $('judged').innerHTML = text;
  }

  const times = (w) => { const v = Math.exp(w); return `× ${v >= 9.95 ? v.toFixed(0) : v.toFixed(2)}`; };
  function drawFacts() {
    const w = D.w[now.level];
    const strong = D.names.map((n, i) => [n, w[i]]).sort((a, b) => Math.abs(b[1]) - Math.abs(a[1])).slice(0, 8);
    const top = Math.abs(strong[0][1]);
    $('strong-title').textContent = `The eight strongest on ${LEVEL[now.level]}`;
    $('strong').tBodies[0].innerHTML = strong.map(([n, v]) => `<tr><th scope="row">${label[n]}</th><td class="num">${plus(v)}</td>${pm(v, top)}<td class="num">${times(v)}</td></tr>`).join('');
  }
  $('every').tBodies[0].innerHTML = FACTS.map(([g, list]) => `<tr class="group"><th colspan="4">${g}</th></tr>${list.map(([n, t]) => `<tr><th scope="row">${t}</th>${['easy', 'mid', 'best'].map((l) => `<td class="num">${plus(D.w[l][D.names.indexOf(n)])}</td>`).join('')}</tr>`).join('')}`).join('');

  function drawHabit() {
    const { pos } = now;
    const m = pos.m[now.move];
    const part = ['opening', 'middlegame', 'ending'][pos.id === 'won' ? 2 : 0];
    const [sq, piece] = pos.prev;
    const share = (v) => (v >= 0.0995 ? `${(100 * v).toFixed(0)}%` : `${(100 * v).toFixed(1)}%`);
    let r = m.r;
    let text = `<p><b>${m.s}:</b> in the ${part}, players rated 600 to 700 play it on <b>${share(r)}</b> of the turns where they can.</p>`;
    if (m.q[1]) {
      const next = (m.q[0] + 20 * r) / (m.q[1] + 20);
      text += `<p>Right after the other side’s ${piece} lands on ${sq}: ${count(m.q[0])} of ${count(m.q[1])} times. With the formula: (${count(m.q[0])} + 20 × ${num(r, 3)}) ÷ (${count(m.q[1])} + 20) = <b>${share(next)}</b>.</p>`;
      r = next;
    } else {
      text += `<p>Right after a ${piece} lands on ${sq} it never came up in the counts, so the plain rate stays.</p>`;
    }
    if (m.e) {
      const next = (m.e[0] + 20 * r) / (m.e[1] + 20);
      text += `<p>After exactly this move of theirs, from the same square: ${count(m.e[0])} of ${count(m.e[1])} times, which makes it <b>${share(next)}</b>.</p>`;
    }
    $('counted').innerHTML = text;
    const total = m.p.reduce((a, b) => a + b, 0);
    const best = Math.max(...pos.m.map((q) => q.p.reduce((a, b) => a + b, 0)));
    const top = Math.max(...m.p.map(Math.abs));
    const rows = [7, 0, 1, 5, 3, 4, 2, 6].map((i) => `<tr><th scope="row">${GROUPS[i]}</th><td class="num hide-s">${count(D.size[i])}</td>${pm(m.p[i], top)}<td class="num">${plus(m.p[i])}</td></tr>`);
    const line = (a, b, cls = '') => `<tr class="${cls}"><th scope="row">${a}</th><td class="hide-s"></td><td></td><td class="num">${b}</td></tr>`;
    $('habit-title').textContent = `The habit score of ${m.s}`;
    $('parts').tBodies[0].innerHTML = rows.join('') + line('Total', plus(total), 'sum') + line('Highest total this turn, taken away', `− ${best < 0 ? `(${num(best)})` : num(best)}`) + line('Habit score', num(m.h), 'sum');
  }

  function drawFinish() {
    const pos = D.P.find((p) => p.id === 'won');
    const mate = at(pos, 'c7c1');
    const other = at(pos, 'b2a1');
    const both = [['Unpredictable', true], ['Natural', false]].map(([name, plain]) => [name, chances(pos, now.level, { plain }).p[mate]]);
    $('two').tBodies[0].innerHTML = both.map(([name, p]) => `<tr><th scope="row">${name}, ${LEVEL[now.level]}</th>${barCell(p, 1, false, pct(p))}</tr>`).join('');
    const [a, b] = [pos.m[mate], pos.m[other]];
    const list = [a, b].map((m) => new Map(m.x.map(([i, v, w]) => [D.facts[i], v * w])));
    const seen = [...new Set([...list[0].keys(), ...list[1].keys()])].filter((f) => list.some((l) => Math.abs(l.get(f) || 0) >= 0.1));
    seen.sort((f, g) => Math.max(...list.map((l) => Math.abs(l.get(g) || 0))) - Math.max(...list.map((l) => Math.abs(l.get(f) || 0))));
    const rest = list.map((l) => [...l].filter(([f]) => !seen.includes(f)).reduce((s, x) => s + x[1], 0));
    const cell = (v) => `<td class="num">${v === undefined ? '' : plus(v)}</td>`;
    $('fins').tHead.innerHTML = `<tr><th>Finishing fact</th><th class="num">${a.s}, the mate</th><th class="num">${b.s}, another check</th></tr>`;
    $('fins').tBodies[0].innerHTML = `<tr><th scope="row">Habit score before</th>${cell(a.h)}${cell(b.h)}</tr>`
      + seen.map((f) => `<tr><th scope="row">${f === 'habit' ? `Habit score, counted ${Math.round(100 * D.F.habit[0])}% more` : FIN[f]}</th>${cell(list[0].get(f))}${cell(list[1].get(f))}</tr>`).join('')
      + (rest.some((v) => Math.abs(v) >= 0.005) ? `<tr><th scope="row">Smaller ones together</th>${cell(rest[0])}${cell(rest[1])}</tr>` : '')
      + `<tr class="sum"><th scope="row">Habit score after</th>${cell(a.f)}${cell(b.f)}</tr>`;
  }
  $('fin-all').tBodies[0].innerHTML = D.facts.map((f) => `<tr><th scope="row">${FIN[f]}</th>${D.F[f].map((v) => `<td class="num">${plus(v)}</td>`).join('')}</tr>`).join('');

  function drawSum(c) {
    const { pos } = now;
    const m = pos.m[now.move];
    const rows = [...m.t, [HABIT, m.f]].map(([i, v]) => [D.names[i], v, c.w[i], v * c.w[i]]).sort((a, b) => Math.abs(b[3]) - Math.abs(a[3]));
    const top = Math.max(0.01, ...rows.map((r) => Math.abs(r[3])));
    const extra = m.g === 'best' ? '<tr><th scope="row">Best move</th><td class="num soft">no weight</td><td></td><td class="num">0.00</td></tr>' : '';
    $('sum-title').textContent = `${m.s} on ${LEVEL[now.level]}`;
    $('sum').tBodies[0].innerHTML = rows.map(([n, v, w, x]) => `<tr><th scope="row">${label[n].replace(', each point', '')}</th><td class="num">${num(v, Number.isInteger(v) ? 0 : 2)} × ${num(w)}</td>${pm(x, top)}<td class="num">${plus(x)}</td></tr>`).join('') + extra
      + `<tr class="sum"><th scope="row">Score</th><td></td><td></td><td class="num">${plus(c.score[now.move])}</td></tr>`;
    $('last-sum').innerHTML = `<div><span>e<sup>${num(c.score[now.move])}</sup></span> = <b>${num(c.e[now.move])}</b></div><div>all ${pos.m.length} moves together = <b>${num(c.all)}</b></div><div><b>chance of ${m.s}</b> = <span class="frac"><span>${num(c.e[now.move])}</span><span>${num(c.all)}</span></span> = <b>${pct(c.p[now.move])}</b></div>`;
  }

  function say(text) { $('out').innerHTML = text; }
  function draw() {
    const c = chances(now.pos, now.level, { habit: now.habit });
    for (const [id, key] of [['positions', now.pos.id], ['levels', now.level]]) {
      for (const b of $(id).children) b.setAttribute('aria-pressed', b.dataset.id === key);
    }
    $('said').textContent = POS[now.pos.id].text;
    drawBoard();
    drawStrip(c);
    drawMoves(c);
    drawJudge();
    drawFacts();
    drawHabit();
    drawFinish();
    drawSum(c);
    const w = now.habit ?? D.w[now.level][HABIT];
    $('knob').value = w;
    $('knob').style.setProperty('--done', `${50 * w}%`);
    $('knob-is').textContent = num(w);
    $('back').disabled = now.habit === null;
    $('back').style.visibility = now.habit === null ? 'hidden' : 'visible';
  }
  function rest() {
    now.rolled = null;
    now.at = null;
    const m = now.pos.m[now.move];
    const p = chances(now.pos, now.level, { habit: now.habit }).p[now.move];
    say(`<b>${m.s}</b>, ${GRADE[m.g]}: ${pct(p)}.${now.habit === null ? '' : ` Habit weight changed to ${num(now.habit)}.`}`);
    draw();
  }

  // the same draw as the app: walk along the moves, Stockfish's best first
  const roll = (p, u) => { let left = u; let hit = 0; for (let i = 0; i < p.length; i += 1) { if (p[i] <= 0) continue; hit = i; if (left < p[i]) break; left -= p[i]; } return hit; };
  $('one').addEventListener('click', () => {
    const { p } = chances(now.pos, now.level, { habit: now.habit });
    now.at = Math.random();
    now.rolled = null;
    now.move = roll(p, now.at);
    const m = now.pos.m[now.move];
    say(`Rolled ${num(now.at)}. That lands on <b>${m.s}</b>, ${GRADE[m.g]}.`);
    draw();
  });
  $('many').addEventListener('click', () => {
    const { p } = chances(now.pos, now.level, { habit: now.habit });
    now.at = null;
    now.rolled = p.map(() => 0);
    for (let i = 0; i < 1000; i += 1) now.rolled[roll(p, Math.random())] += 1;
    const top = p.map((_, i) => i).sort((a, b) => now.rolled[b] - now.rolled[a]).slice(0, 3);
    say(`${top.map((i) => `<b>${now.pos.m[i].s}</b> ${now.rolled[i]} times`).join(', ')}. All counts are in the table.`);
    draw();
  });

  const choose = (i) => { now.move = i; rest(); };
  $('positions').innerHTML = D.P.map((p) => `<button type="button" data-id="${p.id}">${POS[p.id].name}</button>`).join('');
  $('levels').innerHTML = Object.entries(LEVEL).map(([k, v]) => `<button type="button" data-id="${k}">${v}</button>`).join('');
  $('positions').addEventListener('click', (e) => {
    const b = e.target.closest('button');
    if (!b) return;
    now.pos = D.P.find((p) => p.id === b.dataset.id);
    now.move = at(now.pos, POS[now.pos.id].first);
    rest();
  });
  $('levels').addEventListener('click', (e) => {
    const b = e.target.closest('button');
    if (b) { now.level = b.dataset.id; now.habit = null; rest(); }
  });
  $('moves').tBodies[0].addEventListener('click', (e) => {
    const row = e.target.closest('tr');
    if (!row) return;
    const typed = document.activeElement && document.activeElement.closest('#moves');
    choose(Number(row.dataset.move));
    if (typed) $('moves').querySelector('tr[aria-current="true"] button').focus({ preventScroll: true });
  });
  for (const id of ['strip', 'curve']) $(id).addEventListener('click', (e) => { const x = e.target.closest('[data-move]'); if (x) choose(Number(x.dataset.move)); });
  $('all').addEventListener('click', () => { now.open = !now.open; draw(); });
  $('knob').addEventListener('input', () => { now.habit = Number($('knob').value); rest(); });
  $('back').addEventListener('click', () => { now.habit = null; rest(); $('knob').focus(); });

  // the name and number of a mark under the pointer
  const tip = $('tip');
  addEventListener('pointermove', (e) => {
    const x = e.target.closest?.('[data-tip]');
    tip.hidden = !x;
    if (!x) return;
    tip.textContent = x.dataset.tip;
    tip.style.left = `${Math.min(e.clientX + 12, innerWidth - tip.offsetWidth - 8)}px`;
    tip.style.top = `${e.clientY - tip.offsetHeight - 10}px`;
  });
  let width = innerWidth;
  addEventListener('resize', () => { if (innerWidth !== width) { width = innerWidth; drawJudge(); } });
  addEventListener('scroll', () => { tip.hidden = true; }, { passive: true });

  // the six rating groups: "1 in N" of each group's habits alone, on the opponents' moves
  const BANDS = [['600 to 700', 8.55], ['900 to 1000', 8.68], ['1300 to 1400', 9.49], ['1650 to 1750', 10.28], ['2000 to 2100', 10.71], ['2350 to 2450', 10.86]];
  $('bands').tBodies[0].innerHTML = BANDS.map(([n, v], i) => `<tr><th scope="row">${i ? n : `<b>${n}, kept</b>`}</th>${barCell(1 / v, 1 / 8.55, false, `1 in ${v.toFixed(2)}`)}</tr>`).join('');

  now.move = at(now.pos, POS[now.pos.id].first);
  rest();
})();
