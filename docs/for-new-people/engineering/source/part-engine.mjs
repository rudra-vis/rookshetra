// Sheets 18 to 20: the play engine. Every number is from the code, the shipped profile or docs/levels.md and docs/how-the-engine-works.html.

const pill = (s, id, x, y, w, title, body, h, o = {}) => s.box(id, x, y, w, { title, body, h, shape: 'pill', align: 'middle', titleSize: 13.5, size: 12, vpad: 7, ...o });

/** A bar with a square foot and a round end. */
const bar = (s, x, y, w, h, tone = 'hot-fill') => s.shapes.push(`<path class="${tone}" d="M${x} ${y}h${Math.max(w - 3, 0.5).toFixed(1)}q3 0 3 3v${h - 6}q0 3 -3 3h${(-Math.max(w - 3, 0.5)).toFixed(1)}z"/>`);

const making = {
  title: 'How a bot is made',
  kind: 'Activity',
  asks: 'How do 100 games of a player turn into three bots that play like that player’s opponents?',
  h: 1160,
  draw(s) {
    const W = 230;
    const xs = [60, 351, 642, 933];
    const y1 = 74;
    s.box('games', xs[0], y1, W, { title: 'games, plies, ply_evals', mono: true, titleSize: 13, size: 12, body: 'The player’s own analysed games, of one speed or of all.', kind: 'data', h: 84 });
    pill(s, 'last', xs[1], y1, W, '1  Take the last 100', 'Fewer than 100: no bot of this speed is made.', 84);
    pill(s, 'rank', xs[2], y1, W, '2  Rank them', 'By how well the opponent played (accuracy), the weakest first.', 84);
    pill(s, 'split', xs[3], y1, W, '3  Split into three levels', '60 games each, shared in part.', 84);
    s.link('games', 'last', { kind: 'key' });
    s.link('last', 'rank', { kind: 'key' });
    s.link('rank', 'split', { kind: 'key' });

    // the three levels on the 100 ranked games
    const x0 = 700;
    const k = 4.6;
    s.text(x0, 214, 'The 100 games in order of rank', { bold: true, size: 12.5 });
    s.under.push(`<path class="rule top" d="M${x0} 226H${x0 + 100 * k}"/>`);
    [1, 20, 40, 60, 80, 100].forEach((n) => s.text(x0 + (n - 0.5) * k, 243, String(n), { size: 12, tone: 'soft', anchor: 'middle' }));
    s.text(x0 - 12, 230, 'weakest play', { size: 12, tone: 'soft', anchor: 'end' });
    s.text(x0 + 100 * k + 12, 230, 'strongest play', { size: 12, tone: 'soft' });
    [['Easy', 0], ['Mid', 20], ['Best', 40]].forEach(([name, from], i) => {
      const y = 254 + i * 21;
      bar(s, x0 + from * k, y, 60 * k, 15);
      s.text(x0 - 12, y + 12, name, { size: 12.5, bold: true, anchor: 'end' });
      s.text(x0 + (from + 60) * k + 8, y + 12, `${from + 1} to ${from + 60}`, { size: 12, tone: 'soft' });
    });
    s.path([[1048, 158], [1048, 218]], { kind: 'key', ends: ['split'] });
    s.flag(1, 1163, 74);

    const y2 = 352;
    pill(s, 'moves', xs[3], y2, W, '4  Collect the opponents’ moves', 'Without book moves, and without positions that had only one legal move.', 88);
    pill(s, 'search', xs[2], y2, W, '5  Search each position once', 'Every legal move gets a score of its own. Depth 12.', 88);
    pill(s, 'band', xs[1], y2, W, '6  Choose the habit band', 'The one of six that finds those moves best.', 88);
    pill(s, 'fit', xs[0], y2, W, '7  Work out the weights', '43 numbers for each level. Sheet 20.', 88);
    s.path([[1048, 322], [1048, 352]], { kind: 'key', ends: ['moves'] });
    s.link('moves', 'search', { kind: 'key' });
    s.link('search', 'band', { kind: 'key' });
    s.link('band', 'fit', { kind: 'key' });
    s.box('cache', xs[2], 478, W, { title: 'human_searches', mono: true, titleSize: 13, size: 12, body: 'Kept, so a run that was stopped goes on where it was.', kind: 'data', h: 74 });
    s.link('search', 'cache', { both: true });
    s.flag(2, 872, y2);
    s.box('bin', xs[1], 478, W, { title: 'data/habits/*.bin', mono: true, titleSize: 13, size: 12, body: 'What people of one rating usually play. Part of the program.', kind: 'data', h: 74 });
    s.link('bin', 'band');
    s.box('prof', xs[0], 478, W, { title: 'human2_profiles', mono: true, titleSize: 13, size: 12, body: 'One row for each bot, as a text.', kind: 'data', h: 74 });
    s.link('fit', 'prof', { kind: 'key' });
    s.flag(3, 290, 478);

    // a run
    s.group(933, 474, 409, 162, 'A run, as the screen sees it');
    pill(s, 'idle', 950, 504, 104, 'Idle', undefined, 38);
    pill(s, 'running', 1164, 504, 162, 'Running, 412 of 1,840', undefined, 38, { kind: 'key', titleSize: 13 });
    pill(s, 'done', 1164, 584, 72, 'Done', undefined, 38);
    pill(s, 'failed', 1254, 584, 72, 'Failed', undefined, 38);
    s.link('idle', 'running', { label: 'Make it', oa: 0.5, ob: 0.5 });
    s.path([[1200, 542], [1200, 584]], { ends: ['running', 'done'] });
    s.path([[1290, 542], [1290, 584]], { ends: ['running', 'failed'] });
    s.text(950, 566, 'One at a time. The screen asks every second. All engine processes but one work on it.', { size: 12, tone: 'soft', max: 196 });

    // what a profile holds
    let y = 604;
    s.text(60, y, 'What the text of a profile holds', { bold: true, size: 14 });
    s.table(
      60, y + 8,
      [{ w: 96, head: 'Line', mono: true }, { w: 340, head: 'What it says' }, { w: 384, head: 'What it is for' }],
      [
        ['weight', 'How much each of the 43 tags counts, for each level', 'Choosing a move (sheet 19). Natural and Unpredictable share them, two older bots have their own.'],
        ['band', 'The name of the habit band, such as 600-700', 'The habit score of a move'],
        ['book', 'For each move number: games seen, and in how many the move was from the book', 'How often the bot stays in the book'],
        ['think', 'Every think: its share of the clock, and which clock', 'How long the bot waits (sheet 19)'],
        ['tier', 'Games, moves, and how many were good or better', 'The line under each level on the screen'],
        ['option …', 'How often each kind of mistake was possible and was made', 'An older way of choosing. A game that began with it is finished with it.'],
        ['rules …', 'Date, versions of the grade rules, depth, nodes, clock', 'Telling when a bot is out of date'],
      ],
    );

    // the bands
    s.text(933, 680, 'Six habit bands', { bold: true, size: 14 });
    s.text(933, 700, '583,891 rated games from Lichess, November 2026 (CC0). A band is chosen by how well it finds the moves, not by anyone’s rating.', { size: 12.5, tone: 'soft', max: 409 });
    const bands = [['600-700', 19771], ['900-1000', 109541], ['1300-1400', 157518], ['1650-1750', 163675], ['2000-2100', 113318], ['2350-2450', 20068]];
    bands.forEach(([name, n], i) => {
      const at = 764 + i * 24;
      s.text(1012, at + 11.5, name, { size: 12.5, anchor: 'end' });
      bar(s, 1022, at, (n / 163675) * 216, 14);
      s.text(1030 + (n / 163675) * 216, at + 11.5, `${n.toLocaleString('en-US')} games`, { size: 12, tone: 'soft' });
    });

    // which bot plays
    y = 930;
    s.text(60, y, 'Which bot plays', { bold: true, size: 14 });
    s.text(60, y + 20, 'The clock of the new game decides: minutes + 40 moves × the seconds added for each move. If the bot of that speed was not made, the next in the row plays. After the last: the bot of all speeds, then the one that ships with the app. A game without a clock counts as the speed the player has most games of.', { size: 12.5, tone: 'soft', max: 560 });
    s.table(
      660, y - 14,
      [{ w: 226, head: 'Speed of the game', bold: true }, { w: 456, head: 'Asked in this order' }],
      [
        ['Bullet, under 3 minutes', 'Bullet, Blitz, Rapid, Classical'],
        ['Blitz, under 10 minutes', 'Blitz, Rapid, Bullet, Classical'],
        ['Rapid, under 60 minutes', 'Rapid, Classical, Blitz, Bullet'],
        ['Classical, longer', 'Classical, Rapid, Blitz, Bullet'],
      ],
      { gap: 4 },
    );
  },
  notes: [
    'The levels are not ratings. Easy is made of the 60 games in which the opponents played worst, Best of the 60 in which they played best. They share games so that each level has enough moves to learn from.',
    'The search stops at 2,000,000 nodes (half of them take 0.9 seconds or less) and the last depth that has a line for every legal move is read. A position that comes up in two games is searched once.',
    'A bot stays as it is until it is made again; new games do not change it. The text holds counts and shares only: no names, no game ids, no positions.',
  ],
  files: ['crates/coach-core/src/human2/profile.rs (`remake`, `tiers_of`, `level_of`), speeds.rs, habits.rs', 'crates/coach-core/src/human.rs (`answers`, `wanted_of`)', 'crates/coach-core/data/human2-profile.tsv, data/habits/', 'crates/coach-desktop/src/human.rs'],
};

