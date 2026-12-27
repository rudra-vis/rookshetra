// Sheets 21 to 26: what runs at once, what can go wrong, who is trusted, how it is tested, built and traced.

const together = {
  title: 'What runs at the same time',
  kind: 'Concurrency',
  asks: 'Which work goes on side by side, what do the tasks share, and what keeps them out of each other’s way?',
  h: 1170,
  draw(s) {
    s.text(60, 72, 'The tasks', { bold: true, size: 14 });
    s.table(
      60, 80,
      [{ w: 168, head: 'Task', bold: true }, { w: 118, head: 'How many' }, { w: 132, head: 'Engine processes' }, { w: 134, head: 'Database' }, { w: 200, head: 'It ends' }],
      [
        ['Analysis queue', 'one, always', '1', 'writes each row', 'with the app'],
        ['Clock saver', 'one, always', '', 'every 5 seconds', 'with the app'],
        ['Fetch games', 'one', '', 'writes each game', 'done or failed'],
        ['Make a bot', 'one', 'all but one', 'writes each search', 'done or failed'],
        ['Download the tables', 'one', '', '', 'done, failed or cancelled'],
        ['The bot’s answer', 'one', '1', 'writes the game', 'played, or dropped'],
        ['Move map', 'one a window', '1', '', 'done, or a newer one began'],
        ['Any other command', 'any number', '1 or none', 'reads or writes', 'with its answer'],
      ],
    );

    // the pool
    s.group(850, 58, 492, 270, 'The engine pool');
    s.box('ask', 868, 146, 116, { title: 'A search', body: 'waits here', shape: 'pill', align: 'middle', h: 62, titleSize: 13.5 });
    s.box('permit', 1030, 146, 120, { title: 'Permit', body: '2 to 4 of them', shape: 'pill', align: 'middle', h: 62, titleSize: 13.5, kind: 'key' });
    [0, 1, 2, 3].forEach((i) => s.box(`p${i}`, 1204, 92 + i * 46, 122, { title: `Stockfish ${i + 1}`, h: 36, vpad: 6, titleSize: 12.5, align: 'middle', kind: 'out' }));
    s.link('ask', 'permit');
    [0, 1, 2, 3].forEach((i) => s.path([[1150, 177], [1178, 177], [1178, 110 + i * 46], [1204, 110 + i * 46]], { ends: ['permit', `p${i}`] }));
    s.text(868, 296, 'Processor cores less one, at least 2, at most 4. A process stays for the next search. If a search is dropped, its process is ended.', { size: 12, tone: 'soft', max: 456 });
    s.flag(1, 1150, 146);

    // the timing drawing
    const y0 = 384;
    s.text(60, y0, 'In time: the player moves while a game is analysed', { bold: true, size: 14 });
    const X = (t) => 210 + t * 11.3;
    const lanes = ['The player', 'Stockfish 1', 'Analysis queue', 'Stockfish 2', 'The bot'];
    const Y = (i) => y0 + 62 + i * 46;
    lanes.forEach((name, i) => {
      s.text(196, Y(i) + 4, name, { size: 12.5, bold: true, anchor: 'end' });
      s.under.push(`<path class="rule" d="M${X(0)} ${Y(i) + 20}H${X(100)}"/>`);
    });
    const span = (lane, a, b, words, kind = 'own') => s.box(`t${lane}-${a}`, X(a), Y(lane) - 15, X(b) - X(a), { title: words, h: 30, vpad: 4, pad: 6, titleSize: 12, align: 'middle', kind });
    span(1, 0, 20, 'position 41', 'out');
    span(1, 21, 46, 'position 42', 'out');
    span(1, 79, 100, 'position 43', 'out');
    span(2, 0, 20, 'waits for it', 'quiet');
    span(2, 21, 46, 'waits for it', 'quiet');
    span(2, 48, 78, 'may not go on', 'stop');
    span(2, 79, 100, 'waits for it', 'quiet');
    span(3, 32, 56, 'every legal move', 'out');
    span(4, 32, 56, 'waits for the scores', 'quiet');
    span(4, 57, 78, 'thinks like a person', 'key');
    const tick = (t, words, anchor = 'middle', dx = 0) => {
      s.under.push(`<path class="l soft dash" d="M${X(t)} ${y0 + 40}V${Y(4) + 20}"/>`);
      s.text(X(t) + dx, y0 + 34, words, { size: 12, anchor });
    };
    tick(32, 'the player moves');
    tick(56, 'scores are there');
    tick(78, 'the bot’s move is shown');
    span(0, 10, 32, 'thinks', 'quiet');
    span(0, 79, 100, 'thinks', 'quiet');
    s.text(210, Y(4) + 42, 'A search that runs is finished and saved, never broken off. Only then does the queue ask whether it may go on.', { size: 12.5, tone: 'soft' });
    s.flag(2, X(78), Y(2) - 15);

    // the guards
    const y1 = Y(4) + 82;
    s.text(60, y1, 'What keeps them apart', { bold: true, size: 14 });
    s.table(
      60, y1 + 8,
      [{ w: 196, head: 'In the code', mono: true }, { w: 236, head: 'Kind' }, { w: 424, head: 'What it makes sure of' }, { w: 426, head: 'What the second one gets' }],
      [
        ['importing, analysing', 'a flag each', 'One fetch, and one run of the Analyse button', 'The error `import_running` or `analysis_running`'],
        ['remake', 'a state behind a lock', 'One bot being made', 'The error `remake_running`'],
        ['run, cancel', 'a state behind a lock, a flag', 'One download of the endgame tables, and a way to stop it', 'The error `download_running`'],
        ['claims', 'a set of game ids', 'No game is analysed twice at once', 'The queue takes another game; the button says so'],
        ['live', 'a lock', 'One change to the game being played at a time', 'It waits. The lock is never held during a search'],
        ['thinking', 'a count that can be watched', 'The queue stands still while a bot or a helper searches', 'The queue waits until the count is 0'],
        ['reply_turn', 'a number that can be watched', 'An old answer never reaches a game that has changed', 'The answer is dropped, its engine process ended'],
        ['map_turns', 'one such number for each window', 'One move map in a window', 'The older search stops: `cancelled`'],
        ['permits', 'a semaphore', 'No more than 2 to 4 engine processes', 'The search waits for a free one'],
        ['SQLite (WAL)', '4 connections', 'Reading goes on while one task writes', 'A second writer waits, at most 5 seconds'],
        ['SAVE_LOCK', 'a lock', 'One save of the settings at a time', 'It waits'],
      ],
      { gap: 4.6 },
    );
    s.flag(3, 1342, y1);
  },
  notes: [
    'Two is the least on the desktop so that a bot can answer while the queue still has a search going.',
    'The count goes back to 0 when the bot’s move is shown, not when its search ends. So the laptop is quiet while the bot “thinks”.',
    'Flags and claims are let go by a guard object: when the task ends in any way, also by an error, the slot is free again.',
  ],
  files: ['crates/coach-desktop/src/state.rs, queue.rs, play.rs, human.rs, tables.rs, settings.rs', 'crates/coach-core/src/queue.rs (`Claims`)', 'crates/coach-adapters/src/stockfish.rs, sqlite.rs'],
};

