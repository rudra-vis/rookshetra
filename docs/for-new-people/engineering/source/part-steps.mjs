// Sheets 12 to 17: what happens, step by step.

const fetching = {
  title: 'Fetching new games',
  kind: 'Sequence',
  asks: 'What happens between the click on Fetch new games and the first new row?',
  h: 1040,
  draw(s) {
    const at = [
      { id: 'screen', x: 130, w: 144, title: 'Screen', tag: 'Today or Games' },
      { id: 'job', x: 364, w: 164, title: 'import_job', tag: 'coach-desktop' },
      { id: 'core', x: 612, w: 164, title: 'sync_source', tag: 'coach-core' },
      { id: 'source', x: 850, w: 164, title: 'Game source', tag: 'coach-adapters' },
      { id: 'site', x: 1074, w: 144, title: 'Game site', tag: 'the internet', kind: 'out' },
      { id: 'store', x: 1264, w: 140, title: 'Store', tag: 'coach.db', kind: 'data' },
    ];
    const end = s.seq(
      at,
      [
        ['screen', 'job', '`start_import`', { flag: 1 }],
        { back: ['job', 'screen', 'ok, at once'] },
        { self: ['job', 'Reads the settings. No name: `no_username`. No email address: `no_contact_email`.'], lw: 300 },
        {
          frame: 'for each site',
          text: 'with a name in Settings: Lichess first, then Chess.com',
          span: ['job', 'store'],
          left: 56,
          right: 72,
          steps: [
            ['job', 'core', 'bring in what is new'],
            ['core', 'store', '`sync_state`: how far was this name read?', { lw: 300 }],
            { back: ['store', 'core', 'the time of its newest game, or nothing'], },
            ['core', 'source', '`fetch_since`: that time, less one second'],
            ['source', 'site', 'HTTPS, one at a time', { flag: 2 }],
            { back: ['site', 'source', 'game texts (PGN)'] },
            { back: ['source', 'core', 'games, oldest first'] },
            {
              frame: 'for each game',
              span: ['core', 'store'],
              left: 40,
              right: 56,
              steps: [
                { self: ['core', 'Plays the text through. Not normal chess, too short or not readable: skipped, with the reason.'], lw: 420, flag: 3 },
                ['core', 'store', '`save_game`: the game and its half-moves in one step', { lw: 420 }],
                { back: ['core', 'screen', 'event: Saving, 12 of 40'], },
              ],
            },
            ['core', 'store', '`set_sync_state`: the mark moves, last of all', { flag: 4, lw: 420 }],
          ],
        },
        { back: ['job', 'screen', 'event: Finished, with the counts, or Failed'] },
        { self: ['job', 'Lets go of the import slot, then wakes the analysis queue (sheet 13).'], lw: 420 },
      ],
      { y: 58, gap: 16 },
    );
    const y = end + 40;
    s.text(60, y, 'How each site is asked', { bold: true, size: 14 });
    s.table(
      60, y + 8,
      [{ w: 150, head: '', bold: true }, { w: 560, head: 'Lichess' }, { w: 572, head: 'Chess.com' }],
      [
        ['Requests', 'One list: `GET /api/games/user/{name}` with `since`, oldest first', 'The list of months, then one file for each month from that day on'],
        ['One part fails', 'The whole site counts as failed; nothing before it is lost', 'A month that is missing or broken is left out, with a warning in the log'],
        ['Too many requests', 'Answer 429: waits as long as the site says (at most 5 minutes) or one minute, asks once more, then stops with `rate_limited`', 'The same'],
      ],
    );
  },
  notes: [
    'Only one import runs at a time. A second click is answered with `import_running`.',
    'The email address goes along in the `User-Agent`. Connecting and reading may take 30 seconds each. A site that fails does not stop the other one; the summary names it.',
    'A game that is already there, or that the player deleted, changes nothing. Both are found by the site’s own number of the game.',
    'If the program stops in the middle, the mark is still at the old place: the next import asks for the same games again, and the saved ones change nothing.',
  ],
  files: ['crates/coach-core/src/sync.rs', 'crates/coach-desktop/src/state.rs (`import_job`), commands.rs (`run_import`)', 'crates/coach-adapters/src/lichess.rs, chesscom.rs, http.rs'],
};

