import { createContext, type ReactNode, useCallback, useContext, useMemo, useRef, useState } from 'react';
import { type ApiError, type ImportProgress, type ImportSummary, toFailure } from '../api/client';
import { useApi } from '../api/context';

export type Run =
  | { state: 'idle' }
  | { state: 'running'; progress: ImportProgress | null }
  | { state: 'failed'; error: ApiError }
  | { state: 'done'; summary: ImportSummary };

interface ImportRun {
  run: Run;
  /** Starts an import; does nothing while one is already running. */
  start: () => Promise<void>;
  /** Forgets the last result (after the names changed, for example). */
  reset: () => void;
}

const ImportRunContext = createContext<ImportRun | null>(null);

/**
 * Keeps the state of the import above the screens, so leaving the Import screen while an import
 * runs and coming back shows the same bar instead of a fresh button. The import itself runs in
 * the background of the app either way.
 */
export function ImportRunProvider({ children }: { children: ReactNode }) {
  const api = useApi();
  const [run, setRun] = useState<Run>({ state: 'idle' });
  // a ref changes at once, so two calls in the same tick cannot both pass the check
  const busy = useRef(false);

  const start = useCallback(async () => {
    if (busy.current) {
      return;
    }
    busy.current = true;
    setRun({ state: 'running', progress: null });
    try {
      const summary = await api.importGames((progress) => {
        setRun({ state: 'running', progress });
      });
      setRun({ state: 'done', summary });
    } catch (thrown) {
      setRun({ state: 'failed', error: toFailure(thrown).error });
    } finally {
      busy.current = false;
    }
  }, [api]);

  const reset = useCallback(() => {
    setRun((current) => (current.state === 'running' ? current : { state: 'idle' }));
  }, []);

  const value = useMemo(() => ({ run, start, reset }), [run, start, reset]);
  return <ImportRunContext.Provider value={value}>{children}</ImportRunContext.Provider>;
}

/** The state of the import and the way to start it. */
export function useImportRun(): ImportRun {
  const value = useContext(ImportRunContext);
  if (value === null) {
    throw new Error('useImportRun needs an ImportRunProvider above it');
  }
  return value;
}
