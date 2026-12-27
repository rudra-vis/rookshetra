#!/usr/bin/env bash
# Runs the Vite dev server and the desktop app, which loads it (devUrl in tauri.conf.json).
# No `cargo tauri` CLI is needed. Stops the dev server when the app closes or on Ctrl-C.
set -euo pipefail
cd "$(dirname "$0")/.."

# the app shows whatever answers there, also the server of another folder
if curl -fs -o /dev/null http://localhost:5173/; then
  echo "dev-desktop: something already runs on port 5173; end it first" >&2
  exit 1
fi

# Vite itself, not `pnpm dev`: pnpm can be a wrapper (corepack), and ending the wrapper leaves the server running
(cd ui && exec node_modules/.bin/vite) &
vite_pid=$!
trap 'kill "$vite_pid" 2>/dev/null || true' EXIT

# wait up to 20 s until the dev server answers
for _ in $(seq 1 100); do
  if curl -fs -o /dev/null http://localhost:5173/; then
    break
  fi
  sleep 0.2
done
curl -fs -o /dev/null http://localhost:5173/ || { echo "dev-desktop: the Vite server did not start on port 5173" >&2; exit 1; }

cargo run -p coach-desktop
