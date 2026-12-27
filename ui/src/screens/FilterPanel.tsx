import { type ReactNode, useEffect, useRef, useState } from 'react';
import { Icon } from '../look/icons';
import type { AppliedFilter, FacetGroupView, FacetValueView, SearchFacets } from '../api/client';

/**
 * The filter panel on Games (Step 10ab). It is a second way into the same search words: ticking a
 * box changes the text of the search bar, and typing changes the ticks. One model: the panel
 * never filters by itself. The text is rebuilt from the filters the search has (each with its
 * canonical words, from the backend) plus the words the search did not understand.
 */

/** The words of a search from its filters and the words that were not understood. */
export function buildText(applied: AppliedFilter[], notUnderstood: string[]): string {
  return [...applied.map((a) => a.word), ...notUnderstood].join(' ');
}

/** The search text after ticking or unticking one value of a group. */
export function toggleValue(facets: SearchFacets, kind: string, value: FacetValueView): string {
  const applied = value.selected ? facets.applied.filter((a) => a.word !== value.word) : [...facets.applied, { kind, word: value.word }];
  return buildText(applied, facets.not_understood);
}

/** The words for a range group (accuracy, ratings, moves): `null` when the range is not cut. */
export function rangeWord(kind: string, from: number, to: number): string {
  switch (kind) {
    case 'moves':
      return `between ${String(from)} and ${String(to)} moves`;
    case 'rating':
      return `rating between ${String(from)} and ${String(to)}`;
    case 'rival':
      return `rival between ${String(from)} and ${String(to)}`;
    default:
      return `accuracy between ${String(from)} and ${String(to)}`;
  }
}

/** The search text after a slider of `kind` was moved: the old words of that kind go, a cut adds one. */
export function setRange(facets: SearchFacets, kind: string, from: number, to: number, lo: number, hi: number): string {
  const rest = facets.applied.filter((a) => a.kind !== kind);
  const cut = from > lo || to < hi;
  return buildText(cut ? [...rest, { kind, word: rangeWord(kind, from, to) }] : rest, facets.not_understood);
}

/** The search text after the date boxes changed: "since A", "between A and B", or no date words from the boxes. */
export function setDates(facets: SearchFacets, from: string, to: string): string {
  const isDate = (v: string) => /^\d{4}-\d{2}-\d{2}$/.test(v);
  const rest = facets.applied.filter((a) => a.kind !== 'date' || /^last |^this /.test(a.word));
  const word = isDate(from) && isDate(to) ? `between ${from} and ${to}` : isDate(from) ? `since ${from}` : null;
  return buildText(word === null ? rest : [...rest, { kind: 'date', word }], facets.not_understood);
}

/** How many opening families are listed before "More". */
export const OPENINGS_SHOWN = 10;

/** One box with its name and how many games a tick would find (zero is grey, never hidden). */
export function FacetCheck({ label, note = null, count, checked, onChange }: { label: string; note?: string | null; count: number; checked: boolean; onChange: () => void }) {
  return (
    <label className="fv" {...(count === 0 ? { 'data-zero': '' } : {})}>
      <input type="checkbox" checked={checked} onChange={onChange} />
      <i>
        <Icon name="ok" />
      </i>
      <span>
        {label}
        {note !== null && <> <small>{note}</small></>}
      </span>{' '}
      <b>{count}</b>
    </label>
  );
}

function Values({ group, facets, onText }: { group: FacetGroupView; facets: SearchFacets; onText: (text: string) => void }) {
  const [all, setAll] = useState(false);
  const shown = group.kind === 'opening' && !all ? group.values.filter((v, i) => i < OPENINGS_SHOWN || v.selected) : group.values;
  return (
    <>
      {shown.map((v) => (
        <FacetCheck key={v.word} label={v.label} count={v.count} checked={v.selected} onChange={() => onText(toggleValue(facets, group.kind, v))} />
      ))}
      {group.kind === 'opening' && group.values.length > OPENINGS_SHOWN && (
        <button type="button" className="link1 fmore" onClick={() => setAll(!all)}>
          {all ? 'Fewer' : `More (${String(group.values.length - OPENINGS_SHOWN)})`}
        </button>
      )}
    </>
  );
}