const faults = {
  title: 'When something fails',
  kind: 'Failure table',
  asks: 'What can go wrong, how does the app notice, what does it do, and what is kept?',
  h: 1220,
  draw(s) {
    s.text(60, 72, 'The way of an error', { bold: true, size: 14 });
    const y = 86;
    s.box('low', 60, y, 262, { title: 'A port fails', body: '`EngineError`, `SourceError`, `StoreError`, `TablebaseError`: a kind and a reason.', h: 84, vpad: 8 });
    s.box('mid', 400, y, 262, { title: 'coach-core passes it up', body: '`PuzzleError`, `SyncError` and others say which step it was.', h: 84, vpad: 8 });
    s.box('api', 740, y, 262, { title: 'ApiError', mono: true, body: 'A fixed `code` for the program and a `message` for the player.', h: 84, vpad: 8, kind: 'key' });
    s.box('ui', 1080, y, 262, { title: 'The screen', body: 'Shows the message where the player clicked. The rest of the screen stays.', h: 84, vpad: 8 });
    s.link('low', 'mid', { label: '`?`' });
    s.link('mid', 'api', { label: '`?`' });
    s.link('api', 'ui');
    s.flag(1, 322, y);
    s.flag(2, 1002, y);

    const col = [{ w: 238, head: 'What goes wrong', bold: true }, { w: 238, head: 'How it is noticed' }, { w: 306, head: 'What the app does' }, { w: 282, head: 'What the player sees' }, { w: 218, head: 'What is kept' }];
    const part = (at, name, rows) => {
      s.text(60, at, name, { bold: true, size: 13, tone: 'hot' });
      return s.table(60, at + 6, col, rows, { gap: 4.4, size: 12 }) + 26;
    };
    let at = 206;
    at = part(at, 'The engine', [
      ['Stockfish ends, or writes nonsense', 'The pipe closes, or a line makes no sense', 'Drops the process and asks a fresh one, once', 'Nothing. After the second failure an error', 'Every position saved so far'],
      ['Stockfish does not answer', '120 seconds for one search', 'Ends the process. No second try: it would only wait again', 'The error, in place of the answer', 'The same'],
      ['Stockfish is missing or does not start', 'No program, or no `readyok` in 20 seconds', 'The queue stops in the state No engine', 'A sentence with the path, and Try again', 'All data; the screens that need no search go on'],
    ]);
    at = part(at, 'The network', [
      ['A game site is down', '30 seconds of silence, or an error status', 'This site counts as failed, the other one goes on', 'Which site failed and why, beside the counts', 'Games saved so far. The next fetch begins at the same mark'],
      ['A site asks for a pause (429)', 'Its status', 'Waits as long as asked, 5 minutes at most, and tries once more', 'A slow fetch, or `rate_limited`', 'The same'],
      ['One game text is not readable', 'It cannot be played through', 'Leaves this game out and goes on', 'How many were skipped', 'All other games'],
      ['A table file breaks off or is wrong', 'Its size and SHA-256', 'Removes the unfinished file', 'The reason in Settings. Download goes on from there', 'All finished files'],
      ['An update is not genuine', 'Its signature', 'Installs nothing', '`update_failed`', 'The version that runs'],
    ]);
    at = part(at, 'Files and the database', [
      ['The app is closed in the middle of an analysis', 'The game has no `analysis_version` yet', 'Begins at the first position without a row', 'Nothing; the queue starts by itself', 'Every saved row'],
      ['The app is closed in the middle of a game', 'After loading, no clock runs', 'The game waits, paused', 'The game, and Resume', 'All moves; the clock to within 5 seconds'],
      ['The stored game in progress is not readable', 'Its JSON', 'Drops this one game', 'The Play screen, ready for a new game', 'Everything else'],
      ['The player’s own bot is not readable', 'Its text', 'The bot that ships plays in its place', 'A line says so, with the reason', 'The games it was made from'],
      ['A table file on the disk is damaged', 'The table reader', 'Goes on as if there were no tables', 'The result as an estimate of the engine', 'The other files'],
      ['`settings.json` is not valid', 'Its JSON', 'Neither guesses nor writes over it', 'Where the file is, and that deleting it starts again', 'The file as it is'],
      ['The power goes while settings are saved', '', 'New text goes to a second file first, which then takes the place of the old one', 'Nothing', 'The old or the new settings, never half'],
      ['The database does not open', 'At the start', 'Ends, with the reason on the terminal', 'No window', 'The file as it is'],
      ['Two tasks write at once', 'SQLite is busy', 'Waits for up to 5 seconds', 'Nothing; after that `store_failed`', 'The first write'],
    ]);
    at = part(at, 'The window', [
      ['The web view would crash in NVIDIA’s driver', 'That driver is loaded (Linux)', 'Starts itself once more, before the window opens, and lets Mesa draw', 'Nothing', 'Settings of this kind that the player made'],
    ]);
    at = part(at, 'The player', [
      ['A move that is not legal, or not on turn', 'Checked against the position', 'Refuses it', 'A sentence. A puzzle does not count it', 'The game as it was'],
      ['An answer to a position that is gone', 'A counter has moved on (sheet 21)', 'Drops the answer', 'Nothing', 'The newer position'],
    ]);
    s.flag(3, 1342, at - 60);
  },
  notes: [
    'Outside the tests a lint refuses `unwrap` and `expect`. So a fault is a value that someone has to handle, not a crash.',
    'There are more than 50 codes. Tests and screens look at the code only, so a message can be worded better at any time. A fault in background work is also written to the log.',
    'What the player types or clicks is never trusted either: coach-desktop checks it again, whatever the screen allows.',
  ],
  files: ['crates/coach-core/src/error.rs', 'crates/coach-adapters/src/stockfish.rs, http.rs, syzygy.rs, sqlite.rs', 'crates/coach-desktop/src/engine.rs, play.rs, human.rs, settings.rs, drawing.rs, commands.rs (`run_import`)', 'crates/coach-api/src/lib.rs (`ApiError`)'],
};

