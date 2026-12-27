import { screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';
import { ApiFailure } from '../api/client';
import { FakeClient, savedSettings } from '../api/fake';
import { renderApp, withOverrides } from '../test-utils';

const section = () => screen.findByRole('region', { name: 'Endgame tablebases' });

describe('Settings, endgame tablebases (Step 10al)', () => {
  it('S10al-19: says it is loading', async () => {
    renderApp(new FakeClient({ settings: savedSettings(), hang: ['tablebaseStatus'] }), '/settings');
    expect(await within(await section()).findByRole('status')).toHaveTextContent('Loading the endgame tablebases…');
  });

  it('S10al-19: shows the reason when the folder cannot be read, and tries again', async () => {
    let attempts = 0;
    const good = new FakeClient({ settings: savedSettings() });
    const client = withOverrides(good, {
      tablebaseStatus: () => {
        attempts += 1;
        return attempts === 1 ? Promise.reject(new ApiFailure({ code: 'tablebase_failed', message: 'The folder cannot be read.' })) : good.tablebaseStatus();
      },
    });
    renderApp(client, '/settings');
    const area = await section();
    expect(await within(area).findByRole('alert')).toHaveTextContent('The folder cannot be read.');
    await userEvent.click(within(area).getByRole('button', { name: 'Try again' }));
    expect(await within(area).findByRole('button', { name: 'Download (396 MB)' })).toBeInTheDocument();
  });

  it('S10al-19: without files it offers the download, shows the progress, then Ready and Remove', async () => {
    const client = new FakeClient({ settings: savedSettings() });
    renderApp(client, '/settings');
    const area = await section();
    expect(await within(area).findByText(/Without them every endgame verdict is an engine estimate/)).toBeInTheDocument();
    // the help line shows while the status still loads: wait for the button itself (B-141)
    await userEvent.click(await within(area).findByRole('button', { name: 'Download (396 MB)' }));
    expect(await within(area).findByRole('progressbar', { name: 'Download progress' })).toBeInTheDocument();
    expect(within(area).getByRole('button', { name: 'Cancel download' })).toBeInTheDocument();
    expect(await within(area).findByText('Ready: all 145 files (396 MB).', undefined, { timeout: 4000 })).toBeInTheDocument();
    await userEvent.click(within(area).getByRole('button', { name: 'Remove the files' }));
    expect(await within(area).findByRole('button', { name: 'Download (396 MB)' })).toBeInTheDocument();
    expect(client.calls).toContain('tablebaseRemove');
  });

  it('S10al-19: a cancelled download keeps what it has and offers the rest', async () => {
    const client = new FakeClient({ settings: savedSettings(), tablebaseSlow: true });
    renderApp(client, '/settings');
    const area = await section();
    await userEvent.click(await within(area).findByRole('button', { name: 'Download (396 MB)' }));
    await userEvent.click(await within(area).findByRole('button', { name: 'Cancel download' }));
    expect(await within(area).findByRole('button', { name: /Download the rest/ }, { timeout: 4000 })).toBeInTheDocument();
    expect(within(area).getByText(/of 145 files are here/)).toBeInTheDocument();
  });

  it('S10al-19: a failed download says why and can be tried again', async () => {
    const client = new FakeClient({ settings: savedSettings(), tablebaseError: 'KQvK.rtbw: the server answered 404 Not Found' });
    renderApp(client, '/settings');
    const area = await section();
    await userEvent.click(await within(area).findByRole('button', { name: 'Download (396 MB)' }));
    expect(await within(area).findByRole('alert', undefined, { timeout: 4000 })).toHaveTextContent('404');
    expect(within(area).getByRole('button', { name: 'Download (396 MB)' })).toBeEnabled();
  });
});
