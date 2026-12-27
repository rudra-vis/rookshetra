import { useEffect, useRef, useState } from 'react';
import { Link } from 'react-router';
import { type ApiError, type MomentFacets, type MomentList, type MomentView, type ReviewGrade, toFailure } from '../api/client';
import { useApi } from '../api/context';
import { MiniBoard } from '../board/miniBoard';
import { GradeMark } from './GradeMark';
import { Icon } from '../look/icons';
import { Loading, Problem } from './Feedback';
import { Columns, FacetCheck, FilterWindow } from './FilterPanel';
import { More, PageSize } from './Paging';
import { rememberRows, rowsOf, usePageSize } from './pageSize';
import { setSearchText } from './searchStore';
import { datedLine } from './words';

/**
 * Moment search (Step 10ar): the same search bar, but the answer is his moves, not his games. A
 * sentence such as "where I lost huge due to wrong castle" reads as chips (lost, huge, castle) with
 * a quiet "skipped" note for the words that mean nothing; a word no rule knows is shown back.
 */

/** The words of a search after one chip was taken off: the words still read, then the unknown ones. */
export function textWithout(list: Pick<MomentList, 'read' | 'unknown'>, word: string): string {
  return [...list.read.filter((w) => w !== word), ...list.unknown].join(' ');
}

/** The words after one value of the panel was ticked or unticked: the other words stay. */
export function toggleMomentWord(facets: MomentFacets, text: string, word: string, selected: boolean): string {
  const words = facets.groups.flatMap((g) => g.values.filter((v) => v.selected).map((v) => v.word));
  const rest = text
    .split(/\s+/)
    .filter((w) => w !== '' && !words.some((s) => s.split(' ').includes(w)) && !/^(where|i|my|me|due|to|wrong|the|a|an|in|with|when)$/i.test(w));
  const next = selected ? words.filter((w) => w !== word) : [...words, word];
  return [...next, ...rest].join(' ');
}

const GRADE_NAME: Record<string, string> = {
  blunder: 'Blunder',
  mistake: 'Mistake',
  miss: 'Miss',
  inaccuracy: 'Inaccuracy',
};

export function MomentCard({ m, from }: { m: MomentView; from: string }) {
  const grade = m.grade === null ? null : (GRADE_NAME[m.grade] ?? m.grade);
  return (
    <li className="gc mo" data-grade={m.grade ?? 'none'}>
      <div className="gpic">
        <MiniBoard fen={m.fen_before} side={m.color === 'black' ? 'black' : 'white'} label={`Position before ${m.number}, seen from your side`} />
      </div>
      <div className="ginf">
        <div className="ghd">
          {grade !== null && m.grade !== null && (
            <span className="gres" data-grade={m.grade}>
              <GradeMark grade={m.grade as ReviewGrade} />
              {grade}
            </span>
          )}
          {m.turning_point && <span className="tp">Turning point</span>}
        </div>
        <h3>
          <Link className="gopen" to={`/games/${String(m.game_id)}?move=${String(m.ply + 1)}${from}`}>
            {m.number}
          </Link>
        </h3>
        {m.sentence !== '' && <p className="msay">{m.sentence}</p>}
        {m.swing >= 0.05 && <p className="gmeta">Gave up {m.swing.toFixed(1)} points of win chance.</p>}
        <p className="gmeta">
          {datedLine(m.game_line).split(' \u00b7 ').map((part, i) => (
            <span key={part}>
              {i > 0 && ' \u00b7 '}
              <span className="nowrap">{part}</span>
            </span>
          ))}
        </p>
      </div>
    </li>
  );
}

