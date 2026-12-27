import { useEffect, useMemo, useRef, useState } from 'react';
import { useNavigate } from 'react-router';
import type { ProgressBar, ProgressChart, ProgressPage, ProgressPoint } from '../api/client';
import { spacedLabels } from './months';
import { dayText } from './words';

/** The chart of "Am I getting better?" (Step 10bb): a dot per game, the last N and the N before as two bands. */

export type Line = 'accuracy' | 'rating' | 'mistakes';

/** One kind of mistake for the chart (Step 10bk): `at` is its place in a point's `reasons`, none for all weak moves. */
export interface Mistake {
  label: string;
  at: number | null;
  /** The row of All the numbers for it: the two bands. None with too few games. */
  bar: ProgressBar | null;
}

const sum = (v: number[]): number => v.reduce((a, b) => a + b, 0);
const per100 = (hits: number, moves: number): number | null => (moves > 0 ? (hits * 100) / moves : null);
const hitsOf = (p: ProgressPoint, at: number | null): number => (at === null ? p.weak : (p.reasons[at] ?? 0));
const lastTenOf = (p: ProgressPoint, at: number | null): number => (at === null ? sum(p.last_ten_reasons) : (p.last_ten_reasons[at] ?? 0));

/** More than nine weeks between two games is a pause: the line stops there and a mark stands in the gap. */
const GAP_DAYS = 63;
const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];
const PAD = { left: 40, right: 14, bottom: 30 };

const dayNumber = (date: string): number => Date.UTC(Number(date.slice(0, 4)), Number(date.slice(5, 7)) - 1, Number(date.slice(8, 10))) / 86_400_000;


function valueOf(p: ProgressPoint, line: Line, m: Mistake | null): number | null {
  if (line === 'mistakes') {
    return m === null ? null : per100(hitsOf(p, m.at), p.moves);
  }
  return line === 'accuracy' ? p.accuracy : p.rating;
}

/** What the line through the chart shows at a point: the last ten games together, or the rating itself. */
function lineOf(p: ProgressPoint, line: Line, m: Mistake | null): number | null {
  if (line === 'mistakes') {
    return m === null ? null : per100(lastTenOf(p, m.at), p.last_ten_moves);
  }
  return line === 'accuracy' ? p.trailing : p.rating;
}

const resultWord = (result: string): string => (result === 'won' ? 'Won' : result === 'drawn' ? 'Drawn' : result === 'lost' ? 'Lost' : 'Unfinished');

/** The width and height of an element, kept up to date; a fallback where nothing is laid out (tests). */
function useSize(ref: React.RefObject<HTMLDivElement | null>): { w: number; h: number } {
  const [size, setSize] = useState({ w: 0, h: 0 });
  useEffect(() => {
    const el = ref.current;
    if (el === null) {
      return;
    }
    const read = () => setSize({ w: Math.round(el.clientWidth), h: Math.round(el.clientHeight) });
    read();
    if (typeof ResizeObserver === 'undefined') {
      return;
    }
    const watcher = new ResizeObserver(read);
    watcher.observe(el);
    return () => watcher.disconnect();
  }, [ref]);
  return size.w > 0 && size.h > 0 ? size : { w: 640, h: 230 };
}

/** A round step for the grid: about four lines over `range`. */
function niceStep(range: number): number {
  const raw = range / 4;
  return [1, 2, 5, 10, 20, 25, 50, 100, 200].find((s) => s >= raw) ?? 200;
}

/** The average of the last N games or of the N before, in the units of the tab. */
function averageOf(chart: ProgressChart, line: Line, band: 'recent' | 'before', m: Mistake | null): number | null {
  if (line === 'mistakes') {
    return (band === 'recent' ? m?.bar?.recent_rate : m?.bar?.before_rate) ?? null;
  }
  if (line === 'accuracy') {
    return band === 'recent' ? chart.recent_accuracy : chart.before_accuracy;
  }
  return band === 'recent' ? chart.recent_rating : chart.before_rating;
}

const shownOf = (line: Line, v: number): string => (line === 'rating' ? String(Math.round(v)) : v.toFixed(1));

