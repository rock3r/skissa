#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
export PATH="$HOME/.blood/bin:$PATH"

cd "$ROOT/engine"
blood test
blood build --release -o "$ROOT/engine/skissa_png"
blood build skissa_png --target wasm32 --emit cdylib --release --opt z -o "$ROOT/web/public/skissa_png.wasm"

ls -lh "$ROOT/engine/skissa_png" "$ROOT/web/public/skissa_png.wasm"
gzip -9 -c "$ROOT/web/public/skissa_png.wasm" | wc -c | awk '{printf "web/public/skissa_png.wasm.gz: %d bytes (%.1f KB)\n", $1, $1/1024}'
