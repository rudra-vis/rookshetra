import { beforeEach, describe, expect, it, vi } from 'vitest';
import { ApiFailure } from './client';
import { ANALYSIS_EVENT, PROGRESS_EVENT, TauriClient } from './tauri';
import type { ImportProgress } from './types.gen';

const invoke = vi.fn();
const unlisten = vi.fn();
let emit: (payload: ImportProgress) => void = () => undefined;
const listen = vi.fn((_event: string, handler: (e: { payload: ImportProgress }) => void) => {
  emit = (payload) => {
    handler({ payload });
  };
  return Promise.resolve(unlisten);
});

vi.mock('@tauri-apps/api/core', () => ({
  invoke: (command: string, args?: Record<string, unknown>) => invoke(command, args) as unknown,
}));
vi.mock('@tauri-apps/api/event', () => ({
  listen: (event: string, handler: (e: { payload: ImportProgress }) => void) => listen(event, handler),
}));

beforeEach(() => {
  invoke.mockReset();
  unlisten.mockReset();
  listen.mockClear();
});

describe('TauriClient', () => {
  it('calls the commands with the names and arguments the Rust side registers', async () => {
    const client = new TauriClient();
    invoke.mockResolvedValue({ lichess_username: 'ann', chesscom_username: '', contact_email: '', engine_depth: 16, move_map_depth: 12, show_legal_moves: true, last_assist: 'full', last_custom: [], last_clock: '1800+0', human_engine: 'new', theme: 'system', analyse_newest: 100, analyse_extra: 0, progress_window: 25, progress_speed: '' });
    await client.getSettings();
    await client.saveSettings({ lichess_username: 'ann', chesscom_username: '', contact_email: '', engine_depth: 16, move_map_depth: 12, show_legal_moves: true, last_assist: 'full', last_custom: [], last_clock: '1800+0', human_engine: 'new', theme: 'system', analyse_newest: 100, analyse_extra: 0, progress_window: 25, progress_speed: '' });
    invoke.mockResolvedValue({ games: [], total: 0 });
    await client.listGames({ offset: 0, limit: 50 });
    expect(invoke.mock.calls).toEqual([
      ['get_settings', undefined],
      ['save_settings', { settings: { lichess_username: 'ann', chesscom_username: '', contact_email: '', engine_depth: 16, move_map_depth: 12, show_legal_moves: true, last_assist: 'full', last_custom: [], last_clock: '1800+0', human_engine: 'new', theme: 'system', analyse_newest: 100, analyse_extra: 0, progress_window: 25, progress_speed: '' } }],
      ['list_games', { page: { offset: 0, limit: 50 } }],
    ]);
  });

  it('asks for cards and opens a game link with the command names the Rust side registers (Step 10g)', async () => {
    const client = new TauriClient();
    invoke.mockResolvedValue({ cards: [], total: 0 });
    await client.listGameCards({ offset: 50, limit: 50 });
    invoke.mockResolvedValue(null);
    await client.openGameLink('https://lichess.org/AbCd1234');
    expect(invoke.mock.calls).toEqual([
      ['list_game_cards', { page: { offset: 50, limit: 50 } }],
      ['open_game_link', { url: 'https://lichess.org/AbCd1234' }],
    ]);
  });

  it('downloads a game and deletes one with the command names the Rust side registers (Step 10ax)', async () => {
    const client = new TauriClient();
    invoke.mockResolvedValue('/home/ann/Downloads/a.pgn');
    await client.savePgn(7);
    invoke.mockResolvedValue(null);
    await client.deleteGame(7);
    await client.canTake(7, 4);
    expect(invoke.mock.calls).toEqual([
      ['save_pgn', { gameId: 7 }],
      ['delete_game', { gameId: 7 }],
      ['can_take', { gameId: 7, ply: 4 }],
    ]);
  });

  it('asks for study cards and imports a file with the command names the Rust side registers (Step 10w)', async () => {
    const client = new TauriClient();
    invoke.mockResolvedValue({ cards: [], total: 0 });
    await client.listStudyCards({ offset: 0, limit: 50 });
    invoke.mockResolvedValue({ added: 1, already_there: 0, failed: [], summary: '1 added' });
    await client.importPgnFile('[Event "x"]\n\n1. e4 *');
    expect(invoke.mock.calls).toEqual([
      ['list_study_cards', { page: { offset: 0, limit: 50 } }],
      ['import_pgn_file', { text: '[Event "x"]\n\n1. e4 *' }],
    ]);
  });

  it('searches with the command name and argument names the Rust side registers (Step 10i)', async () => {
    invoke.mockResolvedValue({ cards: [], total: 0, view: 'own', understood: [], not_understood: [] });
    await new TauriClient().searchGames('lost black', { offset: 0, limit: 50 }, 330);
    expect(invoke.mock.calls).toEqual([
      ['search_games', { text: 'lost black', page: { offset: 0, limit: 50 }, utcOffsetMinutes: 330 }],
    ]);
  });

  it('asks for moments with the command names and argument names the Rust side registers (Step 10ar)', async () => {
    invoke.mockResolvedValue({ total: 0, games: 0, next: 0, read: [], skipped: [], unknown: [], moments: [] });
    const client = new TauriClient();
    await client.searchMoments('lost huge castle', { offset: 50, limit: 20 });
    await client.momentFacets('lost');
    expect(invoke.mock.calls).toEqual([
      ['search_moments', { text: 'lost huge castle', page: { offset: 50, limit: 20 } }],
      ['moment_facets', { text: 'lost' }],
    ]);
  });

  it('turns a rejected command into an ApiFailure with the code and sentence', async () => {
    invoke.mockRejectedValue({ code: 'invalid_username', message: 'A Lichess name has 2 to 30 letters.' });
    const failure = await new TauriClient().getSettings().catch((e: unknown) => e);
    expect(failure).toBeInstanceOf(ApiFailure);
    expect((failure as ApiFailure).error.code).toBe('invalid_username');
    invoke.mockRejectedValue('no such command');
    await expect(new TauriClient().getSettings()).rejects.toMatchObject({
      error: { code: 'unknown', message: 'no such command' },
    });
  });

  it('listens before it starts, passes every event on and resolves with the summary', async () => {
    const order: string[] = [];
    listen.mockImplementationOnce((event, handler) => {
      order.push(`listen:${event}`);
      emit = (payload) => {
        handler({ payload });
      };
      return Promise.resolve(unlisten);
    });
    invoke.mockImplementation((command: string) => {
      order.push(`invoke:${command}`);
      return Promise.resolve(null);
    });
    const seen: ImportProgress[] = [];
    const summary = {
      sites: [{ site: 'lichess' as const, fetched: 2, new: 2, skipped: 0 }],
      failures: [],
    };
    const promise = new TauriClient().importGames((p) => seen.push(p));
    await vi.waitFor(() => {
      expect(order).toEqual([`listen:${PROGRESS_EVENT}`, 'invoke:start_import']);
    });
    emit({ kind: 'fetching', site: 'lichess' });
    emit({ kind: 'finished', summary });
    await expect(promise).resolves.toEqual(summary);
    expect(seen.map((p) => p.kind)).toEqual(['fetching', 'finished']);
    expect(unlisten).toHaveBeenCalledTimes(1);
  });

  it('rejects with the failure of a failed import and stops listening', async () => {
    invoke.mockResolvedValue(null);
    const promise = new TauriClient().importGames(() => undefined);
    await vi.waitFor(() => {
      expect(invoke).toHaveBeenCalledWith('start_import', undefined);
    });
    emit({ kind: 'failed', error: { code: 'rate_limited', message: 'Slow down.' } });
    await expect(promise).rejects.toMatchObject({ error: { code: 'rate_limited' } });
    expect(unlisten).toHaveBeenCalledTimes(1);
  });

  it('rejects at once, and stops listening, when the import cannot start', async () => {
    invoke.mockRejectedValue({ code: 'import_running', message: 'An import is already running.' });
    await expect(new TauriClient().importGames(() => undefined)).rejects.toMatchObject({
      error: { code: 'import_running' },
    });
    expect(unlisten).toHaveBeenCalledTimes(1);
  });

  it('calls the Step 8 commands with the names and arguments the Rust side registers', async () => {
    const client = new TauriClient();
    invoke.mockResolvedValue(null);
    await client.getAppInfo();
    await client.reviewGame(7);
    await client.legalMoves('some fen');
    await client.moveMap('some fen', { game_id: 7, ply: 4 });
    await client.moveMap('other fen');
    await client.cancelMoveMap();
    await client.exploreSteps('some fen', ['e2e4']);
    await client.openExplore({ fen: 'some fen', line: [], played: null, side: 'white', title: 'Explore', history: null });
    await client.playState();
    await client.playSuggestion();
    await client.humanStatus();
    await client.humanRemake('rapid');
    await client.playNew({ fen: null, color: 'white', level: 3, assist: null, custom: [], clock: null, book_line: null });
    await client.playSetPace(true);
    await client.playMove('e2e4');
    await client.playEngineMove();
    await client.playResign();
    await client.playSave();
    await client.playDiscard();
    await client.listPuzzles();
    await client.getPuzzle(3);
    await client.puzzleHint(3, 1);
    await client.puzzleSolution(3);
    await client.answerPuzzle(3, 'd4', 1);
    await client.openingsReport();
    await client.openingFamilies();
    await client.openingTree('Scandinavian Defense', 'black');
    await client.drillLines();
    await client.drillLine('black:e2e4');
    await client.answerDrill('black:e2e4', 1);
    await client.lessons();
    await client.lesson('white:Scotch Game');
    await client.finishLesson('white:Scotch Game', 2);
    await client.dashboard();
    await client.todayPage();
    await client.markReviewed(275);
    await client.setStar(275, true);
    await client.checkUpdate();
    await client.installUpdate();
    expect(invoke.mock.calls).toEqual([
      ['get_app_info', undefined],
      ['review_game', { gameId: 7 }],
      ['legal_moves', { fen: 'some fen' }],
      ['move_map', { fen: 'some fen', context: { game_id: 7, ply: 4 }, history: null }],
      ['move_map', { fen: 'other fen', context: null, history: null }],
      ['cancel_move_map', undefined],
      ['explore_steps', { fen: 'some fen', line: ['e2e4'] }],
      ['open_explore', { start: { fen: 'some fen', line: [], played: null, side: 'white', title: 'Explore', history: null } }],
      ['play_state', undefined],
      ['play_suggestion', undefined],
      ['human_status', undefined],
      ['human_remake', { speed: 'rapid' }],
      ['play_new', { start: { fen: null, color: 'white', level: 3, assist: null, custom: [], clock: null, book_line: null } }],
      ['play_set_pace', { on: true }],
      ['play_move', { uci: 'e2e4' }],
      ['play_engine_move', undefined],
      ['play_resign', undefined],
      ['play_save', undefined],
      ['play_discard', undefined],
      ['list_puzzles', undefined],
      ['get_puzzle', { id: 3 }],
      ['puzzle_hint', { id: 3, step: 1, look: undefined }],
      ['puzzle_solution', { id: 3, look: undefined }],
      ['answer_puzzle', { id: 3, mv: 'd4', step: 1, look: null, tryId: null }],
      ['openings_report', undefined],
      ['opening_families', undefined],
      ['opening_tree', { family: 'Scandinavian Defense', side: 'black' }],
      ['drill_lines', undefined],
      ['drill_line', { id: 'black:e2e4' }],
      ['answer_drill', { id: 'black:e2e4', misses: 1 }],
      ['lessons', undefined],
      ['lesson', { id: 'white:Scotch Game' }],
      ['finish_lesson', { id: 'white:Scotch Game', misses: 2 }],
      ['dashboard', undefined],
      ['today_page', undefined],
      ['mark_reviewed', { game: 275 }],
      ['set_star', { game: 275, on: true }],
      ['check_update', undefined],
      ['install_update', undefined],
    ]);
  });

  it('listens before it starts an analysis, passes the events on and resolves with the summary', async () => {
    const order: string[] = [];
    let send: (payload: unknown) => void = () => undefined;
    listen.mockImplementationOnce((event, handler) => {
      order.push(`listen:${event}`);
      send = (payload) => {
        handler({ payload } as { payload: ImportProgress });
      };
      return Promise.resolve(unlisten);
    });
    invoke.mockImplementation((command: string, args?: Record<string, unknown>) => {
      order.push(`invoke:${command}:${JSON.stringify(args)}`);
      return Promise.resolve(null);
    });
    const seen: string[] = [];
    const summary = { game_id: 7, positions: 11, inaccuracies: 1, mistakes: 1, blunders: 0, puzzles_created: 2 };
    const promise = new TauriClient().analyseGame(7, (p) => seen.push(p.kind));
    await vi.waitFor(() => {
      expect(order).toEqual([`listen:${ANALYSIS_EVENT}`, 'invoke:start_analysis:{"gameId":7}']);
    });
    send({ kind: 'analysing', game_id: 7, done: 1, total: 11 });
    send({ kind: 'finished', summary });
    await expect(promise).resolves.toEqual(summary);
    expect(seen).toEqual(['analysing', 'finished']);
    expect(unlisten).toHaveBeenCalledTimes(1);
  });

  it('rejects with the reason when an analysis fails or cannot start', async () => {
    let send: (payload: unknown) => void = () => undefined;
    listen.mockImplementationOnce((_event, handler) => {
      send = (payload) => {
        handler({ payload } as { payload: ImportProgress });
      };
      return Promise.resolve(unlisten);
    });
    invoke.mockResolvedValue(null);
    const promise = new TauriClient().analyseGame(1, () => undefined);
    await vi.waitFor(() => {
      expect(invoke).toHaveBeenCalledWith('start_analysis', { gameId: 1 });
    });
    send({ kind: 'failed', error: { code: 'engine_failed', message: 'No engine.' } });
    await expect(promise).rejects.toMatchObject({ error: { code: 'engine_failed' } });
    invoke.mockRejectedValue({ code: 'analysis_running', message: 'An analysis is already running.' });
    await expect(new TauriClient().analyseGame(1, () => undefined)).rejects.toMatchObject({
      error: { code: 'analysis_running' },
    });
  });
});
