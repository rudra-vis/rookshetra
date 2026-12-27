// Sheets 7 to 11: the parts. The lists come from facts.json.
import { areas } from './areas.mjs';
import { wrap } from './kit.mjs';

const areaOf = Object.fromEntries(areas.flatMap((a, i) => Object.keys(a.modules).map((m) => [m, i])));

const modules = {
  title: 'Inside the core',
  kind: 'Modules',
  asks: 'Which module does what, and which part leans on which?',
  h: 1080,
  draw(s, f) {
    const gone = Object.keys(areaOf).filter((m) => !f.modules[m]);
    const missing = Object.keys(f.modules).filter((m) => areaOf[m] === undefined);
    if (gone.length || missing.length) s.problems.push(`areas.mjs: missing ${missing}, no longer there ${gone}`);
    const col = [60, 492, 924];
    const w = 418;
    const y = [58, 58, 58];
    const order = [[0, 4, 8], [1, 5, 7], [2, 3, 6]];
    order.forEach((list, c) =>
      list.forEach((i) => {
        const a = areas[i];
        const names = Object.entries(a.modules);
        const h = 48 + names.length * 18.5;
        s.box(`area-${i}`, col[c], y[c], w, { h });
        s.text(col[c] + 14, y[c] + 23, a.name, { bold: true, size: 14 });
        names.forEach(([m, says], k) => {
          s.text(col[c] + 14, y[c] + 46 + k * 18.5, m, { mono: true, size: 12 });
          s.text(col[c] + 134, y[c] + 46 + k * 18.5, says, { size: 12.5, tone: 'soft', max: w - 146 });
        });
        s.text(col[c] + w - 14, y[c] + 23, `${names.reduce((n, [m]) => n + f.modules[m].lines, 0).toLocaleString('en')} lines`, { size: 12, tone: 'soft', anchor: 'end' });
        y[c] += h + 14;
      }),
    );
    // who leans on whom: a table of counts, row uses column
    const n = areas.length;
    const uses = Array.from({ length: n }, () => Array(n).fill(0));
    for (const [m, v] of Object.entries(f.modules)) for (const u of v.uses) uses[areaOf[m]][areaOf[u]]++;
    const x0 = 198;
    const y0 = 736;
    const cw = 44;
    const ch = 25;
    s.text(60, y0 - 52, 'Who leans on whom', { bold: true, size: 14 });
    s.text(60, y0 - 34, 'How many times a module of the row uses a module of the column.', { size: 12.5, tone: 'soft', max: 560 });
    areas.forEach((a, i) => {
      s.text(x0 - 10, y0 + ch * i + 17, a.name, { size: 12.5, anchor: 'end' });
      s.text(x0 + cw * i + cw / 2, y0 - 8, String(i + 1), { size: 12, tone: 'soft', anchor: 'middle' });
      s.text(60, y0 + ch * i + 17, String(i + 1), { size: 12, tone: 'soft' });
      areas.forEach((_, j) => {
        const k = uses[i][j];
        s.under.push(`<rect class="s quiet" x="${x0 + cw * j}" y="${y0 + ch * i}" width="${cw}" height="${ch}"/>`);
        if (k) s.under.push(`<rect class="hot-fill" fill-opacity="${Math.min(0.12 + k / 40, 0.72).toFixed(2)}" x="${x0 + cw * j + 0.6}" y="${y0 + ch * i + 0.6}" width="${cw - 1.2}" height="${ch - 1.2}"/>`);
        if (k) s.text(x0 + cw * j + cw / 2, y0 + ch * i + 17, String(k), { size: 12, anchor: 'middle' });
      });
    });
    s.flag(1, x0 + cw * n + 18, y0 + 12);
    s.text(660, y0 - 52, 'Where to start', { bold: true, size: 14 });
    s.table(
      660, y0 - 40,
      [{ w: 292, head: 'To change' }, { w: 390, head: 'Open' }],
      [
        ['When a move is a mistake or a miss', '`grades.rs`, and `docs/grades.md`'],
        ['The words on a card', '`plain.rs` for the sentence, `because.rs` for the reason'],
        ['Which move a bot likes', '`human2/pick1.rs`, and `docs/levels.md`'],
        ['How often a puzzle comes back', '`review.rs`'],
        ['What an endgame drill says', '`endgame_plan.rs`, and `docs/endgames.md`'],
        ['A word the search should know', '`search.rs` for games, `moments.rs` for moves'],
        ['Where games come from', 'a new `GameSource` in `coach-adapters` (sheet 5)'],
        ['What a screen receives', '`coach-api/src/screens.rs`, then `make types`'],
      ],
    );
    s.flag(2, 1352, y0 - 28);
  },
  notes: [
    'The areas are a reading aid, not folders: every module sits in `coach-core/src`, and areas use each other in both directions. The compiler enforces only the borders between crates (sheet 4).',
    'Almost every file starts with a few lines that say what it is for. `docs/ARCHITECTURE.md` says the same about the crates, on one page.',
  ],
  files: ['crates/coach-core/src/*.rs (first line of each, and every `use crate::`)', 'docs/ARCHITECTURE.md'],
};

