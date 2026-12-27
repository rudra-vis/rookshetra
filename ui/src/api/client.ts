// The one door between the screens and the outside world. Every screen asks an `ApiClient` for what
// it needs; the desktop app answers through Tauri (`tauri.ts`), the tests through `fake.ts`, and the
// website will answer over HTTP in Step 13. The method names follow the /v1 routes (Engineering
// section 5), so the shapes stay the same.
import type {
  AnalysisProgress,
  AnalysisSummary,
  ApiError,
  AppInfo,
  BookLineView,
  DrillAnswer,
  DrillLines,
  DrillLineView,
  DrillList,
  DrillStart,
  OwnOpeningView,
  Dashboard,
  ExploreStart,
  ExploreStep,
  GameCardList,
  GameList,
  GameSearchResult,
  GamePage,
  GameReview,
  ImportProgress,
  ImportSummary,
  LegalMove,
  LessonRow,
  LessonView,
  MapContext,
  MoveHistory,
  MoveMapView,
  OpeningFamilies,
  OpeningHit,
  OpeningPage,
  OpeningRow,
  OpeningTree,
  PgnImportResult,
  PlayStart,
  PlayHint,
  PlayState,
  PlayThreat,
  TablebaseStatus,
  PlaySuggestion,
  HumanStatus,
  PuzzleAnswer,
  PuzzleHint,
  PracticeHub,
  PracticeLink,
  PracticeView,
  ProgressPage,
  TodayPage,
  PuzzleList,
  PuzzleSolution,
  PuzzleView,
  MomentFacets,
  MomentList,
  QueueStatus,
  SearchFacets,
  Settings,
  SquareControl,
  Trap,
  UpdateInfo,
} from './types.gen';

export type {
  LineStep,
  BoardPicture,
  Sentence,
  TodayGame,
  TodayNew,
  TodayPage,
  TodayReviews,
  TodaySite,
  TodayStep,
  WeaknessWeek,
  ProgressArrow,
  ProgressBar,
  ProgressGameGroup,
  ProgressChart,
  ProgressPage,
  ProgressPoint,
  ProgressTop,
  ProgressTrain,
  ProgressTrainNow,
  MomentFacetGroup,
  MomentFacetValue,
  MomentFacets,
  MomentList,
  MomentView,
  AnalysisProgress,
  AnalysisSummary,
  ApiError,
  AppInfo,
  BetterMove,
  BookLineView,
  DrillAnswer,
  DrillLineRow,
  DrillLines,
  DrillLineView,
  DrillStepView,
  SlipMark,
  DrillList,
  DrillStart,
  DrillState,
  DrillView,
  OwnOpeningView,
  Dashboard,
  EvalPoint,
  ExploreStart,
  ExploreStep,
  MoveExplanation,
  SearchFacets,
  FacetGroupView,
  FacetValueView,
  FacetRangeView,
  AppliedFilter,
  CardState,
  ClockView,
  GameCard,
  GameCardList,
  GameList,
  GameSearchResult,
  GamePage,
  FromGame,
  GameReview,
  PlayedFromRow,
  TurningPoint,
  GameSummary,
  GameTrendPoint,
  ImportProgress,
  ImportSummary,
  LegalMove,
  LessonMoveView,
  LessonRow,
  LessonView,
  MapContext,
  MoveHistory,
  MapMoveView,
  MistakeCounts,
  MoveMapView,
  AnswersView,
  BookOpeningView,
  OpeningFamilies,
  OpeningHit,
  OpeningPage,
  OpeningTree,
  GameMention,
  LineMoveView,
  VariationView,
  FamilyView,
  TreeNodeView,
  OpeningRow,
  PgnFailure,
  PgnImportResult,
  PlayCard,
  PlayEnd,
  PlayMove,
  PlayStart,
  PlayHint,
  PlayState,
  PlayThreat,
  TablebaseStatus,
  PlaySuggestion,
  HumanStatus,
  LevelChoice,
  OpponentRecordView,
  LastGameView,
  RemakeView,
  PuzzleAnswer,
  PuzzleChip,
  PuzzleHint,
  PracticeHub,
  PracticeLink,
  PracticeView,
  PuzzleList,
  PuzzleSolution,
  PuzzleSummary,
  PuzzleView,
  QueueState,
  QueueStatus,
  ReviewGrade,
  ReviewMove,
  Settings,
  Site,
  SiteSummary,
  SquareControl,
  Trap,
  UpdateInfo,
} from './types.gen';

