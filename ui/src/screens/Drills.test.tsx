import { screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { describe, expect, it } from 'vitest';
import { FakeClient, sampleGames, savedSettings } from '../api/fake';
import { choose, renderApp, resign, withOverrides } from '../test-utils';

const client = () => new FakeClient({ settings: savedSettings(), games: sampleGames(12), analysed: true });
const section = () => screen.findByRole('region', { name: 'Endgame drills' });

describe('endgame drills (Step 10l)', () => {
  /** "All drills" opens the list of all puzzles and endgames, on its Endgames side (Step 10bf). */
  const allDrills = async () => {
    const drills = await section();
    await userEvent.click(await within(drills).findByRole('link', { name: 'All drills' }));
    return within(await screen.findByRole('list', { name: 'All endgames' }));
  };
  const withPuzzles = () => new FakeClient({ settings: savedSettings(), games: sampleGames(12), analysed: true, puzzles: 'due' });

  it('S10l-12: one line says what is due and what waits; All drills lists them, the spoiled one first', async () => {
    renderApp(withPuzzles(), '/play');
    const drills = await section();
    expect(await within(drills).findByText(/^1 due today: vs loosepawn_rk, move 41: you lost, the position was winning/)).toBeInTheDocument();
    expect(drills).toHaveTextContent('3 more endgames after analysis');
    const list = await allDrills();
    const rows = await list.findAllByRole('listitem');
    expect(rows[0]).toHaveTextContent('vs loosepawn_rk, move 41');
    expect(rows[0]).toHaveTextContent('you lost, the position was winning (engine estimate)');
    expect(rows[0]).toHaveTextContent('New');
    expect(rows[0]).toHaveTextContent('Due today');
    // then the newest first
    expect(rows[1]).toHaveTextContent('vs pawnstorm');
    expect(rows[2]).toHaveTextContent('vs endgamer_rk');
  });

  it('S10l-13: a drill with no help and no clock has none, a resignation is told and comes back later', async () => {
    const c = withPuzzles();
    renderApp(c, '/play');
    const before = await allDrills();
    await choose('Drill help', 'None');
    await userEvent.click(await before.findByRole('button', { name: /vs loosepawn_rk/ }));
    expect(await screen.findByTestId('drill-goal')).toHaveTextContent('You are winning. Finish it.');
    expect(c.calls).toContain('drillStart:5:none:unlimited');
    // no help at all: no help buttons, no Undo, no eval bar
    expect(screen.queryByRole('button', { name: /^Hint/ })).toBeNull();
    expect(screen.queryByRole('button', { name: 'Undo' })).toBeNull();
    expect(screen.queryByTestId('eval-bar')).toBeNull();
    await resign();
    expect(await screen.findByText('Not converted. It comes back on 26 Nov 2026.')).toBeInTheDocument();
    expect(screen.getByRole('heading', { name: 'You lost' })).toBeInTheDocument();
    expect(screen.getByText(/By resignation/)).toBeInTheDocument();
    // a drill is never saved as a game
    expect(screen.queryByRole('button', { name: 'Save the game' })).toBeNull();
    await userEvent.click(screen.getByRole('button', { name: 'Back to the drills' }));
    const drills = await section();
    await waitFor(() => expect(drills).toHaveTextContent('None due today'));
    const list = await allDrills();
    const first = (await list.findAllByRole('listitem'))[0];
    expect(first).toHaveTextContent('Got wrong, ');
    expect(first).toHaveTextContent('Comes back 26 Nov 2026');
  });

  it('S10l-14: the help and clock chosen for drills are the ones a drill starts with', async () => {
    const c = withPuzzles();
    renderApp(c, '/play');
    const list = await allDrills();
    await choose('Drill help', 'Coach');
    await userEvent.click(await list.findByRole('button', { name: /vs endgamer_rk/ }));
    await screen.findByTestId('drill-goal');
    expect(c.calls).toContain('drillStart:4:coach:unlimited');
  });

  it('S10l-15: no analysed games says where drills come from; a failed list can be asked again', async () => {
    renderApp(new FakeClient({ settings: savedSettings(), games: sampleGames(12) }), '/play');
    const drills = await section();
    expect(await within(drills).findByText(/No endgame drills yet/)).toBeInTheDocument();
    expect(drills).toHaveTextContent('12 more endgames after analysis');
  });

  it('S10l-16: a failed list and a failed start say why', async () => {
    const good = client();
    let fail = true;
    const c = withOverrides(good, {
      drillsList: () => (fail ? Promise.reject(new Error('The list failed.')) : good.drillsList()),
      drillStart: () => Promise.reject(new Error('The drill failed.')),
    }) as FakeClient;
    renderApp(c, '/play');
    expect(await screen.findByText(/The list failed\./)).toBeInTheDocument();
    fail = false;
    await userEvent.click(within(await section()).getByRole('button', { name: 'Try again' }));
    await userEvent.click(await screen.findByRole('button', { name: /the drill vs loosepawn_rk/ }));
    expect(await screen.findByText(/The drill failed\./)).toBeInTheDocument();
  });
});
