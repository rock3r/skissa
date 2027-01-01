#!/usr/bin/env bash
# Builds build/Skissa.app.
#
# Environment (all optional):
#   VERSION        SemVer to stamp into the app. Default: 0.1.0-dev.
#   SIGN_IDENTITY  codesign identity. Default: "-" (ad-hoc signature).
#   TARGET_ARCH    Optional Rust target triple (e.g. aarch64-apple-darwin).
set -euo pipefail
cd "$(dirname "$0")/.."

version="$(bash .github/scripts/derive-release-version.sh "v${VERSION:-0.1.0-dev}")"
# Apple bundle version fields allow numeric dotted tuples only (e.g. 0.1.0-rc.1 -> 0.1.0).
bundle_version="${version%%[-+]*}"
identity="${SIGN_IDENTITY:--}"

cargo_args=(build --release --bin skissa)
bin_path="desktop/target/release/skissa"
if [[ -n "${TARGET_ARCH:-}" ]]; then
  cargo_args+=(--target "$TARGET_ARCH")
  bin_path="desktop/target/$TARGET_ARCH/release/skissa"
fi

(cd desktop && SKISSA_VERSION="$version" cargo "${cargo_args[@]}")

app="build/Skissa.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$bin_path" "$app/Contents/MacOS/skissa"
cp LICENSE "$app/Contents/Resources/LICENSE"
cp desktop/Support/Info.plist "$app/Contents/Info.plist"

plutil -replace CFBundleShortVersionString -string "$bundle_version" "$app/Contents/Info.plist"
plutil -replace CFBundleVersion -string "$bundle_version" "$app/Contents/Info.plist"
plutil -replace SkissaVersion -string "$version" "$app/Contents/Info.plist"

# Compile Apple Icon Composer bundle with actool (Xcode 26+ produces Assets.car + AppIcon.icns).
icon_info="$(mktemp)"
trap 'rm -f "$icon_info"' EXIT
xcrun actool desktop/Support/AppIcon.icon \
  --compile "$app/Contents/Resources" \
  --app-icon AppIcon \
  --platform macosx \
  --target-device mac \
  --minimum-deployment-target 26.0 \
  --output-partial-info-plist "$icon_info" \
  --output-format human-readable-text \
  --warnings --errors

if [[ ! -s "$app/Contents/Resources/Assets.car" ]] ||
  [[ "$(plutil -extract CFBundleIconName raw "$icon_info")" != "AppIcon" ]]; then
  echo "actool did not compile desktop/Support/AppIcon.icon" >&2
  exit 1
fi

sign=(--force --sign "$identity")
if [[ "$identity" != "-" ]]; then
  sign+=(--options runtime --timestamp)
fi
codesign "${sign[@]}" "$app"
codesign --verify --deep --strict "$app"

# Verify the signed executable runs and reports the exact stamped SemVer.
actual_ver="$("$app/Contents/MacOS/skissa" --version)"
if [[ "$actual_ver" != "$version" ]]; then
  echo "Expected --version '$version', got '$actual_ver'" >&2
  exit 1
fi
echo "Built $app $version ($(lipo -archs "$app/Contents/MacOS/skissa"))"
