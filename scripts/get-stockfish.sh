#!/usr/bin/env bash
# Downloads the official Stockfish release and checks its SHA-256 against the digest GitHub
# published for that release asset.
#
#   scripts/get-stockfish.sh                  development copy for this machine -> vendor/stockfish (`make stockfish`)
#   scripts/get-stockfish.sh --sidecar TRIPLE  installer copy for a Rust target triple
#                                              -> crates/coach-desktop/binaries/stockfish-TRIPLE[.exe]
#                                              (what Tauri's bundle.externalBin expects)
# Nothing is installed outside this repo.
set -euo pipefail

TAG="sf_19"
BASE="https://github.com/official-stockfish/Stockfish/releases/download/$TAG"
# Digests copied from `gh api repos/official-stockfish/Stockfish/releases/tags/$TAG`.
# A case statement instead of an associative array: macOS ships bash 3.2.
expected_sha() {
  case "$1" in
    stockfish-linux-x86-64-universal.tar.gz) echo "9defc0d4e55d49c65a6d042f3e571a39fcea499ade6dbe741b53b8c65e03611f" ;;
    stockfish-linux-arm64-universal.tar.gz) echo "fe26cfd1d9db4c8af3d21e24d9ff34cacb31c1f940085a7583da11796f2bac01" ;;
    stockfish-macos-universal.tar.gz) echo "a1f0e3bcc5a6927a11fe6fc8e54a779754645f3c2bae2cf13420fd1957adaa77" ;;
    stockfish-windows-x86-64-universal.zip) echo "3c8bf1f9ea66a09350a40df4f632288285ac206d99f33ab5842c408fc30b48a7" ;;
  esac
}
sha256_of() {
  if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1" | cut -d' ' -f1; else shasum -a 256 "$1" | cut -d' ' -f1; fi
}

root="$(cd "$(dirname "$0")/.." && pwd)"
sidecar_triple=""
if [ "${1:-}" = "--sidecar" ]; then
  sidecar_triple="${2:?usage: get-stockfish.sh --sidecar <target triple>}"
  key="$sidecar_triple"
else
  case "$(uname -s)-$(uname -m)" in
    Linux-x86_64) key="x86_64-unknown-linux-gnu" ;;
    Linux-aarch64) key="aarch64-unknown-linux-gnu" ;;
    Darwin-*) key="aarch64-apple-darwin" ;;
    *) echo "No pinned Stockfish build for $(uname -s)-$(uname -m)" >&2; exit 1 ;;
  esac
fi
case "$key" in
  x86_64-unknown-linux-gnu) asset="stockfish-linux-x86-64-universal.tar.gz" ;;
  aarch64-unknown-linux-gnu) asset="stockfish-linux-arm64-universal.tar.gz" ;;
  *-apple-darwin) asset="stockfish-macos-universal.tar.gz" ;;
  x86_64-pc-windows-msvc) asset="stockfish-windows-x86-64-universal.zip" ;;
  *) echo "No pinned Stockfish build for target $key" >&2; exit 1 ;;
esac

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
echo "Downloading $asset ($TAG)"
curl --fail --location --silent --show-error --retry 3 --output "$tmp/$asset" "$BASE/$asset"

echo "Checking SHA-256"
want="$(expected_sha "$asset")"
got="$(sha256_of "$tmp/$asset")"
if [ -z "$got" ] || [ "$got" != "$want" ]; then
  echo "Checksum mismatch for $asset: expected $want, got ${got:-nothing}" >&2
  exit 1
fi

case "$asset" in
  *.zip)
    if command -v unzip >/dev/null 2>&1; then unzip -q "$tmp/$asset" -d "$tmp/out"
    elif command -v 7z >/dev/null 2>&1; then 7z x -y -o"$tmp/out" "$tmp/$asset" >/dev/null
    else powershell -NoProfile -Command "Expand-Archive -Path '$tmp/$asset' -DestinationPath '$tmp/out'"; fi
    bin="$(find "$tmp/out" -type f -name 'stockfish*.exe' | head -n1)"
    ext=".exe" ;;
  *)
    mkdir -p "$tmp/out"
    tar -xzf "$tmp/$asset" -C "$tmp/out"
    bin="$(find "$tmp/out" -type f -name 'stockfish*' ! -name '*.txt' ! -name '*.md' -perm -u+x | head -n1)"
    ext="" ;;
esac
[ -n "$bin" ] || { echo "No executable found in $asset" >&2; exit 1; }

if [ -n "$sidecar_triple" ]; then
  mkdir -p "$root/crates/coach-desktop/binaries"
  dest="$root/crates/coach-desktop/binaries/stockfish-$sidecar_triple$ext"
else
  mkdir -p "$root/vendor"
  dest="$root/vendor/stockfish$ext"
fi
install -m 755 "$bin" "$dest"
echo "Installed ${dest#"$root"/}"