/** The two band labels, older first: "25 before: 61.7%" and "Last 25: 64.3%". */
function bandTextsOf(chart: ProgressChart, line: Line, pile: number, m: Mistake | null): Array<{ band: 'before' | 'recent'; text: string }> {
  const unit = line === 'accuracy' ? '%' : line === 'mistakes' ? ' in 100' : '';
  const before = averageOf(chart, line, 'before', m);
  const recent = averageOf(chart, line, 'recent', m);
  return [
    { band: 'before', text: before === null ? '' : `${String(pile)} before: ${shownOf(line, before)}${unit}` },
    { band: 'recent', text: recent === null ? '' : `Last ${String(pile)}: ${shownOf(line, recent)}${unit}` },
  ];
}

interface Dot {
  i: number;
  p: ProgressPoint;
  v: number;
}

/** The accuracy, rating or one kind of mistake of every game as a dot; hover or focus opens a card, a click opens the game. */
export function ChartView({ chart, line, pile, mistake = null }: { chart: ProgressChart; line: Line; pile: number; mistake?: Mistake | null }) {
  const navigate = useNavigate();
  const box = useRef<HTMLDivElement | null>(null);
  const { w, h } = useSize(box);
  const dots = useRef<Array<SVGGElement | null>>([]);
  const [hover, setHover] = useState<number | null>(null);
  const [focus, setFocus] = useState<number | null>(null);
  const [tab, setTab] = useState<number | null>(null);
  const open = (game: number) => void navigate(`/games/${String(game)}`);

  const unit = line === 'accuracy' ? '%' : '';
  const points = chart.points;
  const n = points.length;
  const average = (band: 'recent' | 'before') => averageOf(chart, line, band, mistake);
  const shown = (v: number) => shownOf(line, v);
  const bandTexts = bandTextsOf(chart, line, pile, mistake);

  const geo = useMemo(() => {
    const dotList: Dot[] = [];
    points.forEach((p, i) => {
      const v = valueOf(p, line, mistake);
      if (v !== null) {
        dotList.push({ i, p, v });
      }
    });
    const spread: number[] = dotList.map((d) => d.v);
    if (line !== 'rating') {
      for (const p of points) {
        const v = lineOf(p, line, mistake);
        if (v !== null) {
          spread.push(v);
        }
      }
    }
    for (const b of ['recent', 'before'] as const) {
      const a = averageOf(chart, line, b, mistake);
      if (a !== null && chart.comparable) {
        spread.push(a);
      }
    }
    const innerW = Math.max(40, w - PAD.left - PAD.right);
    const slot = innerW / Math.max(1, n);
    const x = (i: number) => PAD.left + (i + 0.5) * slot;
    const bandBox = (band: string) => {
      const idx = points.flatMap((p, i) => (p.band === band ? [i] : []));
      const first = idx[0];
      const last = idx[idx.length - 1];
      return first === undefined || last === undefined ? null : { x0: x(first) - slot / 2, x1: x(last) + slot / 2 };
    };
    const bands = { before: bandBox('before'), recent: bandBox('recent') };
    // the labels share one row; when the newest band is too narrow for its label, the older one's goes on a second row
    const wide = (text: string) => text.length * 6.8 + 8;
    const recentBox = bands.recent;
    const overlap = chart.comparable && recentBox !== null && w - PAD.right - wide(bandTextsOf(chart, line, pile, mistake)[1]?.text ?? '') < recentBox.x0 - 4;
    const rows = chart.comparable ? (overlap ? 2 : 1) : 0;
    const top = 12 + rows * 16;
    const innerH = Math.max(40, h - top - PAD.bottom);
    let lo = spread.length > 0 ? Math.min(...spread) : 0;
    let hi = spread.length > 0 ? Math.max(...spread) : 100;
    if (hi - lo < 4) {
      lo -= 2;
      hi += 2;
    }
    const step = niceStep(hi - lo);
    let low = Math.floor(lo / step) * step;
    let high = Math.ceil(hi / step) * step;
    if (line === 'mistakes') {
      low = Math.max(0, low);
    }
    if (line === 'accuracy') {
      low = Math.max(0, low);
      high = Math.min(100, high);
    }
    const y = (v: number) => top + innerH - ((v - low) / (high - low)) * innerH;
    const ticks: number[] = [];
    for (let t = low; t <= high + 1e-9; t += step) {
      ticks.push(t);
    }
    // gaps between two games more than nine weeks apart
    const gaps = new Set<number>();
    for (let i = 1; i < n; i++) {
      const a = points[i - 1];
      const b = points[i];
      if (a && b && dayNumber(b.date) - dayNumber(a.date) > GAP_DAYS) {
        gaps.add(i);
      }
    }
    // a month name under the first game of each month, where there is room
    const named = points.flatMap((p, i) => {
      if (points[i - 1]?.date.slice(0, 7) === p.date.slice(0, 7)) {
        return [];
      }
      const month = MONTHS[Number(p.date.slice(5, 7)) - 1] ?? '';
      return [{ i, text: i === 0 || month === 'Jan' ? `${month} ${p.date.slice(2, 4)}` : month }];
    });
    const months = spacedLabels(named, x, PAD.left);
    // the line: through the dots of the rating tab, the trailing average of the accuracy tab
    const runs: Array<Array<[number, number]>> = [];
    let run: Array<[number, number]> = [];
    points.forEach((p, i) => {
      const v = lineOf(p, line, mistake);
      if (gaps.has(i) || v === null) {
        if (run.length > 0) {
          runs.push(run);
        }
        run = [];
      }
      if (v !== null) {
        run.push([x(i), y(v)]);
      }
    });
    if (run.length > 0) {
      runs.push(run);
    }
    return { dotList, top, innerW, innerH, x, y, ticks, gaps, months, runs, slot, bands, overlap, low, high };
  }, [chart, line, w, h, pile, points, n, mistake]);

  const r = Math.max(2, Math.min(5, geo.slot * 0.42));
  const active = hover ?? focus;
  const activeDot = active === null ? undefined : geo.dotList.find((d) => d.i === active);
  const last = geo.dotList[geo.dotList.length - 1];
  const tabbable = tab !== null && geo.dotList.some((d) => d.i === tab) ? tab : last?.i;

  const move = (from: number, by: number) => {
    const at = geo.dotList.findIndex((d) => d.i === from);
    const next = geo.dotList[Math.max(0, Math.min(geo.dotList.length - 1, at + by))];
    if (next) {
      setTab(next.i);
      dots.current[next.i]?.focus();
    }
  };
  const nearest = (clientX: number): Dot | undefined => {
    const rect = box.current?.getBoundingClientRect();
    if (rect === undefined) {
      return undefined;
    }
    const i = Math.round((clientX - rect.left - PAD.left) / geo.slot - 0.5);
    let best: Dot | undefined;
    for (const d of geo.dotList) {
      if (best === undefined || Math.abs(d.i - i) < Math.abs(best.i - i)) {
        best = d;
      }
    }
    return best;
  };

  // the card: above the dot, or below it near the top; kept inside the chart
  const cardW = 196;
  const cardLeft = activeDot ? Math.max(4, Math.min(w - cardW - 4, geo.x(activeDot.i) - cardW / 2)) : 0;
  const dotY = activeDot ? geo.y(activeDot.v) : 0;
  const cardTop = activeDot ? (dotY > 118 ? dotY - 106 : dotY + 14) : 0;

  const described = `${line === 'accuracy' ? 'Accuracy' : line === 'mistakes' ? `${mistake?.label ?? ''} per 100 moves` : `${(chart.speed ?? '').replace(/^./, (c) => c.toUpperCase())} rating`} of each of your last ${String(geo.dotList.length)} games, oldest on the left.`;
  /** What a dot says about its game: "Accuracy 64.3%", "Rating 1510", "Silly move: 2 of 40 moves". */
  const says = (d: Dot): string => {
    if (line === 'mistakes') {
      return mistake === null ? '' : `${mistake.label}: ${String(hitsOf(d.p, mistake.at))} of ${String(d.p.moves)} moves`;
    }
    return line === 'accuracy' ? `Accuracy ${shown(d.v)}%` : `Rating ${shown(d.v)}`;
  };
  return (
    <div className="pr-chart" ref={box}>
      <svg width={w} height={h} role="group" aria-label={described} onMouseLeave={() => setHover(null)}>
        {geo.ticks.map((t) => (
          <g key={t} className="axis">
            <line x1={PAD.left} x2={w - PAD.right} y1={geo.y(t)} y2={geo.y(t)} className="grid" />
            <text x={PAD.left - 8} y={geo.y(t) + 4} textAnchor="end" className="tick">
              {t}
              {unit}
            </text>
          </g>
        ))}
        {(['before', 'recent'] as const).map((b) => {
          const area = geo.bands[b];
          const a = average(b);
          return area === null ? null : (
            <g key={b} className={`band ${b}`}>
              <rect x={area.x0} y={geo.top} width={Math.max(1, area.x1 - area.x0)} height={geo.innerH} className="shade" />
              {a !== null && <line x1={area.x0} x2={area.x1} y1={geo.y(a)} y2={geo.y(a)} className="avg" />}
            </g>
          );
        })}
        {chart.comparable &&
          bandTexts.map((b) => {
            const area = geo.bands[b.band];
            if (area === null || b.text === '') {
              return null;
            }
            // the newest band's label sits at the right edge; the older one's ends at their border
            const recent = b.band === 'recent';
            const at = recent ? w - PAD.right : Math.max(PAD.left + b.text.length * 6.8, area.x1 - 4);
            return (
              <text key={b.band} x={at} y={recent || !geo.overlap ? 16 : 32} textAnchor="end" className="blab">
                {b.text}
              </text>
            );
          })}
        {geo.months.map((m) => (
          <text key={m.i} x={Math.max(PAD.left, geo.x(m.i))} y={h - 4} textAnchor={m.start ? 'start' : 'middle'} className="tick">
            {m.text}
          </text>
        ))}
        {[...geo.gaps].map((i) => {
          const a = points[i - 1];
          const b = points[i];
          const x = (geo.x(i - 1) + geo.x(i)) / 2;
          const weeks = a && b ? Math.round((dayNumber(b.date) - dayNumber(a.date)) / 7) : 0;
          return (
            <g key={`gap${String(i)}`} className="gap" data-tip={`No games for ${String(weeks)} weeks`}>
              <line x1={x} x2={x} y1={geo.top} y2={geo.top + geo.innerH} />
              <path d={`M${String(x - 4)} ${String(geo.top + geo.innerH + 4)}l8 -6M${String(x - 4)} ${String(geo.top + geo.innerH + 9)}l8 -6`} />
            </g>
          );
        })}
        {geo.runs.map((run) =>
          run.length > 1 ? <path key={`${String(run[0]?.[0])}`} className="line" d={`M${run.map(([px, py]) => `${px.toFixed(1)} ${py.toFixed(1)}`).join('L')}`} /> : null,
        )}
        {geo.dotList.map((d) => (
          <g
            key={d.p.game}
            ref={(el) => {
              dots.current[d.i] = el;
            }}
            role="link"
            tabIndex={d.i === tabbable ? 0 : -1}
            aria-label={`Game against ${d.p.opponent} on ${dayText(d.p.date)}: ${resultWord(d.p.result).toLowerCase()}, ${says(d).replace(/^./, (c) => c.toLowerCase())}`}
            className={`dot ${d.p.result}${active === d.i ? ' on' : ''}`}
            onMouseEnter={() => setHover(d.i)}
            onFocus={() => {
              setFocus(d.i);
              setTab(d.i);
            }}
            onBlur={() => setFocus(null)}
            onClick={() => open(d.p.game)}
            onKeyDown={(e) => {
              if (e.key === 'Enter' || e.key === ' ') {
                e.preventDefault();
                open(d.p.game);
              } else if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') {
                e.preventDefault();
                move(d.i, e.key === 'ArrowLeft' ? -1 : 1);
              } else if (e.key === 'Home' || e.key === 'End') {
                e.preventDefault();
                move(d.i, e.key === 'Home' ? -n : n);
              }
            }}
          >
            <circle cx={geo.x(d.i)} cy={geo.y(d.v)} r={active === d.i ? r + 2.5 : r} />
          </g>
        ))}
        <rect
          className="hit"
          x={PAD.left}
          y={geo.top}
          width={geo.innerW}
          height={geo.innerH}
          fill="transparent"
          onMouseMove={(e) => setHover(nearest(e.clientX)?.i ?? null)}
          onClick={(e) => {
            const d = nearest(e.clientX);
            if (d) {
              open(d.p.game);
            }
          }}
        />
      </svg>
      {activeDot && (
        <div className="pr-tip" role="status" style={{ left: cardLeft, top: cardTop, width: cardW }}>
          <b>{dayText(activeDot.p.date)}</b>
          <span>
            <i className={activeDot.p.result} /> {resultWord(activeDot.p.result)} against {activeDot.p.opponent === '' ? 'an opponent' : activeDot.p.opponent}
          </span>
          <span>{says(activeDot)}</span>
          {!(line === 'mistakes' && mistake?.at === null) && <span>{activeDot.p.weak === 1 ? '1 weak move' : `${String(activeDot.p.weak)} weak moves`}</span>}
        </div>
      )}
    </div>
  );
}

