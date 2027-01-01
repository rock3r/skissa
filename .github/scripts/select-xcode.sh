#!/usr/bin/env bash
# Selects an Xcode with the macOS 26 SDK (needed to compile AppIcon.icon via actool).
set -euo pipefail

current="$(xcodebuild -version 2>/dev/null | awk '/^Xcode/ { print $2; exit }' || true)"
if [[ -n "$current" && "${current%%.*}" -ge 26 ]]; then
  echo "Using the selected Xcode $current"
  exit 0
fi

best=""
best_version=""
for app in /Applications/Xcode_*.app; do
  [[ -d "$app" ]] || continue
  version="${app#/Applications/Xcode_}"
  version="${version%.app}"
  [[ "$version" =~ ^[0-9]+(\.[0-9]+)*$ ]] || continue
  [[ "${version%%.*}" -ge 26 ]] || continue
  if [[ -z "$best_version" ]] || [[ "$(printf '%s\n%s\n' "$best_version" "$version" | sort -V | tail -n 1)" == "$version" ]]; then
    best="$app"
    best_version="$version"
  fi
done

if [[ -z "$best" ]]; then
  echo "No Xcode 26 or later is installed (selected: ${current:-none}). Skissa needs it for AppIcon.icon." >&2
  ls -d /Applications/Xcode*.app >&2 || true
  exit 1
fi

sudo xcode-select --switch "$best/Contents/Developer"
echo "Selected $(xcodebuild -version | head -n 1) from $best"
