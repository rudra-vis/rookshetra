import { useCallback, useEffect, useState } from 'react';
import { useApi } from '../api/context';
import { type ApiError, type TablebaseStatus, toFailure } from '../api/client';
import { Loading, Problem } from './Feedback';

/** How often a running download is asked how far it is. */
const POLL_MS = 700;

function megabytes(bytes: number): string {
  return String(Math.round(bytes / 1_000_000));
}

/**
 * "Endgame tablebases" in Settings (Step 10al): exact win, draw or loss for endings of five pieces
 * or fewer, downloaded once, checked file by file, and removable.
 */
export function Tablebases() {
  const api = useApi();
  const [status, setStatus] = useState<TablebaseStatus | null>(null);
  // the status could not be read, or a button's call failed
  const [problem, setProblem] = useState<ApiError | null>(null);

  const ask = useCallback(
    (call: () => Promise<TablebaseStatus>) => {
      call().then(
        (next) => {
          setProblem(null);
          setStatus(next);
        },
        (thrown: unknown) => setProblem(toFailure(thrown).error),
      );
    },
    [],
  );

  useEffect(() => {
    ask(() => api.tablebaseStatus());
  }, [api, ask]);

  useEffect(() => {
    if (!status?.downloading) {
      return undefined;
    }
    // each answer sets a new status, which starts the next wait
    const timer = setTimeout(() => ask(() => api.tablebaseStatus()), POLL_MS);
    return () => clearTimeout(timer);
  }, [api, ask, status]);

  const complete = status !== null && status.files === status.total_files;
  return (
    <section aria-label="Endgame tablebases" className="tablebases">
      <h2 className="gap">Endgame tablebases</h2>
      <p className="help">
        Exact answers for endings with five pieces or fewer, kings and pawns included: can this be won, or is it a draw? With them,
        an endgame drill that small is marked “tablebase”. Without them every endgame verdict is an engine estimate, and larger
        endings always are.
      </p>
      {problem && <Problem error={problem} onRetry={() => ask(() => api.tablebaseStatus())} />}
      {status === null && !problem && <Loading what="the endgame tablebases" />}
      {status !== null && status.downloading && (
        <>
          <p role="status">
            Downloading: {status.files} of {status.total_files} files, {megabytes(status.bytes)} of {megabytes(status.total_bytes)} MB.
          </p>
          <progress aria-label="Download progress" max={status.total_bytes} value={status.bytes} />
          <div className="actions">
            <button type="button" className="btn" onClick={() => ask(() => api.tablebaseCancel())}>
              Cancel download
            </button>
          </div>
        </>
      )}
      {status !== null && !status.downloading && (
        <>
          {status.error && (
            <p role="alert" className="problem">
              The download stopped: {status.error}
            </p>
          )}
          {complete ? (
            <p className="good">
              Ready: all {status.total_files} files ({megabytes(status.total_bytes)} MB).
            </p>
          ) : (
            status.files > 0 && (
              <p>
                {status.files} of {status.total_files} files are here.
              </p>
            )
          )}
          <div className="actions">
            {!complete && (
              <button type="button" className="btn" onClick={() => ask(() => api.tablebaseDownload())}>
                {status.files > 0
                  ? `Download the rest (${megabytes(status.total_bytes - status.bytes)} MB)`
                  : `Download (${megabytes(status.total_bytes)} MB)`}
              </button>
            )}
            {status.files > 0 && (
              <button type="button" className="btn" onClick={() => ask(() => api.tablebaseRemove())}>
                Remove the files
              </button>
            )}
          </div>
        </>
      )}
    </section>
  );
}
