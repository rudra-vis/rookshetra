// A stand-in `ApiClient` that answers from memory. The unit tests use it directly; the Playwright
// build (VITE_CLIENT=fake) picks one of the named scenarios from the page address, so every state of
// every screen can be shown without Tauri.
import { type ApiClient, ApiFailure } from './client';
import { speedOf } from '../screens/clocks';
import {
  exploreStepOf,
  FAKE_TODAY,
  START_FEN,
  LONG_GAME_ID,
  MIDDLE_GAME_ID,
  FULL_GAME_ID,
  OPENINGS,
  DRILL_ID,
  DRILL_LEGAL,
  DRILL_ROW,
  DRILL_VIEW,
  FAMILIES,
  HITS,
  PAGES,
  TREES,
  PUZZLES,
  PRACTICE_BANDS,
  PRACTICE_IDS,
  PRACTICE_PER_BAND,
  PRACTICE_THEMES,
  type PuzzleFixture,
  TWO_MOVE_PUZZLE,
  VARIANT_PUZZLES,
  puzzleChips,
  puzzleReasons,
  puzzleSummary,
  reviewLegal,
  THEME_LABELS,
  sampleDashboard,
  sampleMoveMap,
  sampleReview,
  TAKE_GAME_ID,
  CARDS_BLACK_ID,
  CARDS_WHITE_ID,
  TAKE_TRAP,
  MOMENT_FILLER,
  MOMENT_FIXTURES,
  emptyProgress,
  emptyToday,
  sampleProgress,
  sampleToday,
  manyPuzzles,
  MOMENT_GROUPS,
} from './fixtures';
import { drillGivenUp, drillReply, drillSample } from './drillSamples';
import { BOOK_COUNTED, BOOK_OPENINGS, BOOK_PAGES, LESSON_LEGAL, LESSONS } from './openingSamples';
import { KING_LET_OFF, KING_LET_OFF_TRAP } from './cardPictures';
import type {
  ProgressPage,
  TodayPage,
  PracticeHub,
  PracticeLink,
  PracticeView,
  BookLineView,
  BookView,
  DrillAnswer,
  DrillLineRow,
  DrillLines,
  DrillLineView,
  DrillList,
  DrillStart,
  DrillState,
  DrillView,
  OwnOpeningView,
  AnalysisProgress,
  AnalysisSummary,
  ApiError,
  AppInfo,
  Dashboard,
  ExploreStart,
  ExploreStep,
  GameCard,
  GameCardList,
  GameList,
  GameSearchResult,
  MomentFacets,
  MomentList,
  SearchFacets,
  FacetGroupView,
  FacetValueView,
  GamePage,
  GameReview,
  GameSummary,
  ImportProgress,
  ImportSummary,
  LegalMove,
  LessonRow,
  LessonView,
  MapContext,
  MoveMapView,
  OpeningFamilies,
  OpeningHit,
  OpeningPage,
  OpeningRow,
  OpeningTree,
  PgnImportResult,
  EvalPoint,
  PlayCard,
  PlayEnd,
  PlayMove,
  PlayStart,
  PlayHint,
  PlayState,
  PlayThreat,
  TablebaseStatus,
  SquareControl,
  PlaySuggestion,
  HumanStatus,
  LevelChoice,
  OpponentRecordView,
  PuzzleAnswer,
  PuzzleHint,
  PuzzleList,
  PuzzleSolution,
  PlayedFromRow,
  PuzzleView,
  QueueStatus,
  Sentence,
  Trap,
  Settings,
  UpdateInfo,
} from './types.gen';

/** Nothing to analyse: the status line stays hidden. */
export const IDLE_QUEUE: QueueStatus = {
  state: 'idle',
  done: 0,
  total: 0,
  current_game: null,
  game_done: 0,
  game_total: 0,
  seconds_left: null,
  time_left: null,
  failed: 0,
  study_waiting: 0,
  older: 0,
  more: 0,
};

type Call =
  | 'getSettings'
  | 'saveSettings'
  | 'listGames'
  | 'listGameCards'
  | 'listStudyCards'
  | 'searchGames'
  | 'searchFacets'
  | 'searchMoments'
  | 'momentFacets'
  | 'importPgnFile'
  | 'openGameLink'
  | 'openSiteLink'
  | 'toggleFullScreen'
  | 'importGames'
  | 'getAppInfo'
  | 'reviewGame'
  | 'savePgn'
  | 'canTake'
  | 'deleteGame'
  | 'analyseGame'
  | 'legalMoves'
  | 'moveMap'
  | 'exploreSteps'
  | 'playState'
  | 'playSuggestion'
  | 'humanStatus'
  | 'humanRemake'
  | 'playNew'
  | 'playMove'
  | 'playEngineMove'
  | 'playResign'
  | 'playSave'
  | 'playDiscard'
  | 'playSetAssist'
  | 'playSetPace'
  | 'playUndo'
  | 'playCard'
  | 'playHint'
  | 'playThreats'
  | 'tablebaseStatus'
  | 'tablebaseDownload'
  | 'tablebaseCancel'
  | 'tablebaseRemove'
  | 'playPause'
  | 'bookLines'
  | 'drillsList'
  | 'drillStart'
  | 'drillBack'
  | 'bookOpenings'
  | 'playResume'
  | 'squareControl'
  | 'openExplore'
  | 'listPuzzles'
  | 'getPuzzle'
  | 'puzzleHint'
  | 'puzzleSolution'
  | 'answerPuzzle'
  | 'practiceHub'
  | 'practiceNext'
  | 'getPracticePuzzle'
  | 'practiceHint'
  | 'practiceSolution'
  | 'answerPractice'
  | 'moreLikeThis'
  | 'queueStatus'
  | 'queuePause'
  | 'queueResume'
  | 'queueRetry'
  | 'analyseMore'
  | 'watchQueue'
  | 'openingsReport'
  | 'openingFamilies'
  | 'openingTree'
  | 'openingPage'
  | 'openingFind'
  | 'drillLines'
  | 'drillLine'
  | 'answerDrill'
  | 'lessons'
  | 'lesson'
  | 'finishLesson'
  | 'dashboard'
  | 'progressPage'
  | 'todayPage'
  | 'markReviewed'
  | 'setStar'
  | 'checkUpdate'
  | 'installUpdate';

export interface FakeOptions {
  settings?: Settings;
  games?: GameSummary[];
  /** The cards the Games screen shows; when left out they are made from `games`. */
  cards?: GameCard[];
  /** The study games the Games screen lists under "Study games". */
  studyCards?: GameCard[];
  /** The games that have a star, by id (Step 10br). */
  starred?: number[];
  /** What the level suggestion says (Step 10k); the default is Mid and no offer of the next level. */
  playSuggestion?: Partial<PlaySuggestion>;
  /** What the human levels' profile status says (Step 10aj); the default is the shipped profile and 50 analysed games. */
  human?: Partial<HumanStatus>;
  /** The bots that are made already (`bullet` to `classical`, `mixed`; Step 10bh). */
  bots?: string[];
  /** How long the engine "thinks" before it answers a move, in milliseconds (Easy, Mid and Best wait like their opponents). */
  thinkMs?: number;
  /** What importing a PGN file reports (default: one game added). */
  pgnImport?: PgnImportResult;
  /** Ids of games whose analysis failed in this run (their cards say Failed). */
  failedGames?: number[];
  /** The games the list shows after an import finished. */
  gamesAfterImport?: GameSummary[];
  /** What the import reports, in order; it must end with `finished` or `failed` unless held. */
  importEvents?: ImportProgress[];
  /** Milliseconds between import events. */
  stepMs?: number;
  /** After this many events the import goes quiet and never ends (to show a bar half way). */
  holdAfter?: number;
  /** Every game already has an engine score. */
  analysed?: boolean;
  /** Only these games (by id) have an engine score. */
  analysedIds?: number[];
  /**
   * Puzzles that exist at the start: three due today, or three due on later dates, or a single
   * puzzle of two moves due today (Step 10m).
   */
  puzzles?: 'due' | 'later' | 'two_move' | 'hub' | 'variants' | 'many';
  /** The found moves are given this many times over, for a long list of moments (Step 10bj). */
  momentsTimes?: number;
  /** Days in a row with a puzzle answered, and endgame drills due (Step 10n). */
  streak?: number;
  /** The puzzles and drills have tries behind them (Step 10bf). */
  history?: boolean;
  /** The share of puzzles right the first time, for the hub's numbers. */
  firstTry?: number;
  endgamesDue?: number;
  openings?: OpeningRow[];
  /** The Openings screen's two lists (Step 10p). */
  families?: OpeningFamilies;
  /** The opening trees, keyed `side|family` (Step 10p). */
  trees?: Record<string, OpeningTree>;
  /** The opening pages, keyed `side|family` (Step 10ax). */
  pages?: Record<string, OpeningPage>;
  /** What the book search can find, newest rules aside: a hit is found when its names contain the text (Step 10ax). */
  hits?: OpeningHit[];
  /** The sample drill line: due today, or practised and due on a later day; none when left out (Step 10q). */
  drills?: 'due' | 'later';
  /** The Scotch Game as White was learned: it is back today, or on a later day (Step 10br). */
  learned?: 'due' | 'later';
  dashboard?: Dashboard;
  /** The full sample Progress page (Step 10s); without it the page is empty. */
  progress?: boolean | 'steady';
  /** How many analysed games the sample Progress page has (Step 10bb; 150 when left out). */
  progressGames?: number;
  /** The sentences of the live game's card (Step 10bq); without them it has none. */
  said?: Sentence[];
  /** The full sample Today page (Step 10t); without it Today has nothing (no analysed game). */
  /** The sample day; `one` is a day with one new puzzle left and nothing else (Step 10bs). */
  today?: boolean | 'one';
  /** The background analysis at the start (default: nothing to do). */
  queue?: QueueStatus;
  /** Statuses the queue reports one after the other (every `stepMs`) once a screen watches it. */
  queueSteps?: QueueStatus[];
  /** What the status becomes after Retry (default: the same, with no failed games). */
  queueAfterRetry?: QueueStatus;
  /** After this many analysis events the analysis goes quiet and never ends. */
  analysisHoldAfter?: number;
  /** What Settings shows about the engine and the version (default: all well). */
  appInfo?: Partial<AppInfo>;
  /** The newer version the update check finds; none when left out. */
  updateAvailable?: string;
  /** How long a move map takes to answer, in milliseconds. */
  mapMs?: number;
  /** The time each side starts with in a timed game, so a test can watch a flag fall. */
  clockStartMs?: number;
  /** What Show threats answers; null means nothing is threatened (default: a knight to f6). */
  threat?: PlayThreat | null;
  /** The tablebase download crawls, so a test can cancel it. */
  tablebaseSlow?: boolean;
  /** The tablebase download fails with this message. */
  tablebaseError?: string;
  /** Calls that never answer, to show a loading state. */
  hang?: Call[];
  /** Calls that fail with this error. */
  fail?: Partial<Record<Call, ApiError>>;
}

const NEVER: Promise<never> = new Promise(() => undefined);

const TABLE_BYTES = 396_105_616;

function fakeTables(files: number, downloading: boolean): TablebaseStatus {
  return { files, total_files: 145, bytes: Math.round((TABLE_BYTES * files) / 145), total_bytes: TABLE_BYTES, downloading, error: null };
}

/** The words of a fixture puzzle's themes, as the app shows them once the puzzle is over. */
function themeWords(f: PuzzleFixture): string[] {
  return (f.themes ?? []).map((key) => THEME_LABELS[key] ?? key);
}

/** The speeds of the sample library: nearly all rapid, a handful of the others. */
function fakeSpeeds(analysed: number): { key: string; label: string; games: number }[] {
  const blitz = Math.min(8, analysed);
  const bullet = Math.min(7, analysed - blitz);
  return [
    { key: 'bullet', label: 'Bullet', games: bullet },
    { key: 'blitz', label: 'Blitz', games: blitz },
    { key: 'rapid', label: 'Rapid', games: analysed - blitz - bullet },
  ].filter((s) => s.games > 0);
}

export class FakeClient implements ApiClient {
  /** What was asked, in order: `getSettings`, `saveSettings:ann`, `listGames:0:50`, `importGames`. */
  readonly calls: string[] = [];

  private settings: Settings;
  private games: GameSummary[];
  private readonly options: FakeOptions;
  private readonly analysedGames = new Set<number>();
  private puzzles = new Map<number, PuzzleState>();
  private study: GameCard[];
  /** The games saved after a game against the engine (Step 10k), newest first. */
  private engineGames: GameCard[] = [];
  /** The game in progress, if any. */
  private live: FakeGame | null = null;
  /** The games played from another game (Step 10aw), by their id. */
  private readonly links = new Map<number, FakeLink>();
  /** How many PGN files each game has been downloaded as. */
  private readonly pgnFiles = new Map<number, number>();
  /** The games deleted in this run (Step 10ax): they leave every list. */
  private readonly deleted = new Set<number>();
  /** The games with a star (Step 10br). */
  private readonly starred = new Set<number>();
  /** The finished games against the engine that were saved in this run, for the score on Play (Step 10ax). */
  private readonly engineResults: EngineResultRow[] = [];
  /** The assist level used last and the ticks of the last Custom game, as the settings keep them. */
  private lastAssist = 'full';
  /** The fake Remake: each status call while it runs moves it one position on. */
  private remade: { done: number; total: number; speed: string } | null = null;
  private ownProfile = false;
  /** The bots by speed that are made (Step 10bh), as the backend keeps them. */
  private readonly bots = new Set<string>();
  private lastCustom: string[] = [];
  private lastClock = '1800+0';
  private tables: TablebaseStatus = fakeTables(0, false);
  /** What was tried in each drill, by game id (Step 10l). */
  private readonly drillTries = new Map<number, { tries: number; converted: number; due_on: string; last_at: number; solved: boolean }>();
  private queue: QueueStatus;
  private readonly watchers = new Set<(status: QueueStatus) => void>();

  constructor(options: FakeOptions = {}) {
    this.options = options;
    this.queue = options.queue ?? IDLE_QUEUE;
    this.study = [...(options.studyCards ?? [])];
    options.starred?.forEach((id) => this.starred.add(id));
    this.settings = options.settings ?? emptySettings();
    options.bots?.forEach((b) => this.bots.add(b));
    this.ownProfile = this.bots.size > 0;
    this.games = options.games ?? [];
    this.drillDue = options.drills === 'later' ? '2026-11-20' : null;
    if (options.learned) {
      this.learned.set('white:Scotch Game', { due_on: options.learned === 'due' ? FAKE_TODAY : '2026-11-20', done: 1 });
    }
    if (options.analysed) {
      this.games.forEach((g) => this.analysedGames.add(g.id));
    }
    options.analysedIds?.forEach((id) => this.analysedGames.add(id));
    if (options.puzzles) {
      this.addPuzzles(options.puzzles === 'later' ? '2026-11-18' : FAKE_TODAY, options.puzzles);
      if (options.puzzles === 'hub') {
        // one puzzle answered before and due today, so every section of the hub has a row
        const answered = this.puzzles.get(2);
        if (answered) {
          answered.tried = true;
        }
      }
      if (options.history) {
        this.addHistory();
      }
    }
  }

  private addPuzzles(due: string, kind?: FakeOptions['puzzles']): void {
    const set = kind === 'two_move' ? [TWO_MOVE_PUZZLE] : kind === 'variants' ? VARIANT_PUZZLES : kind === 'many' ? manyPuzzles(130) : PUZZLES;
    for (const fixture of set) {
      this.puzzles.set(fixture.id, { fixture, due, misses: 0, tried: false, solved: false, tries: [] });
    }
  }

  /** One puzzle got wrong with a time, one solved before times were kept, the rest new (Step 10bf). */
  private addHistory(): void {
    const wrong = this.puzzles.get(1);
    wrong?.tries.push({ row: ++this.tryRows, day: '2026-11-15', at: Date.UTC(2026, 10, 15, 15, 44) / 1000, solved: false });
    const old = this.puzzles.get(2);
    if (old) {
      old.tried = true;
      old.solved = true;
      old.due = '2026-11-21';
      old.tries.push({ row: ++this.tryRows, day: '2026-11-10', at: null, solved: true });
    }
    this.drillTries.set(4, { tries: 1, converted: 1, due_on: '2026-11-26', last_at: Date.UTC(2026, 10, 16, 9, 5) / 1000, solved: true });
  }

  private tryRows = 0;

