import { describe, expect, it } from 'vitest';
import { ApiFailure } from './client';
import {
  FakeClient,
  SCENARIOS,
  defaultImportEvents,
  emptySettings,
  fakeFromSearch,
  sampleGames,
  savedSettings,
} from './fake';
import type { ImportProgress } from './types.gen';

describe('FakeClient', () => {
  it('keeps what was saved, trimmed, and says what it was asked', async () => {
    const client = new FakeClient();
    expect(await client.getSettings()).toEqual(emptySettings());
    const saved = await client.saveSettings({
      lichess_username: ' ann ',
      chesscom_username: ' ',
      contact_email: ' a@b.co ',
      engine_depth: 12,
      move_map_depth: 12, show_legal_moves: true, last_assist: 'full', last_custom: [], last_clock: '1800+0', human_engine: 'new', theme: 'system', analyse_newest: 100, analyse_extra: 0, progress_window: 25, progress_speed: '',
    });
    expect(saved).toEqual({
      lichess_username: 'ann',
      chesscom_username: '',
      contact_email: 'a@b.co',
      engine_depth: 12,
      move_map_depth: 12, show_legal_moves: true, last_assist: 'full', last_custom: [], last_clock: '1800+0', human_engine: 'new', theme: 'system', analyse_newest: 100, analyse_extra: 0, progress_window: 25, progress_speed: '',
    });
    expect(await client.getSettings()).toEqual(saved);
    await client.listGames({ offset: 0, limit: 5 });
    expect(client.calls).toEqual(['getSettings', 'saveSettings: ann ', 'getSettings', 'listGames:0:5']);
  });

  it('pages the games and reports the total', async () => {
    const client = new FakeClient({ games: sampleGames(12) });
    const page = await client.listGames({ offset: 10, limit: 5 });
    expect(page.games).toHaveLength(2);
    expect(page.total).toBe(12);
  });

  it('plays the import events in order and resolves with the summary', async () => {
    const client = new FakeClient({ gamesAfterImport: sampleGames(3) });
    const seen: ImportProgress[] = [];
    const summary = await client.importGames((p) => seen.push(p));
    expect(seen).toEqual(defaultImportEvents());
    expect(summary.sites[0]?.new).toBe(3);
    expect((await client.listGames({ offset: 0, limit: 10 })).total).toBe(3);
  });

  it('waits between events when asked to', async () => {
    const client = new FakeClient({ stepMs: 1 });
    const started = Date.now();
    await client.importGames(() => undefined);
    expect(Date.now() - started).toBeGreaterThanOrEqual(5);
  });

  it('rejects when the import ends in a failed event', async () => {
    const client = new FakeClient({
      importEvents: [{ kind: 'failed', error: { code: 'x', message: 'It broke.' } }],
    });
    await expect(client.importGames(() => undefined)).rejects.toBeInstanceOf(ApiFailure);
  });

  it('fails the calls it is told to fail', async () => {
    const error = { code: 'store_failed', message: 'nope' };
    const client = new FakeClient({ fail: { getSettings: error, listGames: error, importGames: error, saveSettings: error } });
    await expect(client.getSettings()).rejects.toMatchObject({ error });
    await expect(client.saveSettings(emptySettings())).rejects.toMatchObject({ error });
    await expect(client.listGames({ offset: 0, limit: 1 })).rejects.toMatchObject({ error });
    await expect(client.importGames(() => undefined)).rejects.toMatchObject({ error });
  });

  it('never answers a call that is set to hang, and goes quiet after holdAfter events', async () => {
    const hung = new FakeClient({ hang: ['getSettings'] });
    const outcome = await Promise.race([
      hung.getSettings().then(() => 'answered'),
      new Promise((resolve) => setTimeout(() => resolve('waiting'), 20)),
    ]);
    expect(outcome).toBe('waiting');
    const held = new FakeClient({ holdAfter: 2 });
    const seen: ImportProgress[] = [];
    void held.importGames((p) => seen.push(p));
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(seen.map((p) => p.kind)).toEqual(['fetching', 'fetched']);
  });
});

describe('legal moves of the sample drill (B-201)', () => {
  const afterE4 = 'rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 1';
  it('are used only when the client has a drill: the game review needs every move of the same position', async () => {
    const plain = await new FakeClient().legalMoves(afterE4);
    expect(plain.length).toBeGreaterThan(3);
    const drill = await new FakeClient({ drills: 'due' }).legalMoves(afterE4);
    expect(drill.map((m) => m.uci)).toEqual(['d7d5', 'e7e5', 'g8f6']);
  });
});