const analysing = {
  title: 'Analysing in the background',
  kind: 'States and activity',
  asks: 'Which game is analysed next, what is done with it, and what can hold the queue up?',
  h: 1130,
  draw(s) {
    s.group(58, 58, 520, 470, 'The queue, seen from outside');
    s.dot('start', 318, 100);
    s.text(336, 104, 'the app opens', { size: 12.5, label: true });
    s.box('Running', 78, 142, 480, { title: 'Running', body: 'Goes through the games, one position at a time.', kind: 'key', shape: 'pill', h: 72, align: 'middle' });
    const state = (id, x, title, body) => s.box(id, x, 388, 152, { title, body, shape: 'pill', h: 96, align: 'middle' });
    state('Idle', 78, 'Idle', 'Every game in the window is done.');
    state('Paused', 242, 'Paused', 'Until Resume, or until the app starts again.');
    state('NoEngine', 406, 'No engine', 'Stockfish is missing or does not start.');
    s.link('start', 'Running', { ob: 0.5 });
    const pair = (id, away, back) => {
      const r = s.rects.get(id);
      s.path([[r.x + 16, 214], [r.x + 16, 388]], { label: away, lw: 52, t: 0.3, ends: ['Running', id] });
      s.path([[r.x + 92, 388], [r.x + 92, 214]], { label: back, lw: 52, t: 0.3, ends: ['Running', id] });
    };
    pair('Idle', 'no game left', 'a new or a saved game');
    pair('Paused', 'Pause', 'Resume');
    pair('NoEngine', 'cannot start it', 'Try again');
    s.flag(1, 558, 142);
    s.flag(2, 394, 388);

    s.text(60, 566, 'Which game is next', { bold: true, size: 14 });
    s.table(
      60, 574,
      [{ w: 34, head: '' }, { w: 200, head: 'Games', bold: true }, { w: 284, head: 'Which of them' }],
      [
        ['1', 'The player’s own', 'Newest first, only the newest 100. Settings can say 10, 50, 200 or all; Analyse more adds as many again.'],
        ['2', 'From opened files', 'All, once no own game is waiting'],
        ['3', 'Against the bots', 'All, once nothing else is waiting'],
      ],
    );
    s.text(60, 748, 'How long is left', { bold: true, size: 14 });
    s.text(60, 768, 'Positions left, times the seconds one position took so far. Pauses are not counted. Measured on the author’s laptop: 27 seconds for a game at depth 16.', { size: 12.5, tone: 'soft', max: 516 });
    s.text(60, 832, 'What two searches never do', { bold: true, size: 14 });
    s.text(60, 852, 'Work on the same game. Whoever starts a game claims it first: the queue, or the Analyse button of a review. The claim ends by itself, also after an error.', { size: 12.5, tone: 'soft', max: 516 });

    s.group(612, 58, 730, 950, 'One game');
    const x = 640;
    const w = 280;
    s.box('claim', x, 92, w, { title: '1 Claim it, write the positions down', body: 'A game with n half-moves has n + 1 positions.', shape: 'pill', align: 'middle' });
    s.box('may', x, 204, w, { title: 'May I go on?', body: 'Asked before every single search.', shape: 'ask', align: 'middle', h: 72 });
    s.box('wait', 1044, 184, 276, { title: 'Wait', body: 'While paused, or while a bot is thinking.', shape: 'pill', align: 'middle', h: 62 });
    s.box('leave', 1044, 258, 276, { title: 'Stop, begin again', body: 'The depth in Settings has changed.', shape: 'pill', align: 'middle', h: 62 });
    s.box('has', x, 334, w, { title: 'Is there a good row already?', body: 'As deep as asked for, with a runner-up.', shape: 'ask', align: 'middle', h: 72 });
    s.box('reuse', 1044, 339, 276, { title: 'Keep it', body: 'So a stopped game goes on where it was.', shape: 'pill', align: 'middle', h: 62 });
    s.box('third', x, 464, w, { title: 'Drawn by the third repetition?', body: 'Only the last position.', shape: 'ask', align: 'middle', h: 72 });
    s.box('even', 1044, 469, 276, { title: 'Write an even score', body: 'The engine would play on.', shape: 'pill', align: 'middle', h: 62 });
    s.box('search', x, 594, w, { title: '2 Ask Stockfish', body: 'Two best lines, depth 16. From the first repeated position on, it is told all moves so far.', shape: 'pill', align: 'middle', kind: 'key', h: 88 });
    s.box('save', 1044, 594, 276, { title: '3 Save the row at once', body: 'Score, best line and runner-up go into `ply_evals`.', shape: 'pill', align: 'middle', kind: 'key', h: 88 });
    s.box('judge', x, 760, w, { title: '4 Judge all moves', body: 'Labels, grades, facts and the numbers of the game’s card. No engine needed (sheet 14).', shape: 'pill', align: 'middle', h: 88 });
    s.box('mark', 1044, 760, 276, { title: '5 Mark the game as done', body: '`analysis_version` = 2, the last write.', shape: 'pill', align: 'middle', h: 88 });
    s.box('puzzles', 1044, 904, 276, { title: '6 Look for puzzles', body: 'In this game only (sheet 16).', shape: 'pill', align: 'middle', h: 70 });
    s.box('next', x, 904, w, { title: 'The next game', shape: 'pill', align: 'middle', h: 70 });
    s.link('claim', 'may');
    s.path([[920, 226], [1044, 226]], { label: 'not now', ends: ['may', 'wait'] });
    s.path([[920, 262], [982, 262], [982, 289], [1044, 289]], { label: 'no', seg: 2, side: 'b', ends: ['may', 'leave'] });
    s.link('may', 'has', { label: 'yes' });
    s.link('has', 'reuse', { label: 'yes', t: 0.42 });
    s.link('has', 'third', { label: 'no' });
    s.link('third', 'even', { label: 'yes', t: 0.42 });
    s.link('third', 'search', { label: 'no' });
    s.link('search', 'save', { kind: 'key' });
    s.path([[1320, 638], [1332, 638], [1332, 170], [780, 170]], { label: 'the next position', seg: 2, t: 0.78, ends: ['save', 'may', 'claim'] });
    s.path([[1320, 370], [1332, 370]], { head: '', ends: ['reuse', 'save'] });
    s.path([[1320, 500], [1332, 500]], { head: '', ends: ['even', 'save'] });
    s.path([[1182, 682], [1182, 722], [780, 722], [780, 760]], { label: 'after the last position', seg: 1, ends: ['save', 'judge'] });
    s.link('judge', 'mark');
    s.link('mark', 'puzzles');
    s.link('puzzles', 'next');
    s.flag(3, 1044, 594);
    s.flag(4, 920, 760);
  },
  notes: [
    'The windows get a new state at the start and the end of every game, and in between at most twice a second.',
    'The pause is kept in memory only: the app always starts with a running queue. A game that failed is left out for the rest of the run and gets one more try in the next one, or at once with Try again.',
    'Every row is written before the next search begins. Closing the app loses one search at most.',
    'Because the version is written last, a game counts as analysed only when its rows, grades, facts and card are all there.',
  ],
  files: ['crates/coach-desktop/src/queue.rs', 'crates/coach-core/src/queue.rs, analysis.rs, history.rs'],
};

