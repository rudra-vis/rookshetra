import type { ReactNode } from 'react';
import type { ApiError } from '../api/client';

/** "Loading ..." in a live region, so a screen reader hears it too. */
export function Loading({ what }: { what: string }) {
  return (
    <p role="status" className="note">
      Loading {what}…
    </p>
  );
}

/** What went wrong, in the person's words, with a way to try again. */
export function Problem({ error, onRetry }: { error: ApiError; onRetry?: () => void }) {
  return (
    <div role="alert" className="problem">
      <p>
        <strong>Something went wrong.</strong> {error.message}
      </p>
      {onRetry && (
        <button type="button" className="button secondary" onClick={onRetry}>
          Try again
        </button>
      )}
    </div>
  );
}

/** A friendly "nothing here yet" with what to do next. */
export function Empty({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="empty" aria-labelledby="empty-title">
      <h2 id="empty-title">{title}</h2>
      {children}
    </section>
  );
}