// White's first move for the shipped Natural bot at Mid, worked out from the repo's own files: the recorded engine answer
// tests/fixtures/uci/multipv_20_start.txt, the habit scores of 600-700 in data/habits/golden-habits.tsv, the weights in
// data/human2-profile.tsv. Fields: move, engine score, grade, change of own squares, of them in the other half, habit, sum, chance in %.
const FIRST = [
  ['e4', '+0.34', 'Best', 7, 5, 0, -0.06, 49.5],
  ['Nf3', '+0.19', 'Excellent', 4, 2, -1.86, -1.5, 11.8],
  ['d4', '+0.18', 'Excellent', 6, 4, -2.07, -1.72, 9.4],
  ['Nc3', '0.00', 'Good', 4, 2, -2.23, -1.98, 7.3],
  ['e3', '+0.09', 'Good', 7, 3, -2.4, -2.14, 6.2],
  ['d3', '−0.05', 'Good', 5, 2, -2.81, -2.48, 4.4],
  ['c3', '0.00', 'Good', 3, 0, -3.41, -2.94, 2.8],
  ['c4', '+0.12', 'Good', 3, 2, -3.5, -3.06, 2.5],
];
const minus = (n, d = 2) => n.toFixed(d).replace('-', '−');

const picking = {
  title: 'How a bot picks one move',
  kind: 'Activity and worked example',
  asks: 'How does a list of legal moves turn into one move that a person might play?',
  h: 1180,
  draw(s) {
    const x = 60;
    const w = 300;
    const xr = 440;
    const ask = (id, y, title, body, h) => s.box(id, x, y, w, { title, body, h, shape: 'ask', titleSize: 13.5, size: 12, pad: 20, vpad: 6, align: 'middle' });
    s.dot('start', x + w / 2, 66);
    ask('only', 92, 'Is there only one legal move?', undefined, 48);
    pill(s, 'search', x, 172, w, 'Search all legal moves together', 'One search, one line and one score for each move. Depth 12.', 74, { kind: 'key' });
    pill(s, 'grade', x, 278, w, 'Grade every move', 'The rules of sheet 14. A weak move also gets the kind of its mistake.', 74);
    ask('book', 384, 'Does the draw say “from the book”?', 'With the chance this level had at this move number. The book move drawn must be a good one.', 88);
    pill(s, 'tags', x, 504, w, 'Write down 43 tags for each move', 'Mostly 0 or 1: takes back, gives check, leaves a piece hanging …', 74);
    pill(s, 'sum', x, 610, w, 'Turn each row into a chance', 'By the weights of the level. All chances add up to 100%.', 74);
    pill(s, 'draw', x, 716, w, 'Draw one move', 'The likely ones come often, the odd ones now and then.', 74, { kind: 'key' });
    pill(s, 'play', x, 848, w, 'Play it', 'If it was a mistake, the game remembers it for the next move.', 74);
    s.link('start', 'only', {});
    s.link('only', 'search', { label: 'no' });
    s.link('search', 'grade');
    s.link('grade', 'book');
    s.link('book', 'tags', { label: 'no' });
    s.link('tags', 'sum');
    s.link('sum', 'draw');
    s.link('draw', 'play');
    s.path([[360, 116], [412, 116], [412, 885], [360, 885]], { label: 'yes', seg: 0, t: 0.45, ends: ['only', 'play'] });
    s.path([[360, 428], [388, 428], [388, 868], [360, 868]], { label: 'yes', seg: 0, t: 0.5, side: 'b', ends: ['book', 'play'] });
    s.flag(1, 360, 172);
    s.flag(2, 360, 384);
    s.flag(3, 360, 716);

    // the formula
    s.group(xr, 58, 902, 176, 'The chance of a move', { kind: 'tint' });
    s.text(xr + 20, 112, 'sum of a move', { size: 15, bold: true });
    s.text(xr + 150, 112, '=  weight × tag,  added up over the 43 tags', { size: 15 });
    s.text(xr + 20, 152, 'its chance', { size: 15, bold: true });
    s.text(xr + 150, 152, '=  e^(its sum)  ÷  e^(sum),  added up over all legal moves', { size: 15 });
    s.text(xr + 20, 186, 'One function for every bot and every level. Only the weights differ, and they come from the games (sheet 20). A move that raises the sum by 1 is 2.7 times as likely. No rule says “now play badly”: a mistake is a move like any other, with its own chance.', { size: 12.5, tone: 'soft', max: 860 });

    // the example
    s.text(xr, 280, 'Worked example: White’s first move, the shipped Natural bot, level Mid', { bold: true, size: 14 });
    s.text(xr, 300, 'If the book draw said no. The engine’s scores, the habit scores and the weights are the app’s own files, so this can be checked.', { size: 12.5, tone: 'soft', max: 900 });
    const cols = [{ w: 58, head: 'Move', bold: true }, { w: 70, head: 'Engine', anchor: 'end' }, { w: 92, head: 'Grade' }, { w: 94, head: 'Squares held', anchor: 'end' }, { w: 104, head: 'beyond middle', anchor: 'end' }, { w: 76, head: 'Habit', anchor: 'end' }, { w: 76, head: 'Sum', anchor: 'end' }, { w: 332, head: 'Chance' }];
    const top = 314;
    const rowH = 25.625;
    const end = s.table(xr, top, cols, FIRST.map(([m, cp, g, own, far, habit, sum]) => [m, cp, g, `+${own}`, far ? `+${far}` : '0', minus(habit), minus(sum)]), { gap: 5 });
    const h1 = (end - top - 25) / FIRST.length;
    FIRST.forEach((m, i) => {
      const y = top + 25 + h1 * i + (h1 - 14) / 2;
      bar(s, xr + 584, y, m[7] * 4.6, 14);
      s.text(xr + 592 + m[7] * 4.6, y + 11.5, `${m[7].toFixed(1)}%`, { size: 12.5 });
    });
    s.text(xr, end + 22, 'The other five good moves (g3, b3, h3, a3, a4) share the last 6.1%. Seven moves (f4, b4, h4, Nh3, f3, Na3, g4) are inaccuracies from the worse half: on move 1 they are not drawn at all.', { size: 12.5, tone: 'soft', max: 900 });

    // one sum in full
    const y2 = end + 76;
    s.text(xr, y2, 'One sum in full: 1. d4', { bold: true, size: 13.5 });
    s.table(
      xr, y2 + 8,
      [{ w: 172, head: 'Tag', mono: true }, { w: 64, head: 'Value', anchor: 'end' }, { w: 74, head: 'Weight', anchor: 'end' }, { w: 78, head: 'Together', anchor: 'end' }],
      [
        ['g_exc', '1', '0.023', '0.023'],
        ['control_own_ctrl', '6', '0.011', '0.065'],
        ['control_space', '4', '−0.028', '−0.110'],
        ['habit', '−2.065', '0.822', '−1.699'],
        ['**sum**', '', '', '**−1.721**'],
      ],
      { gap: 4 },
    );
    s.text(xr, y2 + 168, 'The other 39 tags are 0 here.', { size: 12, tone: 'soft' });

    // thinking time
    s.text(866, y2, 'How long the bot waits', { bold: true, size: 13.5 });
    s.text(866, y2 + 20, 'One real think of the opponents is drawn and brought to this clock:', { size: 12.5, tone: 'soft', max: 470 });
    s.text(866, y2 + 46, 'wait  =  think × pace(this clock) ÷ pace(its clock)', { size: 14 });
    s.text(866, y2 + 70, 'pace(clock)  =  (length ÷ 10 minutes) ^ p', { size: 14 });
    s.text(866, y2 + 92, 'The length is the base time and 40 increments; p is 0.2 from 10 minutes on and 0.45 below. Thinks from the same base time are used when there are 200 of them, else those of the closest one that has 200. Never more than a tenth of the time left, never less than half a second.', { size: 12.5, tone: 'soft', max: 470 });

    // the two bots
    const y3 = 858;
    s.text(xr, y3, 'The two bots', { bold: true, size: 13.5 });
    s.table(
      xr, y3 + 8,
      [{ w: 118, head: '', bold: true }, { w: 262, head: 'Until it is 5 points ahead' }, { w: 330, head: 'From then on' }, { w: 192, head: 'In the code' }],
      [
        ['Natural', 'The same bot: these 43 tags, these weights', 'Its habit score also counts 44 facts about ending a won game', '`one-pick-habits`, the first choice in the menu'],
        ['Unpredictable', 'The same bot', 'Nothing changes, so a won game slips away more often', '`one-pick-habits-plain`'],
      ],
      { gap: 4.5 },
    );
    s.text(xr, y3 + 130, 'The 44 facts are what a player sees on the board: does the move mate, threaten mate or give stalemate, how many squares has the other king left, does it let a pawn queen, does a piece only go back and forth. Each has a weight, learned from Lichess players of the same band, for three cases: the other side has no pieces left, up to 5 points, or more. Points are material: a pawn 1, a knight or bishop 3, a rook 5, a queen 9.', { size: 12.5, tone: 'soft', max: 896 });
    s.flag(4, 1342, y3 + 8);
  },
  notes: [
    'The bot asks for all moves at once so that every score comes from the same depth. The search ends after 2,000,000 nodes at the latest.',
    'From the shipped games: at Mid the first move was a book move in 53 of 60 games, the second in 19, the third in 8, later ones in none. Among several book moves the more usual one is drawn more often. A book move that is not good or better is not played; the normal draw follows.',
    'The draw uses a small generator with a seed (`SplitMix64`). In the app the seed comes from the clock, in tests it is fixed, so that a test sees the same draws every time.',
    'No rule says “now mate”: the facts only move the chances, and the bot still draws. On every other turn the two bots have the same chances, to the last digit.',
  ],
  files: ['crates/coach-core/src/human2/roll.rs (`play`, `pick_drawn`, `forced`), pick1.rs (`tags`, `softmax`, `chances`, `draw`)', 'crates/coach-core/src/human2/habits.rs, habits/finish.rs, data/habits/finish.tsv', 'crates/coach-core/src/human.rs (`search`, `judge`, `think_of`)', 'crates/coach-core/data/human2-profile.tsv, data/habits/golden-habits.tsv', 'crates/coach-core/tests/fixtures/uci/multipv_20_start.txt'],
};

