#!/usr/bin/env bash
# Install wasm-pack for CI and the image, from a pinned and checksummed release asset.
#
# Called by the `rust-browser` and `web` jobs (.forgejo/workflows/ci.yml) and by the `Dockerfile`'s `wasm`
# stage. One file, so the version and its checksum can't drift apart, and the image is built with the
# wasm-pack CI tested.
#
# Checked BEFORE it reaches PATH: wasm-pack runs with the whole checkout's access and writes the wasm the site
# ships. The hash is the digest GitHub lists for this release asset; update the version and the hash together.
#
#   scripts/install-wasm-pack-ci.sh              # -> /usr/local/bin
#   scripts/install-wasm-pack-ci.sh /some/dir    # -> /some/dir
set -euo pipefail

WASM_PACK_VERSION=0.15.1
WASM_PACK_SHA256=410101009739b9d01c7d5affaaad6e9c9a24b4cba6791a4805db8e89b9bf7af2

dest="${1:-/usr/local/bin}"
[ -d "$dest" ] || { echo "error: destination is not a directory: $dest" >&2; exit 1; }

tarball="$(mktemp -t wasm-pack-XXXXXX.tar.gz)"
# ${tarball:?} so a set-but-empty expansion can never widen the rm — set -u does not catch that case.
trap 'rm -f "${tarball:?}"' EXIT

asset="wasm-pack-v${WASM_PACK_VERSION}-x86_64-unknown-linux-musl"
curl -fsSL --retry 3 --retry-delay 2 --retry-all-errors -o "$tarball" \
  "https://github.com/wasm-bindgen/wasm-pack/releases/download/v${WASM_PACK_VERSION}/${asset}.tar.gz"

# Explicit failure rather than relying on the caller's shell being `bash -e`: a checksum check that
# cannot fail the step is not a checksum check.
echo "${WASM_PACK_SHA256}  ${tarball}" | sha256sum -c - \
  || { echo "wasm-pack checksum mismatch, refusing to install" >&2; exit 1; }

tar xzf "$tarball" --strip-components=1 -C "$dest" "${asset}/wasm-pack"
echo "==> wasm-pack ${WASM_PACK_VERSION} installed to ${dest}"
