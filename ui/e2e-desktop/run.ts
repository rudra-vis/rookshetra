// The real-app test (`make e2e-desktop`): drives the built desktop app with tauri-driver and
// WebKitWebDriver under xvfb. A local server stands in for Lichess and replays a recorded response.
//
// Flow: import from the recorded source with a live progress bar, see the games listed, close the
// app, open it again on the same data folder, and see the same games. Then (Step 8): set the engine
// depth in Settings, analyse every game with the real Stockfish, check that the review shows the
// labels `coach report` prints for the same games, and solve a puzzle made from a mistake.
import { type ChildProcess, execFileSync, spawn } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, readlinkSync, rmSync, writeFileSync } from 'node:fs';
import { createServer, type Server } from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { remote } from 'webdriverio';

const ROOT = join(import.meta.dirname, '..', '..');
// E2E_APP names another binary (the release build, to time the real thing)
const APP = process.env.E2E_APP ?? join(ROOT, 'target', 'debug', 'coach-desktop');
const SHOTS = join(ROOT, 'target', 'screens-desktop');
const CLI = join(ROOT, 'target', 'debug', 'coach');
const STOCKFISH = join(ROOT, 'vendor', 'stockfish');
/** Low, so the real engine finishes the three recorded games in about a minute. */
const DEPTH = '8';
const RECORDED = join(ROOT, 'crates', 'coach-adapters', 'tests', 'recorded', 'lichess', 'user_page.pgn');
const USER = 'DrNykterstein';
/** What the form gets as the email address; the app tells it to the game sites and to nobody else. */
const EMAIL = 'e2e@example.com';
/** A Chess.com player whose recorded games contain real mistakes (the Lichess ones are all inaccuracies). */
const CHESSCOM_USER = '7thrank_rk';
const RECORDED_CHESSCOM = join(ROOT, 'crates', 'coach-adapters', 'tests', 'recorded', 'chesscom');
/** Two parts of this test can run side by side when each has its own port; the one after it is the web view's driver. */
const DRIVER_PORT = Number(process.env.E2E_PORT ?? 4444);
/** The mock site waits this long before answering, so the "asking Lichess" bar can be seen. */
const SITE_DELAY_MS = 1500;

function fail(message: string): never {
  throw new Error(`e2e-desktop: ${message}`);
}

// The safety net under every run (B-142): the app's default data folder, used whenever
// COACH_DATA_DIR does not reach it, is inside a temporary folder, never the user's own. Set
// before any tauri-driver is spawned, because the app inherits the driver's environment.
const SANDBOX = mkdtempSync(join(tmpdir(), 'coach-e2e-home-'));
process.env.XDG_DATA_HOME = SANDBOX;
process.on('exit', () => rmSync(SANDBOX, { recursive: true, force: true }));

// Step 10bi: a stand-in for the system's opener, first on PATH, so no test run ever starts a real
// browser. It writes down the address it was given.
const OPENED = join(SANDBOX, 'opened.txt');
mkdirSync(join(SANDBOX, 'bin'));
writeFileSync(join(SANDBOX, 'bin', 'xdg-open'), `#!/bin/sh\nprintf '%s\\n' "$1" >> '${OPENED}'\n`, { mode: 0o755 });
process.env.PATH = `${join(SANDBOX, 'bin')}:${process.env.PATH ?? ''}`;

/** Step 10bi: a website link goes to the system browser and the app stays on its own page. */
async function linksPhase(browser: Browser): Promise<string> {
  const address = 'https://github.com/rudra-vis/rookshetra';
  await go(browser, '#/about');
  const link = await browser.$(`a[href="${address}"]`);
  await link.waitForDisplayed({ timeout: 20_000 });
  await link.click();
  await browser.pause(4000);
  await browser.saveScreenshot(join(SHOTS, 'link-clicked.png'));
  const at = await browser.getUrl();
  const opened = existsSync(OPENED) ? readFileSync(OPENED, 'utf8').trim() : '';
  if (at.startsWith('https://') || !(await (await browser.$('h1*=About')).isExisting())) {
    fail(`the link opened inside the app: the window is at ${at}`);
  }
  if (opened !== address) {
    fail(`the system browser was asked for ${JSON.stringify(opened)}, not ${address}`);
  }
  return `the link went to the system browser (${opened}), the app stayed at ${at}`;
}

/** Only the link check, on an empty data folder (`E2E_LINKS=1`). */
async function linksRun(): Promise<void> {
  const dir = mkdtempSync(join(tmpdir(), 'coach-e2e-links-'));
  process.env.COACH_DATA_DIR = dir;
  const driver = spawn('tauri-driver', ['--port', String(DRIVER_PORT), '--native-port', String(DRIVER_PORT + 1)], { stdio: 'inherit' });
  await waitForDriver();
  const browser = await openApp();
  mkdirSync(SHOTS, { recursive: true });
  try {
    console.log(`e2e-desktop: ${await linksPhase(browser)}`);
  } finally {
    await browser.deleteSession().catch(() => undefined);
    driver.kill();
    rmSync(dir, { recursive: true, force: true });
  }
}

async function startSite(): Promise<{ server: Server; url: string; requests: string[]; agents: Set<string> }> {
  const body = readFileSync(RECORDED);
  const requests: string[] = [];
  const agents = new Set<string>();
  const server = createServer((req, res) => {
    requests.push(req.url ?? '');
    agents.add(req.headers['user-agent'] ?? '');
    const chesscom: Record<string, string> = {
      [`/pub/player/${CHESSCOM_USER}/games/archives`]: 'archives.json',
      [`/pub/player/${CHESSCOM_USER}/games/2025/08`]: 'month_2025_08.json',
      [`/pub/player/${CHESSCOM_USER}/games/2026/08`]: 'month_2026_08.json',
    };
    const file = chesscom[req.url ?? ''];
    if (file !== undefined) {
      res.writeHead(200, { 'content-type': 'application/json' });
      res.end(readFileSync(join(RECORDED_CHESSCOM, file)));
    } else if (req.url?.startsWith(`/api/games/user/${USER}`)) {
      setTimeout(() => {
        res.writeHead(200, { 'content-type': 'application/x-chess-pgn' });
        res.end(body);
      }, SITE_DELAY_MS);
    } else {
      res.writeHead(404);
      res.end('not found');
    }
  });
  await new Promise<void>((resolve) => server.listen(0, '127.0.0.1', resolve));
  const address = server.address();
  if (address === null || typeof address === 'string') {
    fail('the mock site has no port');
  }
  return { server, url: `http://127.0.0.1:${address.port}`, requests, agents };
}

async function waitForDriver(): Promise<void> {
  for (let attempt = 0; attempt < 50; attempt += 1) {
    try {
      const response = await fetch(`http://127.0.0.1:${DRIVER_PORT}/status`);
      if (response.ok) {
        return;
      }
    } catch {
      // not listening yet
    }
    await new Promise((resolve) => setTimeout(resolve, 200));
  }
  fail(`tauri-driver did not start on port ${DRIVER_PORT}`);
}

type Browser = Awaited<ReturnType<typeof remote>>;

// A restart has to be a real one (B-179). Once, a dropped delete-session left the old app running;
// it kept saving its own running game over the new one every five seconds.

/** The processes running `binary` with `marker` ("NAME=value") in their environment. */
function running(binary: string, marker: string): number[] {
  return readdirSync('/proc')
    .filter((entry) => /^\d+$/.test(entry))
    .map(Number)
    .filter((pid) => {
      try {
        return readlinkSync(`/proc/${pid}/exe`) === binary && readFileSync(`/proc/${pid}/environ`, 'utf8').split('\0').includes(marker);
      } catch {
        return false; // gone already, or another user's
      }
    });
}

/** Gives such processes `waitMs` to leave, then ends the ones still there; returns those it ended. */
async function endLeftovers(binary: string, marker: string, waitMs = 10_000): Promise<number[]> {
  const until = Date.now() + waitMs;
  while (running(binary, marker).length > 0 && Date.now() < until) {
    await new Promise((resolve) => setTimeout(resolve, 200));
  }
  const left = running(binary, marker);
  for (const pid of left) {
    process.kill(pid, 'SIGKILL');
  }
  return left;
}

async function openApp(): Promise<Browser> {
  // only apps this run started: the same binary, under this run's sandbox (B-179)
  for (const pid of await endLeftovers(APP, `XDG_DATA_HOME=${SANDBOX}`)) {
    console.log(`e2e-desktop: app ${pid} outlived its session; ended it`);
  }
  return remote({
    hostname: '127.0.0.1',
    port: DRIVER_PORT,
    logLevel: 'warn',
    waitforTimeout: 20_000,
    capabilities: { 'tauri:options': { application: APP } } as WebdriverIO.Capabilities,
  });
}

/** What stood in the window when a run failed, so that its reason can be seen: a picture and the words of the screen. */
async function lastLook(browser: Browser | undefined): Promise<void> {
  try {
    await browser?.saveScreenshot(join(SHOTS, 'failed.png'));
    const words = await browser?.execute(() => `${location.hash}: ${document.querySelector('main')?.innerText.replace(/\s+/g, ' ').slice(0, 700) ?? ''}`);
    console.error(`e2e-desktop: the window stood at ${String(words)} (screenshot failed.png)`);
  } catch {
    // the window itself is gone: the error says the rest
  }
}

/**
 * Presses something once it has stood in one place for a moment. A page that is still loading can move it away under
 * the press: "Solve it" on Puzzles jumps up in its first 60 ms, and 1 press in 40 opened something else (B-356).
 */
async function pressWhenStill(browser: Browser, selector: string): Promise<void> {
  const element = await browser.$(selector);
  await element.waitForDisplayed({ timeout: 20_000 });
  let before = '';
  await browser.waitUntil(
    async () => {
      const { x, y } = await element.getLocation();
      const now = `${String(x)},${String(y)}`;
      const still = now === before;
      before = now;
      return still;
    },
    { timeout: 10_000, interval: 200, timeoutMsg: `${selector} does not stop moving` },
  );
  await element.click();
}

async function text(browser: Browser, selector: string): Promise<string> {
  const element = await browser.$(selector);
  await element.waitForDisplayed();
  return element.getText();
}

async function listedGames(browser: Browser): Promise<number> {
  await (await browser.$('ul[aria-label="Your games"]')).waitForDisplayed();
  return (await browser.$$('ul[aria-label="Your games"] > li')).length;
}

interface ReportRow {
  game: number;
  move: string;
  played: string;
  label: string;
}

/** The rows `coach report` prints for this database: game, move text, played move, label. */
function reportRows(dataDir: string): ReportRow[] {
  const out = execFileSync(CLI, ['report', '--db', join(dataDir, 'coach.db')], { cwd: dataDir, encoding: 'utf8' });
  const rows: ReportRow[] = [];
  for (const line of out.split('\n')) {
    // "  1     12  2026-11-14  21...     Qxe5  ... 31.2  blunder     opponent"
    const m = /^\s*\d+\s+(\d+)\s+\d{4}-\d{2}-\d{2}\s+(\d+\.{1,3})\s+(\S+)\s+(\S+)\s+[\d.]+\s+(inaccuracy|mistake|blunder)\b/.exec(line);
    if (m) {
      rows.push({ game: Number(m[1]), move: `${m[2]} ${m[3]}`, played: m[3] ?? '', label: m[5] ?? '' });
    }
  }
  return rows;
}

/**
 * Step 10f: the real window at 1280 and at 360 wide. Saves `<name>-<width>.png` and fails when the
 * page scrolls sideways at either width, so nothing is cut off. Puts the window back afterwards.
 */
async function shotAtWidths(browser: Browser, name: string, scrollTo?: string): Promise<void> {
  for (const [width, height] of [[1280, 800], [360, 740]] as const) {
    await browser.setWindowSize(width, height);
    await browser.pause(400);
    if (scrollTo) {
      // the part of the page the picture is about, brought into the window at each width
      await (await browser.$(scrollTo)).scrollIntoView({ block: 'center' });
      await browser.pause(200);
    }
    const overflow: number = await browser.execute(
      () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
    );
    await browser.saveScreenshot(join(SHOTS, `${name}-${width}.png`));
    if (overflow > 0) {
      const wide: string[] = await browser.execute(() =>
        [...document.querySelectorAll('body *')]
          .filter((e) => e.getBoundingClientRect().right > document.documentElement.clientWidth + 1)
          .slice(0, 6)
          .map((e) => `${e.tagName.toLowerCase()}.${String(e.getAttribute('class') ?? '').slice(0, 30)} right=${Math.round(e.getBoundingClientRect().right)}`),
      );
      fail(`${name} scrolls sideways by ${overflow}px at ${width} wide (${wide.join('; ')})`);
    }
    console.log(`e2e-desktop: ${name} at ${width} wide: no sideways scroll (screenshot ${name}-${width}.png)`);
  }
  await browser.setWindowSize(1280, 800);
  await browser.pause(300);
}

/**
 * Step 10g: the game cards in the real window. Like B-050 for the review board, the small boards
 * must draw the real pieces (read from the sprite under the window's Content-Security-Policy), not
 * the letters that stand in when the sprite cannot be read. Analysed games must show their numbers.
 */
async function expectCards(browser: Browser, imported: number): Promise<void> {
  await browser.waitUntil(
    async () => (await browser.$$('li.gc svg.mini-board')).length === imported,
    { timeout: 20_000, timeoutMsg: `Games shows no small board on each of the ${imported} cards` },
  );
  await browser.waitUntil(
    async () => (await browser.execute(() => document.querySelectorAll('li.gc svg.mini-board g[data-piece] path').length)) > 0,
    { timeout: 20_000, interval: 500, timeoutMsg: 'the card boards draw no pieces (is the Content-Security-Policy blocking the sprite?)' },
  );
  const seen: { letters: number; drawn: number; cards: number; accuracy: number; mistakes: number; analysed: number; links: number } =
    await browser.execute(() => ({
      letters: document.querySelectorAll('li.gc text[data-piece]').length,
      drawn: [...document.querySelectorAll<SVGGraphicsElement>('li.gc g[data-piece]')].filter((g) => g.getBBox().width > 0).length,
      cards: document.querySelectorAll('li.gc').length,
      accuracy: [...document.querySelectorAll('li.gc .gacc')].filter((t) => /^\d+% accuracy$/.test(t.textContent ?? '')).length,
      mistakes: [...document.querySelectorAll('li.gc .gtags li')].filter((t) => /^\d+ mistakes?/.test(t.textContent ?? '')).length,
      analysed: document.querySelectorAll('li.gc[data-state="analysed"]').length,
      links: document.querySelectorAll('li.gc a.site-link').length,
    }));
  if (seen.letters > 0) {
    fail(`${seen.letters} card pieces are letters: the sprite did not load in the real window`);
  }
  if (seen.drawn === 0) {
    fail('no card piece takes up room on screen');
  }
  if (seen.analysed !== seen.accuracy || seen.analysed !== seen.mistakes) {
    fail(`${seen.analysed} analysed cards but ${seen.accuracy} accuracy tags and ${seen.mistakes} mistake counts`);
  }
  console.log(
    `e2e-desktop: Games cards: ${seen.cards} cards, ${seen.drawn} real pieces drawn, ${seen.analysed} analysed with accuracy and mistakes, ${seen.links} site links`,
  );
}

/**
 * Batch 7 (10ar, 10s, 10t) in the real window, on real engine data: Moments finds blunders and a
 * move number opens the review at that move; Progress shows its counts; Start is Today with the
 * session bar walked to the done screen. Nothing here is checked by the fake client.
 */
