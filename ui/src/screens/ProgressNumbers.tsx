import { useState } from 'react';
import { Link } from 'react-router';
import type { ProgressArrow, ProgressBar, ProgressPage } from '../api/client';
import { useApi } from '../api/context';
import { Icon } from '../look/icons';
import { showMeLink } from './Progress';
import { lostText } from './words';

/** The numbers view of Progress (Step 10ba): the mockup's small groups, each row one plain number. */

const nf = new Intl.NumberFormat('en-US');
const cap = (text: string) => text.charAt(0).toUpperCase() + text.slice(1);

/** The colour of an arrow says better or worse; grey says the change could be luck (Step 10bk). */
const ARROW: Record<string, [string, string]> = { better: ['arw-better', 'better'], worse: ['arw-worse', 'worse'], same: ['arw-luck', 'could be luck'] };

/** The arrow follows the number: up when it went up. The words are there for a screen reader. */
function Arrow({ arrow }: { arrow: ProgressArrow | undefined }) {
  const [cls, words] = ARROW[arrow?.trend ?? ''] ?? [];
  if (arrow === undefined || cls === undefined) {
    return null;
  }
  return (
    <i className={`arw ${cls}`}>
      <span aria-hidden="true">{arrow.up ? '↑' : '↓'}</span>
      <span className="visually-hidden">{`${arrow.up ? 'up' : 'down'}, ${words ?? ''}`}</span>
    </i>
  );
}

/** One row: a name, a number and a small note; a link to the moments when there are words for it. */
function Row({ name, value, note, words, arrow }: { name: string; value: string; note?: string; words?: string; arrow?: ProgressArrow | undefined }) {
  const cls = 'nr';
  const inside = (
    <>
      <span>{name}</span>
      <b>
        <Arrow arrow={arrow} />
        {value}
        {/* a full row drops the note under its number instead of pushing past the card (B-293) */}
        {note !== undefined && note !== '' && (
          <>
            <wbr />
            <small>{note}</small>
          </>
        )}
      </b>
    </>
  );
  if (words !== undefined && words !== '') {
    return (
      <Link className={cls} to={showMeLink(words)} title="Show me these">
        {inside}
        <Icon name="right" />
      </Link>
    );
  }
  return <div className={cls}>{inside}</div>;
}

function Group({ title, text, head, children }: { title: string; text?: string; head?: React.ReactNode; children: React.ReactNode }) {
  return (
    <section>
      {head === undefined ? <h2>{title}</h2> : <div className="nhead"><h2>{title}</h2>{head}</div>}
      {text !== undefined && text !== '' && <p>{text}</p>}
      {children}
    </section>
  );
}

const whole = (rate: number | null) => (rate === null ? '–' : String(Math.round(rate)));
/** One decimal, as the mockup shows the last 20 games and the accuracy. */
const tenths = (rate: number | null) => (rate === null ? '–' : rate.toFixed(1));

/** The clock rows by their words, as the mockup names them. */
const CLOCK: Record<string, string> = {
  'clock:0-3': 'Under 3 percent left',
  'clock:3-10': '3 to 10 percent left',
  'clock:10-25': 'Less than a quarter left',
  'clock:25-50': 'Half to a quarter left',
  'clock:50-100': 'More than half left',
};

/** What lost your games: "A hung piece" reads "Hung piece", "Another mistake" reads "Other mistake". */
function lostName(label: string): string {
  return label === 'Another mistake' ? 'Other mistake' : label === 'A move that was not weak' ? 'No single mistake' : cap(label.replace(/^An? /, ''));
}

/** The pile sizes of the page (Step 10bb); a choice needs twice as many analysed games as it names. */
export const PILES = [10, 25, 50, 100, 200];

