import { Fragment, type ReactNode, useEffect, useRef, useState } from 'react';
import { Icon } from './icons';

/** One move of the line: its text and how to say it for a screen reader ("3. Bb5, Mistake"). */
export interface LineMove {
  san: string;
  /** What a screen reader says for the button; the text of the move when absent. */
  label?: string;
  /** The hover text of the move's button. */
  title?: string | undefined;
  /** A reply that came while he looked back: a small honey dot after it. */
  fresh?: boolean;
  /** A small mark shown after the move in the list of all moves (a grade, a game played from here). */
  mark?: ReactNode;
}

/**
 * The moves on one line that never grows (52 px), with an arrow at each end and a list button that
 * opens all the moves over the card (docs/design/step-10ax: "the moves line"). `at` is the number of
 * half-moves shown (0 is the start); `onAt` is called with a new one. `locked` (assist None) makes
 * the moves plain text that cannot be pressed. `list` false leaves out the list button (Explore); `from` says
 * the number of the first move and whether Black plays it, for a line that starts in the middle of a game.
 * `ask` ends the line with a question mark: the next move is the user's to find (Step 10br).
 */
export function MovesLine({ moves, at, onAt, locked = false, empty = 'The moves appear here.', open: controlled, onOpen, list = true, from, ask = false }: { moves: LineMove[]; at: number; onAt: (n: number) => void; locked?: boolean; empty?: string; open?: boolean; onOpen?: (open: boolean) => void; list?: boolean; from?: { number: number; black: boolean }; ask?: boolean }) {
  const [own, setOwn] = useState(false);
  // with `onOpen` the page keeps the list itself and draws it over its card (`AllMoves`)
  const open = controlled ?? own;
  const setOpen = onOpen ?? setOwn;
  const run = useRef<HTMLDivElement>(null);

  // keep the move shown in view: only the line's own scroll changes, never the page's
  useEffect(() => {
    const line = run.current;
    const now = line?.querySelector<HTMLElement>('[aria-current]');
    if (line && now) {
      line.scrollLeft = now.offsetLeft - line.offsetLeft - line.clientWidth + now.offsetWidth + 24;
    } else if (line) {
      line.scrollLeft = 0;
    }
  }, [at, moves.length]);

  const press = (n: number) => {
    if (!locked) {
      onAt(n);
    }
  };
  return (
    <>
      <div className="hist">
        {!locked && (
          <button type="button" className="ic" aria-label="One move back" disabled={at < 1} onClick={() => press(at - 1)}>
            <Icon name="left" />
          </button>
        )}
        <div className="run" role="group" aria-label="Moves" ref={run}>
          {moves.length === 0 && <em>{empty}</em>}
          {moves.map((m, i) => (
            <Fragment key={`${String(i)}-${m.san}`}>
              {numberAt(i, from) !== null && <span>{numberAt(i, from)}</span>}
              <button type="button" className="mv" aria-current={at === i + 1 ? 'step' : undefined} aria-label={m.label ?? m.san} data-tip={m.title} data-new={m.fresh ? 'true' : undefined} disabled={locked} onClick={() => press(i + 1)}>
                {m.san}
              </button>
            </Fragment>
          ))}
          {ask && (
            <>
              {numberAt(moves.length, from) !== null && <span>{numberAt(moves.length, from)}</span>}
              <span className="q1" aria-label="your move">
                ?
              </span>
            </>
          )}
        </div>
        {!locked && (
          <button type="button" className="ic" aria-label="One move on" disabled={at >= moves.length} onClick={() => press(at + 1)}>
            <Icon name="right" />
          </button>
        )}
        {!locked && list && (
          <button type="button" className="ic" aria-label="All moves" data-tip="All moves" aria-expanded={open} disabled={moves.length === 0} onClick={() => setOpen(!open)}>
            <Icon name="list" />
          </button>
        )}
      </div>
      {open && !locked && onOpen === undefined && <AllMoves moves={moves} at={at} onAt={onAt} onClose={() => setOpen(false)} />}
    </>
  );
}

/** All the moves in rows over the card, with a way to close the list. */
export function AllMoves({ moves, at, onAt, onClose, from }: { moves: LineMove[]; at: number; onAt: (n: number) => void; onClose: () => void; from?: { number: number; black: boolean } }) {
  return (
    <div className="all" role="region" aria-label="All moves">
      <header>
        <span>All moves</span>
        <button type="button" className="ic" aria-label="Close the list" onClick={onClose}>
          <Icon name="close" />
        </button>
      </header>
      <ol>
        {rows(moves, from).map(([number, row]) => (
          <li key={number}>
            <span>{number}</span>
            {row.map(([at1, m]) => (
              <button key={at1} type="button" className="mv" aria-current={at === at1 ? 'step' : undefined} aria-label={m.label ?? m.san} data-tip={m.title} onClick={() => onAt(at1)}>
                {m.san}
                {m.mark}
              </button>
            ))}
          </li>
        ))}
      </ol>
    </div>
  );
}

/** The number in front of the move at index `i` ("9." or "9..." for a first move by Black), or `null` between a pair. */
function numberAt(i: number, from: { number: number; black: boolean } | undefined): string | null {
  const black = from?.black ?? false;
  const half = i + (black ? 1 : 0);
  if (i === 0 && black) {
    return `${String(from?.number ?? 1)}...`;
  }
  return half % 2 === 0 ? `${String((from?.number ?? 1) + half / 2)}.` : null;
}

/** The moves in rows of a pair, each with how many are played after it; a first move by Black has a row of its own. */
function rows(moves: LineMove[], from: { number: number; black: boolean } | undefined): [string, [number, LineMove][]][] {
  const out: [string, [number, LineMove][]][] = [];
  moves.forEach((m, i) => {
    const number = numberAt(i, from);
    if (number !== null) {
      out.push([number, [[i + 1, m]]]);
    } else {
      out.at(-1)?.[1].push([i + 1, m]);
    }
  });
  return out;
}
