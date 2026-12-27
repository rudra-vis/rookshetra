import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import { ApiProvider } from '../api/context';
import { FakeClient, defaultImportEvents, savedSettings, sampleGames } from '../api/fake';
import { renderApp } from '../test-utils';
import { describeProgress, describeSummary } from './FetchGames';
import { ImportRunProvider, useImportRun } from './ImportRun';

const BROKEN = { code: 'store_failed', message: 'Cannot read your settings: the file is damaged.' };
const FETCH = { name: 'Fetch new games' };

describe('there is no Import screen any more (S10f-1)', () => {
  it('opens Start for the old /import address', async () => {
    renderApp(new FakeClient({ settings: savedSettings() }), '/import');
    expect(await screen.findByRole('heading', { name: 'Welcome back' })).toBeInTheDocument();
    expect(screen.queryByRole('link', { name: 'Import' })).not.toBeInTheDocument();
  });
});

describe('Start: what is analysed on its own (Step 10ba)', () => {
  it('names the Analyse on its own setting next to Fetch new games', async () => {
    renderApp(new FakeClient({ settings: { ...savedSettings(), analyse_newest: 50 } }), '/');
    expect(await screen.findByText(/analyses the newest 50 games on its own/)).toBeInTheDocument();
    expect(screen.getByRole('link', { name: 'Change it in Settings' })).toHaveAttribute('href', '/settings');
  });

  it('says every game when the setting is all', async () => {
    renderApp(new FakeClient({ settings: { ...savedSettings(), analyse_newest: 0 } }), '/');
    expect(await screen.findByText(/analyses every game on its own/)).toBeInTheDocument();
  });
});

describe('Start: fetching (S10f-3, S10f-5)', () => {
  it('shows the saved names and calls importGames when you press Fetch new games', async () => {
    const client = new FakeClient({ settings: { ...savedSettings(), chesscom_username: 'ann_cc' } });
    renderApp(client, '/');
    expect(await screen.findByText('Lichess: ann_plays · Chess.com: ann_cc')).toBeInTheDocument();
    expect(screen.getByRole('link', { name: 'Change my names' })).toHaveAttribute('href', '/settings');
    await userEvent.click(await screen.findByRole('button', FETCH));
    expect(client.calls).toContain('importGames');
  });

  it('shows a live progress bar, and the button is disabled and says Fetching…', async () => {
    const client = new FakeClient({ settings: savedSettings(), holdAfter: 3 });
    renderApp(client, '/');
    await userEvent.click(await screen.findByRole('button', FETCH));
    const bar = await screen.findByRole('progressbar', { name: 'Import progress' });
    expect(await screen.findByText('Saving your Lichess games: 1 of 3')).toBeInTheDocument();
    expect(bar).toHaveAttribute('aria-valuenow', '33');
    expect(screen.getByRole('button', { name: 'Fetching…' })).toBeDisabled();
  });

  it('starts with a "Starting…" line before the first event', async () => {
    const client = new FakeClient({ settings: savedSettings(), holdAfter: 0 });
    renderApp(client, '/');
    await userEvent.click(await screen.findByRole('button', FETCH));
    expect(await screen.findByText('Starting…')).toBeInTheDocument();
    expect(screen.getByRole('progressbar')).toHaveAttribute('aria-valuenow', '0');
  });

  it('ends with the result in words, and the button is back', async () => {
    const client = new FakeClient({ settings: savedSettings() });
    renderApp(client, '/');
    await userEvent.click(await screen.findByRole('button', FETCH));
    expect(await screen.findByText('Done')).toBeInTheDocument();
    expect(screen.getByText('Lichess: 3 new games')).toBeInTheDocument();
    expect(screen.getByRole('button', FETCH)).toBeEnabled();
    expect(screen.getByRole('link', { name: 'See my games' })).toHaveAttribute('href', '/games');
  });

  it('shows why a fetch stopped, and the button tries again', async () => {
    const client = new FakeClient({
      settings: savedSettings(),
      importEvents: [
        ...defaultImportEvents().slice(0, 1),
        { kind: 'failed', error: { code: 'rate_limited', message: 'Lichess asked us to slow down. Try again in 60 seconds.' } },
      ],
    });
    renderApp(client, '/');
    await userEvent.click(await screen.findByRole('button', FETCH));
    expect(await screen.findByRole('alert')).toHaveTextContent('Try again in 60 seconds');
    expect(screen.getByRole('button', FETCH)).toBeEnabled();
    expect(screen.queryByText('Done')).not.toBeInTheDocument();
  });

  it('keeps the games that were saved and says which site had a problem', async () => {
    const client = new FakeClient({
      settings: { ...savedSettings(), chesscom_username: 'ghost' },
      importEvents: [
        { kind: 'fetching', site: 'lichess' },
        {
          kind: 'finished',
          summary: {
            sites: [{ site: 'lichess', fetched: 2, new: 2, skipped: 0 }],
            failures: [
              {
                site: 'chesscom',
                error: { code: 'user_not_found', message: 'Chess.com has no player called ghost. Check the spelling.' },
              },
            ],
          },
        },
      ],
    });
    renderApp(client, '/');
    await userEvent.click(await screen.findByRole('button', FETCH));
    expect(await screen.findByText('Done')).toBeInTheDocument();
    expect(screen.getByText('Lichess: 2 new games')).toBeInTheDocument();
    expect(await screen.findByRole('alert')).toHaveTextContent('Chess.com: Chess.com has no player called ghost');
  });

  it('shows the status line under the button (S10f-5)', async () => {
    const running = { ...(await new FakeClient().queueStatus()), state: 'running' as const, done: 4, total: 9, failed: 0, time_left: null };
    renderApp(new FakeClient({ settings: savedSettings(), queue: running }), '/');
    await screen.findByRole('button', FETCH);
    expect(await screen.findByLabelText('Background analysis')).toHaveTextContent('Analysing 4 of 9');
  });
});

