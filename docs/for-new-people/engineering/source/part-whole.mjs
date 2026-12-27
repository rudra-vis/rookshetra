// Sheets 1 to 6: the whole app.
import { areas } from './areas.mjs';

export const nameTag = (x, y, size = 15, anchor = 'middle') => `<text x="${x}" y="${y}" font-size="${size}" class="b" text-anchor="${anchor}" data-brand="name">Rookshetra</text>`;

const context = {
  title: 'What the app talks to',
  kind: 'Context',
  first: true,
  asks: 'What does the app talk to, and what stays on the player’s computer?',
  h: 900,
  draw(s) {
    s.person('player', 118, 356, 'Player');
    s.group(236, 60, 566, 728, 'The player’s computer');
    s.box('engine', 392, 112, 254, { title: 'Stockfish 19', tag: 'a separate program', body: 'The chess engine. It comes with the installer and scores positions.', kind: 'out' });
    s.box('app', 392, 362, 254, { h: 112, kind: 'key' });
    s.over.push(nameTag(519, 396, 17));
    s.text(519, 419, 'The desktop program this code builds. It works without a network.', { max: 226, anchor: 'middle', tone: 'soft', size: 12.5 });
    s.box('data', 256, 640, 162, { shape: 'cyl', title: 'Data folder', body: 'The database, the settings and the endgame files.', kind: 'data' });
    s.box('pgn', 438, 640, 162, { shape: 'file', title: 'Download folder', body: 'A game the player saves, as a PGN file.', kind: 'data' });
    s.box('browser', 620, 640, 162, { title: 'Web browser', tag: 'the player’s own', body: 'Shows a page the player clicked.', kind: 'out' });
    s.link('player', 'app', { both: true, label: 'plays, trains, reads', lw: 80, t: 0.19 });
    s.link('app', 'engine', { oa: 0.3, ob: 0.3, label: 'positions', side: 'l' });
    s.link('engine', 'app', { oa: 0.7, ob: 0.7, dash: true, label: 'scores and best lines', lw: 90 });
    s.link('app', 'data', { both: true, out: 'b', into: 't', oa: 0.2, ob: 0.5, label: 'reads and writes', mid: 558, seg: 1, t: 0.52 });
    s.link('app', 'pgn', { out: 'b', into: 't', oa: 0.5, ob: 0.5, label: 'writes', t: 0.76 });
    s.link('app', 'browser', { out: 'b', into: 't', oa: 0.8, ob: 0.5, label: 'an address', mid: 558, seg: 1 });

    const x = 1046;
    s.box('lichess', x, 72, 306, { title: 'lichess.org', tag: 'game site', body: 'Public list of a player’s games.', kind: 'out', h: 84 });
    s.box('chesscom', x, 186, 306, { title: 'api.chess.com', tag: 'game site', body: 'Public list of a player’s games.', kind: 'out', h: 84 });
    s.box('tables', x, 300, 306, { title: 'tablebase.lichess.ovh', tag: 'file server', body: 'Exact results of small endgames.', kind: 'out', h: 84 });
    s.box('release', x, 414, 306, { title: 'github.com', tag: 'release page', body: 'The newest version of the app.', kind: 'out', h: 84 });
    s.link('app', 'lichess', { out: 'r', into: 'l', oa: 0.14, ob: 0.5, mid: 838, both: true, label: 'games', seg: 2 });
    s.link('app', 'chesscom', { out: 'r', into: 'l', oa: 0.38, ob: 0.5, mid: 862, both: true, label: 'games', seg: 2 });
    s.link('app', 'tables', { out: 'r', into: 'l', oa: 0.62, ob: 0.86, mid: 886, both: true, label: 'endgame files', seg: 2 });
    s.link('app', 'release', { out: 'r', into: 'l', oa: 0.84, both: true, label: 'version, installer', t: 0.72 });

    s.text(832, 560, 'What crosses the line', { bold: true, size: 14 });
    s.table(
      832, 572,
      [{ w: 112, head: 'To', bold: true }, { w: 142, head: 'What leaves' }, { w: 132, head: 'What comes back' }, { w: 134, head: 'Only after' }],
      [
        ['Game sites', 'The player’s name on that site, and an email address', 'Finished games as PGN text', 'Save and import my games, or Fetch new games'],
        ['File server', 'File names', '145 files, 396 MB', 'Download, in Settings'],
        ['Release page', 'Nothing about the player', 'Version number, then the installer', 'Check for updates'],
      ],
    );
    s.flag(1, 802, 300);
    s.flag(2, 1080, 648);
    s.flag(3, 660, 122);
    s.flag(4, 247, 628);
  },
  notes: [
    'There is no account, no server of our own, and no code that counts or reports what the player does.',
    'The sites ask programs to say who to write to when something goes wrong. The email address goes into the `User-Agent` line of each request. Without one, no games are fetched.',
    'Our program and Stockfish are two programs that exchange lines of text. Stockfish has its own licence (GPL-3.0) and is not changed.',
    'The folder the system keeps for app data. The variable `COACH_DATA_DIR` points the app to another one, as the tests do.',
  ],
  files: ['crates/coach-adapters/src/lichess.rs, chesscom.rs, http.rs, syzygy.rs, stockfish.rs', 'crates/coach-desktop/src/main.rs, state.rs, browser.rs', 'crates/coach-desktop/tauri.conf.json'],
};


