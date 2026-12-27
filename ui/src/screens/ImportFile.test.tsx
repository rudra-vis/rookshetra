import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';
import { FakeClient, savedSettings } from '../api/fake';
import { renderApp, withOverrides } from '../test-utils';

const PGN = '[Event "x"]\n\n1. e4 e5 *\n';
const pgnFile = (text = PGN, name = 'najdorf.pgn') => new File([text], name, { type: 'application/x-chess-pgn' });
const INPUT = 'Import a PGN file';

describe('Start: importing a PGN file (S10w-9)', () => {
  it('offers a plain file input for .pgn files, with and without saved names', async () => {
    renderApp(new FakeClient({ settings: savedSettings() }), '/');
    const input = await screen.findByLabelText(INPUT);
    expect(input).toHaveAttribute('type', 'file');
    expect(input).toHaveAttribute('accept', '.pgn');
  });

  it('is also on Start before any name is saved', async () => {
    renderApp(new FakeClient(), '/');
    expect(await screen.findByLabelText(INPUT)).toBeInTheDocument();
  });

  it('shows Reading… while the app works, then the counts', async () => {
    const client = new FakeClient({
      settings: savedSettings(),
      pgnImport: { added: 12, already_there: 3, failed: [], summary: '12 added, 3 already there' },
    });
    renderApp(client, '/');
    await userEvent.upload(await screen.findByLabelText(INPUT), pgnFile());
    const done = await screen.findByRole('region', { name: 'PGN file import result' });
    expect(within(done).getByText('12 added, 3 already there')).toBeInTheDocument();
    expect(client.calls).toContain(`importPgnFile:${PGN.length}`);
    expect(within(done).getByRole('link', { name: 'See study games' })).toHaveAttribute('href', '/games?view=study');
  });

  it('says Reading your file while it waits', async () => {
    renderApp(new FakeClient({ settings: savedSettings(), hang: ['importPgnFile'] }), '/');
    await userEvent.upload(await screen.findByLabelText(INPUT), pgnFile());
    expect(await screen.findByRole('status')).toHaveTextContent('Reading your file…');
  });

  it('lists every game that could not be read, by number', async () => {
    const client = new FakeClient({
      settings: savedSettings(),
      pgnImport: {
        added: 1,
        already_there: 0,
        failed: [{ game: 7, reason: 'illegal or unreadable move "Nf3" at ply 45' }],
        summary: '1 added, 1 could not be read (game 7: illegal or unreadable move "Nf3" at ply 45)',
      },
    });
    renderApp(client, '/');
    await userEvent.upload(await screen.findByLabelText(INPUT), pgnFile());
    const done = await screen.findByRole('region', { name: 'PGN file import result' });
    expect(within(done).getByText(/Game 7: illegal or unreadable move/)).toBeInTheDocument();
  });

  it('shows the reason when the whole file is refused', async () => {
    const client = new FakeClient({
      settings: savedSettings(),
      fail: { importPgnFile: { code: 'too_many_games', message: 'This file has 2001 games; the limit is 2,000. Nothing was imported.' } },
    });
    renderApp(client, '/');
    await userEvent.upload(await screen.findByLabelText(INPUT), pgnFile());
    expect(await screen.findByRole('alert')).toHaveTextContent('the limit is 2,000');
  });

  it('refuses a file over 5 MB before reading it, and asks the app nothing', async () => {
    const client = new FakeClient({ settings: savedSettings() });
    renderApp(client, '/');
    const big = new File([new ArrayBuffer(5 * 1024 * 1024 + 1)], 'huge.pgn');
    await userEvent.upload(await screen.findByLabelText(INPUT), big);
    expect(await screen.findByRole('alert')).toHaveTextContent('too big');
    expect(client.calls.some((c) => c.startsWith('importPgnFile'))).toBe(false);
  });

  it('can import a second file after the first', async () => {
    const client = new FakeClient({ settings: savedSettings() });
    renderApp(client, '/');
    const input = await screen.findByLabelText(INPUT);
    await userEvent.upload(input, pgnFile());
    await screen.findByRole('region', { name: 'PGN file import result' });
    await userEvent.upload(input, pgnFile('[Event "y"]\n\n1. d4 *\n', 'second.pgn'));
    await waitFor(() => expect(client.calls.filter((c) => c.startsWith('importPgnFile')).length).toBe(2));
  });
});

describe('Start: the text of an older file (review of Step 10w)', () => {
  it('reads a Latin-1 file without turning "Müller" into replacement characters', async () => {
    const seen: string[] = [];
    const client = withOverrides(new FakeClient({ settings: savedSettings() }), {
      importPgnFile: (text) => {
        seen.push(text);
        return Promise.resolve({ added: 1, already_there: 0, failed: [], summary: '1 added' });
      },
    });
    renderApp(client, '/');
    // "[White "Müller"]" with ü as the single Latin-1 byte 0xFC
    const bytes = new Uint8Array([...new TextEncoder().encode('[White "M'), 0xfc, ...new TextEncoder().encode('ller"]\n\n1. e4 *\n')]);
    await userEvent.upload(await screen.findByLabelText(INPUT), new File([bytes], 'old.pgn'));
    await screen.findByRole('region', { name: 'PGN file import result' });
    expect(seen[0]).toContain('Müller');
    expect(seen[0]).not.toContain('\uFFFD');
  });

  it('still reads a UTF-8 file as UTF-8', async () => {
    const seen: string[] = [];
    const client = withOverrides(new FakeClient({ settings: savedSettings() }), {
      importPgnFile: (text) => {
        seen.push(text);
        return Promise.resolve({ added: 1, already_there: 0, failed: [], summary: '1 added' });
      },
    });
    renderApp(client, '/');
    await userEvent.upload(await screen.findByLabelText(INPUT), pgnFile('[White "Müller"]\n\n1. e4 *\n'));
    await screen.findByRole('region', { name: 'PGN file import result' });
    expect(seen[0]).toContain('Müller');
  });
});
