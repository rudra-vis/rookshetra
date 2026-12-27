import { useEffect, useRef } from 'react';
import { Icon } from '../look/icons';
import { setSearchText, takeFocusRequest, useSearchState } from './searchStore';

/** True when a key press is for typing into something, so the `/` shortcut must leave it alone. */
function isTyping(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) {
    return false;
  }
  return target.isContentEditable || ['INPUT', 'TEXTAREA', 'SELECT'].includes(target.tagName);
}

/**
 * The search bar on top of Games (Step 10i). It only holds the words: the screen sends them to the
 * backend, which does all the parsing. `/` focuses it, Enter searches at once, Escape clears.
 */
export function SearchBar({ onSubmit, onClear, moments = false }: { onSubmit: () => void; onClear: () => void; moments?: boolean }) {
  const { text, focus } = useSearchState();
  const input = useRef<HTMLInputElement>(null);

  useEffect(() => {
    function onKey(event: KeyboardEvent) {
      if (event.key === '/' && !event.ctrlKey && !event.metaKey && !event.altKey && !isTyping(event.target)) {
        event.preventDefault();
        input.current?.focus();
      }
    }
    document.addEventListener('keydown', onKey);
    return () => document.removeEventListener('keydown', onKey);
  }, []);

  useEffect(() => {
    if (takeFocusRequest()) {
      input.current?.focus();
    }
  }, [focus]);

  const label = moments ? 'Say how you remember a move' : 'Search your games';
  const hint = moments ? 'for example: where I lost huge due to wrong castle' : 'try: lost black sicilian last month';
  return (
    <div className="find" role="search">
      <Icon name="find" className="i" />
      <label htmlFor="game-search" className="visually-hidden">
        {label}
      </label>
      <input
        id="game-search"
        ref={input}
        type="search"
        className="search-input"
        value={text}
        placeholder={label}
        autoComplete="off"
        spellCheck={false}
        aria-describedby={text.trim() === '' ? 'search-hint' : undefined}
        onChange={(e) => setSearchText(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === 'Enter') {
            e.preventDefault();
            onSubmit();
          } else if (e.key === 'Escape') {
            e.preventDefault();
            onClear();
          }
        }}
      />
      {text.trim() === '' && (
        <span id="search-hint" className="hint1">
          {hint}
        </span>
      )}
    </div>
  );
}
