import type { CSSProperties } from 'react';
import { Icon, type IconName } from '../look/icons';

/** The assist levels and their helpers, as the Play screen names them (Step 10af). */
export const ASSIST_LEVELS = [
  { id: 'full', label: 'Full', about: 'Everything: the eval bar, your move’s card, threats, hints, the move map, Explore, Undo, Square control and Book help.' },
  { id: 'coach', label: 'Coach', about: 'Your move’s card, threats, Undo, Square control and Book help.' },
  { id: 'light', label: 'Light', about: 'The card for your move only.' },
  { id: 'none', label: 'None', about: 'No help and no looking back, like a real game.' },
  { id: 'custom', label: 'Custom', about: 'Only what you tick.' },
] as const;

export const HELPERS = [
  { id: 'eval_bar', label: 'Eval bar' },
  { id: 'card', label: 'Move card' },
  { id: 'threats', label: 'Show threats' },
  { id: 'hint', label: 'Hint' },
  { id: 'map', label: 'Move map and Explore' },
  { id: 'undo', label: 'Undo' },
  { id: 'control', label: 'Square control' },
  { id: 'book', label: 'Book help' },
] as const;

export function levelLabel(id: string): string {
  return ASSIST_LEVELS.find((a) => a.id === id)?.label ?? id;
}

/** The ticks of a Custom game, kept in the screen's order. */
export function AssistTicks({ ticked, onChange }: { ticked: string[]; onChange: (ticked: string[]) => void }) {
  return (
    <div className="assist-ticks">
      {HELPERS.map((h) => (
        <label key={h.id}>
          <input
            type="checkbox"
            checked={ticked.includes(h.id)}
            onChange={(e) => onChange(HELPERS.map((x) => x.id).filter((id) => (id === h.id ? e.target.checked : ticked.includes(id))))}
          />{' '}
          {h.label}
        </label>
      ))}
    </div>
  );
}

/** What each level switches on, in the order of the tiles (Step 10ax). Custom has no set of its own: it is what he ticked. */
export const LEVEL_SETS: Record<string, string[]> = {
  full: ['eval_bar', 'card', 'hint', 'threats', 'map', 'control', 'undo', 'book'],
  coach: ['card', 'threats', 'control', 'undo', 'book'],
  light: ['card'],
  none: [],
};

/** The eight tiles: the helper, its short name, its icon and what it does (said when you point at it). */
export const HELP_TILES: { id: string; name: string; icon: IconName; tip: string }[] = [
  { id: 'eval_bar', name: 'Eval bar', icon: 'bar', tip: 'A bar beside the board shows who is winning.' },
  { id: 'card', name: 'Move card', icon: 'card', tip: 'Every move you make gets a grade.' },
  { id: 'hint', name: 'Hint', icon: 'hint', tip: 'Shows the piece to move, then the square.' },
  { id: 'threats', name: 'Threats', icon: 'threats', tip: 'A red arrow shows what they would do next.' },
  { id: 'map', name: 'Move map', icon: 'map', tip: 'Press a piece: its squares show how good each move is. Also opens Explore.' },
  { id: 'control', name: 'Control', icon: 'control', tip: 'Green squares are more yours, red more theirs.' },
  { id: 'undo', name: 'Undo', icon: 'undo', tip: 'Takes back your last move.' },
  { id: 'book', name: 'Book help', icon: 'book', tip: 'When you practise an opening: its moves, and where you are.' },
];

/** The colour of each level on its button, as the card takes it in a game. */
const LEVEL_COLOUR: Record<string, [string, string?]> = {
  full: ['var(--rose)'],
  coach: ['#dcb0c1'],
  light: ['#cd9bae'],
  none: ['var(--quiet-btn)', 'var(--on-quiet)'],
  custom: ['#dcb0c1'],
};

/** What a set of ticks is called: the level that switches on exactly those, or Custom. */
export function levelOf(ticks: string[]): string {
  const key = [...ticks].sort().join();
  return Object.entries(LEVEL_SETS).find(([, set]) => [...set].sort().join() === key)?.[0] ?? 'custom';
}

/** The helpers a level switches on: its own set, or what he ticked for Custom. */
export function helpersOfLevel(level: string, custom: string[]): string[] {
  return level === 'custom' ? custom : (LEVEL_SETS[level] ?? []);
}

/**
 * Assist: the level as five buttons and the eight helpers as tiles, lit when on. A press on a
 * tile switches that one help, and the level becomes the one with exactly that set, or Custom.
 * The Play menu and the game's Assist window both use it. `book` is left out when there is nothing to practise.
 */
export function AssistRow({ level, on, onLevel, onTiles, book = true, disabled = false, tips = true, label = true }: {
  level: string;
  on: string[];
  onLevel: (level: string) => void;
  onTiles: (ticks: string[]) => void;
  book?: boolean;
  disabled?: boolean;
  /** Pointing at a tile says what it does: in the menu only, not in a game. */
  tips?: boolean;
  /** The small word "Assist" above the buttons. */
  label?: boolean;
}) {
  return (
    <>
      <div className="lv">
        {label && (
          <small data-tip="The level is fixed at your first move.">
            Assist<span className="visually-hidden"> The level is fixed at your first move.</span>
          </small>
        )}
        <div className="pair" role="group" aria-label="Assist">
          {ASSIST_LEVELS.map((a) => {
            const [c, ct] = LEVEL_COLOUR[a.id] ?? ['var(--rose)'];
            return (
              <button key={a.id} type="button" disabled={disabled} aria-pressed={level === a.id} style={{ '--c': c, ...(ct ? { '--ct': ct } : {}) } as CSSProperties} onClick={() => onLevel(a.id)}>
                {a.label}
              </button>
            );
          })}
        </div>
      </div>
      <div className="helps" role="group" aria-label="What is on">
        {HELP_TILES.filter((t) => book || t.id !== 'book').map((t) => {
          const lit = on.includes(t.id);
          return (
            <button key={t.id} type="button" className="help1" disabled={disabled} aria-pressed={lit} onClick={() => onTiles(HELP_TILES.map((x) => x.id).filter((id) => (id === t.id ? !lit : on.includes(id))))}>
              <Icon name={t.icon} />
              {t.name}
              {tips && (
                <span className="bub" role="tooltip">
                  {t.tip}
                </span>
              )}
            </button>
          );
        })}
      </div>
    </>
  );
}