const chance = (cp) => 50 + 50 * (2 / (1 + Math.exp(-0.00368208 * cp)) - 1);
const accuracy = (loss) => (loss <= 0 ? 100 : Math.min(100, Math.max(0, 103.1668 * Math.exp(-0.04354 * loss) - 3.1669)));

/** A plain line chart: a frame, a few marks on each axis, one curve. */
function curve(s, x, y, w, h, { from, to, fn, xs, ys, low = 0, high = 100, xName, yName }) {
  const px = (v) => x + ((v - from) / (to - from)) * w;
  const py = (v) => y + h - ((v - low) / (high - low)) * h;
  for (const v of ys) {
    s.under.push(`<path class="rule" d="M${x} ${py(v).toFixed(1)}h${w}"/>`);
    s.text(x - 8, py(v) + 4, String(v), { size: 11.5, tone: 'soft', anchor: 'end' });
  }
  for (const [v, name] of xs) {
    s.under.push(`<path class="rule" d="M${px(v).toFixed(1)} ${y}v${h}"/>`);
    s.text(px(v), y + h + 15, name, { size: 11.5, tone: 'soft', anchor: 'middle' });
  }
  const pts = Array.from({ length: 81 }, (_, i) => from + ((to - from) * i) / 80).map((v) => `${px(v).toFixed(1)} ${py(fn(v)).toFixed(1)}`);
  s.lines.push(`<path class="l key" d="M${pts.join('L')}"/>`);
  s.text(x + w / 2, y + h + 32, xName, { size: 12, tone: 'soft', anchor: 'middle' });
  s.text(x - 30, y - 10, yName, { size: 12, tone: 'soft' });
  return { px, py };
}

