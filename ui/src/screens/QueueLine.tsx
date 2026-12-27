import { useEffect, useEffectEvent, useState } from 'react';
import { useApi } from '../api/context';
import type { QueueStatus } from '../api/client';

/** "1 game could not be analysed", or null when no game failed. */
function describeFailed(failed: number): string | null {
  if (failed === 0) {
    return null;
  }
  return failed === 1 ? '1 game could not be analysed' : `${failed} games could not be analysed`;
}

/** "2 study games waiting" (study games wait behind your own and are counted apart), or null. */
function describeStudy(waiting: number): string | null {
  if (waiting === 0) {
    return null;
  }
  return waiting === 1 ? '1 study game waiting' : `${waiting} study games waiting`;
}

/** The one line the text of a status makes: "Analysing 41 of 282 · about 2 h left". */
export function describeQueue(s: QueueStatus): string | null {
  const failed = describeFailed(s.failed);
  switch (s.state) {
    case 'running':
      if (s.done >= s.total && s.study_waiting > 0) {
        // every game of yours is done: the queue is on the study games
        return `Analysing study games · ${s.study_waiting} waiting`;
      }
      if (s.done >= s.total) {
        // only games against the bots are left: "Analysing 100 of 100" said nothing (Step 10bp)
        return ['Analysing a game you played here', failed].filter(Boolean).join(' · ');
      }
      return [`Analysing ${s.done} of ${s.total}`, s.time_left, failed, describeStudy(s.study_waiting)].filter(Boolean).join(' · ');
    case 'paused':
      return [`Analysis paused · ${s.done} of ${s.total} done`, failed, describeStudy(s.study_waiting)].filter(Boolean).join(' · ');
    case 'no_engine':
      return 'Engine not found · background analysis is off (see Settings)';
    case 'idle':
      return failed;
  }
}

/**
 * The status of the background analysis, kept up to date from the app's events. It shows nothing
 * until the first answer, and nothing when there is nothing to say: this line is never a reason
 * for a screen to fail.
 */
export function QueueLine() {
  const api = useApi();
  const [status, setStatus] = useState<QueueStatus | null>(null);
  const [busy, setBusy] = useState(false);
  const watch = useEffectEvent((next: QueueStatus) => setStatus(next));

  useEffect(() => {
    let active = true;
    let stop: (() => void) | undefined;
    // an event that arrives before the first answer is newer than that answer
    let heardEvent = false;
    // listen first, then ask, so a change in between is not lost
    api
      .watchQueue((next) => {
        heardEvent = true;
        if (active) {
          watch(next);
        }
      })
      .then((unlisten) => {
        if (active) {
          stop = unlisten;
        } else {
          unlisten();
        }
        return api.queueStatus();
      })
      .then((first) => active && !heardEvent && watch(first))
      .catch(() => undefined);
    return () => {
      active = false;
      stop?.();
    };
  }, [api]);

  async function retry() {
    setBusy(true);
    try {
      setStatus(await api.queueRetry());
    } catch {
      // the next event shows where the queue really is
    } finally {
      setBusy(false);
    }
  }

  async function toggle(pause: boolean) {
    setBusy(true);
    try {
      setStatus(await (pause ? api.queuePause() : api.queueResume()));
    } catch {
      // the next event shows where the queue really is
    } finally {
      setBusy(false);
    }
  }

  const text = status ? describeQueue(status) : null;
  if (!status || !text) {
    return null;
  }
  return (
    <p className="queue-line" aria-label="Background analysis" aria-live="polite">
      <span>{text}</span>
      {status.state === 'running' && (
        <button className="btn quiet" disabled={busy} onClick={() => void toggle(true)}>
          Pause
        </button>
      )}
      {status.state === 'paused' && (
        <button className="btn quiet" disabled={busy} onClick={() => void toggle(false)}>
          Resume
        </button>
      )}
      {(status.state === 'no_engine' || status.failed > 0) && (
        <button className="btn quiet" disabled={busy} onClick={() => void retry()}>
          Retry
        </button>
      )}
    </p>
  );
}