/** The arrow of a row of the last N games: none when the two rates are the same or one is missing. */
function rowArrow(b: ProgressBar): ProgressArrow | undefined {
  return b.recent_rate === null || b.before_rate === null || b.recent_rate === b.before_rate ? undefined : { key: b.key, up: b.recent_rate > b.before_rate, trend: b.trend };
}

/** Rows that moved first, then a few of the rest; "Show all" opens every row. The switch picks how many games make a pile. */
function LastN({ page, onPile }: { page: ProgressPage; onPile: (n: number) => void }) {
  const api = useApi();
  const [every, setEvery] = useState(false);
  const [more, setMore] = useState<'idle' | 'busy' | 'done'>('idle');
  const { bars, bars_note: note, pile, analysed_rows: have } = page;
  const moved = bars.filter((b) => b.trend === 'better' || b.trend === 'worse');
  const rest = bars.filter((b) => b.trend !== 'better' && b.trend !== 'worse');
  const list = every ? bars : [...moved, ...rest.slice(0, moved.length > 0 ? 3 : 6)];
  const lacks = (n: number) => 2 * n > have;
  const reason = (n: number) => `${String(n)} needs ${String(2 * n)} analysed games, you have ${String(have)}`;
  const next = PILES.find((n) => n > pile && lacks(n));
  const analyseMore = () => {
    setMore('busy');
    api.analyseMore().then(
      () => setMore('done'),
      () => setMore('idle'),
    );
  };
  const switcher = (
    <div className="pair pr-wsw" role="group" aria-label="Games in each pile">
      {PILES.map((n) => (
        <button key={n} type="button" aria-pressed={n === pile} disabled={n !== pile && lacks(n)} data-tip={n !== pile && lacks(n) ? reason(n) : `The last ${String(n)} games and the ${String(n)} before`} onClick={() => onPile(n)}>
          {n}
        </button>
      ))}
    </div>
  );
  return (
    <Group title={`Last ${String(pile)} games and the ${String(pile)} before`} text={bars.length === 0 ? (note ?? '') : 'Weak moves in 100.'} head={switcher}>
      {next !== undefined && (
        <p className="pr-wneed">
          <span>{reason(next)}.</span>
          {more === 'done' ? (
            <span> Analysing more games now; come back when they are done.</span>
          ) : (
            <button type="button" className="btn quiet" disabled={more === 'busy'} onClick={analyseMore}>
              Analyse more
            </button>
          )}
        </p>
      )}
      {list.map((b) => (
        <Row key={b.key} name={b.label} value={tenths(b.recent_rate)} note={`was\u00a0${tenths(b.before_rate)}`} arrow={rowArrow(b)} />
      ))}
      {bars.length > list.length || every ? (
        <button type="button" className="btn quiet more-rows" onClick={() => setEvery(!every)}>
          {every ? 'Show fewer' : `Show all ${String(bars.length)}`}
        </button>
      ) : null}
    </Group>
  );
}