const grading = {
  title: 'How a move gets its grade',
  kind: 'Decision',
  asks: 'Which rule gives a move its grade, and in which order are the rules asked?',
  h: 1190,
  draw(s) {
    const qx = 60;
    const qw = 420;
    const gx = 580;
    const gw = 150;
    const row = (id, y, h, title, body, grade, kind = 'own') => {
      s.box(id, qx, y, qw, { title, body: body || undefined, h, shape: 'ask', size: 12.5, titleSize: 13.5, pad: 22, vpad: 6 });
      if (grade) {
        s.box(`g-${id}`, gx, y + h / 2 - 17, gw, { title: grade, h: 34, shape: 'pill', align: 'middle', vpad: 6, kind });
        s.link(id, `g-${id}`, { label: 'yes', oa: 0.5, ob: 0.5, t: 0.42 });
      }
    };
    s.text(60, 70, 'The first rule that fits decides.', { bold: true, size: 14 });
    row('book', 84, 50, 'Still a move of a known opening?', '', 'Book');
    row('best', 154, 50, 'The engine’s own move?', '', null);
    row('mate', 262, 84, 'A mate let go?', 'Mate in 1 not played, or a mate in 2 or 3 lost or made 3 or more moves longer, with a chance of 50 or more left.', 'Miss');
    row('gift', 366, 84, 'A gift handed back?', 'The opponent just lost 10 or more. This move returns half of it or more, and ends at most 5 below the time before.', 'Miss');
    row('take', 470, 84, 'Material not taken?', 'The best line ends 3 or more ahead, the loss is 10 or more, nothing of one’s own is gone, and the game is open.', 'Miss');
    row('b', 574, 50, 'Loss of 20 or more?', '', 'Blunder');
    row('m', 644, 68, 'Loss of 10 or more?', 'Or: decided, 5 or more behind in material, some of it given away.', 'Mistake');
    row('i', 732, 84, 'Loss of 5 or more?', 'Or: decided and 3 or more behind. Or: a mate in 4 or more lost, or made 6 or more moves longer.', 'Inaccuracy');
    row('kept', 836, 84, 'A mate kept, or a defence held?', 'As fast as the best, or as long: Best. One move off (two in a long mate): Excellent. More: Good.', 'Best to Good');
    row('ex', 940, 50, 'Loss under 2?', '', 'Excellent');
    s.box('good', qx + 135, 1014, gw, { title: 'Good', h: 34, shape: 'pill', align: 'middle', vpad: 6 });
    const chain = ['book', 'best', 'mate', 'gift', 'take', 'b', 'm', 'i', 'kept', 'ex', 'good'];
    chain.slice(1).forEach((id, i) => s.link(chain[i], id, i === 1 ? { label: 'no' } : i === chain.length - 2 ? { label: 'no', t: 0.6 } : {}));

    // the engine's own move
    s.group(800, 58, 542, 268, 'The engine’s own move');
    s.box('bril', 822, 92, 340, { title: 'A real sacrifice?', body: 'It offers 2 or more beyond what it takes, the chance is still 50 or more, and the runner-up is 5 or more worse.', h: 84, shape: 'ask', titleSize: 13.5, pad: 22, vpad: 6 });
    s.box('great', 822, 194, 340, { title: 'The only good move?', body: 'The runner-up is 10 or more worse, and it is no recapture and no capture that wins 2 or more.', h: 84, shape: 'ask', titleSize: 13.5, pad: 22, vpad: 6 });
    const g2 = (id, y, title) => s.box(id, 1208, y, 116, { title, h: 34, shape: 'pill', align: 'middle', vpad: 6 });
    g2('g-bril', 117, 'Brilliant');
    g2('g-great', 219, 'Great');
    g2('g-best', 280, 'Best');
    s.link('bril', 'g-bril', { label: 'yes', oa: 0.5, ob: 0.5, t: 0.42 });
    s.link('great', 'g-great', { label: 'yes', oa: 0.5, ob: 0.5, t: 0.42 });
    s.link('bril', 'great');
    s.path([[992, 278], [992, 297], [1208, 297]], { label: 'no', seg: 1, t: 0.72, ends: ['great', 'g-best'] });
    s.path([[480, 179], [770, 179], [770, 134], [822, 134]], { kind: 'key', label: 'yes', seg: 0, t: 0.18, ends: ['best', 'bril'] });

    // from a score to a chance
    s.text(800, 372, 'From a score to a chance', { bold: true, size: 14 });
    const c = curve(s, 838, 412, 494, 178, {
      from: -1000, to: 1000, fn: chance, ys: [0, 25, 50, 75, 100], xs: [[-1000, '−10'], [-500, '−5'], [-300, '−3'], [0, '0'], [300, '+3'], [500, '+5'], [1000, '+10']], xName: 'Stockfish’s score, in pawns', yName: 'chance to win, 0 to 100',
    });
    for (const [cp, dx, dy, anchor] of [[0, 10, 14, 'start'], [300, 8, 16, 'start'], [500, 8, 16, 'start']]) {
      s.over.push(`<circle class="hot-fill" cx="${c.px(cp).toFixed(1)}" cy="${c.py(chance(cp)).toFixed(1)}" r="4"/>`);
      s.text(c.px(cp) + dx, c.py(chance(cp)) + dy, chance(cp).toFixed(0), { size: 12.5, bold: true, anchor });
    }
    s.text(800, 650, '`50 + 50 × (2 ÷ (1 + e^(−0.00368208 × cp)) − 1)`', { size: 12 });
    s.text(800, 670, 'cp: hundredths of a pawn. A forced mate is 100 or 0. The curve is the one Lichess uses. **Loss** is the chance before the move minus the chance after it, both seen by the player who moves. **Decided**: a chance of 90 or more, or 10 or less.', { size: 12.5, tone: 'soft', max: 540 });

    s.text(800, 752, 'From a loss to an accuracy', { bold: true, size: 14 });
    const d = curve(s, 838, 792, 494, 128, { from: 0, to: 60, fn: accuracy, ys: [0, 50, 100], xs: [[0, '0'], [5, '5'], [10, '10'], [20, '20'], [40, '40'], [60, '60']], xName: 'loss of the move, in points of chance', yName: 'accuracy of the move' });
    for (const loss of [5, 10, 20]) {
      s.over.push(`<circle class="hot-fill" cx="${d.px(loss).toFixed(1)}" cy="${d.py(accuracy(loss)).toFixed(1)}" r="4"/>`);
      s.text(d.px(loss) + 8, d.py(accuracy(loss)) - 4, accuracy(loss).toFixed(0), { size: 12.5, bold: true });
    }
    s.text(800, 980, '`103.1668 × e^(−0.04354 × loss) − 3.1669`', { size: 12 });
    s.text(800, 1000, 'Also Lichess’s numbers. A book move counts as 100. The accuracy of a game lies halfway between the ordinary mean and the harmonic mean of its moves, so one very bad move weighs more.', { size: 12.5, tone: 'soft', max: 540 });
    s.flag(1, 480, 92);
    s.flag(2, 480, 162);
    s.flag(3, 730, 582);
    s.flag(4, 1332, 402);
  },
  notes: [
    'The longest line of the opening book that the game follows from its first move. All moves inside it are Book, whatever the engine says.',
    'Then the loss is 0, even when the next search disagrees by a point or two. When the runner-up was played, its score comes from the same search too.',
    'Puzzles use a second, older scale: 10, 20 and 30 points for inaccuracy, mistake and blunder, and no label when the chance before was over 97 or under 3. It is kept beside the grade in `ply_evals.label`.',
    'Every number on this sheet is a field of `GradeThresholds`; nothing is written into the rules. Compared with Lichess on 3,692 moves of 50 public games: 3,307 on the same step, 327 one step apart, 58 further.',
  ],
  files: ['crates/coach-core/src/grades.rs (`grade_move_with_rule`)', 'crates/coach-core/src/winchance.rs (`GradeThresholds`), labels.rs, material.rs', 'docs/grades.md'],
};

