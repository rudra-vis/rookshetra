// Step 10as, part 4 (A5): in the real app, one game at each human level, to move 30, then what the
// screens say about it. The bot is the one the copy's settings name: Natural unless Unpredictable was chosen (Step 10bp). It saves games, so it runs only on a copy of the
// data under target/, never on the real folder:
//
//   COACH_DATA_DIR=$PWD/target/<a copy> node ui/e2e-desktop/pickers.ts
//
// The other side is Stockfish held to a low rating, spoken to directly, so a game usually lasts.
// A game that ends before move 30 is told, thrown away and played again. Screenshots land in
// target/screens-pickers/, the moves of every game in target/10as4/pickers-games.txt.
import { type ChildProcess, execFileSync, spawn } from 'node:child_process';
import { appendFileSync, existsSync, mkdirSync, mkdtempSync, realpathSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, sep } from 'node:path';
import { createInterface } from 'node:readline';
import { remote } from 'webdriverio';

const ROOT = join(import.meta.dirname, '..', '..');
const APP = join(ROOT, 'target', 'debug', 'coach-desktop');
const SHOTS = join(ROOT, 'target', 'screens-pickers');
const MOVES = join(ROOT, 'target', '10as4', 'pickers-games.txt');
const STOCKFISH = join(ROOT, 'vendor', 'stockfish');
const DRIVER_PORT = 4444;
/** Move 30 of both sides, or fewer half moves for a quick look (`E2E_PLIES=12`). */
const PLIES = Number(process.env.E2E_PLIES ?? 60);
/** One minute and ten seconds a move: the bot's think times stay short and it never flags. */
const CLOCK = '60+10';
const OPPONENT_ELO = 1400;
const TRIES = 5;
const LEVELS = [
  [17, 'Easy'],
  [18, 'Mid'],
  [19, 'Best'],
] as const;

type Browser = Awaited<ReturnType<typeof remote>>;
interface State {
  fen: string;
  moves: { san: string }[];
  my_turn: boolean;
  ended: { result: string; by: string } | null;
  problem: string | null;
  played_with: string | null;
}