/** What each tag says, in the order of a row. The first of a pair is the name in the code. */
const TAGS = [
  ['The grade of the move (the engine’s own move has no tag)', [['g_great', 'Great or Brilliant'], ['g_exc', 'Excellent'], ['g_good', 'Good']]],
  ['The kind of mistake, if it is one', [
    ['k_missed_mate', 'lets a forced checkmate go'], ['k_hung_piece', 'leaves a piece to be taken'], ['k_ignored_threat', 'does nothing about a threat'],
    ['k_missed_only_move', 'was not the only good move'], ['k_missed_win', 'lets a won position go'], ['k_greedy_capture', 'takes something that costs more'],
    ['k_pawn_takes_capture', 'takes, and a pawn can take back'], ['k_pawn_takes_quiet', 'a quiet move onto a square that a pawn attacks'],
    ['k_slip_better', 'another weak move, from the better half'], ['k_slip_worse', 'another weak move, from the worse half'],
    ['weak_after_weak', 'and the move before was a mistake too'], ['weak_mid', 'and it is move 11 to 20'], ['weak_end', 'and it is move 21 or later'],
  ]],
  ['The piece (a pawn has no tag)', [['p_N', 'knight'], ['p_B', 'bishop'], ['p_R', 'rook'], ['p_Q', 'queen'], ['p_K', 'king']]],
  ['What the move does', [
    ['takes_back', 'takes the piece that has just taken'], ['hits_mover', 'takes the piece that has just moved'], ['capture', 'takes something'],
    ['capture_ahead', 'takes something, 3 pawns or more ahead'], ['check', 'gives check'], ['threat', 'attacks a piece that was safe until now'],
    ['escape', 'brings an attacked piece to safety'], ['same_piece', 'moves the same piece again'], ['castle', 'castles'], ['underpromote', 'promotes, but not to a queen'],
  ]],
  ['Control of the board', [
    ['control_unsafe', 'the piece can be won on its new square'], ['control_focus', 'the piece was already in the fight'], ['control_new_piece', 'the piece joins the fight'],
    ['control_escape', 'the piece was in danger'], ['control_my_danger', 'own other pieces in danger, for each one more *'], ['control_material', 'points won, less points at risk *'],
    ['control_own_ctrl', 'own squares, for each one more *'], ['control_opp_ctrl', 'squares of the other side, for each one more *'], ['control_space', 'own squares beyond the middle, for each one more *'],
  ]],
  ['Points lost, and habit', [['drops_3', '3 points or more are gone after the best answers'], ['drops_5', '5 points or more; counts on top of drops_3'], ['habit', 'the habit score: 0 for the most usual move, else below *']]],
];

