import { act, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it } from 'vitest';
import { FakeClient, sampleGames, savedSettings } from '../api/fake';
import { boards, lastBoard } from '../board/fakeBoard';
import { renderApp, resign } from '../test-utils';
import { controlName, formatClock, isLow } from './clocks';
import { timeName } from './PlaySetup';

const client = (options: ConstructorParameters<typeof FakeClient>[0] = {}) => new FakeClient({ settings: savedSettings(), games: sampleGames(12), analysed: true, ...options });
const open = async (c: FakeClient) => {
  renderApp(c, '/play');
  await screen.findByRole('region', { name: 'New game' });
  return c;
};
/** The Time window, open: the button that names the clock opens it. */
const timeWindow = async () => {
  await userEvent.click(screen.getByRole('button', { name: /^Time/ }));
  return within(screen.getByRole('dialog', { name: 'Time' }));
};
const setTime = async (name: string) => {
  await userEvent.click((await timeWindow()).getByRole('button', { name }));
};
const startGame = async () => {
  await userEvent.click(screen.getByRole('button', { name: 'White' }));
  await userEvent.click(screen.getByRole('button', { name: 'Start game' }));
  await screen.findByRole('group', { name: 'Moves' });
};

beforeEach(() => {
  boards.length = 0;
});

describe('the clock (Step 10ad)', () => {
  it('S10ad-16: writes times as a clock does, names controls and knows low time', () => {
    expect(formatClock(5_400_000)).toBe('1:30:00');
    expect(formatClock(1_799_999)).toBe('29:59');
    expect(formatClock(9_450)).toBe('0:09.4');
    expect(formatClock(-5)).toBe('0:00.0');
    expect([controlName('600+0', true), controlName('600+0'), controlName('180+2'), controlName('unlimited')]).toEqual(['10 min', '10+0', '3+2', 'Unlimited']);
    // the menu says "No clock" where the clock helper says "Unlimited"
    expect(timeName('unlimited')).toBe('No clock');
    expect(isLow(19_999, '1800+0')).toBe(true);
    expect(isLow(20_000, '1800+0')).toBe(false);
    // a one-minute game is low under six seconds
    expect([isLow(6_000, '60+0'), isLow(5_999, '60+0')]).toEqual([false, true]);
  });

  it('S10ad-17: 30 min is the first default; the Time window lists every control and the choice is sent', async () => {
    const c = await open(client());
    expect(screen.getByRole('button', { name: /^Time/ })).toHaveTextContent('30 min');
    const win = await timeWindow();
    expect(['10 min', '30 min', 'No clock'].map((n) => win.getByRole('button', { name: n }).getAttribute('aria-pressed'))).toEqual(['false', 'true', 'false']);
    const names = ['Bullet', 'Blitz', 'Rapid', 'Classical'].flatMap((g) => within(win.getByRole('group', { name: g })).getAllByRole('button').map((b) => b.textContent));
    expect(names).toEqual(['1 min', '1+1', '2+1', '3 min', '3+2', '5 min', '5+3', '10+5', '15+10', '30+20', '60 min', '90+30']);
    await userEvent.click(win.getByRole('button', { name: '3+2' }));
    // a pick closes the window and the button names it
    expect(screen.queryByRole('dialog', { name: 'Time' })).toBeNull();
    expect(screen.getByRole('button', { name: /^Time/ })).toHaveTextContent('3+2');
    await startGame();
    expect(c.calls.join(' ')).toContain('playNew');
    expect(screen.getByTestId('clock-you')).toHaveTextContent('3:00');
    // remembered next time
    await resign();
    await userEvent.click(await screen.findByRole('button', { name: 'Throw it away' }));
    await screen.findByRole('region', { name: 'New game' });
    await waitFor(() => expect(screen.getByRole('button', { name: /^Time/ })).toHaveTextContent('3+2'));
  });

  it('S10ad-18: a custom control is sent as seconds and increment', async () => {
    await open(client());
    const win = await timeWindow();
    await userEvent.clear(win.getByLabelText('Minutes'));
    await userEvent.type(win.getByLabelText('Minutes'), '7');
    await userEvent.clear(win.getByLabelText('Seconds a move'));
    await userEvent.type(win.getByLabelText('Seconds a move'), '4');
    await userEvent.click(win.getByRole('button', { name: 'Use' }));
    expect(screen.getByRole('button', { name: /^Time/ })).toHaveTextContent('7+4');
    await startGame();
    expect(screen.getByTestId('clock-you')).toHaveTextContent('7:00');
  });

  it('S10ad-19: a game with no clock shows no clocks and no Pause', async () => {
    await open(client());
    await setTime('No clock');
    await startGame();
    expect(screen.queryByTestId('clock-you')).toBeNull();
    expect(screen.queryByRole('button', { name: 'Pause' })).toBeNull();
  });

  it('S10ad-20: pause stops the clocks and takes no move; in None it hides the board and the moves', async () => {
    await open(client());
    await userEvent.click(within(screen.getByRole('group', { name: 'Assist' })).getByRole('button', { name: 'None' }));
    await startGame();
    await waitFor(() => expect(lastBoard().input).not.toBeNull());
    await userEvent.click(screen.getByRole('button', { name: 'Pause' }));
    expect(await screen.findByText(/board is hidden until you resume/)).toBeInTheDocument();
    expect(screen.queryByRole('group', { name: 'Moves' })).toBeNull();
    expect(document.querySelector('.cover')).not.toBeNull();
    expect(lastBoard().input).toBeNull();
    await userEvent.click(screen.getAllByRole('button', { name: 'Resume' })[0] as HTMLElement);
    await waitFor(() => expect(lastBoard().input).not.toBeNull());
    expect(document.querySelector('.cover')).toBeNull();
    expect(screen.getByRole('group', { name: 'Moves' })).toBeInTheDocument();
  });

  it('S10ad-21: in another level a pause keeps the board', async () => {
    await open(client());
    await startGame();
    await userEvent.click(screen.getByRole('button', { name: 'Pause' }));
    await screen.findByRole('heading', { name: 'Paused' });
    expect(screen.getAllByRole('button', { name: 'Resume' })).toHaveLength(2);
    expect(screen.queryByText(/hidden until you resume/)).toBeNull();
    expect(document.querySelector('.cover')).toBeNull();
  });

  it('S10ad-22: when the clock on screen reaches zero the screen asks, and the loss shows', async () => {
    const c = await open(client({ clockStartMs: 300 }));
    await startGame();
    await act(() => new Promise((resolve) => setTimeout(resolve, 600)));
    expect(await screen.findByRole('heading', { name: 'You lost' })).toBeInTheDocument();
    expect(screen.getByText(/By time \(0-1\)/)).toBeInTheDocument();
    expect(screen.getByTestId('clock-you')).toHaveTextContent('0:00.0');
    expect(c.calls.filter((call) => call === 'playState').length).toBeGreaterThan(1);
  });
});

describe('a game opened while it is the engine’s turn (B-109)', () => {
  it('B-109: asks for the engine’s move once, so the game never sits at "thinking"', async () => {
    const good = client();
    await good.playNew({ fen: null, color: 'white', level: 9, assist: 'full', custom: [], clock: 'unlimited', book_line: null });
    const asked: string[] = [];
    const c = Object.assign(Object.create(good) as FakeClient, {
      playState: async () => {
        const now = await good.playState();
        return now ? { ...now, my_turn: false, legal: [] } : null;
      },
      playEngineMove: async () => {
        asked.push('playEngineMove');
        return good.playEngineMove();
      },
    });
    renderApp(c, '/play');
    await screen.findByRole('group', { name: 'Moves' });
    expect(await screen.findByRole('heading', { name: 'Your move' })).toBeInTheDocument();
    expect(asked).toEqual(['playEngineMove']);
  });
});
