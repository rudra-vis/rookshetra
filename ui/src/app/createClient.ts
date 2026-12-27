import type { ApiClient } from '../api/client';

/**
 * The client for this build. The desktop app (the default) talks to Tauri; the Playwright build
 * (`VITE_CLIENT=fake`) answers from memory, with the scenario named in the page address. The test
 * is on `import.meta.env` itself, so a normal build leaves the in-memory client out of the bundle.
 */
export async function createClient(search: string): Promise<ApiClient> {
  if (import.meta.env.VITE_CLIENT === 'fake') {
    const { fakeFromSearch } = await import('../api/fake');
    return fakeFromSearch(search);
  }
  const { TauriClient } = await import('../api/tauri');
  return new TauriClient();
}
