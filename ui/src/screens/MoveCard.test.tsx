import { act, fireEvent, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { LONG_MATE, SLOW_LOSS } from '../api/cardPictures';
import { FakeClient, sampleGames, savedSettings, SCENARIOS } from '../api/fake';
import { CARDS_BLACK_ID, CARDS_WHITE_ID, sampleReview, TEN_GRADES_GAME_ID } from '../api/fixtures';
import type { MapMoveView, MoveExplanation } from '../api/client';
import { boards, lastBoard } from '../board/fakeBoard';
import { FRAME_MS } from '../look/Shows';
import { renderApp, withOverrides } from '../test-utils';
import { hoverText } from './MoveMapLayer';

/** The parts of a card a test does not speak of. */
const REST: Omit<MoveExplanation, 'verdict'> = {
  situation: 'The game was level, and it still is.',
  chance: 'Your chance to win: stays 52%',
  score: 'score +0.2',
  chance_before: 52,
  chance_after: 52,
  note: null,
  main: null,
  why: false,
  main_show: null,
  film: null,
  fix: null,
  little: null,
  calm: false,
};
/** The card's own lines; the moves to go to under them have words too. */
const words = () => [...screen.getByLabelText('This move').querySelectorAll('p')].filter((p) => p.closest('.rv-room') === null).map((p) => p.textContent);

/** The sample review with the card of its first move replaced. */
async function openWith(card: MoveExplanation | null) {
  const [g] = sampleGames(1);
  if (!g) {
    throw new Error('no game');
  }
  const base = sampleReview(g, true);
  const moves = base.moves.map((m, i) => (i === 0 ? { ...m, explanation: card } : m));
  const review = { ...base, moves };
  renderApp(withOverrides(new FakeClient({ settings: savedSettings(), games: sampleGames(12) }), { reviewGame: () => Promise.resolve(review) }), '/games/1');
  await screen.findByRole('group', { name: 'Mistakes' });
  await userEvent.keyboard('{ArrowRight}');
}

/** One of the three cards of the approved pictures (Step 10br): their move, their words, their positions. */
async function pictured(game: number, position: number) {
  const client = (SCENARIOS['card-pictures'] as () => FakeClient)();
  renderApp(client, `/games/${String(game)}?move=${String(position)}`);
  await screen.findByRole('group', { name: 'Mistakes' });
  await waitFor(() => expect(boards.length).toBeGreaterThan(0));
  return client;
}
const card = () => screen.getByLabelText('This move');
const line = (name: string) => within(card()).getByRole('group', { name });
const foot = () => card().querySelector('.rc-foot')?.textContent;

describe('the move card (Step 10z)', () => {
  it('S10av-10, S10br-2: shows where you stand, your chance, why and what was better, each on its own line and by its name', async () => {
    await openWith({
      ...REST,
      verdict: 'Blunder: a serious error',
      situation: 'The game was level. Now you are losing.',
      chance: 'Your chance to win: 52% → 2%',
      score: 'score +0.2 → −10.0',
      main: 'Ng4 leaves your queen on d8 hanging: your opponent takes it with Bxd8.',
      why: true,
      fix: 'h6. It threatens their bishop on g5.',
    });
    expect(screen.getByRole('heading', { level: 2, name: 'Blunder' })).toBeInTheDocument();
    expect(card()).toHaveTextContent('1. e4 · your move');
    expect(words()).toEqual([
      'The game was level. Now you are losing.',
      'Your chance to win: 52% → 2% score +0.2 → −10.0',
      'Why: Ng4 leaves your queen on d8 hanging: your opponent takes it with Bxd8.',
      'Better: h6. It threatens their bishop on g5.',
    ]);
    expect([...card().querySelectorAll('p b')].map((b) => b.textContent)).toEqual(['Your chance to win: 52% → 2%', 'Why:', 'Better:']);
  });

  it('S10av-10: a quiet move has only where you stand and the numbers; nothing is made up, and no line is offered', async () => {
    await openWith({ ...REST, calm: true, verdict: 'Best: the engine’s choice' });
    expect(words()).toEqual(['The game was level, and it still is.', 'Your chance to win: stays 52% score +0.2']);
    expect(card().querySelector('.rc-box, .route, .rc-foot')).toBeNull();
  });

  it('S10br-2: what a good move does has no "Why:" before it, and a note stands under the numbers', async () => {
    await openWith({ ...REST, calm: true, verdict: 'Good: a fine move', chance: 'Your chance to win: stays 100%', score: 'score mate in 4 → mate in 6', main: 'Qh2+ gives check.', note: 'Still a forced mate, only slower.' });
    expect(words()).toEqual(['The game was level, and it still is.', 'Your chance to win: stays 100% score mate in 4 → mate in 6', 'Still a forced mate, only slower.', 'Qh2+ gives check.']);
  });

  it('S10bo-5, S10bo-12: a small loss names the better move and why in a box, and offers no line', async () => {
    await openWith({ ...REST, verdict: 'Good: a fine move', little: { uci: 'd2f3', san: 'Ndf3', why: 'It brings the queen to h5 after O-O.' }, chance: 'Your chance to win: 52% → 47%', chance_after: 47 });
    const better = card().querySelector('.card-little');
    expect(better).toHaveTextContent('A little better: Ndf3. It brings the queen to h5 after O-O.');
    expect(better?.querySelector('b')?.textContent).toBe('A little better:');
    expect(card().querySelector('.route')).toBeNull();
  });
});

describe('the three approved cards, word for word (Step 10br)', () => {
  beforeEach(() => {
    boards.length = 0;
  });

  it('S10br-2 and S10br-11: a king let off', async () => {
    await pictured(CARDS_WHITE_ID, 14);
    await screen.findByTestId('trap');
    expect(card().querySelector('.k-top')).toHaveTextContent('7... Bxg4 · their move');
    expect(words()).toEqual([
      'You were losing, and you still are.',
      'Your chance to win: 10% → 23% score −5.9 → −3.3',
      'Why: Bxg4 lets your king off. Qh4+ gives 3 checks in a row and drives it out to b3.',
      'Better: Qh4+. Best play goes on like this:',
      'Can you take the bishop? No: fxg4 wins it, but then Qf2# gives checkmate.',
      'Point at a move to see it on the board. Open in Explore',
    ]);
    expect(line('The better line')).toHaveTextContent('7...Qh4+8.Kd2Qg5+9.Kc3Bd4+10.Kb3');
    expect(line('Why not')).toHaveTextContent('8.fxg4Qf2#');
  });

  it('S10br-7: a mate in 8 shows its first six moves and opens whole in Explore', async () => {
    const client = await pictured(CARDS_WHITE_ID, 35);
    expect(words()).toEqual([
      'You were winning, and you still are.',
      'Your chance to win: stays 100% score mate in 8 → +24.1',
      'Why: Qxd5+ lets a forced checkmate go.',
      'Better: Ne5, checkmate in 8 moves whatever they play. It starts like this:',
      'Point at a move to see it on the board. ',
    ]);
    expect(within(line('The better line')).getAllByRole('button')).toHaveLength(6);
    await userEvent.click(within(card()).getByRole('button', { name: 'See the whole mate in Explore' }));
    await waitFor(() => expect(client.explored).toHaveLength(1));
    expect(client.explored[0]).toMatchObject({ fen: LONG_MATE.move.fen_before, line: LONG_MATE.move.better?.line_uci, played: 'c6d5' });
    expect(client.explored[0]?.line).toHaveLength(15);
  });

  it('S10br-8: a slow loss has its moves as buttons; pointing shows one, a press keeps it, and the rest is in Explore', async () => {
    const client = await pictured(CARDS_BLACK_ID, 43);
    const { move } = SLOW_LOSS;
    expect(words()).toEqual([
      'You were winning, and you still are.',
      'Your chance to win: 94% → 95% score −7.5 → −8.2',
      'Why: Nc2 loses 2 points of material within 7 moves.',
      'Point at a move to see it on the board. Open in Explore',
    ]);
    const third = within(line('What follows')).getByRole('button', { name: 'Qe2' });
    expect(line('What follows')).toHaveTextContent('22...Rxc123.Rxc1Qe224.Bh3Qd225.Rf1');
    await userEvent.hover(third);
    expect(lastBoard().fen).toBe(move.explanation?.film?.steps[2]?.fen);
    expect(foot()).toBe('23... Qe2 attacks their knight on c2 and their bishop on g2. Move 3 of 13. See all 13 in Explore');
    expect(third).toHaveAttribute('aria-pressed', 'false');
    await userEvent.unhover(third);
    expect(lastBoard().fen).toBe(move.fen_after);
    await userEvent.click(third);
    await userEvent.unhover(third);
    expect(third).toHaveAttribute('aria-pressed', 'true');
    expect(lastBoard().fen).toBe(move.explanation?.film?.steps[2]?.fen);
    await userEvent.click(within(card()).getByRole('button', { name: /^See all 13 in Explore/ }));
    await waitFor(() => expect(client.explored).toHaveLength(1));
    expect(client.explored[0]).toMatchObject({ fen: move.fen_before, played: 'd4c2' });
    expect(client.explored[0]?.line).toHaveLength(14);
  });

  it('S10br-8: pointing at the sentence plays every move up to its end, one by one, and leaving puts the game back', async () => {
    await pictured(CARDS_BLACK_ID, 43);
    const film = SLOW_LOSS.move.explanation?.film?.steps ?? [];
    const sentence = card().querySelector('.shows') as HTMLElement;
    vi.useFakeTimers();
    try {
      fireEvent.pointerEnter(sentence);
      const seen = [lastBoard().fen];
      for (let i = 1; i < 16; i += 1) {
        act(() => vi.advanceTimersByTime(FRAME_MS));
        seen.push(lastBoard().fen);
      }
      // thirteen positions in their order, then it stays at the end
      expect(seen.slice(0, 13)).toEqual(film.map((s) => s.fen));
      expect(new Set(seen.slice(12)).size).toBe(1);
      expect(foot()).toBe('28... Qxb2 takes the pawn on b2 and attacks the pawn on c3. Move 13 of 13. See all 13 in Explore');
      fireEvent.pointerLeave(sentence);
      expect(lastBoard().fen).toBe(SLOW_LOSS.move.fen_after);
      act(() => vi.advanceTimersByTime(5 * FRAME_MS));
      expect(lastBoard().fen).toBe(SLOW_LOSS.move.fen_after);
    } finally {
      vi.useRealTimers();
    }
  });

  /** The mouse at rest at this place, where the card has just put its sentence: the web view sends "enter", WebKit "move" too. */
  const slidUnder = (el: HTMLElement, place: { clientX: number; clientY: number }) => {
    fireEvent.pointerEnter(el, place);
    fireEvent.pointerMove(el, place);
  };

  it('S10br-8: a sentence or a move that comes to lie under a still mouse shows nothing until the mouse moves', async () => {
    await pictured(CARDS_BLACK_ID, 43);
    const { move } = SLOW_LOSS;
    const sentence = card().querySelector('.shows') as HTMLElement;
    fireEvent.pointerMove(document.body, { clientX: 900, clientY: 250 });
    slidUnder(sentence, { clientX: 900, clientY: 250 });
    expect(lastBoard().fen).toBe(move.fen_after);
    fireEvent.pointerMove(sentence, { clientX: 903, clientY: 250 });
    expect(lastBoard().fen).toBe(move.explanation?.film?.steps[0]?.fen);
    fireEvent.pointerLeave(sentence, { clientX: 903, clientY: 290 });
    fireEvent.pointerMove(document.body, { clientX: 903, clientY: 290 });
    expect(lastBoard().fen).toBe(move.fen_after);
    const third = within(line('What follows')).getByRole('button', { name: 'Qe2' });
    slidUnder(third, { clientX: 903, clientY: 290 });
    expect(lastBoard().fen).toBe(move.fen_after);
    fireEvent.pointerMove(third, { clientX: 904, clientY: 290 });
    expect(lastBoard().fen).toBe(move.explanation?.film?.steps[2]?.fen);
  });

  it('S10br-8: after a press a hand that shakes a little starts nothing; coming to the sentence from elsewhere does', async () => {
    await pictured(CARDS_BLACK_ID, 43);
    const { move } = SLOW_LOSS;
    const sentence = card().querySelector('.shows') as HTMLElement;
    fireEvent.pointerMove(document.body, { clientX: 900, clientY: 250 });
    fireEvent.click(document.body, { clientX: 900, clientY: 250 });
    slidUnder(sentence, { clientX: 900, clientY: 250 });
    fireEvent.pointerMove(sentence, { clientX: 902, clientY: 251 });
    fireEvent.pointerMove(sentence, { clientX: 904, clientY: 250 });
    expect(lastBoard().fen).toBe(move.fen_after);
    fireEvent.pointerMove(sentence, { clientX: 912, clientY: 250 });
    expect(lastBoard().fen).toBe(move.explanation?.film?.steps[0]?.fen);
    fireEvent.pointerLeave(sentence, { clientX: 912, clientY: 400 });
    fireEvent.pointerMove(document.body, { clientX: 912, clientY: 400 });
    // where the press was is a place like any other by now
    fireEvent.pointerEnter(sentence, { clientX: 900, clientY: 250 });
    expect(lastBoard().fen).toBe(move.explanation?.film?.steps[0]?.fen);
  });

  it('S10br-8: a step to another move stops the film, and less motion goes straight to its end', async () => {
    await pictured(CARDS_BLACK_ID, 43);
    vi.useFakeTimers();
    try {
      fireEvent.pointerEnter(card().querySelector('.shows') as HTMLElement);
      act(() => vi.advanceTimersByTime(FRAME_MS));
      fireEvent.keyDown(window, { key: 'ArrowLeft' });
      const there = lastBoard().fen;
      act(() => vi.advanceTimersByTime(5 * FRAME_MS));
      expect(lastBoard().fen).toBe(there);
      fireEvent.keyDown(window, { key: 'ArrowRight' });
      vi.stubGlobal('matchMedia', () => ({ matches: true }));
      fireEvent.pointerEnter(card().querySelector('.shows') as HTMLElement);
      expect(lastBoard().fen).toBe(SLOW_LOSS.move.explanation?.film?.steps.at(-1)?.fen);
    } finally {
      vi.unstubAllGlobals();
      vi.useRealTimers();
    }
  });
});

describe('a move without a card, and the move map (Step 10z)', () => {
  it('S10z-10: a move without a card (not analysed) falls back to the plain note', async () => {
    await openWith(null);
    expect(screen.getByLabelText('This move')).toHaveTextContent('1. e4');
  });

  it('S10z-11: the move-map hover adds the fact line when the backend has one', () => {
    const move = (fact: string | null): MapMoveView => ({
      uci: 'e4e5',
      san: 'Nxe5',
      grade: 'good',
      drop_points: 1,
      chance_before: 52,
      chance_after: 51,
      words: 'The best move keeps 52%, this one 51% (-1.0).',
      fact,
      said: [],
      why_not: null,
    });
    const text = hoverText({ square: 'e5', move: move("Nxe5 takes the knight on e5; White's best answer: Qxe5, taking the knight."), grade: 'good' });
    expect(text).toBe("Nxe5: Good. The best move keeps 52%, this one 51% (-1.0). Nxe5 takes the knight on e5; White's best answer: Qxe5, taking the knight.");
    expect(hoverText({ square: 'e5', move: move(null), grade: 'good' })).toBe('Nxe5: Good. The best move keeps 52%, this one 51% (-1.0).');
  });

  it('S10z-12: every move of the ten-grades game has a card in the fake client', async () => {
    const review = await new FakeClient({ settings: savedSettings(), games: sampleGames(12), analysed: true }).reviewGame(TEN_GRADES_GAME_ID);
    expect(review.moves.every((m) => m.explanation !== null)).toBe(true);
  });
});