const running = {
  title: 'What runs, and where it keeps things',
  kind: 'Running parts',
  first: true,
  asks: 'Which programs run, how do they talk, and which files do they use?',
  h: 960,
  draw(s, f) {
    s.group(58, 58, 260, 520, 'The windows', { note: 'the system’s web view' });
    s.box('main', 74, 140, 228, { title: 'Main window', tag: 'React, TypeScript', body: 'All screens of the menu. It draws what the app process sends, and asks it even for the legal moves.', h: 126 });
    s.box('more', 74, 340, 228, { title: 'Explore windows', tag: 'up to 4', body: 'A board to try moves on, beside the main window. The same page at another address.', h: 126 });
    s.group(458, 58, 484, 520, 'The app process', { note: '`coach-desktop`: Rust, Tauri 2, one async runtime' });
    s.box('cmd', 474, 140, 212, { title: 'Commands', tag: 'the only door', body: `${f.commands.length} functions a window may call. Most hand over to the shared state.`, h: 126 });
    s.box('jobs', 714, 140, 212, { title: 'Background work', body: 'Always: the analysis queue and the clock saver. While it runs: an import, a new bot, a download.', h: 126 });
    s.box('state', 474, 318, 452, { title: 'Shared state', tag: '`AppState`, one for the whole run', body: 'The database, the engines, the game being played, and the switches that pause or stop work.', kind: 'key', h: 94 });
    s.box('core', 474, 466, 212, { title: 'Rules', tag: '`coach-core`', body: 'Pure functions: no files, no network, no clock.', h: 92 });
    s.box('ad', 714, 466, 212, { title: 'Adapters', tag: '`coach-adapters`', body: 'All input and output goes through these.', h: 92 });
    const x = 1086;
    s.box('set', x, 62, 256, { shape: 'file', title: 'settings.json', body: 'Names, depths, theme.', kind: 'data' });
    for (const d of [10, 5]) s.under.push(`<rect class="s out" x="${x + d}" y="${156 - d}" width="256" height="82"/>`);
    s.box('sf', x, 156, 256, { title: 'Stockfish 19', tag: '2 to 4 processes', body: 'Started when first needed.', kind: 'out', h: 82 });
    s.box('db', x, 270, 256, { shape: 'cyl', title: 'coach.db', body: `SQLite: ${f.tables.length} tables in one file.`, kind: 'data' });
    s.box('tb', x, 384, 256, { shape: 'file', title: 'tablebases/', body: 'Endgame files, if downloaded.', kind: 'data' });
    s.box('web', x, 496, 256, { title: 'Sites', tag: 'the internet', body: 'Game sites, file server, release page.', kind: 'out', h: 82 });
    s.link('main', 'cmd', { oa: 0.26, label: 'call, with JSON' });
    s.link('cmd', 'main', { oa: 0.6, dash: true, label: 'answer, or an error code', side: 'b' });
    s.link('jobs', 'main', { via: [[820, 116], [188, 116]], out: 't', into: 't', dash: true, label: '3 kinds of events', seg: 1, t: 0.683, lw: 120 });
    s.link('more', 'cmd', { out: 'r', into: 'l', oa: 0.5, ob: 0.92, mid: 440, label: 'the same', seg: 0 });
    s.link('cmd', 'state', { out: 'b', into: 't' });
    s.link('jobs', 'state', { out: 'b', into: 't' });
    s.link('state', 'core', { out: 'b', into: 't', label: 'what follows?' });
    s.link('state', 'ad', { out: 'b', into: 't', label: 'get, save, search' });
    s.link('state', 'set', { out: 'r', into: 'l', oa: 0.3, ob: 0.5, mid: 966, label: 'whole file at once', seg: 2, lw: 110 });
    s.link('ad', 'sf', { out: 'r', into: 'l', oa: 0.12, ob: 0.5, mid: 988, label: 'text over pipes (UCI)', seg: 2, both: true, lw: 90 });
    s.link('ad', 'db', { out: 'r', into: 'l', oa: 0.34, ob: 0.5, mid: 1010, label: 'SQL', seg: 2, both: true });
    s.link('ad', 'tb', { out: 'r', into: 'l', oa: 0.56, ob: 0.5, mid: 1032, both: true });
    s.link('ad', 'web', { oa: 0.78, label: 'HTTPS', both: true, t: 0.62 });
    s.group(58, 612, 490, 238, 'A second program: the command line', { note: '`coach-cli`' });
    s.box('cli', 78, 668, 450, { title: 'coach', tag: 'for checks and tools', body: ['Same rules, same adapters, same database file. It fetches and analyses games, makes a bot, and runs the checks of sheet 24.', 'Commands such as `doctor`, `import`, `games`, `analyse-fen`, `analyze`, `report`, `profile` and `oracle`, and a few that make the data files.'] });
    s.group(578, 612, 764, 238, 'Where the data folder is', { note: 'the three on the right, `settings.json`, `coach.db` and `tablebases/`' });
    s.table(
      598, 672,
      [{ w: 170, head: 'System', bold: true }, { w: 554, head: 'Folder', mono: true }],
      [
        ['Linux', '~/.local/share/chess-coach/'],
        ['Windows', '%APPDATA%\\chess-coach\\data\\'],
        ['Anywhere else', 'the folder named in COACH_DATA_DIR'],
      ],
    );
    s.flag(1, 318, 540);
    s.flag(2, 1074, 150);
    s.flag(3, 1342, 262);
    s.flag(4, 540, 680);
    s.flag(5, 1342, 640);
    s.flag(6, 302, 140);
  },
  notes: [
    'A window may call our commands and hear our events, nothing else: it cannot open windows, read files or reach the network (sheet 23).',
    'The number of processors minus one, but never fewer than 2 or more than 4. With at least two, the background analysis and the screen never wait for each other.',
    'Write-ahead log, up to 4 connections, and a wait of up to 5 seconds when the file is busy.',
    'The app and the command line open the same file unless `--db` names another. `--config` does not change which database is used.',
    'The folder has the first name of the app, and so have the parts of the code (`coach-…`). A new name there would leave the games of everyone who has the app behind.',
    'The web view crashes inside NVIDIA’s own Linux driver. Where that driver is loaded, the app starts itself once more with settings that let Mesa draw on the processor (`drawing.rs`). `COACH_DRAWING=as-is` leaves everything alone.',
  ],
  files: ['crates/coach-desktop/src/main.rs, state.rs, queue.rs, explore.rs, settings.rs, drawing.rs', 'crates/coach-adapters/src/stockfish.rs, sqlite.rs', 'crates/coach-cli/src/main.rs'],
};

