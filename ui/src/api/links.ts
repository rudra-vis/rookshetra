// Step 10bi: in the desktop window a plain link replaces the app with the website, with no way
// back. Every click on an `https` or `mailto` link is caught here and handed to the client instead,
// which opens the system browser or the mail program.
import { useEffect, useState } from 'react';
import type { ApiClient } from './client';
import type { ApiError } from './types.gen';

/** Catches clicks on website links; returns why the last one could not be opened, if it could not. */
export function useSiteLinks(api: ApiClient, onFail: (thrown: unknown) => ApiError): ApiError | null {
  const [failed, setFailed] = useState<ApiError | null>(null);
  useEffect(() => {
    const open = (event: MouseEvent) => {
      const link = event.target instanceof Element ? event.target.closest('a[href^="https://"], a[href^="mailto:"]') : null;
      const url = link?.getAttribute('href');
      if (url == null || event.defaultPrevented) {
        return;
      }
      event.preventDefault();
      setFailed(null);
      api.openSiteLink(url).catch((thrown: unknown) => setFailed(onFail(thrown)));
    };
    document.addEventListener('click', open);
    return () => document.removeEventListener('click', open);
  }, [api, onFail]);
  return failed;
}