// From where to where a button or a link leads, read from the screens' own links.
const roads = {
  Today: ['Puzzles', 'One puzzle', 'Drill', 'Lesson', 'Play', 'Review', 'Progress', 'Games', 'Settings'],
  Games: ['Review', 'Today'],
  Play: ['Review', 'Explore', 'Puzzles'],
  Puzzles: ['One puzzle', 'Practice', 'Drill', 'Lesson', 'Play', 'Games'],
  Openings: ['Opening page', 'Drill', 'Today'],
  Progress: ['Review', 'Games', 'Puzzles', 'Practice', 'Opening page', 'Openings', 'Today'],
  Settings: ['About'],
  Review: ['Play', 'Explore', 'Games', 'Opening page'],
  'One puzzle': ['Review', 'Practice', 'Puzzles'],
  Practice: ['Puzzles'],
  'Opening page': ['Review', 'Play', 'Drill', 'Lesson', 'Games', 'Openings'],
  Drill: ['Openings', 'Puzzles'],
  Lesson: ['Opening page', 'Openings'],
  Explore: [],
  About: ['Numbers'],
  Numbers: ['About'],
};

const screens = {
  title: 'Screens, and the ways between them',
  kind: 'Screen map',
  asks: 'Which screens are there, and where does each one lead?',
  h: 1170,
  draw(s, f) {
    const at = Object.fromEntries(f.screens.map((x) => [x.path, x]));
    const said = (path) => `${at[path].calls.length} commands`;
    s.group(58, 58, 208, 606, 'The menu');
    const menu = (id, y, path, title, body) => s.box(id, 74, y, 176, { title, tag: `\`${path}\``, body, h: 66, vpad: 7, size: 12 });
    const inner = (id, x, y, path, title, w = 196) => s.box(id, x, y, w, { title, tag: `\`${path}\``, body: at[path] ? said(path) : undefined, h: 66, vpad: 7, size: 12 });
    menu('Today', 90, '/', 'Today', said('/'));
    menu('Games', 168, '/games', 'Games', said('/games'));
    menu('Play', 246, '/play', 'Play', said('/play'));
    menu('Puzzles', 324, '/puzzles', 'Puzzles', said('/puzzles/:id?'));
    menu('Openings', 402, '/openings', 'Openings', said('/openings'));
    menu('Progress', 480, '/dashboard', 'Progress', said('/dashboard'));
    menu('Settings', 584, '/settings', 'Settings', said('/settings'));
    s.box('One puzzle', 356, 324, 196, { title: 'One puzzle', tag: '`/puzzles/:id`', body: 'the same screen', h: 66, vpad: 7, size: 12 });
    inner('Practice', 640, 324, '/practice/:theme/:id?', 'Practice', 212);
    inner('Opening page', 356, 402, '/openings/:family', 'Opening page');
    inner('Drill', 356, 480, '/drill/:id', 'Drill');
    inner('Lesson', 640, 480, '/learn/:id', 'Lesson', 212);
    s.box('About', 356, 584, 196, { title: 'About', tag: '`/about`', body: 'no command', h: 66, vpad: 7, size: 12 });
    s.box('Numbers', 640, 584, 212, { title: 'How the numbers work', tag: '`/about/numbers`', body: 'a document, shown as it is', h: 66, vpad: 7, size: 12 });
    s.box('Review', 1006, 90, 150, { title: 'Review', tag: '`/games/:id`', body: [said('/games/:id'), 'One game, move by move: board, grades, reasons.'], h: 500, kind: 'key' });
    s.box('Explore', 1204, 90, 138, { title: 'Explore', tag: '`/explore`', body: [said('/explore'), 'Its own window, up to four.'], h: 118 });
    s.link('Today', 'Review', { label: 'the game to look at today' });
    s.link('Games', 'Review', { label: 'a game, or one move of it' });
    const play = s.rects.get('Play');
    s.path([[250, play.y + 20], [1006, play.y + 20]], { label: 'the game just saved', ends: ['Play', 'Review'] });
    s.path([[1006, play.y + 44], [250, play.y + 44]], { label: 'play on from this move', side: 'b', ends: ['Play', 'Review'] });
    s.link('Puzzles', 'One puzzle', { kind: 'key' });
    s.link('One puzzle', 'Practice', { label: 'more like this', lw: 60 });
    s.path([[454, 324], [454, 310], [1006, 310]], { label: undefined, ends: ['One puzzle', 'Review'] });
    s.text(866, 326, 'the game it came from', { size: 12.5, label: true });
    s.link('Openings', 'Opening page', { kind: 'key' });
    s.link('Opening page', 'Review', { oa: 0.5, both: true, label: 'a game that had it', t: 0.8 });
    s.link('Opening page', 'Drill', { label: undefined });
    s.path([[552, 448], [746, 448], [746, 480]], { ends: ['Opening page', 'Lesson'] });
    s.path([[250, 513], [300, 513], [300, 567], [1006, 567]], { label: 'a point of the chart', seg: 2, t: 0.88, ends: ['Progress', 'Review'] });
    s.link('Settings', 'About', { kind: 'key' });
    s.link('About', 'Numbers', { kind: 'key' });
    s.link('Review', 'Explore', { ob: 0.5 });
    s.flag(1, 266, 664);
    s.flag(2, 1176, 330);

    // every way there is
    const names = Object.keys(roads);
    const x0 = 172;
    const y0 = 768;
    const c = 25;
    const ch = 16.6;
    s.text(60, 706, 'Every way there is', { bold: true, size: 14 });
    s.text(60, 724, 'From the row to the column. The menu leads to its seven screens from everywhere.', { size: 12.5, tone: 'soft', max: 500 });
    names.forEach((n, i) => {
      s.text(x0 - 8, y0 + ch * i + 12, `${n}`, { size: 12, anchor: 'end' });
      s.text(60, y0 + ch * i + 12, String(i + 1), { size: 11.5, tone: 'soft' });
      s.text(x0 + c * i + c / 2, y0 - 7, String(i + 1), { size: 11.5, tone: 'soft', anchor: 'middle' });
      names.forEach((m, j) => {
        const on = roads[n].includes(m);
        s.under.push(`<rect class="s quiet" x="${x0 + c * j}" y="${(y0 + ch * i).toFixed(1)}" width="${c}" height="${ch}"/>`);
        if (on) s.under.push(`<circle class="hot-fill" cx="${x0 + c * j + c / 2}" cy="${(y0 + ch * i + ch / 2).toFixed(1)}" r="4.2"/>`);
      });
      roads[n].filter((m) => !names.includes(m)).forEach((m) => s.problems.push(`roads: no screen ${m}`));
    });

    // how one screen gets its data
    s.text(620, 706, 'How a screen gets its data', { bold: true, size: 14 });
    const step = (id, x, w, title, tag, body, kind) => s.box(id, x, 732, w, { title, tag, body, mono: true, titleSize: 13, size: 12, h: 104, kind, pad: 10 });
    step('w1', 620, 146, 'Review.tsx', 'a screen', 'Shows loading, failed or ready (`useLoad`).');
    step('w2', 804, 146, 'ApiClient', 'an interface', `${Object.keys(f.methods).length} typed methods. Screens know only this.`, 'data');
    step('w3', 988, 146, 'TauriClient', 'the real one', 'The only file that imports Tauri.');
    step('w4', 1172, 170, 'review_game', 'a command', 'Rust. Answers with JSON, or with a code and a sentence.');
    s.link('w1', 'w2');
    s.link('w2', 'w3');
    s.link('w3', 'w4');
    s.box('w5', 804, 862, 146, { title: 'FakeClient', tag: 'for tests', body: 'Answers from memory.', mono: true, titleSize: 13, size: 12, h: 88, pad: 10 });
    s.link('w2', 'w5', {});
    s.box('w6', 988, 862, 354, { title: 'types.gen.ts', tag: 'both sides agree', body: 'Written from the Rust types by `make types`. A check stops when the file is old.', mono: true, titleSize: 13, size: 12, h: 88, pad: 10, kind: 'data' });
    s.table(
      620, 962,
      [{ w: 82, head: 'Folder', mono: true }, { w: 82, head: '' }, { w: 558, head: 'What is in it, under `ui/src`' }],
      [
        ['screens', `${f.folders.screens} files`, 'One file for each screen above, and the parts they share'],
        ['board', `${f.folders.board} files`, 'The chessboard, a small one for lists, and the marks drawn on it'],
        ['look', `${f.folders.look} files`, 'Buttons, cards, icons, pieces, the banner, the light and the dark theme'],
      ],
      { gap: 3 },
    );
    s.flag(3, 1134, 722);
  },
  notes: [
    'The address stands after a `#`, so the app is one page and needs no server. While a puzzle session runs, a bar above every screen leads to its next step.',
    'What the web view remembers by itself: the last place in each reviewed game, which rows a review card shows, whether the move map is on, and how many games a list shows. Everything else is in the database or in `settings.json`.',
    'A test (`guard.test.ts`) fails when any other file imports `@tauri-apps/api`. That is why every screen can run in a normal browser with the fake client.',
  ],
  files: ['ui/src/app/App.tsx, createClient.ts', 'ui/src/screens/*.tsx (every `to=`, `navigate(` and `api.` call)', 'ui/src/api/client.ts, tauri.ts, fake.ts'],
};

