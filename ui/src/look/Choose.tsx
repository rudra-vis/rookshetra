import { type KeyboardEvent, useEffect, useId, useRef, useState } from 'react';
import { scrollWithin } from '../screens/scrollWithin';
import { Icon } from './icons';
import { Pop } from './Pop';

export interface Choice {
  value: string;
  name: string;
  /** How many it would find, small behind the name. */
  count?: number;
}

/**
 * The app's own drop-down (Step 10bj): a button that shows what is chosen, and the app's small
 * window with a row for each choice. While a system drop-down is open it takes every key, so the
 * keys for windows and screenshots do nothing. Here the focus stays on the button, and a key that
 * is not for the list is left alone.
 */
export function Choose({ label, value, choices, onChoose, id, set = false }: { label: string; value: string; choices: readonly Choice[]; onChoose: (value: string) => void; id?: string; set?: boolean }) {
  const list = useId();
  const button = useRef<HTMLButtonElement>(null);
  const rows = useRef<HTMLDivElement>(null);
  const [open, setOpen] = useState(false);
  const [at, setAt] = useState(0);
  // the letters typed so far, for "sic" to find Sicilian Defense
  const typed = useRef({ text: '', when: 0 });
  const chosen = Math.max(
    0,
    choices.findIndex((c) => c.value === value),
  );

  useEffect(() => {
    if (open) {
      scrollWithin(rows.current?.closest<HTMLElement>('.pop') ?? null, rows.current?.children[at] as HTMLElement | undefined);
    }
  }, [open, at]);

  function show() {
    setAt(chosen);
    setOpen(true);
  }

  function pick(i: number) {
    const choice = choices[i];
    setOpen(false);
    if (choice !== undefined && choice.value !== value) {
      onChoose(choice.value);
    }
  }

  function find(letter: string) {
    const now = Date.now();
    const text = (now - typed.current.when > 900 ? '' : typed.current.text) + letter.toLowerCase();
    typed.current = { text, when: now };
    // one letter again and again walks through the names that start with it
    const same = [...text].every((c) => c === text[0]);
    const start = same ? at + 1 : at;
    const wanted = same ? letter.toLowerCase() : text;
    const order = choices.map((_, i) => (start + i) % choices.length);
    const found = order.find((i) => choices[i]?.name.toLowerCase().startsWith(wanted));
    if (found !== undefined) {
      setAt(found);
    }
  }

  function onKey(e: KeyboardEvent) {
    if (e.ctrlKey || e.metaKey || e.altKey) {
      return;
    }
    const last = choices.length - 1;
    const step: Record<string, number> = { ArrowDown: Math.min(at + 1, last), ArrowUp: Math.max(at - 1, 0), Home: 0, End: last, PageDown: Math.min(at + 8, last), PageUp: Math.max(at - 8, 0) };
    const to = step[e.key];
    const press = e.key === 'Enter' || e.key === ' ';
    if (!open) {
      if (press || to !== undefined) {
        e.preventDefault();
        show();
      }
    } else if (to !== undefined) {
      e.preventDefault();
      setAt(to);
    } else if (press) {
      e.preventDefault();
      pick(at);
    } else if (e.key === 'Tab') {
      setOpen(false);
    } else if (e.key.length === 1) {
      e.preventDefault();
      find(e.key);
    }
  }

  return (
    <>
      <button
        ref={button}
        id={id}
        type="button"
        className={set ? 'choose on' : 'choose'}
        role="combobox"
        aria-label={label}
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-controls={list}
        aria-activedescendant={open ? `${list}-${String(at)}` : undefined}
        onClick={() => (open ? setOpen(false) : show())}
        onKeyDown={onKey}
      >
        <span>{choices[chosen]?.name}</span>
        <Icon name="down" />
      </button>
      <Pop open={open} anchor={button} onClose={() => setOpen(false)} label={label} extra="menu">
        <div ref={rows} id={list} role="listbox" aria-label={label}>
          {choices.map((c, i) => (
            // the button above has the focus and the keys; a row only takes the mouse
            <div key={c.value} id={`${list}-${String(i)}`} className="pick" role="option" aria-selected={i === chosen} data-at={i === at ? '' : undefined} onMouseMove={() => setAt(i)} onClick={() => pick(i)}>
              <b>
                {c.name}
                {c.count !== undefined && <> <small>{c.count}</small></>}
              </b>
              <Icon name="ok" />
            </div>
          ))}
        </div>
      </Pop>
    </>
  );
}