const trust = {
  title: 'Who is trusted, and with what',
  kind: 'Trust boundaries',
  asks: 'Where does data cross from one side to another, and what is checked at each border?',
  h: 1160,
  draw(s, f) {
    s.group(58, 58, 300, 456, 'The internet');
    s.group(420, 58, 922, 456, 'The player’s computer');
    s.group(850, 92, 296, 408, 'The app’s own code', { kind: 'tint' });
    const out = (id, y, title, body) => s.box(id, 78, y, 260, { title, body, kind: 'out', h: 74, vpad: 8 });
    out('pages', 100, 'Web pages', 'Games, and the sources the app names.');
    out('release', 206, 'Release page', 'New versions.');
    out('sites', 312, 'Lichess, Chess.com', 'Finished games.');
    out('tables', 418, 'Tablebase server', 'Endgame files.');
    s.box('browser', 440, 100, 250, { title: 'The web browser', body: 'Of the system.', kind: 'out', h: 74, vpad: 8 });
    s.box('window', 440, 206, 250, { title: 'The window', body: 'A web view with the app’s own pages and nothing else.', h: 92, vpad: 8 });
    s.box('pgn', 440, 330, 250, { title: 'A PGN file', body: 'Chosen by the player.', kind: 'out', h: 62, vpad: 7 });
    s.box('desk', 870, 126, 256, { title: 'coach-desktop', body: `${f.commands.length} commands. What comes in is checked here or below.`, kind: 'key', h: 210, vpad: 8, align: 'middle' });
    s.box('adapt', 870, 394, 256, { title: 'coach-adapters', body: 'The only code that speaks SQL and starts Stockfish.', h: 90, vpad: 8, align: 'middle' });
    s.box('fish', 1196, 240, 130, { title: 'Stockfish', body: 'A process of its own.', kind: 'out', h: 92, vpad: 8 });
    s.box('data', 1196, 394, 130, { title: 'Files', body: '`coach.db`, settings, tables', kind: 'data', h: 90, vpad: 8 });
    s.link('desk', 'adapt', { both: true });
    s.path([[440, 137], [338, 137]], { ends: ['browser', 'pages'], both: true });
    s.path([[870, 150], [690, 150]], { ends: ['desk', 'browser'] });
    s.path([[338, 243], [376, 243], [376, 190], [870, 190]], { ends: ['release', 'desk'] });
    s.path([[690, 252], [870, 252]], { ends: ['window', 'desk'], both: true, kind: 'key' });
    s.link('pgn', 'window');
    s.path([[338, 349], [390, 349], [390, 414], [870, 414]], { ends: ['sites', 'adapt'], both: true });
    s.path([[338, 455], [870, 455]], { ends: ['tables', 'adapt'] });
    s.path([[1126, 414], [1162, 414], [1162, 286], [1196, 286]], { ends: ['adapt', 'fish'], both: true });
    s.path([[1126, 455], [1196, 455]], { ends: ['adapt', 'data'], both: true });
    // a border has a letter, a note has a number
    const mark = (c, x, y) => {
      s.over.push(`<circle class="gate" cx="${x}" cy="${y}" r="11"/>`);
      s.text(x, y + 4.4, c, { size: 12.5, bold: true, anchor: 'middle' });
    };
    mark('A', 780, 252);
    mark('B', 565, 314);
    mark('C', 780, 150);
    mark('D', 420, 190);
    mark('E', 420, 414);
    mark('F', 420, 455);
    mark('G', 1162, 350);
    mark('H', 1161, 455);
    s.flag(1, 690, 206);
    s.flag(2, 1326, 394);

    s.text(60, 552, 'At each border', { bold: true, size: 14 });
    let y = s.table(
      60, 560,
      [{ w: 32, head: '', bold: true }, { w: 390, head: 'What comes across' }, { w: 604, head: 'What is checked' }, { w: 256, head: 'Where', tone: 'soft' }],
      [
        ['A', 'The name of a command and its arguments, as JSON', `There is nothing to call but the ${f.commands.length} commands. Every argument has a type. A position must be legal, moves are played through, texts are bound to the SQL and never pasted into it.`, '`main.rs`, `capabilities/`'],
        ['B', 'The text of one file', 'At most 5 MB and 2,000 games. Each game is played through by the rules of chess.', '`study.rs`'],
        ['C', 'The address of a page', 'Only game pages of the two sites, and the five places the app’s own text links to. No question marks. One argument for the system’s opener, never a shell.', '`browser.rs`, `is_site_link`'],
        ['D', 'A new version of the app', 'Its signature, with the public key that is built into the installed app.', '`tauri-plugin-updater`'],
        ['E', 'Out: the player’s name on the site, and an email address as contact. In: game texts', 'A name has 2 to 30 letters, digits, - or _. The certificate of the site. Each game as in B.', '`http.rs`, `lichess.rs`, `chesscom.rs`'],
        ['F', '145 files', 'The size and the SHA-256 of each file, from a list inside the program.', '`syzygy.rs`'],
        ['G', 'Out: a position and moves, one line of text. In: scores and lines', 'No control characters, a legal position, legal moves: no second command can be slipped in. An answer that makes no sense ends the process.', '`stockfish.rs`'],
        ['H', 'Rows, settings, tables', 'Games, puzzles and answers are read for one user. Links between tables are enforced. The settings file is written whole or not at all.', '`sqlite.rs`, `settings.rs`'],
      ],
      { gap: 4.6 },
    );
    y += 40;
    s.text(60, y, 'What the window may load', { bold: true, size: 14 });
    s.table(
      60, y + 8,
      [{ w: 130, head: '' }, { w: 268, head: 'From' }],
      [
        ['Pages, code, fonts', 'the app itself'],
        ['Pictures', 'the app itself, or part of the page'],
        ['Connections', 'only its own commands'],
        ['HTML from data', 'none: names and texts are shown as text'],
      ],
      { gap: 4.6 },
    );
    s.text(500, y, 'What leaves the computer', { bold: true, size: 14 });
    s.table(
      500, y + 8,
      [{ w: 180, head: 'When the player asks to' }, { w: 224, head: 'this is sent' }],
      [
        ['fetch games', 'name and email address, to that site'],
        ['check for updates', 'a request to the release page'],
        ['download the tables', 'the names of the files'],
        ['anything else', '**nothing**: no account, no statistics'],
      ],
      { gap: 4.6 },
    );
    s.flag(3, 904, y - 5);
    s.text(944, y, 'What the code is made of', { bold: true, size: 14 });
    s.table(
      944, y + 8,
      [{ w: 134, head: 'Check' }, { w: 264, head: 'It fails when' }],
      [
        ['`unsafe_code`', 'our own code goes round Rust’s rules'],
        ['`cargo deny`', 'a library has a known hole, an unknown source or a licence off the list. Two warnings are let through, with the reason beside them'],
        ['`gitleaks`', 'a key or a password is in the code'],
      ],
      { gap: 4.6 },
    );
  },
  notes: [
    'The window has no right to files, to the shell or to new windows; coach-desktop opens the Explore windows itself. A mistake in a page can therefore do no more than the commands allow.',
    'The files are not encrypted. Whoever can read the files of this account on the computer can read them too.',
    'A test (`tests/offline.rs`) fails if the code for analysis or puzzles names anything that could speak HTTP.',
  ],
  files: ['crates/coach-desktop/tauri.conf.json, capabilities/default.json', 'crates/coach-desktop/src/browser.rs, main.rs, settings.rs, tests/offline.rs', 'crates/coach-api/src/lib.rs (`is_game_link`, `is_site_link`)', 'crates/coach-adapters/src/stockfish.rs, http.rs, syzygy.rs, sqlite.rs', 'crates/coach-core/src/study.rs', 'deny.toml'],
};

