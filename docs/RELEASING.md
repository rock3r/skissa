# Releasing Skissa

Skissa uses the same signed & notarized GitHub Actions pipeline as [TocToc](https://github.com/rock3r/toctoc): pushing a `v<semver>` tag builds signed & notarized macOS (`Skissa-<version>-macos-arm64.zip`) and Linux (`skissa-<version>-linux-x86_64.tar.gz`) archives plus `checksums.txt`, and attaches them to a **draft** GitHub Release for manual review and publication.

## Required GitHub Repository Secrets

Configure these secrets in **Settings → Secrets and variables → Actions** on `rock3r/skissa` (identical names and formats to TocToc):

| Secret | Value |
| --- | --- |
| `APPLE_DEVELOPER_ID_P12` | Base64-encoded Developer ID Application `.p12` certificate |
| `APPLE_DEVELOPER_ID_P12_PASSWORD` | Password protecting the `.p12` export |
| `APPLE_SIGNING_KEYCHAIN_PASSWORD` | Random password for the ephemeral runner keychain |
| `APPLE_DEVELOPER_IDENTITY` | Signing identity string (e.g. `Developer ID Application: Sebastiano Poggi (...)`) |
| `APPLE_NOTARY_API_KEY` | Base64-encoded App Store Connect API `.p8` key |
| `APPLE_NOTARY_API_KEY_ID` | App Store Connect API Key ID |
| `APPLE_NOTARY_API_ISSUER` | App Store Connect Issuer UUID |

## Local macOS App Build & Smoke Test

On macOS 26 with Xcode 26+, Blood `0.0.28+`, and a sibling `../ruwel` checkout:

```bash
# Ad-hoc signed local build
VERSION=0.1.0-dev scripts/build-app.sh

# Developer ID signed + notarized build
SIGN_IDENTITY="Developer ID Application: ..." VERSION=0.1.0 scripts/build-app.sh
scripts/notarize-app.sh build/Skissa.app dist/Skissa-0.1.0-macos-arm64.zip
```

## Cutting a Release

1. Update `CHANGELOG.md` with a `## <version>` section (e.g. `## 0.1.0`) and bump `desktop/Cargo.toml` version if needed.
2. Merge to `main`.
3. *(Optional)* Run the **Notarize macOS app** (`notarize-macos.yml`) workflow manually on `main` to smoke-test signing and notarization without creating a release.
4. Tag and push:

```bash
git tag v0.1.0
git push origin v0.1.0
```

5. Review the draft release created on GitHub, verify the attached archives and `checksums.txt`, and click **Publish release**.