const explaining = {
  title: 'Where the words on a card come from',
  kind: 'Rules',
  asks: 'How does the app say why a move was weak, without asking the engine or a language model?',
  h: 1070,
  draw(s) {
    s.group(58, 58, 250, 300, 'What is already stored');
    s.box('rows', 74, 92, 218, { title: 'Lines', tag: '`ply_evals`', body: 'The best line before the move, the line after it, the scores.', kind: 'data', h: 84, vpad: 8 });
    s.box('grade', 74, 186, 218, { title: 'Grade and its rule', tag: '`grades.rs`', body: 'Sheet 14.', kind: 'data', h: 66, vpad: 8 });
    s.box('reason', 74, 262, 218, { title: 'Reason', tag: '`move_facts`', body: 'One of nine, worked out once after the analysis.', kind: 'data', h: 84, vpad: 8 });
    s.box('explain', 392, 92, 262, { title: 'explain', tag: 'coach-core, a pure function', mono: true, kind: 'key', h: 250, body: ['**1** Where the player stood and stands, from the two scores.', '**2** Why the move was weak: the table below.', '**3** What the engine’s move does, and where its line leads.', '**4** The moves behind the words, for the small board.'] });
    s.link('rows', 'explain');
    s.link('grade', 'explain');
    s.link('reason', 'explain');
    s.group(760, 58, 582, 300, 'The card, with example moves', { kind: 'tint' });
    const line = (y, text, o = {}) => s.text(784, y, text, { size: 13.5, max: 536, ...o });
    line(104, 'Blunder: a serious error', { bold: true, size: 16 });
    line(130, 'You were better. Now you are worse.');
    line(152, 'Your chance to win: 72% → 38%');
    line(172, 'score +2.5 → −1.3', { size: 12.5, tone: 'soft' });
    line(206, '**Why:** Qe3 lets your opponent play Nc2, which forks the queen on e3 and the rook on a1.');
    line(252, '**Better:** Qd2. It attacks the knight on b4.');
    line(290, 'A click on Why or Better plays the moves on a small board.', { size: 12.5, tone: 'soft' });
    s.link('explain', { x: 760, y: 92, w: 582, h: 250 }, { kind: 'key', out: 'r', into: 'l', oa: 0.5, ob: 0.5 });
    s.flag(1, 292, 92);
    s.flag(2, 654, 92);
    s.flag(3, 1342, 58);

    s.text(60, 398, 'Why a move was weak: the first line that holds is written', { bold: true, size: 14 });
    s.table(
      60, 406,
      [{ w: 34, head: '' }, { w: 444, head: 'It holds when' }, { w: 178, head: 'It looks at', tone: 'soft' }, { w: 628, head: 'The app writes, with example moves' }],
      [
        ['A', 'The stored reason has a sentence of its own: a mate let go, a greedy capture, a piece left hanging, a threat ignored', 'the stored reason', 'Qxb7 takes the pawn on b7, but your opponent takes back with Rxb7: that costs your queen.'],
        ['B', 'Only one move was good, and this was not it', 'the stored reason', 'Nc3 misses the only good move here. Then it goes on with the first of 1 to 10.'],
        ['1', 'Their answer mates, takes, forks or threatens, and it would not after the better move', 'their first answer', 'Qe3 lets your opponent play Nc2, which forks the queen on e3 and the rook on a1.'],
        ['2', 'The move took something that only looked free', 'the line after it', 'Qxb2 takes the pawn, but then you lose a knight.'],
        ['3', 'Material is lost soon, or the better move’s line wins some soon', '6 half-moves', 'Rd1 misses Nd5, which wins a piece within 2 moves.'],
        ['4', 'The same answer comes after both moves, but what met it is no longer possible', 'their answer, and yours', 'Nd7 takes away your answer to Ng4: you no longer have Bxg4.'],
        ['5', 'The king is in check twice or more', 'their next 3 moves', 'f6 leaves your king open: 3 checks come in the next 3 moves.'],
        ['6', 'As 3, only later', '14 half-moves', 'Bg5 loses a pawn within 5 moves.'],
        ['7', 'Both moves do the same, but the better one also takes the centre', 'the two moves', 'e3 opens the way for the bishop. e4 does that too, and takes space in the centre.'],
        ['8', 'A count differs: a pawn that can chase a piece, space, cover of the centre, room, loose pieces, castling, pieces still at home', 'both positions, now and a few moves on', 'Re1 gives your pieces more room: 34 squares, against 27 after Rf2.'],
        ['9', 'Both lines win the same, but this one later', 'the two lines', 'Nxd5 wins a piece within 2 moves, Rxe4 only later.'],
        ['10', 'The better move starts three or more checks in a row', 'the better line', 'Rg1 lets their king off. Qh7+ gives 3 checks in a row and drives it out to f6.'],
        ['', 'None of these', '', 'No single reason stands out: the engine likes Nd2 better than Nc3.'],
      ],
      { gap: 4.6 },
    );
    s.text(60, 868, 'What the engine’s move does', { bold: true, size: 14 });
    s.text(60, 888, 'Also in a fixed order: it forces mate, wins material, meets a threat, makes one, keeps the score. At most two are found, and one is said. If there is none: what the move does on the board, then where its line leads, for example “Best play trades the queens”.', { size: 12.5, tone: 'soft', max: 600 });
    s.text(716, 868, 'What every sentence keeps to', { bold: true, size: 14 });
    s.text(716, 888, 'At most 20 words, no brackets, no scores. “You” and “your opponent”, or the colours in a game that is not the player’s. A move is named only when it was played or stands in a stored engine line.', { size: 12.5, tone: 'soft', max: 600 });
  },
  notes: [
    'Nothing is searched when a card is opened. That is why a review opens at once, and why the same move always gets the same words.',
    'There is no language model in the app. Every sentence is a template in `plain.rs`, filled with counted numbers and stored moves.',
    'The move map, the Explore window and the card during a game use the same functions, so they never say something else about the same move. A second, independent chess board checked 2,162 reasons for a better move; all of them held.',
  ],
  files: ['crates/coach-core/src/explain.rs, because.rs, why.rs, bait.rs', 'crates/coach-core/src/plain.rs, route.rs, show.rs', 'docs/explain.md'],
};

