// The bots by speed in the real window, on a copy of real data (Step 10bh): the Bot window before,
// while the Rapid bot is made and after, the sentence under the clock, and a game that names its bot.
// Pictures go to target/speed-bots/. Not part of `make e2e-desktop`; run it by hand:
//
//   cargo build -p coach-desktop --features custom-protocol
//   COACH_DATA_DIR=$PWD/target/<a copy> node ui/e2e-desktop/speed-bots.ts

import { type ChildProcess, spawn } from 'node:child_process';
import { existsSync, mkdirSync, realpathSync } from 'node:fs';
import { dirname, join, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import { type Browser, remote } from 'webdriverio';

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const APP = join(ROOT, 'target', 'debug', 'coach-desktop');
const SHOTS = join(ROOT, 'target', 'speed-bots');
const DRIVER_PORT = 4452;

interface Status {
  bots: { speed: string; name: string; text: string; instead: string | null; button: string | null }[];
  plays: { speed: string; text: string }[];
  remake: { state: string; message: string | null };
}
interface State {
  bot: string | null;
  problem: string | null;
  clock: { white_ms: number; black_ms: number } | null;
}

function fail(message: string): never {
  throw new Error(`speed-bots: ${message}`);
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

async function invoke<T>(browser: Browser, command: string, args: Record<string, unknown> = {}): Promise<T> {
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

async function go(browser: Browser, hash: string): Promise<void> {
  await browser.execute((to: string) => {
    window.location.hash = to;
  }, hash);
  await browser.pause(700);
}

const lines = (s: Status) => s.bots.map((b) => `  ${b.name}: ${b.text}${b.instead === null ? '' : `, ${b.instead}`}${b.button === null ? '' : `  [${b.button}]`}`).join('\n');

async function tour(browser: Browser, dataDir: string): Promise<void> {
  const info = await invoke<{ data_dir: string }>(browser, 'get_app_info');
  if (realpathSync(info.data_dir) !== dataDir) {
    fail(`the app opened ${info.data_dir}, not the copy`);
  }
  if ((await invoke<State | null>(browser, 'play_state')) !== null) {
    await invoke(browser, 'play_discard');
  }
  const settings = await invoke<Record<string, unknown>>(browser, 'get_settings');
  const theme = async (name: string) => {
    await invoke(browser, 'save_settings', { settings: { ...settings, human_engine: 'one-pick-habits-plain', last_clock: '600+0', theme: name } });
    await browser.refresh();
    await browser.pause(1500);
  };
  const shot = (name: string) => browser.saveScreenshot(join(SHOTS, `${name}.png`));
  const press = async (selector: string) => {
    const found = await browser.$(selector);
    await found.waitForClickable({ timeout: 20_000 });
    await found.click();
  };
  const status = () => invoke<Status>(browser, 'human_status');
  await browser.setWindowSize(1280, 760);
  await theme('dark');
  await go(browser, '#/play');
  const before = await status();
  console.log(`before:\n${lines(before)}`);
  await press('button.k-chip');
  await browser.pause(400);
  await shot('1-before');
  const began = Date.now();
  await press('.bots [data-speed="rapid"] button');
  await (await browser.$('.bots progress')).waitForExist({ timeout: 10_000 });
  await browser.pause(1500);
  await shot('2-making');
  await browser.waitUntil(async () => (await status()).remake.state !== 'running', { timeout: 600_000, interval: 1000 });
  const took = ((Date.now() - began) / 1000).toFixed(0);
  await browser.pause(1500);
  const after = await status();
  console.log(`about ${took} s: ${after.remake.state}, ${String(after.remake.message)}\n${lines(after)}\n${after.plays.map((p) => `  ${p.speed}: ${p.text}`).join('\n')}`);
  await shot('3-made');
  for (const name of ['dark', 'light']) {
    await theme(name);
    await go(browser, '#/play');
    await press('[data-pop=time]');
    await press('button.t1=5 min');
    await browser.pause(400);
    await shot(`4-blitz-${name}`);
    await press('button.k-chip');
    await browser.pause(400);
    await shot(`5-window-${name}`);
    await browser.keys('Escape');
    await press('.sides button[aria-label="White"]');
    await press('button.btn.start');
    await (await browser.$('[data-testid="opponent"]')).waitForDisplayed({ timeout: 20_000 });
    await browser.pause(600);
    await shot(`6-game-${name}`);
    const thinks: string[] = [];
    for (const uci of ['e2e4', 'd2d3', 'g1f3', 'c2c3']) {
      const then = await invoke<State>(browser, 'play_state');
      // the bot's replies differ each time, so a move of this list may not be legal now
      const now = await invoke<State>(browser, 'play_move', { uci }).catch((e: unknown) => {
        if (String(e).includes('illegal_move')) {
          return null;
        }
        throw e;
      });
      if (now === null) {
        continue;
      }
      if (now.problem !== null) {
        fail(now.problem);
      }
      thinks.push(String((then.clock?.black_ms ?? 0) - (now.clock?.black_ms ?? 0)));
    }
    const state = await invoke<State>(browser, 'play_state');
    console.log(`${name}: a 5-minute game is played by ${String(state.bot)}; its clock paid, ms: ${thinks.join(', ')}`);
    await invoke(browser, 'play_discard');
  }
}

async function run(): Promise<void> {
  const dataDir = copyFolder();
  // the app's other folders, away from the person's own; kept, like the pictures
  const home = join(SHOTS, 'home');
  mkdirSync(home, { recursive: true });
  process.env.XDG_DATA_HOME = home;
  process.env.COACH_DATA_DIR = dataDir;
  process.env.COACH_STOCKFISH = join(ROOT, 'vendor', 'stockfish');
  // nothing is fetched
  process.env.COACH_LICHESS_URL = 'http://127.0.0.1:9';
  process.env.COACH_CHESSCOM_URL = 'http://127.0.0.1:9';
  let driver: ChildProcess | undefined;
  try {
    driver = spawn('tauri-driver', ['--port', String(DRIVER_PORT), '--native-port', String(DRIVER_PORT + 1)], { stdio: 'inherit' });
    for (let attempt = 0; attempt < 50; attempt += 1) {
      if (await fetch(`http://127.0.0.1:${DRIVER_PORT}/status`).then((r) => r.ok, () => false)) {
        break;
      }
      await new Promise((resolve) => setTimeout(resolve, 200));
    }
    const browser = await remote({
      hostname: '127.0.0.1',
      port: DRIVER_PORT,
      logLevel: 'warn',
      waitforTimeout: 30_000,
      capabilities: { 'tauri:options': { application: APP } } as WebdriverIO.Capabilities,
    });
    await browser.setTimeout({ script: 120_000 });
    try {
      await tour(browser, dataDir);
    } finally {
      await browser.deleteSession();
    }
  } finally {
    driver?.kill();
  }
}

await run();