export interface ApiClient {
  /** The saved names and contact address (empty strings when nothing is saved yet). */
  getSettings(): Promise<Settings>;
  /** Checks and saves the settings; resolves with what was saved (trimmed). */
  saveSettings(settings: Settings): Promise<Settings>;
  /**
   * Imports the games of the saved names. `onProgress` is called for every step; the promise
   * resolves with the summary when everything finished and rejects with an `ApiFailure` when it stopped.
   */
  importGames(onProgress: (progress: ImportProgress) => void): Promise<ImportSummary>;
  /** The user's games, most recently imported first. */
  listGames(page: GamePage): Promise<GameList>;
  /** The user's games as cards (result, opening, accuracy, mistakes, a final position), most recently imported first. */
  listGameCards(page: GamePage): Promise<GameCardList>;
  /**
   * Plain words become filters (Step 10h): one page of matching cards, how many match, and the
   * words understood and not understood. `utcOffsetMinutes` is minutes east of UTC (the browser's
   * `-getTimezoneOffset()`), for date words such as "today". Empty text lists every game.
   */
  /** `sort` is a key of the Sort control ("newest", "oldest", "accuracy-low", "accuracy-high", "mistakes", "rating-gap"); none or unknown is newest. */
  searchGames(text: string, page: GamePage, utcOffsetMinutes: number, sort?: string): Promise<GameSearchResult>;
  /** The counts behind the filter panel on Games (Step 10ab). */
  searchFacets(text: string, utcOffsetMinutes: number): Promise<SearchFacets>;
  /**
   * Moment search (Step 10ar): a typed sentence finds the user's own moves, not games. Fifty a
   * page, the biggest swing first; `offset` is how many were already shown. The answer says which
   * words were read, which were skipped (words that mean nothing) and which no rule knows.
   */
  searchMoments(text: string, page: GamePage): Promise<MomentList>;
  /** The counts behind the Moments filter panel: how many moves each word would find. */
  momentFacets(text: string): Promise<MomentFacets>;
  /** The user's study games (from PGN files) as cards, newest first. They never count in your numbers. */
  listStudyCards(page: GamePage): Promise<GameCardList>;
  /**
   * Imports the text of a PGN file as study games. Resolves with how many were added, how many
   * were already there and which could not be read; rejects with an `ApiFailure` when the whole
   * file was refused (too big, too many games, no games).
   */
  importPgnFile(text: string): Promise<PgnImportResult>;
  /** Opens a game page on Lichess or Chess.com in the system browser; anything else is refused. */
  openGameLink(url: string): Promise<void>;
  /** Opens a link from the app's own text (About, the numbers page) in the system browser. */
  openSiteLink(url: string): Promise<void>;
  /** F11: the window this runs in fills the screen, or goes back (Step 10bs). */
  toggleFullScreen(): Promise<void>;
  /** Where the app keeps its data and which engine it will run. */
  getAppInfo(): Promise<AppInfo>;
  /** One game move by move, with labels once it has been analysed. */
  reviewGame(gameId: number): Promise<GameReview>;
  /**
   * Why the capture that looks free after move `ply` is not (Step 10bq): one engine search, kept
   * while the app is open. `null` when it can be taken after all, or when no reason is clear.
   */
  canTake(gameId: number, ply: number): Promise<Trap | null>;
  /** Download PGN (Step 10aw): writes the file and gives back where it is. */
  savePgn(gameId: number): Promise<string>;
  /**
   * Delete (Step 10ax): removes one game with its analysis and puzzles for good. A game fetched
   * from a site stays deleted when new games are fetched. Rejects with `analysis_running` while
   * the game is being analysed.
   */
  deleteGame(gameId: number): Promise<void>;
  /**
   * Analyses a game with the engine, then looks for puzzles in your mistakes. `onProgress` is
   * called for every step; resolves with the summary, rejects with an `ApiFailure`.
   */
  analyseGame(
    gameId: number,
    onProgress: (progress: AnalysisProgress) => void,
  ): Promise<AnalysisSummary>;
  /** Where the background analysis is: games done out of all, what it is doing, time left. */
  queueStatus(): Promise<QueueStatus>;
  /** Pauses the background analysis (the engine goes idle). */
  queuePause(): Promise<QueueStatus>;
  /** Lets the background analysis go on. */
  queueResume(): Promise<QueueStatus>;
  /** Retry: failed games get another run and a missing engine is looked for again. */
  queueRetry(): Promise<QueueStatus>;
  /** "Analyse more" on Games (Step 10ba): the next N older games join the queue. */
  analyseMore(): Promise<QueueStatus>;
  /** Calls `onStatus` for every change of the queue; resolves with a function that stops listening. */
  watchQueue(onStatus: (status: QueueStatus) => void): Promise<() => void>;
  /** Every legal move of a position: the board accepts nothing else. */
  legalMoves(fen: string): Promise<LegalMove[]>;
  /**
   * The grade every legal move of a position would get (one engine search, saved by position and
   * depth). `context` says where in which game the position is, for the Miss rule. A newer call
   * or `cancelMoveMap` stops an older one, which then rejects with the code `cancelled`.
   */
  moveMap(fen: string, context?: MapContext, history?: MoveHistory): Promise<MoveMapView>;
  /** Stops the move map search in progress in this window, if any (each window has its own). */
  cancelMoveMap(): Promise<void>;
  /**
   * Plays `line` (UCI moves) one after the other from `fen`: each move with its SAN and the
   * position after it. Rejects with `illegal_move` or `bad_position`. For the Explore window.
   */
  exploreSteps(fen: string, line: string[]): Promise<ExploreStep[]>;
  /**
   * Opens an Explore window on a position (the desktop app builds a second window; the web
   * coach will open a tab). Rejects with `too_many_windows` when four are open.
   */
  openExplore(start: ExploreStart): Promise<void>;
  /** The game being played against the engine, or `null` (Step 10k). It is kept, so a restart finds it. */
  playState(): Promise<PlayState | null>;
  /** The level to suggest, the levels a new game can have with a line for each, and whether three wins offer the next. */
  playSuggestion(): Promise<PlaySuggestion>;
  /** Whose games Easy, Mid and Best come from, and how a Remake stands (Step 10aj). */
  humanStatus(): Promise<HumanStatus>;
  /** Starts making the bot of a speed (`bullet`, `blitz`, `rapid`, `classical`, `mixed`) from the last analysed games; returns at once, `humanStatus` tells how far it is. */
  humanRemake(speed: string): Promise<void>;
  /** Starts a game; the engine moves first when it is its turn. Rejects with `game_in_progress` while another is live. */
  playNew(start: PlayStart): Promise<PlayState>;
  /** His move (UCI); the answer already holds the engine's reply. */
  playMove(uci: string): Promise<PlayState>;
  /** Asks the engine for its move again after `problem` said it could not answer. */
  playEngineMove(): Promise<PlayState>;
  playResign(): Promise<PlayState>;
  /** Changes the assist level, only before his first move (Step 10af). */
  playSetAssist(assist: string, custom: string[]): Promise<PlayState>;
  /** Switches the engine's pace for the game in progress: on, it takes as long as its opponents did (Step 10ax). */
  playSetPace(on: boolean): Promise<PlayState>;
  /** Takes back his last move and the engine's reply; a reply being worked out is stopped. */
  playUndo(): Promise<PlayState>;
  /** A drill goes back to just before the move that let its result go (Step 10bs). */
  drillBack(): Promise<PlayState>;
  /** Works out the eval bar and the card of his last move, for the levels that have them. */
  playCard(): Promise<PlayState>;
  /** A hint: the piece to move, and on the second call for a position the square too. */
  playHint(): Promise<PlayHint>;
  /** Who covers each square, what of `side`'s can be taken and the moves that stop it (Step 10ah). */
  squareControl(fen: string, side: 'white' | 'black'): Promise<SquareControl>;
  /** The endgame drills of his analysed games, spoiled first (Step 10l). */
  drillsList(): Promise<DrillList>;
  /** Starts a drill as the live game. */
  drillStart(start: DrillStart): Promise<PlayState>;
  /** Book lines whose names hold every word of `text` (Step 10ae). */
  bookLines(text: string): Promise<BookLineView[]>;
  /** His most played openings with each colour. */
  bookOpenings(): Promise<OwnOpeningView[]>;
  /** Stops both clocks of a timed game (Step 10ad). */
  playPause(): Promise<PlayState>;
  /** Starts the clocks again after a pause or a restart. */
  playResume(): Promise<PlayState>;
  /** The move the opponent would make if it were their turn. */
  /** What the other side threatens, or null when nothing is threatened (Step 10al). */
  playThreats(): Promise<PlayThreat | null>;
  /** The endgame tablebase files on this computer, and the download that fills them (Step 10al). */
  tablebaseStatus(): Promise<TablebaseStatus>;
  tablebaseDownload(): Promise<TablebaseStatus>;
  tablebaseCancel(): Promise<TablebaseStatus>;
  tablebaseRemove(): Promise<TablebaseStatus>;
  /** Saves the finished game as an engine game (never in your numbers); resolves with its id. */
  playSave(): Promise<number>;
  playDiscard(): Promise<void>;
  /** All puzzles with their review dates; the ones due today come first. */
  listPuzzles(): Promise<PuzzleList>;
  getPuzzle(id: number): Promise<PuzzleView>;
  /** The square of the piece that should move at `step` (0 is his first move, Step 10m). */
  /** `look` is the picture the screen drew (`PuzzleView.look`), so the answer matches the board. */
  puzzleHint(id: number, step: number, look?: string): Promise<PuzzleHint>;
  /** The best move and the engine's line. */
  puzzleSolution(id: number, look?: string): Promise<PuzzleSolution>;
  /**
   * Judges his move at `step` (UCI like `d2d4` or SAN like `d4`). A puzzle can take up to three
   * moves: a right move that leaves more to play comes back with the app's reply and the next
   * position; the review is scheduled when the puzzle ends (Step 10m).
   */
  answerPuzzle(id: number, move: string, step: number, look?: string, tryId?: number | null): Promise<PuzzleAnswer>;
  /** "Train this theme": the five themes with how many Lichess puzzles he solved in each band (Step 10aq). */
  practiceHub(): Promise<PracticeHub>;
  /** The id of the next practice puzzle of a theme, in his band. */
  practiceNext(theme: string): Promise<string>;
  getPracticePuzzle(id: string, theme: string): Promise<PracticeView>;
  practiceHint(id: string, step: number): Promise<PuzzleHint>;
  practiceSolution(id: string): Promise<PuzzleSolution>;
  /** `misses` is how many wrong answers he has given on this puzzle so far. */
  answerPractice(id: string, theme: string, move: string, step: number, misses: number): Promise<PuzzleAnswer>;
  /** The practice theme one of his own puzzles opens; `null` for a puzzle with no theme (no button). */
  moreLikeThis(id: number): Promise<PracticeLink | null>;
  openingsReport(): Promise<OpeningRow[]>;
  /** Your openings as two lists, one per colour: each family with its variations (Step 10p). */
  openingFamilies(): Promise<OpeningFamilies>;
  /** The tree of your moves in one family with one colour; `side` is `white` or `black` (Step 10p). */
  openingTree(family: string, side: string): Promise<OpeningTree>;
  /** One opening with one colour as its own page: the line, his score, best and worst game, variations (Step 10ax). */
  openingPage(family: string, side: string): Promise<OpeningPage>;
  /** The search over the whole book: openings and variations by name, with his score in each he played (Step 10ax). */
  openingFind(text: string, side: string): Promise<OpeningHit[]>;
  /** The drill lines of his habits, the ones due now apart from the rest (Step 10q). */
  drillLines(): Promise<DrillLines>;
  /** One line to run, by its id. */
  drillLine(id: string): Promise<DrillLineView>;
  /** A finished run: how many wrong moves it took. Schedules the line unless it is practice. */
  answerDrill(id: string, misses: number): Promise<DrillAnswer>;
  /** The openings learned with "Learn it", those that come back first at the top (Step 10br). */
  lessons(): Promise<LessonRow[]>;
  /** One lesson by its id, `white:Scotch Game` or `white:Scotch Game: Lolli Variation`. */
  lesson(id: string): Promise<LessonView>;
  /** A lesson played from memory to its end: it comes back on a later day, unless this was practice. */
  finishLesson(id: string, misses: number): Promise<DrillAnswer>;
  dashboard(): Promise<Dashboard>;
  /**
   * The Progress page (Step 10s): his weaknesses ranked, the bars of his newest 20 games against the
   * 20 before, and Show me and Train this for each group. `all` counts every game in the top card and
   * the game lists, not the newest 100.
   */
  progressPage(all: boolean): Promise<ProgressPage>;
  /**
   * The Today page (Step 10t): what is due, five new puzzles from the weakness he can train, one
   * game worth a look, the fetch status and the steps of one session. `analysed` is 0 until a game
   * is analysed, and Start stays the Welcome page then.
   */
  todayPage(): Promise<TodayPage>;
  /** Notes that the review of an own game was opened today, so Today offers another game. */
  markReviewed(game: number): Promise<void>;
  /** Puts a star on one of the user's games or takes it off (Step 10br). */
  setStar(game: number, on: boolean): Promise<void>;
  /** Asks the release page whether a newer version exists (only when the person presses the button). */
  checkUpdate(): Promise<UpdateInfo>;
  /** Downloads and installs the newer version, then restarts the app. */
  installUpdate(): Promise<void>;
}

/** A failure the screens can show: it carries the stable `code` and the sentence for the person. */
export class ApiFailure extends Error {
  readonly error: ApiError;

  constructor(error: ApiError) {
    super(error.message);
    this.name = 'ApiFailure';
    this.error = error;
  }
}

function isApiError(value: unknown): value is ApiError {
  return (
    typeof value === 'object' &&
    value !== null &&
    'code' in value &&
    'message' in value &&
    typeof value.code === 'string' &&
    typeof value.message === 'string'
  );
}

/** Turns whatever was thrown (a Rust `ApiError`, an `Error`, a string) into an `ApiFailure`. */
export function toFailure(thrown: unknown): ApiFailure {
  if (thrown instanceof ApiFailure) {
    return thrown;
  }
  if (isApiError(thrown)) {
    return new ApiFailure(thrown);
  }
  const message = thrown instanceof Error ? thrown.message : String(thrown);
  return new ApiFailure({ code: 'unknown', message });
}