/** A type as a box: its name, one line on what it is, its fields. `?` = may be missing, `[]` = a list. */
function type(s, id, x, y, w, says, fields, { kind = 'own' } = {}) {
  const pitch = 15.6;
  const lines = wrap(says, w - 20, 11.5).length;
  const head = 21 + lines * 14.5 + 9;
  const h = Math.round(head + fields.length * pitch + 5);
  s.box(id, x, y, w, { h, kind });
  s.text(x + 10, y + 18, id, { mono: true, size: 13.5 });
  s.text(x + 10, y + 33, says, { size: 11.5, tone: 'soft', max: w - 20, lead: 1.26 });
  if (fields.length) s.over.push(`<path class="rule" d="M${x} ${y + head - 6}h${w}"/>`);
  fields.forEach(([name, what], i) => {
    s.text(x + 10, y + head + 8 + i * pitch, name, { mono: true, size: 11.5 });
    if (what) s.text(x + w - 10, y + head + 8 + i * pitch, what, { mono: true, size: 11, tone: 'soft', anchor: 'end' });
  });
  return y + h;
}

const types = {
  title: 'The main types',
  kind: 'Types',
  asks: 'Which data types carry a game from its text to a puzzle and to a bot?',
  h: 1080,
  draw(s) {
    const w = 222;
    const [a, b, c, d, e] = [60, 326, 592, 858, 1122];
    const heads = [[a, 'The game'], [b, 'What the engine said'], [c, 'What it was worth'], [d, 'Training'], [e, 'Playing']];
    heads.forEach(([x, t]) => s.text(x, 74, t, { bold: true, size: 14 }));
    let y = 88;
    y = type(s, 'RawGame', a, y, w, 'As a site sends it.', [['source_id', 'String'], ['pgn', 'String'], ['played_at', 'time']]);
    y = type(s, 'StoredGame', a, y + 30, w, 'As the store keeps it. User, source and source_id name it.', [
      ['user', 'UserId'], ['source', 'SourceName'], ['source_id', 'String'], ['pgn', 'String'], ['played_at', 'time'], ['white, black', 'String'], ['my_color', 'Color?'],
      ['result', 'GameResult'], ['time_control', 'TimeControl'], ['my_rating', 'u16?'], ['opening_eco', 'String?'], ['details', 'GameDetails'], ['plies', 'Ply[]'],
    ], { kind: 'key' });
    y = type(s, 'Ply', a, y + 30, w, 'One half-move, with the position before it.', [['san, uci', 'String'], ['fen_before', 'Fen'], ['clock_ms', 'u32?']]);
    type(s, 'GameDetails', a, y + 30, w, 'What the lists and the search filter by.', [['white_elo, black_elo', 'u16?'], ['termination', 'Termination'], ['speed', 'Speed'], ['opening_family', 'String?'], ['origin', 'Origin']]);

    y = type(s, 'Limits', b, 88, w, 'What is asked: how deep, how many lines, how strong.', [['depth, multipv', 'u8'], ['strength', 'Strength'], ['nodes', 'u64?']]);
    y = type(s, 'EngineLine', b, y + 30, w, 'One line of an `Analysis`, best first. Good is good for the side to move.', [['eval', 'Eval'], ['pv', 'String[]']]);
    y = type(s, 'Eval', b, y + 30, w, 'A score.', [['Cp(i32)', '1/100 pawn'], ['Mate(i8)', 'moves to mate']]);
    type(s, 'PlyEval', b, y + 30, w, 'The position before one half-move, as stored. Good is good for White.', [
      ['ply', 'u32'], ['eval', 'Eval'], ['best_uci', 'String?'], ['pv', 'String[]'], ['second_best_uci', 'String?'], ['second', 'Eval?'], ['depth', 'u8'], ['with_history', 'bool'], ['label', 'MoveLabel?'], ['grade', 'Grade?'],
    ], { kind: 'key' });

    y = type(s, 'Grade', c, 88, w, 'Brilliant, Great, Best, Excellent, Good, Book, Inaccuracy, Mistake, Miss, Blunder.', []);
    y = type(s, 'MoveLabel', c, y + 30, w, 'Inaccuracy, Mistake, Blunder. By the size of the loss alone.', []);
    y = type(s, 'GameStats', c, y + 30, w, 'The numbers on a game’s card, for both sides.', [['*_accuracy', 'f64?'], ['*_counts', 'u32[10]'], ['*_has', 'u8'], ['rules_version', 'u32']]);
    type(s, 'MoveFacts', c, 506, w, 'What kind of move it was, and why it was weak.', [
      ['ply', 'u32'], ['piece', 'Piece'], ['kinds', 'MoveKinds'], ['phase', 'Phase'], ['clock_share', 'f64?'], ['gap', 'f64?'], ['difficulty', 'u8'], ['only_move', 'bool'], ['reason', 'MistakeReason?'], ['turning_point', 'bool'], ['themes', 'u8'],
    ]);

    y = type(s, 'Puzzle', d, 88, w, 'A position with one clear answer.', [['id', 'PuzzleId'], ['kind', 'PuzzleKind'], ['game', 'GameId'], ['ply', 'u32'], ['fen', 'Fen'], ['best_uci', 'String'], ['line', 'String[]'], ['best_eval', 'Eval']], { kind: 'key' });
    y = type(s, 'PuzzleLook', d, y + 30, w, 'The same puzzle, turned round.', [['puzzle', 'PuzzleId'], ['look', 'Look'], ['kept', 'bool'], ['fen', 'Fen'], ['best_uci', 'String'], ['line', 'String[]'], ['best_eval', 'Eval']]);
    y = type(s, 'ReviewItem', d, y + 30, w, 'When it comes back.', [['game', 'GameId'], ['ply', 'u32'], ['due', 'Date'], ['interval_days', 'u32'], ['ease', 'f64'], ['reps, misses', 'u32']]);
    type(s, 'PuzzleTry', d, y + 30, w, 'One try, kept for the history.', [['game', 'GameId'], ['ply', 'u32'], ['day', 'Date'], ['at', 'time?'], ['solved', 'bool'], ['misses', 'u32?'], ['practice', 'bool']]);

    y = type(s, 'LiveGame', e, 88, w, 'The game being played, saved after every move.', [
      ['start_fen', 'String'], ['moves', 'String[]'], ['my_color', 'Color'], ['level', 'u8'], ['mode, custom', 'helpers'], ['hints, undos', 'u32'], ['clock', 'Clock?'], ['clocks', 'u64[]'], ['resigned', 'bool'], ['flag', 'Color?'],
      ['book', 'BookLine?'], ['drill', 'DrillGoal?'], ['drill_log', 'DrillMark[]'], ['from', 'FromPosition?'], ['bot', 'GameBot'], ['marks', 'Mark[]'], ['pace', 'bool'],
    ], { kind: 'key' });
    y = type(s, 'Clock', e, y + 30, w, 'Both sides’ time.', [['base_secs', 'u32'], ['increment_secs', 'u32'], ['white_ms, black_ms', 'u64']]);
    y = type(s, 'Profile2', e, y + 30, w, 'A bot, as made from 100 games.', [['built', 'String'], ['games', 'u32'], ['*_version', 'u32'], ['depth, nodes', 'u8, u64'], ['clock', '(u32, u32)?'], ['all', 'AllGames'], ['levels', 'Level[3]'], ['band', 'String?']]);
    type(s, 'Level', e, y + 30, w, 'Easy, Mid or Best: counts of what people did, and the weights learned from them.', [['habits', 'TierProfile'], ['options', 'Opt to Tally'], ['pieces, grades', 'to Weight'], ['calib', 'Calib'], ['weights', 'Weights?']]);

    s.link('RawGame', 'StoredGame', { label: '`pgn::parse`' });
    s.link('StoredGame', 'Ply', { tail: 'whole', head: '', label: 'one for each half-move' });
    const [game, ply, details, ev, facts, pz, item, tried] = ['StoredGame', 'Ply', 'GameDetails', 'PlyEval', 'MoveFacts', 'Puzzle', 'ReviewItem', 'PuzzleTry'].map((n) => s.rects.get(n));
    s.path([[a, game.y + 60], [48, game.y + 60], [48, details.y + 40], [a, details.y + 40]], { tail: 'whole', head: '', ends: ['StoredGame', 'GameDetails', 'Ply'] });
    s.path([[a + w, ply.y + 60], [b, ply.y + 60]], { head: '', ends: ['Ply', 'PlyEval'] });
    s.flag(1, a + w + 22, ply.y + 44);
    s.link('EngineLine', 'Eval', { head: 'open' });
    s.link('PlyEval', 'Eval', { head: 'open' });
    s.path([[b + w, facts.y + 80], [c, facts.y + 80]], { ends: ['PlyEval', 'MoveFacts'] });
    s.flag(2, b + w + 22, facts.y + 64);
    s.path([[b + w, ev.y + 16], [836, ev.y + 16], [836, pz.y + 90], [d, pz.y + 90]], { kind: 'key', label: 'cut from a weak move', seg: 0, t: 0.5, ends: ['PlyEval', 'Puzzle'] });
    s.link('Puzzle', 'PuzzleLook', { tail: 'whole', head: '', label: 'up to 3' });
    s.path([[d + w, pz.y + 60], [1100, pz.y + 60], [1100, tried.y + 60], [d + w, tried.y + 60]], { head: '', ends: ['Puzzle', 'PuzzleTry', 'PuzzleLook', 'ReviewItem'] });
    s.path([[1100, item.y + 60], [d + w, item.y + 60]], { head: '', ends: ['ReviewItem', 'Puzzle'] });
    s.flag(3, 1100, item.y + 90);
    s.link('LiveGame', 'Clock', { tail: 'whole', head: '', label: '0 or 1' });
    s.flag(4, 1110, 104);
    s.link('Profile2', 'Level', { tail: 'whole', head: '', label: '3' });
    s.text(b, 786, 'Small types', { bold: true, size: 14 });
    s.table(
      b, 794,
      [{ w: 108, mono: true }, { w: 380, tone: 'soft' }],
      [
        ['Origin', 'Own, Study, Engine: whose game it is'],
        ['SourceName', 'Lichess, ChessCom, File, Engine'],
        ['Speed', 'Bullet, Blitz, Rapid, Classical, Daily, Unlimited, Unknown'],
        ['PuzzleKind', 'Mistake, MissedWin, Punish'],
        ['Look', 'AsPlayed, ColourSwap, Mirror'],
        ['Strength', 'Full, or Elo from 1320 to 3190'],
        ['GameBot', 'Shipped, or Own with its speed; Before for old games'],
      ],
      { size: 12, gap: 3.5 },
    );
    s.text(a, 812, 'How to read it', { bold: true, size: 14 });
    s.text(a, 832, '`?` may be missing. `[]` a list. `*_` once for White and once for Black. A diamond: the part belongs to the whole and goes with it.', { size: 12.5, tone: 'soft', max: w });
  },
  notes: [
    'A game with n half-moves has n + 1 rows of `PlyEval`: row p is the position before half-move p, and the last row is the final position.',
    'Facts are worked out from the stored rows, never by asking the engine again. When the rules change, `facts_version` tells which games to work out anew.',
    'A review and a try name the game and the half-move, not the puzzle. So a puzzle can be made again without losing its schedule or its history.',
    'After the game it becomes a `StoredGame` with the source `Engine` and goes the same way as all others. Before that it is one row of text in the database.',
  ],
  files: ['crates/coach-core/src/model.rs, details.rs, cards.rs, movefacts.rs, play.rs, clock.rs', 'crates/coach-core/src/human2/profile.rs'],
};