const training = {
  title: 'The life of a puzzle',
  kind: 'Activity and states',
  asks: 'Where does a puzzle come from, how is an answer judged, and when does it come back?',
  h: 1130,
  draw(s) {
    s.text(60, 72, 'Made from the player’s own games', { bold: true, size: 14 });
    s.table(
      60, 80,
      [{ w: 104, head: 'Kind', bold: true }, { w: 236, head: 'The position' }, { w: 240, head: 'It becomes a puzzle when' }],
      [
        ['Mistake', 'Before the player’s own mistake or blunder (the label of sheet 14, note 3)', 'the best move beats the runner-up by 15 points or more, and was not played'],
        ['Missed win', 'Before a move of the player with the grade Miss', 'the stored best move is another one. Nothing is searched.'],
        ['Punish it', 'After the player’s mistake, with the opponent to move', 'the opponent had one move 15 points or more ahead, and did not play it'],
      ],
    );
    s.text(60, 292, 'Three looks', { bold: true, size: 14 });
    s.text(60, 312, 'A mistake or a missed win can also be shown with the colours swapped, or mirrored from left to right (mirrored only when nobody can castle any more). Every new look is searched once and kept only if its answer is still right. Each time a puzzle comes back it takes the next look, so the picture alone does not give it away.', { size: 12.5, tone: 'soft', max: 576 });
    // the same small puzzle three times; capitals are White, as in a FEN
    const small = (x, y, rows, from, to, name, turn) => {
      const q = 16;
      for (let r = 0; r < 8; r++) for (let c = 0; c < 8; c++) if ((r + c) % 2) s.under.push(`<rect class="stripe" x="${x + c * q}" y="${y + r * q}" width="${q}" height="${q}"/>`);
      s.under.push(`<rect class="g" x="${x}" y="${y}" width="${8 * q}" height="${8 * q}"/>`);
      rows.forEach((row, r) => [...row].forEach((ch, c) => ch !== '.' && s.text(x + c * q + q / 2, y + r * q + 12, ch, { mono: true, size: 12, bold: ch === ch.toUpperCase(), tone: ch === ch.toUpperCase() ? '' : 'soft', anchor: 'middle' })));
      const at = ([c, r]) => [x + c * q + q / 2, y + r * q + q / 2];
      const [a, b] = [at(from), at(to)];
      const d = Math.sign(b[1] - a[1]);
      s.path([[a[0], a[1] + 9 * d], b], { kind: 'key' });
      s.text(x + 140, y + 54, name, { size: 12.5, bold: true, max: 64 });
      s.text(x + 140, y + 88, turn, { size: 12, tone: 'soft', max: 64 });
    };
    small(60, 386, ['......k.', '.....ppp', '........', '........', '........', '........', '.....PPP', '...R..K.'], [3, 7], [3, 0], 'as played', 'White: Rd8');
    small(266, 386, ['...r..k.', '.....ppp', '........', '........', '........', '........', '.....PPP', '......K.'], [3, 0], [3, 7], 'colours swapped', 'Black: Rd1');
    small(472, 386, ['.k......', 'ppp.....', '........', '........', '........', '........', 'PPP.....', '.K..R...'], [4, 7], [4, 0], 'mirrored', 'White: Re8');
    s.text(60, 548, 'Five new ones a day', { bold: true, size: 14 });
    s.text(60, 568, 'From the weakness that costs most, among those with five puzzles or more and one that was never answered. The date is the seed of the draw, and the five are written down, so they stay the same all day.', { size: 12.5, tone: 'soft', max: 576 });

    // one answer
    s.group(680, 58, 662, 496, 'One move of the solver');
    const x = 700;
    const w = 300;
    const ask = (id, y, title, body, h = 52) => s.box(id, x, y, w, { title, body, h, shape: 'ask', titleSize: 13.5, pad: 20, vpad: 6, align: 'middle' });
    ask('legal', 92, 'Is it a legal move?');
    ask('line', 166, 'Is it the move of the line?');
    ask('game', 240, 'Is it what was played in the game?', 'Only asked for a missed win.', 58);
    ask('mates', 320, 'Is it checkmate?');
    s.box('search', x, 394, w, { title: 'One search of the position after it', body: 'Same depth as the analysis.', h: 58, shape: 'pill', align: 'middle', titleSize: 13.5, vpad: 6, kind: 'key' });
    ask('close', 474, 'Within 3 points of the best?', 'For a missed mate: also as fast.', 58);
    const end = (id, y, title, body, h, kind = 'own') => s.box(id, 1122, y, 200, { title, body, h, shape: 'pill', align: 'middle', titleSize: 13.5, vpad: 6, kind });
    end('no', 92, 'Not counted', undefined, 52);
    end('right', 180, 'Right', 'The line’s own move: it goes on, or is solved. Another good move: solved.', 92, 'key');
    end('wrong', 410, 'Wrong', 'It stays on the board. The third wrong move ends it.', 92);
    s.link('legal', 'no', { oa: 0.5, ob: 0.5, label: 'no', t: 0.3 });
    s.link('legal', 'line', { label: 'yes' });
    s.path([[1000, 192], [1122, 192]], { label: 'yes', t: 0.3, ends: ['line', 'right'] });
    s.link('line', 'game', { label: 'no' });
    s.path([[1000, 269], [1040, 269], [1040, 432], [1122, 432]], { label: 'yes', seg: 0, ends: ['game', 'wrong'] });
    s.link('game', 'mates', { label: 'no' });
    s.path([[1000, 346], [1076, 346], [1076, 232], [1122, 232]], { label: 'yes', seg: 0, t: 0.28, ends: ['mates', 'right'] });
    s.link('mates', 'search', { label: 'no' });
    s.link('search', 'close');
    s.path([[1000, 490], [1122, 490]], { label: 'no', t: 0.3, ends: ['close', 'wrong'] });
    s.path([[1000, 516], [1336, 516], [1336, 226], [1322, 226]], { label: 'yes', seg: 0, t: 0.16, side: 'b', ends: ['close', 'right'] });
    s.flag(1, 1322, 180);
    s.flag(2, 1322, 410);

    // the states
    s.group(58, 628, 590, 384, 'One puzzle over the weeks');
    s.dot('born', 92, 688);
    s.box('New', 160, 660, 150, { title: 'New', body: 'Never answered.', shape: 'pill', align: 'middle', h: 58 });
    s.box('Trying', 412, 660, 214, { title: 'On the board', body: 'Every wrong move is kept at once.', shape: 'pill', align: 'middle', h: 58, kind: 'key' });
    s.box('Waiting', 412, 822, 214, { title: 'Waiting', body: 'Opened now, it is practice: the day does not move.', shape: 'pill', align: 'middle', h: 74 });
    s.box('Due', 160, 822, 150, { title: 'Due', body: 'In the reviews of Today.', shape: 'pill', align: 'middle', h: 74 });
    s.link('born', 'New', { ob: 0.5 });
    s.link('New', 'Trying', { label: 'opened' });
    s.path([[520, 718], [520, 822]], { label: 'solved, or three wrong moves', lw: 96, ends: ['Trying', 'Waiting'] });
    s.link('Waiting', 'Due', { label: 'its day is here', oa: 0.5, ob: 0.5 });
    s.path([[235, 822], [235, 770], [450, 770], [450, 718]], { label: 'opened again, in the next look', seg: 1, t: 0.46, ends: ['Due', 'Trying'] });
    s.text(80, 932, 'What each step writes', { bold: true, size: 12.5 });
    s.text(80, 952, 'Every try: a row in `puzzle_tries`. The end of a try that was due: a row in `puzzle_answers`, the new day in `reviews`, and the look it had.', { size: 12.5, tone: 'soft', max: 548 });
    s.flag(3, 626, 822);

    // when it comes back
    s.text(680, 616, 'When it comes back', { bold: true, size: 14 });
    s.table(
      680, 624,
      [{ w: 212, head: 'How it went', bold: true }, { w: 60, head: 'Quality', anchor: 'end' }, { w: 256, head: 'Next time' }, { w: 134, head: 'Ease' }],
      [
        ['Right at the first move', '5', 'in 1 day, then 6, then the last gap × ease', '+0.10'],
        ['Solved after wrong moves', '3', 'the same row of gaps', '−0.14'],
        ['Failed with the third wrong move', '1', 'tomorrow, and the row begins again', 'stays'],
      ],
    );
    s.text(680, 766, 'Right every time: days until the next one', { bold: true, size: 12.5 });
    const days = [1, 6, 16, 45, 131];
    const x0 = 700;
    const k = 620 / 199;
    let day = 0;
    s.under.push(`<path class="rule top" d="M${x0} 832H${x0 + 199 * k}"/>`);
    days.forEach((d, i) => {
      const from = x0 + day * k;
      day += d;
      const to = x0 + day * k;
      s.over.push(`<circle class="hot-fill" cx="${to.toFixed(1)}" cy="832" r="5"/>`);
      if (d > 10) {
        s.text((from + to) / 2, 820, `${d} days`, { size: 12.5, anchor: 'middle' });
      }
      if (i > 0) s.text(to, 854, `day ${day}`, { size: 12, tone: 'soft', anchor: 'middle' });
    });
    s.text(x0 - 2, 810, '1, 6', { size: 12.5 });
    s.text(680, 892, 'This is SM-2, the method behind many flash card programs. Ease starts at 2.5 and never falls under 1.3. No gap is longer than 3,650 days. The endgame drills use the same plan (won or held: quality 4, not: 1), and so do the opening lines, with quality 5, 3 or 1.', { size: 12.5, tone: 'soft', max: 640 });
    s.text(680, 966, 'Practice puzzles from Lichess are kept apart: they never come back on a day and count in none of these numbers.', { size: 12.5, tone: 'soft', max: 640 });
  },
  notes: [
    'At most three moves. The puzzle ends sooner when a move mates, or when the win is safe: the material on the board already equals that at the end of the line.',
    'A mate in N must stay a mate in N. The chance to win is 100 either way, so only the number of moves tells a slower mate apart.',
    'The review and the puzzle name the game and the half-move, so a puzzle keeps its days even when it is made again (sheet 9, note 3).',
  ],
  files: ['crates/coach-core/src/puzzles.rs (`select`, `judge`, `solver_moves`), variants.rs', 'crates/coach-core/src/review.rs (`schedule`, `answer`), today.rs', 'crates/coach-desktop/src/commands.rs (`answer_puzzle_visit`)'],
};

