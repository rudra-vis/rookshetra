// The screen sweep (Step 10az): every screen state of the fake build in WebKit (the engine of the
// desktop window on Linux), dark theme, at 1280 x 720; the board screens also at 1920 x 1080.
// Run it with `pnpm --dir ui sweep` (it builds the fake client first). It writes half-scale pictures
// and results.json to ../target/sweep/ (never the repo) and prints one measured line per screen.
// Then READ every picture (see docs/ui.md, "Look at the screens"): the numbers cannot see a wrong look.
import { spawn } from 'node:child_process';
import { mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { webkit, type Browser, type Page } from '@playwright/test';

const uiDir = fileURLToPath(new URL('..', import.meta.url));
// Step 10bb part 2: SWEEP_SCHEME=light and SWEEP_SIZE=1100x760 draw the screens beside the mockup in the other theme
const scheme = process.env['SWEEP_SCHEME'] === 'light' ? 'light' : 'dark';
const only = /^(\d+)x(\d+)$/.exec(process.env['SWEEP_SIZE'] ?? '');
// Step 10bs: SWEEP_PART=2/3 draws every third screen from the second on, in a folder and on a port of its own, so three runs share the work
const part = /^(\d)\/(\d)$/.exec(process.env['SWEEP_PART'] ?? '');
const [nth, parts] = part ? [Number(part[1]), Number(part[2])] : [1, 1];
const out = fileURLToPath(new URL(`../../target/sweep${part ? `-part${String(nth)}` : ''}${scheme === 'light' || only ? `-${scheme}-${only ? `${only[1] ?? ''}x${only[2] ?? ''}` : 'default'}` : ''}`, import.meta.url));
// Step 10bj: another size or theme can run beside this one on a port of its own; SWEEP_SCALE=1 draws full-size pictures
const PORT = Number(process.env['SWEEP_PORT'] ?? 4179 + (part ? nth * 2 : 0));
const scale = Number(process.env['SWEEP_SCALE'] ?? 0.5);
const base = `http://127.0.0.1:${PORT}`;
const started = Date.now();

rmSync(out, { recursive: true, force: true });
mkdirSync(out, { recursive: true });

interface Screen {
  name: string;
  scenario: string;
  hash: string;
  board: boolean;
  act: ((p: Page) => Promise<void>) | undefined;
}
// board: true = also taken at 1920 x 1080
const S = (name: string, scenario: string, hash: string, board = false, act?: (p: Page) => Promise<void>): Screen => ({ name, scenario, hash, board, act });
/** Opens the Bot window, by the small button on the opponent that is picked. */
async function botWindow(p: Page): Promise<void> {
  await p.getByRole('button', { name: /^(Unpredictable|Natural)/ }).click();
  await p.getByRole('dialog', { name: 'Bot' }).waitFor();
}
/** Types a move into the puzzle card. */
async function typeMove(p: Page, move: string): Promise<void> {
  await p.getByRole('button', { name: 'Type a move' }).click();
  await p.getByLabel('Your move').fill(move);
  await p.getByRole('button', { name: 'Play', exact: true }).click();
}

/** Plays a move on the big board, a square at a time. */
async function click(p: Page, square: string): Promise<void> {
  const box = await p.locator(`.bbd rect[data-square="${square}"]`).first().boundingBox();
  if (box === null) throw new Error(`no square ${square}`);
  await p.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
  await p.waitForTimeout(120);
}
async function boardMove(p: Page, from: string, to: string): Promise<void> {
  await click(p, from);
  await click(p, to);
}
/** Starts an endgame drill from the list of all of them, with this much help (Step 10bs). */
async function drill(p: Page, name: RegExp, help?: string): Promise<void> {
  if (help !== undefined) {
    await p.getByRole('combobox', { name: 'Drill help' }).click();
    await p.getByRole('option', { name: help }).click();
  }
  await p.getByRole('list', { name: 'All endgames' }).getByRole('button', { name }).click();
  await p.getByTestId('drill-goal').waitFor();
  await p.waitForTimeout(400);
}
/** The drill vs pawnstorm: a good move, then the swap that lets the win go. */
async function slip(p: Page, help?: string): Promise<void> {
  await drill(p, /vs pawnstorm/, help);
  await boardMove(p, 'd1', 'd7');
  await p.waitForTimeout(900);
  await boardMove(p, 'd7', 'b7');
  await p.waitForTimeout(900);
}
/** Walks today's session to its last screen. */
async function wholeDay(p: Page): Promise<void> {
  await p.getByRole('button', { name: 'Start training' }).click();
  const bar = p.getByRole('region', { name: "Today's session" });
  const finish = bar.getByRole('button', { name: 'Finish' });
  while (!(await finish.isVisible())) {
    await bar.getByRole('button', { name: 'Next' }).click();
    await p.waitForTimeout(150);
  }
  await finish.click();
  await p.getByRole('heading', { name: 'Done for today' }).waitFor();
}
/** Opens the card's menu, presses these in "What this card shows", and closes it again (Step 10bg). */
async function cardMenu(p: Page, names: string[]): Promise<void> {
  await p.getByRole('button', { name: 'More about this game' }).click();
  const shows = p.getByRole('group', { name: 'What this card shows' });
  for (const name of names) {
    await shows.getByRole(name === 'Them' || name === 'Both' ? 'button' : 'switch', { name, exact: true }).click();
  }
  await p.keyboard.press('Escape');
}
/** Plays on from the open move, resigns, saves, and opens "Played from this game" of game 10 (Step 10bo; as in e2e/support.ts). */
async function openPlayedFrom(p: Page): Promise<void> {
  await p.getByRole('button', { name: 'Play from here', exact: true }).click();
  await p.getByRole('button', { name: 'Start game' }).click();
  await p.getByRole('button', { name: 'Resign' }).click();
  await p.locator('button:not([disabled])', { hasText: 'Resign' }).last().click();
  await p.getByRole('button', { name: 'Save the game' }).click();
  await p.evaluate(() => (window.location.hash = '#/games/10'));
  await p.getByRole('button', { name: 'More about this game' }).click();
  await p.getByRole('button', { name: /^Played from this game/ }).click();
}
const ENDGAMES = '/puzzles?all=1&view=endgames';
const screens: Screen[] = [
  S('welcome', 'fresh', '/'),
  S('today', 'analysed', '/'),
  S('games', 'analysed', '/games'),
  S('welcome-returning', 'returning', '/'),
  S('games-older', 'big-account', '/games'),
  S('games-filters', 'analysed', '/games', false, async (p) => {
    await p.getByRole('button', { name: /^Filters/ }).first().click();
  }),
  S('games-filters-bottom', 'analysed', '/games', false, async (p) => {
    await p.getByRole('button', { name: /^Filters/ }).first().click();
    // open the last group and scroll the panel to its end with the wheel: its last row must be reachable
    const panel = p.getByRole('dialog');
    await panel.locator('summary').last().click();
    const box = await panel.boundingBox();
    await p.mouse.move((box?.x ?? 0) + 40, (box?.y ?? 0) + 200);
    await p.mouse.wheel(0, 5000);
  }),
  S('games-sort', 'analysed', '/games', false, async (p) => {
    await p.getByRole('button', { name: /^Sort/ }).first().click();
  }),
  S('review', 'analysed', '/games/12', true),
  S('review-long', 'long', '/games/99', true),
  // Step 10bg: the card of a game and what its menu chooses
  S('review-card-long', 'long', '/games/99', true),
  S('review-card-grades', 'analysed', '/games/10', true),
  S('review-card-study', 'study-card', '/games/900'),
  S('review-card-not-analysed', 'unanalysed', '/games/11'),
  S('review-card-menu', 'long', '/games/99', true, async (p) => {
    await p.getByRole('button', { name: 'More about this game' }).click();
  }),
  S('review-card-opponent', 'analysed', '/games/10', false, async (p) => {
    await cardMenu(p, ['Them']);
  }),
  S('review-card-both', 'analysed', '/games/10', false, async (p) => {
    await cardMenu(p, ['Both']);
  }),
  S('review-card-both-long', 'long', '/games/99', false, async (p) => {
    await cardMenu(p, ['Both']);
  }),
  S('review-card-off', 'long', '/games/99', false, async (p) => {
    await cardMenu(p, ['Grade counts', 'Time used', 'Opening', 'Turning point']);
  }),
  // Step 10bm: the first card's two tabs, a move pointed at, the room inside a move and the app's own bubble
  S('review-card-middle', 'two-tabs', '/games/97', true),
  S('review-card-full', 'two-tabs', '/games/98', true),
  S('review-card-stats', 'two-tabs', '/games/98', true, async (p) => {
    await p.getByRole('tab', { name: 'Stats' }).click();
  }),
  S('review-card-stats-short', 'analysed', '/games/10', false, async (p) => {
    await p.getByRole('tab', { name: 'Stats' }).click();
  }),
  S('review-card-pointing', 'two-tabs', '/games/97', true, async (p) => {
    await p.locator('[data-tile="14"]').hover();
  }),
  S('review-card-pointing-full', 'two-tabs', '/games/98', false, async (p) => {
    await p.getByRole('group', { name: 'Whose moves' }).getByRole('button', { name: 'Both' }).click();
    await p.locator('[data-tile="30"]').hover();
  }),
  S('review-card-inside', 'two-tabs', '/games/98', true, async (p) => {
    await p.keyboard.press(']');
    await p.keyboard.press(']');
  }),
  S('review-card-inside-opponent', 'two-tabs', '/games/98?move=16', false),
  S('review-card-inside-room', 'two-tabs', '/games/98', false, async (p) => {
    await p.keyboard.press(']');
    await p.locator('.say .in').evaluate((el) => el.scrollTo(0, el.scrollHeight));
  }),
  S('review-bubble', 'two-tabs', '/games/97', true, async (p) => {
    await p.getByRole('button', { name: 'More about this game' }).hover();
  }),
  // Step 10bo: the windows and lists no picture showed before, where "The game in numbers" stood broken for a week (B-325)
  S('review-numbers', 'analysed', '/games/10', true, async (p) => {
    await p.getByRole('button', { name: 'More about this game' }).click();
    await p.getByRole('button', { name: /^The game in numbers/ }).click();
    await p.getByRole('region', { name: 'The game in numbers table' }).scrollIntoViewIfNeeded();
  }),
  S('review-all-moves', 'long', '/games/99', false, async (p) => {
    await p.getByRole('button', { name: 'All moves' }).click();
  }),
  S('review-played-from', 'analysed', '/games/10?move=5', false, openPlayedFrom),
  // Step 10ba: a mistake whose engine line has a sentence, and one whose line has none
  S('review-line-idea', 'analysed', '/games/10?move=7', true),
  S('review-line-plain', 'analysed', '/games/10?move=10', true),
  // Step 10bq: a knight that looks free, what follows its capture, a sentence pointed at, and the fullest strips
  S('review-can-you-take', 'take', '/games/96?move=5', true),
  S('review-can-you-take-pressed', 'take', '/games/96?move=5', false, async (p) => {
    await p.getByTestId('trap').getByRole('button', { name: 'Qxh8', exact: true }).click();
  }),
  S('review-after-taking', 'take', '/games/96?move=6', true),
  S('review-sentence', 'take', '/games/96?move=9', false, async (p) => {
    await p.locator('.shows').first().hover();
  }),
  S('review-strips-full', 'two-tabs', '/games/98?move=156', true),
  S('explore-why', 'take', '/explore?fen=' + encodeURIComponent('rnbqkbnr/pppp2pp/5p2/4N3/4P3/8/PPPP1PPP/RNBQKB1R b KQkq - 0 3') + '&side=black&title=' + encodeURIComponent('Explore: vs Coach Mid, move 3') + '&line=f6e5,d1h5,g7g6,h5e5,d8e7,e5h8&start=' + encodeURIComponent('rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1') + '&moves=e2e4,e7e5,g1f3,f7f6,f3e5', false, async (p) => {
    await p.getByRole('button', { name: 'One move on' }).click();
    await p.locator('.shows').first().hover();
  }),
  // Step 10bl: a move of the line pressed, so the board shows that position and the card says what the move does
  S('review-line-pressed', 'analysed', '/games/10?move=7', true, async (p) => {
    await p.getByRole('group', { name: 'The better line' }).getByRole('button').nth(1).click();
  }),
  S('review-help-card', 'card-pictures', '/games/94?move=14', true, async (p) => {
    await p.getByRole('button', { name: 'How to read the card' }).click();
  }),
  S('review-help-signs', 'card-pictures', '/games/94?move=14', false, async (p) => {
    await p.getByRole('button', { name: 'How to read the card' }).click();
    await p.getByRole('button', { name: 'The signs' }).click();
  }),
  // Step 10br: the star under a card, the starred games only, and the star in the review's menu
  S('games-stars', 'stars', '/games', true),
  S('games-starred', 'stars', '/games?q=starred', true),
  S('review-menu-star', 'stars', '/games/11?move=4', true, async (p) => {
    await p.getByRole('button', { name: 'More about this game' }).click();
  }),
  // Step 10br: the three cards of the approved pictures, and a sentence that plays its moves
  S('review-king-let-off', 'card-pictures', '/games/94?move=14', true),
  S('review-long-mate', 'card-pictures', '/games/94?move=35', true),
  S('review-moves-in-between', 'card-pictures', '/games/95?move=43', false, async (p) => {
    await p.locator('.shows').first().hover();
  }),
  S('explore', 'analysed', '/explore', true),
  // Step 10ba: a pawn dragged to the last rank opens the picker (taken while it is open)
  S('explore-promotion', 'analysed', '/explore?fen=' + encodeURIComponent('8/P6k/8/8/8/8/8/K7 w - - 0 1') + '&side=white&title=' + encodeURIComponent('Explore: promotion') + '&line=a7a8q', true, async (p) => {
    const box = await p.locator('svg.cm-chessboard').first().boundingBox();
    if (box === null) throw new Error('no board');
    const s = box.width / 8;
    await p.mouse.move(box.x + s * 0.5, box.y + s * 1.5);
    await p.mouse.down();
    await p.mouse.move(box.x + s * 0.5, box.y + s * 0.9, { steps: 4 });
    await p.mouse.move(box.x + s * 0.5, box.y + s * 0.5, { steps: 4 });
    await p.mouse.up();
  }),
  S('explore-promotion-up', 'analysed', '/explore?fen=' + encodeURIComponent('7k/8/8/8/8/7K/1p6/8 b - - 0 1') + '&side=white&title=' + encodeURIComponent('Explore: promotion upward') + '&line=b2b1q', true, async (p) => {
    const box = await p.locator('svg.cm-chessboard').first().boundingBox();
    if (box === null) throw new Error('no board');
    const s = box.width / 8;
    await p.mouse.move(box.x + s * 1.5, box.y + s * 6.5);
    await p.mouse.down();
    await p.mouse.move(box.x + s * 1.5, box.y + s * 7.1, { steps: 4 });
    await p.mouse.move(box.x + s * 1.5, box.y + s * 7.5, { steps: 4 });
    await p.mouse.up();
  }),
  // Step 10ba: the numbers view of Progress, with arrows (the sample moved) and with none (steady)
  S('progress-numbers', 'analysed', '/dashboard', false, async (p) => {
    await p.getByRole('button', { name: 'All the numbers' }).click();
  }),
  S('progress-numbers-steady', 'steady', '/dashboard', false, async (p) => {
    await p.getByRole('button', { name: 'All the numbers' }).click();
  }),
  S('explore-position', 'analysed', '/explore?fen=' + encodeURIComponent('rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1') + '&side=white&title=' + encodeURIComponent('Explore: vs Rival, move 1') + '&line=e2e4,e7e5,g1f3&played=d2d4', true),
  S('play-setup', 'analysed', '/play'),
  S('play-game', 'analysed', '/play', true, async (p) => {
    await p.getByRole('button', { name: 'Start game' }).click();
  }),
  S('play-time-window', 'analysed', '/play', false, async (p) => {
    await p.locator('[data-pop=time]').click();
  }),
  S('play-opening-window', 'analysed', '/play', false, async (p) => {
    await p.locator('[data-pop=line]').click();
  }),
  S('play-see-window', 'analysed', '/play', false, async (p) => {
    await p.getByRole('button', { name: 'Start game' }).click();
    await p.getByRole('button', { name: 'What you see' }).click();
  }),
  S('play-assist-window', 'analysed', '/play', false, async (p) => {
    await p.getByRole('button', { name: 'Start game' }).click();
    await p.getByRole('button', { name: /^Assist:/ }).click();
  }),
  // Step 10bh: the bots by speed in the Bot window (before one is made, while it is made, after), the
  // sentence under the clock when another bot plays it, and the bot's name in the game
  S('play-bots-before', 'bots-mixed', '/play', false, botWindow),
  S('play-bots-making', 'bots-mixed', '/play', false, async (p) => {
    await botWindow(p);
    await p.getByRole('button', { name: 'Make it: Rapid' }).click();
    await p.getByRole('progressbar').waitFor();
  }),
  S('play-bots-made', 'bots-rapid', '/play', false, botWindow),
  S('play-clock-blitz', 'bots-rapid', '/play', true, async (p) => {
    await p.locator('[data-pop=time]').click();
    await p.getByRole('dialog', { name: 'Time' }).getByRole('button', { name: '5 min', exact: true }).click();
    await p.getByText('only 8 of 100 blitz games').waitFor();
  }),
  S('play-game-bot', 'bots-rapid', '/play', true, async (p) => {
    await p.getByRole('button', { name: 'Start game' }).click();
    await p.getByTestId('opponent').getByText('Rapid bot').waitFor();
  }),
  S('puzzles-hub', 'hub', '/puzzles'),
  S('puzzle', 'analysed', '/puzzles/1', true),
  // Step 10bf: the list of all puzzles and endgames with history behind it, filters, nothing found,
  // and the finished cards with Try again
  S('puzzles-redo-button', 'history', '/puzzles'),
  S('puzzles-all', 'history', '/puzzles?all=1'),
  S('puzzles-all-filters', 'history', '/puzzles?all=1&state=solved,wrong&q=' + encodeURIComponent('last 90 days') + '&order=last'),
  // Step 10bj: long lists a page at a time, the list Redo opens, the app's own drop-downs, the Moments panel
  S('puzzles-many', 'many', '/puzzles?all=1'),
  S('puzzles-many-end', 'many', '/puzzles?all=1', false, async (p) => {
    await p.evaluate(() => window.scrollTo(0, document.documentElement.scrollHeight));
  }),
  S('puzzles-redo-list', 'many', '/puzzles?state=wrong,new'),
  S('puzzles-menu-opening', 'many', '/puzzles?all=1', false, async (p) => {
    await p.getByRole('combobox', { name: 'Any opening' }).click();
  }),
  S('puzzles-menu-order', 'many', '/puzzles?all=1', false, async (p) => {
    await p.getByRole('combobox', { name: 'Order' }).click();
  }),
  S('puzzles-endgames-menu', 'history', '/puzzles?all=1&view=endgames', false, async (p) => {
    await p.getByRole('combobox', { name: 'Drill clock' }).click();
  }),
  S('games-many', 'many', '/games'),
  S('games-many-end', 'many', '/games', false, async (p) => {
    await p.locator('.gbody').evaluate((box) => box.scrollTo(0, box.scrollHeight));
  }),
  S('games-longest', 'many', '/games?sort=longest'),
  S('moments', 'many', '/games?view=moments&q=lost'),
  S('moments-filters', 'many', '/games?view=moments&q=' + encodeURIComponent('lost turning point'), false, async (p) => {
    await p.getByRole('button', { name: /^Filters/ }).first().click();
  }),
  S('settings-menu', 'analysed', '/settings', false, async (p) => {
    await p.getByRole('combobox', { name: 'Analyse on its own' }).click();
  }),
  S('puzzles-all-none', 'history', '/puzzles?all=1&state=wrong&q=french'),
  S('puzzles-endgames', 'history', '/puzzles?all=1&view=endgames'),
  S('puzzle-finished', 'hub', '/puzzles/1', true, async (p) => {
    await typeMove(p, 'd4');
    await p.getByRole('heading', { name: 'Solved' }).waitFor();
  }),
  S('puzzle-again', 'hub', '/puzzles/1', false, async (p) => {
    await typeMove(p, 'd4');
    await p.getByRole('group', { name: 'This puzzle' }).getByRole('button', { name: 'Try again' }).click();
  }),
  S('practice-finished', 'hub', '/practice/fork', false, async (p) => {
    await typeMove(p, 'd4');
    await p.getByRole('heading', { name: 'Solved' }).waitFor();
  }),
  S('drill-finished', 'history', '/play', true, async (p) => {
    await p.getByRole('button', { name: /^Play it: the drill vs loosepawn_rk/ }).click();
    await p.getByRole('button', { name: 'Resign' }).click();
    await p.locator('button:not([disabled])', { hasText: 'Resign' }).last().click();
    await p.getByRole('button', { name: 'Play it again' }).waitFor();
  }),
  // Step 10bs: the card of an endgame drill from its start to its end, and the banner where something was won
  S('drill-start', 'history', ENDGAMES, true, (p) => drill(p, /vs pawnstorm/)),
  S('drill-start-lost', 'history', ENDGAMES, true, (p) => drill(p, /vs loosepawn_rk/)),
  S('drill-start-level', 'history', ENDGAMES, false, (p) => drill(p, /vs endgamer_rk/)),
  S('drill-start-none', 'history', ENDGAMES, true, (p) => drill(p, /vs pawnstorm/, 'None')),
  S('drill-playing', 'history', ENDGAMES, true, async (p) => {
    await drill(p, /vs pawnstorm/);
    await boardMove(p, 'd1', 'd7');
  }),
  S('drill-step-shown', 'history', ENDGAMES, false, async (p) => {
    await drill(p, /vs pawnstorm/);
    await p.getByText(/^On the files a to d/).hover();
  }),
  // Step 10bs, S10bs-17 and 18: in check, and a piece that cannot help
  S('drill-check', 'history', ENDGAMES, true, async (p) => {
    await drill(p, /vs endgamer_rk/);
    await boardMove(p, 'f7', 'f5');
    await p.waitForTimeout(900);
    await click(p, 'f5');
  }),
  S('drill-check-none', 'history', ENDGAMES, false, async (p) => {
    await drill(p, /vs endgamer_rk/, 'None');
    await boardMove(p, 'f7', 'f5');
    await p.waitForTimeout(900);
    await click(p, 'f5');
  }),
  S('drill-slip', 'history', ENDGAMES, true, (p) => slip(p)),
  S('drill-slip-over', 'history', ENDGAMES, true, async (p) => {
    await slip(p);
    await p.getByRole('button', { name: 'Resign' }).click();
    await p.locator('button:not([disabled])', { hasText: 'Resign' }).last().click();
    await p.getByRole('button', { name: 'Play it again' }).waitFor();
  }),
  S('drill-won', 'history', ENDGAMES, true, async (p) => {
    await drill(p, /vs loosepawn_rk/);
    await boardMove(p, 'a1', 'a8');
    await p.getByRole('heading', { name: 'You won' }).waitFor();
  }),
  S('banner-day', 'analysed', '/', true, wholeDay),
  S('banner-puzzles', 'one-left', '/puzzles/1', true, async (p) => {
    await typeMove(p, 'd4');
    await p.getByRole('heading', { name: 'Solved' }).waitFor();
    await p.getByRole('navigation', { name: 'Main' }).getByRole('link', { name: 'Puzzles' }).click();
    await p.getByRole('heading', { name: 'All 1 done' }).waitFor();
  }),
  S('puzzle-drills', 'drills', '/puzzles/2', true),
  S('practice', 'analysed', '/practice/fork/0aBcD', true),
  S('openings', 'learned', '/openings', true, async (p) => {
    await p.getByRole('button', { name: /^All \d+$/ }).click();
  }),
  S('openings-end', 'learned', '/openings', false, async (p) => {
    await p.getByRole('button', { name: /^All \d+$/ }).click();
    await p.locator('.orows .obr').last().scrollIntoViewIfNeeded();
  }),
  // Step 10bs: the list opens on the user's own openings
  S('openings-played', 'analysed', '/openings', true),
  S('openings-returning', 'returning', '/openings', false, async (p) => {
    await p.getByRole('button', { name: /^Played \d+$/ }).click();
  }),
  S('opening', 'analysed', '/openings/Italian%20Game?side=white', true),
  // Step 10bk: the words of the lines never played, at the end of the list
  S('opening-words', 'analysed', '/openings/Italian%20Game?side=white', false, async (p) => {
    await p.locator('.key1').scrollIntoViewIfNeeded();
    await p.locator('.oscroll').evaluate((el) => (el.scrollTop = el.scrollHeight));
  }),
  S('opening-never', 'analysed', '/openings/Italian%20Game?side=white&variation=Evans%20Gambit'),
  // Step 10br: an opening that is new to the user, and the lesson on it in its three parts
  S('opening-new', 'analysed', '/openings/Scotch%20Game?side=white', true),
  S('opening-against', 'analysed', '/openings/Scandinavian%20Defense?side=white', true),
  S('lesson-watch', 'analysed', '/learn/' + encodeURIComponent('white:Scotch Game'), true, async (p) => {
    for (let i = 0; i < 6; i += 1) {
      await p.keyboard.press('ArrowRight');
    }
  }),
  S('lesson-play', 'analysed', '/learn/' + encodeURIComponent('white:Scotch Game'), true, async (p) => {
    await p.getByRole('button', { name: 'Skip to playing' }).click();
    await p.getByRole('button', { name: 'Type a move' }).click();
    for (const [mine, theirs] of [['e4', '1... e5'], ['Nf3', '2... Nc6'], ['d4', '3... exd4']] as const) {
      await p.getByRole('textbox', { name: 'Your move' }).fill(mine);
      await p.getByRole('textbox', { name: 'Your move' }).press('Enter');
      await p.getByText(`: ${theirs}.`).waitFor();
    }
  }),
  S('lesson-memory', 'learned', '/learn/' + encodeURIComponent('white:Scotch Game'), true),
  S('opening-drill', 'drills', '/drill/' + encodeURIComponent('black:e2e4 d7d5 e4d5 d8d5 b1c3 d5a5'), true),
  S('progress', 'analysed', '/dashboard', true),
  // Step 10bb: the chart of every game: the rating tab, a dot's card open, All games, and the thin-data states
  S('progress-chart-rating', 'analysed', '/dashboard', true, async (p) => {
    await p.getByRole('button', { name: /rating$/ }).click();
  }),
  S('progress-chart-card', 'analysed', '/dashboard', false, async (p) => {
    await p.locator('.pr-chart g.dot').nth(60).hover({ force: true });
  }),
  S('progress-chart-card-rating', 'analysed', '/dashboard', false, async (p) => {
    await p.getByRole('button', { name: /rating$/ }).click();
    await p.locator('.pr-chart g.dot').nth(90).hover({ force: true });
  }),
  S('progress-chart-all', 'analysed', '/dashboard', false, async (p) => {
    await p.getByRole('button', { name: 'All games' }).click();
  }),
  // Step 10bk: one kind of mistake on the chart, its menu open, and the arrows with a long list
  S('progress-mistake-menu', 'analysed', '/dashboard', false, async (p) => {
    await p.getByRole('combobox', { name: 'The mistake on the chart' }).click();
  }),
  S('progress-mistake', 'analysed', '/dashboard', true, async (p) => {
    await p.getByRole('combobox', { name: 'The mistake on the chart' }).click();
    await p.getByRole('option', { name: 'Hung a piece' }).click();
    await p.locator('g.dot').nth(60).hover({ force: true });
  }),
  S('progress-mistake-all', 'analysed', '/dashboard', false, async (p) => {
    await p.getByRole('combobox', { name: 'The mistake on the chart' }).click();
    await p.getByRole('option', { name: 'All weak moves' }).click();
  }),
  S('progress-chart-0', 'thin0', '/dashboard'),
  S('progress-chart-1', 'thin1', '/dashboard'),
  S('progress-chart-8', 'thin8', '/dashboard'),
  S('progress-chart-200', 'big450', '/dashboard', true, async (p) => {
    await p.getByRole('button', { name: 'All the numbers' }).click();
    await p.getByRole('button', { name: '200', exact: true }).click();
    await p.getByRole('button', { name: 'Back to the answers' }).click();
  }),
  S('progress-numbers-10', 'analysed', '/dashboard', false, async (p) => {
    await p.getByRole('button', { name: 'All the numbers' }).click();
    await p.getByRole('button', { name: '10', exact: true }).click();
  }),
  S('progress-numbers-200', 'big450', '/dashboard', false, async (p) => {
    await p.getByRole('button', { name: 'All the numbers' }).click();
    await p.getByRole('button', { name: '200', exact: true }).click();
  }),
  S('progress-numbers-too-few', 'thin8', '/dashboard', false, async (p) => {
    await p.getByRole('button', { name: 'All the numbers' }).click();
  }),
  // Step 10bi: the speed choice of Progress, on a speed with too few games, and the cards' facts
  S('progress-speed-blitz', 'analysed', '/dashboard', false, async (p) => {
    await p.getByRole('button', { name: /^Blitz/ }).click();
  }),
  S('progress-speed-blitz-numbers', 'analysed', '/dashboard', false, async (p) => {
    await p.getByRole('button', { name: /^Blitz/ }).click();
    await p.getByRole('button', { name: 'All the numbers' }).click();
  }),
  S('progress-speed-all', 'analysed', '/dashboard', false, async (p) => {
    await p.getByRole('button', { name: /^All speeds/ }).click();
  }),
  S('settings', 'analysed', '/settings'),
  S('about', 'analysed', '/about'),
  S('about-numbers', 'analysed', '/about/numbers'),
];
const sizes = only ? [{ tag: `${only[1] ?? ''}`, width: Number(only[1]), height: Number(only[2]), onlyBoards: false }] : [
  { tag: '1920', width: 1920, height: 1080, onlyBoards: true },
  { tag: '1280', width: 1280, height: 720, onlyBoards: false },
];

/** Runs inside the page: sizes of what matters, and the things that go wrong quietly. */
function measure() {
  type R = { w: number; h: number; x: number; y: number };
  const vw = innerWidth;
  const vh = innerHeight;
  const rect = (e: Element): R => {
    const b = e.getBoundingClientRect();
    return { w: Math.round(b.width), h: Math.round(b.height), x: Math.round(b.x), y: Math.round(b.y) };
  };
  const ids: Record<string, number> = {};
  for (const e of document.querySelectorAll('[id]')) ids[e.id] = (ids[e.id] ?? 0) + 1;
  const dupIds = Object.entries(ids).filter(([k, n]) => n > 1 && k !== 'Path').map(([k, n]) => `${k}x${n}`);
  const boards = [...document.querySelectorAll('.board')].map(rect);
  const minis = [...document.querySelectorAll('.mini-board')].map(rect);
  const pieces = document.querySelectorAll('.board use.piece').length;
  const first = boards[0];
  const square = first ? first.w / 8 : 0;
  const bigPieces = [...document.querySelectorAll('.board use.piece')].map(rect).filter((b) => b.w > square + 1 || b.h > square + 1).length;
  const collapsedSize = [...document.querySelectorAll('*')]
    .filter((e) => {
      const cs = getComputedStyle(e);
      if (cs.containerType !== 'size' || cs.display === 'none') return false;
      const b = e.getBoundingClientRect();
      return b.width < 2 || b.height < 2;
    })
    .map((e) => e.className.toString().slice(0, 30));
  const clipped = [...document.querySelectorAll('main *')].filter((e) => {
    if (e.children.length > 0 || !e.textContent.trim()) return false;
    const cs = getComputedStyle(e);
    if (cs.display === 'none' || cs.visibility === 'hidden') return false;
    return e.scrollWidth > e.clientWidth + 2 && (cs.overflow !== 'visible' || cs.textOverflow === 'ellipsis');
  }).map((e) => e.textContent.trim().slice(0, 40));
  // what the browser adds by itself and no design has (Step 10bo, B-325, B-326): a list without marks that is
  // still indented, and a table cell that a stray rule took out of its row
  const shown = (e: Element) => e.getClientRects().length > 0;
  const leaks = [
    ...[...document.querySelectorAll('ul,ol')].filter((e) => {
      const li = e.querySelector(':scope > li');
      const marks = li !== null && getComputedStyle(li).display === 'list-item' && getComputedStyle(li).listStyleType !== 'none';
      return shown(e) && !marks && getComputedStyle(e).paddingLeft === '40px';
    }).map((e) => `indent ${e.className}`),
    ...[...document.querySelectorAll('td,th')].filter((e) => shown(e) && getComputedStyle(e).display !== 'table-cell').map((e) => `cell ${e.className}`),
  ];
  const main = document.querySelector('main');
  const area = document.querySelector('.stage-col') ?? main;
  const text = (main?.innerText || '').trim();
  return {
    vw, vh,
    mainCls: main?.className || '',
    main: main ? rect(main) : null,
    area: area ? rect(area) : null,
    pageH: document.documentElement.scrollHeight,
    hScroll: document.documentElement.scrollWidth > vw + 1,
    boards, boardShare: boards.map((b) => +(b.h / vh).toFixed(2)),
    pieces, bigPieces, minis: minis.map((b) => `${b.w}x${b.h}`),
    leaks, dupIds, collapsedSize, clippedN: clipped.length, clipped: clipped.slice(0, 4),
    textLen: text.length,
    h1: document.querySelector('main h1, main h2')?.textContent?.trim().slice(0, 40) || '',
  };
}

async function waitForServer() {
  for (let i = 0; i < 60; i++) {
    try {
      if ((await fetch(base)).ok) return;
    } catch {
      /* not up yet */
    }
    await new Promise((r) => setTimeout(r, 250));
  }
  throw new Error('the preview server did not start');
}

// Step 10bk: vite itself, not `pnpm exec`: kill() reaches only the process it started, so the server stayed behind
const server = spawn(process.execPath, [`${uiDir}/node_modules/vite/bin/vite.js`, 'preview', '--outDir', 'dist-fake', '--host', '127.0.0.1', '--port', String(PORT), '--strictPort'], { cwd: uiDir, stdio: 'ignore' });
type Result = ReturnType<typeof measure> & { screen: string; size: string; note: string; errors: string[] };
const results: Result[] = [];
let browser: Browser | undefined;
try {
  await waitForServer();
  browser = await webkit.launch();
  for (const size of sizes) {
    for (const [index, s] of screens.entries()) {
      if (index % parts !== nth - 1) continue;
      if (size.onlyBoards && !s.board) continue;
      // Step 10bf: SWEEP_ONLY=puzzle|drill draws just the screens whose name matches, for another size or theme
      if (process.env['SWEEP_ONLY'] && !new RegExp(process.env['SWEEP_ONLY']).test(s.name)) continue;
      const ctx = await browser.newContext({ viewport: { width: size.width, height: size.height }, deviceScaleFactor: scale, colorScheme: scheme });
      const page = await ctx.newPage();
      // a scene that waits for something that is not there says so soon
      page.setDefaultTimeout(10_000);
      const errors: string[] = [];
      page.on('pageerror', (e) => errors.push(String(e).slice(0, 120)));
      page.on('console', (m) => {
        if (m.type() === 'error') errors.push(m.text().slice(0, 120));
      });
      let note = '';
      try {
        await page.goto(`${base}/?scenario=${s.scenario}#${s.hash}`);
        await page.locator('main').waitFor();
        await page.waitForTimeout(900);
        if (s.act) {
          await s.act(page);
          await page.waitForTimeout(900);
        }
      } catch (e) {
        note = (String(e).split('\n')[0] ?? '').slice(0, 150);
      }
      const m = await page.evaluate(measure);
      await page.screenshot({ path: `${out}/${s.name}-${size.tag}.png` });
      results.push({ screen: s.name, size: size.tag, note, errors: errors.slice(0, 3), ...m });
      await ctx.close();
    }
  }
} finally {
  await browser?.close();
  server.kill();
}
writeFileSync(`${out}/results.json`, JSON.stringify(results, null, 1));
for (const x of results) {
  console.log(
    [
      `${x.screen} ${x.size}`,
      `main=${x.mainCls || '-'} ${x.main?.w}x${x.main?.h} in ${x.area?.w}x${x.area?.h}`,
      x.boards.length ? `board=${x.boards.map((b) => `${b.w}x${b.h}`).join(',')} (${x.boardShare.map((v) => Math.round(v * 100) + '%').join(',')}) pcs=${x.pieces} big=${x.bigPieces}` : '',
      x.minis.length ? `minis=${x.minis.length} first ${x.minis[0]}` : '',
      x.dupIds.length ? `DUPIDS ${x.dupIds.join(',')}` : '',
      x.leaks.length ? `LEAKS ${String(x.leaks.length)} ${x.leaks.slice(0, 2).join(' / ')}` : '',
      x.collapsedSize.length ? `COLLAPSED ${x.collapsedSize.join('|')}` : '',
      x.clippedN ? `clipped=${x.clippedN} ${x.clipped.slice(0, 2).join(' / ')}` : '',
      x.hScroll ? 'H-SCROLL' : '',
      `pageH=${x.pageH}`,
      `text=${x.textLen}`,
      x.note,
      x.errors.join(' ; '),
    ].filter(Boolean).join(' | '),
  );
}
console.log(`sweep: ${results.length} pictures in ${((Date.now() - started) / 1000).toFixed(0)} s, in ${out}`);