const uses = {
  title: 'What a player can do',
  kind: 'Use cases',
  asks: 'What is the app for, and which other parties take part?',
  h: 960,
  draw(s) {
    s.person('player', 112, 356, 'Player', 'starts everything except the bottom row');
    s.group(224, 58, 896, 788, '', { kind: 'plain' });
    s.text(240, 80, 'The desktop app', { bold: true });
    const col = { a: 244, b: 540, c: 836 };
    const frame = (x, y, h, name) => s.under.push(`<rect class="g tint" x="${x}" y="${y}" width="264" height="${h}"/>`) && s.text(x + 14, y + 22, name, { bold: true, size: 13.5 });
    const oval = (id, x, y, name, o = {}) => s.box(id, x + 16, y, 232, { title: name, titleSize: 13, shape: 'oval', align: 'middle', h: 34, pad: 12, vpad: 8, ...o });
    const stack = (key, y, name, list) => {
      frame(col[key], y, 34 + list.length * 42 + 6, name);
      list.forEach(([id, text], i) => oval(id, col[key], y + 34 + i * 42, text));
    };
    stack('a', 98, 'Puzzles', [['today', 'Do the five new puzzles'], ['due', 'Repeat what is due today'], ['pattern', 'Train one pattern'], ['endgame', 'Play out an own endgame'], ['old', 'Look back at earlier tries']]);
    stack('b', 98, 'Play', [['bot', 'Play a bot'], ['make', 'Make a bot from own games'], ['strong', 'Play Stockfish at a set strength'], ['from', 'Play on from a position'], ['help', 'Ask for a hint or the threats']]);
    stack('c', 98, 'Games', [['fetch', 'Fetch new games'], ['file', 'Open a PGN file'], ['find', 'Search games and moments'], ['review', 'Review a game move by move'], ['explore', 'Try moves in another window'], ['keep', 'Save, star or delete a game']]);
    stack('a', 372, 'Openings', [['look', 'Look up an opening'], ['learn', 'Learn an opening'], ['drill', 'Drill the lines that slip'], ['vs', 'Practise one against a bot']]);
    stack('b', 372, 'Progress', [['two', 'Compare two piles of games'], ['weak', 'See which mistakes cost most'], ['wo', 'Find the weakest opening']]);
    stack('c', 414, 'Settings', [['names', 'Give names and an email address'], ['tb', 'Get the endgame files'], ['deep', 'Set how deep the engine looks'], ['new', 'Update the app']]);
    s.under.push('<rect class="g tint" x="244" y="664" width="856" height="164"/>');
    s.text(258, 688, 'On its own, after a fetch, an opened file or a saved game', { bold: true, size: 13.5 });
    const step = (id, x, name, body) => s.box(id, x, 716, 188, { title: name, titleSize: 13.5, body, align: 'middle', shape: 'pill', h: 86, size: 12 });
    step('analyse', 896, 'Analyse the game', 'Two best lines for every position.');
    step('grade', 682, 'Grade the moves', 'One of ten grades each.');
    step('puzzles', 470, 'Make puzzles', 'From mistakes and missed wins.');
    step('refresh', 258, 'Refresh the lists', 'Today, Puzzles, Progress.');
    s.link('analyse', 'grade', { kind: 'key' });
    s.link('grade', 'puzzles', { kind: 'key' });
    s.link('puzzles', 'refresh', { kind: 'key' });
    s.link('player', [224, 389], { out: 'r', into: 'l', head: '' });
    const other = (id, y, name, tag) => s.box(id, 1186, y, 156, { title: name, tag, kind: 'out', h: 62 });
    other('sites', 118, 'Game sites', 'outside');
    other('server', 476, 'File server', 'outside');
    other('rel', 560, 'Release page', 'outside');
    other('sf', 728, 'Stockfish', 'outside');
    s.link('fetch', 'sites', { out: 'r', into: 'l', oa: 0.5, head: '' });
    s.link('tb', 'server', { out: 'r', into: 'l', oa: 0.5, head: '' });
    s.link('new', 'rel', { out: 'r', into: 'l', oa: 0.5, head: '' });
    s.link('analyse', 'sf', { out: 'r', into: 'l', head: '' });
    s.flag(1, 1100, 664);
    s.flag(2, 540, 98);
  },
  notes: [
    'The newest 100 own games by default. The player can choose 10, 50, 100, 200 or all, and can pause the work at any time.',
    'A bot plays like the opponents in 100 of the player’s own analysed games. Until there are 100, the bot that ships with the app plays.',
  ],
  files: ['ui/src/app/App.tsx, ui/src/screens/*.tsx', 'crates/coach-desktop/src/main.rs, queue.rs', 'crates/coach-api/src/lib.rs (`ANALYSE_CHOICES`)'],
};

