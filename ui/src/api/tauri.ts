// The only file that talks to Tauri. A guard test fails if any other file imports @tauri-apps/api.
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { type ApiClient, toFailure } from './client';
import type {
  DrillAnswer,
  DrillLines,
  DrillLineView,
  DrillList,
  DrillStart,
  BookLineView,
  OwnOpeningView,
  AnalysisProgress,
  AnalysisSummary,
  AppInfo,
  Dashboard,
  ExploreStart,
  ExploreStep,
  GameCardList,
  GameList,
  GameSearchResult,
  MomentFacets,
  MomentList,
  ProgressPage,
  TodayPage,
  SearchFacets,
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
  SquareControl,
  PlaySuggestion,
  HumanStatus,
  PuzzleAnswer,
  PuzzleHint,
  PracticeHub,
  PracticeLink,
  PracticeView,
  PuzzleList,
  PuzzleSolution,
  PuzzleView,
  QueueStatus,
  Settings,
  Trap,
  UpdateInfo,
} from './types.gen';

/** The event the desktop app sends for each import step (see crates/coach-desktop/src/main.rs). */
export const PROGRESS_EVENT = 'import-progress';
/** The event the desktop app sends for each analysis step. */
export const ANALYSIS_EVENT = 'analysis-progress';
/** The event the desktop app sends whenever the background analysis queue changes. */
export const QUEUE_EVENT = 'queue-progress';

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args);
  } catch (thrown) {
    throw toFailure(thrown);
  }
}

export class TauriClient implements ApiClient {
  getSettings(): Promise<Settings> {
    return call<Settings>('get_settings');
  }

  saveSettings(settings: Settings): Promise<Settings> {
    return call<Settings>('save_settings', { settings });
  }

  listGames(page: GamePage): Promise<GameList> {
    return call<GameList>('list_games', { page });
  }

  listGameCards(page: GamePage): Promise<GameCardList> {
    return call<GameCardList>('list_game_cards', { page });
  }

  searchGames(text: string, page: GamePage, utcOffsetMinutes: number, sort?: string): Promise<GameSearchResult> {
    return call<GameSearchResult>('search_games', sort === undefined ? { text, page, utcOffsetMinutes } : { text, page, utcOffsetMinutes, sort });
  }

  searchFacets(text: string, utcOffsetMinutes: number): Promise<SearchFacets> {
    return call<SearchFacets>('search_facets', { text, utcOffsetMinutes });
  }

  searchMoments(text: string, page: GamePage): Promise<MomentList> {
    return call<MomentList>('search_moments', { text, page });
  }

  momentFacets(text: string): Promise<MomentFacets> {
    return call<MomentFacets>('moment_facets', { text });
  }

  listStudyCards(page: GamePage): Promise<GameCardList> {
    return call<GameCardList>('list_study_cards', { page });
  }

  importPgnFile(text: string): Promise<PgnImportResult> {
    return call<PgnImportResult>('import_pgn_file', { text });
  }

  async openGameLink(url: string): Promise<void> {
    await call<null>('open_game_link', { url });
  }

  async toggleFullScreen(): Promise<void> {
    await call<null>('toggle_full_screen');
  }

  async openSiteLink(url: string): Promise<void> {
    await call<null>('open_site_link', { url });
  }

  checkUpdate(): Promise<UpdateInfo> {
    return call<UpdateInfo>('check_update');
  }

  async installUpdate(): Promise<void> {
    await call<null>('install_update');
  }

  getAppInfo(): Promise<AppInfo> {
    return call<AppInfo>('get_app_info');
  }

  reviewGame(gameId: number): Promise<GameReview> {
    return call<GameReview>('review_game', { gameId });
  }

  canTake(gameId: number, ply: number): Promise<Trap | null> {
    return call<Trap | null>('can_take', { gameId, ply });
  }

  savePgn(gameId: number): Promise<string> {
    return call<string>('save_pgn', { gameId });
  }

  async deleteGame(gameId: number): Promise<void> {
    await call<null>('delete_game', { gameId });
  }

  legalMoves(fen: string): Promise<LegalMove[]> {
    return call<LegalMove[]>('legal_moves', { fen });
  }

  moveMap(fen: string, context?: MapContext, history?: MoveHistory): Promise<MoveMapView> {
    return call<MoveMapView>('move_map', { fen, context: context ?? null, history: history ?? null });
  }

  async cancelMoveMap(): Promise<void> {
    await call<null>('cancel_move_map');
  }

  exploreSteps(fen: string, line: string[]): Promise<ExploreStep[]> {
    return call<ExploreStep[]>('explore_steps', { fen, line });
  }