const ROW = {
  games: ['One row a game, of any origin.', 'key'],
  plies: ['One row a half-move.'],
  ply_evals: ['One row a position: what the engine said.'],
  move_facts: ['One row a move: its kind, why it was weak.'],
  game_stats: ['The numbers on a game’s card.'],
  engine_games: ['What only a game against a bot has.'],
  endgame_attempts: ['One row a finished endgame drill.'],
  reviewed_games: ['Opened, and on which day first.'],
  starred_games: ['The player’s star.'],
  puzzles: ['One for each position at most.', 'key'],
  puzzle_looks: ['As played, colours swapped, mirrored.'],
  day_puzzles: ['The five new ones of a day.'],
  reviews: ['When something comes back.', 'key'],
  puzzle_answers: ['Each answer that counted. Only grows.'],
  puzzle_tries: ['Each try, counted or not.'],
  outside_answers: ['Answers to Lichess practice puzzles.'],
  outside_level: ['The band reached in a pattern.'],
  sync_state: ['How far a site was read.'],
  deleted_games: ['Not to be fetched again.'],
  live_game: ['The game being played, as one text.', 'key'],
  human2_profiles: ['A bot for each speed, as one text.'],
  human_profiles: ['The earlier bot’s numbers.'],
  human_searches: ['Every legal move of a position, scored.'],
  move_maps: ['The move map of a position.'],
  openings: ['Created, not used.'],
};
const SHORT = { INTEGER: 'int', TEXT: 'text', REAL: 'real', BLOB: 'blob' };