const crates = {
  title: 'Crates and layers',
  kind: 'Layers',
  first: true,
  asks: 'Which part of the code may use which, and what stops a wrong link?',
  h: 940,
  draw(s, f) {
    const lines = (c) => `${Math.round(f.crates[c].source / 100) / 10} thousand lines`;
    s.text(60, 72, 'Programs', { bold: true, tone: 'soft' });
    s.text(60, 262, 'Helpers', { bold: true, tone: 'soft' });
    s.text(60, 452, 'Rules', { bold: true, tone: 'soft' });
    for (const y of [236, 426]) s.under.push(`<path class="life" d="M58 ${y}H1342"/>`);
    s.box('ui', 60, 92, 220, { title: 'ui', tag: 'TypeScript, not a crate', body: 'Screens, board and pictures.', h: 104 });
    s.box('desktop', 360, 92, 270, { title: 'coach-desktop', mono: true, tag: 'the app', body: 'Windows, commands, background work.', h: 104 });
    s.box('cli', 1010, 92, 270, { title: 'coach-cli', mono: true, tag: 'the command line', body: 'Checks and tools.', h: 104 });
    s.box('xtask', 60, 284, 220, { title: 'xtask', mono: true, tag: 'chores', body: 'Checks the rules below and writes the shared types.', h: 104 });
    s.box('api', 360, 284, 200, { title: 'coach-api', mono: true, tag: 'the shape of every answer', body: 'What a screen receives.', h: 104 });
    s.box('ad', 780, 284, 330, { title: 'coach-adapters', mono: true, tag: 'all input and output', body: 'The database, Stockfish, game sites, endgame files.', h: 104 });
    s.box('core', 500, 474, 460, { title: 'coach-core', mono: true, tag: 'every chess rule and every number', body: 'Grades, explanations, puzzles, openings, bots. It reads no file, no clock and no network: everything it needs is handed in.', kind: 'key', h: 104 });
    const down = (a, b, o) => s.link(a, b, { out: 'b', into: 't', ...o });
    down('desktop', 'api', { oa: 0.25 });
    down('desktop', 'core', { oa: 0.857 });
    down('desktop', 'ad', { oa: 0.96, ob: 0.12, mid: 218 });
    down('cli', 'ad', { oa: 0.12 });
    s.link('cli', 'core', { out: 'b', into: 'r', oa: 0.6, ob: 0.5 });
    down('api', 'core', { oa: 0.85 });
    down('ad', 'core', { oa: 0.3 });
    s.link('desktop', 'ui', { out: 'l', into: 'r', label: 'carries the built screens', lw: 76 });
    s.link('xtask', 'api', { out: 'r', into: 'l', label: 'reads', lw: 80 });
    s.link('xtask', 'ui', { out: 't', into: 'b', dash: true, label: 'writes `types.gen.ts`', t: 0.3 });
    const y = 612;
    s.table(
      60, y,
      [{ w: 152, head: 'Crate', mono: true }, { w: 166, head: 'Size', tone: 'soft' }, { w: 90, head: 'Tests', anchor: 'end' }, { w: 24, head: '' }, { w: 432, head: 'Uses' }, { w: 418, head: 'Must never use' }],
      [
        ['coach-core', lines('coach-core'), String(f.crates['coach-core'].test_count), '', 'Only `shakmaty`, `pgn-reader`, `serde`, `sha2`, `thiserror`, `time`', 'Anything else. Its own text may not even name `tokio`, `std::fs` or a clock'],
        ['coach-api', lines('coach-api'), String(f.crates['coach-api'].test_count), '', 'Only `coach-core`, `serde`, `ts-rs`', 'Anything else'],
        ['coach-adapters', lines('coach-adapters'), String(f.crates['coach-adapters'].test_count), '', '`coach-core`, `sqlx`, `reqwest`, `tokio`, `shakmaty-syzygy`', '`axum`, `tauri`'],
        ['coach-cli', lines('coach-cli'), String(f.crates['coach-cli'].test_count), '', '`coach-core`, `coach-adapters`, `clap`', '`axum`, `tauri`'],
        ['coach-desktop', lines('coach-desktop'), String(f.crates['coach-desktop'].test_count), '', '`coach-core`, `coach-api`, `coach-adapters`, `tauri`', '`axum`, `tower`, a database server'],
      ],
    );
    s.flag(1, 1330, 640);
    s.flag(2, 280, 206);
    s.flag(3, 1122, 296);
    s.flag(4, 972, 486);
  },
  notes: [
    '`cargo xtask layer-check` holds these two columns. It reads each `Cargo.toml` by the real name of a package, so a renamed one does not slip through, and it runs in every check.',
    'The types a screen receives are written once, in Rust. The TypeScript file is made from them, and `types-check` fails when it is out of date.',
    'Every adapter is behind a switch of its own. A program turns on what it needs, and a part nobody turns on is not even compiled.',
    'Nothing here points upwards. Because of that a rule can be tested without a window, a network or a database, and most tests are of this kind.',
  ],
  files: ['xtask/src/layer.rs', 'crates/*/Cargo.toml', 'ui/src/api/types.gen.ts'],
};