describe('scenarios', () => {
  it('has one for every state the screenshots need', () => {
    expect(Object.keys(SCENARIOS).sort()).toEqual(
      [
        'all-done',
        'analysed',
        'analysing',
        'big-account',
        'big450',
        'bots-mixed',
        'bots-rapid',
        'card-pictures',
        'cards',
        'drills',
        'drills-later',
        'engine-missing',
        'failing',
        'fresh',
        'history',
        'hub',
        'import-fails',
        'importing',
        'learned',
        'loading',
        'long',
        'many',
        'map-fails',
        'one-left',
        'quick-flag',
        'ready',
        'returning',
        'slow-map',
        'stars',
        'steady',
        'thin0',
        'thin1',
        'thin8',
        'study',
        'study-card',
        'two-move',
        'two-tabs',
        'unanalysed',
        'update-fails',
        'update-found',
        'variants',
        'queued',
        'take',
      ].sort(),
    );
    expect(savedSettings().lichess_username).not.toBe('');
  });

  it('has a cards scenario with two pages, some analysed, one failed and the rest waiting (Step 10g)', async () => {
    const client = fakeFromSearch('?scenario=cards');
    const first = await client.listGameCards({ offset: 0, limit: 50 });
    expect(first.total).toBe(60);
    expect(first.cards).toHaveLength(50);
    const rest = await client.listGameCards({ offset: 50, limit: 50 });
    expect(rest.cards).toHaveLength(10);
    const states = new Set([...first.cards, ...rest.cards].map((c) => c.state));
    expect([...states].sort()).toEqual(['analysed', 'failed', 'waiting']);
    await client.openGameLink('https://lichess.org/g0000001');
    expect(client.calls).toContain('openGameLink:https://lichess.org/g0000001');
  });

  it('deletes a game for good: it leaves the list, and a game that is not there is refused (Step 10ax)', async () => {
    const client = fakeFromSearch('?scenario=cards');
    const first = await client.listGameCards({ offset: 0, limit: 50 });
    const id = first.cards[0]?.id ?? 0;
    await client.deleteGame(id);
    const after = await client.listGameCards({ offset: 0, limit: 50 });
    expect(after.total).toBe(59);
    expect(after.cards.some((c) => c.id === id)).toBe(false);
    await expect(client.deleteGame(id)).rejects.toMatchObject({ error: { code: 'game_not_found' } });
  });

  it('keeps the score against each opponent from the games saved (Step 10ax)', async () => {
    const client = fakeFromSearch('?scenario=cards');
    const empty = (await client.playSuggestion()).records;
    expect(empty.map((r) => r.opponent)).toEqual(['easy', 'mid', 'best', 'stockfish']);
    expect(empty.every((r) => r.won + r.drawn + r.lost === 0 && r.last === null)).toBe(true);
    await client.playNew({ fen: null, color: 'white', level: 18, assist: null, custom: [], clock: null, book_line: null });
    await client.playResign();
    await client.playSave();
    await client.playNew({ fen: null, color: 'white', level: 9, assist: null, custom: [], clock: null, book_line: null });
    await client.playResign();
    await client.playSave();
    const [easy, mid, , stockfish] = (await client.playSuggestion()).records;
    expect(easy?.last).toBeNull();
    expect([mid?.won, mid?.drawn, mid?.lost, mid?.last?.outcome, mid?.last?.label]).toEqual([0, 0, 1, 'lost', 'Mid']);
    expect([stockfish?.lost, stockfish?.last?.label]).toEqual([1, 'Stockfish 1320']);
  });

  it('keeps the engine\'s pace: on with a clock, off without, changed any time, none for Stockfish (Step 10ax)', async () => {
    const client = fakeFromSearch('?scenario=cards');
    const start = { fen: null, color: 'white', level: 18, assist: null, custom: [], clock: 'unlimited', book_line: null };
    expect((await client.playNew(start)).pace).toBe(false);
    expect((await client.playSetPace(true)).pace).toBe(true);
    await client.playDiscard();
    expect((await client.playNew({ ...start, clock: '600+0' })).pace).toBe(true);
    await client.playDiscard();
    expect((await client.playNew({ ...start, clock: '600+0', pace: false })).pace).toBe(false);
    await client.playDiscard();
    expect((await client.playNew({ ...start, level: 9 })).pace).toBeNull();
    await expect(client.playSetPace(true)).rejects.toMatchObject({ error: { code: 'pace_not_here' } });
  });

  it('has scenarios for the Step 9 settings states', async () => {
    const missing = await fakeFromSearch('?scenario=engine-missing').getAppInfo();
    expect(missing.engine_found).toBe(false);
    expect(missing.engine_problem).toContain('Reinstall');
    expect((await fakeFromSearch('?scenario=update-found').checkUpdate()).available).toBe('1.1.0');
    await expect(fakeFromSearch('?scenario=update-fails').checkUpdate()).rejects.toMatchObject({ error: { code: 'update_failed' } });
  });

  it('is chosen from the page address, with fresh as the default', async () => {
    expect((await fakeFromSearch('').getSettings()).lichess_username).toBe('');
    expect((await fakeFromSearch('?scenario=returning').getSettings()).lichess_username).toBe('ann_plays');
    expect(() => fakeFromSearch('?scenario=nope')).toThrow(/unknown scenario nope; known: /);
  });

  it('shows sample games with every kind of result and some without an opening', () => {
    const games = sampleGames(6);
    expect(new Set(games.map((g) => g.result))).toEqual(new Set(['1-0', '0-1', '1/2-1/2']));
    expect(games.some((g) => g.opening_eco === null)).toBe(true);
    expect(games[0]?.id).toBe(6);
  });
});