function fail(message: string): never {
  throw new Error(`pickers: ${message}`);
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

/** Stockfish at a low rating, one move at a time. */
function opponent(): { move: (fen: string) => Promise<string>; stop: () => void } {
  const engine = spawn(STOCKFISH, [], { stdio: ['pipe', 'pipe', 'inherit'] });
  const lines = createInterface({ input: engine.stdout });
  let waiting: ((uci: string) => void) | null = null;
  lines.on('line', (line) => {
    if (line.startsWith('bestmove ')) {
      waiting?.(line.split(' ')[1] ?? '');
      waiting = null;
    }
  });
  engine.stdin.write(`uci\nsetoption name UCI_LimitStrength value true\nsetoption name UCI_Elo value ${OPPONENT_ELO}\nisready\n`);
  return {
    move: (fen) =>
      new Promise((resolve) => {
        waiting = resolve;
        engine.stdin.write(`position fen ${fen}\ngo movetime 100\n`);
      }),
    stop: () => {
      engine.stdin.write('quit\n');
    },
  };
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
  await browser.pause(500);
}

async function textOf(browser: Browser, selector: string): Promise<string> {
  const found = await browser.$(selector);
  await found.waitForExist({ timeout: 30_000 });
  return found.getText();
}

/** The window at 1280 and at 360 wide: a screenshot of each, and no sideways scroll. */
async function shots(browser: Browser, name: string, around?: string): Promise<void> {
  for (const [width, height] of [[1280, 800], [360, 740]] as const) {
    await browser.setWindowSize(width, height);
    await browser.pause(500);
    const overflow: number = await browser.execute(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
    if (overflow > 0) {
      fail(`${name} scrolls sideways by ${overflow}px at ${width} wide`);
    }
    if (around !== undefined) {
      await browser.execute((selector: string) => document.querySelector(selector)?.scrollIntoView({ block: 'start' }), around);
    } else {
      await browser.execute(() => window.scrollTo(0, 0));
    }
    await browser.pause(300);
    await browser.saveScreenshot(join(SHOTS, `${name}-${width}.png`));
  }
  await browser.setWindowSize(1280, 800);
  await browser.pause(300);
}

/** Plays one game to move 30; `null` when it ended before. */
async function game(browser: Browser, other: ReturnType<typeof opponent>, level: number, said: string): Promise<State | null> {
  // away and back: the Play screen reads the game afresh (the last one was saved behind its back)
  await go(browser, '#/games');
  await go(browser, '#/play');
  await invoke(browser, 'play_new', { start: { fen: null, color: 'white', level, assist: 'none', custom: [], clock: CLOCK, book_line: null } });
  let state = await invoke<State>(browser, 'play_state');
  while (state.ended === null && state.moves.length < PLIES) {
    const uci = await other.move(state.fen);
    state = await invoke<State>(browser, 'play_move', { uci });
    if (state.problem !== null) {
      fail(`${said}: ${state.problem} after ${state.moves.length} moves`);
    }
    if (state.played_with !== said) {
      fail(`the game of ${said} says ${String(state.played_with)}`);
    }
  }
  appendFileSync(MOVES, `${said}: ${state.moves.length} plies${state.ended ? `, ${state.ended.result} by ${state.ended.by}` : ''}\n${state.moves.map((m) => m.san).join(' ')}\n\n`);
  return state.moves.length >= PLIES ? state : null;
}

async function run(): Promise<void> {
  const dataDir = copyFolder();
  if (!existsSync(APP)) {
    fail(`${APP} is missing: run \`cargo build -p coach-desktop --features custom-protocol\` first`);
  }
  mkdirSync(SHOTS, { recursive: true });
  mkdirSync(join(ROOT, 'target', '10as4'), { recursive: true });
  writeFileSync(MOVES, `White is Stockfish at ${OPPONENT_ELO}; Black is the level named. Data: ${dataDir}\n\n`);
  const sandbox = mkdtempSync(join(tmpdir(), 'coach-pickers-home-'));
  process.env.XDG_DATA_HOME = sandbox;
  process.env.COACH_DATA_DIR = dataDir;
  process.env.COACH_STOCKFISH = STOCKFISH;
  // nothing is fetched
  process.env.COACH_LICHESS_URL = 'http://127.0.0.1:9';
  process.env.COACH_CHESSCOM_URL = 'http://127.0.0.1:9';
  const other = opponent();
  let driver: ChildProcess | undefined;
  try {
    driver = spawn('tauri-driver', ['--port', String(DRIVER_PORT)], { stdio: 'inherit' });
    for (let attempt = 0; ; attempt += 1) {
      const up = await fetch(`http://127.0.0.1:${DRIVER_PORT}/status`).then((r) => r.ok, () => false);
      if (up) {
        break;
      }
      if (attempt > 50) {
        fail('tauri-driver did not start');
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
    const info = await invoke<{ data_dir: string }>(browser, 'get_app_info');
    if (realpathSync(info.data_dir) !== dataDir) {
      fail(`the app opened ${info.data_dir}, not the copy`);
    }
    if ((await invoke<State | null>(browser, 'play_state')) !== null) {
      await invoke(browser, 'play_discard');
    }
    const before = await invoke<Record<string, unknown>>(browser, 'get_settings');
    const picker = before.human_engine === 'one-pick-habits-plain' ? 'Unpredictable' : 'Natural';
    await go(browser, '#/play');
    console.log(`pickers: who plays this clock: ${await textOf(browser, '[data-testid="plays"]')}`);
    await shots(browser, 'menu');
    const saved: { id: number; said: string }[] = [];
    for (const [level, label] of LEVELS) {
      const said = `${label} · ${picker}`;
      const started = Date.now();
      let state: State | null = null;
      let tries = 0;
      while (state === null) {
        tries += 1;
        if (tries > TRIES) {
          fail(`${said} ended before move 30 in ${TRIES} games`);
        }
        state = await game(browser, other, level, said);
        if (state === null) {
          console.log(`pickers: ${said}: try ${tries} ended before move 30, played again`);
          await invoke(browser, 'play_discard');
        }
      }
      await go(browser, '#/games');
      await go(browser, '#/play');
      // its whole text: WebDriver's own reading leaves out the name and the bot
      await textOf(browser, '[data-testid="opponent"]');
      const header: string = await browser.execute(() => document.querySelector('[data-testid="opponent"]')?.textContent ?? '');
      if (!header.includes(label) || !header.includes(picker)) {
        fail(`the header of ${said} reads ${JSON.stringify(header)}`);
      }
      await shots(browser, `play-${label.toLowerCase()}`);
      if (state.ended === null) {
        await invoke(browser, 'play_resign');
      }
      const id = await invoke<number>(browser, 'play_save');
      saved.push({ id, said });
      console.log(`pickers: ${said}: ${state.moves.length} plies without an error, try ${tries}, ${((Date.now() - started) / 1000).toFixed(0)} s, saved as game ${id}`);
    }
    for (const { id, said } of [saved[0], saved[saved.length - 1]].flatMap((s) => (s ? [s] : []))) {
      await go(browser, `#/games/${id}`);
      const line = await textOf(browser, '[data-testid="played-with"]');
      if (line !== `Played at ${said}.`) {
        fail(`the review of game ${id} reads ${JSON.stringify(line)}`);
      }
      await shots(browser, `review-${id}`);
    }
    await go(browser, '#/games?view=engine');
    await browser.waitUntil(async () => (await textOf(browser, 'main')).includes(saved[saved.length - 1]?.said ?? ''), { timeout: 30_000, timeoutMsg: 'the engine games do not say what played them' });
    await shots(browser, 'engine-games', '.gtags');
    await invoke(browser, 'save_settings', { settings: before });
    await browser.deleteSession();
    const head = execFileSync('git', ['-C', ROOT, 'rev-parse', '--short', 'HEAD']).toString().trim();
    console.log(`pickers: ok (${saved.length} games of ${PLIES} half moves; screenshots in ${SHOTS}; moves in ${MOVES}; at ${head})`);
  } finally {
    other.stop();
    driver?.kill();
    rmSync(sandbox, { recursive: true, force: true });
  }
}

await run();