export function NumbersView({ page, onPile }: { page: ProgressPage; onPile: (n: number) => void }) {
  const d = page.numbers;
  const rates = (section: string) => page.rates.filter((r) => r.section === section);
  const castling = page.game_groups.filter((g) => g.section === 'castling');
  const lost = page.game_groups.filter((g) => g.section === 'lost').sort((a, b) => b.count - a.count);
  const moved = new Map(page.arrows.map((a) => [a.key, a]));
  const at = (key: string) => moved.get(key);
  const turned = lost.reduce((n, g) => n + g.count, 0);
  const won = page.won;
  return (
    <div className="pr-nums">
      {page.arrows.length > 0 && (
        <p className="pr-arrows">
          Arrows compare your last {page.pile} games with the {page.pile} before
          {page.puzzle_pile > 0 && `, and your last ${String(page.puzzle_pile)} puzzle tries with the ${String(page.puzzle_pile)} before`}:{' '}
          <i className="arw arw-better" aria-hidden="true">↑↓</i> better, <i className="arw arw-worse" aria-hidden="true">↑↓</i> worse, <i className="arw arw-luck" aria-hidden="true">↑↓</i> could be luck. No arrow: no change, or nothing to compare.
        </p>
      )}
      <div>
        <Group title="In short">
          <Row name="Games analysed" value={nf.format(page.games)} />
          <Row name="Your moves" value={nf.format(page.moves)} />
          <Row name="Accuracy" value={page.accuracy === null ? '–' : `${page.accuracy.toFixed(1)}%`} note={page.accuracy === null ? '' : `over ${nf.format(page.games)} games`} arrow={at('accuracy')} />
          <Row name="Weak moves" value={nf.format(page.weak)} note={page.moves === 0 ? '' : `${String(Math.round((page.weak / page.moves) * 100))} in 100`} arrow={at('weak:all')} />
          <Row
            name="Puzzles right"
            value={d.puzzle_accuracy === null ? 'none yet' : `${String(Math.round(d.puzzle_accuracy))}%`}
            note={d.puzzle_accuracy === null ? '' : `${nf.format(d.puzzles_tried)} tried`}
            arrow={at('puzzles:right')}
          />
        </Group>
        <LastN page={page} onPile={onPile} />
        <Group title="Why moves went wrong" text="Winning chance lost in 100 moves.">
          {page.all_costs.map((c) => (
            <Row key={c.key} name={c.label} value={String(Math.round(c.rate))} note={`${nf.format(c.moves)} in ${nf.format(c.games)} games`} words={c.show_me} arrow={at(`cost:${c.key}`)} />
          ))}
        </Group>
        <Group title="By part of the game" text="Weak moves in 100.">
          {rates('phase').map((r) => (
            <Row key={r.key} name={r.label} value={whole(r.rate)} note={`${nf.format(r.weak)} of ${nf.format(r.moves)}`} words={r.show_me} arrow={at(r.key)} />
          ))}
        </Group>
        <Group title="By piece" text="Weak moves in 100.">
          {rates('piece').map((r) => (
            <Row key={r.key} name={r.label.replace(/ moves$/, '')} value={whole(r.rate)} note={`${nf.format(r.weak)} of ${nf.format(r.moves)}`} words={r.show_me} arrow={at(r.key)} />
          ))}
        </Group>
        <Group title="By clock" text="Weak moves in 100.">
          {rates('clock').map((r) => (
            <Row key={r.key} name={CLOCK[r.key] ?? r.label} value={whole(r.rate)} note={`${nf.format(r.weak)} of ${nf.format(r.moves)}`} words={r.show_me} arrow={at(r.key)} />
          ))}
        </Group>
        <Group title="Castling">
          {castling.map((g) =>
            g.of === null ? (
              <Row key={g.key} name={g.label} value={g.score === null ? '–' : `${String(Math.round(g.score))}%`} note={`${nf.format(g.count)} ${g.count === 1 ? 'game' : 'games'}`} words={g.show_me} arrow={at(g.key)} />
            ) : (
              <Row key={g.key} name={g.label} value={nf.format(g.count)} note={`of ${nf.format(g.of)} games`} words={g.show_me} />
            ),
          )}
        </Group>
        <Group title="What lost your games" text={lostText(turned)}>
          {lost.map((g) => (
            <Row key={g.key} name={lostName(g.label)} value={nf.format(g.count)} words={g.show_me} arrow={at(g.key)} />
          ))}
        </Group>
        {won !== null && (
          <Group title="Won and lost positions">
            <Row name="You were winning" value={nf.format(won.reached)} note={`won ${String(won.won)}, drew ${String(won.drawn)}, lost ${String(won.lost)}`} words={won.show_me} arrow={at('convert:won')} />
            <Row name="You were losing" value={nf.format(won.lost_reached)} note={`saved ${String(won.saved)}`} arrow={at('convert:saved')} />
          </Group>
        )}
      </div>
    </div>
  );
}
