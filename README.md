<p align="center">
  <img src="docs/images/app-icon.png" width="128" height="128" alt="Skissa app icon">
</p>

<h1 align="center">Skissa</h1>

<p align="center">
  <strong>Squish Kilobytes In Stills, Sprites &amp; Animations.</strong> <em>(Veneto for "squeeze".)</em><br>
  Multi-core native desktop app, CLI, and zero-upload WebAssembly workbench powered by a Pure-<a href="https://blood-lang.org">Blood</a> compression engine.
</p>

<p align="center">
  <a href="https://skissa.sebastiano.dev">Web Workbench</a> ·
  <a href="docs/USER_GUIDE.md">User Guide</a> ·
  <a href="https://github.com/rock3r/skissa/releases">Releases</a> ·
  <a href="docs/RELEASING.md">Releasing</a>
</p>

---

<p align="center">
  <img src="docs/images/desktop-table-dark.png" width="720" alt="Skissa desktop queue table in Dark mode">
</p>

<table>
  <tr>
    <td><img src="docs/images/desktop-empty-dark.png" alt="Skissa empty drop canvas"></td>
    <td><img src="docs/images/desktop-context-menu-dark.png" alt="Right-click transcode from original context menu"></td>
  </tr>
  <tr>
    <td><img src="docs/images/desktop-settings-light.png" alt="Skissa Settings dialog"></td>
    <td><img src="docs/images/desktop-inspector-dark.png" alt="Side-by-side Preview Inspector"></td>
  </tr>
</table>

---

## Highlights