const tests = {
  title: 'How it is tested',
  kind: 'Tests and gates',
  asks: 'What has to be green before a change goes in, and who checks the checkers?',
  h: 1200,
  draw(s, facts) {
    const n = (c) => facts.crates[c].test_count.toLocaleString('en-US');
    s.text(60, 72, 'The layers of tests, from the inside out', { bold: true, size: 14 });
    s.table(
      60, 80,
      [{ w: 178, head: 'Part', bold: true }, { w: 62, head: 'Tests', anchor: 'end' }, { w: 402, head: 'What stands in for the outside world' }],
      [
        ['coach-core', n('coach-core'), 'Everything: fakes in memory, dates and seeds handed in'],
        ['coach-api', n('coach-api'), 'Nothing is needed: shapes only'],
        ['coach-adapters', n('coach-adapters'), 'Recorded answers of the sites, a scripted engine, a real SQLite'],
        ['coach-desktop', n('coach-desktop'), 'The fakes, a scripted engine, local servers, a real SQLite'],
        ['coach-cli', n('coach-cli'), 'The same; its files lie in a temporary folder'],
        ['xtask', String(facts.other_tests.xtask), 'Small made-up projects with one fault each'],
        ['Screens, one by one', String(facts.other_tests.ui), 'A simulated page and a fake of coach-desktop (Vitest)'],
        ['Screens in a browser', String(facts.other_tests.e2e), 'Chromium and WebKit, the same fake (Playwright)'],
        ['The real app', '1 run', 'Recorded answers of the sites. Stockfish, database and window are real'],
      ],
      { gap: 4.4 },
    );
    s.flag(1, 702, 66);

    // the contract suites
    s.text(752, 72, 'One suite for each port, for the fake and for the real thing', { bold: true, size: 14 });
    s.table(
      752, 80,
      [{ w: 104, head: 'Port', mono: true }, { w: 130, head: 'Fake', mono: true }, { w: 220, head: 'Real' }, { w: 136, head: 'With a fault built in' }],
      [
        ['Store', 'FakeStore', 'SQLite, in a file and in memory', 'must fail'],
        ['Engine', 'FakeEngine', 'Stockfish, by `make check-live`', 'must fail'],
        ['GameSource', 'FakeSource', 'Lichess, Chess.com, recorded', 'must fail'],
        ['Tablebase', 'FakeTablebase', 'Endgame files', 'must fail'],
        ['LlmClient', 'FakeLlm', 'none', 'must fail'],
      ],
      { gap: 4.4 },
    );
    s.text(752, 262, 'The fake has to pass the same suite as the real one, so a test that uses the fake says something about the app. And `contracts_bite.rs` runs every suite on copies with one fault on purpose: a suite that lets one through is itself broken.', { size: 12.5, tone: 'soft', max: 590 });
    s.flag(2, 1342, 66);

    // the gates
    const y0 = 392;
    const chain = (y, w, gap, x0, names, kind) => names.map(([title, body], i) => {
      const id = `g${y}-${i}`;
      s.box(id, x0 + i * (w + gap), y, w, { title, body, h: 58, vpad: 6, pad: 8, titleSize: 12.5, size: 11.5, align: 'middle', shape: 'pill', kind: kind ?? 'own' });
      if (i) s.link(`g${y}-${i - 1}`, id);
      return id;
    });
    s.group(58, y0, 1284, 176, '`make check`: the fast one, for every change');
    chain(y0 + 30, 158, 26, 76, [['Build the UI', 'it is put inside the app'], ['Format', '`cargo fmt`'], ['Lints', 'a warning is an error'], ['All Rust tests', 'offline'], ['Libraries', '`cargo deny`'], ['Secrets', '`gitleaks`'], ['Layers', 'sheet 4 holds']]);
    chain(y0 + 104, 158, 26, 76, [['Stubs', 'nothing half done'], ['Types', 'Rust = TypeScript'], ['UI lint', 'ESLint'], ['UI types', '`tsc`'], ['UI tests', 'Vitest']]);
    s.path([[1259, y0 + 88], [1259, y0 + 96], [155, y0 + 96], [155, y0 + 104]], { ends: [`g${y0 + 30}-6`, `g${y0 + 104}-0`] });
    s.group(58, y0 + 192, 1284, 102, '`make gate`: before a change is merged. The same, and then');
    chain(y0 + 222, 214, 38, 76, [['Coverage', 'coach-core 90%, all Rust 80%'], ['Mutants', 'coach-core lines that changed'], ['Size', 'UI code under 300 KB, zipped'], ['Screens', 'two browsers, pictures compared'], ['The real app', 'its window, on a virtual display']], 'key');
    s.flag(3, 542, y0 + 222);

    // by hand and on the server
    const y1 = y0 + 326;
    s.text(60, y1, 'By hand, with the network', { bold: true, size: 14 });
    s.table(
      60, y1 + 8,
      [{ w: 170, head: 'Command', mono: true }, { w: 420, head: 'What it does' }],
      [
        ['make check-live', `${facts.other_tests.live} tests with the real Stockfish, the real sites or a copy of real data`],
        ['make oracle', 'Every kind of chess number against the outside (below). Half an hour'],
        ['make review-pack', 'A page with real cases of each kind, for a person to read'],
      ],
      { gap: 4.4 },
    );
    s.text(712, y1, 'On GitHub', { bold: true, size: 14 });
    s.table(
      712, y1 + 8,
      [{ w: 96, head: 'Job', bold: true }, { w: 534, head: 'What it does' }],
      [
        ['check', 'For every change: `make check`, coverage, size, and the screens in both browsers. The pictures are not compared, because fonts differ from machine to machine'],
        ['installers', 'After a tag: builds each installer, installs it and runs the app (sheet 25)'],
      ],
      { gap: 4.4 },
    );

    // outside references
    const y2 = y1 + 156;
    s.text(60, y2, 'Checked against numbers from outside, or against a second program (`make oracle`, 3 December 2026)', { bold: true, size: 14 });
    const half = (x, rows) => s.table(x, y2 + 8, [{ w: 290, head: 'What the app says' }, { w: 148, head: 'Compared with', tone: 'soft' }, { w: 182, head: 'Agrees', anchor: 'end', bold: true }], rows, { gap: 3.8 });
    half(60, [
      ['Legal moves (805 million paths)', 'published counts', '38 of 38'],
      ['Who wins a trade', 'a second search', '414,769 of 414,769'],
      ['Squares covered', 'a second board', '2,560,000 of 2,560,000'],
      ['Scores read from the engine', 'plain Stockfish', '500 of 500'],
      ['Hint: the winning move', 'Lichess puzzles', '989 of 1,000'],
      ['Threats: the arrow', 'Lichess puzzles', '985 of 1,000'],
      ['Puzzle answers', 'Lichess puzzles', '1,349 of 1,349'],
    ]);
    half(722, [
      ['Chance to win, rebuilt from Lichess’s scores', 'its own judgements', '515 of 515'],
      ['Accuracy formula, within 0.6', 'Lichess', '100 of 100'],
      ['Grades, the same or one step off', 'Lichess', '3,634 of 3,692'],
      ['Endgames with tables', 'Lichess tablebase', '500 of 500'],
      ['Endgames without, 6 or 7 pieces', 'Lichess tablebase', '99 of 100'],
      ['Why a better move is better', 'a second board', '2,162 of 2,162'],
      ['Only one good move', 'plain Stockfish', '197 of 200'],
    ]);
  },
  notes: [
    'All of these run without a network. A test that needs one is marked `#[ignore = "live: …"]` and runs only by hand.',
    'The suites are in `coach-core/src/testing/`. A new adapter is finished when it passes the suite of its port.',
    '`cargo mutants` changes one thing in the code, such as < into <=, and runs the tests. If they stay green, a test is missing.',
  ],
  files: ['Makefile', 'xtask/src/', 'crates/coach-core/src/testing/, tests/contracts_bite.rs', 'ui/e2e/, ui/e2e-desktop/', '.github/workflows/ci.yml', 'docs/evidence/oracle-report.md'],
};

