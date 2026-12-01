#!/usr/bin/env bash
# Fetch or verify the pinned ISC Blink WASM artefacts under web/vendor/blink/.
#
#   scripts/update-blink.sh            # fetch pinned commits into a temp dir, verify SHA-256, install
#   scripts/update-blink.sh --verify   # verify the committed files under web/vendor/blink/ offline
#
# WHY PINNED AND VERIFIED: upstream has no package registry entry, so we commit the exact
# prebuilt artefacts and verify both repos' SHA-256 digests against the pinned commits.
set -euo pipefail
cd "$(dirname "$0")/.."

readonly DEST_DIR="web/vendor/blink"

readonly X86_64_PLAYGROUND_REPO="https://raw.githubusercontent.com/robalb/x86-64-playground"
readonly X86_64_PLAYGROUND_COMMIT="9aabe1b9e39cd7369c752d984ef4e9bed1896df3"
readonly BLINK_REPO="https://raw.githubusercontent.com/robalb/blink"
readonly BLINK_COMMIT="2a8d1161bc1d921ee2d4132ef811a44c39f81867"

readonly SHA_BLINKENLIB_JS="be4cd274277d033a9ae78bfa5c826c9ee17c7a5266d44405e5143954b4fc7757"
readonly SHA_BLINKENLIB_WASM="c0bcd6f2da8f2bb79dd2a6e632eb370975a34dfb6eddd1aa83a64dd4cc2ee0d7"
readonly SHA_PLAYGROUND_LICENSE="8dde772ca3cb82dc4da7b4043b6ed1013caf5b500499ce2c7ebbf7303d61ea76"
readonly SHA_BLINK_LICENSE="033bd16010e133a62454e26853ed6a8f5fad39bf07e70e133eadbe6ccadfb2a7"

verify_file() {
  local path="$1" expected="$2" actual
  [ -f "$path" ] || {
    echo "update-blink: missing $path" >&2
    return 1
  }
  actual="$(sha256sum "$path" | awk '{print $1}')"
  if [ "$actual" != "$expected" ]; then
    echo "update-blink: SHA-256 mismatch for $path" >&2
    echo "  expected: $expected" >&2
    echo "  actual:   $actual" >&2
    return 1
  fi
}

verify_dir() {
  local dir="$1"
  verify_file "$dir/blinkenlib.js" "$SHA_BLINKENLIB_JS"
  verify_file "$dir/blinkenlib.wasm" "$SHA_BLINKENLIB_WASM"
  verify_file "$dir/LICENSE-x86-64-playground.txt" "$SHA_PLAYGROUND_LICENSE"
  verify_file "$dir/LICENSE-blink.txt" "$SHA_BLINK_LICENSE"
}

case "$#:${1-}" in
  0:) ;;
  1:--verify)
    verify_dir "$DEST_DIR"
    echo "update-blink: verified $DEST_DIR"
    exit 0
    ;;
  *)
    echo "usage: scripts/update-blink.sh [--verify]" >&2
    exit 2
    ;;
esac

tmp="$(mktemp -d)"
trap 'rm -rf "${tmp:?}"' EXIT

curl -fsSL "$X86_64_PLAYGROUND_REPO/$X86_64_PLAYGROUND_COMMIT/webapp/src/assets/blinkenlib.js" \
  -o "$tmp/blinkenlib.js"
curl -fsSL "$X86_64_PLAYGROUND_REPO/$X86_64_PLAYGROUND_COMMIT/webapp/src/assets/blinkenlib.wasm" \
  -o "$tmp/blinkenlib.wasm"
curl -fsSL "$X86_64_PLAYGROUND_REPO/$X86_64_PLAYGROUND_COMMIT/LICENSE.txt" \
  -o "$tmp/LICENSE-x86-64-playground.txt"
curl -fsSL "$BLINK_REPO/$BLINK_COMMIT/LICENSE" \
  -o "$tmp/LICENSE-blink.txt"

verify_dir "$tmp"
mkdir -p "$DEST_DIR"
cp "$tmp/blinkenlib.js" "$tmp/blinkenlib.wasm" "$tmp/LICENSE-x86-64-playground.txt" "$tmp/LICENSE-blink.txt" "$DEST_DIR/"
echo "update-blink: updated and verified $DEST_DIR"
