import { expect, type Page } from '@playwright/test';

export interface State {
  name: string;
  scenario: string;
  hash: string;
  /** What must be on screen once the state has settled. */
  ready: (page: Page) => Promise<void>;
  /** Commit a screenshot of this state as evidence (the evidence is capped at 20 files). */
  shot?: boolean;
  /** The evidence folder under docs/evidence/ for a committed screenshot (default step-8). */
  step?: string;
}

const LOCKED = (p: Page) => expect(p.getByRole('alert')).toContainText('database is locked');

/** Every screen of Step 8 in its four states: success, empty, loading, error. */
export const STATES_8: State[] = [
  {
    name: 'review-success',
    scenario: 'analysed',
    hash: '/games/12',
    shot: true,
    ready: async (p) => {
      await expect(p.getByRole('group', { name: 'Moves', exact: true }).getByRole('button')).toHaveCount(10);
      await expect(p.getByRole('group', { name: 'Moves', exact: true }).getByRole('button', { name: /, Mistake$/ })).toBeVisible();
      await expect(p.getByRole('img', { name: /Chart of your chance to win/ })).toBeVisible();
    },
  },
  {
    name: 'review-empty',
    scenario: 'unanalysed',
    hash: '/games/12',
    shot: true,
    ready: (p) => expect(p.getByRole('heading', { name: 'Not analysed yet' })).toBeVisible(),
  },
  {
    name: 'review-loading',
    scenario: 'loading',
    hash: '/games/12',
    ready: (p) => expect(p.getByRole('status')).toContainText('Loading the game'),
  },
  { name: 'review-error', scenario: 'failing', hash: '/games/12', ready: LOCKED },
  {
    name: 'puzzle-success',
    scenario: 'analysed',
    hash: '/puzzles/1',
    shot: true,
    ready: async (p) => {
      await expect(p.getByRole('heading', { name: 'Find the best move' })).toBeVisible();
      await expect(p.getByRole('button', { name: 'Type a move' })).toBeVisible();
    },
  },
  {
    name: 'puzzle-empty',
    scenario: 'returning',
    hash: '/puzzles',
    ready: (p) => expect(p.getByRole('heading', { name: 'No puzzles yet' })).toBeVisible(),
  },
  {
    name: 'puzzle-loading',
    scenario: 'loading',
    hash: '/puzzles',
    ready: (p) => expect(p.getByRole('status')).toContainText('Loading your puzzles'),
  },
  { name: 'puzzle-error', scenario: 'failing', hash: '/puzzles', ready: LOCKED },
  {
    name: 'hub-success',
    scenario: 'hub',
    hash: '/puzzles',
    ready: async (p) => {
      await expect(p.getByRole('heading', { name: 'Puzzles' })).toBeVisible();
      await expect(p.getByRole('region', { name: 'The next puzzle' })).toBeVisible();
      await expect(p.getByRole('heading', { name: 'Train one mistake' })).toBeVisible();
      await expect(p.getByRole('link', { name: /^Hung a piece 1/ })).toBeVisible();
      await expect(p.getByRole('link', { name: /^Missed a win 1/ })).toBeVisible();
      await expect(p.getByRole('link', { name: '2 endgames' })).toBeVisible();
    },
  },
  {
    name: 'hub-empty',
    scenario: 'returning',
    hash: '/puzzles',
    ready: (p) => expect(p.getByRole('heading', { name: 'No puzzles yet' })).toBeVisible(),
  },
  {
    name: 'hub-redirect',
    scenario: 'hub',
    hash: '/due',
    ready: (p) => expect(p.getByRole('heading', { name: 'Puzzles' })).toBeVisible(),
  },
  {
    name: 'openings-success',
    scenario: 'analysed',
    hash: '/openings',
    shot: true,
    ready: async (p) => {
      // the user's own as boards first (Step 10bs), every opening of the book one press away
      await expect(p.getByRole('link', { name: /^The Italian Game after its first moves/ })).toBeVisible();
      await p.getByRole('button', { name: /^All \d+$/ }).click();
      await expect(p.getByRole('region', { name: 'They choose these' })).toBeVisible();
      await p.getByRole('button', { name: /^Played \d+$/ }).click();
      await p.getByRole('button', { name: 'As Black' }).click();
      await expect(p.getByRole('link', { name: /Scandinavian Defense/ })).toBeVisible();
    },
  },
  {
    name: 'openings-empty',
    scenario: 'returning',
    hash: '/openings',
    ready: async (p) => {
      await p.getByRole('button', { name: /^Played \d+$/ }).click();
      await expect(p.getByRole('heading', { name: 'No openings to show yet' })).toBeVisible();
    },
  },
  {
    name: 'openings-loading',
    scenario: 'loading',
    hash: '/openings',
    ready: (p) => expect(p.getByRole('status')).toContainText('Loading your openings'),
  },
  { name: 'openings-error', scenario: 'failing', hash: '/openings', ready: LOCKED },
  {
    name: 'dashboard-success',
    scenario: 'analysed',
    hash: '/dashboard',
    shot: true,
    ready: async (p) => {
      await expect(p.getByRole('heading', { name: 'Progress', level: 1 })).toBeVisible();
      await expect(p.getByRole('group', { name: /Accuracy of each of your last 100 games/ })).toBeVisible();
    },
  },
  {
    name: 'dashboard-empty',
    scenario: 'fresh',
    hash: '/dashboard',
    ready: (p) => expect(p.getByRole('heading', { name: 'Nothing to show yet' })).toBeVisible(),
  },
  {
    name: 'dashboard-loading',
    scenario: 'loading',
    hash: '/dashboard',
    ready: (p) => expect(p.getByRole('status')).toContainText('Loading your progress'),
  },
  { name: 'dashboard-error', scenario: 'failing', hash: '/dashboard', ready: LOCKED },
  {
    name: 'settings-success',
    scenario: 'returning',
    hash: '/settings',
    ready: async (p) => {
      await expect(p.getByRole('heading', { name: 'Settings' })).toBeVisible();
      await expect(p.getByLabel('Engine depth')).toHaveValue('16');
      await expect(p.getByText('/home/ann/.local/share/chess-coach')).toBeVisible();
    },
  },
  {
    name: 'settings-empty',
    scenario: 'fresh',
    hash: '/settings',
    ready: (p) => expect(p.getByLabel('Your Lichess name')).toHaveValue(''),
  },
  {
    name: 'settings-loading',
    scenario: 'loading',
    hash: '/settings',
    ready: (p) => expect(p.getByRole('status')).toContainText('Loading your settings'),
  },
  { name: 'settings-error', scenario: 'failing', hash: '/settings', ready: LOCKED },
];