/** Two sliders for the ends of a range; a change is sent after a short pause, so a drag is one search. */
function Range({ group, facets, onText }: { group: FacetGroupView; facets: SearchFacets; onText: (text: string) => void }) {
  const r = group.range;
  const step = group.kind === 'rating' || group.kind === 'rival' ? 10 : 1;
  const lo = r === null ? 0 : Math.floor(r.min / step) * step;
  const hi = r === null ? 0 : Math.ceil(r.max / step) * step;
  const [from, setFrom] = useState(r?.from === null || r?.from === undefined ? lo : Math.max(lo, r.from));
  const [to, setTo] = useState(r?.to === null || r?.to === undefined ? hi : Math.min(hi, r.to));
  const timer = useRef<number | undefined>(undefined);
  useEffect(() => () => window.clearTimeout(timer.current), []);
  if (r === null) {
    return null;
  }
  const send = (a: number, b: number) => {
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => onText(setRange(facets, group.kind, a, b, lo, hi)), 300);
  };
  const name = group.title.toLowerCase();
  return (
    <div className="fr">
      <label>
        <span>From {String(from)}</span>
        <input
          type="range"
          aria-label={`${group.title}, from`}
          min={lo}
          max={hi}
          step={step}
          value={from}
          onChange={(e) => {
            const v = Math.min(Number(e.target.value), to);
            setFrom(v);
            send(v, to);
          }}
        />
      </label>
      <label>
        <span>To {String(to)}</span>
        <input
          type="range"
          aria-label={`${group.title}, to`}
          min={lo}
          max={hi}
          step={step}
          value={to}
          onChange={(e) => {
            const v = Math.max(Number(e.target.value), from);
            setTo(v);
            send(from, v);
          }}
        />
      </label>
      <small>
        {name}: {String(lo)} to {String(hi)} in these games
      </small>
    </div>
  );
}

/** One date box. Left empty it says "any day" (games.css), and the box's own parts come back while it is typed in. */
function DayBox({ name, day, onDay }: { name: string; day: string; onDay: (day: string) => void }) {
  return (
    <label>
      <span>{name}</span>
      <span className={day === '' ? 'dbox blank' : 'dbox'}>
        <input type="date" value={day} onChange={(e) => onDay(e.target.value)} />
      </span>
    </label>
  );
}

/** The two date boxes next to the presets (Last 7 days, Last 30 days, This year). */
function Dates({ facets, onText }: { facets: SearchFacets; onText: (text: string) => void }) {
  const typed = facets.applied.find((a) => a.kind === 'date' && !/^last |^this /.test(a.word))?.word ?? '';
  const [from, setFrom] = useState(/\d{4}-\d{2}-\d{2}/.exec(typed)?.[0] ?? '');
  const [to, setTo] = useState(/and (\d{4}-\d{2}-\d{2})/.exec(typed)?.[1] ?? '');
  return (
    <div className="fd">
      <DayBox
        name="From"
        day={from}
        onDay={(day) => {
          setFrom(day);
          onText(setDates(facets, day, to));
        }}
      />
      <DayBox
        name="To"
        day={to}
        onDay={(day) => {
          setTo(day);
          onText(setDates(facets, from, day));
        }}
      />
    </div>
  );
}

/** The window of the filters: a title, Clear all and Done on a line that stays, the groups in three columns. */
export function FilterWindow({ title, onClear, onClose, children }: { title: string; onClear: () => void; onClose: () => void; children: ReactNode }) {
  return (
    <div id="filter-panel">
      <header className="fhead">
        <h2>{title}</h2>
        <span className="gap" />
        <button type="button" className="link1" onClick={onClear}>
          Clear all
        </button>
        <button type="button" className="btn quiet" onClick={onClose}>
          Done
        </button>
      </header>
      {children}
    </div>
  );
}

/** The column each group stands in; a group this list does not know goes by its place in the list. */
const COLUMN: Record<string, number> = { result: 0, colour: 0, speed: 0, analysed: 0, starred: 0, opening: 1, ending: 1, date: 2, accuracy: 2, rating: 2, rival: 2, moves: 2, has: 2 };

/** Puts `groups` into three columns. */
export function Columns<T extends { key: string }>({ groups, column, children }: { groups: T[]; column: (g: T, i: number) => number; children: (g: T) => ReactNode }) {
  return (
    <div className="fcols">
      {[0, 1, 2].map((col) => (
        <div key={col}>{groups.filter((g, i) => column(g, i) === col).map(children)}</div>
      ))}
    </div>
  );
}

/**
 * The window itself (a small window opened by the Filters button). `facets` is `null` until the
 * first counts arrive.
 */
export function FilterPanel({
  facets,
  onText,
  onClear,
  onClose,
}: {
  facets: SearchFacets | null;
  onText: (text: string) => void;
  onClear: () => void;
  onClose: () => void;
}) {
  return (
    <FilterWindow title="Filters" onClear={onClear} onClose={onClose}>
      {facets === null ? (
        <p className="help fwait">Counting your games…</p>
      ) : (
        <Columns groups={facets.groups.map((g) => ({ ...g, key: g.kind }))} column={(g, i) => COLUMN[g.kind] ?? i % 3}>
          {(group) => (
            <details key={group.kind} className="fg" open={group.kind !== 'rival' && group.kind !== 'has' ? true : undefined}>
              <summary>{group.title}</summary>
              {group.range !== null ? <Range key={`${group.kind}-${String(group.range.from)}-${String(group.range.to)}-${String(group.range.min)}-${String(group.range.max)}`} group={group} facets={facets} onText={onText} /> : <Values group={group} facets={facets} onText={onText} />}
              {group.kind === 'date' && <Dates key={facets.applied.map((a) => a.word).join('|')} facets={facets} onText={onText} />}
            </details>
          )}
        </Columns>
      )}
    </FilterWindow>
  );
}
