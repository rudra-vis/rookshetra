import { useEffect, useState } from 'react';
import type { ApiClient } from '../api/client';

/** The Show legal moves setting (Step 10ag): on until the settings say otherwise. */
export function useShowLegal(api: ApiClient): boolean {
  const [show, setShow] = useState(true);
  useEffect(() => {
    let current = true;
    api
      .getSettings()
      .then((settings) => {
        if (current) {
          setShow(settings.show_legal_moves);
        }
      })
      // settings that cannot be read leave the dots on: the Settings screen says what is wrong
      .catch(() => undefined);
    return () => {
      current = false;
    };
  }, [api]);
  return show;
}
