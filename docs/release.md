# How to cut a release

The release workflow (`.github/workflows/release.yml`) builds the installers when a tag `v*` is pushed. It always makes a **draft** GitHub release: publishing is a person's decision.

## One-time setup (done once, by a person)

- The updater signing key is a pair: a private half, which is never committed, and a public half. The private half and its password are the repository **secrets** `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`.
- The public half is the repository **variable** `TAURI_UPDATER_PUBKEY` (it is public by design): `gh variable set TAURI_UPDATER_PUBKEY -R rudra-vis/rookshetra < updater.key.pub`. The release build puts it into the app; without it the workflow stops with a clear error.
- Lose the private half and installed apps can never update again: keep a backup.

## Cutting a release

1. On `main`, green CI, clean `git status`. Version is the same in `Cargo.toml` (`[workspace.package]`) and `crates/coach-desktop/tauri.conf.json` (a test checks it). Use plain `MAJOR.MINOR.PATCH` there: the Windows installer cannot carry `-rc.1`.
2. Trial first: `git tag v1.0.0-rc.1 && git push origin v1.0.0-rc.1`. The workflow builds Linux (AppImage, .deb) and Windows (.msi), installs each one on a clean runner and runs the installed app with `--smoke-test`. Any failing smoke test fails the job. The job summary lists the installer sizes against the 60 MB target.
3. Open the draft release: all installers, their `.sig` files and `latest.json` must be there. Download the AppImage, run `./Rookshetra_*.AppImage --smoke-test`: it prints `"ok":true`.
4. The real release: `git tag v1.0.0 && git push origin v1.0.0` (same workflow, a draft again). Check the draft's notes: they carry the Stockfish licence and source link.
5. **Publishing the draft is the person's decision** (and so is making the repository public: the updater reads `latest.json` from the release, which only works once it is public).

## What is in the installer

- The app (GPL-3.0-or-later) and Stockfish sf_19 (GPL-3.0) as a separate program next to it (`stockfish` / `stockfish.exe`). Tauri's sidecar names the file `stockfish-<target triple>` in the repository and strips the suffix when it bundles.
- `licences/`: `LICENSE-rookshetra.txt`, `COPYING-stockfish.txt`, `THIRD_PARTY.md`.
- Stockfish is downloaded in CI from its official release and checked against the SHA-256 pinned in `scripts/get-stockfish.sh`. To change the version: edit `TAG` and the digests there (`gh api repos/official-stockfish/Stockfish/releases/tags/<tag>` lists them), the links in `ui/src/screens/About.tsx`, and `THIRD_PARTY.md` (`node scripts/third-party.ts`).

## Building an installer by hand (Linux)

```
pnpm install --frozen-lockfile && pnpm -C ui build
bash scripts/get-stockfish.sh --sidecar x86_64-unknown-linux-gnu
cd crates/coach-desktop
NO_STRIP=true pnpm exec tauri build --config tauri.release.conf.json \
  --config '{"bundle":{"createUpdaterArtifacts":false}}' --bundles appimage deb
```

(`createUpdaterArtifacts` needs the signing key, which only CI has.) The output is under `target/release/bundle/`.

## Known limits

- No code-signing certificate: Windows SmartScreen warns ("More info", "Run anyway").
- The Linux files need glibc 2.39: Ubuntu 24.04, Linux Mint 22, Debian 13, or newer. That is why the workflow names `ubuntu-24.04` and not `ubuntu-latest`: built on a newer Ubuntu, they would not start on these.
- macOS is not built yet; add it by extending the matrix.
- Stockfish's official build carries both neural-network files, so the installers are bigger than 60 MB: the `.deb` is about 113 MB.

## Data that ships inside the app

- `crates/coach-core/data/lichess-puzzles.tsv`: about 6,000 puzzles picked from the Lichess puzzle database (database.lichess.org, public domain / CC0; the About page credits it). Regenerate with `coach puzzle-set --from target/oracle/lichess_db_puzzle.csv.zst` and `--check` (the check needs Stockfish and takes about 40 minutes); never edit the file by hand.
- `crates/coach-core/data/openings-played.tsv`: how common each opening is and what players answer to it, counted from Lichess's rated games of November 2026 (database.lichess.org, public domain / CC0; the About page credits it), with Stockfish's best move against each answer. Counts only: no names, ratings or game ids. Regenerate as `docs/openings.md` says, "Making the counts again" (the start of the month's file; about an hour of engine time with 4 engines; a run that stops goes on where it was); never edit the file by hand.
- `crates/coach-core/data/openings-ideas.tsv`: one line on the idea of each opening, our own short version of its page in the Wikibooks book "Chess Opening Theory" (CC BY-SA 4.0, so these lines are too; the About page credits it and each line links to its page). Written by hand, each page read first; an opening whose page says nothing on its idea has no line.
