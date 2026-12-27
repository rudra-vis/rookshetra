import { useEffect, useLayoutEffect, useRef, useState, type ReactNode, type RefObject } from 'react';

/**
 * A small window that opens beside the button that asked for it (docs/design/step-10ax: "the small
 * windows"). It opens above the button when there is more room there, closes on Esc, on a press
 * outside it, and gives the focus back to its button. On a narrow window it is a sheet at the bottom.
 */
export function Pop({
  open,
  anchor,
  onClose,
  label,
  wide = false,
  extra,
  beside = false,
  children,
}: {
  open: boolean;
  anchor: RefObject<HTMLElement | null>;
  onClose: () => void;
  label: string;
  wide?: boolean;
  /** One more class, for a window of its own size (the Games filters). */
  extra?: string;
  /** Stands to the left of the card its button is on, when there is room, so the card is seen (Step 10bg). */
  beside?: boolean;
  children: ReactNode;
}) {
  const box = useRef<HTMLDivElement>(null);
  const [place, setPlace] = useState<{ left: number; top?: number; bottom?: number; maxHeight: number } | null>(null);

  useLayoutEffect(() => {
    const a = anchor.current;
    if (!open || !a) {
      return;
    }
    const r = a.getBoundingClientRect();
    const w = box.current?.offsetWidth ?? 392;
    const card = beside ? a.closest('.say')?.getBoundingClientRect() : undefined;
    if (card && card.left >= w + 16) {
      const top = Math.max(8, Math.min(r.top - 8, window.innerHeight - (box.current?.offsetHeight ?? 0) - 8));
      setPlace({ left: card.left - w - 8, top, maxHeight: window.innerHeight - top - 8 });
      return;
    }
    const above = r.top;
    const below = window.innerHeight - r.bottom;
    const up = above > below;
    setPlace({
      left: Math.max(8, Math.min(r.left, window.innerWidth - w - 16)),
      ...(up ? { bottom: window.innerHeight - r.top + 10 } : { top: r.bottom + 8 }),
      maxHeight: (up ? above : below) - 24,
    });
  }, [open, anchor, beside]);

  useEffect(() => {
    if (!open) {
      return undefined;
    }
    const a = anchor.current;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.stopPropagation();
        onClose();
        a?.focus();
      }
    };
    const onDown = (e: MouseEvent) => {
      const t = e.target as Node;
      if (!box.current?.contains(t) && !a?.contains(t)) {
        onClose();
      }
    };
    document.addEventListener('keydown', onKey, true);
    document.addEventListener('mousedown', onDown);
    return () => {
      document.removeEventListener('keydown', onKey, true);
      document.removeEventListener('mousedown', onDown);
    };
  }, [open, anchor, onClose]);

  if (!open) {
    return null;
  }
  return (
    <div
      ref={box}
      className={[wide ? 'pop wide' : 'pop', extra].filter(Boolean).join(' ')}
      role="dialog"
      aria-label={label}
      style={{ position: 'fixed', left: place?.left, top: place?.top, bottom: place?.bottom, maxHeight: place?.maxHeight }}
    >
      {children}
    </div>
  );
}

/** One choice in a small window: a name, a line about it, and a tick when it is the one picked. */
export function Pick({ on, name, about, onPick, id }: { on: boolean; name: string; about?: string; onPick: () => void; id?: string }) {
  return (
    <button type="button" className="pick" role="radio" aria-checked={on} data-id={id} onClick={onPick}>
      <b>{name}</b> {about !== undefined && <span>{about}</span>}
      <svg className="i" viewBox="0 0 24 24" aria-hidden="true">
        <path d="M5 12.500l4.500 4.500L19 7.500" />
      </svg>
    </button>
  );
}

/** A switch with its name and what it does. */
export function Switch({ on, name, about, onToggle, disabled = false }: { on: boolean; name: string; about?: string; onToggle: () => void; disabled?: boolean }) {
  return (
    <button type="button" className="sw" role="switch" aria-checked={on} disabled={disabled} onClick={onToggle}>
      <b>{name}</b> {about !== undefined && <small>{about}</small>}
      <i />
    </button>
  );
}