const playing = {
  title: 'One move in a game against a bot',
  kind: 'Sequence and states',
  asks: 'What happens between the player’s move and the bot’s answer, and which states does a game have?',
  h: 1080,
  draw(s) {
    const end = s.seq(
      [
        { id: 'screen', x: 122, w: 116, title: 'Play screen', tag: 'ui' },
        { id: 'live', x: 318, w: 150, title: 'Live game', tag: 'coach-desktop', kind: 'key' },
        { id: 'store', x: 520, w: 116, title: 'Database', tag: 'SQLite', kind: 'data' },
        { id: 'bot', x: 690, w: 130, title: 'The bot', tag: '`human2::play`' },
        { id: 'engine', x: 850, w: 110, title: 'Stockfish', tag: 'own process', kind: 'out' },
      ],
      [
        ['screen', 'live', '`play_move`'],
        { self: ['live', 'Locks the game and takes the time off the clock. Is there a game, not over, not paused, the player’s turn, a legal move?'], lw: 420 },
        ['live', 'store', 'the game with the move'],
        { self: ['live', 'Unlocks it: Undo, Resign and Pause work while the bot thinks.'], lw: 420, flag: 1 },
        { self: ['live', 'Holds the analysis queue (sheet 13).'], lw: 420 },
        ['live', 'store', 'the bot of this game?', { flag: 2 }],
        ['live', 'bot', 'all moves so far, and which were mistakes', { lw: 330 }],
        ['bot', 'engine', 'every legal move'],
        { back: ['engine', 'bot', 'a score for each'] },
        { self: ['bot', 'Draws one move (sheet 19).'], lw: 170 },
        { back: ['bot', 'live', 'the move, and whether it was a mistake'], lw: 330 },
        { self: ['live', 'Waits until a real opponent would have moved, at least half a second.'], lw: 420, flag: 3 },
        { self: ['live', 'Locks it again. Has the game changed since? Then this answer is dropped.'], lw: 420, flag: 4 },
        ['live', 'store', 'the game with both moves'],
        { back: ['live', 'screen', 'the new position'] },
      ],
      { y: 58, gap: 15 },
    );

    // states
    s.group(952, 58, 390, 506, 'The states of a game');
    s.dot('begin', 1146, 104);
    const pill = (id, x, y, w, title, body, h, kind = 'own') => s.box(id, x, y, w, { title, body, h, kind, shape: 'pill', align: 'middle', titleSize: 13.5, vpad: 6 });
    pill('on', 1050, 152, 192, 'In progress', 'Saved after every move.', 58, 'key');
    pill('paused', 1050, 286, 192, 'Paused', 'Only with a clock.', 58);
    pill('over', 1050, 408, 192, 'Over', 'Every helper is open now.', 58);
    s.link('begin', 'on', { label: '`play_new`' });
    s.path([[1100, 210], [1100, 286]], { label: 'Pause, or the window closes', side: 'l', lw: 84, ends: ['on', 'paused'] });
    s.path([[1192, 286], [1192, 210]], { label: 'Resume', ends: ['paused', 'on'] });
    s.path([[1242, 181], [1318, 181], [1318, 437], [1242, 437]], { ends: ['on', 'over'] });
    s.text(1258, 240, 'one of the ends below', { size: 12, max: 54 });
    s.path([[1050, 315], [980, 315], [980, 437], [1050, 437]], { label: 'Resign', seg: 1, ends: ['paused', 'over'] });
    s.dot('kept', 1060, 520, true);
    s.dot('gone', 1232, 520, true);
    s.path([[1060, 466], [1060, 510]], { label: 'Save', ends: ['over', 'kept'] });
    s.path([[1232, 466], [1232, 510]], { label: 'Discard', side: 'l', ends: ['over', 'gone'] });
    s.text(966, 548, 'A saved game is an ordinary game: the queue analyses it.', { size: 12, tone: 'soft', max: 366 });

    // the clock
    s.text(952, 600, 'The clock', { bold: true, size: 14 });
    s.text(952, 620, 'The clock lives in coach-desktop; the screen only shows it. It is written down every five seconds, so a crash costs five seconds at most. A game that is opened again waits, paused.', { size: 12.5, tone: 'soft', max: 388 });

    const y = Math.max(end, 676) + 34;
    s.text(60, y, 'What each help level opens', { bold: true, size: 14 });
    const on = '●';
    const names = ['Card', 'Threats', 'Undo', 'Control', 'Book', 'Eval bar', 'Hint', 'Map'];
    s.table(
      60, y + 8,
      [{ w: 104, head: 'Level', bold: true }, ...names.map((head) => ({ w: 64, head, anchor: 'middle' }))],
      [
        ['Full', ...names.map(() => on)],
        ['Coach', on, on, on, on, on, '', '', ''],
        ['Light', on, '', '', '', '', '', '', ''],
        ['None', ...names.map(() => '')],
        ['Custom'],
      ],
      { keep: 'levels' },
    );
    s.text(174, s.rects.get('levels').y + s.rects.get('levels').h - 9, 'the ones that the player ticks', { size: 12.5, tone: 'soft' });
    s.text(60, y + 196, 'The level is fixed at the player’s first move. coach-desktop refuses a helper that is not open (`helper_off`), so a second window is no way round it.', { size: 12.5, tone: 'soft', max: 600 });
    s.text(716, y, 'How a game ends', { bold: true, size: 14 });
    s.table(
      716, y + 8,
      [{ w: 176, head: 'End', bold: true }, { w: 450, head: 'When' }],
      [
        ['Checkmate, stalemate', 'as in the rules'],
        ['Too few pieces', 'nobody can mate any more'],
        ['Threefold repetition', 'the third time a position is there; nobody has to claim it'],
        ['50-move rule', '100 half-moves with no capture and no pawn move; nobody has to claim it'],
        ['Time', 'a draw if the other side could not mate with any moves'],
        ['Resignation', 'by the player; a bot never resigns'],
        ['Move limit', 'only in an endgame drill: 100 half-moves, then the score decides'],
      ],
    );
  },
  notes: [
    'The lock is held only while the game is read or written, never while Stockfish works. Undo, Resign and Pause raise a counter, and the waiting answer sees it and stops.',
    'A game keeps the bot it started with. When that bot was made again meanwhile, the new one of the same name plays on. In an opening practice the bot first plays the moves of the line; in an endgame drill full-strength Stockfish answers instead, and what that search says of the position is also what the drill’s card says.',
    'The thinking time is one real think of the opponents, brought to this clock, and at most a tenth of the time the bot has left. The player can switch it off; then the move comes after half a second or when the search ends.',
    'Two answers to one position cannot both be played: only the answer to the game as it is now is saved.',
  ],
  files: ['crates/coach-desktop/src/play.rs (`play_move`, `answer`, `engine_reply`)', 'crates/coach-core/src/play.rs, clock.rs, assist.rs', 'crates/coach-core/src/human.rs (`think_of`), human2/roll.rs (`play`)'],
};

export const sheets = [fetching, analysing, grading, explaining, training, playing];
