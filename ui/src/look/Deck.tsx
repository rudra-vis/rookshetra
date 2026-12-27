import type { CSSProperties, ReactNode } from 'react';
import { Icon, type IconName } from './icons';

/**
 * The one frame every board page shares (Play, Review, an opening, a puzzle): the board with the
 * two names above and below it on the left, and one panel on the right (`deck`: what the app says,
 * the moves, the help, the game's own buttons). The board takes all the height there is minus 96 px
 * for the names, and never more than the width leaves beside the panel.
 */
export function BoardFrame({ top, board, bottom, deck, bar = true, className }: { top?: ReactNode; board: ReactNode; bottom?: ReactNode; deck: ReactNode; bar?: boolean; className?: string }) {
  return (
    <div className={className === undefined ? 'bp' : `bp ${className}`}>
      <div className={bar ? 'gwrap' : 'gwrap nobar'}>
        <div className="gleft">
          {top}
          <div className="brow">{board}</div>
          {bottom}
        </div>
        {deck}
      </div>
    </div>
  );
}

/**
 * A player's line above or below the board: the piece colour, the name, a status, what else belongs
 * to it (the engine's pace button), and the clock. `thinking` turns the status and the clock rose.
 */
export function Who({ colour, name, status, clock, clockOn = false, low = false, thinking = false, extra, testId, clockId }: { colour: 'w' | 'b'; name: string; status?: string; clock?: string; clockOn?: boolean; low?: boolean; thinking?: boolean; extra?: ReactNode; testId?: string; clockId?: string }) {
  return (
    <div className="who" data-testid={testId}>
      <span className={`ava ${colour}`}>
        <svg viewBox="0 0 40 40" aria-hidden="true">
          <use href={`#pc-${colour}k`} />
        </svg>
      </span>
      <b>{name}</b>
      {status !== undefined && <span className={thinking ? 'st think' : 'st'}>{status}</span>}
      {extra}
      {clock !== undefined && (
        <span className={['clk', clockOn ? 'on' : '', low ? 'low' : '', thinking ? 'think' : ''].filter(Boolean).join(' ')} role="timer" aria-label={`${name}'s clock`} data-testid={clockId}>
          {clock}
        </span>
      )}
    </div>
  );
}

/** The panel on the right of a board page. `plain` gives the moves the room (no help buttons). */
export function Deck({ plain = false, label, children }: { plain?: boolean; label: string; children: ReactNode }) {
  return (
    <section className={plain ? 'deck plain' : 'deck'} aria-label={label}>
      {children}
    </section>
  );
}

/**
 * The card: what the app says now, in a soft colour. `level` is the assist level of a Play game
 * (full, coach, light, none): the less help, the darker the rose. `overlay` stands over the card
 * (the list of all moves). `label` names the card for a screen reader.
 */
export function Say({ level, style, overlay, label, stage, inClass, won = false, children }: { level?: string; style?: CSSProperties; overlay?: ReactNode; label?: string; stage?: string; inClass?: string; won?: boolean; children: ReactNode }) {
  return (
    <div className={stage === undefined ? 'stage' : `stage ${stage}`}>
      <div className={won ? 'say won' : 'say'} data-level={level} style={style} aria-live="polite" {...(label === undefined ? {} : { role: 'region', 'aria-label': label })}>
        <div className={inClass === undefined ? 'in' : `in ${inClass}`}>{children}</div>
      </div>
      {overlay}
    </div>
  );
}

/** One small mark in a coloured circle: a grade's mark on a card. */
export function Mark({ colour, children }: { colour: string; children: ReactNode }) {
  return (
    <span className="gm" style={{ '--g': colour } as CSSProperties}>
      {children}
    </span>
  );
}

/** A square icon button (the little arrows, the list button). */
export function IconButton({ icon, label, onClick, disabled = false, pressed, title }: { icon: IconName; label: string; onClick: () => void; disabled?: boolean; pressed?: boolean; title?: string }) {
  return (
    <button type="button" className="ic" aria-label={label} data-tip={title ?? label} disabled={disabled} aria-pressed={pressed} onClick={onClick}>
      <Icon name={icon} />
    </button>
  );
}

/** What a help button answered, on the card where you look. */
export function Tell({ icon, children, testId }: { icon: IconName; children: ReactNode; testId?: string }) {
  return (
    <div className="tell" role="status" data-testid={testId}>
      <Icon name={icon} />
      <p>{children}</p>
    </div>
  );
}

/** A row of help buttons: each a small icon with its name; one that is on is filled. */
export function Tools({ items }: { items: { id: string; name: string; icon: IconName; on?: boolean; pressable?: boolean; disabled?: boolean; onPress: () => void; title?: string }[] }) {
  return (
    <div className="tset" role="group" aria-label="Help" style={{ gridTemplateColumns: `repeat(${String(items.length)}, 1fr)` }}>
      {items.map((t) => (
        <button key={t.id} type="button" className="tool" aria-pressed={t.pressable === false ? undefined : (t.on ?? false)} disabled={t.disabled} data-tip={t.title} onClick={t.onPress}>
          <Icon name={t.icon} />
          {t.name}
        </button>
      ))}
    </div>
  );
}

/** The buttons of the game itself (Undo, Pause, Resign): one row that never moves. */
export function Acts({ label, extra, children }: { label: string; extra?: string; children: ReactNode }) {
  return (
    <div className={extra === undefined ? 'acts' : `acts ${extra}`} role="group" aria-label={label}>
      {children}
    </div>
  );
}

export function Act({ icon, name, onClick, disabled = false, title }: { icon: IconName; name: string; onClick: () => void; disabled?: boolean; title?: string }) {
  return (
    <button type="button" className="act" disabled={disabled} data-tip={title} onClick={onClick}>
      <Icon name={icon} />
      {name}
    </button>
  );
}