  async openExplore(start: ExploreStart): Promise<void> {
    await call<null>('open_explore', { start });
  }

  playState(): Promise<PlayState | null> {
    return call<PlayState | null>('play_state');
  }

  playSuggestion(): Promise<PlaySuggestion> {
    return call<PlaySuggestion>('play_suggestion');
  }

  humanStatus(): Promise<HumanStatus> {
    return call<HumanStatus>('human_status');
  }

  async humanRemake(speed: string): Promise<void> {
    await call<null>('human_remake', { speed });
  }

  playNew(start: PlayStart): Promise<PlayState> {
    return call<PlayState>('play_new', { start });
  }

  playMove(uci: string): Promise<PlayState> {
    return call<PlayState>('play_move', { uci });
  }

  playEngineMove(): Promise<PlayState> {
    return call<PlayState>('play_engine_move');
  }

  playSetAssist(assist: string, custom: string[]): Promise<PlayState> {
    return call<PlayState>('play_set_assist', { assist, custom });
  }

  playSetPace(on: boolean): Promise<PlayState> {
    return call<PlayState>('play_set_pace', { on });
  }

  playUndo(): Promise<PlayState> {
    return call<PlayState>('play_undo');
  }

  drillBack(): Promise<PlayState> {
    return call<PlayState>('drill_back');
  }

  playCard(): Promise<PlayState> {
    return call<PlayState>('play_card');
  }

  playHint(): Promise<PlayHint> {
    return call<PlayHint>('play_hint');
  }

  playThreats(): Promise<PlayThreat | null> {
    return call<PlayThreat | null>('play_threats');
  }

  tablebaseStatus(): Promise<TablebaseStatus> {
    return call<TablebaseStatus>('tablebase_status');
  }

  tablebaseDownload(): Promise<TablebaseStatus> {
    return call<TablebaseStatus>('tablebase_download');
  }

  tablebaseCancel(): Promise<TablebaseStatus> {
    return call<TablebaseStatus>('tablebase_cancel');
  }

  tablebaseRemove(): Promise<TablebaseStatus> {
    return call<TablebaseStatus>('tablebase_remove');
  }

  squareControl(fen: string, side: 'white' | 'black'): Promise<SquareControl> {
    return call<SquareControl>('square_control', { fen, side });
  }

  drillsList(): Promise<DrillList> {
    return call<DrillList>('drills_list');
  }

  drillStart(start: DrillStart): Promise<PlayState> {
    return call<PlayState>('drill_start', { start });
  }

  bookLines(text: string): Promise<BookLineView[]> {
    return call<BookLineView[]>('book_lines', { text });
  }

  bookOpenings(): Promise<OwnOpeningView[]> {
    return call<OwnOpeningView[]>('book_openings');
  }

  playPause(): Promise<PlayState> {
    return call<PlayState>('play_pause');
  }

  playResume(): Promise<PlayState> {
    return call<PlayState>('play_resume');
  }

  playResign(): Promise<PlayState> {
    return call<PlayState>('play_resign');
  }

  playSave(): Promise<number> {
    return call<number>('play_save');
  }

  async playDiscard(): Promise<void> {
    await call<null>('play_discard');
  }

  listPuzzles(): Promise<PuzzleList> {
    return call<PuzzleList>('list_puzzles');
  }

  getPuzzle(id: number): Promise<PuzzleView> {
    return call<PuzzleView>('get_puzzle', { id });
  }

  puzzleHint(id: number, step: number, look?: string): Promise<PuzzleHint> {
    return call<PuzzleHint>('puzzle_hint', { id, step, look });
  }

  puzzleSolution(id: number, look?: string): Promise<PuzzleSolution> {
    return call<PuzzleSolution>('puzzle_solution', { id, look });
  }

  answerPuzzle(id: number, move: string, step: number, look?: string, tryId?: number | null): Promise<PuzzleAnswer> {
    return call<PuzzleAnswer>('answer_puzzle', { id, mv: move, step, look: look ?? null, tryId: tryId ?? null });
  }

  practiceHub(): Promise<PracticeHub> {
    return call<PracticeHub>('practice_hub');
  }

  practiceNext(theme: string): Promise<string> {
    return call<string>('practice_next', { theme });
  }

  getPracticePuzzle(id: string, theme: string): Promise<PracticeView> {
    return call<PracticeView>('get_practice_puzzle', { id, theme });
  }

  practiceHint(id: string, step: number): Promise<PuzzleHint> {
    return call<PuzzleHint>('practice_hint', { id, step });
  }

  practiceSolution(id: string): Promise<PuzzleSolution> {
    return call<PuzzleSolution>('practice_solution', { id });
  }