const ports = {
  title: 'Ports and adapters',
  kind: 'Hexagon',
  first: true,
  asks: 'How does the core reach a database, an engine or a site without knowing any of them?',
  h: 930,
  draw(s) {
    s.under.push('<path class="s key" d="M380 62H760L800 102V566L760 606H380L340 566V102z"/>');
    s.text(372, 104, 'coach-core', { mono: true, size: 17 });
    s.text(372, 128, 'All chess rules. It names what it needs as five ports and never asks who answers.', { size: 12.5, tone: 'soft', max: 280 });
    areas.slice(0, 8).forEach((a, i) => {
      s.text(372, 196 + i * 48, a.name, { bold: true, size: 13 });
      s.text(372, 213 + i * 48, a.says, { size: 12, tone: 'soft', max: 316 });
    });
    const drive = (id, y, title, tag, body) => s.box(id, 60, y, 206, { title, tag, body, mono: true, h: 104 });
    drive('desktop', 122, 'coach-desktop', 'the app', 'Turns on SQLite, Stockfish, both sites, endgame files.');
    drive('cli', 282, 'coach-cli', 'the command line', 'Turns on the same five.');
    s.box('tests', 60, 442, 206, { title: 'Tests', tag: 'no file, no network', body: 'Use the fakes that come with the core.', h: 104 });
    for (const id of ['desktop', 'cli', 'tests']) {
      const r = s.rects.get(id);
      s.path([[266, r.y + 52], [340, r.y + 52]], { label: id === 'desktop' ? 'calls' : undefined, ends: [id] });
    }
    const port = (id, y, name, note) => s.box(id, 712, y, 176, { title: name, mono: true, body: note, h: 62, titleSize: 13.5, size: 12, kind: 'data', pad: 10 });
    port('Store', 94, 'Store', '82 methods: keep, find');
    port('Engine', 196, 'Engine', '2: score a position');
    port('GameSource', 300, 'GameSource', '2: games since a day');
    port('Tablebase', 404, 'Tablebase', '1: exact result');
    port('LlmClient', 508, 'LlmClient', '1: text from a model');
    const ad = (id, y, title) => s.box(id, 990, y, 156, { title, mono: true, titleSize: 13, h: 42, pad: 10, vpad: 8 });
    ad('sqlite', 104, 'SqliteStore');
    ad('stockfish', 206, 'StockfishEngine');
    ad('lichess', 283, 'LichessSource');
    ad('chesscom', 337, 'ChessComSource');
    ad('syzygy', 414, 'SyzygyTables');
    s.text(990, 536, 'No adapter. No program asks for it; only the fake answers.', { size: 12.5, tone: 'soft', max: 220 });
    const real = (id, y, title, kind = 'out') => s.box(id, 1210, y, 134, { title, titleSize: 13, h: 42, kind, pad: 10, vpad: 8 });
    real('file', 104, 'coach.db', 'data');
    real('proc', 206, 'Stockfish');
    real('li', 283, 'lichess.org');
    real('cc', 337, 'api.chess.com');
    real('tb', 414, 'tablebases/', 'data');
    for (const [a, p, r] of [['sqlite', 'Store', 'file'], ['stockfish', 'Engine', 'proc'], ['lichess', 'GameSource', 'li'], ['chesscom', 'GameSource', 'cc'], ['syzygy', 'Tablebase', 'tb']]) {
      s.link(a, p, { out: 'l', into: 'r', dash: true, head: 'hollow', mid: 950, oa: 0.5, ob: 0.5 });
      s.link(a, r);
    }
    s.table(
      60, 640,
      [{ w: 134, head: 'Port', mono: true }, { w: 316, head: 'What it is asked' }, { w: 200, head: 'Real adapters' }, { w: 160, head: 'Fake for tests', mono: true }, { w: 474, head: 'One test suite for every adapter' }],
      [
        ['Store', 'Keep and find games, scores, puzzles, reviews, bots', '`SqliteStore`', 'FakeStore', 'The same checks on the fake, on a file and in memory'],
        ['Engine', 'The best lines of a position, to a depth', '`StockfishEngine`', 'FakeEngine', 'On the fake, and on the real Stockfish in `make check-live`'],
        ['GameSource', 'Games of a player since a day, oldest first', '`LichessSource`, `ChessComSource`', 'FakeSource', 'On recorded answers of both sites, served from this computer'],
        ['Tablebase', 'Won, drawn or lost, with five pieces or fewer', '`SyzygyTables`', 'FakeTablebase', 'On real table files kept with the tests'],
        ['LlmClient', 'A text for a prompt', 'none', 'FakeLlm', 'On the fake'],
      ],
    );
    s.flag(1, 920, 84);
    s.flag(2, 1336, 648);
    s.flag(3, 972, 532);
  },
  notes: [
    'A port is a Rust trait in `coach-core/src/ports.rs`. The hollow arrow means “fulfils”: the adapter knows the port, the port does not know the adapter.',
    'The suites live in `coach-core/src/testing`. They are tested too: `contracts_bite.rs` runs them on fakes with one planted fault each and expects them to fail.',
    'The port, its fake and an empty `claude` switch in `coach-adapters` are in the code. Nothing in the two programs uses them.',
  ],
  files: ['crates/coach-core/src/ports.rs, fakes.rs, testing/', 'crates/coach-core/tests/contracts_bite.rs', 'crates/coach-adapters/src/, tests/', 'crates/coach-*/Cargo.toml'],
};