const database = {
  title: 'The database',
  kind: 'Tables',
  asks: 'Which tables are there, what is one row, and what goes when a game is deleted?',
  h: 1100,
  draw(s, f) {
    const left = Object.fromEntries(f.tables.map((x) => [x.name, x]));
    const w = 188;
    const xs = [60, 282, 504, 726, 934, 1156];
    const pitch = 14.4;
    const put = (name, x, y) => {
      const tb = left[name];
      if (!tb) return y;
      delete left[name];
      const [says, kind = 'own'] = ROW[name] ?? ['?'];
      const lines = wrap(says, w - 18, 11).length;
      const head = 20 + lines * 13.6 + 7;
      const h = Math.round(head + tb.columns.length * pitch + 4);
      s.box(name, x, y, w, { h, kind });
      s.text(x + 9, y + 17, name, { mono: true, size: 13 });
      s.text(x + 9, y + 31, says, { size: 11, tone: 'soft', max: w - 18, lead: 1.24 });
      s.over.push(`<path class="rule" d="M${x} ${y + head - 5}h${w}"/>`);
      tb.columns.forEach((c, i) => {
        const cy = y + head + 7 + i * pitch;
        s.text(x + 9, cy, c.name, { mono: true, size: 11, bold: c.key });
        s.text(x + w - 9, cy, `${SHORT[c.type] ?? c.type}${c.empty ? '?' : ''}`, { mono: true, size: 10.5, tone: 'soft', anchor: 'end' });
      });
      return y + h;
    };
    const stack = (col, y, gap, names) => names.reduce((at, n) => put(n, xs[col], at) + gap, y);
    stack(0, 92, 24, ['games', 'sync_state', 'deleted_games', 'openings']);
    stack(1, 92, 24, ['plies', 'ply_evals', 'move_facts']);
    stack(2, 92, 24, ['game_stats', 'engine_games', 'endgame_attempts', 'reviewed_games', 'starred_games']);
    stack(3, 92, 24, ['puzzles', 'puzzle_looks', 'day_puzzles']);
    stack(4, 92, 24, ['reviews', 'puzzle_answers', 'puzzle_tries', 'outside_answers', 'outside_level']);
    stack(5, 92, 24, ['live_game', 'human2_profiles', 'human_profiles', 'human_searches', 'move_maps']);
    if (Object.keys(left).length) s.problems.push(`tables without a place: ${Object.keys(left)}`);

    // the links the database itself keeps: drawn from the facts, one trunk for `games`
    const from = f.tables.flatMap((x) => x.links.map((l) => ({ child: x.name, ...l })));
    const r = (n) => s.rects.get(n);
    const g = r('games');
    const trunk = 70;
    const gaps = { 1: 265, 2: 487, 3: 709 };
    const colOf = (n) => xs.indexOf(r(n).x);
    const reach = { 1: 0, 2: 0, 3: 0 };
    for (const l of from.filter((x) => x.to === 'games' && x.from === 'game_id')) {
      const c = colOf(l.child);
      const y = r(l.child).y + 13;
      reach[c] = Math.max(reach[c], y);
      const key = f.tables.find((x) => x.name === l.child).columns.filter((k) => k.key && k.name !== 'user_id');
      const single = key.length === 1 && key[0].name === 'game_id'; // the game is the whole key: one row at most
      s.path([[gaps[c], y], [xs[c], y]], { head: single ? 'one' : 'many', ends: ['games', l.child] });
    }
    s.path([[g.x + 94, g.y], [g.x + 94, trunk], [gaps[3], trunk], [gaps[3], reach[3]]], { head: '', ends: ['games'] });
    for (const c of [1, 2]) s.path([[gaps[c], trunk], [gaps[c], reach[c]]], { head: '', ends: ['games'] });
    s.link('puzzles', 'puzzle_looks', { head: 'many', oa: 0.3, ob: 0.3 });
    const dp = r('day_puzzles');
    const pz = r('puzzles');
    s.path([[pz.x + w, pz.y + 60], [924, pz.y + 60], [924, dp.y + 30], [dp.x + w, dp.y + 30]], { head: 'many', ends: ['puzzles', 'day_puzzles', 'puzzle_looks'] });
    s.flag(1, g.x + 94, trunk);
    s.flag(2, xs[4] + w, r('reviews').y);
    s.flag(3, xs[2] + w + 6, r('engine_games').y + 200);
    s.flag(4, xs[5] + w, r('live_game').y);
    s.flag(5, xs[5] + w, r('human_searches').y);
    s.text(xs[3], 668, 'How to read it', { bold: true, size: 14 });
    s.text(xs[3], 690, '**Bold**: together they name one row.\n`?`: may be empty.\nThree toes: many rows for one. Two bars: one row at most.\nTimes are seconds since 1970, in UTC. Days are texts such as 2026-01-31.\nOn a player’s computer `user_id` is always `local`.', { size: 12.5, tone: 'soft', max: w });
  },
  notes: [
    'The lines are links the database keeps by itself: when a game is deleted, every row they lead to goes with it. A game that came from a site also leaves a row in `deleted_games`, so it is not fetched again.',
    '`reviews`, `puzzle_answers` and `puzzle_tries` name their item by text, for example `412:37` for half-move 37 of game 412. The database does not watch these links, so `delete_game` removes the reviews and the tries itself. The log of answers stays.',
    '`from_game` is the game a bot game was started from. It is emptied, not deleted, when that game goes.',
    'Texts that are read whole. When one cannot be read any more, the app goes on without it (sheet 22).',
    'Results kept only to save time. Both tables can be emptied; the engine fills them again.',
  ],
  files: ['crates/coach-adapters/migrations/sqlite/*.sql, run one after the other into an empty database', 'crates/coach-adapters/src/sqlite.rs (`delete_game`), rows.rs'],
};