/** One part of a bar that shows what something is made of; the label stands under it. */
const share = (s, x, y, w, name, size, tone) => {
  s.shapes.push(`<rect class="${tone}" x="${x}" y="${y}" width="${w - 2}" height="16" rx="2"/>`);
  if (name) s.text(x, y + 34, `**${size}**  ${name}`, { size: 12, max: w + 40 });
};

const release = {
  title: 'From the code to an installed app',
  kind: 'Build and release',
  asks: 'How does a change reach a player, what is in the package, and what proves that it is the real one?',
  h: 1235,
  draw(s) {
    // a tag becomes a release
    s.group(58, 58, 196, 270, 'A maintainer');
    s.person('m', 156, 92, 'Maintainer');
    s.box('tag', 74, 196, 164, { title: 'Sets a tag', body: '`v1.0.0`, or `v1.0.0-rc.1` for a trial.', h: 92, vpad: 8 });
    s.path([[156, 179], [156, 196]], { ends: ['m', 'tag'] });
    s.group(290, 58, 776, 270, 'GitHub: these steps for Linux, then the same for Windows', { note: '`release.yml`, on clean machines' });
    const step = (i, title, body, o = {}) => s.box(`r${i}`, 306 + ((i - 1) % 4) * 190, i < 5 ? 108 : 226, 174, { title: `${i}  ${title}`, body, h: 84, vpad: 8, shape: 'pill', align: 'middle', titleSize: 13, size: 12, ...o });
    step(1, 'Build the screens', 'They go inside the program.');
    step(2, 'Fetch Stockfish', '`sf_19`; its SHA-256 must match.');
    step(3, 'Add the public key', 'No key: the run stops.');
    step(4, 'Build and pack', 'Installers, and signed files for updates.', { kind: 'key' });
    step(5, 'Look for the key', 'The placeholder must be gone.');
    step(6, 'Print the sizes', 'Beside the target of 60 MB.');
    step(7, 'Install it', 'As a player would.');
    step(8, 'Run it', '`--smoke-test` must say `"ok":true`.', { kind: 'key' });
    for (const [a, b] of [[1, 2], [2, 3], [3, 4], [5, 6], [6, 7], [7, 8]]) s.link(`r${a}`, `r${b}`);
    s.path([[963, 192], [963, 209], [393, 209], [393, 226]], { ends: ['r4', 'r5'] });
    s.path([[238, 242], [270, 242], [270, 150], [306, 150]], { ends: ['tag', 'r1'], kind: 'key' });
    s.group(1102, 58, 240, 270, 'The release page');
    s.box('draft', 1118, 108, 208, { title: 'Draft', body: 'Installers, signatures, `latest.json`. Only the maintainers see it.', kind: 'data', h: 84, vpad: 8 });
    s.box('out', 1118, 226, 208, { title: 'Release', body: 'Anyone can download it, and the app finds it.', kind: 'key', h: 84, vpad: 8 });
    s.link('r4', 'draft');
    s.link('r8', 'out');
    s.link('draft', 'out', { label: 'by a person', dx: 4 });
    s.flag(1, 1326, 226);

    // what is in the package
    const y1 = 368;
    s.text(60, y1, 'What is in the package (Linux `.deb`: 113 MB packed, 176 MB installed)', { bold: true, size: 14 });
    const k = 1282 / 176.1;
    share(s, 60, y1 + 14, 103.2 * k, '`stockfish`, a program of its own, exactly as its makers built it', '103 MB', 'soft-fill');
    let x = 60 + 103.2 * k;
    share(s, x, y1 + 14, 35.7 * k, 'how people play (sheet 19)', '36 MB', 'hot-fill');
    x += 35.7 * k;
    share(s, x, y1 + 14, 33.8 * k, 'our code and the libraries', '34 MB', 'hot-fill');
    x += 33.8 * k;
    share(s, x, y1 + 14, 3.4 * k, '', '', 'hot-fill');
    s.path([[60 + 103.2 * k + 1, y1 + 66], [60 + 103.2 * k + 1, y1 + 72], [1340, y1 + 72], [1340, y1 + 66]], { ends: [], head: '' });
    s.text((60 + 103.2 * k + 1342) / 2, y1 + 90, '`coach-desktop`, one program', { size: 12, tone: 'soft', anchor: 'middle' });
    s.text(60, y1 + 70, 'The last 3 MB of the program are the screens with their pictures and fonts, 149 openings with their moves and how often they are played, 6,049 practice puzzles, the bot that ships, and the list of the endgame files. Beside the two programs lie the licences.', { size: 12.5, tone: 'soft', max: 700 });
    s.flag(2, 1342, y1 - 5);

    // the smoke test
    const y2 = 512;
    s.text(60, y2, 'The smoke test: does this package work on a machine that has never seen the code?', { bold: true, size: 14 });
    const small = (id, x0, w, title, body, o = {}) => s.box(id, x0, y2 + 14, w, { title, body, h: 62, vpad: 7, shape: 'pill', align: 'middle', titleSize: 13, size: 12, ...o });
    small('s1', 60, 226, 'New, empty database', 'in a temporary folder');
    small('s2', 324, 226, 'Import one game', 'it is built into the program');
    small('s3', 588, 260, 'Analyse 4 positions', 'depth 8, with the Stockfish beside it');
    small('s4', 886, 226, 'Print one line', '`{"ok":true, …}`, or the reason', { kind: 'key' });
    s.link('s1', 's2');
    s.link('s2', 's3');
    s.link('s3', 's4');
    s.text(1140, y2 + 34, 'No window is opened, so it runs on a machine without a screen.', { size: 12.5, tone: 'soft', max: 200 });

    // an update
    const y3 = 632;
    s.text(60, y3, 'An update, on the player’s computer', { bold: true, size: 14 });
    const up = (id, x0, w, title, body, o = {}) => s.box(id, x0, y3 + 14, w, { title, body, h: 84, vpad: 8, titleSize: 13, size: 12, align: 'middle', ...o });
    up('u1', 60, 176, 'Check for updates', 'A button in Settings. The app never looks by itself.');
    up('u2', 268, 160, 'Newer?', 'by `latest.json`', { shape: 'ask' });
    up('u3', 494, 176, 'Install and restart', 'Another button. Now the file is downloaded.');
    up('u4', 702, 176, 'Signature right?', 'by the public key', { shape: 'ask' });
    up('u5', 944, 160, 'Replace', 'the program and its Stockfish');
    up('u6', 1136, 206, 'Start again', 'Migrations bring the database up to date.', { kind: 'key' });
    s.link('u1', 'u2');
    s.link('u2', 'u3', { label: 'yes' });
    s.link('u3', 'u4');
    s.link('u4', 'u5', { label: 'yes' });
    s.link('u5', 'u6');
    s.box('n1', 246, y3 + 128, 204, { body: 'You have the newest version.', h: 34, vpad: 7, size: 12, align: 'middle', kind: 'quiet' });
    s.box('n2', 676, y3 + 128, 228, { body: 'An error. The old version stays.', h: 34, vpad: 7, size: 12, align: 'middle', kind: 'stop' });
    s.link('u2', 'n1', { label: 'no' });
    s.link('u4', 'n2', { label: 'no', kind: 'stop' });
    s.text(944, y3 + 138, 'Games, settings and endgame files lie in the data folder, which an update does not touch (sheet 2).', { size: 12.5, tone: 'soft', max: 396 });

    // from the source, and the keys
    const y4 = 840;
    s.text(60, y4, 'From a fresh copy of the code', { bold: true, size: 14 });
    s.table(
      60, y4 + 8,
      [{ w: 300, head: 'Command', mono: true }, { w: 316, head: 'What it does' }],
      [
        ['pnpm install --frozen-lockfile', 'The libraries of the screens, in the exact versions of the lock file'],
        ['make stockfish', 'The same Stockfish as in the package, into `vendor/`'],
        ['make dev-desktop', 'Opens the app. A change to a screen shows at once'],
        ['make check', 'Everything of sheet 24 that is fast'],
      ],
      { gap: 4.4 },
    );
    s.flag(3, 676, y4 - 5);
    s.table(
      60, y4 + 172,
      [{ w: 160, head: 'Needed', bold: true }, { w: 456, head: '' }],
      [
        ['Always', 'Rust 1.91 or newer, Node 24, pnpm'],
        ['On Linux', 'The development packages of WebKitGTK 4.1, GTK 3, libsoup 3 and librsvg'],
        ['For `make check`', '`cargo-deny` and `gitleaks`'],
      ],
      { gap: 4.4 },
    );
    s.text(720, y4, 'The keys', { bold: true, size: 14 });
    const below = s.table(
      720, y4 + 8,
      [{ w: 128, head: 'Key', bold: true }, { w: 192, head: 'Where it is' }, { w: 302, head: 'What it is for' }],
      [
        ['Private key', 'A secret of the repository, and a copy with the maintainer', 'Signs the update files. If it is lost, installed apps cannot be updated any more'],
        ['Its password', 'A secret of the repository', 'Opens the private key'],
        ['Public key', 'A variable of the repository, and then every app', 'Checks an update. Everyone may know it'],
        ['`GITHUB_TOKEN`', 'Made by GitHub for one run', 'Lets the run write the draft'],
      ],
      { gap: 4.4 },
    );
    s.text(720, below + 26, 'None of them is in the code. In the code, `tauri.conf.json` has a placeholder for the public key; step 5 makes sure that it does not ship.', { size: 12.5, tone: 'soft', max: 620 });
  },
  notes: [
    'The draft exists from step 4 on, also when a later step fails. So a person publishes it only when both runs are green.',
    'Sizes of the newest local build. The target of 60 MB is missed: Stockfish alone is 103 MB, because its neural networks are inside. The Windows package has no paid certificate, so Windows warns before it runs.',
    'Set `COACH_DATA_DIR` to another folder first. Without it the app from the code opens the same data as the installed app.',
  ],
  files: ['.github/workflows/release.yml', 'scripts/get-stockfish.sh, dev-desktop.sh', 'crates/coach-desktop/tauri.conf.json, tauri.release.conf.json', 'crates/coach-desktop/src/main.rs (`check_update`, `install_update`), smoke.rs', 'docs/release.md, Makefile, Cargo.toml'],
};