/** The best and the worst game, and the change against the N before; for the rating: highest, lowest, change;
 * for one kind of mistake: the two piles per 100 moves and the change. */
export function Facts({ page, chart, line, mistake = null }: { page: ProgressPage; chart: ProgressChart; line: Line; mistake?: Mistake | null }) {
  const navigate = useNavigate();
  const pile = page.pile;
  // with fewer than 2N analysed games the sentence above already says how many more are needed
  if (!chart.comparable) {
    return null;
  }
  const byId = (id: number | null): ProgressPoint | undefined => (id === null ? undefined : chart.points.find((p) => p.game === id));
  const game = (label: string, id: number | null, text: (p: ProgressPoint) => string) => {
    const p = byId(id);
    return p === undefined ? null : (
      <button type="button" className="pr-fact" onClick={() => void navigate(`/games/${String(p.game)}`)}>
        <span>{label}</span>
        <b>{text(p)}</b>
        <small>{`against ${p.opponent === '' ? 'an opponent' : p.opponent}, ${dayText(p.date)}`}</small>
      </button>
    );
  };
  if (line === 'mistakes') {
    const bar = mistake?.bar;
    if (!bar) {
      return null;
    }
    const rate = (label: string, value: number | null, hits: number, base: number) => (
      <div className="pr-fact">
        <span>{label}</span>
        <b>{value === null ? 'No moves' : `${value.toFixed(1)} in 100`}</b>
        <small>{`${String(hits)} of ${String(base)} moves`}</small>
      </div>
    );
    return (
      <div className="pr-facts">
        {rate(`Last ${String(pile)}`, bar.recent_rate, bar.recent_hits, bar.recent_base)}
        {rate(`${String(pile)} before`, bar.before_rate, bar.before_hits, bar.before_base)}
        <div className="pr-fact">
          <span>{`Against the ${String(pile)} before`}</span>
          <b>{bar.trend === 'better' ? 'Better' : bar.trend === 'worse' ? 'Worse' : bar.trend === 'same' ? 'About the same' : 'Not enough moves yet'}</b>
          <small>{bar.trend === 'same' ? 'could be luck' : bar.trend === 'better' || bar.trend === 'worse' ? 'more than luck' : ''}</small>
        </div>
      </div>
    );
  }
  if (line === 'rating') {
    const change = chart.rating_change;
    return (
      <div className="pr-facts">
        {game('Highest rating', chart.rating_high, (p) => String(p.rating ?? ''))}
        {game('Lowest rating', chart.rating_low, (p) => String(p.rating ?? ''))}
        {change !== null && (
          <div className="pr-fact">
            <span>{`Over the last ${String(pile)} games`}</span>
            <b>{change === 0 ? 'No change' : `${change > 0 ? '+' : '−'}${String(Math.abs(change))} points`}</b>
            <small>{`${String(Math.round(chart.recent_rating ?? 0))} on average, ${String(Math.round(chart.before_rating ?? 0))} in the ${String(pile)} before`}</small>
          </div>
        )}
      </div>
    );
  }
  const trend = page.better?.trend ?? 'unknown';
  const words = trend === 'better' ? 'Better' : trend === 'worse' ? 'Worse' : trend === 'same' ? 'About the same' : 'Not enough moves yet';
  return (
    <div className="pr-facts">
      {game('Best game', chart.best, (p) => `${(p.accuracy ?? 0).toFixed(1)}%`)}
      {game('Worst game', chart.worst, (p) => `${(p.accuracy ?? 0).toFixed(1)}%`)}
      <div className="pr-fact">
        <span>{`Against the ${String(pile)} before`}</span>
        <b>{words}</b>
        <small>{trend === 'same' ? 'could be luck' : trend === 'better' || trend === 'worse' ? 'more than luck' : ''}</small>
      </div>
    </div>
  );
}