const DOORS = [
  ['Games', '', ['list_game_cards', 'list_study_cards', 'list_games', 'search_games', 'search_facets', 'search_moments', 'moment_facets', 'set_star', 'delete_game', 'save_pgn', 'import_pgn_file', 'start_import', 'open_game_link']],
  ['Review and Explore', '', ['review_game', 'mark_reviewed', 'can_take', 'legal_moves', 'move_map', 'cancel_move_map', 'square_control', 'explore_steps', 'open_explore', 'start_analysis']],
  ['The analysis queue', '', ['queue_status', 'queue_pause', 'queue_resume', 'queue_retry', 'analyse_more']],
  ['Today and Progress', '', ['today_page', 'progress_page', 'dashboard', 'weakness_profile']],
  ['The app itself', '', ['get_settings', 'save_settings', 'get_app_info', 'open_site_link', 'check_update', 'install_update', 'tablebase_status', 'tablebase_download', 'tablebase_cancel', 'tablebase_remove', 'toggle_full_screen']],
  ['Play', '', ['play_state', 'play_suggestion', 'play_new', 'play_move', 'play_engine_move', 'play_undo', 'play_resign', 'play_pause', 'play_resume', 'play_save', 'play_discard', 'play_set_assist', 'play_set_pace', 'play_card', 'play_hint', 'play_threats', 'human_status', 'human_remake', 'book_lines', 'book_openings', 'drills_list', 'drill_start', 'drill_back']],
  ['Puzzles and practice', '', ['list_puzzles', 'get_puzzle', 'puzzle_hint', 'puzzle_solution', 'answer_puzzle', 'more_like_this', 'practice_hub', 'practice_next', 'get_practice_puzzle', 'practice_hint', 'practice_solution', 'answer_practice']],
  ['Openings', '', ['opening_families', 'opening_find', 'opening_page', 'opening_tree', 'openings_report', 'drill_lines', 'drill_line', 'answer_drill', 'lessons', 'lesson', 'finish_lesson']],
].map(([name, , list]) => ({ name, list }));
const NAMES = { '/': 'Today', '/games': 'Games', '/games/:id': 'Review', '/play': 'Play', '/puzzles/:id?': 'Puzzles', '/practice/:theme/:id?': 'Practice', '/openings': 'Openings', '/openings/:family': 'Opening page', '/drill/:id': 'Drill', '/learn/:id': 'Lesson', '/dashboard': 'Progress', '/settings': 'Settings', '/about': 'About', '/about/numbers': 'Numbers', '/explore': 'Explore' };