const maths = {
  title: 'The tags, the weights and the test',
  kind: 'Specification, test',
  asks: 'What does a bot look at in a move, how much does each thing count, and how close does that come to people?',
  h: 1410,
  draw(s, facts) {
    const say = (tag, level) => {
      const v = Math.exp(facts.weights[level][tag]);
      return v.toFixed(2);
    };
    const size = 12;
    const step = 19.1;
    const block = (x, y, groups) => {
      s.text(x, y, 'Tag', { size, bold: true, tone: 'soft' });
      s.text(x + 150, y, 'The move …', { size, bold: true, tone: 'soft' });
      ['Easy', 'Mid', 'Best'].forEach((n, i) => s.text(x + 520 + i * 50, y, n, { size, bold: true, tone: 'soft', anchor: 'end' }));
      s.under.push(`<path class="rule top" d="M${x} ${y + 7}h624"/>`);
      y += 24;
      for (const [name, tags] of groups) {
        s.text(x, y, name, { size, bold: true });
        y += step;
        for (const [tag, words] of tags) {
          s.text(x, y, tag, { size: 11.5, mono: true });
          s.text(x + 150, y, words, { size, max: 330, tone: 'soft' });
          ['easy', 'mid', 'best'].forEach((l, i) => s.text(x + 520 + i * 50, y, say(tag, l), { size, anchor: 'end' }));
          y += step;
        }
        y += 5;
      }
      return y;
    };
    const used = TAGS.flatMap(([, tags]) => tags.map(([t]) => t));
    const known = Object.keys(facts.weights.mid);
    known.filter((t) => !used.includes(t)).forEach((t) => s.problems.push(`tag ${t} is not in the list`));
    used.filter((t) => !known.includes(t)).forEach((t) => s.problems.push(`tag ${t} is gone`));
    s.text(60, 72, 'All 43 tags, and how many times as likely each makes a move (the bot that ships)', { bold: true, size: 14 });
    const a = block(60, 100, TAGS.slice(0, 3));
    const b = block(718, 100, TAGS.slice(3));
    s.flag(1, 684, 66);
    let y = Math.max(a, b) + 10;
    s.text(60, y, 'The number is e^weight, everything else being equal. 1.00 changes nothing; 1.95 is nearly twice as likely; 0.27 is about a quarter. Tags marked * are counts, not 0 or 1: the number is for one more of them.', { size: 12.5, tone: 'soft', max: 1280 });

    // the fit
    y += 46;
    const top = y;
    s.text(60, y, 'How the weights are worked out', { bold: true, size: 14 });
    s.group(60, y + 12, 560, 78, '', { kind: 'tint' });
    s.text(76, y + 42, 'goal  =  ln(chance of the move that was played), added up over all moves', { size: 13.5 });
    s.text(76, y + 72, 'less   0.05 × weight², added up over all tags', { size: 13.5 });
    s.table(
      60, y + 104,
      [{ w: 26, bold: true }, { w: 534 }],
      [
        ['1', 'Every weight starts at 0: all legal moves are equally likely.'],
        ['2', 'A Newton step moves all 43 weights at once towards the top of the goal. A step that makes it worse is halved.'],
        ['3', 'It ends when a step gains less than 0.00000001, or after 30 steps.'],
      ],
      { gap: 4.5 },
    );
    s.text(60, y + 222, 'The goal has one top, so the same games always give the same weights. At the top the bot would choose each tag as often as the people did in those positions. The second line pulls a weight towards “no effect” when there are few moves to learn it from.', { size: 12.5, tone: 'soft', max: 560 });
    s.flag(2, 620, y + 12);

    // guessing
    s.text(60, y + 312, 'Test 1: moves it has never seen', { bold: true, size: 14 });
    s.text(60, y + 332, 'The 100 games in two halves; learned on one, asked on the other, then the other way round: 1,840 positions with 26.6 legal moves on average. How often the favourite move was the one played:', { size: 12.5, tone: 'soft', max: 560 });
    [['The bot', 36, '36.0% (33.8 to 38.2)', 'hot-fill'], ['Without habits', 33.3, '33.3%', 'hot-fill'], ['Picking blindly', 7.3, '7.3%', 'soft-fill']].forEach(([name, v, words, tone], i) => {
      const at = y + 390 + i * 23;
      s.text(160, at + 11.5, name, { size: 12.5, anchor: 'end' });
      bar(s, 170, at, v * 7, 14, tone);
      s.text(180 + v * 7, at + 11.5, words, { size: 12.5 });
    });
    s.text(60, y + 482, 'Natural and Unpredictable cannot be told apart here: in only 55 of the positions is anyone far ahead.', { size: 12.5, tone: 'soft', max: 560 });

    // thinking time
    s.text(60, y + 540, 'Thinking time, the middle think in seconds', { bold: true, size: 14 });
    s.table(
      60, y + 548,
      [{ w: 214, head: 'Clock' }, { w: 112, head: 'Real opponents', anchor: 'end' }, { w: 78, head: 'Easy', anchor: 'end' }, { w: 78, head: 'Mid', anchor: 'end' }, { w: 78, head: 'Best', anchor: 'end' }],
      [
        ['30 minutes (3,102 real thinks)', '7.7', '8.3', '8.4', '9.3'],
        ['10 minutes (1,811 real thinks)', '6.3', '6.7', '6.7', '7.5'],
      ],
      { gap: 5 },
    );

    // whole games
    const x = 718;
    s.text(x, top, 'Test 2: whole games', { bold: true, size: 14 });
    s.text(x, top + 20, 'Real: one player’s newest 100 games at 30 minutes a side. Bots: 180 games, 60 at each level, a bot of the opponents’ moves against a bot of the player’s own moves, each paired with a real game. The moves of both sides are counted. Played by Unpredictable; until someone is far ahead, Natural is the same.', { size: 12.5, tone: 'soft', max: 624 });
    const cols = [{ w: 230, head: '' }, { w: 56, head: 'Real', anchor: 'end' }, { w: 66, head: 'Bots', anchor: 'end' }, { w: 272, head: 'Gap in % of the real number, 95% range', anchor: 'end' }];
    const rows = [
      ['Starts with 1. e4', '55.6%', '47.8%', -7.8 / 55.6, -19.9 / 55.6, 4.4 / 55.6],
      ['Takes back after a capture', '73.5%', '73.5%', 0, -5 / 73.5, 5.1 / 73.5],
      ['Loses 3 points or more in 100 moves', '5.34', '4.86', -0.09, -0.24, 0.09],
      ['Loses 5 points or more in 100 moves', '2.51', '1.98', -0.21, -0.4, 0.03],
    ];
    const t0 = top + 70;
    const end = s.table(x, t0, cols, rows.map((r) => r.slice(0, 3)), { gap: 7 });
    const at = (v) => x + 530 + v * 350;
    const h = (end - t0 - 27) / rows.length;
    s.lines.push(`<path class="l soft dash" d="M${at(0)} ${t0 + 30}V${end + 4}"/>`);
    rows.forEach(([, , , v, lo, hi], i) => {
      const cy = t0 + 27 + h * i + h / 2;
      s.lines.push(`<path class="l" d="M${at(lo).toFixed(1)} ${cy.toFixed(1)}H${at(hi).toFixed(1)}"/>`);
      s.over.push(`<circle class="hot-fill" cx="${at(v).toFixed(1)}" cy="${cy.toFixed(1)}" r="5.5"/>`);
    });
    [-0.4, -0.2, 0, 0.2].forEach((v) => s.text(at(v), end + 20, v ? `${v > 0 ? '+' : '−'}${Math.abs(v * 100).toFixed(0)}%` : '0', { size: 12, tone: 'soft', anchor: 'middle' }));
    s.text(x, end + 52, 'Every range includes 0: in these four things the test cannot tell the bot from people. The other things it counted are about ending a game: test 3.', { size: 12.5, tone: 'soft', max: 624 });

    // ending a won game
    const y4 = end + 116;
    s.text(x, y4, 'Test 3: ending a won game', { bold: true, size: 14 });
    s.text(x, y4 + 20, '192 positions from the games of test 2, each the first in which one side is 5 points ahead. Unpredictable: how those games went on. Natural: played on from the same positions.', { size: 12.5, tone: 'soft', max: 624 });
    s.table(
      x, y4 + 46,
      [{ w: 290, head: 'The side that is ahead' }, { w: 100, head: 'People', anchor: 'end' }, { w: 110, head: 'Natural', anchor: 'end' }, { w: 124, head: 'Unpredictable', anchor: 'end' }],
      [
        ['wins in the end', '69%', '57%', '46%'],
        ['draws in the end', '3%', '29%', '45%'],
        ['gives mate', '57%', '50%', '38%'],
        ['plays a mate in one that is there', '35%', '35%', '19%'],
        ['gives stalemate', '9%', '8%', '13%'],
      ],
      { gap: 5 },
    );
    s.flag(4, 1336, y4 - 5);
    s.flag(3, 1336, top - 5);
  },
  notes: [
    'The weights are read from the shipped profile when this page is built. Every other bot has its own. A single weight says little on its own, because tags overlap: a move that hangs a queen has k_hung_piece, control_unsafe, drops_3 and drops_5 at once.',
    'This is a conditional logit model, long used to study how people choose between options. The code is a port of a Python study: on 48,951 moves no tag differs, and on 3,534 moves far ahead the 44 facts add up to the same.',
    'The 95% ranges are worked out from the counts. A test of this size cannot see small gaps, so “cannot tell” does not mean “the same”.',
    'People, the first two rows: 75 of the player’s own games, where the loser may resign; the bots never do. The other rows: Lichess players rated 600 to 700, worked out as if nobody had resigned.',
  ],
  files: ['crates/coach-core/src/human2/pick1.rs (`TAGS`, `rows_of`, `fit`, `held_out`)', 'crates/coach-core/src/human2/habits.rs, habits/finish.rs, twin.rs, check.rs', 'crates/coach-core/data/human2-profile.tsv', 'docs/levels.md, docs/how-the-engine-works.html'],
};

export const sheets = [making, picking, maths];