// feature, screens, commands, files of coach-desktop, modules of coach-core, tables, tests to begin with
const TRACE = [
  ['Games', [
    ['Fetch games from the sites', 'FetchGames Welcome', 'start_import', 'commands', 'sync pgn details', 'games plies sync_state deleted_games', 'core/sync adapters/sources ui/FetchGames'],
    ['Open a PGN file', 'ImportFile', 'import_pgn_file', 'commands', 'study pgn', 'games plies', 'core/study_import desktop/commands ui/ImportFile'],
    ['Analyse in the background', 'QueueLine', 'queue_status analyse_more start_analysis', 'queue commands', 'queue analysis', 'ply_evals move_facts game_stats', 'core/queue core/analysis desktop/queue'],
    ['Search games', 'SearchBar FilterPanel', 'search_games search_facets', 'commands', 'search', 'games game_stats', 'ui/SearchBar ui/FilterPanel e2e/search'],
    ['Search moves of all games', 'Moments', 'search_moments moment_facets', 'commands', 'moments profile', 'plies ply_evals move_facts', 'desktop/screens ui/Moments e2e/moments'],
    ['Star, delete, save as PGN', 'Games Review', 'set_star delete_game save_pgn', 'commands', '', 'starred_games deleted_games', 'desktop/screens ui/Games'],
  ]],
  ['Review', [
    ['Grades and accuracy', 'Review MoveTiles ReviewSummary', 'review_game', 'commands', 'labels grades winchance', 'ply_evals game_stats', 'core/grades core/oracle_lichess ui/Review'],
    ['The coach card', 'ReviewCard ReviewWhy CardAbout', 'review_game can_take', 'commands', 'explain because why bait', 'ply_evals move_facts', 'core/oracle_why ui/cardFacts e2e/review-card'],
    ['Move map, Square control', 'MoveMapLayer squareControl', 'move_map square_control', 'state play', 'movemap control', 'move_maps', 'core/oracle_counting ui/MoveMap ui/SquareControl'],
    ['Try moves in a window', 'Explore', 'open_explore explore_steps', 'explore state', 'grades movemap', '', 'ui/Explore e2e/explore'],
  ]],
  ['Play', [
    ['Play a game', 'PlaySetup PlayGame clocks', 'play_new play_move play_undo play_save', 'play', 'play clock book stuck', 'live_game games engine_games', 'desktop/queue ui/Play ui/Clock e2e/play'],
    ['The bot’s move', 'PlayGame', 'play_engine_move', 'play human', 'levels human2 book', 'live_game human2_profiles', 'core/pick1 core/finish core/levels'],
    ['Make a bot', 'PlaySetup', 'human_remake human_status', 'human', 'human2 human', 'human2_profiles human_searches', 'core/human2 core/speed_bots desktop/queue'],
    ['Help in a game', 'usePlayHelpers PlayGame assist', 'play_hint play_threats play_card', 'play', 'assist', 'live_game', 'core/oracle_engine ui/PlayBoard'],
  ]],
  ['Puzzles', [
    ['Puzzles from own games', 'PuzzleHub PuzzleSolve', 'list_puzzles get_puzzle answer_puzzle', 'commands', 'puzzles variants review', 'puzzles puzzle_looks puzzle_tries puzzle_answers reviews', 'core/puzzles core/variants ui/Puzzles'],
    ['Practice with Lichess puzzles', 'Practice', 'practice_hub practice_next answer_practice', 'practice', 'outside', 'outside_answers outside_level', 'core/outside ui/Practice e2e/practice'],
    ['Endgame drills', 'Drills DrillCard', 'drills_list drill_start drill_back', 'drills play', 'endgames endgame_plan review', 'endgame_attempts live_game reviews', 'desktop/queue ui/DrillCard e2e/drill-card'],
  ]],
  ['Openings', [
    ['Openings and the tree', 'Openings OpeningTree', 'opening_families opening_page opening_tree', 'commands', 'opening_pages openings tree', 'games plies', 'desktop/openings_page desktop/openings_tree ui/Openings'],
    ['Lessons and drills', 'Learn OpeningDrill', 'lesson finish_lesson drill_line answer_drill', 'commands', 'learn opening_drills review', 'reviews puzzle_answers', 'desktop/opening_drills ui/Learn ui/OpeningDrill'],
  ]],
  ['Overview', [
    ['Today', 'Welcome Today', 'today_page', 'commands', 'today profile puzzles', 'day_puzzles reviews reviewed_games', 'desktop/screens ui/Today e2e/today'],
    ['Progress', 'Progress ProgressChart', 'progress_page', 'commands', 'progress progress_chart profile', 'ply_evals move_facts puzzle_tries', 'desktop/screens ui/Progress e2e/progress'],
  ]],
  ['The app', [
    ['Settings', 'Settings', 'get_settings save_settings', 'settings state', 'config', '', 'desktop/state ui/Settings'],
    ['Endgame files', 'Tablebases', 'tablebase_status tablebase_download', 'tables', 'endgames', '', 'adapters/syzygy ui/Tablebases'],
    ['Updates', 'Settings', 'check_update install_update', 'main', '', '', 'desktop/release ui/Settings'],
  ]],
];

