// The endgame drills of the pretend client (Step 10bs): what the app really says in three made-up
// endgames, played by its own code and Stockfish and written to `samples/drills.json`, so a test
// never looks at made-up advice. Keyed by game, then by the moves played.
import type { DrillState, PlayState } from './types.gen';
import data from './samples/drills.json';

const DRILLS = data as unknown as Record<string, Record<string, PlayState>>;

const key = (moves: { uci: string }[]) => moves.map((m) => m.uci).join(' ');

/** The state after these moves, or `null` when nobody played them. */
export function drillSample(game: number, moves: { uci: string }[]): PlayState | null {
  return DRILLS[String(game)]?.[key(moves)] ?? null;
}

/** The state after his move and the reply to it. */
export function drillReply(game: number, moves: { uci: string }[], uci: string): PlayState | null {
  const begin = key([...moves, { uci }]);
  const found = Object.entries(DRILLS[String(game)] ?? {}).find(([k, s]) => (k === begin || k.startsWith(`${begin} `)) && !k.endsWith(' resign') && s.moves.length <= moves.length + 2);
  return found?.[1] ?? null;
}

/** The drill as it is said once he resigned after these moves. */
export function drillGivenUp(game: number, moves: { uci: string }[], now: DrillState): Pick<DrillState, 'slip' | 'wrong'> {
  const told = DRILLS[String(game)]?.[`${key(moves)} resign`]?.drill;
  if (told) {
    return { slip: told.slip, wrong: told.wrong };
  }
  const level = now.headline.startsWith('It is level');
  return { wrong: now.wrong, slip: { said: { text: `You gave up while it was still ${level ? 'level' : 'winning'}.`, show: null, better: false }, again: false } };
}
