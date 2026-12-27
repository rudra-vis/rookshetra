import { act, fireEvent, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';
import { ApiFailure } from '../api/client';
import { FakeClient, emptySettings, savedSettings, sampleGames } from '../api/fake';
import { renderApp, withOverrides } from '../test-utils';
import { checkSettings } from './Welcome';

const BROKEN = { code: 'store_failed', message: 'Cannot read your settings: the file is damaged.' };

describe('Welcome: loading', () => {
  it('says it is loading while the settings come', () => {
    renderApp(new FakeClient({ hang: ['getSettings'] }));
    expect(screen.getByRole('status')).toHaveTextContent('Loading your settings…');
  });
});

describe('Welcome: empty (nothing saved yet)', () => {
  it('asks where you play, with the three fields empty and no "see my games"', async () => {
    renderApp(new FakeClient());
    expect(await screen.findByRole('heading', { name: 'Welcome to Rookshetra' })).toBeInTheDocument();
    expect(screen.getByLabelText('Your Lichess name')).toHaveValue('');
    expect(screen.getByLabelText('Your Chess.com name')).toHaveValue('');
    expect(screen.getByLabelText('Your email address')).toHaveValue('');
    expect(screen.getByLabelText('Your email address')).toBeRequired();
    expect(screen.queryByRole('link', { name: 'See my games' })).not.toBeInTheDocument();
  });

  it('does not save an empty form and says what to do', async () => {
    const client = new FakeClient();
    renderApp(client);
    await userEvent.click(await screen.findByRole('button', { name: 'Save and import my games' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('Enter your Lichess or Chess.com name');
    // the status line may ask about the background analysis; what matters is that nothing was saved
    expect(client.calls.filter((c) => c.startsWith('saveSettings'))).toEqual([]);
  });
});

describe('Welcome: the email address is a must (Step 10bt)', () => {
  it('S10bt-7: asks for it before anything is saved or fetched, and goes on once it is there', async () => {
    const client = new FakeClient({ gamesAfterImport: sampleGames(3) });
    renderApp(client);
    await userEvent.type(await screen.findByLabelText('Your Lichess name'), 'ann_plays');
    await userEvent.click(screen.getByRole('button', { name: 'Save and import my games' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('Enter your email address.');
    expect(client.calls.filter((c) => c.startsWith('saveSettings') || c === 'importGames')).toEqual([]);
    expect(screen.getByLabelText('Your Lichess name')).toHaveValue('ann_plays');
    await userEvent.type(screen.getByLabelText('Your email address'), 'ann@example.com');
    await userEvent.click(screen.getByRole('button', { name: 'Save and import my games' }));
    expect(await screen.findByText('Done')).toBeInTheDocument();
    expect(client.calls).toContain('importGames');
  });
});

describe('Welcome: the first page squares (Step 10ax)', () => {
  it('has the names on their own square and the study games strip under both', async () => {
    renderApp(new FakeClient());
    const names = await screen.findByRole('region', { name: 'Where you play' });
    expect(within(names).getByRole('heading', { name: 'Where do you play?' })).toBeInTheDocument();
    expect(within(names).getByText(/sent only to them/)).toBeInTheDocument();
    const strip = screen.getByRole('region', { name: 'Study games' });
    expect(within(strip).getByRole('button', { name: 'Import a PGN file' })).toBeInTheDocument();
    expect(screen.getByLabelText('Import a PGN file')).toHaveAttribute('accept', '.pgn');
  });

  it('puts a missing-name problem inside the names square', async () => {
    renderApp(new FakeClient());
    await userEvent.click(await screen.findByRole('button', { name: 'Save and import my games' }));
    const alert = await screen.findByRole('alert');
    expect(within(screen.getByRole('region', { name: 'Where you play' })).getByRole('alert')).toBe(alert);
  });

  it('after the names are saved says Your games, with a way to Settings', async () => {
    renderApp(new FakeClient({ settings: savedSettings() }));
    const games = await screen.findByRole('region', { name: 'Your games' });
    expect(within(games).getByRole('link', { name: 'Change my names' })).toHaveAttribute('href', '/settings');
    expect(screen.getByRole('region', { name: 'Study games' })).toBeInTheDocument();
  });
});

describe('Welcome: success', () => {
  it('saves the names and fetches the games on the same screen (S10f-2)', async () => {
    const client = new FakeClient({ gamesAfterImport: sampleGames(3) });
    renderApp(client);
    await userEvent.type(await screen.findByLabelText('Your Lichess name'), 'ann_plays');
    await userEvent.type(screen.getByLabelText('Your email address'), 'ann@example.com');
    await userEvent.click(screen.getByRole('button', { name: 'Save and import my games' }));
    expect(await screen.findByText('Done')).toBeInTheDocument();
    expect(client.calls).toContain('saveSettings:ann_plays');
    expect(client.calls).toContain('importGames');
    expect(await client.getSettings()).toMatchObject({
      lichess_username: 'ann_plays',
      contact_email: 'ann@example.com',
    });
    // from now on Start shows the account and the Fetch button, not the form
    expect(screen.getByRole('heading', { name: 'Welcome back' })).toBeInTheDocument();
    expect(screen.queryByLabelText('Your Lichess name')).not.toBeInTheDocument();
    expect(await screen.findByRole('button', { name: 'Fetch new games' })).toBeEnabled();
  });

  it('shows a returning user the accounts and Fetch new games, not the form (S10f-3)', async () => {
    renderApp(new FakeClient({ settings: savedSettings() }));
    expect(await screen.findByRole('heading', { name: 'Welcome back' })).toBeInTheDocument();
    expect(screen.getByText('Lichess: ann_plays')).toBeInTheDocument();
    expect(screen.queryByLabelText('Your Lichess name')).not.toBeInTheDocument();
    expect(await screen.findByRole('button', { name: 'Fetch new games' })).toBeEnabled();
    expect(screen.getByRole('link', { name: 'See my games' })).toHaveAttribute('href', '/games');
  });
});

describe('Welcome: error', () => {
  it('shows a settings problem and tries again', async () => {
    // the menu also reads the settings (for the theme), so the test says when the file is mended
    let damaged = true;
    const client = withOverrides(new FakeClient(), {
      getSettings: () => (damaged ? Promise.reject(new ApiFailure(BROKEN)) : Promise.resolve(emptySettings())),
    });
    renderApp(client);
    expect(await screen.findByRole('alert')).toHaveTextContent('the file is damaged');
    damaged = false;
    await userEvent.click(screen.getByRole('button', { name: 'Try again' }));
    expect(await screen.findByRole('heading', { name: 'Welcome to Rookshetra' })).toBeInTheDocument();
  });

  it('keeps the form and shows the reason when saving fails', async () => {
    renderApp(new FakeClient({ fail: { saveSettings: { code: 'settings_unsaved', message: 'Cannot save the settings: disk full.' } } }));
    await userEvent.type(await screen.findByLabelText('Your Lichess name'), 'ann_plays');
    await userEvent.type(screen.getByLabelText('Your email address'), 'ann@example.com');
    await userEvent.click(screen.getByRole('button', { name: 'Save and import my games' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('disk full');
    expect(screen.getByLabelText('Your Lichess name')).toHaveValue('ann_plays');
    await waitFor(() => {
      expect(screen.getByRole('button', { name: 'Save and import my games' })).toBeEnabled();
    });
  });

  it('refuses a bad name before asking the app', async () => {
    const client = new FakeClient();
    renderApp(client);
    await userEvent.type(await screen.findByLabelText('Your Chess.com name'), 'x');
    await userEvent.click(screen.getByRole('button', { name: 'Save and import my games' }));
    expect(await screen.findByRole('alert')).toHaveTextContent('A Chess.com name has 2 to 30');
    // the status line may ask about the background analysis; what matters is that nothing was saved
    expect(client.calls.filter((c) => c.startsWith('saveSettings'))).toEqual([]);
  });
});

describe('Welcome: fast edits', () => {
  it('keeps every field when several change before the next render (autofill)', async () => {
    renderApp(new FakeClient());
    const lichess = await screen.findByLabelText('Your Lichess name');
    const chesscom = screen.getByLabelText('Your Chess.com name');
    const email = screen.getByLabelText('Your email address');
    act(() => {
      fireEvent.change(lichess, { target: { value: 'ann_plays' } });
      fireEvent.change(chesscom, { target: { value: 'ann_cc' } });
      fireEvent.change(email, { target: { value: 'ann@example.com' } });
    });
    expect(lichess).toHaveValue('ann_plays');
    expect(chesscom).toHaveValue('ann_cc');
    expect(email).toHaveValue('ann@example.com');
  });
});

describe('checkSettings', () => {
  const base = { lichess_username: '', chesscom_username: '', contact_email: '', engine_depth: 16, move_map_depth: 12, show_legal_moves: true, last_assist: 'full', last_custom: [], last_clock: '1800+0', human_engine: 'new', theme: 'system', analyse_newest: 100, analyse_extra: 0, progress_window: 25, progress_speed: '' };

  it('accepts a good name on either site together with an email address', () => {
    expect(checkSettings({ ...base, lichess_username: 'ab', contact_email: 'a@b.co' })).toBeNull();
    expect(checkSettings({ ...base, chesscom_username: ' ann-plays_1 ', contact_email: ' a@b.co ' })).toBeNull();
    expect(checkSettings({ ...base, lichess_username: 'x'.repeat(30), contact_email: 'a@b.co' })).toBeNull();
  });

  it('says the first thing that is wrong', () => {
    expect(checkSettings(base)).toMatch(/Enter your Lichess or Chess.com name/);
    expect(checkSettings({ ...base, lichess_username: 'a' })).toMatch(/^A Lichess name/);
    expect(checkSettings({ ...base, lichess_username: 'x'.repeat(31) })).toMatch(/^A Lichess name/);
    expect(checkSettings({ ...base, lichess_username: 'has space' })).toMatch(/^A Lichess name/);
    expect(checkSettings({ ...base, chesscom_username: 'a;b' })).toMatch(/^A Chess.com name/);
    for (const none of ['', '  ']) {
      expect(checkSettings({ ...base, lichess_username: 'ann', contact_email: none })).toMatch(/^Enter your email address/);
    }
    for (const email of ['plain', 'a@b', '@b.co', 'a b@c.de', 'a@b..co']) {
      expect(checkSettings({ ...base, lichess_username: 'ann', contact_email: email })).toMatch(/does not look like an email address/);
    }
  });
});