  /** The first wrong move of a visit adds a try; what ends the visit updates it, as the app does. */
  private keepTry(s: PuzzleState, row: number | null | undefined, solved: boolean): number {
    const held = s.tries.find((t) => t.row === row);
    const now = Math.floor(Date.now() / 1000);
    if (held) {
      held.solved = solved;
      held.at = now;
      return held.row;
    }
    this.tryRows += 1;
    s.tries.push({ row: this.tryRows, day: FAKE_TODAY, at: now, solved });
    return this.tryRows;
  }

  private puzzle(id: number): PuzzleState {
    const state = this.puzzles.get(id);
    if (!state) {
      throw new ApiFailure({
        code: 'puzzle_not_found',
        message: 'That puzzle does not exist. Go back to the puzzles and pick another.',
      });
    }
    return state;
  }

  private async gate(call: Call, label: string): Promise<void> {
    this.calls.push(label);
    if (this.options.hang?.includes(call)) {
      await NEVER;
    }
    const error = this.options.fail?.[call];
    if (error) {
      throw new ApiFailure(error);
    }
  }

  private setQueue(status: QueueStatus): QueueStatus {
    this.queue = status;
    this.watchers.forEach((watch) => watch(status));
    return status;
  }

  async queueStatus(): Promise<QueueStatus> {
    await this.gate('queueStatus', 'queueStatus');
    return this.queue;
  }

  async queuePause(): Promise<QueueStatus> {
    await this.gate('queuePause', 'queuePause');
    return this.setQueue({
      ...this.queue,
      state: this.queue.state === 'running' ? 'paused' : this.queue.state,
      current_game: null,
      time_left: null,
      seconds_left: null,
    });
  }

  async queueResume(): Promise<QueueStatus> {
    await this.gate('queueResume', 'queueResume');
    return this.setQueue({
      ...this.queue,
      state: this.queue.state === 'paused' ? 'running' : this.queue.state,
    });
  }

  async queueRetry(): Promise<QueueStatus> {
    await this.gate('queueRetry', 'queueRetry');
    // a retry looks again: a missing engine may be found, and failed games go back in the queue
    return this.setQueue(this.options.queueAfterRetry ?? { ...this.queue, failed: 0 });
  }

  async analyseMore(): Promise<QueueStatus> {
    await this.gate('analyseMore', 'analyseMore');
    // the window grows by the step: those games move from "older" to the queue
    const add = this.queue.more;
    return this.setQueue({
      ...this.queue,
      state: add > 0 ? 'running' : this.queue.state,
      total: this.queue.total + add,
      older: this.queue.older - add,
      more: Math.min(this.queue.older - add, this.queue.more),
    });
  }

  async watchQueue(onStatus: (status: QueueStatus) => void): Promise<() => void> {
    await this.gate('watchQueue', 'watchQueue');
    this.watchers.add(onStatus);
    const steps = this.options.queueSteps ?? [];
    const timers = steps.map((status, i) =>
      setTimeout(() => this.setQueue(status), (i + 1) * (this.options.stepMs ?? 0)),
    );
    return () => {
      this.watchers.delete(onStatus);
      timers.forEach((t) => clearTimeout(t));
    };
  }

  async getSettings(): Promise<Settings> {
    await this.gate('getSettings', 'getSettings');
    return { ...this.settings };
  }

  async saveSettings(settings: Settings): Promise<Settings> {
    await this.gate('saveSettings', `saveSettings:${settings.lichess_username}`);
    this.settings = {
      lichess_username: settings.lichess_username.trim(),
      chesscom_username: settings.chesscom_username.trim(),
      contact_email: settings.contact_email.trim(),
      engine_depth: settings.engine_depth,
      move_map_depth: settings.move_map_depth,
      show_legal_moves: settings.show_legal_moves, last_assist: settings.last_assist, last_custom: settings.last_custom, last_clock: settings.last_clock,
      human_engine: settings.human_engine,
      theme: settings.theme,
      analyse_newest: settings.analyse_newest,
      analyse_extra: settings.analyse_extra,
      progress_window: settings.progress_window,
      progress_speed: settings.progress_speed,
    };
    return { ...this.settings };
  }

  async listGames(page: GamePage): Promise<GameList> {
    await this.gate('listGames', `listGames:${page.offset}:${page.limit}`);
    return {
      games: this.games.slice(page.offset, page.offset + page.limit),
      total: this.games.length,
    };
  }

  private ownCards(): GameCard[] {
    return (
      this.options.cards ??
      this.games.map((g) =>
        cardOf(g, this.analysedGames.has(g.id) ? 'analysed' : (this.options.failedGames ?? []).includes(g.id) ? 'failed' : 'waiting'),
      )
    )
      .filter((c) => !this.deleted.has(c.id))
      .map((c) => this.withStar(c));
  }

  private studyList(): GameCard[] {
    return this.study.map((c) => this.withStar(c));
  }

  private engineList(): GameCard[] {
    return this.engineGames.map((c) => this.withStar(c));
  }

  private withStar(card: GameCard): GameCard {
    return { ...card, starred: this.starred.has(card.id) };
  }

  async setStar(game: number, on: boolean): Promise<void> {
    await this.gate('setStar', `setStar:${String(game)}:${String(on)}`);
    if (on) {
      this.starred.add(game);
    } else {
      this.starred.delete(game);
    }
  }

