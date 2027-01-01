#!/usr/bin/env bash
# Checks the exact Skissa.app archive users receive from GitHub Releases.
#
# Usage: verify-release-zip.sh <Skissa.zip>
set -euo pipefail

if [[ $# -ne 1 ]]; then
  echo "usage: $0 <Skissa.zip>" >&2
  exit 64
fi

work="$(mktemp -d "${TMPDIR:-/tmp}/skissa-verify.XXXXXX")"
trap 'rm -rf "$work"' EXIT
ditto -x -k "$1" "$work"
app="$work/Skissa.app"

test -x "$app/Contents/MacOS/skissa"
codesign --verify --deep --strict --verbose=2 "$app"
xcrun stapler validate "$app"
spctl --assess --type execute --verbose=4 "$app"
