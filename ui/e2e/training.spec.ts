// Step 10aw: the training boards are as large as the game's and say the task; games played from a
// game are listed under it; any game downloads as a PGN.
import { expect, type Page, test } from '@playwright/test';
import { expectSound, keep, problems, watch } from './support';

const WIDTHS = [
  { name: '1280', width: 1280, height: 800 },
  { name: '360', width: 360, height: 740 },
  { name: '1920', width: 1920, height: 1080 },
];
const DRILL_LINE = encodeURIComponent('black:e2e4 d7d5 e4d5 d8d5 b1c3 d5a5');

async function board(page: Page) {
  const wrap = page.getByTestId('board-wrap').first();
  await expect(wrap).toBeVisible();
  const box = await wrap.boundingBox();
  if (!box) throw new Error('no board');
  return box;
}

/** A page from scratch (the fake client starts over). */
async function open(page: Page, url: string) {
  await page.goto('about:blank');
  await page.goto(url);
}

for (const size of WIDTHS) {
  test(`training boards at ${size.name}: as large as a game's, with the task beside them`, async ({ page }, info) => {
    watch(page);
    await page.setViewportSize(size);
    const project = info.project.name;

    // the board of an ordinary game at this size is the measure (no clocks: they take height)
    await open(page, '/?scenario=drills#/play');
    const panel = page.getByRole('region', { name: 'New game' });
    await panel.getByRole('button', { name: /^Time/ }).click();
    await page.getByRole('dialog', { name: 'Time' }).getByRole('button', { name: 'No clock' }).click();
    await panel.getByRole('button', { name: 'Start game' }).click();
    await expect(page.getByRole('group', { name: 'The game' }).getByRole('button', { name: 'Resign' })).toBeVisible();
    const game = await board(page);

    const screens: { name: string; go: () => Promise<void> }[] = [
      {
        name: 'puzzle',
        go: async () => {
          await open(page, '/?scenario=analysed#/puzzles/1');
          await expect(page.getByTestId('goal')).toHaveCount(0);
          await page.getByRole('group', { name: 'Help' }).getByRole('button', { name: 'Goal', exact: true }).click();
          await expect(page.getByTestId('goal')).toContainText('Goal: Get a clear advantage');
        },
      },
      {
        name: 'punish',
        go: async () => {
          await open(page, '/?scenario=variants#/puzzles/5');
          await expect(page.getByRole('heading', { name: 'Find what they missed' })).toBeVisible();
        },
      },
      {
        name: 'swapped',
        go: async () => {
          await open(page, '/?scenario=variants#/puzzles/1');
          await expect(page.getByRole('heading', { name: 'Find the best move' })).toBeVisible();
        },
      },
      {
        name: 'practice',
        go: async () => {
          await open(page, '/?scenario=analysed#/practice/fork/0aBcD');
          await expect(page.getByRole('group', { name: 'Help' }).getByRole('button', { name: 'Goal', exact: true })).toBeVisible();
        },
      },
      {
        name: 'opening-drill',
        go: async () => {
          await open(page, `/?scenario=drills#/drill/${DRILL_LINE}`);
          await expect(page.getByRole('heading', { name: /Drill: Scandinavian Defense/ })).toBeVisible();
        },
      },
      {
        name: 'endgame-drill',
        go: async () => {
          await open(page, '/?scenario=drills#/play');
          await page.getByRole('button', { name: /the drill/ }).first().click();
          await expect(page.getByRole('heading', { name: 'Endgame drill', level: 1 })).toBeVisible();
        },
      },
    ];
    for (const screen of screens) {
      await screen.go();
      const at = await board(page);
      // never smaller than a game's; on a wide window the very same size
      expect(at.width, `${screen.name}: the board is at least as wide as a game's (${String(at.width)} vs ${String(game.width)})`).toBeGreaterThanOrEqual(game.width - 1);
      if (size.width >= 1280) {
        expect(at.width, `${screen.name}: and no wider`).toBeLessThanOrEqual(game.width + 1);
      }
      if (size.name === '1280') {
        expect(at.y + at.height, `${screen.name}: the whole board shows without scrolling`).toBeLessThanOrEqual(size.height);
        console.log(`board ${screen.name} ${project}: ${String(at.width)} px (a game: ${String(game.width)} px)`);
      }
      await expectSound(page);
      await keep(page, `10aw-${screen.name}-${size.name}`, project);
    }
    expect(problems.get(page)).toEqual([]);
  });

  test(`a game's own menu and the games played from it at ${size.name}`, async ({ page }, info) => {
    watch(page);
    await page.setViewportSize(size);
    const project = info.project.name;
    await open(page, '/?scenario=analysed#/games');
    const list = page.getByRole('list', { name: 'Your games' });
    await list.getByRole('link', { name: /against/i }).first().click();
    await expect(page.getByRole('group', { name: 'Moves', exact: true })).toBeVisible();
    // the address of the game without its move, such as #/games/12
    const gameHash = new URL(page.url()).hash.split('?')[0] ?? '';

    // three games from three moves of this game, without leaving the page
    const goTo = (hash: string) => page.evaluate((to) => (window.location.hash = to), hash);
    const moves = page.getByRole('group', { name: 'Moves', exact: true });
    for (const plies of [2, 4, 6]) {
      // leave and come back, so the review opens on the position in the address
      await goTo('#/games');
      await expect(page.getByRole('list', { name: 'Your games' })).toBeVisible();
      await goTo(`${gameHash}?move=${String(plies)}`);
      await expect(moves.locator('[aria-current="step"]')).toHaveCount(1);
      await page.getByRole('button', { name: 'Play from here', exact: true }).click();
      await page.getByRole('region', { name: 'New game' }).getByRole('button', { name: 'Start game' }).click();
      await page.getByRole('group', { name: 'The game' }).getByRole('button', { name: 'Resign' }).click();
      await page.getByRole('button', { name: 'Resign', exact: true }).first().click();
      await expect(page.getByRole('button', { name: 'Save the game' })).toBeVisible();
      // a game in progress is in the way: the box, once, for the screenshot
      if (plies === 2) {
        await goTo(`${gameHash}?move=2`);
        await page.getByRole('button', { name: 'Play from here', exact: true }).click();
        const held = page.getByRole('region', { name: 'Your game in progress' });
        await expect(held).toBeVisible();
        await expectSound(page);
        await keep(page, `10aw-held-game-${size.name}`, project);
        await held.getByRole('button', { name: 'Save it' }).click();
        await expect(page.getByRole('region', { name: 'New game' })).toBeVisible();
      } else {
        await page.getByRole('button', { name: 'Save the game' }).click();
        await expect(page.getByText(/Saved\./)).toBeVisible();
      }
    }
    await goTo(`${gameHash}?move=0`);
    await expect(moves).toBeVisible();
    // the moves a game was played from carry a mark (move 2, 4 and 6 are three plies: two moves of the strip, one of them twice)
    await expect(moves.getByRole('button', { name: /a game was played from here/ }).first()).toBeVisible();
    await page.getByRole('button', { name: 'All moves' }).click();
    await expect(page.getByRole('region', { name: 'All moves' }).getByTestId('played-mark').first()).toBeVisible();
    await expectSound(page);
    await keep(page, `10aw-move-marks-${size.name}`, project);
    await page.getByRole('button', { name: 'Close the list' }).click();
    await page.getByRole('button', { name: 'More about this game' }).click();
    await page.getByRole('button', { name: 'Download PGN' }).click();
    await expect(page.getByText(/^Saved to \/home\/ann\/Downloads\//)).toBeVisible();
    // the line about the file does not sit on top of the game's title
    const note = await page.getByText(/^Saved to/).boundingBox();
    // the words of the title, not the heading's full-width box
    const title = await page.getByRole('heading', { level: 1 }).evaluate((h1) => {
      const range = document.createRange();
      range.selectNodeContents(h1);
      const r = range.getBoundingClientRect();
      return { x: r.x, y: r.y, width: r.width, height: r.height };
    });
    expect(note && (note.y + note.height <= title.y || note.y >= title.y + title.height || note.x >= title.x + title.width), 'the note covers the title').toBeTruthy();
    await expectSound(page);
    await page.getByRole('button', { name: 'More about this game' }).click();
    await page.getByRole('button', { name: /^Played from this game \(3\)/ }).click();
    const played = page.getByRole('list', { name: 'Played from this game' });
    await expect(played.getByRole('link')).toHaveCount(3);
    await keep(page, `10aw-game-with-played-${size.name}`, project);
    await played.getByRole('link').first().click();
    await expect(page.getByTestId('played-from')).toContainText('Played from move 1 of');
    await expectSound(page);
    await keep(page, `10aw-played-from-${size.name}`, project);
    await page.getByRole('navigation', { name: 'Main' }).getByRole('link', { name: 'Games' }).click();
    await page.getByRole('button', { name: 'Engine games' }).click();
    await expect(page.getByText(/^from .+ vs .+, move \d$/)).toHaveCount(3);
    await expectSound(page);
    await keep(page, `10aw-engine-games-${size.name}`, project);
    expect(problems.get(page)).toEqual([]);
  });
}
