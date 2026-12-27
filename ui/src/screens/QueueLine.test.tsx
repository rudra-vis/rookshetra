import { act, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';
import type { QueueStatus } from '../api/client';
import { FakeClient, IDLE_QUEUE, sampleGames } from '../api/fake';
import { renderApp, withOverrides } from '../test-utils';
import { describeQueue } from './QueueLine';

const RUNNING: QueueStatus = {
  state: 'running',
  done: 41,
  total: 282,
  current_game: 7,
  game_done: 12,
  game_total: 80,
  seconds_left: 7200,
  time_left: 'about 2 h left',
  failed: 0,
  study_waiting: 0,
  older: 0,
  more: 0,
};

describe('describeQueue', () => {
  it('says what the queue is doing in one line', () => {
    expect(describeQueue(RUNNING)).toBe('Analysing 41 of 282 · about 2 h left');
    expect(describeQueue({ ...RUNNING, time_left: null })).toBe('Analysing 41 of 282');
    expect(describeQueue({ ...RUNNING, state: 'paused' })).toBe('Analysis paused · 41 of 282 done');
    expect(describeQueue({ ...RUNNING, state: 'no_engine' })).toContain('Engine not found');
    expect(describeQueue(IDLE_QUEUE)).toBeNull();
  });
});

describe('QueueLine order of answers', () => {
  it('does not let a slow first answer overwrite a newer event', async () => {
    const client = new FakeClient({ games: sampleGames(3), queue: RUNNING });
    let release: (s: QueueStatus) => void = () => undefined;
    const slow = new Promise<QueueStatus>((resolve) => {
      release = resolve;
    });
    const wrapped = withOverrides(client, {
      queueStatus: () => slow,
      watchQueue: async (onStatus) => {
        // the event comes first, then the old answer
        setTimeout(() => onStatus({ ...RUNNING, done: 50 }), 0);
        setTimeout(() => release({ ...RUNNING, done: 41 }), 20);
        return () => undefined;
      },
    });
    renderApp(wrapped, '/games');
    await waitFor(() =>
      expect(screen.getByLabelText('Background analysis')).toHaveTextContent('Analysing 50 of 282'),
    );
    await new Promise((r) => setTimeout(r, 60));
    expect(screen.getByLabelText('Background analysis')).toHaveTextContent('Analysing 50 of 282');
  });
});

describe('QueueLine on Games and Start', () => {
  it('shows the status line with a Pause button on the games list', async () => {
    renderApp(new FakeClient({ games: sampleGames(3), queue: RUNNING }), '/games');
    const line = await screen.findByLabelText('Background analysis');
    expect(line).toHaveTextContent('Analysing 41 of 282 · about 2 h left');
    expect(screen.getByRole('button', { name: 'Pause' })).toBeEnabled();
  });

  it('shows it on the start screen too', async () => {
    renderApp(new FakeClient({ queue: RUNNING }), '/');
    expect(await screen.findByLabelText('Background analysis')).toHaveTextContent('Analysing 41 of 282');
  });

  it('pauses and resumes with the button', async () => {
    const client = new FakeClient({ games: sampleGames(3), queue: RUNNING });
    renderApp(client, '/games');
    await userEvent.click(await screen.findByRole('button', { name: 'Pause' }));
    expect(await screen.findByText('Analysis paused · 41 of 282 done')).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Resume' }));
    expect(await screen.findByText('Analysing 41 of 282')).toBeInTheDocument();
    expect(client.calls).toEqual(expect.arrayContaining(['queuePause', 'queueResume']));
  });

  it('counts up as the app reports progress', async () => {
    const client = new FakeClient({
      games: sampleGames(3),
      queue: RUNNING,
      queueSteps: [
        { ...RUNNING, done: 42, time_left: 'about 1.9 h left' },
        { ...RUNNING, done: 43, time_left: 'about 1.9 h left' },
      ],
      stepMs: 5,
    });
    renderApp(client, '/games');
    await waitFor(() =>
      expect(screen.getByLabelText('Background analysis')).toHaveTextContent('Analysing 43 of 282'),
    );
  });

  it('shows nothing when there is nothing to analyse', async () => {
    renderApp(new FakeClient({ games: sampleGames(3) }), '/games');
    await screen.findByRole('heading', { name: 'Your games' });
    expect(screen.queryByLabelText('Background analysis')).toBeNull();
  });

  it('is never a reason for the screen to fail', async () => {
    const client = new FakeClient({
      games: sampleGames(3),
      fail: { queueStatus: { code: 'store_failed', message: 'locked' } },
    });
    renderApp(client, '/games');
    expect(await screen.findByRole('heading', { name: 'Your games' })).toBeInTheDocument();
    expect(screen.queryByRole('alert')).toBeNull();
  });

  it('says so when the engine is missing, with Retry and no Pause', async () => {
    renderApp(new FakeClient({ games: sampleGames(3), queue: { ...RUNNING, state: 'no_engine' } }), '/games');
    expect(await screen.findByLabelText('Background analysis')).toHaveTextContent('Engine not found');
    expect(screen.queryByRole('button', { name: 'Pause' })).toBeNull();
    expect(screen.getByRole('button', { name: 'Retry' })).toBeEnabled();
  });

  it('stops listening when the screen goes away', async () => {
    const client = new FakeClient({ games: sampleGames(3), queue: RUNNING });
    const { unmount } = renderApp(client, '/games');
    await screen.findByLabelText('Background analysis');
    unmount();
    await act(async () => {
      await client.queuePause();
    });
    expect(client.calls).toContain('queuePause');
  });
});

describe('QueueLine: a failed game and a missing engine (Step 10f)', () => {
  const FAILED: QueueStatus = { ...IDLE_QUEUE, done: 5, total: 6, failed: 1 };

  it('says in words how many games could not be analysed', () => {
    expect(describeQueue(FAILED)).toBe('1 game could not be analysed');
    expect(describeQueue({ ...FAILED, failed: 3 })).toBe('3 games could not be analysed');
    expect(describeQueue({ ...RUNNING, failed: 2 })).toBe(
      'Analysing 41 of 282 · about 2 h left · 2 games could not be analysed',
    );
  });

  it('keeps the line visible when the only thing left is a failed game, with Retry', async () => {
    const client = new FakeClient({ games: sampleGames(3), queue: FAILED });
    renderApp(client, '/games');
    const line = await screen.findByLabelText('Background analysis');
    expect(line).toHaveTextContent('1 game could not be analysed');
    await userEvent.click(screen.getByRole('button', { name: 'Retry' }));
    await waitFor(() => expect(screen.queryByLabelText('Background analysis')).toBeNull());
    expect(client.calls).toContain('queueRetry');
  });

  it('shows "Engine not found" with a Retry that checks again', async () => {
    const found: QueueStatus = { ...RUNNING, current_game: null, time_left: null };
    const client = new FakeClient({
      games: sampleGames(3),
      queue: { ...IDLE_QUEUE, state: 'no_engine', total: 3 },
      queueAfterRetry: found,
    });
    renderApp(client, '/games');
    const line = await screen.findByLabelText('Background analysis');
    expect(line).toHaveTextContent('Engine not found');
    await userEvent.click(screen.getByRole('button', { name: 'Retry' }));
    expect(await screen.findByText('Analysing 41 of 282')).toBeInTheDocument();
    expect(client.calls).toContain('queueRetry');
  });

  it('shows the line on the start screen too when a game failed', async () => {
    renderApp(new FakeClient({ queue: FAILED }), '/');
    expect(await screen.findByLabelText('Background analysis')).toHaveTextContent(
      '1 game could not be analysed',
    );
  });
});

describe('describeQueue: study games wait behind your own (S10w-9)', () => {
  it('counts study games apart from the games of yours', () => {
    expect(describeQueue({ ...RUNNING, study_waiting: 2 })).toBe('Analysing 41 of 282 · about 2 h left · 2 study games waiting');
    expect(describeQueue({ ...RUNNING, study_waiting: 1 })).toContain('1 study game waiting');
  });

  it('says it is on the study games when yours are all done', () => {
    expect(describeQueue({ ...RUNNING, done: 282, total: 282, time_left: null, study_waiting: 3 })).toBe(
      'Analysing study games · 3 waiting',
    );
  });

  it('S10bp-6: says it is on a game played here when nothing else waits, not "100 of 100"', () => {
    expect(describeQueue({ ...RUNNING, done: 282, total: 282, time_left: null, study_waiting: 0 })).toBe('Analysing a game you played here');
    expect(describeQueue({ ...RUNNING, done: 282, total: 282, time_left: null, study_waiting: 0, failed: 1 })).toBe('Analysing a game you played here · 1 game could not be analysed');
  });

  it('is silent when nothing waits, and mentions study games in a pause', () => {
    expect(describeQueue({ ...RUNNING, state: 'idle', study_waiting: 0, time_left: null })).toBeNull();
    expect(describeQueue({ ...RUNNING, state: 'paused', study_waiting: 2 })).toContain('2 study games waiting');
  });
});
