import react from '@vitejs/plugin-react';
import { defineConfig } from 'vitest/config';

// The desktop shell loads this dev server in `make dev-desktop` (devUrl in tauri.conf.json).
export default defineConfig({
  plugins: [react()],
  // cm-chessboard declares only a `module` entry, which the test runner does not read
  resolve: { alias: [{ find: /^cm-chessboard$/, replacement: 'cm-chessboard/src/Chessboard.js' }] },
  server: { port: 5173, strictPort: true },
  build: { target: 'es2022', sourcemap: false },
  test: {
    environment: 'jsdom',
    setupFiles: ['./src/test-setup.ts'],
    include: ['src/**/*.test.{ts,tsx}', 'scripts/**/*.test.ts'],
    coverage: {
      provider: 'v8',
      // generated HTML reports go under target/ (ignored by git and by the stub scan)
      reportsDirectory: '../target/ui-coverage',
      include: ['src/**/*.{ts,tsx}', 'scripts/**/*.ts'],
      // generated types and the three-line entry point have no logic of their own
      exclude: ['src/api/types.gen.ts', 'src/main.tsx', 'src/**/*.test.{ts,tsx}', 'scripts/**/*.test.ts', 'src/test-setup.ts', 'src/test-utils.tsx'],
      thresholds: { lines: 80 },
    },
  },
});
