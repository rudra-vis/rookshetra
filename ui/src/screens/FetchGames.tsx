import { useEffect, useEffectEvent, useRef } from 'react';
import { Link } from 'react-router';
import { useApi } from '../api/context';
import type { ImportProgress, ImportSummary } from '../api/client';
import { Problem } from './Feedback';
import { useImportRun } from './ImportRun';
import { QueueLine } from './QueueLine';
import { useLoad } from './useLoad';

const SITE = { lichess: 'Lichess', chesscom: 'Chess.com', file: 'PGN file', engine: 'Played here' } as const;

/** One sentence and a 0 to 1 fraction for a progress event. */
export function describeProgress(p: ImportProgress | null): { text: string; fraction: number } {
  if (!p) {
    return { text: 'Starting…', fraction: 0 };
  }
  switch (p.kind) {
    case 'fetching':
      return { text: `Asking ${SITE[p.site]} for your games…`, fraction: 0 };
    case 'fetched':
      return {
        text: p.total === 0 ? `${SITE[p.site]} has no new games for you.` : `${SITE[p.site]} sent ${p.total} games.`,
        fraction: 0,
      };
    case 'saving':
      return {
        text: `Saving your ${SITE[p.site]} games: ${p.done} of ${p.total}`,
        fraction: p.total === 0 ? 1 : p.done / p.total,
      };
    case 'finished':
    case 'failed':
      return { text: 'Finishing…', fraction: 1 };
  }
}

/** The result in plain words, one line per site. */
export function describeSummary(summary: ImportSummary): string[] {
  return summary.sites.map((s) => {
    const fresh = s.new === 1 ? '1 new game' : `${s.new} new games`;
    const skipped = s.skipped > 0 ? ` (${s.skipped} skipped: variants or very short games)` : '';
    return `${SITE[s.site]}: ${fresh}${skipped}`;
  });
}

function Running({ progress }: { progress: ImportProgress | null }) {
  const { text, fraction } = describeProgress(progress);
  const percent = Math.round(fraction * 100);
  return (
    <div className="progress">
      <p role="status">{text}</p>
      <div role="progressbar" aria-label="Import progress" aria-valuemin={0} aria-valuemax={100} aria-valuenow={percent} className="prog">
        <i style={{ width: `${percent}%` }} />
      </div>
    </div>
  );
}

/** The result of a fetch as one status line next to the button: "Done · Chess.com: 0 new games" (Step 10ab). */
function Result({ summary }: { summary: ImportSummary }) {
  return (
    <p className="fetch-status" role="status">
      <strong id="done-title">Done</strong>
      {describeSummary(summary).map((line) => (
        <span key={line} className="fetch-part">
          {' · '}
          <span>{line}</span>
        </span>
      ))}
    </p>
  );
}

/** A site that failed, in words, under the status line. */
function Failures({ summary }: { summary: ImportSummary }) {
  return (
    <>
      {summary.failures.map((f) => (
        <Problem key={f.site} error={{ code: f.error.code, message: `${SITE[f.site]}: ${f.error.message}` }} />
      ))}
    </>
  );
}

/** Calls `onDone` once when a fetch finishes while the screen is open. Coming back to an old result does not count. */
export function useOnFetchDone(onDone?: () => void): void {
  const { run } = useImportRun();
  const before = useRef(run.state);
  const finished = useEffectEvent(() => onDone?.());
  useEffect(() => {
    if (before.current !== 'done' && run.state === 'done') {
      finished();
    }
    before.current = run.state;
  }, [run.state]);
}

/**
 * "Fetch new games" with its progress, its result and the status line of the background analysis
 * under it. It is on Start and on top of Games; both show the same run (the state lives above the
 * router). With no names saved there is nothing to fetch, so it points to Start instead.
 * `onDone` is called once when a fetch finishes while this panel is on screen.
 */
export function FetchGames({ onDone }: { onDone?: () => void }) {
  const api = useApi();
  const [settings, reload] = useLoad(() => api.getSettings());
  const { run, start } = useImportRun();
  useOnFetchDone(onDone);

  if (settings.status === 'error') {
    return <Problem error={settings.error} onRetry={reload} />;
  }
  const named = settings.status === 'ready' && Boolean(settings.data.lichess_username || settings.data.chesscom_username);
  const running = run.state === 'running';
  return (
    <section className="fetch" aria-label="Fetch games">
      {settings.status === 'ready' && !named && (
        <p>
          <Link className="button" to="/">
            Enter my names
          </Link>
        </p>
      )}
      {named && (
        <div className="actions fetch-row">
          <button type="button" className="button" disabled={running} onClick={() => void start()}>
            {running ? 'Fetching…' : 'Fetch new games'}
          </button>
          {run.state === 'done' && <Result summary={run.summary} />}
        </div>
      )}
      {run.state === 'running' && <Running progress={run.progress} />}
      {run.state === 'failed' && <Problem error={run.error} />}
      {run.state === 'done' && <Failures summary={run.summary} />}
      <QueueLine />
    </section>
  );
}

/** The "Fetch new games" button alone (Step 10ax), for a screen that puts it in its own row. */
export function FetchButton({ className }: { className: string }) {
  const { run, start } = useImportRun();
  const running = run.state === 'running';
  return (
    <button type="button" className={className} disabled={running} onClick={() => void start()}>
      {running ? 'Fetching…' : 'Fetch new games'}
    </button>
  );
}

/** What a fetch says while it runs and after it, then the line of the background analysis. */
export function FetchStatus() {
  const { run } = useImportRun();
  return (
    <>
      {run.state === 'running' && <Running progress={run.progress} />}
      {run.state === 'done' && <Result summary={run.summary} />}
      {run.state === 'failed' && <Problem error={run.error} />}
      {run.state === 'done' && <Failures summary={run.summary} />}
      <QueueLine />
    </>
  );
}

/** The button at the top right of Games: "Fetch new games", or "Enter my names" when there are none (Step 10ax). */
export function FetchTop({ className }: { className: string }) {
  const api = useApi();
  const [settings, reload] = useLoad(() => api.getSettings());
  if (settings.status === 'error') {
    return <Problem error={settings.error} onRetry={reload} />;
  }
  if (settings.status !== 'ready') {
    return null;
  }
  const named = Boolean(settings.data.lichess_username || settings.data.chesscom_username);
  return named ? (
    <FetchButton className={className} />
  ) : (
    <Link className={className} to="/">
      Enter my names
    </Link>
  );
}