describe('Games: Fetch new games (S10f-4)', () => {
  it('has the button on top, fetches, and the list shows the new games afterwards', async () => {
    const client = new FakeClient({
      settings: savedSettings(),
      games: sampleGames(2),
      gamesAfterImport: sampleGames(5),
    });
    renderApp(client, '/games');
    expect(await screen.findByText('2 games, the most recently imported first.')).toBeInTheDocument();
    await userEvent.click(await screen.findByRole('button', FETCH));
    expect(client.calls).toContain('importGames');
    expect(await screen.findByText('5 games, the most recently imported first.')).toBeInTheDocument();
  });

  it('is disabled and says Fetching… while it runs, with the progress under it', async () => {
    const client = new FakeClient({ settings: savedSettings(), games: sampleGames(2), holdAfter: 3 });
    renderApp(client, '/games');
    await userEvent.click(await screen.findByRole('button', FETCH));
    expect(await screen.findByRole('button', { name: 'Fetching…' })).toBeDisabled();
    expect(await screen.findByText('Saving your Lichess games: 1 of 3')).toBeInTheDocument();
  });

  it('shows the reason when the fetch fails, and the games stay', async () => {
    const client = new FakeClient({
      settings: savedSettings(),
      games: sampleGames(2),
      importEvents: [
        { kind: 'failed', error: { code: 'rate_limited', message: 'Lichess asked us to slow down. Try again in 60 seconds.' } },
      ],
    });
    renderApp(client, '/games');
    await userEvent.click(await screen.findByRole('button', FETCH));
    expect(await screen.findByRole('alert')).toHaveTextContent('Try again in 60 seconds');
    expect(screen.getByText('2 games, the most recently imported first.')).toBeInTheDocument();
    expect(screen.getByRole('button', FETCH)).toBeEnabled();
  });

  it('with no names saved, sends you to Start instead of a button that cannot work', async () => {
    renderApp(new FakeClient({ games: sampleGames(2) }), '/games');
    expect(await screen.findByRole('link', { name: 'Enter my names' })).toHaveAttribute('href', '/');
    expect(screen.queryByRole('button', FETCH)).not.toBeInTheDocument();
  });

  it('on an empty list offers the same button', async () => {
    renderApp(new FakeClient({ settings: savedSettings() }), '/games');
    expect(await screen.findByRole('heading', { name: 'No games yet' })).toBeInTheDocument();
    expect(await screen.findByRole('button', FETCH)).toBeEnabled();
  });
});

