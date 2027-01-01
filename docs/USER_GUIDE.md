# Skissa User Guide

Skissa (*Squish Kilobytes In Stills, Sprites & Animations*) optimizes and transcodes still images, animations, and vector drawables locally — through a calm native desktop app, a scriptable CLI, and a zero-upload WebAssembly workbench at [skissa.sebastiano.dev](https://skissa.sebastiano.dev).

## Contents

- [Supported Formats & Conversions](#supported-formats--conversions)
- [Desktop App](#desktop-app)
  - [Drop & Optimize](#drop--optimize)
  - [Reading the Queue Table](#reading-the-queue-table)
  - [Right-Click Transcoding & Restore](#right-click-transcoding--restore)
  - [Side-by-Side Preview Inspector](#side-by-side-preview-inspector)
  - [Settings](#settings)
- [Command-Line Interface (`skissa`)](#command-line-interface-skissa)
  - [On-Demand Guide](#on-demand-guide)
  - [Common Recipes](#common-recipes)
  - [Machine-Readable JSON Output](#machine-readable-json-output)
  - [Safe Writes, `/tmp` Backups & Exit Codes](#safe-writes-tmp-backups--exit-codes)
- [Privacy & Metadata Controls](#privacy--metadata-controls)
- [Agent Plugin & Skill (Claude Code / Codex)](#agent-plugin--skill-claude-code--codex)
- [Web Workbench](#web-workbench)

---

## Supported Formats & Conversions

| Input Format | Same-Format Optimization | Transcode Targets (`--to` / Right-Click) |
| --- | --- | --- |
| **PNG / 16-bit PNG** | Lossless, UI Smart, Lossy | PNG, WebP, JPEG, GIF |
| **APNG** | Inter-frame dirty-rect, wildcard blending | APNG, Animated WebP (`VP8X`/`ANMF`), GIF |
| **Animated GIF** | Frame dedup, lookahead disposal, wildcard LZW | GIF, APNG, Animated WebP |
| **JPEG** | Progressive / Huffman & quality re-encoding | JPEG, PNG, WebP, GIF |
| **WebP / Animated WebP** | Lossless `VP8L` + dirty-rect `ANMF` frames | WebP, PNG/APNG, GIF, JPEG *(still only)* |
| **SVG / Animated SVG** | Precision & path shortening, color minification, editor-bloat strip | SVG, Android Vector Drawable (AVD), PNG/APNG, Animated WebP, GIF, JPEG *(still)* |
| **Android Vector (AVD / `animated-vector`)** | Path & color optimization | AVD, SVG, PNG/APNG, Animated WebP, GIF, JPEG *(still)* |

**Same-format never-grow rule:** Same-format optimization never writes a file larger than the original, unless you intentionally stripped EXIF/GPS/other metadata (so scrubbed private tags never leak back).

---

## Desktop App

### Drop & Optimize

Launch **Skissa** (`Skissa.app` on macOS, or run `skissa` with no arguments).

![Skissa empty state](images/desktop-empty-dark.png)

1. Drag one or more image files or folders anywhere onto the window — or click **`+`** in the bottom-left corner.
2. Skissa immediately optimizes everything across all available CPU cores using safe defaults:
   - **Mode:** `Lossless` (pixel-identical)
   - **Effort:** `Balanced`
   - **Metadata:** Keeps color profiles (`ICC` / `sRGB` / `gAMA`), strips camera EXIF, GPS, and editor bloat
   - **Saving:** Saves optimized files **in-place** atomically while backing up untouched originals to `/tmp/skissa-backups/session-<pid>/`

### Reading the Queue Table

![Skissa queue table](images/desktop-table-dark.png)

Each row shows:

- **Status icon:** Green check = saved bytes · Neutral ring = already optimal (`0%`) · Amber badge = cross-format growth · Red cross = decode/encode error · Live spinner = optimizing.
- **File:** Middle-elided filename so extensions remain visible.
- **Format:** Input format badge (or `PNG→WebP` / `SVG→AVD` on transcoded rows).
- **Size:** Before → after byte counts.
- **Savings:** High-contrast percentage pill (`-31.6%`), multiplier (`291×` on vector rasterization), or `Failed`.

Use `↑` / `↓` / `Home` / `End` to navigate the table with the keyboard, and press `Enter` to toggle the Preview Inspector.

### Right-Click Transcoding & Restore

Right-click any row in the queue table:

![Skissa row context menu](images/desktop-context-menu-dark.png)

- **Transcode from Original ▸** converts directly from the **untouched original bytes** (never double-compressing an already lossy or indexed output) and writes a non-clobbering sibling file (`photo.png` → `photo.webp`, or `photo-2.webp` if already present).
- **Inspect Preview** toggles the side-by-side preview pane for that item.
- **Save Copy As…** writes an explicit copy to any location.
- **Restore Original** restores the untouched original back to disk from the `/tmp` backup with one click.
- **Remove from List** clears the item from the queue without deleting files on disk.

### Side-by-Side Preview Inspector

Click the **Preview** icon button in the bottom-right bar (or press `Enter` on a selected row) to compare Original vs. Optimized side-by-side — including live playback for APNG, GIF, Animated WebP, Animated SVG, and Android `<animated-vector>` drawables — over Panel, Light, or Dark backdrops.

![Skissa preview inspector](images/desktop-inspector-dark.png)

### Settings

Click the **Gear** icon button in the bottom-right bar to open **Skissa Settings**:

![Skissa settings dialog](images/desktop-settings-light.png)

- **General:**
  - *Save optimized files in-place automatically* (on by default; turn off to export copies manually via the bottom-bar Export button).
  - *Keep backup copies of originals in `/tmp`* (on by default; opt out if you manage your own backups or work on huge batches).
  - *Metadata & color profiles* (`Color`, `Camera`, `GPS`, `Other`).
  - *Appearance* (`System`, `Light`, `Dark`).
- **Quality:** Choose between **Lossless** (default), **UI Smart** (perceptually-gated palette indexing for flat UI graphics & icons), and **Lossy**.
- **Optimization:** Choose **Fast**, **Balanced** (default), or **Max** effort.

---

## Command-Line Interface (`skissa`)

The same `skissa` binary serves both the desktop GUI and a full headless CLI. On macOS, you can symlink it onto your `PATH`:

```sh
sudo ln -sf /Applications/Skissa.app/Contents/MacOS/skissa /usr/local/bin/skissa
```

### On-Demand Guide

Run the built-in guide anytime (great for both humans and coding agents):

```sh
skissa --help                  # Concise flag reference
skissa guide                   # Complete CLI guide
skissa guide formats           # Focused topics: overview, formats, metadata, safety, json, examples
```

Invalid flags or values print a closest-match suggestion and a concrete working example.

### Common Recipes

```sh
# Lossless in-place optimization (keeps /tmp backup by default)
skissa hero.png icons/

# Squeeze flat UI screenshots with perceptual auto-indexing at max effort
skissa --mode ui-smart --effort max screenshots/

# Transcode PNG or animated SVG to WebP (writes non-clobbering sibling .webp)
skissa --to webp banner.png
skissa --to webp anim-press.svg

# Convert SVG icon to Android Vector Drawable XML
skissa --to avd ic_badge.svg -o app/src/main/res/drawable/ic_badge.xml --overwrite

# Export optimized copies to a separate directory without modifying originals
skissa -o dist/images/ assets/

# Preserve camera EXIF while still stripping GPS location
skissa --keep color,camera vacation.jpg

# Opt out of /tmp backups for in-place saves
skissa --no-backup assets/*.png
```

### Machine-Readable JSON Output

Add `--json` (optionally paired with `--dry-run`) for CI pipelines and AI agents:

```sh
skissa --dry-run --json assets/
```

```json
{
  "version": "0.1.0",
  "dry_run": true,
  "ok": 2,
  "failed": 0,
  "unchanged": 0,
  "orig_bytes": 108412,
  "out_bytes": 74120,
  "saved_bytes": 34292,
  "files": [
    {
      "input": "assets/ui-menus-dark.png",
      "output": null,
      "backup": null,
      "orig_format": "PNG",
      "out_format": "PNG",
      "width": 1440,
      "height": 840,
      "orig_bytes": 108412,
      "out_bytes": 74120,
      "elapsed_ms": 642,
      "status": "dry-run",
      "error": null
    }
  ]
}
```

### Safe Writes, `/tmp` Backups & Exit Codes

- **In-place saves** verify file size and modification time before atomic replacement so external edits are never clobbered. Untouched originals are copied to `$TMPDIR/skissa-backups/cli-<pid>/` unless `--no-backup` is passed.
- **Explicit outputs (`-o`)** refuse to overwrite an existing file unless `--overwrite` is passed.
- **Cross-format transcodes (`--to`)** without `-o` write a unique sibling file (`hero.webp`, `hero-2.webp`, …).
- **Exit codes:** `0` = all succeeded, `1` = one or more files failed, `2` = invalid CLI usage or missing path.

---

## Privacy & Metadata Controls

Skissa provides four independent metadata toggles (in both the Desktop Settings dialog, the Web Workbench, and `--keep`):

| Flag / Toggle | Default | What it preserves |
| --- | --- | --- |
| `color` | **Keep** | ICC profiles, `sRGB`, `cHRM`, `gAMA` |
| `camera` | Strip | EXIF `IFD0` + `ExifIFD` (camera model, lens, exposure, capture timestamp) |
| `gps` | Strip | `GPSInfoIFD` coordinates and `Orientation` |
| `other` | Strip | XMP, IPTC, comments, PNG text chunks, SVG editor metadata |

Both JPEG `APP1 Exif` and PNG/APNG `eXIf` TIFF payloads are rebuilt from scratch — stripped GPS or camera tags never leak back into output bytes.

---

## Agent Plugin & Skill (Claude Code / Codex)

This repository is a portable plugin for **Claude Code**, **OpenAI Codex**, and compatible agent harnesses (`.claude-plugin/`, `.codex-plugin/`, `.agents/plugins/`, and `skills/skissa/SKILL.md`).

- **Claude Code:**
  ```sh
  claude plugin marketplace add rock3r/skissa
  claude plugin install skissa@skissa
  ```
- **Codex / Agent Skills:** Point your plugin or skill loader at `rock3r/skissa` (or copy `skills/skissa/`).

The skill teaches agents when to call `skissa`, how to query `skissa guide <topic>`, safe defaults, `--dry-run --json`, and how to transcode from untouched originals.

---

## Web Workbench

Don't want to install anything? Open **[skissa.sebastiano.dev](https://skissa.sebastiano.dev)** — the exact same Pure-Blood engine compiled to zero-import WebAssembly (`skissa_png.wasm`) plus `skissa_svg.wasm`, running 100% client-side in Web Workers with drag-and-drop folders, clipboard paste, 1:1 split-wipe loupe, live AVD/animated SVG preview, and ZIP download.
