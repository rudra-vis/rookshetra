import { PAGE_SIZES, choosePageSize, usePageSize } from './pageSize';

/** "20 50 100 at a time", beside the count of a list (Step 10bj). */
export function PageSize() {
  const size = usePageSize();
  return (
    <span className="psize" role="group" aria-label="How many at a time">
      {PAGE_SIZES.map((n) => (
        <button key={n} type="button" aria-pressed={n === size} onClick={() => choosePageSize(n)}>
          {n}
        </button>
      ))}
      <span>at a time</span>
    </span>
  );
}

/** The button under a list that has more: "Show 20 more (479 left)". */
export function More({ left, busy = false, onMore }: { left: number; busy?: boolean; onMore: () => void }) {
  const size = usePageSize();
  if (left <= 0) {
    return null;
  }
  return (
    <button type="button" className="btn quiet gmore" onClick={onMore} disabled={busy}>
      {left <= size ? `Show the last ${String(left)}` : `Show ${String(size)} more (${String(left)} left)`}
    </button>
  );
}