/** Step 9: the About screen, and Settings with the version, a found update and an engine that is missing. */
export const STATES_9: State[] = [
  {
    name: 'about-success',
    scenario: 'returning',
    hash: '/about',
    shot: true,
    step: 'step-9',
    ready: async (p) => {
      await expect(p.getByRole('heading', { name: 'About Rookshetra' })).toBeVisible();
      await expect(p.getByRole('link', { name: 'Copying.txt' })).toBeVisible();
    },
  },
  {
    name: 'settings-update-found',
    scenario: 'update-found',
    hash: '/settings',
    shot: true,
    step: 'step-9',
    ready: async (p) => {
      await expect(p.getByText('1.0.0', { exact: true })).toBeVisible();
      await p.getByRole('button', { name: 'Check for updates' }).click();
      await expect(p.getByRole('button', { name: 'Install version 1.1.0 and restart' })).toBeVisible();
    },
  },
  {
    name: 'settings-engine-missing',
    scenario: 'engine-missing',
    hash: '/settings',
    shot: true,
    step: 'step-9',
    ready: (p) => expect(p.getByRole('alert')).toContainText('Stockfish) was not found'),
  },
  {
    name: 'settings-update-fails',
    scenario: 'update-fails',
    hash: '/settings',
    ready: async (p) => {
      await p.getByRole('button', { name: 'Check for updates' }).click();
      await expect(p.getByRole('alert')).toContainText('Cannot check for updates');
    },
  },
];

/** Step 10c: the review with all ten grades, and a game still waiting in the queue. */
export const STATES_10C: State[] = [
  {
    name: 'review-grades',
    scenario: 'analysed',
    hash: '/games/10',
    ready: async (p) => {
      await expect(p.getByRole('group', { name: 'Moves', exact: true }).getByRole('button')).toHaveCount(10);
      await p.getByRole('button', { name: 'More about this game' }).click();
      await p.getByRole('button', { name: /^The game in numbers/ }).click();
      await expect(p.getByRole('region', { name: 'The game in numbers table' }).getByRole('table')).toBeVisible();
      await expect(p.getByText('What the colours and marks mean')).toBeVisible();
    },
  },
  {
    name: 'review-waiting',
    scenario: 'unanalysed',
    hash: '/games/10',
    ready: (p) => expect(p.getByText('Waiting for analysis (2 games ahead)')).toBeVisible(),
  },
];

/**
 * Step 10an: the Numbers tab of a game the user lost as White, with why their moves went wrong
 * and the turning point.
 */
export const STATES_10AN: State[] = [
  {
    name: 'review-why',
    scenario: 'analysed',
    hash: '/games/8',
    shot: true,
    step: 'step-10an',
    ready: async (p) => {
      await p.getByRole('button', { name: 'More about this game' }).click();
      await p.getByRole('button', { name: /^The game in numbers/ }).click();
      const why = p.getByRole('region', { name: 'Why it went wrong' });
      await expect(why.getByRole('listitem')).toHaveCount(2);
      await expect(p.getByText('Turning point: move 3')).toBeVisible();
      await expect(p.getByText('3. Bb5, your move. After it, or after the reply to it, you never got back to an even game.')).toBeVisible();
    },
  },
];