describe('Fetch: leaving the screen while it runs', () => {
  it('shows the same bar on the other screen, and does not offer a second fetch', async () => {
    const client = new FakeClient({ settings: savedSettings(), games: sampleGames(2), holdAfter: 3 });
    renderApp(client, '/');
    await userEvent.click(await screen.findByRole('button', FETCH));
    expect(await screen.findByText('Saving your Lichess games: 1 of 3')).toBeInTheDocument();
    await userEvent.click(screen.getByRole('link', { name: 'Games' }));
    expect(await screen.findByText('Saving your Lichess games: 1 of 3')).toBeInTheDocument();
    expect(await screen.findByRole('button', { name: 'Fetching…' })).toBeDisabled();
    expect(client.calls.filter((c) => c === 'importGames')).toHaveLength(1);
  });
});

describe('Fetch: a settings problem', () => {
  it('shows it with a way to try again', async () => {
    renderApp(new FakeClient({ fail: { getSettings: BROKEN } }), '/games');
    await waitFor(() => expect(screen.getAllByRole('alert').length).toBeGreaterThan(0));
    expect(screen.getAllByRole('alert')[0]).toHaveTextContent('the file is damaged');
  });
});

describe('describeProgress', () => {
  it('has a sentence and a fraction for every kind of event', () => {
    expect(describeProgress(null)).toEqual({ text: 'Starting…', fraction: 0 });
    expect(describeProgress({ kind: 'fetching', site: 'chesscom' })).toEqual({
      text: 'Asking Chess.com for your games…',
      fraction: 0,
    });
    expect(describeProgress({ kind: 'fetched', site: 'lichess', total: 12 }).text).toBe('Lichess sent 12 games.');
    expect(describeProgress({ kind: 'fetched', site: 'lichess', total: 0 }).text).toBe('Lichess has no new games for you.');
    expect(describeProgress({ kind: 'saving', site: 'lichess', done: 1, total: 4 })).toEqual({
      text: 'Saving your Lichess games: 1 of 4',
      fraction: 0.25,
    });
    expect(describeProgress({ kind: 'saving', site: 'lichess', done: 0, total: 0 }).fraction).toBe(1);
    expect(describeProgress({ kind: 'finished', summary: { sites: [], failures: [] } }).fraction).toBe(1);
    expect(describeProgress({ kind: 'failed', error: { code: 'x', message: 'y' } }).text).toBe('Finishing…');
  });
});

describe('describeSummary', () => {
  it('counts per site, in the singular too, and says what was skipped', () => {
    expect(
      describeSummary({
        sites: [
          { site: 'lichess', fetched: 1, new: 1, skipped: 0 },
          { site: 'chesscom', fetched: 5, new: 0, skipped: 2 },
        ],
        failures: [],
      }),
    ).toEqual(['Lichess: 1 new game', 'Chess.com: 0 new games (2 skipped: variants or very short games)']);
  });
});

function StartTwice() {
  const { run, start } = useImportRun();
  return (
    <>
      <button
        type="button"
        onClick={() => {
          void start();
          void start();
        }}
      >
        go twice
      </button>
      <p>{run.state}</p>
    </>
  );
}

describe('ImportRunProvider', () => {
  it('starts one import even when asked twice at once', async () => {
    const client = new FakeClient({ holdAfter: 1 });
    render(
      <ApiProvider client={client}>
        <ImportRunProvider>
          <StartTwice />
        </ImportRunProvider>
      </ApiProvider>,
    );
    await userEvent.click(screen.getByRole('button', { name: 'go twice' }));
    expect(await screen.findByText('running')).toBeInTheDocument();
    expect(client.calls.filter((c) => c === 'importGames')).toHaveLength(1);
  });

  it('refuses to work without its provider, with a message that says why', () => {
    const quiet = vi.spyOn(console, 'error').mockImplementation(() => undefined);
    expect(() => render(<StartTwice />)).toThrow('useImportRun needs an ImportRunProvider above it');
    quiet.mockRestore();
  });

  it('does not reset a run that is still going', async () => {
    const client = new FakeClient({ holdAfter: 1 });
    function Reset() {
      const { run, start, reset } = useImportRun();
      return (
        <>
          <button type="button" onClick={() => void start()}>
            begin
          </button>
          <button type="button" onClick={reset}>
            reset
          </button>
          <p>{run.state}</p>
        </>
      );
    }
    render(
      <ApiProvider client={client}>
        <ImportRunProvider>
          <Reset />
        </ImportRunProvider>
      </ApiProvider>,
    );
    await userEvent.click(screen.getByRole('button', { name: 'begin' }));
    await userEvent.click(screen.getByRole('button', { name: 'reset' }));
    expect(screen.getByText('running')).toBeInTheDocument();
  });
});