- **Calm Native Desktop App (`desktop/`):** Built with [Ruwel](https://github.com/rock3r/ruwel) (Int UI on Rune), linking the Pure-Blood engine directly in-process:
  - **Sensible defaults, zero clutter:** Drop files onto the window for pixel-identical **Lossless + Balanced + Keep Color** optimization across all CPU cores.
  - **Rich queue table:** Status icons & live spinners, format pills, before → after sizes, and high-contrast savings badges.
  - **Safe in-place saves + `/tmp` backups:** Automatically replaces disk files atomically while backing up untouched originals in `/tmp/skissa-backups/` (opt-out in Settings) with one-click **Restore Original**.
  - **Right-click Transcode from Original:** Transcode any item directly from its untouched original bytes (`PNG/APNG`, `WebP/Animated WebP`, `JPEG`, `GIF`, `SVG`, `Android Vector Drawable`) into a non-clobbering sibling file.
  - **On-demand Preview Inspector & Settings:** Toggle side-by-side previews (including live animated APNG, GIF, Animated WebP, Animated SVG, and Android `<animated-vector>` playback) or open the 3-tab Settings dialog from the icon-only bottom bar.
- **Unified CLI & On-Demand Agent Guide:** Run the exact same `skissa` binary headlessly with `--to`, `--mode`, `--effort`, `--keep`, `--dry-run`, `--json`, `/tmp` backups, closest-match error suggestions, and `skissa guide [topic]`.
- **Portable Claude Code & Codex Plugin:** Ships `.claude-plugin/`, `.codex-plugin/`, `.agents/plugins/`, and `skills/skissa/SKILL.md`.
- **Pure-Blood Multi-Format Engine (`engine/`):**
  - **PNG & 16-bit PNG:** Full color-type/bit-depth reductions, Spatial Adjacency Palette TSP, 11 scanline filter strategies, and Pure-Blood Zopfli-inspired optimal-parsing DEFLATE.
  - **Perceptually-Gated UI Auto-Index (`--mode ui-smart`):** 4D Oklab + Alpha quantization gated on global RMSE, worst 8×8 patch ΔE, and p99.9 ΔE.
  - **APNG, Animated GIF & Animated WebP:** Inter-frame dirty-rect optimization, lookahead disposal, wildcard masking, and cross-conversion (`GIF ↔ APNG ↔ Animated WebP`).
  - **SVG & Android Vector Drawables (AVD):** Bidirectional `SVG ↔ AVD` conversion, path & hex/named color shortening, plus declarative animation rasterization via `rune-svg`.
  - **4-Bit Independent Privacy Filter:** Separately toggle `Color`, `Camera`, `GPS`, and `Other` metadata — rebuilding JPEG `APP1 Exif` and PNG `eXIf` TIFF payloads from scratch so scrubbed tags never leak.
- **Zero-Upload Web Workbench (`web/`):** Live at **[skissa.sebastiano.dev](https://skissa.sebastiano.dev)** — runs `skissa_png.wasm` + `skissa_svg.wasm` 100% locally in Web Workers.

---

## Install

### Desktop App & CLI (GitHub Releases)

Download the latest signed & notarized macOS build (`Skissa-<version>-macos-arm64.zip`) or Linux binary (`skissa-<version>-linux-x86_64.tar.gz`) from [GitHub Releases](https://github.com/rock3r/skissa/releases).

On macOS, unzip `Skissa.app` into `/Applications`. To use the `skissa` CLI from your terminal:

```sh
sudo ln -sf /Applications/Skissa.app/Contents/MacOS/skissa /usr/local/bin/skissa
skissa --version
skissa guide
```

### Quick CLI Usage

```sh
# Lossless in-place optimization (keeps /tmp backup by default)
skissa hero.png icons/

# UI-smart perceptual indexing at max effort
skissa --mode ui-smart --effort max screenshots/

# Transcode from source to WebP or Android Vector Drawable
skissa --to webp banner.png
skissa --to avd ic_badge.svg -o res/drawable/ic_badge.xml

# Measure savings as machine-readable JSON without modifying disk
skissa --dry-run --json assets/
```

See the full **[User Guide](docs/USER_GUIDE.md)** for desktop workflows, settings, backups, metadata controls, and CLI reference.

### Agent Plugin (Claude Code / Codex)

```sh
# Claude Code
claude plugin marketplace add rock3r/skissa
claude plugin install skissa@skissa
```

Codex and other compatible harnesses can install directly from `rock3r/skissa` (`.codex-plugin/plugin.json`, `.agents/plugins/marketplace.json`, `skills/skissa/SKILL.md`).

---

## Repository Layout

```text
engine/          Pure-Blood compression engine, standalone CLI, and WASM ABI
desktop/         Native Ruwel desktop app + unified `skissa` CLI + AppIcon.icon
svg-wasm/        Companion Rust SVG/AVD animation rasterizer (`skissa_svg.wasm`)
web/             Static browser workbench (`skissa.sebastiano.dev`)
skills/skissa/   Portable agent skill (`SKILL.md`) + `.claude-plugin/` & `.codex-plugin/`
scripts/         macOS app bundling, signing, notarization, and release verification
docs/            User guide (`USER_GUIDE.md`), release runbook (`RELEASING.md`), screenshots
```

---

## Benchmarks (Summary)

Measured on Linux x86-64 with `--strip --verify` (every lossless output verified pixel-exact + standard `zlib`/`ffmpeg` decode):

- **289 canonical PNGs** *(Kodak, PngSuite, UI screenshots, `oxipng` 16-bit spec, icons/sprites; 22.4 MB)*: Lossless **`20,034,981 B`** vs `oxipng -o max` **`20,104,678 B`** (−0.35%, winning 195/289 files).
- **13 APNGs**: **−29.2%** smaller lossless than `oxipng -o max -Z --strip safe`.
- **14 real-world Animated GIFs**: **−20.3%** lossless GIF savings; **−39.2%** lossless `GIF → APNG`.

---

## Building from Source

Requires [Blood](https://blood-lang.org) (`0.0.28+`), Rust nightly (`desktop/rust-toolchain.toml`), and a sibling `rock3r/ruwel` checkout (`../ruwel` initialized with `./setup.sh`).

```sh
# Engine & WebAssembly
./build-wasm.sh

# Desktop app & unified CLI
cd desktop
cargo test
cargo run --release
```

---

## License

Apache License 2.0 — see [LICENSE](LICENSE).
