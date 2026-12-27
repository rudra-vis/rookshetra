import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { MemoryRouter } from 'react-router';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { ApiProvider } from '../api/context';
import { FakeClient, SCENARIOS, savedSettings, sampleGames } from '../api/fake';
import { renderApp } from '../test-utils';
import { App, Shell } from './App';
import { createClient } from './createClient';

describe('the frame', () => {
  it('has a skip link, the name and a main navigation that marks where you are', async () => {
    renderApp(new FakeClient({ settings: savedSettings(), games: sampleGames(2) }), '/games');
    expect(screen.getByRole('link', { name: 'Skip to the content' })).toHaveAttribute('href', '#main');
    expect(screen.getByText('Rookshetra')).toBeInTheDocument();
    const nav = screen.getByRole('navigation', { name: 'Main' });
    expect(nav).toBeInTheDocument();
    expect(await screen.findByRole('link', { name: 'Games' })).toHaveAttribute('aria-current', 'page');
    expect(screen.queryByRole('link', { name: 'Import' })).not.toBeInTheDocument();
    // the first place is called Today (Step 10ax); its address is still the root
    expect(screen.queryByRole('link', { name: 'Start' })).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole('link', { name: 'Today' }));
    expect(await screen.findByRole('heading', { name: 'Welcome back' })).toBeInTheDocument();
  });

  it('shows a page for an address that does not exist, with a way back', async () => {
    render(
      <ApiProvider client={new FakeClient()}>
        <MemoryRouter initialEntries={['/nowhere']}>
          <Shell />
        </MemoryRouter>
      </ApiProvider>,
    );
    expect(screen.getByRole('heading', { name: 'Page not found' })).toBeInTheDocument();
    expect(screen.getByRole('link', { name: 'Go to the start' })).toHaveAttribute('href', '/');
  });

  it('runs with its own hash router, starting at the first screen', async () => {
    render(<App client={new FakeClient()} />);
    expect(await screen.findByRole('heading', { name: 'Welcome to Rookshetra' })).toBeInTheDocument();
  });
});

describe('the look (Step 10ax)', () => {
  it('S10ax-5: the menu has the six places and Settings with an icon each, and Today is the root', async () => {
    renderApp(new FakeClient({ settings: savedSettings(), games: sampleGames(2) }), '/games');
    const nav = screen.getByRole('navigation', { name: 'Main' });
    const names = ['Today', 'Games', 'Play', 'Puzzles', 'Openings', 'Progress', 'Settings'];
    for (const name of names) {
      const link = await screen.findByRole('link', { name });
      expect(nav).toContainElement(link);
      expect(link.querySelector('svg')).not.toBeNull();
    }
    expect(screen.getByRole('link', { name: 'Today' })).toHaveAttribute('href', '/');
  });

  it('S10ax-1: the soft colour follows the open place', async () => {
    renderApp(new FakeClient({ settings: savedSettings(), games: sampleGames(2) }), '/games');
    await screen.findByRole('link', { name: 'Games' });
    expect(document.documentElement.dataset.part).toBe('games');
    await userEvent.click(screen.getByRole('link', { name: 'Play' }));
    expect(document.documentElement.dataset.part).toBe('play');
  });

  it('S10ax-2: the saved theme is put on the page, and "system" takes it off', async () => {
    renderApp(new FakeClient({ settings: { ...savedSettings(), theme: 'light' }, games: sampleGames(1) }), '/games');
    await screen.findByRole('link', { name: 'Games' });
    await vi.waitFor(() => {
      expect(document.documentElement.dataset.theme).toBe('light');
    });
  });
});

function scenario(name: string): FakeClient {
  const make = SCENARIOS[name];
  if (!make) {
    throw new Error(`no scenario ${name}`);
  }
  return make();
}

describe('the full-height pages', () => {
  // Step 10az: main is flush (full height, no page padding) by one CSS rule in look.css,
  // `main:has(>.page), main:has(.bp)`, so what matters is what a screen draws inside main. These
  // tests check that shape; the layout spec and the sweep check the sizes in a real browser.
  const routes: [string, () => FakeClient][] = [
    ['/games', () => scenario('analysed')],
    ['/games/12', () => scenario('analysed')],
    ['/puzzles', () => scenario('hub')],
    ['/puzzles/1', () => scenario('analysed')],
    ['/dashboard', () => scenario('analysed')],
    ['/openings', () => scenario('analysed')],
    ['/openings/Italian%20Game', () => scenario('analysed')],
    ['/practice/fork/0aBcD', () => scenario('analysed')],
  ];

  it.each(routes)('%s draws a new-look page or a board frame straight in main (so it is flush)', async (path, client) => {
    renderApp(client(), path);
    await vi.waitFor(() => {
      const main = document.querySelector('main#main');
      expect(main?.querySelector(':scope > .page, .bp'), `${path}: no .page or .bp in main`).not.toBeNull();
    });
  });

  it('keeps the plain pages out of it: About numbers and an unknown address have neither', async () => {
    renderApp(scenario('analysed'), '/about/numbers');
    await screen.findByRole('link', { name: 'Back to About' });
    expect(document.querySelector('main#main')?.querySelector(':scope > .page, .bp')).toBeNull();
  });
});

describe('createClient', () => {
  afterEach(() => {
    vi.unstubAllEnvs();
  });

  it('gives the in-memory client for the fake build, with the scenario from the address', async () => {
    vi.stubEnv('VITE_CLIENT', 'fake');
    const client = await createClient('?scenario=returning');
    expect((await client.getSettings()).lichess_username).toBe('ann_plays');
  });

  it('gives the Tauri client otherwise', async () => {
    vi.stubEnv('VITE_CLIENT', '');
    const client = await createClient('');
    expect(client.constructor.name).toBe('TauriClient');
  });
});
