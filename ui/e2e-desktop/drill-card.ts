// The card of an endgame drill in the real window, on a copy of real data (Step 10bs): what it says
// of real endgames, a move that lets the win go and the button that takes it back, a win by checkmate
// with the banner, and F11. F11 needs a window manager on the (virtual) screen.
// Pictures go to target/drill-card/. Not part of `make e2e-desktop`; run it by hand:
//
//   cargo build -p coach-desktop --features custom-protocol
//   COACH_DATA_DIR=$PWD/target/<a copy> node ui/e2e-desktop/drill-card.ts

import { type ChildProcess, spawn } from 'node:child_process';
import { existsSync, mkdirSync, realpathSync } from 'node:fs';
import { dirname, join, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import { type Browser, remote } from 'webdriverio';

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
// E2E_APP names another build of the app, as in run.ts
const APP = process.env.E2E_APP ?? join(ROOT, 'target', 'debug', 'coach-desktop');
const SHOTS = join(ROOT, 'target', 'drill-card');
const DRIVER_PORT = 4456;

interface Drill {
  standing: { chance: number | null } | null;
  slip: { said: { text: string }; again: boolean } | null;
}
interface Game {
  ended: { by: string; you: string } | null;
  moves: { uci: string }[];
  legal: { uci: string }[];
  drill: Drill | null;
}
interface Row {
  game_id: number;
  ply: number;
  text: string;
  spoiled: boolean;
}

function fail(message: string): never {
  throw new Error(`drill-card: ${message}`);
}

/** The data folder to use: given, there, and under target/. */
function copyFolder(): string {
  const given = process.env.COACH_DATA_DIR;
  if (given === undefined || given === '') {
    fail('set COACH_DATA_DIR to a copy of the data under target/');
  }
  const real = realpathSync(given);
  if (!real.startsWith(realpathSync(join(ROOT, 'target')) + sep) || !existsSync(join(real, 'coach.db'))) {
    fail(`${real} is not a copy of the data under target/`);
  }
  return real;
}

/** A command's answer, or its error under `failed`. */
async function ask<T>(browser: Browser, command: string, args: Record<string, unknown> = {}): Promise<{ answer: T } | { failed: string }> {
  const got: unknown = await browser.execute(
    (name: string, payload: Record<string, unknown>) => {
      const tauri = (window as unknown as { __TAURI_INTERNALS__: { invoke: (c: string, a: Record<string, unknown>) => Promise<unknown> } }).__TAURI_INTERNALS__;
      return tauri.invoke(name, payload).then(
        (answer) => ({ answer }),
        (e: unknown) => ({ failed: JSON.stringify(e) }),
      );
    },
    command,
    args,
  );
  return got as { answer: T } | { failed: string };
}

async function invoke<T>(browser: Browser, command: string, args: Record<string, unknown> = {}): Promise<T> {
  const got = await ask<T>(browser, command, args);
  if ('failed' in got) {
    fail(`${command} failed: ${got.failed}`);
  }
  return got.answer;
}

async function go(browser: Browser, hash: string): Promise<void> {
  await browser.execute((to: string) => {
    window.location.hash = to;
  }, hash);
  await browser.pause(700);
}

/** Ends whatever is being played; nothing to end is fine. */
async function drop(browser: Browser): Promise<void> {
  await ask(browser, 'play_resign');
  await ask(browser, 'play_discard');
}

/** Opens Play again, so that the page reads the game the commands made, and waits for `ready`. */
async function show(browser: Browser, ready: string): Promise<void> {
  await go(browser, '#/games');
  await (await browser.$('h1=Your games')).waitForDisplayed({ timeout: 20_000 });
  await go(browser, '#/play');
  await (await browser.$(ready)).waitForDisplayed({ timeout: 30_000 });
  await browser.pause(2500);
}

const cardWords = (browser: Browser) =>
  browser.execute(() =>
    [...document.querySelectorAll('.say .in h2, .say .in p, .say .in li, .say .in dd, .say .in button')]
      .map((e) => (e.textContent ?? '').trim())
      .filter((t) => t !== '')
      .join(' | '),
  );

/** F11 fills the screen with the page; the second press gives the old size back. */
async function fullScreen(browser: Browser, picture: string): Promise<void> {
  const size = () => browser.execute(() => [window.innerWidth, window.innerHeight, window.screen.width, window.screen.height] as const);
  const before = await size();
  await browser.keys('F11');
  await browser.pause(1500);
  const full = await size();
  await browser.saveScreenshot(join(SHOTS, `${picture}.png`));
  await browser.keys('F11');
  await browser.pause(1500);
  const after = await size();
  console.log(`F11: ${before.slice(0, 2).join('x')} -> ${full.slice(0, 2).join('x')} -> ${after.slice(0, 2).join('x')} on a screen of ${full.slice(2).join('x')}`);
  if (full[0] !== full[2] || full[1] !== full[3]) {
    fail('F11 did not fill the screen');
  }
  if (after[0] !== before[0] || after[1] !== before[1]) {
    fail('the second F11 did not give the old size back');
  }
}

/** Finds a move that lets the result go, shows it, and presses "Try that move again". */
async function slipAndBack(browser: Browser, begun: Game): Promise<boolean> {
  for (const m of begun.legal.slice(0, 25)) {
    const game = await invoke<Game>(browser, 'play_move', { uci: m.uci });
    if (game.ended !== null) {
      return false;
    }
    if (!game.drill?.slip?.again) {
      await invoke(browser, 'play_undo');
      continue;
    }
    await show(browser, '.slip');
    await browser.saveScreenshot(join(SHOTS, 'slip.png'));
    console.log(`slip: ${await cardWords(browser)}`);
    await (await browser.$('button=Try that move again')).click();
    await browser.waitUntil(async () => !(await (await browser.$('.slip')).isExisting()), { timeout: 20_000, timeoutMsg: 'the slip stayed on the card' });
    await browser.pause(2000);
    await browser.saveScreenshot(join(SHOTS, 'back.png'));
    const back = await invoke<Game>(browser, 'play_state');
    if (back.moves.length !== game.moves.length - 2) {
      fail(`the button took back ${String(game.moves.length - back.moves.length)} half-moves`);
    }
    console.log(`back: ${await cardWords(browser)}`);
    return true;
  }
  return false;
}

/** Plays the drill out with the engine's own moves. */
async function playOut(browser: Browser, begun: Game): Promise<Game> {
  let game = begun;
  for (let turn = 0; turn < 50 && game.ended === null; turn += 1) {
    await invoke(browser, 'play_hint');
    const hint = await invoke<{ from: string; to: string | null }>(browser, 'play_hint');
    const wanted = `${hint.from}${hint.to ?? ''}`;
    const move = game.legal.find((l) => l.uci === `${wanted}q`) ?? game.legal.find((l) => l.uci.startsWith(wanted));
    if (move === undefined) {
      fail(`the hint ${wanted} is not a legal move`);
    }
    game = await invoke<Game>(browser, 'play_move', { uci: move.uci });
  }
  return game;
}

/** The author's screen of 2026-12-26 in an ordinary game with no help: in check, and a piece that cannot stop it. */
async function inCheck(browser: Browser): Promise<void> {
  const fen = '2n5/6kp/2N2p2/2B3p1/2K1P3/5P2/PP4PP/2r3NR w - - 2 30';
  const game = await invoke<{ check: { square: string; text: string } | null }>(browser, 'play_new', { start: { fen, color: 'white', level: 9, assist: 'none', from_game: null, from_ply: null, custom: [], clock: 'unlimited', book_line: null, pace: null } });
  if (game.check?.square !== 'c4') {
    fail(`the app does not see the check: ${JSON.stringify(game.check)}`);
  }
  await show(browser, '.bbd');
  await browser.pause(1500);
  const words = async () => ((await (await browser.$('[data-testid="tell"]')).isExisting()) ? (await browser.$('[data-testid="tell"]')).getText() : '');
  const press = async (square: string) => {
    await (await browser.$(`.bbd rect[data-square="${square}"]`)).click();
    await browser.pause(500);
  };
  if (!(await (await browser.$('.marker-check')).isExisting())) {
    fail('the king in check has no red square');
  }
  await press('c5');
  const why = await words();
  await browser.saveScreenshot(join(SHOTS, 'check.png'));
  console.log(`check: ${game.check.text} | the bishop: ${why}`);
  if (!why.startsWith('Your bishop on c5 cannot stop the check from the rook on c1.')) {
    fail('the bishop does not say why it cannot move');
  }
  await press('c4');
  if ((await words()) !== '') {
    fail('the words stay when a piece that can move is picked');
  }
  await browser.saveScreenshot(join(SHOTS, 'check-king.png'));
  await drop(browser);
}

/** From Full to None and through the other levels before the first move: the page goes on answering and comes to rest. */
async function helpSwitch(browser: Browser): Promise<void> {
  // the small window stays open while levels are tried
  await (await browser.$('//button[starts-with(normalize-space(.), "Assist: ")]')).click();
  await browser.pause(400);
  for (const level of ['None', 'Light', 'Coach', 'None', 'Full']) {
    await (await browser.$(`//div[@aria-label="Assist"]//button[normalize-space(.)="${level}"]`)).click();
    await browser.pause(1200);
    await browser.execute(() => {
      const w = window as unknown as { seen: { frames: number; changes: number; looks: string[]; what: string[] } };
      const seen = { frames: 0, changes: 0, looks: [] as string[], what: [] as string[] };
      w.seen = seen;
      const watch = new MutationObserver((l) => {
        seen.changes += l.length;
        for (const m of l) {
          const t = m.target as Element;
          const what = `${m.type} ${m.attributeName ?? ''} ${t.tagName}.${t.getAttribute('class') ?? ''}`;
          if (seen.what.length < 8 && !seen.what.includes(what)) seen.what.push(what);
        }
      });
      watch.observe(document.body, { subtree: true, childList: true, attributes: true });
      const from = performance.now();
      const look = () => {
        const now = [...document.querySelectorAll('.say .in, .deck, .bbd, .drill-goal, .stage')]
          .map((e) => {
            const r = e.getBoundingClientRect();
            return `${e.getAttribute('class') ?? ''}:${r.x.toFixed(0)},${r.y.toFixed(0)},${r.width.toFixed(1)}x${r.height.toFixed(1)}`;
          })
          .join(' ');
        if (!seen.looks.includes(now)) seen.looks.push(now);
        seen.frames += 1;
        if (performance.now() - from < 2000) requestAnimationFrame(look);
        else watch.disconnect();
      };
      requestAnimationFrame(look);
    });
    await browser.pause(2300);
    const said = await browser.execute(() => (window as unknown as { seen: { frames: number; changes: number; looks: string[]; what: string[] } }).seen);
    console.log(`help ${level}: ${JSON.stringify(said)}`);
    await browser.saveScreenshot(join(SHOTS, `help-${level}.png`));
  }
  // closed again, so nothing lies over the buttons under it
  await browser.keys('Escape');
  await browser.pause(300);
}

async function tour(browser: Browser, dataDir: string): Promise<void> {
  const info = await invoke<{ data_dir: string }>(browser, 'get_app_info');
  if (realpathSync(info.data_dir) !== dataDir) {
    fail(`the app opened ${info.data_dir}, not the copy`);
  }
  const title = await browser.getTitle();
  if (title !== 'Rookshetra') {
    fail(`the window is called ${title}`);
  }
  await browser.setWindowSize(1280, 760);
  await browser.pause(800);
  await fullScreen(browser, 'f11');
  await drop(browser);
  await inCheck(browser);

  // with its own button, as a player starts it: all the help, so the card says what to do
  await show(browser, '[aria-label="Endgame drills"]');
  await (await browser.$('//section[@aria-label="Endgame drills"]//button[.="Play it"]')).click();
  await (await browser.$('.drill-goal')).waitForDisplayed({ timeout: 60_000 });
  await browser.pause(3000);
  await browser.saveScreenshot(join(SHOTS, 'start.png'));
  console.log(`start: ${await cardWords(browser)}`);
  if (!(await (await browser.$('section[aria-label="What to do"]')).isExisting())) {
    fail('a drill started with its button does not say what to do');
  }
  await helpSwitch(browser);
  if (process.env.DRILL_CARD_ONLY === 'help') {
    return;
  }
  // the Explore window is a window of its own: F11 there fills the screen with that one
  const [main] = await browser.getWindowHandles();
  await (await (await browser.$('[role="group"][aria-label="Help"]')).$('button=Explore')).click();
  await browser.waitUntil(async () => (await browser.getWindowHandles()).length === 2, { timeout: 15_000, timeoutMsg: 'the Explore window did not open' });
  const second = (await browser.getWindowHandles()).find((h) => h !== main);
  if (main === undefined || second === undefined) {
    fail('the two windows cannot be told apart');
  }
  await browser.switchToWindow(second);
  await browser.pause(2500);
  console.log(`Explore: ${await browser.getTitle()}`);
  await fullScreen(browser, 'f11-explore');
  await browser.closeWindow();
  await browser.switchToWindow(main);
  await drop(browser);

  const { drills } = await invoke<{ drills: Row[] }>(browser, 'drills_list');
  const spoiled = drills.filter((d) => d.spoiled);
  const begin = (d: Row) => invoke<Game>(browser, 'drill_start', { start: { game_id: d.game_id, ply: d.ply, assist: 'full', custom: [], clock: 'unlimited' } });
  let slipped = false;
  for (const [i, d] of spoiled.slice(0, 4).entries()) {
    const game = await begin(d);
    await show(browser, '.drill-goal');
    await browser.saveScreenshot(join(SHOTS, `real-${String(i + 1)}.png`));
    console.log(`real ${String(i + 1)} (${d.text}): ${await cardWords(browser)}`);
    slipped = slipped || (await slipAndBack(browser, game));
    await drop(browser);
  }
  if (!slipped) {
    fail('no legal move let a won endgame go');
  }

  for (const d of spoiled) {
    const game = await begin(d);
    if ((game.drill?.standing?.chance ?? 0) < 90) {
      await drop(browser);
      continue;
    }
    const over = await playOut(browser, game);
    console.log(`played out (${d.text}): ${JSON.stringify(over.ended)} after ${String(over.moves.length)} half-moves`);
    if (over.ended?.by !== 'Checkmate' || over.ended.you !== 'won') {
      await drop(browser);
      continue;
    }
    await show(browser, '.say.won');
    await browser.saveScreenshot(join(SHOTS, 'won.png'));
    console.log(`won: ${await cardWords(browser)}`);
    if (!(await (await browser.$('.say.won [data-testid="banner"]')).isDisplayed())) {
      fail('a win by checkmate shows no banner');
    }
    await drop(browser);
    return;
  }
  fail('no endgame was won by checkmate');
}

const dataDir = copyFolder();
mkdirSync(SHOTS, { recursive: true });
const driver: ChildProcess = spawn('tauri-driver', ['--port', String(DRIVER_PORT), '--native-port', String(DRIVER_PORT + 1)], { stdio: 'inherit', env: { ...process.env, COACH_DATA_DIR: dataDir } });
await new Promise((resolve) => setTimeout(resolve, 1500));
let browser: Browser | undefined;
try {
  browser = await remote({ hostname: '127.0.0.1', port: DRIVER_PORT, logLevel: 'warn', capabilities: { 'tauri:options': { application: APP } } as WebdriverIO.Capabilities });
  await browser.pause(2500);
  await tour(browser, dataDir);
  console.log('drill-card: all of it was there');
} catch (thrown: unknown) {
  await browser?.saveScreenshot(join(SHOTS, 'failed.png')).catch(() => undefined);
  throw thrown;
} finally {
  await browser?.deleteSession().catch(() => undefined);
  driver.kill();
}