const flow = {
  title: 'The path of one game',
  kind: 'Data flow',
  first: true,
  asks: 'How does one game turn into grades, puzzles and a bot?',
  h: 990,
  draw(s) {
    const step = (n, id, x, y, title, body, w = 214, h = 92) => s.box(id, x, y, w, { title: `${n}  ${title}`, body, shape: 'pill', h, align: 'middle', titleSize: 13.5, size: 12 });
    const store = (id, x, y, title, body, w = 214, h = 74) => s.box(id, x, y, w, { title, body, mono: true, titleSize: 13, size: 12, kind: 'data', h, pad: 11 });
    const [c1, c2, c3, c4, c5] = [60, 330, 600, 870, 1132];
    s.box('sites', c1, 80, 214, { title: 'Game sites, PGN files', body: 'The text of a finished game.', kind: 'out', h: 74 });
    step(1, 'import', c2, 71, 'Import', 'Reads the text, plays it through, drops what is not normal chess.');
    store('games', c3, 80, 'games, plies', 'One row a game, one row a half-move.');
    step(2, 'analyse', c4, 71, 'Analyse', 'Asks Stockfish for two lines in every position.');
    s.box('sf', c5, 80, 206, { title: 'Stockfish', body: 'Depth 16 by default.', kind: 'out', h: 74 });
    store('evals', c4, 236, 'ply_evals', 'Score, best line and runner-up of each position.');
    step(3, 'grade', c3, 227, 'Grade', 'Compares the move played with the best. Sheet 14.');
    store('facts', c2, 236, 'move_facts, game_stats', 'What kind of move, why it was weak, accuracy.');
    step(4, 'explain', c1, 227, 'Explain', 'Words for the card, written when a game is opened. Sheet 15.');
    step(5, 'make', c2, 392, 'Make puzzles', 'Mistakes with one clear answer, missed wins, chances the opponent let go.');
    store('puz', c1, 401, 'puzzles, puzzle_looks', 'The position, its answer, its mirrored and colour-swapped looks.', 214, 90);
    step(6, 'train', c1, 566, 'Train', 'Judges each answer, then plans the next day. Sheet 16.');
    store('rev', c2, 575, 'reviews, puzzle_answers, puzzle_tries', 'When it comes back, and how it went.', 214, 92);
    step(7, 'look', c2, 730, 'Look back', 'Today, Progress and Openings read these. Nothing is searched again.');
    step(8, 'bot', c4, 392, 'Make a bot', 'From the opponents’ moves in 100 games. Sheet 18.');
    store('prof', c4, 558, 'human2_profiles', 'Three levels: how likely each kind of move is.');
    store('search', c5, 401, 'human_searches', 'Every legal move of a position, scored once.', 206);
    step(9, 'play', c4, 706, 'Play', 'The bot draws a move, the player answers. Sheets 17 and 19.');
    store('live', c5, 715, 'live_game', 'The one game being played.', 206);
    store('eng', c3, 715, 'engine_games', 'What only a bot game has: level, helpers, hints.');
    s.link('sites', 'import', { kind: 'key', label: 'text', lw: 50 });
    s.link('import', 'games', { kind: 'key' });
    s.link('games', 'analyse', { kind: 'key' });
    s.link('analyse', 'sf', { both: true });
    s.link('analyse', 'evals', { kind: 'key' });
    s.link('evals', 'grade', { kind: 'key', both: true });
    s.link('grade', 'facts', {});
    s.path([[900, 236], [900, 206], [167, 206], [167, 227]], { ends: ['evals', 'explain'] });
    s.link('facts', 'explain', {});
    s.path([[900, 310], [900, 351], [437, 351], [437, 392]], { kind: 'key', ends: ['evals', 'make'] });
    s.link('make', 'puz', { kind: 'key' });
    s.link('puz', 'train', { kind: 'key' });
    s.link('train', 'rev', { kind: 'key' });
    s.link('rev', 'look', {});
    s.link('evals', 'bot', { label: 'the opponents’ moves, scored', lw: 104, oa: 0.6, ob: 0.6 });
    s.link('bot', 'search', { both: true });
    s.link('bot', 'prof', {});
    s.link('prof', 'play', {});
    s.link('play', 'live', { both: true });
    s.link('play', 'eng', {});
    s.link('eng', 'games', { out: 't', into: 'b', oa: 0.5, ob: 0.5, via: [[707, 640], [564, 640], [564, 182], [707, 182]], label: 'a saved game is analysed like any other', seg: 2, t: 0.44, lw: 120, side: 'r' });
    s.link('facts', 'look', { out: 'l', into: 'l', oa: 0.86, ob: 0.5, via: [[302, 300], [302, 776]], dash: false });
    s.flag(1, 556, 68);
    s.flag(2, 1084, 236);
    s.flag(3, 828, 230);
    s.flag(4, 540, 384);
    s.flag(5, 828, 706);
  },
  notes: [
    'The same game is never saved twice, and a deleted game stays deleted: its site id is remembered so that the next fetch does not bring it back.',
    'Each position is saved as soon as it is searched. When the app closes in the middle, the next start goes on with the next position.',
    'Grades and facts come only from saved scores. After a change of the rules they are worked out again without the engine.',
    'Puzzles come from the player’s own games. Opened files and games against a bot are analysed but give none.',
    'A game against a bot has its own origin and is left out of every number about the player.',
  ],
  files: ['crates/coach-core/src/sync.rs, analysis.rs, grades.rs, movefacts.rs, puzzles.rs', 'crates/coach-core/src/human2.rs, play.rs', 'crates/coach-desktop/src/commands.rs, play.rs, human.rs', 'crates/coach-adapters/migrations/sqlite/'],
};

export const sheets = [context, running, uses, crates, ports, flow];
