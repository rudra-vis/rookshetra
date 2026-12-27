import { useCallback, useEffect, useEffectEvent, useState } from 'react';
import { type ApiError, toFailure } from '../api/client';

export type Loaded<T> =
  | { status: 'loading' }
  | { status: 'error'; error: ApiError }
  | { status: 'ready'; data: T };

/** Runs `load` on mount (and again after `reload`), and tells whether it is loading, failed or ready. */
export function useLoad<T>(load: () => Promise<T>): [Loaded<T>, () => void] {
  const [state, setState] = useState<Loaded<T>>({ status: 'loading' });
  const [round, setRound] = useState(0);
  const reload = useCallback(() => {
    setState({ status: 'loading' });
    setRound((n) => n + 1);
  }, []);
  // an effect event always calls the latest `load` without restarting the request on every render
  const run = useEffectEvent(load);
  useEffect(() => {
    let active = true;
    run().then(
      (data) => {
        if (active) {
          setState({ status: 'ready', data });
        }
      },
      (thrown: unknown) => {
        if (active) {
          setState({ status: 'error', error: toFailure(thrown).error });
        }
      },
    );
    return () => {
      active = false;
    };
  }, [round]);
  return [state, reload];
}