/** The moves a typed sentence finds, with the words it read, skipped and did not know. */
export function MomentsView({ text }: { text: string }) {
  const api = useApi();
  const size = usePageSize();
  const [list, setList] = useState<MomentList | null>(null);
  const [more, setMore] = useState<MomentView[]>([]);
  // where the next page starts, as the server says (a move it could not draw still counts)
  const [cursor, setCursor] = useState<number | null>(null);
  const [error, setError] = useState<ApiError | null>(null);
  const [attempt, setAttempt] = useState(0);
  const [loadingMore, setLoadingMore] = useState(false);
  const latest = useRef(0);
  useEffect(() => {
    const mine = (latest.current += 1);
    api.searchMoments(text, { offset: 0, limit: rowsOf(`moments:${text}`) }).then(
      (result) => {
        if (mine === latest.current) {
          setError(null);
          setList(result);
          setMore([]);
          setCursor(null);
        }
      },
      (thrown: unknown) => {
        if (mine === latest.current) {
          setError(toFailure(thrown).error);
        }
      },
    );
  }, [api, text, attempt, size]);

  if (error !== null) {
    return <Problem error={error} onRetry={() => setAttempt((n) => n + 1)} />;
  }
  if (list === null) {
    return <Loading what="your moves" />;
  }
  const shown = [...list.moments, ...more];
  const firstNext = list.next;
  const left = list.total - (cursor ?? firstNext);
  const from = `&view=moments&q=${encodeURIComponent(text)}`;
  async function loadMore() {
    if (loadingMore) {
      return;
    }
    setLoadingMore(true);
    const mine = latest.current;
    try {
      const next = await api.searchMoments(text, { offset: cursor ?? firstNext, limit: size });
      if (mine === latest.current) {
        setMore((current) => [...current, ...next.moments]);
        setCursor(next.next);
        rememberRows(`moments:${text}`, next.next);
      }
    } catch (thrown) {
      if (mine === latest.current) {
        setError(toFailure(thrown).error);
      }
    } finally {
      setLoadingMore(false);
    }
  }
  const hasChips = list.read.length > 0 || list.unknown.length > 0 || list.skipped.length > 0;
  return (
    <>
      <div className="ginfo">
        {hasChips ? (
          <ul className="chips1" aria-label="What the search understood">
            {list.read.map((word) => (
              <li key={`r:${word}`}>
                {word}
                <button type="button" aria-label={`Remove ${word}`} onClick={() => setSearchText(textWithout(list, word))}>
                  <Icon name="close" />
                </button>
              </li>
            ))}
            {list.unknown.map((word, i) => (
              <li key={`u:${word}:${String(i)}`} className="no1">
                not understood: {word}
                <button
                  type="button"
                  aria-label={`Remove ${word}`}
                  onClick={() => setSearchText([...list.read, ...list.unknown.filter((_, k) => k !== i)].join(' '))}
                >
                  <Icon name="close" />
                </button>
              </li>
            ))}
            {list.skipped.length > 0 && <li className="no1 sk1">skipped: {list.skipped.join(', ')}</li>}
          </ul>
        ) : (
          list.total > 0 && <p id="moments-help">All your analysed moves. Type how you remember one, or pick words in Filters.</p>
        )}
        {list.total > 0 && (
          <>
            <p className="gcount" role="status">
              {list.total === 1 ? '1 move' : `${String(list.total)} moves`} in {list.games === 1 ? '1 game' : `${String(list.games)} games`}
            </p>
            <PageSize />
          </>
        )}
      </div>
      {list.total === 0 && list.read.length === 0 ? (
        // no word that was understood narrows the list, so there are no moves at all
        <section className="block gnone" aria-labelledby="empty-title">
          <h2 id="empty-title">No analysed moves yet</h2>
          <p>When a game is analysed, its moves show up here.</p>
        </section>
      ) : list.total === 0 ? (
        <section className="block gnone" aria-labelledby="empty-title">
          <h2 id="empty-title">No moves match</h2>
          <p>
            None of your analysed moves is <b>{list.read.join(' + ')}</b>.
          </p>
          <button type="button" className="btn quiet" onClick={() => setSearchText('')}>
            Clear search
          </button>
        </section>
      ) : (
        <>
          <ul className="block gl" aria-label="Matching moves">
            {shown.map((m) => (
              <MomentCard key={`${String(m.game_id)}:${String(m.ply)}`} m={m} from={from} />
            ))}
          </ul>
          <More left={left} busy={loadingMore} onMore={() => void loadMore()} />
        </>
      )}
    </>
  );
}

/** The column each group stands in, so the three are about as long, and the groups that start open. */
const COLUMN: Record<string, number> = { reason: 0, theme: 0, size: 0, grade: 1, stood: 1, phase: 2, clock: 2, piece: 2, move: 2, story: 2, result: 2, speed: 2 };
const OPEN = ['reason', 'size', 'grade', 'stood', 'phase', 'move'];

/** The window for the Moments view: the words by group, each with how many moves a click would find. */
export function MomentFilters({
  facets,
  text,
  onText,
  onClear,
  onClose,
}: {
  facets: MomentFacets | null;
  text: string;
  onText: (text: string) => void;
  onClear: () => void;
  onClose: () => void;
}) {
  return (
    <FilterWindow title="Moments" onClear={onClear} onClose={onClose}>
      {facets === null ? (
        <p className="help fwait">Counting your moves…</p>
      ) : (
        <Columns groups={facets.groups} column={(g, i) => COLUMN[g.key] ?? i % 3}>
          {(group) => (
            <details key={group.key} className="fg" open={OPEN.includes(group.key) ? true : undefined}>
              <summary>{group.title}</summary>
              {group.values.map((v) => (
                <FacetCheck key={v.word} label={v.word} note={v.note} count={v.count} checked={v.selected} onChange={() => onText(toggleMomentWord(facets, text, v.word, v.selected))} />
              ))}
            </details>
          )}
        </Columns>
      )}
    </FilterWindow>
  );
}