const trace = {
  title: 'Where to find it',
  kind: 'Trace table',
  asks: 'I want to change one thing: which screen, commands, rules, tables and tests belong to it?',
  h: 1360,
  draw(s, f) {
    // a name that is not in the code stops the build
    const known = {
      1: new Set(f.files.screens.map((n) => n.replace(/\.tsx?$/, ''))),
      2: new Set(f.commands.map((c) => c.name)),
      3: new Set(f.files.desktop.map((n) => n.replace('.rs', ''))),
      4: new Set(Object.keys(f.modules)),
      5: new Set(f.tables.map((x) => x.name)),
      6: new Set([
        ...['core/', 'adapters/', 'desktop/'].flatMap((d) => f.files[d].map((n) => d + n.replace('.rs', ''))),
        ...f.files.ui.map((n) => `ui/${n.replace(/\.test\.tsx?$/, '')}`),
        ...f.files.e2e.map((n) => `e2e/${n.replace('.spec.ts', '')}`),
      ]),
    };
    const list = (text) => text.split(' ').filter(Boolean);
    for (const [, rows] of TRACE)
      for (const row of rows) for (const i of [1, 2, 3, 4, 5, 6]) for (const n of list(row[i])) if (!known[i].has(n)) s.problems.push(`sheet 26: "${n}" (${row[0]}) is not in the code`);
    const cols = [150, 176, 236, 96, 198, 206, 222];
    const heads = ['', 'Screen', 'Commands', 'coach-desktop', 'Rules in coach-core', 'Tables', 'Tests to begin with'];
    const places = ['', '`ui/src/screens/`', '`main.rs`', '`src/`', '`src/`', 'sheet 10', 'see below'];
    let x = 60;
    heads.forEach((h, i) => {
      if (i) {
        s.text(x + 8, 70, h, { bold: true, size: 12.5 });
        s.text(x + 8, 86, places[i], { size: 11, tone: 'soft' });
      }
      x += cols[i];
    });
    let y = 96;
    for (const [name, rows] of TRACE) {
      s.text(68, y + 14, name, { bold: true, size: 13, tone: 'hot' });
      s.under.push(`<path class="rule top" d="M60 ${y + 21}h1284"/>`);
      y = s.table(
        60, y + 21,
        cols.map((w, i) => ({ w, bold: !i })),
        rows.map((row) => row.map((cell, i) => (i ? list(cell).map((n) => `\`${n}\``).join(', ') : cell))),
        { size: 11.6, gap: 3.8 },
      ) + 8;
    }
    s.flag(1, 1284, 66);
    s.flag(2, 984, 66);
  },
  notes: [
    '`core/`, `desktop/` and `adapters/` are the folders `crates/coach-…/tests/`; `ui/` means `ui/src/screens/*.test.tsx`; `e2e/` means `ui/e2e/*.spec.ts`. Most rules also have tests at the end of their own file.',
    'Only the tables that matter most to the feature. Which command reads what is in `crates/coach-core/src/ports.rs`; the settings are in a file, not in a table.',
  ],
  files: ['ui/src/screens/', 'crates/coach-desktop/src/', 'crates/coach-core/src/', 'crates/*/tests/, ui/e2e/'],
};

export const sheets = [together, faults, trust, tests, release, trace];
