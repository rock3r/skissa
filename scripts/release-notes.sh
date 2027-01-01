#!/usr/bin/env bash
# Prints the section of CHANGELOG.md for a version. Fails when none exists.
#
# Usage: release-notes.sh <version> [changelog]
set -euo pipefail

if [[ $# -lt 1 || $# -gt 2 ]]; then
  echo "usage: $0 <version> [changelog]" >&2
  exit 64
fi

version="$1"
changelog="${2:-$(dirname "$0")/../CHANGELOG.md}"

section() {
  awk -v title="## $1" '/^## / { found = ($0 == title); next } found' "$changelog" | sed '/./,$!d'
}

notes="$(section "$version")"
if [[ -z "$notes" ]]; then
  notes="$(section "${version%%[-+]*}")"
fi
if [[ -z "$notes" ]]; then
  echo "CHANGELOG.md has no text for $version. Add a \"## ${version%%[-+]*}\" section." >&2
  exit 1
fi
printf '%s\n' "$notes"