  answerPractice(id: string, theme: string, move: string, step: number, misses: number): Promise<PuzzleAnswer> {
    return call<PuzzleAnswer>('answer_practice', { id, theme, mv: move, step, misses });
  }

  moreLikeThis(id: number): Promise<PracticeLink | null> {
    return call<PracticeLink | null>('more_like_this', { id });
  }

  queueStatus(): Promise<QueueStatus> {
    return call<QueueStatus>('queue_status');
  }

  queuePause(): Promise<QueueStatus> {
    return call<QueueStatus>('queue_pause');
  }

  queueResume(): Promise<QueueStatus> {
    return call<QueueStatus>('queue_resume');
  }

  queueRetry(): Promise<QueueStatus> {
    return call<QueueStatus>('queue_retry');
  }

  analyseMore(): Promise<QueueStatus> {
    return call<QueueStatus>('analyse_more');
  }

  async watchQueue(onStatus: (status: QueueStatus) => void): Promise<() => void> {
    return listen<QueueStatus>(QUEUE_EVENT, (event) => onStatus(event.payload));
  }

  openingsReport(): Promise<OpeningRow[]> {
    return call<OpeningRow[]>('openings_report');
  }

  openingFamilies(): Promise<OpeningFamilies> {
    return call<OpeningFamilies>('opening_families');
  }

  openingPage(family: string, side: string): Promise<OpeningPage> {
    return call<OpeningPage>('opening_page', { family, side });
  }

  openingFind(text: string, side: string): Promise<OpeningHit[]> {
    return call<OpeningHit[]>('opening_find', { text, side });
  }

  openingTree(family: string, side: string): Promise<OpeningTree> {
    return call<OpeningTree>('opening_tree', { family, side });
  }

  drillLines(): Promise<DrillLines> {
    return call<DrillLines>('drill_lines');
  }

  drillLine(id: string): Promise<DrillLineView> {
    return call<DrillLineView>('drill_line', { id });
  }

  answerDrill(id: string, misses: number): Promise<DrillAnswer> {
    return call<DrillAnswer>('answer_drill', { id, misses });
  }

  lessons(): Promise<LessonRow[]> {
    return call<LessonRow[]>('lessons');
  }

  lesson(id: string): Promise<LessonView> {
    return call<LessonView>('lesson', { id });
  }

  finishLesson(id: string, misses: number): Promise<DrillAnswer> {
    return call<DrillAnswer>('finish_lesson', { id, misses });
  }

  dashboard(): Promise<Dashboard> {
    return call<Dashboard>('dashboard');
  }

  todayPage(): Promise<TodayPage> {
    return call<TodayPage>('today_page');
  }

  async markReviewed(game: number): Promise<void> {
    await call<null>('mark_reviewed', { game });
  }

  async setStar(game: number, on: boolean): Promise<void> {
    await call<null>('set_star', { game, on });
  }

  progressPage(all: boolean): Promise<ProgressPage> {
    return call<ProgressPage>('progress_page', { all });
  }

  async analyseGame(
    gameId: number,
    onProgress: (progress: AnalysisProgress) => void,
  ): Promise<AnalysisSummary> {
    let finish: (result: AnalysisSummary | Error) => void = () => undefined;
    const done = new Promise<AnalysisSummary | Error>((resolve) => {
      finish = resolve;
    });
    // listen before starting, so no event can be missed; start_analysis returns at once
    const unlisten = await listen<AnalysisProgress>(ANALYSIS_EVENT, (event) => {
      const progress = event.payload;
      onProgress(progress);
      if (progress.kind === 'finished') {
        finish(progress.summary);
      } else if (progress.kind === 'failed') {
        finish(toFailure(progress.error));
      }
    });
    try {
      await call<null>('start_analysis', { gameId });
      const result = await done;
      if (result instanceof Error) {
        throw result;
      }
      return result;
    } finally {
      unlisten();
    }
  }

  async importGames(onProgress: (progress: ImportProgress) => void): Promise<ImportSummary> {
    let finish: (result: ImportSummary | Error) => void = () => undefined;
    const done = new Promise<ImportSummary | Error>((resolve) => {
      finish = resolve;
    });
    // listen before starting, so no event can be missed; start_import returns at once
    const unlisten = await listen<ImportProgress>(PROGRESS_EVENT, (event) => {
      const progress = event.payload;
      onProgress(progress);
      if (progress.kind === 'finished') {
        finish(progress.summary);
      } else if (progress.kind === 'failed') {
        finish(toFailure(progress.error));
      }
    });
    try {
      await call<null>('start_import');
      const result = await done;
      if (result instanceof Error) {
        throw result;
      }
      return result;
    } finally {
      unlisten();
    }
  }
}
