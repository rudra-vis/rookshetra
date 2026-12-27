# Rookshetra's checks. `make check` is the quick one; `make gate` adds coverage, mutation testing and
# the browser and window tests.

.PHONY: check gate fmt coverage mutants check-live oracle review-pack stockfish ui-deps ui-build types e2e e2e-desktop bundle dev-desktop

# Node side. The desktop crate embeds ui/dist when it compiles, so the UI is built before any cargo step.
ui-deps:
	pnpm install --frozen-lockfile

ui-build: ui-deps
	pnpm -C ui build

check: ui-build
	cargo fmt --all --check
	cargo clippy --workspace --all-targets --all-features -- -D warnings
	cargo test --workspace --all-features
	cargo deny check
	gitleaks detect --no-banner --redact
	cargo xtask layer-check
	cargo xtask stub-scan
	cargo xtask types-check
	pnpm -C ui lint
	pnpm -C ui typecheck
	pnpm -C ui test

# Regenerate ui/src/api/types.gen.ts from the Rust types in crates/coach-api.
types:
	cargo xtask types

# The lowest coverage allowed. Override CORE_MIN / WORKSPACE_MIN only to show the gate failing.
CORE_MIN ?= 90
WORKSPACE_MIN ?= 80

coverage: ui-build
	pnpm -C ui coverage
	cargo llvm-cov -p coach-core --all-features --fail-under-lines $(CORE_MIN) --summary-only
	cargo llvm-cov --workspace --all-features --fail-under-lines $(WORKSPACE_MIN) --summary-only

# Mutants in coach-core code changed on this branch (diff against main).
mutants:
	git diff main...HEAD > mutants.diff
	cargo mutants --in-diff mutants.diff -p coach-core --all-features --no-shuffle; status=$$?; rm -f mutants.diff; exit $$status

# The Playwright suite (Chromium and WebKit) on the fake-client build. It compares no pictures with
# older ones: fonts differ between machines.
E2E_ARGS ?= --ignore-snapshots
e2e: ui-deps
	pnpm -C ui e2e $(E2E_ARGS)

# The real app: builds the desktop binary with the UI embedded and drives it with tauri-driver and
# WebKitWebDriver under xvfb (needs xvfb-run, tauri-driver and WebKitWebDriver; see docs/ui.md).
e2e-desktop: ui-build
	cargo build -p coach-desktop --features custom-protocol
	cargo build -p coach-cli
	xvfb-run -a --server-args="-screen 0 1920x1080x24" pnpm -C ui e2e:desktop

# The UI's JavaScript must stay under 300 KB gzipped.
bundle: ui-build
	pnpm -C ui bundle

# Runs the Vite dev server and the desktop app, which loads it (no `cargo tauri` CLI needed).
dev-desktop: ui-deps
	scripts/dev-desktop.sh

gate: check coverage mutants bundle e2e e2e-desktop

check-live:
	cargo test --workspace --all-features -- --ignored

# The chess correctness check (Step 10al), live: every chess number against outside references.
# Needs `make stockfish`, zstd and the network (public data only); about half an hour, and the
# first run downloads about 700 MB into target/oracle. Writes docs/evidence/oracle-report.md.
# `make oracle ORACLE_ARGS=--record` picks a new corpus and replaces the fixtures.
# `make oracle ORACLE_ARGS=--fill` keeps the corpus and adds the engine answers it lacks (Step 10ak).
ORACLE_ARGS ?=
oracle:
	cargo run --release -p coach-cli -- oracle $(ORACLE_ARGS)

# A page of public positions with what the app says, for a stronger player to mark. Sent nowhere.
review-pack:
	cargo run --release -p coach-cli -- review-pack

fmt:
	cargo fmt --all

stockfish:
	scripts/get-stockfish.sh
