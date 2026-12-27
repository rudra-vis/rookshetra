import { defineConfig, devices } from '@playwright/test';

// `pnpm e2e` builds the in-memory (fake client) version of the UI into dist-fake and serves it.
// Screenshots go to docs/evidence/step-N/ (checked in, at most 20 per step) and are compared with a
// 1% pixel allowance; CI runs with --ignore-snapshots because fonts differ between machines.
export default defineConfig({
  testDir: 'e2e',
  outputDir: '../target/playwright-results',
  fullyParallel: true,
  forbidOnly: true,
  retries: 0,
  reporter: [['list']],
  snapshotPathTemplate: '../docs/evidence/{arg}{ext}',
  expect: { toHaveScreenshot: { maxDiffPixelRatio: 0.01 } },
  use: { baseURL: 'http://127.0.0.1:4173', colorScheme: 'dark' },
  webServer: {
    command: 'pnpm exec vite preview --outDir dist-fake --host 127.0.0.1 --port 4173 --strictPort',
    url: 'http://127.0.0.1:4173',
    reuseExistingServer: false,
  },
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'] } },
    { name: 'webkit', use: { ...devices['Desktop Safari'] } },
  ],
});
