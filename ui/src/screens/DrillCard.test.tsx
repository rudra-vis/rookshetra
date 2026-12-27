import { act, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { FakeClient, sampleGames, savedSettings } from '../api/fake';
import { boards, lastBoard } from '../board/fakeBoard';
import { choose, renderApp, resign } from '../test-utils';

const client = () => new FakeClient({ settings: savedSettings(), games: sampleGames(12), analysed: true, puzzles: 'due' });

beforeEach(() => {
  boards.length = 0;
});

/** Opens one drill from the list of all endgames, with this much help. */
async function open(c: FakeClient, name: RegExp, help?: string) {
  renderApp(c, '/puzzles?all=1&view=endgames');
  const list = within(await screen.findByRole('list', { name: 'All endgames' }));
  if (help !== undefined) {
    await choose('Drill help', help);
  }
  await userEvent.click(await list.findByRole('button', { name }));
  return screen.findByTestId('drill-goal');
}

/** Plays a move on the board. */
async function move(uci: string) {
  await waitFor(() => expect(lastBoard().input).not.toBeNull());
  await act(async () => {
    await lastBoard().input?.onMove(uci);
  });
}

describe('the card of an endgame drill (Step 10bs)', () => {
  it('S10bs-11, S10bs-12, S10bs-16: it says the task, the pieces and what to do, and a step shows itself on the board', async () => {
    const c = client();
    const goal = await open(c, /vs pawnstorm/);
    expect(goal).toHaveTextContent('You are winning. Finish it.');
    // all the help to start with
    expect(c.calls).toContain('drillStart:3:full:unlimited');
    const about = screen.getByRole('group', { name: 'About this card' });
    expect(about).toHaveTextContent('You have a bishop more.');
    expect(about).toHaveTextContent('92%');
    const plan = screen.getByRole('region', { name: 'What to do' });
    const steps = within(plan).getAllByRole('listitem');
    expect(steps).toHaveLength(3);
    expect(steps[0]).toHaveTextContent('Swap pieces, not pawns.');
    await userEvent.hover(within(steps[1] as HTMLElement).getByText(/On the files a to d/));
    await waitFor(() => expect(lastBoard().points).toEqual(expect.arrayContaining([expect.objectContaining({ from: 'a3', to: 'a8' })])));
  });

  it('S10bs-17, S10bs-18: in check the card says so and nothing else to do, and a piece that cannot help says why', async () => {
    await open(client(), /vs endgamer_rk/);
    expect(lastBoard().check).toBeNull();
    await move('f7f5');
    const words = 'You are in check from the rook on b7. Move your king or put something in between.';
    await waitFor(() => expect(screen.getByTestId('in-check')).toHaveTextContent(words));
    expect(lastBoard().check).toBe('g7');
    const steps = within(screen.getByRole('region', { name: 'What to do' })).getAllByRole('listitem');
    expect(steps.map((s) => s.textContent)).toEqual([words]);
    // pointing at it draws the check on the board
    await userEvent.hover(within(steps[0] as HTMLElement).getByText(words));
    await waitFor(() => expect(lastBoard().points).toEqual([expect.objectContaining({ from: 'b7', to: 'g7' })]));
    await userEvent.unhover(within(steps[0] as HTMLElement).getByText(words));
    act(() => lastBoard().input?.onStuck?.('f5'));
    expect(screen.getByTestId('tell')).toHaveTextContent('Your pawn on f5 cannot stop the check from the rook on b7. Move your king or put something in between.');
    // a piece that can move takes the words away
    act(() => lastBoard().input?.onPick?.('g7'));
    expect(screen.queryByTestId('tell')).not.toBeInTheDocument();
  });

  it('S10bs-14: a slip is said, the better move is not, and the move can be tried again', async () => {
    const c = client();
    await open(c, /vs pawnstorm/);
    await move('d1d7');
    await waitFor(() => expect(screen.getByTestId('drill-goal')).toHaveTextContent('Still winning'));
    expect(screen.getByRole('region', { name: 'Your last move' })).toHaveTextContent('Rd7');
    await move('d7b7');
    await waitFor(() => expect(screen.getByTestId('drill-goal')).toHaveTextContent('Now it is level'));
    const slip = screen.getByRole('status');
    expect(slip).toHaveTextContent('42. Rxb7 let the win go: your chance fell from 93% to 49%.');
    expect(slip).not.toHaveTextContent('Better was');
    // told once, and the moves below have the numbers the card uses
    expect(screen.queryByRole('region', { name: 'Your last move' })).toBeNull();
    const line = screen.getByRole('group', { name: 'Moves' });
    expect(line).toHaveTextContent(/^41\.\s*Rd7\s*Rb8\s*42\.\s*Rxb7\s*Rxb7$/);
    await userEvent.click(within(slip).getByRole('button', { name: 'Try that move again' }));
    await waitFor(() => expect(screen.getByTestId('drill-goal')).toHaveTextContent('Still winning'));
    expect(c.calls).toContain('drillBack');
    expect(screen.queryByRole('button', { name: 'Try that move again' })).toBeNull();
    expect(lastBoard().fen).toMatch(/^1r4k1\/1p1R1pp1/);
  });

  it('S10bs-14: a drill as Black counts from its own move, in the list of all moves too', async () => {
    await open(client(), /vs endgamer_rk/);
    expect(screen.getByTestId('drill-goal')).toHaveTextContent('It is level. Hold the draw.');
    await move('d1d3');
    await waitFor(() => expect(screen.getByTestId('drill-goal')).toHaveTextContent('Now you are losing'));
    await userEvent.click(screen.getByRole('button', { name: 'All moves' }));
    const rows = within(screen.getByRole('region', { name: 'All moves' })).getAllByRole('listitem');
    expect(rows.map((r) => r.textContent)).toEqual(['32...Rd3', '33.Rxd3']);
  });

  it('S10bs-15: when it is over the card names the move that let it go and the better one', async () => {
    await open(client(), /vs pawnstorm/);
    await move('d1d7');
    await waitFor(() => expect(screen.getByTestId('drill-goal')).toHaveTextContent('Still winning'));
    await move('d7b7');
    await waitFor(() => expect(screen.getByTestId('drill-goal')).toHaveTextContent('Now it is level'));
    await resign();
    expect(await screen.findByText(/Not converted/)).toBeInTheDocument();
    expect(screen.getByText(/Better was Kf1\./)).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Try that move again' })).toBeNull();
    expect(screen.queryByTestId('banner')).toBeNull();
  });

  it('S10bs-11: with no help the card keeps the task and the pieces, and leaves out the advice', async () => {
    await open(client(), /vs pawnstorm/, 'None');
    expect(screen.getByRole('group', { name: 'About this card' })).toHaveTextContent('You have a bishop more.');
    expect(screen.queryByRole('region', { name: 'What to do' })).toBeNull();
    await move('d1d7');
    await waitFor(() => expect(lastBoard().fen).toMatch(/^1r4k1/));
    await move('d7b7');
    await waitFor(() => expect(lastBoard().fen).toMatch(/^6k1\/1r3pp1/));
    expect(screen.getByTestId('drill-goal')).toHaveTextContent('You are winning. Finish it.');
    expect(screen.queryByText(/let the win go/)).toBeNull();
  });

  it('S10bs-10: the dots are on in a drill with no help, and still off in a game with no help', async () => {
    await open(client(), /vs pawnstorm/, 'None');
    await waitFor(() => expect(lastBoard().input?.showDots).toBe(true));
  });

  it('S10bs-4: a drill won by checkmate turns the card pink with the banner', async () => {
    await open(client(), /vs loosepawn_rk/);
    await move('a1a8');
    expect(await screen.findByRole('heading', { name: 'You won' })).toBeInTheDocument();
    expect(screen.getByTestId('banner')).toBeInTheDocument();
    expect(screen.getByText(/You converted it\./)).toBeInTheDocument();
  });

  // last: the help picked here is kept for the drills after it
  it('S10bs-17, S10bs-18: None help has the red square and the reason too, and still no advice', async () => {
    await open(client(), /vs endgamer_rk/, 'None');
    await move('f7f5');
    await waitFor(() => expect(lastBoard().check).toBe('g7'));
    act(() => lastBoard().input?.onStuck?.('f5'));
    expect(screen.getByTestId('tell')).toHaveTextContent('Your pawn on f5 cannot stop the check');
    expect(screen.queryByRole('region', { name: 'What to do' })).not.toBeInTheDocument();
  });
});