const doors = {
  title: 'Everything a window may ask',
  kind: 'Interface',
  asks: 'Which commands and events connect the screens with the program?',
  h: 1120,
  draw(s, f) {
    const by = Object.fromEntries(f.commands.map((c) => [c.name, c]));
    const pitch = 15.1;
    const col = [60, 716];
    const cw = [136, 240, 130, 122];
    const left = new Set(f.commands.map((c) => c.name));
    const place = (x, y, list) => {
      let at = y;
      ['Command', 'Takes', 'Gives back', 'Asked by'].forEach((h, i) => s.text(x + cw.slice(0, i).reduce((a, n) => a + n, 0), at, h, { size: 11.5, bold: true, tone: 'soft' }));
      at += 6;
      for (const { name, list: names } of list) {
        at += 20;
        s.under.push(`<path class="rule top" d="M${x} ${at + 5}h${cw.reduce((a, n) => a + n, 0)}"/>`);
        s.text(x, at, name, { size: 13, bold: true });
        at += 6;
        for (const n of names) {
          const c = by[n];
          if (!c) {
            s.problems.push(`no command ${n}`);
            continue;
          }
          left.delete(n);
          at += pitch;
          const args = c.args.filter((a) => !a.includes('AppState')).map((a) => a.split(':')[0]).join(', ');
          const back = c.back === '()' ? '' : c.back.replace(/^Vec<(.*)>$/, '$1[]').replace(/^Option<(.*)>$/, '$1?');
          const used = f.screens.filter((q) => q.calls.includes(n)).map((q) => NAMES[q.path]);
          const who = n === 'open_site_link' ? 'every screen' : n === 'toggle_full_screen' ? 'the F11 key' : !used.length ? 'nobody' : used.length > 2 ? `${used.length} screens` : used.join(', ');
          s.text(x, at, n, { mono: true, size: 11 });
          if (args) s.text(x + cw[0], at, args, { mono: true, size: 10.5, tone: 'soft', max: cw[1] - 6 });
          if (back) s.text(x + cw[0] + cw[1], at, back, { mono: true, size: 10.5, max: cw[2] - 6 });
          s.text(x + cw[0] + cw[1] + cw[2], at, who, { size: 11.5, tone: who === 'nobody' ? 'hot' : 'soft', max: cw[3] });
        }
      }
      return at;
    };
    const a = place(col[0], 70, DOORS.slice(0, 5));
    const b = place(col[1], 70, DOORS.slice(5));
    if (left.size) s.problems.push(`commands without an area: ${[...left]}`);
    const idle = f.commands.filter((c) => !['open_site_link', 'toggle_full_screen'].includes(c.name) && !f.screens.some((q) => q.calls.includes(c.name)));
    if (idle.length !== 4) s.problems.push(`note 3 says four commands nobody asks for, there are ${idle.length}: ${idle.map((c) => c.name)}`);
    const y = Math.max(a, b) + 34;
    s.group(58, y, 1284, 122, '');
    s.text(74, y + 24, 'Three events, sent without being asked', { size: 14, bold: true });
    s.table(
      66, y + 32,
      [{ w: 148, mono: true }, { w: 470, tone: 'soft' }],
      [
        ['import-progress', 'Fetching, Fetched, Saving, Finished or Failed, with the site and the counts'],
        ['analysis-progress', 'The one game the player asked for: how far, then done or failed'],
        ['queue-progress', 'The background queue: state, games left, time left, at most twice a second'],
      ],
      { size: 12, gap: 5 },
    );
    s.text(716, y + 24, 'An answer that failed', { size: 14, bold: true });
    s.text(716, y + 48, '`{ code: "no_contact_email", message: "…" }`', { size: 12.5 });
    s.text(716, y + 70, 'The code is for the program and stays the same. The message is a whole sentence for the person, and the screens show it as it is, with a Try again button where that helps.', { size: 12.5, tone: 'soft', max: 600 });
    s.flag(1, 1342, y);
    s.flag(2, 58, y);
    s.flag(3, 646, 140);
  },
  notes: [
    'The windows have one permission, `core:default`: call these commands and hear these events. A command that is not in this list cannot be called.',
    'Events go to every window. A screen that opens in the middle of the work asks once for the state (`queue_status`) and then listens.',
    'Four commands work and are tested, but no screen asks for them.',
  ],
  files: ['crates/coach-desktop/src/main.rs, commands.rs, state.rs', 'crates/coach-api/src/lib.rs, screens.rs', 'crates/coach-desktop/capabilities/default.json'],
};

export const sheets = [modules, screens, types, database, doors];