async function coachPhase(browser: Browser, analysed: number): Promise<string> {
  // Moments: every card has a move and a "Gave up N points" line
  await go(browser, '#/games?view=moments');
  await (await browser.$('h1=Your moves')).waitForDisplayed({ timeout: 20_000 });
  const searchBar = await browser.$('#game-search');
  await searchBar.click();
  await searchBar.setValue('hung piece');
  await (await browser.$('[aria-label="What the search understood"] li')).waitForDisplayed({ timeout: 10_000 });
  await browser.waitUntil(async () => (await browser.$$('ul[aria-label="Matching moves"] li')).length > 0, {
    timeout: 20_000,
    timeoutMsg: 'Moments found no cards for "hung piece"',
  });
  const found = await browser.$$('ul[aria-label="Matching moves"] li');
  const cards = found.length;
  const firstCard = (await found[0]?.getText()) ?? '';
  if (!/Gave up [0-9.]+ points/.test(firstCard)) {
    fail(`the first Moments card has no "Gave up N points" line: ${JSON.stringify(firstCard)}`);
  }
  await shotAtWidths(browser, 'moments');
  await (await found[0]?.$('a'))?.click();
  await (await browser.$('[role="group"][aria-label="Moves"]')).waitForDisplayed({ timeout: 20_000 });
  const url: string = await browser.execute(() => window.location.hash);
  if (!/#\/games\/[0-9]+\?.*move=[0-9]+/.test(url)) {
    fail(`a Moments card opened ${url}, not a review at a move`);
  }
  await expectPieces(browser, 'review opened from Moments', 'moments-review');
  // Progress (Step 10bb) on real engine data: the chart of every game as dots, a dot's card, a click to
  // its review, the window switch and the numbers behind it
  await go(browser, '#/dashboard');
  await (await browser.$('h1=Progress')).waitForDisplayed({ timeout: 30_000 });
  const dotSelector = '[aria-label="Am I getting better?"] g.dot';
  await browser.waitUntil(async () => (await browser.$$(dotSelector)).length > 0, {
    timeout: 30_000,
    timeoutMsg: 'Progress drew no dot for any analysed game',
  });
  const dots = (await browser.$$(dotSelector)).length;
  if (dots > analysed) {
    fail(`Progress draws ${dots} dots for ${analysed} analysed games`);
  }
  await browser.saveScreenshot(join(SHOTS, 'progress.png'));
  const progressText = await (await browser.$('main')).getText();
  if (/NaN|undefined|\[object/.test(progressText)) {
    fail(`Progress shows a broken value: ${JSON.stringify(progressText.slice(0, 400))}`);
  }
  console.log(`e2e-desktop: progress text: ${JSON.stringify(progressText.slice(0, 500))}`);
  await shotAtWidths(browser, 'progress');
  // a dot's card: focusing a dot says who, when and how it went
  await browser.execute((selector: string) => (document.querySelector(selector) as SVGElement | null)?.focus(), dotSelector);
  await browser.waitUntil(
    async () => /(Won|Drawn|Lost) against /.test(await (await browser.$('[aria-label="Am I getting better?"] [role="status"]')).getText()),
    { timeout: 5_000, timeoutMsg: 'a focused dot shows no card with its game' },
  );
  await browser.saveScreenshot(join(SHOTS, 'progress-dot-card.png'));
  // the other line, when the games have a rating for it
  let rating = 'no rating line (the recorded games give none)';
  const lineSwitch = await browser.$('[aria-label="The line on the chart"]');
  const ratingTab = await lineSwitch.$('button*=rating');
  if (await ratingTab.isExisting()) {
    await ratingTab.click();
    await browser.waitUntil(async () => (await browser.execute(() => document.querySelector('[aria-label="Am I getting better?"] svg[role="group"]')?.getAttribute('aria-label') ?? '')).includes('rating'), {
      timeout: 5_000,
      timeoutMsg: 'the rating tab did not change the chart',
    });
    await browser.saveScreenshot(join(SHOTS, 'progress-rating.png'));
    await (await lineSwitch.$('button=Accuracy')).click();
    rating = 'the rating line drew and Accuracy came back';
  }
  // the window: All games, then back to the last 100
  await (await browser.$('button=All games')).click();
  await browser.waitUntil(async () => (await browser.$$(dotSelector)).length === dots, { timeout: 5_000, timeoutMsg: 'All games changed the number of dots of a short history' });
  await (await browser.$('button*=Last 100')).click();
  // a click on a dot opens that game's review
  // a transparent layer over the plot takes the click and opens the game nearest to it (by design)
  await (await browser.$('[aria-label="Am I getting better?"] rect.hit')).click();
  await (await browser.$('[role="group"][aria-label="Moves"]')).waitForDisplayed({ timeout: 20_000 });
  const opened: string = await browser.execute(() => window.location.hash);
  if (!/#\/games\/[0-9]+/.test(opened)) {
    fail(`a click on a dot opened ${opened}, not a review`);
  }
  await expectPieces(browser, 'review opened from a Progress dot', 'progress-dot-review');
  // all the numbers
  await go(browser, '#/dashboard');
  await (await browser.$('h1=Progress')).waitForDisplayed({ timeout: 30_000 });
  const numbersButton = await browser.$('button=All the numbers');
  await numbersButton.waitForDisplayed({ timeout: 10_000 });
  await numbersButton.click();
  await (await browser.$('button=Back to the answers')).waitForDisplayed({ timeout: 10_000 });
  const numbersText = await (await browser.$('main')).getText();
  if (/NaN|undefined|\[object/.test(numbersText)) {
    fail(`All the numbers shows a broken value: ${JSON.stringify(numbersText.slice(0, 400))}`);
  }
  await browser.saveScreenshot(join(SHOTS, 'progress-numbers.png'));
  await shotAtWidths(browser, 'progress-numbers');
  await (await browser.$('button=Back to the answers')).click();
  // Today once every game has been opened: opening a review marks it reviewed (10t), so nothing is left to offer
  await go(browser, '#/');
  await (await browser.$('main h1')).waitForDisplayed({ timeout: 30_000 });
  await browser.pause(1500);
  const todayHeading = await (await browser.$('main h1')).getText();
  // Step 10ax: Today counts the reviews that were opened as looked at, so it says "Done for today"
  // Step 10bi: the words of a square can be cut to fit it, and WebKit's driver leaves such a paragraph
  // out of getText: read the paragraphs themselves, and only those that have a height on the screen
  const todayWords: string = await browser.execute(() =>
    [...document.querySelectorAll('main p')]
      .filter((p) => p.getBoundingClientRect().height > 8)
      .map((p) => p.textContent ?? '')
      .join(' | '),
  );
  if (todayHeading !== 'Done for today' || !/You looked at \d+ games?\./.test(todayWords)) {
    await browser.saveScreenshot(join(SHOTS, 'today-unexpected.png'));
    fail(`Today after every game was opened says ${JSON.stringify(todayHeading)}: ${JSON.stringify(todayWords.slice(0, 300))}`);
  }
  await browser.saveScreenshot(join(SHOTS, 'today-nothing.png'));
  await shotAtWidths(browser, 'today-nothing');
  return `Moments "hung piece" gave ${cards} cards and a card opened ${url}; Progress drew ${dots} dots, a dot's card, ${rating}, the window switch, a click to a review and All the numbers; Today after every game was opened says "Done for today" and counts the games looked at`;
}

/**
 * Step 10t in the real window, on a copy of real games (E2E_TODAY_COPY): Start is Today, Start session
 * walks every step with the bar and ends on "Done for today". The step list is whatever the data
 * gives; the walk must match it. The main run cannot do this: opening a review marks the game
 * reviewed, so by the time its games are analysed nothing is left to offer.
 */
async function todayPhase(browser: Browser): Promise<string> {
  await go(browser, '#/');
  try {
    await (await browser.$('h1=Three things to train today')).waitForDisplayed({ timeout: 30_000 });
  } catch (error) {
    await browser.saveScreenshot(join(SHOTS, 'today-missing.png'));
    const seen: string = await browser.execute(() => `${window.location.hash} | ${document.body.innerText.slice(0, 400)}`);
    fail(`Start never showed "Today": ${JSON.stringify(seen)} (${String(error)})`);
  }
  const start = await browser.$('button=Start training');
  await start.waitForDisplayed({ timeout: 10_000 });
  const game = await (await browser.$('[aria-label="Part 3: One game"]')).isExisting();
  await browser.saveScreenshot(join(SHOTS, 'today.png'));
  await shotAtWidths(browser, 'today');
  await start.click();
  const bar = await browser.$('[aria-label="Today\'s session"]');
  await bar.waitForDisplayed({ timeout: 20_000 });
  const steps = Number(/of ([0-9]+)/.exec(await bar.getText())?.[1] ?? '0');
  let seen = 1;
  for (let i = 0; i < 40; i += 1) {
    if (await (await bar.$('button=Finish')).isExisting()) {
      break;
    }
    await (await bar.$('button=Next')).click();
    seen += 1;
    await browser.pause(300);
    await bar.waitForDisplayed({ timeout: 20_000 });
  }
  if (seen !== steps) {
    fail(`the session bar said ${steps} steps and walked ${seen}`);
  }
  await browser.pause(500);
  await browser.saveScreenshot(join(SHOTS, 'today-last-step.png'));
  await (await bar.$('button=Finish')).click();
  await (await browser.$('h1=Done for today')).waitForDisplayed({ timeout: 20_000 });
  await browser.saveScreenshot(join(SHOTS, 'today-done.png'));
  await (await browser.$('button=Back to Today')).click();
  await browser.waitUntil(async () => (await (await browser.$('main h1')).getText()) !== 'Done for today', { timeout: 30_000, timeoutMsg: 'Back to Today stayed on the done screen' });
  return `Today offered ${steps} steps (a game to look at: ${game}), the bar walked all ${seen} and ended on "Done for today"`;
}

async function todayCopyRun(copy: string): Promise<void> {
  const dir = join(ROOT, copy);
  if (!copy.startsWith('target/') || !existsSync(join(dir, 'coach.db'))) {
    fail('E2E_TODAY_COPY must be a data folder under target/');
  }
  process.env.COACH_DATA_DIR = dir;
  process.env.COACH_STOCKFISH = STOCKFISH;
  const driver = spawn('tauri-driver', ['--port', String(DRIVER_PORT), '--native-port', String(DRIVER_PORT + 1)], { stdio: 'inherit' });
  await waitForDriver();
  const browser = await openApp();
  mkdirSync(SHOTS, { recursive: true });
  try {
    // names are kept beside the database, not in it, so a copy of the database starts at the first-run page
    const saved = await invokeCommand<Record<string, unknown>>(browser, 'get_settings');
    await invokeCommand(browser, 'save_settings', { settings: { ...saved, lichess_username: 'copy_player' } });
    const plan = await invokeCommand<{ steps: { kind: string }[]; reviews: { puzzles: number; endgames: number; lines: number }; new_puzzles: { ids: number[] } | null; game: { game: number } | null }>(browser, 'today_page');
    console.log(`e2e-desktop: today copy: plan has ${String(plan.steps.length)} steps, reviews ${JSON.stringify(plan.reviews)}, ${String(plan.new_puzzles?.ids.length ?? 0)} new puzzles, game ${String(plan.game?.game ?? 0)}`);
    if (plan.steps.length === 0) {
      fail('the copy has nothing to do today, so no session could be walked');
    }
    const line = await todayPhase(browser);
    console.log(`e2e-desktop: today copy: ${line}`);
  } finally {
    await browser.deleteSession().catch(() => undefined);
    driver.kill();
  }
}

/**
 * Step 10bi, on a work copy of the real data (`E2E_LOOK_COPY=target/real-db-23-10bi`): every screen
 * the step changed, at 1280x720, 1100x760 and 1920x1080, saved as `look-<theme>-<screen>-<width>.png`.
 * A drill and a game are started on the copy, pictured and dropped. `E2E_LOOK_THEME` names the run.
 */
async function lookCopyRun(copy: string): Promise<void> {
  const dir = join(ROOT, copy);
  if (!copy.startsWith('target/') || !existsSync(join(dir, 'coach.db'))) {
    fail('E2E_LOOK_COPY must be a data folder under target/');
  }
  process.env.COACH_DATA_DIR = dir;
  process.env.COACH_STOCKFISH = STOCKFISH;
  const theme = process.env.E2E_LOOK_THEME ?? 'dark';
  const driver = spawn('tauri-driver', ['--port', String(DRIVER_PORT), '--native-port', String(DRIVER_PORT + 1)], { stdio: 'inherit' });
  await waitForDriver();
  const browser = await openApp();
  mkdirSync(SHOTS, { recursive: true });
  const sizes = [[1280, 720], [1100, 760], [1920, 1080]] as const;
  /** `menu`: the button of a menu. It keeps the place it opened at, so it is opened again at each size. */
  const shoot = async (name: string, menu?: string) => {
    for (const [width, height] of sizes) {
      await browser.setWindowSize(width, height);
      await browser.pause(900);
      if (menu !== undefined) {
        await (await browser.$(menu)).click();
        await browser.pause(400);
      }
      const seen = await browser.execute(() => ({
        side: document.documentElement.scrollWidth - document.documentElement.clientWidth,
        broken: /NaN|undefined|\[object|\d{4}-\d{2}-\d{2}/.exec(document.querySelector('main')?.textContent ?? '')?.[0] ?? '',
        bg: getComputedStyle(document.body).backgroundColor,
      }));
      await browser.saveScreenshot(join(SHOTS, `look-${theme}-${name}-${width}.png`));
      console.log(`e2e-desktop: look ${theme} ${name} ${width}: sideways ${seen.side}px, broken ${JSON.stringify(seen.broken)}, background ${seen.bg}`);
      if (menu !== undefined) {
        await browser.keys('Escape');
      }
    }
  };
  const open = async (hash: string, ready: string) => {
    await go(browser, hash);
    await (await browser.$(ready)).waitForDisplayed({ timeout: 60_000 });
    await browser.pause(800);
  };
  const drop = async () => {
    await invokeCommand(browser, 'play_resign').catch(() => undefined);
    await invokeCommand(browser, 'play_discard').catch(() => undefined);
  };
  try {
    const saved = await invokeCommand<Record<string, unknown>>(browser, 'get_settings');
    await invokeCommand(browser, 'save_settings', { settings: { ...saved, lichess_username: 'copy_player', theme } });
    await drop();
    // the app reads the theme when it opens
    await browser.refresh();
    await open('#/', 'main h1');
    await browser.pause(1500);
    await shoot('today');
    await open('#/games', 'ul[aria-label="Your games"]');
    await shoot('games');
    await (await browser.$$('ul[aria-label="Your games"] > li a[href*="#/games/"]'))[0]?.click();
    await (await browser.$('[role="group"][aria-label="Moves"]')).waitForDisplayed({ timeout: 60_000 });
    await browser.pause(1500);
    await shoot('review');
    // the screens of Step 10br: a mistake's card, the three-dot menu, the help window, the openings and a lesson
    await browser.keys(']');
    await browser.pause(1500);
    await shoot('card');
    await shoot('menu', '[aria-label="More about this game"]');
    await (await browser.$('[aria-label="How to read the card"]')).click();
    // the menus of this page are dialogs too: ask for the help window by its name
    await (await browser.$('[role="dialog"][aria-label="How to read the card"]')).waitForDisplayed({ timeout: 10_000 });
    await shoot('help');
    await (await browser.$('button=Got it')).click();
    await open('#/openings', 'h1=Openings');
    await browser.pause(1000);
    await shoot('openings');
    await open('#/openings/Scotch%20Game?side=white', '//main//h2[.="Scotch Game"]');
    await browser.pause(1000);
    await shoot('opening');
    await open(`#/learn/${encodeURIComponent('white:Scotch Game')}`, '//main//h2[.="Scotch Game"]');
    await browser.pause(1500);
    await shoot('lesson');
    await open('#/puzzles', 'h1=Puzzles');
    await pressWhenStill(browser, '//a[.="Solve it" or .="Go on"]');
    await (await browser.$('p.story')).waitForDisplayed({ timeout: 60_000 });
    await browser.pause(1000);
    await shoot('puzzle');
    await open('#/practice/fork', 'p.story');
    await shoot('practice');
    await open('#/dashboard', 'h1=Progress');
    for (const speed of ['Rapid', 'Blitz', 'All speeds']) {
      // the speed chips come before the chart tabs, which also say a speed
      const button = (await browser.$$(`button*=${speed}`))[0];
      if (button) {
        const clicked = Date.now();
        await button.click();
        await browser.pause(150);
        await (await browser.$('[aria-label="Am I getting better?"]')).waitForDisplayed({ timeout: 120_000, interval: 100 });
        console.log(`e2e-desktop: look ${theme} progress after ${speed}: drawn again in ${String(Date.now() - clicked)} ms`);
        await shoot(`progress-${speed.split(' ')[0]?.toLowerCase() ?? ''}`);
      }
    }
    await open('#/about', 'h1=About Rookshetra');
    await shoot('about');
    await open('#/play', '[aria-label="Endgame drills"]');
    await (await browser.$('//section[@aria-label="Endgame drills"]//button[.="Play it"]')).click();
    await (await browser.$('button*=Resign')).waitForDisplayed({ timeout: 60_000 });
    await browser.pause(1500);
    await shoot('drill');
    await drop();
    await open('#/dashboard', 'h1=Progress');
    await open('#/play', 'button=Start game');
    await (await browser.$('button=Start game')).click();
    await (await browser.$('button*=Resign')).waitForDisplayed({ timeout: 60_000 });
    await browser.pause(2500);
    await shoot('play');
    await drop();
  } finally {
    await browser.deleteSession().catch(() => undefined);
    driver.kill();
  }
}

/**
 * Batch 7 part 2, stage 5, on a copy of the real data (`E2E_REAL_COPY=target/real-db-22`): the Puzzles
 * hub, one puzzle, Progress (both tabs, a dot's card, All games), All the numbers at every window choice,
 * Openings, Today and Games. Only looks: nothing is changed or played. Pictures are `real22-*.png`.
 */
async function realScreensRun(copy: string): Promise<void> {
  const dir = join(ROOT, copy);
  if (!copy.startsWith('target/') || !existsSync(join(dir, 'coach.db'))) {
    fail('E2E_REAL_COPY must be a data folder under target/');
  }
  process.env.COACH_DATA_DIR = dir;
  process.env.COACH_STOCKFISH = STOCKFISH;
  const driver = spawn('tauri-driver', ['--port', String(DRIVER_PORT), '--native-port', String(DRIVER_PORT + 1)], { stdio: 'inherit' });
  await waitForDriver();
  const browser = await openApp();
  mkdirSync(SHOTS, { recursive: true });
  const broken = async (what: string) => {
    const t = await (await browser.$('main')).getText();
    if (/NaN|undefined|\[object/.test(t)) {
      fail(`${what} shows a broken value: ${JSON.stringify(t.slice(0, 300))}`);
    }
    return t.replace(/\s+/g, ' ').slice(0, 260);
  };
  const shot = (name: string) => browser.saveScreenshot(join(SHOTS, `real22-${name}.png`));
  try {
    const saved = await invokeCommand<Record<string, unknown>>(browser, 'get_settings');
    await invokeCommand(browser, 'save_settings', { settings: { ...saved, lichess_username: 'copy_player' } });
    for (const [name, args] of [['progress_page', { all: false }], ['progress_page', { all: true }], ['progress_page', { all: false }], ['today_page', {}], ['dashboard', {}], ['openings_report', {}]] as [string, Record<string, unknown>][]) {
      const t0 = Date.now();
      await invokeCommand(browser, name, args);
      console.log(`e2e-desktop: real timing: ${name} ${JSON.stringify(args)} took ${String(Date.now() - t0)} ms`);
    }
    // Puzzles hub and one puzzle
    await go(browser, '#/puzzles');
    await (await browser.$('h1=Puzzles')).waitForDisplayed({ timeout: 30_000 });
    await browser.pause(1200);
    console.log(`e2e-desktop: real puzzles hub: ${await broken('the Puzzles hub')}`);
    await shot('puzzles-hub');
    await pressWhenStill(browser, 'a=Solve it');
    await (await browser.$('h2*=Find')).waitForDisplayed({ timeout: 30_000 });
    await browser.pause(1000);
    const pieces = await browser.execute(() => document.querySelectorAll('.board svg [data-piece], .board .piece, svg.cm-chessboard .piece').length);
    console.log(`e2e-desktop: real puzzle: ${pieces} pieces on the board; ${await broken('the puzzle')}`);
    await shot('puzzle');
    // Progress
    await go(browser, '#/dashboard');
    await (await browser.$('h1=Progress')).waitForDisplayed({ timeout: 30_000 });
    const dotSelector = '[aria-label="Am I getting better?"] g.dot';
    await browser.pause(1500);
    const dots = (await browser.$$(dotSelector)).length;
    console.log(`e2e-desktop: real progress (accuracy tab): ${dots} dots; ${await broken('Progress')}`);
    await shot('progress');
    if (dots > 0) {
      await browser.execute((sel: string) => (document.querySelector(sel) as SVGElement | null)?.focus(), dotSelector);
      await browser.pause(600);
      console.log(`e2e-desktop: real dot card (accuracy): ${await text(browser, '[aria-label="Am I getting better?"] [role="status"]')}`);
      await shot('progress-dot-card');
    }
    const tabs = await browser.$('[aria-label="The line on the chart"]');
    const ratingTab = await tabs.$('button*=rating');
    if (await ratingTab.isExisting()) {
      await ratingTab.click();
      await browser.pause(900);
      const rdots = (await browser.$$(dotSelector)).length;
      console.log(`e2e-desktop: real progress (rating tab): ${rdots} dots; ${await broken('Progress rating')}`);
      await shot('progress-rating');
      if (rdots > 0) {
        await browser.execute((sel: string) => (document.querySelector(sel) as SVGElement | null)?.focus(), dotSelector);
        await browser.pause(600);
        console.log(`e2e-desktop: real dot card (rating): ${await text(browser, '[aria-label="Am I getting better?"] [role="status"]')}`);
        await shot('progress-dot-card-rating');
      }
      await (await tabs.$('button=Accuracy')).click();
    } else {
      console.log('e2e-desktop: real progress: no rating tab for these games');
    }
    const clicked = Date.now();
    await (await browser.$('button=All games')).click();
    await browser.waitUntil(async () => (await browser.$$(dotSelector)).length > 0, { timeout: 120_000, interval: 250, timeoutMsg: 'All games drew no dot within 120 s' });
    console.log(`e2e-desktop: real progress, All games drew its dots after ${String(Date.now() - clicked)} ms`);
    await browser.pause(600);
    const alldots = (await browser.$$(dotSelector)).length;
    console.log(`e2e-desktop: real progress, All games: ${alldots} dots; ${await broken('Progress, all games')}`);
    await shot('progress-all');
    const back = Date.now();
    await (await browser.$('button*=Last 100')).click();
    await browser.waitUntil(async () => (await browser.$$(dotSelector)).length > 0 && !(await (await browser.$('main')).getText()).includes('Loading your progress'), { timeout: 120_000, interval: 250, timeoutMsg: 'Last 100 games did not load' });
    console.log(`e2e-desktop: real progress, Last 100 games back after ${String(Date.now() - back)} ms`);
    // All the numbers at every window choice
    await (await browser.$('button=All the numbers')).click();
    await (await browser.$('button=Back to the answers')).waitForDisplayed({ timeout: 10_000 });
    await browser.waitUntil(async () => !(await (await browser.$('main')).getText()).includes('Loading your progress'), { timeout: 120_000, interval: 250, timeoutMsg: 'the numbers did not load' });
    for (const n of ['10', '25', '50', '100', '200']) {
      const choice = await browser.$(`button=${n}`);
      await choice.waitForDisplayed({ timeout: 10_000 });
      const disabled = (await choice.getAttribute('aria-disabled')) === 'true' || !(await choice.isEnabled());
      if (disabled) {
        console.log(`e2e-desktop: real numbers window ${n}: greyed (not enough games)`);
        continue;
      }
      const at = Date.now();
      await choice.click();
      await browser.waitUntil(async () => !(await (await browser.$('main')).getText()).includes('Loading your progress'), { timeout: 120_000, interval: 250, timeoutMsg: `the numbers at ${n} did not load` });
      console.log(`e2e-desktop: real numbers window ${n} loaded after ${String(Date.now() - at)} ms`);
      await browser.pause(500);
      console.log(`e2e-desktop: real numbers window ${n}: ${await broken(`All the numbers at ${n}`)}`);
      await shot(`numbers-${n}`);
    }
    await (await browser.$('button=Back to the answers')).click();
    // Openings, Today, Games
    await go(browser, '#/openings');
    await (await browser.$('h1=Openings')).waitForDisplayed({ timeout: 30_000 });
    await browser.pause(1200);
    console.log(`e2e-desktop: real openings: ${await broken('Openings')}`);
    await shot('openings');
    // his own ones come first since Step 10bs, and every opening is one press away
    await (await browser.$('button*=All ')).click();
    await browser.pause(800);
    console.log(`e2e-desktop: real openings, all: ${await broken('Openings, All')}`);
    await shot('openings-all');
    await (await browser.$('button*=Played')).click();
    await browser.pause(800);
    console.log(`e2e-desktop: real openings, played: ${await broken('Openings, Played')}`);
    await shot('openings-played');
    await go(browser, '#/');
    await browser.pause(2000);
    console.log(`e2e-desktop: real today: ${await broken('Today')}`);
    await shot('today');
    await go(browser, '#/games');
    await (await browser.$('h1=Your games')).waitForDisplayed({ timeout: 30_000 });
    await browser.pause(1200);
    console.log(`e2e-desktop: real games: ${await broken('Games')}`);
    await shot('games');
  } finally {
    await browser.deleteSession().catch(() => undefined);
    driver.kill();
  }
}

async function go(browser: Browser, hash: string): Promise<void> {
  await browser.execute((h: string) => {
    window.location.hash = h;
  }, hash);
}

/**
 * The review card's squares (Step 10bm), one for each move, with its name and grade read from the
 * words a screen reader gets: "4. Qh5, Blunder".
 */
async function tiles(browser: Browser): Promise<{ ply: number; text: string; grade: string; shown: string; colour: string }[]> {
  return browser.execute(() =>
    [...document.querySelectorAll('[data-tiles] button[data-tile]')].map((b) => {
      const [move = '', grade = ''] = (b.querySelector('.visually-hidden')?.textContent ?? '').split(', ');
      const shown = (b.querySelector('span[aria-hidden]')?.textContent ?? '').trim();
      return { ply: Number(b.getAttribute('data-tile')), text: move, grade: grade.toLowerCase(), shown, colour: (b as HTMLElement).style.getPropertyValue('--g') };
    }),
  );
}

/** Presses the first square with one of these grades; false when the game has none. */
async function pressGrade(browser: Browser, grades: string[]): Promise<boolean> {
  const tile = (await tiles(browser)).find((t) => grades.includes(t.grade));
  if (tile === undefined) {
    return false;
  }
  await (await browser.$(`[data-tiles] button[data-tile="${tile.ply}"]`)).click();
  return true;
}

/**
 * The grade the review shows on each of the user's moves: `{ "21... Qxe5": "blunder" }`. Book and
 * Miss take the place of the label underneath (docs/grades.md), so `coach report` still lists it.
 */
async function shownLabels(browser: Browser): Promise<Record<string, string>> {
  await (await browser.$('[role="group"][aria-label="Moves"]')).waitForDisplayed();
  return Object.fromEntries((await tiles(browser)).filter((t) => t.grade !== '').map((t) => [t.text, t.grade]));
}

/** What the real window draws for the move being shown (Step 10c). */
async function boardMarks(browser: Browser): Promise<{ tinted: number; mark: string | null; arrows: number; grade: string | null }> {
  return browser.execute(() => ({
    tinted: document.querySelectorAll('.board .markers [class*="marker-grade-"]').length,
    mark: document.querySelector('.board-mark')?.getAttribute('data-grade') ?? null,
    arrows: document.querySelectorAll('.board .arrows .arrow-success').length,
    grade: (document.querySelector('[role="group"][aria-label="Moves"] button[aria-current="step"]')?.getAttribute('aria-label') ?? '').split(', ')[1]?.toLowerCase() ?? null,
  }));
}

/**
 * Finds a move with this grade in any of the games, opens it, checks what the board draws and
 * saves a screenshot of the real window. Returns false when no game has such a move.
 */
async function shotAtGrade(browser: Browser, gameIds: number[], grade: string, shot: string): Promise<boolean> {
  for (const id of gameIds) {
    await go(browser, `#/games/${id}`);
    await (await browser.$('[role="group"][aria-label="Moves"]')).waitForDisplayed({ timeout: 20_000 });
    if (!(await pressGrade(browser, [grade]))) {
      continue;
    }
    await expectPieces(browser, `review at a ${grade}`, shot);
    const m = await boardMarks(browser);
    const mistake = ['inaccuracy', 'mistake', 'miss', 'blunder'].includes(grade);
    if (m.tinted !== 2 || m.mark !== grade || m.arrows !== (mistake ? 1 : 0)) {
      fail(`game ${id} at a ${grade}: the board shows ${JSON.stringify(m)}, expected 2 tinted squares, mark ${grade}, ${mistake ? 1 : 0} arrow`);
    }
    return true;
  }
  return false;
}

async function analyseAll(browser: Browser, ids: number[]): Promise<void> {
  for (const id of ids) {
    await go(browser, `#/games/${id}`);
    await (await browser.$('h1')).waitForDisplayed();
    const analyse = await browser.$('button=Analyse this game');
    if (await analyse.isExisting()) {
      // the background queue may finish this game between the check and the click: then there is nothing to click
      await analyse.click().catch(() => undefined);
    }
    // the real engine works through every position, then looks for puzzles
    // the background queue may analyse this game while the screen is open; the screen does not
    // refresh by itself, so open it again now and then
    let lastOpened = Date.now();
    await browser.waitUntil(async () => {
      // the heading is "Analysing now" while the engine is on it (Step 10bp)
      const waits = await browser.execute(() => [...document.querySelectorAll('h2')].some((h) => ['Not analysed yet', 'Analysing now'].includes(h.textContent ?? '')));
      if (!waits) {
        return true;
      }
      if (Date.now() - lastOpened > 8000) {
        lastOpened = Date.now();
        await go(browser, '#/games');
        await go(browser, `#/games/${id}`);
      }
      return false;
    }, {
      timeout: 240_000,
      interval: 1000,
      timeoutMsg: `game ${id} was not analysed in time`,
    });
  }
}

/**
 * B-050: the pieces must really be drawn in the real window. The browser tests have no
 * Content-Security-Policy, so they cannot see a board the policy leaves empty. A screenshot is
 * saved under target/screens-desktop/ for a person to look at.
 */
async function expectPieces(browser: WebdriverIO.Browser, where: string, shot: string): Promise<void> {
  // A piece element exists even when its sprite never loaded (it then points at nothing and draws
  // nothing), so count only pieces that take up room on screen.
  const drawn = () =>
    browser.execute(() => {
      const pieces = [...document.querySelectorAll<SVGGraphicsElement>('.cm-chessboard .piece')];
      return { all: pieces.length, visible: pieces.filter((p) => p.getBBox().width > 0 && p.getBBox().height > 0).length };
    });
  await browser.waitUntil(async () => (await drawn()).visible >= 2, {
    timeout: 20_000,
    interval: 500,
    timeoutMsg: `${where}: the board draws no pieces (is the Content-Security-Policy blocking its sprite?)`,
  });
  const { all, visible } = await drawn();
  if (visible !== all) {
    fail(`${where}: ${all} pieces are on the board but only ${visible} are drawn`);
  }
  mkdirSync(SHOTS, { recursive: true });
  // a click on a move chip scrolls the page; show the board from the top
  await browser.execute(() => window.scrollTo(0, 0));
  // a new board is drawn in steps for about a tenth of a second: frame, squares, pieces, its last size
  await browser.pause(300);
  await browser.saveScreenshot(join(SHOTS, `${shot}.png`));
  console.log(`e2e-desktop: ${where}: ${visible} pieces drawn (screenshot ${shot}.png)`);
}


/** The reasons in the order the app lists them, as `coach facts` and the Numbers tab word them. */
const REASONS = ['Missed a mate', 'Greedy capture', 'Hung a piece', 'Ignored a threat', 'Missed the only good move', 'Missed a win', 'Time trouble', 'Silly (an easy position)', 'Other'];

/**
 * Step 10an: in the real window, the Numbers tab of every analysed game says what `coach facts`
 * prints from the same database (the facts the app saved when its analysis finished): the reasons
 * of the user's weak moves and the turning point. Saves `review-why-1280.png` and
 * `review-why-360.png` of a game that has both.
 */
async function factsPhase(browser: Browser, gameIds: number[], dataDir: string): Promise<string> {
  let reasons = 0;
  let turns = 0;
  let without = 0;
  let shot: number | null = null;
  for (const id of gameIds) {
    const out = execFileSync(CLI, ['facts', String(id), '--db', join(dataDir, 'coach.db')], { cwd: dataDir, encoding: 'utf8' });
    const side = /you are (White|Black)/.exec(out)?.[1];
    if (!side) {
      fail(`coach facts ${id} does not say which side is yours: ${out.slice(0, 200)}`);
    }
    const lines = out.split('\n').filter((l) => /^\d+\./.test(l));
    const mine = lines.filter((l) => /^\d+\.\.\./.test(l) === (side === 'Black'));
    const want = REASONS.map((label) => [label, mine.filter((l) => l.includes(label)).length] as const)
      .filter(([, n]) => n > 0)
      .map(([label, n]) => `${label} ${n}`);
    const turned = lines.find((l) => l.includes('[turning point]'));
    const wantTurn = turned ? `Turning point: move ${parseInt(turned, 10)}` : null;
    await go(browser, `#/games/${id}`);
    // the numbers are one window behind "More about this game" (Step 10ax)
    await (await browser.$('button[aria-label="More about this game"]')).waitForDisplayed({ timeout: 20_000 });
    await (await browser.$('button[aria-label="More about this game"]')).click();
    await (await browser.$('button*=The game in numbers')).click();
    await (await browser.$('.why-panel')).waitForExist({ timeout: 20_000 });
    const shown = await browser.execute(() => ({
      why: [...document.querySelectorAll('ul[aria-label="Reasons"] li')].map((li) => `${li.children[0]?.textContent} ${li.children[1]?.textContent}`),
      turn: document.querySelector('.turning-point strong')?.textContent ?? null,
    }));
    if (JSON.stringify(shown.why) !== JSON.stringify(want) || shown.turn !== wantTurn) {
      fail(`game ${id}: the Numbers tab shows ${JSON.stringify(shown)}; coach facts says ${JSON.stringify({ why: want, turn: wantTurn })}`);
    }
    reasons += want.length > 0 ? 1 : 0;
    turns += wantTurn ? 1 : 0;
    without += wantTurn ? 0 : 1;
    if (shot === null && want.length > 0 && wantTurn) {
      shot = id;
      for (const [width, height] of [[1280, 800], [360, 740]] as const) {
        await browser.setWindowSize(width, height);
        await browser.pause(500);
        await browser.execute(() => document.querySelector('.why-panel')?.scrollIntoView({ block: 'start' }));
        await browser.pause(300);
        const overflow: number = await browser.execute(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
        if (overflow > 0) {
          fail(`the Numbers tab scrolls sideways by ${overflow}px at ${width} wide`);
        }
        await browser.saveScreenshot(join(SHOTS, `review-why-${width}.png`));
      }
      await browser.setWindowSize(1280, 800);
      await browser.pause(300);
      console.log(`e2e-desktop: facts of game ${id}: ${JSON.stringify(shown)}`);
    }
    await browser.keys('Escape');
  }
  if (reasons === 0 || shot === null) {
    fail(`no recorded game shows both a reason and a turning point (${reasons} with reasons, ${turns} with a turning point)`);
  }
  return `${gameIds.length} games: the Numbers tab equals coach facts; ${reasons} with reasons, ${turns} with a turning point, ${without} without`;
}

/**
 * Step 10y: the review in the real window at 1920 x 1080 (the X screen is that size, see the
 * Makefile). Fails when the page scrolls, the board is under 640 px wide, or the eval bar is
 * missing. Saves `real-review-1920.png`. Puts the window back at 1280 x 800.
 */
async function reviewLayoutPhase(browser: Browser, gameId: number): Promise<void> {
  await browser.setWindowSize(1920, 1080);
  await browser.pause(500);
  await go(browser, `#/games/${gameId}`);
  await (await browser.$('[role="group"][aria-label="Moves"]')).waitForDisplayed({ timeout: 20_000 });
  await (await browser.$$('[role="group"][aria-label="Moves"] button'))[0]?.click();
  await browser.pause(500);
  const m = await browser.execute(() => {
    const box = (sel: string) => document.querySelector(sel)?.getBoundingClientRect() ?? null;
    const board = box('.board-wrap');
    return {
      inner: [window.innerWidth, window.innerHeight],
      scroll: [document.documentElement.scrollWidth, document.documentElement.scrollHeight],
      board: board ? [Math.round(board.width), Math.round(board.bottom)] : null,
      bar: document.querySelector('[data-testid="eval-bar"]')?.textContent ?? null,
      graphBottom: box('.graph svg')?.bottom ?? null,
      movesBottom: box('[role="group"][aria-label="Moves"]')?.bottom ?? null,
    };
  });
  mkdirSync(SHOTS, { recursive: true });
  await browser.saveScreenshot(join(SHOTS, 'real-review-1920.png'));
  console.log(`e2e-desktop: review at 1920 x 1080: ${JSON.stringify(m)} (screenshot real-review-1920.png)`);
  if (m.board === null || (m.board[0] ?? 0) < 640) {
    fail(`the board is ${m.board?.[0] ?? 'missing'} px wide at ${m.inner[0]} x ${m.inner[1]}; it must be at least 640`);
  }
  if ((m.scroll[1] ?? 0) > (m.inner[1] ?? 0) + 1) {
    fail(`the review scrolls at ${m.inner[0]} x ${m.inner[1]}: the page is ${m.scroll[1]} px tall`);
  }
  if (m.bar === null || !/^([+-]\d+\.\d|-?M\d+)$/.test(m.bar.trim())) {
    fail(`the eval bar shows ${JSON.stringify(m.bar)}, not a score`);
  }
  await browser.setWindowSize(1280, 800);
  await browser.pause(300);
}

/**
 * Step 10aa: no screen loses its place. Search "lost" on Games, open a game, step to move 4, go
 * back (the list comes back with the same words and cards), forward (the review at move 4), then
 * reload (still move 4). Back is tried with Alt+Left, the way a person would, and the button is the
 * fallback if the driver cannot send the chord; the result says which was used.
 */
async function navigationPhase(browser: Browser): Promise<string> {
  const hash = () => browser.execute(() => window.location.hash);
  await go(browser, '#/games');
  await (await browser.$('h1=Your games')).waitForDisplayed({ timeout: 20_000 });
  const bar = await browser.$('#game-search');
  await bar.click();
  await bar.setValue('lost');
  await browser.waitUntil(async () => (await hash()) === '#/games?q=lost', { timeout: 5_000, timeoutMsg: `the address did not take the words: ${await hash()}` });
  await browser.waitUntil(async () => (await browser.$$('[aria-label="What the search understood"] li')).length === 1, { timeout: 5_000 });
  const cardsBefore = (await browser.$$('li.gc')).length;
  const link = await (await browser.$$('li.gc'))[0]?.$('a.gopen');
  await link?.click();
  await (await browser.$('[role="group"][aria-label="Moves"]')).waitForDisplayed({ timeout: 20_000 });
  // the review reopens at the last move looked at, which an earlier phase may have left anywhere
  // (B-103): start from the beginning
  const rewind = await browser.$('button[aria-label="One move back"]');
  for (let i = 0; i < 300 && (await rewind.isEnabled()); i += 1) {
    await rewind.click();
  }
  for (let i = 0; i < 4; i += 1) {
    await (await browser.$('button[aria-label="One move on"]')).click();
  }
  // the address is read after the wait failed: a message built before it showed the start only (B-103)
  await browser.waitUntil(async () => /\?q=lost&move=4$/.test(await hash()), { timeout: 5_000 }).catch(async () => {
    const current = await browser.execute(() => document.querySelector('[role="group"][aria-label="Moves"] [aria-current="step"]')?.getAttribute('aria-label') ?? 'none');
    fail(`the review address is ${await hash()} and the current move is ${current}, not move 4`);
  });
  const reviewHash = await hash();
  // Back with the keyboard, else with the button
  let used = 'Alt+Left';
  await browser.keys(['Alt', 'ArrowLeft']);
  await browser.keys(['']);
  try {
    await browser.waitUntil(async () => (await hash()) === '#/games?q=lost', { timeout: 2_000 });
  } catch {
    used = 'the Back button (the driver did not send Alt+Left)';
    await (await browser.$('button[aria-label="Go back"]')).click();
    await browser.waitUntil(async () => (await hash()) === '#/games?q=lost', { timeout: 5_000, timeoutMsg: `Back left the address at ${await hash()}` });
  }
  await browser.waitUntil(async () => (await browser.$$('li.gc')).length === cardsBefore, { timeout: 5_000, timeoutMsg: 'the list did not come back with the same cards' });
  if ((await bar.getValue()) !== 'lost') {
    fail(`after Back the search bar holds ${JSON.stringify(await bar.getValue())}, not "lost"`);
  }
  await browser.saveScreenshot(join(SHOTS, 'navigation-back.png'));
  await (await browser.$('button[aria-label="Go forward"]')).click();
  await browser.waitUntil(async () => (await hash()) === reviewHash, { timeout: 5_000, timeoutMsg: `Forward went to ${await hash()}, not ${reviewHash}` });
  await (await browser.$('[role="group"][aria-label="Moves"]')).waitForDisplayed({ timeout: 20_000 });
  const current = (): Promise<number> =>
    browser.execute(() => [...document.querySelectorAll('[role="group"][aria-label="Moves"] button')].findIndex((b) => b.getAttribute('aria-current') === 'step'));
  if ((await current()) !== 3) {
    fail(`after Forward the review is at button ${await current()}, not move 4`);
  }
  await browser.execute(() => window.location.reload());
  await (await browser.$('[role="group"][aria-label="Moves"]')).waitForDisplayed({ timeout: 20_000 });
  await browser.waitUntil(async () => (await current()) === 3, { timeout: 5_000, timeoutMsg: 'a reload did not keep move 4' });
  await browser.saveScreenshot(join(SHOTS, 'navigation-review.png'));
  await go(browser, '#/games');
  await (await browser.$('h1=Your games')).waitForDisplayed({ timeout: 20_000 });
  return `search "lost", open, step to move 4: Back with ${used} returned to ${cardsBefore} cards with the words kept; Forward and a reload kept move 4 (${reviewHash})`;
}

/**
 * Step 10ab: the filter panel in the real window on the real search. Ticking Lost shows as many
 * cards as the count beside it said, typing "lost" gives the same list, the counts add up, a sort
 * reorders, Clear all empties everything. Times how long a tick takes.
 */
async function filterPanelPhase(browser: Browser, ownGames: number): Promise<string> {
  await go(browser, '#/games');
  await (await browser.$('h1=Your games')).waitForDisplayed({ timeout: 20_000 });
  // Step 10ax: the filters are a window behind the Filters button, with Clear all and Done on a line that stays
  await (await browser.$('button*=Filters')).click();
  const panel = await browser.$('#filter-panel');
  await panel.waitForDisplayed({ timeout: 20_000 });
  // every value has a count and the counts of one group never exceed the games
  const groups: { title: string; counts: number[] }[] = await browser.execute(() =>
    [...document.querySelectorAll('#filter-panel details.fg')].map((g) => ({
      title: g.querySelector('summary')?.textContent ?? '',
      counts: [...g.querySelectorAll('label.fv b')].map((c) => Number(c.textContent)),
    })),
  );
  const names = groups.map((g) => g.title);
  for (const want of ['Result', 'You played', 'Speed', 'Opening', 'How it ended', 'Date', 'Accuracy', 'Your rating', 'Rival rating', 'Moves', 'Analysed', 'Has a']) {
    if (!names.includes(want)) {
      fail(`the panel has no ${want} group: ${JSON.stringify(names)}`);
    }
  }
  const result = groups.find((g) => g.title === 'Result');
  if (!result || result.counts.some((c) => !Number.isInteger(c) || c > ownGames)) {
    fail(`the Result counts are ${JSON.stringify(result?.counts)} for ${ownGames} games`);
  }
  const lostBox = await panel.$('label.fv*=Lost');
  const lostCount: number = await browser.execute(
    () => Number([...document.querySelectorAll('#filter-panel label.fv')].find((l) => l.querySelector('span')?.textContent === 'Lost')?.querySelector('b')?.textContent),
  );
  const started = Date.now();
  await lostBox.click();
  await browser.waitUntil(async () => (await browser.$$('li.gc')).length === lostCount, { timeout: 5_000, timeoutMsg: `ticking Lost did not show the ${lostCount} games its count promised` });
  const tickMs = Date.now() - started;
  await (await panel.$('button=Done')).click();
  const bar = await browser.$('#game-search');
  if ((await bar.getValue()) !== 'lost') {
    fail(`ticking Lost left ${JSON.stringify(await bar.getValue())} in the bar`);
  }
  const ticked: string[] = await browser.execute(() => [...document.querySelectorAll('li.gc a.gopen')].map((a) => ((a.getAttribute('href') ?? '').split('/').pop() ?? '').split('?')[0] ?? ''));
  // typing gives the same list
  await (await browser.$('button*=Filters')).click();
  await (await (await browser.$('#filter-panel')).$('button=Clear all')).click();
  await (await (await browser.$('#filter-panel')).$('button=Done')).click();
  await browser.waitUntil(async () => (await browser.$$('li.gc')).length === ownGames, { timeout: 5_000, timeoutMsg: 'Clear all did not bring every game back' });
  await bar.click();
  await bar.setValue('lost');
  await browser.waitUntil(async () => (await browser.$$('li.gc')).length === lostCount, { timeout: 5_000 });
  const typed: string[] = await browser.execute(() => [...document.querySelectorAll('li.gc a.gopen')].map((a) => ((a.getAttribute('href') ?? '').split('/').pop() ?? '').split('?')[0] ?? ''));
  if (JSON.stringify(typed) !== JSON.stringify(ticked)) {
    fail(`ticking Lost shows ${JSON.stringify(ticked)} but typing it shows ${JSON.stringify(typed)}`);
  }
  // typing ticked the box
  await (await browser.$('button*=Filters')).click();
  await browser.waitUntil(async () => (await (await (await browser.$('#filter-panel')).$('label.fv*=Lost')).$('input')).isSelected(), { timeout: 5_000, timeoutMsg: 'typing lost did not tick the Lost box' });
  await (await (await browser.$('#filter-panel')).$('button=Done')).click();
  // a sort reorders without changing which games are there
  const idsBefore = ticked.slice();
  await (await browser.$('button*=Sort by')).click();
  await (await (await browser.$('[role="dialog"]')).$('button=Oldest first')).click();
  await browser.waitUntil(async () => {
    const now: string[] = await browser.execute(() => [...document.querySelectorAll('li.gc a.gopen')].map((a) => ((a.getAttribute('href') ?? '').split('/').pop() ?? '').split('?')[0] ?? ''));
    return now.length === idsBefore.length && JSON.stringify(now) === JSON.stringify(idsBefore.slice().reverse());
  }, { timeout: 5_000, timeoutMsg: 'Oldest first did not reverse the list' });
  await shotAtWidths(browser, 'filter-panel');
  await (await browser.$('button*=Filters')).click();
  await (await (await browser.$('#filter-panel')).$('button=Clear all')).click();
  await (await (await browser.$('#filter-panel')).$('button=Done')).click();
  await browser.waitUntil(async () => (await bar.getValue()) === '' && (await browser.$$('li.gc')).length === ownGames, { timeout: 5_000, timeoutMsg: 'Clear all did not empty the bar and the sort' });
  return `Lost counted ${lostCount} of ${ownGames}, ticking it showed them in ${tickMs} ms, typing "lost" showed the same ${typed.length}; Oldest first reversed them; Clear all emptied the bar`;
}

/**
 * Step 10d: the move map in the real window, on one of the recorded games with the real Stockfish
 * (depth 12): dots with nothing clicked, a clicked pawn coloured, the words on hover, and a
 * position seen before answering from the saved map at once. Screenshots are saved for a person.
 */
async function moveMapPhase(browser: WebdriverIO.Browser, gameId: number): Promise<void> {
  // the window keeps the "on" choice between runs (as it should); start from the default
  await browser.execute(() => window.localStorage.removeItem('chess-coach.move-map'));
  // a game opened without ?move= resumes at the last move viewed (Step 10aa); this phase starts at the beginning
  await browser.execute(() => window.localStorage.removeItem('chess-coach.review-moves'));
  await go(browser, '#/games');
  await (await browser.$('h1=Your games')).waitForDisplayed({ timeout: 20_000 });
  await go(browser, `#/games/${gameId}`);
  await (await browser.$('[role="group"][aria-label="Moves"]')).waitForDisplayed({ timeout: 20_000 });
  const state = () => browser.execute(() => document.querySelector('[data-testid="map-hover"]')?.getAttribute('data-state') ?? 'absent');
  const count = (selector: string) => browser.execute((sel: string) => document.querySelectorAll(sel).length, selector);
  if ((await state()) !== 'absent') {
    fail('the move map was on before anybody turned it on');
  }
  const started = Date.now();
  await (await browser.$('button*=Move map')).click();
  await browser.waitUntil(async () => (await count('.board .markers .marker-dot')) === 16, { timeout: 10_000, timeoutMsg: 'no dots on the 16 squares White can reach' });
  console.log(`e2e-desktop: move map: 16 dots with nothing clicked after ${Date.now() - started} ms`);
  mkdirSync(SHOTS, { recursive: true });
  await browser.execute(() => window.scrollTo(0, 0));
  await browser.saveScreenshot(join(SHOTS, 'move-map-reach.png'));
  await browser.waitUntil(async () => ['ready', 'cached'].includes(await state()), {
    timeout: 30_000,
    interval: 100,
    timeoutMsg: 'the move map was not ready in 30 s',
  });
  const took = Date.now() - started;
  console.log(`e2e-desktop: move map: ready ${took} ms after turning it on (${await state()}; includes the 300 ms wait)`);
  // several elements carry a square name (the square and a piece on it); the first is the square
  const squareAt = async (name: string) => (await browser.$$(`.board [data-square="${name}"]`))[0];
  await (await squareAt('e2'))?.click();
  await browser.waitUntil(async () => (await count('[data-testid="target-mark"]')) === 2, { timeout: 5_000, timeoutMsg: 'a clicked pawn on e2 did not colour its two squares' });
  await (await squareAt('e3'))?.moveTo();
  await browser.waitUntil(async () => /e3: \w+\. (The best move keeps \d+%, this one \d+% \(-\d+\.\d\)\.|It keeps \d+%\.)/.test(await text(browser, '[data-testid="map-hover"]')), { timeout: 5_000, timeoutMsg: 'no words on hover' });
  const words = await text(browser, '[data-testid="map-hover"]');
  console.log(`e2e-desktop: move map: hover on e3 reads ${JSON.stringify(words)}`);
  await browser.execute(() => window.scrollTo(0, 0));
  await browser.saveScreenshot(join(SHOTS, 'move-map-clicked.png'));
  const grades = await browser.execute(() => [...document.querySelectorAll('[data-testid="target-mark"]')].map((m) => `${m.getAttribute('data-square')}:${m.getAttribute('data-grade')}`));
  console.log(`e2e-desktop: move map: pawn e2 targets ${grades.join(' ')}`);
  // a position seen before comes back at once: no spinner, answered from memory
  await (await browser.$('button[aria-label="One move on"]')).click();
  await (await browser.$('button[aria-label="One move back"]')).click();
  const back = Date.now();
  if ((await state()) !== 'cached') {
    fail(`going back to the start position shows the map as ${await state()}, not cached`);
  }
  if ((await count('[data-testid="map-spinner"]')) !== 0) {
    fail('a position seen before shows a spinner');
  }
  console.log(`e2e-desktop: move map: back at the start position the map is cached after ${Date.now() - back} ms`);
  await (await browser.$('button*=Move map')).click();
}


/**
 * Step 10j: the Explore window in the real app. E on a mistake card opens a second window at the
 * position before that move; three windows at once all get their map (none cancelled: every window
 * has its own search counter); the review does not move while they are used. Saves `explore-1.png`
 * to `explore-3.png`; closes the windows.
 */
async function explorePhase(browser: WebdriverIO.Browser, gameId: number): Promise<string> {
  await browser.execute(() => window.localStorage.clear());
  await go(browser, `#/games/${gameId}`);
  await (await browser.$('[role="group"][aria-label="Moves"]')).waitForDisplayed({ timeout: 20_000 });
  const [main] = await browser.getWindowHandles();
  if (!main) {
    fail('no main window handle');
  }
  await pressGrade(browser, ['mistake', 'blunder', 'inaccuracy']);
  const reviewMove = () => browser.execute(() => document.querySelector('[role="group"][aria-label="Moves"] [aria-current="step"]')?.getAttribute('aria-label') ?? '');
  const before = await reviewMove();
  const cardBefore = await text(browser, '[aria-label="This move"]');
  mkdirSync(SHOTS, { recursive: true });
  const opened: string[] = [];
  for (let n = 1; n <= 3; n += 1) {
    await browser.switchToWindow(main);
    // the first with the E key, the others with the card's button
    if (n === 1) {
      await browser.execute(() => (document.activeElement as HTMLElement | null)?.blur());
      await browser.keys(['e']);
    } else {
      await (await (await browser.$('[role="group"][aria-label="Help"]')).$('button=Explore')).click();
    }
    await browser.waitUntil(async () => (await browser.getWindowHandles()).length === n + 1, { timeout: 15_000, timeoutMsg: `Explore window ${n} did not open` });
    const handle = (await browser.getWindowHandles()).find((h) => h !== main && !opened.includes(h));
    if (!handle) {
      fail('a new window handle was not found');
    }
    opened.push(handle);
  }
  // the capability lets these windows call our commands: each shows its position, its line and a score
  for (const [i, handle] of opened.entries()) {
    await browser.switchToWindow(handle);
    await (await browser.$('[data-testid="explore"]')).waitForDisplayed({ timeout: 20_000 });
    await browser.waitUntil(async () => await browser.$('[data-testid="eval-bar"][data-state="score"]').isExisting(), {
      timeout: 60_000,
      interval: 250,
      timeoutMsg: `the map of Explore window ${i + 1} never finished (cancelled by another window?)`,
    });
    // the picture is taken once the bar is there, so the evidence shows the whole window
    await expectPieces(browser, `explore window ${i + 1}`, `explore-${i + 1}`);
    const lineLength = await browser.execute(() => document.querySelectorAll('[role="group"][aria-label="Moves"] button').length);
    const menu = await browser.execute(() => document.querySelectorAll('nav[aria-label="Main"]').length);
    if (menu !== 0) {
      fail(`Explore window ${i + 1} shows the main menu`);
    }
    console.log(`e2e-desktop: explore window ${i + 1}: title ${JSON.stringify(await text(browser, 'h1'))}, ${lineLength} engine moves, eval bar shown`);
  }
  // in the first window: step the line and read the card, then turn the map on
  await browser.switchToWindow(opened[0] ?? main);
  const nextButton = await browser.$('button[aria-label="One move on"]');
  if (await nextButton.isEnabled()) {
    await nextButton.click();
    await browser.waitUntil(async () => /(Brilliant|Great|Best|Excellent|Good|Book|Inaccuracy|Mistake|Miss|Blunder)/.test(await text(browser, '[aria-label="This move"]')), {
      timeout: 60_000,
      timeoutMsg: 'the first engine move got no grade in its card',
    });
    console.log(`e2e-desktop: explore: card after the first engine move reads ${JSON.stringify(await text(browser, '[aria-label="This move"]'))}`);
    // ---- Step 10ag: while the next move is scored the board and the lists stay where they are ----
    const places = () =>
      browser.execute(() =>
        JSON.stringify(
          // measured from the top of the window's content: it scrolls inside its own box
          ['.board svg', '[data-testid="eval-bar"]', '[role="group"][aria-label="Moves"]'].map((s) => {
            const r = document.querySelector(s)?.getBoundingClientRect();
            const top = document.querySelector('.gwrap')?.getBoundingClientRect() ?? { x: 0, y: 0 };
            return r ? [Math.round(r.x - top.x), Math.round(r.y - top.y), Math.round(r.width), Math.round(r.height)] : null;
          }),
        ),
      );
    const settled = await places();
    const seen: string[] = [];
    for (let move = 2; move <= 5 && (await nextButton.isEnabled()); move += 1) {
      await nextButton.click();
      const state = await browser.execute(() => document.querySelector('[data-testid="eval-bar"]')?.getAttribute('data-state'));
      if (state === 'waiting' && !seen.includes('waiting')) {
        await browser.saveScreenshot(join(SHOTS, 'explore-scoring.png'));
      }
      seen.push(String(state));
      const during = await places();
      await (await browser.$('[data-testid="eval-bar"][data-state="score"]')).waitForExist({ timeout: 60_000 });
      const after = await places();
      if (during !== settled || after !== settled) {
        fail(`move ${move} moved the Explore window: before ${settled}, while scoring ${during}, after ${after}`);
      }
    }
    if (!seen.includes('waiting')) {
      fail(`no move was seen being scored (the bar was ${seen.join(', ')})`);
    }
    console.log(`e2e-desktop: explore: board, bar and lists stayed at ${settled} on ${seen.length} more moves (bar seen ${seen.join(', ')})`);
  }
  const backButton = await browser.$('button[aria-label="One move back"]');
  for (let i = 0; i < 20 && (await backButton.isEnabled()); i += 1) {
    await backButton.click();
  }
  await (await (await browser.$('[role="group"][aria-label="Help"]')).$('button=Move map')).click();
  await browser.waitUntil(async () => (await text(browser, '[data-testid="map-hover"]')).startsWith('Click a piece'), { timeout: 60_000, timeoutMsg: 'the map of the position on the board never came' });
  await (await browser.$('button=Reset to line')).click();
  // the review did not move while all this happened
  await browser.switchToWindow(main);
  if ((await reviewMove()) !== before || (await text(browser, '[aria-label="This move"]')) !== cardBefore) {
    fail('the review moved while its Explore windows were used');
  }
  for (const handle of opened) {
    await browser.switchToWindow(handle);
    await browser.closeWindow();
  }
  await browser.switchToWindow(main);
  await browser.waitUntil(async () => (await browser.getWindowHandles()).length === 1, { timeout: 10_000, timeoutMsg: 'the Explore windows did not close' });
  return `three windows opened from ${JSON.stringify(before)}, every map answered, the review stayed at the same move`;
}


/** Calls one of the app's own commands from the page, the way the UI does. */
async function invokeCommand<T>(browser: WebdriverIO.Browser, command: string, args: Record<string, unknown> = {}): Promise<T> {
  // the script returns the promise: WebdriverIO waits for it
  const answer: unknown = await browser.execute(
    (name: string, payload: Record<string, unknown>) => {
      const tauri = (window as unknown as { __TAURI_INTERNALS__: { invoke: (c: string, a: Record<string, unknown>) => Promise<unknown> } }).__TAURI_INTERNALS__;
      return tauri.invoke(name, payload).catch((e: unknown) => ({ __error: e }));
    },
    command,
    args,
  );
  if (typeof answer === 'object' && answer !== null && '__error' in answer) {
    fail(`${command} failed: ${JSON.stringify((answer as { __error: unknown }).__error)}`);
  }
  return answer as T;
}

/** A mouse click on the middle of a square of the real board (White at the bottom). */
async function clickSquare(browser: WebdriverIO.Browser, square: string): Promise<void> {
  const box = await browser.execute(() => {
    const r = document.querySelector('.board svg')?.getBoundingClientRect();
    return r ? { x: r.x, y: r.y, width: r.width, height: r.height } : null;
  });
  if (!box) {
    fail('there is no board to click on');
  }
  const x = Math.round(box.x + (('abcdefgh'.indexOf(square[0] ?? 'a') + 0.5) / 8) * box.width);
  const y = Math.round(box.y + ((8 - Number(square[1]) + 0.5) / 8) * box.height);
  await browser.action('pointer').move({ x, y }).down().up().perform();
  await browser.pause(250);
}

/** The frame, dots, rings and last-move tint on the real board (Step 10ag). */
async function boardAids(browser: WebdriverIO.Browser): Promise<{ frames: number; dots: number; rings: number; last: number }> {
  return browser.execute(() => {
    const count = (name: string) => document.querySelectorAll(`.board .markers .marker.${name}`).length;
    return { frames: count('marker-frame-primary'), dots: count('marker-dot'), rings: count('marker-circle'), last: count('marker-last') };
  });
}

/** Waits until the real Play screen says it is his turn (the line under his name reads "your move"). */
async function waitForYourMove(browser: WebdriverIO.Browser, message: string, timeout = 30_000): Promise<void> {
  // the card's heading shows the grade of the last move, so the turn is read from his player line
  const turnText = () => browser.execute(() => (document.querySelector('[data-testid="you"]') as HTMLElement | null)?.textContent ?? 'no player line');
  await browser.waitUntil(async () => /your move/i.test(await turnText()), { timeout, timeoutMsg: message }).catch(async (error: unknown) => {
    await browser.saveScreenshot(join(SHOTS, 'play-turn-missing.png'));
    fail(`${message}: his player line reads ${JSON.stringify(await turnText())} (${String(error)})`);
  });
}

/** Opens the Bot window behind the small button on the opponent that is picked. */
async function openBotWindow(browser: WebdriverIO.Browser): Promise<WebdriverIO.Element> {
  await (await browser.$('[aria-label="New game"]')).$('.foe.on .k-chip').then((b) => b.click());
  const win = await browser.$('[role="dialog"][aria-label="Bot"]');
  await win.waitForDisplayed({ timeout: 10_000 });
  return win;
}

/**
 * Steps 10as (part 5) and 10ay: Settings offers no choice of who plays Easy, Mid and Best; the New
 * game panel has a Bot group of two (Natural for someone who never chose, Unpredictable), a choice is saved
 * at once, and one Easy game is answered with the real Stockfish and names the bot. A stored choice
 * from before opens as Unpredictable. Nothing is saved, and the settings are put back.
 */
async function humanPhase(browser: WebdriverIO.Browser): Promise<string> {
  // the game below is timed: what the New game panel remembers is put back at the end
  const kept = await invokeCommand<Record<string, unknown>>(browser, 'get_settings');
  if (kept.human_engine !== 'one-pick-habits') {
    fail(`Natural should be the bot of someone who never chose, the settings name ${String(kept.human_engine)}`);
  }
  await invokeCommand(browser, 'save_settings', { settings: { ...kept, human_engine: '10aj' } });
  const read = (await invokeCommand<{ human_engine: string }>(browser, 'get_settings')).human_engine;
  if (read !== 'one-pick-habits-plain') {
    fail(`a stored 10aj should be read as one-pick-habits-plain (Unpredictable), it reads ${read}`);
  }
  const radios = (name: string) => browser.execute((n: string) => document.querySelectorAll(`input[name="${n}"]`).length, name);
  await go(browser, '#/settings');
  await (await browser.$('#s-depth')).waitForDisplayed({ timeout: 20_000 });
  if ((await radios('human-engine')) !== 0 || (await text(browser, 'main')).includes('Human levels')) {
    fail('Settings should offer no choice of human levels');
  }
  await shotAtWidths(browser, 'settings-no-picker');
  await go(browser, '#/play');
  await (await browser.$('[aria-label="New game"]')).waitForDisplayed({ timeout: 20_000 });
  // Step 10ay (drawn again in 10ax): the Bot window behind the small button, with the stored choice marked
  const botWindow = await openBotWindow(browser);
  // Step 10bh: a line for each speed; with too few games each says what is missing and who plays
  await browser.waitUntil(async () => (await text(browser, '.bots [data-speed="blitz"]')).includes('of 100 games'), { timeout: 20_000, timeoutMsg: 'the bot window has no line for the Blitz bot' });
  const note = await text(browser, '.bots');
  if (!note.includes("The app's bot plays instead")) {
    fail(`the lines should say the app's bot plays, they read ${JSON.stringify(note)}`);
  }
  const picks = await botWindow.$$('[role="radio"]');
  if (picks.length !== 2) {
    fail(`Play should offer two bots, it offers ${picks.length}`);
  }
  const marked = await browser.execute(() => [...document.querySelectorAll('[role="dialog"][aria-label="Bot"] [role="radio"]')].map((r) => r.getAttribute('aria-checked')));
  if (marked[0] !== 'false' || marked[1] !== 'true') {
    fail(`Unpredictable, the second, should be marked, the radios read ${JSON.stringify(marked)}`);
  }
  await browser.saveScreenshot(join(SHOTS, 'play-bot-unpredictable.png'));
  await (await botWindow.$$('[role="radio"]'))[0]?.click();
  await browser.waitUntil(async () => (await invokeCommand<{ human_engine: string }>(browser, 'get_settings')).human_engine === 'one-pick-habits', { timeout: 10_000, timeoutMsg: 'the choice of Natural was not saved' });
  await browser.waitUntil(async () => (await text(browser, '[data-testid="profile-note"]')).includes('Lichess players rated'), { timeout: 10_000, timeoutMsg: 'the note does not name the rating of the habits' });
  const habitsNote = await text(browser, '[data-testid="profile-note"]');
  await browser.saveScreenshot(join(SHOTS, 'play-bot-habits.png'));
  await browser.keys('Escape');
  await invokeCommand(browser, 'play_new', { start: { fen: null, color: 'white', level: 17, assist: 'full', custom: [], clock: '60+0' } });
  const asked = Date.now();
  await invokeCommand(browser, 'play_move', { uci: 'e2e4' });
  const now = () => invokeCommand<{ moves: { san: string }[]; problem: string | null }>(browser, 'play_state');
  await browser.waitUntil(async () => (await now()).moves.length === 2, { timeout: 60_000, timeoutMsg: 'Easy did not answer 1. e4' });
  const state = await now();
  if (state.problem !== null) {
    fail(`Easy should have answered 1. e4: ${JSON.stringify(state)}`);
  }
  const took = ((Date.now() - asked) / 1000).toFixed(1);
  // away from the game and back (a data folder with no games shows a first-run page, so only `main` is waited for)
  await go(browser, '#/games');
  await (await browser.$('main')).waitForDisplayed({ timeout: 20_000 });
  await go(browser, '#/play');
  await (await browser.$('button=Resign')).waitForDisplayed({ timeout: 20_000 });
  const header: string = await browser.execute(() => document.querySelector('[data-testid="opponent"]')?.textContent ?? '');
  if (!header.includes('Natural')) {
    fail(`the header should name Natural, it reads ${JSON.stringify(header)}`);
  }
  await expectPieces(browser, 'play at Easy', 'play-human-easy');
  await invokeCommand(browser, 'play_discard');
  await invokeCommand(browser, 'save_settings', { settings: kept });
  return `Settings offers no choice; someone who never chose gets Natural; Play has the Bot group (Unpredictable marked, then Natural chosen and saved; note: ${JSON.stringify(habitsNote)}); a stored 10aj read as Unpredictable; Easy answered 1. e4 with ${state.moves[1]?.san ?? '?'} in ${took} s and the header named Natural`;
}

/**
 * Step 10k: a whole game against the real engine at Stockfish 1320 in the real window. Start it, play six
 * moves of his own (scripted through the app's commands, so no drag is needed), look at the board,
 * restart the app (the game must resume where it was), resign, Save it, and see it under Engine
 * games and nowhere in My games or Progress. Returns the new session (the app was restarted).
 */
async function playPhase(browser: WebdriverIO.Browser): Promise<{ browser: WebdriverIO.Browser; line: string }> {
  mkdirSync(SHOTS, { recursive: true });
  const numbers = async (b: WebdriverIO.Browser) =>
    JSON.stringify([(await invokeCommand<{ games_total: number }>(b, 'dashboard')).games_total, await invokeCommand(b, 'openings_report'), await invokeCommand(b, 'list_games', { page: { offset: 0, limit: 500 } })]);
  await go(browser, '#/play');
  await (await browser.$('[aria-label="New game"]')).waitForDisplayed({ timeout: 20_000 });
  await browser.saveScreenshot(join(SHOTS, 'play-new.png'));
  const before = await numbers(browser);
  await (await (await browser.$('[aria-label="Opponents"]')).$('button=Stockfish')).click(); // Stockfish at the rating the slider starts on
  await (await (await browser.$('[role="group"][aria-label="You play"]')).$('button[aria-label="White"]')).click();
  await (await browser.$('button=Start game')).click();
  await waitForYourMove(browser, 'the game did not start with his move');
  // ---- Step 10ag: his first move with two clicks: the piece is framed and its squares dotted ----
  await clickSquare(browser, 'e2');
  const picked = await boardAids(browser);
  if (picked.frames !== 1 || picked.dots !== 2) {
    fail(`a click on e2 should frame it and dot e3 and e4, the board shows ${JSON.stringify(picked)}`);
  }
  await browser.saveScreenshot(join(SHOTS, 'play-picked.png'));
  await clickSquare(browser, 'e4');
  await browser.waitUntil(async () => (await invokeCommand<{ moves: unknown[] }>(browser, 'play_state')).moves.length === 2, { timeout: 30_000, timeoutMsg: 'two clicks did not play e4' });
  await waitForYourMove(browser, 'the engine did not answer e4');
  const replied = await boardAids(browser);
  if (replied.frames !== 0 || replied.dots !== 0 || replied.last !== 2) {
    fail(`after the reply only the last move should be tinted, the board shows ${JSON.stringify(replied)}`);
  }
  let state = await invokeCommand<{ moves: unknown[]; legal: { uci: string }[]; ended: unknown }>(browser, 'play_state');
  for (let i = 0; i < 5 && state.ended === null; i += 1) {
    const pick = state.legal[(i * 7) % Math.max(state.legal.length, 1)];
    if (!pick) {
      fail('no legal move in the live game');
    }
    state = await invokeCommand(browser, 'play_move', { uci: pick.uci });
  }
  const played = state.moves.length;
  if (played < 12) {
    fail(`six moves of his own should leave 12 moves, the game has ${played}`);
  }
  // the screen follows the app: go away and back, then look at the real board
  await go(browser, '#/games');
  await (await browser.$('h1=Your games')).waitForDisplayed({ timeout: 20_000 });
  await go(browser, '#/play');
  await (await browser.$('button=Resign')).waitForDisplayed({ timeout: 20_000 });
  await expectPieces(browser, 'play', 'play-game');
  const listed = () => browser.execute(() => document.querySelectorAll('[role="group"][aria-label="Moves"] button.mv').length);
  const shown = await listed();
  if (shown < played - 2) {
    fail(`the move list shows ${shown} moves, the game has ${played}`);
  }
  // ---- Step 10ag: look back at an earlier position (read only), then return ----
  await (await browser.$$('[role="group"][aria-label="Moves"] button'))[0]?.click();
  await (await browser.$('[data-testid="looking-back"]')).waitForDisplayed({ timeout: 10_000 });
  const lookingLine = await text(browser, '[data-testid="looking-back"]');
  await browser.pause(400);
  await clickSquare(browser, 'd2');
  const looking = await boardAids(browser);
  if (looking.frames !== 0 || looking.dots !== 0) {
    fail(`an earlier position must take no move, a click on d2 shows ${JSON.stringify(looking)}`);
  }
  await expectPieces(browser, 'play looking back', 'play-looking-back');
  await browser.keys(['\uE010']); // End
  await browser.waitUntil(async () => !(await browser.$('[data-testid="looking-back"]').isExisting()), { timeout: 10_000, timeoutMsg: 'End did not bring the game back' });
  const looked = `two clicks played 1. e4 (frame and 2 dots seen), "${lookingLine}" took no move, End returned`;
  // ---- restart: the game is where it was ----
  await browser.deleteSession();
  const again = await openApp();
  await go(again, '#/play');
  await (await again.$('button=Resign')).waitForDisplayed({ timeout: 30_000 });
  const resumed = await invokeCommand<{ moves: unknown[] }>(again, 'play_state');
  if (resumed.moves.length !== played) {
    fail(`after a restart the game has ${resumed.moves.length} moves, it had ${played}`);
  }
  await again.saveScreenshot(join(SHOTS, 'play-resumed.png'));
  // ---- resign, save, and keep it apart ----
  await (await again.$('button=Resign')).click();
  await (await again.$('h2=Resign this game?')).waitForDisplayed({ timeout: 10_000 });
  await (await again.$$('button=Resign'))[0]?.click();
  await again.waitUntil(async () => (await (await again.$('h2=You lost')).isExisting()) && (await text(again, 'p*=By resignation')).length > 0, { timeout: 10_000, timeoutMsg: 'resigning did not end the game' });
  await again.saveScreenshot(join(SHOTS, 'play-ended.png'));
  await (await again.$('button=Save the game')).click();
  await (await again.$('p*=Saved.')).waitForDisplayed({ timeout: 10_000 });
  await go(again, '#/games?view=engine');
  await (await again.$('h1=Engine games')).waitForDisplayed({ timeout: 20_000 });
  await (await again.$('li*=Vs engine')).waitForDisplayed({ timeout: 20_000 });
  await again.saveScreenshot(join(SHOTS, 'play-engine-games.png'));
  await go(again, '#/games');
  await (await again.$('h1=Your games')).waitForDisplayed({ timeout: 20_000 });
  if ((await again.$$('li*=Vs engine')).length !== 0) {
    fail('the engine game shows under My games');
  }
  if ((await numbers(again)) !== before) {
    fail('his Progress, Openings or games changed after saving an engine game');
  }
  return { browser: again, line: `${looked}; a Stockfish 1320 game of ${played} moves, resumed after a restart with ${resumed.moves.length}, resigned, saved under Engine games; Progress, Openings and My games unchanged` };
}

/** One number from the app's database, read while the app is closed. */
/** The error code a command answers with when it is refused, or "ok". */
async function commandCode(browser: WebdriverIO.Browser, command: string, args: Record<string, unknown> = {}): Promise<string> {
  const answer: unknown = await browser.execute(
    (name: string, payload: Record<string, unknown>) => {
      const tauri = (window as unknown as { __TAURI_INTERNALS__: { invoke: (c: string, a: Record<string, unknown>) => Promise<unknown> } }).__TAURI_INTERNALS__;
      return tauri.invoke(name, payload).then(
        () => ({ __code: 'ok' }),
        (e: { code?: string }) => ({ __code: e.code ?? String(e) }),
      );
    },
    command,
    args,
  );
  return (answer as { __code: string }).__code;
}

/** One of the help buttons under the card (Hint, Threats, Move map, Control, Explore). */
async function helpButton(browser: WebdriverIO.Browser, name: string): Promise<WebdriverIO.Element> {
  return (await browser.$('[role="group"][aria-label="Help"]')).$(`button=${name}`);
}

/** Resigns the live game: the button, then the question that asks again (Step 10ax). */
async function resignNow(browser: WebdriverIO.Browser): Promise<void> {
  await (await (await browser.$('[role="group"][aria-label="The game"]')).$('button=Resign')).click();
  await (await browser.$('h2=Resign this game?')).waitForDisplayed({ timeout: 10_000 });
  await (await browser.$$('button=Resign'))[0]?.click();
}

/** What the line under his name says: "your move", the hints and undos used. */
async function youLine(browser: WebdriverIO.Browser): Promise<string> {
  return browser.execute(() => document.querySelector('[data-testid="you"]')?.textContent ?? '');
}

/** The grade headings of the move card (Step 10ax: there is no region, the card's heading is the grade). */
async function cardGrade(browser: WebdriverIO.Browser): Promise<string> {
  return browser.execute(
    () => [...document.querySelectorAll('h2')].map((h) => h.textContent ?? '').find((t) => /^(Brilliant|Great|Best|Excellent|Good|Book|Inaccuracy|Mistake|Miss|Blunder)$/.test(t)) ?? '',
  );
}

/** Picks the opponent, his colour and the assist on the New game screen, and starts the game (Step 10ax look). */
async function startFromScreen(browser: WebdriverIO.Browser, o: { color: 'White' | 'Black' | 'Random'; assist: string; clock?: string }): Promise<void> {
  await (await (await browser.$('[aria-label="Opponents"]')).$('button=Stockfish')).click(); // Stockfish at the rating the slider starts on
  await (await (await browser.$('[role="group"][aria-label="You play"]')).$(`button[aria-label="${o.color}"]`)).click();
  await (await (await browser.$('[role="group"][aria-label="Assist"]')).$(`button=${o.assist}`)).click();
  if (o.clock !== undefined) {
    await (await browser.$('button*=Time')).click();
    await (await (await browser.$('[role="dialog"][aria-label="Time"]')).$(`button=${o.clock}`)).click();
  }
  await (await browser.$('button=Start game')).click();
}

/** Starts a Stockfish 1320 game as White at the assist level in that place of the panel, and plays 1. e4 with two clicks. */
async function startAssisted(browser: WebdriverIO.Browser, place: number): Promise<void> {
  await go(browser, '#/games');
  await (await browser.$('h1=Your games')).waitForDisplayed({ timeout: 20_000 });
  await go(browser, '#/play');
  await (await browser.$('[aria-label="New game"]')).waitForDisplayed({ timeout: 20_000 });
  await startFromScreen(browser, { color: 'White', assist: ['Full', 'Coach', 'Light', 'None'][place] ?? 'Full' });
  await waitForYourMove(browser, 'the assisted game did not start');
  await browser.pause(500);
  await clickSquare(browser, 'e2');
  await clickSquare(browser, 'e4');
  await browser.waitUntil(async () => (await invokeCommand<{ moves: unknown[] }>(browser, 'play_state')).moves.length === 2, { timeout: 30_000, timeoutMsg: 'the engine did not answer e4' });
  await waitForYourMove(browser, 'the screen did not show the reply');
}

/** Throws the finished game away. */
async function dropGame(browser: WebdriverIO.Browser): Promise<void> {
  await (await browser.$('button=Throw it away')).click();
  await (await browser.$('[aria-label="New game"]')).waitForDisplayed({ timeout: 10_000 });
}

/**
 * Step 10af: a None, a Coach and a Full game in the real window. In None nothing helps, on screen
 * or through the commands; in Coach the card shows and the map and Explore are refused; after
 * resigning the map works again; a Full game has the bar, the card, threats, a hint and the map.
 */
async function assistPhase(browser: WebdriverIO.Browser): Promise<string> {
  mkdirSync(SHOTS, { recursive: true });
  const onPage = () =>
    browser.execute(() => ({
      bar: document.querySelectorAll('[data-testid="eval-bar"]').length,
      card: [...document.querySelectorAll('h2')].filter((h) => /^(Brilliant|Great|Best|Excellent|Good|Book|Inaccuracy|Mistake|Miss|Blunder)$/.test(h.textContent ?? '')).length,
      map: document.querySelectorAll('[data-testid="map-hover"]').length,
      lockedMoves: document.querySelectorAll('[role="group"][aria-label="Moves"] button:disabled').length,
    }));
  const start = { fen: 'rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1', line: [], played: null, side: 'white', title: 'direct' };
  const mapOfStart = () => commandCode(browser, 'move_map', { fen: start.fen, context: null });
  // ---- None ----
  await startAssisted(browser, 3);
  await browser.execute(() => (document.activeElement as HTMLElement | null)?.blur());
  await browser.keys(['m']);
  await browser.keys(['e']);
  await browser.pause(1500);
  const none = await onPage();
  if (none.bar !== 0 || none.card !== 0 || none.map !== 0 || none.lockedMoves !== 2) {
    fail(`a None game shows help: ${JSON.stringify(none)}`);
  }
  // Step 10ak: a None game has no help buttons, no Undo, no engine arrow
  const shown = await browser.execute(() => ({
    help: document.querySelectorAll('[role="group"][aria-label="Help"]').length,
    undo: [...document.querySelectorAll('button')].filter((b) => (b.textContent ?? '').trim() === 'Undo').length,
    arrows: document.querySelectorAll('.board .arrows .arrow-success').length,
  }));
  if (shown.help !== 0 || shown.undo !== 0 || shown.arrows !== 0) {
    fail(`a None game shows help: ${JSON.stringify(shown)}`);
  }
  if ((await browser.getWindowHandles()).length !== 1) {
    fail('E opened an Explore window in a None game');
  }
  await clickSquare(browser, 'd2');
  const aids = await boardAids(browser);
  if (aids.frames !== 1 || aids.dots !== 0) {
    fail(`a None game should frame the piece and draw no dot, the board shows ${JSON.stringify(aids)}`);
  }
  await expectPieces(browser, 'assist none', 'assist-none');
  const live = await invokeCommand<{ fen: string }>(browser, 'play_state');
  // Step 10ak: the lock is the live position only; another position (the start: the game has
  // moved on) keeps the map and Square control, Explore is checked by the desktop tests (it opens a window)
  const elsewhere = {
    move_map: await mapOfStart(),
    square_control: await commandCode(browser, 'square_control', { fen: start.fen, side: 'white' }),
  };
  if (Object.values(elsewhere).some((c) => c !== 'ok')) {
    fail(`with a None game live, another position should keep its helpers: ${JSON.stringify(elsewhere)}`);
  }
  const counters = live.fen.split(' ').slice(0, 4).concat(['7', '19']).join(' ');
  const refused: Record<string, string> = {
    move_map: await commandCode(browser, 'move_map', { fen: live.fen, context: null }),
    move_map_other_counters: await commandCode(browser, 'move_map', { fen: counters, context: null }),
    open_explore: await commandCode(browser, 'open_explore', { start: { ...start, fen: live.fen } }),
    play_hint: await commandCode(browser, 'play_hint'),
    play_threats: await commandCode(browser, 'play_threats'),
    play_undo: await commandCode(browser, 'play_undo'),
    play_card: await commandCode(browser, 'play_card'),
    square_control: await commandCode(browser, 'square_control', { fen: live.fen, side: 'white' }),
  };
  if (Object.values(refused).some((c) => c !== 'helper_off')) {
    fail(`direct calls in a None game: ${JSON.stringify(refused)}`);
  }
  await resignNow(browser);
  await (await browser.$('button=Save the game')).waitForDisplayed({ timeout: 10_000 });
  const after = await mapOfStart();
  if (after !== 'ok') {
    fail(`after resigning the map should answer, it says ${after}`);
  }
  await dropGame(browser);
  // ---- Coach ----
  await startAssisted(browser, 1);
  await browser.waitUntil(async () => (await cardGrade(browser)) !== '', { timeout: 60_000, timeoutMsg: 'the Coach game showed no card' });
  const card = await cardGrade(browser);
  await expectPieces(browser, 'assist coach', 'assist-coach');
  const coach = await onPage();
  if (coach.bar !== 0 || coach.card !== 1) {
    fail(`a Coach game has a card and no bar: ${JSON.stringify(coach)}`);
  }
  const coachLive = await invokeCommand<{ fen: string }>(browser, 'play_state');
  const mapped = await commandCode(browser, 'move_map', { fen: coachLive.fen, context: null });
  const explored = await commandCode(browser, 'open_explore', { start: { ...start, fen: coachLive.fen } });
  const other = await mapOfStart();
  if (mapped !== 'helper_off' || explored !== 'helper_off' || other !== 'ok') {
    fail(`in a Coach game move_map says ${mapped} and open_explore says ${explored} on the live position; another position says ${other}`);
  }
  await browser.execute(() => (document.activeElement as HTMLElement | null)?.blur());
  await browser.keys(['', 'z']); // Ctrl+Z
  await browser.waitUntil(async () => (await invokeCommand<{ moves: unknown[] }>(browser, 'play_state')).moves.length === 0, { timeout: 10_000, timeoutMsg: 'Ctrl+Z did not take the move back' });
  await browser.waitUntil(async () => (await youLine(browser)).includes('1 undo'), { timeout: 5_000, timeoutMsg: 'the header does not count the undo' });
  await browser.pause(500);
  const undone = await boardAids(browser);
  if (undone.last !== 0) {
    fail(`after Undo the start position should have no last-move tint: ${JSON.stringify(undone)}`);
  }
  await expectPieces(browser, 'assist coach after undo', 'assist-undone');
  await resignNow(browser);
  await (await browser.$('button=Save the game')).waitForDisplayed({ timeout: 10_000 });
  if ((await mapOfStart()) !== 'ok') {
    fail('after resigning a Coach game the map should answer');
  }
  await dropGame(browser);
  // ---- Full ----
  await startAssisted(browser, 0);
  await (await browser.$('[data-testid="eval-bar"][data-state="score"]')).waitForExist({ timeout: 60_000 });
  await (await helpButton(browser, 'Threats')).click();
  await browser.waitUntil(async () => (await (await helpButton(browser, 'Threats')).getAttribute('aria-pressed')) === 'true', { timeout: 5_000, timeoutMsg: 'Threats did not press' });
  // since Step 10al only a real threat is drawn, and this early position may have none: the board
  // and the line must agree with the app's answer (a sure arrow is checked in correctnessPhase)
  await browser.waitUntil(async () => /threatens\.|No threat right now\./.test(await text(browser, '[data-testid="threat-line"]')), { timeout: 30_000, timeoutMsg: 'Show threats said nothing' });
  const answered = await invokeCommand<{ from: string } | null>(browser, 'play_threats');
  const said = await text(browser, '[data-testid="threat-line"]');
  await browser.pause(500);
  if ((await threatArrows(browser)) !== (answered ? 1 : 0) || said.includes('No threat') !== (answered === null)) {
    fail(`Show threats shows ${await threatArrows(browser)} arrows and says ${JSON.stringify(said)} for ${JSON.stringify(answered)}`);
  }
  await (await helpButton(browser, 'Hint')).click();
  await browser.waitUntil(async () => (await youLine(browser)).includes('1 hint'), { timeout: 30_000, timeoutMsg: 'no hint' });
  await (await helpButton(browser, 'Hint')).click();
  await browser.waitUntil(async () => (await browser.execute(() => document.querySelectorAll('.board .arrows .arrow-success').length)) === 1, { timeout: 30_000, timeoutMsg: 'the second click showed no square' });
  await expectPieces(browser, 'assist full', 'assist-full');
  const bar = await text(browser, '[data-testid="eval-bar"]');
  await (await helpButton(browser, 'Control')).click();
  await (await browser.$('[data-testid="control-hover"][data-state="ready"]')).waitForExist({ timeout: 10_000 });
  await browser.pause(400);
  const layer = await controlMarks(browser);
  const plain = await browser.execute(() => ({
    on: document.querySelector('[data-testid="board-wrap"]')?.classList.contains('control-on') ?? false,
    light: getComputedStyle(document.querySelector('.board .square.white') ?? document.body).fill,
    dark: getComputedStyle(document.querySelector('.board .square.black') ?? document.body).fill,
  }));
  if (layer.mine === 0 || layer.theirs === 0 || !plain.on || plain.light !== 'rgb(245, 241, 234)' || plain.dark !== 'rgb(123, 115, 108)') {
    fail(`C in a Full game: layer ${JSON.stringify(layer)}, board ${JSON.stringify(plain)}`);
  }
  await expectPieces(browser, 'square control in play', 'control-play');
  await (await helpButton(browser, 'Control')).click();
  await (await helpButton(browser, 'Move map')).click();
  await browser.waitUntil(async () => (await text(browser, '[data-testid="map-hover"]')).startsWith('Click a piece'), { timeout: 60_000, timeoutMsg: 'the map of the live game never came' });
  await resignNow(browser);
  await (await browser.$('button=Save the game')).waitForDisplayed({ timeout: 10_000 });
  await dropGame(browser);
  // the game saved by the play phase was a Full one: the search and the panel find it by its level
  const found = await invokeCommand<{ total: number }>(browser, 'search_games', { text: 'engine games full assist', page: { offset: 0, limit: 10 }, utcOffsetMinutes: 0 });
  const facets = await invokeCommand<{ groups: { kind: string; values: { label: string; count: number }[] }[] }>(browser, 'search_facets', { text: 'engine games', utcOffsetMinutes: 0 });
  const assist = facets.groups.find((g) => g.kind === 'assist')?.values.map((v) => `${v.label} ${v.count}`).join(', ') ?? '';
  if (found.total !== 1 || !assist.startsWith('Full assist 1')) {
    fail(`the saved Full game is not found by its level: total ${found.total}, facet ${JSON.stringify(assist)}`);
  }
  console.log(`e2e-desktop: assist filter: "full assist" finds ${found.total} engine game; facet ${assist}`);
  const verdict = card;
  return `None: no bar, card or map, 2 moves locked, frame without dots, ${Object.keys(refused).length} direct calls refused with helper_off, the map back after resigning; Coach: card ${JSON.stringify(verdict)}, map and Explore refused, Ctrl+Z took the move back, the map back after resigning; Full: bar ${bar.trim()}, a threat arrow, a two-click hint, Square control on a plain board (${layer.mine} green, ${layer.tie} yellow, ${layer.theirs} red squares), the map on the live game`;
}

/** The board's Square control markers in the real window. */
async function controlMarks(browser: WebdriverIO.Browser): Promise<{ mine: number; theirs: number; tie: number; rings: number; fixes: number; safe: number; unsafe: number }> {
  return browser.execute(() => {
    const count = (name: string) => document.querySelectorAll(`.board .markers .marker.${name}`).length;
    // Step 10ak: tints come in steps (mine-1..3, theirs-1..3) and a tie
    const steps = (who: string) => document.querySelectorAll(`.board .markers .marker[class*="marker-control-${who}-"]`).length;
    return {
      mine: steps('mine'),
      theirs: steps('theirs'),
      tie: count('marker-control-tie'),
      rings: count('marker-control-ring'),
      fixes: count('marker-control-fix'),
      safe: count('marker-safe'),
      unsafe: count('marker-unsafe'),
    };
  });
}

/**
 * Step 10ah: C in the review of a recorded game, at the first position where a piece of the player
 * hangs on their turn: tints, the ring and the fixes on the real board, then a picked piece's safe
 * and unsafe squares. Black's board is turned, so the click goes by the square's own element.
 */
async function controlPhase(browser: WebdriverIO.Browser, gameIds: number[]): Promise<string> {
  mkdirSync(SHOTS, { recursive: true });
  await browser.execute(() => window.localStorage.clear());
  interface Review { game: { my_color: string | null }; moves: { ply: number; color: string; fen_before: string }[] }
  interface Layer { threatened: { square: string; piece: string }[]; fixes: { to: string }[]; moves: { uci: string }[] }
  for (const id of gameIds) {
    const review = await invokeCommand<Review>(browser, 'review_game', { gameId: id });
    const side = review.game.my_color === 'black' ? 'black' : 'white';
    for (const move of review.moves.filter((m) => m.color.toLowerCase() === side)) {
      const started = Date.now();
      const layer = await invokeCommand<Layer>(browser, 'square_control', { fen: move.fen_before, side });
      const took = Date.now() - started;
      if (layer.threatened.length === 0 || layer.fixes.length === 0) {
        continue;
      }
      await go(browser, `#/games/${id}?move=${move.ply}`);
      await (await browser.$('[role="group"][aria-label="Moves"]')).waitForDisplayed({ timeout: 20_000 });
      await browser.pause(500);
      await browser.execute(() => (document.activeElement as HTMLElement | null)?.blur());
      await browser.keys(['c']);
      await (await browser.$('[data-testid="control-hover"][data-state="ready"]')).waitForExist({ timeout: 10_000 });
      await browser.pause(400);
      const marks = await controlMarks(browser);
      const fixSquares = new Set(layer.fixes.map((f) => f.to)).size;
      if (marks.rings !== layer.threatened.length || marks.fixes !== fixSquares || marks.mine + marks.theirs + marks.tie === 0) {
        fail(`game ${id} ply ${move.ply}: the board shows ${JSON.stringify(marks)}, the layer has ${layer.threatened.length} rings and ${fixSquares} fix squares`);
      }
      await expectPieces(browser, 'control layer', 'control-review');
      // pick the first piece that has a move: its squares are safe or not
      const from = layer.moves[0]?.uci.slice(0, 2) ?? '';
      const box = await browser.execute(() => {
        const r = document.querySelector('.board svg')?.getBoundingClientRect();
        return r ? { x: r.x, y: r.y, width: r.width, height: r.height } : null;
      });
      if (!box) {
        fail('there is no board');
      }
      const file = 'abcdefgh'.indexOf(from[0] ?? 'a');
      const rank = Number(from[1]);
      const column = side === 'white' ? file : 7 - file;
      const row = side === 'white' ? 8 - rank : rank - 1;
      await browser.action('pointer').move({ x: Math.round(box.x + ((column + 0.5) / 8) * box.width), y: Math.round(box.y + ((row + 0.5) / 8) * box.height) }).down().up().perform();
      await browser.waitUntil(async () => {
        const now = await controlMarks(browser);
        return now.safe + now.unsafe > 0;
      }, { timeout: 5_000, timeoutMsg: `clicking ${from} showed no safe or unsafe square` });
      const picked = await controlMarks(browser);
      await browser.saveScreenshot(join(SHOTS, 'control-picked.png'));
      await browser.keys(['c']);
      await browser.pause(300);
      const off = await controlMarks(browser);
      if (off.mine + off.theirs + off.tie + off.rings + off.fixes + off.safe + off.unsafe !== 0) {
        fail(`C did not take the layer away: ${JSON.stringify(off)}`);
      }
      return `game ${id}, ply ${move.ply}: ${marks.rings} ringed (${layer.threatened.map((t) => `${t.piece} ${t.square}`).join(', ')}), ${marks.fixes} fix squares, ${marks.mine} green, ${marks.tie} yellow and ${marks.theirs} red squares, ${from}: ${picked.safe} safe and ${picked.unsafe} not; the command answered in ${took} ms; C off clears it`;
    }
  }
  return fail('no recorded game has a position where a piece of the player hangs with a fix');
}

/**
 * Step 10ad: a 1+0 game against Stockfish 1320 in the real window. Both clocks run, one move is made, then
 * nothing: the flag ends the game by the rule; the saved game's review shows the clocks.
 */
async function clockPhase(browser: WebdriverIO.Browser): Promise<string> {
  mkdirSync(SHOTS, { recursive: true });
  await go(browser, '#/games');
  await (await browser.$('h1=Your games')).waitForDisplayed({ timeout: 20_000 });
  await go(browser, '#/play');
  await (await browser.$('[aria-label="New game"]')).waitForDisplayed({ timeout: 20_000 });
  const chosen = (await text(browser, 'button*=Time')).replace(/\s+/g, ' ');
  await startFromScreen(browser, { color: 'White', assist: 'Full', clock: '1 min' });
  await (await browser.$('[data-testid="clock-you"]')).waitForDisplayed({ timeout: 20_000 });
  const startedAt = Date.now();
  await browser.pause(2500);
  await clickSquare(browser, 'e2');
  await clickSquare(browser, 'e4');
  await browser.waitUntil(async () => (await invokeCommand<{ moves: unknown[] }>(browser, 'play_state')).moves.length === 2, { timeout: 30_000, timeoutMsg: 'the engine did not answer in the timed game' });
  await browser.pause(1500);
  const running = { you: await text(browser, '[data-testid="clock-you"]'), engine: await text(browser, '[data-testid="clock-engine"]') };
  await expectPieces(browser, 'clock running', 'clock-running');
  // pause: the clock stands still
  await (await browser.$('button=Pause')).click();
  await (await browser.$$('button=Resume'))[0]?.waitForDisplayed({ timeout: 10_000 });
  const held = await text(browser, '[data-testid="clock-you"]');
  await browser.pause(3000);
  if ((await text(browser, '[data-testid="clock-you"]')) !== held) {
    fail('the clock ran while the game was paused');
  }
  await (await browser.$$('button=Resume'))[0]?.click();
  // now nothing: the flag falls
  await browser.waitUntil(async () => (await (await browser.$('h2=You lost')).isExisting()) && (await (await browser.$('p*=By time')).isExisting()), { timeout: 80_000, interval: 500, timeoutMsg: 'the flag did not end the game' });
  const seconds = Math.round((Date.now() - startedAt) / 1000);
  const flagged = await text(browser, '[data-testid="clock-you"]');
  await browser.saveScreenshot(join(SHOTS, 'clock-flag.png'));
  const state = await invokeCommand<{ ended: { by: string; result: string }; clock: { white_ms: number } }>(browser, 'play_state');
  if (state.ended.by !== 'Time' || state.ended.result !== '0-1' || state.clock.white_ms !== 0) {
    fail(`the flag ended the game wrongly: ${JSON.stringify(state)}`);
  }
  await (await browser.$('button=Save the game')).click();
  await (await browser.$('p*=Saved.')).waitForDisplayed({ timeout: 10_000 });
  await (await browser.$('a=Review it')).click();
  await (await browser.$('[role="group"][aria-label="Moves"]')).waitForDisplayed({ timeout: 20_000 });
  await (await browser.$('button[aria-label="One move on"]')).click();
  // what the move took stands on the card, what was left beside the board (Step 10br)
  const beside = () => browser.execute(() => document.querySelector('[data-testid="you"]')?.textContent ?? '');
  await browser.waitUntil(async () => / · \d/.test(await text(browser, '[aria-label="This move"]')) && /\d+:\d\d/.test(await beside()), { timeout: 20_000, timeoutMsg: 'the review shows no clock' });
  const card = await text(browser, '[aria-label="This move"]');
  await browser.saveScreenshot(join(SHOTS, 'clock-review.png'));
  const clockLine = `${/^.*? · [^·]* · [\d.]+ s/.exec(card.replace(/\s+/g, ' '))?.[0] ?? card.slice(0, 60)}, beside the board ${await beside()}`;
  return `default ${chosen}; 1+0 game: running ${JSON.stringify(running)}, pause held at ${JSON.stringify(held)}, flag after about ${seconds} s (${JSON.stringify(flagged)}), saved; review card ${JSON.stringify(clockLine.trim())}`;
}

/**
 * Step 10ad: a timed game, then the window is closed the way a person does it. The next start shows
 * the game paused with the times it had. Returns the new session.
 */
async function closePhase(browser: WebdriverIO.Browser): Promise<{ browser: WebdriverIO.Browser; line: string }> {
  await invokeCommand(browser, 'play_new', { start: { fen: null, color: 'white', level: 9, assist: 'full', custom: [], clock: '600+0' } });
  // longer than the app's save beat, so the used time is on disk however the app goes away
  await browser.pause(12_000);
  // closing the main window ends the app; the session may report that itself
  await browser.closeWindow().catch(() => undefined);
  await new Promise((resolve) => setTimeout(resolve, 1500));
  await browser.deleteSession().catch(() => undefined);
  const again = await openApp();
  const state = await invokeCommand<{ clock: { paused: boolean; white_ms: number } }>(again, 'play_state');
  if (!state.clock.paused || state.clock.white_ms > 595_500 || state.clock.white_ms < 560_000) {
    fail(`after closing the window the game should be paused with at most 595 s left: ${JSON.stringify(state.clock)}`);
  }
  await go(again, '#/play');
  await (await again.$$('button=Resume'))[0]?.waitForDisplayed({ timeout: 20_000 });
  await expectPieces(again, 'the closed game', 'clock-closed');
  await invokeCommand(again, 'play_resume');
  await invokeCommand(again, 'play_resign');
  await invokeCommand(again, 'play_discard');
  return { browser: again, line: `a timed game closed with the window came back paused with ${Math.round(state.clock.white_ms / 1000)} s of 600 left` };
}

/**
 * Step 10ae: a short practice game in the real window. The Scandinavian as Black: the engine opens
 * with 1. e4 from the book, the dots show the book moves, a move outside the book is called out,
 * and the saved game's review says where the book was left.
 */
async function bookPhase(browser: WebdriverIO.Browser): Promise<string> {
  mkdirSync(SHOTS, { recursive: true });
  interface State { moves: { uci: string }[]; book: { moves: { san: string; to: string }[]; next: { to: string } | null } | null; legal: { uci: string; san: string }[] }
  // Step 10ak: a line is picked by its id, its moves
  await invokeCommand(browser, 'play_new', { start: { fen: null, color: 'black', level: 9, assist: 'full', custom: [], clock: 'unlimited', book_line: 'e2e4 d7d5' } });
  const state = await invokeCommand<State>(browser, 'play_state');
  if (state.moves[0]?.uci !== 'e2e4' || !state.book) {
    fail(`the practice game should open with 1. e4 and book help: ${JSON.stringify(state)}`);
  }
  await go(browser, '#/games');
  await (await browser.$('h1=Your games')).waitForDisplayed({ timeout: 20_000 });
  await go(browser, '#/play');
  await (await browser.$('[aria-label="Book"]')).waitForDisplayed({ timeout: 20_000 });
  await browser.pause(600);
  const dots = await browser.execute(() => document.querySelectorAll('.board .markers .marker.marker-book').length);
  // Step 10ak: one dot, the line's next move (d5), however many book moves there are
  if (dots !== 1 || state.book.next?.to !== 'd5' || state.book.moves.length < 2) {
    fail(`the board should show one book dot on d5, it shows ${dots} (${JSON.stringify(state.book)})`);
  }
  await expectPieces(browser, 'book', 'book-play');
  const outside = state.legal.find((l) => !state.book?.moves.some((m) => m.san === l.san));
  if (!outside) {
    fail('every move is a book move');
  }
  await invokeCommand(browser, 'play_move', { uci: outside.uci });
  await go(browser, '#/games');
  await (await browser.$('h1=Your games')).waitForDisplayed({ timeout: 20_000 });
  await go(browser, '#/play');
  await (await browser.$('p*=You left the book here')).waitForDisplayed({ timeout: 20_000 });
  const left = await text(browser, 'p*=You left the book here');
  // the pieces load after the screen does: count them, then take the picture (B-119)
  await expectPieces(browser, 'book left', 'book-left');
  await invokeCommand(browser, 'play_resign');
  const id = await invokeCommand<number>(browser, 'play_save');
  await go(browser, `#/games/${id}`);
  await (await browser.$('[data-testid="book-note"]')).waitForDisplayed({ timeout: 20_000 });
  const note = await text(browser, '[data-testid="book-note"]');
  // the pieces load after the screen does: count them, then take the picture (B-160)
  await expectPieces(browser, 'book review', 'book-review');
  if (!note.startsWith('Practised Scandinavian Defense. Left the book at move 1')) {
    fail(`the review note reads ${JSON.stringify(note)}`);
  }
  return `1. e4 from the book, ${dots} book dot of ${state.book.moves.length} book moves, ${outside.san} called out (${JSON.stringify(left)}), review: ${JSON.stringify(note)}; ${await caroKannPhase(browser)}`;
}

/**
 * Step 10ak: "car" in the book search lists every Caro-Kann line once, by its moves; the B12 line
 * picked on the screen is the one played: as Black, after 1. e4 c6 the engine plays 2. d4. Then
 * the Full game with the book dot, the move map and Square control on, for the picture.
 */
async function caroKannPhase(browser: WebdriverIO.Browser): Promise<string> {
  await go(browser, '#/games');
  await (await browser.$('h1=Your games')).waitForDisplayed({ timeout: 20_000 });
  await go(browser, '#/play');
  await (await browser.$('[aria-label="New game"]')).waitForDisplayed({ timeout: 20_000 });
  await (await browser.$('button*=Opening')).click();
  const search = await browser.$('[role="dialog"][aria-label="Opening"] input[type="search"]');
  await search.waitForDisplayed({ timeout: 10_000 });
  await search.setValue('car');
  const lineRows = '[role="dialog"][aria-label="Opening"] [role="radio"][data-id]';
  await browser.waitUntil(async () => (await browser.$$(lineRows)).length > 0, { timeout: 10_000, timeoutMsg: 'no book lines for "car"' });
  await browser.pause(400);
  const rows = await browser.execute((sel: string) => [...document.querySelectorAll<HTMLElement>(sel)].map((r) => ({ id: r.getAttribute('data-id') ?? '', text: (r.textContent ?? '').trim() })), lineRows);
  const ids = new Set(rows.map((r) => r.id));
  // the shorter plain "Caro-Kann Defense" lines come first; the search shows 30 rows
  const caro = rows.filter((r) => r.text.startsWith('Caro-Kann Defense B'));
  if (ids.size !== rows.length || caro.length < 4 || !caro.some((r) => r.id === 'e2e4 c7c6 d2d4')) {
    fail(`"car" lists ${rows.length} rows, ${ids.size} different, ${caro.length} Caro-Kann Defense lines: ${JSON.stringify(rows.slice(0, 12))}`);
  }
  await browser.saveScreenshot(join(SHOTS, 'book-search-car.png'));
  const b12 = await browser.$(`${lineRows}[data-id="e2e4 c7c6 d2d4"]`);
  await b12.click();
  const chosenLine: string = await browser.execute(() => [...document.querySelectorAll('button')].find((b) => (b.textContent ?? '').startsWith('Opening'))?.textContent ?? '');
  if (!chosenLine.includes('Caro-Kann')) {
    fail(`picking the B12 line left the Opening button reading ${JSON.stringify(chosenLine)}`);
  }
  await browser.keys('Escape');
  await startFromScreen(browser, { color: 'Black', assist: 'Full' });
  await browser.waitUntil(async () => (await invokeCommand<{ moves: unknown[] }>(browser, 'play_state')).moves.length === 1, { timeout: 30_000, timeoutMsg: 'the engine did not open the B12 line' });
  await waitForYourMove(browser, 'the screen did not show 1. e4');
  await browser.pause(600);
  // the book dot on c6, then the map and Square control on, and a piece clicked: every mark named
  await (await helpButton(browser, 'Control')).click();
  await (await browser.$('[data-testid="control-hover"][data-state="ready"]')).waitForExist({ timeout: 10_000 });
  await (await helpButton(browser, 'Move map')).click();
  await browser.waitUntil(async () => (await text(browser, '[data-testid="map-hover"]')).startsWith('Click a piece'), { timeout: 60_000, timeoutMsg: 'the map never came' });
  const reachBefore = await browser.execute(() => document.querySelectorAll('.board .markers .marker.marker-dot, .board .markers .marker.marker-circle').length);
  // the board is turned for Black: g8 sits where b1 sits on White's board (clickSquare counts from White's side)
  await clickSquare(browser, 'b1');
  await browser.waitUntil(async () => (await browser.execute(() => document.querySelectorAll('.board .markers [class*="marker-target-"]').length)) > 0, { timeout: 10_000, timeoutMsg: 'the clicked knight got no graded squares' });
  // Step 10ax: the written key under the board is gone (the tour behind "How this works" explains the marks)
  const key = (await browser.$('[data-testid="board-key"]').isExisting()) ? 'a key is still drawn' : 'no key under the board';
  const bookDots = await browser.execute(() => document.querySelectorAll('.board .markers .marker.marker-book').length);
  if (reachBefore !== 0 || bookDots !== 1 || key !== 'no key under the board') {
    fail(`with the map, Square control and the book on: ${reachBefore} map dots before a click, ${bookDots} book dots, key ${JSON.stringify(key)}`);
  }
  await expectPieces(browser, 'full game, everything on', 'play-all-on');
  await (await helpButton(browser, 'Move map')).click();
  await (await helpButton(browser, 'Control')).click();
  await invokeCommand(browser, 'play_move', { uci: 'c7c6' });
  const state = await invokeCommand<{ moves: { uci: string }[] }>(browser, 'play_state');
  if (state.moves[2]?.uci !== 'd2d4') {
    fail(`practising the B12 Caro-Kann the engine answered 1... c6 with ${JSON.stringify(state.moves[2])}, not 2. d4`);
  }
  await invokeCommand(browser, 'play_resign');
  await invokeCommand(browser, 'play_discard');
  return `"car": ${rows.length} rows, all different, ${caro.length} Caro-Kann Defense lines; B12 picked on the screen: after 1. e4 c6 the engine played 2. d4; with everything on the key read ${JSON.stringify(key)}`;
}

interface DrillRow { game_id: number; ply: number; text: string; due: boolean; spoiled: boolean; due_on: string | null; tries: number }
interface DrillGame { ended: { by: string; you: string } | null; my_turn: boolean; moves: unknown[]; legal: { uci: string }[]; drill: { goal: string; outcome: { converted: boolean; text: string } | null } | null }

/**
 * Step 10l: a drill in the real window. The list is on Play; the first drill is started with its
 * button and resigned, and is then scheduled for a later day.
 */
async function drillPhase(browser: WebdriverIO.Browser): Promise<string> {
  mkdirSync(SHOTS, { recursive: true });
  const list = await invokeCommand<{ drills: DrillRow[]; due: number; waiting: number }>(browser, 'drills_list');
  const first = list.drills[0];
  if (!first) {
    fail(`no endgame drill in the analysed test games (${list.waiting} wait for analysis)`);
  }
  await go(browser, '#/games');
  await (await browser.$('h1=Your games')).waitForDisplayed({ timeout: 20_000 });
  await go(browser, '#/play');
  await (await browser.$('[aria-label="Endgame drills"]')).waitForExist({ timeout: 20_000 });
  const button = await browser.$('[aria-label="Endgame drills"] button[aria-label^="Play it: the drill"]');
  await button.scrollIntoView();
  await browser.pause(300);
  await browser.saveScreenshot(join(SHOTS, 'drills-list.png'));
  await button.click();
  await (await browser.$('h1=Endgame drill')).waitForDisplayed({ timeout: 20_000 });
  await browser.pause(800);
  await expectPieces(browser, 'drill', 'drill-play');
  // Step 10bs: a drill starts with all the help, so its card says what to do
  if (!(await (await browser.$('section[aria-label="What to do"]')).isExisting())) {
    fail('the card of the drill does not say what to do');
  }
  await resignNow(browser);
  const outcome = await browser.$('.drill-outcome');
  await outcome.waitForDisplayed({ timeout: 20_000 });
  const said = await outcome.getText();
  await browser.saveScreenshot(join(SHOTS, 'drill-over.png'));
  if ((await commandCode(browser, 'play_save')) !== 'drill_not_saved') {
    fail('a drill could be saved as a game');
  }
  await (await browser.$('button=Back to the drills')).click();
  await (await browser.$('[aria-label="Endgame drills"]')).waitForExist({ timeout: 20_000 });
  const after = (await invokeCommand<{ drills: DrillRow[] }>(browser, 'drills_list')).drills.find((d) => d.game_id === first.game_id);
  if (!after || after.tries !== first.tries + 1 || after.due || !after.due_on) {
    fail(`the resigned drill should be scheduled: ${JSON.stringify(after)}`);
  }
  return `${list.drills.length} drills, ${JSON.stringify(first.text)}; resigned: ${JSON.stringify(said)}, then back on ${after.due_on}`;
}

/**
 * Step 10l on a copy of the real data (`E2E_DRILL_COPY=target/real-db-10l`): one drill is played in
 * the real window to its end with the hint's moves, then one is resigned, and the next day it is
 * due again.
 */
async function drillCopyRun(copy: string): Promise<void> {
  const dir = join(ROOT, copy);
  if (!copy.startsWith('target/') || !existsSync(join(dir, 'coach.db'))) {
    fail('E2E_DRILL_COPY must be a data folder under target/');
  }
  process.env.COACH_DATA_DIR = dir;
  process.env.COACH_STOCKFISH = STOCKFISH;
  const start = async (today?: string) => {
    if (today) {
      process.env.COACH_TODAY = today;
    }
    const driver = spawn('tauri-driver', ['--port', String(DRIVER_PORT), '--native-port', String(DRIVER_PORT + 1)], { stdio: 'inherit' });
    await waitForDriver();
    return { driver, browser: await openApp() };
  };
  mkdirSync(SHOTS, { recursive: true });
  let app = await start('2026-11-25');
  try {
    const { browser } = app;
    await go(browser, '#/play');
    const list = await invokeCommand<{ drills: DrillRow[]; due: number; waiting: number }>(browser, 'drills_list');
    console.log(`e2e-desktop: copy: ${list.drills.length} drills, ${list.due} due, ${list.waiting} waiting`);
    const target = list.drills.find((d) => d.spoiled && d.text.endsWith('the position was winning'));
    const other = list.drills.find((d) => d.spoiled && d !== target);
    if (!target || !other) {
      fail('the copy needs two spoiled drills');
    }
    await (await browser.$('[aria-label="Endgame drills"]')).waitForExist({ timeout: 20_000 });
    await (await browser.$('section[aria-label="Endgame drills"] h2')).scrollIntoView();
    await browser.pause(500);
    await browser.saveScreenshot(join(SHOTS, 'copy-drills-list.png'));
    let game = await invokeCommand<DrillGame>(browser, 'drill_start', { start: { game_id: target.game_id, ply: target.ply, assist: 'full', custom: [], clock: 'unlimited' } });
    await go(browser, '#/games');
    await (await browser.$('h1=Your games')).waitForDisplayed({ timeout: 20_000 });
    await go(browser, '#/play');
    await (await browser.$('h1=Endgame drill')).waitForDisplayed({ timeout: 20_000 });
    await browser.pause(1500);
    await browser.saveScreenshot(join(SHOTS, 'copy-drill-start.png'));
    for (let turn = 0; turn < 60 && !game.ended; turn += 1) {
      await invokeCommand(browser, 'play_hint');
      const hint = await invokeCommand<{ from: string; to: string | null }>(browser, 'play_hint');
      const wanted = `${hint.from}${hint.to ?? ''}`;
      const move = game.legal.find((l) => l.uci === `${wanted}q`) ?? game.legal.find((l) => l.uci.startsWith(wanted));
      if (!move) {
        fail(`the hint ${wanted} is not a legal move`);
      }
      game = await invokeCommand<DrillGame>(browser, 'play_move', { uci: move.uci });
    }
    if (!game.ended || !game.drill?.outcome) {
      fail(`the drill did not end: ${game.moves.length} half-moves`);
    }
    await go(browser, '#/games');
    await (await browser.$('h1=Your games')).waitForDisplayed({ timeout: 20_000 });
    await go(browser, '#/play');
    await (await browser.$('.drill-outcome')).waitForDisplayed({ timeout: 20_000 });
    await browser.pause(1500);
    await expectPieces(browser, 'copy drill', 'copy-drill-end');
    console.log(`e2e-desktop: copy: ${JSON.stringify(target.text)} played to the end: ${game.ended.by}, you ${game.ended.you}, ${game.moves.length} half-moves; ${game.drill.outcome.text}`);
    await invokeCommand(browser, 'play_discard');
    await invokeCommand(browser, 'drill_start', { start: { game_id: other.game_id, ply: other.ply, assist: 'none', custom: [], clock: 'unlimited' } });
    await invokeCommand(browser, 'play_resign');
    await invokeCommand(browser, 'play_discard');
    await app.browser.deleteSession();
    app.driver.kill();
    await new Promise((resolve) => setTimeout(resolve, 1000));
    app = await start('2026-11-26');
    const next = (await invokeCommand<{ drills: DrillRow[] }>(app.browser, 'drills_list')).drills.find((d) => d.game_id === other.game_id);
    if (!next?.due) {
      fail(`the resigned drill should be due again the next day: ${JSON.stringify(next)}`);
    }
    await go(app.browser, '#/play');
    await (await app.browser.$('[aria-label="Endgame drills"]')).waitForExist({ timeout: 20_000 });
    await (await app.browser.$('section[aria-label="Endgame drills"] h2')).scrollIntoView();
    await app.browser.pause(500);
    await app.browser.saveScreenshot(join(SHOTS, 'copy-drills-next-day.png'));
    console.log(`e2e-desktop: copy: resigned ${JSON.stringify(other.text)}, due again on ${next.due_on}`);
  } finally {
    await app.browser.deleteSession().catch(() => undefined);
    app.driver.kill();
  }
}

/**
 * A public puzzle position (Lichess puzzle 0000H, CC0) with the move handed to White: Black
 * threatens Qxg2 mate.
 */
const THREAT_FEN = 'r4rk1/pp3ppp/8/2bqp2Q/3N4/P2Bn2P/1PPN1P2/R1B2RK1 w - - 0 15';
/** A rook against a bishop, a draw whatever an engine's score says. */
const ROOK_BISHOP_FEN = '4k3/4b3/8/8/8/8/8/R3K3 w - - 0 41';

/** The arrows Show threats draws on the real board. */
async function threatArrows(browser: Browser): Promise<number> {
  return browser.execute(() => document.querySelectorAll('.board .arrows .arrow-threat').length);
}

/** Starts a Coach game from `fen` as White, presses Show threats and waits for its line. */
async function showThreats(browser: Browser, fen: string | null, line: string, shot: string): Promise<void> {
  await invokeCommand(browser, 'play_new', { start: { fen, color: 'white', level: 9, assist: 'coach', custom: [], clock: 'unlimited' } });
  await go(browser, '#/games');
  await (await browser.$('h1=Your games')).waitForDisplayed({ timeout: 20_000 });
  await go(browser, '#/play');
  await waitForYourMove(browser, 'the game did not start');
  await (await helpButton(browser, 'Threats')).click();
  await browser.waitUntil(async () => (await (await browser.$('[data-testid="threat-line"]')).getText()) === line, {
    timeout: 30_000,
    timeoutMsg: `Show threats did not say ${JSON.stringify(line)}`,
  });
  await browser.pause(800);
  await expectPieces(browser, shot, shot);
}

/** Adds an own game that starts in a four-piece endgame, saved evaluation and all. */
function addSmallEndgame(dataDir: string): void {
  const db = new DatabaseSync(join(dataDir, 'coach.db'));
  db.exec('PRAGMA busy_timeout = 10000');
  db.exec(`INSERT INTO games (user_id, source, source_game_id, white, black, my_color, result, time_control, my_rating,
      played_at, pgn, opening_eco, analysis_version, white_elo, black_elo, termination, speed, opening_family, origin)
    SELECT user_id, source, 'step-10al-endgame', 'You', 'rook-and-bishop', 'white', '0-1', time_control, my_rating,
      played_at, pgn, opening_eco, 2, white_elo, black_elo, termination, speed, opening_family, 'own'
    FROM games WHERE origin = 'own' ORDER BY id LIMIT 1`);
  const id = Number((db.prepare("SELECT id AS n FROM games WHERE source_game_id = 'step-10al-endgame'").get() as Record<string, unknown>)['n']);
  db.prepare('INSERT INTO plies (game_id, ply, fen_before, san, uci) VALUES (?, 0, ?, ?, ?)').run(id, ROOK_BISHOP_FEN, 'Kd1', 'e1d1');
  db.prepare('INSERT INTO ply_evals (game_id, ply, eval_white_cp) VALUES (?, 0, 600)').run(id);
  db.close();
}

/**
 * Step 10al in the real window: Show threats in a quiet position and in a puzzle position, the
 * endgame list with a tablebase verdict beside engine estimates, the Settings section and How the
 * numbers work. The small table files are the ones the tests use.
 */
async function correctnessPhase(dataDir: string): Promise<string> {
  mkdirSync(SHOTS, { recursive: true });
  let browser = await openApp();
  await showThreats(browser, null, 'No threat right now.', 'threats-quiet');
  const quiet = await invokeCommand<unknown>(browser, 'play_threats');
  if (quiet !== null || (await threatArrows(browser)) !== 0) {
    fail(`the start position shows a threat: ${JSON.stringify(quiet)}`);
  }
  await invokeCommand(browser, 'play_resign');
  await invokeCommand(browser, 'play_discard');
  await showThreats(browser, THREAT_FEN, 'The arrow shows what the other side threatens.', 'threats-puzzle');
  const threat = await invokeCommand<{ from: string; to: string } | null>(browser, 'play_threats');
  if (threat?.from !== 'd5' || threat.to !== 'g2' || (await threatArrows(browser)) !== 1) {
    fail(`the puzzle position should show d5 to g2: ${JSON.stringify(threat)}, ${await threatArrows(browser)} arrows`);
  }
  await invokeCommand(browser, 'play_resign');
  await invokeCommand(browser, 'play_discard');
  await browser.deleteSession();

  addSmallEndgame(dataDir);
  const tables = join(dataDir, 'tablebases');
  mkdirSync(tables, { recursive: true });
  for (const name of ['KRvKB', 'KRvK', 'KBvK']) {
    copyFileSync(join(ROOT, 'crates', 'coach-core', 'tests', 'fixtures', 'oracle', 'syzygy', `${name}.rtbw`), join(tables, `${name}.rtbw`));
  }
  browser = await openApp();
  await go(browser, '#/play');
  const list = await invokeCommand<{ drills: { text: string }[] }>(browser, 'drills_list');
  const exact = list.drills.filter((d) => d.text.endsWith('(tablebase)'));
  const estimated = list.drills.filter((d) => d.text.endsWith('(engine estimate)'));
  if (exact.length !== 1 || !exact[0]?.text.includes('the position was level') || estimated.length === 0 || exact.length + estimated.length !== list.drills.length) {
    fail(`the endgame list should mark one tablebase draw and the rest estimates: ${JSON.stringify(list.drills.map((d) => d.text))}`);
  }
  await (await browser.$('[aria-label="Endgame drills"]')).waitForExist({ timeout: 20_000 });
  // Step 10bf: "All drills" opens the list page on its endgames
  await (await browser.$('a=All drills')).click();
  const endgames = await browser.$('[role="list"][aria-label="All endgames"]');
  await endgames.waitForDisplayed({ timeout: 10_000 });
  const shown = String(await browser.execute(() => document.querySelector('[role="list"][aria-label="All endgames"]')?.textContent ?? ''));
  if (!shown.includes('(tablebase)') || !shown.includes('(engine estimate)')) {
    fail(`the list page should say where each endgame's verdict comes from: ${shown.slice(0, 300)}`);
  }
  await browser.execute(() => [...document.querySelectorAll('[role="list"][aria-label="All endgames"] > *')].find((r) => (r.textContent ?? '').includes('(tablebase)'))?.scrollIntoView({ block: 'center' }));
  await browser.pause(500);
  await browser.saveScreenshot(join(SHOTS, 'drills-sources.png'));

  await go(browser, '#/settings');
  const section = await browser.$('section[aria-label="Endgame tablebases"]');
  await section.waitForDisplayed({ timeout: 20_000 });
  await browser.waitUntil(async () => (await section.getText()).includes('3 of 145 files are here.'), { timeout: 20_000, timeoutMsg: 'Settings does not count the three files' });
  await section.scrollIntoView();
  await browser.pause(400);
  await browser.saveScreenshot(join(SHOTS, 'settings-tablebases.png'));

  await go(browser, '#/about');
  await (await browser.$('a[href$="/about/numbers"]')).click();
  await (await browser.$('h1=How the numbers work')).waitForDisplayed({ timeout: 20_000 });
  await browser.saveScreenshot(join(SHOTS, 'numbers.png'));
  await shotAtWidths(browser, 'numbers');
  await browser.deleteSession();
  return `quiet start: no threat; puzzle: d5 to g2 drawn; drills: ${exact.length} tablebase, ${estimated.length} estimate; About opens the page`;
}

function dbNumber(dataDir: string, sql: string): number {
  const db = new DatabaseSync(join(dataDir, 'coach.db'), { readOnly: true });
  try {
    return Number((db.prepare(sql).get() as Record<string, unknown>)['n']);
  } finally {
    db.close();
  }
}

/**
 * Step 10b: a database written before Analysis v2. The analysed games are set back to version 1
 * and lose their runner-up scores and grades, as a database from Step 10a has them. The app then
 * opens on it: the status line must count up while the real engine works through the queue, the
 * Pause button must stop the engine, and every puzzle and review from before must still be there.
 */
async function backgroundQueuePhase(dataDir: string): Promise<string> {
  const puzzlesBefore = dbNumber(dataDir, 'SELECT count(*) AS n FROM puzzles');
  const reviewsBefore = dbNumber(dataDir, 'SELECT count(*) AS n FROM reviews');
  const games = dbNumber(dataDir, 'SELECT count(*) AS n FROM games');
  const old = new DatabaseSync(join(dataDir, 'coach.db'));
  // the app of the phase before may still be closing: wait for its lock instead of failing (B-118)
  old.exec('PRAGMA busy_timeout = 10000');
  old.exec('UPDATE games SET analysis_version = 1');
  old.exec('UPDATE ply_evals SET second_cp = NULL, second_mate = NULL, grade = NULL');
  old.close();
  // a deeper search than the earlier steps, so the queue takes long enough to watch
  const settingsFile = join(dataDir, 'settings.json');
  const saved = JSON.parse(readFileSync(settingsFile, 'utf8')) as Record<string, unknown>;
  writeFileSync(settingsFile, JSON.stringify({ ...saved, engine_depth: 12 }));

  const browser = await openApp();
  await go(browser, '#/games');
  const line = await browser.$('[aria-label="Background analysis"]');
  await line.waitForDisplayed({ timeout: 20_000 });
  mkdirSync(SHOTS, { recursive: true });
  const seen: string[] = [];
  let shots = 0;
  let paused = false;
  const rowsWithSecond = () =>
    dbNumber(dataDir, 'SELECT count(*) AS n FROM ply_evals WHERE second_cp IS NOT NULL OR second_mate IS NOT NULL');
  const start = Date.now();
  while (Date.now() - start < 600_000) {
    // in one look: the line goes away the moment the last game is done
    const shown = await browser.execute(() => document.querySelector('[aria-label="Background analysis"]')?.textContent ?? '');
    const m = /Analysing (\d+) of (\d+)/.exec(shown);
    if (m && seen[seen.length - 1] !== m[1]) {
      seen.push(m[1] ?? '');
      if (shots < 2) {
        shots += 1;
        await browser.saveScreenshot(join(SHOTS, `status-line-${shots}.png`));
      }
    }
    if (seen.length >= 2 && !paused) {
      // Pause: the engine must stop being asked, Resume: it goes on
      paused = true;
      await (await browser.$('button=Pause')).click();
      await (await browser.$$('button=Resume'))[0]?.waitForDisplayed({ timeout: 10_000 });
      await browser.pause(2500); // the search in progress may still finish
      const frozen = rowsWithSecond();
      await browser.saveScreenshot(join(SHOTS, 'status-line-paused.png'));
      await browser.pause(4000);
      if (rowsWithSecond() !== frozen) {
        fail('the queue went on saving positions while it was paused');
      }
      await (await browser.$$('button=Resume'))[0]?.click();
      await (await browser.$('button=Pause')).waitForDisplayed({ timeout: 10_000 });
      await browser.waitUntil(() => rowsWithSecond() > frozen, { timeout: 30_000, timeoutMsg: 'the queue did not go on after Resume' });
      continue;
    }
    if (!/Analysing|paused/.test(shown)) {
      break;
    }
    await browser.pause(300);
  }
  if (new Set(seen).size < 2) {
    fail(`the status line never counted up; it showed done = ${JSON.stringify(seen)} (of ${games} games)`);
  }
  await browser.saveScreenshot(join(SHOTS, 'status-line-done.png'));
  await browser.deleteSession();
  const versions = dbNumber(dataDir, 'SELECT count(*) AS n FROM games WHERE analysis_version = 2');
  if (versions !== games) {
    fail(`only ${versions} of ${games} games reached version 2`);
  }
  const withSecond = dbNumber(dataDir, 'SELECT count(*) AS n FROM ply_evals WHERE second_cp IS NOT NULL OR second_mate IS NOT NULL');
  const graded = dbNumber(dataDir, 'SELECT count(*) AS n FROM ply_evals WHERE grade IS NOT NULL');
  if (withSecond === 0 || graded === 0) {
    fail(`version 2 stored ${withSecond} runner-up scores and ${graded} grades`);
  }
  const puzzlesAfter = dbNumber(dataDir, 'SELECT count(*) AS n FROM puzzles');
  const reviewsAfter = dbNumber(dataDir, 'SELECT count(*) AS n FROM reviews');
  if (puzzlesAfter < puzzlesBefore || reviewsAfter < reviewsBefore) {
    fail(`puzzles went from ${puzzlesBefore} to ${puzzlesAfter}, reviews from ${reviewsBefore} to ${reviewsAfter}`);
  }
  return `${games} games back from version 1 to 2 (status line counted ${seen.join(', ')}); ${withSecond} runner-up scores and ${graded} grades stored; puzzles ${puzzlesBefore} to ${puzzlesAfter}, reviews ${reviewsBefore} to ${reviewsAfter}`;
}

/**
 * Step 10w: study games in the real window. A real multi-game PGN file is imported through the file
 * input, imported again (nothing is added), listed under Study games, one game is analysed with the
 * real engine and its review is checked: both sides carry marks and there is a side switch. My games
 * must list exactly what it listed before.
 */
async function studyPhase(browser: Browser, dataDir: string, ownGames: number): Promise<void> {
  const file = join(dataDir, 'study.pgn');
  writeFileSync(file, readFileSync(RECORDED));
  await go(browser, '#/');
  // Start is Today once a game is analysed (Step 10t); both pages carry the PGN import box
  // Step 10ax: the file input is hidden behind the "Import a PGN file" button; the driver needs it shown to type a path
  const input = await browser.$('#pgn-file');
  await input.waitForExist({ timeout: 20_000 });
  await browser.execute(() => {
    const el = document.querySelector('#pgn-file') as HTMLInputElement | null;
    if (el) {
      el.hidden = false;
      el.style.display = 'block';
    }
  });
  await input.waitForDisplayed({ timeout: 5_000 });
  await input.setValue(file);
  const result = await browser.$('section[aria-label="PGN file import result"]');
  await result.waitForDisplayed({ timeout: 30_000 });
  const added = Number(/^(\d+) added/.exec(await result.getText())?.[1] ?? '0');
  if (added < 1) {
    fail(`importing the PGN file said ${JSON.stringify(await result.getText())}`);
  }
  await shotAtWidths(browser, 'import-file');
  // the same file again adds nothing. The app clears the input after each import, so the choice is made
  // again until the result says so (a choice made while the first import is still clearing is lost)
  await browser.pause(1000);
  const resultText = () => browser.execute(() => document.querySelector('section[aria-label="PGN file import result"]')?.textContent ?? '');
  for (let attempt = 0; attempt < 4 && !/already there/.test(await resultText()); attempt += 1) {
    await browser.execute(() => {
      const el = document.querySelector('#pgn-file') as HTMLInputElement | null;
      if (el) {
        el.value = '';
        el.hidden = false;
        el.style.display = 'block';
      }
    });
    await (await browser.$('#pgn-file')).setValue(file);
    await browser.pause(3000);
  }
  try {
    await browser.waitUntil(async () => /already there/.test(await resultText()), { timeout: 20_000 });
  } catch {
    const page = await browser.execute(() => {
      const el = document.querySelector('#pgn-file') as HTMLInputElement | null;
      return { files: el?.files?.length ?? null, main: (document.querySelector('main')?.innerText ?? '').slice(0, 400) };
    });
    await browser.saveScreenshot(join(SHOTS, 'import-file-twice.png'));
    fail(`importing the same file twice never said "already there"; the page: ${JSON.stringify(page)}`);
  }
  const again = await (await browser.$('section[aria-label="PGN file import result"]')).getText();
  if (!/^0 added/.test(again)) {
    fail(`importing the same file twice said ${JSON.stringify(again)}`);
  }
  await go(browser, '#/games?view=study');
  await (await browser.$('h1=Study games')).waitForDisplayed({ timeout: 20_000 });
  const ids: number[] = await browser.execute(() =>
    [...document.querySelectorAll('ul[aria-label="Study games"] li.gc a.gopen')].map((a) => Number((a.getAttribute('href') ?? '').split('/').pop()?.split('?')[0])),
  );
  if (ids.length !== added) {
    fail(`${added} study games were added but ${ids.length} are listed`);
  }
  await shotAtWidths(browser, 'study-games');
  await go(browser, '#/games');
  if ((await listedGames(browser)) !== ownGames) {
    fail('My games changed after a PGN file was imported');
  }
  const id = ids[0] ?? 0;
  await analyseAll(browser, [id]);
  // a study game has both sides' moves in the squares (Step 10bg; in pairs since Step 10bm)
  await browser.waitUntil(async () => (await tiles(browser)).length > 0, { timeout: 20_000, timeoutMsg: 'the study review drew no squares' });
  const colours = (await tiles(browser)).filter((t) => t.grade !== '').map((t) => (t.text.includes('...') ? 'black' : 'white'));
  if (!colours.includes('white') || !colours.includes('black')) {
    fail(`the study review marks only ${JSON.stringify([...new Set(colours)])}`);
  }
  await (await browser.$$('[role="group"][aria-label="Moves"] button'))[0]?.click();
  await expectPieces(browser, 'study review', 'study-review');
  console.log(`e2e-desktop: study games: ${added} imported, the same file again added none, both sides marked in game ${id}`);
}

/** Presses Escape in the bar (the real way to clear it) and checks the bar and the chips are gone. */
async function clearWithEscape(browser: Browser, bar: WebdriverIO.Element): Promise<void> {
  await bar.click();
  await browser.keys(['Escape']);
  await browser.waitUntil(async () => (await bar.getValue()) === '' && (await browser.$$('[aria-label="What the search understood"]')).length === 0, {
    timeout: 5_000,
    timeoutMsg: 'Escape did not clear the search bar',
  });
}

/**
 * Step 10i: the search bar in the real window. Typing "lost" shows exactly the games the unfiltered
 * list marks Lost, within about half a second of the last key (the 250 ms pause included); removing
 * the chip brings the full list back; Find similar from a card fills the bar and keeps that game in
 * the results; nonsense is a grey chip.
 */
async function searchPhase(browser: Browser, ownGames: number): Promise<string> {
  await go(browser, '#/games');
  await (await browser.$('h1=Your games')).waitForDisplayed({ timeout: 20_000 });
  const lostBefore: number = await browser.execute(
    () => [...document.querySelectorAll('ul[aria-label="Your games"] li.gc .gres')].filter((b) => b.textContent === 'Lost').length,
  );
  const bar = await browser.$('#game-search');
  await bar.click();
  const started = Date.now();
  await bar.setValue('lost');
  await browser.waitUntil(async () => (await browser.$$('[aria-label="What the search understood"] li')).length === 1, { timeout: 5_000, timeoutMsg: 'no chip appeared for "lost"' });
  await browser.waitUntil(async () => (await browser.$$('li.gc')).length === lostBefore, { timeout: 5_000, timeoutMsg: `the search did not show ${lostBefore} cards` });
  const typed = Date.now() - started;
  const badges: string[] = await browser.execute(() => [...document.querySelectorAll('li.gc .gres')].map((b) => b.textContent ?? ''));
  if (badges.length === 0 || badges.some((b) => b !== 'Lost')) {
    fail(`the search for "lost" shows ${JSON.stringify(badges)}`);
  }
  if (typed > 1500) {
    fail(`the search took ${typed} ms`);
  }
  await shotAtWidths(browser, 'search-lost');
  await (await browser.$('button[aria-label="Remove lost"]')).click();
  await browser.waitUntil(async () => (await browser.$$('li.gc')).length === ownGames, { timeout: 5_000, timeoutMsg: 'removing the chip did not bring the full list back' });
  await bar.setValue('zzzq');
  await (await browser.$('[aria-label="What the search understood"] li.no1')).waitForDisplayed({ timeout: 5_000 });
  await clearWithEscape(browser, bar);
  await browser.waitUntil(async () => (await browser.$$('li.gc')).length === ownGames, { timeout: 5_000 });
  // Find similar from the first card
  const first = (await browser.$$('li.gc'))[0];
  const href: string = (((await (await first?.$('a.gopen'))?.getAttribute('href')) ?? '').split('/').pop() ?? '').split('?')[0] ?? '';
  const similarStarted = Date.now();
  await (await first?.$('button.similar-link'))?.click();
  await browser.waitUntil(async () => (await browser.$$('[aria-label="What the search understood"] li')).length >= 1, { timeout: 5_000, timeoutMsg: 'Find similar made no chips' });
  const words: string = await bar.getValue();
  const found: string[] = await browser.execute(() => [...document.querySelectorAll('li.gc a.gopen')].map((a) => ((a.getAttribute('href') ?? '').split('/').pop() ?? '').split('?')[0] ?? ''));
  const similarMs = Date.now() - similarStarted;
  if (!found.includes(href)) {
    fail(`Find similar (${JSON.stringify(words)}) lost the game it started from; it shows ${JSON.stringify(found)}`);
  }
  await shotAtWidths(browser, 'search-similar');
  // the opening chip is made of several typed words: removing it takes all of them out and no others
  const family = (words.match(/^(.*?) (white|black) /i)?.[1] ?? '').trim();
  if (family !== '') {
    const chipTexts: string[] = await browser.execute(() => [...document.querySelectorAll('[aria-label="What the search understood"] li')].map((li) => li.textContent ?? ''));
    const at = chipTexts.findIndex((t) => t.toLowerCase().includes((family.split(' ')[0] ?? family).toLowerCase()));
    if (at < 0) {
      fail(`no chip names the opening ${JSON.stringify(family)}: the chips are ${JSON.stringify(chipTexts)} for ${JSON.stringify(words)}`);
    }
    const chip = (await browser.$$('[aria-label="What the search understood"] li'))[at] as WebdriverIO.Element;
    await (await chip.$('button[aria-label^="Remove"]')).click();
    await browser.waitUntil(async () => (await bar.getValue()) === words.slice(family.length).trim(), {
      timeout: 8_000,
      timeoutMsg: `removing the opening chip left ${JSON.stringify(await bar.getValue())} of ${JSON.stringify(words)}`,
    });
  }
  await clearWithEscape(browser, bar);
  return `"lost" showed ${lostBefore} of ${ownGames} games in ${typed} ms, Find similar (${JSON.stringify(words)}) showed ${found.length} in ${similarMs} ms and kept its own game`;
}

async function run(): Promise<void> {
  if (!existsSync(APP) || !existsSync(CLI)) {
    fail(`${APP} is missing: run \`cargo build -p coach-desktop --features custom-protocol\` first`);
  }
  const dataDir = mkdtempSync(join(tmpdir(), 'coach-e2e-'));
  const site = await startSite();
  let driver: ChildProcess | undefined;
  let last: Browser | undefined;
  try {
    // the app inherits these through tauri-driver
    process.env.COACH_DATA_DIR = dataDir;
    process.env.COACH_LICHESS_URL = site.url;
    // not from the environment: a new user has to type it, and the form has to ask for it (Step 10bt)
    delete process.env.COACH_CONTACT_EMAIL;
    process.env.COACH_CHESSCOM_URL = site.url;
    process.env.COACH_STOCKFISH = STOCKFISH;
    driver = spawn('tauri-driver', ['--port', String(DRIVER_PORT), '--native-port', String(DRIVER_PORT + 1)], { stdio: 'inherit' });
    await waitForDriver();

    // ---- first run: names, import with a live bar, the list ----
    let browser = await openApp();
    last = browser;
    if ((await text(browser, 'h1')) !== 'Welcome to Rookshetra') {
      fail('the first screen is not the welcome screen');
    }
    mkdirSync(SHOTS, { recursive: true });
    await shotAtWidths(browser, 'start-empty');
    await (await browser.$('#lichess')).setValue(USER);
    await (await browser.$('#chesscom')).setValue(CHESSCOM_USER);
    await (await browser.$('button=Save and import my games')).click();
    const why = await text(browser, '#form-problem');
    if (!why.includes('Enter your email address.') || site.requests.length > 0) {
      fail(`no email address: the form says ${JSON.stringify(why)} and the sites were asked ${String(site.requests.length)} times`);
    }
    await (await browser.$('#email')).setValue(EMAIL);
    await (await browser.$('button=Save and import my games')).click();
    // Step 10f: saving the names starts the first fetch on Start itself (no Import screen)

    const bar = await browser.$('[role="progressbar"]');
    await bar.waitForDisplayed({ timeout: 10_000 });
    // the first line is "Starting…"; it must move on to a real step while the site is slow to answer
    await browser.waitUntil(
      async () => /Asking Lichess|Lichess sent|Saving your Lichess/.test(await text(browser, '[role="status"]')),
      { timeout: 10_000, timeoutMsg: 'the progress line never moved past "Starting…"' },
    );
    await (await browser.$('strong=Done')).waitForDisplayed({ timeout: 30_000 });
    await (await browser.$('p.fetch-status')).waitForDisplayed();
    const lines: string[] = await browser.execute(() =>
      [...document.querySelectorAll('p.fetch-status .fetch-part span')].map((x) => x.textContent ?? ''),
    );
    const counts = lines.map((line) => /^(?:Lichess|Chess\.com): (\d+) new games?/.exec(line)?.[1] ?? '');
    if (counts.length !== 2 || counts.includes('')) {
      fail(`the import summary says ${JSON.stringify(lines)}`);
    }
    const imported = counts.reduce((sum, c) => sum + Number(c), 0);
    if (!Number.isInteger(imported) || imported < 1) {
      fail(`the import summary says ${JSON.stringify(lines)}`);
    }
    const told = [...site.agents];
    if (told.length === 0 || told.some((agent) => !agent.endsWith(`(contact: ${EMAIL})`))) {
      fail(`the sites should be told the address from the form; they were told ${JSON.stringify(told)}`);
    }
    await (await browser.$('a=See my games')).click();
    const first = await listedGames(browser);
    if (first !== imported) {
      fail(`${imported} games were imported but ${first} are listed`);
    }
    await browser.deleteSession(); // closes the app

    // ---- restart: same data folder, the list is still there ----
    browser = await openApp();
    last = browser;
    if ((await text(browser, 'h1')) !== 'Welcome back') {
      fail('after a restart the saved names were not offered');
    }
    if (!(await (await browser.$('button=Fetch new games')).isDisplayed())) {
      fail('Start shows no Fetch new games button for a saved account');
    }
    await shotAtWidths(browser, 'start-account');
    await (await browser.$('a=See my games')).click();
    const second = await listedGames(browser);
    if (second !== imported) {
      fail(`after a restart ${second} games are listed, expected ${imported}`);
    }
    // ---- Step 8: settings, a real review, labels equal to `coach report`, a puzzle ----
    await go(browser, '#/settings');
    const depth = await browser.$('#s-depth');
    await depth.waitForDisplayed();
    await depth.setValue(DEPTH);
    await (await browser.$('button=Save settings')).click();
    await (await browser.$('p=Saved.')).waitForDisplayed();

    await go(browser, '#/games');
    await listedGames(browser);
    const gameIds = (
      await browser.execute(() =>
        [...document.querySelectorAll('ul[aria-label="Your games"] a.gopen')].map((a) => Number(a.getAttribute('href')?.split('/').pop()?.split('?')[0])),
      )
    ).filter((n) => Number.isInteger(n));
    if (gameIds.length !== imported) {
      fail(`${imported} games were imported but ${gameIds.length} link to a review`);
    }
    await analyseAll(browser, gameIds);

    const rows = reportRows(dataDir);
    if (rows.length === 0) {
      fail('coach report lists no labelled move: the recorded games gave nothing to compare');
    }
    let compared = 0;
    for (const id of [...new Set(rows.map((r) => r.game))]) {
      await go(browser, `#/games/${id}`);
      const shown = await shownLabels(browser);
      for (const row of rows.filter((r) => r.game === id)) {
        // The report lists the puzzle label (10 / 20 / 30 points); the review shows the grade
        // (bands 5 / 10 / 20 since Step 10x, docs/grades.md). A move the report labels lost 10 or
        // more points, so the review shows a Mistake or worse (a Blunder when the label is one);
        // a Miss or a Book move shows its own grade with the label underneath.
        const grade = shown[row.move];
        const atLeast: Record<string, string[]> = {
          inaccuracy: ['mistake', 'blunder', 'miss', 'book'],
          mistake: ['mistake', 'blunder', 'miss', 'book'],
          blunder: ['blunder', 'miss', 'book'],
        };
        if (!(atLeast[row.label] ?? []).includes(grade ?? '')) {
          fail(`game ${id}: coach report says ${row.move} is a ${row.label}; the review shows ${JSON.stringify(shown[row.move])}`);
        }
        compared += 1;
      }
    }
    // a review in words: the first labelled move says what was better, with no bare engine number
    await go(browser, `#/games/${rows[0]?.game ?? 0}`);
    await (await browser.$('[role="group"][aria-label="Moves"]')).waitForDisplayed({ timeout: 20_000 });
    await expectPieces(browser, 'review', 'review-board');
    // Step 10c: every move of every analysed game has a grade, a colour and a mark
    for (const id of gameIds) {
      await go(browser, `#/games/${id}`);
      await (await browser.$('[role="group"][aria-label="Moves"]')).waitForDisplayed({ timeout: 20_000 });
      const drawn = await tiles(browser);
      const bare = drawn.filter((t) => t.grade === '' || t.colour === '' || t.shown === '').length + (drawn.length === 0 ? 1 : 0);
      if (bare !== 0) {
        fail(`game ${id}: ${bare} moves have no grade or no mark`);
      }
    }
    // first move: from and to squares tinted, with the mark on the board
    await go(browser, `#/games/${rows[0]?.game ?? 0}`);
    await (await browser.$$('[role="group"][aria-label="Moves"] button'))[0]?.click();
    await expectPieces(browser, 'review at the first move', 'review-first-move');
    const firstMove = await boardMarks(browser);
    if (firstMove.tinted !== 2 || firstMove.mark === null || firstMove.mark !== firstMove.grade) {
      fail(`at the first move the board shows ${JSON.stringify(firstMove)}`);
    }
    await reviewLayoutPhase(browser, rows[0]?.game ?? 0);
    await moveMapPhase(browser, rows[0]?.game ?? 0);
    if (!(await shotAtGrade(browser, gameIds, 'blunder', 'review-blunder'))) {
      fail('no game has a Blunder, so the review at a Blunder could not be shown');
    }
    if (await shotAtGrade(browser, gameIds, 'brilliant', 'review-brilliant')) {
      console.log('e2e-desktop: a Brilliant move was found and shown');
    } else {
      // the recorded games hold none: show a Great move instead and say so
      console.log('e2e-desktop: NOTE no Brilliant move in the recorded games; screenshot is of a Great move');
      if (!(await shotAtGrade(browser, gameIds, 'great', 'review-brilliant'))) {
        console.log('e2e-desktop: NOTE no Great move either (Great and Brilliant need a stored runner-up)');
      }
    }
    console.log(`e2e-desktop: facts: ${await factsPhase(browser, gameIds, dataDir)}`);
    await go(browser, `#/games/${rows[0]?.game ?? 0}`);
    await (await browser.$('[role="group"][aria-label="Moves"]')).waitForDisplayed({ timeout: 20_000 });
    await pressGrade(browser, ['mistake', 'blunder', 'inaccuracy']);
    // the card (Steps 10av and 10br): where the game stands in words, your chance and the score on a line of their own,
    // the reason, the better move with what it does; no score or percentage in a sentence. Read paragraph by paragraph:
    // the web view's own text of the card runs them together.
    const says = await browser.execute(() => {
      const el = document.querySelector('[aria-label="This move"]');
      const plain = (p: Element | null | undefined) => (p?.textContent ?? '').replace(/\s+/g, ' ').trim();
      const lines = [...(el?.querySelectorAll('p') ?? [])].filter((p) => p.closest('.rv-room') === null);
      return { grade: plain(el?.querySelector('h2')), chance: plain(lines.find((p) => p.matches('.card-numbers'))), sentences: lines.filter((p) => !p.matches('.card-numbers')).map(plain) };
    });
    if (
      !/^(Inaccuracy|Mistake|Miss|Blunder)$/.test(says.grade) ||
      !/^Your chance to win: (stays \d+%|\d+% → \d+%) score .+/.test(says.chance) ||
      !says.sentences.some((line) => /^(Better|A little better): \S+/.test(line)) ||
      says.sentences.some((line) => /\d+%|[-+−]\d+\.\d|\(/.test(line))
    ) {
      fail(`the review of a labelled move reads ${JSON.stringify(says)}`);
    }
    console.log(`e2e-desktop: the card of a weak move: ${JSON.stringify(says)}`);

    // one puzzle: ask for the answer, type it, and see it counted
    await go(browser, '#/puzzles');
    // Step 10n: the hub first; Start training opens the first puzzle in the order
    await (await browser.$('h1=Puzzles')).waitForDisplayed({ timeout: 20_000 });
    await pressWhenStill(browser, 'a=Solve it');
    // a Punish it puzzle asks its own question and tells its own story (Step 10ap)
    const heading = await browser.$('//h2[.="Find the best move" or .="Find what they missed"]');
    await heading.waitForDisplayed({ timeout: 20_000, timeoutMsg: `no puzzle was made from the mistakes; report labels: ${rows.map((r) => r.label).join(',')}` });
    const punish = (await heading.getText()) === 'Find what they missed';
    await expectPieces(browser, 'puzzle', 'puzzle-board');
    await (await browser.$('button=The answer')).click();
    const answer = await text(browser, 'p*=The best move is');
    const best = /The best move is (\S+?)\./.exec(answer)?.[1];
    if (!best) {
      fail(`the answer reads ${JSON.stringify(answer)}`);
    }
    // Step 10m: the story names the game, and the box for typing is behind a button
    const story = await text(browser, 'p.story');
    const wanted = punish
      ? /^After \d+\.(\.\.)? \S+ in your game vs .+, (White|Black) to move: find what your opponent missed\./
      : /^From your game vs .+, \d+ \w{3} \d{4}, move \d+: you played \S+/;
    if (!wanted.test(story)) {
      fail(`the puzzle story reads ${JSON.stringify(story)}`);
    }
    if (await (await browser.$('#move')).isExisting()) {
      fail('the typed-move box is open before Type a move was pressed');
    }
    await (await browser.$('button=Type a move')).click();
    await (await browser.$('#move')).setValue(best);
    await (await browser.$('button=Play')).click();
    await (await browser.$('p*=Correct.')).waitForDisplayed();
    // the old Due today address lands on the hub
    await go(browser, '#/due');
    await (await browser.$('h1=Puzzles')).waitForDisplayed();
    // every other screen, as the real window draws it, saved for a person to look at
    mkdirSync(SHOTS, { recursive: true });
    for (const [hash, name, heading] of [
      ['#/games', 'games', 'h1=Your games'],
      ['#/puzzles', 'puzzle-hub', 'h1=Puzzles'],
      ['#/openings', 'openings', 'h1=Openings'],
      ['#/dashboard', 'dashboard', 'h1=Progress'],
      ['#/settings', 'settings', 'h1=Settings'],
      ['#/about', 'about', 'h1=About Rookshetra'],
    ] as const) {
      await go(browser, hash);
      await (await browser.$(heading)).waitForDisplayed({ timeout: 20_000 });
      await browser.saveScreenshot(join(SHOTS, `${name}.png`));
      if (name === 'games') {
        await expectCards(browser, imported);
        await shotAtWidths(browser, 'games');
      }
    }
    console.log(`e2e-desktop: search: ${await searchPhase(browser, imported)}`);
    console.log(`e2e-desktop: coach: ${await coachPhase(browser, imported)}`);
    console.log(`e2e-desktop: navigation: ${await navigationPhase(browser)}`);
    console.log(`e2e-desktop: links: ${await linksPhase(browser)}`);
    console.log(`e2e-desktop: filter panel: ${await filterPanelPhase(browser, imported)}`);
    console.log(`e2e-desktop: explore: ${await explorePhase(browser, rows[0]?.game ?? 0)}`);
    const played = await playPhase(browser);
    browser = played.browser;
    last = browser;
    console.log(`e2e-desktop: play: ${played.line}`);
    console.log(`e2e-desktop: human levels: ${await humanPhase(browser)}`);
    console.log(`e2e-desktop: assist: ${await assistPhase(browser)}`);
    console.log(`e2e-desktop: square control: ${await controlPhase(browser, rows.map((r) => r.game).filter((g, i, all) => all.indexOf(g) === i))}`);
    console.log(`e2e-desktop: clock: ${await clockPhase(browser)}`);
    const closed = await closePhase(browser);
    browser = closed.browser;
    last = browser;
    console.log(`e2e-desktop: close: ${closed.line}`);
    console.log(`e2e-desktop: book: ${await bookPhase(browser)}`);
    console.log(`e2e-desktop: drills: ${await drillPhase(browser)}`);
    await studyPhase(browser, dataDir, imported);
    await browser.deleteSession();
    const queued = await backgroundQueuePhase(dataDir);
    console.log(`e2e-desktop: background queue: ${queued}`);
    console.log(`e2e-desktop: correctness: ${await correctnessPhase(dataDir)}`);
    driver?.kill();
    await new Promise((resolve) => setTimeout(resolve, 1000));
    console.log(`e2e-desktop: repetition: ${await repetitionPhase()}`);
    await new Promise((resolve) => setTimeout(resolve, 1000));
    console.log(`e2e-desktop: can you take it: ${await takePhase()}`);
    await new Promise((resolve) => setTimeout(resolve, 1000));
    console.log(`e2e-desktop: read and learn: ${await learnPhase()}`);
    if (
      !site.requests.some((r) => r.startsWith(`/api/games/user/${USER}`)) ||
      !site.requests.some((r) => r.includes(CHESSCOM_USER))
    ) {
      fail('the app never asked the mock site for the games of both sites');
    }
    console.log(`e2e-desktop: ok (${imported} games imported with a live progress bar; ${second} listed again after a restart; ${compared} labels equal to coach report; one puzzle solved)`);
  } catch (error) {
    await lastLook(last);
    throw error;
  } finally {
    driver?.kill();
    site.server.close();
    rmSync(dataDir, { recursive: true, force: true });
  }
}

/**
 * Step 10am in the real window: a public game that ended by repetition (Lichess FhmRWuot, CC0,
 * names removed), analysed by the real Stockfish. The end must read as even, and the move that
 * let the position come back must not be graded as a sound one. Uses its own empty data folder.
 */
async function repetitionPhase(): Promise<string> {
  const games = readFileSync(join(ROOT, 'crates', 'coach-core', 'tests', 'fixtures', 'oracle', 'games.tsv'), 'utf8');
  const sans = games.split('\n').find((l) => l.startsWith('FhmRWuot\t'))?.split('\t')[5]?.trim().split(' ') ?? [];
  if (sans.length === 0) {
    fail('the corpus game that ends by repetition is not in the fixtures');
  }
  const movetext = sans.map((san, i) => (i % 2 === 0 ? `${i / 2 + 1}. ${san}` : san)).join(' ');
  const pgn = `[Event "Repetition"]\n[Site "?"]\n[Date "2026.01.01"]\n[White "White"]\n[Black "Black"]\n[Result "1/2-1/2"]\n\n${movetext} 1/2-1/2\n`;
  const dir = mkdtempSync(join(tmpdir(), 'coach-repetition-'));
  const before = { dir: process.env.COACH_DATA_DIR, engine: process.env.COACH_STOCKFISH };
  process.env.COACH_DATA_DIR = dir;
  process.env.COACH_STOCKFISH = STOCKFISH;
  mkdirSync(SHOTS, { recursive: true });
  // the app inherits tauri-driver's environment, not this script's later changes: the driver is
  // started here, after the folder is set, or the app would open the user's own database
  const driver = spawn('tauri-driver', ['--port', String(DRIVER_PORT), '--native-port', String(DRIVER_PORT + 1)], { stdio: 'inherit' });
  let browser: Browser | undefined;
  try {
    await waitForDriver();
    browser = await openApp();
    const info = await invokeCommand<{ data_dir: string }>(browser, 'get_app_info');
    if (info.data_dir !== dir) {
      fail(`the app opened ${info.data_dir}, not the temporary folder`);
    }
    await invokeCommand(browser, 'import_pgn_file', { text: pgn });
    type Cards = { cards: { id: number; state: string }[] };
    const app = browser;
    const cards = () => invokeCommand<Cards>(app, 'list_study_cards', { page: { offset: 0, limit: 5 } });
    await browser.waitUntil(async () => (await cards()).cards[0]?.state === 'analysed', { timeout: 300_000, interval: 2000, timeoutMsg: 'the repetition game was not analysed in time' });
    const id = (await cards()).cards[0]?.id ?? 0;
    await go(browser, `#/games/${id}?move=${sans.length}`);
    await (await browser.$('[role="group"][aria-label="Moves"]')).waitForDisplayed({ timeout: 20_000 });
    const bar = await browser.$('[data-testid="eval-bar"][data-state="score"]');
    await bar.waitForDisplayed({ timeout: 20_000 });
    await browser.pause(800);
    await expectPieces(browser, 'repetition end', 'repetition-end');
    const score = (await bar.getAttribute('aria-label')) ?? '';
    const share = await bar.getAttribute('data-white-share');
    const allowed: { label: string; grade: string | null } | null = await browser.execute(() => {
      const move = [...document.querySelectorAll('[role="group"][aria-label="Moves"] button')].find((b) => (b.getAttribute('aria-label') ?? '').startsWith('41... Qf4+'));
      // Step 10ax: the strip's buttons name their grade at the end of the label ("41... Qf4+, Blunder")
      const label = move?.getAttribute('aria-label') ?? '';
      return move ? { label, grade: (label.split(', ')[1] ?? '').toLowerCase() || null } : null;
    });
    if (share !== '50.0') {
      fail(`the drawn game ends with White at ${share}% (${score}), not even`);
    }
    if (!allowed?.grade || ['best', 'great', 'brilliant', 'excellent', 'good', 'book'].includes(allowed.grade)) {
      fail(`41... Qf4+ lets the position come back but is graded ${JSON.stringify(allowed)}`);
    }
    await (await browser.$('[role="group"][aria-label="Moves"] button[aria-label^="41... Qf4+"]')).click();
    await browser.pause(1000);
    await browser.saveScreenshot(join(SHOTS, 'repetition-allowed.png'));
    return `${sans.length} half-moves analysed; the end reads ${JSON.stringify(score)} (White ${share}%); ${allowed.label}`;
  } finally {
    await browser?.deleteSession().catch(() => undefined);
    driver.kill();
    // `delete`, because assigning undefined would set the text "undefined"
    if (before.dir === undefined) {
      delete process.env.COACH_DATA_DIR;
    } else {
      process.env.COACH_DATA_DIR = before.dir;
    }
    if (before.engine === undefined) {
      delete process.env.COACH_STOCKFISH;
    } else {
      process.env.COACH_STOCKFISH = before.engine;
    }
    rmSync(dir, { recursive: true, force: true });
  }
}

interface LookView {
  id: number;
  kind: string;
  look: string;
  side: string;
  solver_moves: number;
  story: string;
}

/**
 * Step 10ap on a copy of the real data (after `coach puzzles looks --db <copy>`): the hub's Punish
 * it section, a Punish it puzzle played from the opponent's side, and a puzzle answered once through
 * the CLI that now shows colour swapped. Screenshots at 1280 and 360 wide, no sideways scroll.
 */
async function variantsPhase(browser: Browser, dir: string): Promise<void> {
  await go(browser, '#/puzzles');
  await (await browser.$('h1=Puzzles')).waitForDisplayed({ timeout: 20_000 });
  const punishHeading = await browser.$('section[aria-label="Punish it"] h2');
  if (!(await punishHeading.isExisting())) {
    fail('the hub has no Punish it section (run coach puzzles looks --db on the copy first)');
  }
  console.log(`e2e-desktop: hub: ${(await punishHeading.getText()).replace(/\s+/g, ' ')}`);
  // the section sits below the chips and the first sections: bring it into the window
  await punishHeading.scrollIntoView({ block: 'center' });
  await shotAtWidths(browser, 'variants-hub');
  const list = await invokeCommand<{ punish: { id: number }[]; puzzles: { id: number; kind: string }[] }>(browser, 'list_puzzles');
  const punish = list.punish[0];
  if (!punish) {
    fail('list_puzzles has no Punish it puzzle');
  }
  const view = await invokeCommand<LookView>(browser, 'get_puzzle', { id: punish.id });
  if (view.kind !== 'punish') {
    fail(`puzzle ${punish.id} is ${view.kind}, not punish`);
  }
  await go(browser, `#/puzzles/${punish.id}`);
  await (await browser.$('p.story')).waitForDisplayed({ timeout: 20_000 });
  console.log(`e2e-desktop: Punish it ${punish.id}: ${await text(browser, 'h1')} | ${await text(browser, 'p.story')}`);
  await expectPieces(browser, 'Punish it', 'variants-punish-board');
  await shotAtWidths(browser, 'variants-punish');
  const solution = await invokeCommand<{ line_san: string[] }>(browser, 'puzzle_solution', { id: punish.id });
  const first = solution.line_san[0] ?? fail('the Punish it puzzle has no line');
  await (await browser.$('button=Type a move')).click();
  await (await browser.$('#move')).setValue(first);
  await (await browser.$('button=Play')).click();
  await (await browser.$('p*=Correct.')).waitForDisplayed({ timeout: 30_000 });
  console.log(`e2e-desktop: Punish it answered ${first}: ${await text(browser, '.puzzle-notes p.good')}`);
  // a puzzle answered once through the CLI is shown colour swapped the next time
  for (const candidate of list.puzzles.filter((p) => p.kind === 'mistake').slice(0, 12)) {
    const seen = await invokeCommand<LookView>(browser, 'get_puzzle', { id: candidate.id });
    if (seen.solver_moves !== 1 || seen.look !== 'as_played') {
      continue;
    }
    const best = await invokeCommand<{ best_uci: string }>(browser, 'puzzle_solution', { id: candidate.id });
    execFileSync(CLI, ['puzzles', 'solve', String(candidate.id), best.best_uci, '--db', join(dir, 'coach.db')], { cwd: dir, encoding: 'utf8' });
    const next = await invokeCommand<LookView>(browser, 'get_puzzle', { id: candidate.id });
    if (next.look === 'as_played') {
      continue; // this puzzle's look was dropped by the engine check
    }
    await go(browser, `#/puzzles/${candidate.id}`);
    await (await browser.$('p.story')).waitForDisplayed({ timeout: 20_000 });
    console.log(`e2e-desktop: puzzle ${candidate.id} now shown ${next.look}: ${await text(browser, 'h1')} | ${await text(browser, 'p.story')}`);
    await expectPieces(browser, 'looks', 'variants-look-board');
    await shotAtWidths(browser, 'variants-look');
    const there = await invokeCommand<{ best_san: string }>(browser, 'puzzle_solution', { id: candidate.id });
    await (await browser.$('button=Type a move')).click();
    await (await browser.$('#move')).setValue(there.best_san);
    await (await browser.$('button=Play')).click();
    await (await browser.$('p*=Correct.')).waitForDisplayed({ timeout: 30_000 });
    console.log(`e2e-desktop: look note: ${await text(browser, '.puzzle-look')}`);
    await browser.saveScreenshot(join(SHOTS, 'variants-look-after.png'));
    return;
  }
  fail('no puzzle of the first twelve showed a look after one answer');
}

/**
 * Step 10m on a copy of the real data (`E2E_PUZZLE_COPY=target/real-db-10m-look`): a puzzle of
 * three moves is played in the real window, a screenshot before, between and after.
 */
async function puzzleCopyRun(copy: string): Promise<void> {
  const dir = join(ROOT, copy);
  if (!copy.startsWith('target/') || !existsSync(join(dir, 'coach.db'))) {
    fail('E2E_PUZZLE_COPY must be a data folder under target/');
  }
  process.env.COACH_DATA_DIR = dir;
  process.env.COACH_STOCKFISH = STOCKFISH;
  const driver = spawn('tauri-driver', ['--port', String(DRIVER_PORT), '--native-port', String(DRIVER_PORT + 1)], { stdio: 'inherit' });
  await waitForDriver();
  const browser = await openApp();
  mkdirSync(SHOTS, { recursive: true });
  try {
    await go(browser, '#/puzzles');
    // Step 10n: the hub on his data: the counts the screen shows, and a screenshot
    await (await browser.$('h1=Puzzles')).waitForDisplayed({ timeout: 20_000 });
    const counts: string[] = [];
    for (const h of await browser.$$('section.hub-section h2')) {
      counts.push((await h.getText()).replace(/\s+/g, ' '));
    }
    console.log(`e2e-desktop: hub copy: ${counts.join(' | ')}; ${await text(browser, 'p.lead')}`);
    await browser.saveScreenshot(join(SHOTS, 'puzzle-hub-copy.png'));
    // Step 10o: the chips on his data, then one theme chosen and cleared again
    const chips: string[] = [];
    for (const c of await browser.$$('.hub-filters .filter-chip')) {
      chips.push((await c.getText()).replace(/\s+/g, ' '));
    }
    console.log(`e2e-desktop: hub chips: ${chips.join(' | ')}`);
    const forkChip = "//button[contains(@class,'filter-chip')][starts-with(normalize-space(.),'Fork')]";
    const fork = await browser.$(forkChip);
    if (await fork.isExisting()) {
      await fork.click();
      await browser.pause(500);
      const kept: string[] = [];
      for (const h of await browser.$$('section.hub-section h2')) {
        kept.push((await h.getText()).replace(/\s+/g, ' '));
      }
      console.log(`e2e-desktop: hub with the Fork chip: ${kept.join(' | ')}`);
      await browser.saveScreenshot(join(SHOTS, 'puzzle-themes-copy.png'));
      await (await browser.$(forkChip)).click();
    }
    await variantsPhase(browser, dir);
    await practicePhase(browser);
    await go(browser, '#/puzzles');
    const list = await invokeCommand<{ puzzles: { id: number }[] }>(browser, 'list_puzzles');
    let wanted: { id: number; solver_moves: number; story: string } | undefined;
    for (const p of list.puzzles) {
      const view = await invokeCommand<{ id: number; solver_moves: number; story: string }>(browser, 'get_puzzle', { id: p.id });
      if (view.solver_moves === 3 && !wanted) {
        wanted = view;
      }
    }
    if (!wanted) {
      fail('the copy has no puzzle of three moves');
    }
    console.log(`e2e-desktop: puzzle copy: ${list.puzzles.length} puzzles; playing ${wanted.id}: ${wanted.story}`);
    await go(browser, `#/puzzles/${wanted.id}`);
    await (await browser.$('p.story')).waitForDisplayed({ timeout: 20_000 });
    await expectPieces(browser, 'puzzle copy', 'puzzle-copy-board');
    await browser.pause(800);
    await browser.saveScreenshot(join(SHOTS, 'puzzle-copy-before.png'));
    const solution = await invokeCommand<{ line_san: string[] }>(browser, 'puzzle_solution', { id: wanted.id });
    await (await browser.$('button=Type a move')).click();
    for (let step = 0; step < 3; step += 1) {
      const move = solution.line_san[2 * step];
      if (!move) {
        fail(`the line has no move ${step + 1}: ${JSON.stringify(solution.line_san)}`);
      }
      await (await browser.$('#move')).setValue(move);
      await (await browser.$('button=Play')).click();
      await (await browser.$('p*=Correct.')).waitForDisplayed({ timeout: 30_000 });
      console.log(`e2e-desktop: puzzle copy: step ${step + 1} ${move}: ${await text(browser, '.puzzle-notes p.good')}`);
      await browser.pause(1000);
      await browser.saveScreenshot(join(SHOTS, step < 2 ? 'puzzle-copy-between.png' : 'puzzle-copy-after.png'));
      if (step < 2) {
        // the app has answered: the progress line moves on and the board shows the new position
        await (await browser.$(`p*=Move ${step + 2} of 3`)).waitForDisplayed({ timeout: 10_000 });
      }
    }
    const themeLine = await browser.$('.puzzle-themes');
    console.log(
      `e2e-desktop: puzzle copy: theme line: ${(await themeLine.isExisting()) ? await themeLine.getText() : '(none: this puzzle has no theme)'}`,
    );
    const link = await (await browser.$('a=See it in your game')).getAttribute('href');
    console.log(`e2e-desktop: puzzle copy: ended; "See it in your game" goes to ${link}`);
  } finally {
    await browser.deleteSession().catch(() => undefined);
    driver.kill();
  }
}

/**
 * Step 10aq: the real window on a copy of his data: the hub's "Train this theme" with the shipped
 * Lichess set, a practice puzzle with its source line and pieces drawn, an answer saved apart from
 * his own numbers, and "More like this" on one of his own puzzles that has a theme.
 */
async function practicePhase(browser: Browser): Promise<void> {
  await go(browser, '#/puzzles');
  await (await browser.$('h1=Puzzles')).waitForDisplayed({ timeout: 20_000 });
  const section = await browser.$('section[aria-label="Train this theme"]');
  await section.waitForExist({ timeout: 20_000 });
  await (await browser.$('section[aria-label="Train this theme"] h2')).scrollIntoView({ block: 'start' });
  console.log(`e2e-desktop: practice hub: ${(await section.getText()).replace(/\s+/g, ' ').slice(0, 260)}`);
  await shotAtWidths(browser, 'practice-hub', 'section[aria-label="Train this theme"] table');
  const before = await invokeCommand<{ streak: number; reviews_due: unknown[] }>(browser, 'list_puzzles');
  const dashBefore = await invokeCommand<{ reviews_due: number; puzzles_tried: number }>(browser, 'dashboard');
  await go(browser, '#/practice/fork');
  await (await browser.$('p.story')).waitForDisplayed({ timeout: 20_000 });
  console.log(`e2e-desktop: practice puzzle: ${await text(browser, 'h1')} | ${await text(browser, 'p.story')}`);
  await expectPieces(browser, 'practice', 'practice-board');
  await shotAtWidths(browser, 'practice-puzzle');
  const id = (await text(browser, 'p.story')).match(/puzzle ([A-Za-z0-9]{5})\./)?.[1] ?? fail('no puzzle id in the source line');
  const solution = await invokeCommand<{ line_san: string[] }>(browser, 'practice_solution', { id });
  await (await browser.$('button=Type a move')).click();
  const steps = Math.ceil(solution.line_san.length / 2);
  for (let step = 0; step < steps; step += 1) {
    const move = solution.line_san[2 * step] ?? fail('the practice line is short');
    await (await browser.$('#move')).setValue(move);
    await (await browser.$('button=Play')).click();
    await (await browser.$('p*=Correct.')).waitForDisplayed({ timeout: 30_000 });
    await browser.pause(500);
  }
  console.log(`e2e-desktop: practice solved: ${await text(browser, '.puzzle-notes p.good')}`);
  await browser.saveScreenshot(join(SHOTS, 'practice-solved.png'));
  const after = await invokeCommand<{ streak: number; reviews_due: unknown[] }>(browser, 'list_puzzles');
  const dashAfter = await invokeCommand<{ reviews_due: number; puzzles_tried: number }>(browser, 'dashboard');
  if (before.streak !== after.streak || dashBefore.reviews_due !== dashAfter.reviews_due || dashBefore.puzzles_tried !== dashAfter.puzzles_tried) {
    fail(`practice changed his numbers: ${JSON.stringify({ before, after, dashBefore, dashAfter })}`);
  }
  console.log(`e2e-desktop: his numbers after a practice answer: streak ${after.streak}, reviews due ${dashAfter.reviews_due}, puzzles tried ${dashAfter.puzzles_tried} (all unchanged)`);
  // the band rule on the copy: ten puzzles of one theme, two of them failed, then the band moves up
  let lastMessage = '';
  for (let n = 0; n < 10; n += 1) {
    const next = await invokeCommand<string>(browser, 'practice_next', { theme: 'pin' });
    const view = await invokeCommand<{ fen: string; solver_moves: number }>(browser, 'get_practice_puzzle', { id: next, theme: 'pin' });
    const line = await invokeCommand<{ line_san: string[]; best_uci: string }>(browser, 'practice_solution', { id: next });
    let done: { finished: boolean; message: string; step: number; misses: number } | undefined;
    if (n === 3 || n === 6) {
      const legal = await invokeCommand<{ uci: string }[]>(browser, 'legal_moves', { fen: view.fen });
      const wrong = legal.find((m) => m.uci !== line.best_uci) ?? fail('no wrong legal move');
      for (let misses = 0; misses < 3; misses += 1) {
        done = await invokeCommand(browser, 'answer_practice', { id: next, theme: 'pin', mv: wrong.uci, step: 0, misses });
      }
    } else {
      let step = 0;
      let misses = 0;
      for (;;) {
        const answered: { finished: boolean; message: string; step: number; misses: number } = await invokeCommand(browser, 'answer_practice', {
          id: next,
          theme: 'pin',
          mv: line.line_san[2 * step] ?? fail('line short'),
          step,
          misses,
        });
        done = answered;
        step = answered.step;
        misses = answered.misses;
        if (answered.finished) {
          break;
        }
      }
    }
    lastMessage = done?.message ?? '';
  }
  console.log(`e2e-desktop: pin after 10 answers (8 solved, 2 failed): ${lastMessage}`);
  const hubAfter = await invokeCommand<{ themes: { key: string; bands: { label: string; current: boolean }[] }[] }>(browser, 'practice_hub');
  const pinNow = hubAfter.themes.find((t) => t.key === 'pin')?.bands.find((b) => b.current)?.label;
  console.log(`e2e-desktop: the band in Pin is now ${pinNow}; Fork is still ${hubAfter.themes.find((t) => t.key === 'fork')?.bands.find((b) => b.current)?.label}`);
  if (pinNow !== '800-1199') {
    fail(`the band in Pin did not move up after 8 of 10 (it is ${pinNow})`);
  }
  const afterBands = await invokeCommand<{ streak: number }>(browser, 'list_puzzles');
  if (afterBands.streak !== after.streak) {
    fail('ten more practice answers changed the streak');
  }
  // More like this on one of his own puzzles that has a theme
  const list = await invokeCommand<{ puzzles: { id: number; themes: string[]; kind: string }[] }>(browser, 'list_puzzles');
  const withTheme = list.puzzles.find((p) => p.kind === 'mistake' && p.themes.some((t) => ['fork', 'pin', 'hanging_piece', 'back_rank_mate'].includes(t)));
  const link = withTheme ? await invokeCommand<{ theme: string } | null>(browser, 'more_like_this', { id: withTheme.id }) : null;
  console.log(`e2e-desktop: More like this for puzzle ${withTheme?.id ?? '-'}: ${link ? link.theme : '(none)'}`);
  const none = list.puzzles.filter((p) => p.themes.length === 0).slice(0, 5);
  for (const p of none) {
    const l = await invokeCommand<{ theme: string } | null>(browser, 'more_like_this', { id: p.id });
    console.log(`e2e-desktop: More like this for a puzzle with no theme ${p.id}: ${l ? l.theme + ' (missed-mate reason)' : '(no button)'}`);
  }
  const all = { with: 0, total: list.puzzles.length };
  for (const p of list.puzzles) {
    if (await invokeCommand<unknown>(browser, 'more_like_this', { id: p.id })) {
      all.with += 1;
    }
  }
  console.log(`e2e-desktop: puzzles that get More like this: ${all.with} of ${all.total}`);
  if (withTheme && link) {
    const view = await invokeCommand<{ solver_moves: number }>(browser, 'get_puzzle', { id: withTheme.id });
    const sol = await invokeCommand<{ line_san: string[] }>(browser, 'puzzle_solution', { id: withTheme.id });
    await go(browser, `#/puzzles/${withTheme.id}`);
    await (await browser.$('p.story')).waitForDisplayed({ timeout: 20_000 });
    await (await browser.$('button=Type a move')).click();
    for (let step = 0; step < view.solver_moves; step += 1) {
      const move = sol.line_san[2 * step] ?? fail('line short');
      await (await browser.$('#move')).setValue(move);
      await (await browser.$('button=Play')).click();
      await (await browser.$('.puzzle-notes p.good, .puzzle-notes p.bad')).waitForDisplayed({ timeout: 30_000 });
      await browser.pause(600);
    }
    await (await browser.$('a=More like this')).waitForDisplayed({ timeout: 10_000 });
    console.log(`e2e-desktop: More like this shown on puzzle ${withTheme.id}, goes to ${await (await browser.$('a=More like this')).getAttribute('href')}`);
    await shotAtWidths(browser, 'more-like-this', 'a=More like this');
  }
}

/** `E2E_REPETITION=1`: only the Step 10am check. */
async function repetitionRun(): Promise<void> {
  console.log(`e2e-desktop: repetition: ${await repetitionPhase()}`);
}

/**
 * Step 10p on a copy of the real data (`E2E_TREE_COPY=target/real-db-b6-10p`): the two lists, the
 * biggest family's tree walked with the arrow keys, and "Show these N games" listing exactly the
 * games the tree counted for that move. Screenshots at both widths.
 */
async function treeCopyRun(copy: string): Promise<void> {
  const dir = join(ROOT, copy);
  if (!copy.startsWith('target/') || !existsSync(join(dir, 'coach.db'))) {
    fail('E2E_TREE_COPY must be a data folder under target/');
  }
  process.env.COACH_DATA_DIR = dir;
  process.env.COACH_STOCKFISH = STOCKFISH;
  const driver = spawn('tauri-driver', ['--port', String(DRIVER_PORT), '--native-port', String(DRIVER_PORT + 1)], { stdio: 'inherit' });
  await waitForDriver();
  const browser = await openApp();
  mkdirSync(SHOTS, { recursive: true });
  try {
    await go(browser, '#/openings');
    await (await browser.$('h1=Openings')).waitForDisplayed({ timeout: 20_000 });
    const lists: string[] = [];
    for (const h of await browser.$$('section.hub-section h2')) {
      lists.push((await h.getText()).replace(/\s+/g, ' '));
    }
    console.log(`e2e-desktop: tree copy: lists: ${lists.join(' | ')}`);
    await shotAtWidths(browser, 'tree-copy-lists');
    // the biggest family of each colour, from the data the screen reads
    type Row = { family: string; games: number };
    const found = await invokeCommand<{ white: Row[]; black: Row[] }>(browser, 'opening_families');
    const biggest = (rows: Row[]) => rows.reduce((a, b) => (b.games > a.games ? b : a));
    const pick = found.black.length > 0 ? { side: 'black', row: biggest(found.black) } : { side: 'white', row: biggest(found.white) };
    console.log(
      `e2e-desktop: tree copy: ${String(found.white.length)} White and ${String(found.black.length)} Black families; opening ${pick.row.family} as ${pick.side} (${String(pick.row.games)} games)`,
    );
    await go(browser, `#/openings/${encodeURIComponent(pick.row.family)}?side=${pick.side}`);
    await (await browser.$('[role="tree"]')).waitForDisplayed({ timeout: 20_000 });
    await expectPieces(browser, 'tree copy', 'tree-copy-board');
    await (await browser.$('[role="tree"]')).click();
    for (let i = 0; i < 3; i += 1) {
      await browser.keys(['ArrowDown']);
    }
    await browser.pause(400);
    const selected = await browser.$('[role="treeitem"][aria-selected="true"]');
    const label = (await selected.getText()).replace(/\s+/g, ' ');
    const shows = await (await browser.$('a*=Show th')).getText();
    console.log(`e2e-desktop: tree copy: selected "${label}"; link "${shows}"`);
    await shotAtWidths(browser, 'tree-copy-node', '[role="tree"]');
    await (await browser.$('a*=Show th')).click();
    await (await browser.$('h1=Your games')).waitForDisplayed({ timeout: 20_000 });
    await browser.pause(800);
    const paragraphs: string[] = [];
    for (const para of await browser.$$('main p')) {
      paragraphs.push((await para.getText()).trim());
    }
    const count = paragraphs.find((t) => /^\d+ (of \d+ )?games?\b/.test(t)) ?? paragraphs.join(' | ');
    console.log(`e2e-desktop: tree copy: the Games list says "${count}"`);
    await browser.saveScreenshot(join(SHOTS, 'tree-copy-games.png'));
    const want = /(\d+)/.exec(shows)?.[1] ?? '1';
    const got = /^(\d+)\b/.exec(count.trim())?.[1] ?? '';
    if (want === '' || want !== got) {
      fail(`the tree counted ${want} games but the Games list says "${count}"`);
    }
  } finally {
    await browser.deleteSession().catch(() => undefined);
    driver.kill();
  }
}

/**
 * Step 10q on a copy of the real data (`E2E_LINES_COPY=target/real-db-b6-10q`): Lines due on the
 * openings list, the slip mark on a tree, a whole run in the real window (his usual slip first,
 * then the better move), and the schedule and his game numbers after it. Screenshots at both widths.
 */
async function linesCopyRun(copy: string): Promise<void> {
  const dir = join(ROOT, copy);
  if (!copy.startsWith('target/') || !existsSync(join(dir, 'coach.db'))) {
    fail('E2E_LINES_COPY must be a data folder under target/');
  }
  process.env.COACH_DATA_DIR = dir;
  process.env.COACH_STOCKFISH = STOCKFISH;
  const driver = spawn('tauri-driver', ['--port', String(DRIVER_PORT), '--native-port', String(DRIVER_PORT + 1)], { stdio: 'inherit' });
  await waitForDriver();
  const browser = await openApp();
  mkdirSync(SHOTS, { recursive: true });
  type Step = { uci: string; san: string };
  type Line = { id: string; family: string; side: string; path: Step[]; slip: Step; answer: Step; follow: Step[]; source: string };
  try {
    const before = (await invokeCommand<{ games_total: number }>(browser, 'dashboard')).games_total;
    const lines = await invokeCommand<{ due: { id: string; text: string }[]; later: { id: string }[] }>(browser, 'drill_lines');
    console.log(`e2e-desktop: lines copy: ${String(lines.due.length)} due, ${String(lines.later.length)} later; games ${String(before)}`);
    for (const row of lines.due) {
      console.log(`e2e-desktop: lines copy: due: ${row.text}`);
    }
    if (lines.due.length === 0) {
      fail('the copy has no drill line due');
    }
    await go(browser, '#/openings');
    await (await browser.$('h1=Openings')).waitForDisplayed({ timeout: 20_000 });
    await (await browser.$('section[aria-label="Lines due"]')).waitForDisplayed({ timeout: 20_000 });
    await shotAtWidths(browser, 'lines-copy-openings');
    const line = await invokeCommand<Line>(browser, 'drill_line', { id: lines.due[0]?.id });
    // the tree of that line's family shows its slip mark and the way in
    await go(browser, `#/openings/${encodeURIComponent(line.family)}?side=${line.side}`);
    await (await browser.$('[role="tree"]')).waitForDisplayed({ timeout: 20_000 });
    const tag = await browser.$('.tree-tag.slip');
    await tag.waitForDisplayed({ timeout: 20_000 });
    console.log(`e2e-desktop: lines copy: tree mark "${await tag.getText()}" in ${line.family} as ${line.side}`);
    await (await tag.parentElement()).click();
    await (await browser.$('a=Drill this line')).waitForDisplayed();
    await shotAtWidths(browser, 'lines-copy-tree', '[role="tree"]');
    await (await browser.$('a=Drill this line')).click();
    await (await browser.$('h1*=Drill:')).waitForDisplayed({ timeout: 20_000 });
    const say = async (san: string) => {
      await (await browser.$('button=Show me the move')).waitForDisplayed({ timeout: 20_000 });
      if (!(await (await browser.$('#drill-move')).isDisplayed())) {
        await (await browser.$('button=Type a move')).click();
      }
      await (await browser.$('#drill-move')).setValue(san);
      await (await browser.$('button=Play it')).click();
      await browser.pause(300);
    };
    const mine = (i: number) => (i % 2 === 0) === (line.side === 'white');
    const sans = [...line.path.map((s) => s.san), line.answer.san, ...line.follow.map((s) => s.san)];
    await expectPieces(browser, 'lines copy', 'lines-copy-board');
    for (let i = 0; i < sans.length; i += 1) {
      if (!mine(i)) {
        continue;
      }
      if (i === line.path.length) {
        await say(line.slip.san);
        const told = (await (await browser.$('.drill-status')).getText()).replace(/\s+/g, ' ');
        console.log(`e2e-desktop: lines copy: his usual slip at the question: "${told}"`);
        await shotAtWidths(browser, 'lines-copy-wrong');
      }
      await say(sans[i] ?? '');
    }
    const end = await browser.$('.drill-end');
    await end.waitForDisplayed({ timeout: 30_000 });
    await browser.pause(800);
    console.log(`e2e-desktop: lines copy: end: "${(await end.getText()).replace(/\s+/g, ' ')}"`);
    await shotAtWidths(browser, 'lines-copy-end', '.drill-end');
    const after = await invokeCommand<{ due: unknown[]; later: { id: string; due_on: string | null }[] }>(browser, 'drill_lines');
    const moved = after.later.find((r) => r.id === line.id);
    console.log(`e2e-desktop: lines copy: after the run ${String(after.due.length)} due, the line returns on ${moved?.due_on ?? '(not moved)'}`);
    if (!moved) {
      fail('the finished line did not move to a later day');
    }
    const games = (await invokeCommand<{ games_total: number }>(browser, 'dashboard')).games_total;
    if (games !== before) {
      fail(`a drill run changed the game count: ${String(before)} -> ${String(games)}`);
    }
    console.log(`e2e-desktop: lines copy: games still ${String(games)}`);
  } finally {
    await browser.deleteSession().catch(() => undefined);
    driver.kill();
  }
}

/**
 * `E2E_PLAY_HERE=1`: only Step 10aw's bug (B-219) in the real window. A drill is left open, an old
 * game is opened and Play from here must offer that position, not the drill. A fresh data folder:
 * the recorded games are imported and analysed first, as in the main run.
 */
async function playHereRun(): Promise<void> {
  // Download PGN writes into a folder of this run, never into the real Downloads (Step 10aw)
  const config = mkdtempSync(join(tmpdir(), 'coach-e2e-config-'));
  const downloads = mkdtempSync(join(tmpdir(), 'coach-e2e-downloads-'));
  writeFileSync(join(config, 'user-dirs.dirs'), `XDG_DOWNLOAD_DIR="${downloads}"\n`);
  process.env.XDG_CONFIG_HOME = config;
  const dataDir = mkdtempSync(join(tmpdir(), 'coach-e2e-'));
  const site = await startSite();
  process.env.COACH_DATA_DIR = dataDir;
  process.env.COACH_LICHESS_URL = site.url;
  process.env.COACH_CONTACT_EMAIL = 'e2e@example.com';
  process.env.COACH_CHESSCOM_URL = site.url;
  process.env.COACH_STOCKFISH = STOCKFISH;
  const driver = spawn('tauri-driver', ['--port', String(DRIVER_PORT), '--native-port', String(DRIVER_PORT + 1)], { stdio: 'inherit' });
  await waitForDriver();
  const browser = await openApp();
  mkdirSync(SHOTS, { recursive: true });
  try {
    await (await browser.$('#lichess')).setValue(USER);
    await (await browser.$('#chesscom')).setValue(CHESSCOM_USER);
    await (await browser.$('#email')).setValue(EMAIL);
    await (await browser.$('button=Save and import my games')).click();
    await (await browser.$('strong=Done')).waitForDisplayed({ timeout: 30_000 });
    await go(browser, '#/settings');
    const depth = await browser.$('#s-depth');
    await depth.waitForDisplayed();
    await depth.setValue(DEPTH);
    await (await browser.$('button=Save settings')).click();
    await (await browser.$('p=Saved.')).waitForDisplayed();
    await go(browser, '#/games');
    await listedGames(browser);
    const ids = (
      await browser.execute(() =>
        [...document.querySelectorAll('ul[aria-label="Your games"] a.gopen')].map((a) => Number(a.getAttribute('href')?.split('/').pop()?.split('?')[0])),
      )
    ).filter((n) => Number.isInteger(n));
    await analyseAll(browser, ids);
    console.log(`e2e-desktop: play here: ${await playHerePhase(browser, downloads)}`);
  } finally {
    await browser.deleteSession().catch(() => undefined);
    driver.kill();
    site.server.close();
    rmSync(dataDir, { recursive: true, force: true });
  }
}

/** `E2E_LEARN=1`: only Step 10br's case. */
async function learnRun(): Promise<void> {
  console.log(`e2e-desktop: read and learn: ${await learnPhase()}`);
}

/**
 * Step 10br in the real window, on its own empty data folder and with the real Stockfish: a right click that
 * opens no menu, a star that is kept, every opening of the book, the page of one that is new, and a whole
 * lesson on it: a wrong move with its reason, a hint, the run from memory, and the day it comes back.
 */
async function learnPhase(): Promise<string> {
  const pgn = ['1. e4 e5 2. Nf3 Nc6 3. d4 exd4 4. Nxd4 Nf6 5. Nc3 Bb4', '1. d4 d5 2. c4 e6 3. Nc3 Nf6 4. Bg5 Be7 5. e3 O-O']
    .map((moves, i) => `[Event "Learn ${String(i)}"]\n[Site "?"]\n[Date "2026.01.0${String(i + 1)}"]\n[White "White"]\n[Black "Black"]\n[Result "*"]\n\n${moves} *\n`)
    .join('\n');
  const dir = mkdtempSync(join(tmpdir(), 'coach-learn-'));
  const before = { dir: process.env.COACH_DATA_DIR, engine: process.env.COACH_STOCKFISH };
  process.env.COACH_DATA_DIR = dir;
  process.env.COACH_STOCKFISH = STOCKFISH;
  mkdirSync(SHOTS, { recursive: true });
  const driver = spawn('tauri-driver', ['--port', String(DRIVER_PORT), '--native-port', String(DRIVER_PORT + 1)], { stdio: 'inherit' });
  let browser: Browser | undefined;
  try {
    await waitForDriver();
    browser = await openApp();
    const app = browser;
    const info = await invokeCommand<{ data_dir: string }>(app, 'get_app_info');
    if (info.data_dir !== dir) {
      fail(`the app opened ${info.data_dir}, not the temporary folder`);
    }
    await invokeCommand(app, 'import_pgn_file', { text: pgn });
    const games = async () => (await invokeCommand<{ cards: unknown[] }>(app, 'list_study_cards', { page: { offset: 0, limit: 5 } })).cards.length;
    await app.waitUntil(async () => (await games()) === 2, { timeout: 20_000, timeoutMsg: 'the two games were not imported' });

    // a star on a game: the button says it, the database keeps it, and Starred shows only that game
    await go(app, '#/games');
    await (await app.$('button=Study games')).click();
    const first = await app.$('ul[aria-label="Study games"] > li:first-child .gfoot button.st');
    await first.waitForDisplayed({ timeout: 20_000 });
    const asks = await app.execute(() => {
      const opens = (e: Element | null) => e?.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true })) ?? null;
      return { card: opens(document.querySelector('a.gopen')), typing: opens(document.querySelector('.gbar input')) };
    });
    if (asks.card !== false || asks.typing !== true) {
      fail(`a right click: ${JSON.stringify(asks)}; a card must open no menu, the search box its own`);
    }
    await first.click();
    await (await app.$('.gfoot button.st.on')).waitForDisplayed({ timeout: 10_000 });
    await app.waitUntil(async () => dbNumber(dir, 'SELECT count(*) AS n FROM starred_games') === 1, { timeout: 5_000, timeoutMsg: 'the star is not in the database' });
    await (await app.$('.gbar button.sf')).click();
    await app.waitUntil(async () => (await app.$$('a.gopen').length) === 1, { timeout: 10_000, timeoutMsg: 'Starred does not show the one game with a star' });
    await shotAtWidths(app, '10br-starred');

    // every opening, then the page of one that is new
    await go(app, '#/openings');
    // the list opens on the user's own openings since Step 10bs
    await (await app.$('button=All 149')).waitForDisplayed({ timeout: 20_000 });
    await (await app.$('button=All 149')).click();
    await (await app.$('section[aria-label="They choose these"]')).waitForDisplayed({ timeout: 20_000 });
    const rows = await app.$$('a.obr').length;
    const from = await text(app, '//span[starts-with(.,"The most common first")]');
    if (rows !== 149 || !/^The most common first, from 227,737 games by players under 1000 on Lichess\.$/.test(from)) {
      fail(`the openings list has ${String(rows)} rows and says ${JSON.stringify(from)}`);
    }
    await shotAtWidths(app, '10br-openings');
    await (await app.$('a.obr*=Scotch Game')).click();
    await (await app.$('section[aria-label="What players answer"]')).waitForDisplayed({ timeout: 20_000 });
    await expectPieces(app, 'a new opening', '10br-opening');
    await shotAtWidths(app, '10br-opening');
    const answers = (await text(app, 'section[aria-label="What players answer"]')).replace(/\s+/g, ' ');

    // the lesson: watched, then played with the real engine behind a wrong move
    const card = async () => (await text(app, '[role="region"][aria-label="This lesson"]')).replace(/\s+/g, ' ');
    const says = async (what: string | RegExp, timeout = 15_000) => {
      let last = '';
      const heard = async () => {
        last = await card().catch((e: unknown) => String(e));
        return typeof what === 'string' ? last.includes(what) : what.test(last);
      };
      await app
        .waitUntil(heard, { timeout, interval: 100 })
        .catch(async () => {
          await app.saveScreenshot(join(SHOTS, '10br-lesson-stuck.png'));
          fail(`the lesson never said ${String(what)}; it says ${JSON.stringify(last)}`);
        });
      return last;
    };
    const play = async (uci: string) => {
      await clickSquare(app, uci.slice(0, 2));
      await clickSquare(app, uci.slice(2, 4));
    };
    type Move = { san: string; uci: string; ask: string | null };
    type LessonData = { id: string; line: Move[]; rounds: Move[][]; done: number };
    const lesson = await invokeCommand<LessonData>(app, 'lesson', { id: 'white:Scotch Game' });
    await (await app.$('a=Learn it')).click();
    await says('Watch the opening once, move by move.');
    await expectPieces(app, 'the lesson', '10br-lesson');
    await (await app.$('button=Next move')).click();
    await says('You play 1. e4.');
    await (await app.$('button=Skip to playing')).click();
    await says('Your move. Open the way for the bishop and the queen and take space in the centre.');
    await play('e2e4');
    await says('They played: 1... e5.');
    await play('g1f3');
    await says('They played: 2... Nc6.');
    await play('d2d4');
    await says('They took: 3... exd4.');
    // the queen takes back and is lost: the engine gives the reason in words
    await play('d1d4');
    const wrong = await says(/4\. Qxd4.*Try again\./, 60_000);
    const why = /Not 4\. Qxd4\. (.+) Try again\./.exec(wrong)?.[1];
    if (!why || !/Nxd4/.test(why)) {
      fail(`a queen given away has no reason: ${JSON.stringify(wrong)}`);
    }
    await shotAtWidths(app, '10br-lesson-wrong');
    await (await app.$('button=Give me a hint')).click();
    await says('Your knight on f3 moves.');
    await play('f3d4');

    // from memory: every walk with no help, one wrong move counted, saved once
    await (await app.$('button=3 From memory')).click();
    await says('Wrong moves so far: 0.');
    await play('g2g4');
    await says(/Not 1\. g4\..*Try again\./, 60_000);
    const walks = [[...lesson.line, ...(lesson.rounds[0] ?? [])], ...lesson.rounds.slice(1)];
    for (const [i, walk] of walks.entries()) {
      for (const move of walk.filter((m) => m.ask !== null)) {
        await says('Your move.');
        await play(move.uci);
      }
      if (i < walks.length - 1) {
        await (await app.$('button=The next answer')).waitForDisplayed({ timeout: 10_000 });
        await (await app.$('button=The next answer')).click();
      }
    }
    const end = await says(/The opening comes back on \d+ \w{3} \d{4}\./);
    await shotAtWidths(app, '10br-lesson-end');
    const kept = await invokeCommand<{ id: string; due: boolean; due_on: string }[]>(app, 'lessons');
    if (kept.length !== 1 || kept[0]?.id !== 'white:Scotch Game' || kept[0].due) {
      fail(`after the run the app keeps ${JSON.stringify(kept)}`);
    }
    await (await app.$('a=Back to the opening')).click();
    await (await app.$('a=Learn it again')).waitForDisplayed({ timeout: 10_000 });
    return `a right click opens nothing on a card; one star kept; ${String(rows)} openings; "${answers}"; 4. Qxd4: "${why}"; ${String(walks.length)} walks from memory: "${end.slice(end.indexOf('Done'))}"`;
  } catch (thrown) {
    // what the window showed when it went wrong
    await browser?.saveScreenshot(join(SHOTS, '10br-failed.png')).catch(() => undefined);
    throw thrown;
  } finally {
    await browser?.deleteSession().catch(() => undefined);
    driver.kill();
    if (before.dir === undefined) {
      delete process.env.COACH_DATA_DIR;
    } else {
      process.env.COACH_DATA_DIR = before.dir;
    }
    if (before.engine === undefined) {
      delete process.env.COACH_STOCKFISH;
    } else {
      process.env.COACH_STOCKFISH = before.engine;
    }
    rmSync(dir, { recursive: true, force: true });
  }
}

/** `E2E_TAKE=1`: only Step 10bq's case. */
async function takeRun(): Promise<void> {
  console.log(`e2e-desktop: can you take it: ${await takePhase()}`);
}

/**
 * Step 10bq in the real window, with the real Stockfish: 3. Nxe5 leaves a knight that looks free. The
 * card must ask the question and answer it with the engine's own line, the strips must follow the
 * board, and a sentence must put its position there. Uses its own empty data folder.
 */
async function takePhase(): Promise<string> {
  const game = (n: number, moves: string) => `[Event "Take ${String(n)}"]\n[Site "?"]\n[Date "2026.01.0${String(n)}"]\n[White "White"]\n[Black "Black"]\n[Result "*"]\n\n${moves} *\n`;
  const pgn = [game(1, '1. e4 e5 2. Nf3 f6 3. Nxe5 fxe5 4. Qh5+ g6 5. Qxe5+ Qe7 6. Qxh8'), game(2, '1. e4 e5 2. Nf3 f6 3. b3 d5 4. Nc3 d4 5. Nb5 c6'), game(3, '1. e4 Nf6 2. d3 e5 3. Bg5 h6 4. Bxf6 Qxf6 5. f3 d5 6. exd5 Bc5 7. g4 Bxg4 8. fxg4 Qf2#')].join('\n');
  const dir = mkdtempSync(join(tmpdir(), 'coach-take-'));
  const before = { dir: process.env.COACH_DATA_DIR, engine: process.env.COACH_STOCKFISH };
  process.env.COACH_DATA_DIR = dir;
  process.env.COACH_STOCKFISH = STOCKFISH;
  mkdirSync(SHOTS, { recursive: true });
  const driver = spawn('tauri-driver', ['--port', String(DRIVER_PORT), '--native-port', String(DRIVER_PORT + 1)], { stdio: 'inherit' });
  let browser: Browser | undefined;
  try {
    await waitForDriver();
    browser = await openApp();
    const app = browser;
    const info = await invokeCommand<{ data_dir: string }>(app, 'get_app_info');
    if (info.data_dir !== dir) {
      fail(`the app opened ${info.data_dir}, not the temporary folder`);
    }
    await invokeCommand(app, 'import_pgn_file', { text: pgn });
    type Cards = { cards: { id: number; state: string; plies: number }[] };
    const cards = async () => (await invokeCommand<Cards>(app, 'list_study_cards', { page: { offset: 0, limit: 5 } })).cards;
    await app.waitUntil(async () => (await cards()).filter((c) => c.state === 'analysed').length === 3, { timeout: 300_000, interval: 1000, timeoutMsg: 'the three games were not analysed in time' });
    const ids = (await cards()).map((c) => c.id);
    type Reason = { main: string | null; film: { better: boolean; steps: unknown[] } | null };
    type Reviewed = { game: { id: number }; moves: { ply: number; san: string; fen_after: string; asks: boolean; explanation: Reason | null; taken: { line_uci: string[] } | null }[] };
    const reviews = await Promise.all(ids.map((gameId) => invokeCommand<Reviewed>(app, 'review_game', { gameId })));
    const knight = reviews.find((r) => r.moves.some((m) => m.san === 'Nxe5')) ?? fail('the game with the free knight is missing');
    const quiet = reviews.find((r) => r.moves.some((m) => m.san === 'b3')) ?? fail('the game with 3. b3 is missing');
    const bait = reviews.find((r) => r.moves.some((m) => m.san === 'Bxg4')) ?? fail('the game with 7... Bxg4 is missing');
    const taken = async (side: 'w' | 'b') => String(await app.execute((s: string) => document.querySelector(`[data-testid="taken-${s}"]`)?.getAttribute('aria-label') ?? '', side));

    // the question after 3. Nxe5, answered by the engine
    const at = knight.moves.findIndex((m) => m.san === 'Nxe5');
    await go(app, `#/games/${String(knight.game.id)}?move=${String(at + 1)}`);
    const block = await app.$('[data-testid="trap"]');
    await block.waitForDisplayed({ timeout: 60_000 }).catch(async () => {
      await app.saveScreenshot(join(SHOTS, 'take-missing.png'));
      const answer = await invokeCommand(app, 'can_take', { gameId: knight.game.id, ply: at });
      fail(`the card never said why the knight cannot be taken; the move: ${JSON.stringify(knight.moves[at])}; the answer: ${JSON.stringify(answer)}`);
    });
    const said = (await block.getText()).replace(/\s+/g, ' ');
    if (!said.startsWith('Can Black take the knight? No: fxe5 wins it, but ')) {
      fail(`the card says ${JSON.stringify(said)}`);
    }
    await expectPieces(app, 'the free knight', 'take-question');
    const steps = await app.$$('[data-testid="trap"] .steps button');
    await steps[(await steps.length) - 1]?.click();
    await app.waitUntil(async () => (await taken('b')).startsWith('Taken: a knight'), { timeout: 5_000, timeoutMsg: 'the strip of Black has no knight at the end of the line' });
    const end = [await taken('w'), await taken('b')];
    await expectPieces(app, 'the end of its line', 'take-line-end');

    // the reasons of these cards that are about several moves: pointing at one plays them on the board, one by one
    const played: string[] = [];
    const reasonPlays = async (name: string, reason: Reason | null | undefined) => {
      const moves = reason?.film?.steps.length ?? 0;
      if (moves === 0) {
        return;
      }
      const sentence = await app.$('.card-main .shows');
      await sentence.waitForDisplayed({ timeout: 20_000 });
      await sentence.moveTo();
      const seen = new Set<string>();
      await app.waitUntil(async () => {
        const label = String(await app.execute(() => document.querySelector('.bbd svg[role="img"]')?.getAttribute('aria-label') ?? ''));
        if (/ of the (better )?line$/.test(label)) {
          seen.add(label);
        }
        return seen.size >= Math.min(moves, 3);
      }, { timeout: 10_000, interval: 150, timeoutMsg: `${name}: pointing at ${JSON.stringify(reason?.main)} did not play its ${String(moves)} moves` });
      played.push(`${name} ${String(seen.size)} of ${String(moves)}`);
    };

    // the capture that was played: its moves stand on the card once, under the reason when that is about them, else in
    // the capture's own block (a book move: its card only says what it takes)
    // a review reads its move from the address when it opens
    await go(app, '#/games?view=study');
    await (await app.$('h1=Study games')).waitForDisplayed({ timeout: 20_000 });
    await go(app, `#/games/${String(knight.game.id)}?move=${String(at + 2)}`);
    const main = await app.$('.card-main .shows');
    await main.waitForDisplayed({ timeout: 20_000 }).catch(async () => {
      await app.saveScreenshot(join(SHOTS, 'take-missing.png'));
      fail(`the capture gives no reason: ${JSON.stringify(knight.moves[at + 1])}`);
    });
    const why = await main.getText();
    const capture = knight.moves[at + 1];
    const under = await app.$$('[role="group"][aria-label="What follows"] button').map((b) => b.getText());
    const own = await app.$$('[data-testid="trap"] .steps button').map((b) => b.getText());
    const about = capture?.explanation?.film?.better === false;
    if ((about ? under : own).length < 3 || (about ? own : under).length > 0) {
      await app.saveScreenshot(join(SHOTS, 'take-missing.png'));
      fail(`the moves after the capture stand ${JSON.stringify({ under, own })}, its reason is ${about ? '' : 'not '}about them: ${JSON.stringify(capture)}`);
    }
    await reasonPlays('fxe5', capture?.explanation);
    await expectPieces(app, 'the sentence of the capture', 'take-sentence');

    // 3. b3: the question belongs to the better move, 3. Nxe5
    await go(app, `#/games/${String(quiet.game.id)}?move=5`);
    await app.waitUntil(async () => /Can Black take the knight\?/.test(await (await app.$('[data-testid="trap"]')).getText()), { timeout: 60_000, timeoutMsg: '3. b3: the card never asked about the knight of the better move' });
    const card = (await (await app.$('.deck .say')).getText()).replace(/\s+/g, ' ');
    if (/No single reason/.test(card)) {
      fail(`3. b3: the card gives no reason: ${JSON.stringify(card)}`);
    }
    await reasonPlays('b3', quiet.moves[4]?.explanation);
    await expectPieces(app, '3. b3', 'take-better-move');

    // 7... Bxg4 is a weak move and a bait at once: the question is about the bishop on the board (B-338)
    await go(app, `#/games/${String(bait.game.id)}?move=14`);
    const mated = 'Can White take the bishop? No: fxg4 wins it, but then Qf2# gives checkmate.';
    await app
      .waitUntil(async () => (await (await app.$('[data-testid="trap"]')).getText()).replace(/\s+/g, ' ').startsWith(mated), { timeout: 60_000 })
      .catch(async () => {
        await app.saveScreenshot(join(SHOTS, 'take-missing.png'));
        fail(`7... Bxg4: the card never said ${JSON.stringify(mated)}: ${JSON.stringify(bait.moves[13])}`);
      });
    await reasonPlays('Bxg4', bait.moves[13]?.explanation);
    await expectPieces(app, '7... Bxg4', 'take-weak-bait');
    if (played.length === 0) {
      fail('none of the three cards has a reason with moves to play');
    }

    // the same position in a live game: White takes the second pawn, and the strip has it
    const live = 'rnbqkbnr/pppp3p/6p1/4p2Q/4P3/8/PPPP1PPP/RNB1KB1R w KQkq - 0 5';
    await invokeCommand(app, 'play_new', { start: { fen: live, color: 'white', level: 9, assist: 'full', custom: [], clock: 'unlimited' } });
    await go(app, '#/games?view=study');
    await (await app.$('h1=Study games')).waitForDisplayed({ timeout: 20_000 });
    await go(app, '#/play');
    await waitForYourMove(app, 'the live game did not start');
    const start = [await taken('w'), await taken('b')];
    if (!start[0]?.startsWith('Taken: a pawn') || !start[1]?.startsWith('Taken: a knight')) {
      fail(`the live game starts with ${JSON.stringify(start)}`);
    }
    await clickSquare(app, 'h5');
    await clickSquare(app, 'e5');
    await app.waitUntil(async () => (await taken('w')).startsWith('Taken: 2 pawns'), { timeout: 10_000, timeoutMsg: 'the strip of the live game did not get the pawn' });
    await waitForYourMove(app, 'the bot did not answer');
    await expectPieces(app, 'the live game', 'take-live');
    const now = [await taken('w'), await taken('b')];
    await invokeCommand(app, 'play_resign');
    await invokeCommand(app, 'play_discard');
    return `live: ${JSON.stringify(now)}; ${said.slice(0, 95)}…; at its end ${JSON.stringify(end)}; the capture says "${why}" and then ${(about ? under : own).join(' ')}; reasons played on the board: ${played.join(', ')}; 3. b3: ${card.slice(0, 330)}; 7... Bxg4: ${mated}`;
  } finally {
    await browser?.deleteSession().catch(() => undefined);
    driver.kill();
    if (before.dir === undefined) {
      delete process.env.COACH_DATA_DIR;
    } else {
      process.env.COACH_DATA_DIR = before.dir;
    }
    if (before.engine === undefined) {
      delete process.env.COACH_STOCKFISH;
    } else {
      process.env.COACH_STOCKFISH = before.engine;
    }
    rmSync(dir, { recursive: true, force: true });
  }
}

/**
 * `E2E_HABITS=1`: only Step 10ay's case in the real window (the Bot group and one Easy game with
 * Natural). A fresh data folder with no games: the shipped profile plays.
 */
async function habitsRun(): Promise<void> {
  const dataDir = mkdtempSync(join(tmpdir(), 'coach-e2e-'));
  process.env.COACH_DATA_DIR = dataDir;
  process.env.COACH_CONTACT_EMAIL = 'e2e@example.com';
  process.env.COACH_STOCKFISH = STOCKFISH;
  const driver = spawn('tauri-driver', ['--port', String(DRIVER_PORT), '--native-port', String(DRIVER_PORT + 1)], { stdio: 'inherit' });
  await waitForDriver();
  const browser = await openApp();
  mkdirSync(SHOTS, { recursive: true });
  try {
    console.log(`e2e-desktop: human levels: ${await humanPhase(browser)}`);
  } finally {
    await browser.deleteSession().catch(() => undefined);
    driver.kill();
    rmSync(dataDir, { recursive: true, force: true });
  }
}

/** The case itself: needs analysed games with an endgame. */
async function playHerePhase(browser: Browser, downloads: string): Promise<string> {
  const list = await invokeCommand<{ drills: DrillRow[]; waiting: number }>(browser, 'drills_list');
  const drill = list.drills[0];
  if (!drill) {
    fail(`no endgame drill in the analysed test games (${list.waiting} wait for analysis)`);
  }
  await go(browser, '#/games');
  await (await browser.$('h1=Your games')).waitForDisplayed({ timeout: 20_000 });
  await go(browser, '#/play');
  const button = await browser.$('[aria-label="Endgame drills"] button[aria-label^="Play it: the drill"]');
  await button.waitForExist({ timeout: 20_000 });
  await button.scrollIntoView();
  await button.click();
  await (await browser.$('h1=Endgame drill')).waitForDisplayed({ timeout: 20_000 });
  await (await browser.$('section[aria-label="Your task"]')).waitForDisplayed({ timeout: 10_000 });
  await expectPieces(browser, 'endgame drill', '10aw-drill');
  await shotAtWidths(browser, '10aw-drill-card', 'section[aria-label="Your task"]');
  // leave the drill open and go to an old game
  await go(browser, '#/games');
  await (await browser.$('h1=Your games')).waitForDisplayed({ timeout: 20_000 });
  await (await browser.$$('ul[aria-label="Your games"] a.gopen'))[0]?.click();
  await (await browser.$('[role="group"][aria-label="Moves"]')).waitForDisplayed({ timeout: 20_000 });
  const source = (await browser.execute(() => window.location.hash)).split('?')[0] ?? '';
  for (let i = 0; i < 4; i += 1) {
    await (await browser.$('button=Next')).click();
  }
  await (await browser.$('button=Play from here (P)')).click();
  const panel = await browser.$('[aria-label="New game"]');
  await panel.waitForDisplayed({ timeout: 20_000 }).catch(() => fail('Play from here did not show the New game panel: the drill came back (B-219)'));
  const preview = await browser.$('[data-testid="from-position"]');
  await preview.waitForDisplayed({ timeout: 10_000 });
  const fen = await preview.getAttribute('data-fen');
  if (!fen) {
    fail(`the panel does not offer the position he came from (${String(fen)})`);
  }
  await browser.pause(600);
  await shotAtWidths(browser, 'play-here-panel', '[data-testid="from-position"]');
  await (await (await browser.$('[aria-label="Opponents"]')).$('button=Stockfish')).click(); // Stockfish at the slider's start
  await (await browser.$('button=Start game')).click();
  await (await browser.$('[role="group"][aria-label="Moves"]')).waitForExist({ timeout: 30_000 });
  const state = await invokeCommand<{ start_fen: string; drill: unknown }>(browser, 'play_state');
  if (state.start_fen !== fen || state.drill !== null) {
    fail(`the game started from ${state.start_fen}, the clicked position is ${fen}`);
  }
  await expectPieces(browser, 'play from here', 'play-here-game');
  await invokeCommand(browser, 'play_resign');
  const child = await invokeCommand<number>(browser, 'play_save');
  const files = await playedAndSaved(browser, source, child, downloads);
  await trainingShots(browser);
  return `with a drill left open, Play from here offered the clicked position (${fen}) and the game started there; saved and listed under its game; ${files}`;
}

/** Step 10aw: the saved game is listed under its source, and both download as PGN files. */
async function playedAndSaved(browser: Browser, source: string, child: number, downloads: string): Promise<string> {
  const download = async (): Promise<string> => {
    await (await browser.$('button=Game menu')).click();
    await (await browser.$('button=Download PGN')).click();
    const note = await browser.$('p.game-menu-note[role="status"]');
    await note.waitForDisplayed({ timeout: 10_000 });
    const path = (await note.getText()).replace(/^Saved to /, '');
    if (!path.startsWith(downloads)) {
      fail(`the PGN went to ${path}, not to this run's download folder`);
    }
    return path;
  };
  await go(browser, source);
  const tab = await browser.$('button*=Played from this game (1)');
  await tab.waitForDisplayed({ timeout: 20_000 });
  await (await browser.$('[data-testid="played-mark"]')).waitForExist({ timeout: 10_000 });
  await tab.click();
  await shotAtWidths(browser, '10aw-played-list', 'ul[aria-label="Played from this game"]');
  const original = await download();
  await shotAtWidths(browser, '10aw-download');
  await (await browser.$('ul[aria-label="Played from this game"] a')).click();
  const line = await browser.$('[data-testid="played-from"]');
  await line.waitForDisplayed({ timeout: 20_000 });
  const said = await line.getText();
  if (!said.startsWith('Played from move ')) {
    fail(`game ${String(child)} says "${said}"`);
  }
  await shotAtWidths(browser, '10aw-played-from', '[data-testid="played-from"]');
  const fromPosition = await download();
  const pgn = readFileSync(fromPosition, 'utf8');
  if (!pgn.includes('[SetUp "1"]') || !pgn.includes('[FEN "')) {
    fail(`the file of a game from a position has no SetUp and FEN tags: ${fromPosition}`);
  }
  if (!readFileSync(original, 'utf8').includes('[White "')) {
    fail(`not a PGN: ${original}`);
  }
  await go(browser, '#/games');
  await (await browser.$('button=Engine games')).click();
  await (await browser.$('p.card-from')).waitForDisplayed({ timeout: 20_000 });
  await shotAtWidths(browser, '10aw-engine-games', 'p.card-from');
  return `two PGN files written (${original.slice(downloads.length + 1)}, ${fromPosition.slice(downloads.length + 1)}), "${said}"`;
}

/** Step 10aw: the training screens in the real window, the whole board showing at 1280 x 800. */
async function trainingShots(browser: Browser): Promise<void> {
  const look = async (name: string, hash: string): Promise<void> => {
    await go(browser, hash);
    await (await browser.$('.play.training [data-testid="board-wrap"]')).waitForDisplayed({ timeout: 20_000 });
    await expectPieces(browser, name, `10aw-${name}-board`);
    const fit = await browser.execute(() => {
      const box = document.querySelector('.play.training [data-testid="board-wrap"]')?.getBoundingClientRect();
      return { bottom: Math.round(box?.bottom ?? 0), width: Math.round(box?.width ?? 0), height: window.innerHeight };
    });
    if (fit.bottom > fit.height) {
      fail(`${name}: the board ends at ${String(fit.bottom)}px in a ${String(fit.height)}px window`);
    }
    console.log(`e2e-desktop: ${name}: board ${String(fit.width)}px wide, ends at ${String(fit.bottom)} of ${String(fit.height)}px`);
    const goal = await browser.$('button=Show the goal');
    if (await goal.isExisting()) {
      await goal.click();
      await (await browser.$('[data-testid="goal"]')).waitForDisplayed({ timeout: 10_000 });
      console.log(`e2e-desktop: ${name}: ${await text(browser, '[data-testid="goal"]')}`);
    }
    await shotAtWidths(browser, `10aw-${name}`);
  };
  const own = await invokeCommand<{ puzzles: { id: number }[] }>(browser, 'list_puzzles');
  await look('puzzle', `#/puzzles/${String(own.puzzles[0]?.id ?? fail('no puzzle from the test games'))}`);
  await look('practice', '#/practice/fork');
  const lines = await invokeCommand<{ due: { id: string }[]; later: { id: string }[] }>(browser, 'drill_lines');
  const line = [...lines.due, ...lines.later][0];
  if (line) {
    await look('opening-drill', `#/drill/${encodeURIComponent(line.id)}`);
  } else {
    console.log('e2e-desktop: opening drill: the test games give no drill line; not seen in the real window');
  }
}

const drillCopy = process.env.E2E_DRILL_COPY;
const treeCopy = process.env.E2E_TREE_COPY;
const linesCopy = process.env.E2E_LINES_COPY;
const puzzleCopy = process.env.E2E_PUZZLE_COPY;
const todayCopy = process.env.E2E_TODAY_COPY;
const realCopy = process.env.E2E_REAL_COPY;
const lookCopy = process.env.E2E_LOOK_COPY;
const only = process.env.E2E_LINKS ? linksRun : process.env.E2E_HABITS ? habitsRun : process.env.E2E_PLAY_HERE ? playHereRun : process.env.E2E_REPETITION ? repetitionRun : process.env.E2E_TAKE ? takeRun : process.env.E2E_LEARN ? learnRun : run;
(lookCopy ? lookCopyRun(lookCopy) : realCopy ? realScreensRun(realCopy) : todayCopy ? todayCopyRun(todayCopy) : linesCopy ? linesCopyRun(linesCopy) : treeCopy ? treeCopyRun(treeCopy) : puzzleCopy ? puzzleCopyRun(puzzleCopy) : drillCopy ? drillCopyRun(drillCopy) : only()).catch((error: unknown) => {
  console.error(error instanceof Error ? error.message : String(error));
  process.exit(1);
});