  /**
   * A small stand-in for the Rust search (Step 10h), for the words the tests and screenshots use:
   * won, lost, drawn, white, black, the speeds, an opening family by its first word, "study" and
   * "my games". Words of one kind are OR, different kinds AND, and anything else is returned as
   * not understood. The real rules are in coach-core/search.rs.
   */
  async searchGames(text: string, page: GamePage, utcOffsetMinutes: number, sort?: string): Promise<GameSearchResult> {
    await this.gate('searchGames', `searchGames:${text}:${page.offset}:${page.limit}:${utcOffsetMinutes}${sort === undefined || sort === '' ? '' : `:${sort}`}`);
    const words = text.toLowerCase().split(/\s+/).filter((w) => w !== '');
    const kinds = new Map<string, Array<(c: GameCard) => boolean>>();
    const understood: string[] = [];
    const notUnderstood: string[] = [];
    let study = false;
    let engine = false;
    const add = (kind: string, phrase: string, test: (c: GameCard) => boolean) => {
      kinds.set(kind, [...(kinds.get(kind) ?? []), test]);
      understood.push(phrase);
    };
    const typed = text.split(/\s+/).filter((w) => w !== '');
    // the moves of a "starts with" word, as the app writes them: 1.e4 e5 2.Nf3 (Step 10p)
    const looksLikeMove = (w: string) => /^(\d+\.+)?[a-hnrqkbo][a-h1-8x=+#o-]*$/i.test(w) && !['black', 'white'].includes(w.toLowerCase());
    let skip = 0;
    for (const [i, word] of words.entries()) {
      if (i < skip) {
        continue;
      }
      if (word === 'opening') {
        // "opening italian game white": the whole family name (Step 10p)
        let j = i + 1;
        while (j < words.length && !['white', 'black', 'starts'].includes(words[j] ?? '')) {
          j += 1;
        }
        const phrase = words.slice(i + 1, j).join(' ');
        skip = j;
        add('family', phrase.replace(/\b\w/g, (c) => c.toUpperCase()), (c) => (c.opening_family ?? '').toLowerCase() === phrase);
      } else if (word === 'starts' && words[i + 1] === 'with') {
        let j = i + 2;
        const moves: string[] = [];
        while (j < words.length && looksLikeMove(words[j] ?? '')) {
          moves.push((typed[j] ?? '').replace(/^\d+\.+/, ''));
          j += 1;
        }
        skip = j;
        const label = moves.map((m, k) => (k % 2 === 0 ? `${String(k / 2 + 1)}.${m}` : m)).join(' ');
        // the sample cards carry no moves, so the word keeps every game; the real search is tested in Rust
        add('starts', `Starts with ${label}`, () => true);
      } else if (word === 'study') {
        study = true;
      } else if (word === 'engine' || (word === 'vs' && words[i + 1] === 'engine')) {
        // the view of the games played against the engine: not a chip (Step 10k)
        engine = true;
      } else if (word === 'my') {
        // view words are not chips: the backend does not list them as understood
      } else if (word === 'games') {
        // part of "my games" or "study games"
      } else if (word === 'won' || word === 'lost' || word === 'drawn') {
        add('result', word, (c) => describeCardResult(c) === word);
      } else if (word === 'white' || word === 'black') {
        add('colour', `as ${word === 'white' ? 'White' : 'Black'}`, (c) => c.my_color === word);
      } else if (['bullet', 'blitz', 'rapid', 'classical', 'daily'].includes(word)) {
        add('speed', word, (c) => c.speed === word);
      } else if (word === 'starred' || (word === 'not' && words[i + 1] === 'starred')) {
        const want = word === 'starred';
        skip = want ? 0 : i + 2;
        add('starred', want ? 'starred' : 'not starred', (c) => c.starred === want);
      } else if (word === 'italian' || word === 'sicilian') {
        add('family', `${word[0]?.toUpperCase() ?? ''}${word.slice(1)}`, (c) => (c.opening_family ?? '').toLowerCase().startsWith(word));
      } else {
        notUnderstood.push(word);
      }
    }
    const pool = engine ? this.engineList() : study ? this.studyList() : this.ownCards();
    const found = pool.filter((c) => [...kinds.values()].every((tests) => tests.some((t) => t(c))));
    sortCards(found, sort);
    return {
      cards: found.slice(page.offset, page.offset + page.limit),
      total: found.length,
      view: engine ? 'engine' : study ? 'study' : 'own',
      understood,
      not_understood: notUnderstood,
    };
  }

  /**
   * A small stand-in for the moment search (Step 10ar): the sentence is read with the longest
   * phrase that some fixture move carries, the filler words are skipped and the rest is unknown;
   * a move is found when it carries every word that was read. The real parser and filters are
   * coach-core `moments`.
   */
  async searchMoments(text: string, { offset, limit }: GamePage): Promise<MomentList> {
    await this.gate('searchMoments', `searchMoments:${text}:${String(offset)}:${String(limit)}`);
    const { read, skipped, unknown } = this.readMoments(text);
    // the same moves over and over, each a few plies on, so no two are one move
    const pool = Array.from({ length: this.options.momentsTimes ?? 1 }, (_, i) => MOMENT_FIXTURES.map((f) => ({ ...f, move: { ...f.move, ply: f.move.ply + i * 10 } }))).flat();
    const found = pool.filter((f) => read.every((w) => f.words.includes(w)));
    return {
      total: found.length,
      games: new Set(found.map((f) => f.move.game_id)).size,
      next: Math.min(offset + limit, found.length),
      read,
      skipped,
      unknown,
      moments: found.slice(offset, offset + limit).map((f) => f.move),
    };
  }

  async momentFacets(text: string): Promise<MomentFacets> {
    await this.gate('momentFacets', `momentFacets:${text}`);
    const { read } = this.readMoments(text);
    return {
      groups: MOMENT_GROUPS.map(({ key, title, words }) => {
        const values = words.map((w) => (typeof w === 'string' ? { word: w, note: null } : { word: w[0], note: w[1] }));
        const mine = values.map((v) => v.word);
        return {
          key,
          title,
          values: values.map(({ word, note }) => ({
            word,
            note,
            count: MOMENT_FIXTURES.filter((f) => [...read.filter((w) => !mine.includes(w)), word].every((w) => f.words.includes(w))).length,
            selected: read.includes(word),
          })),
        };
      }),
    };
  }

  private readMoments(text: string): { read: string[]; skipped: string[]; unknown: string[] } {
    const known = [...new Set(MOMENT_FIXTURES.flatMap((f) => f.words))].map((w) => w.split(' ')).sort((a, b) => b.length - a.length);
    const tokens = text.split(/\s+/).filter((w) => w !== '');
    const read: string[] = [];
    const skipped: string[] = [];
    const unknown: string[] = [];
    for (let i = 0; i < tokens.length; ) {
      const phrase = known.find((words) => words.every((w, k) => tokens[i + k]?.toLowerCase() === w));
      if (phrase !== undefined) {
        read.push(phrase.join(' '));
        i += phrase.length;
      } else if (MOMENT_FILLER.includes((tokens[i] ?? '').toLowerCase())) {
        skipped.push(tokens[i] ?? '');
        i += 1;
      } else {
        unknown.push(tokens[i] ?? '');
        i += 1;
      }
    }
    return { read, skipped, unknown };
  }

  /**
   * A small stand-in for the panel's counts (Step 10ab): the groups of the real panel with counts
   * taken from this client's own search (a value's count is the total of the search with that
   * value in place of the group's own words), for the words this client understands. The real
   * counting is coach-core `search::facets`, checked against `search_games` by the store contract.
   */
  async searchFacets(text: string, utcOffsetMinutes: number): Promise<SearchFacets> {
    await this.gate('searchFacets', `searchFacets:${text}:${utcOffsetMinutes}`);
    // "not starred" is one word here
    const typed = text
      .toLowerCase()
      .replace(/\bnot\s+starred\b/g, 'not_starred')
      .split(/\s+/)
      .filter((w) => w !== '')
      .map((w) => w.replace('_', ' '));
    const study = typed.includes('study');
    const rest = typed.filter((w) => !['study', 'my', 'games'].includes(w));
    const kindOf = (w: string): string | null =>
      ['won', 'lost', 'drawn'].includes(w)
        ? 'result'
        : ['white', 'black'].includes(w)
          ? 'colour'
          : ['bullet', 'blitz', 'rapid', 'classical', 'daily'].includes(w)
            ? 'speed'
            : ['italian', 'sicilian'].includes(w)
              ? 'opening'
              : ['starred', 'not starred'].includes(w)
                ? 'starred'
                : null;
    const applied = rest.flatMap((word) => {
      const kind = kindOf(word);
      return kind === null ? [] : [{ kind, word }];
    });
    const unknown = rest.filter((w) => kindOf(w) === null);
    const count = async (words: string[]): Promise<number> =>
      (await this.searchGames(`${study ? 'study ' : ''}${words.join(' ')}`.trim(), { offset: 0, limit: 1 }, utcOffsetMinutes)).total;
    const value = async (kind: string, word: string, label: string): Promise<FacetValueView> => ({
      word,
      label,
      selected: applied.some((a) => a.word === word),
      count: await count([...applied.filter((a) => a.kind !== kind).map((a) => a.word), word]),
    });
    const cap = (w: string) => `${w[0]?.toUpperCase() ?? ''}${w.slice(1)}`;
    const pool = study ? this.studyList() : this.ownCards();
    const groups: FacetGroupView[] = [
      { kind: 'result', title: 'Result', range: null, values: await Promise.all((study ? ['drawn'] : ['won', 'lost', 'drawn']).map((w) => value('result', w, cap(w)))) },
      ...(study
        ? []
        : [{ kind: 'colour', title: 'You played', range: null, values: await Promise.all(['white', 'black'].map((w) => value('colour', w, cap(w)))) }]),
      { kind: 'speed', title: 'Speed', range: null, values: await Promise.all(['bullet', 'blitz', 'rapid', 'classical', 'daily'].map((w) => value('speed', w, cap(w)))) },
      { kind: 'opening', title: 'Opening', range: null, values: await Promise.all(['sicilian', 'italian'].map((w) => value('opening', w, cap(w)))) },
      { kind: 'ending', title: 'How it ended', range: null, values: [{ word: 'resigned', label: 'Resigned', count: pool.length, selected: false }, { word: 'on time', label: 'On time', count: 0, selected: false }] },
      { kind: 'date', title: 'Date', range: null, values: [{ word: 'last 7 days', label: 'Last 7 days', count: 0, selected: false }, { word: 'last 30 days', label: 'Last 30 days', count: 0, selected: false }, { word: 'this year', label: 'This year', count: pool.length, selected: false }] },
      { kind: 'accuracy', title: 'Accuracy', values: [], range: { min: 40, max: 95, from: null, to: null } },
      ...(study
        ? []
        : [
            { kind: 'rating', title: 'Your rating', values: [], range: { min: 100, max: 2500, from: null, to: null } },
            { kind: 'rival', title: 'Rival rating', values: [], range: { min: 121, max: 2511, from: null, to: null } },
          ]),
      { kind: 'moves', title: 'Moves', values: [], range: { min: 6, max: 40, from: null, to: null } },
      { kind: 'analysed', title: 'Analysed', range: null, values: [{ word: 'analysed', label: 'Analysed', count: pool.filter((c) => c.state === 'analysed').length, selected: false }, { word: 'not analysed', label: 'Not analysed', count: pool.filter((c) => c.state !== 'analysed').length, selected: false }] },
      { kind: 'starred', title: 'Starred', range: null, values: await Promise.all(['starred', 'not starred'].map((w) => value('starred', w, cap(w)))) },
      { kind: 'has', title: 'Has a', range: null, values: ['blunder', 'miss', 'missed mate', 'brilliant', 'missed fork', 'missed pin', 'missed free piece', 'missed back-rank mate'].map((w) => ({ word: `has ${w}`, label: cap(w), count: 0, selected: false })) },
    ];
    const total = (await this.searchGames(`${study ? 'study ' : ''}${rest.join(' ')}`.trim(), { offset: 0, limit: 1 }, utcOffsetMinutes)).total;
    return { total, all: pool.length, view: study ? 'study' : 'own', applied, not_understood: unknown, groups };
  }

  async listGameCards(page: GamePage): Promise<GameCardList> {
    await this.gate('listGameCards', `listGameCards:${page.offset}:${page.limit}`);
    const all = this.ownCards();
    return { cards: all.slice(page.offset, page.offset + page.limit), total: all.length };
  }

  async listStudyCards(page: GamePage): Promise<GameCardList> {
    await this.gate('listStudyCards', `listStudyCards:${page.offset}:${page.limit}`);
    const all = this.studyList();
    return { cards: all.slice(page.offset, page.offset + page.limit), total: all.length };
  }

  async importPgnFile(text: string): Promise<PgnImportResult> {
    await this.gate('importPgnFile', `importPgnFile:${text.length}`);
    const result = this.options.pgnImport ?? { added: 1, already_there: 0, failed: [], summary: '1 added' };
    for (let n = 0; n < result.added; n += 1) {
      this.study.unshift(studyCardOf(1000 + this.study.length, this.options.analysed ? 'analysed' : 'waiting'));
    }
    return result;
  }

  async openGameLink(url: string): Promise<void> {
    await this.gate('openGameLink', `openGameLink:${url}`);
  }

  async toggleFullScreen(): Promise<void> {
    await this.gate('toggleFullScreen', 'toggleFullScreen');
  }

  async openSiteLink(url: string): Promise<void> {
    await this.gate('openSiteLink', `openSiteLink:${url}`);
  }

  async checkUpdate(): Promise<UpdateInfo> {
    await this.gate('checkUpdate', 'checkUpdate');
    return { current: '1.0.0', available: this.options.updateAvailable ?? null };
  }

  async installUpdate(): Promise<void> {
    await this.gate('installUpdate', 'installUpdate');
  }

  async getAppInfo(): Promise<AppInfo> {
    await this.gate('getAppInfo', 'getAppInfo');
    return {
      data_dir: '/home/ann/.local/share/chess-coach',
      engine_path: 'vendor/stockfish',
      engine_found: true,
      version: '1.0.0',
      build: '88b9137 of 24 Dec 2026',
      engine_problem: null,
      ...this.options.appInfo,
    };
  }

  async reviewGame(gameId: number): Promise<GameReview> {
    await this.gate('reviewGame', `reviewGame:${gameId}`);
    return { ...this.reviewOf(gameId), starred: this.starred.has(gameId) };
  }

  private reviewOf(gameId: number): GameReview {
    const studyCard = this.study.find((c) => c.id === gameId);
    if (studyCard) {
      return sampleReview(studyGameOf(studyCard), studyCard.state === 'analysed');
    }
    const engineCard = this.engineGames.find((c) => c.id === gameId);
    if (engineCard) {
      const link = this.links.get(gameId);
      return {
        ...sampleReview(engineGameOf(engineCard), false),
        played_with: engineCard.played_with,
        from: link ? { game_id: link.game_id, ply: link.ply, move_number: link.move_number, game: link.game, date: link.date } : null,
        played_from: this.playedFrom(gameId),
      };
    }
    // the sample chart of Progress (Step 10bb) has games numbered from 1000; they open the sample games
    const wanted = gameId >= 1000 && gameId < 2000 && this.options.progress ? ((gameId - 1000) % 12) + 1 : gameId;
    const game = this.games.find((g) => g.id === wanted);
    if (!game) {
      throw new ApiFailure({
        code: 'game_not_found',
        message: 'That game is not in your list any more. Go back to your games and pick another.',
      });
    }
    const analysed = this.analysedGames.has(wanted);
    // the queue goes newest first: the unanalysed games listed before this one are ahead of it
    const ahead = this.games.slice(0, this.games.indexOf(game)).filter((g) => !this.analysedGames.has(g.id)).length;
    return { ...sampleReview(game, analysed, analysed ? null : ahead), played_from: this.playedFrom(wanted) };
  }

  async savePgn(gameId: number): Promise<string> {
    await this.gate('savePgn', `savePgn:${String(gameId)}`);
    const card = [...this.engineGames, ...this.ownCards(), ...this.study].find((c) => c.id === gameId);
    if (!card) {
      throw new ApiFailure({ code: 'game_not_found', message: 'That game is not in your list any more.' });
    }
    const n = (this.pgnFiles.get(gameId) ?? 0) + 1;
    this.pgnFiles.set(gameId, n);
    const name = (player: string) => player.replace(/[^\p{L}\p{N}-]/gu, '_');
    const day = new Date(card.played_at * 1000).toISOString().slice(0, 10);
    return `/home/ann/Downloads/${name(card.white)}-vs-${name(card.black)}-${day}-${String(gameId)}${n > 1 ? `-${String(n)}` : ''}.pgn`;
  }

  async canTake(gameId: number, ply: number): Promise<Trap | null> {
    await this.gate('canTake', `canTake:${String(gameId)}:${String(ply)}`);
    if (gameId === CARDS_WHITE_ID && ply === KING_LET_OFF.move.ply) {
      return KING_LET_OFF_TRAP;
    }
    return gameId === TAKE_GAME_ID && ply === 4 ? TAKE_TRAP : null;
  }

  async deleteGame(gameId: number): Promise<void> {
    await this.gate('deleteGame', `deleteGame:${String(gameId)}`);
    const known = [...this.engineGames, ...this.ownCards(), ...this.study].some((c) => c.id === gameId);
    if (!known) {
      throw new ApiFailure({ code: 'game_not_found', message: 'That game is not in your list any more.' });
    }
    this.deleted.add(gameId);
    this.study = this.study.filter((c) => c.id !== gameId);
    this.engineGames = this.engineGames.filter((c) => c.id !== gameId);
  }

  /** The games played from a game, in move order. */
  private playedFrom(source: number): PlayedFromRow[] {
    return [...this.engineGames]
      .reverse()
      .flatMap((card) => {
        const link = this.links.get(card.id);
        if (!link || link.game_id !== source) return [];
        const won = card.result === (card.my_color === 'white' ? '1-0' : '0-1');
        return [
          {
            game_id: card.id,
            ply: link.ply,
            move_number: link.move_number,
            side: card.my_color ?? 'white',
            level_label: link.level_label,
            outcome: card.result === '1/2-1/2' ? 'you drew' : won ? 'you won' : 'you lost',
            date: FAKE_TODAY,
          },
        ];
      })
      .sort((a, b) => a.ply - b.ply);
  }

  /** The game a new game is played from, when the start names one (the backend's rule). */
  private async linkOf(start: PlayStart): Promise<FakeLink | null> {
    const { from_game: id, from_ply: ply } = start;
    if (start.fen === null || start.book_line !== null || id == null || ply == null) return null;
    const source = [...this.ownCards(), ...this.study, ...this.engineGames].find((c) => c.id === id);
    if (!source) return null;
    const card = this.engineGames.find((c) => c.id === id);
    const summary = card ? engineGameOf(card) : (this.games.find((g) => g.id === id) ?? studyGameOf(source));
    const moves = sampleReview(summary, false).moves;
    return {
      game_id: id,
      ply,
      move_number: moves[ply - 1]?.number ?? 0,
      game: `${source.white} vs ${source.black}`,
      date: new Date(source.played_at * 1000).toISOString().slice(0, 10),
      level_label: levelLabel(start.level),
    };
  }

  async analyseGame(
    gameId: number,
    onProgress: (progress: AnalysisProgress) => void,
  ): Promise<AnalysisSummary> {
    await this.gate('analyseGame', `analyseGame:${gameId}`);
    const total = 11;
    const events: AnalysisProgress[] = [
      ...Array.from({ length: total }, (_, i) => ({
        kind: 'analysing' as const,
        game_id: gameId,
        done: i + 1,
        total,
      })),
      { kind: 'finding_puzzles', done: 1, total: 3 },
      { kind: 'finding_puzzles', done: 3, total: 3 },
    ];
    const limit = this.options.analysisHoldAfter ?? events.length;
    for (const [index, event] of events.entries()) {
      if (index >= limit) {
        await NEVER;
      }
      if (this.options.stepMs) {
        await new Promise((resolve) => setTimeout(resolve, this.options.stepMs));
      }
      onProgress(event);
    }
    this.analysedGames.add(gameId);
    if (this.puzzles.size === 0) {
      this.addPuzzles(FAKE_TODAY);
    }
    const summary: AnalysisSummary = {
      game_id: gameId,
      positions: total,
      inaccuracies: 1,
      mistakes: 1,
      blunders: 0,
      puzzles_created: this.puzzles.size,
    };
    onProgress({ kind: 'finished', summary });
    return summary;
  }

  async legalMoves(fen: string): Promise<LegalMove[]> {
    await this.gate('legalMoves', `legalMoves:${fen.split(' ')[0] ?? ''}`);
    // fixtures only: the real answer comes from the backend (shakmaty); no rules live in TypeScript
    const all = [...PUZZLES, TWO_MOVE_PUZZLE, ...VARIANT_PUZZLES];
    return (
      all.find((p) => p.fen === fen)?.legal ??
      all.find((p) => p.then?.fen === fen)?.then?.legal ??
      (this.options.drills === undefined ? undefined : DRILL_LEGAL[fen]) ??
      LESSON_LEGAL[fen] ??
      reviewLegal(fen)
    );
  }

  /** Positions whose map was asked for before: the next answer says `cached`. */
  private readonly mapped = new Set<string>();

  async moveMap(fen: string, context?: MapContext): Promise<MoveMapView> {
    refuseAtLive(this.live, 'map', fen);
    await this.gate('moveMap', `moveMap:${fen.split(' ').slice(0, 4).join(' ')}:${context?.ply ?? '-'}`);
    if (this.options.mapMs) {
      await new Promise((resolve) => setTimeout(resolve, this.options.mapMs));
    }
    const key = `${fen.split(' ').slice(0, 4).join(' ')}:${this.settings.move_map_depth}`;
    const cached = this.mapped.has(key);
    this.mapped.add(key);
    return sampleMoveMap(fen, this.settings.move_map_depth, cached);
  }

  async cancelMoveMap(): Promise<void> {
    this.calls.push('cancelMoveMap');
  }

  async exploreSteps(fen: string, line: string[]): Promise<ExploreStep[]> {
    await this.gate('exploreSteps', `exploreSteps:${fen.split(' ').slice(0, 4).join(' ')}:${line.join(',')}`);
    // fixtures only: the real answer comes from the backend (shakmaty); no rules live in TypeScript
    if (!reviewLegal(fen).length && !exploreStepOf(fen, line[0] ?? '')) {
      throw new ApiFailure({ code: 'bad_position', message: 'That position is not a legal chess position.' });
    }
    const out: ExploreStep[] = [];
    let at = fen;
    for (const uci of line) {
      const step = exploreStepOf(at, uci);
      if (!step) {
        throw new ApiFailure({ code: 'illegal_move', message: `${uci} is not a legal move in that position.` });
      }
      out.push({ uci, san: step.san, fen: step.fen });
      at = step.fen;
    }
    return out;
  }


  // ---- the fake game against the engine (Step 10k): 1. f3 e5 2. g4 Qh4# and 1. e4 e5 2. Nf3 Nc6 ----

  async drillsList(): Promise<DrillList> {
    await this.gate('drillsList', 'drillsList');
    if (!this.options.analysed) {
      return { drills: [], due: 0, waiting: this.games.length };
    }
    const drills: DrillView[] = FAKE_DRILLS.map((d) => {
      const tried = this.drillTries.get(d.game_id);
      const state = tried === undefined ? 'new' : tried.solved ? 'solved' : 'wrong';
      return { ...d, due: tried ? false : d.spoiled, due_on: tried?.due_on ?? null, tries: tried?.tries ?? 0, converted: tried?.converted ?? 0, state, last_at: tried?.last_at ?? null };
    });
    return { drills, due: drills.filter((d) => d.due).length, waiting: 3 };
  }

  async drillStart(start: DrillStart): Promise<PlayState> {
    await this.gate('drillStart', `drillStart:${String(start.game_id)}:${start.assist ?? ''}:${start.clock ?? ''}`);
    if (this.live) {
      throw new ApiFailure({ code: 'game_in_progress', message: 'Finish, save or discard the game you are playing first.' });
    }
    const found = FAKE_DRILLS.find((d) => d.game_id === start.game_id && d.ply === start.ply);
    if (!found) {
      throw new ApiFailure({ code: 'no_drill', message: 'That game has no analysed endgame at that move.' });
    }
    const control = start.clock ?? 'unlimited';
    const ms = this.options.clockStartMs ?? Number(control.split('+')[0]) * 1000;
    const first = drillSample(found.game_id, []);
    const live: FakeGame = {
      start_fen: first?.fen ?? found.fen,
      pace: false,
      fen: first?.fen ?? found.fen,
      my_color: found.color === 'black' ? 'black' : 'white',
      level: 16,
      played_with: null,
      bot: null,
      moves: [],
      ended: null,
      problem: null,
      last: null,
      assist: start.assist ?? 'none',
      custom: start.custom,
      hints: 0,
      undos: 0,
      hintFor: null,
      insight: null,
      clock: control === 'unlimited' ? null : { control, white_ms: ms, black_ms: ms, since: Date.now() },
      book: null,
      left: null,
      leftAt: null,
      // a drill already tried is not due: this run moves no date
      drill: { game_id: found.game_id, ply: found.ply, practice: this.drillTries.has(found.game_id) },
    };
    this.live = live;
    return playStateOf(live);
  }

  async bookLines(text: string): Promise<BookLineView[]> {
    await this.gate('bookLines', `bookLines:${text}`);
    const words = text.toLowerCase().split(/\s+/).filter((w) => w !== '');
    return words.length === 0 ? [] : FAKE_BOOK.filter((l) => words.every((w) => l.name.toLowerCase().includes(w)));
  }

  async bookOpenings(): Promise<OwnOpeningView[]> {
    await this.gate('bookOpenings', 'bookOpenings');
    return [
      { color: 'white', name: "King's Pawn Game", games: 16, line: 'e2e4' },
      { color: 'black', name: 'Scandinavian Defense', games: 24, line: 'e2e4 d7d5' },
    ];
  }

  async playPause(): Promise<PlayState> {
    await this.gate('playPause', 'playPause');
    const game = this.live;
    if (!game?.clock) {
      throw new ApiFailure({ code: 'untimed', message: 'This game has no clock to pause.' });
    }
    settleClock(game);
    game.clock.since = null;
    return playStateOf(game);
  }

  async playResume(): Promise<PlayState> {
    await this.gate('playResume', 'playResume');
    const game = this.live;
    if (!game?.clock) {
      throw new ApiFailure({ code: 'untimed', message: 'This game has no clock to pause.' });
    }
    game.clock.since ??= Date.now();
    return playStateOf(game);
  }

  async playState(): Promise<PlayState | null> {
    await this.gate('playState', 'playState');
    if (this.live) {
      settleClock(this.live);
    }
    return this.live ? playStateOf(this.live) : null;
  }

  async playSuggestion(): Promise<PlaySuggestion> {
    await this.gate('playSuggestion', 'playSuggestion');
    const own = this.ownProfile || this.options.human?.own === true;
    return { level: 18, label: 'Mid', levels: levelChoices(own, this.profileGames()), rating: null, next_after_wins: null, next_label: null, assist: this.lastAssist, custom: this.lastCustom, clock: this.lastClock, records: recordsOf(this.engineResults), ...this.options.playSuggestion };
  }

  /** The games a profile of the chosen engine is made from (the Settings switch, Step 10as). */
  private profileGames(): number {
    return this.settings.human_engine === '10aj' ? 50 : 100;
  }

  async humanStatus(): Promise<HumanStatus> {
    await this.gate('humanStatus', 'humanStatus');
    if (this.remade !== null && this.remade.done < this.remade.total) {
      this.remade.done += 1;
      if (this.remade.done === this.remade.total) {
        this.ownProfile = true;
        this.bots.add(this.remade.speed);
      }
    }
    const own = this.ownProfile;
    const running = this.remade !== null && this.remade.done < this.remade.total;
    const finished = this.remade !== null && !running;
    const needed = this.profileGames();
    const aj = this.settings.human_engine === '10aj';
    const words = botWords(this.bots);
    return {
      own,
      bots: aj ? [] : words.bots,
      plays: aj ? [] : words.plays,
      note: aj
        ? own
          ? `Easy, Mid and Best play like the opponents in your last ${String(needed)} analysed games (profile made 2026-12-02).`
          : `Easy, Mid and Best use the profile that ships with the app. Press Remake to make yours from your last ${String(needed)} analysed games.`
        : // both bots name the rating band they learned from (Steps 10ay, 10bp)
          this.settings.human_engine === 'one-pick-habits'
          ? 'Natural learned from Lichess players rated 600-700.'
          : this.settings.human_engine === 'one-pick-habits-plain'
            ? 'Unpredictable learned from Lichess players rated 600-700.'
            : '',
      games: needed + 10,
      needed,
      outdated: false,
      can_remake: true,
      remake: {
        state: running ? 'running' : finished ? 'done' : 'idle',
        done: this.remade?.done ?? 0,
        total: this.remade?.total ?? 0,
        searched: this.remade?.done ?? 0,
        message: finished ? `Your ${aj ? 'profile' : botName(this.remade?.speed ?? 'mixed')} is made: 3 positions, 3 searched now.` : null,
        speed: this.remade?.speed ?? null,
      },
      ...this.options.human,
    };
  }

  async humanRemake(speed: string): Promise<void> {
    await this.gate('humanRemake', `humanRemake:${speed}`);
    this.remade = { done: 0, total: 3, speed };
  }

  async playNew(start: PlayStart): Promise<PlayState> {
    await this.gate('playNew', `playNew:${start.color}:${start.level}:${start.fen ?? ''}${start.assist ? `:${start.assist}:${start.custom.join(',')}` : ''}`);
    if (this.live && !this.live.drill) {
      throw new ApiFailure({ code: 'game_in_progress', message: 'Finish, save or discard the game you are playing first.' });
    }
    if (!levelChoices(false).some((l) => l.level === start.level)) {
      throw new ApiFailure({ code: 'bad_level', message: "The level must be Easy, Mid, Best or one of Stockfish's." });
    }
    const fen = start.fen ?? START_FEN;
    const game: FakeGame = {
      start_fen: fen,
      fen,
      my_color: start.color === 'black' ? 'black' : 'white',
      level: start.level,
      played_with: playedWith(start.level, this.settings.human_engine),
      bot: playedWith(start.level, this.settings.human_engine) === null ? null : gameBot(this.bots, start.clock ?? this.lastClock),
      pace: start.pace ?? false,
      moves: [],
      ended: null,
      problem: null,
      last: null,
      assist: start.assist ?? this.lastAssist,
      custom: start.custom,
      hints: 0,
      undos: 0,
      hintFor: null,
      insight: null,
      clock: null,
      book: start.book_line,
      left: null,
      leftAt: null,
      drill: null,
      from: await this.linkOf(start),
    };
    if (start.book_line !== null && !FAKE_BOOK.some((l) => l.id === start.book_line)) {
      throw new ApiFailure({ code: 'bad_line', message: 'The book has no line with those moves.' });
    }
    const control = start.clock ?? this.lastClock;
    this.lastClock = control;
    // on with a clock, off without one, unless he said
    game.pace = start.pace ?? control !== 'unlimited';
    if (control !== 'unlimited') {
      const ms = this.options.clockStartMs ?? Number(control.split('+')[0]) * 1000;
      game.clock = { control, white_ms: ms, black_ms: ms, since: Date.now() };
    }
    this.lastAssist = game.assist;
    if (game.assist === 'custom') {
      this.lastCustom = start.custom;
    }
    this.live = game;
    engineReply(game);
    return playStateOf(game);
  }

  async playMove(uci: string): Promise<PlayState> {
    await this.gate('playMove', `playMove:${uci}`);
    const game = this.live;
    if (!game) {
      throw new ApiFailure({ code: 'no_game', message: 'There is no game in progress.' });
    }
    settleClock(game);
    if (game.ended) {
      throw new ApiFailure({ code: 'game_over', message: 'The game is over.' });
    }
    if (game.clock && game.clock.since === null) {
      throw new ApiFailure({ code: 'paused', message: 'The game is paused. Resume it first.' });
    }
    // a drill goes on as the real app played it
    const drilled = game.drill ? drillReply(game.drill.game_id, game.moves, uci) : null;
    if (drilled) {
      let before = game.start_fen;
      game.moves = drilled.moves.map((m) => {
        const move = { uci: m.uci, san: m.san, before };
        before = m.fen_after;
        return move;
      });
      game.fen = drilled.fen;
      game.last = drilled.last_engine_move;
      game.ended = drilled.ended;
      if (game.drill && drilled.ended) {
        const tried = this.drillTries.get(game.drill.game_id);
        const won = drilled.ended.you === 'won';
        this.drillTries.set(game.drill.game_id, { tries: (tried?.tries ?? 0) + 1, converted: (tried?.converted ?? 0) + (won ? 1 : 0), due_on: FAKE_DRILL_BACK, last_at: Math.floor(Date.now() / 1000), solved: won });
      }
      return playStateOf(game);
    }
    const step = exploreStepOf(game.fen, uci);
    if (!step || !reviewLegal(game.fen).some((m) => m.uci === uci)) {
      throw new ApiFailure({ code: 'illegal_move', message: `${uci} is not a legal move here.` });
    }
    // a move the fake book does not list at this position is leaving it
    const book = game.book === null ? undefined : FAKE_BOOK_MOVES[game.fen.split(' ').slice(0, 2).join(' ')];
    if (book && !book.some((m) => m.san === step.san) && game.left === null) {
      game.left = `You left the book here: book moves were ${book.map((m) => m.san).join(', ')}.`;
      game.leftAt = game.moves.length + 1;
    }
    game.moves.push({ uci, san: step.san, before: game.fen });
    game.fen = step.fen;
    game.problem = null;
    game.last = null;
    if (this.options.thinkMs) {
      await new Promise((resolve) => window.setTimeout(resolve, this.options.thinkMs));
    }
    engineReply(game);
    return playStateOf(game);
  }

  async playEngineMove(): Promise<PlayState> {
    await this.gate('playEngineMove', 'playEngineMove');
    const game = this.live;
    if (!game) {
      throw new ApiFailure({ code: 'no_game', message: 'There is no game in progress.' });
    }
    engineReply(game);
    return playStateOf(game);
  }

  /** The game in progress, refusing a helper its level leaves out, as the backend does. */
  private helped(helper: string): FakeGame {
    const game = this.live;
    if (!game) {
      throw new ApiFailure({ code: 'no_game', message: 'There is no game in progress.' });
    }
    if (!allows(game, helper)) {
      throw new ApiFailure({ code: 'helper_off', message: `${helper} is not part of this game's assist level.` });
    }
    return game;
  }

  async playSetAssist(assist: string, custom: string[]): Promise<PlayState> {
    await this.gate('playSetAssist', `playSetAssist:${assist}:${custom.join(',')}`);
    const game = this.live;
    if (!game) {
      throw new ApiFailure({ code: 'no_game', message: 'There is no game in progress.' });
    }
    if (hasMoved(game)) {
      throw new ApiFailure({ code: 'level_fixed', message: 'The assist level is fixed once you have made a move.' });
    }
    game.assist = assist;
    game.custom = custom;
    return playStateOf(game);
  }

  async playSetPace(on: boolean): Promise<PlayState> {
    await this.gate('playSetPace', `playSetPace:${String(on)}`);
    const game = this.live;
    if (!game) {
      throw new ApiFailure({ code: 'no_game', message: 'There is no game in progress.' });
    }
    if (game.played_with === null || game.drill) {
      throw new ApiFailure({ code: 'pace_not_here', message: 'Only Easy, Mid and Best have a pace: Stockfish answers as soon as it has a move.' });
    }
    game.pace = on;
    return playStateOf(game);
  }

  async playUndo(): Promise<PlayState> {
    await this.gate('playUndo', 'playUndo');
    const game = this.helped('undo');
    if (game.ended) {
      throw new ApiFailure({ code: 'game_over', message: 'The game is over.' });
    }
    const mine = game.moves.map((m) => (m.before.split(' ')[1] !== 'b') === (game.my_color === 'white')).lastIndexOf(true);
    if (mine < 0) {
      throw new ApiFailure({ code: 'nothing_to_undo', message: 'There is no move of yours to take back.' });
    }
    game.fen = game.moves[mine]?.before ?? game.fen;
    game.moves = game.moves.slice(0, mine);
    game.undos += 1;
    game.last = null;
    game.problem = null;
    return playStateOf(game);
  }

  async drillBack(): Promise<PlayState> {
    await this.gate('drillBack', 'drillBack');
    const game = this.helped('undo');
    if (!game.drill || !drillSample(game.drill.game_id, game.moves)?.drill?.slip) {
      throw new ApiFailure({ code: 'no_slip', message: 'There is no move to try again.' });
    }
    return this.playUndo();
  }

  async playCard(): Promise<PlayState> {
    await this.gate('playCard', 'playCard');
    const game = this.helped(this.live && allows(this.live, 'eval_bar') ? 'eval_bar' : 'card');
    const mine = playStateOf(game).moves.filter((m) => !m.engine).at(-1);
    const real = game.drill ? drillSample(game.drill.game_id, game.moves) : null;
    if (real?.eval) {
      game.insight = { moves: game.moves.length, eval: real.eval, card: real.card };
      return playStateOf(game);
    }
    game.insight = {
      moves: game.moves.length,
      eval: { ply: game.moves.length, white_chance: 52, hover: '+0.20 (White’s view)', score: '+0.2' },
      card: mine ? { number: mine.number, san: mine.san, grade: 'excellent', words: 'The best move keeps 52%, this one 50% (-1.5).', fact: this.options.said?.map((s) => s.text).join(' ') ?? null, said: this.options.said ?? [] } : null,
    };
    return playStateOf(game);
  }

  async playHint(): Promise<PlayHint> {
    await this.gate('playHint', 'playHint');
    const game = this.helped('hint');
    const move = reviewLegal(game.fen)[0];
    if (!move) {
      throw new ApiFailure({ code: 'no_hint', message: 'The engine found no move.' });
    }
    const second = game.hintFor === game.fen;
    if (!second) {
      game.hintFor = game.fen;
      game.hints += 1;
    }
    return { from: move.uci.slice(0, 2), to: second ? move.uci.slice(2, 4) : null, hints: game.hints };
  }

  /** From the next state on, his king is in check. */
  putInCheck(): void {
    if (this.live) {
      this.live.checked = true;
    }
  }

  async playThreats(): Promise<PlayThreat | null> {
    await this.gate('playThreats', 'playThreats');
    this.helped('threats');
    return this.options.threat === undefined ? { from: 'g8', to: 'f6' } : this.options.threat;
  }

  /** Each look at a running download finds it further on. */
  async tablebaseStatus(): Promise<TablebaseStatus> {
    await this.gate('tablebaseStatus', 'tablebaseStatus');
    const now = this.tables;
    if (now.downloading) {
      const files = Math.min(now.files + (this.options.tablebaseSlow ? 1 : 80), 145);
      this.tables = this.options.tablebaseError
        ? { ...now, downloading: false, error: this.options.tablebaseError }
        : fakeTables(files, files < 145);
    }
    return { ...this.tables };
  }

  async tablebaseDownload(): Promise<TablebaseStatus> {
    await this.gate('tablebaseDownload', 'tablebaseDownload');
    this.tables = fakeTables(this.tables.files, true);
    return { ...this.tables };
  }

  async tablebaseCancel(): Promise<TablebaseStatus> {
    await this.gate('tablebaseCancel', 'tablebaseCancel');
    this.tables = fakeTables(Math.max(this.tables.files, 1), false);
    return { ...this.tables };
  }

  async tablebaseRemove(): Promise<TablebaseStatus> {
    await this.gate('tablebaseRemove', 'tablebaseRemove');
    this.tables = fakeTables(0, false);
    return { ...this.tables };
  }

  async squareControl(fen: string, side: 'white' | 'black'): Promise<SquareControl> {
    await this.gate('squareControl', `squareControl:${fen.split(' ')[0] ?? ''}:${side}`);
    refuseAtLive(this.live, 'control', fen);
    return sampleSquareControl(fen, side);
  }

  async playResign(): Promise<PlayState> {
    await this.gate('playResign', 'playResign');
    const game = this.live;
    if (!game) {
      throw new ApiFailure({ code: 'no_game', message: 'There is no game in progress.' });
    }
    settleClock(game);
    game.ended = { by: 'Resignation', result: game.my_color === 'white' ? '0-1' : '1-0', you: 'lost' };
    if (game.clock) {
      game.clock.since = null;
    }
    if (game.drill) {
      const tried = this.drillTries.get(game.drill.game_id);
      this.drillTries.set(game.drill.game_id, { tries: (tried?.tries ?? 0) + 1, converted: tried?.converted ?? 0, due_on: FAKE_DRILL_BACK, last_at: Math.floor(Date.now() / 1000), solved: false });
    }
    return playStateOf(game);
  }

  async playSave(): Promise<number> {
    await this.gate('playSave', 'playSave');
    const game = this.live;
    if (!game) {
      throw new ApiFailure({ code: 'no_game', message: 'There is no game to save.' });
    }
    if (game.drill) {
      throw new ApiFailure({ code: 'drill_not_saved', message: 'A drill is not saved as a game: it is kept with your drills.' });
    }
    if (!game.ended) {
      throw new ApiFailure({ code: 'game_not_over', message: 'Finish the game first, or discard it.' });
    }
    const id = 3000 + this.engineGames.length;
    const card = engineCardOf(id, game);
    if (game.from) {
      this.links.set(id, game.from);
      const at = game.from.move_number === 0 ? 'the start' : `move ${String(game.from.move_number)}`;
      card.from = `from ${game.from.game}, ${at}`;
    }
    this.engineGames.unshift(card);
    this.engineResults.unshift({ level: game.level, outcome: outcomeOf(game), at: card.played_at });
    this.live = null;
    return id;
  }

  async playDiscard(): Promise<void> {
    await this.gate('playDiscard', 'playDiscard');
    this.live = null;
  }

  /** The look each hint and solution was asked for (Step 10ap; a test reads them). */
  readonly askedLooks: Array<string | undefined> = [];

  /** The windows asked for, in order (a test reads them). */
  readonly explored: ExploreStart[] = [];

  async openExplore(start: ExploreStart): Promise<void> {
    refuseAtLive(this.live, 'map', start.fen);
    await this.gate('openExplore', 'openExplore');
    this.explored.push(start);
  }

  async listPuzzles(): Promise<PuzzleList> {
    await this.gate('listPuzzles', 'listPuzzles');
    const rows = [...this.puzzles.values()]
      .sort((a, b) => a.due.localeCompare(b.due) || a.fixture.id - b.fixture.id)
      .map((s) => puzzleSummary(s.fixture, s.due, s.tried, s.solved, s.tries));
    const open = rows.filter((r) => r.tried && r.due_today);
    const fresh = rows.filter((r) => !r.tried);
    const newOnes = fresh.filter((r) => r.kind === 'mistake');
    const missed = fresh.filter((r) => r.kind === 'missed_win');
    const punish = fresh.filter((r) => r.kind === 'punish');
    const order = [...open.map((r) => r.id)];
    for (let i = 0; i < Math.max(newOnes.length, missed.length, punish.length); i += 1) {
      for (const row of [newOnes[i], missed[i], punish[i]]) {
        if (row) order.push(row.id);
      }
    }
    return {
      today: FAKE_TODAY,
      puzzles: rows,
      reviews_due: open,
      new_puzzles: newOnes,
      missed_wins: missed,
      punish,
      later: rows.filter((r) => r.tried && !r.due_today).length,
      order,
      streak: this.options.streak ?? 0,
      endgames_due: this.options.endgamesDue ?? 0,
      filters: puzzleChips(rows),
      numbers: {
        total: rows.length,
        solved: rows.filter((r) => r.ever_solved).length,
        first_try_percent: this.options.firstTry ?? null,
      },
      reasons: puzzleReasons(rows),
    };
  }

  async getPuzzle(id: number): Promise<PuzzleView> {
    await this.gate('getPuzzle', `getPuzzle:${id}`);
    const s = this.puzzle(id);
    return {
      id,
      game_id: s.fixture.game_id,
      ply: s.fixture.ply,
      fen: s.fixture.fen,
      side: s.fixture.side ?? 'White',
      move_text: `${Math.floor(s.fixture.ply / 2) + 1}.`,
      misses: s.misses,
      misses_allowed: 3,
      due: s.due,
      due_today: s.due <= FAKE_TODAY,
      story: s.fixture.story,
      solver_moves: s.fixture.then ? 2 : 1,
      kind: s.fixture.kind ?? 'mistake',
      look: s.fixture.look ?? 'as_played',
      last_move: s.fixture.last_move ?? null,
      goal: s.fixture.goal ?? 'Hold the balance',
    };
  }

  async puzzleHint(id: number, step: number, look?: string): Promise<PuzzleHint> {
    await this.gate('puzzleHint', `puzzleHint:${id}:${step}`);
    this.askedLooks.push(look);
    const f = this.puzzle(id).fixture;
    return { from: (step === 1 && f.then ? f.then.second_uci : f.best_uci).slice(0, 2) };
  }

  async puzzleSolution(id: number, look?: string): Promise<PuzzleSolution> {
    await this.gate('puzzleSolution', `puzzleSolution:${id}`);
    this.askedLooks.push(look);
    const f = this.puzzle(id).fixture;
    return { best_san: f.best_san, best_uci: f.best_uci, line_san: f.line_san, themes: themeWords(f) };
  }

  /** The practice answers given, in order (Step 10aq): `id:theme:solved`. */
  readonly practiceAnswers: string[] = [];

  async practiceHub(): Promise<PracticeHub> {
    await this.gate('practiceHub', 'practiceHub');
    return {
      themes: PRACTICE_THEMES.map((t) => ({
        key: t.key,
        label: t.label,
        bands: PRACTICE_BANDS.map((label, i) => ({
          label,
          solved: this.practiceAnswers.filter((a) => a.endsWith(`:${t.key}:true`) && i === 0).length,
          total: PRACTICE_PER_BAND,
          current: i === 0,
        })),
      })),
    };
  }

  async practiceNext(theme: string): Promise<string> {
    await this.gate('practiceNext', `practiceNext:${theme}`);
    const done = this.practiceAnswers.length;
    return PRACTICE_IDS[done % PRACTICE_IDS.length] ?? 'none';
  }

  async getPracticePuzzle(id: string, theme: string): Promise<PracticeView> {
    await this.gate('getPracticePuzzle', `getPracticePuzzle:${id}:${theme}`);
    const t = PRACTICE_THEMES.find((x) => x.key === theme);
    if (!t || !PRACTICE_IDS.includes(id)) {
      throw new ApiFailure({ code: 'puzzle_not_found', message: 'That practice puzzle does not exist.' });
    }
    return {
      id,
      theme,
      theme_label: t.label,
      band: PRACTICE_BANDS[0] ?? '',
      fen: PUZZLES[0]?.fen ?? START_FEN,
      side: 'White',
      story: `From the Lichess puzzle database, puzzle ${id}.`,
      solver_moves: 1,
      misses_allowed: 3,
      last_move: PUZZLES[0]?.last_move ?? null,
      goal: 'Get a clear advantage',
      recent: this.practiceAnswers.filter((a) => a.split(':')[1] === theme).slice(-10).map((a) => a.endsWith(':true')),
    };
  }

  async practiceHint(id: string, step: number): Promise<PuzzleHint> {
    await this.gate('practiceHint', `practiceHint:${id}:${step}`);
    return { from: 'd2' };
  }

  async practiceSolution(id: string): Promise<PuzzleSolution> {
    await this.gate('practiceSolution', `practiceSolution:${id}`);
    return { best_san: 'd4', best_uci: 'd2d4', line_san: ['d4'], themes: [] };
  }

  async answerPractice(id: string, theme: string, move: string, step: number, misses: number): Promise<PuzzleAnswer> {
    await this.gate('answerPractice', `answerPractice:${id}:${theme}:${move}:${step}`);
    const typed = move.trim().toLowerCase();
    const legal = PUZZLES[0]?.legal ?? [];
    const chosen = legal.find((m) => m.uci === typed || m.san.replace(/[+#]/g, '').toLowerCase() === typed);
    if (!chosen) {
      throw new ApiFailure({
        code: 'illegal_move',
        message: `"${move}" is not a legal move here. That was not counted as an answer.`,
      });
    }
    const right = chosen.uci === 'd2d4';
    const finished = right || misses + 1 >= 3;
    const again = finished && this.practiceAnswers.some((a) => a.startsWith(`${id}:${theme}:`));
    if (finished && !again) {
      this.practiceAnswers.push(`${id}:${theme}:${String(right)}`);
    }
    return {
      verdict: right ? 'best' : 'wrong',
      solved: right,
      finished,
      scheduled: false,
      misses: right ? misses : misses + 1,
      misses_allowed: 3,
      best_san: 'd4',
      message: (right
        ? 'Correct. d4 is the move.'
        : finished
          ? 'Not this time. The move was d4. Another puzzle of this theme is next.'
          : `Not quite: ${chosen.san} is not the move. Try again, or ask for a hint.`) + (again ? ' Practice: it was counted the first time.' : ''),
      next_due: null,
      step,
      themes: [],
      reply_uci: null,
      next_fen: null,
      try_id: null,
    };
  }

  async moreLikeThis(id: number): Promise<PracticeLink | null> {
    await this.gate('moreLikeThis', `moreLikeThis:${id}`);
    const f = this.puzzle(id).fixture;
    const key = (f.themes ?? []).find((t) => PRACTICE_THEMES.some((p) => p.key === t));
    const t = PRACTICE_THEMES.find((p) => p.key === key);
    return t ? { theme: t.key, label: t.label } : null;
  }

  async answerPuzzle(id: number, move: string, step: number, _look?: string, tryId?: number | null): Promise<PuzzleAnswer> {
    await this.gate('answerPuzzle', `answerPuzzle:${id}:${move}:${step}`);
    const s = this.puzzle(id);
    const f = s.fixture;
    const second = step === 1 && f.then !== undefined;
    const legal = second ? (f.then?.legal ?? []) : f.legal;
    const lineUci = second ? (f.then?.second_uci ?? f.best_uci) : f.best_uci;
    const lineSan = second ? (f.then?.second_san ?? f.best_san) : f.best_san;
    const typed = move.trim().toLowerCase();
    const chosen = legal.find(
      (m) => m.uci === typed || m.san.replace(/[+#]/g, '').toLowerCase() === typed.replace(/[+#]/g, ''),
    );
    if (!chosen) {
      throw new ApiFailure({
        code: 'illegal_move',
        message: `"${move}" is not a legal move here. That was not counted as an answer.`,
      });
    }
    const right = chosen.uci === lineUci;
    const due = s.due <= FAKE_TODAY;
    if (right && f.then && step === 0) {
      // right, and the puzzle goes on: the app replies, the schedule waits
      return {
        verdict: 'best',
        solved: true,
        finished: false,
        scheduled: false,
        misses: s.misses,
        misses_allowed: 3,
        best_san: lineSan,
        message: `Correct. ${chosen.san} keeps the win, and the reply is ${f.then.reply_san}. Your move again.`,
        next_due: null,
        step: 1,
        themes: [],
        reply_uci: f.then.reply_uci,
        next_fen: f.then.fen,
        try_id: tryId ?? null,
      };
    }
    if (right) {
      const row = this.keepTry(s, tryId, true);
      s.tried = true;
      s.solved = true;
      if (due) {
        s.due = '2026-11-18';
      }
      return {
        verdict: 'best',
        solved: true,
        finished: true,
        scheduled: due,
        misses: s.misses,
        misses_allowed: 3,
        best_san: lineSan,
        message: `Correct. ${lineSan} is the best move.`,
        next_due: due ? '2026-11-18' : null,
        step,
        themes: themeWords(f),
        reply_uci: null,
        next_fen: null,
        try_id: row,
      };
    }
    const row = this.keepTry(s, tryId, false);
    // a puzzle that is not due is practice: a wrong move is judged, and nothing is counted
    if (due) {
      s.misses += 1;
    }
    const out = s.misses >= 3;
    if (out) {
      s.tried = true;
      s.solved = false;
      s.due = '2026-11-18';
    }
    return {
      verdict: 'wrong',
      solved: false,
      finished: out,
      scheduled: out,
      misses: s.misses,
      misses_allowed: 3,
      best_san: lineSan,
      message: out
        ? `Not this time. ${chosen.san} loses ground. The best move was ${lineSan}. This puzzle comes back soon.`
        : `Not quite: ${chosen.san} loses ground. Try again, or ask for a hint.`,
      next_due: out ? '2026-11-18' : null,
      step,
      themes: out ? themeWords(f) : [],
      reply_uci: null,
      next_fen: null,
      try_id: row,
    };
  }

  async openingsReport(): Promise<OpeningRow[]> {
    await this.gate('openingsReport', 'openingsReport');
    return this.options.openings ?? [];
  }

  async openingFamilies(): Promise<OpeningFamilies> {
    await this.gate('openingFamilies', 'openingFamilies');
    return this.options.families ?? { white: [], black: [], all: BOOK_OPENINGS, counted: BOOK_COUNTED };
  }

  async openingTree(family: string, side: string): Promise<OpeningTree> {
    await this.gate('openingTree', 'openingTree');
    const found = this.options.trees?.[`${side}|${family}`];
    return found ?? { family, side, games: 0, wins: 0, draws: 0, losses: 0, score: null, search: '', children: [] };
  }

  async openingPage(family: string, side: string): Promise<OpeningPage> {
    await this.gate('openingPage', `openingPage:${side}|${family}`);
    const found = this.options.pages?.[`${side}|${family}`] ?? BOOK_PAGES[`${side}|${family}`];
    return (
      found ?? { family, side, line: [], games: 0, wins: 0, draws: 0, losses: 0, score: null, avg_loss: null, word: null, cp: null, their_slip: false, best: null, worst: null, variations: [], never: [], chooser: null, one_in: null, at_level: false, reply: null, answers: null, idea: null }
    );
  }

  async openingFind(text: string, side: string): Promise<OpeningHit[]> {
    await this.gate('openingFind', `openingFind:${side}|${text}`);
    const q = text.trim().toLowerCase();
    return q === '' ? [] : (this.options.hits ?? []).filter((h) => `${h.family} ${h.variation ?? ''}`.toLowerCase().includes(q));
  }

  /** The sample drill line's schedule: the day it comes back once a run has been answered. */
  private drillDue: string | null = null;
  /** The runs answered so far, for a test to read. */
  readonly drillAnswers: { id: string; misses: number }[] = [];

  private drillRow(): DrillLineRow {
    return { ...DRILL_ROW, due: this.drillDue === null || this.drillDue <= FAKE_TODAY, due_on: this.drillDue };
  }

  async drillLines(): Promise<DrillLines> {
    await this.gate('drillLines', 'drillLines');
    if (this.options.drills === undefined) {
      return { due: [], later: [] };
    }
    const row = this.drillRow();
    return row.due ? { due: [row], later: [] } : { due: [], later: [row] };
  }

  async drillLine(id: string): Promise<DrillLineView> {
    await this.gate('drillLine', `drillLine:${id}`);
    if (this.options.drills === undefined || id !== DRILL_ID) {
      throw new ApiFailure({ code: 'no_such_line', message: 'That line is no longer one of your habits. Open your openings list again.' });
    }
    const row = this.drillRow();
    const done = this.drillAnswers.length;
    return { ...DRILL_VIEW, practice: !row.due, due_on: this.drillDue, done, last_done: done === 0 ? null : '2026-11-17' };
  }

  async answerDrill(id: string, misses: number): Promise<DrillAnswer> {
    await this.gate('answerDrill', `answerDrill:${id}:${String(misses)}`);
    this.drillAnswers.push({ id, misses });
    const quality = misses === 0 ? 5 : misses >= 3 ? 1 : 3;
    const row = this.drillRow();
    if (!row.due) {
      return { quality, practice: true, next_due: this.drillDue ?? '' };
    }
    this.drillDue = '2026-11-18';
    return { quality, practice: false, next_due: this.drillDue };
  }

  /** The lessons learned so far: the day each comes back, and how often it was done. */
  private readonly learned = new Map<string, { due_on: string; done: number }>();
  /** The runs from memory that were saved, for a test to read. */
  readonly lessonRuns: { id: string; misses: number }[] = [];

  async lessons(): Promise<LessonRow[]> {
    await this.gate('lessons', 'lessons');
    return this.lessonRows();
  }

  private lessonRows(): LessonRow[] {
    return [...this.learned].map(([id, l]) => {
      const { family, variation, side } = LESSONS[id] ?? { family: '', variation: null, side: '' };
      return { id, family, variation, side, due: l.due_on <= FAKE_TODAY, due_on: l.due_on };
    });
  }

  async lesson(id: string): Promise<LessonView> {
    await this.gate('lesson', `lesson:${id}`);
    const view = LESSONS[id];
    if (view === undefined) {
      throw new ApiFailure({ code: 'no_such_lesson', message: 'The book has no opening with that name. Open your openings list again.' });
    }
    const l = this.learned.get(id);
    return l ? { ...view, done: l.done, last_done: '2026-11-14', due: l.due_on <= FAKE_TODAY, due_on: l.due_on } : view;
  }

  async finishLesson(id: string, misses: number): Promise<DrillAnswer> {
    await this.gate('finishLesson', `finishLesson:${id}:${String(misses)}`);
    this.lessonRuns.push({ id, misses });
    const quality = misses === 0 ? 5 : misses >= 3 ? 1 : 3;
    const l = this.learned.get(id);
    if (l && l.due_on > FAKE_TODAY) {
      return { quality, practice: true, next_due: l.due_on };
    }
    this.learned.set(id, { due_on: '2026-11-18', done: (l?.done ?? 0) + 1 });
    return { quality, practice: false, next_due: '2026-11-18' };
  }

  /** The games whose review was opened, as `markReviewed` was told (Step 10t). */
  reviewedGames: number[] = [];

  async todayPage(): Promise<TodayPage> {
    await this.gate('todayPage', 'todayPage');
    if (this.options.today === 'one') {
      return { ...sampleToday(false), steps: [], new_puzzles: { key: '', line: '', ids: [1], done: 0, goal: '' } };
    }
    if (this.options.today) {
      return withLessons(sampleToday(this.reviewedGames.length > 0), this.lessonRows().filter((l) => l.due));
    }
    return emptyToday();
  }

  async markReviewed(game: number): Promise<void> {
    await this.gate('markReviewed', `markReviewed:${game}`);
    if (!this.reviewedGames.includes(game)) {
      this.reviewedGames.push(game);
    }
  }

  async progressPage(all: boolean): Promise<ProgressPage> {
    await this.gate('progressPage', `progressPage:${all ? 'all' : 'last100'}`);
    const due = [...this.puzzles.values()].filter((p) => p.due <= FAKE_TODAY).length;
    const pile = this.settings.progress_window;
    if (this.options.progress) {
      const analysed = this.options.progressGames ?? 150;
      if (analysed === 0) {
        return emptyProgress(this.games.length, 0, due, pile);
      }
      // the speeds of his games and the one counted, as the backend chooses it (Step 10bi)
      const speeds = fakeSpeeds(analysed);
      const chosen = this.settings.progress_speed;
      const speed = chosen === 'all' ? 'all' : (speeds.find((s) => s.key === chosen)?.key ?? [...speeds].sort((a, b) => b.games - a.games)[0]?.key ?? 'all');
      const counted = speed === 'all' ? analysed : (speeds.find((s) => s.key === speed)?.games ?? 0);
      const short = counted < 2 * pile;
      const sample = sampleProgress(all, pile, counted);
      const page = {
        ...sample,
        // the rating line is the chosen speed's, as in the backend
        ...(sample.chart && speed !== 'all' ? { chart: { ...sample.chart, speed } } : {}),
        speeds,
        speed,
        ...(short
          ? { bars: [], arrows: [], bars_note: `The bars compare your last ${String(pile)} games with the ${String(pile)} before: ${String(counted)} analysed so far, ${String(2 * pile - counted)} more needed.` }
          : {}),
      };
      // 'steady': nothing changed more than luck allows, so no row has an arrow (Step 10ba)
      return this.options.progress === 'steady' ? { ...page, bars: page.bars.map((b) => ({ ...b, trend: 'same' })) } : page;
    }
    return emptyProgress(this.games.length, this.analysedGames.size, due, pile);
  }

  async dashboard(): Promise<Dashboard> {
    await this.gate('dashboard', 'dashboard');
    if (this.options.dashboard) {
      return this.options.dashboard;
    }
    const due = [...this.puzzles.values()].filter((p) => p.due <= FAKE_TODAY).length;
    return {
      games_total: this.games.length,
      games_analysed: this.analysedGames.size,
      mistakes_per_game: [],
      puzzle_accuracy: null,
      puzzles_tried: 0,
      reviews_due: due,
      weakest_opening: null,
    };
  }

  async importGames(onProgress: (progress: ImportProgress) => void): Promise<ImportSummary> {
    await this.gate('importGames', 'importGames');
    const events = this.options.importEvents ?? defaultImportEvents();
    const limit = this.options.holdAfter ?? events.length;
    for (const [index, event] of events.entries()) {
      if (index >= limit) {
        await NEVER;
      }
      if (this.options.stepMs) {
        await new Promise((resolve) => setTimeout(resolve, this.options.stepMs));
      }
      onProgress(event);
      if (event.kind === 'failed') {
        throw new ApiFailure(event.error);
      }
      if (event.kind === 'finished') {
        if (this.options.gamesAfterImport) {
          this.games = this.options.gamesAfterImport;
        }
        return event.summary;
      }
    }
    return NEVER;
  }
}

interface PuzzleState {
  fixture: PuzzleFixture;
  due: string;
  misses: number;
  tried: boolean;
  solved: boolean;
  /** Every try, oldest first (Step 10bf). */
  tries: FakeTry[];
}

/** One kept try at a fake puzzle. */
interface FakeTry {
  row: number;
  day: string;
  at: number | null;
  solved: boolean;
}

export function emptySettings(): Settings {
  return { lichess_username: '', chesscom_username: '', contact_email: '', engine_depth: 16, move_map_depth: 12, show_legal_moves: true, last_assist: 'full', last_custom: [], last_clock: '1800+0', human_engine: 'one-pick-habits', theme: 'system', analyse_newest: 100, analyse_extra: 0, progress_window: 25, progress_speed: '' };
}

export function savedSettings(): Settings {
  return {
    lichess_username: 'ann_plays',
    chesscom_username: '',
    contact_email: 'ann@example.com',
    engine_depth: 16,
    move_map_depth: 12,
    show_legal_moves: true, last_assist: 'full', last_custom: [], last_clock: '1800+0', human_engine: 'one-pick-habits', theme: 'system', analyse_newest: 100, analyse_extra: 0, progress_window: 25, progress_speed: '',
  };
}

/** `count` games, newest first, alternating colours and results. */
export function sampleGames(count: number): GameSummary[] {
  const results = ['1-0', '0-1', '1/2-1/2'];
  return Array.from({ length: count }, (_, i) => ({
    id: count - i,
    site: i % 2 === 0 ? ('lichess' as const) : ('chesscom' as const),
    played_at: 1_700_000_000 - i * 86_400,
    white: i % 2 === 0 ? 'ann_plays' : 'rival' + i,
    black: i % 2 === 0 ? 'rival' + i : 'ann_plays',
    my_color: i % 2 === 0 ? 'white' : 'black',
    result: results[i % results.length] ?? '*',
    time_control: i % 3 === 0 ? '180+0' : '600+0',
    clock: i % 3 === 0 ? '3+0' : '10+0',
    my_rating: 1500 + i,
    opening_eco: i % 4 === 0 ? null : 'C50',
    opening_family: (count - i) % 4 === 0 ? null : 'Italian Game',
    speed: i % 3 === 0 ? 'blitz' : 'rapid',
    plies: 40 + i,
    study: false,
    engine: false,
  }));
}

/** A few finished positions the sample cards cycle through (piece placement and the rest of the FEN). */
const FINAL_FENS = [
  'r1bqkb1r/pppp1Qpp/2n2n2/4p3/2B1P3/8/PPPP1PPP/RNB1K1NR b KQkq - 0 4',
  '8/8/4k3/8/4K3/8/4P3/8 w - - 0 60',
  '6k1/5ppp/8/8/8/8/5PPP/3R2K1 b - - 1 30',
  'r3k2r/ppp2ppp/2n5/3q4/3P4/2N5/PPP2PPP/R2QK2R w KQkq - 3 14',
];

/** The card of a sample game: opening, ratings and numbers follow its position in the list. */
export function cardOf(g: GameSummary, state: GameCard['state']): GameCard {
  const i = g.id;
  const mine = g.my_color;
  const opening = i % 4 === 0 ? null : 'Italian Game';
  const analysed = state === 'analysed';
  const speed = g.speed === 'blitz' ? 'blitz' : 'rapid';
  return {
    played_with: null,
    from: null,
    starred: false,
    id: g.id,
    site: g.site,
    played_at: g.played_at,
    white: g.white,
    black: g.black,
    my_color: g.my_color,
    result: g.result,
    clock: g.clock,
    speed,
    white_rating: 1500 + i,
    black_rating: 1480 + 3 * i,
    ending: g.result === '1/2-1/2' ? 'Agreement' : i % 3 === 0 ? 'On time' : 'Resignation',
    opening_family: opening,
    opening_eco: g.opening_eco,
    state,
    accuracy: analysed && mine !== null ? 60 + (i * 7) % 38 : null,
    mistakes:
      analysed && mine !== null
        ? { inaccuracies: i % 4, mistakes: i % 3, misses: i % 2, blunders: i % 3 === 0 ? 1 : 0 }
        : null,
    final_fen: FINAL_FENS[i % FINAL_FENS.length] ?? null,
    plies: g.plies,
    study: false,
    engine: false,
    white_accuracy: null,
    black_accuracy: null,
    date_precision: 'day',
    site_url: g.site === 'lichess' ? `https://lichess.org/g${String(i).padStart(7, '0')}` : `https://www.chess.com/game/live/${String(100000 + i)}`,
  };
}

/** "won", "lost" or "drawn" from the user's side; empty when no side is known. */
function describeCardResult(c: Pick<GameCard, 'result' | 'my_color'>): string {
  if (c.result === '1/2-1/2') {
    return 'drawn';
  }
  if (c.my_color === null || c.result === '*') {
    return '';
  }
  return (c.result === '1-0') === (c.my_color === 'white') ? 'won' : 'lost';
}

/** The review header of a study game's card: no side is the user's. */
function studyGameOf(c: GameCard): GameSummary {
  return {
    id: c.id,
    site: c.site,
    played_at: c.played_at,
    white: c.white,
    black: c.black,
    my_color: null,
    result: c.result,
    time_control: '-',
    clock: null,
    my_rating: null,
    opening_eco: c.opening_eco,
    opening_family: c.opening_family,
    speed: c.speed,
    plies: c.plies,
    study: true,
    engine: false,
  };
}


// ---- the fake game against the engine (Step 10k) ----

/** The bots by speed (Step 10bh), as the backend orders and words them; his library has 110 rapid games, 8 blitz and 7 bullet. */
const CLOSEST: Record<string, string[]> = {
  bullet: ['bullet', 'blitz', 'rapid', 'classical'],
  blitz: ['blitz', 'rapid', 'bullet', 'classical'],
  rapid: ['rapid', 'classical', 'blitz', 'bullet'],
  classical: ['classical', 'rapid', 'blitz', 'bullet'],
};
const SPEED_GAMES: Record<string, number> = { bullet: 7, blitz: 8, rapid: 100, classical: 0 };

const capital = (word: string) => word.charAt(0).toUpperCase() + word.slice(1);

function botName(speed: string): string {
  return speed === 'mixed' ? 'all-speeds bot' : `${capital(speed)} bot`;
}

function whoPlays(made: ReadonlySet<string>, speed: string): string | null {
  return [...(CLOSEST[speed] ?? []), 'mixed'].find((s) => made.has(s)) ?? null;
}

function gameBot(made: ReadonlySet<string>, clock: string): string {
  const speed = speedOf(clock);
  const plays = whoPlays(made, speed === 'none' ? 'rapid' : speed);
  return plays === null ? "the app's bot" : botName(plays);
}

function botWords(made: ReadonlySet<string>): Pick<HumanStatus, 'bots' | 'plays'> {
  const whose = (speed: string) => {
    const plays = whoPlays(made, speed);
    return plays === null ? 'the bot that comes with the app' : `your ${botName(plays)}`;
  };
  const from = 'From your last 100 games, 23 Dec 2026';
  const standsIn = (speed: string) => {
    const plays = whoPlays(made, speed);
    return `${plays === null ? "The app's bot" : capital(botName(plays))} plays instead`;
  };
  const speeds = Object.keys(CLOSEST);
  const bots = speeds.map((speed) => {
    const games = SPEED_GAMES[speed] ?? 0;
    const ready = made.has(speed);
    const text = ready ? from : games >= 100 ? 'You have enough games' : `${String(games)} of 100 games`;
    return { speed, name: capital(speed), ready, text, instead: ready ? null : standsIn(speed), button: !ready && games >= 100 ? 'Make it' : null };
  });
  if (made.has('mixed') && !speeds.some((s) => made.has(s))) {
    bots.push({ speed: 'mixed', name: 'All speeds', ready: true, text: from, instead: null, button: null });
  }
  const plays = [...speeds, 'none'].map((clock) => {
    const speed = clock === 'none' ? 'rapid' : clock;
    const games = SPEED_GAMES[speed] ?? 0;
    const why = made.has(speed) ? (clock === 'none' ? ': most of your games are rapid.' : '.') : games >= 100 ? `: your ${botName(speed)} is not made yet.` : `: only ${String(games)} of 100 ${speed} games so far.`;
    return { speed: clock, text: `Plays ${whose(speed)}${why}` };
  });
  return { bots, plays };
}

/** The levels a new game can have, as the backend writes them: Easy, Mid, Best, then Stockfish's eight. */
function levelChoices(own: boolean, count = 100): LevelChoice[] {
  const whose = own ? 'your' : 'the';
  const games = own ? `your last ${String(count)} games` : `the ${String(count)} games the app ships with`;
  const human = (level: number, label: string, who: string): LevelChoice => ({ level, label, about: `Plays like ${whose} ${who} opponents from ${games}.` });
  return [
    human(17, 'Easy', 'weaker'),
    human(18, 'Mid', 'middle'),
    human(19, 'Best', 'stronger'),
    ...[1320, 1500, 1700, 1900, 2100, 2400, 2700, 3190].map((elo, i) => ({ level: i + 9, label: `Stockfish ${String(elo)}`, about: `The engine held to about rating ${String(elo)}.` })),
  ];
}

/** "Mid · One pick" for Easy, Mid and Best, as the backend writes it; null for Stockfish. */
function playedWith(level: number, engine: string): string | null {
  const name = { new: 'New', 'one-pick': 'One pick', 'one-pick-control': 'Unpredictable', 'one-pick-habits': 'Natural', 'one-pick-habits-plain': 'Unpredictable', '10aj': '10aj' }[engine];
  return level >= 17 && level <= 19 && name !== undefined ? `${levelLabel(level)} · ${name}` : null;
}

/** The name of a level, as the backend writes it ("Level 3 (old)" for the ones that are gone). */
function levelLabel(level: number): string {
  return levelChoices(false).find((l) => l.level === level)?.label ?? (level >= 1 && level <= 8 ? `Level ${String(level)} (old)` : `Level ${String(level)}`);
}

/** Where a game was played from (Step 10aw). */
interface FakeLink {
  game_id: number;
  ply: number;
  move_number: number;
  game: string;
  date: string;
  level_label: string;
}

interface FakeGame {
  start_fen: string;
  fen: string;
  my_color: 'white' | 'black';
  level: number;
  /** Easy, Mid and Best: the level and what plays it, as the backend names it (Step 10as). */
  played_with: string | null;
  /** The bot of its clock (Step 10bh). */
  bot: string | null;
  /** The engine's pace (Step 10ax): on takes its time. */
  pace: boolean;
  moves: { uci: string; san: string; before: string }[];
  ended: PlayEnd | null;
  problem: string | null;
  last: string | null;
  assist: string;
  custom: string[];
  hints: number;
  undos: number;
  hintFor: string | null;
  insight: { moves: number; eval: EvalPoint; card: PlayCard | null } | null;
  /** The practised book line's id (its UCI moves) and the "left the book" sentence (Step 10ae). */
  book: string | null;
  left: string | null;
  /** The half-moves played when he left it (Step 10ba). */
  leftAt: number | null;
  /** A test says his king is in check from now on. */
  checked?: boolean;
  /** Set when the game was started from a position of another one (Step 10aw). */
  from?: FakeLink | null;
  /** Set when the live game is an endgame drill (Step 10l). */
  drill: { game_id: number; ply: number; practice: boolean } | null;
  /** The clocks; `since` is when the side to move's time started (`null` while paused). */
  clock: { control: string; white_ms: number; black_ms: number; since: number | null } | null;
}

/** Takes the time off the side to move; a side with none left loses by time. */
function settleClock(game: FakeGame): void {
  const clock = game.clock;
  if (!clock || clock.since === null || game.ended) {
    return;
  }
  const side = game.fen.split(' ')[1] === 'b' ? 'black_ms' : 'white_ms';
  const now = Date.now();
  clock[side] = Math.max(0, clock[side] - (now - clock.since));
  clock.since = now;
  if (clock[side] === 0) {
    const mine = (side === 'white_ms') === (game.my_color === 'white');
    game.ended = { by: 'Time', result: side === 'white_ms' ? '0-1' : '1-0', you: mine ? 'lost' : 'won' };
    clock.since = null;
  }
}

const HELPERS = ['eval_bar', 'card', 'threats', 'hint', 'map', 'undo', 'control', 'book'];

/** The day with the openings that are back: each is a step before the new puzzles, as the app orders them. */
function withLessons(page: TodayPage, due: LessonRow[]): TodayPage {
  const steps = due.map((l) => ({ kind: 'lesson', to: `/learn/${l.id}`, label: l.family }));
  const at = page.steps.findIndex((s) => s.kind === 'new');
  return { ...page, reviews: { ...page.reviews, lessons: due.length }, steps: [...page.steps.slice(0, at), ...steps, ...page.steps.slice(at)] };
}

/** The fake drills: one let slip, one held. */
const FAKE_DRILL_FEN = '6k1/5ppp/8/8/8/8/5PPP/R5K1 w - - 0 41';
const FAKE_DRILL_BACK = '2026-11-26';
/** The same day as the sentences write it. */
const FAKE_DRILL_BACK_WORDS = '26 Nov 2026';
const FAKE_DRILL_LAST_MOVE = 'g8h8';
const FAKE_DRILLS = [
  { game_id: 5, ply: 80, text: 'vs loosepawn_rk, move 41: you lost, the position was winning (engine estimate)', date: '2026-11-13', color: 'white', spoiled: true, opponent: 'loosepawn_rk', opening: 'Sicilian Defense', fen: FAKE_DRILL_FEN, move_number: 41 },
  { game_id: 3, ply: 78, text: 'vs pawnstorm, move 41: you won, the position was winning (engine estimate)', date: '2026-11-02', color: 'white', spoiled: false, opponent: 'pawnstorm', opening: 'French Defense', fen: '4r1k1/1p3pp1/7p/4p3/8/P1B5/1P3PPP/3R2K1 w - - 0 41', move_number: 41 },
  { game_id: 4, ply: 62, text: 'vs endgamer_rk, move 32: you drew, the position was level (tablebase)', date: '2026-10-27', color: 'black', spoiled: false, opponent: 'endgamer_rk', opening: 'Caro-Kann Defense', fen: '8/5pk1/6p1/8/8/1R4P1/5PK1/3r4 b - - 0 32', move_number: 32 },
];

/** The fake book: a few lines, and its moves at the positions the fake games reach. */
const line = (eco: string, name: string, uci: string, san: string): BookLineView => ({ id: uci, eco, name, moves: san.split(' ') });
/** Names repeat, as in the real book: seven lines are called "Caro-Kann Defense" (Step 10ak). */
const FAKE_BOOK: BookLineView[] = [
  line('B01', 'Scandinavian Defense', 'e2e4 d7d5', 'e4 d5'),
  line('B01', 'Scandinavian Defense: Modern Variation', 'e2e4 d7d5 e4d5 g8f6', 'e4 d5 exd5 Nf6'),
  line('C20', "King's Pawn Game", 'e2e4', 'e4'),
  line('C42', "Petrov's Defense", 'e2e4 e7e5 g1f3 g8f6', 'e4 e5 Nf3 Nf6'),
  line('B10', 'Caro-Kann Defense', 'e2e4 c7c6', 'e4 c6'),
  line('B10', 'Caro-Kann Defense', 'e2e4 c7c6 b1c3', 'e4 c6 Nc3'),
  line('B10', 'Caro-Kann Defense', 'e2e4 c7c6 b1c3 d7d5', 'e4 c6 Nc3 d5'),
  line('B12', 'Caro-Kann Defense', 'e2e4 c7c6 d2d4', 'e4 c6 d4'),
  line('B12', 'Caro-Kann Defense', 'e2e4 c7c6 d2d4 d7d5', 'e4 c6 d4 d5'),
  line('B15', 'Caro-Kann Defense', 'e2e4 c7c6 d2d4 d7d5 b1c3', 'e4 c6 d4 d5 Nc3'),
  line('B15', 'Caro-Kann Defense', 'e2e4 c7c6 d2d4 d7d5 b1c3 d5e4', 'e4 c6 d4 d5 Nc3 dxe4'),
  line('B12', 'Caro-Kann Defense: Advance Variation', 'e2e4 c7c6 d2d4 d7d5 e4e5', 'e4 c6 d4 d5 e5'),
];
/** The fake book's moves at the positions the fake games reach (every first move is a book move). */
const FAKE_BOOK_MOVES: Record<string, { san: string; to: string }[]> = {
  'rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w': [
    { san: 'e4', to: 'e4' },
    { san: 'd4', to: 'd4' },
    { san: 'c4', to: 'c4' },
    { san: 'Nf3', to: 'f3' },
  ],
  'rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b': [
    { san: 'd5', to: 'd5' },
    { san: 'Nf6', to: 'f6' },
  ],
};
const LEVEL_HELPERS: Record<string, string[]> = { full: HELPERS, coach: ['card', 'threats', 'undo', 'control', 'book'], light: ['card'], none: [] };

/** The helpers of the game's level, or all of them once it is over (the backend's rule). */
function helpersOf(game: FakeGame): string[] {
  const level = LEVEL_HELPERS[game.assist] ?? HELPERS.filter((h) => game.custom.includes(h));
  return game.ended ? HELPERS : level;
}

function allows(game: FakeGame, helper: string): boolean {
  return helpersOf(game).includes(helper);
}

/** The first four FEN fields: pieces, side to move, castling, en passant. */
function positionKey(fen: string): string {
  return fen.split(' ').slice(0, 4).join(' ');
}

const LEVEL_NAMES: Record<string, string> = { full: 'Full', coach: 'Coach', light: 'Light', none: 'None', custom: 'Custom' };

/**
 * The backend's rule for the helpers that look at a position (Step 10ak): refused only on the live
 * game's own position, while its level leaves the helper out.
 */
function refuseAtLive(game: FakeGame | null, helper: string, fen: string): void {
  if (game && !allows(game, helper) && positionKey(fen) === positionKey(game.fen)) {
    throw new ApiFailure({
      code: 'helper_off',
      message: `This is the position of your game in progress in Play (level ${LEVEL_NAMES[game.assist] ?? game.assist}).`,
    });
  }
}

function hasMoved(game: FakeGame): boolean {
  return game.moves.some((m) => (m.before.split(' ')[1] !== 'b') === (game.my_color === 'white'));
}

/** What the fake engine answers, by the position after his move (the first four FEN fields). */
const ENGINE_REPLIES: Record<string, string> = {
  'rnbqkbnr/pppppppp/8/8/8/5P2/PPPPP1PP/RNBQKBNR b KQkq -': 'e7e5',
  'rnbqkbnr/pppp1ppp/8/4p3/6P1/5P2/PPPPP2P/RNBQKBNR b KQkq -': 'd8h4',
  'rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq -': 'e7e5',
  'rnbqkbnr/pppp1ppp/8/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R b KQkq -': 'b8c6',
  'rnbqkbnr/pppp1ppp/8/4p3/4P3/8/PPPP1PPP/RNBQKBNR w KQkq -': 'g1f3',
  // Step 10ba: the answers the opening-card tests need (the Ruy Lopez after Nc6; the Scandinavian after d5 and Nf6)
  'r1bqkbnr/pppp1ppp/2n5/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R w KQkq -': 'f1b5',
  'rnbqkbnr/ppp1pppp/8/3p4/4P3/8/PPPP1PPP/RNBQKBNR w KQkq -': 'e4d5',
  'rnbqkb1r/ppp1pppp/5n2/3P4/8/8/PPPP1PPP/RNBQKBNR w KQkq -': 'd2d4',
  [START_FEN.split(' ').slice(0, 4).join(' ')]: 'e2e4',
};

/** The engine moves when it is its turn: one scripted answer, then the game may be over. */
function engineReply(game: FakeGame): void {
  const white = game.fen.split(' ')[1] !== 'b';
  if (game.ended || white === (game.my_color === 'white')) {
    return;
  }
  const uci = ENGINE_REPLIES[game.fen.split(' ').slice(0, 4).join(' ')];
  const step = uci === undefined ? null : exploreStepOf(game.fen, uci);
  if (uci === undefined || !step) {
    game.problem = 'The engine found no move.';
    return;
  }
  game.moves.push({ uci, san: step.san, before: game.fen });
  game.fen = step.fen;
  game.last = uci;
  if (step.san.endsWith('#')) {
    game.ended = { by: 'Checkmate', result: game.my_color === 'white' ? '0-1' : '1-0', you: 'lost' };
  }
}

/** The book help: the line's name, the book moves, and the line's next move while it is followed. */
function bookViewOf(game: FakeGame, id: string, myTurn: boolean): BookView {
  const chosen = FAKE_BOOK.find((l) => l.id === id);
  const name = chosen?.name ?? id;
  const line = id.split(' ');
  const played = game.moves.map((m) => m.uci);
  const follows = played.every((uci, i) => line[i] === uci);
  const nextUci = follows ? line[played.length] : undefined;
  const nextSan = nextUci === undefined ? undefined : chosen?.moves[played.length];
  return {
    chosen: name,
    reached: game.moves.length === 0 ? null : name,
    moves: myTurn ? (FAKE_BOOK_MOVES[game.fen.split(' ').slice(0, 2).join(' ')] ?? []) : [],
    next: myTurn && nextUci !== undefined && nextSan !== undefined ? { san: nextSan, to: nextUci.slice(2, 4) } : null,
    left: game.left,
    line: chosen?.moves ?? [],
    at: follows && played.length <= line.length ? played.length : null,
    // the line played out is the first end; else he left it (Step 10ba)
    ended_at: played.length >= line.length && line.every((uci, i) => played[i] === uci) ? line.length : game.leftAt,
  };
}

/** What the drill's card says here: the plan and the standing only with the card's help, and none of them once it is over. */
function drillSaid(game: FakeGame, id: number): Omit<DrillState, 'game_id' | 'ply' | 'outcome' | 'last_move'> {
  const said = (drillSample(id, game.moves) ?? drillSample(id, []))?.drill;
  if (!said) {
    throw new Error(`no sample for drill ${String(id)}`);
  }
  const { goal, card, headline, from, balance } = said;
  const always = { goal, card, headline, from, balance };
  if (game.ended) {
    return { ...always, plan: [], standing: null, ...(game.ended.you === 'won' ? { slip: null, wrong: said.wrong } : drillGivenUp(id, game.moves, said)) };
  }
  const told = allows(game, 'card');
  return { ...always, wrong: said.wrong, plan: told ? said.plan : [], standing: told ? said.standing : null, slip: told && said.slip ? { ...said.slip, again: allows(game, 'undo') } : null };
}

/** Why White's first row stands still before the first move, in the app's words (coach-core `stuck`). */
const STUCK_AT_START = [
  ['a1', 'rook'],
  ['c1', 'bishop'],
  ['d1', 'queen'],
  ['e1', 'king'],
  ['f1', 'bishop'],
  ['h1', 'rook'],
].map(([square = '', name = '']) => ({ square, why: `Your ${name} on ${square} has nowhere to go: your own pieces stand in its way.` }));

/** The square of a side's king. */
function kingOf(fen: string, side: string): string {
  const king = side === 'white' ? 'K' : 'k';
  const rows = (fen.split(' ')[0] ?? '').split('/').map((r) => r.replace(/\d/g, (n) => ' '.repeat(Number(n))));
  const at = rows.findIndex((r) => r.includes(king));
  return `${'abcdefgh'.charAt(rows[at]?.indexOf(king) ?? 0)}${String(8 - at)}`;
}

function playStateOf(game: FakeGame): PlayState {
  const moves: PlayMove[] = game.moves.map((m, i) => {
    const white = m.before.split(' ')[1] !== 'b';
    const number = m.before.split(' ')[5] ?? '1';
    // the position after a move is the one the next move was played in
    const fen_after = game.moves[i + 1]?.before ?? game.fen;
    return { uci: m.uci, san: m.san, number: `${number}${white ? '.' : '...'}`, engine: white !== (game.my_color === 'white'), fen_after };
  });
  const white = game.fen.split(' ')[1] !== 'b';
  const myTurn = game.ended === null && white === (game.my_color === 'white');
  const sample = game.drill ? drillSample(game.drill.game_id, game.moves) : null;
  return {
    fen: game.fen,
    start_fen: game.start_fen,
    my_color: game.my_color,
    level: game.level,
    level_label: levelLabel(game.level),
    played_with: game.played_with,
    bot: game.bot,
    pace: game.played_with === null || game.drill ? null : game.pace,
    mode: game.assist,
    helpers: helpersOf(game),
    hints: game.hints,
    undos: game.undos,
    can_undo: game.ended === null && hasMoved(game),
    in_check: game.checked ?? sample?.in_check ?? false,
    check: sample?.check ?? (game.checked ? { square: kingOf(game.fen, game.my_color), text: 'You are in check from the queen on h4. Move your king or put something in between.' } : null),
    stuck: myTurn ? (sample?.stuck ?? (game.moves.length === 0 && game.my_color === 'white' && game.fen === START_FEN ? STUCK_AT_START : [])) : [],
    level_open: game.ended === null && !hasMoved(game),
    drill: game.drill
      ? {
          game_id: game.drill.game_id,
          ply: game.drill.ply,
          outcome: game.ended ? { converted: game.ended.you === 'won', text: `${game.ended.you === 'won' ? 'You converted it.' : 'Not converted.'} ${game.drill.practice ? 'Practice. It still comes' : 'It comes'} back on ${FAKE_DRILL_BACK_WORDS}.` } : null,
          last_move: FAKE_DRILL_LAST_MOVE,
          ...drillSaid(game, game.drill.game_id),
        }
      : null,
    book:
      game.book !== null && allows(game, 'book')
        ? bookViewOf(game, game.book, myTurn)
        : null,
    clock: game.clock
      ? {
          control: game.clock.control,
          white_ms: game.clock.white_ms,
          black_ms: game.clock.black_ms,
          running: game.clock.since === null ? null : white ? 'white' : 'black',
          paused: game.ended === null && game.clock.since === null,
        }
      : null,
    eval: game.insight?.moves === game.moves.length && allows(game, 'eval_bar') ? game.insight.eval : null,
    card: game.insight?.moves === game.moves.length && allows(game, 'card') ? game.insight.card : null,
    moves,
    legal: myTurn ? (sample?.legal ?? reviewLegal(game.fen)) : [],
    my_turn: myTurn,
    ended: game.ended,
    last_engine_move: game.last,
    problem: game.problem,
  };
}

/** The made-up cover of each rank, counted from the side's own back rank: every margin once (Step 10ak). */
const SAMPLE_COVER: [number, number][] = [
  [3, 0], // +3
  [2, 0], // +2
  [1, 0], // +1
  [1, 1], // tie
  [0, 0], // nobody
  [0, 1], // -1
  [0, 2], // -2
  [1, 4], // -3 or more
];

/**
 * A made-up Square control layer: each rank has one margin, from +3 on the side's back rank to -3 on
 * the other's, so every tint shows on light and dark squares; the king's knight is "threatened" with
 * one fix, and every second move is not safe. The real counting is the backend's; no chess rules
 * live in TypeScript.
 */
export function sampleSquareControl(fen: string, side: 'white' | 'black'): SquareControl {
  const squares = [...'12345678'].flatMap((rank) =>
    [...'abcdefgh'].map((file) => {
      const fromHome = side === 'white' ? Number(rank) - 1 : 8 - Number(rank);
      const [mine, theirs] = SAMPLE_COVER[fromHome] ?? [0, 0];
      return { square: `${file}${rank}`, mine, theirs };
    }),
  );
  const knight = side === 'white' ? 'g1' : 'g8';
  const to = side === 'white' ? 'f3' : 'f6';
  return {
    squares,
    threatened: [{ square: knight, piece: 'knight' }],
    fixes: [{ uci: `${knight}${to}`, from: knight, to, kind: 'move_away', words: 'Moves the knight to safety' }],
    moves: reviewLegal(fen).map((m, i) => ({ uci: m.uci, safe: i % 2 === 0 })),
  };
}

/** The card of a saved game against the engine. */
function engineCardOf(id: number, game: FakeGame): GameCard {
  return {
    ...studyCardOf(id, 'waiting'),
    played_with: game.played_with,
    site: 'engine',
    played_at: 1_700_000_000 + id,
    white: game.my_color === 'white' ? 'You' : `Coach ${levelLabel(game.level)}`,
    black: game.my_color === 'white' ? `Coach ${levelLabel(game.level)}` : 'You',
    my_color: game.my_color,
    result: game.ended?.result ?? '*',
    study: false,
    engine: true,
    plies: game.moves.length,
    final_fen: game.fen,
    white_accuracy: null,
    black_accuracy: null,
    date_precision: 'day',
  };
}

/** One saved game against the engine, as the score needs it. */
interface EngineResultRow {
  level: number;
  outcome: 'won' | 'drawn' | 'lost';
  at: number;
}

/** How a finished game went for him. */
function outcomeOf(game: FakeGame): EngineResultRow['outcome'] {
  const result = game.ended?.result ?? '*';
  if (result === '1/2-1/2') {
    return 'drawn';
  }
  return (result === '1-0') === (game.my_color === 'white') ? 'won' : 'lost';
}

/** The score against the four opponents, as the backend counts it: levels 17 to 19 and 9 to 16, never the old ones. */
export function recordsOf(results: readonly EngineResultRow[]): OpponentRecordView[] {
  const named = [
    ['easy', (l: number) => l === 17],
    ['mid', (l: number) => l === 18],
    ['best', (l: number) => l === 19],
    ['stockfish', (l: number) => l >= 9 && l <= 16],
  ] as const;
  return named.map(([opponent, has]) => {
    const mine = results.filter((r) => has(r.level));
    const latest = mine.reduce<EngineResultRow | null>((a, r) => (a === null || r.at > a.at ? r : a), null);
    return {
      opponent,
      won: mine.filter((r) => r.outcome === 'won').length,
      drawn: mine.filter((r) => r.outcome === 'drawn').length,
      lost: mine.filter((r) => r.outcome === 'lost').length,
      last: latest === null ? null : { outcome: latest.outcome, label: levelLabel(latest.level), played_at: latest.at },
    };
  });
}

/** The review header of a saved game against the engine: reviewed like his own, from his side. */
function engineGameOf(c: GameCard): GameSummary {
  return { ...studyGameOf(c), my_color: c.my_color, study: false, engine: true, time_control: '-' };
}

/** A study game's card: both sides graded, no side is yours, the date only as exact as the file gave it. */
export function studyCardOf(id: number, state: GameCard['state'], precision: GameCard['date_precision'] = 'year'): GameCard {
  const analysed = state === 'analysed';
  return {
    played_with: null,
    from: null,
    starred: false,
    id,
    site: 'file',
    played_at: -1_262_304_000,
    white: 'Glucksberg',
    black: 'Najdorf',
    my_color: null,
    result: '0-1',
    clock: null,
    speed: 'unknown',
    white_rating: null,
    black_rating: null,
    ending: null,
    opening_family: null,
    opening_eco: null,
    state,
    accuracy: null,
    mistakes: null,
    final_fen: FINAL_FENS[1] ?? null,
    plies: 60,
    site_url: null,
    study: true,
    engine: false,
    white_accuracy: analysed ? 61.5 : null,
    black_accuracy: analysed ? 88.2 : null,
    date_precision: precision,
  };
}

export function defaultImportEvents(): ImportProgress[] {
  return [
    { kind: 'fetching', site: 'lichess' },
    { kind: 'fetched', site: 'lichess', total: 3 },
    { kind: 'saving', site: 'lichess', done: 1, total: 3 },
    { kind: 'saving', site: 'lichess', done: 2, total: 3 },
    { kind: 'saving', site: 'lichess', done: 3, total: 3 },
    {
      kind: 'finished',
      summary: { sites: [{ site: 'lichess', fetched: 3, new: 3, skipped: 0 }], failures: [] },
    },
  ];
}

/** A live card's sentence with its picture (Step 10bq), for 1. e4. */
const SAID: Sentence[] = [
  { text: 'e4 threatens the knight on d5.', show: { fen: 'rnbqkb1r/pppppppp/8/3n4/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1', uci: 'e2e4', arrows: [{ from: 'e4', to: 'd5' }] }, better: false },
  { text: 'It lets Black play Nf6, which threatens the pawn on e4.', show: null, better: false },
];

const BROKEN: ApiError = {
  code: 'store_failed',
  message: 'Cannot read your games: the database is locked.',
};

/** The game of 60 moves in the `long` scenario. */
function longGame(): GameSummary {
  return {
    id: LONG_GAME_ID,
    site: 'lichess',
    played_at: 1_700_100_000,
    white: 'ann_plays',
    black: 'long_rival',
    my_color: 'white',
    result: '0-1',
    time_control: '600+5',
    clock: '10+5',
    my_rating: 1500,
    opening_eco: 'B33',
    // a long name and clocks: the fullest card there is (Step 10bg)
    opening_family: 'Sicilian Defense',
    speed: 'rapid',
    plies: 120,
    study: false,
    engine: false,
  };
}

/** A fake with the sample Progress page over `analysed` analysed games (Step 10bb). */
function thin(analysed: number): FakeClient {
  return new FakeClient({
    settings: savedSettings(),
    games: sampleGames(12),
    analysed: true,
    puzzles: 'due',
    openings: OPENINGS,
    families: FAMILIES,
    trees: TREES,
    pages: PAGES,
    hits: HITS,
    dashboard: sampleDashboard(),
    progress: true,
    progressGames: analysed,
    today: true,
  });
}

/** The named scenarios the Playwright build can show: `index.html?scenario=<name>`. */
export const SCENARIOS: Record<string, () => FakeClient> = {
  /** Nothing saved, nothing imported. */
  fresh: () => new FakeClient({ gamesAfterImport: sampleGames(3) }),
  /** Names saved and 12 games already imported. */
  returning: () => new FakeClient({ settings: savedSettings(), games: sampleGames(12) }),
  /** The 12 games and one of 60 moves (game 99), all analysed: for layout checks on a long game. */
  long: () =>
    new FakeClient({
      settings: savedSettings(),
      games: [longGame(), ...sampleGames(12)],
      analysed: true,
    }),
  /** The card's checks (Step 10bm): a middle game (97) and a full one (98), every grade, long names. */
  'two-tabs': () =>
    new FakeClient({
      settings: savedSettings(),
      games: [...sampleGames(12), { ...longGame(), id: MIDDLE_GAME_ID, black: 'a_very_long_opponent_name' }, { ...longGame(), id: FULL_GAME_ID, black: 'a_very_long_opponent_name', opening_family: 'Queen’s Gambit Declined', speed: 'classical', clock: '90+30', time_control: '5400+30' }],
      analysed: true,
    }),
  /** A knight that looks free and is not (Step 10bq): game 96, and a live card whose sentence shows itself. */
  take: () =>
    new FakeClient({
      settings: savedSettings(),
      games: [{ ...longGame(), id: TAKE_GAME_ID, white: 'Coach Mid', black: 'ann_plays', my_color: 'black', result: '1-0', opening_eco: 'C40', opening_family: 'Damiano Defense', clock: '30+0', plies: 11 }, ...sampleGames(12)],
      analysed: true,
      said: SAID,
    }),
  /** The cards of the approved pictures (Step 10br): game 94 at moves 14 and 35, game 95 at move 43. */
  'card-pictures': () =>
    new FakeClient({
      settings: savedSettings(),
      games: [{ ...longGame(), id: CARDS_WHITE_ID }, { ...longGame(), id: CARDS_BLACK_ID, white: 'long_rival', black: 'ann_plays', my_color: 'black' }, ...sampleGames(12)],
      analysed: true,
    }),
  /** Three games have a star (Step 10br). */
  stars: () => new FakeClient({ settings: savedSettings(), games: sampleGames(12), analysed: true, starred: [11, 7, 3], studyCards: [studyCardOf(900, 'analysed')] }),
  /** The bot from before there was one for each speed (Step 10bh): made from games of all speeds. */
  'bots-mixed': () => new FakeClient({ settings: savedSettings(), games: sampleGames(12), analysed: true, bots: ['mixed'] }),
  /** The Rapid bot is made. */
  'bots-rapid': () => new FakeClient({ settings: savedSettings(), games: sampleGames(12), analysed: true, bots: ['mixed', 'rapid'] }),
  /** Names saved, no games, and an import that finds three. */
  ready: () =>
    new FakeClient({ settings: savedSettings(), gamesAfterImport: sampleGames(3) }),
  /** The import stops half way through, so the bar can be shown. */
  importing: () =>
    new FakeClient({ settings: savedSettings(), holdAfter: 3 }),
  /** Settings with a newer version waiting. */
  'update-found': () => new FakeClient({ settings: savedSettings(), games: sampleGames(12), updateAvailable: '1.1.0' }),
  /** The update check fails (offline). */
  'update-fails': () =>
    new FakeClient({
      settings: savedSettings(),
      fail: { checkUpdate: { code: 'update_failed', message: 'Cannot check for updates: the release page cannot be reached.' } },
    }),
  /** The engine was not installed with the app. */
  'engine-missing': () =>
    new FakeClient({
      settings: savedSettings(),
      appInfo: {
        engine_path: '/usr/bin/stockfish',
        engine_found: false,
        engine_problem:
          "The chess engine (Stockfish) was not found at /usr/bin/stockfish. Reinstall Rookshetra, or start the app with COACH_STOCKFISH set to the engine's path.",
      },
    }),
  /** Step 10ba: a big account: the newest 100 analysed, 1,100 older ones not (Analyse more adds the next 100). */
  'big-account': () => {
    const games = sampleGames(12);
    return new FakeClient({
      settings: savedSettings(),
      games,
      cards: games.map((g) => cardOf(g, g.id > 6 ? 'older' : 'analysed')),
      analysedIds: games.filter((g) => g.id <= 6).map((g) => g.id),
      queue: { ...IDLE_QUEUE, done: 100, total: 100, older: 1100, more: 100 },
    });
  },
  /** 60 games for the cards: two of three analysed, one failed, the rest waiting (two pages). */
  cards: () =>
    new FakeClient({
      settings: savedSettings(),
      games: sampleGames(60),
      analysedIds: Array.from({ length: 60 }, (_, i) => i + 1).filter((id) => id % 3 !== 0),
      failedGames: [57],
    }),
  /** 12 games, none analysed yet: the review shows the moves and an Analyse button. */
  unanalysed: () => new FakeClient({ settings: savedSettings(), games: sampleGames(12) }),
  /** The background queue is on game 12 while its screen opens (Step 10bp). */
  queued: () =>
    new FakeClient({
      settings: savedSettings(),
      games: sampleGames(12),
      queue: { ...IDLE_QUEUE, state: 'running', done: 3, total: 12, current_game: 12, game_done: 5, game_total: 8 },
    }),
  /** The analysis stops half way, so its bar can be shown. */
  analysing: () =>
    new FakeClient({
      settings: savedSettings(),
      games: sampleGames(12),
      analysisHoldAfter: 5,
    }),
  /** 12 games, all analysed, 3 puzzles due today, openings and a full dashboard. */
  analysed: () =>
    new FakeClient({
      settings: savedSettings(),
      games: sampleGames(12),
      analysed: true,
      puzzles: 'due',
      openings: OPENINGS,
      families: FAMILIES,
      trees: TREES,
      pages: PAGES,
      hits: HITS,
      dashboard: sampleDashboard(),
      progress: true,
      today: true,
    }),
  /** The analysed scenario where nothing changed more than luck allows: no arrow on Progress (Step 10ba). */
  steady: () =>
    new FakeClient({
      settings: savedSettings(),
      games: sampleGames(12),
      analysed: true,
      puzzles: 'due',
      openings: OPENINGS,
      families: FAMILIES,
      trees: TREES,
      pages: PAGES,
      hits: HITS,
      dashboard: sampleDashboard(),
      progress: 'steady',
      today: true,
    }),
  /** Progress with no analysed game, one, and eight (Step 10bb: the thin-data messages). */
  thin0: () => thin(0),
  thin1: () => thin(1),
  thin8: () => thin(8),
  /** 450 analysed games: every window choice can be picked, the chart has 400 dots (Step 10bb). */
  big450: () => thin(450),
  /** 12 analysed games, a review due, a new puzzle and a missed win, a streak and two endgames due (Step 10n). */
  hub: () =>
    new FakeClient({
      settings: savedSettings(),
      games: sampleGames(12),
      analysed: true,
      puzzles: 'hub',
      streak: 4,
      endgamesDue: 2,
    }),
  /** The hub with tries behind its puzzles and endgames (Step 10bf). */
  history: () =>
    new FakeClient({
      settings: savedSettings(),
      games: sampleGames(12),
      analysed: true,
      puzzles: 'hub',
      history: true,
      streak: 4,
      endgamesDue: 2,
    }),
  /** Long lists (Step 10bj): 130 games, 130 puzzles and 129 moves. */
  many: () =>
    new FakeClient({
      settings: savedSettings(),
      games: sampleGames(130),
      analysed: true,
      puzzles: 'many',
      history: true,
      momentsTimes: 43,
    }),
  /** The Scotch Game was learned and is back today (Step 10br): the list, its page, the hub and Today say so. */
  learned: () =>
    new FakeClient({
      settings: savedSettings(),
      games: sampleGames(12),
      analysed: true,
      puzzles: 'due',
      families: FAMILIES,
      trees: TREES,
      pages: PAGES,
      hits: HITS,
      learned: 'due',
      today: true,
    }),
  /** The sample drill line is due (Step 10q): the hub, the openings list and the tree show it. */
  drills: () =>
    new FakeClient({
      settings: savedSettings(),
      games: sampleGames(12),
      analysed: true,
      puzzles: 'hub',
      families: FAMILIES,
      trees: TREES,
      pages: PAGES,
      hits: HITS,
      drills: 'due',
    }),
  /** The sample drill line was practised and comes back on a later day (Step 10q). */
  'drills-later': () =>
    new FakeClient({
      settings: savedSettings(),
      games: sampleGames(12),
      analysed: true,
      puzzles: 'hub',
      families: FAMILIES,
      trees: TREES,
      pages: PAGES,
      hits: HITS,
      drills: 'later',
    }),
  /** The day's last puzzle: once it is solved, the Puzzles page is done for today (Step 10bs). */
  'one-left': () => new FakeClient({ settings: savedSettings(), games: sampleGames(12), analysed: true, puzzles: 'due', today: 'one' }),
  /** A puzzle shown colour swapped and a Punish it puzzle (Step 10ap). */
  variants: () =>
    new FakeClient({ settings: savedSettings(), games: sampleGames(12), analysed: true, puzzles: 'variants' }),
  /** 12 analysed games and one puzzle of two moves due today (Step 10m). */
  'two-move': () =>
    new FakeClient({ settings: savedSettings(), games: sampleGames(12), analysed: true, puzzles: 'two_move' }),
  /** 12 analysed games and an empty study list: import a PGN file, open the study game. */
  study: () => new FakeClient({ settings: savedSettings(), games: sampleGames(12), analysed: true }),
  /** One study game already analysed (game 900): the card of a game with no "you" (Step 10bg). */
  'study-card': () => new FakeClient({ settings: savedSettings(), games: sampleGames(12), analysed: true, studyCards: [studyCardOf(900, 'analysed')] }),
  /** Analysed, and the move map takes 2.5 s a position, so its spinner can be shown. */
  'slow-map': () =>
    new FakeClient({ settings: savedSettings(), games: sampleGames(12), analysed: true, mapMs: 2500 }),
  /** Analysed, and the move map fails. */
  'map-fails': () =>
    new FakeClient({
      settings: savedSettings(),
      games: sampleGames(12),
      analysed: true,
      fail: { moveMap: { code: 'engine_failed', message: 'The chess engine (Stockfish) did not work. Reinstall Rookshetra.' } },
    }),
  /** Analysed, and every puzzle is already solved for today: they come back on later dates. */
  'all-done': () =>
    new FakeClient({
      settings: savedSettings(),
      games: sampleGames(12),
      analysed: true,
      puzzles: 'later',
      openings: OPENINGS,
      families: FAMILIES,
      trees: TREES,
      pages: PAGES,
      hits: HITS,
      dashboard: sampleDashboard(),
    }),
  /** A timed game starts with two seconds, to watch the flag fall. */
  'quick-flag': () => new FakeClient({ settings: savedSettings(), games: sampleGames(12), analysed: true, clockStartMs: 2000 }),
  /** Every call waits for ever. */
  loading: () =>
    new FakeClient({
      hang: [
        'getSettings',
        'listGames',
        'listGameCards',
        'importGames',
        'saveSettings',
        'getAppInfo',
        'reviewGame',
        'listPuzzles',
        'getPuzzle',
        'openingsReport',
        'openingFamilies',
        'openingTree',
        'openingPage',
        'drillLines',
        'lessons',
        'lesson',
        'drillLine',
        'dashboard',
        'progressPage',
        'todayPage',
        'tablebaseStatus',
      ],
    }),
  /** Every call fails. */
  failing: () =>
    new FakeClient({
      settings: savedSettings(),
      fail: {
        getSettings: BROKEN,
        listGames: BROKEN,
        listGameCards: BROKEN,
        saveSettings: BROKEN,
        getAppInfo: BROKEN,
        reviewGame: BROKEN,
        listPuzzles: BROKEN,
        getPuzzle: BROKEN,
        openingsReport: BROKEN,
        openingFamilies: BROKEN,
        openingTree: BROKEN,
        openingPage: BROKEN,
        openingFind: BROKEN,
        drillLines: BROKEN,
        drillLine: BROKEN,
        answerDrill: BROKEN,
        dashboard: BROKEN,
        progressPage: BROKEN,
        todayPage: BROKEN,
        markReviewed: BROKEN,
        tablebaseStatus: BROKEN,
      },
    }),
  /** Names saved, but the import itself fails. */
  'import-fails': () =>
    new FakeClient({
      settings: savedSettings(),
      importEvents: [
        { kind: 'fetching', site: 'lichess' },
        {
          kind: 'failed',
          error: { code: 'rate_limited', message: 'Lichess asked us to slow down. Try again in 60 seconds.' },
        },
      ],
    }),
};

/** The client for `?scenario=<name>` (default: `fresh`; an unknown name is an error to see). */
export function fakeFromSearch(search: string): FakeClient {
  const name = new URLSearchParams(search).get('scenario') ?? 'fresh';
  const make = SCENARIOS[name];
  if (!make) {
    throw new Error(`unknown scenario ${name}; known: ${Object.keys(SCENARIOS).join(', ')}`);
  }
  return make();
}

/** Orders the cards of the fake search the way the real sorts do (ties newest first, no value last). */
function sortCards(cards: GameCard[], sort: string | undefined): void {
  const acc = (c: GameCard) => (c.my_color === 'white' ? c.white_accuracy : c.my_color === 'black' ? c.black_accuracy : null);
  const mistakes = (c: GameCard) => (c.mistakes === null ? null : c.mistakes.inaccuracies + c.mistakes.mistakes + c.mistakes.misses + c.mistakes.blunders);
  const gap = (c: GameCard) => {
    const mine = c.my_color === 'white' ? c.white_rating : c.my_color === 'black' ? c.black_rating : null;
    const theirs = c.my_color === 'white' ? c.black_rating : c.my_color === 'black' ? c.white_rating : null;
    return mine === null || theirs === null ? null : Math.abs(mine - theirs);
  };
  const by = (value: (c: GameCard) => number | null, desc: boolean) => (a: GameCard, b: GameCard) => {
    const [x, y] = [value(a), value(b)];
    if (x === null || y === null) {
      return x === y ? b.id - a.id : x === null ? 1 : -1;
    }
    return x === y ? b.id - a.id : desc ? y - x : x - y;
  };
  switch (sort) {
    case 'oldest':
      cards.sort((a, b) => a.id - b.id);
      break;
    case 'accuracy-low':
      cards.sort(by(acc, false));
      break;
    case 'accuracy-high':
      cards.sort(by(acc, true));
      break;
    case 'mistakes':
      cards.sort(by(mistakes, true));
      break;
    case 'rating-gap':
      cards.sort(by(gap, true));
      break;
    case 'longest':
      cards.sort(by((c) => c.plies, true));
      break;
    case 'shortest':
      cards.sort(by((c) => c.plies, false));
      break;
    default:
      break;
  }
}
