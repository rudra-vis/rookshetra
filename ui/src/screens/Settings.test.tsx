import { fireEvent, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it, vi } from 'vitest';
import { ApiFailure } from '../api/client';
import { FakeClient, savedSettings } from '../api/fake';
import { renderApp, withOverrides } from '../test-utils';

describe('Settings', () => {
  it('says it is loading', () => {
    renderApp(new FakeClient({ hang: ['getAppInfo'] }), '/settings');
    expect(screen.getByRole('status')).toHaveTextContent('Loading your settings…');
  });

  it('shows the reason and tries again', async () => {
    let attempts = 0;
    const good = new FakeClient({ settings: savedSettings() });
    const client = withOverrides(good, {
      getAppInfo: () => {
        attempts += 1;
        return attempts === 1 ? Promise.reject(new ApiFailure({ code: 'store_failed', message: 'The database is locked.' })) : good.getAppInfo();
      },
    });
    renderApp(client, '/settings');
    expect(await screen.findByRole('alert')).toHaveTextContent('database is locked');
    await userEvent.click(screen.getByRole('button', { name: 'Try again' }));
    expect(await screen.findByRole('heading', { name: 'Settings' })).toBeInTheDocument();
  });

  it('starts empty on a first run, and the engine depth has its default', async () => {
    renderApp(new FakeClient(), '/settings');
    expect(await screen.findByLabelText('Your Lichess name')).toHaveValue('');
    expect(screen.getByLabelText('Engine depth')).toHaveValue('16');
  });

  it('shows the data folder and whether the engine was found', async () => {
    renderApp(new FakeClient({ settings: savedSettings() }), '/settings');
    expect(await screen.findByText('/home/ann/.local/share/chess-coach')).toBeInTheDocument();
    expect(screen.getByText('vendor/stockfish')).toBeInTheDocument();
    expect(screen.getByText('Found and working.')).toBeInTheDocument();
  });

  it('says how to fix a missing engine', async () => {
    const good = new FakeClient({ settings: savedSettings() });
    const client = withOverrides(good, {
      getAppInfo: () =>
        Promise.resolve({
          data_dir: '/d',
          engine_path: 'stockfish',
          engine_found: false,
          version: '1.0.0',
          build: null,
          engine_problem: 'The chess engine (Stockfish) was not found at stockfish. Reinstall Rookshetra.',
        }),
    });
    renderApp(client, '/settings');
    expect(await screen.findByText(/Reinstall Rookshetra/)).toBeInTheDocument();
  });

  it('S10ba-2: Analyse on its own offers 10, 50, 100, 200 and all, starts at 100 and is saved', async () => {
    const client = new FakeClient({ settings: savedSettings() });
    renderApp(client, '/settings');
    const choice = await screen.findByRole('combobox', { name: 'Analyse on its own' });
    expect(choice).toHaveTextContent('The newest 100 games');
    await userEvent.click(choice);
    expect(screen.getAllByRole('option').map((o) => o.textContent)).toEqual([
      'The newest 10 games',
      'The newest 50 games',
      'The newest 100 games',
      'The newest 200 games',
      'All games',
    ]);
    await userEvent.click(screen.getByRole('option', { name: 'The newest 50 games' }));
    expect(choice).toHaveTextContent('The newest 50 games');
    await userEvent.click(screen.getByRole('button', { name: 'Save settings' }));
    expect(await screen.findByRole('status')).toHaveTextContent('Saved.');
    expect(await client.getSettings()).toMatchObject({ analyse_newest: 50 });
  });

  it('saves the names and the depth, and says so', async () => {
    const client = new FakeClient({ settings: savedSettings() });
    renderApp(client, '/settings');
    const depth = await screen.findByLabelText('Engine depth');
    fireEvent.change(depth, { target: { value: '12' } });
    await userEvent.type(screen.getByLabelText('Your Chess.com name'), 'ann_cc');
    await userEvent.clear(screen.getByLabelText('Your email address'));
    await userEvent.type(screen.getByLabelText('Your email address'), 'ann@new.example');
    await userEvent.click(screen.getByRole('button', { name: 'Save settings' }));
    expect(await screen.findByRole('status')).toHaveTextContent('Saved.');
    expect(await client.getSettings()).toMatchObject({ chesscom_username: 'ann_cc', engine_depth: 12, contact_email: 'ann@new.example' });
    expect(screen.getByRole('button', { name: 'Save settings' })).toBeDisabled();
    await userEvent.type(screen.getByLabelText('Your Lichess name'), 'x');
    expect(screen.queryByText('Saved.')).not.toBeInTheDocument();
  });

  it('S10bt-7: does not save without an email address', async () => {
    const client = new FakeClient({ settings: savedSettings() });
    renderApp(client, '/settings');
    const email = await screen.findByLabelText('Your email address');
    expect(email).toBeRequired();
    await userEvent.clear(email);
    await userEvent.click(screen.getByRole('button', { name: 'Save settings' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('Enter your email address.');
    expect(client.calls.filter((c) => c.startsWith('saveSettings'))).toEqual([]);
    expect(await client.getSettings()).toMatchObject({ contact_email: savedSettings().contact_email });
  });

  it('S10ax-7: the depths are sliders with their bounds; Save lights up only when something changed', async () => {
    renderApp(new FakeClient({ settings: savedSettings() }), '/settings');
    const depth = await screen.findByLabelText('Engine depth');
    expect(depth).toHaveAttribute('type', 'range');
    expect(depth).toHaveAttribute('min', '4');
    expect(depth).toHaveAttribute('max', '30');
    const map = screen.getByLabelText('Move map depth');
    expect(map).toHaveAttribute('min', '4');
    expect(map).toHaveAttribute('max', '20');
    expect(screen.getByRole('button', { name: 'Save settings' })).toBeDisabled();
    fireEvent.change(depth, { target: { value: '20' } });
    expect(screen.getByRole('button', { name: 'Save settings' })).toBeEnabled();
    expect(screen.getByText('Slow, finds more')).toBeInTheDocument();
    fireEvent.change(depth, { target: { value: '16' } });
    expect(screen.getByRole('button', { name: 'Save settings' })).toBeDisabled();
  });

  it('refuses a depth from a hand-edited file and a missing name with the reason, without saving', async () => {
    const client = new FakeClient({ settings: { ...savedSettings(), engine_depth: 99 } });
    renderApp(client, '/settings');
    await userEvent.type(await screen.findByLabelText('Your Chess.com name'), 'ann_cc');
    await userEvent.click(screen.getByRole('button', { name: 'Save settings' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('from 4 to 30');
    fireEvent.change(screen.getByLabelText('Engine depth'), { target: { value: '16' } });
    await userEvent.clear(screen.getByLabelText('Your Lichess name'));
    await userEvent.clear(screen.getByLabelText('Your Chess.com name'));
    await userEvent.click(screen.getByRole('button', { name: 'Save settings' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('Enter your Lichess or Chess.com name');
    expect(client.calls.filter((c) => c.startsWith('saveSettings'))).toEqual([]);
  });

  it('has a move map depth, 12 to begin with, that is saved and checked from 4 to 20', async () => {
    const client = new FakeClient({ settings: { ...savedSettings(), move_map_depth: 25 } });
    renderApp(client, '/settings');
    const depth = await screen.findByLabelText('Move map depth');
    await userEvent.type(screen.getByLabelText('Your Chess.com name'), 'ann_cc');
    await userEvent.click(screen.getByRole('button', { name: 'Save settings' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('The move map depth is a number from 4 to 20.');
    expect(client.calls.filter((c) => c.startsWith('saveSettings'))).toEqual([]);
    fireEvent.change(depth, { target: { value: '14' } });
    await userEvent.click(screen.getByRole('button', { name: 'Save settings' }));
    expect(await screen.findByRole('status')).toHaveTextContent('Saved.');
    expect(await client.getSettings()).toMatchObject({ move_map_depth: 14 });
    expect((await new FakeClient().getSettings()).move_map_depth).toBe(12);
  });

  it('shows why a save failed', async () => {
    const good = new FakeClient({ settings: savedSettings() });
    const client = withOverrides(good, {
      saveSettings: () => Promise.reject(new ApiFailure({ code: 'settings_unsaved', message: 'Cannot save the settings: disk full.' })),
    });
    renderApp(client, '/settings');
    await userEvent.type(await screen.findByLabelText('Your Chess.com name'), 'ann_cc');
    await userEvent.click(screen.getByRole('button', { name: 'Save settings' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('disk full');
    expect(screen.getByRole('button', { name: 'Save settings' })).toBeEnabled();
  });

  it('shows the version, and that the engine works', async () => {
    renderApp(new FakeClient({ settings: savedSettings() }), '/settings');
    expect(await screen.findByText('1.0.0')).toBeInTheDocument();
    // S10bo-18: two builds of one version looked the same, and an old one was installed without anybody seeing it
    expect(screen.getByText('Build 88b9137 of 24 Dec 2026')).toBeInTheDocument();
    expect(screen.getByText('Found and working.')).toBeInTheDocument();
    expect(screen.getByRole('link', { name: /About, licences and source code/ })).toHaveAttribute('href', expect.stringMatching(/\/about$/));
  });

  it('S10bo-18: a build with no name shows only its version', async () => {
    renderApp(new FakeClient({ settings: savedSettings(), appInfo: { build: null } }), '/settings');
    expect(await screen.findByText('1.0.0')).toBeInTheDocument();
    expect(screen.queryByText(/^Build/)).toBeNull();
  });

  it('checks for updates only when asked, and says when there is none', async () => {
    const client = new FakeClient({ settings: savedSettings() });
    renderApp(client, '/settings');
    await userEvent.click(await screen.findByRole('button', { name: 'Check for updates' }));
    expect(await screen.findByText('You have the newest version.')).toBeInTheDocument();
    expect(client.calls.filter((c) => c === 'checkUpdate')).toHaveLength(1);
  });

  it('installs a newer version when the person says so', async () => {
    const client = new FakeClient({ settings: savedSettings(), updateAvailable: '1.1.0' });
    renderApp(client, '/settings');
    await userEvent.click(await screen.findByRole('button', { name: 'Check for updates' }));
    expect(await screen.findByText(/A newer version, 1.1.0, is ready/)).toBeInTheDocument();
    expect(client.calls).not.toContain('installUpdate');
    await userEvent.click(screen.getByRole('button', { name: 'Install version 1.1.0 and restart' }));
    expect(client.calls).toContain('installUpdate');
    expect(await screen.findByText(/The update is installed/)).toBeInTheDocument();
  });

  it('shows why the update check failed', async () => {
    const error = { code: 'update_failed', message: 'Cannot check for updates: offline.' };
    renderApp(new FakeClient({ settings: savedSettings(), fail: { checkUpdate: error } }), '/settings');
    await userEvent.click(await screen.findByRole('button', { name: 'Check for updates' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('offline');
  });

  it('shows why the install failed', async () => {
    const error = { code: 'update_failed', message: 'Cannot install the update: bad signature.' };
    renderApp(new FakeClient({ settings: savedSettings(), updateAvailable: '1.1.0', fail: { installUpdate: error } }), '/settings');
    await userEvent.click(await screen.findByRole('button', { name: 'Check for updates' }));
    await userEvent.click(await screen.findByRole('button', { name: /Install version 1.1.0/ }));
    expect(await screen.findByText(/bad signature/)).toBeInTheDocument();
  });

  it('S10ag-4: Show legal moves is on at first, can be turned off and is saved', async () => {
    const client = new FakeClient({ settings: savedSettings() });
    renderApp(client, '/settings');
    const box = await screen.findByRole('switch', { name: /Show legal moves/ });
    expect(box).toBeChecked();
    await userEvent.click(box);
    await userEvent.click(screen.getByRole('button', { name: 'Save settings' }));
    expect(await screen.findByText('Saved.')).toBeInTheDocument();
    expect((await client.getSettings()).show_legal_moves).toBe(false);
  });

  it('S10as-63: Settings offers no picker choice, and saving keeps the bot chosen on Play', async () => {
    const client = new FakeClient({ settings: savedSettings() });
    renderApp(client, '/settings');
    await screen.findByRole('switch', { name: /Show legal moves/ });
    expect(screen.queryByRole('group', { name: 'Human levels' })).not.toBeInTheDocument();
    expect(document.querySelectorAll('input[name="human-engine"]')).toHaveLength(0);
    expect(document.body).not.toHaveTextContent('10aj');
    await userEvent.type(screen.getByLabelText('Your Chess.com name'), 'ann_cc');
    await userEvent.click(screen.getByRole('button', { name: 'Save settings' }));
    expect(await screen.findByText('Saved.')).toBeInTheDocument();
    expect((await client.getSettings()).human_engine).toBe('one-pick-habits');
  });

  it('S10ax-2: the theme switch shows at once, is saved with Save, and a theme left unsaved goes back', async () => {
    const client = new FakeClient({ settings: savedSettings() });
    renderApp(client, '/settings');
    const group = await screen.findByRole('group', { name: 'Dark or light' });
    expect(screen.getByRole('button', { name: 'Like the computer' })).toHaveAttribute('aria-pressed', 'true');
    await userEvent.click(screen.getByRole('button', { name: 'Light' }));
    expect(document.documentElement.dataset.theme).toBe('light');
    expect(group).toContainElement(screen.getByRole('button', { name: 'Light' }));
    await userEvent.click(screen.getByRole('button', { name: 'Save settings' }));
    expect(await screen.findByText('Saved.')).toBeInTheDocument();
    expect((await client.getSettings()).theme).toBe('light');
    await userEvent.click(screen.getByRole('button', { name: 'Dark' }));
    expect(document.documentElement.dataset.theme).toBe('dark');
    // leaving without saving puts the saved theme back
    await userEvent.click(screen.getByRole('link', { name: 'Games' }));
    await vi.waitFor(() => {
      expect(document.documentElement.dataset.theme).toBe('light');
    });
  });

  it('S10ax-7: the full paths are in the title, the engine problem shows in place of "found and working"', async () => {
    renderApp(new FakeClient({ settings: savedSettings() }), '/settings');
    expect(await screen.findByText('/home/ann/.local/share/chess-coach')).toHaveAttribute('data-tip', '/home/ann/.local/share/chess-coach');
    expect(screen.getByText('vendor/stockfish')).toHaveAttribute('data-tip', 'vendor/stockfish');
    expect(screen.getByText(/COACH_DATA_DIR/)).toBeInTheDocument();
  });
});
