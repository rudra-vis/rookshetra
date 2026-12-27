/// <reference types="vite/client" />

interface ImportMetaEnv {
  /** `fake` builds the Playwright version with in-memory scenarios; unset builds the desktop UI. */
  readonly VITE_CLIENT?: string;
}

interface ImportMeta {
  readonly env: ImportMetaEnv;
}
